//! Checks that a project means the same thing whichever language describes it.
//!
//! The projects in `spec/projects` each describe the same collection. Build
//! the TypeScript packages first, with `pok build`.

use piq_config::{Cache, Manifest, Project};
use std::path::{Path, PathBuf};
use std::process::Command;

fn projects() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/projects")
}

fn load(config: &str) -> Manifest {
    Project::load(&projects().join(config), None)
        .unwrap_or_else(|e| panic!("{e}"))
        .manifest
}

#[test]
fn typescript_matches_json() {
    let manifest = load("typescript/piq.config.ts");
    assert_eq!(manifest.collections, load("json/piq.json").collections);
    assert_eq!(manifest.uncacheable, None);
}

#[cfg(unix)]
#[test]
fn typescript_loads_in_node_without_bun() {
    // Only Node.js is on this PATH
    let bin = tempfile::tempdir().unwrap();
    let node = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join("node"))
        .find(|path| path.is_file())
        .expect("the tests need Node.js");
    std::os::unix::fs::symlink(node, bin.path().join("node")).unwrap();
    let run = |project: &str, args: &[&str]| {
        let output = piq(project, args)
            .env("PATH", bin.path())
            .arg("--no-cache")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    assert_eq!(
        run("typescript", &["notes", "--schema"]),
        run("json", &["notes", "--schema"])
    );
    assert_eq!(
        run(
            "custom-resolver",
            &["links", "--select", "params.id", "--raw"]
        ),
        "docs\nblog\n"
    );
}

#[test]
fn swift_matches_json() {
    if Command::new("swift").arg("--version").output().is_err() {
        eprintln!("skipped: Swift is not installed");
        return;
    }
    // A new cache, so that the library has to compile
    let dir = tempfile::tempdir().unwrap();
    let config = projects().join("swift/piq.config.swift");
    let project = Project::load(&config, Some(&Cache::new(dir.path())));
    let manifest = project.unwrap_or_else(|e| panic!("{e}")).manifest;
    assert_eq!(manifest.collections, load("json/piq.json").collections);
    assert_eq!(manifest.inputs.len(), 1, "{:?}", manifest.inputs);
}

#[test]
fn custom_resolvers_run_in_their_own_language() {
    let run = |args: &[&str]| {
        let output = piq("custom-resolver", args)
            .arg("--no-cache")
            .output()
            .unwrap();
        (
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    };
    let select = ["--select", "params.id", "--raw"];
    let query = |args: &[&str]| run(&[&["links"], args, &select].concat()).0;
    assert_eq!(query(&["--filter", "url:contains=docs"]), "docs\n");
    assert_eq!(query(&["--sort", "frontmatter.url"]), "blog\ndocs\n");
    assert_eq!(
        query(&["--sort", "params.id:desc", "--limit", "1"]),
        "docs\n"
    );
}

fn piq(project: &str, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_piq"));
    command.args(args).current_dir(projects().join(project));
    command
}
