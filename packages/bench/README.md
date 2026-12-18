# Benchmarks

Build everything first:

```bash
pnpm run build
cargo build --release
```

Then run a suite:

```bash
# What each CLI costs on a project with one document
bun packages/bench/src/startup.ts [runs]

# Each config language, before and after a change
bun packages/bench/src/config.ts [runs]

# Queries, with the cost of each stage
bun packages/bench/src/query.ts [messages] [bodyBytes] [runs]
```

The query suite generates its mail archive once, in the system's temporary directory. Files are read from the operating system's cache, so the results do not show disk speed. It needs `rg` on the path.
