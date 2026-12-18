//! The piq command. It connects config loading to the engine, and formats the
//! result.

mod args;
mod describe;
mod output;

use args::{Args, Request};
use piq_config::{find_config, Cache, CollectionEntry, Project};
use piq_core::{Collection, Plan, Query};
use std::error::Error;
use std::ffi::OsString;
use std::io::{ErrorKind, Write};
use std::process::ExitCode;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(raw_args: &[OsString]) -> Result<ExitCode> {
    let args = Args::parse(raw_args)?;
    match args.request {
        Request::Help => return print(include_str!("usage.txt")),
        Request::Skill => return print(include_str!("../../../SKILL.md")),
        _ => {}
    }

    let config = match args.config {
        Some(path) => path,
        None => find_config(&std::env::current_dir()?).ok_or(
            "No piq.config.ts or piq.json found in this directory or any parent.",
        )?,
    };
    let cache = if args.use_cache { Cache::for_user() } else { None };
    let project = Project::load(&config, cache.as_ref())?;

    let (name, query) = match args.request {
        Request::Describe { collection: Some(name) } => (name, None),
        Request::Query { collection, query, format } => (collection, Some((query, format))),
        _ => return print(&describe::project(&config, &project)?),
    };
    let entry = project.manifest.collections.get(&name).ok_or_else(|| {
        let names: Vec<&str> = project.manifest.collections.keys().map(String::as_str).collect();
        format!("Unknown collection '{name}'. Available: {}", names.join(", "))
    })?;

    match (entry, query) {
        (CollectionEntry::Host { host }, _) => run_in_host(&project, &name, host, raw_args),
        (CollectionEntry::Files(collection), None) => {
            print(&describe::collection(&name, collection)?)
        }
        (CollectionEntry::Files(collection), Some((query, format))) => {
            check_paths(collection, &query)?;
            let rows = Plan::new(&project.root, collection, &query)?.run()?;
            print(&output::render(&rows, format)?)
        }
    }
}

/// Hands the whole command to the generator's language, for collections that
/// the engine cannot query.
fn run_in_host(
    project: &Project,
    name: &str,
    reason: &str,
    args: &[OsString],
) -> Result<ExitCode> {
    let mut command = project
        .generator
        .as_ref()
        .and_then(|generator| generator.host_command(args))
        .ok_or_else(|| format!("Cannot query '{name}' from the command line: {reason}"))?;
    let status = command.status()?;
    Ok(ExitCode::from(status.code().and_then(|code| u8::try_from(code).ok()).unwrap_or(1)))
}

/// Rejects paths the collection does not have, as a typo would otherwise give
/// an empty column.
fn check_paths(collection: &Collection, query: &Query) -> Result<()> {
    let valid = collection.select_paths()?;
    let is_valid = |path: &str| {
        let namespace = path.split_once('.').map_or(path, |(namespace, _)| namespace);
        let wildcard = format!("{namespace}.*");
        valid.iter().any(|v| v == path || *v == wildcard)
            || (path == wildcard && valid.iter().any(|v| v.starts_with(&format!("{namespace}."))))
    };
    let select = query.select.iter().map(|path| ("select", path));
    let sort = query.sort.iter().map(|key| ("sort", &key.path));
    match sort.chain(select).find(|(_, path)| !is_valid(path)) {
        Some((flag, path)) => {
            Err(format!("Unknown {flag} path '{path}'. Valid paths: {}", valid.join(", ")).into())
        }
        None => Ok(()),
    }
}

fn print(text: &str) -> Result<ExitCode> {
    let mut stdout = std::io::stdout().lock();
    match stdout.write_all(text.as_bytes()).and_then(|()| stdout.flush()) {
        // The reader has seen enough, as with `piq ... | head`
        Err(e) if e.kind() == ErrorKind::BrokenPipe => Ok(ExitCode::SUCCESS),
        result => Ok(result.map(|()| ExitCode::SUCCESS)?),
    }
}
