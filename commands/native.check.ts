import { defineCommand } from "@pokit/core"
import { z } from "zod"
import { checkNative } from "./lib/native"

/** Each platform's package runs this before it is packed. */
export const command = defineCommand({
  label: "Check that a platform's package has binaries",
  context: {
    platform: { from: "arg", schema: z.string(), description: "Such as darwin-arm64" },
  },
  run: async (_, { context }) => checkNative(context.platform),
})
