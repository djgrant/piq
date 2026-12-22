/**
 * Scan and Filter Matching
 *
 * The TypeScript version of the rules in the "Filters" and "Groups" sections
 * of `spec/README.md`, for resolvers that do not use the Rust engine.
 */

import { isGroup, isPlainObject } from "../conditions.js"
import { readValue } from "../record.js"

/** Tests a param or field, which is undefined when the document lacks it. */
export type Matcher = (actual: unknown) => boolean

type Scalar = string | number | boolean | null

/** How params differ from fields. */
interface Target {
  /** Converts text in a constraint to the form that the values have */
  text(text: string): string
  /** Converts a value that `equals` or `in` compares with */
  scalar(value: Scalar): Scalar
  /** Reads a value to compare it with a number */
  number(actual: unknown): number | undefined
}

const FIELD: Target = {
  text: (text) => text,
  scalar: (value) => value,
  number: (actual) => (typeof actual === "number" ? actual : undefined),
}

const PARAM: Target = {
  // Programs on macOS often save accents in another form than people type
  text: (text) => text.normalize("NFC"),
  scalar: (value) => (value === null ? null : String(value).normalize("NFC")),
  number: (actual) => {
    // Number() ignores spaces, and reads empty text as 0
    if (typeof actual !== "string" || actual === "" || /\s/.test(actual)) return undefined
    const number = Number(actual)
    return Number.isFinite(number) ? number : undefined
  },
}

const TESTS = new Set(["equals", "contains", "word", "in", "not", "exists"])
const IGNORE_CASE_TESTS = new Set(["equals", "contains", "word", "in"])
const BOUNDS = new Set(["gt", "gte", "lt", "lte"])

/**
 * Compiles a constraint into a function that tests a value.
 *
 * @throws Error that says what is wrong, when the constraint is invalid
 */
function compile(constraint: unknown, target: Target): Matcher {
  if (constraint === null || typeof constraint !== "object" || Array.isArray(constraint)) {
    return compile({ equals: constraint }, target)
  }

  const { ignoreCase, ...tests } = constraint as Record<string, unknown>
  const names = Object.keys(tests)
  const unknown = names.find((name) => !TESTS.has(name) && !BOUNDS.has(name))
  if (unknown !== undefined) throw new Error(`\`${unknown}\` is not a test`)
  // Ignoring an undefined bound would return documents that it should exclude
  const missing = names.find((name) => tests[name] === undefined)
  if (missing !== undefined) throw new Error(`\`${missing}\` is undefined`)

  const [name] = names
  if (name === undefined) {
    throw new Error(
      "Use one of equals, contains, word, in, not, exists, or a range with gt, gte, lt or lte"
    )
  }
  const isRange = names.every((name) => BOUNDS.has(name))
  if (names.length > 1 && !isRange) throw new Error("Use only one test")
  if (ignoreCase !== undefined) {
    if (typeof ignoreCase !== "boolean") throw new Error("`ignoreCase` must be true or false")
    if (!IGNORE_CASE_TESTS.has(name)) {
      throw new Error("`ignoreCase` only works with equals, contains, word and in")
    }
  }
  if (isRange) return matchAnyItem(compileRange(tests, target))

  const value = tests[name]
  if (name === "not") {
    const matches = compile(value, target)
    return (actual) => !matches(actual)
  }
  if (name === "exists") {
    if (typeof value !== "boolean") throw new Error("`exists` must be true or false")
    return (actual) => value === (Array.isArray(actual) ? actual.length > 0 : actual != null)
  }

  // toLowerCase does not depend on the locale, so results are the same everywhere
  const fold = <T>(value: T) =>
    ignoreCase && typeof value === "string" ? value.toLowerCase() : value

  if (name === "equals" || name === "in") {
    if (name === "in" && !Array.isArray(value)) throw new Error("`in` must be a list")
    // Array.from turns the gaps of a sparse list into undefined, which is an error
    const values = name === "in" ? Array.from(value as unknown[]) : [value]
    const expected = values.map((value) => fold(target.scalar(checkScalar(value))))
    return matchAnyItem((actual) => {
      const folded = fold(actual)
      return expected.some((value) => folded === value)
    })
  }

  if (typeof value !== "string") throw new Error(`\`${name}\` must be text`)
  if (name === "word" && value.trim() === "") throw new Error("`word` needs some text")
  const text = fold(target.text(value))
  const matches =
    name === "word" ? compileWord(text) : (actual: string) => actual.includes(text)
  return matchAnyItem((actual) => typeof actual === "string" && matches(fold(actual)))
}

