/**
 * Runs random queries through `fileMarkdown`, which uses the Rust engine, and
 * through `staticContent` and a custom resolver, which match in TypeScript.
 * All of them must return the same rows for the same documents.
 *
 * `PIQ_RANDOM_CASES` sets how many cases to run.
 */

import { expect, test } from "bun:test"
import * as fc from "fast-check"
import { mkdtemp, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"
import { from, staticContent, type ResolverQuery, type StandardSchema } from "piqit"
import { fileMarkdown } from "piqit/resolvers"
import * as engine from "../src/engine.js"
import { checkConstraints } from "../src/resolvers/filter.js"
import { parseSearch } from "../src/resolvers/search.js"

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
  { weight: 1, arbitrary: fc.array(scalar, { maxLength: 3 }) },
  {
    weight: 1,
    arbitrary: fc.dictionary(fc.constantFrom("a", "b"), fc.constantFrom(null, 0, "0"), {
      maxKeys: 2,
      noNullPrototype: true,
    }),
  }
)
const documents = fc.uniqueArray(
  fc.record({
    slug: fc.constantFrom(...slugs),
    frontmatter: fc.dictionary(fc.constantFrom(...fields), fieldValue),
    body: fc.constantFrom("", "a", "B", "party art", "The **Door** code", "door\ncode, É", "日本art 10", "e\u0301a ΟΔΟΣ"),
  }),
  // Some file systems cannot store names that differ only in case
  { selector: ({ slug }) => slug.toLowerCase(), maxLength: 12 }
)

/** Words and phrases, which can touch each other as in `"a b"c`. */
const searchText = fc
  .array(
    fc
      .tuple(
        fc.constantFrom(
          ...["a", "B", "art", "ART", "door", "Code", "code,", "**", "door code", "door\ncode", "Door \n code,", " code", "a a"],
          ...["é", "É", "e\u0301", "e\u0301a", "e", "10", "9", "true", "null", "ΟΔΟΣ", "本", "🎉", "❤", "ﬀ", "a+"]
        ),
        fc.boolean()
      )
      .map(([term, quoted]) => (quoted || /\s/.test(term) ? `"${term}"` : `${term} `)),
    { minLength: 1, maxLength: 3 }
  )
  .map((terms) => terms.join(""))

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

/** Makes an object of fields, or a group in which each item has a constraint. */
const conditions = (names: fc.Arbitrary<string>, constraint: fc.Arbitrary<unknown>, maxKeys: number) =>
  fc.oneof(
    { weight: 2, arbitrary: fc.dictionary(names, orUndefined(constraint), { maxKeys }) },
    {
      weight: 1,
      arbitrary: fc.letrec((tie) => ({
        group: fc
          .tuple(
            fc.constantFrom("any", "all"),
            fc.array(fc.oneof({ maxDepth: 3 }, tie("item"), tie("group")), { minLength: 1, maxLength: 3 })
          )
          .map(([name, items]) => ({ [name]: items })),
        item: fc.dictionary(names, constraint, { minKeys: 1, maxKeys }),
      })).group,
    }
  )

const paths = ["params.slug", "body.raw", ...fields.map((field) => `frontmatter.${field}`)]
const query = fc.record({
  // Each item is a call of scan(), filter() or search()
  scans: fc.array(
    conditions(
      fc.constant("slug"),
      constraint(fc.oneof(fc.constantFrom(...slugs), fc.constantFrom(9, 10, true, null)), [
        fc.constantFrom(...slugs),
        numbers,
      ]),
      1
    ),
    { maxLength: 2 }
  ),
  filters: fc.array(
    conditions(
      fc.constantFrom(...fields, "missing"),
      constraint(scalar, [fc.constantFrom(...strings), numbers]),
      2
    ),
    { maxLength: 2 }
  ),
  searches: fc.oneof(
    { weight: 3, arbitrary: fc.constant([]) },
    { weight: 1, arbitrary: fc.array(searchText, { minLength: 1, maxLength: 2 }) }
  ),
  select: fc.uniqueArray(fc.constantFrom(...paths, "params.*", "frontmatter.*", "body.*"), {
    minLength: 1,
  }),
  sort: fc.array(fc.tuple(fc.constantFrom(...paths), fc.constantFrom("asc", "desc")), {
    maxLength: 3,
  }),
  // With unique fields and no sort, every resolver has to give an error
  perGroup: fc.integer({min:1,max:4}),
  summary: fc.boolean(),
  numeric: fc.boolean(),
  limitBy: fc.oneof(
    fc.constant([]),
    fc.array(fc.constantFrom(...paths, "frontmatter.missing"), { minLength: 1, maxLength: 2 })
  ),
  offset: fc.option(fc.nat(6), { nil: undefined }),
  limit: fc.option(fc.nat(6), { nil: undefined }),
})

/**
 * Creates a resolver. Its records only have the fields that piq asks for. With
 * `searches`, the resolver applies the search and every other part of the query, and stops at
 * the limit.
 */
