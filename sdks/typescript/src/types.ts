/**
 * piq v2 Core Types
 *
 * These types establish the contract between piq core and resolvers.
 * The resolver owns schemas; piq owns query shape and result transformation.
 */

// =============================================================================
// StandardSchema Interface (for Zod/Valibot compatibility)
// =============================================================================

/**
 * Result of a StandardSchema validation
 */
export type StandardSchemaResult<T> =
  | { readonly value: T; readonly issues?: undefined }
  | { readonly issues: readonly StandardSchemaIssue[] }

/**
 * A validation issue from StandardSchema
 */
export interface StandardSchemaIssue {
  readonly message: string
  readonly path?: readonly (string | number | symbol | StandardSchemaPathSegment)[]
}

/**
 * A path segment object from StandardSchema v1.
 */
export interface StandardSchemaPathSegment {
  readonly key: string | number | symbol
}

/**
 * StandardSchema interface for interoperability with Zod, Valibot, etc.
 * @see https://github.com/standard-schema/standard-schema
 */
export interface StandardSchema<T = unknown> {
  readonly "~standard": {
    readonly version: 1
    readonly vendor: string
    readonly validate: (value: unknown) => StandardSchemaResult<T> | Promise<StandardSchemaResult<T>>
  }
}

/**
 * Infer the output type from a StandardSchema
 */
export type Infer<S> = S extends StandardSchema<infer T> ? T : never

// =============================================================================
// Type Utilities (from select-types.ts)
// =============================================================================

export type {
  SelectablePaths,
  GetFieldName,
  GetPathValue,
  ExpandWildcard,
  HasCollision,
  Undot,
  UndotWithAliases,
  ExpandAllWildcards,
  ValidateSelect
} from "./select-types.js"

import type { SelectablePaths } from "./select-types.js"

// =============================================================================
// Scan and Filter Constraints
// =============================================================================

type Scalar = string | number | boolean | null

/** The values that a filter on the field can compare with. */
type Comparable<T> = T extends readonly (infer Item)[] ? ScalarOf<Item> : ScalarOf<T>

type ScalarOf<T> = unknown extends T
  ? Scalar
  : // Documents are not converted to match their schema, so their dates are text
    T extends Date
    ? string
    : Extract<T, Scalar>

type TestName =
  | "equals" | "contains" | "word" | "in" | "not" | "exists"
  | "gt" | "gte" | "lt" | "lte" | "ignoreCase"

/** Adds the other names as `never`, as unions accept any member's properties. */
type Only<T> = T extends unknown ? T & { [K in Exclude<TestName, keyof T>]?: never } : never

type LowerBound<B> = { gt: B; gte?: never } | { gte: B; gt?: never }
type UpperBound<B> = { lt: B; lte?: never } | { lte: B; lt?: never }

/** Distributes over the types of bounds, as both bounds must have the same type. */
type Range<B> = B extends unknown
  ? LowerBound<B> | UpperBound<B> | (LowerBound<B> & UpperBound<B>)
  : never

/** Text fields take any text as a bound, even if their own type is narrower. */
type BoundOf<V> = (V extends string ? string : never) | (V extends number ? number : never)

type Test<V, Bound> =
  | ([V] extends [never]
      ? never
      : { equals: V; ignoreCase?: boolean } | { in: readonly V[]; ignoreCase?: boolean })
  | (Extract<V, string> extends never
      ? never
      : { contains: string; ignoreCase?: boolean } | { word: string; ignoreCase?: boolean })
  | Range<Bound>
  | { not: V | Only<Test<V, Bound>> }
  | { exists: boolean }

