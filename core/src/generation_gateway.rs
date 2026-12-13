//! Experimental consecutive local checkpoint generations.
//! Requires an independently trusted expected generation and a private single-writer directory.
use crate::{checkpoint_storage::load_trusted, message::Envelope, semantic::Payload, session::State, stored_gateway::{AdmissionError, StoredGateway}};
use std::{fmt, fs, io, path::{Path, PathBuf}, time::Duration};

pub const MAX_GENERATION: u16 = 4096;
fn invalid(message: &'static str) -> io::Error { io::Error::new(io::ErrorKind::InvalidData, message) }
fn name(generation: u16) -> String { format!("checkpoint-{generation:04}.mmsc") }

/// Refuse gaps, extra generations, staging remnants, unrelated entries and non-files.
/// This is structural consistency, not cryptographic authentication.
fn validate_inventory(dir: &Path, expected: u16) -> io::Result<()> {
    if expected > MAX_GENERATION { return Err(invalid("generation limit")); }
    if !fs::symlink_metadata(dir)?.is_dir() { return Err(invalid("checkpoint directory required")); }
    let mut seen = [false; MAX_GENERATION as usize + 1];
    let mut count = 0u16;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if count >= expected || !entry.file_type()?.is_file() {
            return Err(invalid("unexpected checkpoint entry"));
        }
        let filename = entry.file_name();
        let digits = filename.to_str().and_then(|s| s.strip_prefix("checkpoint-"))
            .and_then(|s| s.strip_suffix(".mmsc"))
            .ok_or_else(|| invalid("unexpected checkpoint filename"))?;
        if digits.len() != 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid("invalid generation filename"));
        }
        let n: u16 = digits.parse().map_err(|_| invalid("invalid generation number"))?;
        if n == 0 || n > expected || seen[n as usize] {
            return Err(invalid("unexpected checkpoint generation"));
        }
        seen[n as usize] = true;
        count += 1;
    }
    if count != expected { return Err(invalid("missing checkpoint generation")); }
    Ok(())
}

#[derive(Debug)]
pub enum GenerationError {
    Inventory(io::Error),
    Admission(AdmissionError),
    Exhausted,
}
impl fmt::Display for GenerationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Inventory(e) => write!(f, "checkpoint inventory inconsistent: {e}"),
            Self::Admission(e) => write!(f, "{e}"),
            Self::Exhausted => f.write_str("checkpoint generation exhausted"),
        }
    }
}
impl std::error::Error for GenerationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Inventory(e) => Some(e),
            Self::Admission(e) => Some(e),
            Self::Exhausted => None,
        }
    }
}

/// Host must advance its independent trusted generation before external acknowledgement.
#[derive(Debug)]
pub struct PublishedAdmission {
    pub generation: u16,
    pub payload: Payload,
}

/// One writer; no Clone or exposed mutable StoredGateway.
pub struct GenerationGateway {
    dir: PathBuf,
    generation: u16,
    inner: StoredGateway,
    blocked: bool,
}
impl GenerationGateway {
    /// Only for a host-authorized new session with an empty, dedicated directory.
    pub fn start_empty(dir: &Path) -> io::Result<Self> {
        validate_inventory(dir, 0)?;
        Ok(Self { dir: dir.to_owned(), generation: 0, inner: StoredGateway::new(), blocked: false })
    }

    /// Restore precisely the independently trusted expected generation (never infer newest).
    /// Host must verify checkpoint origin, integrity, freshness and tenant identity.
    pub fn restore_expected(dir: &Path, expected: u16) -> io::Result<Self> {
        if expected == 0 { return Err(invalid("use start_empty only for authorized new sessions")); }
        validate_inventory(dir, expected)?;
        let inner = StoredGateway::restore_trusted(&dir.join(name(expected)))?;
        if inner.accepted_count() != usize::from(expected) {
            return Err(invalid("checkpoint generation/count mismatch"));
        }
        Ok(Self { dir: dir.to_owned(), generation: expected, inner, blocked: false })
    }

    /// Verify live inventory and exact current disk bytes against committed memory.
    pub(crate) fn verified_checkpoint(&self) -> io::Result<Vec<u8>> {
        let bytes = self.inner.checkpoint_bytes().map_err(io::Error::other)?;
        if self.is_halted() { return Err(invalid("checkpoint reconciliation required")); }
        validate_inventory(&self.dir, self.generation)?;
        if self.generation != 0 {
            let on_disk = load_trusted(&self.dir.join(name(self.generation)))?.checkpoint();
            if on_disk != bytes { return Err(invalid("current checkpoint does not match memory")); }
        }
        Ok(bytes)
    }

    pub fn is_halted(&self) -> bool { self.blocked || self.inner.is_halted() }

    fn ensure_active(&self) -> Result<(), AdmissionError> {
        if self.is_halted() { Err(AdmissionError::Halted) } else { Ok(()) }
    }
    pub fn generation(&self) -> Result<u16, AdmissionError> {
        self.ensure_active()?;
        Ok(self.generation)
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

    /// File paths are derived from host session directory and internal sequence only.
    /// A failed inventory check halts this instance; only independent host reconciliation
    /// and reopening are permitted. The directory must remain exclusively controlled.
    pub fn accept(&mut self, principal: &str, envelope: &Envelope) -> Result<PublishedAdmission, GenerationError> {
        self.ensure_active().map_err(GenerationError::Admission)?;
        if let Err(e) = validate_inventory(&self.dir, self.generation) {
            self.blocked = true;
            return Err(GenerationError::Inventory(e));
        }
        if self.generation == MAX_GENERATION { return Err(GenerationError::Exhausted); }
        let next = self.generation + 1;
        let payload = self.inner.accept_and_save(&self.dir.join(name(next)), principal, envelope)
            .map_err(GenerationError::Admission)?;
        self.generation = next;
        Ok(PublishedAdmission { generation: next, payload })
    }
}
