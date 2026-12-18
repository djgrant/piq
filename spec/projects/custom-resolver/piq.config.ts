import { defineConfig } from "piqit/config"
import { staticContent } from "@piqit/resolvers"

// The engine cannot query this, so the native command passes the whole query
// to Bun
export default defineConfig({
  collections: {
    links: staticContent([
      { params: { id: "docs" }, frontmatter: { url: "https://piq.test/docs" } },
      { params: { id: "blog" }, frontmatter: { url: "https://piq.test/blog" } },
    ]),
  },
})
