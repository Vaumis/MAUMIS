use maumis_core::{message::{Envelope,Kind},semantic::{Payload,Budget},typed,typed_gateway::TypedGateway,session::State};
#[test]
fn restored_gateway_requires_fresh_grant_and_rejects_replay() {
    let mut gateway=TypedGateway::default();
    gateway.grant("a".into(),"b".into(),2).unwrap();
    let mut message=Envelope{version:1,id:"t".into(),sender:"a".into(),recipient:"b".into(),correlation:None,kind:Kind::Task,payload:typed::encode(&Payload::Task{objective:"review".into(),constraints:vec![],budget:Budget{max_tokens:5,max_millis:100}}).unwrap()};
    gateway.accept("a",&message).unwrap();
    let mut restored=TypedGateway::restore_trusted(&gateway.checkpoint()).unwrap();
    assert_eq!(restored.state("t"),Some(State::Pending));
    message.id="new".into();
    assert_eq!(restored.accept("a",&message),Err("no task grant"));
    restored.grant("a".into(),"b".into(),1).unwrap();
    message.id="t".into();
    assert_eq!(restored.accept("a",&message),Err("duplicate message"));
    message.id="new".into();
    restored.accept("a",&message).unwrap();
    message.id="result".into(); message.kind=Kind::Result; message.correlation=Some("t".into());
    std::mem::swap(&mut message.sender,&mut message.recipient);
    message.payload=typed::encode(&Payload::Result{summary:"done".into(),evidence:vec![]}).unwrap();
    restored.accept("b",&message).unwrap();
    assert_eq!(restored.state("t"),Some(State::Completed));
}
