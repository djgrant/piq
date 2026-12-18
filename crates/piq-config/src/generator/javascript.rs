//! Configs written in TypeScript or JavaScript.

use crate::Error;
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Returns a command that runs the generator in `piqit`, which the config
/// already imports `defineConfig` from.
pub fn command(config: &Path) -> Result<Command, Error> {
    let script = config
        .ancestors()
        .skip(1)
        .map(|dir| dir.join("node_modules/piqit/dist/config/generate.js"))
        .find(|script| script.is_file())
        .ok_or_else(|| {
            Error::file(
                config,
                "cannot find piqit 1.0 or later. Install it in this project",
            )
        })?;
    // Bun starts faster. Node.js can run TypeScript too, from version 22.18
    let runtime = ["bun", "node"]
        .into_iter()
        .find_map(find_program)
        .ok_or_else(|| {
            Error::file(
                config,
                "a .ts or .js config needs Node.js or Bun to load it",
            )
        })?;
    let mut command = Command::new(runtime);
    command.arg(script);
    Ok(command)
}

fn find_program(name: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", env::consts::EXE_SUFFIX);
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join(&file))
        .find(|path| path.is_file())
}
