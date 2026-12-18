import { copyFileSync } from "node:fs"
import path from "node:path"
import { defineCommand } from "@pokit/core"
import { commitOf, withArtifacts } from "./lib/ci"
import { checkNative, platforms, platformsDir } from "./lib/native"

export const command = defineCommand({
  label: "Download CI's npm binaries for this commit",
  description: "Gets the engine that CI built and tested for every platform. `pok publish` runs this.",
  run: async (r) => {
    await withArtifacts(r, commitOf("HEAD"), "native-*", (dir) => {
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