/**
 * Operator form of a scan or filter constraint, for a field of type `T`. An
 * object has exactly one test, and a range can have two bounds.
 *
 * - `equals` matches the same value.
 * - `in` matches when `equals` would match any of the values.
 * - `contains` matches text that includes the substring.
 * - `word` matches text that includes the whole word or phrase.
 * - `gt`, `gte`, `lt` and `lte` match numbers or text within the bounds.
 * - `exists` tests whether there is a value other than null and the empty list.
 * - `not` matches exactly what a value or another operator does not, which
 *   includes documents without the field.
 *
 * A list matches when any of its items does. Set `ignoreCase: true` beside
 * `equals`, `in`, `contains` or `word` to compare text without regard to case.
 *
 * @example
 * { from: { equals: 'alice@example.com', ignoreCase: true } }
 * { date: { gte: '2026-10-01', lt: '2026-12-16' } }
 * { from: { not: { contains: 'noreply' } } }
 */
export type ConstraintOperator<T = unknown> = Only<Test<Comparable<T>, BoundOf<Comparable<T>>>>

/**
 * Constraints accepted by `filter()`. Each value is either an exact value or a
 * {@link ConstraintOperator}.
 */
export type Constraints<T> = {
  [K in keyof T]?: Comparable<T[K]> | ConstraintOperator<T[K]>
}

/**
 * Constraints accepted by `scan()`. They are the same as for `filter()`, but
 * text can also have numbers as bounds. The param is then read as a number.
 */
export type ScanConstraints<T> = {
  [K in keyof T]?: Comparable<T[K]> | Only<Test<Comparable<T[K]>, ScanBoundOf<Comparable<T[K]>>>>
}

type ScanBoundOf<V> = BoundOf<V> | (V extends string ? number : never)

/**
 * Combines several conditions. With `any`, at least one item has to match. With
 * `all`, every item has to. A list makes the object a group, so a field that is
 * called `any` or `all` can still be filtered.
 */
export type Group<Item> = AnyGroup<Item> | AllGroup<Item>

// These are interfaces because FilterConditions and ScanConditions pass
// themselves as `Item`, which is a circular reference with a type alias
interface AnyGroup<Item> {
  any: readonly Item[]
  all?: never
}

interface AllGroup<Item> {
  all: readonly Item[]
  any?: never
}

/**
 * Disallows the keys `any` and `all`, except when they are fields. Otherwise,
 * a mistake inside a group would be accepted as an unknown field.
 */
type NotGroup<T> = { [K in Exclude<"any" | "all", keyof T>]?: never }

/**
 * What `filter()` accepts. This is an object of fields that all have to match,
 * or a {@link Group} of these objects and other groups.
 *
 * @example
 * { any: [{ from: { contains: 'acme' } }, { subject: { word: 'invoice' } }] }
 */
export type FilterConditions<T> =
  | (Constraints<T> & NotGroup<T>)
  | AnyGroup<FilterConditions<T>>
  | AllGroup<FilterConditions<T>>

/** What `scan()` accepts. It has the same form as {@link FilterConditions}. */
export type ScanConditions<T> =
  | (ScanConstraints<T> & NotGroup<T>)
  | AnyGroup<ScanConditions<T>>
  | AllGroup<ScanConditions<T>>

// =============================================================================
// QuerySpec
// =============================================================================

/** Sort direction */
export type SortDirection = "asc" | "desc"

export interface SortKey {
  /** Concrete dot-path, such as `params.date` */
  path: string
  direction: SortDirection
}

/**
 * Specification for a query against a resolver.
 *
 * @template TScan - The type of scan parameters (glob patterns, etc.)
 * @template TFilter - The type of filter parameters (predicates)
 * @template TSelect - The selectable paths as a string union
 */
export interface QuerySpec<TScan, TFilter, TSelect extends string> {
  /**
   * Parameters for the initial scan phase (e.g., path params).
   * These narrow down which files/items to consider.
   * The query builder has checked that the constraints are valid.
   * See {@link ConstraintOperator} for what they match.
   *
   * This can be a group, so use `isGroup` before you read a param from it.
   */
  scan?: ScanConditions<TScan>

  /**
   * Parameters for filtering scanned items.
   * Applied after scan to further reduce the result set.
   * The query builder has checked that the constraints are valid.
   * See {@link ConstraintOperator} for what they match.
   *
   * This can be a group, so use `isGroup` before you read a field from it.
   */
  filter?: FilterConditions<TFilter>

