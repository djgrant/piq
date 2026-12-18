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
    toolchain.add_sdk(&mut command);
    command
        .args(["-module-name", "main", "-lPiqConfig", "-I"])
        .arg(&library);
    command.arg("-L").arg(&library);
    Ok(command)
}

struct Toolchain {
    /// The compiler inside the toolchain, not a link or stub that starts it
    swiftc: PathBuf,
    /// The macOS SDK, which other systems do not have
    sdk: Option<Sdk>,
}

#[derive(Debug)]
struct Sdk {
    path: String,
    version: String,
}

impl Toolchain {
    fn find() -> Option<Self> {
        if cfg!(target_os = "macos") {
            // /usr/bin/swiftc is a stub that looks these up on every run
            // The default SDK can belong to a different Xcode installation, so
            // ask for the one that comes with this compiler
            let swiftc = xcrun(&["--find", "swiftc"]);
            let path = xcrun(&["--sdk", "macosx", "--show-sdk-path"]);
            let version = xcrun(&["--sdk", "macosx", "--show-sdk-version"]);
            let sdk = Sdk {
                path: path()?,
                version: version()?,
            };
            return Some(Self {
                swiftc: swiftc()?.into(),
                sdk: Some(sdk),
            });
        }
        // The swiftc on the PATH can be a link, or a version manager's program
        let info = output(Command::new("swiftc").arg("-print-target-info"))()?;
        let info: serde_json::Value = serde_json::from_str(&info).ok()?;
        // <toolchain>/usr/lib/swift
        let resources = Path::new(info["paths"]["runtimeResourcePath"].as_str()?);
        let file = format!("swiftc{}", std::env::consts::EXE_SUFFIX);
        let swiftc = resources.ancestors().nth(2)?.join("bin").join(file);
        Some(Self { swiftc, sdk: None })
    }

    fn program(&self, name: &str) -> PathBuf {
        self.swiftc
            .with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX))
    }

    /// Adds the SDK to a `-frontend` command. Without the version, Swift does
    /// not find the modules that Xcode has already compiled, and spends about
    /// 16 seconds compiling its standard library when its cache is empty.
    fn add_sdk(&self, command: &mut Command) {
        if let Some(Sdk { path, version }) = &self.sdk {
            command.args(["-sdk", path, "-target-sdk-version", version]);
            command
                .arg("-target-sdk-name")
                .arg(format!("macosx{version}"));
        }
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
        // Not optimised, as that takes longer than it could ever save
        let mut compile = Command::new(self.program("swift"));
        compile.args([
            "-frontend",
            "-c",
            "-Onone",
            "-parse-as-library",
            "Piq.swift",
        ]);
        compile.args([
            "-module-name",
            "PiqConfig",
            "-emit-module-path",
            "PiqConfig.swiftmodule",
        ]);
        compile.args(["-o", "Piq.o"]);
        self.add_sdk(&mut compile);
        let mut link = Command::new(&self.swiftc);
        link.args(["-emit-library", "Piq.o", "-module-name", "PiqConfig"]);
        if let Some(sdk) = &self.sdk {
            link.args(["-sdk", &sdk.path]);
        }
        for mut command in [compile, link] {
            let output = command
                .current_dir(&partial)
                .stdin(Stdio::null())
                .output()?;
            if !output.status.success() {
                let _ = fs::remove_dir_all(&partial);
                return Err(String::from_utf8_lossy(&output.stderr).into());
            }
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

fn xcrun(args: &[&str]) -> impl FnOnce() -> Option<String> {
    output(Command::new("/usr/bin/xcrun").args(args))
}

/// Starts a command, and returns a function that waits for what it prints.
fn output(command: &mut Command) -> impl FnOnce() -> Option<String> {
    let child = command.stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    move || {
        let output = child.ok()?.wait_with_output().ok()?;
        let text = String::from_utf8(output.stdout).ok()?;
        output.status.success().then(|| text.trim_end().to_owned())
    }
}
