//! Fixed interoperability vectors for the experimental VAIL + typed-v1 codec.
use maumis_core::{message::{Envelope, Kind}, semantic::{Budget, Payload}, typed};

fn unhex(s: &str) -> Vec<u8> {
    assert_eq!(s.len() % 2, 0);
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i+2], 16).unwrap()).collect()
}

fn vectors() -> Vec<(Kind, &'static str, &'static str, &'static str, Option<&'static str>, Payload, &'static str)> {
    vec![
        (Kind::Task, "t", "a", "b", None,
            Payload::Task { objective: "بررسی".into(), constraints: vec!["read only".into()], budget: Budget { max_tokens: 32, max_millis: 1000 } },
            "5641494c010000017401610162002600000001000000002000000000000003e8000ad8a8d8b1d8b1d8b3db8c01000972656164206f6e6c79"),
        (Kind::Result, "r", "b", "a", Some("t"),
            Payload::Result { summary: "ok".into(), evidence: vec!["artifact:1".into()] },
            "5641494c010001017201620161017413000000010100026f6b01000a61727469666163743a31"),
        (Kind::Review, "v", "b", "a", Some("t"),
            Payload::Review { feedback: "reviewed".into() },
            "5641494c01000201760162016101740d00000001020008726576696577656400"),
        (Kind::Clarification, "q", "b", "a", Some("t"),
            Payload::Clarification { question: "why?".into() },
            "5641494c010003017101620161017409000000010300047768793f00"),
        (Kind::Cancel, "c", "a", "b", Some("t"),
            Payload::Cancel { reason: "stop".into() },
            "5641494c0100040163016101620174090000000104000473746f7000"),
        (Kind::Error, "e", "b", "a", Some("t"),
            Payload::Error { description: "failed".into() },
            "5641494c01000501650162016101740b000000010500066661696c656400"),
    ]
}

#[test]
fn all_six_kinds_match_independent_fixed_bytes() {
    for (kind, id, sender, recipient, correlation, payload, hex) in vectors() {
        let bytes = unhex(hex);
        let expected = Envelope { version: 1, id: id.into(), sender: sender.into(), recipient: recipient.into(), correlation: correlation.map(str::to_owned), kind, payload: typed::encode(&payload).unwrap() };
        assert_eq!(expected.encode().unwrap(), bytes, "{kind:?}");
        let decoded = Envelope::decode(&bytes).unwrap();
        assert_eq!(decoded, expected);
        assert_eq!(typed::validate_envelope(&decoded).unwrap(), payload);
        assert_eq!(decoded.encode().unwrap(), bytes);
    }
}

#[test]
fn every_vector_rejects_truncation_trailing_bytes_and_bad_versions() {
    for (_, _, _, _, _, _, hex) in vectors() {
        let bytes = unhex(hex);
        for n in 0..bytes.len() {
            assert!(Envelope::decode(&bytes[..n]).is_err(), "prefix {n}");
        }
        let mut extra = bytes.clone();
        extra.push(0);
        assert!(Envelope::decode(&extra).is_err());
        let mut bad = bytes.clone();
        bad[4] = 2;
        assert!(Envelope::decode(&bad).is_err());
        let mut envelope = Envelope::decode(&bytes).unwrap();
        envelope.payload[0] = 2;
        assert!(typed::validate_envelope(&envelope).is_err());
        envelope.payload[0] = 1;
        for n in 0..envelope.payload.len() {
            assert!(typed::decode(&envelope.payload[..n]).is_err(), "payload prefix {n}");
        }
        envelope.payload.push(0);
        assert!(typed::validate_envelope(&envelope).is_err());
    }
}

#[test]
fn valid_binary_envelope_does_not_imply_valid_semantics() {
    let result = vectors().remove(1);
    let bytes = unhex(result.6);
    let mut wrong_kind = bytes.clone();
    wrong_kind[6] = 2;
    let decoded = Envelope::decode(&wrong_kind).unwrap();
    assert!(typed::validate_envelope(&decoded).is_err());
    let mut invalid_text = Envelope::decode(&bytes).unwrap();
    invalid_text.payload[4] = 0xff;
    assert!(typed::validate_envelope(&invalid_text).is_err());
    let mut invalid_budget = Envelope::decode(&unhex(vectors().remove(0).6)).unwrap();
    invalid_budget.payload[2..6].fill(0);
    assert!(typed::validate_envelope(&invalid_budget).is_err());
}
