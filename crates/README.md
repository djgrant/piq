# Rust crates

```text
piq.json ───────────────────────┐
piq.config.ts ──── Bun or Node ─┼─▶ piq-config ─▶ piq-cli ──┐
piq.config.py ──── Python ──────┤
piq.config.swift ─ Swift ───────┘    (cache)                ▼
                                  JavaScript ─▶ piq-node ─▶ piq-core ─▶ rows
                              Python + Swift ─▶ piq-ffi ────┘
```

| Crate | Responsibility | Does not know about |
| --- | --- | --- |
| `piq-core` | Runs a query against a collection, or against records | Config files, commands, other languages |
| `piq-config` | Finds a config, runs its generator, caches the manifest | Command-line arguments |
| `piq-cli` | Parses arguments and formats rows | Where collections come from |
| `piq-node` | Exposes `piq-core` to JavaScript | Config files |
| `piq-ffi` | Exposes `piq-core` through C, with JSON in and out | Config files |
| `piq-bench` | Times the engine for `bench` | |

Inside `piq-core`, a query passes through these modules:

1. `plan` turns names such as `params.slug` into indexes.
2. `engine/list` lists files. It skips directories that the path pattern cannot match, and those before the first optional segment whose names give params that the scan rules out.
3. `path_pattern` extracts params from each path.
4. `engine/read` opens files and uses `document` to parse only the fields the plan needs. `search` looks for words in the documents that pass the filter.
5. `engine` sorts, leaves out rows that are not unique, applies the offset and the limit, and decides when it can stop listing and reading. `engine/unique` avoids opening files that cannot be the first row for their value.
6. `rows` names the values and writes JSON.

For the records of a custom resolver, `records` replaces steps 2 to 5. It uses the same code to test and compare values.

The [Python SDK](../sdks/python/README.md) loads `piq-ffi` from its wheel with ctypes. The TypeScript SDK runs `piq-node`, which has an npm package for each platform in `sdks/typescript/platforms`. `piq-cli` is published as a download on GitHub Releases. `Piq` in `sdks/swift` runs `piq-ffi`, which `pok build swift` packs for SwiftPM. On Linux it packs a build for glibc, and a build for musl that apps built with Swift's Static Linux SDK use.

`Package.swift` uses the engine in `dist/swift` if there is one, even when it is older than the Rust code. `pok test swift` builds it again first.

On Linux, `pok build swift` needs Rust's musl target:

```bash
rustup target add "$(uname -m)-unknown-linux-musl"
```

Swift apps download the engine from a GitHub release that is named after a commit, such as `engine-97a556aed9a2`. `Package.swift` contains its checksum, so the engine has to be published before a version is tagged. When the engine has changed, `pok version` publishes it first. It asks before it does, and waits for CI.

To release a version from `main`:

```bash
pok version   # the engine for Swift, then the new version and its tag
pok publish   # the npm packages, then the command on GitHub Releases, from GitHub Actions
pok python release   # the tested wheels on PyPI
```

When `pok publish` fails, run it again. If npm already has the packages, run the failed job of the Publish workflow again on GitHub.

## Testing the engine

```bash
pok build   # the tests load a TypeScript config
cargo test
pok test random   # thousands of random queries, in a few minutes
```

[`spec/`](../spec/README.md) defines the behaviour that every language shares.

The [models](piq-core/src/models.rs) use [kla](https://docs.rs/kla/) to explore every reachable state of each example. One model requires a param, then narrows it to its exact value. The matching path must remain visible. The other tries every size of the next read until the closing fence is complete. Both tests check how many states they visited so a missing branch can fail the test.

[Proptest](https://docs.rs/proptest/) generates inputs and shrinks a failure to a small example. Run the models and repeat the integer and frontmatter checks with a fixed seed from the repository root.

```bash
cargo test --locked -p piq-core --lib models
PIQ_RANDOM_CASES=10000 PROPTEST_RNG_SEED=42 cargo test --locked -p piq-core --test random -- prefixed_integers selecting_a_field a_key_can_start
```

The [frontmatter fuzz target](piq-core/fuzz/fuzz_targets/frontmatter.rs) uses [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) and libFuzzer to try inputs that reach new code. It shares its checks with the ordinary tests. Only fuzzing needs nightly Rust.

```bash
rustup toolchain install nightly --profile minimal --component rust-src
cargo install cargo-fuzz --locked
cd crates/piq-core
cargo +nightly fuzz run frontmatter -- -runs=8192 -max_len=40 -len_control=0
```

To replay a failure, pass the file that libFuzzer saved under `fuzz/artifacts/frontmatter/` to `cargo +nightly fuzz run frontmatter`. Add a small example to [the engine cases](../spec/engine/) when a query gives the wrong answer.
