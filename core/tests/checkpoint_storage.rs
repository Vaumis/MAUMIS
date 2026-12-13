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

#[test]
fn generations_advance_only_on_success_and_restore_exact_expected() {
    use maumis_core::generation_gateway::{GenerationGateway, GenerationError};
    use maumis_core::stored_gateway::AdmissionError;
    let dir = TestDir::new();
    let mut g = GenerationGateway::start_empty(&dir.0).unwrap();
    assert_eq!(g.generation().unwrap(), 0);
    assert!(matches!(g.accept("a", &task("t")), Err(GenerationError::Admission(AdmissionError::Rejected("no task grant")))));
    assert_eq!(g.generation().unwrap(), 0);
    g.grant("a".into(),"b".into(),1).unwrap();
    assert_eq!(g.accept("a", &task("t")).unwrap().generation, 1);
    assert_eq!(g.accept("b", &result()).unwrap().generation, 2);
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
    drop(g);
    assert!(GenerationGateway::start_empty(&dir.0).is_err());
    assert!(GenerationGateway::restore_expected(&dir.0, 1).is_err());
    assert!(GenerationGateway::restore_expected(&dir.0, 3).is_err());
    assert!(GenerationGateway::restore_expected(&dir.0, 4097).is_err());
    let mut g = GenerationGateway::restore_expected(&dir.0, 2).unwrap();
    assert_eq!(g.generation().unwrap(), 2);
    assert_eq!(g.state("t").unwrap(), Some(State::Completed));
    assert!(matches!(g.accept("b",&result()), Err(GenerationError::Admission(AdmissionError::Rejected("duplicate message")))));
    assert_eq!(g.generation().unwrap(), 2);
}

#[test]
fn renamed_old_snapshot_is_rejected_by_count_binding() {
    use maumis_core::generation_gateway::GenerationGateway;
    let dir = TestDir::new();
    let mut g = GenerationGateway::start_empty(&dir.0).unwrap();
    g.grant("a".into(),"b".into(),1).unwrap();
    g.accept("a",&task("t")).unwrap();
    g.accept("b",&result()).unwrap();
    drop(g);
    fs::copy(dir.0.join("checkpoint-0001.mmsc"),dir.0.join("checkpoint-0002.mmsc")).unwrap();
    assert!(GenerationGateway::restore_expected(&dir.0, 2).is_err());
}

#[test]
fn gap_or_tail_loss_at_trusted_generation_is_rejected() {
    use maumis_core::generation_gateway::GenerationGateway;
    let dir = TestDir::new();
    let mut g = GenerationGateway::start_empty(&dir.0).unwrap();
    g.grant("a".into(),"b".into(),1).unwrap();
    g.accept("a",&task("t")).unwrap();
    g.accept("b",&result()).unwrap();
    drop(g);
    let first = dir.0.join("checkpoint-0001.mmsc");
    let second = dir.0.join("checkpoint-0002.mmsc");
    let first_bytes = fs::read(&first).unwrap();
    fs::remove_file(&first).unwrap();
    assert!(GenerationGateway::restore_expected(&dir.0, 2).is_err());
    fs::write(&first, first_bytes).unwrap();
    fs::remove_file(&second).unwrap();
    assert!(GenerationGateway::restore_expected(&dir.0, 2).is_err());
}

#[test]
fn unexpected_stage_halts_live_gateway_and_prevents_automatic_resume() {
    use maumis_core::generation_gateway::{GenerationGateway, GenerationError};
    use maumis_core::stored_gateway::AdmissionError;
    let dir = TestDir::new();
    let mut g = GenerationGateway::start_empty(&dir.0).unwrap();
    g.grant("a".into(),"b".into(),1).unwrap();
    let stage = dir.0.join("checkpoint-0001.mmsc.maumis-stage");
    fs::write(&stage, b"orphan").unwrap();
    assert!(matches!(g.accept("a",&task("t")), Err(GenerationError::Inventory(_))));
    assert!(g.is_halted());
    assert!(!dir.0.join("checkpoint-0001.mmsc").exists());
    assert!(GenerationGateway::start_empty(&dir.0).is_err());
    fs::remove_file(stage).unwrap();
    assert!(matches!(g.accept("a",&task("t")), Err(GenerationError::Admission(AdmissionError::Halted))));
    assert!(matches!(g.state("t"), Err(AdmissionError::Halted)));
}

