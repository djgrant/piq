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

import type { FieldPaths, SelectablePaths } from "./select-types.js"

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
 * A query for the `resolve` method of a {@link BuiltInResolver}. A custom
 * resolver receives a {@link ResolverQuery} instead.
 */
export interface QuerySpec<TScan, TFilter, TSelect extends string> {
  /** Constraints on params, or a group */
  scan?: ScanConditions<TScan>
  /** Constraints on frontmatter fields, or a group */
  filter?: FilterConditions<TFilter>
  /** Words, and phrases in double quotes, that a document has to contain */
  search?: string
  /** The paths to return, such as `frontmatter.title` or `params.*` */
  select: TSelect[]
  sort?: SortKey[]
  /**
   * The paths of the fields to have unique rows for, such as `params.package`. Only
   * the first row for each combination of their values is returned, in the order of
   * the sort, which the query then has to have
   */
  uniqueBy?: string[]
  /** The number of rows to leave out from the start, after sorting */
  offset?: number
  /** The largest number of rows to return, after the offset */
  limit?: number
}

/** What `result()` returns. */
export interface QueryResult<Row> {
  rows: Row[]
  /** What the resolver reported, such as records that it could not load */
  warnings: string[]
}

// =============================================================================
// Resolver Interface
// =============================================================================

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

/** The types of a resolver. piq does not validate any values against them. */
interface ResolverSchema<
  TScanSchema extends StandardSchema,
  TFilterSchema extends StandardSchema,
  TResultSchema extends StandardSchema
> {
  /** The params that `scan()` accepts */
  scanParams: TScanSchema
  /** The frontmatter fields that `filter()` accepts */
  filterParams: TFilterSchema
  /** The record, with its values grouped as `{ params: {...}, frontmatter: {...} }` */
  result: TResultSchema
}

/**
 * The query that a custom resolver receives. The resolver can ignore all of
 * it and return every record, or use parts of it to fetch fewer records. piq
 * has checked that the query is valid.
 */
export interface ResolverQuery<TRecord = unknown> {
  /**
   * The path of each field that the records need, such as `frontmatter.title`.
   * These are the fields that the query selects, filters, sorts by or is unique
   * by. When piq searches the records, they are also `body.raw` and every param and frontmatter
   * field that the resolver lists. There are no wildcards.
   */
  fields: string[]

  /**
   * Constraints on params. This is an empty object when there are none. It can
   * be a group, so use `isGroup` before you read a param from it.
   */
  scan: ScanConditions<FieldsOf<TRecord, "params">>

  /**
   * Constraints on frontmatter fields. This is an empty object when there are
   * none. It can be a group, so use `isGroup` before you read a field from it.
   */
  filter: FilterConditions<FieldsOf<TRecord, "frontmatter">>

  /**
   * Words, and phrases in double quotes, that a record has to contain. It is
   * undefined when the query has no search. A resolver with `searches: true` has to
   * apply it. Any other resolver can ignore it.
   */
  search?: string

  /** Empty when the query does not sort */
  sort: SortKey[]

  /**
   * The number of rows that the query needs after filtering and sorting. This
   * includes the rows that the query's offset leaves out, which piq removes
   * afterwards. It is undefined when the query needs every row, when piq has to
   * search the records, and when the query has unique fields.
   *
   * A resolver can only stop at the limit when it has applied every constraint and
   * the sort exactly as piq does, and its own search if it has one.
   */
  limit?: number
}

/** The fields of a record in a namespace, or no fields when it lacks the namespace. */
export type FieldsOf<TRecord, Namespace extends string> = Namespace extends keyof TRecord
  ? NonNullable<TRecord[Namespace]>
  : {}

/** What a custom resolver returns. */
export interface Resolved<TRecord> {
  /**
   * Every record that might match the query. There can be others too, as piq
   * applies the whole query to them.
   */
  records: readonly PartialRecord<TRecord>[]
  /** Problems to report with the rows. Throw an error to fail the query */
  warnings?: readonly string[]
}

/** A record in which every field can be missing or null. */
type PartialRecord<TRecord> = {
  [Namespace in keyof TRecord]?:
    | { [Field in keyof TRecord[Namespace]]?: TRecord[Namespace][Field] | null }
    | null
}

/**
 * A custom resolver, which fetches records from a place such as a database or
 * an API. piq then filters, sorts and selects.
 *
 * `TRecord` is the type of a whole record, with its values grouped by
 * namespace. `scan()` tests its `params`, and `filter()` its `frontmatter`. piq
 * does not check the records against this type when a query runs.
 *
 * @example
 * interface MailRecord {
 *   params: { id: string }
 *   frontmatter: { from: string; date: string }
 * }
 * const mail: Resolver<MailRecord> = {
 *   fields: ['params.id', 'frontmatter.from', 'frontmatter.date'],
 *   resolve: async () => ({ records: await fetchEmails() }),
 * }
 */
export interface Resolver<TRecord> {
  /**
   * The full path of every field that the records can have, such as
   * `frontmatter.title`. A query that uses another field is an error, so list
   * every field of `TRecord`. TypeScript does not report fields that you leave out.
   */
  fields: readonly FieldPaths<TRecord>[]
  /**
   * Whether `resolve` applies the query's `search` itself, such as with the search
   * of an API. piq then does not search the records, as it cannot check the result.
   * It still applies the rest of the query.
   *
   * The default is false. piq then searches the records, so `fields` needs
   * `body.raw`, and each record that matches the scan and the filter needs text in
   * it. Use empty text for a record without a body.
   */
  searches?: boolean
  /** Fetches every record that might match the query. */
  resolve(query: ResolverQuery<TRecord>): Promise<Resolved<TRecord>>
}

/**
 * A property of the `resolve` function of every {@link BuiltInResolver}. Without
 * it, TypeScript would accept a custom resolver that has no `fields`, as it could
 * be a built-in one.
 */
export interface BuiltInMark {
  readonly runsWholeQuery: true
  /** Missing in resolvers from versions of piq that would ignore `uniqueBy` */
  readonly appliesUniqueBy?: true
}

/**
 * A resolver that is part of piq, which `fileMarkdown` and `staticContent`
 * return. It runs whole queries by itself.
 */
export interface BuiltInResolver<
  TScanSchema extends StandardSchema,
  TFilterSchema extends StandardSchema,
  TResultSchema extends StandardSchema
> {
  /** Describes the collection as data, if the shared engine can query it. */
  describe?(): CollectionDescription
  schema: ResolverSchema<TScanSchema, TFilterSchema, TResultSchema>
  /**
   * Runs a query.
   *
   * @returns Rows with their values grouped by namespace
   */
  resolve: BuiltInMark & {
    // TypeScript checks the parameters of a method less strictly than those of a
    // function property. Otherwise, resolvers would not be assignable to `AnyResolver`
    bivarianceHack(
      spec: QuerySpec<
        Infer<TScanSchema>,
        Infer<TFilterSchema>,
        SelectablePaths<Infer<TResultSchema>>
      >
    ): Promise<Partial<Infer<TResultSchema>>[]>
  }["bivarianceHack"]
}

/** Any resolver that a query can start from. */
export type AnyResolver =
  | Resolver<any>
  | BuiltInResolver<StandardSchema, StandardSchema, StandardSchema>
