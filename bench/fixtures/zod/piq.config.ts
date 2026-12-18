import { defineConfig } from "piqit/config"
import { fileMarkdown } from "@piqit/resolvers"
import { z } from "zod"

export default defineConfig({
  collections: {
    notes: fileMarkdown({
      base: "../content",
      path: "{slug}.md",
      frontmatter: z.object({ title: z.string() }),
    }),
  },
})