mod anchor_tests {
    use super::*;
    use maumis_core::{
        anchored_gateway::{AnchorRecord, AnchoredError, AnchoredGateway, TrustedAnchor},
        generation_gateway::GenerationGateway,
        stored_gateway::AdmissionError,
    };
    use std::{cell::RefCell, io, rc::Rc};

    // This is a deterministic fault-injectable fake ONLY; not durable/authenticated.
    #[derive(Clone, Copy)]
    enum Fault { None, FailBefore, FailAfter, FalseSuccess }
    struct MockState { record: AnchorRecord, fault: Fault, cas_calls: usize }
    #[derive(Clone)]
    struct FakeAnchor(Rc<RefCell<MockState>>);
    impl FakeAnchor {
        fn new() -> Self {
            Self(Rc::new(RefCell::new(MockState { record: AnchorRecord::genesis(), fault: Fault::None, cas_calls: 0 })))
        }
    }
    impl TrustedAnchor for FakeAnchor {
        fn read_current(&mut self) -> io::Result<AnchorRecord> { Ok(self.0.borrow().record.clone()) }
        fn compare_and_advance(&mut self, expected: &AnchorRecord, next: &AnchorRecord) -> io::Result<()> {
            let mut s = self.0.borrow_mut();
            s.cas_calls += 1;
            if &s.record != expected || expected.generation.checked_add(1) != Some(next.generation) {
                return Err(io::Error::other("injected CAS conflict"));
            }
            match s.fault {
                Fault::FailBefore => Err(io::Error::other("injected before anchor commit")),
                Fault::FalseSuccess => Ok(()),
                Fault::None | Fault::FailAfter => {
                    s.record = next.clone();
                    if matches!(s.fault, Fault::FailAfter) { Err(io::Error::other("injected lost acknowledgement")) }
                    else { Ok(()) }
                }
            }
        }
    }

    #[test]
    fn success_requires_anchor_advance_and_reload_matches_exact_metadata() {
        let dir = TestDir::new();
        let anchor = FakeAnchor::new();
        let mut g = AnchoredGateway::start_empty(&dir.0, anchor.clone()).unwrap();
        assert!(g.accept("a", &task("t")).is_err());
        assert_eq!(anchor.0.borrow().cas_calls, 0);
        g.grant("a".into(),"b".into(),1).unwrap();
        assert_eq!(g.accept("a",&task("t")).unwrap().generation, 1);
        assert_eq!(anchor.0.borrow().record.checkpoint, fs::read(dir.0.join("checkpoint-0001.mmsc")).unwrap());
        assert_eq!(g.accept("b",&result()).unwrap().generation, 2);
        drop(g);
        let mut g = AnchoredGateway::restore(&dir.0, anchor.clone()).unwrap();
        assert_eq!(g.state("t").unwrap(), Some(State::Completed));
        assert!(g.accept("b",&result()).is_err());
        assert_eq!(anchor.0.borrow().cas_calls, 2);
    }

    #[test]
    fn anchor_error_or_false_success_never_acknowledges_published_message() {
        for fault in [Fault::FailBefore, Fault::FalseSuccess] {
            let dir = TestDir::new();
            let anchor = FakeAnchor::new();
            let mut g = AnchoredGateway::start_empty(&dir.0, anchor.clone()).unwrap();
            g.grant("a".into(),"b".into(),1).unwrap();
            anchor.0.borrow_mut().fault = fault;
            assert!(g.accept("a",&task("t")).is_err());
            assert!(g.is_halted());
            assert!(matches!(g.state("t"), Err(AdmissionError::Halted)));
            assert!(matches!(g.accept("a",&task("next")), Err(AnchoredError::Halted)));
            assert!(dir.0.join("checkpoint-0001.mmsc").exists());
            assert_eq!(anchor.0.borrow().record.generation, 0);
            assert!(AnchoredGateway::start_empty(&dir.0, anchor.clone()).is_err());
            assert!(AnchoredGateway::restore(&dir.0, anchor).is_err());
        }
    }

