//! Configs written in Swift.
//!
//! Building a Swift package takes seconds, even for a small one. Instead, this
//! runs the config as a script in Swift's interpreter. The library that the
//! config imports is compiled once, for each version of piq and Swift.

use crate::input::hash;
use crate::{Cache, Error};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

const LIBRARY: &str = include_str!("../../../../packages/piq-swift/Sources/PiqConfig/Piq.swift");

pub fn command(config: &Path, cache_dir: Option<&Path>) -> Result<Command, Error> {
    let toolchain = Toolchain::find()
        .ok_or_else(|| Error::file(config, "a .swift config needs Swift to load it"))?;
    // A shared directory such as /tmp would let other users replace the library
    let user_cache = Cache::for_user();
    let cache_dir = cache_dir
        .or(user_cache.as_ref().map(Cache::dir))
        .ok_or_else(|| Error::file(config, "a .swift config needs a home directory for caching"))?;
    let library = toolchain
        .library(cache_dir)
        .map_err(|e| Error::file(config, format!("cannot compile the Swift library: {e}")))?;
    // `swift file.swift` starts this same command, after about 90 ms of work
    // that is not needed here
    let mut command = Command::new(toolchain.program("swift"));
    command.args(["-frontend", "-interpret"]).arg(config);
    if let Some(sdk) = &toolchain.sdk {
        command.arg("-sdk").arg(sdk);
    }
    command
        .args(["-module-name", "main", "-lPiqConfig", "-I"])
        .arg(&library);
    command.arg("-L").arg(&library);
    Ok(command)
}

struct Toolchain {
    /// The compiler, with links resolved
    swiftc: PathBuf,
    /// The macOS SDK
    sdk: Option<PathBuf>,
}

impl Toolchain {
    fn find() -> Option<Self> {
        if cfg!(target_os = "macos") {
            // /usr/bin/swiftc is a stub that looks these up on every run
            let swiftc = xcrun(&["--find", "swiftc"]);
            let sdk = xcrun(&["--show-sdk-path"]);
            return Some(Self {
                swiftc: swiftc()?,
                sdk: Some(sdk()?),
            });
        }
        let file = format!("swiftc{}", std::env::consts::EXE_SUFFIX);
        let swiftc = std::env::split_paths(&std::env::var_os("PATH")?)
            .find_map(|dir| dir.join(&file).canonicalize().ok())?;
        Some(Self { swiftc, sdk: None })
    }

    fn program(&self, name: &str) -> PathBuf {
        self.swiftc
            .with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX))
    }

    /// Returns the directory of the compiled library, and compiles it if this
    /// toolchain has not done so yet.
    fn library(&self, cache_dir: &Path) -> Result<PathBuf, String> {
        // Libraries only work with the Swift version that compiled them
        let modified = fs::metadata(&self.swiftc).and_then(|m| m.modified()).ok();
        let modified = modified.and_then(|at| at.duration_since(SystemTime::UNIX_EPOCH).ok());
        let key = format!("{:?} {:?} {modified:?} {LIBRARY}", self.swiftc, self.sdk);
        let dir = cache_dir.join(format!("swift-{}", &hash(key.as_bytes())[..16]));
        if !dir.is_dir() {
            self.compile(&dir).map_err(|e| e.to_string())?;
        }
        Ok(dir)
    }

    fn compile(&self, dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
        // Compiled elsewhere first, so that a command running at the same time
        // never sees half a library
        let partial = dir.with_extension(format!("{}.tmp", std::process::id()));
        fs::create_dir_all(&partial)?;
        fs::write(partial.join("Piq.swift"), LIBRARY)?;
        let mut command = Command::new(&self.swiftc);
        command
            .current_dir(&partial)
            .args(["-O", "-wmo", "-parse-as-library", "-emit-module"]);
        command.args(["-emit-library", "-module-name", "PiqConfig", "Piq.swift"]);
        if let Some(sdk) = &self.sdk {
            command.arg("-sdk").arg(sdk);
        }
        let output = command.stdin(Stdio::null()).output()?;
        if !output.status.success() {
            let _ = fs::remove_dir_all(&partial);
            return Err(String::from_utf8_lossy(&output.stderr).into());
        }
        if fs::rename(&partial, dir).is_err() {
            let _ = fs::remove_dir_all(&partial);
            if !dir.is_dir() {
                return Err(format!("cannot write {}", dir.display()).into());
            }
        }
        Ok(())
    }
}

/// Starts xcrun, and returns a function that waits for the path it prints.
fn xcrun(args: &[&str]) -> impl FnOnce() -> Option<PathBuf> {
    let child = Command::new("/usr/bin/xcrun")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    move || {
        let output = child.ok()?.wait_with_output().ok()?;
        let path = String::from_utf8(output.stdout).ok()?;
        output
            .status
            .success()
            .then(|| PathBuf::from(path.trim_end()))
    }
}
