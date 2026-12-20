import { runSpec } from "../run.js"
import type { QueryResult, QuerySpec, SortKey } from "../types.js"
import { loadConfig } from "./config.js"

export interface QueryRequest {
  collection: string
  query: Pick<QuerySpec<any, any, string>, "scan" | "filter" | "search" | "uniqueBy"> & {
    select: string[]
    sort: SortKey[]
    limit?: number | null
  }
}

/**
 * Runs a query with a collection's own resolver.
 *
 * @returns Documents with their values grouped by namespace, and the resolver's
 * warnings. `uniqueBy` repeats the query's unique fields, to confirm that they were
 * applied. Without it, the piq command refuses the rows, as older versions of piqit
 * can ignore unique fields
 */
export async function runQuery(
  configPath: string,
  { collection, query }: QueryRequest
): Promise<QueryResult<object> & { uniqueBy?: string[] }> {
  const { scan, filter, search, select, sort, uniqueBy, limit, ...unknown } = query
  // A newer piq command could ask for something that this version would ignore
  const [name] = Object.keys(unknown)
  if (name !== undefined) {
    throw new Error(`This version of piqit does not support '${name}' in a query`)
  }

  const { collections } = await loadConfig(configPath)
  const resolver = collections[collection]
  if (!resolver) throw new Error(`${configPath} has no collection '${collection}'`)
  const result = await runSpec(resolver, {
    scan,
    filter,
    search,
    select,
    sort,
    uniqueBy,
    limit: limit ?? undefined,
  })
  return { ...result, uniqueBy }
}
