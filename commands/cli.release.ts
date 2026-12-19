import { createHash } from "node:crypto"
import { readFileSync, writeFileSync } from "node:fs"
import path from "node:path"
import { defineCommand, type Runner } from "@pokit/core"
import { z } from "zod"
import { commitOf, succeeds, withArtifacts } from "./lib/ci"
import { platforms, root, version } from "./lib/native"

export const command = defineCommand({
  label: "Publish the piq command on GitHub Releases",
  description:
    "Creates a release for the current version's tag, with the commands that CI built and " +
    "tested. `pok publish` runs this.",
  context: {
    dryRun: {
      from: "flag",
      schema: z.boolean().default(false),
      description: "Collect the files without creating the release",
    },
  },
  run: (r, { context }) => releaseCli(r, context.dryRun),
})

/** Creates the release, unless it exists. */
export async function releaseCli(r: Runner, dryRun = false) {
  const tag = `v${version()}`
  if (!dryRun && succeeds("gh", ["release", "view", tag])) {
    r.reporter.info(`${tag} is already on GitHub Releases`)
    return
  }
  const commit = commitOf(dryRun ? "HEAD" : tag)
  await withArtifacts(r, commit, "cli-*", async (dir) => {
    const archives = platforms.map((name) => path.join(dir, `cli-${name}`, `piq-${name}.tar.gz`))
    const checksums = path.join(dir, "checksums.txt")
    writeFileSync(checksums, archives.map(checksumLine).join(""))
    const scripts = ["install.sh", "install.ps1"].map((name) => path.join(root, name))
    const files = [...archives, checksums, ...scripts]
    if (dryRun) {
      r.reporter.info(`Would release ${tag} with:\n${files.map((f) => path.basename(f)).join("\n")}`)
      return
    }
    const prerelease = tag.includes("-") ? ["--prerelease"] : []
    await r.exec([
      "gh", "release", "create", tag, ...files,
      "--verify-tag", "--title", tag, "--generate-notes", ...prerelease,
    ])
  })
}

/** Formats a checksum as `sha256sum` does. */
export function checksumLine(file: string): string {
  const hash = createHash("sha256").update(readFileSync(file)).digest("hex")
  return `${hash}  ${path.basename(file)}\n`
}
