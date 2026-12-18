/**
 * Compiles the Rust engine and command, and copies them into the package for
 * their platform.
 *
 * Usage: node scripts/build-native.mjs [rust target]
 * The default target is this machine.
 */

import { execFileSync } from "node:child_process"
import { copyFileSync, renameSync } from "node:fs"
import path from "node:path"

const PLATFORMS = {
  "aarch64-apple-darwin": "darwin-arm64",
  "x86_64-apple-darwin": "darwin-x64",
  "aarch64-unknown-linux-gnu": "linux-arm64",
  "x86_64-unknown-linux-gnu": "linux-x64",
  "x86_64-pc-windows-msvc": "win32-x64",
}

const target = process.argv[2]
const platform = target ? PLATFORMS[target] : `${process.platform}-${process.arch}`
if (!Object.values(PLATFORMS).includes(platform)) {
  throw new Error(`No package for ${target ?? platform}. Targets: ${Object.keys(PLATFORMS).join(", ")}`)
}

const root = path.resolve(import.meta.dirname, "..")
const targetArgs = target ? ["--target", target] : []
execFileSync(
  "cargo",
  ["build", "--release", "--locked", "-p", "piq-cli", "-p", "piq-node", ...targetArgs],
  { cwd: root, stdio: "inherit" }
)

const built = path.join(root, "target", target ?? "", "release")
const destination = path.join(root, "packages/native/platforms", platform)
const os = platform.split("-")[0]
const library = { darwin: "libpiq_node.dylib", linux: "libpiq_node.so", win32: "piq_node.dll" }[os]
const program = os === "win32" ? "piq.exe" : "piq"
copy(path.join(built, library), path.join(destination, "piq.node"))
copy(path.join(built, program), path.join(destination, program))

/** macOS kills a running program whose file is overwritten, so replace it. */
function copy(from, to) {
  copyFileSync(from, `${to}.tmp`)
  renameSync(`${to}.tmp`, to)
}