  /**
   * Fields to include in the result using dot-notation paths.
   * e.g., ["frontmatter.title", "params.slug", "body.content"]
   */
  select: TSelect[]

  /**
   * The order the caller wants. The query builder always sorts the returned
   * rows, so a resolver can ignore this.
   */
  sort?: SortKey[]

  /**
   * The number of rows the query needs, after sorting. The query builder
   * always applies it, so a resolver can ignore it.
   *
   * When the query has an offset, this number includes the rows that the
   * offset leaves out. The query builder leaves them out afterwards.
   *
   * A resolver may leave out rows only when it has applied the whole filter
   * and can tell that the missing rows come after the first `limit` rows in
   * `sort` order, as defined by `createRowComparator`.
   */
  limit?: number
}

// =============================================================================
// Resolver Interface
// =============================================================================

/**
 * A resolver that can query a data source and return typed results.
 *
 * The resolver owns its schemas:
 * - scanParams: What parameters control the initial scan (e.g., glob patterns)
 * - filterParams: What parameters filter the results (e.g., predicates)
 * - result: The namespaced shape of results { params: {...}, frontmatter: {...}, body: {...} }
 *
 * @template TScanSchema - StandardSchema for scan parameters
 * @template TFilterSchema - StandardSchema for filter parameters
 * @template TResultSchema - StandardSchema for the namespaced result shape
 */
/**
 * Optional introspection metadata a resolver can expose for tooling
 * (e.g. the piq CLI's schema output). StandardSchema doesn't support
 * enumerating fields, so resolvers surface what they know here.
 */
export interface ResolverMeta {
  /** Keys accepted by scan() */
  scanKeys?: string[]
  /** Keys accepted by filter() */
  filterKeys?: string[]
  /** Concrete selectable dot-paths */
  selectPaths?: string[]
}

/**
 * A frontmatter field, or only its name when nothing else is known. The
 * details are for people and agents. They do not affect queries.
 */
export type FieldDescription =
  | string
  | {
      name: string
      /** Omitted when it is not known, or is not a plain JSON type */
      type?: "string" | "number" | "boolean" | "array" | "object"
      /** Whether documents may leave the field out */
      optional?: boolean
      description?: string
    }

/**
 * A collection of files described as plain data, so that an engine written in
 * another language can query it. Has the same form as a collection in
 * `piq.json`.
 */
export interface CollectionDescription {
  /** The directory to search. A relative path starts at the project root */
  base: string
  /** The pattern of file paths under `base` */
  path: string
  /** Known frontmatter fields. Omitted when any field may exist */
  fields?: FieldDescription[]
  /** The body parts that queries may select */
  body?: Array<"raw" | "html" | "headings">
}

export interface Resolver<
  TScanSchema extends StandardSchema,
  TFilterSchema extends StandardSchema,
  TResultSchema extends StandardSchema
> {
  /**
   * Optional introspection metadata for tooling.
   */
  meta?: ResolverMeta
  /**
   * Describes the collection as data, if `resolve` behaves the same as the
   * shared engine would. Resolvers that run their own code leave this out.
   */
  describe?(): CollectionDescription | undefined
  /**
   * The schemas that define this resolver's contract.
   */
  schema: {
    /** Schema for scan parameters */
    scanParams: TScanSchema
    /** Schema for filter parameters */
    filterParams: TFilterSchema
    /** Schema for result shape (namespaced: { params: {...}, frontmatter: {...}, body: {...} }) */
    result: TResultSchema
  }

  /**
   * Execute a query against this resolver.
   *
   * @param spec - The query specification with scan, filter, and select parameters
   * @returns A promise resolving to an array of partial results based on selected fields
   */
  resolve(
    spec: QuerySpec<
      Infer<TScanSchema>,
      Infer<TFilterSchema>,
      SelectablePaths<Infer<TResultSchema>>
    >
  ): Promise<Partial<Infer<TResultSchema>>[]>
}
