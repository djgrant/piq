import { defineCommand, defineTask } from "@pokit/core"

export const typescriptTests = defineTask({
  label: "Run the TypeScript tests",
  exec: "bun test",
})

export const command = defineCommand({
  label: "Run the TypeScript tests",
  run: async (r) => {
    await r.run(typescriptTests)
  },
})
