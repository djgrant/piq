/**
 * Type-level tests for scan and filter constraints.
 */

import { isGroup } from "../src/conditions.js"
import { from } from "../src/query.js"
import { staticContent } from "../src/resolvers/static.js"
import type { Resolver, ResolverQuery, StandardSchema } from "../src/types.js"

declare const resolver: Resolver<
  StandardSchema<{ year: string; from: string; time?: string }>,
  StandardSchema<{
    subject: string
    priority: number
    tags: string[]
    scores: number[]
    draft: boolean
    status?: "open" | "closed"
    note: string | null
    to: string | string[]
    size: number | string
    sent: Date
    extra: { a: string }
    raw: unknown
  }>,
  StandardSchema<{ params: { year: string } }>
>
declare const maybeText: string | undefined
declare const statuses: readonly ("open" | "closed")[]

// Text fields accept every test
from(resolver)
  .filter({ subject: "Kickoff" })
  .filter({ subject: { equals: "kickoff", ignoreCase: true } })
  .filter({ subject: { contains: "kick", ignoreCase: true } })
  .filter({ subject: { word: "art", ignoreCase: true } })
  .filter({ subject: { in: ["a", "b"], ignoreCase: true } })
  .filter({ subject: { gte: "a", lt: "b" } })
  .filter({ subject: { gt: "a" } })
  .filter({ subject: { lte: "b" } })
  .filter({ subject: { exists: false } })
  .filter({ subject: { not: "a" } })
  .filter({ subject: { not: { contains: "a", ignoreCase: true } } })
  .filter({ subject: { not: { not: { gt: "a" } } } })

// Other fields accept the tests that suit them. Lists take the type of their items
from(resolver)
  .filter({ priority: { gte: 1, lte: 3 } })
  .filter({ priority: { in: [1, 2] } })
  .filter({ draft: { not: true } })
  .filter({ tags: "planning" })
  .filter({ tags: { contains: "plan" } })
  .filter({ tags: { not: { in: ["a"] } } })
  .filter({ scores: { gt: 3, lt: 6 } })
  .filter({ status: { in: statuses } })
  .filter({ status: { contains: "op" } })
  .filter({ status: { lt: "m" } })
  .filter({ note: { not: null } })
  .filter({ to: { word: "sam" } })
  .filter({ size: { gt: 3 } })
  .filter({ size: { gt: "3" } })
  .filter({ sent: { gte: "2026-10-01" } })
  .filter({ extra: { exists: true } })
  .filter({ extra: { not: { exists: true } } })
  .filter({ raw: { gt: 3 } })
  .filter({ raw: { not: { word: "a" } } })

// Params are text, but can be compared with a number
from(resolver)
  .scan({ year: "2024" })
  .scan({ year: { gte: 2024 } })
  .scan({ year: { gte: "2024", lt: "2026" } })
  .scan({ year: { not: { gt: 2024, lt: 2026 } } })
  .scan({ from: { equals: "alice", ignoreCase: true } })
  .scan({ from: { not: { contains: "noreply" } } })
  .scan({ time: { exists: false } })

// @ts-expect-error - equals must match the field's type
from(resolver).filter({ priority: { equals: "3" } })

// @ts-expect-error - the values of in have the field's type
from(resolver).filter({ priority: { in: ["3"] } })

// @ts-expect-error - a value inside not has the field's type
from(resolver).filter({ priority: { not: "3" } })

// @ts-expect-error - literal types only equal their own values
from(resolver).filter({ status: "opened" })

// @ts-expect-error - contains takes a string
from(resolver).filter({ subject: { contains: 1 } })

// @ts-expect-error - contains needs a text field
from(resolver).filter({ priority: { contains: "1" } })

// @ts-expect-error - word needs a text field, also inside not
from(resolver).filter({ priority: { not: { word: "1" } } })

// @ts-expect-error - word needs a list of text
from(resolver).filter({ scores: { word: "1" } })

// @ts-expect-error - a list is not a value to equal
from(resolver).filter({ tags: ["planning"] })

// @ts-expect-error - an object is not a value to equal
from(resolver).filter({ extra: { equals: { a: "b" } } })

// @ts-expect-error - ranges need numbers or text
from(resolver).filter({ draft: { gt: false } })

// @ts-expect-error - bounds have the field's type
from(resolver).filter({ priority: { gt: "3" } })

// @ts-expect-error - only params convert text to numbers
from(resolver).filter({ subject: { gt: 3 } })

// @ts-expect-error - both bounds have the same type
from(resolver).scan({ year: { gte: 2024, lt: "2026" } })

// @ts-expect-error - both bounds have the same type
from(resolver).filter({ size: { gt: 3, lt: "6" } })

// @ts-expect-error - a range has one lower bound
from(resolver).filter({ priority: { gt: 1, gte: 1 } })

