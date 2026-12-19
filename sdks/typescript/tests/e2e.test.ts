/**
 * Checks the query builder and the file resolver working together.
 *
 * spec/engine covers how queries behave, so these tests cover only what the
 * TypeScript API adds.
 */

import { describe, expect, test } from "bun:test"
import path from "node:path"
import { fileMarkdown } from "piqit/resolvers"
import { piq } from "piqit"
import { z } from "zod"

const posts = fileMarkdown({
  base: path.join(import.meta.dir, "fixtures/posts"),
  path: "{year}/{slug}.md",
  frontmatter: z.object({
    title: z.string(),
    status: z.enum(["draft", "published"]),
    tags: z.array(z.string()),
  }),
  body: { html: true, headings: true },
})

describe("piq with fileMarkdown", () => {
  test("returns flat rows named by the last path segment", async () => {
    const rows = await piq
      .from(posts)
      .scan({ year: "2024" })
      .filter({ status: "published" })
      .select("params.slug", "frontmatter.title", "frontmatter.tags")
      .exec()
    expect(rows).toEqual([
      { slug: "hello-world", title: "Hello World", tags: ["intro", "tutorial"] },
    ])
  })

  test("renames fields with aliases", async () => {
    const rows = await piq
      .from(posts)
      .scan({ year: "2023" })
      .select({ postSlug: "params.slug", postTitle: "frontmatter.title" })
      .exec()
    expect(rows).toEqual([{ postSlug: "old-post", postTitle: "Old Post" }])
  })

  test("expands wildcards from several namespaces", async () => {
    const row = await piq
      .from(posts)
      .scan({ slug: "hello-world" })
      .select("params.*", "frontmatter.*", "body.*")
      .single()
      .execOrThrow()
    expect(Object.keys(row).sort()).toEqual([
      "date", "headings", "html", "slug", "status", "tags", "title", "year",
    ])
  })

  test("repeated filters on a field all have to match", async () => {
    const published = piq.from(posts).filter({ status: "published" })
    const rows = await published
      .filter({ status: { not: "draft" } })
      .sort("params.slug")
      .select("params.slug")
      .exec()
    expect(rows).toEqual([{ slug: "hello-world" }, { slug: "old-post" }])
    expect(await published.filter({ status: "draft" }).select("params.slug").exec()).toEqual([])
  })

  test("streams rows in order", async () => {
    const slugs: string[] = []
    const query = piq.from(posts).sort("params.slug", "desc").select("params.slug")
    for await (const { slug } of query.stream()) slugs.push(slug)
    expect(slugs).toEqual(["old-post", "hello-world", "draft-post"])
  })

  test("single() gives undefined or throws when nothing matches", async () => {
    const none = piq.from(posts).scan({ year: "9999" }).select("params.slug").single()
    expect(await none.exec()).toBeUndefined()
    await expect(none.execOrThrow()).rejects.toThrow("Query returned no results")
  })
})