    #[test]
    fn lost_anchor_ack_halts_then_verified_restore_rejects_replay() {
        let dir = TestDir::new();
        let anchor = FakeAnchor::new();
        let mut g = AnchoredGateway::start_empty(&dir.0, anchor.clone()).unwrap();
        g.grant("a".into(),"b".into(),1).unwrap();
        anchor.0.borrow_mut().fault = Fault::FailAfter;
        assert!(matches!(g.accept("a",&task("t")), Err(AnchoredError::Anchor(_))));
        assert!(g.is_halted());
        assert_eq!(anchor.0.borrow().record.generation, 1);
        drop(g);
        anchor.0.borrow_mut().fault = Fault::None;
        let mut g = AnchoredGateway::restore(&dir.0, anchor.clone()).unwrap();
        g.grant("a".into(),"b".into(),1).unwrap();
        assert!(g.accept("a",&task("t")).is_err());
        assert_eq!(anchor.0.borrow().cas_calls, 1);
    }

    #[test]
    fn same_generation_different_checkpoint_and_live_tamper_are_rejected() {
        let dir = TestDir::new();
        let other = TestDir::new();
        let anchor = FakeAnchor::new();
        let mut g = AnchoredGateway::start_empty(&dir.0, anchor.clone()).unwrap();
        g.grant("a".into(),"b".into(),2).unwrap();
        g.accept("a",&task("t")).unwrap();
        let mut other_g = GenerationGateway::start_empty(&other.0).unwrap();
        other_g.grant("a".into(),"b".into(),1).unwrap();
        other_g.accept("a",&task("other")).unwrap();
        fs::copy(other.0.join("checkpoint-0001.mmsc"), dir.0.join("checkpoint-0001.mmsc")).unwrap();
        assert!(matches!(AnchoredGateway::restore(&dir.0, anchor.clone()), Err(AnchoredError::Mismatch)));
        assert!(matches!(g.accept("a",&task("next")), Err(AnchoredError::Local(_))));
        assert!(g.is_halted());
        assert!(!dir.0.join("checkpoint-0002.mmsc").exists());
        assert_eq!(anchor.0.borrow().cas_calls, 1);
    }
}

mod file_anchor_tests {
    use super::*;
    use maumis_core::{
        anchored_gateway::{AnchorRecord, AnchoredGateway, TrustedAnchor},
        file_anchor::FileAnchor,
    };

    fn record_one(id: &str) -> AnchorRecord {
        let mut g = TypedGateway::default();
        g.grant("a".into(),"b".into(),1).unwrap();
        g.accept("a",&task(id)).unwrap();
        AnchorRecord { generation: 1, checkpoint: g.checkpoint() }
    }

    #[test]
    fn persistent_anchor_and_checkpoint_reopen_together() {
        let checkpoints = TestDir::new();
        let records = TestDir::new();
        assert!(FileAnchor::open(&records.0).is_err());
        let anchor = FileAnchor::provision_empty(&records.0).unwrap();
        assert!(FileAnchor::provision_empty(&records.0).is_err());
        let mut g = AnchoredGateway::start_empty(&checkpoints.0, anchor).unwrap();
        g.grant("a".into(),"b".into(),1).unwrap();
        g.accept("a",&task("t")).unwrap();
        g.accept("b",&result()).unwrap();
        drop(g);
        let mut anchor = FileAnchor::open(&records.0).unwrap();
        let record = anchor.read_current().unwrap();
        assert_eq!(record.generation, 2);
        assert_eq!(record.checkpoint, fs::read(checkpoints.0.join("checkpoint-0002.mmsc")).unwrap());
        let mut restored = AnchoredGateway::restore(&checkpoints.0, anchor).unwrap();
        assert_eq!(restored.state("t").unwrap(), Some(State::Completed));
        assert!(restored.accept("b",&result()).is_err());
        assert_eq!(restored.generation().unwrap(), 2);
    }

