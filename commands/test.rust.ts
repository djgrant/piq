import { defineCommand, defineTask } from "@pokit/core"

export const rustTests = defineTask({
  label: "Run the Rust tests",
  exec: "cargo test --locked --no-fail-fast",
})

export const command = defineCommand({
  label: "Run the Rust tests",
  run: async (r) => {
    await r.run(rustTests)
  },
})
