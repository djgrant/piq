import { defineConfig } from "piqit/config"
import { fileMarkdown } from "@piqit/resolvers"
import { note } from "./note"

export default defineConfig({
  collections: {
    notes: fileMarkdown({
      base: "content",
      path: "{year}/{slug}.md",
      frontmatter: note,
    }),
  },
})
