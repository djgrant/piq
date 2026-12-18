use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// File times come from a clock that can be a few milliseconds behind the one
/// that programs read, so a new change can look slightly older than it is.
const CLOCK_LAG: Duration = Duration::from_millis(20);

/// Something a manifest depends on.
///
/// Inputs are data rather than code, so that they can be checked without
/// starting the generator's runtime.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Input {
    /// A file, or a directory whose entries matter. A relative path starts at
    /// the project root
    File { path: PathBuf },
    /// An environment variable
    Env { name: String },
}

impl Input {
    /// Describes the input's current state. Two equal results mean that the
    /// input has not changed.
    pub(crate) fn fingerprint(&self, root: &Path) -> String {
        match self {
            Self::File { path } => match modified(&root.join(path)) {
                Some((size, modified)) => {
                    let since = modified.duration_since(SystemTime::UNIX_EPOCH);
                    format!("{size}:{}", since.unwrap_or_default().as_nanos())
                }
                None => "absent".into(),
            },
            // Hashed because variables can hold secrets
            Self::Env { name } => match std::env::var_os(name) {
                Some(value) => format!("sha256:{}", hash(value.as_encoded_bytes())),
                None => "unset".into(),
            },
        }
    }

    /// Reports whether the input is a file that may have changed at or after a
    /// time.
    pub(crate) fn changed_since(&self, root: &Path, time: SystemTime) -> bool {
        match self {
            Self::File { path } => {
                modified(&root.join(path)).is_some_and(|(_, at)| at + CLOCK_LAG >= time)
            }
            Self::Env { .. } => false,
        }
    }
}

fn modified(path: &Path) -> Option<(u64, SystemTime)> {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.len(), metadata.modified().ok()?))
}

pub(crate) fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
