//! Project configuration.
//!
//! A project describes its collections in one of two ways:
//!
//! - As plain data, in `piq.json`.
//! - As a program in any language, called a *generator*. It writes a
//!   [`Manifest`], which holds the collections and the inputs they depend on.
//!
//! Running a generator is slow, so its manifest is cached and reused for as
//! long as every input is unchanged. Only the modules under `generator` know
//! about particular languages.

mod cache;
mod discover;
mod error;
mod generator;
mod input;
mod manifest;

pub use cache::Cache;
pub use discover::find_config;
pub use error::Error;
pub use generator::Generator;
pub use input::Input;
pub use manifest::{CollectionEntry, Manifest, MANIFEST_VERSION};

use generator::ConfigFile;
use std::path::{Path, PathBuf};

/// The version of piq. Releases take it from the npm packages, which
/// `scripts/build-native.mjs` passes in.
pub const VERSION: &str = match option_env!("PIQ_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

/// A project's collections, ready to query.
#[derive(Debug)]
pub struct Project {
    /// The directory holding the config, where relative paths start
    pub root: PathBuf,
    pub manifest: Manifest,
    /// The generator that produced the manifest, if there was one
    pub generator: Option<Generator>,
}

impl Project {
    /// Loads the project that a config file belongs to. Pass no cache to
    /// always run the generator.
    pub fn load(config: &Path, cache: Option<&Cache>) -> Result<Self, Error> {
        let config = std::path::absolute(config).map_err(|e| Error::file(config, e))?;
        let root = config.parent().unwrap_or(Path::new("/")).to_owned();
        let generator = match ConfigFile::read(&config)? {
            ConfigFile::Data(manifest) => {
                return Ok(Self {
                    root,
                    manifest,
                    generator: None,
                })
            }
            ConfigFile::Generated(generator) => generator,
        };
        let manifest = match cache.and_then(|cache| cache.get(&config)) {
            Some(manifest) => manifest,
            None => {
                let started = std::time::SystemTime::now();
                let manifest = generator.run(cache.map(Cache::dir))?;
                if let Some(cache) = cache {
                    cache.put(&config, &manifest, started);
                }
                manifest
            }
        };
        Ok(Self {
            root,
            manifest,
            generator: Some(generator),
        })
    }
}
