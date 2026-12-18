import { defineCommand } from "@pokit/core"
import { z } from "zod"

export const command = defineCommand({
  label: "Compare frontmatter with a YAML library. Build first",
  description:
    "Reads every Markdown file in a directory, and lists the fields that piq reads differently " +
    "from the `yaml` package.",
  context: {
    directory: { from: "arg", schema: z.string(), description: "Where to look for files" },
  },
  run: async (r, { context }) => {
    await r.exec(["bun", "sdks/typescript/tests/compare-documents.ts", context.directory])
  },
})
