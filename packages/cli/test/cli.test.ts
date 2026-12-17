import { describe, test, expect } from "bun:test"
import path from "node:path"
import { mkdtemp, mkdir, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"

const CLI_PATH = path.join(import.meta.dir, "../src/cli.ts")
const PROJECT_DIR = path.join(import.meta.dir, "fixtures/project")

async function runCli(
  args: string[],
  cwd: string = PROJECT_DIR
): Promise<{ stdout: string; stderr: string; exitCode: number }> {
  const proc = Bun.spawn(["bun", CLI_PATH, ...args], {
    cwd,
    stdout: "pipe",
    stderr: "pipe",
  })
  const [stdout, stderr, exitCode] = await Promise.all([
    new Response(proc.stdout).text(),
    new Response(proc.stderr).text(),
    proc.exited,
  ])
  return { stdout, stderr, exitCode }
}

describe("piq CLI", () => {
  test("skill prints the bundled agent skill without requiring a config", async () => {
    const { stdout, stderr, exitCode } = await runCli(["skill"], import.meta.dir)
    expect(exitCode).toBe(0)
    expect(stderr).toBe("")
    expect(stdout).toStartWith("---\nname: piq\n")
    expect(stdout).toContain("# piq")
  })

  test("lists collections when run without arguments", async () => {
    const { stdout, exitCode } = await runCli([])
    expect(exitCode).toBe(0)
    expect(stdout).toContain("notes")
    expect(stdout).toContain("scan:   year, slug")
  })

  test("--schema shows scan, filter, and select fields", async () => {
    const { stdout, exitCode } = await runCli(["notes", "--schema"])
    expect(exitCode).toBe(0)
    expect(stdout).toContain("scan:   year, slug")
    expect(stdout).toContain("filter: title, status, priority")
    expect(stdout).toContain("frontmatter.title")
  })

  test("queries with scan, filter, and select as JSON lines", async () => {
    const { stdout, exitCode } = await runCli([
      "notes",
      "--scan", "year=2024",
      "--filter", "status=published",
      "--select", "params.slug,frontmatter.title",
    ])
    expect(exitCode).toBe(0)
    const rows = stdout.trim().split("\n").map((line) => JSON.parse(line))
    expect(rows).toEqual([{ slug: "first-note", title: "First Note" }])
  })

  test("filter values are coerced to JSON primitives", async () => {
    const { stdout, exitCode } = await runCli([
      "notes",
      "--filter", "priority=3",
      "--select", "params.slug",
    ])
    expect(exitCode).toBe(0)
    expect(JSON.parse(stdout.trim())).toEqual({ slug: "third-note" })
  })

  test("sorts and limits results", async () => {
    const { stdout, exitCode } = await runCli([
      "notes",
      "--sort", "frontmatter.priority:desc",
      "--limit", "2",
      "--select", "params.slug",
    ])
    expect(exitCode).toBe(0)
    const rows = stdout.trim().split("\n").map((line) => JSON.parse(line))
    expect(rows).toEqual([{ slug: "third-note" }, { slug: "first-note" }])
  })

  test("--table renders aligned columns", async () => {
    const { stdout, exitCode } = await runCli([
      "notes",
      "--sort", "params.slug",
      "--select", "params.slug,frontmatter.status",
      "--table",
    ])
    expect(exitCode).toBe(0)
    const lines = stdout.trimEnd().split("\n")
    expect(lines[0]).toMatch(/^slug\s+status$/)
    expect(lines.length).toBe(5) // header + separator + 3 rows
  })

  test("finds config from a nested working directory", async () => {
    const { stdout, exitCode } = await runCli(
      ["notes", "--select", "params.slug"],
      path.join(PROJECT_DIR, "content/2024")
    )
    expect(exitCode).toBe(0)
    expect(stdout.trim().split("\n").length).toBe(3)
  })

  test("errors on unknown collection with available names", async () => {
    const { stderr, exitCode } = await runCli(["nope", "--select", "params.slug"])
    expect(exitCode).toBe(1)
    expect(stderr).toContain("Unknown collection 'nope'")
    expect(stderr).toContain("notes")
  })

  test("errors when --select is missing, pointing at --schema", async () => {
    const { stderr, exitCode } = await runCli(["notes"])
    expect(exitCode).toBe(1)
    expect(stderr).toContain("--select is required")
    expect(stderr).toContain("piq notes --schema")
  })
})

describe("constraint operators", () => {
  async function slugs(args: string[]): Promise<string[]> {
    const { stdout, stderr, exitCode } = await runCli([
      "notes",
      ...args,
      "--sort", "params.slug",
      "--select", "params.slug",
      "--raw",
    ])
    expect(stderr).toBe("")
    expect(exitCode).toBe(0)
    return stdout.split("\n").filter(Boolean)
  }

  test("field=value is an exact match", async () => {
    expect(await slugs(["--filter", "status=draft"])).toEqual(["second-note"])
    expect(await slugs(["--filter", "status=Draft"])).toEqual([])
  })

  test(":eq is the same as field=value", async () => {
    expect(await slugs(["--filter", "status:eq=draft"])).toEqual(["second-note"])
    expect(await slugs(["--filter", "priority:eq=3"])).toEqual(["third-note"])
  })

  test(":ieq matches exactly, ignoring case", async () => {
    expect(await slugs(["--filter", "status:ieq=DRAFT"])).toEqual(["second-note"])
    expect(await slugs(["--filter", "title:ieq=second"])).toEqual([])
  })

  test(":ieq coerces numbers like :eq", async () => {
    expect(await slugs(["--filter", "priority:ieq=3"])).toEqual(["third-note"])
  })

  test(":contains substring-matches case-sensitively", async () => {
    expect(await slugs(["--filter", "title:contains=Note"])).toEqual([
      "first-note",
      "second-note",
      "third-note",
    ])
    expect(await slugs(["--filter", "title:contains=note"])).toEqual([])
  })

  test(":icontains substring-matches ignoring case", async () => {
    expect(await slugs(["--filter", "title:icontains=SECOND"])).toEqual(["second-note"])
  })

  test(":icontains matches string-array elements", async () => {
    expect(await slugs(["--filter", "tags:icontains=ALPHA"])).toEqual(["third-note"])
  })

  test("scan supports every operator", async () => {
    expect(await slugs(["--scan", "slug=first-note"])).toEqual(["first-note"])
    expect(await slugs(["--scan", "slug:eq=first-note"])).toEqual(["first-note"])
    expect(await slugs(["--scan", "slug:ieq=FIRST-NOTE"])).toEqual(["first-note"])
    expect(await slugs(["--scan", "slug:contains=FIRST"])).toEqual([])
    expect(await slugs(["--scan", "slug:icontains=FIRST"])).toEqual(["first-note"])
  })

  test("scan and filter operators combine", async () => {
    expect(
      await slugs([
        "--scan", "year:eq=2024",
        "--filter", "title:icontains=note",
        "--filter", "status:ieq=PUBLISHED",
      ])
    ).toEqual(["first-note"])
  })

  test("values may contain = and : without being misparsed", async () => {
    expect(await slugs(["--filter", "title:contains=a=b:c"])).toEqual([])
  })

  test("zero rows is a clean empty result, no stderr noise", async () => {
    const { stdout, stderr, exitCode } = await runCli([
      "notes",
      "--filter", "title=Note",
      "--select", "params.slug",
    ])
    expect(exitCode).toBe(0)
    expect(stdout.trim()).toBe("")
    expect(stderr.trim()).toBe("")
  })

  test("the removed ~= syntax errors with its replacement", async () => {
    const { stderr, exitCode } = await runCli([
      "notes",
      "--filter", "title~=Note",
      "--select", "params.slug",
    ])
    expect(exitCode).toBe(1)
    expect(stderr).toContain("--filter title~=Note is no longer supported")
    expect(stderr).toContain("--filter title:contains=Note")
  })

  test("unknown operators error with the valid operators", async () => {
    const { stderr, exitCode } = await runCli([
      "notes",
      "--scan", "slug:like=first",
      "--select", "params.slug",
    ])
    expect(exitCode).toBe(1)
    expect(stderr).toContain("Unknown operator 'like' in --scan slug:like=first")
    expect(stderr).toContain("eq, ieq, contains, icontains")
  })

  test("a missing field or = errors with the expected form", async () => {
    for (const input of [":ieq=x", "title"]) {
      const { stderr, exitCode } = await runCli(["notes", "--filter", input, "--select", "params.slug"])
      expect(exitCode).toBe(1)
      expect(stderr).toContain("--filter expects field[:op]=value")
    }
  })

  test("--help documents the operators", async () => {
    const { stdout, exitCode } = await runCli(["--help"])
    expect(exitCode).toBe(0)
    expect(stdout).toContain("--filter k[:op]=v")
    expect(stdout).toContain("icontains")
  })
})

describe("raw output", () => {
  test("--raw prints one plain value per line", async () => {
    const { stdout, exitCode } = await runCli([
      "notes",
      "--sort", "params.slug",
      "--select", "file.path",
      "--raw",
    ])
    expect(exitCode).toBe(0)
    expect(stdout).toBe(
      "content/2024/first-note.md\ncontent/2024/second-note.md\ncontent/2025/third-note.md\n"
    )
  })

  test("--raw0 separates values with NUL and emits no newline", async () => {
    const { stdout, exitCode } = await runCli([
      "notes",
      "--scan", "year=2025",
      "--select", "file.path",
      "--raw0",
    ])
    expect(exitCode).toBe(0)
    expect(stdout).toBe("content/2025/third-note.md\0")
  })

  test("--raw renders non-string primitives", async () => {
    const { stdout, exitCode } = await runCli([
      "notes",
      "--filter", "priority=3",
      "--select", "frontmatter.priority",
      "--raw",
    ])
    expect(exitCode).toBe(0)
    expect(stdout).toBe("3\n")
  })

  test("null prints as an empty value", async () => {
    const { stdout, exitCode } = await runCli([
      "notes",
      "--scan", "year=2025",
      "--select", "frontmatter.summary",
      "--raw",
    ])
    expect(exitCode).toBe(0)
    expect(stdout).toBe("\n")
  })

  test("--raw rejects an array value, pointing at --json", async () => {
    const { stderr, exitCode } = await runCli([
      "notes",
      "--scan", "year=2025",
      "--select", "frontmatter.tags",
      "--raw",
    ])
    expect(exitCode).toBe(1)
    expect(stderr).toContain("got an array")
    expect(stderr).toContain("--json")
  })

  test("--raw rejects more than one --select path", async () => {
    const { stderr, exitCode } = await runCli([
      "notes",
      "--select", "params.slug,file.path",
      "--raw",
    ])
    expect(exitCode).toBe(1)
    expect(stderr).toContain("--raw expects exactly one --select path")
  })

  test("--raw rejects a wildcard that expands to several values", async () => {
    const { stderr, exitCode } = await runCli(["notes", "--select", "params.*", "--raw"])
    expect(exitCode).toBe(1)
    expect(stderr).toContain("--raw expects one value per row")
  })

  test("output modes cannot be combined", async () => {
    const { stderr, exitCode } = await runCli([
      "notes",
      "--select", "file.path",
      "--raw",
      "--json",
    ])
    expect(exitCode).toBe(1)
    expect(stderr).toContain("mutually exclusive")
  })

  test("--raw delivers output beyond the 64 KiB pipe buffer to a slow reader", async () => {
    const dir = await mkdtemp(path.join(tmpdir(), "piq-large-"))
    try {
      await mkdir(path.join(dir, "docs"))
      const count = 2000
      for (let i = 0; i < count; i++) {
        await writeFile(path.join(dir, "docs", `doc-${String(i).padStart(4, "0")}-${"x".repeat(40)}.md`), "")
      }
      await writeFile(
        path.join(dir, "piq.config.ts"),
        `import { z } from ${JSON.stringify(import.meta.resolve("zod"))}
import { defineConfig } from ${JSON.stringify(path.join(import.meta.dir, "../src/config.ts"))}
import { fileMarkdown } from ${JSON.stringify(path.join(import.meta.dir, "../../resolvers/src/index.ts"))}
export default defineConfig({
  collections: { docs: fileMarkdown({ base: "docs", path: "{slug}.md", frontmatter: z.object({}) }) },
})
`
      )

      // Bun.spawn drains its pipes eagerly, so a shell pipeline supplies the
      // slow reader that lets the CLI's stdout back up
      const proc = Bun.spawn(
        ["sh", "-c", `bun "$0" docs --select file.path --raw | (sleep 0.5; cat)`, CLI_PATH],
        { cwd: dir, stdout: "pipe", stderr: "pipe" }
      )
      const [stdout, exitCode] = await Promise.all([new Response(proc.stdout).text(), proc.exited])

      expect(exitCode).toBe(0)
      expect(stdout.length).toBeGreaterThan(65536)
      expect(stdout.split("\n").filter(Boolean)).toHaveLength(count)
    } finally {
      await rm(dir, { recursive: true, force: true })
    }
  })

  test("zero rows print nothing", async () => {
    const { stdout, stderr, exitCode } = await runCli([
      "notes",
      "--filter", "title=Note",
      "--select", "file.path",
      "--raw",
    ])
    expect(exitCode).toBe(0)
    expect(stdout).toBe("")
    expect(stderr.trim()).toBe("")
  })
})

describe("path validation and file.path", () => {
  test("selecting file.path returns the source file path", async () => {
    const { stdout, exitCode } = await runCli([
      "notes",
      "--scan", "year=2025",
      "--select", "params.slug,file.path",
    ])
    expect(exitCode).toBe(0)
    expect(JSON.parse(stdout.trim())).toEqual({
      slug: "third-note",
      path: "content/2025/third-note.md",
    })
  })

  test("unknown select path errors with the valid paths", async () => {
    const { stderr, exitCode } = await runCli(["notes", "--select", "path"])
    expect(exitCode).toBe(1)
    expect(stderr).toContain("Unknown select path 'path'")
    expect(stderr).toContain("file.path")
  })

  test("unknown sort path errors", async () => {
    const { stderr, exitCode } = await runCli([
      "notes",
      "--sort", "frontmatter.updated:desc",
      "--select", "params.slug",
    ])
    expect(exitCode).toBe(1)
    expect(stderr).toContain("Unknown sort path 'frontmatter.updated'")
  })

  test("namespace wildcards remain valid", async () => {
    const { exitCode } = await runCli(["notes", "--select", "params.*"])
    expect(exitCode).toBe(0)
  })
})
