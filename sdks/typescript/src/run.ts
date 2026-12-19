import { createRowComparator } from "./sort.js"
import type { QuerySpec, Resolver } from "./types.js"

interface WithOffset {
  offset?: number
}

// A bundler can make a copy of this module for each entry point of the
// package, and all copies have to use the same symbol
const APPLIES_OFFSET = Symbol.for("piqit.appliesOffset")

/**
 * Marks a `resolve` function that applies the offset itself, so that it can
 * avoid reading the rows that the offset leaves out. It receives the query's
 * own `offset` and `limit`.
 *
 * The mark is on the function, and not on the resolver, so that a copy of the
 * resolver with another `resolve` function does not have it.
 */
export function appliesOffset<Spec, Rows>(
  resolve: (spec: Spec & WithOffset) => Promise<Rows>
): (spec: Spec) => Promise<Rows> {
  return Object.assign(resolve as (spec: Spec) => Promise<Rows>, { [APPLIES_OFFSET]: true })
}

/**
 * Runs a query whose constraints have been checked. Sorts the rows and applies
 * the offset and the limit, as resolvers can ignore these.
 *
 * @returns Rows with their values grouped by namespace, which include the sort keys
 */
export async function runSpec(
  resolver: Resolver<any, any, any>,
  { offset = 0, ...query }: QuerySpec<any, any, string> & WithOffset
): Promise<object[]> {
  const { sort = [], limit } = query
  const select = [...new Set([...query.select, ...sort.map(({ path }) => path)])]
  const end = limit === undefined ? undefined : offset + limit

  const resolverSkips = APPLIES_OFFSET in resolver.resolve
  const spec = resolverSkips ? { ...query, select, offset } : { ...query, select, limit: end }
  const rows: object[] = await resolver.resolve(spec as never)
  const sorted = sort.length > 0 ? [...rows].sort(createRowComparator(sort)) : rows
  return resolverSkips ? sorted.slice(0, limit) : sorted.slice(offset, end)
}
