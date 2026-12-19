import { checkConstraints } from "../resolvers/filter.js"
import { createRowComparator } from "../sort.js"
import type { QuerySpec, SortKey } from "../types.js"
import { loadConfig } from "./config.js"

export interface QueryRequest {
  collection: string
  query: Pick<QuerySpec<any, any, string>, "scan" | "filter" | "limit"> & {
    select: string[]
    sort: SortKey[]
  }
}

/**
 * Runs a query with a collection's own resolver.
 *
 * @returns Documents with their values grouped by namespace
 */
export async function runQuery(
  configPath: string,
  { collection, query }: QueryRequest
): Promise<object[]> {
  const { collections } = await loadConfig(configPath)
  const resolver = collections[collection]
  if (!resolver) throw new Error(`${configPath} has no collection '${collection}'`)
  checkConstraints(query.scan, query.filter)
  const select = [...new Set([...query.select, ...query.sort.map(({ path }) => path)])]
  const rows = await resolver.resolve({ ...query, limit: query.limit ?? undefined, select } as never)
  // Resolvers may ignore the sort and limit
  if (query.sort.length > 0) rows.sort(createRowComparator(query.sort))
  return rows.slice(0, query.limit ?? undefined) as object[]
}
