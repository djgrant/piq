import { defineCommand } from "@pokit/core"
import { rustTests } from "./test.rust"
import { swiftTests } from "./test.swift"
import { typescriptTests } from "./test.typescript"

export const command = defineCommand({
  label: "Run every test suite. Build first",
  run: async (r) => {
    await r.group("Test", { layout: "sequence" }, async (g) => {
      await g.activity("TypeScript", () => r.run(typescriptTests))
      await g.activity("Rust", () => r.run(rustTests))
      if (process.platform === "darwin") {
        await g.activity("Swift", () => r.run(swiftTests))
      }
    })
  },
})
