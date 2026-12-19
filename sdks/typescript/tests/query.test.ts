/**
 * piq v2 Query Builder Tests
 */

import { describe, test, expect, beforeEach } from "bun:test"
import {
  piq,
  QueryBuilder,
  from,
  undot,
  undotWithAliases,
  expandWildcards,
  isGroup,
  type Resolver,
  type StandardSchema,
} from "../src/index.js"

// =============================================================================
// Mock Schema Helper
// =============================================================================

/** Create a simple StandardSchema for testing */
function createSchema<T>(): StandardSchema<T> {
  return {
    "~standard": {
      version: 1,
      vendor: "test",
      validate: (value) => ({ value: value as T }),
    },
  }
}

// =============================================================================
// Mock Resolver
// =============================================================================

type MockScan = { pattern: string }
type MockFilter = { draft?: boolean }
type MockResult = {
  params: { slug: string; year: string }
  frontmatter: { title: string; draft: boolean; tags: string[] }
  body: { content: string }
}

const mockData: MockResult[] = [
  {
    params: { slug: "hello-world", year: "2024" },
    frontmatter: { title: "Hello World", draft: false, tags: ["intro"] },
    body: { content: "Welcome to my blog" },
  },
  {
    params: { slug: "second-post", year: "2024" },
    frontmatter: { title: "Second Post", draft: true, tags: ["update"] },
    body: { content: "This is another post" },
  },
  {
    params: { slug: "third-post", year: "2025" },
    frontmatter: { title: "Third Post", draft: false, tags: ["news"] },
    body: { content: "Latest news" },
  },
]

function createMockResolver(): Resolver<
  StandardSchema<MockScan>,
  StandardSchema<MockFilter>,
  StandardSchema<MockResult>
> {
  return {
    schema: {
      scanParams: createSchema<MockScan>(),
      filterParams: createSchema<MockFilter>(),
      result: createSchema<MockResult>(),
    },
    async resolve(spec) {
      let results = [...mockData]

      // Apply filter
      const { filter } = spec
      if (isGroup(filter)) throw new Error("This resolver does not support groups")
      if (filter?.draft !== undefined) {
        results = results.filter((r) => r.frontmatter.draft === filter.draft)
      }

      // Return partial results based on select
      return results.map((r) => {
        const partial: Partial<MockResult> = {}
        for (const path of spec.select) {
          if (path.startsWith("params.")) {
            partial.params = r.params
          } else if (path.startsWith("frontmatter.")) {
            partial.frontmatter = r.frontmatter
          } else if (path.startsWith("body.")) {
            partial.body = r.body
          }
        }
        return partial
      })
    },
  }
}



// =============================================================================
// Undot Tests
// =============================================================================

describe("undot", () => {
  const sampleResult: MockResult = {
    params: { slug: "hello", year: "2024" },
    frontmatter: { title: "Hello World", draft: false, tags: ["a", "b"] },
    body: { content: "Test content" },
  }

  test("extracts single field", () => {
    const result = undot(sampleResult, ["params.slug"])
    expect(result).toEqual({ slug: "hello" })
  })

  test("extracts multiple fields", () => {
    const result = undot(sampleResult, ["params.slug", "frontmatter.title"])
    expect(result).toEqual({ slug: "hello", title: "Hello World" })
  })

  test("extracts fields from different namespaces", () => {
    const result = undot(sampleResult, [
      "params.year",
      "frontmatter.draft",
      "body.content",
    ])
    expect(result).toEqual({
      year: "2024",
      draft: false,
      content: "Test content",
    })
  })

  test("handles array values", () => {
    const result = undot(sampleResult, ["frontmatter.tags"])
    expect(result).toEqual({ tags: ["a", "b"] })
  })
})

describe("undotWithAliases", () => {
  const sampleResult: MockResult = {
    params: { slug: "hello", year: "2024" },
    frontmatter: { title: "Hello World", draft: false, tags: ["a"] },
    body: { content: "Test" },
  }

  test("uses alias as property name", () => {
    const result = undotWithAliases(sampleResult, {
      mySlug: "params.slug",
    })
    expect(result).toEqual({ mySlug: "hello" })
  })

  test("handles multiple aliases", () => {
    const result = undotWithAliases(sampleResult, {
      postSlug: "params.slug",
      postTitle: "frontmatter.title",
      postContent: "body.content",
    })
    expect(result).toEqual({
      postSlug: "hello",
      postTitle: "Hello World",
      postContent: "Test",
    })
  })
})

