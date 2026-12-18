import { defineCommand } from "@pokit/core"

export const command = defineCommand({
  label: "Check TypeScript types",
  run: async (r) => {
    await r.group("Check types", { layout: "sequence" }, async (g) => {
      for (const project of ["sdks/typescript", "sdks/typescript/tests"]) {
        await g.activity(project, () =>
          r.exec(["pnpm", "exec", "tsc", "--noEmit", "-p", project])
        )
      }
    })
  },
})
