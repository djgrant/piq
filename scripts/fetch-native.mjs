/**
 * Downloads the binaries that CI built and tested for the current commit, for
 * every platform. `pok publish` runs this, as one machine cannot build them
 * all. Waits for CI if it is still running.
 */

import { execFileSync } from "node:child_process"
import { chmodSync, copyFileSync, mkdtempSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import path from "node:path"
import { checkNative, nativeFiles, platforms, platformsDir, root } from "./native-platforms.mjs"

const run = (program, args, stdio = "pipe") =>
  execFileSync(program, args, { cwd: root, encoding: "utf8", stdio })?.trim()

const commit = run("git", ["rev-parse", "HEAD"])
const [ciRun] = JSON.parse(
  run("gh", ["run", "list", "--workflow", "ci.yml", "--commit", commit, "--limit", "1", "--json", "databaseId"])
)
if (!ciRun) throw new Error(`CI has not run for ${commit}. Push it and try again`)

const id = String(ciRun.databaseId)
run("gh", ["run", "watch", id, "--exit-status"], "inherit")

const downloads = mkdtempSync(path.join(tmpdir(), "piq-native-"))
try {
  run("gh", ["run", "download", id, "--pattern", "native-*", "--dir", downloads], "inherit")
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
console.log(`Fetched binaries for ${platforms.join(", ")}`)
