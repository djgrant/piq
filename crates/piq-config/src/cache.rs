use crate::input::hash;
use crate::{Manifest, VERSION};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Manifests saved from earlier runs, one file for each config.
///
/// Problems with the cache never fail a command. They only mean that the
/// generator runs again.
pub struct Cache {
    dir: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    /// The piq version that wrote the entry. Others ignore it
    piq: String,
    /// The state of each of the manifest's inputs, in order
    fingerprints: Vec<String>,
    manifest: Manifest,
}

impl Cache {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Returns the user's cache, or `None` when they have no home directory.
    /// `PIQ_CACHE_DIR` overrides the location.
    pub fn for_user() -> Option<Self> {
        let var = |name| {
            std::env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let dir = var("PIQ_CACHE_DIR").or_else(|| {
            if cfg!(target_os = "macos") {
                Some(var("HOME")?.join("Library/Caches/piq"))
            } else if cfg!(windows) {
                Some(var("LOCALAPPDATA")?.join("piq").join("cache"))
            } else {
                let base = var("XDG_CACHE_HOME").or_else(|| Some(var("HOME")?.join(".cache")))?;
                Some(base.join("piq"))
            }
        })?;
        Some(Self::new(dir))
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    /// Returns the manifest for a config if none of its inputs have changed.
    pub(crate) fn get(&self, config: &Path) -> Option<Manifest> {
        let entry: Entry = serde_json::from_slice(&fs::read(self.path(config)).ok()?).ok()?;
        let current =
            entry.piq == VERSION && entry.fingerprints == fingerprints(&entry.manifest, config);
        current.then_some(entry.manifest)
    }

    /// Saves a manifest from a generator that started at `started`.
    pub(crate) fn put(&self, config: &Path, manifest: &Manifest, started: SystemTime) {
        // Without inputs there is no way to tell when the entry is out of date
        if manifest.uncacheable.is_some() || manifest.inputs.is_empty() {
            return;
        }
        // Taken before the check below. A change after this point then makes the
        // entry out of date
        let fingerprints = fingerprints(manifest, config);
        // If a file changed while the generator ran, the manifest may be based
        // on the old contents
        let root = root(config);
        if manifest
            .inputs
            .iter()
            .any(|input| input.changed_since(root, started))
        {
            return;
        }
        let entry = Entry {
            piq: VERSION.into(),
            fingerprints,
            manifest: manifest.clone(),
        };
        // The cache is optional, so a read-only or full disk is not an error
        let _ = self.write(&self.path(config), &entry);
    }

    fn path(&self, config: &Path) -> PathBuf {
        self.dir.join(format!(
            "{}.json",
            hash(config.as_os_str().as_encoded_bytes())
        ))
    }

    /// Writes to a temporary file first, so that a command running at the same
    /// time never reads half an entry.
    fn write(&self, path: &Path, entry: &Entry) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let partial = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options
            .open(&partial)?
            .write_all(&serde_json::to_vec(entry)?)?;
        fs::rename(&partial, path)
    }
}

fn root(config: &Path) -> &Path {
    config.parent().unwrap_or(Path::new("/"))
}

fn fingerprints(manifest: &Manifest, config: &Path) -> Vec<String> {
    manifest
        .inputs
        .iter()
        .map(|input| input.fingerprint(root(config)))
        .collect()
}
