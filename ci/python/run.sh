#!/bin/bash
# Build the extension on Linux and import the cdylib directly, without a wheel.
set -euo pipefail
cd "$(dirname "$0")"
case "$1" in
  native) features=std,zeroize ;;
  abi3) features=abi3-py39 ;;
  free) features=alloc,zeroize ;;
  *) echo "usage: $0 native|abi3|free" >&2; exit 2 ;;
esac
export PYO3_PYTHON="${PYO3_PYTHON:-$(command -v python)}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
PYO3_BUILD_EXTENSION_MODULE=1 cargo build --release --features "$features"
"$PYO3_PYTHON" -I test.py "$CARGO_TARGET_DIR/release/libkarat_python.so" "$1"
