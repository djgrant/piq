import { definePostCommand } from "@pokit/core"
import { postPublishCommand, PublishResult } from "pok-plugins"
import { releaseCli } from "./cli.release"
import { releaseOptions } from "./lib/release"

// The command below replaces this one, so it has to run it
const publishedHook = postPublishCommand(releaseOptions)

export const post = definePostCommand({
  label: "Publish the piq command on GitHub Releases",
  input: PublishResult,
  context: publishedHook.context,
  run: async (r, ctx) => {
    // There is no input when someone runs `pok post:publish` to try again
    if (ctx.input?.packages.length === 0) {
      r.reporter.info("No packages were published. To release only the command, run `pok cli release`")
      return
    }
    if (ctx.context.verdaccio) return
    // publish.yml releases the command in another job, which can write to the repository
    if (process.env.GITHUB_ACTIONS) return
    try {
      await releaseCli(r)
    } finally {
      await publishedHook.run(r, ctx)
    }
  },
})
