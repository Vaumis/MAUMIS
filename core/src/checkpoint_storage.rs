//! Experimental immutable checkpoint files for a trusted, single-host directory.
//! No authentication, rollback protection, automatic generation selection or atomic admission.
use crate::{session::MAX_CHECKPOINT, typed_gateway::TypedGateway};
use std::{fmt, fs::{self, File, OpenOptions}, io::{self, Read, Write}, path::{Path, PathBuf}};

/// A failed publication must never be treated as a successful durable admission.
#[derive(Debug)]
pub enum PublishError {
    /// This operation did not link a new destination. A staging file may remain.
    BeforePublish(io::Error),
    /// The destination was linked, but cleanup or directory synchronization failed.
    /// Stop and reconcile the trusted store; do not retry under a different filename.
    PublishedButUncertain(io::Error),
}
impl fmt::Display for PublishError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BeforePublish(e) => write!(f, "checkpoint not published: {e}"),
            Self::PublishedButUncertain(e) => write!(f, "checkpoint publication uncertain: {e}"),
        }
    }
}
impl std::error::Error for PublishError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::BeforePublish(e) | Self::PublishedButUncertain(e) => Some(e),
        }
    }
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
fn staging_path(path: &Path) -> io::Result<PathBuf> {
    let name = path.file_name().ok_or_else(|| invalid("checkpoint filename required"))?;
    let mut stage = name.to_os_string();
    stage.push(".maumis-stage");
    Ok(path.with_file_name(stage))
}

#[cfg(unix)]
fn sync_parent(path: &Path) -> io::Result<()> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    File::open(parent)?.sync_all()
}
#[cfg(not(unix))]
fn sync_parent(_path: &Path) -> io::Result<()> {
    // std provides no portable directory fsync. No power-loss durability claim.
    Ok(())
}

/// Publish a complete snapshot under a new host-selected filename (never replace).
/// Requires a private, pre-existing directory, one trusted writer, and hard-link support.
/// No path, permission, or generation may be selected by an untrusted peer.
pub fn save_new(path: &Path, gateway: &TypedGateway) -> Result<(), PublishError> {
    publish_bytes(path, &gateway.checkpoint())
}

/// Shared internal non-replacing publication primitive; callers validate semantics.
pub(crate) fn publish_bytes(path: &Path, bytes: &[u8]) -> Result<(), PublishError> {
    let stage = staging_path(path).map_err(PublishError::BeforePublish)?;
    if bytes.len() > MAX_CHECKPOINT {
        return Err(PublishError::BeforePublish(invalid("checkpoint size")));
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    // create_new also refuses an existing staging symlink or orphan.
    let mut file = options.open(&stage).map_err(PublishError::BeforePublish)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = written {
        let _ = fs::remove_file(&stage);
        return Err(PublishError::BeforePublish(e));
    }
    // Same-directory hard link publishes already-written bytes without overwriting
    // an existing snapshot. Do not fall back to a replacing rename.
    if let Err(e) = fs::hard_link(&stage, path) {
        let _ = fs::remove_file(&stage);
        return Err(PublishError::BeforePublish(e));
    }
    fs::remove_file(&stage).map_err(PublishError::PublishedButUncertain)?;
    sync_parent(path).map_err(PublishError::PublishedButUncertain)?;
    Ok(())
}

/// Restore ONLY a checkpoint whose origin, freshness, integrity and tenant binding
/// the trusted host verified. Never auto-select a previous snapshot after failure.
pub fn load_trusted(path: &Path) -> io::Result<TypedGateway> {
    // Reject obvious non-regular files; host must prevent path races and symlinks
    // in parent directories. This is not a hostile-filesystem security boundary.
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.len() > MAX_CHECKPOINT as u64 {
        return Err(invalid("checkpoint file type or size"));
    }
    let file = File::open(path)?;
    let mut bytes = Vec::new();
    file.take(MAX_CHECKPOINT as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_CHECKPOINT { return Err(invalid("checkpoint size")); }
    TypedGateway::restore_trusted(&bytes).map_err(invalid)
}
