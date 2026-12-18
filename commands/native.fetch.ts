import { execFileSync } from "node:child_process"
import { chmodSync, copyFileSync, mkdtempSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import path from "node:path"
import { defineCommand } from "@pokit/core"
import { checkNative, nativeFiles, platforms, platformsDir, root } from "./lib/native"

const read = (program: string, args: string[]) =>
  execFileSync(program, args, { cwd: root, encoding: "utf8" }).trim()

export const command = defineCommand({
  label: "Download CI's binaries for this commit",
  description:
    "Gets the binaries that CI built and tested for every platform, as one machine cannot " +
    "build them all. Waits for CI if it is still running. `pok publish` runs this.",
  run: async (r) => {
    const commit = read("git", ["rev-parse", "HEAD"])
    const [ciRun] = JSON.parse(
      read("gh", ["run", "list", "--workflow", "ci.yml", "--commit", commit, "--limit", "1", "--json", "databaseId"])
    )
    if (!ciRun) throw new Error(`CI has not run for ${commit}. Push it and try again`)
    const id = String(ciRun.databaseId)
    await r.exec(["gh", "run", "watch", id, "--exit-status"])

    const downloads = mkdtempSync(path.join(tmpdir(), "piq-native-"))
    try {
      await r.exec(["gh", "run", "download", id, "--pattern", "native-*", "--dir", downloads])
      for (const platform of platforms) {
        for (const file of nativeFiles(platform)) {
          const destination = path.join(platformsDir, platform, file)
          copyFileSync(path.join(downloads, `native-${platform}`, file), destination)
          // Artifacts do not keep permissions
          chmodSync(destination, 0o755)
        }
        checkNative(platform)
      }
    } finally {
      rmSync(downloads, { recursive: true })
    }
    r.reporter.success(`Fetched binaries for ${platforms.join(", ")}`)
  },
})