describe("expandWildcards", () => {
  const namespaces = {
    params: { slug: "hello", year: "2024" },
    frontmatter: { title: "Test", draft: false },
  }

  test("expands wildcard to all fields", () => {
    const result = expandWildcards(["params.*"], namespaces)
    expect(result).toContain("params.slug")
    expect(result).toContain("params.year")
    expect(result).toHaveLength(2)
  })

  test("preserves non-wildcard paths", () => {
    const result = expandWildcards(["frontmatter.title"], namespaces)
    expect(result).toEqual(["frontmatter.title"])
  })

  test("handles mix of wildcards and regular paths", () => {
    const result = expandWildcards(["params.*", "frontmatter.title"], namespaces)
    expect(result).toContain("params.slug")
    expect(result).toContain("params.year")
    expect(result).toContain("frontmatter.title")
    expect(result).toHaveLength(3)
  })

  test("handles missing namespace gracefully", () => {
    const result = expandWildcards(["missing.*"], namespaces)
    expect(result).toEqual([])
  })
})

describe("undot with wildcards", () => {
  const sampleResult = {
    params: { slug: "hello", year: "2024" },
    frontmatter: { title: "Test" },
  }

  test("expands and undots wildcard paths", () => {
    const result = undot(sampleResult, ["params.*"])
    expect(result).toEqual({ slug: "hello", year: "2024" })
  })

  test("combines wildcard and regular paths", () => {
    const result = undot(sampleResult, ["params.*", "frontmatter.title"])
    expect(result).toEqual({ slug: "hello", year: "2024", title: "Test" })
  })
})

// =============================================================================
// QueryBuilder Tests
// =============================================================================

