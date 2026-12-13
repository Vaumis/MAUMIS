//! Experimental admission requiring a separately trusted anchor backend.
//! No cryptographic backend or production monotonic store is provided here.
use crate::{
    generation_gateway::{GenerationError, GenerationGateway, PublishedAdmission, MAX_GENERATION},
    message::Envelope, session::{State, MAX_CHECKPOINT}, stored_gateway::AdmissionError,
    typed_gateway::TypedGateway,
};
use std::{fmt, io, path::Path, time::Duration};

/// Exact canonical metadata; contains agent identifiers. Protect confidentiality.
/// No Debug implementation to avoid accidental logging.
#[derive(Clone, PartialEq, Eq)]
pub struct AnchorRecord {
    pub generation: u16,
    pub checkpoint: Vec<u8>,
}
impl AnchorRecord {
    pub fn genesis() -> Self { Self { generation: 0, checkpoint: TypedGateway::default().checkpoint() } }
    fn bounded(&self) -> bool { self.generation <= MAX_GENERATION && self.checkpoint.len() <= MAX_CHECKPOINT }
}

/// Host-provisioned, authenticated, separate rollback domain bound to ONE tenant/session.
/// The backend MUST bound returned data, read the authoritative current record, and
/// atomically/durably compare the entire expected record and advance by exactly one.
/// Ok means durably committed; any Err may be ambiguous. No fallback or blind retry.
/// This trait alone cannot enforce the security properties of its implementation.
pub trait TrustedAnchor {
    fn read_current(&mut self) -> io::Result<AnchorRecord>;
    fn compare_and_advance(&mut self, expected: &AnchorRecord, next: &AnchorRecord) -> io::Result<()>;
}

#[derive(Debug)]
pub enum AnchoredError {
    Local(io::Error),
    Anchor(io::Error),
    Mismatch,
    Admission(GenerationError),
    Halted,
}
impl fmt::Display for AnchoredError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Local(e) => write!(f, "local checkpoint verification failed: {e}"),
            Self::Anchor(e) => write!(f, "trusted anchor operation failed: {e}"),
            Self::Mismatch => f.write_str("trusted anchor/checkpoint mismatch"),
            Self::Admission(e) => write!(f, "{e}"),
            Self::Halted => f.write_str("trusted anchor reconciliation required"),
        }
    }
}
impl std::error::Error for AnchoredError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Local(e) | Self::Anchor(e) => Some(e),
            Self::Admission(e) => Some(e),
            _ => None,
        }
    }
}

/// No Clone or lower-level mutable gateway/anchor access.
/// Successful return requires local publication plus anchor CAS and readback.
pub struct AnchoredGateway<A: TrustedAnchor> {
    inner: GenerationGateway,
    anchor: A,
    blocked: bool,
}
impl<A: TrustedAnchor> AnchoredGateway<A> {
    /// Host must independently authorize creation; backend must already have genesis.
    pub fn start_empty(dir: &Path, anchor: A) -> Result<Self, AnchoredError> {
        Self::open(dir, anchor, true)
    }
    /// Existing session only; never auto-initialize or infer the latest generation.
    pub fn restore(dir: &Path, anchor: A) -> Result<Self, AnchoredError> {
        Self::open(dir, anchor, false)
    }
    fn open(dir: &Path, mut anchor: A, new: bool) -> Result<Self, AnchoredError> {
        let record = anchor.read_current().map_err(AnchoredError::Anchor)?;
        if !record.bounded() || (new && record != AnchorRecord::genesis()) || (!new && record.generation == 0) {
            return Err(AnchoredError::Mismatch);
        }
        let inner = if new { GenerationGateway::start_empty(dir) }
            else { GenerationGateway::restore_expected(dir, record.generation) }
            .map_err(AnchoredError::Local)?;
        let bytes = inner.verified_checkpoint().map_err(AnchoredError::Local)?;
        if bytes != record.checkpoint { return Err(AnchoredError::Mismatch); }
        Ok(Self { inner, anchor, blocked: false })
    }

    pub fn is_halted(&self) -> bool { self.blocked || self.inner.is_halted() }
    fn ensure_active(&self) -> Result<(), AdmissionError> {
        if self.is_halted() { Err(AdmissionError::Halted) } else { Ok(()) }
    }
    pub fn generation(&self) -> Result<u16, AdmissionError> {
        self.ensure_active()?;
        self.inner.generation()
    }
    pub fn state(&self, id: &str) -> Result<Option<State>, AdmissionError> {
        self.ensure_active()?;
        self.inner.state(id)
    }
    pub fn grant(&mut self, sender: String, recipient: String, tasks: u32) -> Result<(), AdmissionError> {
        self.ensure_active()?;
        self.inner.grant(sender, recipient, tasks)
    }
    pub fn grant_for(&mut self, sender: String, recipient: String, tasks: u32, ttl: Duration) -> Result<(), AdmissionError> {
        self.ensure_active()?;
        self.inner.grant_for(sender, recipient, tasks, ttl)
    }
    pub fn revoke(&mut self, sender: &str, recipient: &str) -> Result<bool, AdmissionError> {
        self.ensure_active()?;
        self.inner.revoke(sender, recipient)
    }

    fn verify_current(&mut self) -> Result<AnchorRecord, AnchoredError> {
        let generation = self.inner.generation().map_err(|e| AnchoredError::Admission(GenerationError::Admission(e)))?;
        let checkpoint = self.inner.verified_checkpoint().map_err(AnchoredError::Local)?;
        let record = self.anchor.read_current().map_err(AnchoredError::Anchor)?;
        if !record.bounded() || record.generation != generation || record.checkpoint != checkpoint {
            return Err(AnchoredError::Mismatch);
        }
        Ok(record)
    }

    /// Caller must use this result (not lower-level publication) as acknowledgement gate.
    /// No automatic reconciliation after local/anchor disagreement or uncertain CAS.
    pub fn accept(&mut self, principal: &str, envelope: &Envelope) -> Result<PublishedAdmission, AnchoredError> {
        if self.is_halted() { return Err(AnchoredError::Halted); }
        let previous = match self.verify_current() {
            Ok(record) => record,
            Err(e) => { self.blocked = true; return Err(e); }
        };
        let publication = self.inner.accept(principal, envelope).map_err(AnchoredError::Admission)?;
        // Local publication already occurred. Any subsequent failure must block all
        // access to avoid acknowledging or continuing from an uncertain generation.
        let anchored = (|| -> Result<(), AnchoredError> {
            let next = AnchorRecord {
                generation: publication.generation,
                checkpoint: self.inner.verified_checkpoint().map_err(AnchoredError::Local)?,
            };
            if !next.bounded() || previous.generation.checked_add(1) != Some(next.generation) {
                return Err(AnchoredError::Mismatch);
            }
            self.anchor.compare_and_advance(&previous, &next).map_err(AnchoredError::Anchor)?;
            let readback = self.anchor.read_current().map_err(AnchoredError::Anchor)?;
            if !readback.bounded() || readback != next { return Err(AnchoredError::Mismatch); }
            Ok(())
        })();
        if let Err(e) = anchored { self.blocked = true; return Err(e); }
        Ok(publication)
    }
}
