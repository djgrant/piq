import assert from "node:assert/strict"
import { execFileSync } from "node:child_process"
import { mkdtempSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import path from "node:path"
import { defineCommand, defineTask, type Runner } from "@pokit/core"
import { buildSwift } from "./build.swift"
import { root } from "./lib/native"

// The oldest Swift that can install the engine on Linux
const swift = "6.2.4"
const image = `swift:${swift}-jammy`
// The SDK only works with the same version of Swift. The checksum is from
// https://www.swift.org/api/v1/install/releases.json
const staticSdk = {
  url: `https://download.swift.org/swift-${swift}-release/static-sdk/swift-${swift}-RELEASE/swift-${swift}-RELEASE_static-linux-0.1.0.artifactbundle.tar.gz`,
  checksum: "24bdf84495dd31a6de2eb679647c1982b747bfbfe1a2060c779d84dcecd902a4",
}

const container = (...options: string[]) => [
  "docker", "run", "--rm", "--volume", `${root}:/piq:ro`, "--workdir", "/piq", ...options,
]

export const swiftTests = defineTask({
  label: "Run the Swift tests",
  run: async (r) => {
    await r.run(buildSwift)
    // Swift caches the manifest, and would not notice that the engine now exists
    const test = ["swift", "test", "--manifest-cache", "none", "--sanitize", "address"]
    if (process.platform !== "linux") return r.exec(test)
    const suppressions = "LSAN_OPTIONS=suppressions=sdks/swift/Tests/leaks.txt"
    await r.exec([...container("--env", suppressions, image), ...test, "--scratch-path", "/tmp/build"])
    await testStaticApp(r)
  },
})

/** Builds an app with Swift's Static Linux SDK, and runs it on a system without glibc. */
async function testStaticApp(r: Runner) {
  const triple = `${process.arch === "x64" ? "x86_64" : "aarch64"}-swift-linux-musl`
  const output = mkdtempSync(path.join(tmpdir(), "piq-static-"))
  try {
    const build = [
      // This sometimes crashes when it exits, after it has installed the SDK. The
      // build fails if the SDK is missing
      `(swift sdk install ${staticSdk.url} --checksum ${staticSdk.checksum} || true)`,
      `swift build --package-path sdks/swift/Tests/StaticApp --swift-sdk ${triple} --scratch-path /tmp/build`,
      "cp /tmp/build/debug/StaticApp /output",
    ].join(" && ")
    await r.exec([...container("--volume", `${output}:/output`, image), "sh", "-c", build])
    const app = container("--volume", `${output}:/app:ro`, "alpine:3.22", "/app/StaticApp")
    const rows = execFileSync(app[0]!, [...app.slice(1), "spec/projects/content"], { encoding: "utf8" })
    assert.equal(rows, "first-note 2\nsecond-note 1\nthird-note 3\n")
  } finally {
    rmSync(output, { recursive: true, force: true })
  }
}

export const command = defineCommand({
  label: "Run the Swift tests",
  description:
    "The tests run with AddressSanitizer, which finds memory that is used after it is freed. On " +
    "Linux it also finds memory that is never freed, and an app that is built with Swift's " +
    "Static Linux SDK runs a query on Alpine.",
  run: async (r) => {
    await r.run(swiftTests)
  },
})
