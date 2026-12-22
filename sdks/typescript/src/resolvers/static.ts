/**
 * Static Content Resolver
 *
 * A resolver for querying pre-compiled content in edge environments
 * like Cloudflare Workers where filesystem access is not available.
 *
 * Content is compiled at build time and bundled as a static module.
 *
 * @example
 * // 1. Build script compiles content:
 * // build-content.ts
 * import { fileMarkdown } from "piqit/resolvers";
 * const posts = fileMarkdown({ ... });
 * const allPosts = await posts.resolve({ scan: {}, filter: {}, select: ["params.*", "frontmatter.*", "body.*"] });
 * await Bun.write("src/generated/content.ts", `export const posts = ${JSON.stringify(allPosts)};`);
 *
 * // 2. Worker imports and uses static resolver:
 * // worker.ts
 * import { posts } from "./generated/content";
 * import { piq, staticContent } from "piqit";
 *
 * const postsResolver = staticContent(posts);
 *
 * const results = await piq.from(postsResolver)
 *   .filter({ author: "John" })
 *   .select("params.slug", "frontmatter.title")
 *   .exec();
 */


import { compileQuery, runsWholeQuery } from "../run.js"
import type { BuiltInResolver, StandardSchema } from "../types.js"
import { checkDocumentFields } from "../group.js"

// =============================================================================
// Schema Factories
// =============================================================================

/**
 * Create a passthrough schema that accepts any value.
 * Used for static content where validation happened at build time.
 */
function createPassthroughSchema<T>(): StandardSchema<T> {
  return {
    "~standard": {
      version: 1,
      vendor: "piqit/resolvers/static",
      validate(value: unknown) {
        return { value: value as T }
      },
    },
  }
}

// =============================================================================
// Resolver Factory
// =============================================================================

/**
 * Create a static content resolver from pre-compiled data.
 *
 * This resolver is designed for edge environments like Cloudflare Workers
 * where filesystem access is not available. Content is compiled at build
 * time and bundled as a static module.
 *
 * @param data - Array of pre-compiled content items
 * @returns A resolver that queries the static data
 *
 * @example
 * // In your worker:
 * import { posts } from "./generated/content";
 * import { piq, staticContent } from "piqit";
 *
 * const postsResolver = staticContent(posts);
 *
 * export default {
 *   async fetch(request: Request) {
 *     const results = await piq.from(postsResolver)
 *       .scan({ year: "2024" })
 *       .select("params.slug", "frontmatter.title")
 *       .exec();
 *
 *     return Response.json(results);
 *   }
 * };
 */
export function staticContent<T extends object>(
  data: T[]
): BuiltInResolver<
  StandardSchema<Partial<Record<string, unknown>>>,
  StandardSchema<Partial<Record<string, unknown>>>,
  StandardSchema<T>
> {
  const scanSchema = createPassthroughSchema<Partial<Record<string, unknown>>>()
  const filterSchema = createPassthroughSchema<Partial<Record<string, unknown>>>()
  const resultSchema = createPassthroughSchema<T>()

  return {
    schema: {
      scanParams: scanSchema,
      filterParams: filterSchema,
      result: resultSchema,
    },

    resolve: runsWholeQuery(async (spec) => {
      const { run, source } = compileQuery(spec)
      checkDocumentFields(spec.limitBy?.fields)
      if (spec.groupBy?.length || spec.aggregates?.length) checkDocumentFields(source.select, "summary")
      return run(data) as Partial<T>[]
    }),
  }
}

/**
 * Alias for staticContent - provides a more descriptive name for the use case.
 */
export const staticResolver = staticContent
