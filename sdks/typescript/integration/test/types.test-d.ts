/**
 * piq v2 Type Tests
 *
 * These tests verify compile-time type behavior of the piq API.
 * Run with: bun run --bun tsc --noEmit
 */

import { from } from "piqit"
import { fileMarkdown } from "@piqit/resolvers"
import type { StandardSchema } from "piqit"

// =============================================================================
// Test Schema Setup
// =============================================================================

interface TestFrontmatter {
  title: string
  status: "draft" | "published"
}

const testSchema: StandardSchema<TestFrontmatter> = {
  "~standard": {
    version: 1,
    vendor: "test",
    validate: (value) => ({ value: value as TestFrontmatter }),
  },
}

const resolver = fileMarkdown({
  base: "test/fixtures",
  path: "{year}/{slug}.md",
  frontmatter: testSchema,
  body: { html: true, headings: true },
})

// =============================================================================
// Type Assertion Utilities
// =============================================================================

type AssertEqual<T, U> = (<G>() => G extends T ? 1 : 2) extends <G>() => G extends U ? 1 : 2
  ? true
  : false

type AssertExtends<T, U> = [T] extends [U] ? true : false

declare function assertType<T extends true>(): void

// =============================================================================
// Select Type Inference Tests
// =============================================================================

// Test: Basic select infers correct types
export async function testBasicSelectInference() {
  const result = await from(resolver)
    .select("params.slug")
    .single()
    .exec()

  if (result) {
    // slug should be string
    const slug: string = result.slug
    assertType<AssertEqual<typeof slug, string>>()
  }
}

// Test: Multi-select infers all fields
export async function testMultiSelectInference() {
  const results = await from(resolver)
    .select("params.slug", "frontmatter.title")
    .exec()

  const first = results[0]
  // Both should be string
  const slug: string = first.slug
  const title: string = first.title

  assertType<AssertEqual<typeof slug, string>>()
  assertType<AssertEqual<typeof title, string>>()
}

// Test: Alias select uses alias names
export async function testAliasSelectInference() {
  const results = await from(resolver)
    .select({ mySlug: "params.slug", myTitle: "frontmatter.title" })
    .exec()

  const first = results[0]
  // Should use alias names, not original field names
  const mySlug: string = first.mySlug
  const myTitle: string = first.myTitle

  assertType<AssertEqual<typeof mySlug, string>>()
  assertType<AssertEqual<typeof myTitle, string>>()
}

// Test: single() returns undefined union
export async function testSingleReturnType() {
  const result = await from(resolver)
    .select("params.slug")
    .single()
    .exec()

  // Result can be undefined
  assertType<AssertExtends<undefined, typeof result>>()

  if (result !== undefined) {
    const slug: string = result.slug
    assertType<AssertEqual<typeof slug, string>>()
  }
}

// Test: execOrThrow() does NOT return undefined
export async function testExecOrThrowType() {
  const result = await from(resolver)
    .select("params.slug")
    .single()
    .execOrThrow()

  // Result is guaranteed to be defined
  const slug: string = result.slug
  assertType<AssertEqual<typeof slug, string>>()
}

// Test: stream() yields correct type
export async function testStreamType() {
  const stream = from(resolver).select("params.slug").stream()

  for await (const item of stream) {
    const slug: string = item.slug
    assertType<AssertEqual<typeof slug, string>>()
  }
}

// =============================================================================
// Collision Detection Tests
// =============================================================================

// A resolver with `title` in both params and frontmatter
const titledResolver = fileMarkdown({
  base: "test/fixtures",
  path: "{title}.md",
  frontmatter: testSchema,
})

// Test: Same field name from different namespaces is an error
export function testCollisionDetection() {
  // @ts-expect-error - both 'params.title' and 'frontmatter.title' flatten to 'title'
  from(titledResolver).select("params.title", "frontmatter.title")

  // @ts-expect-error - the wildcards both expand to a 'title' field
  from(titledResolver).select("params.*", "frontmatter.*")

  // Aliases resolve the collision
  from(titledResolver).select({ pathTitle: "params.title", title: "frontmatter.title" })
}

// Test: Wildcards from different namespaces combine when their fields differ
export async function testWildcardSelect() {
  const results = await from(resolver).select("params.*", "frontmatter.*").exec()

  assertType<
    AssertEqual<
      (typeof results)[number],
      { year: string; slug: string; title: string; status: "draft" | "published" }
    >
  >()
}

// =============================================================================
// Invalid Path Detection Tests
// =============================================================================

// Test: Invalid paths do not compile
export function testInvalidPaths() {
  // @ts-expect-error - 'invalid' is not a namespace
  from(resolver).select("invalid.slug")

  // @ts-expect-error - 'missing' is not a frontmatter field
  from(resolver).select("frontmatter.missing")
}

// =============================================================================
// Scan and Filter Type Tests
// =============================================================================

// Test: Scan accepts partial path params
export async function testScanType() {
  const results = await from(resolver)
    .scan({ year: "2024" }) // Only providing year, not slug
    .select("params.slug")
    .exec()

  assertType<AssertEqual<typeof results, { slug: string }[]>>()
}

// Test: Filter accepts partial frontmatter fields
export async function testFilterType() {
  const results = await from(resolver)
    .filter({ status: "published" }) // Only providing status, not title
    .select("params.slug")
    .exec()

  assertType<AssertEqual<typeof results, { slug: string }[]>>()
}

// =============================================================================
// Chaining Tests
// =============================================================================

// Test: Chained methods preserve types
export async function testChainingTypes() {
  const results = await from(resolver)
    .scan({ year: "2024" })
    .filter({ status: "published" })
    .select("params.slug", "frontmatter.title")
    .exec()

  const first = results[0]
  const slug: string = first.slug
  const title: string = first.title

  assertType<AssertEqual<typeof slug, string>>()
  assertType<AssertEqual<typeof title, string>>()
}

// Test: select() creates new builder (for type transformation)
export async function testSelectCreatesNewBuilder() {
  const base = from(resolver)
  const withFilter = base.filter({ status: "published" })

  // Before select - result type is full resolver result
  // After select - result type is narrowed to selected fields

  const withSelect = withFilter.select("params.slug")
  const results = await withSelect.exec()

  // Only 'slug' should be available
  const slug: string = results[0].slug
  assertType<AssertEqual<typeof slug, string>>()
}