describe("QueryBuilder", () => {
  let resolver: ReturnType<typeof createMockResolver>

  beforeEach(() => {
    resolver = createMockResolver()
  })

  test("creates query from resolver", () => {
    const query = from(resolver)
    expect(query).toBeInstanceOf(QueryBuilder)
  })

  test("exec returns undotted results", async () => {
    const query = from(resolver)
    const results = await query.select("params.slug", "frontmatter.title").exec()

    expect(results).toHaveLength(3)
    expect(results[0]).toEqual({ slug: "hello-world", title: "Hello World" })
    expect(results[1]).toEqual({ slug: "second-post", title: "Second Post" })
    expect(results[2]).toEqual({ slug: "third-post", title: "Third Post" })
  })

  test("filter constrains results", async () => {
    const query = from(resolver)
    const results = await query
      .filter({ draft: false })
      .select("params.slug")
      .exec()

    expect(results).toHaveLength(2)
    expect(results.map((r) => r.slug)).toEqual(["hello-world", "third-post"])
  })

  test("select with aliases", async () => {
    const query = from(resolver)
    const results = await query
      .select({
        postSlug: "params.slug",
        postTitle: "frontmatter.title",
      })
      .exec()

    expect(results).toHaveLength(3)
    expect(results[0]).toEqual({
      postSlug: "hello-world",
      postTitle: "Hello World",
    })
  })

  test("single returns first result", async () => {
    const query = from(resolver)
    const result = await query.select("params.slug").single().exec()

    expect(result).toEqual({ slug: "hello-world" })
  })

  test("single returns undefined for empty results", async () => {
    // Create resolver that returns empty array
    const emptyResolver: Resolver<
      StandardSchema<{}>,
      StandardSchema<{}>,
      StandardSchema<{ params: { slug: string } }>
    > = {
      schema: {
        scanParams: createSchema<{}>(),
        filterParams: createSchema<{}>(),
        result: createSchema<{ params: { slug: string } }>(),
      },
      async resolve() {
        return []
      },
    }

    const result = await from(emptyResolver)
      .select("params.slug")
      .single()
      .exec()

    expect(result).toBeUndefined()
  })

  test("single().execOrThrow throws for empty results", async () => {
    const emptyResolver: Resolver<
      StandardSchema<{}>,
      StandardSchema<{}>,
      StandardSchema<{ params: { slug: string } }>
    > = {
      schema: {
        scanParams: createSchema<{}>(),
        filterParams: createSchema<{}>(),
        result: createSchema<{ params: { slug: string } }>(),
      },
      async resolve() {
        return []
      },
    }

    await expect(
      from(emptyResolver).select("params.slug").single().execOrThrow()
    ).rejects.toThrow("Query returned no results")
  })

  test("stream yields results one at a time", async () => {
    const query = from(resolver)
    const stream = query.filter({ draft: false }).select("params.slug").stream()

    const results: { slug: string }[] = []
    for await (const result of stream) {
      results.push(result)
    }

    expect(results).toHaveLength(2)
    expect(results[0]).toEqual({ slug: "hello-world" })
    expect(results[1]).toEqual({ slug: "third-post" })
  })

  test("sort orders results ascending by default", async () => {
    const results = await from(resolver)
      .sort("frontmatter.title")
      .select("frontmatter.title")
      .exec()

    expect(results.map((r) => r.title)).toEqual([
      "Hello World",
      "Second Post",
      "Third Post",
    ])
  })

  test("sort desc reverses order", async () => {
    const results = await from(resolver)
      .sort("params.slug", "desc")
      .select("params.slug")
      .exec()

    expect(results.map((r) => r.slug)).toEqual([
      "third-post",
      "second-post",
      "hello-world",
    ])
  })

  test("chained sorts apply in precedence order", async () => {
    const results = await from(resolver)
      .sort("params.year", "desc")
      .sort("params.slug")
      .select("params.slug", "params.year")
      .exec()

    expect(results.map((r) => `${r.year}/${r.slug}`)).toEqual([
      "2025/third-post",
      "2024/hello-world",
      "2024/second-post",
    ])
  })

  test("sort key does not need to be selected", async () => {
    const results = await from(resolver)
      .sort("frontmatter.title", "desc")
      .select("params.slug")
      .exec()

    expect(results.map((r) => r.slug)).toEqual([
      "third-post",
      "second-post",
      "hello-world",
    ])
    // Sort key is stripped from the flattened rows
    expect(results[0]).toEqual({ slug: "third-post" })
  })

  test("sort survives select's new builder", async () => {
    const results = await from(resolver)
      .select("params.slug")
      .exec()
    expect(results).toHaveLength(3)

    const sorted = await from(resolver)
      .sort("params.slug", "desc")
      .limit(1)
      .select("params.slug")
      .exec()
    expect(sorted).toEqual([{ slug: "third-post" }])
  })

  test("limit caps result count after sort", async () => {
    const results = await from(resolver)
      .sort("params.slug")
      .limit(2)
      .select("params.slug")
      .exec()

    expect(results.map((r) => r.slug)).toEqual(["hello-world", "second-post"])
  })

  test("limit rejects invalid counts", () => {
    expect(() => from(resolver).limit(-1)).toThrow("non-negative integer")
    expect(() => from(resolver).limit(1.5)).toThrow("non-negative integer")
  })

  test("offset leaves out rows after sorting and before the limit", async () => {
    const query = () => from(resolver).sort("params.slug", "desc").offset(1)
    const slugs = (rows: { slug: string }[]) => rows.map((row) => row.slug)

    expect(slugs(await query().select("params.slug").exec())).toEqual(["second-post", "hello-world"])
    expect(slugs(await query().limit(1).select("params.slug").exec())).toEqual(["second-post"])
    expect(await query().offset(3).select("params.slug").exec()).toEqual([])
  })

  test("single returns the first row after the offset", async () => {
    const query = from(resolver).sort("params.slug").offset(2).limit(5).select("params.slug")
    expect(await query.single().exec()).toEqual({ slug: "third-post" })
    expect(await query.offset(3).single().exec()).toBeUndefined()
  })

  test("offset rejects invalid counts", () => {
    expect(() => from(resolver).offset(-1)).toThrow("non-negative integer")
    expect(() => from(resolver).offset(1.5)).toThrow("non-negative integer")
  })

  test("a resolver that stops at the limit returns enough rows for the offset", async () => {
    const specs: object[] = []
    const stopsEarly: typeof resolver = {
      ...resolver,
      async resolve(spec) {
        specs.push(spec)
        return (await resolver.resolve(spec)).slice(0, spec.limit)
      },
    }
    const rows = await from(stopsEarly).offset(1).limit(1).select("params.slug").exec()
    expect(rows).toEqual([{ slug: "second-post" }])
    expect(specs).toEqual([expect.objectContaining({ limit: 2 })])
    expect(specs[0]).not.toHaveProperty("offset")

    expect(await from(stopsEarly).offset(1000).limit(0).select("params.slug").exec()).toEqual([])
    expect(specs[1]).toEqual(expect.objectContaining({ limit: 0 }))
  })

})

// =============================================================================
// piq API Tests
// =============================================================================

describe("piq API", () => {
  test("piq.from accepts resolver directly", async () => {
    const resolver = createMockResolver()

    const results = await piq.from(resolver)
      .select("params.slug")
      .exec()

    expect(results).toHaveLength(3)
  })
})

// =============================================================================
// Error Cases
// =============================================================================

