import { copyFileSync } from "node:fs"
import path from "node:path"
import { defineCommand } from "@pokit/core"
import { commitOf, succeeds, withArtifacts } from "./lib/ci"
import { checkNative, platforms, platformsDir, version } from "./lib/native"

export const command = defineCommand({
  label: "Download CI's npm binaries for this version",
  description: "Gets the engine that CI built and tested for every platform. `pok publish` runs this.",
  run: async (r) => {
    // CI runs for a release's tag, but not for a merge commit on the release branch
    const tag = `v${version()}`
    const source = succeeds("git", ["rev-parse", "--verify", `refs/tags/${tag}`]) ? tag : "HEAD"
    await withArtifacts(r, commitOf(source), "native-*", (dir) => {
      for (const platform of platforms) {
        copyFileSync(
          path.join(dir, `native-${platform}`, "piq.node"),
          path.join(platformsDir, platform, "piq.node")
        )
        checkNative(platform)
      }
    })
    r.reporter.success(`Fetched binaries for ${platforms.join(", ")}`)
  },
})
