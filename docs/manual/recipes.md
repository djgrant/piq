---
title: Recipes
description: Common query patterns and resolver usage recipes
---

# Recipes

Examples showing common piq queries.

## Published Posts by Year

```typescript
const posts = await piq
  .from(postsResolver)
  .scan({ year: '2024' })
  .filter({ status: 'published' })
  .select('params.slug', 'frontmatter.title', 'frontmatter.tags')
  .exec()
```

## Case-Insensitive Search

Search a mail collection whose file names hold the sender and subject, such as `2024-01-05 - Alice@Example.com - Project Kickoff.md`:

```typescript
const messages = await piq
  .from(messagesResolver)
  .scan({
    from: { equals: 'alice@example.com', ignoreCase: true },
    subject: { contains: 'kickoff', ignoreCase: true },
  })
  .select('params.date', 'params.subject', 'file.path')
  .exec()
```

The same query from the CLI:

```bash
piq messages --scan from:ieq=alice@example.com --scan subject:icontains=kickoff \
  --select params.date,params.subject,file.path
```

Both constraints are in `scan()`, so the resolver matches them against file names without opening any files.

## Search the Text of Documents

Find the 10 latest messages in the same collection that contain the phrase “door code” and the word “office”:

```typescript
const messages = await piq
  .from(messagesResolver)
  .search('"door code" office')
  .sort('params.date', 'desc')
  .limit(10)
  .select('params.date', 'params.subject', 'file.path')
  .exec()
```

The same query from the CLI:

```bash
piq messages --search '"door code" office' --sort params.date:desc --limit 10 \
  --select params.date,params.subject,file.path
```

The words can be in the file name, the frontmatter or the body. The query sorts by a param, so the resolver reads the newest files first and stops after 10 matches.

## Date Ranges and Exclusions

Find messages in the same collection from a range of dates, without those from automatic senders:

```typescript
const messages = await piq
  .from(messagesResolver)
  .scan({
    date: { gte: '2024-01-01', lt: '2024-04-01' },
    from: { not: { contains: 'noreply', ignoreCase: true } },
  })
  .sort('params.date', 'desc')
  .select('params.date', 'params.subject', 'file.path')
  .exec()
```

## Any of Several Constraints

Find messages in the same collection from Acme, and messages with “invoice” in the subject. Return the second page of 50:

```typescript
const messages = await piq
  .from(messagesResolver)
  .scan({
    any: [
      { from: { contains: 'acme', ignoreCase: true } },
      { subject: { word: 'invoice', ignoreCase: true } },
    ],
  })
  .sort('params.date', 'desc')
  .offset(50)
  .limit(50)
  .select('params.date', 'params.subject', 'file.path')
  .exec()
```

## Latest of Each Group

Find the latest release of each package, in a collection with files such as `releases/core/1.1.0.md`:

```typescript
const latest = await piq
  .from(releasesResolver)
  .sort('frontmatter.date', 'desc')
  .limitBy('params.package', 1)
  .select('params.package', 'params.version', 'frontmatter.date')
  .exec()
```

The same query from the CLI:

```bash
piq releases --sort frontmatter.date:desc --limit-by params.package:1 \
  --select params.package,params.version,frontmatter.date
```

The query has to read every release, because the date is in the frontmatter. With the date in the path, it [opens fewer files](./query-pipeline.md#cost-of-per-group-limits).

## Detail Page Query

```typescript
const post = await piq
  .from(postsResolver)
  .scan({ year: '2024', slug: 'hello-world' })
  .select('frontmatter.title', 'body.html', 'body.headings')
  .single()
  .execOrThrow()
```

## Avoiding Key Collisions

```typescript
const row = await piq
  .from(postsResolver)
  .scan({ year: '2024', slug: 'hello-world' })
  .select({
    postSlug: 'params.slug',
    postTitle: 'frontmatter.title',
  })
  .single()
  .exec()
```

## Namespace Wildcards

```typescript
const rows = await piq
  .from(postsResolver)
  .scan({ year: '2024' })
  .select('params.*', 'frontmatter.*')
  .exec()
```

Generally explicit fields are recommend but you can use wildcards when you want the entire payload. 

## Build-Time Static Dataset for Edge

```typescript
// build-content.ts (Bun)
// Unlike exec(), resolve() keeps the namespaces that staticContent needs
// search() needs body.raw, so postsResolver has `body: { raw: true }`
const allPosts = await postsResolver.resolve({
  select: ['params.*', 'frontmatter.*', 'body.*'],
})

await Bun.write('src/generated/posts.ts', `export const posts = ${JSON.stringify(allPosts)} as const`)
```

```typescript
// worker.ts
import { piq, staticContent } from 'piqit'
import { posts } from './generated/posts'

const postsResolver = staticContent([...posts])

const rows = await piq
  .from(postsResolver)
  .scan({ year: '2024' })
  .select('params.slug', 'frontmatter.title')
  .exec()
```
