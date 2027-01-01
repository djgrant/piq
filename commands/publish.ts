import { definePostCommand } from "@pokit/core"
import { PublishResult } from "pok-plugins"
import { z } from "zod"
import { releaseCli } from "./cli.release"

export const post = definePostCommand({
  label: "Publish the piq command on GitHub Releases",
  input: PublishResult,
  context: {
    verdaccio: {
      from: "flag",
      schema: z.boolean().default(false),
      description: "Do nothing, since a Verdaccio publish has no GitHub release",
    },
  },
  run: async (r, ctx) => {
    // There is no input when someone runs `pok post:publish` to try again
    if (ctx.input?.packages.length === 0) {
      r.reporter.info("No packages were published. To release only the command, run `pok cli release`")
      return
    }
    if (ctx.context.verdaccio) return
    // publish.yml releases the command in another job, which can write to the repository
    if (process.env.GITHUB_ACTIONS) return
    await releaseCli(r)
  },
})
