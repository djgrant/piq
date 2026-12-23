# Blood port of the query engine

A spike that ports `crates/piq-core` to [Blood](https://github.com/anomalyco/blood) 0.0.19, to compare its speed with Rust. It is not used by any of the packages.

## Result

Blood is about as fast as Rust here, and usually 0 to 10% faster. Patterns with a regex are the exception. They take 7 times as long in Blood.

| Query | Rust ms, 1 thread | Blood ms, 1 thread | Blood / Rust | Rust ms, 8 threads | Blood ms, 8 threads | Blood / Rust |
|---|--:|--:|--:|--:|--:|--:|
| *floor: list, open and read every file* | 253.8 | 233.6 | 0.98 | 188.4 | 171.1 | 0.89 |
| latest invoice (1 in 20) | 12.3 | 11.1 | 0.91 | 17.2 | 17.8 | 0.97 |
| latest invoice, sorted by year | 2.7 | 2.4 | 0.88 | 5.1 | 4.5 | 0.85 |
| latest, only match is oldest | 260.1 | 254.6 | 1.09 | 195.1 | 187.7 | 0.98 |
| latest, no match | 281.6 | 261.6 | 0.95 | 210.1 | 195.7 | 0.91 |
| paths only, one year | 2.9 | 2.6 | 0.90 | 6.9 | 6.1 | 0.90 |
| paths only, a range of years | 5.8 | 5.5 | 0.91 | 8.6 | 8.7 | 0.96 |
| all rows, 2 fields | 269.3 | 264.0 | 1.00 | 214.4 | 183.6 | 0.91 |
| top 10 by frontmatter | 278.2 | 257.1 | 0.92 | 207.9 | 177.9 | 0.91 |
| latest 10 invoices with bodies | 19.2 | 20.6 | 0.94 | 27.6 | 28.7 | 1.00 |
| search, no match | 311.4 | 286.9 | 0.92 | 230.6 | 190.9 | 0.77 |
| search, words in every body | 317.2 | 292.9 | 0.94 | 224.3 | 204.9 | 0.82 |
| search, phrase in most bodies | 386.5 | 350.6 | 0.93 | 261.3 | 231.3 | 0.78 |
| search, latest 10 | 10.7 | 9.9 | 0.91 | 21.2 | 18.9 | 0.96 |
| latest per sender, all from the path | 16.0 | 14.8 | 0.92 | 24.4 | 21.1 | 0.98 |
| latest per sender, frontmatter sort | 248.7 | 269.0 | 0.99 | 175.0 | 202.0 | 0.89 |
| latest per sender, with subject | 17.1 | 15.7 | 0.94 | 25.8 | 25.1 | 0.97 |
| latest invoice per sender | 26.7 | 22.5 | 0.92 | 33.6 | 36.0 | 0.90 |
| latest per day, with subject | 58.7 | 53.6 | 0.92 | 68.5 | 69.3 | 0.90 |
| latest per day, first 10 | 14.9 | 14.1 | 0.94 | 30.9 | 30.3 | 0.94 |
| latest per day, frontmatter sort | 257.0 | 253.1 | 1.03 | 198.3 | 195.9 | 0.87 |
| every message, frontmatter sort | 210.5 | 280.5 | 1.05 | 209.5 | 197.8 | 0.92 |
| summary per kind | 203.7 | 193.4 | 0.95 | 213.5 | 194.0 | 0.92 |
| paths only, one year, regex | 4.1 | 29.7 | 7.16 | 10.6 | 74.1 | 7.22 |

The times are the fastest of 18 runs, in 9 processes. The ratio is the median of the ratios between neighbouring processes. It can differ from the ratio of the two times, and is less affected by other work on the machine.

Measured on an Apple M1 Pro with macOS, with 10,000 messages of 2,000 bytes in the file cache. Both builds are release builds. Rust uses the profile in `Cargo.toml`, with fat LTO.

### How to read the numbers

- **The language only affects a small part of the time.** In a query that reads every file, about 90% of the time is spent in system calls, mainly `open`. The difference between the languages is hidden by this.
- **Other programs were using the machine.** The load average went from 54 to 8 during the measurement. Differences below 10% can be noise, and the times with 8 threads are higher than they would be on an idle machine.
- **Part of the gain comes from the standard library.** The `floor` row has no query engine in it, and Blood is also 2 to 11% faster there. Listing directories takes about 15% less time in Blood.
- **The regex result comes from a library.** `pkg/regex` finds the groups of these patterns with a Pike VM, which is a general but slow method. The `regex` crate in Rust uses a faster backtracker for short texts. For a pattern like this one, a single call takes about 16 times as long in Blood.
- **Blood checks integer overflow in release builds, and Rust does not.** In the two search queries that I repeated with these checks in Rust, they cost at most 5% CPU time.
- **The phrase search uses a different loop.** `join_spaces` scans bytes in the port and characters in Rust. With the same loop, Rust needs about 6% less CPU time for this query, and is then as fast as Blood in CPU time.

| | Rust | Blood |
|---|--:|--:|
| Size of the benchmark binary | 2.2 MB | 1.6 MB |
| Rebuild after a change in the engine | 22 s | 2 s |

Rust rebuilds with fat LTO, which is slow. The two times do not compare the same optimisations.

## What is ported

Everything that a query on files needs: path patterns, YAML frontmatter, conditions, search, sorting, `limitBy`, summaries, markdown bodies, and parallel listing and reading.

All 437 cases in `spec/engine/*.json` pass. For 23 queries on the mail archive, with and without a regex in the pattern, the rows were identical to those from Rust.

Not ported:

- `RecordPlan`, which runs queries on the records of custom resolvers, and its cases in `spec/engine/records`
- the CLI, config files, and the C and Node bindings
- JSON output with indentation, and the checks for output names that only the CLI and Swift use

Differences from Rust:

- `may_match_slash` in `path_pattern.blood` reads the text of a regex, because `pkg/regex` keeps its syntax tree private. For unusual patterns, this can list more directories than Rust does. The rows are the same.
- `tables.blood` has Unicode tables that `tables/` generates from the Rust crates, because Blood's standard library has no NFC normalisation.
- `Map` in Blood has no protection against keys that are chosen to collide. Rust's `HashMap` has.

## Run it

```bash
cd spikes/blood
blood test
blood build piq.spec.main -o build/spec
./build/spec ../../spec/engine "$(mktemp -d)"

# The benchmark
(cd ../.. && cargo build --release -p piq-bench)
blood build piq.bench.main -o build/bench
bun bench.ts [threads] [rounds]
```
