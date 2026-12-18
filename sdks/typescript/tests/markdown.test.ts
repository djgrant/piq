import { describe, expect, test } from "bun:test"
import { DocumentError, parseFrontmatter, parseMarkdownBody } from "../src/resolvers/markdown.js"

// spec/engine covers the syntax. These tests cover how it is exposed.

describe("parseFrontmatter", () => {
  test("returns the fields", () => {
    expect(parseFrontmatter("---\ntitle: Héllo 🎉\ntags: [a, 1]\n---\nBody")).toEqual({
      title: "Héllo 🎉",
      tags: ["a", 1],
    })
  })

  test("is null when there is no frontmatter", () => {
    expect(parseFrontmatter("# Title")).toBeNull()
  })

  test("throws when the frontmatter is not closed", () => {
    expect(() => parseFrontmatter("---\ntitle: a\n")).toThrow(DocumentError)
  })
})

test("parseMarkdownBody returns the requested parts", () => {
  expect(parseMarkdownBody("---\na: 1\n---\n\n# Hi *there*", { raw: true, headings: true })).toEqual({
    raw: "# Hi *there*",
    headings: [{ depth: 1, text: "Hi *there*", slug: "hi-there" }],
  })
})
