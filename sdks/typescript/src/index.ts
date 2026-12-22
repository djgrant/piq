/**
 * piqit - The query builder, and a resolver for data in memory
 *
 * This entry point works in any JavaScript runtime, so it must not import
 * Node.js modules.
 *
 * @packageDocumentation
 */

// =============================================================================
// Type Exports
// =============================================================================

export type {
  // StandardSchema types
  StandardSchema,
  StandardSchemaResult,
  StandardSchemaIssue,
  Infer,

  // Type utilities
  SelectablePaths,
  GetFieldName,
  GetPathValue,
  ExpandWildcard,
  HasCollision,
  Undot,
  UndotWithAliases,
  ExpandAllWildcards,
  ValidateSelect,

  // Query types
  Aggregate,
  QuerySpec,
  QueryResult,
  SortDirection,
  SortKey,
  ConstraintOperator,
  Constraints,
  ScanConstraints,
  FilterConditions,
  ScanConditions,
  Group,

  // Resolver types
  CollectionDescription,
  FieldDescription,
  AnyResolver,
  BuiltInResolver,
  Resolved,
  Resolver,
  ResolverQuery,
} from "./types.js"

// =============================================================================
// Query Builder
// =============================================================================

export { QueryBuilder, SingleQueryBuilder, from } from "./query.js"
export { isGroup } from "./conditions.js"
export { staticContent, staticResolver } from "./resolvers/static.js"

// =============================================================================
// Undotting Utilities
// =============================================================================

export {
  undot,
  undotWithAliases,
  undotAll,
  undotAllWithAliases,
  expandWildcards,
} from "./undot.js"

// =============================================================================
// Main API Object
// =============================================================================

import { from } from "./query.js"

/**
 * The main piq API object.
 *
 * @example
 * // Create a query
 * const posts = await piq
 *   .from(postsResolver)
 *   .scan({ pattern: 'content/*.md' })
 *   .filter({ draft: false })
 *   .select('params.slug', 'frontmatter.title')
 *   .exec()
 */
export const piq = {
  /**
   * Start a query from a resolver.
   *
   * @param resolver - The resolver instance
   * @returns A new QueryBuilder instance
   */
  from,
}
