# Installation

## TypeScript

```sh
npm install piqit zod
```

`piqit` exports the query builder, and `staticContent` for data in memory.

`piqit/resolvers` exports `fileMarkdown`, which queries Markdown files.

## Python

Use Python 3.11 or later. After publication, run `python -m pip install piqit`. To try a build before publication, download the `piqit` wheel for your system from the CI artifacts and run this from the directory containing the wheel.

```sh
python -m pip install --no-index --find-links=. piqit
```

The wheel includes the engine. You can run the [Python quick start](quickstart#python) without installing Rust, the CLI or other Python packages. We build wheels for Apple Silicon and Intel macOS, Linux with glibc on arm64 and x86-64, and Windows on x86-64.

## CLI

To query from a terminal, [install the `piq` command](cli#setup).
