# Python binding comparison

Use `ctypes` with the existing `piq-ffi` library. On macOS arm64 the timings
were close across all workloads. With PyO3 we used 1.6–2.7 MiB less peak
memory per process. For that saving we'd have to maintain a Rust extension
and its Python ABI and build dependencies. With ctypes we can reuse the
same request parsing, error handling and result encoding as Swift. We must
declare the C signatures and free every response, including errors, in
`piqit/_engine.py`. We ship a platform wheel independent of CPython's ABI.

| Workload | ctypes ms | PyO3 ms | ctypes MiB | PyO3 MiB |
| --- | ---: | ---: | ---: | ---: |
| 3 paths | 0.0384 | 0.0388 | 22.0 | 20.2 |
| 10,000 paths | 10.14 | 10.78 | 30.7 | 29.1 |
| 10,000 resolver records | 15.31 | 15.13 | 41.1 | 38.4 |

## Measurement

I used CPython 3.13.11 on Apple Silicon. I built both Rust libraries in
release mode with fat LTO and a single codegen unit. In a temporary PyO3
0.27.2 extension built with maturin 1.16.0 and abi3 for Python 3.11,
I passed a Python bytes object as `&[u8]`, released the GIL with
`Python::detach`, ran the same `respond` and handlers from `piq-ffi`, and
returned a Rust String. I disabled stripping for that extension after a
macOS loader error with the stripped build.

Each timed call started with a Python request dictionary and ended with
a list of Python row dictionaries. Both included JSON encoding with
`ensure_ascii=False, allow_nan=False`, UTF-8 conversion, planning, execution
and JSON decoding. This compares bindings for the same engine interface.
It doesn't measure direct conversion from Rust rows to Python objects.

- For files, create empty numbered Markdown files in a flat directory.
  Select `params.slug` from `{slug}.md` with no limit.
- For records, prepare a query selecting `params.id` and `frontmatter.title`
  and run it against a prebuilt list of nested dictionaries with string
  IDs and titles such as `Café 42`. Include preparation and record
  conversion in every call.

Run each combination in a separate process. Check the result length once
to warm up, then take the median time per call over five batches using
`timeit.repeat`. Use 500 calls per batch for the small query and 10 for
the others. Measure whole-process peak RSS with `resource.getrusage`
after the last batch, including interpreter, imports and input data.
