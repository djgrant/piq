import { defineConfig } from "piqit/config"
import { fileMarkdown } from "@piqit/resolvers"
import type { StandardSchema } from "piqit"

const frontmatter: StandardSchema<{ title: string }> = {
  "~standard": {
    version: 1,
    vendor: "bench",
    validate: (value) => ({ value: value as { title: string } }),
  },
}

export default defineConfig({
  collections: {
    notes: fileMarkdown({ base: "../content", path: "{slug}.md", frontmatter }),
  },
})
