import { compileSummary } from "./summary.js"
import { conditionNames } from "./conditions.js"
import { compileSelect, readNamespace, readValue, splitPath } from "./record.js"
import { compileFilter, compileScan } from "./resolvers/filter.js"
import { BODY, compileSearch, isSearched, parseSearch } from "./resolvers/search.js"
import { createRowComparator } from "./sort.js"
import { compileLimitBy } from "./unique.js"
import type {
  AnyResolver,
  BuiltInMark,
  BuiltInResolver,
  QueryResult,
  QuerySpec,
  Resolved,
  ResolverQuery,
} from "./types.js"

type Spec = QuerySpec<any, any, string>

/**
 * Marks the `resolve` function of a built-in resolver, which runs the whole
 * query, so that piq returns its rows as they are.
 */
export function runsWholeQuery<Resolve extends object>(resolve: Resolve): Resolve & BuiltInMark {
  // The mark is on the function, and not on the resolver, so that a copy of the
  // resolver with another `resolve` function does not have it
  return Object.assign(resolve, { runsWholeQuery: true, supportsSummaries: true } as const)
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
    // The resolver can come from another copy of piqit, such as a dependency's
    if (
      (spec.limitBy || spec.groupBy?.length || spec.aggregates?.length || spec.having) &&
      !resolver.resolve.supportsSummaries
    ) {
      throw new Error(
        "The resolver comes from an older version of piqit, which does not support these query options. " +
          "Update the piqit that creates it",
      )
    }
    return { rows: (await resolver.resolve(spec as never)) as object[], warnings: [] }
  }

  const { fields, searches } = checkResolver(resolver)
  const { search } = spec
  if (searches && search !== undefined) {
    parseSearch(search)
    // piq cannot check the result of another search, so it only applies the rest of
    // the query. The resolver still receives the text
    spec = { ...spec, search: undefined }
  }
  // Compiled first, as planFields needs valid conditions
  const { run, source } = compileQuery(spec, fields)
  const { query, select } = planFields(fields, source)
  const { records, warnings } = checkResolved(await resolver.resolve({ ...query, search } as never))
  // Untyped JavaScript can give null, or text in place of a list, which counts as one warning
  return { rows: run(records, select), warnings: [warnings ?? []].flat() }
}

/** Validates the query before asking a resolver for the fields it needs. */
export function compileQuery(spec: Spec, fields?: string[]) {
  const { scan, filter, search, sort = [], limitBy, offset = 0, limit } = spec
  const matchesScan = compileScan(scan)
  const matchesFilter = compileFilter(filter)
  const matchesSearch = search === undefined ? () => true : compileSearch(search, fields)
  const matches = (record: object) =>
    matchesScan(readNamespace(record, "params")) &&
    matchesFilter(readNamespace(record, "frontmatter")) &&
    matchesSearch(record)
  const summary = compileSummary(spec)
  if (summary) {
    return {
      source: { scan, filter, search, select: summary.paths },
      run: (records: readonly object[]) => summary.run(records, matches),
    }
  }
  const compare = createRowComparator(sort)
  const keep = compileLimitBy(limitBy, sort)
  return {
    source: spec,
    run(records: readonly object[], paths = spec.select) {
      const matching = records.filter(matches)
      if (sort.length) matching.sort(compare)
      return keep(matching)
        .slice(offset, limit === undefined ? undefined : offset + limit)
        .map(compileSelect(paths))
    },
  }
}

const NAMESPACES = ["params", "frontmatter", "body", "file"]

/** Reads the properties of a custom resolver, or throws when they are invalid. */
function checkResolver(resolver: object): { fields: string[]; searches: boolean } {
  const { fields, searches = false } = resolver as { fields?: unknown; searches?: unknown }
  if (!Array.isArray(fields)) {
    throw new Error(
      "A custom resolver needs `fields`, which lists the path of every field that it has, " +
        "such as ['params.id', 'frontmatter.title']",
    )
  }
  const paths = fields.map(String)
  for (const field of paths) {
    const [namespace, name] = splitPath(field)
    if (!NAMESPACES.includes(namespace) || name === "" || field.endsWith(".*")) {
      throw new Error(
        `Invalid resolver field '${field}'. Use a name in one of the namespaces ` +
          `${NAMESPACES.join(", ")}, such as 'frontmatter.title'`,
      )
    }
  }
  if (typeof searches !== "boolean") {
    throw new Error("`searches` of a custom resolver must be true or false")
  }
  return { fields: paths, searches }
}

/**
 * Finds the fields that a query uses among those that a custom resolver has.
 *
 * @param spec - The query. It has no search when the resolver does that itself
 * @returns The query for the resolver, and the select without wildcards
 * @throws Error when the query uses another field, or when piq has to search and
 * there is no `body.raw`
 */
function planFields(
  fields: string[],
  { scan = {}, filter = {}, search, select, sort = [], limitBy, offset = 0, limit }: Spec,
): { query: Omit<ResolverQuery<any>, "search">; select: string[] } {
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
    ...(limitBy?.fields ?? []).flatMap((path) => find(path)),
  ])
  if (search !== undefined) {
    if (!fields.includes(BODY)) {
      throw new Error(
        `Cannot search, as the resolver has no '${BODY}' field. Add it, or set ` +
          "`searches: true` on the resolver if it does its own search",
      )
    }
    fields.filter(isSearched).forEach((field) => used.add(field))
  }

  // A limit of 0 needs no records, whatever the offset is
  const end = limit ? offset + limit : limit
  // A resolver cannot know how many of its records piq will leave out, because they
  // do not contain the search or repeat the values of the unique fields
  const hasLimit = search === undefined && !limitBy && Number.isSafeInteger(end)
  return {
    select: selected,
    query: {
      fields: [...used],
      // Copies, as the resolver must not change what piq applies, now or in the
      // next run of the same query
      scan: structuredClone(scan),
      filter: structuredClone(filter),
      sort: structuredClone(sort),
      limit: hasLimit ? end : undefined,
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
