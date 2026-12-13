//! Experimental filesystem reference anchor. NOT a cryptographic or independent
//! trust domain by itself. Host must provision a private, separate rollback domain.
use crate::{
    anchored_gateway::{AnchorRecord, TrustedAnchor},
    checkpoint_storage::{load_trusted, publish_bytes},
    generation_gateway::MAX_GENERATION,
    session::MAX_CHECKPOINT,
    typed_gateway::TypedGateway,
};
use std::{fs, io, path::{Path, PathBuf}};

fn invalid(message: &'static str) -> io::Error { io::Error::new(io::ErrorKind::InvalidData, message) }
fn name(generation: u16) -> String { format!("anchor-{generation:04}.mmsc") }

fn checked_dir(dir: &Path) -> io::Result<PathBuf> {
    if !fs::symlink_metadata(dir)?.is_dir() { return Err(invalid("anchor directory required")); }
    fs::canonicalize(dir)
}

/// Derive head only within the independently protected anchor domain, not local
/// checkpoint directory. Missing interior generations or any stage/extra fail closed.
fn head(dir: &Path) -> io::Result<u16> {
    if !fs::symlink_metadata(dir)?.is_dir() { return Err(invalid("anchor directory required")); }
    let mut seen = [false; MAX_GENERATION as usize + 1];
    let mut count = 0usize;
    let mut highest = 0u16;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if count >= seen.len() || !entry.file_type()?.is_file() {
            return Err(invalid("unexpected anchor entry"));
        }
        let filename = entry.file_name();
        let digits = filename.to_str().and_then(|s| s.strip_prefix("anchor-"))
            .and_then(|s| s.strip_suffix(".mmsc"))
            .ok_or_else(|| invalid("unexpected anchor filename"))?;
        if digits.len() != 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid("invalid anchor filename"));
        }
        let n: u16 = digits.parse().map_err(|_| invalid("invalid anchor generation"))?;
        if n > MAX_GENERATION || seen[n as usize] { return Err(invalid("anchor generation limit or duplicate")); }
        seen[n as usize] = true;
        highest = highest.max(n);
        count += 1;
    }
    if !seen[0] || count != usize::from(highest) + 1 {
        return Err(invalid("missing anchor generation"));
    }
    Ok(highest)
}

fn validate_record(record: &AnchorRecord) -> io::Result<()> {
    if record.generation > MAX_GENERATION || record.checkpoint.len() > MAX_CHECKPOINT {
        return Err(invalid("anchor record limit"));
    }
    let parsed = TypedGateway::restore_trusted(&record.checkpoint).map_err(invalid)?;
    if parsed.accepted_count() != usize::from(record.generation) || parsed.checkpoint() != record.checkpoint {
        return Err(invalid("anchor checkpoint generation or canonical mismatch"));
    }
    Ok(())
}

/// Reference backend for a host-controlled, pre-existing directory with hard-link
/// support. Each instance is scoped to that directory. Not Clone; provision/open
/// must be authorized externally. File permissions and path isolation remain the
/// host's responsibility; using the same filesystem does not imply separate trust.
pub struct FileAnchor { dir: PathBuf }
impl FileAnchor {
    /// Create canonical genesis only in an empty directory for a new session.
    /// Never overwrite an existing record or auto-create on open.
    pub fn provision_empty(dir: &Path) -> io::Result<Self> {
        let dir = checked_dir(dir)?;
        if fs::read_dir(&dir)?.next().transpose()?.is_some() {
            return Err(invalid("anchor directory is not empty"));
        }
        let genesis = AnchorRecord::genesis();
        publish_bytes(&dir.join(name(0)), &genesis.checkpoint).map_err(io::Error::other)?;
        Self::open(&dir)
    }

    /// Open existing anchor. Genesis and all generation names must exist.
    pub fn open(dir: &Path) -> io::Result<Self> {
        let mut anchor = Self { dir: checked_dir(dir)? };
        anchor.read_current()?;
        Ok(anchor)
    }
}
impl TrustedAnchor for FileAnchor {
    fn read_current(&mut self) -> io::Result<AnchorRecord> {
        let generation = head(&self.dir)?;
        let gateway = load_trusted(&self.dir.join(name(generation)))?;
        let record = AnchorRecord { generation, checkpoint: gateway.checkpoint() };
        validate_record(&record)?;
        Ok(record)
    }

    fn compare_and_advance(&mut self, expected: &AnchorRecord, next: &AnchorRecord) -> io::Result<()> {
        validate_record(expected)?;
        validate_record(next)?;
        if expected.generation.checked_add(1) != Some(next.generation) {
            return Err(invalid("anchor must advance exactly one generation"));
        }
        let current = self.read_current()?;
        if &current != expected { return Err(invalid("anchor compare-and-advance conflict")); }
        // No replacement and a fixed staging name prevent both competing writers
        // successfully publishing the same next generation under trusted FS semantics.
        // Any error is treated as ambiguous by the anchored gateway.
        publish_bytes(&self.dir.join(name(next.generation)), &next.checkpoint).map_err(io::Error::other)?;
        if self.read_current()? != *next { return Err(invalid("anchor post-publication mismatch")); }
        Ok(())
    }
}
