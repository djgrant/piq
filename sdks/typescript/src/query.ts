/**
 * piq v2 Query Builder
 *
 * Fluent API for building and executing queries against resolvers.
 */

import type {
  AnyResolver,
  Aggregate,
  ConstraintOperator,
  FieldsOf,
  Resolver,
  StandardSchema,
  FilterConditions,
  ScanConditions,
  SelectablePaths,
  HasCollision,
  Undot,
  UndotWithAliases,
  SortDirection,
  SortKey,
  QueryResult,
} from "./types.js"
import type { FieldPaths, GetFieldName, GetPathValue } from "./select-types.js"
import { combineConditions, isPlainObject } from "./conditions.js"
import { runSpec } from "./run.js"
import { combineSearches } from "./resolvers/search.js"
import { undot, undotWithAliases } from "./undot.js"

// =============================================================================
// Type Helpers
// =============================================================================

/** Extract the record type from a resolver */
type ResolverResult<R> = R extends { schema: { result: StandardSchema<infer T> } }
  ? T
  : R extends Resolver<infer T>
    ? T
    : never

/** Extract the scan params type from a resolver */
type ResolverScan<R> = R extends { schema: { scanParams: StandardSchema<infer T> } }
  ? T
  : FieldsOf<ResolverResult<R>, "params">

/** Extract the filter params type from a resolver */
type ResolverFilter<R> = R extends { schema: { filterParams: StandardSchema<infer T> } }
  ? T
  : FieldsOf<ResolverResult<R>, "frontmatter">

/** Paths of single fields, which can be sort keys and group fields */
type SingleFieldPaths<R> = FieldPaths<ResolverResult<R>>
type OfType<R, T> = {
  [P in SingleFieldPaths<R>]: unknown extends GetPathValue<ResolverResult<R>, P>
    ? P
    : NonNullable<GetPathValue<ResolverResult<R>, P>> extends T
      ? P
      : never
}[SingleFieldPaths<R>]
type Available<Mode, Row, Names> = Mode extends "documents"
  ? never
  : Mode extends "summary"
    ? [Extract<Names, keyof Row>] extends [never]
      ? unknown
      : never
    : unknown
type NonEmpty<I> = keyof I extends never ? never : unknown
type Distinct<I> = I extends [infer Head, ...infer Tail]
  ? Head extends Tail[number]
    ? never
    : Distinct<Tail>
  : unknown
// A document sort may precede groupBy. Every such path must become a group
// key before the summary runs.
type Ready<Mode, Pending> = Mode extends "summary" ? ([Pending] extends [never] ? unknown : never) : unknown
type Input<P extends string> = P | Record<string, P>
type Paths<I> = I extends string ? I : I[keyof I] & string
type Output<R, I, Op extends string> = I extends string
  ? { [K in `${Op}${GetFieldName<I>}`]: FieldResult<R, I, Op> }
  : { [K in keyof I]: FieldResult<R, I[K] & string, Op> }
type FieldResult<
  R,
  P extends string,
  Op extends string,
  V = GetPathValue<ResolverResult<R>, P>,
> = Op extends "sum_"
  ? number
  : Op extends "avg_"
    ? number | null
    : Op extends ""
      ? Exclude<V, undefined> | (undefined extends V ? null : never)
      : NonNullable<V> | null
type GroupOutput<R, I> = I extends readonly string[]
  ? { [P in I[number] as GetFieldName<P>]: FieldResult<R, P, ""> }
  : Output<R, I, "">

function namedFields(input: string | Record<string, string>): string[] {
  if (typeof input === "string") return [input]
  if (!isPlainObject(input)) throw new Error("Expected a path or aliases")
  const entries = Object.entries(input)
  if (
    !entries.length ||
    entries.some(([name, path]) => typeof path !== "string" || !name || /[.=]/.test(name))
  )
    throw new Error("Invalid summary alias")
  return entries.map(([name, path]) => name + "=" + path)
}

/**
 * Copies conditions, so that a builder does not change when its caller changes
 * them later. Invalid values stay invalid, for `exec()` to reject.
 */
function copy<T>(value: T): T {
  // structuredClone would throw its own error for a function
  if (typeof value !== "object" || value === null) return value
  if (Array.isArray(value)) return value.map(copy) as T
  // A copy of a map or a date would look like an empty object
  if (!isPlainObject(value)) return value
  return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, copy(item)])) as T
}

