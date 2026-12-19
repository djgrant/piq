/**
 * Tests what JSON cannot express. `engine-spec.test.ts` runs the cases in
 * `spec/engine`, which cover how each filter and group matches.
 */

import { describe, test, expect } from "bun:test"
import { checkConstraints, compileFilter, compileScan } from "../src/resolvers/filter.js"

const circular: Record<string, unknown> = {}
circular.equals = circular

describe("values that JSON does not have are errors", () => {
  test.each([
    ["NaN", NaN],
    ["infinity", { equals: Infinity }],
    ["a date", new Date("2024-01-01")],
    ["a date to equal", { equals: new Date("2024-01-01") }],
    ["a date as a bound", { gte: new Date("2024-01-01") }],
    ["an infinite bound", { lt: Infinity }],
    ["undefined in a list", { in: ["a", undefined] }],
    ["a gap in a list", { in: new Array(1) }],
    ["a symbol", Symbol("a")],
    ["a function", () => true],
    ["a BigInt", 1n],
    ["a BigInt to equal", { equals: 1n }],
    ["an object that contains itself", circular],
  ])("%s", (_, constraint) => {
    expect(() => compileFilter({ v: constraint })).toThrow("Invalid constraint for 'v'")
    expect(() => compileScan({ v: constraint })).toThrow("Invalid constraint for 'v'")
  })
})

describe("undefined", () => {
  test("is an error as a filter, and no constraint as a scan", () => {
    expect(() => compileFilter({ v: undefined })).toThrow("The filter for 'v' is undefined")
    expect(compileScan({ v: undefined })({})).toBe(true)
  })

  test("is an error as a test, so that a range does not lose a bound", () => {
    for (const constraint of [{ equals: undefined }, { not: undefined }, { gte: 1, lt: undefined }]) {
      expect(() => compileFilter({ v: constraint })).toThrow("is undefined")
      expect(() => compileScan({ v: constraint })).toThrow("is undefined")
    }
  })

  test("is the default for ignoreCase", () => {
    const matches = compileFilter({ v: { equals: "a", ignoreCase: undefined } })
    expect(matches({ v: "a" })).toBe(true)
    expect(matches({ v: "A" })).toBe(false)
  })
})

test("errors name the field and the problem", () => {
  expect(() => checkConstraints(undefined, { subject: { contain: "x" } })).toThrow(
    "Invalid constraint for 'subject': `contain` is not a test."
  )
  expect(() => checkConstraints({ year: { equals: null, ignoreCase: "yes" } }, undefined)).toThrow(
    "Invalid constraint for 'year'"
  )
})

describe("groups with values that JSON does not have are errors", () => {
  test.each<[string, object]>([
    ["an undefined item", { any: [{ v: 1 }, undefined] }],
    ["a gap in the items", { any: new Array(1) }],
    ["an undefined key beside the group", { any: [{ v: 1 }], v: undefined }],
    ["an undefined group beside another", { any: [{ v: 1 }], all: undefined }],
  ])("%s", (_, group) => {
    expect(() => compileFilter(group)).toThrow("Invalid filter")
    expect(() => compileScan(group)).toThrow("Invalid scan")
  })

  test("an item of any with only an undefined scan has no constraint", () => {
    expect(() => compileScan({ any: [{ v: 1 }, { v: undefined }] })).toThrow("no constraint")
  })
})

test("names that every object inherits are missing fields", () => {
  expect(compileFilter({ constructor: { exists: true } })({})).toBe(false)
  expect(compileScan({ toString: { exists: false } })({})).toBe(true)
})

test("getters of a class are fields", () => {
  class Post {
    get status() {
      return "draft"
    }
  }
  const post = new Post() as unknown as Record<string, unknown>
  expect(compileFilter({ status: "draft" })(post)).toBe(true)
  expect(compileFilter({ constructor: { exists: true } })(post)).toBe(false)
})

test("scans match params in either Unicode form", () => {
  const forms = ["Café", "Cafe\u0301"]
  for (const slug of forms) {
    for (const text of forms) {
      expect(compileScan({ slug: { word: text } })({ slug })).toBe(true)
    }
  }
})
