import { conditionNames } from "./conditions.js"
import { compileSelect, readNamespace, readValue, splitPath } from "./record.js"
import { compileFilter, compileScan } from "./resolvers/filter.js"
import { BODY, compileSearch, isSearched } from "./resolvers/search.js"
import { createRowComparator } from "./sort.js"
import type { AnyResolver, BuiltInMark, BuiltInResolver, QueryResult, QuerySpec, Resolved, ResolverQuery } from "./types.js"

type Spec = QuerySpec<any, any, string>

/**
 * Marks the `resolve` function of a built-in resolver, which runs the whole
 * query, so that piq returns its rows as they are.
 */
export function runsWholeQuery<Resolve extends object>(resolve: Resolve): Resolve & BuiltInMark {
  // The mark is on the function, and not on the resolver, so that a copy of the
  // resolver with another `resolve` function does not have it
  return Object.assign(resolve, { runsWholeQuery: true } as const)
}

/**
 * Returns whether a resolver is part of piq, and so runs the whole query itself.
 *
 * @throws Error when the resolver has no `resolve` function
 */
export function isBuiltIn(resolver: AnyResolver): resolver is BuiltInResolver<any, any, any> {
  if (typeof resolver.resolve !== "function") {
    throw new Error("A resolver needs a `resolve` function, which returns the records")
  }
  return "runsWholeQuery" in resolver.resolve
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

  const fields = checkFields((resolver as { fields?: unknown }).fields)
  // Compiled first, as planFields needs valid conditions
  const run = compileQuery(spec, fields)
  const { query, select } = planFields(fields, spec)
  const resolved = checkResolved(await resolver.resolve(query as never))
  const { records, warnings } = resolved
  const searched = resolved.searched ?? false
  // Only the answer shows whether piq has to search
  if (spec.search !== undefined && !searched && !fields.includes(BODY)) {
    throw new Error(
      `Cannot search, as the resolver has no '${BODY}' field. Add it, or return ` +
        "`searched: true` if the resolver has already searched the text"
    )
  }
  // Untyped JavaScript can give null, or text in place of a list, which counts as one warning
  return { rows: run(records, searched).map(compileSelect(select)), warnings: [warnings ?? []].flat() }
}

/**
 * Compiles a query into a function that filters, searches and sorts records, and
 * applies the offset and the limit. It does not select. It leaves out the search
 * when its second argument says that the records have already been searched.
 *
 * @param fields - The fields that a search can look in. The default is every
 * field of a record
 * @throws Error when the scan, the filter or the search is invalid
 */
export function compileQuery(
  { scan, filter, search, sort = [], offset = 0, limit }: Spec,
  fields?: readonly string[]
) {
  const matchesScan = compileScan(scan)
  const matchesFilter = compileFilter(filter)
  const matchesSearch = search === undefined ? () => true : compileSearch(search, fields)
  const compare = createRowComparator(sort)
  return <T extends object>(records: readonly T[], searched = false): T[] => {
    const matching = records.filter(
      (record) =>
        matchesScan(readNamespace(record, "params")) &&
        matchesFilter(readNamespace(record, "frontmatter")) &&
        (searched || matchesSearch(record))
    )
    if (sort.length > 0) matching.sort(compare)
    return matching.slice(offset, limit === undefined ? undefined : offset + limit)
  }
}

const NAMESPACES = ["params", "frontmatter", "body", "file"]

/** Returns the fields that a custom resolver lists, or throws when the list is invalid. */
function checkFields(fields: unknown): string[] {
  if (!Array.isArray(fields)) {
    throw new Error(
      "A custom resolver needs `fields`, which lists the path of every field that it has, " +
        "such as ['params.id', 'frontmatter.title']"
    )
  }
  const paths = fields.map(String)
  for (const field of paths) {
    const [namespace, name] = splitPath(field)
    if (!NAMESPACES.includes(namespace) || name === "" || field.endsWith(".*")) {
      throw new Error(
        `Invalid resolver field '${field}'. Use a name in one of the namespaces ` +
          `${NAMESPACES.join(", ")}, such as 'frontmatter.title'`
      )
    }
  }
  return paths
}

/**
 * Finds the fields that a query uses among those that a custom resolver has.
 *
 * @returns The query for the resolver, and the select without wildcards
 * @throws Error when the query uses another field
 */
function planFields(
  fields: string[],
  { scan = {}, filter = {}, search, select, sort = [], offset = 0, limit }: Spec
): { query: ResolverQuery<any>; select: string[] } {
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
  const searched = search === undefined ? [] : fields.filter(isSearched)

  // A limit of 0 needs no records, whatever the offset is
  const end = limit ? offset + limit : limit
  return {
    select: selected,
    query: {
      fields: [...new Set([...used, ...searched])],
      fieldsWithoutSearch: [...used],
      // Copies, as the resolver must not change what piq applies, now or in the
      // next run of the same query
      scan: structuredClone(scan),
      filter: structuredClone(filter),
      search,
      sort: structuredClone(sort),
      limit: Number.isSafeInteger(end) ? end : undefined,
    },
  }
}

/** Reports mistakes that would otherwise look like missing values. */
function checkResolved(resolved: unknown): Resolved<any> {
  const { records, searched } = (resolved ?? {}) as { records?: unknown; searched?: unknown }
  if (!Array.isArray(records)) {
    throw new Error("A custom resolver must return an object with a list of `records`")
  }
  if (searched != null && typeof searched !== "boolean") {
    throw new Error("`searched` in the result of a custom resolver must be true or false")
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
