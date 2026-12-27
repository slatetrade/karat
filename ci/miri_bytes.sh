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
for FEATURE in bytemuck zerocopy; do
  cargo miri test --target "$TARGET" --features "$FEATURE" --test "$FEATURE" -- \
    --color never --format pretty | tee "$OUTPUT"

  # Every test in the file must have passed. A file that its `cfg` leaves out has none, and passes
  # too.
  EXPECTED=$(grep -c '^ *#\[test\]$' "tests/$FEATURE.rs")
  PASSED=$(grep -c '^test .* \.\.\. ok$' "$OUTPUT" || true)
  echo "$FEATURE $PASSED of $EXPECTED passed"
  if [ "$PASSED" -ne "$EXPECTED" ]; then
    echo "Error: $PASSED tests of tests/$FEATURE.rs passed, and it has $EXPECTED" >&2
    exit 1
  fi
done
