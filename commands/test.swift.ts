import { defineCommand, defineTask } from "@pokit/core"

export const swiftTests = defineTask({
  label: "Run the Swift tests",
  exec: "swift test",
})

export const command = defineCommand({
  label: "Run the Swift tests",
  run: async (r) => {
    await r.run(swiftTests)
  },
})
