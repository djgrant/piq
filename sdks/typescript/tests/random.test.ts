/**
 * Runs random queries through `fileMarkdown`, which uses the Rust engine, and
 * through `staticContent`, which has its own matching rules in TypeScript.
 * Both must return the same rows for the same documents.
 *
 * `PIQ_RANDOM_CASES` sets how many cases to run.
 */

import { expect, test } from "bun:test"
import * as fc from "fast-check"
import { mkdtemp, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"
import { from, staticContent, type StandardSchema } from "piqit"
import { fileMarkdown } from "piqit/resolvers"

const numRuns = Number(process.env.PIQ_RANDOM_CASES ?? 300)

const anySchema: StandardSchema<Record<string, unknown>> = {
  "~standard": {
    version: 1,
    vendor: "random",
    validate: (value) => ({ value: value as Record<string, unknown> }),
  },
}

const slugs = ["a", "A-b", "b", "9", "10", "null", "true", "é", "É-x", "x y", "🎉", "ﬀ"]
const strings = ["", "a", "A", "Ab", "9", "10", "5a", "null", "true", "é", "É", "İ", "ß", "ΟΔΟΣ", "οδος", "🎉", "ﬀ"]
const fields = ["title", "n", "tags"]

const scalar = fc.oneof(
  fc.constantFrom(...strings),
  fc.constantFrom(-3, 0, 1.5, 9, 10, 1e21),
  fc.boolean(),
  fc.constant(null)
)
const fieldValue = fc.oneof(
  { weight: 4, arbitrary: scalar },
  { weight: 1, arbitrary: fc.array(scalar, { maxLength: 3 }) }
)
const documents = fc.uniqueArray(
  fc.record({
    slug: fc.constantFrom(...slugs),
    frontmatter: fc.dictionary(fc.constantFrom(...fields), fieldValue),
    body: fc.constantFrom("", "a", "B"),
  }),
  // Some file systems cannot store names that differ only in case
  { selector: ({ slug }) => slug.toLowerCase(), maxLength: 12 }
)

const constraint = (value: fc.Arbitrary<unknown>) =>
  fc.oneof(
    value,
    fc.constant(undefined),
    fc.record(
      {
        equals: fc.oneof({ weight: 9, arbitrary: value }, { weight: 1, arbitrary: fc.constant(undefined) }),
        ignoreCase: fc.constantFrom(true, false, undefined),
      },
      { requiredKeys: ["equals"] }
    ),
    fc.record(
      { contains: fc.constantFrom(...strings), ignoreCase: fc.boolean() },
      { requiredKeys: ["contains"] }
    )
  )
const paths = ["params.slug", "body.raw", ...fields.map((field) => `frontmatter.${field}`)]
const query = fc.record({
  scan: fc.dictionary(
    fc.constantFrom("slug", "slug", "slug", "missing"),
    constraint(fc.oneof(fc.constantFrom(...slugs), fc.constantFrom(9, 10, true, null))),
    { maxKeys: 1 }
  ),
  filter: fc.dictionary(fc.constantFrom(...fields), constraint(scalar), { maxKeys: 2 }),
  select: fc.uniqueArray(fc.constantFrom(...paths, "params.*", "frontmatter.*", "body.*"), {
    minLength: 1,
  }),
  sort: fc.array(fc.tuple(fc.constantFrom(...paths), fc.constantFrom("asc", "desc")), {
    maxLength: 3,
  }),
  limit: fc.option(fc.nat(6), { nil: undefined }),
})

/** Writes a value as YAML. The strings above need no escapes. */
function toYaml(value: unknown): string {
  return Array.isArray(value) ? `[${value.map(toYaml).join(", ")}]` : JSON.stringify(value)
}

test("staticContent returns the same rows as fileMarkdown", async () => {
  await fc.assert(
    fc.asyncProperty(documents, fc.array(query, { minLength: 1, maxLength: 5 }), async (docs, queries) => {
      const base = await mkdtemp(path.join(tmpdir(), "piq-random-"))
      try {
        for (const { slug, frontmatter, body } of docs) {
          const yaml = Object.entries(frontmatter).map(([key, value]) => `${key}: ${toYaml(value)}\n`)
          await writeFile(path.join(base, `${slug}.md`), `---\n${yaml.join("")}---\n${body}`)
        }
        // Content is exported in path order, which staticContent keeps
        const name = (doc: { slug: string }) => `${doc.slug}.md`
        const exported = [...docs]
          .sort((a, b) => (name(a) < name(b) ? -1 : 1))
          .map(({ slug, frontmatter, body }) => ({ params: { slug }, frontmatter, body: { raw: body } }))
        const files = fileMarkdown({
          base,
          path: "{slug}.md",
          frontmatter: anySchema,
          body: { raw: true },
        })

        for (const { scan, filter, select, sort, limit } of queries) {
          // The queries are plain data, so the builder's static types do not apply
          const run = async (resolver: any) => {
            let builder = (from(resolver) as any).scan(scan).filter(filter)
            for (const [path, direction] of sort) builder = builder.sort(path, direction)
            if (limit !== undefined) builder = builder.limit(limit)
            const aliases = Object.fromEntries(select.map((path) => [path, path]))
            try {
              return { rows: JSON.parse(JSON.stringify(await builder.select(aliases).exec())) }
            } catch {
              return "error"
            }
          }
          expect(await run(staticContent(exported))).toEqual(await run(files))
        }
      } finally {
        await rm(base, { recursive: true, force: true })
      }
    }),
    { numRuns }
  )
}, 60 * 60 * 1000)
