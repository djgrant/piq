/**
 * piq v2 Select Type System
 *
 * Type-level machinery for dotted-string selects with collision detection.
 */

// =============================================================================
// SelectablePaths - Generate union of all valid dot-paths from namespaced type
// =============================================================================

/**
 * Extract all selectable dot-paths from a namespaced type.
 * Includes individual field paths and wildcard paths.
 *
 * @example
 * type Schema = {
 *   params: { slug: string; year: string }
 *   frontmatter: { title: string }
 * }
 * type Paths = SelectablePaths<Schema>
 * // = 'params.slug' | 'params.year' | 'frontmatter.title' | 'params.*' | 'frontmatter.*'
 */
export type SelectablePaths<T> = T extends object
  ? {
      [K in keyof T & string]: T[K] extends object
        ? `${K}.*` | { [F in keyof T[K] & string]: `${K}.${F}` }[keyof T[K] & string]
        : never
    }[keyof T & string]
  : never

/** The paths of single fields, without wildcards. */
export type FieldPaths<T> = Exclude<SelectablePaths<T>, `${string}.*`>

// =============================================================================
// GetFieldName - Extract the last segment of a dot-path
// =============================================================================

/**
 * Extract the final field name from a dot-path.
 *
 * @example
 * type Name = GetFieldName<'params.slug'>  // 'slug'
 * type Name2 = GetFieldName<'frontmatter.author.name'>  // 'name'
 */
export type GetFieldName<S extends string> = S extends `${string}.${infer Rest}`
  ? GetFieldName<Rest>
  : S

// =============================================================================
// GetPathValue - Get the value type at a dot-path
// =============================================================================

/**
 * Get the value type at a specific dot-path in a namespaced type.
 *
 * @example
 * type V = GetPathValue<Schema, 'params.slug'>  // string
 * type V2 = GetPathValue<Schema, 'frontmatter.tags'>  // string[]
 */
export type GetPathValue<T, S extends string> = S extends `${infer NS}.${infer Field}`
  ? NS extends keyof T
    ? T[NS] extends object
      ? Field extends keyof T[NS]
        ? T[NS][Field]
        : never
      : never
    : never
  : never

// =============================================================================
// ExpandWildcard - Expand wildcard paths to all fields in namespace
// =============================================================================

/**
 * Expand a wildcard path to all individual field paths.
 * Non-wildcard paths pass through unchanged.
 *
 * @example
 * type Expanded = ExpandWildcard<Schema, 'params.*'>
 * // = 'params.slug' | 'params.year'
 */
export type ExpandWildcard<T, S extends string> = S extends `${infer NS}.*`
  ? NS extends keyof T
    ? T[NS] extends object
      ? { [F in keyof T[NS] & string]: `${NS}.${F}` }[keyof T[NS] & string]
      : never
    : never
  : S

// =============================================================================
// HasCollision - Detect duplicate final segments in path array
// =============================================================================

/**
 * A union of `[path, name]` for the values of a row. A path is named after its
 * last segment, but a wildcard keeps the whole name of each field, also when
 * the name has dots. Without a schema, wildcards do not expand.
 */
type RowValues<T, Paths extends readonly string[]> = {
  [K in keyof Paths]: Paths[K] extends infer P extends string ? NamePath<T, P> : never
}[number]

type NamePath<T, P extends string> = unknown extends T
  ? [P, GetFieldName<P>]
  : P extends `${infer NS}.*`
    ? ExpandWildcard<T, P> extends infer E
      ? E extends `${NS}.${infer Name}`
        ? [E, Name]
        : never
      : never
    : [P, GetFieldName<P>]

/** `true` for each value in `All` that shares its name with another path. */
type CollidingValues<All extends [string, string], V extends [string, string] = All> =
  V extends V
    ? [Exclude<Extract<All, [string, V[1]]>[0], V[0]>] extends [never]
      ? never
      : true
    : never

/**
 * Detect if two different selected paths have the same final segment, which
 * would make them overwrite each other in the flattened row. Pass the schema
 * as `T` to expand wildcards before comparing; selecting the same path twice
 * is not a collision.
 *
 * @example
 * type C1 = HasCollision<['params.slug', 'frontmatter.title']>  // false
 * type C2 = HasCollision<['params.title', 'frontmatter.title']>  // true
 * type C3 = HasCollision<['params.*', 'frontmatter.*'], Schema>  // true only if the namespaces share a field
 */
export type HasCollision<Paths extends readonly string[], T = unknown> =
  true extends CollidingValues<RowValues<T, Paths>> ? true : false

// =============================================================================
// Undot - Build flat result type from selected paths
// =============================================================================

/**
 * Build a flat object type from an array of selected paths.
 * Uses the final segment of each path as the property name. Wildcards such as
 * `params.*` expand to every field in the namespace, by its whole name.
 *
 * @example
 * type Result = Undot<Schema, ['params.slug', 'frontmatter.title']>
 * // = { slug: string; title: string }
 */
export type Undot<T, Paths extends readonly string[]> = {
  [V in RowValues<T, Paths> as V[1]]: GetPathValue<T, V[0]>
}

// =============================================================================
// UndotWithAliases - Build result type with custom property names
// =============================================================================

/**
 * Build a flat object type using alias names as properties.
 *
 * @example
 * type Result = UndotWithAliases<Schema, { postSlug: 'params.slug'; postTitle: 'frontmatter.title' }>
 * // = { postSlug: string; postTitle: string }
 */
export type UndotWithAliases<T, Aliases extends Record<string, string>> = {
  [K in keyof Aliases]: Aliases[K] extends string ? GetPathValue<T, Aliases[K]> : never
}

// =============================================================================
// ExpandAllWildcards - Expand all wildcards in a path array
// =============================================================================

/**
 * Expand all wildcard paths in an array to their individual field paths.
 *
 * @example
 * type Expanded = ExpandAllWildcards<Schema, ['params.*', 'frontmatter.title']>
 * // = 'params.slug' | 'params.year' | 'frontmatter.title'
 */
export type ExpandAllWildcards<T, Paths extends readonly string[]> = {
  [K in keyof Paths]: ExpandWildcard<T, Paths[K] & string>
}[number]

// =============================================================================
// ValidateSelect - Ensures no collisions (for use in type constraints)
// =============================================================================

/**
 * Validate a select array has no collisions.
 * Returns the paths if valid, never if collision detected. Pass the schema as
 * `T` to expand wildcards first.
 */
export type ValidateSelect<Paths extends readonly string[], T = unknown> =
  HasCollision<Paths, T> extends true ? never : Paths

// =============================================================================
// Re-exports for convenience
// =============================================================================

export type {
  SelectablePaths as Paths,
  GetFieldName as FieldName,
  GetPathValue as PathValue,
  HasCollision as Collision,
  Undot as FlattenPaths,
  UndotWithAliases as FlattenAliases
}
