import { execFileSync } from "node:child_process"
import { copyFileSync, mkdirSync, mkdtempSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import path from "node:path"
import { defineCommand } from "@pokit/core"
import { z } from "zod"
import { buildNative } from "./build.native"
import { commandFile, root } from "./lib/native"

const programs = [commandFile, commandFile.replace("piq", "piq-bench")]

export const command = defineCommand({
  label: "Compare the speed of this code with main",
  description: "Warns about large slowdowns, in queries on files and in starting the command.",
  context: {
    base: {
      from: "flag",
      schema: z.string().default("origin/main"),
      description: "The branch or commit to compare with",
    },
  },
  run: async (r, { context }) => {
    const git = (...args: string[]) => execFileSync("git", args, { cwd: root, encoding: "utf8" }).trim()
    // Leaves out changes on main that this branch does not have
    const commit = git("merge-base", context.base, "HEAD")
    const work = mkdtempSync(path.join(tmpdir(), "piq-compare-"))
    const source = path.join(work, "source")

    // Cargo can take one checkout's build for another's, and would then compare
    // main with itself. Each checkout therefore has its own target directory
    const build = async (dir: string, target: string, name: string) => {
      await r.exec([
        ...["cargo", "build", "--release", "--locked", "-p", "piq-cli", "-p", "piq-bench"],
        ...["--manifest-path", path.join(dir, "Cargo.toml"), "--target-dir", target],
      ])
      mkdirSync(path.join(work, name))
      for (const program of programs) {
        copyFileSync(path.join(target, "release", program), path.join(work, name, program))
      }
    }

    git("worktree", "add", "--detach", source, commit)
    try {
      await r.group("Compare speed", { layout: "sequence" }, async (g) => {
        // The benchmark's config imports the SDK, which needs the engine
        await g.activity("Build the SDK", async () => {
          await r.run(buildNative)
          await r.exec(["pnpm", "exec", "tsc", "-p", "sdks/typescript"])
        })
        await g.activity("Build this code", () => build(root, path.join(root, "target"), "head"))
        await g.activity(`Build ${commit.slice(0, 7)}`, () =>
          build(source, path.join(root, "target/compare"), "base")
        )
        await g.activity("Compare", () =>
          r.exec(["bun", "bench/src/compare.ts", path.join(work, "base"), path.join(work, "head")])
        )
      })
    } finally {
      git("worktree", "remove", "--force", source)
      rmSync(work, { recursive: true })
    }
  },
})
