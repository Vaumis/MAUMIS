use maumis_core::{message::{Envelope,Kind}, semantic::{Payload,Budget}, typed, typed_gateway::TypedGateway, session::State};
fn message(id:&str, sender:&str, recipient:&str, correlation:Option<&str>, kind:Kind, p:Payload)->Envelope {
    Envelope { version:1,id:id.into(),sender:sender.into(),recipient:recipient.into(),correlation:correlation.map(str::to_owned),kind,payload:typed::encode(&p).unwrap() }
}
#[test]
fn offline_lifecycle() {
    let mut g=TypedGateway::default();
    g.grant("a".into(),"b".into(),2).unwrap();
    let task=|id|message(id,"a","b",None,Kind::Task,Payload::Task{objective:"Review".into(),constraints:vec![],budget:Budget{max_tokens:10,max_millis:100}});
    g.accept("a",&task("t")).unwrap();
    let q=message("q","b","a",Some("t"),Kind::Clarification,Payload::Clarification{question:"Which artifact?".into()});
    g.accept("b",&q).unwrap();
    let review=message("v","a","b",Some("t"),Kind::Review,Payload::Review{feedback:"Artifact 1".into()});
    g.accept("a",&review).unwrap();
    let bad=message("c","b","a",Some("t"),Kind::Cancel,Payload::Cancel{reason:"Stop".into()});
    assert!(g.accept("b",&bad).is_err());
    let cancel=message("c","a","b",Some("t"),Kind::Cancel,Payload::Cancel{reason:"Stop".into()});
    g.accept("a",&cancel).unwrap();
    assert_eq!(g.state("t"),Some(State::Cancelled));
    assert!(g.accept("b",&q).is_err());
    g.accept("a",&task("t2")).unwrap();
    let err=message("e","b","a",Some("t2"),Kind::Error,Payload::Error{description:"Unavailable".into()});
    g.accept("b",&err).unwrap();
    assert_eq!(g.state("t2"),Some(State::Failed));
}
#[test]
fn control_payload_rejects_noncanonical_items() {
    for tag in 2..=5 {
        assert!(typed::decode(&[1,tag,0,1,b'x',1,0,1,b'y']).is_err());
        assert!(typed::decode(&[1,tag,0,0,0]).is_err());
    }
}
