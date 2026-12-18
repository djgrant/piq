import { describe, expect, test } from "bun:test"
import { compilePattern } from "../src/path-pattern"

describe("compilePattern", () => {
  test("extracts param names", () => {
    const pattern = compilePattern("{year}/{slug}.md")
    expect(pattern.paramNames).toEqual(["year", "slug"])
  })

  test("generates glob with no constraints", () => {
    const pattern = compilePattern("{year}/{slug}.md")
    expect(pattern.toGlob()).toBe("*/*.md")
  })

  test("generates glob with partial constraints", () => {
    const pattern = compilePattern("{year}/{slug}.md")
    expect(pattern.toGlob({ year: "2024" })).toBe("2024/*.md")
  })

  test("generates glob with full constraints", () => {
    const pattern = compilePattern("{year}/{slug}.md")
    expect(pattern.toGlob({ year: "2024", slug: "hello" })).toBe("2024/hello.md")
  })

  test("matches path and extracts params", () => {
    const pattern = compilePattern("{year}/{slug}.md")
    const params = pattern.match("2024/hello-world.md")
    expect(params).toEqual({ year: "2024", slug: "hello-world" })
  })

  test("returns null for non-matching path", () => {
    const pattern = compilePattern("{year}/{slug}.md")
    expect(pattern.match("invalid")).toBeNull()
    expect(pattern.match("2024/nested/path.md")).toBeNull()
  })

  test("builds path from params", () => {
    const pattern = compilePattern("{year}/{slug}.md")
    expect(pattern.build({ year: "2024", slug: "hello" })).toBe("2024/hello.md")
  })

  test("handles complex patterns", () => {
    const pattern = compilePattern("{category}/{year}-{month}/{slug}.md")
    expect(pattern.paramNames).toEqual(["category", "year", "month", "slug"])
    expect(pattern.toGlob()).toBe("*/*-*/*.md")
    expect(pattern.match("tech/2024-01/my-post.md")).toEqual({
      category: "tech",
      year: "2024",
      month: "01",
      slug: "my-post",
    })
  })

  test("matches multi-param filenames with hyphenated trailing value", () => {
    const pattern = compilePattern("{status}/wp-{priority}-{name}.md")
    expect(pattern.match("todo/wp-1-build-feature.md")).toEqual({
      status: "todo",
      priority: "1",
      name: "build-feature",
    })
  })

  test("optional segment params are extracted when present, omitted when absent", () => {
    const pattern = compilePattern("{date}< {time}> - {slug}.md")
    expect(pattern.paramNames).toEqual(["date", "time", "slug"])
    expect(pattern.match("2024-01-05 09-30-00 - hello.md")).toEqual({
      date: "2024-01-05",
      time: "09-30-00",
      slug: "hello",
    })
    expect(pattern.match("2024-01-05 - hello.md")).toEqual({
      date: "2024-01-05",
      slug: "hello",
    })
  })

  test("toGlobs enumerates optional segment variants", () => {
    const pattern = compilePattern("{date}< {time}> - {slug}.md")
    expect(pattern.toGlobs().sort()).toEqual(["* * - *.md", "* - *.md"])
  })

  test("toGlobs prunes variants that omit a constrained param", () => {
    const pattern = compilePattern("{date}< {time}> - {slug}.md")
    expect(pattern.toGlobs({ time: "09-30-00" })).toEqual(["* 09-30-00 - *.md"])
  })

  test("toGlobs keeps a wildcard for operator constraints but still prunes omitting variants", () => {
    const pattern = compilePattern("{date}< {time}> - {slug}.md")
    expect(pattern.toGlobs({ time: { contains: "09" } })).toEqual(["* * - *.md"])
    expect(pattern.toGlobs({ date: "2024-01-05", slug: { contains: "x" } }).sort()).toEqual([
      "2024-01-05 * - *.md",
      "2024-01-05 - *.md",
    ])
  })

  test("toGlob throws when optional segments produce multiple variants", () => {
    const pattern = compilePattern("{date}< {time}> - {slug}.md")
    expect(() => pattern.toGlob()).toThrow("toGlobs()")
  })

  test("build omits optional segment when its params are missing", () => {
    const pattern = compilePattern("{date}< {time}> - {slug}.md")
    expect(pattern.build({ date: "2024-01-05", slug: "hello" })).toBe(
      "2024-01-05 - hello.md"
    )
    expect(pattern.build({ date: "2024-01-05", time: "09-30-00", slug: "hello" })).toBe(
      "2024-01-05 09-30-00 - hello.md"
    )
  })

  test("escapes glob special characters in literals and constrained values", () => {
    const pattern = compilePattern("{date} - {from} [{id}].md")
    expect(pattern.toGlobs()).toEqual(["* - * \\[*\\].md"])
    expect(pattern.match("2024-01-05 - alice [abc123].md")).toEqual({
      date: "2024-01-05",
      from: "alice",
      id: "abc123",
    })
  })

  test("rejects unclosed and nested optional segments", () => {
    expect(() => compilePattern("{date}< {time} - {slug}.md")).toThrow("Unclosed")
    expect(() => compilePattern("{a}<b<c>>.md")).toThrow("Nested")
  })

  test("matches TASK-style filename params with hyphenated title", () => {
    const pattern = compilePattern("TASK-{num}-{title}.md")
    expect(pattern.match("TASK-123-title-which-may-include-hyphens.md")).toEqual({
      num: "123",
      title: "title-which-may-include-hyphens",
    })
  })

  test("supports constrained params with inline token regex", () => {
    const pattern = compilePattern("TASK-{num:\\d+}-{slug}.md")

    expect(pattern.match("TASK-003-reject-blank-titles-in-create-command.md")).toEqual({
      num: "003",
      slug: "reject-blank-titles-in-create-command",
    })
    expect(pattern.match("TASK-abc-reject-blank-titles-in-create-command.md")).toBeNull()
  })
})
