#!/bin/bash
set -eo pipefail

if [ "$#" -ne 2 ] || [ -z "$1" ]; then
  echo "usage: $0 <target> <tb|sb>" >&2
  exit 2
fi

TARGET=$1
source "$(dirname "${BASH_SOURCE[0]}")/miri_env.sh"
miri_setup "$TARGET" "$2"

OUTPUT=$(mktemp)
trap 'rm -f "$OUTPUT"' EXIT
# The integration test of each feature has its name.
for FEATURES in bytemuck zerocopy rkyv rkyv,rkyv/big_endian,rkyv/unaligned,rkyv/pointer_width_64; do
  FEATURE=${FEATURES%%,*}
  cargo miri test --target "$TARGET" --features "$FEATURES" --test "$FEATURE" -- \
    --color never --format pretty | tee "$OUTPUT"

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
