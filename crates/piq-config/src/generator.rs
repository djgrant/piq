use crate::manifest::{CollectionEntry, Manifest, MANIFEST_VERSION};
use crate::{Error, Input};
use indexmap::IndexMap;
use serde::Deserialize;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

/// Config file names, in order of preference.
pub(crate) const CONFIG_NAMES: [&str; 3] = ["piq.config.ts", "piq.config.js", "piq.json"];

/// What a config file says about where its collections come from.
#[derive(Debug)]
pub enum ConfigFile {
    /// The file lists the collections itself
    Data(Manifest),
    /// A program has to be run to find them
    Generated(Generator),
}

/// The contents of `piq.json`, which has either collections or a generator.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonConfig {
    collections: Option<IndexMap<String, CollectionEntry>>,
    generator: Option<GeneratorSettings>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GeneratorSettings {
    /// The program and its arguments
    command: Vec<String>,
}

impl ConfigFile {
    pub fn read(config: &Path) -> Result<Self, Error> {
        match config.extension().and_then(|e| e.to_str()) {
            Some("json") => Self::read_json(config),
            Some("ts" | "js" | "mts" | "mjs") => Ok(Self::Generated(typescript(config)?)),
            _ => Err(Error::file(config, "a config must be a .json, .ts or .js file")),
        }
    }

    fn read_json(config: &Path) -> Result<Self, Error> {
        let text = std::fs::read(config).map_err(|e| Error::file(config, e))?;
        let json: JsonConfig = serde_json::from_slice(&text).map_err(|e| Error::file(config, e))?;
        match (json.collections, json.generator) {
            (Some(collections), None) => Ok(Self::Data(Manifest {
                version: MANIFEST_VERSION,
                inputs: vec![],
                uncacheable: None,
                collections,
            })),
            (None, Some(GeneratorSettings { command })) if !command.is_empty() => {
                Ok(Self::Generated(Generator {
                    config: config.to_owned(),
                    command: command.into_iter().map(Into::into).collect(),
                    host_command: None,
                }))
            }
            _ => Err(Error::file(config, "expected either `collections` or `generator.command`")),
        }
    }
}

/// A program that writes a [`Manifest`].
///
/// It runs in the config's directory with two environment variables:
/// `PIQ_CONFIG`, the config's path, and `PIQ_OUTPUT`, the file to write.
#[derive(Debug, Clone)]
pub struct Generator {
    config: PathBuf,
    command: Vec<OsString>,
    /// A command that can run a whole query, for collections that the engine
    /// cannot
    host_command: Option<Vec<OsString>>,
}

impl Generator {
    pub(crate) fn run(&self) -> Result<Manifest, Error> {
        static RUNS: AtomicU32 = AtomicU32::new(0);
        let run = RUNS.fetch_add(1, Ordering::Relaxed);
        let output =
            std::env::temp_dir().join(format!("piq-manifest-{}-{run}.json", std::process::id()));
        let result = self.run_with_output(&output);
        // Already gone if the generator failed before writing it
        let _ = std::fs::remove_file(&output);
        result
    }

    fn run_with_output(&self, output: &Path) -> Result<Manifest, Error> {
        let root = self.config.parent().unwrap_or(Path::new("/"));
        let status = command(&self.command)
            .current_dir(root)
            .env("PIQ_CONFIG", &self.config)
            .env("PIQ_OUTPUT", output)
            .stdin(Stdio::null())
            // Anything the config prints must not mix with query results
            .stdout(std::io::stderr())
            .status()
            .map_err(|e| {
                let program = self.command[0].to_string_lossy();
                Error::file(&self.config, format!("cannot run `{program}` to load it: {e}"))
            })?;
        if !status.success() {
            return Err(Error::file(&self.config, format!("loading it failed ({status})")));
        }
        let text = std::fs::read(output)
            .map_err(|_| Error::file(&self.config, "its generator did not write a manifest"))?;
        let mut manifest = parse_manifest(&text)
            .map_err(|e| Error::file(&self.config, format!("invalid manifest: {e}")))?;
        // A generator may not know which file started it
        let config = Input::File { path: self.config.clone() };
        if !manifest.inputs.is_empty() && !manifest.inputs.contains(&config) {
            manifest.inputs.push(config);
        }
        Ok(manifest)
    }

    /// Returns a command that runs a whole query in the generator's language,
    /// given the same arguments as `piq`.
    pub fn host_command(&self, args: &[OsString]) -> Option<Command> {
        let mut command = command(self.host_command.as_ref()?);
        command.arg("--config").arg(&self.config).args(args);
        Some(command)
    }
}

fn command(parts: &[OsString]) -> Command {
    let mut command = Command::new(&parts[0]);
    command.args(&parts[1..]);
    command
}

fn parse_manifest(text: &[u8]) -> Result<Manifest, String> {
    // Checked first, as other versions may not parse at all
    #[derive(Deserialize)]
    struct Version {
        version: u32,
    }
    let Version { version } = serde_json::from_slice(text).map_err(|e| e.to_string())?;
    if version != MANIFEST_VERSION {
        return Err(format!("version {version} is not supported, expected {MANIFEST_VERSION}"));
    }
    serde_json::from_slice(text).map_err(|e| e.to_string())
}

/// The TypeScript generator ships in `@piqit/cli`, which the config already
/// imports `defineConfig` from.
fn typescript(config: &Path) -> Result<Generator, Error> {
    let package = config
        .ancestors()
        .skip(1)
        .map(|dir| dir.join("node_modules/@piqit/cli/dist"))
        .find(|dir| dir.is_dir())
        .ok_or_else(|| Error::file(config, "cannot find @piqit/cli. Install it in this project"))?;
    let bun = |script: &str| vec!["bun".into(), package.join(script).into_os_string()];
    Ok(Generator {
        config: config.to_owned(),
        command: bun("generate.js"),
        host_command: Some(bun("cli.js")),
    })
}
