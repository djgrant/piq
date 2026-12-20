/**
 * Unique Fields
 *
 * The TypeScript version of the "Unique fields" section of `spec/README.md`, for
 * resolvers that do not use the Rust engine.
 */

import { isPlainObject } from "./conditions.js"
import { readField, splitPath } from "./record.js"
import type { SortKey } from "./types.js"

/**
 * Compiles unique fields into a function that keeps the first record for each
 * combination of their values. It returns all records when there are no fields.
 *
 * @throws Error when a path is invalid, or when there is no sort to say which
 * record is the first
 */
export function compileUnique(
  uniqueBy: readonly string[],
  sort: readonly SortKey[]
): <T extends object>(records: T[]) => T[] {
  checkUnique(uniqueBy, sort)
  if (uniqueBy.length === 0) return (records) => records
  return (records) => {
    const seen = new Set<string>()
    return records.filter((record) => {
      const key = identify(uniqueBy.map((path) => readField(record, path)))
      return !seen.has(key) && seen.add(key)
    })
  }
}

function checkUnique(uniqueBy: unknown, sort: readonly SortKey[]): void {
  if (!Array.isArray(uniqueBy)) throw new Error("uniqueBy must be a list of paths")
  for (const path of uniqueBy) {
    if (typeof path !== "string" || splitPath(path)[1] === "" || path.endsWith(".*")) {
      throw new Error(
        `uniqueBy needs the path of a field, such as 'params.slug', got: '${String(path)}'`
      )
    }
  }
  if (uniqueBy.length > 0 && sort.length === 0) {
    throw new Error(
      "uniqueBy keeps the first row for each value, so the query needs a sort to say which row " +
        "is the first"
    )
  }
}

/**
 * Checks the unique fields for a resolver that does not know which fields its
 * documents have. Any name is valid in `params` and `frontmatter`.
 *
 * @throws Error for any other path that a Markdown document does not have, as
 * every row would have the same value
 */
export function checkDocumentFields(uniqueBy: readonly string[] = []): void {
  const others = ["body.raw", "body.html", "body.headings", "file.path"]
  for (const path of uniqueBy) {
    const [namespace] = splitPath(path)
    if (namespace !== "params" && namespace !== "frontmatter" && !others.includes(path)) {
      throw new Error(`Unknown uniqueBy field '${path}'`)
    }
  }
}

/**
 * Returns the same text for two values only when they are equal. Undefined is the
 * same as null, except in an object, where it is the same as a missing field. The
 * order of an object's fields makes no difference.
 *
 * Dates are compared by their time. Objects of other classes, such as a URL, are
 * compared by their text, as in a sort.
 *
 * @throws Error for an object whose text does not show what it contains
 */
function identify(value: unknown): string {
  if (value === null || value === undefined) return "null"
  if (typeof value === "string") return JSON.stringify(value)
  // The text of negative zero is also "0"
  if (typeof value === "number" || typeof value === "boolean") return String(value)
  if (typeof value === "bigint") return `${value}n`
  // Unlike map(), this includes the empty items of a sparse list
  if (Array.isArray(value)) return `[${Array.from(value, identify).join()}]`
  if (value instanceof Date) return `Date(${value.getTime()})`
  if (isPlainObject(value)) {
    const fields = Object.entries(value)
      .filter(([, item]) => item !== undefined)
      .map(([name, item]) => `${JSON.stringify(name)}:${identify(item)}`)
    return `{${fields.sort().join()}}`
  }
  const text = String(value)
  // The default text, such as "[object Map]", is the same for different values
  if (text === Object.prototype.toString.call(value)) {
    throw new Error(`uniqueBy cannot compare values of the type '${text.slice(8, -1)}'`)
  }
  return `Object(${JSON.stringify(text)})`
}