/**
 * Makes a matcher accept a list when any of its items matches. Items that are
 * lists or objects never match, as `matches` only accepts single values.
 */
function matchAnyItem(matches: Matcher): Matcher {
  return (actual) => (Array.isArray(actual) ? actual.some(matches) : matches(actual))
}

function checkScalar(value: unknown): Scalar {
  if (value === null || typeof value === "string" || typeof value === "boolean") return value
  if (typeof value === "number" && Number.isFinite(value)) return value
  throw new Error("A value to match must be text, a finite number, a boolean or null")
}

function compileRange(bounds: Record<string, unknown>, target: Target): Matcher {
  if (("gt" in bounds && "gte" in bounds) || ("lt" in bounds && "lte" in bounds)) {
    throw new Error("A range can have one lower and one upper bound")
  }
  const values = Object.values(bounds)
  if (values.every((value) => typeof value === "number" && Number.isFinite(value))) {
    const within = compareWith(bounds as Record<string, number>)
    return (actual) => {
      const number = target.number(actual)
      return number !== undefined && within(number)
    }
  }
  if (values.every((value) => typeof value === "string")) {
    const within = compareWith(
      Object.fromEntries(Object.entries(bounds).map(([key, text]) => [key, target.text(text as string)]))
    )
    return (actual) => typeof actual === "string" && within(actual)
  }
  throw new Error("The bounds of a range must be finite numbers, or must all be text")
}

function compareWith<T extends string | number>({ gt, gte, lt, lte }: Record<string, T>) {
  return (actual: T) =>
    (gt === undefined || actual > gt) &&
    (gte === undefined || actual >= gte) &&
    (lt === undefined || actual < lt) &&
    (lte === undefined || actual <= lte)
}

// Han, Hiragana, Katakana and Thai are written without spaces, so a word can
// end anywhere beside them
const WORD_CHARACTER = String.raw`(?![\p{scx=Han}\p{scx=Hiragana}\p{scx=Katakana}\p{scx=Thai}])[\p{L}\p{N}]`
// A mark, such as an accent, belongs to the character before it
const WORD_BOUNDARY = String.raw`(?!(?<=${WORD_CHARACTER}\p{M}*)(?:\p{M}|${WORD_CHARACTER}))`

// A match can only start at the first character of a run, which keeps long runs fast
const WHITESPACE = String.raw`(?<!\s)\s+`

/**
 * Compiles a test for a word or phrase. The test is case-sensitive, so a caller that
 * ignores case has to put both texts in lower case.
 *
 * @param parts - The word or phrase. Between two parts, the text needs at least one
 * whitespace character, and can have more
 */
export function compileWord(...parts: string[]): (actual: string) => boolean {
  const escaped = parts.map((part) => part.replace(/[\\^$.*+?()[\]{}|/]/g, "\\$&"))
  const pattern = new RegExp(WORD_BOUNDARY + escaped.join(WHITESPACE) + WORD_BOUNDARY, "u")
  // Most text does not contain the word, and includes() is much faster
  return (actual) => parts.every((part) => actual.includes(part)) && pattern.test(actual)
}

/** Compiles the constraint of a param or field, and names it in errors. */
function compileNamed(name: string, constraint: unknown, target: Target): Matcher {
  try {
    return compile(constraint, target)
  } catch (error) {
    throw new Error(`Invalid constraint for '${name}': ${(error as Error).message}.`)
  }
}

type Predicate = (record: Record<string, unknown>) => boolean

