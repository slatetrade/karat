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

# The tests of the casts, by module. One process runs them all.
FILTERS=(
  atomic::tests::casts::
  float::tests::views::
  integer::arithmetic::tests::views::
)
OUTPUT=$(mktemp)
cargo miri test --tests --target "$TARGET" --lib --features portable-atomic,triomphe -- "${FILTERS[@]}" | tee "$OUTPUT"

# Every test in the file of a module must have passed: one that is lost, or that a `cfg` leaves out,
# fails nowhere else.
for FILTER in "${FILTERS[@]}"; do
  FILE=${FILTER%::}
  FILE=src/${FILE//:://}.rs
  EXPECTED=$(grep -c '^ *#\[test\]$' "$FILE")
  PASSED=$(grep -c "^test $FILTER.* \.\.\. ok$" "$OUTPUT" || true)
  echo "$FILTER $PASSED of $EXPECTED passed"
  if [ "$PASSED" -ne "$EXPECTED" ]; then
    echo "Error: $PASSED tests of $FILE passed, and it has $EXPECTED" >&2
    exit 1
  fi
done
