/**
 * Filesystem Markdown Resolver
 *
 * Gives the Rust engine a typed interface. The engine lists, reads, filters
 * and sorts files. This module only describes the collection to it.
 */

import * as engine from "../engine.js"
import { runsWholeQuery } from "../run.js"
import { parseSearch } from "./search.js"
import type { BuiltInResolver, CollectionDescription, Infer, StandardSchema } from "../types.js"
import type { BodyOptions, BodyResult, Heading } from "./markdown.js"
import { createParamsSchema, type PathParams } from "./path-params.js"
import { checkConstraints,compileFilter } from "./filter.js"
import { describeFields } from "./fields.js"

// =============================================================================
// Types
// =============================================================================

/**
 * Options for creating a file markdown resolver.
 */
export interface FileMarkdownOptions<
  TPath extends string,
  TFrontmatter extends StandardSchema,
  TBody extends BodyOptions
> {
  /**
   * Base directory for finding files.
   * Can be absolute or relative to cwd.
   */
  base: string

  /**
   * Path pattern with {param} placeholders.
   * @example '{year}/{slug}.md'
   */
  path: TPath

  /**
   * Schema for validating frontmatter.
   * The schema's inferred type defines filter parameters.
   */
  frontmatter: TFrontmatter

  /**
   * Body parsing options.
   * @default { raw: false, html: false, headings: false }
   */
  body?: TBody
}

/**
 * The shape of results from a file markdown resolver.
 */
export interface FileMarkdownResult<
  TParams,
  TFrontmatter,
  TBody extends BodyResult
> {
  params: TParams
  frontmatter: TFrontmatter
  body: TBody
  /** Source file location, selectable as 'file.path' */
  file: { path: string }
}

/**
 * Type for body shape based on options.
 */
type ComputedBodyShape<T extends BodyOptions | undefined> = T extends BodyOptions
  ? {
      raw: T["raw"] extends true ? string : never
      html: T["html"] extends true ? string : never
      headings: T["headings"] extends true ? Heading[] : never
    }
  : Record<string, never>

/**
 * Clean up body shape to remove never types.
 */
type CleanBodyShape<T> = {
  [K in keyof T as T[K] extends never ? never : K]: T[K]
}

// =============================================================================
// Result Schema Factory
// =============================================================================

/**
 * Create a result schema for the resolver.
 * This schema validates the namespaced result shape.
 */
function createResultSchema<TFrontmatter, TBody extends BodyResult>(
  frontmatterSchema: StandardSchema<TFrontmatter>,
  bodyOptions: BodyOptions
): StandardSchema<FileMarkdownResult<Record<string, string>, TFrontmatter, TBody>> {
  return {
    "~standard": {
      version: 1,
      vendor: "piqit/resolvers",
      async validate(value: unknown) {
        if (value === null || typeof value !== "object") {
          return { issues: [{ message: "Expected object" }] }
        }

        const obj = value as Record<string, unknown>

        // Validate params
        if (obj.params == null || typeof obj.params !== "object") {
          return { issues: [{ message: "Missing params", path: ["params"] }] }
        }

        // Validate frontmatter using the provided schema
        const fmResult = await frontmatterSchema["~standard"].validate(obj.frontmatter)
        if (fmResult.issues) {
          return {
            issues: fmResult.issues.map((issue) => ({
              ...issue,
              path: ["frontmatter", ...(issue.path || [])],
            })),
          }
        }

        // Validate body shape
        if (bodyOptions.raw || bodyOptions.html || bodyOptions.headings) {
          if (obj.body == null || typeof obj.body !== "object") {
            return { issues: [{ message: "Missing body", path: ["body"] }] }
          }
        }

        return { value: obj as unknown as FileMarkdownResult<Record<string, string>, TFrontmatter, TBody> }
      },
    },
  }
}

// =============================================================================
// Resolver Factory
// =============================================================================

/**
 * Create a filesystem markdown resolver.
 *
 * @example
 * const postsResolver = fileMarkdown({
 *   base: 'content/posts',
 *   path: '{year}/{slug}.md',
 *   frontmatter: z.object({
 *     title: z.string(),
 *     status: z.enum(['draft', 'published']),
 *   }),
 *   body: { html: true, headings: true }
 * })
 */
export function fileMarkdown<
  TPath extends string,
  TFrontmatter extends StandardSchema,
  TBody extends BodyOptions = Record<string, never>
>(
  options: FileMarkdownOptions<TPath, TFrontmatter, TBody>
): BuiltInResolver<
  StandardSchema<Partial<PathParams<TPath>>>,
  TFrontmatter,
  StandardSchema<
    FileMarkdownResult<
      PathParams<TPath>,
      Infer<TFrontmatter>,
      CleanBodyShape<ComputedBodyShape<TBody>>
    >
  >
> {
  const paramNames = engine.pathParams(options.path)
  // Later changes of directory must not move the collection
  const root = process.cwd()
  const bodyOptions: BodyOptions = options.body ?? {}
  const body = (["raw", "html", "headings"] as const).filter((part) => bodyOptions[part])

  // Create schemas
  const scanSchema = createParamsSchema(paramNames) as StandardSchema<Partial<PathParams<TPath>>>
  const resultSchema = createResultSchema(
    options.frontmatter,
    bodyOptions
  ) as StandardSchema<
    FileMarkdownResult<
      PathParams<TPath>,
      Infer<TFrontmatter>,
      CleanBodyShape<ComputedBodyShape<TBody>>
    >
  >

  // Frontmatter keys are introspectable when the schema is a Zod object
  // (StandardSchema itself has no field enumeration)
  const frontmatterShape = (options.frontmatter as { shape?: Record<string, unknown> }).shape
  const filterKeys = frontmatterShape ? Object.keys(frontmatterShape) : undefined

  const collection: CollectionDescription = {
    base: options.base,
    path: options.path,
    ...(filterKeys && { fields: filterKeys }),
    ...(body.length > 0 && { body }),
  }

  return {
    describe: () => ({
      ...collection,
      ...(filterKeys && { fields: describeFields(options.frontmatter, filterKeys) }),
    }),

    schema: {
      scanParams: scanSchema,
      filterParams: options.frontmatter,
      result: resultSchema,
    },

    resolve: runsWholeQuery(async (spec) => {
      // The engine cannot find these mistakes, as it receives JSON, which drops
      // undefined values, and turns NaN into null and dates into text
      checkConstraints(spec.scan, spec.filter)
      if (spec.having !== undefined) compileFilter(spec.having,"having")
      if (spec.search !== undefined) parseSearch(spec.search)

      const rows = await engine.query(root, collection, {
        scan: spec.scan,
        filter: spec.filter,
        search: spec.search,
        select: spec.select,
        sort: spec.sort,
        limitBy: spec.limitBy,
        groupBy: spec.groupBy,
        aggregates: spec.aggregates,
        having: spec.having,
        offset: spec.offset,
        limit: spec.limit,
      })
      return rows as Partial<
        FileMarkdownResult<
          PathParams<TPath>,
          Infer<TFrontmatter>,
          CleanBodyShape<ComputedBodyShape<TBody>>
        >
      >[]
    }),
  }
}
