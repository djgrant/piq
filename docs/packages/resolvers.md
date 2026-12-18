---
title: '@piqit/resolvers'
description: Resolver package for filesystem and static content query sources
---

# `@piqit/resolvers`

`@piqit/resolvers` exports resolver factories and parsing utilities for filesystem-backed and precompiled content sources.

## Install

```bash
npm install @piqit/resolvers
```

## Imports

```typescript
import { fileMarkdown, staticContent, staticResolver } from '@piqit/resolvers'
import { staticContent as edgeStaticContent } from '@piqit/resolvers/edge'
```

## Exports

### Resolver factories

- `fileMarkdown(options)`
- `staticContent(data)`
- `staticResolver` (alias)

### Utility APIs

For resolvers that get Markdown from somewhere other than files:

- `parseFrontmatter(text)` returns the fields, or `null` when there is no frontmatter.
- `parseMarkdownBody(text, { raw, html, headings })` returns the requested parts.
- `DocumentError` is thrown when a document is malformed. `filePath` names the file, if there is one.

## `fileMarkdown`

```typescript
const posts = fileMarkdown({
  base: 'content/posts',
  path: '{year}/{slug}.md',
  frontmatter: z.object({
    title: z.string(),
    status: z.enum(['draft', 'published']),
  }),
  body: { html: true, headings: true },
})
```

- Runs in Node.js and Bun, on macOS, Linux (glibc) and 64-bit Windows.
- Scan values come from path placeholders.
- Filter checks frontmatter equality.

## `staticContent`

```typescript
const postsResolver = staticContent(precompiledPosts)
```

- No filesystem dependency.
- Intended for edge and other runtime-safe execution environments.

## Build/Check (Workspace)

```bash
bun run --filter @piqit/resolvers build
bun run --filter @piqit/resolvers check
```
