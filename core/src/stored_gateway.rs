//! Experimental single-writer admission coupled to immutable snapshot publication.
//! The host still owns trusted generation selection, identity and recovery.
use crate::{
    checkpoint_storage::{load_trusted, save_new, PublishError},
    message::Envelope,
    semantic::Payload,
    session::State,
    typed_gateway::TypedGateway,
};
use std::{fmt, io, path::Path, time::Duration};

#[derive(Debug)]
pub enum AdmissionError {
    Rejected(&'static str),
    Storage(PublishError),
    /// The last publication had an uncertain outcome; reconciliation is mandatory.
    Halted,
}
impl fmt::Display for AdmissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rejected(e) => write!(f, "admission rejected: {e}"),
            Self::Storage(e) => write!(f, "{e}"),
            Self::Halted => f.write_str("checkpoint reconciliation required"),
        }
    }
}
impl std::error::Error for AdmissionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self { Self::Storage(e) => Some(e), _ => None }
    }
}

/// One host-owned session. Not Clone: callers must not fork admission authority.
/// This API never exposes the underlying mutable in-memory gateway.
#[derive(Default)]
pub struct StoredGateway {
    inner: TypedGateway,
    halted: bool,
}
impl StoredGateway {
    pub(crate) fn accepted_count(&self) -> usize { self.inner.accepted_count() }
    pub(crate) fn checkpoint_bytes(&self) -> Result<Vec<u8>, AdmissionError> {
        self.ensure_active()?;
        Ok(self.inner.checkpoint())
    }
    /// Start fresh ONLY if the host verified there is no existing session.
    pub fn new() -> Self { Self::default() }

    /// Restore only an independently verified current checkpoint.
    /// Reissuing grants and reconciling uncertain publications are host responsibilities.
    pub fn restore_trusted(path: &Path) -> io::Result<Self> {
        Ok(Self { inner: load_trusted(path)?, halted: false })
    }

    pub fn is_halted(&self) -> bool { self.halted }

    fn ensure_active(&self) -> Result<(), AdmissionError> {
        if self.halted { Err(AdmissionError::Halted) } else { Ok(()) }
    }

    /// Host-issued ephemeral grant; never serialized into the checkpoint.
    pub fn grant(&mut self, sender: String, recipient: String, tasks: u32) -> Result<(), AdmissionError> {
        self.ensure_active()?;
        self.inner.grant(sender, recipient, tasks).map_err(AdmissionError::Rejected)
    }

    pub fn grant_for(&mut self, sender: String, recipient: String, tasks: u32, ttl: Duration) -> Result<(), AdmissionError> {
        self.ensure_active()?;
        self.inner.grant_for(sender, recipient, tasks, ttl).map_err(AdmissionError::Rejected)
    }

    pub fn revoke(&mut self, sender: &str, recipient: &str) -> Result<bool, AdmissionError> {
        self.ensure_active()?;
        Ok(self.inner.revoke(sender, recipient))
    }

    /// State is not authoritative while publication is uncertain.
    pub fn state(&self, id: &str) -> Result<Option<State>, AdmissionError> {
        self.ensure_active()?;
        Ok(self.inner.state(id))
    }

    /// Accept a typed message and publish its resulting session metadata under a
    /// new host-selected checkpoint path before exposing success. The caller must
    /// authenticate principal, serialize access across processes and never derive
    /// the destination path from an untrusted message.
    pub fn accept_and_save(&mut self, path: &Path, principal: &str, envelope: &Envelope) -> Result<Payload, AdmissionError> {
        self.admit_with(principal, envelope, |staged| save_new(path, staged))
    }

    fn admit_with<F>(&mut self, principal: &str, envelope: &Envelope, publish: F) -> Result<Payload, AdmissionError>
    where F: FnOnce(&TypedGateway) -> Result<(), PublishError> {
        self.ensure_active()?;
        let mut staged = self.inner.staged_copy();
        let payload = staged.accept(principal, envelope).map_err(AdmissionError::Rejected)?;
        match publish(&staged) {
            Ok(()) => {
                self.inner = staged;
                Ok(payload)
            }
            Err(error @ PublishError::BeforePublish(_)) => {
                // The original replay set, state and quota remain intact.
                Err(AdmissionError::Storage(error))
            }
            Err(error @ PublishError::PublishedButUncertain(_)) => {
                // No acknowledgement and no further admission or policy mutation.
                self.halted = true;
                Err(AdmissionError::Storage(error))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{message::Kind, semantic::Budget, typed};

    fn task(id: &str) -> Envelope {
        Envelope { version: 1, id: id.into(), sender: "a".into(), recipient: "b".into(),
            correlation: None, kind: Kind::Task,
            payload: typed::encode(&Payload::Task { objective: "review".into(),
                constraints: vec![], budget: Budget { max_tokens: 1, max_millis: 10 } }).unwrap() }
    }

    #[test]
    fn uncertain_publication_halts_and_never_acknowledges() {
        let mut g = StoredGateway::new();
        g.grant("a".into(), "b".into(), 2).unwrap();
        let e = g.admit_with("a", &task("t"), |staged| {
            assert_eq!(staged.state("t"), Some(State::Pending));
            Err(PublishError::PublishedButUncertain(io::Error::other("injected after-link error")))
        });
        assert!(matches!(e, Err(AdmissionError::Storage(PublishError::PublishedButUncertain(_)))));
        assert!(g.is_halted());
        assert!(matches!(g.state("t"), Err(AdmissionError::Halted)));
        assert!(matches!(g.grant("a".into(), "b".into(), 1), Err(AdmissionError::Halted)));
        assert!(matches!(g.revoke("a", "b"), Err(AdmissionError::Halted)));
        assert!(matches!(g.admit_with("a", &task("next"), |_| panic!("must not publish")), Err(AdmissionError::Halted)));
    }

    #[test]
    fn rejected_admission_never_calls_storage() {
        let mut g = StoredGateway::new();
        assert!(matches!(g.admit_with("a", &task("t"), |_| panic!("must not publish")), Err(AdmissionError::Rejected("no task grant"))));
        assert!(!g.is_halted());
        assert_eq!(g.state("t").unwrap(), None);
    }
}
