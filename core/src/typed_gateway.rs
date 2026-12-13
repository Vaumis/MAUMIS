//! Strict experimental profile. Legacy Gateway is not a typed admission boundary.
use crate::{message::Envelope, policy::Gateway, semantic::Payload, session::State, typed};
#[derive(Default)]
pub struct TypedGateway { inner: Gateway }
impl TypedGateway {
    pub(crate) fn accepted_count(&self) -> usize { self.inner.accepted_count() }
    /// Private to the crate: used only to stage an admission before publication.
    pub(crate) fn staged_copy(&self) -> Self {
        Self { inner: self.inner.staged_copy() }
    }
    /// Restore trusted session metadata only. Host must authenticate the checkpoint and prevent rollback.
    pub fn restore_trusted(checkpoint: &[u8]) -> Result<Self, &'static str> {
        Ok(Self { inner: Gateway::restore_trusted(checkpoint)? })
    }
    pub fn checkpoint(&self) -> Vec<u8> { self.inner.checkpoint() }
    pub fn grant(&mut self, sender: String, recipient: String, tasks: u32) -> Result<(), &'static str> {
        self.inner.grant(sender, recipient, tasks)
    }
    /// Only the trusted host may issue admission grants.
    pub fn grant_for(&mut self, sender: String, recipient: String, tasks: u32, ttl: std::time::Duration) -> Result<(), &'static str> {
        self.inner.grant_for(sender, recipient, tasks, ttl)
    }
    pub fn revoke(&mut self, sender: &str, recipient: &str) -> bool { self.inner.revoke(sender, recipient) }
    pub fn accept(&mut self, principal: &str, envelope: &Envelope) -> Result<Payload, &'static str> {
        if principal != envelope.sender { return Err("principal mismatch"); }
        let payload = typed::validate_envelope(envelope)?;
        self.inner.accept(principal, envelope)?;
        Ok(payload)
    }
    pub fn state(&self, id: &str) -> Option<State> { self.inner.state(id) }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{message::Kind, semantic::Budget};
    #[test]
    fn invalid_payload_does_not_consume_quota_or_id() {
        let mut g = TypedGateway::default();
        g.grant("a".into(), "b".into(), 1).unwrap();
        let mut m = Envelope { version: 1, id: "t".into(), sender: "a".into(), recipient: "b".into(), correlation: None, kind: Kind::Task, payload: vec![] };
        assert!(g.accept("a", &m).is_err());
        assert!(g.state("t").is_none());
        m.payload = typed::encode(&Payload::Task { objective: "review".into(), constraints: vec![], budget: Budget { max_tokens: 10, max_millis: 100 } }).unwrap();
        assert!(g.accept("b", &m).is_err());
        assert!(g.accept("a", &m).is_ok());
        assert!(g.accept("a", &m).is_err());
        m.id = "other".into();
        assert!(g.accept("a", &m).is_err());
        m.id = "r".into(); m.kind = Kind::Result; m.correlation = Some("t".into());
        std::mem::swap(&mut m.sender, &mut m.recipient);
        assert!(g.accept("b", &m).is_err());
        m.payload = typed::encode(&Payload::Result { summary: "done".into(), evidence: vec![] }).unwrap();
        assert!(g.accept("b", &m).is_ok());
        assert_eq!(g.state("t"), Some(State::Completed));
    }
}
