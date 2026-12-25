#!/bin/bash
set -eo pipefail

if [ -z "$1" ]; then
  echo "Error: TARGET is not provided (usage: ci/miri_views.sh <target> <tb|sb>)" >&2
  exit 1
fi

if [ -z "$2" ]; then
  echo "Error: MODEL is not provided (usage: ci/miri_views.sh <target> <tb|sb>)" >&2
  exit 1
fi

if [ "$#" -gt 2 ]; then
  echo "Error: unexpected extra arguments (usage: ci/miri_views.sh <target> <tb|sb>)" >&2
  exit 1
fi

TARGET=$1
MODEL=$2

case "$MODEL" in
  tb | sb) ;;
  *)
    echo "Error: MODEL must be 'tb' or 'sb', got '$MODEL'" >&2
    exit 1
    ;;
esac

# Nightly compilers after this one exhaust the runner's memory on this crate's tests.
NIGHTLY=nightly-2026-12-18
rustup toolchain install "$NIGHTLY" --component miri
rustup override set "$NIGHTLY"
cargo miri setup

export MIRIFLAGS="-Zmiri-strict-provenance -Zmiri-disable-isolation -Zmiri-symbolic-alignment-check"
if [ "$MODEL" = tb ]; then
  MIRIFLAGS="$MIRIFLAGS -Zmiri-tree-borrows"
fi
# The workflow denies warnings for the stable compiler, not for this one.
unset RUSTFLAGS

FILTER=integer::arithmetic::tests::views::
OUTPUT=$(mktemp)
cargo miri test --tests --target "$TARGET" --lib --features triomphe -- "$FILTER" | tee "$OUTPUT"

# A filter that matches no test passes too.
PASSED=$(awk '
  /^test result: / && match($0, /[0-9]+ passed/) { passed += substr($0, RSTART, RLENGTH) }
  END { print passed + 0 }
' "$OUTPUT")
if [ "$PASSED" -eq 0 ]; then
  echo "Error: no test matches $FILTER" >&2
  exit 1
fi
