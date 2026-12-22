#!/bin/sh
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
cargo build --locked --release -p piq-ffi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp -R crates/piq-core "$work/core"
cp Cargo.lock sdks/python/piqit/_engine.py bench/python/compare.py "$work/"
case "$(uname)" in
    Darwin) cp target/release/libpiq.dylib "$work/" ;;
    Linux) cp target/release/libpiq.so "$work/" ;;
esac
cp bench/python/lib.rs "$work/"
cd "$work"
# Only the temporary engine accepts native record values.
patch core/src/records.rs < "$root/bench/python/records.patch"
cat > Cargo.toml <<'TOML'
[package]
name = "piqcompare"
version = "0.0.0"
edition = "2021"

[lib]
path = "lib.rs"
crate-type = ["cdylib"]

[profile.release]
lto = "fat"
codegen-units = 1
strip = false

[dependencies]
piq-core = { path = "core" }
pyo3 = { version = "=0.27.2", features = ["extension-module", "abi3-py311"] }
TOML
maturin build --release -i "$(command -v python)"
python -m zipfile -e target/wheels/*.whl .
python compare.py