// =============================================================================
// QueryBuilder
// =============================================================================

/**
 * Fluent query builder for piq queries. Each method returns a changed copy, so
 * several queries can start from the same one.
 *
 * @template TResolver - The resolver type
 * @template TResult - The result type (defaults to resolver's result, changes after select)
 */
export class QueryBuilder<
  TResolver extends AnyResolver,
  TResult = ResolverResult<TResolver>,
  Mode extends "open" | "documents" | "summary" = "open",
  Keys extends string = never,
  Metrics extends object = {},
  Pending extends string = never,
> {
  private resolver: TResolver
  /** What each call of `scan()` received */
  private _scans: ScanConditions<ResolverScan<TResolver>>[] = []
  /** What each call of `filter()` received */
  private _filters: FilterConditions<ResolverFilter<TResolver>>[] = []
  /** What each call of `search()` received */
  private _searches: string[] = []
  private _selectPaths?: string[]
  private _selectAliases?: Record<string, string>
  private _sortKeys?: SortKey[]
  private _limitBy?: { fields: string[]; limit: number }
  private _groupBy: string[] = []
  private _aggregates: Aggregate[] = []
  private _having: object[] = []
  private _offset?: number
  private _limit?: number

  constructor(resolver: TResolver) {
    this.resolver = resolver
  }

  // ===========================================================================
  // Scan Phase
  // ===========================================================================

  /**
   * Add scan constraints to narrow the initial data set. They have the same
   * form as in {@link QueryBuilder.filter}. When you call this several times,
   * all of the constraints have to match.
   *
   * @param conditions - Scan parameters, or a group with `any` or `all`
   * @returns A new builder
   *
   * @example
   * query.scan({ year: '2024', subject: { contains: 'kickoff', ignoreCase: true } })
   */
  scan(
    conditions: ScanConditions<ResolverScan<TResolver>>,
  ): QueryBuilder<TResolver, TResult, Mode, Keys, Metrics, Pending> {
    return this.with((query) => (query._scans = [...this._scans, copy(conditions)]))
  }

  // ===========================================================================
  // Filter Phase
  // ===========================================================================

  /**
   * Add filter constraints to further narrow results. Values are exact
   * matches, or operator objects such as `{ contains: 'text' }`. See
   * {@link ConstraintOperator} for all of them.
   *
   * Every field has to match. Use a group with `any` when only one of its items
   * has to. When you call this several times, all of the constraints have to
   * match, even those on the same field.
   *
   * @param conditions - Filter parameters, or a group with `any` or `all`
   * @returns A new builder
   *
   * @example
   * query.filter({
   *   status: 'published',
   *   from: { equals: 'alice@example.com', ignoreCase: true },
   *   subject: { contains: 'rule 30', ignoreCase: true },
   *   priority: { gte: 2, lt: 5 },
   * })
   *
   * @example
   * query.filter({ any: [{ from: { contains: 'acme' } }, { subject: { word: 'invoice' } }] })
   */
  filter(
    conditions: FilterConditions<ResolverFilter<TResolver>>,
  ): QueryBuilder<TResolver, TResult, Mode, Keys, Metrics, Pending> {
    return this.with((query) => (query._filters = [...this._filters, copy(conditions)]))
  }

  // ===========================================================================
  // Search
  // ===========================================================================

  /**
   * Keep only documents that contain every word of a text, in any order. Double
   * quotes find a phrase, also when it is wrapped over several lines. It matches
   * whole words, and ignores case.
   *
   * It looks in the whole body as it is written, in every param, and in every
   * frontmatter field that is text or a list of text. Each word can be in a
   * different place. The body does not have to be selected.
   *
   * When you call this several times, all of the searches have to match. A text
   * without any words, with an empty phrase, or with a double quote that is not
   * closed, is an error when the query runs.
   *
   * A custom resolver with `searches: true` does the search itself, and can follow
   * other rules.
   *
   * @param text - Words, and phrases in double quotes
   * @returns A new builder
   *
   * @example
   * query.search('door code')
   *
   * @example
   * query.filter({ from: { contains: 'acme' } }).search('"door code" office')
   */
  search(text: string): QueryBuilder<TResolver, TResult, Mode, Keys, Metrics, Pending> {
    return this.with((query) => (query._searches = [...this._searches, text]))
  }

  // ===========================================================================
  // Sort, Grouping, Offset & Limit
  // ===========================================================================

  /**
   * Sort results by a dot-path. Chain multiple calls for multi-key sorts;
   * earlier keys take precedence. Sort keys don't need to be selected.
   *
   * @param path - Concrete dot-path to sort by (wildcards not allowed)
   * @param direction - 'asc' (default) or 'desc'
   * @returns A new builder
   *
   * @example
   * query.sort('params.date', 'desc').sort('frontmatter.title')
   */
  sort<P extends (Mode extends "summary" ? Keys | (keyof Metrics & string) : SingleFieldPaths<TResolver>)>(
    path: P,
    direction: SortDirection = "asc",
  ): QueryBuilder<TResolver, TResult, Mode, Keys, Metrics, Mode extends "open" ? Pending | P : Pending> {
    const key = { path: path as string, direction }
    return this.with((query) => (query._sortKeys = [...(this._sortKeys || []), key])) as any
  }

  /** Keeps at most n documents for each combination of values, in sort order. */
  limitBy<const F extends SingleFieldPaths<TResolver> | readonly SingleFieldPaths<TResolver>[]>(
    fields: F & (Mode extends "summary" ? never : F extends readonly [] ? never : unknown),
    limit: number,
  ): QueryBuilder<TResolver, TResult, "documents"> {
    if (!Number.isSafeInteger(limit) || limit < 1) throw new Error("limitBy requires a positive integer")
    if (typeof fields !== "string" && (!Array.isArray(fields) || fields.length === 0))
      throw new Error("limitBy requires a path or nonempty array of paths")
    if (this._limitBy) throw new Error("Use limitBy once with an array of fields")
    return this.with((q) => {
      q._limitBy = { fields: typeof fields === "string" ? [fields] : [...fields], limit }
    }) as unknown as QueryBuilder<TResolver, TResult, "documents">
  }

  /** Adds group keys. Without aggregates each row is a distinct combination. */
  groupBy<
    const I extends
      | [SingleFieldPaths<TResolver>, ...SingleFieldPaths<TResolver>[]]
      | [Record<string, SingleFieldPaths<TResolver>>],
  >(
    ...fields: I &
      Distinct<I> &
      NonEmpty<I[0]> &
      Available<Mode, TResult, keyof GroupOutput<TResolver, I extends [object] ? I[0] : I>> &
      (I extends string[]
        ? HasCollision<I, ResolverResult<TResolver>> extends true
          ? never
          : unknown
        : unknown)
  ): QueryBuilder<
    TResolver,
    (Mode extends "summary" ? TResult : {}) & GroupOutput<TResolver, I extends [object] ? I[0] : I>,
    "summary",
    Keys | Paths<I[number]>,
    Metrics,
    Exclude<Pending, Paths<I[number]>>
  > {
    if (!fields.length) throw new Error("groupBy requires a field")
    return this.with((q) => {
      q._groupBy = [...q._groupBy, ...fields.flatMap(namedFields)]
    }) as any
  }

  count(..._args: [] & Available<Mode, TResult, "count">) {
    return this.aggregate<{ count: number }>(["count"])
  }

  min<const I extends Input<OfType<TResolver, number | string | boolean | Date>>>(
    input: I & NonEmpty<I> & Available<Mode, TResult, keyof Output<TResolver, I, "min_">>,
  ) {
    return this.aggregate<Output<TResolver, I, "min_">>(namedFields(input).map((path) => ({ min: path })))
  }

  max<const I extends Input<OfType<TResolver, number | string | boolean | Date>>>(
    input: I & NonEmpty<I> & Available<Mode, TResult, keyof Output<TResolver, I, "max_">>,
  ) {
    return this.aggregate<Output<TResolver, I, "max_">>(namedFields(input).map((path) => ({ max: path })))
  }

  sum<const I extends Input<OfType<TResolver, number>>>(
    input: I & NonEmpty<I> & Available<Mode, TResult, keyof Output<TResolver, I, "sum_">>,
  ) {
    return this.aggregate<Output<TResolver, I, "sum_">>(namedFields(input).map((path) => ({ sum: path })))
  }

  avg<const I extends Input<OfType<TResolver, number>>>(
    input: I & NonEmpty<I> & Available<Mode, TResult, keyof Output<TResolver, I, "avg_">>,
  ) {
    return this.aggregate<Output<TResolver, I, "avg_">>(namedFields(input).map((path) => ({ avg: path })))
  }

  private aggregate<A extends object>(
    ops: Aggregate[],
  ): QueryBuilder<
    TResolver,
    (Mode extends "summary" ? TResult : {}) & A,
    "summary",
    Keys,
    Metrics & A,
    Pending
  > {
    return this.with((q) => {
      q._aggregates = [...q._aggregates, ...ops]
    }) as any
  }

  having(
    conditions: keyof Metrics extends never ? never : FilterConditions<Metrics>,
  ): QueryBuilder<TResolver, TResult, Mode, Keys, Metrics, Pending> {
    return this.with((q) => {
      q._having = [...q._having, copy(conditions)]
    })
  }

  /**
   * Leave out results from the start, applied after sorting and before the
   * limit. An offset past the last result gives no results.
   *
   * @param count - Number of rows to leave out
   * @returns A new builder
   *
   * @example
   * query.sort('params.date', 'desc').offset(50).limit(50)
   */
  offset(count: number): QueryBuilder<TResolver, TResult, Mode, Keys, Metrics, Pending> {
    if (!Number.isInteger(count) || count < 0) {
      throw new Error(`offset() requires a non-negative integer, got ${count}`)
    }
    return this.with((query) => (query._offset = count))
  }

  /**
   * Limit the number of results, applied after sorting and the offset.
   *
   * @param count - Maximum number of rows to return
   * @returns A new builder
   */
  limit(count: number): QueryBuilder<TResolver, TResult, Mode, Keys, Metrics, Pending> {
    if (!Number.isInteger(count) || count < 0) {
      throw new Error(`limit() requires a non-negative integer, got ${count}`)
    }
    return this.with((query) => (query._limit = count))
  }

  // ===========================================================================
  // Select Phase
  // ===========================================================================

  /**
   * Select specific fields using dot-paths (variadic form).
   *
   * @param paths - Dot-paths to select (e.g., 'params.slug', 'frontmatter.title')
   * @returns A new builder with typed result
   *
   * @example
   * query.select('params.slug', 'frontmatter.title')
   * // Result: { slug: string; title: string }
   */
  select<P extends SelectablePaths<ResolverResult<TResolver>>[]>(
    ...paths: Mode extends "summary"
      ? never
      : P & (HasCollision<P, ResolverResult<TResolver>> extends true ? never : P)
  ): QueryBuilder<TResolver, Undot<ResolverResult<TResolver>, P>, "documents">

  /**
   * Select specific fields using an alias object.
   *
   * @param aliases - Map of alias names to dot-paths
   * @returns A new builder with typed result
   *
   * @example
   * query.select({ mySlug: 'params.slug', myTitle: 'frontmatter.title' })
   * // Result: { mySlug: string; myTitle: string }
   */
  select<O extends Record<string, SelectablePaths<ResolverResult<TResolver>>>>(
    aliases: Mode extends "summary" ? never : O,
  ): QueryBuilder<TResolver, UndotWithAliases<ResolverResult<TResolver>, O>, "documents">

  // Implementation
  select(...args: string[] | [Record<string, string>]): QueryBuilder<TResolver, any, "documents"> {
    const [aliases] = args
    const isAliases = typeof aliases === "object" && !Array.isArray(aliases)
    return this.with((query) => {
      query._selectAliases = isAliases ? { ...aliases } : undefined
      query._selectPaths = isAliases ? undefined : (args as string[])
    }) as unknown as QueryBuilder<TResolver, any, "documents">
  }

  // ===========================================================================
  // Execution
  // ===========================================================================

  /**
   * Executes the query and returns all rows. Use {@link QueryBuilder.result} to
   * also get the warnings of a custom resolver.
   *
   * @returns Promise resolving to array of typed results
   */
  async exec(this: this & Ready<Mode, Pending>): Promise<TResult[]> {
    return (await this.result()).rows
  }

  /**
   * Executes the query and returns all rows, with the warnings of a custom
   * resolver. The built-in resolvers do not give warnings.
   *
   * @example
   * const { rows, warnings } = await query.select('params.slug').result()
   */
  async result(this: this & Ready<Mode, Pending>): Promise<QueryResult<TResult>> {
    const summary = this._groupBy.length > 0 || this._aggregates.length > 0
    if (summary && (this._selectPaths || this._selectAliases)) throw new Error("Cannot select in a summary")
    if (!summary && !this._selectPaths && !this._selectAliases) {
      throw new Error(
        "Query execution requires .select(...). Call .select('params.*', 'frontmatter.*', 'body.*') before exec() if you want every namespace.",
      )
    }

    const { rows, warnings } = await runSpec(this.resolver, {
      scan: combineConditions(this._scans.filter((scan) => scan !== undefined)),
      filter: combineConditions(this._filters),
      search: combineSearches(this._searches),
      select: this.getSelectPaths(),
      sort: this._sortKeys,
      limitBy: this._limitBy,
      groupBy: this._groupBy.length ? this._groupBy : undefined,
      aggregates: this._aggregates.length ? this._aggregates : undefined,
      having: this._having.length ? combineConditions(this._having) : undefined,
      offset: this._offset,
      limit: this._limit,
    })
    if (summary) return { rows: rows as TResult[], warnings }
    const flatten = (row: object) =>
      this._selectAliases
        ? undotWithAliases(row as Record<string, unknown>, this._selectAliases)
        : undot(row as Record<string, unknown>, this._selectPaths!)
    return { rows: rows.map(flatten) as TResult[], warnings }
  }

  /**
   * Execute the query and return a single result.
   *
   * @returns A SingleQueryBuilder for accessing the first result after the offset
   */
  single(this: this & Ready<Mode, Pending>): SingleQueryBuilder<TResult> {
    return new SingleQueryBuilder(this.limit(Math.min(this._limit ?? 1, 1)))
  }

  /**
   * Execute the query and stream results.
   *
   * @returns AsyncGenerator yielding typed results one at a time
   */
  async *stream(this: this & Ready<Mode, Pending>): AsyncGenerator<TResult, void, unknown> {
    const results = await this.exec()
    for (const result of results) {
      yield result
    }
  }

  // ===========================================================================
  // Internal
  // ===========================================================================

  /**
   * Returns a copy after changing it. The copy shares its lists with this
   * builder, so `change` has to replace a list and not add to it.
   */
  private with(
    change: (query: QueryBuilder<TResolver, TResult, Mode, Keys, Metrics, Pending>) => void,
  ): QueryBuilder<TResolver, TResult, Mode, Keys, Metrics, Pending> {
    const query = new QueryBuilder<TResolver, TResult, Mode, Keys, Metrics, Pending>(this.resolver)
    Object.assign(query, this)
    change(query)
    return query
  }

  private getSelectPaths(): string[] {
    if (this._selectPaths) {
      return this._selectPaths
    }
    if (this._selectAliases) {
      return Object.values(this._selectAliases)
    }
    return []
  }
}

