import { defineCommand } from "@pokit/core"

const packages = ["native", "piqit", "resolvers", "integration"]

export const command = defineCommand({
  label: "Check TypeScript types",
  run: async (r) => {
    await r.group("Check types", { layout: "sequence" }, async (g) => {
      for (const name of packages) {
        await g.activity(name, () =>
          r.exec(["pnpm", "exec", "tsc", "--noEmit", "-p", `sdks/typescript/${name}`])
        )
      }
    })
  },
})
