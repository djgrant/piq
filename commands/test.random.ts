import { defineCommand } from "@pokit/core"
import { z } from "zod"

export const command = defineCommand({
  label: "Run many random queries. Build first",
  description:
    "Runs the random tests with more cases than `pok test` does. Add any bug it finds to " +
    "`spec/engine`.",
  context: {
    cases: {
      from: "flag",
      schema: z.coerce.number().int().positive().default(10_000),
      description: "How many cases each test runs",
    },
  },
  run: async (r, { context }) => {
    const env = { PIQ_RANDOM_CASES: String(context.cases) }
    await r.group("Random tests", { layout: "sequence" }, async (g) => {
      await g.activity("TypeScript", () =>
        r.exec("bun test sdks/typescript/tests/random.test.ts sdks/typescript/tests/yaml.test.ts", { env })
      )
      await g.activity("Rust", () =>
        r.exec("cargo test --locked --no-fail-fast --release --test random --test live", { env })
      )
    })
  },
})
