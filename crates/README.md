# Rust crates

```text
piq.json ───────────────┐
piq.config.ts ─ Bun ────┼─▶ piq-config ─▶ collections ─┐
Swift package ─ swift ──┘    (cache)                   ▼
                                           piq-cli ─▶ piq-core ─▶ rows
                         other languages ─▶ piq-ffi ─────┘
```

| Crate | Responsibility | Does not know about |
| --- | --- | --- |
| `piq-core` | Runs a query against a collection | Config files, commands, other languages |
| `piq-config` | Finds a config, runs its generator, caches the manifest | How a generator works, or its schema library |
| `piq-cli` | Parses arguments and formats rows | Where collections come from |
| `piq-ffi` | Exposes `piq-core` through C, with JSON in and out | Config files |
| `piq-bench` | Times the engine for `packages/bench` | |

Inside `piq-core`, a query passes through these modules:

1. `plan` turns names such as `params.slug` into indexes.
2. `engine/list` lists files, and skips directories that the path pattern cannot match.
3. `path_pattern` extracts params from each path.
4. `engine/read` opens files and uses `document` to parse only the fields the plan needs.
5. `engine` sorts and limits, and decides when it can stop reading.
6. `rows` names the values and writes JSON.

To test:

```bash
pnpm run build   # the tests load a TypeScript config
cargo test
```

[`spec/`](../spec/README.md) defines the behaviour that other implementations share.
