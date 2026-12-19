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
import * as engine from "../src/engine.js"
import { checkConstraints } from "../src/resolvers/filter.js"

const numRuns = Number(process.env.PIQ_RANDOM_CASES ?? 300)

const anySchema: StandardSchema<Record<string, unknown>> = {
  "~standard": {
    version: 1,
    vendor: "random",
    validate: (value) => ({ value: value as Record<string, unknown> }),
  },
}

const slugs = ["a", "A-b", "b", "9", "10", "null", "true", "é", "É-x", "x y", "🎉", "ﬀ", "0x9", "1e1", "09", " 9", "party art", "a日b"]
const strings = [
  "", "a", "A", "Ab", "9", "10", "5a", "null", "true", "é", "É", "İ", "ß", "ΟΔΟΣ", "οδος", "🎉", "ﬀ",
  "party art", "Art", "xa a a", "a a", "日本art", "本", "❤\ufe0fa", "e\u0301", "e\u0301a", "e", "a+", "+", " ",
]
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

const ignoreCase = fc.constantFrom(true, false, undefined)
const words = strings.filter((text) => text.trim() !== "")

/** Makes any valid constraint. Each of `bounds` makes one type of bound. */
const constraint = (value: fc.Arbitrary<unknown>, bounds: Array<fc.Arbitrary<unknown>>) =>
  fc.letrec((tie) => ({
    any: fc.oneof(
      { maxDepth: 3 },
      value,
      fc.record({ equals: value, ignoreCase }, { requiredKeys: ["equals"] }),
      fc.record({ in: fc.array(value, { maxLength: 3 }), ignoreCase }, { requiredKeys: ["in"] }),
      fc.record({ contains: fc.constantFrom(...strings), ignoreCase }, { requiredKeys: ["contains"] }),
      fc.record({ word: fc.constantFrom(...words), ignoreCase }, { requiredKeys: ["word"] }),
      fc.record({ exists: fc.boolean() }),
      fc
        .tuple(
          fc.constantFrom(["gt"], ["gte"], ["lt"], ["lte"], ["gt", "lt"], ["gte", "lt"], ["gt", "lte"], ["gte", "lte"]),
          fc.oneof(...bounds.map((bound) => fc.tuple(bound, bound)))
        )
        .map(([names, values]) => Object.fromEntries(names.map((name, i) => [name, values[i]]))),
      fc.record({ not: tie("any") })
    ),
  })).any
const numbers = fc.constantFrom(-3, 0, 1.5, 9, 10, 1e21)
/** Undefined is an error in a filter, and no constraint in a scan. */
const orUndefined = (arbitrary: fc.Arbitrary<unknown>) =>
  fc.oneof({ weight: 19, arbitrary }, { weight: 1, arbitrary: fc.constant(undefined) })

const paths = ["params.slug", "body.raw", ...fields.map((field) => `frontmatter.${field}`)]
const query = fc.record({
  scan: fc.dictionary(
    fc.constantFrom("slug", "slug", "slug", "missing"),
    orUndefined(
      constraint(fc.oneof(fc.constantFrom(...slugs), fc.constantFrom(9, 10, true, null)), [
        fc.constantFrom(...slugs),
        numbers,
      ])
    ),
    { maxKeys: 1 }
  ),
  filter: fc.dictionary(
    fc.constantFrom(...fields, "missing"),
    orUndefined(constraint(scalar, [fc.constantFrom(...strings), numbers])),
    { maxKeys: 2 }
  ),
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

/** Makes objects with the right names, whose values are mostly wrong. */
const anyConstraint = fc.letrec((tie) => ({
  any: fc.oneof(
    { maxDepth: 3 },
    fc.constantFrom<unknown[]>("a", "", " ", "\ufeff", "\u0085", 1, true, null),
    fc.array(tie("any"), { maxLength: 2 }),
    fc.dictionary(
      fc.constantFrom(
        ...["equals", "contains", "word", "in", "not", "exists", "gt", "gte", "lt", "lte"],
        ...["ignoreCase", "contain"]
      ),
      tie("any"),
      { maxKeys: 3 }
    )
  ),
})).any

test("the same constraints are invalid as in the engine, without any documents", async () => {
  const base = await mkdtemp(path.join(tmpdir(), "piq-random-"))
  const collection = { base, path: "{slug}.md" }
  await fc.assert(
    fc.asyncProperty(fc.constantFrom("scan", "filter"), anyConstraint, async (stage, value) => {
      const query = { scan: {}, filter: {}, [stage]: { slug: value } }
      const isValid = await engine
        .query(base, collection, { ...query, select: ["params.slug"] })
        .then(() => true, () => false)
      const check = () => checkConstraints(query.scan, query.filter)
      if (isValid) check()
      else expect(check).toThrow("Invalid constraint")
    }),
    { numRuns: numRuns * 10 }
  )
  await rm(base, { recursive: true })
}, 60 * 60 * 1000)
