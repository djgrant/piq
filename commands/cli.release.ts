import { createHash } from "node:crypto"
import { readFileSync, writeFileSync } from "node:fs"
import path from "node:path"
import { defineCommand } from "@pokit/core"
import { z } from "zod"
import { commitOf, withArtifacts } from "./lib/ci"
import { platforms, root, version } from "./lib/native"

export const command = defineCommand({
  label: "Publish the piq command on GitHub Releases",
  description:
    "Creates a release for the current version's tag, with the commands that CI built and " +
    "tested. Run it after `pok publish`.",
  context: {
    dryRun: {
      from: "flag",
      schema: z.boolean().default(false),
      description: "Collect the files without creating the release",
    },
  },
  run: async (r, { context }) => {
    const tag = `v${version()}`
    const commit = commitOf(context.dryRun ? "HEAD" : tag)
    await withArtifacts(r, commit, "cli-*", async (dir) => {
      const archives = platforms.map((name) => path.join(dir, `cli-${name}`, `piq-${name}.tar.gz`))
      const checksums = path.join(dir, "checksums.txt")
      writeFileSync(checksums, archives.map(checksumLine).join(""))
      const scripts = ["install.sh", "install.ps1"].map((name) => path.join(root, name))
      const files = [...archives, checksums, ...scripts]
      if (context.dryRun) {
        r.reporter.info(`Would release ${tag} with:\n${files.map((f) => path.basename(f)).join("\n")}`)
        return
      }
      const prerelease = tag.includes("-") ? ["--prerelease"] : []
      await r.exec([
        "gh", "release", "create", tag, ...files,
        "--verify-tag", "--title", tag, "--generate-notes", ...prerelease,
      ])
    })
  },
})

/** Formats a checksum as `sha256sum` does. */
export function checksumLine(file: string): string {
  const hash = createHash("sha256").update(readFileSync(file)).digest("hex")
  return `${hash}  ${path.basename(file)}\n`
}
