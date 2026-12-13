//! Host-owned policy. The caller must supply an authenticated principal.
use crate::{message::{Envelope,Kind},session::Session};
use std::{collections::BTreeMap, time::{Duration, Instant}};
/// Experimental default and ceiling for a task-admission grant.
pub const DEFAULT_GRANT_TTL: Duration = Duration::from_secs(3600);
pub const MAX_GRANT_TTL: Duration = Duration::from_secs(86400);
#[derive(Clone)]
struct Grant { remaining: u32, expires_at: Instant }
#[derive(Default)]
pub struct Gateway {
    session:Session,
    grants:BTreeMap<(String,String),Grant>,
}
impl Gateway {
    pub(crate) fn accepted_count(&self) -> usize { self.session.accepted_count() }
    /// Keep original quota and monotonic grant expiry while staging a transaction.
    pub(crate) fn staged_copy(&self) -> Self {
        Self { session: self.session.staged_copy(), grants: self.grants.clone() }
    }
    /// Restore trusted session metadata only. All admission grants must be reissued.
    pub fn restore_trusted(checkpoint: &[u8]) -> Result<Self, &'static str> {
        Ok(Self { session: Session::restore_trusted(checkpoint)?, grants: BTreeMap::new() })
    }
    pub fn checkpoint(&self) -> Vec<u8> { self.session.checkpoint() }
    pub fn grant(&mut self,sender:String,recipient:String,tasks:u32)->Result<(),&'static str>{
        self.grant_for(sender, recipient, tasks, DEFAULT_GRANT_TTL)
    }
    pub fn grant_for(&mut self, sender:String, recipient:String, tasks:u32, ttl:Duration)->Result<(),&'static str>{
        self.grant_at(sender, recipient, tasks, ttl, Instant::now())
    }
    fn grant_at(&mut self, sender:String, recipient:String, tasks:u32, ttl:Duration, now:Instant)->Result<(),&'static str>{
        if ttl.is_zero() || ttl > MAX_GRANT_TTL { return Err("invalid grant lifetime"); }
        let expires_at = now.checked_add(ttl).ok_or("grant lifetime overflow")?;
        if !crate::message::identifier(&sender)||!crate::message::identifier(&recipient)||tasks==0||tasks>4096{return Err("invalid grant");}
        self.grants.retain(|_, grant| now < grant.expires_at);
        let key=(sender,recipient);
        if !self.grants.contains_key(&key)&&self.grants.len()>=4096{return Err("grant capacity");}
        self.grants.insert(key,Grant { remaining: tasks, expires_at });Ok(())
    }
    /// Revokes future task admissions; existing tasks retain their lifecycle.
    pub fn revoke(&mut self,sender:&str,recipient:&str)->bool{
        self.grants.remove(&(sender.to_owned(),recipient.to_owned())).is_some()
    }
    pub fn accept(&mut self,principal:&str,m:&Envelope)->Result<(),&'static str>{
        self.accept_at(principal, m, Instant::now())
    }
    fn accept_at(&mut self, principal:&str,m:&Envelope,now:Instant)->Result<(),&'static str>{
        m.validate()?;
        if principal!=m.sender{return Err("principal mismatch");}
        if m.kind==Kind::Task{
            let remaining=self.grants.get_mut(&(m.sender.clone(),m.recipient.clone())).ok_or("no task grant")?;
            if now >= remaining.expires_at { return Err("task grant expired"); }
            if remaining.remaining==0{return Err("task quota exhausted");}
            self.session.accept(principal,m)?;
            remaining.remaining-=1;Ok(())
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

#[test]
fn expiry_is_fail_closed_and_renewal_is_explicit() {
    let now = Instant::now();
    let ttl = Duration::from_secs(10);
    let mut g = Gateway::default();
    let mut m = Envelope { version:1,id:"t".into(),sender:"a".into(),recipient:"b".into(),correlation:None,kind:Kind::Task,payload:vec![] };
    assert!(g.grant_at("a".into(),"b".into(),2,Duration::ZERO,now).is_err());
    assert!(g.grant_at("a".into(),"b".into(),2,MAX_GRANT_TTL + ttl,now).is_err());
    g.grant_at("a".into(),"b".into(),2,ttl,now).unwrap();
    assert!(g.accept_at("a",&m,now + ttl - Duration::from_nanos(1)).is_ok());
    m.id="t2".into();
    assert_eq!(g.accept_at("a",&m,now + ttl),Err("task grant expired"));
    assert!(g.state("t2").is_none());
    // Existing tasks can finish even after the admission grant expires.
    m.id="r".into(); m.kind=Kind::Result; m.correlation=Some("t".into());
    std::mem::swap(&mut m.sender,&mut m.recipient);
    assert!(g.accept_at("b",&m,now + ttl).is_ok());
    g.grant_at("a".into(),"b".into(),1,ttl,now+ttl).unwrap();
    m.id="t2".into(); m.kind=Kind::Task; m.correlation=None;
    std::mem::swap(&mut m.sender,&mut m.recipient);
    assert!(g.accept_at("a",&m,now+ttl).is_ok());
}