// =============================================================================
// SingleQueryBuilder
// =============================================================================

/**
 * Builder for single-result queries.
 *
 * @template TResult - The result type
 */
export class SingleQueryBuilder<TResult> {
  private queryBuilder: { exec(): Promise<TResult[]> }

  constructor(queryBuilder: { exec(): Promise<TResult[]> }) {
    this.queryBuilder = queryBuilder
  }

  /**
   * Execute and return the first result, or undefined if none.
   */
  async exec(): Promise<TResult | undefined> {
    const results = await this.queryBuilder.exec()
    return results[0]
  }

  /**
   * Execute and return the first result, throwing if none.
   *
   * @throws Error if no results found
   */
  async execOrThrow(): Promise<TResult> {
    const result = await this.exec()
    if (result === undefined) {
      throw new Error("Query returned no results")
    }
    return result
  }
}

// =============================================================================
// Factory Function
// =============================================================================

/**
 * Create a query builder from a resolver instance.
 *
 * @param resolver - The resolver instance
 * @returns A new QueryBuilder instance
 *
 * @example
 * const results = await from(postsResolver)
 *   .scan({})
 *   .select('params.slug', 'frontmatter.title')
 *   .exec()
 */
export function from<TResolver extends AnyResolver>(resolver: TResolver): QueryBuilder<TResolver> {
  return new QueryBuilder(resolver)
}