    #[test]
    fn stale_cas_and_wrong_records_never_replace_published_anchor() {
        let dir = TestDir::new();
        let mut first = FileAnchor::provision_empty(&dir.0).unwrap();
        let mut second = FileAnchor::open(&dir.0).unwrap();
        let expected = second.read_current().unwrap();
        let candidate = record_one("t");
        let mut wrong = record_one("wrong");
        wrong.generation = 2;
        assert!(first.compare_and_advance(&expected,&wrong).is_err());
        assert!(first.compare_and_advance(&expected,&expected).is_err());
        first.compare_and_advance(&expected,&candidate).unwrap();
        assert!(second.compare_and_advance(&expected,&record_one("other")).is_err());
        let current = second.read_current().unwrap();
        assert!(current == candidate);
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
    }

    #[test]
    fn anchor_unchanged_while_local_rolls_back_rejects_restore() {
        let checkpoints = TestDir::new();
        let records = TestDir::new();
        let anchor = FileAnchor::provision_empty(&records.0).unwrap();
        let mut g = AnchoredGateway::start_empty(&checkpoints.0, anchor).unwrap();
        g.grant("a".into(),"b".into(),1).unwrap();
        g.accept("a",&task("t")).unwrap();
        g.accept("b",&result()).unwrap();
        drop(g);
        fs::remove_file(checkpoints.0.join("checkpoint-0002.mmsc")).unwrap();
        assert!(AnchoredGateway::restore(&checkpoints.0, FileAnchor::open(&records.0).unwrap()).is_err());
    }

    #[test]
    fn anchor_inventory_and_malformed_latest_fail_closed() {
        let dir = TestDir::new();
        let mut anchor = FileAnchor::provision_empty(&dir.0).unwrap();
        anchor.compare_and_advance(&AnchorRecord::genesis(), &record_one("t")).unwrap();
        let stage = dir.0.join("anchor-0002.mmsc.maumis-stage");
        fs::write(&stage,b"orphan").unwrap();
        assert!(anchor.read_current().is_err());
        assert!(FileAnchor::open(&dir.0).is_err());
        fs::remove_file(stage).unwrap();
        let latest = dir.0.join("anchor-0001.mmsc");
        fs::write(&latest,b"truncated").unwrap();
        assert!(FileAnchor::open(&dir.0).is_err());
        fs::write(&latest,record_one("t").checkpoint).unwrap();
        fs::remove_file(dir.0.join("anchor-0000.mmsc")).unwrap();
        assert!(FileAnchor::open(&dir.0).is_err());
    }
}

mod auth_tests {
    use super::*;
    use maumis_core::{
        authenticated_gateway::{authentication_transcript, AuthenticatedGateway, AuthenticationError, AuthenticationScope, PeerVerifier, VerifiedPeer, MAX_PROOF},
        anchored_gateway::AnchoredGateway, file_anchor::FileAnchor,
        transport::MAX_FRAME,
    };
    use std::{cell::Cell, io, rc::Rc};

    // Exact-byte fixture, NOT a cryptographic proof mechanism.
    struct FixtureVerifier {
        expected: Vec<u8>,
        claimed_scope: AuthenticationScope,
        principal: &'static str,
        calls: Rc<Cell<usize>>,
    }
    impl PeerVerifier for FixtureVerifier {
        fn verify(&mut self, transcript: &[u8], proof: &[u8]) -> io::Result<VerifiedPeer> {
            self.calls.set(self.calls.get()+1);
            if transcript != self.expected.as_slice() || proof != b"fixture-proof" {
                return Err(io::Error::other("fixture verification failed"));
            }
            VerifiedPeer::new(self.claimed_scope.clone(), self.principal).map_err(io::Error::other)
        }
    }
    fn scope() -> AuthenticationScope { AuthenticationScope::new("tenant","session-1","gateway").unwrap() }
    fn create(
        checkpoints: &TestDir, records: &TestDir, expected: Vec<u8>,
        claimed_scope: AuthenticationScope, principal: &'static str,
    ) -> (AuthenticatedGateway<FileAnchor, FixtureVerifier>, Rc<Cell<usize>>) {
        let calls = Rc::new(Cell::new(0));
        let verifier = FixtureVerifier { expected, claimed_scope, principal, calls: calls.clone() };
        let inner = AnchoredGateway::start_empty(&checkpoints.0, FileAnchor::provision_empty(&records.0).unwrap()).unwrap();
        let mut g = AuthenticatedGateway::new(inner,scope(),verifier);
        g.grant("a".into(),"b".into(),1).unwrap();
        (g,calls)
    }

