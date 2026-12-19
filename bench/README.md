# Benchmarks

Build everything first:

```bash
pok build
cargo build --release
```

Then run a suite:

```bash
# What each CLI costs on a project with one document
bun bench/src/startup.ts [runs]

# Each config language, before and after a change
bun bench/src/config.ts [runs]

# Queries, with the cost of each stage
bun bench/src/query.ts [messages] [bodyBytes] [runs]

# Queries from Swift, on the records of a custom resolver and on files.
# Run `pok build swift` first
swift run -c release --package-path bench/swift ResolverBench [records] [runs] [bodyBytes]
```

The query suite generates its mail archive once, in the system's temporary directory. Files are read from the operating system's cache, so the results do not show disk speed. It needs `rg` on the path.
