//! In-memory session state. Caller must authenticate the transport principal.
use crate::message::{Envelope,Kind};
use std::collections::{BTreeMap,BTreeSet};
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum State { Pending, Completed, Cancelled, Failed }
#[derive(Clone)]
struct Task { sender:String, recipient:String, state:State }
#[derive(Default)]
pub struct Session { seen:BTreeSet<String>, tasks:BTreeMap<String,Task> }
impl Session {
    pub(crate) fn accepted_count(&self) -> usize { self.seen.len() }
    /// Internal staging copy; never expose a second admission authority.
    pub(crate) fn staged_copy(&self) -> Self {
        Self { seen: self.seen.clone(), tasks: self.tasks.clone() }
    }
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

// Checkpoints contain identities and replay metadata, not payloads or grants.
// Restore ONLY host-authenticated, rollback-protected bytes from trusted storage.
const CHECKPOINT_MAGIC: &[u8; 5] = b"MMSC\x01";
pub(crate) const MAX_CHECKPOINT: usize = 5 + 2 + 4096 * 129 + 2 + 4096 * (3 * 129 + 1);
fn checkpoint_take<'a>(input: &mut &'a [u8], n: usize) -> Result<&'a [u8], &'static str> {
    if n > input.len() { return Err("truncated checkpoint"); }
    let (a,b) = input.split_at(n); *input = b; Ok(a)
}
fn checkpoint_count(input: &mut &[u8]) -> Result<usize, &'static str> {
    let n = u16::from_be_bytes(checkpoint_take(input,2)?.try_into().map_err(|_| "count")?) as usize;
    if n > 4096 { return Err("checkpoint capacity"); }
    Ok(n)
}
fn checkpoint_id(input: &mut &[u8]) -> Result<String, &'static str> {
    let n = checkpoint_take(input,1)?[0] as usize;
    if n == 0 || n > 128 { return Err("checkpoint identifier length"); }
    let s = std::str::from_utf8(checkpoint_take(input,n)?).map_err(|_| "checkpoint UTF8")?;
    if !crate::message::identifier(s) { return Err("checkpoint identifier"); }
    Ok(s.to_owned())
}
fn checkpoint_put_id(out: &mut Vec<u8>, id: &str) {
    out.push(id.len() as u8); out.extend_from_slice(id.as_bytes());
}
impl Session {
    /// Deterministic, versioned process state. Does not authenticate or encrypt bytes.
    pub fn checkpoint(&self) -> Vec<u8> {
        let mut out = CHECKPOINT_MAGIC.to_vec();
        out.extend_from_slice(&(self.seen.len() as u16).to_be_bytes());
        for id in &self.seen { checkpoint_put_id(&mut out,id); }
        out.extend_from_slice(&(self.tasks.len() as u16).to_be_bytes());
        for (id, task) in &self.tasks {
            checkpoint_put_id(&mut out,id);
            checkpoint_put_id(&mut out,&task.sender);
            checkpoint_put_id(&mut out,&task.recipient);
            out.push(match task.state { State::Pending=>0, State::Completed=>1, State::Cancelled=>2, State::Failed=>3 });
        }
        out
    }
    /// Structural checks only. The caller must establish integrity, origin, freshness and tenant ownership.
    pub fn restore_trusted(mut input: &[u8]) -> Result<Self, &'static str> {
        if input.len() > MAX_CHECKPOINT { return Err("checkpoint size"); }
        if checkpoint_take(&mut input,5)? != CHECKPOINT_MAGIC { return Err("checkpoint version"); }
        let mut session = Self::default();
        for _ in 0..checkpoint_count(&mut input)? {
            let id = checkpoint_id(&mut input)?;
            if session.seen.last().is_some_and(|last| last >= &id) { return Err("noncanonical replay ids"); }
            session.seen.insert(id);
        }
        let count = checkpoint_count(&mut input)?;
        if count > session.seen.len() { return Err("checkpoint task count"); }
        for _ in 0..count {
            let id = checkpoint_id(&mut input)?;
            if !session.seen.contains(&id) { return Err("unknown checkpoint task"); }
            if session.tasks.last_key_value().is_some_and(|(last,_)| last >= &id) { return Err("noncanonical task ids"); }
            let sender = checkpoint_id(&mut input)?;
            let recipient = checkpoint_id(&mut input)?;
            let state = match checkpoint_take(&mut input,1)?[0] {
                0=>State::Pending, 1=>State::Completed, 2=>State::Cancelled, 3=>State::Failed,
                _=>return Err("checkpoint state"),
            };
            session.tasks.insert(id,Task { sender,recipient,state });
        }
        if !input.is_empty() { return Err("checkpoint trailing bytes"); }
        // Every terminal task required a distinct accepted non-task message.
        let terminal = session.tasks.values().filter(|t| t.state != State::Pending).count();
        if terminal > session.seen.len() - session.tasks.len() { return Err("checkpoint lifecycle count"); }
        Ok(session)
    }
}
#[cfg(test)]
mod checkpoint_tests {
    use super::*;
    #[test]
    fn restored_session_preserves_terminal_state_and_replay_ids() {
        let mut s = Session::default();
        let mut m = Envelope { version:1,id:"t".into(),sender:"a".into(),recipient:"b".into(),correlation:None,kind:Kind::Task,payload:vec![] };
        s.accept("a",&m).unwrap();
        m.id="r".into(); m.kind=Kind::Result; m.correlation=Some("t".into());
        std::mem::swap(&mut m.sender,&mut m.recipient);
        s.accept("b",&m).unwrap();
        let data = s.checkpoint();
        let mut restored = Session::restore_trusted(&data).unwrap();
        assert_eq!(restored.checkpoint(), data);
        assert_eq!(restored.state("t"),Some(State::Completed));
        assert_eq!(restored.accept("b",&m),Err("duplicate message"));
        m.id="r2".into();
        assert_eq!(restored.accept("b",&m),Err("task closed"));
        for n in 0..data.len() { assert!(Session::restore_trusted(&data[..n]).is_err()); }
        let mut extra=data.clone(); extra.push(0); assert!(Session::restore_trusted(&extra).is_err());
    }
    #[test]
    fn malformed_checkpoint_rejected() {
        assert!(Session::restore_trusted(b"MMSC\x01\x10\x01").is_err());
        assert!(Session::restore_trusted(b"MMSC\x01\x00\x02\x01a\x01a\x00\x00").is_err());
        assert!(Session::restore_trusted(b"MMSC\x01\x00\x01\x01a\x00\x01\x01b\x01a\x01b\x00").is_err());
        assert!(Session::restore_trusted(b"MMSC\x01\x00\x01\x01a\x00\x01\x01a\x01a\x01b\xff").is_err());
    }
}
