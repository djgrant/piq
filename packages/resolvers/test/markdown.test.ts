import { describe, expect, test } from "bun:test"
import { extractHeadings, parseMarkdownBody, slugify } from "../src/markdown"

describe("extractHeadings", () => {
  test("extracts headings with depth and slugs", () => {
    const markdown = `# Main Title

Some content.

## Section One

More content.

### Subsection

Even more.

## Section Two
`

    const headings = extractHeadings(markdown)
    expect(headings).toEqual([
      { depth: 1, text: "Main Title", slug: "main-title" },
      { depth: 2, text: "Section One", slug: "section-one" },
      { depth: 3, text: "Subsection", slug: "subsection" },
      { depth: 2, text: "Section Two", slug: "section-two" },
    ])
  })
})

describe("slugify", () => {
  test("converts text to slug", () => {
    expect(slugify("Hello World")).toBe("hello-world")
    expect(slugify("This is a TEST")).toBe("this-is-a-test")
    expect(slugify("Multiple   Spaces")).toBe("multiple-spaces")
    expect(slugify("Special!@#Characters")).toBe("specialcharacters")
  })
})

describe("parseMarkdownBody", () => {
  test("extracts raw markdown", () => {
    const content = `---
title: Test
---

# Hello

This is content.`

    const body = parseMarkdownBody(content, { raw: true })
    expect(body.raw).toBe("# Hello\n\nThis is content.")
  })

  test("converts to HTML", () => {
    const content = `---
title: Test
---

# Hello

This is **bold** text.`

    const body = parseMarkdownBody(content, { html: true })
    expect(body.html).toContain("<h1>Hello</h1>")
    expect(body.html).toContain("<strong>bold</strong>")
  })

  test("extracts headings", () => {
    const content = `---
title: Test
---

# Main

## Sub`

    const body = parseMarkdownBody(content, { headings: true })
    expect(body.headings).toEqual([
      { depth: 1, text: "Main", slug: "main" },
      { depth: 2, text: "Sub", slug: "sub" },
    ])
  })
})
