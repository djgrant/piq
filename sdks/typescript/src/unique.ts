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
    const identify = createIdentifier()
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
 * Checks that documents can have the unique fields, when there is no list of
 * fields to check. Every param and frontmatter field can exist.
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
 * Creates a function that returns the same text for two values only when they are
 * equal. Undefined is the same as null, except in an object, where it is the same
 * as a missing field. The order of an object's fields makes no difference.
 */
function createIdentifier(): (value: unknown) => string {
  const references = new Map<unknown, number>()

  const identify = (value: unknown): string => {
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
    // Other objects, such as a Map, can differ in ways that their fields do not
    // show, so each of them only equals itself
    if (!references.has(value)) references.set(value, references.size)
    return `Reference(${references.get(value)})`
  }
  return identify
}
