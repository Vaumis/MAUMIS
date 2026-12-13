use maumis_core::{message::{Envelope,Kind},semantic::{Payload,Budget},typed,typed_gateway::TypedGateway};
#[test]
fn revoked_grant_blocks_new_tasks() {
    let mut g=TypedGateway::default();
    assert!(g.grant("bad identity".into(),"b".into(),1).is_err());
    assert!(g.grant("a".into(),"b".into(),0).is_err());
    g.grant("a".into(),"b".into(),2).unwrap();
    let mut m=Envelope{version:1,id:"t".into(),sender:"a".into(),recipient:"b".into(),correlation:None,kind:Kind::Task,payload:typed::encode(&Payload::Task{objective:"review".into(),constraints:vec![],budget:Budget{max_tokens:1,max_millis:1}}).unwrap()};
    g.accept("a",&m).unwrap();
    assert!(g.revoke("a","b"));
    assert!(!g.revoke("a","b"));
    m.id="t2".into();
    assert!(g.accept("a",&m).is_err());
    m.id="r".into();m.kind=Kind::Result;m.correlation=Some("t".into());
    std::mem::swap(&mut m.sender,&mut m.recipient);
    m.payload=typed::encode(&Payload::Result{summary:"done".into(),evidence:vec![]}).unwrap();
    assert!(g.accept("b",&m).is_ok());
}
