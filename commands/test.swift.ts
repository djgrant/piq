import { defineCommand, defineTask } from "@pokit/core"
import { buildSwift } from "./build.swift"
import { root } from "./lib/native"

// On Linux this uses the oldest Swift that can install the engine
const container = [
  "docker", "run", "--rm", "--env", "LSAN_OPTIONS=suppressions=sdks/swift/Tests/leaks.txt",
  "--volume", `${root}:/piq:ro`, "--workdir", "/piq", "swift:6.2-jammy",
]

export const swiftTests = defineTask({
  label: "Run the Swift tests",
  run: async (r) => {
    await r.run(buildSwift)
    // Swift caches the manifest, and would not notice that the engine now exists
    const test = ["swift", "test", "--manifest-cache", "none", "--sanitize", "address"]
    await r.exec(
      process.platform === "linux" ? [...container, ...test, "--scratch-path", "/tmp/build"] : test
    )
  },
})

export const command = defineCommand({
  label: "Run the Swift tests",
  description:
    "The tests run with AddressSanitizer, which finds memory that is used after it is freed. On " +
    "Linux it also finds memory that is never freed.",
  run: async (r) => {
    await r.run(swiftTests)
  },
})
