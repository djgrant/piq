/**
 * Text Search
 *
 * The TypeScript version of the "Search" section of `spec/README.md`. Every query
 * checks its search here. Only resolvers that do not use the Rust engine also
 * match documents here.
 */

import { readField, readNamespace, splitPath } from "../record.js"
import { compileWord, paramText } from "./filter.js"

/** The field that a search looks in for the body. */
export const BODY = "body.raw"

/** Tells whether a search looks in a field. */
export function isSearched(field: string): boolean {
  const [namespace] = splitPath(field)
  return field === BODY || namespace === "params" || namespace === "frontmatter"
}

/**
 * Splits a search into its words, and its phrases in double quotes.
 *
 * @throws Error that says what is wrong, when the search is invalid
 */
export function parseSearch(search: unknown): string[] {
  const fail = (problem: string) => new Error(`Invalid search. ${problem}.`)
  if (typeof search !== "string") throw fail("It must be text")
  const parts = search.split('"')
  if (parts.length % 2 === 0) throw fail("A double quote is not closed")
  const terms = parts.flatMap((part, i) => {
    // Every second part is between two quotes
    if (i % 2 === 0) return part.split(/\s+/).filter((word) => word !== "")
    const phrase = part.trim()
    if (phrase === "") throw fail("A phrase between double quotes needs some text")
    return [phrase]
  })
  if (terms.length === 0) throw fail("It needs at least one word")
  return terms
}

/**
 * Combines searches that all have to match into a single search.
 *
 * @throws Error when any of them is invalid
 */
export function combineSearches(searches: readonly string[]): string | undefined {
  // Joining could hide an error, such as a quote that the next text closes
  searches.forEach(parseSearch)
  return searches.length > 0 ? searches.join(" ") : undefined
}

/**
 * Compiles a search into a function that tests records.
 *
 * @param fields - The paths of the fields that records have. Without it, every
 * param and frontmatter field is searched
 * @returns A function that throws when a record has no text in `body.raw`, even
 * when its other fields contain every term
 * @throws Error when the search is invalid
 */
export function compileSearch(
  search: unknown,
  fields?: readonly string[]
): (record: object) => boolean {
  // A phrase also matches where a line is wrapped
  const compileTerm = (term: string) => compileWord(...term.toLowerCase().split(/\s+/))
  const terms = parseSearch(search).map((term) => ({
    isInText: compileTerm(term),
    // Params have their accents in NFC. Other texts keep the form they are written in
    isInParam: compileTerm(term.normalize("NFC")),
  }))
  const readAll = (namespace: string): ((record: object) => unknown[]) => {
    if (!fields) return (record) => Object.values(readNamespace(record, namespace))
    const paths = fields.filter((field) => splitPath(field)[0] === namespace)
    return (record) => paths.map((path) => readField(record, path))
  }
  const readParams = readAll("params")
  const readFrontmatter = readAll("frontmatter")

  return (record) => {
    const body = readField(record, BODY)
    if (typeof body !== "string") {
      throw new Error(
        `Cannot search a record without text in '${BODY}'. Add the body, or empty text if ` +
          "there is none"
      )
    }
    const params = readParams(record).flatMap((param) => paramText(param)?.toLowerCase() ?? [])
    // flat() gives the items of lists, but not those of lists inside lists
    const texts = [...readFrontmatter(record).flat(), body].flatMap((value) =>
      typeof value === "string" ? value.toLowerCase() : []
    )
    return terms.every(({ isInText, isInParam }) => texts.some(isInText) || params.some(isInParam))
  }
}