    #[test]
    fn transcript_has_fixed_domain_lengths_and_exact_envelope() {
        let scope = AuthenticationScope::new("t","s","g").unwrap();
        let wire = b"VAIL\x01\x00\x00\x01t\x01a\x01b\x00\x00\x00\x00\x00";
        assert_eq!(wire.len(),18);
        let mut expected = b"MAUMIS-AUTH-V1\x00\x00\x01t\x00\x01s\x00\x01g\x00\x00\x00\x12".to_vec();
        expected.extend_from_slice(wire);
        assert_eq!(authentication_transcript(&scope,wire).unwrap(), expected);
        assert!(AuthenticationScope::new("","s","g").is_err());
        assert!(AuthenticationScope::new("t","s/a","g").is_err());
        assert!(AuthenticationScope::new("t","s",&"x".repeat(129)).is_err());
    }

    #[test]
    fn tamper_invalid_proof_and_bounds_cannot_consume_admission() {
        let checkpoints = TestDir::new();
        let records = TestDir::new();
        let wire = task("t").encode().unwrap();
        let (mut g,calls) = create(&checkpoints,&records,authentication_transcript(&scope(),&wire).unwrap(),scope(),"a");
        assert!(matches!(g.accept(&wire,b""),Err(AuthenticationError::Input(_))));
        assert!(matches!(g.accept(&wire,&vec![0;MAX_PROOF+1]),Err(AuthenticationError::Input(_))));
        assert!(matches!(g.accept(&vec![0;MAX_FRAME+1],b"fixture-proof"),Err(AuthenticationError::Input(_))));
        assert_eq!(calls.get(),0);
        let mut changed = wire.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert!(matches!(g.accept(&changed,b"fixture-proof"),Err(AuthenticationError::ProofRejected)));
        assert!(matches!(g.accept(&wire,b"wrong"),Err(AuthenticationError::ProofRejected)));
        assert_eq!(g.generation().unwrap(),0);
        assert_eq!(fs::read_dir(&checkpoints.0).unwrap().count(),0);
        assert_eq!(g.accept(&wire,b"fixture-proof").unwrap().generation,1);
        assert_eq!(g.state("t").unwrap(),Some(State::Pending));
        assert!(matches!(g.accept(&wire,b"fixture-proof"),Err(AuthenticationError::Admission(_))));
        assert_eq!(g.generation().unwrap(),1);
    }

    #[test]
    fn authenticated_wrong_tenant_session_audience_or_sender_is_rejected() {
        let wire = task("t").encode().unwrap();
        let expected = authentication_transcript(&scope(),&wire).unwrap();
        for (peer,principal) in [
            (AuthenticationScope::new("other","session-1","gateway").unwrap(),"a"),
            (AuthenticationScope::new("tenant","other","gateway").unwrap(),"a"),
            (AuthenticationScope::new("tenant","session-1","other").unwrap(),"a"),
            (scope(),"b"),
        ] {
            let checkpoints = TestDir::new();
            let records = TestDir::new();
            let (mut g,_) = create(&checkpoints,&records,expected.clone(),peer,principal);
            let result = g.accept(&wire,b"fixture-proof");
            if principal == "a" { assert!(matches!(result,Err(AuthenticationError::ScopeMismatch))); }
            else { assert!(matches!(result,Err(AuthenticationError::SenderMismatch))); }
            assert_eq!(g.generation().unwrap(),0);
            assert_eq!(fs::read_dir(&checkpoints.0).unwrap().count(),0);
        }
    }

    #[test]
    fn authentication_does_not_make_malformed_envelope_valid() {
        let checkpoints = TestDir::new();
        let records = TestDir::new();
        let wire = vec![0;18];
        let (mut g,calls) = create(&checkpoints,&records,authentication_transcript(&scope(),&wire).unwrap(),scope(),"a");
        assert!(matches!(g.accept(&wire,b"fixture-proof"),Err(AuthenticationError::Input(_))));
        assert_eq!(calls.get(),1);
        assert_eq!(g.generation().unwrap(),0);
    }
}
