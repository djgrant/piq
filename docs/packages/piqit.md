---
title: piqit
description: Core query builder package
---

# `piqit`

`piqit` exports the query builder, result-shaping utilities, and the type machinery behind select-path inference.

## Install

```bash
npm install piqit
```

## Exports

```typescript
import {
  piq,
  from,
  QueryBuilder,
  SingleQueryBuilder,
  undot,
  undotWithAliases,
  undotAll,
  undotAllWithAliases,
  expandWildcards,
} from 'piqit'
```

Also exports type contracts/utilities including:

- `StandardSchema`, `Infer`
- `Resolver`, `QuerySpec`
- `SelectablePaths`, `HasCollision`, `Undot`, `UndotWithAliases`

## Primary API

```typescript
import { piq } from 'piqit'

const rows = await piq
  .from(postsResolver)
  .scan({ year: '2024' })
  .filter({ status: 'published' })
  .select('params.slug', 'frontmatter.title')
  .exec()
```

## Execution Notes

- `select()` is required before execution.
- `scan()` and `filter()` merge constraints across repeated calls.
- `sort(path, direction?)` orders rows and `limit(n)` caps them; both run after resolution, before flattening.
- `single()` wraps a query for first-row access (`exec`, `execOrThrow`).
- `stream()` currently emits from an already-resolved result array.

## `piqit/config`

```typescript
import { defineConfig, env, file, findConfig, loadConfig } from 'piqit/config'
import type { PiqConfig, AnyResolver } from 'piqit/config'
```

Describes a project's collections for the [`piq` command](../manual/cli.md). It needs Node.js 22.18 or later, or Bun.

- `defineConfig(config)` – types a `piq.config.ts`.
- `env(name)`, `file(path)` – declare values that a config depends on. See [Values From Outside the Config](../manual/cli.md#values-from-outside-the-config).
- `findConfig(startDir)` – returns the nearest `piq.config.ts` or `piq.config.js`, searching upwards from a directory, or `null`.
- `loadConfig(path)` – imports a config file, and checks that it default-exports a `collections` object.
