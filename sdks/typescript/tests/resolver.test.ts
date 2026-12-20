/**
 * What is specific to custom resolvers in TypeScript. The rules for their
 * queries are in spec/engine/records.
 */

import { describe, expect, test } from "bun:test"
import { from, type ResolverQuery } from "piqit"

const records = [
  { params: { id: "a" }, frontmatter: { from: "sam", n: 2 } },
  { params: { id: "b" }, frontmatter: { from: "alex", n: 1 } },
]

/** Queries a resolver that breaks the types. */
function query(resolver: object): any {
  return from({
    fields: ["params.id", "frontmatter.from", "frontmatter.n"],
    resolve: async () => ({ records }),
    ...resolver,
  } as never)
}

test("result() returns warnings, and exec() only rows", async () => {
  const warnings = ["3 emails could not be loaded"]
  const ids = query({ resolve: async () => ({ records, warnings }) }).select("params.id")
  const rows = [{ id: "a" }, { id: "b" }]
  expect(await ids.result()).toEqual({ rows, warnings })
  expect(await ids.exec()).toEqual(rows)
  expect(await query({}).select("params.id").result()).toEqual({ rows, warnings: [] })

  const untyped = query({ resolve: async () => ({ records, warnings: "Too slow" }) })
  expect((await untyped.select("params.id").result()).warnings).toEqual(["Too slow"])
  const none = query({ resolve: async () => ({ records, warnings: null }) })
  expect((await none.select("params.id").result()).warnings).toEqual([])
})

test("an error in the resolver fails the query", async () => {
  const resolve = async () => {
    throw new Error("The server is down")
  }
  await expect(query({ resolve }).select("params.id").result()).rejects.toThrow("The server is down")
})

test("piq does not change the records, and the resolver cannot change the query", async () => {
  const before = structuredClone(records)
  const resolve = async (received: ResolverQuery) => {
    received.sort.length = 0
    received.fields.length = 0
    return { records: Object.freeze(records) }
  }
  const rows = await query({ resolve }).sort("frontmatter.n").select("frontmatter.*").exec()
  expect(rows).toEqual([{ from: "alex", n: 1 }, { from: "sam", n: 2 }])
  expect(records).toEqual(before)
})

test("a resolver cannot change the next run of the same query", async () => {
  const resolve = async ({ scan, filter, sort }: any) => {
    delete scan.id
    delete filter.n.gt
    sort[0].direction = "asc"
    return { records }
  }
  const sam = query({ resolve }).scan({ id: { not: "b" } }).filter({ n: { gt: 0, lt: 3 } }).select("params.id")
  const sorted = sam.sort("frontmatter.n", "desc")
  expect(await sorted.exec()).toEqual([{ id: "a" }])
  expect(await sorted.exec()).toEqual([{ id: "a" }])
})

test("names that every object inherits are missing values", async () => {
  const fields = ["params.id", "params.constructor", "frontmatter.toString"]
  const select = { id: "params.id", constructor: "params.constructor" }
  const rows = await query({ fields }).filter({ toString: { exists: false } }).select(select).exec()
  expect(rows).toEqual([{ id: "a", constructor: undefined }, { id: "b", constructor: undefined }])
})

test("a name can have dots", async () => {
  const resolve = async () => ({ records: [{ frontmatter: { "a.b": 2 } }, { frontmatter: { "a.b": 1 } }] })
  const rows = await query({ fields: ["frontmatter.a.b"], resolve })
    .filter({ "a.b": { gt: 0 } })
    .sort("frontmatter.a.b")
    .select({ value: "frontmatter.a.b" })
    .exec()
  expect(rows).toEqual([{ value: 1 }, { value: 2 }])
})

