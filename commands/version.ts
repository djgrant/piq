import { execFileSync } from "node:child_process"
import { readFileSync } from "node:fs"
import path from "node:path"
import { definePreCommand } from "@pokit/core"
import { root } from "./lib/native"
import { releaseEngine } from "./swift.release"

/** The files that decide what the published engine does. */
const sources = [
  "Cargo.lock",
  "Cargo.toml",
  "commands/lib/swift.ts",
  "crates/piq-core/Cargo.toml",
  "crates/piq-core/src",
  "crates/piq-ffi/Cargo.toml",
  "crates/piq-ffi/include",
  "crates/piq-ffi/src",
]

export const pre = definePreCommand({
  label: "Publish the engine for Swift apps if it has changed",
  run: async (r) => {
    const git = (...args: string[]) => execFileSync("git", args, { cwd: root, encoding: "utf8" })
    const manifest = readFileSync(path.join(root, "Package.swift"), "utf8")
    const tag = manifest.match(/let release = "(.*)"/)?.[1]
    if (!tag) throw new Error("Package.swift has no engine to download")
    git("fetch", "--quiet", "origin", "tag", tag)
    const changed = git("diff", "--name-only", tag, "HEAD", "--", ...sources).trim()
    if (!changed) {
      r.reporter.success(`The Swift package downloads ${tag}, which is up to date`)
      return
    }
    r.reporter.info(`The engine has changed since ${tag}:\n${changed}`)
    if (!process.stdin.isTTY) {
      throw new Error("Run this in a terminal, as it asks before it publishes the new engine")
    }
    const message = "Publish the new engine on GitHub, for Swift apps?"
    if (!(await r.prompter.confirm({ message, initialValue: false }))) {
      throw new Error("A version needs the current engine. Nothing was published")
    }
    await releaseEngine(r)
  },
})