// @ts-expect-error - a range has one upper bound
from(resolver).filter({ priority: { gt: 1, lt: 3, lte: 3 } })

// The manual shows this for an optional bound
from(resolver).filter({
  subject: maybeText === undefined ? { gte: "a" } : { gte: "a", lt: maybeText },
})

// @ts-expect-error - a bound that may be undefined would be an error in the query
from(resolver).filter({ subject: { gte: "a", lt: maybeText } })

// @ts-expect-error - an operator object has one test
from(resolver).filter({ subject: { equals: "a", contains: "a" } })

// @ts-expect-error - a range is one test
from(resolver).filter({ subject: { gt: "a", exists: true } })

// @ts-expect-error - an operator object has a test
from(resolver).filter({ subject: {} })

// @ts-expect-error - ignoreCase is a boolean
from(resolver).filter({ subject: { contains: "a", ignoreCase: "yes" } })

// @ts-expect-error - ignoreCase goes inside not
from(resolver).filter({ subject: { not: { contains: "a" }, ignoreCase: true } })

// @ts-expect-error - ignoreCase does not work with ranges
from(resolver).filter({ subject: { gt: "a", ignoreCase: true } })

// @ts-expect-error - dates are compared as text
from(resolver).filter({ sent: new Date() })

// @ts-expect-error - unknown fields are rejected
from(resolver).scan({ slug: "x" })

// @ts-expect-error - unknown tests are rejected when the field's type is not known
from(staticContent([{ params: {} }])).filter({ title: { contain: "x" } })

// Groups
from(resolver)
  .filter({ any: [{ subject: { word: "art" } }, { priority: { gt: 1 }, draft: true }] })
  .filter({ all: [{ tags: "a" }, { any: [{ tags: "b" }, { all: [{ tags: { not: "c" } }] }] }] })
  .filter({ any: statuses.map((status) => ({ status })) })
  .scan({ any: [{ year: { gte: 2024 } }, { from: "sam" }] })
  .offset(5)

// @ts-expect-error - fields in a group have to exist
from(resolver).filter({ any: [{ nope: "x" }] })

// @ts-expect-error - also in a group inside a group
from(resolver).filter({ all: [{ any: [{ nope: "x" }] }] })

// @ts-expect-error - constraints in a group suit the field
from(resolver).filter({ any: [{ priority: { contains: "1" } }] })

// @ts-expect-error - only scans compare text with numbers, also in a group
from(resolver).filter({ any: [{ subject: { gt: 3 } }] })

// @ts-expect-error - a group has no other keys
from(resolver).filter({ any: [{ draft: true }], subject: "a" })

// @ts-expect-error - a group has no other keys, also inside a group
from(resolver).filter({ all: [{ any: [{ draft: true }], subject: "a" }] })

// @ts-expect-error - any and all cannot be in the same object
from(resolver).filter({ any: [{ draft: true }], all: [{ draft: true }] })

// @ts-expect-error - a group needs a list
from(resolver).filter({ any: { draft: true } })

// @ts-expect-error - params are not fields
from(resolver).filter({ any: [{ year: "2024" }] })

// Fields can have the names of groups
declare const namedAny: Resolver<
  StandardSchema<{}>,
  StandardSchema<{ any: string; all: number }>,
  StandardSchema<{ params: {} }>
>
from(namedAny)
  .filter({ any: "x", all: { gt: 1 } })
  .filter({ any: [{ any: { in: ["x"] } }, { all: 1 }] })

// Fields of any name
const anyNames = staticContent([{ params: {} }])
from(anyNames).filter({ any: [{ title: { contains: "x" } }, { any: "y" }] })

// @ts-expect-error - unknown tests are rejected in a group too
from(anyNames).filter({ any: [{ title: { contain: "x" } }] })

// Resolvers have to handle groups
export function readSpec(
  spec: ResolverQuery<{ year: string }, { status: string }>,
  open: ResolverQuery<Record<string, unknown>, Record<string, unknown>>
) {
  // @ts-expect-error - the scan can be a group
  void spec.scan.year
  // @ts-expect-error - the filter can be a group
  void spec.filter.status
  // @ts-expect-error - also when the names of the params are not known
  void open.scan.year

  if (isGroup(spec.scan)) {
    const items = spec.scan.any ?? spec.scan.all
    for (const item of items) if (!isGroup(item)) void item.year
  } else {
    void spec.scan.year
  }
  if (!isGroup(open.scan)) void open.scan.year
}

// A custom resolver without `fields` does not compile, as it would fail when it runs
const { schema } = anyNames
// @ts-expect-error - no `fields`, and a list in place of `{ records }`
from({ schema, resolve: async () => [{ params: {} }] })
// @ts-expect-error - a built-in resolver with another `resolve` is a custom one
from({ ...anyNames, resolve: async () => [{ params: {} }] })
from({ schema, fields: ["params.id"], resolve: async () => ({ records: [{ params: {} }] }) })
