import { execFileSync } from "node:child_process"
import { readFileSync } from "node:fs"
import path from "node:path"
import { definePreCommand } from "@pokit/core"
import { root } from "./lib/native"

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
  label: "Check that Swift apps will get the current engine",
  run: async (r) => {
    const git = (...args: string[]) => execFileSync("git", args, { cwd: root, encoding: "utf8" })
    const manifest = readFileSync(path.join(root, "Package.swift"), "utf8")
    const tag = manifest.match(/let release = "(.*)"/)?.[1]
    const publish = "Run `pok swift release` first"
    if (!tag) throw new Error(`Package.swift has no engine to download. ${publish}`)
    git("fetch", "--quiet", "origin", "tag", tag)
    const changed = git("diff", "--name-only", tag, "HEAD", "--", ...sources).trim()
    if (changed) throw new Error(`The engine has changed since ${tag}. ${publish}:\n${changed}`)
    r.reporter.success(`The Swift package downloads ${tag}, which is up to date`)
  },
})
