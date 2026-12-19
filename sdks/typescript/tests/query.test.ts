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
      if (spec.filter?.draft !== undefined) {
        results = results.filter((r) => r.frontmatter.draft === spec.filter!.draft)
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

  test("select creates new builder for immutability", async () => {
    const base = from(resolver)
    const withFilter = base.filter({ draft: false })
    const withSelect = withFilter.select("params.slug")

    // filter() returns 'this' for chaining (same instance)
    expect(base).toBe(withFilter)

    // select() creates a NEW builder (different instance)
    // This is important so you can branch queries
    expect(withFilter).not.toBe(withSelect)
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
