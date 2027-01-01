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

# Scans on directory names, in builds of piq-bench to compare
bun bench/src/directories.ts [runs] [piq-bench...]

# Queries from Swift, on the records of a custom resolver and on files.
# Run `pok build swift` first
swift run -c release --package-path bench/swift ResolverBench [records] [runs] [bodyBytes]
```

The query and directory suites generate their mail archives once, in the system's temporary directory. Files are read from the operating system's cache, so the results do not show disk speed. The query suite needs `rg` on the path.

## Python bindings

Run `sh bench/python/run.sh` to compare ctypes and native PyO3 conversion.
See the [workloads, prerequisites and limitations](../sdks/python/bindings.md).

## Speed check

`pok bench compare` compares this code with `main` on the same machine. It times queries on files and the start of the `piq` command, and warns about each case that takes at least 1.5 times as long. It builds everything it needs.

```bash
pok bench compare
pok bench compare --base v1.0.0
```

CI runs the comparison on pull requests to `main` except those that only change documentation. Slowdowns produce warnings and do not fail CI. The check does not cover queries from JavaScript or Swift, or the time to load a config that is not saved.
