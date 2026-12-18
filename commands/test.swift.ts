import { defineCommand, defineTask } from "@pokit/core"

export const swiftTests = defineTask({
  label: "Run the Swift tests",
  exec: "swift test --package-path packages/piq-swift",
})

export const command = defineCommand({
  label: "Run the Swift tests",
  run: async (r) => {
    await r.run(swiftTests)
  },
})
