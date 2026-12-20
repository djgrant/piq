//! Programs that describe a project's collections.

mod javascript;
mod swift;

use crate::manifest::{CollectionEntry, Manifest, MANIFEST_VERSION};
use crate::{Error, Input};
use indexmap::IndexMap;
use piq_core::{Query, Rows};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

/// Config file names, in order of preference.
pub(crate) const CONFIG_NAMES: [&str; 4] = [
    "piq.config.ts",
    "piq.config.js",
    "piq.config.swift",
    "piq.json",
];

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
            Some("ts" | "js" | "mts" | "mjs") => Ok(generated(config, Language::JavaScript)),
            Some("swift") => Ok(generated(config, Language::Swift)),
            _ => Err(Error::file(
                config,
                "a config must be a .json, .ts, .js or .swift file",
            )),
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
                Ok(generated(config, Language::Other { command }))
            }
            _ => Err(Error::file(
                config,
                "expected either `collections` or `generator.command`",
            )),
        }
    }
}

fn generated(config: &Path, language: Language) -> ConfigFile {
    ConfigFile::Generated(Generator {
        config: config.to_owned(),
        language,
    })
}

/// A program that writes a [`Manifest`], and can query collections that the
/// engine cannot.
///
/// It runs in the config's directory with `PIQ_CONFIG` set to the config's
/// path and `PIQ_OUTPUT` set to the file to write. `PIQ_QUERY` is set when it
/// must write the result of a query instead of a manifest.
#[derive(Debug, Clone)]
pub struct Generator {
    config: PathBuf,
    language: Language,
}

#[derive(Debug, Clone)]
enum Language {
    JavaScript,
    Swift,
    /// A command that `piq.json` names
    Other {
        command: Vec<String>,
    },
}

/// What a generator writes when it is asked to run a query.
#[derive(Deserialize)]
struct Answer {
    /// Documents with their values grouped by namespace, in result order
    rows: Vec<Value>,
    /// The unique fields that the generator applied. Programs that do not support
    /// unique fields leave this out
    #[serde(default, rename = "uniqueBy")]
    unique_by: Vec<String>,
}

impl Generator {
    /// Returns the project's manifest. `cache_dir` is a place to keep files
    /// that make the next run faster.
    pub(crate) fn run(&self, cache_dir: Option<&Path>) -> Result<Manifest, Error> {
        let text = self.output(cache_dir, None)?;
        let mut manifest = parse_manifest(&text)
            .map_err(|e| Error::file(&self.config, format!("invalid manifest: {e}")))?;
        // The generator does not have to know which file started it. A Swift
        // config is a single file, so its inputs are always complete
        let config = Input::File {
            path: self.config.clone(),
        };
        let inputs_known = !manifest.inputs.is_empty() || matches!(self.language, Language::Swift);
        if inputs_known && !manifest.inputs.contains(&config) {
            manifest.inputs.push(config);
        }
        Ok(manifest)
    }

    /// Runs a query against a collection that the engine cannot read.
    pub fn query(&self, collection: &str, query: &Query) -> Result<Rows, Error> {
        let offset = query.offset.unwrap_or(0);
        let limit = match query.limit {
            Some(0) => Some(0),
            // A sum that overflows is larger than any collection, so the
            // request has no limit in that case
            Some(limit) => limit.checked_add(offset),
            None => None,
        };
        let mut request = json!({ "collection": collection, "query": query });
        let sent = &mut request["query"];
        sent["limit"] = json!(limit);
        // The project can have an older piqit, which would ignore the offset
        // and return the wrong rows
        sent.as_object_mut()
            .expect("a query is an object")
            .remove("offset");

        let text = self.output(None, Some(&request.to_string()))?;
        let answer: Answer = serde_json::from_slice(&text)
            .map_err(|e| Error::file(&self.config, format!("invalid query result: {e}")))?;
        // Some programs ignore a key that they do not know, and do not report it
        if answer.unique_by != query.unique_by {
            return Err(Error::file(
                &self.config,
                "its generator does not support --unique-by, so the rows may not be unique. \
                 Update piqit, or the program that answers the query",
            ));
        }
        let rows = answer.rows.get(offset..).unwrap_or_default();
        Ok(Rows::from_documents(&query.select, rows))
    }

    fn output(&self, cache_dir: Option<&Path>, query: Option<&str>) -> Result<Vec<u8>, Error> {
        static RUNS: AtomicU32 = AtomicU32::new(0);
        let run = RUNS.fetch_add(1, Ordering::Relaxed);
        let output =
            std::env::temp_dir().join(format!("piq-output-{}-{run}.json", std::process::id()));
        let mut command = match &self.language {
            Language::JavaScript => javascript::command(&self.config)?,
            Language::Swift => swift::command(&self.config, cache_dir)?,
            Language::Other { command } => {
                let mut program = Command::new(&command[0]);
                program.args(&command[1..]);
                program
            }
        };
        command
            .current_dir(self.config.parent().unwrap_or(Path::new("/")))
            .env("PIQ_CONFIG", &self.config)
            .env("PIQ_OUTPUT", &output)
            .env_remove("PIQ_QUERY")
            .envs(query.map(|query| ("PIQ_QUERY", query)));
        let result = self.wait(command).and_then(|()| {
            std::fs::read(&output)
                .map_err(|_| Error::file(&self.config, "its generator did not write any output"))
        });
        // Already gone if the generator failed before writing it
        let _ = std::fs::remove_file(&output);
        result
    }

    fn wait(&self, mut command: Command) -> Result<(), Error> {
        let status = command
            .stdin(Stdio::null())
            // Anything the config prints must not mix with query results
            .stdout(std::io::stderr())
            .status()
            .map_err(|e| {
                let program = command.get_program().to_string_lossy();
                Error::file(
                    &self.config,
                    format!("cannot run `{program}` to load it: {e}"),
                )
            })?;
        if !status.success() {
            return Err(Error::file(
                &self.config,
                format!("loading it failed ({status})"),
            ));
        }
        Ok(())
    }
}

fn parse_manifest(text: &[u8]) -> Result<Manifest, String> {
    // Checked first, as other versions may not parse at all
    #[derive(Deserialize)]
    struct Version {
        version: u32,
    }
    let Version { version } = serde_json::from_slice(text).map_err(|e| e.to_string())?;
    if version != MANIFEST_VERSION {
        return Err(format!(
            "version {version} is not supported, expected {MANIFEST_VERSION}"
        ));
    }
    serde_json::from_slice(text).map_err(|e| e.to_string())
}
