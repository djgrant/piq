# Introduction

piq is a cost-aware query client for document collections. 

It executes explicit `scan()`, `filter()`, and `select()` stages against resolver-backed content sources such as filesystems, prebuilt datasets, and remote APIs. 

```ts
import { piq } from "piqit";

const results = await piq
  .from(posts)
  .scan({ year: "2024" })
  .filter({ status: "published" })
  .select("params.slug", "frontmatter.title", "body.html")
  .exec();

// Results are flat and typed: [{ slug, title, html }]
```

The API is intentionally layered as `scan()`, `filter()`, `select()`, and `exec()`, so the query chain exposes its resolution cost directly.

## Core model

- `scan()` narrows candidates from path-derived fields before loading records.
- `filter()` tests loaded data such as frontmatter fields.
- `search()` finds words and phrases anywhere in a document, including its body.
- `select()` declares the output shape and controls which namespaces are materialized.
- Result rows are flat and typed, with compile-time collision detection for conflicting keys.
- Resolvers own the I/O strategy. `piq` types and executes the query spec, but it does not plan joins or hide waterfall costs.

## SDKs

Use the [Python](../packages/python), [Swift](../packages/swift) or [TypeScript](../packages/piqit) SDK to query the same files. The examples below use TypeScript.

## TypeScript package

| Import | Role |
| --- | --- |
| `piqit` | Query builder, type system and `staticContent` |
| `piqit/resolvers` | `fileMarkdown` and the Markdown parsers |
| `piqit/config` | Helpers for `piq.config.ts` |

## Runtime

- `piqit` is runtime-agnostic.
- `fileMarkdown` in `piqit/resolvers` runs a native engine, written in Rust. It works in Node.js and Bun on macOS, Linux (glibc) and 64-bit Windows.
- `staticContent` works in edge runtimes and browserless worker environments.
