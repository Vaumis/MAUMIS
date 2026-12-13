use maumis_core::{
    checkpoint_storage::{load_trusted, save_new, PublishError},
    message::{Envelope, Kind},
    semantic::{Budget, Payload},
    session::State,
    typed,
    typed_gateway::TypedGateway,
};
use std::{fs, io::ErrorKind, path::PathBuf, sync::atomic::{AtomicU64, Ordering}};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!("maumis-store-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("create test directory: {e}"),
            }
        }
    }
}
impl Drop for TestDir {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn task(id: &str) -> Envelope {
    Envelope { version: 1, id: id.into(), sender: "a".into(), recipient: "b".into(),
        correlation: None, kind: Kind::Task,
        payload: typed::encode(&Payload::Task { objective: "review".into(), constraints: vec![],
            budget: Budget { max_tokens: 5, max_millis: 100 } }).unwrap() }
}
fn result() -> Envelope {
    Envelope { version: 1, id: "r".into(), sender: "b".into(), recipient: "a".into(),
        correlation: Some("t".into()), kind: Kind::Result,
        payload: typed::encode(&Payload::Result { summary: "done".into(), evidence: vec![] }).unwrap() }
}

#[test]
fn disk_reload_keeps_replay_ids_and_terminal_state_but_not_grants() {
    let dir = TestDir::new();
    let path = dir.0.join("first");
    let next = dir.0.join("second");
    let mut g = TypedGateway::default();
    g.grant("a".into(),"b".into(),2).unwrap();
    g.accept("a", &task("t")).unwrap();
    save_new(&path, &g).unwrap();
    drop(g);
    let mut restored = load_trusted(&path).unwrap();
    assert_eq!(restored.state("t"), Some(State::Pending));
    assert_eq!(restored.accept("a", &task("new")), Err("no task grant"));
    restored.grant("a".into(),"b".into(),1).unwrap();
    assert_eq!(restored.accept("a", &task("t")), Err("duplicate message"));
    restored.accept("a", &task("new")).unwrap();
    restored.accept("b", &result()).unwrap();
    save_new(&next, &restored).unwrap();
    drop(restored);
    let mut restored = load_trusted(&next).unwrap();
    assert_eq!(restored.state("t"), Some(State::Completed));
    assert_eq!(restored.state("new"), Some(State::Pending));
    assert_eq!(restored.accept("b", &result()), Err("duplicate message"));
    let mut different = result();
    different.id = "r2".into();
    assert_eq!(restored.accept("b", &different), Err("task closed"));
    // Old snapshot remains unchanged: freshness selection is the host's job.
    assert_eq!(load_trusted(&path).unwrap().state("t"), Some(State::Pending));
}

#[test]
fn publication_never_replaces_existing_snapshot_or_stage() {
    let dir = TestDir::new();
    let path = dir.0.join("state");
    let stage = dir.0.join("state.maumis-stage");
    let mut g = TypedGateway::default();
    fs::write(&stage, b"orphan").unwrap();
    assert!(matches!(save_new(&path, &g), Err(PublishError::BeforePublish(_))));
    assert_eq!(fs::read(&stage).unwrap(), b"orphan");
    assert!(!path.exists());
    fs::remove_file(&stage).unwrap();
    save_new(&path, &g).unwrap();
    let before = fs::read(&path).unwrap();
    g.grant("a".into(),"b".into(),1).unwrap();
    g.accept("a", &task("t")).unwrap();
    assert!(matches!(save_new(&path, &g), Err(PublishError::BeforePublish(_))));
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!stage.exists());
}

#[test]
fn missing_truncated_oversized_and_non_file_checkpoints_fail_closed() {
    let dir = TestDir::new();
    let path = dir.0.join("state");
    assert!(load_trusted(&path).is_err());
    assert!(load_trusted(&dir.0).is_err());
    let bytes = TypedGateway::default().checkpoint();
    for n in 0..bytes.len() {
        fs::write(&path, &bytes[..n]).unwrap();
        assert!(load_trusted(&path).is_err());
    }
    fs::write(&path, &bytes).unwrap();
    fs::OpenOptions::new().write(true).open(&path).unwrap().set_len(3 * 1024 * 1024).unwrap();
    assert!(load_trusted(&path).is_err());
}

#[cfg(unix)]
#[test]
fn direct_symlink_is_not_a_checkpoint() {
    let dir = TestDir::new();
    let path = dir.0.join("state");
    let alias = dir.0.join("alias");
    save_new(&path, &TypedGateway::default()).unwrap();
    std::os::unix::fs::symlink(&path, &alias).unwrap();
    assert!(load_trusted(&alias).is_err());
}

#[test]
fn stored_admission_rolls_back_quota_and_id_on_prepublication_failure() {
    use maumis_core::stored_gateway::{AdmissionError, StoredGateway};
    let dir = TestDir::new();
    let collision = dir.0.join("collision");
    let first = dir.0.join("first");
    let unwanted = dir.0.join("unwanted");
    fs::write(&collision, b"existing").unwrap();
    let mut g = StoredGateway::new();
    g.grant("a".into(), "b".into(), 1).unwrap();
    assert!(matches!(g.accept_and_save(&collision, "a", &task("t")),
        Err(AdmissionError::Storage(PublishError::BeforePublish(_)))));
    assert!(!g.is_halted());
    assert_eq!(g.state("t").unwrap(), None);
    assert_eq!(fs::read(&collision).unwrap(), b"existing");
    // Same ID and original quota can be used once after known prepublication failure.
    g.accept_and_save(&first, "a", &task("t")).unwrap();
    assert_eq!(g.state("t").unwrap(), Some(State::Pending));
    assert_eq!(load_trusted(&first).unwrap().state("t"), Some(State::Pending));
    assert!(matches!(g.accept_and_save(&unwanted, "a", &task("new")),
        Err(AdmissionError::Rejected("task quota exhausted"))));
    assert!(!unwanted.exists());
}

#[test]
fn stored_result_not_completed_until_successful_publication_and_reload_rejects_replay() {
    use maumis_core::stored_gateway::{AdmissionError, StoredGateway};
    let dir = TestDir::new();
    let first = dir.0.join("first");
    let second = dir.0.join("second");
    let unwanted = dir.0.join("unwanted");
    let mut g = StoredGateway::new();
    g.grant("a".into(), "b".into(), 1).unwrap();
    g.accept_and_save(&first, "a", &task("t")).unwrap();
    assert!(matches!(g.accept_and_save(&first, "b", &result()),
        Err(AdmissionError::Storage(PublishError::BeforePublish(_)))));
    assert_eq!(g.state("t").unwrap(), Some(State::Pending));
    assert_eq!(load_trusted(&first).unwrap().state("t"), Some(State::Pending));
    g.accept_and_save(&second, "b", &result()).unwrap();
    assert_eq!(g.state("t").unwrap(), Some(State::Completed));
    drop(g);
    let mut restored = StoredGateway::restore_trusted(&second).unwrap();
    assert_eq!(restored.state("t").unwrap(), Some(State::Completed));
    assert!(matches!(restored.accept_and_save(&unwanted, "b", &result()),
        Err(AdmissionError::Rejected("duplicate message"))));
    assert!(matches!(restored.accept_and_save(&unwanted, "a", &task("other")),
        Err(AdmissionError::Rejected("no task grant"))));
    assert!(!unwanted.exists());
}
