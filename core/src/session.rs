//! In-memory session state. Caller must authenticate the transport principal.
use crate::message::{Envelope,Kind};
use std::collections::{BTreeMap,BTreeSet};
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum State { Pending, Completed, Cancelled, Failed }
struct Task { sender:String, recipient:String, state:State }
#[derive(Default)]
pub struct Session { seen:BTreeSet<String>, tasks:BTreeMap<String,Task> }
impl Session {
    pub fn accept(&mut self,principal:&str,m:&Envelope)->Result<(),&'static str>{
        m.validate()?;
        if principal!=m.sender{return Err("principal mismatch");}
        if self.seen.contains(&m.id){return Err("duplicate message");}
        if self.seen.len()>=4096{return Err("session capacity");}
        if m.kind==Kind::Task{
            if m.correlation.is_some(){return Err("nested tasks unsupported");}
            self.tasks.insert(m.id.clone(),Task{sender:m.sender.clone(),recipient:m.recipient.clone(),state:State::Pending});
        }else{
            let task=self.tasks.get_mut(m.correlation.as_deref().ok_or("missing task")?).ok_or("unknown task")?;
            if task.state!=State::Pending{return Err("task closed");}
            let forward=m.sender==task.sender && m.recipient==task.recipient;
            let reverse=m.sender==task.recipient && m.recipient==task.sender;
            match m.kind{
                Kind::Cancel if forward=>task.state=State::Cancelled,
                Kind::Result if reverse=>task.state=State::Completed,
                Kind::Error if reverse=>task.state=State::Failed,
                Kind::Review|Kind::Clarification if forward||reverse=>{},
                _=>return Err("invalid task direction")
            }
        }
        self.seen.insert(m.id.clone());Ok(())
    }
    pub fn state(&self,id:&str)->Option<State>{self.tasks.get(id).map(|t|t.state)}
}
#[test]
fn lifecycle(){
    let mut s=Session::default();
    let mut m=Envelope{version:1,id:"t".into(),sender:"a".into(),recipient:"b".into(),correlation:None,kind:Kind::Task,payload:vec![]};
    assert!(s.accept("b",&m).is_err());assert!(s.accept("a",&m).is_ok());assert!(s.accept("a",&m).is_err());
    m.id="r".into();m.correlation=Some("t".into());m.kind=Kind::Result;
    assert!(s.accept("a",&m).is_err());std::mem::swap(&mut m.sender,&mut m.recipient);
    assert!(s.accept("b",&m).is_ok());assert_eq!(s.state("t"),Some(State::Completed));
    m.id="r2".into();assert!(s.accept("b",&m).is_err());
}
