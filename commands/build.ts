import { defineCommand } from "@pokit/core"
import { buildNative } from "./build.native"

const packages = ["native", "piqit", "resolvers", "cli"]

const entrypoints = [
  "packages/piqit/dist/index.js",
  "packages/resolvers/dist/index.js",
  "packages/resolvers/dist/edge.js",
  "packages/resolvers/dist/static.js",
  "packages/cli/dist/index.js",
]

export const command = defineCommand({
  label: "Build every package",
  run: async (r) => {
    await r.group("Build", { layout: "sequence" }, async (g) => {
      await g.activity("Rust engine and command", () => r.run(buildNative))
      // In order, as each package needs the types of the ones before it
      for (const name of packages) {
        await g.activity(`packages/${name}`, () =>
          r.exec(["pnpm", "exec", "tsc", "-p", `packages/${name}`])
        )
      }
      await g.activity("Import the packages in Node.js", () =>
        r.exec(["node", ...entrypoints.flatMap((file) => ["--import", `./${file}`]), "--eval", "0"])
      )
    })
  },
})
