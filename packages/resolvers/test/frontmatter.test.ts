import { describe, expect, test } from "bun:test"
import {
  FrontmatterParseError,
  parseFrontmatter,
  parseFrontmatterPickStrict,
  parseFrontmatterStrict,
  readFrontmatterStrict,
} from "../src/frontmatter"

// spec/engine/frontmatter.json covers the syntax in more depth, through
// queries. These tests cover the functions this package exports.

describe("parseFrontmatter", () => {
  test("parses simple frontmatter", () => {
    const content = `---
title: Hello World
status: published
---

Body content here.`

    const fm = parseFrontmatter(content)
    expect(fm).toEqual({
      title: "Hello World",
      status: "published",
    })
  })

  test("parses arrays", () => {
    const content = `---
tags: [one, two, three]
---`

    const fm = parseFrontmatter(content)
    expect(fm).toEqual({
      tags: ["one", "two", "three"],
    })
  })

  test("parses block arrays with indentation", () => {
    const content = `---
tags:
  - one
  - two
  - three
---`

    const fm = parseFrontmatter(content)
    expect(fm).toEqual({
      tags: ["one", "two", "three"],
    })
  })

  test("parses quoted strings", () => {
    const content = `---
title: "Hello: World"
subtitle: 'Another value'
---`

    const fm = parseFrontmatter(content)
    expect(fm).toEqual({
      title: "Hello: World",
      subtitle: "Another value",
    })
  })

  test("parses booleans and nulls", () => {
    const content = `---
published: true
draft: false
deleted: null
---`

    const fm = parseFrontmatter(content)
    expect(fm).toEqual({
      published: true,
      draft: false,
      deleted: null,
    })
  })

  test("parses numbers", () => {
    const content = `---
count: 42
price: 9.99
---`

    const fm = parseFrontmatter(content)
    expect(fm).toEqual({
      count: 42,
      price: 9.99,
    })
  })

  test("returns null for content without frontmatter", () => {
    const content = "Just some text without frontmatter."
    expect(parseFrontmatter(content)).toBeNull()
  })

  test("parses multiline blocks with preserved indentation", () => {
    const content = `---
summary: |
  first line
    indented line
  final line

status: published
---`

    const fm = parseFrontmatter(content)
    expect(fm).toEqual({
      summary: "first line\n  indented line\nfinal line\n",
      status: "published",
    })
  })

  test("parses CRLF frontmatter", () => {
    const content = "---\r\ntitle: Hello\r\nstatus: published\r\n---\r\n\r\nBody"
    const fm = parseFrontmatter(content)

    expect(fm).toEqual({
      title: "Hello",
      status: "published",
    })
  })
})

describe("parseFrontmatterStrict", () => {
  test("throws when opening fence is not closed", () => {
    expect(() => parseFrontmatterStrict("---\ntitle: test\nbody: value")).toThrow(
      "opening frontmatter fence is not closed"
    )
  })

  test("throws when fence appears after non-frontmatter content", () => {
    expect(() => parseFrontmatterStrict("Hello\n---\ntitle: test\n---\n")).toThrow(
      "frontmatter fence found after non-frontmatter content"
    )
  })

  test("throws when opening fence is not followed by newline", () => {
    expect(() => parseFrontmatterStrict("---title: test\n---\n")).toThrow(
      "opening frontmatter fence must be followed by a newline"
    )
  })
})

describe("parseFrontmatterPickStrict", () => {
  test("returns only the requested keys", () => {
    const content = "---\na: 1\nb: [x]\nc: 3\n---\n"
    expect(parseFrontmatterPickStrict(content, ["b", "missing"])).toEqual({ b: ["x"] })
  })
})

describe("readFrontmatterStrict", () => {
  test("reports a file that cannot be read, rather than missing frontmatter", async () => {
    const error = await readFrontmatterStrict("/no/such/file.md").catch((e: unknown) => e)
    expect(error).toMatchObject({ code: "ENOENT" })
    expect(error).not.toBeInstanceOf(FrontmatterParseError)
  })
})
