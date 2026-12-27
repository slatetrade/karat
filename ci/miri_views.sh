#!/bin/bash
set -eo pipefail

if [ "$#" -ne 2 ] || [ -z "$1" ]; then
  echo "usage: $0 <target> <tb|sb>" >&2
  exit 2
fi

TARGET=$1
source "$(dirname "${BASH_SOURCE[0]}")/miri_env.sh"
miri_setup "$TARGET" "$2"

# The tests of the casts, by module. One process runs them all.
FILTERS=(
  atomic::tests::casts::
  float::tests::views::
  integer::arithmetic::tests::views::
)
OUTPUT=$(mktemp)
trap 'rm -f "$OUTPUT"' EXIT
cargo miri test --target "$TARGET" --lib --features portable-atomic,triomphe -- \
  --color never --format pretty "${FILTERS[@]}" | tee "$OUTPUT"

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
