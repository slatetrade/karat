#!/bin/bash

# Prints karat's features, joined by commas, without those that the arguments name, so that a new
# feature is in the list by itself. A name that is no feature of karat is an error, so that a renamed
# feature does not come back into a list that leaves it out.

set -euo pipefail

cargo metadata --no-deps --format-version 1 |
  jq -er '.packages[] | select(.name == "karat") | .features | keys
    | ($ARGS.positional - .) as $unknown
    | if $unknown == [] then . - $ARGS.positional | join(",")
      else error("no such feature of karat: \($unknown | join(", "))") end' --args "$@"
