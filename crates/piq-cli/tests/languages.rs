//! Checks that a project means the same thing whichever language describes it.
//!
//! The projects in `spec/projects` each describe the same collection. Build
//! the TypeScript packages first, with `pnpm run build`.

use piq_config::{Manifest, Project};
use std::path::{Path, PathBuf};
use std::process::Command;

fn projects() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/projects")
}

fn load(config: &str) -> Manifest {
    Project::load(&projects().join(config), None).unwrap_or_else(|e| panic!("{e}")).manifest
}

#[test]
fn typescript_matches_json() {
    let manifest = load("typescript/piq.config.ts");
    assert_eq!(manifest.collections, load("json/piq.json").collections);
    assert_eq!(manifest.uncacheable, None);
}

#[test]
fn swift_matches_json() {
    if Command::new("swift").arg("--version").output().is_err() {
        eprintln!("skipped: Swift is not installed");
        return;
    }
    assert_eq!(load("swift/piq.json").collections, load("json/piq.json").collections);
}

#[test]
fn custom_resolvers_run_in_their_own_language() {
    let cache = tempfile::tempdir().unwrap();
    let piq = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_piq"))
            .args(args)
            .current_dir(projects().join("custom-resolver"))
            .env("PIQ_CACHE_DIR", cache.path())
            .output()
            .unwrap();
        (output.status.code(), String::from_utf8(output.stdout).unwrap())
    };
    let query = ["links", "--filter", "url:contains=docs", "--select", "params.id", "--raw"];
    assert_eq!(piq(&query), (Some(0), "docs\n".into()));
    // Exit codes and flags that only the native command acts on pass through
    assert_eq!(piq(&["links", "--no-cache"]), (Some(1), String::new()));
}
