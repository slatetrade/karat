#!/bin/bash
set -euo pipefail

# Any uses SQLite in memory when DATABASE_URL is absent. Both drivers link the bundled SQLite.
unset DATABASE_URL
log=$(mktemp)
trap 'rm -f "$log"' EXIT
cargo test --manifest-path ci/db/Cargo.toml --no-fail-fast "$@" \
  --features sqlx-sqlite,sqlx-any,diesel-sqlite \
  --test diesel_sqlite --test sqlx_sqlite --test sqlx_sqlite_floats \
  --test sqlx_any --test sqlx_any_floats -- --test-threads=1 --color never | tee "$log"

# A binary whose feature was left out still exits successfully.
if [ "$(grep -cE '^test result: ok\. [1-9][0-9]* passed' "$log")" -ne 5 ]; then
  echo "Expected five nonempty SQLite test binaries" >&2
  exit 1
fi