function customResolver(all: Array<Record<string, Record<string, unknown>>>, searches = false) {
  return {
    fields: ["params.slug", "body.raw", ...[...fields, "missing"].map((name) => `frontmatter.${name}`)],
    searches,
    resolve: async (query: ResolverQuery) => {
      const records = searches
        ? await staticContent(all).resolve({ ...query, select: ["params.*", "frontmatter.*", "body.*"] })
        : all
      return {
        records: records.map((record) => {
          const copy: typeof record = {}
          for (const [namespace, name] of query.fields.map((path) => path.split("."))) {
            const values = record[namespace] ?? {}
            if (name in values) copy[namespace] = { ...copy[namespace], [name]: values[name] }
          }
          return copy
        }),
      }
    },
  }
}

/** Writes a value as YAML. The strings above need no escapes. */
function toYaml(value: unknown): string {
  return Array.isArray(value) ? `[${value.map(toYaml).join(", ")}]` : JSON.stringify(value)
}

test("staticContent and a custom resolver return the same rows as fileMarkdown", async () => {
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

        for (const { scans, filters, searches, select, sort, limitBy, perGroup, summary, numeric, offset, limit } of queries) {
          // The queries are plain data, so the builder's static types do not apply
          const run = async (resolver: any) => {
            let builder = from(resolver) as any
            for (const scan of scans) builder = builder.scan(scan)
            for (const filter of filters) builder = builder.filter(filter)
            for (const search of searches) builder = builder.search(search)
            if (summary) {
              if (limitBy.length) builder = builder.groupBy(...limitBy)
              builder = builder.count().min("params.slug").max("params.slug")
              if (numeric) builder = builder.sum("frontmatter.n").avg("frontmatter.n")
              builder = builder.having({ count: { gte: 1 } }).sort("count", "desc")
            } else {
              for (const [path, direction] of sort) builder = builder.sort(path, direction)
              if (limitBy.length > 0) builder = builder.limitBy(limitBy, perGroup)
            }
            if (offset !== undefined) builder = builder.offset(offset)
            if (limit !== undefined) builder = builder.limit(limit)
            const aliases = Object.fromEntries(select.map((path) => [path, path]))
            try {
              return { rows: JSON.parse(JSON.stringify(await (summary ? builder : builder.select(aliases)).exec())) }
            } catch {
              return "error"
            }
          }
          const expected = await run(files)
          expect(await run(staticContent(exported))).toEqual(expected)
          expect(await run(customResolver(exported))).toEqual(expected)
          expect(await run(customResolver(exported, true))).toEqual(expected)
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

/** Makes groups of valid constraints, whose structure is often wrong. */
const anyGroup = fc.letrec((tie) => ({
  any: fc.oneof(
    { maxDepth: 4 },
    fc.constantFrom<unknown[]>({}, { slug: "a" }, { slug: null }, { slug: { equals: null } }, "a", null),
    fc.dictionary(
      fc.constantFrom("any", "all", "any", "all", "slug"),
      fc.oneof({ weight: 5, arbitrary: fc.array(tie("any"), { maxLength: 3 }) }, fc.constant("a")),
      { minKeys: 1, maxKeys: 2 }
    )
  ),
})).any

test("the same groups are invalid as in the engine, without any documents", async () => {
  const base = await mkdtemp(path.join(tmpdir(), "piq-random-"))
  // Groups can also be params with the same names
  const collection = { base, path: "{slug}-{any}-{all}.md" }
  await fc.assert(
    fc.asyncProperty(fc.constantFrom("scan", "filter"), anyGroup, async (stage, value) => {
      const query: { scan: object; filter: object } = { scan: {}, filter: {}, [stage]: value }
      const isValid = await engine
        .query(base, collection, { ...query, select: ["params.slug"] })
        .then(() => true, () => false)
      const check = () => checkConstraints(query.scan, query.filter)
      if (isValid) check()
      else expect(check).toThrow("Invalid")
    }),
    { numRuns: numRuns * 10 }
  )
  await rm(base, { recursive: true })
}, 60 * 60 * 1000)

test("the same searches are invalid as in the engine, without any documents", async () => {
  const base = await mkdtemp(path.join(tmpdir(), "piq-random-"))
  const anySearch = fc
    .array(fc.constantFrom("a", '"', '"', " ", "\n", "\u0085", "\ufeff", "\u180e", "“"), { maxLength: 7 })
    .map((parts) => parts.join(""))
  await fc.assert(
    fc.asyncProperty(anySearch, async (search) => {
      const isValid = await engine
        .query(base, { base, path: "{slug}.md" }, { search, select: ["params.slug"] })
        .then(() => true, () => false)
      if (isValid) parseSearch(search)
      else expect(() => parseSearch(search)).toThrow("Invalid search")
    }),
    { numRuns: numRuns * 10 }
  )
  await rm(base, { recursive: true })
}, 60 * 60 * 1000)
