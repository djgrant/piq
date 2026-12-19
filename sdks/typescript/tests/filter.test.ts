import { describe, test, expect } from "bun:test"
import {
  compileConstraint,
  compileFilter,
  compileScan,
  exactScanValue,
  parseOperator,
} from "../src/resolvers/filter.js"

describe("compileConstraint", () => {
  test("exact values use strict equality", () => {
    const matches = compileConstraint("published")
    expect(matches("published")).toBe(true)
    expect(matches("Published")).toBe(false)
    expect(compileConstraint(3)(3)).toBe(true)
    expect(compileConstraint(3)("3")).toBe(false)
    expect(compileConstraint(null)(null)).toBe(true)
  })

  test("equals matches like an exact value", () => {
    const matches = compileConstraint({ equals: "alice@example.com" })
    expect(matches("alice@example.com")).toBe(true)
    expect(matches("Alice@Example.com")).toBe(false)
  })

  test("equals with ignoreCase compares strings without case", () => {
    const matches = compileConstraint({ equals: "Alice@Example.com", ignoreCase: true })
    expect(matches("alice@example.com")).toBe(true)
    expect(matches("ALICE@EXAMPLE.COM")).toBe(true)
    expect(matches("bob@example.com")).toBe(false)
    expect(matches(undefined)).toBe(false)
  })

  test("ignoreCase has no effect on non-string values", () => {
    expect(compileConstraint({ equals: 3, ignoreCase: true })(3)).toBe(true)
    expect(compileConstraint({ equals: 3, ignoreCase: true })("3")).toBe(false)
    expect(compileConstraint({ equals: "3", ignoreCase: true })(3)).toBe(false)
  })

  test("contains substring-matches strings case-sensitively", () => {
    const matches = compileConstraint({ contains: "Kickoff" })
    expect(matches("Kickoff notes")).toBe(true)
    expect(matches("kickoff notes")).toBe(false)
    expect(matches(42)).toBe(false)
  })

  test("contains with ignoreCase ignores case on both sides", () => {
    const matches = compileConstraint({ contains: "KICKOFF", ignoreCase: true })
    expect(matches("Kickoff notes")).toBe(true)
    expect(matches("Retro summary")).toBe(false)
  })

  test("contains matches string arrays when any element contains the needle", () => {
    expect(compileConstraint({ contains: "tut" })(["intro", "tutorial"])).toBe(true)
    expect(compileConstraint({ contains: "TUT" })(["intro", "tutorial"])).toBe(false)
    expect(compileConstraint({ contains: "TUT", ignoreCase: true })(["intro", "tutorial"])).toBe(
      true
    )
    expect(compileConstraint({ contains: "1" })([1, 2])).toBe(false)
  })

  test("ignoreCase: false behaves like the case-sensitive operator", () => {
    expect(compileConstraint({ contains: "kickoff", ignoreCase: false })("Kickoff")).toBe(false)
    expect(compileConstraint({ equals: "kickoff", ignoreCase: false })("Kickoff")).toBe(false)
  })

  test("non-plain objects are exact values, not operators", () => {
    const date = new Date("2024-01-01")
    expect(compileConstraint(date)(date)).toBe(true)
    expect(compileConstraint(["a"])(["a"])).toBe(false)
  })
})

describe("parseOperator", () => {
  test("returns undefined for exact values", () => {
    expect(parseOperator("x")).toBeUndefined()
    expect(parseOperator(null)).toBeUndefined()
    expect(parseOperator(["x"])).toBeUndefined()
  })

  test.each([
    ["an unknown key", { contain: "x" }],
    ["no operator", { ignoreCase: true }],
    ["an empty object", {}],
    ["both operators", { equals: "x", contains: "x" }],
    ["a non-string contains", { contains: 1 }],
    ["a non-boolean ignoreCase", { contains: "x", ignoreCase: "yes" }],
  ])("rejects %s", (_, constraint) => {
    expect(() => parseOperator(constraint)).toThrow("Invalid constraint")
  })
})

describe("compileFilter", () => {
  test("requires every constraint to match", () => {
    const matches = compileFilter({
      from: { equals: "ALICE", ignoreCase: true },
      subject: { contains: "notes" },
    })
    expect(matches({ from: "alice", subject: "Kickoff notes" })).toBe(true)
    expect(matches({ from: "alice", subject: "Retro" })).toBe(false)
    expect(matches({ from: "bob", subject: "Kickoff notes" })).toBe(false)
  })

  test("matches everything when there are no constraints", () => {
    expect(compileFilter(undefined)({})).toBe(true)
    expect(compileFilter({})({ any: 1 })).toBe(true)
  })

  test("validates operators when compiled, before any records are seen", () => {
    expect(() => compileFilter({ subject: { contain: "x" } })).toThrow("Invalid constraint")
  })
})

describe("compileScan", () => {
  test("compares exact values as strings", () => {
    expect(compileScan({ year: 2024 })({ year: "2024" })).toBe(true)
    expect(compileScan({ year: { equals: 2024 } })({ year: "2024" })).toBe(true)
    expect(compileScan({ year: "2024" })({ year: "2023" })).toBe(false)
  })

  test("ignores undefined and null constraints", () => {
    expect(compileScan({ year: undefined, slug: null })({ year: "2024" })).toBe(true)
  })

  test("supports operators", () => {
    const matches = compileScan({
      from: { equals: "Alice", ignoreCase: true },
      subject: { contains: "kick", ignoreCase: true },
    })
    expect(matches({ from: "alice", subject: "Kickoff notes" })).toBe(true)
    expect(matches({ from: "alice", subject: "Retro" })).toBe(false)
  })

  test("matches accents in either form", () => {
    const forms = ["Café", "Cafe\u0301"]
    for (const slug of forms) {
      for (const text of forms) {
        expect(compileScan({ slug: text })({ slug })).toBe(true)
        expect(compileScan({ slug: { equals: text } })({ slug })).toBe(true)
        expect(compileScan({ slug: { contains: text.slice(2) } })({ slug })).toBe(true)
      }
    }
  })

  test("a constraint on a missing param does not match", () => {
    expect(compileScan({ time: { contains: "09" } })({ date: "2024-01-05" })).toBe(false)
  })
})

describe("exactScanValue", () => {
  test("returns the string for exact, case-sensitive constraints", () => {
    expect(exactScanValue("2024")).toBe("2024")
    expect(exactScanValue(2024)).toBe("2024")
    expect(exactScanValue({ equals: "2024" })).toBe("2024")
    expect(exactScanValue({ equals: "2024", ignoreCase: false })).toBe("2024")
  })

  test("returns undefined when the constraint can match several strings", () => {
    expect(exactScanValue(undefined)).toBeUndefined()
    expect(exactScanValue({ equals: "a", ignoreCase: true })).toBeUndefined()
    expect(exactScanValue({ contains: "a" })).toBeUndefined()
  })
})