describe("Error handling", () => {
  test("throws from exec when no select specified", async () => {
    const resolver = createMockResolver()
    const query = from(resolver)

    await expect(query.exec()).rejects.toThrow(
      "Query execution requires .select(...)"
    )
  })

  test("throws from stream when no select specified", async () => {
    const resolver = createMockResolver()
    const query = from(resolver)

    await expect(
      (async () => {
        for await (const _result of query.stream()) {
          void _result
        }
      })()
    ).rejects.toThrow("Query execution requires .select(...)")
  })
})

// =============================================================================
// Filter Constraints
// =============================================================================

describe("filter constraints", () => {
  test("operator objects pass through to the resolver spec unchanged", async () => {
    let receivedFilter: unknown
    const resolver: Resolver<
      StandardSchema<{}>,
      StandardSchema<{ title: string }>,
      StandardSchema<{ params: { slug: string } }>
    > = {
      schema: {
        scanParams: createSchema<{}>(),
        filterParams: createSchema<{ title: string }>(),
        result: createSchema<{ params: { slug: string } }>(),
      },
      async resolve(spec) {
        receivedFilter = spec.filter
        return []
      },
    }

    await from(resolver)
      .filter({ title: { contains: "Rule 30" } })
      .select("params.slug")
      .exec()

    expect(receivedFilter).toEqual({ title: { contains: "Rule 30" } })
  })

  test("scan and filter operators with ignoreCase pass through unchanged", async () => {
    let received: { scan?: unknown; filter?: unknown } = {}
    const resolver: Resolver<
      StandardSchema<{ from: string }>,
      StandardSchema<{ subject: string }>,
      StandardSchema<{ params: { from: string } }>
    > = {
      schema: {
        scanParams: createSchema<{ from: string }>(),
        filterParams: createSchema<{ subject: string }>(),
        result: createSchema<{ params: { from: string } }>(),
      },
      async resolve(spec) {
        received = { scan: spec.scan, filter: spec.filter }
        return []
      },
    }

    await from(resolver)
      .scan({ from: { equals: "alice", ignoreCase: true } })
      .filter({ subject: { contains: "kickoff", ignoreCase: true } })
      .select("params.from")
      .exec()

    expect(received).toEqual({
      scan: { from: { equals: "alice", ignoreCase: true } },
      filter: { subject: { contains: "kickoff", ignoreCase: true } },
    })
  })

  test("invalid constraints are errors before the resolver runs", async () => {
    const resolver: Resolver<
      StandardSchema<{ from: string }>,
      StandardSchema<{ subject: string }>,
      StandardSchema<{ params: { from: string } }>
    > = {
      schema: {
        scanParams: createSchema<{ from: string }>(),
        filterParams: createSchema<{ subject: string }>(),
        result: createSchema<{ params: { from: string } }>(),
      },
      async resolve() {
        throw new Error("The resolver ran")
      },
    }
    const query = () => from(resolver).select("params.from")

    await expect(query().scan({ from: { word: " " } }).exec()).rejects.toThrow("Invalid constraint")
    await expect(query().filter({ subject: undefined }).exec()).rejects.toThrow("is undefined")
  })
})

