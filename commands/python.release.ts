import { basename, join } from "node:path"
import { defineCommand } from "@pokit/core"
import { z } from "zod"
import { wheelIn } from "./build.python"
import { commitOf, withArtifacts } from "./lib/ci"
import { platforms, version } from "./lib/native"

export const command = defineCommand({
  label: "Publish the wheels that CI tested to PyPI",
  context: {
    dryRun: {
      from: "flag",
      schema: z.boolean().default(false),
      description: "Check the wheels from HEAD without uploading them",
    },
  },
  run: async (r, { context }) => {
    const commit = commitOf(context.dryRun ? "HEAD" : `v${version()}`)
    await withArtifacts(r, commit, "python-*", async (dir) => {
      const wheels = platforms.map((name) => wheelIn(join(dir, `python-${name}`), name))
      if (new Set(wheels.map((wheel) => basename(wheel))).size !== platforms.length) {
        throw new Error("Several platforms produced the same wheel")
      }
      if (context.dryRun) {
        r.reporter.info(`Would publish to PyPI:\n${wheels.join("\n")}`)
        return
      }
      await r.exec(["uv", "publish", ...wheels])
    })
  },
})
