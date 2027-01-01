# Developing the Python SDK

Read the [Python reference](../../docs/packages/python.md) for the user API and [binding comparison](bindings.md) for the measurements behind the choice of ctypes.

Install Rust, pnpm, Bun and uv. From the repository root, run the following commands.

```sh
pnpm install
pnpm exec pok build python
python -m pip install --no-index --find-links=dist/python piqit
pnpm exec pok test python
```

Use a fresh Python 3.11+ environment for the pip command. The build writes the platform wheel to `dist/python`. On Linux, use Ubuntu 22.04 to match the release runners. The build uses auditwheel to check and tag the wheel for glibc.

`pok test python` rebuilds the wheel and CLI. It installs only the wheel in a temporary Python 3.11 environment and runs the shared cases. It then installs Pydantic and mypy, runs the whole suite including the CLI and checks return types against the installed package. Set `UV_PYTHON` to test another supported Python version. Run `pok build` followed by `pok test` to include other languages.

Add shared behaviour to [the spec](../../spec/README.md) and Python-only tests to `sdks/python/tests`. The wheel bundles the C library from `crates/piq-ffi`. Rebuild it after changing Rust.

## Releases

The wheel takes its version from `sdks/typescript/package.json`. Add a changeset for `piqit` when changing the Python package. Follow the [repository release steps](../../crates/README.md) on main.

On pull requests, CI tests wheels on macOS arm64, Linux x86-64 and Windows x86-64. On every push to `main`, CI also tests macOS x86-64 and Linux arm64 and uploads all five wheels. Each macOS wheel includes a library for a single CPU. The build reads its architecture with `lipo` and checks the wheel tag against the runner.

Publishing to npm leaves PyPI untouched. After CI passes for a new version, check out its tag. Give [uv](https://docs.astral.sh/uv/guides/package/#publishing-your-package) a PyPI token scoped to `piqit` through `UV_PUBLISH_TOKEN`. Keep the token out of the repository and shell history.

The dry run checks the artifacts for the current commit. The upload uses the artifacts from the version tag.

```sh
pnpm exec pok python release --dry-run
pnpm exec pok python release
```

After publication, install the new version in a clean environment and run the example from [the PyPI description](PYPI.md).
