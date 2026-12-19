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
            // When a file is absent, only its directory shows that it was
            // deleted
            Self::File { path } => root
                .join(path)
                .ancestors()
                .find_map(last_change)
                .is_some_and(|at| at + CLOCK_LAG >= time),
            Self::Env { .. } => false,
        }
    }
}

fn modified(path: &Path) -> Option<(u64, SystemTime)> {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.len(), metadata.modified().ok()?))
}

/// Returns when a path last changed. Moving an older file into place keeps its
/// modified time, but updates the time of its last status change.
#[cfg(unix)]
fn last_change(path: &Path) -> Option<SystemTime> {
    use std::os::unix::fs::MetadataExt;
    let metadata = std::fs::metadata(path).ok()?;
    let modified = metadata.modified().ok()?;
    let since = Duration::new(
        metadata.ctime().try_into().unwrap_or(0),
        metadata.ctime_nsec().try_into().unwrap_or(0),
    );
    Some(modified.max(SystemTime::UNIX_EPOCH + since))
}

/// Returns when a path last changed. Moving an older file into place keeps its
/// modified time, but updates its change time on NTFS. Some other file systems,
/// such as FAT, have no change time, so only the modified time counts there.
#[cfg(windows)]
fn last_change(path: &Path) -> Option<SystemTime> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileBasicInfo, GetFileInformationByHandleEx, FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_READ_ATTRIBUTES,
    };

    let file = std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        // Windows needs this flag to open a directory
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
        .ok()?;
    let modified = file.metadata().ok()?.modified().ok()?;
    let mut info = FILE_BASIC_INFO::default();
    // SAFETY: the handle is open, and the size is that of the struct that
    // `FileBasicInfo` fills in
    let found = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileBasicInfo,
            (&raw mut info).cast(),
            size_of::<FILE_BASIC_INFO>() as u32,
        )
    };
    if found == 0 {
        return Some(modified);
    }
    Some(modified.max(from_windows_time(info.ChangeTime)))
}

/// Converts a Windows file time, which counts units of 100 ns from the start of
/// 1601.
#[cfg(windows)]
fn from_windows_time(time: i64) -> SystemTime {
    const UNITS_PER_SECOND: u64 = 10_000_000;
    const FROM_1601_TO_1970: Duration = Duration::from_secs(11_644_473_600);
    let time = u64::try_from(time).unwrap_or(0);
    let since_1601 = Duration::new(
        time / UNITS_PER_SECOND,
        (time % UNITS_PER_SECOND) as u32 * 100,
    );
    SystemTime::UNIX_EPOCH - FROM_1601_TO_1970 + since_1601
}

pub(crate) fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