interface Conditions {
  matches: Predicate
  /** Whether the conditions have any constraint, even one that always matches */
  isConstrained: boolean
}

type Stage = "scan" | "filter" | "having"

/** Compiles an object of fields or a group. */
function compileConditions(conditions: unknown, stage: Stage): Conditions {
  const fail = (problem: string) => new Error(`Invalid ${stage}: ${problem}.`)
  // The entries of a Map would be ignored
  if (!isPlainObject(conditions)) {
    throw fail("Expected a plain object of fields, or a group with `any` or `all`")
  }
  if (!isGroup(conditions)) {
    const matchers = stage === "scan" ? scanMatchers(conditions) : filterMatchers(conditions,stage)
    return { matches: matchAll(matchers), isConstrained: matchers.length > 0 }
  }

  const [name, ...others] = Object.keys(conditions)
  if (others.length > 0) throw fail("A group with `any` or `all` cannot have other keys")
  // Array.from turns the gaps of a sparse list into undefined, which is an error
  const items = Array.from(Object.values(conditions)[0] as unknown[], (item) =>
    compileConditions(item, stage)
  )
  if (items.length === 0) throw fail(`\`${name}\` needs at least one item`)
  if (name === "all") {
    return {
      matches: (record) => items.every(({ matches }) => matches(record)),
      isConstrained: items.some(({ isConstrained }) => isConstrained),
    }
  }
  // An item without a constraint matches everything, so the whole group would too
  if (!items.every(({ isConstrained }) => isConstrained)) {
    throw fail("An item of `any` has no constraint")
  }
  return { matches: (record) => items.some(({ matches }) => matches(record)), isConstrained: true }
}

type NamedMatcher = readonly [name: string, matches: Matcher]

function matchAll(matchers: NamedMatcher[]): Predicate {
  return (record) => matchers.every(([name, matches]) => matches(readValue(record, name)))
}

function filterMatchers(filter: object,stage:Stage): NamedMatcher[] {
  return Object.entries(filter).map(([name, constraint]) => {
    // Ignoring it would return documents that the filter should exclude
    if (constraint === undefined) throw new Error(`The ${stage} for '${name}' is undefined`)
    return [name, compileNamed(name, constraint, FIELD)]
  })
}

/**
 * Returns a param as the text that a scan tests, or undefined when it is missing.
 * Records can have params that are numbers, booleans or null.
 */
export function paramText(param: unknown): string | undefined {
  return param == null ? undefined : String(param).normalize("NFC")
}

/** Compiles the constraints on params, without those that have no effect. */
function scanMatchers(scan: object): NamedMatcher[] {
  const matchers: NamedMatcher[] = []
  for (const [name, constraint] of Object.entries(scan)) {
    if (constraint === undefined || constraint === null) continue
    const matches = compileNamed(name, constraint, PARAM)
    if (constraint.equals === null) continue
    matchers.push([name, (param) => matches(paramText(param))])
  }
  return matchers
}

/**
 * Compiles a query's filter into a predicate over fields.
 *
 * @throws Error when a constraint is invalid or undefined, or a group is invalid
 */
export function compileFilter(filter: object | undefined,stage:"filter"|"having"="filter"): Predicate {
  return compileConditions(filter === undefined ? {} : filter, stage).matches
}

/**
 * Compiles a query's scan into a predicate over path params. Params are
 * compared as text, except with bounds that are numbers. A param that is null
 * counts as missing. Constraints that are undefined, null or `{ equals: null }`
 * are ignored.
 *
 * @throws Error when a constraint or a group is invalid
 */
export function compileScan(scan: object | undefined): Predicate {
  return compileConditions(scan === undefined ? {} : scan, "scan").matches
}

/**
 * Checks the scan and the filter of a query, for code that does not compile them.
 *
 * @throws Error when a constraint or a group is invalid, or a filter is undefined
 */
export function checkConstraints(scan: object | undefined, filter: object | undefined): void {
  compileScan(scan)
  compileFilter(filter)
}
