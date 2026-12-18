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

/**
 * Operator form of a scan or filter constraint.
 *
 * - `equals` matches values that are strictly equal.
 * - `contains` matches string values that include the substring, and string
 *   arrays where any element includes it.
 *
 * Matching is case-sensitive. Set `ignoreCase: true` to compare strings
 * without regard to case. `ignoreCase` has no effect on non-string values.
 *
 * @example
 * { from: { equals: 'alice@example.com', ignoreCase: true } }
 * { subject: { contains: 'kickoff', ignoreCase: true } }
 */
export type ConstraintOperator<T = unknown> =
  | { equals: T; contains?: never; ignoreCase?: boolean }
  | { contains: string; equals?: never; ignoreCase?: boolean }

/**
 * Constraints accepted by `scan()` and `filter()`. Each value is either an
 * exact value or a {@link ConstraintOperator}.
 */
export type Constraints<T> = {
  [K in keyof T]?: T[K] | ConstraintOperator<T[K]>
}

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
   * Values are exact matches or operator objects such as { contains: '...' }.
   */
  scan?: Constraints<TScan>

  /**
   * Parameters for filtering scanned items.
   * Applied after scan to further reduce the result set.
   * Values are exact matches or operator objects such as { contains: '...' }.
   */
  filter?: Constraints<TFilter>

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
   * The number of rows the caller wants, after sorting. The query builder
   * always applies it, so a resolver can ignore it.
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
