import { defineCommand, defineTask } from "@pokit/core"
import { buildLibrary, createArtifactBundle, createFramework } from "./lib/swift"

/** Creates the engine in `dist/swift`, where `Package.swift` looks for it. */
export const buildSwift = defineTask({
  label: "Build the engine for the Swift SDK",
  run: async (r) => {
    const library = await buildLibrary(r)
    if (process.platform === "darwin") return createFramework(r, library)
    createArtifactBundle({ [process.arch === "x64" ? "x86_64" : "aarch64"]: library })
  },
})

export const command = defineCommand({
  label: "Build the engine for the Swift SDK on this machine",
  run: async (r) => {
    await r.run(buildSwift)
  },
})
