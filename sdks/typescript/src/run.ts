import { conditionNames } from "./conditions.js"
import { compileSelect, readNamespace, readValue, splitPath } from "./record.js"
import { compileFilter, compileScan } from "./resolvers/filter.js"
import { createRowComparator } from "./sort.js"
import type { AnyResolver, BuiltInResolver, QueryResult, QuerySpec, Resolved, ResolverQuery } from "./types.js"

type Spec = QuerySpec<any, any, string>

// A bundler can make a copy of this module for each entry point of the
// package, and all copies have to use the same symbol
const RUNS_WHOLE_QUERY = Symbol.for("piqit.runsWholeQuery")

/**
 * Marks the `resolve` function of a built-in resolver, which runs the whole
 * query, so that piq returns its rows as they are.
 */
export function runsWholeQuery<Resolve extends object>(resolve: Resolve): Resolve {
  // The mark is on the function, and not on the resolver, so that a copy of the
  // resolver with another `resolve` function does not have it
  return Object.assign(resolve, { [RUNS_WHOLE_QUERY]: true })
}

/**
 * Returns whether piq returns the resolver's rows as they are.
 *
 * @throws Error when the resolver has no `resolve` function
 */
export function isBuiltIn(resolver: AnyResolver): resolver is BuiltInResolver<any, any, any> {
  if (typeof resolver.resolve !== "function") {
    throw new Error("A resolver needs a `resolve` function, which returns the records")
  }
  return RUNS_WHOLE_QUERY in resolver.resolve
}

/**
 * Runs a query.
 *
 * @returns Rows with their values grouped by namespace
 * @throws Error when the query is invalid, before a custom resolver is called
 */
export async function runSpec(resolver: AnyResolver, spec: Spec): Promise<QueryResult<object>> {
  if (isBuiltIn(resolver)) {
    return { rows: (await resolver.resolve(spec as never)) as object[], warnings: [] }
  }

  // Compiled first, as planFields needs valid conditions
  const run = compileQuery(spec)
  const { query, select } = planFields((resolver as { fields?: unknown }).fields, spec)
  const { records, warnings } = checkResolved(await resolver.resolve(query as never))
  // Untyped JavaScript can give null, or text in place of a list, which counts as one warning
  return { rows: run(records).map(compileSelect(select)), warnings: [warnings ?? []].flat() }
}

/**
 * Compiles a query into a function that filters and sorts records, and applies
 * the offset and the limit. It does not select.
 *
 * @throws Error when the scan or the filter is invalid
 */
export function compileQuery({ scan, filter, sort = [], offset = 0, limit }: Spec) {
  const matchesScan = compileScan(scan)
  const matchesFilter = compileFilter(filter)
  const compare = createRowComparator(sort)
  return <T extends object>(records: readonly T[]): T[] => {
    const matching = records.filter(
      (record) =>
        matchesScan(readNamespace(record, "params")) &&
        matchesFilter(readNamespace(record, "frontmatter"))
    )
    if (sort.length > 0) matching.sort(compare)
    return matching.slice(offset, limit === undefined ? undefined : offset + limit)
  }
}

const NAMESPACES = ["params", "frontmatter", "body", "file"]

/**
 * Finds the fields that a query uses among those that a custom resolver has.
 *
 * @returns The query for the resolver, and the select without wildcards
 * @throws Error when the query uses another field, or the resolver's list is invalid
 */
function planFields(
  fields: unknown,
  { scan = {}, filter = {}, select, sort = [], offset = 0, limit }: Spec
): { query: ResolverQuery<any, any>; select: string[] } {
  if (!Array.isArray(fields)) {
    throw new Error(
      "A custom resolver needs `fields`, which lists the path of every field that it has, " +
        "such as ['params.id', 'frontmatter.title']"
    )
  }
  for (const field of fields.map(String)) {
    const [namespace, name] = splitPath(field)
    if (!NAMESPACES.includes(namespace) || name === "" || field.endsWith(".*")) {
      throw new Error(
        `Invalid resolver field '${field}'. Use a name in one of the namespaces ` +
          `${NAMESPACES.join(", ")}, such as 'frontmatter.title'`
      )
    }
  }
  const find = (path: string, matches = (field: string) => field === path): string[] => {
    const found = fields.filter(matches)
    if (found.length > 0) return found
    throw new Error(`Unknown field '${path}'. Valid fields: ${fields.join(", ")}`)
  }

  const selected = select.flatMap((path) => {
    const [namespace, name] = splitPath(path)
    // Only a whole namespace has a wildcard, so `frontmatter.a.*` is unknown
    return name === "*" ? find(path, (field) => field.startsWith(`${namespace}.`)) : find(path)
  })
  const used = new Set([
    ...selected,
    ...conditionNames(scan).flatMap((name) => find(`params.${name}`)),
    ...conditionNames(filter).flatMap((name) => find(`frontmatter.${name}`)),
    ...sort.flatMap(({ path }) => {
      if (path.endsWith(".*")) throw new Error(`Cannot sort by the wildcard '${path}'`)
      return find(path)
    }),
  ])

  // A limit of 0 needs no records, whatever the offset is
  const end = limit ? offset + limit : limit
  return {
    select: selected,
    query: {
      fields: [...used],
      // Copies, as the resolver must not change what piq applies, now or in the
      // next run of the same query
      scan: structuredClone(scan),
      filter: structuredClone(filter),
      sort: structuredClone(sort),
      limit: Number.isSafeInteger(end) ? end : undefined,
    },
  }
}

/** Reports mistakes that would otherwise look like missing values. */
function checkResolved(resolved: unknown): Resolved<any> {
  const { records } = (resolved ?? {}) as { records?: unknown }
  if (!Array.isArray(records)) {
    throw new Error("A custom resolver must return an object with a list of `records`")
  }
  for (const record of records) {
    if (!isObject(record)) {
      throw new Error("A record of a custom resolver must be an object of namespaces")
    }
    for (const namespace of NAMESPACES) {
      const values = readValue(record, namespace)
      if (values != null && !isObject(values)) {
        throw new Error(`\`${namespace}\` in a record of a custom resolver must be an object of fields`)
      }
    }
  }
  return resolved as Resolved<any>
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value)
}
