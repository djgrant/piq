import { createRowComparator } from "./sort.js"
import type { QuerySpec, Resolver } from "./types.js"

interface WithOffset {
  offset?: number
}

// A bundler can make a copy of this module for each entry point of the
// package, and all copies have to use the same symbol
const RUNS_WHOLE_QUERY = Symbol.for("piqit.runsWholeQuery")

/**
 * Marks a `resolve` function that runs the whole query, so that piq returns its
 * rows as they are. The function has to apply the scan, the filter, the sort,
 * the offset and the limit. It receives the query's own `offset` and `limit`.
 *
 * The mark is on the function, and not on the resolver, so that a copy of the
 * resolver with another `resolve` function does not have it.
 */
export function runsWholeQuery<Spec, Rows>(
  resolve: (spec: Spec & WithOffset) => Promise<Rows>
): (spec: Spec) => Promise<Rows> {
  return Object.assign(resolve as (spec: Spec) => Promise<Rows>, { [RUNS_WHOLE_QUERY]: true })
}

/**
 * Runs a query whose constraints have been checked.
 *
 * @returns Rows with their values grouped by namespace. They can also have
 * values that the query does not select, such as its sort keys
 */
export async function runSpec(
  resolver: Resolver<any, any, any>,
  query: QuerySpec<any, any, string> & WithOffset
): Promise<object[]> {
  if (RUNS_WHOLE_QUERY in resolver.resolve) return resolver.resolve(query as never)

  // Other resolvers can ignore the sort and the limit, and do not know about
  // the offset
  const { offset = 0, ...spec } = query
  const { sort = [], limit } = spec
  const select = [...new Set([...spec.select, ...sort.map(({ path }) => path)])]
  // A limit of 0 needs no rows, whatever the offset is
  const end = limit ? offset + limit : limit
  const rows: object[] = await resolver.resolve({ ...spec, select, limit: end } as never)
  const sorted = sort.length > 0 ? [...rows].sort(createRowComparator(sort)) : rows
  return sorted.slice(offset, end)
}
