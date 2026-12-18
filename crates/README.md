# Rust crates

```text
piq.json ───────────────────────┐
piq.config.ts ──── Bun or Node ─┼─▶ piq-config ─▶ piq-cli ──┐
piq.config.swift ─ Swift ───────┘    (cache)                ▼
                                  JavaScript ─▶ piq-node ─▶ piq-core ─▶ rows
                                       Swift ─▶ piq-ffi ────┘
```

| Crate | Responsibility | Does not know about |
| --- | --- | --- |
| `piq-core` | Runs a query against a collection | Config files, commands, other languages |
| `piq-config` | Finds a config, runs its generator, caches the manifest | Command-line arguments |
| `piq-cli` | Parses arguments and formats rows | Where collections come from |
| `piq-node` | Exposes `piq-core` to JavaScript | Config files |
| `piq-ffi` | Exposes `piq-core` through C, with JSON in and out | Config files |
| `piq-bench` | Times the engine for `bench` | |

Inside `piq-core`, a query passes through these modules:

1. `plan` turns names such as `params.slug` into indexes.
2. `engine/list` lists files, and skips directories that the path pattern cannot match.
3. `path_pattern` extracts params from each path.
4. `engine/read` opens files and uses `document` to parse only the fields the plan needs.
5. `engine` sorts and limits, and decides when it can stop listing and reading.
6. `rows` names the values and writes JSON.

`piqit` runs `piq-node`, which has an npm package for each platform in `sdks/typescript/platforms`. `piq-cli` is published as a download on GitHub Releases. `Piq` in `sdks/swift` runs `piq-ffi`, which `pok build swift` packs for SwiftPM.

To test:

```bash
pok build   # the tests load a TypeScript config
cargo test
pok test random   # thousands of random queries, in a few minutes
```

[`spec/`](../spec/README.md) defines the behaviour that every language shares.
