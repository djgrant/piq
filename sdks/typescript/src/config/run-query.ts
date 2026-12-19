import { checkConstraints } from "../resolvers/filter.js"
import { runSpec } from "../run.js"
import type { QuerySpec, SortKey } from "../types.js"
import { loadConfig } from "./config.js"

export interface QueryRequest {
  collection: string
  query: Pick<QuerySpec<any, any, string>, "scan" | "filter"> & {
    select: string[]
    sort: SortKey[]
    offset?: number | null
    limit?: number | null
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
  const { scan, filter, select, sort, offset, limit, ...unknown } = query
  // A newer piq command could ask for something that this version would ignore
  const [name] = Object.keys(unknown)
  if (name !== undefined) {
    throw new Error(`This version of piqit does not support '${name}' in a query`)
  }

  const { collections } = await loadConfig(configPath)
  const resolver = collections[collection]
  if (!resolver) throw new Error(`${configPath} has no collection '${collection}'`)
  checkConstraints(scan, filter)
  return runSpec(resolver, {
    scan,
    filter,
    select,
    sort,
    offset: offset ?? undefined,
    limit: limit ?? undefined,
  })
}
