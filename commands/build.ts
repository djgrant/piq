import { defineCommand } from "@pokit/core"
import { buildNative } from "./build.native"

const packages = ["native", "piqit", "resolvers"]

const entrypoints = [
  "sdks/typescript/piqit/dist/index.js",
  "sdks/typescript/piqit/dist/config/index.js",
  "sdks/typescript/resolvers/dist/index.js",
  "sdks/typescript/resolvers/dist/edge.js",
  "sdks/typescript/resolvers/dist/static.js",
]

export const command = defineCommand({
  label: "Build every package",
  run: async (r) => {
    await r.group("Build", { layout: "sequence" }, async (g) => {
      await g.activity("Rust engine and command", () => r.run(buildNative))
      // In order, as each package needs the types of the ones before it
      for (const name of packages) {
        await g.activity(name, () =>
          r.exec(["pnpm", "exec", "tsc", "-p", `sdks/typescript/${name}`])
        )
      }
      await g.activity("Import the packages in Node.js", () =>
        r.exec(["node", ...entrypoints.flatMap((file) => ["--import", `./${file}`]), "--eval", "0"])
      )
    })
  },
})
