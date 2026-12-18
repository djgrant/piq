/**
 * Types for the params in a path pattern, such as `{year}/{slug}.md`
 */

import type { StandardSchema } from "../types.js"

/**
 * Extract params from a path pattern string at the type level.
 * Params inside `<...>` optional segments become optional properties.
 *
 * @example
 * type Params = ExtractParams<'{year}/{slug}.md'>
 * // = { year: string } & { slug: string }
 *
 * type Params = ExtractParams<'{date}< {time}> {slug}.md'>
 * // = { date: string } & { time?: string } & { slug: string }
 */
export type ExtractParams<P extends string> =
  P extends `${infer Head}<${infer Opt}>${infer Rest}`
    ? ExtractParams<Head> & Partial<ExtractParams<Opt>> & ExtractParams<Rest>
    : P extends `${string}{${infer Param}}${infer Rest}`
      ? { [K in ExtractParamName<Param>]: string } & ExtractParams<Rest>
      : {}

type ExtractParamName<T extends string> = T extends `${infer Name}:${string}` ? Name : T

/**
 * Simplify a type by flattening intersections.
 * Converts { a: string } & { b: string } to { a: string; b: string }
 */
export type Simplify<T> = { [K in keyof T]: T[K] }

/**
 * Extract and simplify params from a path pattern.
 */
export type PathParams<P extends string> = Simplify<ExtractParams<P>>

/** Creates a schema that accepts string values for some or all params. */
export function createParamsSchema(
  paramNames: string[]
): StandardSchema<Record<string, string>> {
  return {
    "~standard": {
      version: 1,
      vendor: "piqit/resolvers",
      validate(value: unknown) {
        if (value === null || typeof value !== "object") {
          return {
            issues: [{ message: "Expected object" }],
          }
        }

        const obj = value as Record<string, unknown>

        // All params should be strings if present
        for (const name of paramNames) {
          const val = obj[name]
          if (val !== undefined && typeof val !== "string") {
            return {
              issues: [{ message: `Param ${name} must be a string`, path: [name] }],
            }
          }
        }

        return { value: obj as Record<string, string> }
      },
    },
  }
}
