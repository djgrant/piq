import { afterAll, beforeAll, describe, expect, test } from "bun:test"
import { mkdtemp, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"
import { from, type StandardSchema } from "piqit"
import { z } from "zod"
import { fileMarkdown } from "../src/resolvers/file-markdown.js"

// spec/engine covers how queries behave. These tests cover what is specific to
// this resolver: the shape of its results, its metadata, and which files it
// opens.

const FIXTURES_PATH = path.join(import.meta.dir, "fixtures/posts")

function createSchema<T>(): StandardSchema<T> {
  return {
    "~standard": { version: 1, vendor: "test", validate: (value) => ({ value: value as T }) },
  }
}

const post = z.object({ title: z.string(), status: z.enum(["draft", "published"]) })

describe("resolve", () => {
  const resolver = fileMarkdown({
    base: FIXTURES_PATH,
    path: "{year}/{slug}.md",
    frontmatter: post,
    body: { html: true, headings: true },
  })

  test("groups values by namespace", async () => {
    const results = await resolver.resolve({
      scan: { year: "2024" },
      filter: { status: "published" },
      select: ["params.slug", "frontmatter.title", "body.headings"],
    })
    expect(results).toHaveLength(1)
    expect(results[0]).toMatchObject({
      params: { slug: "hello-world" },
      frontmatter: { title: "Hello World" },
      body: { headings: [{ depth: 1, text: "Welcome to My Blog", slug: "welcome-to-my-blog" }, {}, {}] },
    })
  })

  test("leaves out namespaces that are not selected", async () => {
    const results = await resolver.resolve({ select: ["params.slug"] })
    expect(results).toHaveLength(3)
    for (const result of results) expect(Object.keys(result)).toEqual(["params"])
  })

  test("a relative base starts at the working directory", async () => {
    const base = path.relative(process.cwd(), FIXTURES_PATH)
    const relative = fileMarkdown({ base, path: "{year}/{slug}.md", frontmatter: post })
    const results = await relative.resolve({ scan: { year: "2023" }, select: ["file.path"] })
    expect(results).toEqual([{ file: { path: `${base.replaceAll(path.sep, "/")}/2023/old-post.md` } }])
  })
})

test("rejects an undefined filter value, which JSON would drop", async () => {
  const resolver = fileMarkdown({ base: FIXTURES_PATH, path: "{year}/{slug}.md", frontmatter: post })
  const result = resolver.resolve({ filter: { title: undefined }, select: ["params.slug"] })
  await expect(result).rejects.toThrow("The filter for 'title' is undefined")
})

describe("describe", () => {
  const options = { base: "posts", path: "{slug}.md" } as const

  test("gives the collection as data", () => {
    const resolver = fileMarkdown({ ...options, frontmatter: post, body: { raw: true, html: false } })
    expect(resolver.describe?.()).toEqual({
      base: "posts",
      path: "{slug}.md",
      fields: [{ name: "title", type: "string" }, { name: "status", type: "string" }],
      body: ["raw"],
    })
  })

  test("leaves out fields that the schema cannot list", () => {
    const resolver = fileMarkdown({ ...options, frontmatter: createSchema<{ title: string }>() })
    expect(resolver.describe?.()).toEqual({ base: "posts", path: "{slug}.md" })
  })
})

describe("early termination", () => {
  let base: string
  const kindSchema = createSchema<{ kind: string }>()

  beforeAll(async () => {
    base = await mkdtemp(path.join(tmpdir(), "piq-early-"))
    for (let i = 0; i < 200; i++) {
      const id = String(i).padStart(3, "0")
      // Reading a file without frontmatter throws, so these prove which files
      // a query opened
      const text = i < 100 ? "unreadable" : `---\nkind: ${i % 10 === 0 ? "invoice" : "other"}\n---\n`
      await writeFile(path.join(base, `${id}.md`), text)
    }
  })
  afterAll(() => rm(base, { recursive: true, force: true }))

  const query = () =>
    from(
      fileMarkdown({ base, path: "{id}.md", frontmatter: kindSchema })
    ).filter({ kind: "invoice" })

  test("stops reading once the limit is met in path order", async () => {
    const rows = await query().sort("params.id", "desc").limit(2).select("params.id").exec()
    expect(rows).toEqual([{ id: "190" }, { id: "180" }])
  })

  test("single() stops after the first match", async () => {
    const row = await query().sort("params.id", "desc").select("params.id").single().exec()
    expect(row).toEqual({ id: "190" })
  })

  test("an offset does not open the files that it leaves out", async () => {
    const all = from(fileMarkdown({ base, path: "{id}.md", frontmatter: kindSchema, body: { raw: true } }))
    const rows = await all
      .sort("params.id")
      .offset(100)
      .limit(2)
      .select("params.id", "frontmatter.kind", "body.raw")
      .exec()
    expect(rows).toEqual([
      { id: "100", kind: "invoice", raw: "" },
      { id: "101", kind: "other", raw: "" },
    ])
  })

  test("an offset works with a copy of the resolver that runs its own code", async () => {
    const resolver = fileMarkdown({ base, path: "{id}.md", frontmatter: kindSchema })
    const copy: typeof resolver = { ...resolver, resolve: (spec) => resolver.resolve(spec) }
    const rows = await from(copy).sort("params.id").offset(3).limit(2).select("params.id").exec()
    expect(rows).toEqual([{ id: "003" }, { id: "004" }])
  })

  test("reads every file when sorting by frontmatter", async () => {
    const result = query().sort("frontmatter.kind").limit(1).select("params.id").exec()
    await expect(result).rejects.toThrow("missing YAML frontmatter block")
  })
})
