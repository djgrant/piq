/**
 * Shared Constraint Matching
 *
 * One implementation of scan and filter constraints for all resolvers, so
 * matching behaves the same in fileMarkdown, staticContent, and anything else.
 */

import type { ConstraintOperator } from "../types.js"

/** Tests a single field value against a compiled constraint. */
export type Matcher = (actual: unknown) => boolean

const OPERATOR_KEYS = new Set(["equals", "contains", "ignoreCase"])

function isPlainObject(value: unknown): value is Record<string, unknown> {
  if (value === null || typeof value !== "object" || Array.isArray(value)) return false
  const proto = Object.getPrototypeOf(value)
  return proto === Object.prototype || proto === null
}

/**
 * Reads a constraint as an operator object.
 *
 * @returns The operator, or `undefined` when the constraint is an exact value
 * @throws Error when a plain object is not a valid operator, so typos such as
 *   `{ contain: 'x' }` fail loudly instead of matching nothing
 */
export function parseOperator(constraint: unknown): ConstraintOperator | undefined {
  if (!isPlainObject(constraint)) return undefined

  const describe = () =>
    `Invalid constraint ${JSON.stringify(constraint)}. ` +
    `Use { equals: value } or { contains: 'text' }, optionally with ignoreCase: true.`

  const keys = Object.keys(constraint)
  const hasEquals = keys.includes("equals")
  const hasContains = keys.includes("contains")
  if (hasEquals === hasContains || keys.some((key) => !OPERATOR_KEYS.has(key))) {
    throw new Error(describe())
  }
  if (hasContains && typeof constraint.contains !== "string") {
    throw new Error(describe())
  }
  if ("ignoreCase" in constraint && typeof constraint.ignoreCase !== "boolean") {
    throw new Error(describe())
  }
  return constraint as ConstraintOperator
}

/**
 * Compiles a constraint into a matcher.
 *
 * Exact values compare with strict equality. `{ equals }` does the same, and
 * with `ignoreCase` compares strings case-insensitively. `{ contains }`
 * substring-matches string values, and string arrays when any element
 * contains the needle.
 */
export function compileConstraint(constraint: unknown): Matcher {
  const operator = parseOperator(constraint)
  if (!operator) return (actual) => actual === constraint

  // toLowerCase is locale-independent, so results don't vary with the host locale
  const fold = operator.ignoreCase ? (s: string) => s.toLowerCase() : (s: string) => s

  if (operator.contains !== undefined) {
    const needle = fold(operator.contains)
    const hit = (value: unknown) => typeof value === "string" && fold(value).includes(needle)
    return (actual) => (Array.isArray(actual) ? actual.some(hit) : hit(actual))
  }

  const expected = operator.equals
  if (operator.ignoreCase && typeof expected === "string") {
    const folded = fold(expected)
    return (actual) => typeof actual === "string" && fold(actual) === folded
  }
  return (actual) => actual === expected
}

/**
 * Compiles filter constraints into a record predicate. Every constraint must
 * match.
 */
export function compileFilter(
  filter: Record<string, unknown> | undefined
): (record: Record<string, unknown>) => boolean {
  const matchers = Object.entries(filter ?? {}).map(
    ([key, constraint]) => [key, compileConstraint(constraint)] as const
  )
  return (record) => matchers.every(([key, matches]) => matches(record[key]))
}

/**
 * Compiles scan constraints into a predicate over path params.
 *
 * Path params are always strings, so exact values are compared as strings
 * (`scan({ year: 2024 })` matches `year: '2024'`). `undefined` and `null`
 * constraints are ignored.
 */
export function compileScan(
  scan: Record<string, unknown> | undefined
): (params: Record<string, unknown>) => boolean {
  const matchers: Array<readonly [string, Matcher]> = []
  for (const [key, constraint] of Object.entries(scan ?? {})) {
    if (constraint === undefined || constraint === null) continue
    const operator = parseOperator(constraint)
    const normalized = !operator
      ? String(constraint)
      : operator.contains !== undefined
        ? operator
        : { ...operator, equals: String(operator.equals) }
    matchers.push([key, compileConstraint(normalized)])
  }
  return (params) => matchers.every(([key, matches]) => matches(params[key]))
}

/**
 * Returns the exact, case-sensitive string a scan constraint requires, or
 * `undefined` when the constraint can match more than one string. Resolvers
 * that enumerate paths use this to decide which params can narrow the search
 * up front.
 */
export function exactScanValue(constraint: unknown): string | undefined {
  if (constraint === undefined || constraint === null) return undefined
  const operator = parseOperator(constraint)
  if (!operator) return String(constraint)
  if (operator.contains === undefined && !operator.ignoreCase) return String(operator.equals)
  return undefined
}
