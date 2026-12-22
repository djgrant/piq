# Python binding comparison

The SDK ships `ctypes` over `piq-ffi`. This lets Python and Swift share the
engine's request parser, error handling and result encoding. We maintain
the C signatures and free each response in `piqit/_engine.py`. The wheel
does not depend on a particular CPython ABI.

There is a measurable cost to JSON for large resolver inputs. In this run,
the native PyO3 prototype took about 40% of the time and used 5.4 MiB less
peak process memory for 10,000 records. The difference was smaller for files.

| Workload | ctypes + JSON (ms) | Native PyO3 (ms) | ctypes peak (MiB) | Native peak (MiB) |
| --- | ---: | ---: | ---: | ---: |
| 3 paths | 0.0420 | 0.0368 | 24.48 | 23.05 |
| 10,000 paths | 10.05 | 9.33 | 33.08 | 31.28 |
| 10,000 resolver records | 15.05 | 6.04 | 42.38 | 36.98 |

## What the comparison covers

Both paths start with Python inputs and return Python lists of dictionaries.
Each includes Rust planning, execution and conversion in both directions.
The benchmark checks that both paths return identical rows in the same order.

- The shipped binding encodes requests and records as UTF-8 JSON, calls
  the C interface and decodes JSON responses.
- The prototype extracts query arguments and selected string fields from
  Python objects through PyO3. It passes Rust values directly to a temporary
  copy of the engine, releases the GIL during execution and constructs
  Python dictionaries from Rust row entries. The [benchmark patch](../../bench/python/records.patch)
  replaces JSON record parsing only in that copy.

The prototype supports the measured projections with present string values.
It skips unselected data and assumes valid inputs. A production binding
would need to handle the full query and value types, missing fields,
validation and Python exceptions, and maintain another native build.
We kept the existing binding for that coverage and shared maintenance.
These measurements justify revisiting native conversion for record-heavy
workloads. They do not predict performance for a complete PyO3 SDK.

In an earlier experiment both bindings sent JSON. The 10,000-record times
were 15.31 ms with ctypes and 15.13 ms with PyO3. That measured the cost
of changing the call interface while retaining JSON. It did not measure
the benefit of removing JSON.

## Reproduce

From the repository root, with Rust, `patch`, Python and maturin on PATH, run

```sh
sh bench/python/run.sh
```

The table uses CPython 3.13.11 on Apple Silicon, PyO3 0.27.2 with abi3 for
Python 3.11, and maturin 1.16.0. Both builds used release mode, fat LTO and
a single codegen unit. The prototype disabled stripping.

File queries select `params.slug` from empty numbered Markdown files matching
`{slug}.md`. Resolver queries include preparation and selection of `params.id`
and `frontmatter.title` from a prebuilt list with titles such as `Café 42`.
The measurements exclude fixture creation, user callbacks, generator
snapshots and model decoding.

Each combination runs in a separate process. After a warm-up call, the
script takes the median time per call over five batches of 500 small queries
or 10 large queries. Peak RSS includes the interpreter, imports and inputs.
The script compares result hashes after measuring time and memory.
