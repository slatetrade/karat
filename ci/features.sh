#!/bin/bash

# Prints karat's features, joined by commas, without the drivers of databases, which `databases.yml`
# builds and tests, and without those that the arguments name, so that a new feature is in the list by
# itself. `ci/features.sh --drivers` prints the drivers. A name that is no feature of karat is an
# error, so that a renamed feature does not come back into a list that leaves it out.

set -euo pipefail

drivers=(postgres-types sqlx sqlx-postgres sqlx-mysql sqlx-sqlite sqlx-any diesel diesel-postgres diesel-mysql diesel-mariadb diesel-sqlite rusqlite)

features='. - $ARGS.positional'
if [ "$#" -eq 1 ] && [ "$1" = --drivers ]; then
  features='$ARGS.positional'
  shift
fi

cargo metadata --no-deps --format-version 1 |
  jq -er '.packages[] | select(.name == "karat") | .features | keys
    | ($ARGS.positional - .) as $unknown
    | if $unknown == [] then '"$features"' | join(",")
      else error("no such feature of karat: \($unknown | join(", "))") end' --args "${drivers[@]}" "$@"
