#!/bin/bash
set -eo pipefail

if [ -z "$1" ]; then
  echo "Error: TARGET is not provided (usage: ci/miri_bytes.sh <target> <tb|sb>)" >&2
  exit 1
fi

if [ -z "$2" ]; then
  echo "Error: MODEL is not provided (usage: ci/miri_bytes.sh <target> <tb|sb>)" >&2
  exit 1
fi

if [ "$#" -gt 2 ]; then
  echo "Error: unexpected extra arguments (usage: ci/miri_bytes.sh <target> <tb|sb>)" >&2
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

# The compiler of `ci/miri_views.sh`.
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

OUTPUT=$(mktemp)
# The integration test of each feature has its name.
for FEATURES in bytemuck zerocopy rkyv rkyv,rkyv/big_endian,rkyv/unaligned,rkyv/pointer_width_64; do
  FEATURE=${FEATURES%%,*}
  cargo miri test --target "$TARGET" --features "$FEATURES" --test "$FEATURE" | tee "$OUTPUT"

  # Every test in the file must have passed. A file that its `cfg` leaves out has none, and passes
  # too.
  EXPECTED=$(grep -c '^ *#\[test\]$' "tests/$FEATURE.rs")
  PASSED=$(grep -c '^test .* \.\.\. ok$' "$OUTPUT" || true)
  echo "$FEATURES $PASSED of $EXPECTED passed"
  if [ "$PASSED" -eq 0 ] || [ "$PASSED" -ne "$EXPECTED" ]; then
    echo "Error: $PASSED tests of tests/$FEATURE.rs passed, and it has $EXPECTED" >&2
    exit 1
  fi
done
