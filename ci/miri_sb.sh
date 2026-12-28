#!/bin/bash
set -e
exec bash "$(dirname "${BASH_SOURCE[0]}")/miri_groups.sh" "${1:-}" sb "${@:2}"
