import { runSpec } from "../run.js"
import type { QueryResult, QuerySpec, SortKey } from "../types.js"
import { loadConfig } from "./config.js"

export interface QueryRequest {
  collection: string
  query: Pick<
    QuerySpec<any, any, string>,
    "scan" | "filter" | "search" | "limitBy" | "groupBy" | "aggregates" | "having"
  > & {
    select: string[]
    sort: SortKey[]
    limit?: number | null
  }
}

/**
 * Runs a query with a collection's own resolver.
 *
 * @returns Documents with their values grouped by namespace, and the resolver's warnings
 */
export async function runQuery(
  configPath: string,
  { collection, query }: QueryRequest,
): Promise<QueryResult<object>> {
  const { scan, filter, search, select, sort, limitBy, groupBy, aggregates, having, limit, ...unknown } =
    query
  // A newer piq command could ask for something that this version would ignore
  const [name] = Object.keys(unknown)
  if (name !== undefined) {
    throw new Error(`This version of piqit does not support '${name}' in a query`)
  }

  const { collections } = await loadConfig(configPath)
  const resolver = collections[collection]
  if (!resolver) throw new Error(`${configPath} has no collection '${collection}'`)
  return runSpec(resolver, {
    scan,
    filter,
    search,
    select,
    sort,
    limitBy,
    groupBy,
    aggregates,
    having,
    limit: limit ?? undefined,
  })
}
