//! Host-owned policy. The caller must supply an authenticated principal.
use crate::{message::{Envelope,Kind},session::Session};
use std::collections::BTreeMap;
#[derive(Default)]
pub struct Gateway {
    session:Session,
    grants:BTreeMap<(String,String),u32>,
}
impl Gateway {
    pub fn grant(&mut self,sender:String,recipient:String,tasks:u32)->Result<(),&'static str>{
        if !crate::message::identifier(&sender)||!crate::message::identifier(&recipient)||tasks==0||tasks>4096{return Err("invalid grant");}
        let key=(sender,recipient);
        if !self.grants.contains_key(&key)&&self.grants.len()>=4096{return Err("grant capacity");}
        self.grants.insert(key,tasks);Ok(())
    }
    /// Revokes future task admissions; existing tasks retain their lifecycle.
    pub fn revoke(&mut self,sender:&str,recipient:&str)->bool{
        self.grants.remove(&(sender.to_owned(),recipient.to_owned())).is_some()
    }
    pub fn accept(&mut self,principal:&str,m:&Envelope)->Result<(),&'static str>{
        m.validate()?;
        if principal!=m.sender{return Err("principal mismatch");}
        if m.kind==Kind::Task{
            let remaining=self.grants.get_mut(&(m.sender.clone(),m.recipient.clone())).ok_or("no task grant")?;
            if *remaining==0{return Err("task quota exhausted");}
            self.session.accept(principal,m)?;
            *remaining-=1;Ok(())
        }else{self.session.accept(principal,m)}
    }
    pub fn state(&self,id:&str)->Option<crate::session::State>{self.session.state(id)}
}
#[test]
fn quota_and_rejected_messages(){
    let mut g=Gateway::default();
    let mut m=Envelope{version:1,id:"t".into(),sender:"a".into(),recipient:"b".into(),correlation:None,kind:Kind::Task,payload:vec![]};
    assert!(g.accept("a",&m).is_err());
    g.grant("a".into(),"b".into(),2).unwrap();
    assert!(g.accept("b",&m).is_err());
    assert!(g.accept("a",&m).is_ok());
    assert!(g.accept("a",&m).is_err());
    m.id="t2".into();assert!(g.accept("a",&m).is_ok());
    m.id="t3".into();assert!(g.accept("a",&m).is_err());
}
