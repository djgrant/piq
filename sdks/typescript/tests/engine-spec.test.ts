/**
 * Runs the shared cases in `spec/engine` through the TypeScript API, which runs the
 * Rust engine. The cases about filters, groups, offsets and searches also run through
 * `staticContent`, which matches in TypeScript. The cases in `records` run
 * through a custom resolver, and also match in TypeScript.
 * See spec/README.md for the case format.
 */

import { afterAll, beforeAll, describe, expect, test } from "bun:test"
import { mkdir, mkdtemp, readdir, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"
import { from, staticContent, type ResolverQuery, type StandardSchema } from "piqit"
import { fileMarkdown, parseFrontmatter, parseMarkdownBody, DocumentError, type BodyOptions } from "piqit/resolvers"

interface EngineCase {
  name: string
  files: Record<string, string>
  filesBase64?: Record<string, string>
  missingBase?: boolean
  collection: { path: string; body?: Array<keyof BodyOptions> }
  keys?: "path" | "name"
  query: {
    scan?: Record<string, unknown>
    filter?: Record<string, unknown>
    search?: string
    select: string[]
    sort?: Array<{ path: string; direction?: "asc" | "desc" }>
    offset?: number
    limit?: number
  }
  rows?: Array<Record<string, unknown>>
  error?: { file?: string }
}

const casesDir = path.resolve(import.meta.dir, "../../../spec/engine")
const anySchema: StandardSchema<Record<string, unknown>> = {
  "~standard": {
    version: 1,
    vendor: "spec",
    validate: (value) => ({ value: value as Record<string, unknown> }),
  },
}

let root: string
beforeAll(async () => {
  root = await mkdtemp(path.join(tmpdir(), "piq-spec-"))
})
afterAll(() => rm(root, { recursive: true, force: true }))

async function writeFiles(base: string, testCase: EngineCase): Promise<void> {
  if (testCase.missingBase) return
  await mkdir(base, { recursive: true })
  const contents = [
    ...Object.entries(testCase.files),
    ...Object.entries(testCase.filesBase64 ?? {}).map(
      ([file, data]) => [file, new Uint8Array(Buffer.from(data, "base64"))] as const
    ),
  ]
  for (const [file, data] of contents) {
    const target = path.join(base, file)
    await mkdir(path.dirname(target), { recursive: true })
    await writeFile(target, data)
  }
}

function createResolver(base: string, { collection }: EngineCase) {
  return fileMarkdown({
    base,
    path: collection.path,
    frontmatter: anySchema,
    body: Object.fromEntries((collection.body ?? []).map((part) => [part, true])),
  })
}

type QueryCase = Pick<EngineCase, "keys" | "query" | "rows">

/**
 * Returns how to name the values of rows. `runQuery` gets full paths from
 * aliases, which a wildcard cannot have.
 */
function keysOf({ keys, query }: QueryCase): EngineCase["keys"] {
  return query.select.some((path) => path.endsWith(".*")) ? "name" : keys
}

async function runQuery(resolver: any, testCase: QueryCase): Promise<unknown[]> {
  const { query } = testCase
  // The cases are plain data, so the builder's static types do not apply
  let builder = from(resolver) as any
  if (query.scan) builder = builder.scan(query.scan)
  if (query.filter) builder = builder.filter(query.filter)
  if (query.search !== undefined) builder = builder.search(query.search)
  for (const { path, direction } of query.sort ?? []) builder = builder.sort(path, direction)
  if (query.offset !== undefined) builder = builder.offset(query.offset)
  if (query.limit !== undefined) builder = builder.limit(query.limit)
  // Aliasing each path to itself gives rows keyed by the full path
  return keysOf(testCase) === "name"
    ? builder.select(...query.select).exec()
    : builder.select(Object.fromEntries(query.select.map((p) => [p, p]))).exec()
}

/** Drops undefined fields, which JSON cases express as absent */
const toJson = (rows: unknown[]) => JSON.parse(JSON.stringify(rows)) as unknown[]
const asSet = (rows: unknown[]) => rows.map((row) => JSON.stringify(row)).sort()

const nameByLastPart = (row: object) =>
  Object.fromEntries(
    Object.entries(row).map(([key, value]) => [key.slice(key.lastIndexOf(".") + 1), value])
  )

/** Names the values of a case's rows as `runQuery` does. */
const expectedRows = (testCase: QueryCase) =>
  testCase.keys !== "name" && keysOf(testCase) === "name"
    ? testCase.rows!.map(nameByLastPart)
    : testCase.rows!

function expectRows(actual: unknown[], base: string, testCase: EngineCase): void {
  const { query } = testCase
  const expected = JSON.parse(
    JSON.stringify(expectedRows(testCase)).replaceAll("$BASE", base.replaceAll(path.sep, "/"))
  ) as object[]
  if (query.sort) expect(toJson(actual)).toEqual(expected)
  else expect(asSet(toJson(actual))).toEqual(asSet(expected))
}

for (const file of (await readdir(casesDir)).filter((name) => name.endsWith(".json")).sort()) {
  const cases = (await Bun.file(path.join(casesDir, file)).json()) as EngineCase[]

  describe(`spec/engine/${file}`, () => {
    cases.forEach((testCase, index) => {
      test(testCase.name, async () => {
        const base = path.join(root, file, String(index))
        await writeFiles(base, testCase)

        if (testCase.error) {
          // Some errors are thrown while the resolver is being created
          const error = await Promise.try(() =>
            runQuery(createResolver(base, testCase), testCase)
          ).then(
            () => undefined,
            (reason: unknown) => reason
          )
          expect(error).toBeInstanceOf(Error)
          if (testCase.error.file) {
            expect(error).toBeInstanceOf(DocumentError)
            expect((error as DocumentError).filePath).toEndWith(testCase.error.file)
          }
          return
        }

        expectRows(await runQuery(createResolver(base, testCase), testCase), base, testCase)
      })
    })
  })
}

for (const file of ["filters.json", "groups.json", "offset.json", "search.json"]) {
  const cases = (await Bun.file(path.join(casesDir, file)).json()) as EngineCase[]

  describe(`spec/engine/${file} with staticContent`, () => {
    cases.forEach((testCase, index) => {
      // staticContent does not know which params exist
      if (testCase.error && testCase.name.includes("unknown param")) return

      test(testCase.name, async () => {
        if (testCase.error) {
          await expect(runQuery(staticContent([]), testCase)).rejects.toThrow()
          return
        }
        const base = path.join(root, "static", file, String(index))
        await writeFiles(base, testCase)
        // Read separately, as some cases have files without frontmatter
        const exported = await createResolver(base, testCase).resolve({
          select: ["params.*", "file.path"],
        })
        const documents = exported.map(({ params, file }) => {
          const name = path.relative(base, file!.path).replaceAll(path.sep, "/")
          const text = testCase.files[name]
          return {
            params,
            file,
            frontmatter: readFrontmatter(text),
            body: parseMarkdownBody(text, { raw: true }),
          }
        })
        expectRows(await runQuery(staticContent(documents), testCase), base, testCase)
      })
    })
  })
}

interface RecordsCase extends Pick<EngineCase, "name" | "keys" | "query" | "rows" | "error"> {
  fields: string[]
  records?: object[]
  searched?: boolean
  resolver?: { fields: string[]; fieldsWithoutSearch?: string[]; limit: number | null }
}

describe("spec/engine/records/cases.json", async () => {
  const cases: RecordsCase[] = await Bun.file(path.join(casesDir, "records/cases.json")).json()

  for (const testCase of cases) {
    test(testCase.name, async () => {
      const received: ResolverQuery[] = []
      const result = runQuery(
        {
          fields: testCase.fields,
          resolve: async (query: ResolverQuery) => {
            received.push(query)
            return { records: testCase.records ?? [], searched: testCase.searched }
          },
        },
        testCase
      )
      if (testCase.error) {
        await expect(result).rejects.toThrow()
        // Without records, the query alone has to cause the error
        expect(received).toHaveLength(testCase.records ? 1 : 0)
        return
      }

      // The order matters in every case, as records keep the resolver's order
      expect(toJson(await result)).toEqual(expectedRows(testCase))
      if (!testCase.resolver) return
      const [{ fields, fieldsWithoutSearch, limit }] = received
      const { resolver } = testCase
      expect([...fields].sort()).toEqual([...resolver.fields].sort())
      expect([...fieldsWithoutSearch].sort()).toEqual(
        [...(resolver.fieldsWithoutSearch ?? resolver.fields)].sort()
      )
      expect(limit ?? null).toBe(resolver.limit)
    })
  }
})

/**
 * Returns no fields when the frontmatter is malformed. Some cases have such
 * files, to prove that a query does not open them.
 */
function readFrontmatter(text: string): Record<string, unknown> {
  try {
    return parseFrontmatter(text) ?? {}
  } catch {
    return {}
  }
}
