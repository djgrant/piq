import { expect, test } from "bun:test"
import { from, staticContent } from "piqit"

function records(...values: unknown[]) {
  return staticContent(values.map((value) => ({ frontmatter: { value } })))
}

test("equivalent nested keys produce the same row in either order", async () => {
  const keys = [{ missing: undefined, list: [undefined, , -0] }, { list: [null, null, 0] }]
  for (const values of [keys, [...keys].reverse()]) {
    const rows = await from(records(...values))
      .groupBy("frontmatter.value")
      .count()
      .exec()
    expect(rows).toStrictEqual([{ value: keys[1], count: 2 }])
  }
})

test("date groups distinguish milliseconds", async () => {
  const early = new Date(1000)
  const late = new Date(1001)
  const rows = await from(records(late, early, early))
    .groupBy("frontmatter.value")
    .count()
    .exec()
  expect(rows).toEqual([
    { value: early, count: 2 },
    { value: late, count: 1 },
  ])
})

test("extrema reject invalid values regardless of order", async () => {
  for (const invalid of [NaN, Infinity, new Date(NaN), 1n, Symbol(), () => 1]) {
    for (const values of [
      [invalid, 1],
      [1, invalid],
    ]) {
      for (const op of ["min", "max"]) {
        await expect(
          records(...values).resolve({
            aggregates: [{ [op]: "frontmatter.value" }],
          } as never),
        ).rejects.toThrow("requires scalar values")
      }
    }
  }
})

test("malformed JavaScript inputs produce query errors", async () => {
  const resolver = records(1)
  for (const spec of [
    { aggregates: [null] },
    { aggregates: [{}] },
    { aggregates: [{ sum: 123 }] },
    { groupBy: [null] },
  ]) {
    await expect(resolver.resolve(spec as never)).rejects.toThrow(/aggregate|summary field/)
  }
  expect(() => from(resolver).limitBy(null as never, 1)).toThrow("limitBy requires")
})
