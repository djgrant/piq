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

CI builds and tests wheels on macOS and Linux for arm64 and x86-64 and Windows for x86-64. Use `pnpm exec pok python release --dry-run` to check the artifacts for the current commit after CI passes. For publication, check out the version tag, authenticate uv with PyPI and run `pnpm exec pok python release`. This uploads the wheels tested at the tag's commit. The npm publish step leaves PyPI untouched.
