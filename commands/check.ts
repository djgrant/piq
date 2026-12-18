import { defineCommand } from "@pokit/core"

const packages = ["native", "piqit", "resolvers", "cli", "integration"]

export const command = defineCommand({
  label: "Check TypeScript types",
  run: async (r) => {
    await r.group("Check types", { layout: "sequence" }, async (g) => {
      for (const name of packages) {
        await g.activity(`packages/${name}`, () =>
          r.exec(["pnpm", "exec", "tsc", "--noEmit", "-p", `packages/${name}`])
        )
      }
    })
  },
})
