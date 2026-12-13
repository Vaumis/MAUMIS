use maumis_core::{message::{Envelope, Kind}, policy::Gateway, session::State};

fn task() -> Envelope {
    Envelope { version: 1, id: "t".into(), sender: "a".into(), recipient: "b".into(), correlation: None, kind: Kind::Task, payload: vec![] }
}

#[test]
fn maximum_frame_and_payload() {
    let mut m = task();
    m.id = "i".repeat(128);
    m.sender = "a".repeat(128);
    m.recipient = "b".repeat(128);
    m.correlation = Some("c".repeat(128));
    m.payload = vec![255; 65536];
    let bytes = m.encode().unwrap();
    assert_eq!(bytes.len(), 66063);
    assert_eq!(Envelope::decode(&bytes).unwrap(), m);
    m.payload.push(0);
    assert!(m.encode().is_err());
}

#[test]
fn malformed_frames() {
    let bytes = task().encode().unwrap();
    for (index, value) in [(0, 0), (4, 2), (6, 255), (7, 129), (8, 255)] {
        let mut bad = bytes.clone();
        bad[index] = value;
        assert!(Envelope::decode(&bad).is_err());
    }
}

#[test]
fn cancellation_is_terminal() {
    let mut g = Gateway::default();
    g.grant("a".into(), "b".into(), 1).unwrap();
    let mut m = task();
    g.accept("a", &m).unwrap();
    m.id = "cancel".into();
    m.correlation = Some("t".into());
    m.kind = Kind::Cancel;
    assert!(g.accept("b", &m).is_err());
    g.accept("a", &m).unwrap();
    assert_eq!(g.state("t"), Some(State::Cancelled));
    m.id = "result".into();
    m.kind = Kind::Result;
    std::mem::swap(&mut m.sender, &mut m.recipient);
    assert!(g.accept("b", &m).is_err());
}
