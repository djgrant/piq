import { copyFileSync, renameSync } from "node:fs"
import path from "node:path"
import { defineCommand, defineTask } from "@pokit/core"
import { nativeFiles, platform, platforms, platformsDir, root, version } from "./lib/native"

/** Compiles the Rust engine and command, and copies them into this platform's package. */
export const buildNative = defineTask({
  label: "Build the Rust engine and command",
  run: async (r) => {
    if (!platforms.includes(platform)) {
      throw new Error(`There is no package for ${platform}. Add one to packages/native/platforms`)
    }
    process.env.PIQ_VERSION = version()
    await r.exec("cargo build --release --locked -p piq-cli -p piq-node")

    const library = {
      darwin: "libpiq_node.dylib",
      linux: "libpiq_node.so",
      win32: "piq_node.dll",
    }[process.platform as "darwin" | "linux" | "win32"]
    const [addon, command] = nativeFiles(platform)
    copy(library, addon)
    copy(command, command)
  },
})

/** macOS kills a running program whose file is overwritten, so replace it. */
function copy(from: string, to: string) {
  const destination = path.join(platformsDir, platform, to)
  copyFileSync(path.join(root, "target/release", from), `${destination}.tmp`)
  renameSync(`${destination}.tmp`, destination)
}

export const command = defineCommand({
  label: "Build the Rust engine for this machine",
  run: async (r) => {
    await r.run(buildNative)
  },
})
