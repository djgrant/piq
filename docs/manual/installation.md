# Installation

## TypeScript

```sh
npm install piqit zod
```

`piqit` exports the query builder, and `staticContent` for data in memory.

`piqit/resolvers` exports `fileMarkdown`, which queries Markdown files.

## Python

Use Python 3.11 or later and install [piqit from PyPI](https://pypi.org/project/piqit/).

```sh
python -m pip install piqit
```

The wheel includes the engine. You can run the [Python quick start](quickstart#python) without installing Rust, the CLI or other Python packages. We build wheels for Apple Silicon and Intel macOS, Linux with glibc on arm64 and x86-64, and Windows on x86-64.

## CLI

To query from a terminal, [install the `piq` command](cli#setup).