describe("a search", () => {
  const mail = [
    { params: { id: "a" }, body: { raw: "The door code" } },
    { params: { id: "b" }, body: { raw: "The door" } },
  ]
  const fields = ["params.id", "body.raw"]

  test("the resolver receives repeated searches as one text", async () => {
    const received: ResolverQuery[] = []
    const resolve = async (query: ResolverQuery) => {
      received.push(query)
      return { records: mail }
    }
    const ids = query({ fields, resolve }).select("params.id")
    expect(await ids.search("door").search('"door code"').exec()).toEqual([{ id: "a" }])
    expect(await ids.exec()).toEqual([{ id: "a" }, { id: "b" }])
    expect(received.map(({ search }) => search)).toEqual(['door "door code"', undefined])
  })

  test("piq leaves the search to a resolver with `searches`", async () => {
    const received: ResolverQuery[] = []
    const resolve = async (query: ResolverQuery) => {
      received.push(query)
      return { records: mail }
    }
    const rows = (searches?: boolean) =>
      query({ fields, searches, resolve }).search("code").limit(5).select("params.id").exec()
    expect(await rows(true)).toEqual([{ id: "a" }, { id: "b" }])
    expect(await rows(false)).toEqual([{ id: "a" }])
    expect(received.map(({ fields, search, limit }) => ({ fields, search, limit }))).toEqual([
      { fields: ["params.id"], search: "code", limit: 5 },
      { fields, search: "code", limit: undefined },
    ])
  })

  test("a resolver that stops at the limit does not lose rows", async () => {
    const records = [...mail].reverse()
    const resolve = async ({ limit }: ResolverQuery) => ({ records: records.slice(0, limit) })
    const rows = query({ fields, resolve }).search("code").limit(1).select("params.id")
    expect(await rows.exec()).toEqual([{ id: "a" }])
  })

  test("errors explain what the resolver has to do", async () => {
    const search = (resolver: object) => query(resolver).select("params.id").search("door").exec()
    const resolve = () => {
      throw new Error("the resolver was called")
    }
    await expect(search({ resolve })).rejects.toThrow("no 'body.raw' field")
    await expect(search({ fields })).rejects.toThrow("without text in 'body.raw'")
  })
})

describe("unique fields", () => {
  test("a resolver that stops at the limit does not lose rows", async () => {
    const received: ResolverQuery[] = []
    const all = ["sam", "sam", "alex"].map((from, n) => ({ params: { id: n }, frontmatter: { from, n } }))
    const resolve = async (query: ResolverQuery) => {
      received.push(query)
      return { records: all.slice(0, query.limit) }
    }
    const rows = query({ resolve }).sort("frontmatter.n").uniqueBy("frontmatter.from").limit(2)
    expect(await rows.select("params.id").exec()).toEqual([{ id: 0 }, { id: 2 }])
    expect(received[0].limit).toBeUndefined()
    expect(received[0]).not.toHaveProperty("uniqueBy")
  })

  test("a built-in resolver from a version that ignores them is an error", async () => {
    const resolve = Object.assign(async () => records, { runsWholeQuery: true })
    const ids = (from({ schema: {}, resolve } as any) as any).sort("params.id").select("params.id")
    expect(await ids.uniqueBy().exec()).toHaveLength(2)
    await expect(ids.uniqueBy("params.id").exec()).rejects.toThrow("older version of piqit")
  })
})

describe("mistakes in a resolver", () => {
  test.each<[string, object, string]>([
    ["no resolve function", { resolve: undefined }, "needs a `resolve` function"],
    ["no fields", { fields: undefined }, "needs `fields`"],
    ["a list in place of an object", { resolve: async () => records }, "a list of `records`"],
    ["no result", { resolve: async () => undefined }, "a list of `records`"],
    ["a record that is not an object", { resolve: async () => ({ records: [1] }) }, "an object of namespaces"],
    ["a namespace that is text", { resolve: async () => ({ records: [{ params: "a" }] }) }, "`params`"],
    ["`searches` that is text", { searches: "no" }, "`searches`"],
  ])("%s", async (_, resolver, message) => {
    await expect(query(resolver).select("params.id").exec()).rejects.toThrow(message)
  })
})
