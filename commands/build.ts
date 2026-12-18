import { defineCommand } from "@pokit/core"
import { buildNative } from "./build.native"

const entrypoints = ["index", "resolvers/index", "config/index"].map(
  (name) => `./sdks/typescript/dist/${name}.js`
)

export const command = defineCommand({
  label: "Build the engine, the command and the TypeScript SDK",
  run: async (r) => {
    await r.group("Build", { layout: "sequence" }, async (g) => {
      await g.activity("Rust engine and command", () => r.run(buildNative))
      await g.activity("TypeScript SDK", () =>
        r.exec(["pnpm", "exec", "tsc", "-p", "sdks/typescript"])
      )
      await g.activity("Import the SDK in Node.js", () =>
        r.exec(["node", ...entrypoints.flatMap((file) => ["--import", file]), "--eval", "0"])
      )
    })
  },
})
