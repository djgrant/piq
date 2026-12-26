# Blood port of the query engine

A spike that ports `crates/piq-core` to [Blood](https://github.com/anomalyco/blood) 0.0.23, to compare its speed with Rust. It is not used by any of the packages.

## Result

Blood is about as fast as Rust here. It is usually 0 to 10% faster with 1 thread, and 5 to 20% faster with 8 threads.

Patterns with a regex need a fix in Blood's `regex` package that is not in a release yet, so `package.blood` pins the commit of the fix. The query with a regex then takes about 0.6 times as long as in Rust. With the `regex` package of 0.0.23, it takes 7 times as long.

| Query | Rust ms, 1 thread | Blood ms, 1 thread | Blood / Rust | Rust ms, 8 threads | Blood ms, 8 threads | Blood / Rust |
|---|--:|--:|--:|--:|--:|--:|
| *floor: list, open and read every file* | 185.5 | 185.4 | 1.01 | 97.6 | 91.4 | 0.93 |
| latest invoice (1 in 20) | 8.8 | 8.4 | 0.95 | 7.7 | 8.4 | 0.94 |
| latest invoice, sorted by year | 2.1 | 1.8 | 0.85 | 2.1 | 1.9 | 0.86 |
| latest, only match is oldest | 200.6 | 198.3 | 0.99 | 108.7 | 101.8 | 0.93 |
| latest, no match | 200.7 | 198.9 | 0.99 | 111.9 | 100.2 | 0.91 |
| paths only, one year | 2.3 | 2.0 | 0.91 | 2.4 | 2.1 | 0.90 |
| paths only, a range of years | 4.6 | 4.1 | 0.91 | 3.9 | 3.6 | 0.74 |
| all rows, 2 fields | 201.3 | 197.3 | 0.99 | 106.3 | 95.6 | 0.92 |
| top 10 by frontmatter | 201.1 | 198.4 | 0.99 | 103.9 | 95.6 | 0.90 |
| latest 10 invoices with bodies | 14.9 | 14.6 | 0.97 | 12.7 | 12.4 | 0.91 |
| search, no match | 241.9 | 226.9 | 0.94 | 115.0 | 95.3 | 0.81 |
| search, words in every body | 251.1 | 237.3 | 0.95 | 115.5 | 99.6 | 0.83 |
| search, phrase in most bodies | 307.1 | 294.3 | 0.96 | 124.3 | 104.3 | 0.81 |
| search, latest 10 | 9.4 | 8.3 | 0.93 | 8.3 | 7.5 | 0.91 |
| latest per sender, all from the path | 12.1 | 11.2 | 0.92 | 10.4 | 11.2 | 0.99 |
| latest per sender, frontmatter sort | 202.5 | 200.2 | 0.99 | 105.8 | 97.2 | 0.90 |
| latest per sender, with subject | 12.1 | 11.4 | 0.96 | 12.0 | 11.2 | 0.90 |
| latest invoice per sender | 19.0 | 17.3 | 0.94 | 19.5 | 15.6 | 0.75 |
| latest per day, with subject | 43.7 | 42.4 | 0.97 | 31.4 | 28.7 | 0.90 |
| latest per day, first 10 | 11.8 | 11.1 | 0.94 | 11.1 | 10.8 | 0.92 |
| latest per day, frontmatter sort | 205.0 | 202.0 | 0.97 | 109.8 | 97.9 | 0.89 |
| every message, frontmatter sort | 200.8 | 202.4 | 0.97 | 106.0 | 98.4 | 0.93 |
| summary per kind | 201.4 | 197.1 | 1.02 | 125.3 | 96.6 | 0.73 |
| paths only, one year, regex | 4.2 | 2.4 | 0.57 | 4.2 | 2.5 | 0.58 |

The times are the fastest of 18 runs, in 9 processes. The ratio is the median of the ratios between neighbouring processes. It can differ from the ratio of the two times, and is less affected by other work on the machine.

Measured on an Apple M1 Pro with macOS, with 10,000 messages of 2,000 bytes in the file cache. Both builds are release builds. Rust uses the profile in `Cargo.toml`, with fat LTO.

### How to read the numbers

- **The language only affects a small part of the time.** In a query that reads every file, about 90% of the time is spent in system calls, mainly `open`. The difference between the languages is hidden by this.
- **Other programs were using the machine.** The load average was between 7 and 19 during the measurement. Differences below 10% can be noise, and the results with 8 threads are less reliable than those with 1 thread.
- **Part of the gain comes from the standard library.** The `floor` row has no query engine in it. Blood is as fast as Rust there with 1 thread, and 7% faster with 8 threads. Listing directories takes about 15% less time in Blood.
- **The regex result comes from a library.** In 0.0.23, `pkg/regex` finds the groups of these patterns with a Pike VM, which is a general but slow method. The [fix](https://github.com/anomalyco/blood/commit/8136fd6ba4bfafc64a5b8f497e0b4fed4b1f57a9) tries faster methods before the Pike VM. The table below shows the difference.
- **Blood checks integer overflow in release builds, and Rust does not.** In the two search queries that I repeated with these checks in Rust, they cost at most 5% CPU time. I measured this with 0.0.19.
- **The phrase search uses a different loop.** `join_spaces` scans bytes in the port and characters in Rust. With the same loop, Rust needs about 6% less CPU time for this query, and is then as fast as Blood in CPU time. I measured this with 0.0.19.

This is the query "paths only, one year" with 1 thread, for different versions of `pkg/regex`:

| Pattern | Rust ms | 0.0.19 ms | 0.0.23 ms | 0.0.23 with the fix, ms |
|---|--:|--:|--:|--:|
| no regex | 2.2 | 2.0 | 2.0 | 2.0 |
| regex that matches every path | 4.1 | 30.8 | 30.0 | 2.4 |
| regex that rejects most paths | 1.9 | 28.7 | 28.8 | 1.9 |

| | Rust | Blood |
|---|--:|--:|
| Size of the benchmark binary | 2.2 MB | 1.7 MB |
| Rebuild after a change in the engine, with Blood 0.0.19 | 22 s | 2 s |

Rust rebuilds with fat LTO, which is slow. The two times do not compare the same optimisations.

## What is ported

Everything that a query on files needs: path patterns, YAML frontmatter, conditions, search, sorting, `limitBy`, summaries, markdown bodies, and parallel listing and reading.

All cases in `spec/engine/*.json` pass. For 23 queries on the mail archive, with and without a regex in the pattern, the rows were identical to those from Rust.

Not ported:

- `RecordPlan`, which runs queries on the records of custom resolvers, and its cases in `spec/engine/records`
- the CLI, config files, and the C and Node bindings
- JSON output with indentation, and the checks for output names that only the CLI and Swift use

Differences from Rust:

- `may_match_slash` in `path_pattern.blood` reads the text of a regex, because `pkg/regex` keeps its syntax tree private. For unusual patterns, this can list more directories than Rust does. The rows are the same.
- `tables.blood` has Unicode tables that `tables/` generates from the Rust crates, because Blood's standard library has no NFC normalisation.
- `Map` in Blood has no protection against keys that are chosen to collide. Rust's `HashMap` has.

## Test coverage

Both engines run the file cases in [`spec/engine`](../../spec/engine/). The table pairs the other tests in `piq/` with their counterparts in [`crates/piq-core`](../../crates/piq-core/).

| Blood | Rust | What they check |
|---|---|---|
| `scan_tests.blood` | `src/models.rs`, `src/path_pattern.rs` | Every matching scan can reach the file. An optional extension still allows directory pruning |
| `path_pattern_tests.blood` | `src/path_pattern.rs` | When a directory determines params and which directories need a matcher |
| `frontmatter_tests.blood` | `src/models.rs`, `src/document/frontmatter.rs`, `tests/random/damaged.rs`, `tests/random/frontmatter.rs`, `tests/api.rs` | Short reads, closing fences, parsed values and selecting one field from damaged YAML |
| `value_tests.blood` | `src/value.rs`, `tests/random/main.rs` | Number conversion, integer rounding, JSON, UTF-16 order and whitespace |
| `unicode_tests.blood` | `src/unicode.rs`, `src/constraint.rs`, `src/search.rs` | Normalisation, lowercase mappings, word boundaries and overlapping matches |
| `search_tests.blood` | `src/search.rs`, `tests/api.rs` | Terms, phrases, errors, HTML and headings |
| `engine_tests.blood` | `tests/work.rs` | A summary that only needs path params opens no files |

The [Rust test commands](../../crates/README.md#testing-the-engine) use three libraries.

- **kla** explores the same state transitions as `verify.Model`. Rust also checks a path with two regexes around a hidden directory.
- **Proptest** generates cases for the `std.Tape` properties and the integer comparison in `verify.compare`. Rust also runs all 24 combinations of line endings, trailing spaces and keys in the fence test.
- **libFuzzer** runs the frontmatter properties with coverage feedback, like `blood test --fuzz`.

Blood checks its lowercase function against a table generated from Rust. Rust checks both sides of a case-insensitive filter against the lowercase mapping of each Unicode character.

## Run it

`blood test` explores combinations of scans on optional paths and every sequence of short reads for three frontmatter examples. It also compares integer parsing with direct conversion to binary64 and checks that selecting one field from damaged YAML gives the same value as reading every field.

To try more generated inputs, run `blood test piq/frontmatter_tests.blood --engine vm -k "selecting a field" --fuzz 8192` from this directory.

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
