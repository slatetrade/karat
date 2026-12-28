#!/bin/bash
# Run a Cargo command in one library test part, or run the integration and doc tests
# with the first part and only the library with the others.
set -euo pipefail

parts=(storage integers floats)
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)

run_part() (
  local part=$1
  shift
  if [ "${RUNNER_OS:-}" = Linux ] || [ "${RUNNER_OS:-}" = macOS ]; then
    # Cargo hashes the workspace wrapper path into the artifact name. Distinct paths keep
    # the three test executables apart without changing rustflags for dependencies or std.
    local wrapper="$RUNNER_TEMP/karat-rustc-$part"
    install -m 755 "$here/test-rustc.py" "$wrapper" || exit 1
    export RUSTC_WORKSPACE_WRAPPER="$wrapper"
  elif [ "$part" != whole ]; then
    # A Windows Cargo process cannot execute a script through a Unix shebang.
    export RUSTFLAGS="${RUSTFLAGS:-} --cfg karat_test_$part"
  fi
  exec "$@"
)

mode=$1
shift
case "$mode" in
  integers | floats | storage)
    run_part "$mode" "$@"
    ;;
  all)
    failed=0
    for part in "${parts[@]}"; do
      if [ "$part" = "${parts[0]}" ]; then
        run_part "$part" "$@" || failed=1
      else
        run_part "$part" "$@" --lib || failed=1
      fi
    done
    exit "$failed"
    ;;
  compare)
    directory=$(mktemp -d)
    trap 'rm -f "$directory"/{whole,storage,integers,floats}; rmdir "$directory"' EXIT
    # Record the small compilers first, even if the whole build exhausts the runner.
    for part in "${parts[@]}" whole; do
      run_part "$part" cargo test --lib "$@" -- \
        --list --format pretty --color never > "$directory/$part"
    done
    bash "$here/miri_groups.sh" --compare "$directory"
    ;;
  peaks)
    if [ -s "$RUNNER_TEMP/karat-test-peaks" ]; then
      cat "$RUNNER_TEMP/karat-test-peaks"
    else
      echo 'No library test compiler recorded (a cache hit starts no rustc).'
    fi
    ;;
  *) echo "Unknown test part: $mode" >&2; exit 2 ;;
esac
