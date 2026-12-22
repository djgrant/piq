//! The piq command. It connects config loading to the engine, and formats the
//! result.

mod args;
mod describe;
mod output;
mod paths;
mod unique;

use args::{Args, Request};
use paths::Paths;
use piq_config::{find_config, Cache, CollectionEntry, Project};
use piq_core::Plan;
use std::error::Error;
use std::ffi::OsString;
use std::io::{ErrorKind, Write};
use std::process::ExitCode;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode> {
    let raw_args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let args = Args::parse(&raw_args)?;
    match args.request {
        Request::Help => return print(include_str!("usage.txt")),
        Request::Version => return print(&format!("{}\n", piq_config::VERSION)),
        Request::Skill => return print(include_str!("../../../SKILL.md")),
        _ => {}
    }

    let config = match args.config {
        Some(path) => path,
        None => find_config(&std::env::current_dir()?)
            .ok_or("No piq config found in this directory or any parent.")?,
    };
    let cache = if args.use_cache {
        Cache::for_user()
    } else {
        None
    };
    let project = Project::load(&config, cache.as_ref())?;

    let (name, query) = match args.request {
        Request::Describe {
            collection: Some(name),
        } => (name, None),
        Request::Query {
            collection,
            query,
            format,
        } => (collection, Some((query, format))),
        _ => return print(&describe::project(&config, &project)?),
    };
    let entry = project.manifest.collections.get(&name).ok_or_else(|| {
        let names: Vec<&str> = project
            .manifest
            .collections
            .keys()
            .map(String::as_str)
            .collect();
        format!(
            "Unknown collection '{name}'. Available: {}",
            names.join(", ")
        )
    })?;

    let paths = Paths::of(entry)?;
    let Some((query, format)) = query else {
        return print(&describe::collection(&name, &paths));
    };
    paths.check(&query)?;
    let rows = match (entry, &project.generator) {
        (CollectionEntry::Files(collection), _) => {
            Plan::new(&project.root, collection, &query)?.run()?
        }
        (CollectionEntry::Host(_), Some(generator)) => generator.query(&name, &query)?,
        (CollectionEntry::Host(host), None) => {
            return Err(
                format!("Cannot query '{name}' without its generator: {}", host.host).into(),
            )
        }
    };
    rows.check_expanded_names()?;
    print(&output::render(&rows, format)?)
}

fn print(text: &str) -> Result<ExitCode> {
    let mut stdout = std::io::stdout().lock();
    match stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush())
    {
        // The reader has seen enough, as with `piq ... | head`
        Err(e) if e.kind() == ErrorKind::BrokenPipe => Ok(ExitCode::SUCCESS),
        result => Ok(result.map(|()| ExitCode::SUCCESS)?),
    }
}
