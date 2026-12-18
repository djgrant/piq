/**
 * Compiles the Rust engine and command for this machine, and copies them into
 * the package for its platform.
 */

import { execFileSync } from "node:child_process"
import { copyFileSync, renameSync } from "node:fs"
import path from "node:path"
import { nativeFiles, platforms, platformsDir, root, version } from "./native-platforms.mjs"

const platform = `${process.platform}-${process.arch}`
if (!platforms.includes(platform)) {
  throw new Error(`There is no package for ${platform}. Add one to packages/native/platforms`)
}

execFileSync("cargo", ["build", "--release", "--locked", "-p", "piq-cli", "-p", "piq-node"], {
  cwd: root,
  stdio: "inherit",
  env: { ...process.env, PIQ_VERSION: version() },
})

const library = {
  darwin: "libpiq_node.dylib",
  linux: "libpiq_node.so",
  win32: "piq_node.dll",
}[process.platform]
const [addon, command] = nativeFiles(platform)
copy(library, addon)
copy(command, command)

/** macOS kills a running program whose file is overwritten, so replace it. */
function copy(from, to) {
  const destination = path.join(platformsDir, platform, to)
  copyFileSync(path.join(root, "target/release", from), `${destination}.tmp`)
  renameSync(`${destination}.tmp`, destination)
}
