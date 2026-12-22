/**
 * Type-level tests for the record type of a custom resolver.
 */

import { from, type QueryBuilder, type Resolver } from "piqit"
import { z } from "zod"

interface MailRecord {
  params: { id: string; folder?: string }
  frontmatter: { from: string; priority: number; status?: "open" | "closed"; id: string }
  body: { html: string }
}

type AssertEqual<T, U> = (<G>() => G extends T ? 1 : 2) extends <G>() => G extends U ? 1 : 2
  ? true
  : false

declare function assertType<T extends true>(): void

declare const records: MailRecord[]

const mail: Resolver<MailRecord> = {
  fields: ["params.id", "params.folder", "frontmatter.from", "frontmatter.priority", "body.html"],
  searches: true,
  async resolve({ scan, filter, search }) {
    // @ts-expect-error - the scan can be a group
    void scan.id
    // @ts-expect-error - the filter can be a group
    void filter.from
    assertType<AssertEqual<typeof search, string | undefined>>()
    return { records }
  },
}

// Queries
export async function testQuery() {
  const rows = await from(mail)
    .scan({ id: "1", folder: { exists: true } })
    .filter({ from: { contains: "acme" }, priority: { gt: 1 } })
    .search("door code")
    .sort("frontmatter.priority", "desc")
    .limitBy(["params.folder", "frontmatter.status"], 1)
    .select("params.id", "params.folder", "frontmatter.status", "body.html")
    .exec()
  type Row = {
    id: string
    folder: string | undefined
    status: "open" | "closed" | undefined
    html: string
  }
  assertType<AssertEqual<(typeof rows)[number], Row>>()
}

// @ts-expect-error - `from` is not a param
from(mail).scan({ from: "sam" })

// @ts-expect-error - `folder` is not a frontmatter field
from(mail).filter({ folder: "inbox" })

// @ts-expect-error - `contains` does not accept a number field
from(mail).filter({ priority: { contains: "1" } })

// @ts-expect-error - a search is text
from(mail).search(["door"])

// @ts-expect-error - not a field
from(mail).sort("frontmatter.form")

// @ts-expect-error - a sort has no wildcards
from(mail).sort("frontmatter.*")

// @ts-expect-error - not a field
from(mail).limitBy("frontmatter.form", 1)

// @ts-expect-error - unique fields have no wildcards
from(mail).limitBy(["params.id", "params.*"], 1)

// @ts-expect-error - both are named `id`
from(mail).select("params.id", "frontmatter.id")

// @ts-expect-error - also with wildcards
from(mail).select("params.*", "frontmatter.*")

// The resolver
export const misspelled: Resolver<MailRecord> = {
  // @ts-expect-error - not a field of the record
  fields: ["params.id", "frontmatter.form"],
  resolve: async () => ({ records }),
}

export const wildcard: Resolver<MailRecord> = {
  // @ts-expect-error - `fields` has no wildcards
  fields: ["params.*"],
  resolve: async () => ({ records }),
}

export const wrongValue: Resolver<MailRecord> = {
  fields: ["params.id"],
  // @ts-expect-error - the id is text
  resolve: async () => ({ records: [{ params: { id: 1 } }] }),
}

export const incomplete: Resolver<MailRecord> = {
  fields: ["params.id", "frontmatter.from"],
  // The query may not need every field, and a value can be missing
  resolve: async () => ({ records: [{ params: { id: "1" } }, { frontmatter: { from: null } }] }),
}

// A record without params
declare const notes: Resolver<{ frontmatter: { title: string } }>
from(notes).filter({ title: "a" }).select("frontmatter.title")
// @ts-expect-error - there are no params
from(notes).scan({ id: "1" })

// The record type can come from a schema, and so can the fields
const frontmatter = z.object({ from: z.string(), priority: z.number() })
export const fromSchema: Resolver<{ frontmatter: z.infer<typeof frontmatter> }> = {
  fields: frontmatter.keyof().options.map((name) => `frontmatter.${name}` as const),
  resolve: async () => ({ records }),
}
from(fromSchema).filter({ priority: 1 }).select("frontmatter.from")

// `satisfies` keeps the record type, if `resolve` takes the query
const satisfying = {
  fields: ["params.id"],
  async resolve(query) {
    void query.limit
    return { records: [] as any[] }
  },
} satisfies Resolver<MailRecord>
assertType<
  AssertEqual<
    Parameters<QueryBuilder<typeof satisfying>["filter"]>,
    Parameters<QueryBuilder<Resolver<MailRecord>>["filter"]>
  >
>()

export async function testSummary() {
  const query = from(mail)
    .groupBy({ sender: "frontmatter.from" })
    .groupBy("params.folder")
    .count()
    .min("params.id")
    .avg({ mean: "frontmatter.priority" })
    .sum("frontmatter.priority")
    .having({ count: { gt: 1 } })
    .sort("mean", "desc")
    .sort("params.folder")
  const rows = await query.exec()
  type Row = typeof rows[number]
  assertType<AssertEqual<Row["sender"], string>>()
  assertType<AssertEqual<Row["folder"], string | null>>()
  assertType<AssertEqual<Row["count"], number>>()
  assertType<AssertEqual<Row["min_id"], string | null>>()
  assertType<AssertEqual<Row["mean"], number | null>>()
  assertType<AssertEqual<Row["sum_priority"], number>>()
  from(mail).sort("params.folder").count().groupBy("params.folder").exec()
  // @ts-expect-error - sort key is absent from the final summary
  from(mail).sort("params.folder").count().groupBy("params.id").exec()
  // @ts-expect-error - grouping keys must be distinct
  from(mail).groupBy("params.id", "params.id")
  // @ts-expect-error - group aliases must name a field
  from(mail).groupBy({})
  // @ts-expect-error - aggregate aliases must name a field
  from(mail).min({})
  // @ts-expect-error - per-group limits must have a key
  from(mail).limitBy([], 1)
  // @ts-expect-error - duplicate aggregate name
  query.count()
  // @ts-expect-error - the group already has this name
  query.min({ sender: "params.id" })
  // @ts-expect-error - two group keys would have the same name
  from(mail).groupBy("params.id", "frontmatter.id")
  // @ts-expect-error - group keys are not aggregates
  query.having({ sender: "alice" })
  // @ts-expect-error - sort by the original group path
  query.sort("sender")
  // @ts-expect-error - summaries define their own output
  query.select("params.id")
  // @ts-expect-error - per-group limits only apply to documents
  query.limitBy("params.id", 1)
  // @ts-expect-error - text cannot be averaged
  from(mail).avg("params.id")
  // @ts-expect-error - documents cannot be counted after selection
  from(mail).select("params.id").count()
}
