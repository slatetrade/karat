#!/bin/bash

# A test file that needs a database driver runs in `databases.yml` alone, where its name stands in
# the commands and in both lists of paths. Fails if the workflow, or the one named on the command
# line, forgets such a file.

set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
workflow=${1:-$here/../.github/workflows/databases.yml}
drivers=$("$here/features.sh" --drivers)

failed=0
for path in "$here"/../tests/*.rs; do
  name=$(basename "$path" .rs)
  # Each `cfg` of the whole file, which can take several lines.
  gate=$(awk '/^#!\[cfg\(/ { inside = 1 } inside { print } inside && /\]$/ { inside = 0 }' "$path")
  for driver in ${drivers//,/ }; do
    [[ "$gate" == *"feature = \"$driver\""* ]] || continue
    if ! grep -Eq "^ *cargo test .*--test $name .*--features ([^ ]*,)?$driver(,| |\$)" "$workflow"; then
      echo "::error file=tests/$name.rs::needs the feature $driver, and $(basename "$workflow") does not run it"
      failed=1
    fi
    if [ "$(grep -Fc "'tests/$name.rs'" "$workflow")" -ne 2 ]; then
      echo "::error file=tests/$name.rs::starts $(basename "$workflow") on a push and on a pull request only if both lists of paths have it"
      failed=1
    fi
  done
done
exit "$failed"
