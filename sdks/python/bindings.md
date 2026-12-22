# Python binding comparison

The SDK ships `ctypes` over `piq-ffi`. This lets Python and Swift share the
engine's request parser, error handling and result encoding. We maintain
the C signatures and free each response in `piqit/_engine.py`. The wheel
does not depend on a particular CPython ABI.

There is a measurable cost to JSON for large resolver inputs. In this run,
the native PyO3 prototype took about 52% of the time and used 5.7 MiB less
peak process memory for 10,000 records. The difference was smaller for files.

| Workload | ctypes + JSON (ms) | Native PyO3 (ms) | ctypes peak (MiB) | Native peak (MiB) |
| --- | ---: | ---: | ---: | ---: |
| 3 paths | 0.0429 | 0.0378 | 24.53 | 22.69 |
| 10,000 paths | 10.78 | 9.98 | 33.23 | 32.17 |
| 10,000 resolver records | 11.70 | 6.14 | 43.16 | 37.47 |

## What the comparison covers

Both paths start with Python inputs and return Python lists of dictionaries.
Each includes Rust planning, execution and conversion in both directions.
The benchmark checks that both paths return identical rows in the same order.

- The shipped binding passes the query and record array as separate UTF-8
  JSON buffers. Rust reads the query first, then deserializes only the
  fields it needs from each record. Python decodes the JSON response.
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
Python 3.11, and maturin 1.17.0. Both builds used release mode, fat LTO and
a single codegen unit. The prototype disabled stripping.

File queries select `params.slug` from empty numbered Markdown files matching
`{slug}.md`. Resolver queries include preparation and selection of `params.id`
and `frontmatter.title` from a prebuilt list with titles such as `Café 42`.
The benchmark encodes the prebuilt list in one call. It excludes fixture
creation, resolver callbacks, batching, generator iteration and model decoding.

Each combination runs in a separate process. After a warm-up call, the
script takes the median time per call over five batches of 500 small queries
or 10 large queries. Peak RSS includes the interpreter, imports and inputs.
The script compares result hashes after measuring time and memory.

## Python SDK measurements

These timings include the Python API. We compared the wheel with commit
`68dfa00` on Apple Silicon using CPython 3.14.6. Each value is the median
of five batches after warm-up, with three queries per batch or one CLI
process per batch.

| Workload | Before (ms) | After (ms) |
| --- | ---: | ---: |
| Select ID and title from a list | 16.02 | 12.20 |
| Select the same fields from an iterator | 29.58 | 21.22 |
| Count published records with only status present | 6.31 | 5.71 |
| Count with an extra 1 KiB body per record | 42.28 | 8.70 |
| Read a Python config with `piq notes --schema --no-cache` | 303.43 | 91.67 |

For selection, use the 10,000 records above with a resolver returning the
list or `iter(records)`. For counts, declare `frontmatter.status` and
`body.raw`, set all 10,000 statuses to `published` and run
`.filter(status="published").aggregate(count()).all()`. Omit the body
or set it to 1,024 ASCII characters. The CLI test uses a single Markdown
collection with no extra imports.
