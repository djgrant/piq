use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn interpreter(root: &Path) -> PathBuf {
    if let Some(program) = env::var_os("PIQ_PYTHON") {
        return program.into();
    }
    let local = root.join(".venv");
    let active = env::var_os("VIRTUAL_ENV").map(PathBuf::from);
    match active.or_else(|| local.is_dir().then_some(local)) {
        Some(dir) if cfg!(windows) => dir.join("Scripts/python.exe"),
        Some(dir) => dir.join("bin/python"),
        None if cfg!(windows) => "python.exe".into(),
        None => "python3".into(),
    }
}

pub fn command(config: &Path, output: &Path) -> Command {
    let mut command = Command::new(interpreter(config.parent().unwrap()));
    // Python can reuse stale bytecode after an edit that preserves a file's
    // size and happens within a second. Read source even for imported modules.
    let mut prefix = std::ffi::OsString::from("pycache_prefix=");
    prefix.push(output);
    command
        .args(["-B", "-X"])
        .arg(prefix)
        .args(["-m", "piqit._generate"]);
    command
}
