import { defineCommand, defineTask } from "@pokit/core"
import { buildSwift } from "./build.swift"
import { root } from "./lib/native"

// On Linux this uses the oldest Swift that can install the engine
export const container = [
  "docker", "run", "--rm", "--volume", `${root}:/piq:ro`, "--workdir", "/piq", "swift:6.2-jammy",
]

export const swiftTests = defineTask({
  label: "Run the Swift tests",
  run: async (r) => {
    await r.run(buildSwift)
    // Swift caches the manifest, and would not notice that the engine now exists
    const test = ["swift", "test", "--manifest-cache", "none"]
    await r.exec(
      process.platform === "linux" ? [...container, ...test, "--scratch-path", "/tmp/build"] : test
    )
  },
})

export const command = defineCommand({
  label: "Run the Swift tests",
  run: async (r) => {
    await r.run(swiftTests)
  },
})
