import { defineCommand } from "@pokit/core"

export const command = defineCommand({
  label: "Lint the Rust code",
  run: async (r) => {
    await r.group("Lint", { layout: "sequence" }, async (g) => {
      await g.activity("Formatting", () => r.exec("cargo fmt --check"))
      await g.activity("Clippy", () =>
        r.exec("cargo clippy --locked --all-targets -- -D warnings")
      )
    })
  },
})