describe("repeated and grouped constraints", () => {
  type Fields = { a?: string; b?: string; any?: string }

  /** Returns the scan and the filter that a resolver receives. */
  async function received(build: (query: any) => any) {
    const specs: Array<{ scan?: unknown; filter?: unknown }> = []
    const resolver: Resolver<
      StandardSchema<Fields>,
      StandardSchema<Fields>,
      StandardSchema<{ params: Fields }>
    > = {
      schema: {
        scanParams: createSchema<Fields>(),
        filterParams: createSchema<Fields>(),
        result: createSchema<{ params: Fields }>(),
      },
      async resolve({ scan, filter }) {
        specs.push({ scan, filter })
        return []
      },
    }
    await build(from(resolver)).select("params.a").exec()
    return specs[0]
  }

  const group = { any: [{ a: "x" }, { b: "y" }] }

  test.each<[string, object[], object]>([
    ["different fields become one object", [{ a: "x" }, { b: "y" }], { a: "x", b: "y" }],
    ["the same field keeps both", [{ a: "x" }, { a: "y" }], { all: [{ a: "x" }, { a: "y" }] }],
    ["a group stays as it is", [group], group],
    ["an empty object has no effect", [{}, group, {}], group],
    ["a group is added to fields", [{ a: "x" }, group], { all: [{ a: "x" }, group] }],
    ["two groups", [group, group], { all: [group, group] }],
    [
      "fields on both sides of a group become one object",
      [{ a: "x" }, group, { b: "y" }],
      { all: [{ a: "x", b: "y" }, group] },
    ],
    ["fields that are called any", [{ any: "x" }, { b: "y" }], { any: "x", b: "y" }],
    ["no fields", [{}], {}],
  ])("%s", async (_, calls, expected) => {
    for (const stage of ["scan", "filter"] as const) {
      const spec = await received((query) => calls.reduce((q, call) => q[stage](call), query))
      expect(spec[stage]).toEqual(expected)
    }
  })

  test("each method returns a copy, so queries can share a start", async () => {
    const specs: any[] = []
    const base = from({
      schema: {} as any,
      resolve: async (spec: unknown) => (specs.push(spec), []),
    } as any) as any
    const shared = base.filter({ a: "x" }).select("params.id")
    const all = shared.scan({ b: 1 }).filter({ c: 2 }).sort("params.id").offset(1).limit(2)
    const variation = shared.filter({ d: 3 })
    for (const query of [all, variation, shared, base.select("params.id")]) await query.exec()
    await shared.single().exec()

    const plain = { scan: undefined, select: ["params.id"], sort: undefined, limit: undefined }
    expect(specs).toEqual([
      {
        scan: { b: 1 },
        filter: { a: "x", c: 2 },
        select: ["params.id"],
        sort: [{ path: "params.id", direction: "asc" }],
        limit: 3,
      },
      { ...plain, filter: { a: "x", d: 3 } },
      { ...plain, filter: { a: "x" } },
      { ...plain, filter: undefined },
      { ...plain, filter: { a: "x" }, limit: 1 },
    ])
  })

  test("a query without constraints has no scan or filter", async () => {
    expect(await received((query) => query)).toEqual({ scan: undefined, filter: undefined })
  })

  test("an undefined scan does not turn plain fields into a group", async () => {
    const spec = await received((query) => query.scan({ a: "x" }).scan({ a: undefined }).scan(undefined))
    expect(spec.scan).toEqual({ a: "x" })
  })

  test("changing an object after the call does not change the query", async () => {
    const filter = { a: "x" }
    const spec = await received((query) => {
      const filtered = query.filter(filter)
      filter.a = "y"
      return filtered
    })
    expect(spec.filter).toEqual({ a: "x" })
  })

  test("changing a nested list or object after the call does not change the query", async () => {
    const values = ["x"]
    const not = { equals: "x" }
    const items: object[] = [{ a: { in: values } }, { b: { not } }]
    const spec = await received((query) => {
      const filtered = query.scan({ any: items }).filter({ any: items })
      values.push("y")
      not.equals = "y"
      items.push({ a: "z" })
      return filtered
    })
    const expected = { any: [{ a: { in: ["x"] } }, { b: { not: { equals: "x" } } }] }
    expect(spec).toEqual({ scan: expected, filter: expected })
  })

  test.each<[string, unknown, string]>([
    ["function", { equals: () => "x" }, "A value to match must be"],
    ["date", { equals: new Date() }, "A value to match must be"],
    ["date as a constraint", new Date(), "Use one of equals"],
    ["set", { in: new Set(["x"]) }, "`in` must be a list"],
    ["gap in a list", { in: ["x", , "y"] }, "A value to match must be"],
  ])("says what is wrong with a nested %s", async (_, constraint, message) => {
    const result = received((query) => query.filter({ any: [{ a: constraint }] }))
    await expect(result).rejects.toThrow(message)
  })

  class FieldsClass {
    a = "x"
  }
  test.each<[string, unknown]>([
    ["map", new Map([["a", "x"]])],
    ["date", new Date()],
    ["class instance", new FieldsClass()],
  ])("rejects a %s in place of an object of fields", async (_, value) => {
    for (const conditions of [value, { all: [value] }, { any: [{ a: "x" }, value] }] as any[]) {
      const message = "Expected a plain object of fields"
      await expect(received((query) => query.filter(conditions))).rejects.toThrow(message)
      await expect(received((query) => query.scan(conditions))).rejects.toThrow(message)
    }
  })

  test.each<[string, unknown[]]>([
    ["a group without items, also when a later call adds to it", [{ all: [] }, { a: "x" }]],
    ["an invalid constraint that a later call repeats", [{ a: { word: "" } }, { a: "x" }]],
    ["an undefined filter", [{ a: undefined }, { a: "x" }]],
    ["a filter that is undefined", [undefined]],
    ["a filter that is null", [null]],
    ["a list", [[]]],
  ])("rejects %s", async (_, calls) => {
    const result = received((query) => calls.reduce((q: any, call) => q.filter(call), query))
    await expect(result).rejects.toThrow()
  })
})
