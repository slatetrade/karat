#!/bin/bash

# Prints karat's features without those built separately or named on the command line.
# --drivers lists the exclusions for cargo-hack. Only --databases goes to databases.yml.
# Python needs an interpreter at build time and libpython to link a test executable.

set -euo pipefail

databases=(postgres-types sqlx sqlx-postgres sqlx-mysql sqlx-sqlite sqlx-any diesel diesel-postgres diesel-mysql diesel-mariadb diesel-sqlite)
drivers=("${databases[@]}" pyo3)

features='. - $ARGS.positional'
if [ "$#" -eq 1 ] && [[ "$1" == --drivers || "$1" == --databases ]]; then
  if [ "$1" = --databases ]; then
    drivers=("${databases[@]}")
  fi
  features='$ARGS.positional'
  shift
fi

cargo metadata --no-deps --format-version 1 |
  jq -er '.packages[] | select(.name == "karat") | .features | keys
    | ($ARGS.positional - .) as $unknown
    | if $unknown == [] then '"$features"' | join(",")
      else error("no such feature of karat: \($unknown | join(", "))") end' --args "${drivers[@]}" "$@"
