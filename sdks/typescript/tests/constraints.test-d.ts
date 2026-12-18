/**
 * Type-level tests for scan and filter constraints.
 */

import { from } from "../src/query.js"
import type { Resolver, StandardSchema } from "../src/types.js"

declare const resolver: Resolver<
  StandardSchema<{ year: string; from: string }>,
  StandardSchema<{ subject: string; priority: number; tags: string[] }>,
  StandardSchema<{ params: { year: string } }>
>

// Exact values and every operator form are accepted by scan() and filter()
from(resolver)
  .scan({ year: "2024" })
  .scan({ from: { equals: "alice", ignoreCase: true } })
  .scan({ from: { contains: "ali" } })
  .filter({ subject: "Kickoff" })
  .filter({ subject: { equals: "kickoff", ignoreCase: true } })
  .filter({ subject: { contains: "kick", ignoreCase: true } })
  .filter({ priority: { equals: 3 } })
  .filter({ tags: { contains: "planning" } })

// @ts-expect-error - equals must match the field's type
from(resolver).filter({ priority: { equals: "3" } })

// @ts-expect-error - contains takes a string
from(resolver).filter({ subject: { contains: 1 } })

// @ts-expect-error - an operator object has either equals or contains, not both
from(resolver).filter({ subject: { equals: "a", contains: "a" } })

// @ts-expect-error - ignoreCase is a boolean
from(resolver).filter({ subject: { contains: "a", ignoreCase: "yes" } })

// @ts-expect-error - unknown fields are rejected
from(resolver).scan({ slug: "x" })
