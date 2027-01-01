#!/bin/bash

set -ex

RUSTUP_TOOLCHAIN=$(<"$(dirname "${BASH_SOURCE[0]}")/nightly")
export RUSTUP_TOOLCHAIN

# The builds of karat's tests fill a standard runner when they keep incremental caches, debug info,
# or more than one rustc job at once, so build without the caches, run one rustc job at a time, and
# keep no debug info: a sanitizer's report then names the functions and no lines.
export CARGO_INCREMENTAL=0
export CARGO_BUILD_JOBS=1
export CARGO_PROFILE_DEV_DEBUG=0
export CARGO_PROFILE_TEST_DEBUG=0

usage() {
  echo "usage: ci/sanitizer.sh <address|memory|thread> [storage|integers|floats]..." >&2
  exit 2
}

[ "$#" -ge 1 ] || usage
sanitizer=$1
shift
parts=(storage integers floats)

# `async-graphql` (7.2.1) does not compile on the nightly of these jobs: "lifetime bound not
# satisfied" in its own code (rust-lang/rust#100013). It compiles on stable, and karat's GraphQL
# code has no `unsafe` for a sanitizer to check. So every other feature is on, until the dependency
# compiles there again.
features=$(ci/features.sh async-graphql)
cargo_args=()

case "$sanitizer" in
  # It looks for leaks too, when a test binary ends. Unoptimized builds of `--cfg all_tests` under
  # the address sanitizer exhaust the runner's memory and swap; optimization level 1 keeps debug
  # assertions, overflow checks, and sanitizer checks within the runner's memory budget.
  address)
    export ASAN_OPTIONS="detect_odr_violation=0"
    ;;

  # The memory and thread sanitizers build the standard library too, and run on optimized code:
  # built without optimization, the memory sanitizer's build of the long exhaustive arithmetic tests
  # uses ever more stack as they run, and exhausts even a 64 MiB thread stack. Optimization level 1
  # keeps the debug assertions and the overflow checks of the test profile.
  memory)
    cargo_args=(-Zbuild-std)
    ;;
  # Only the tests of the storages, the atomics among them, have threads that share something.
  thread)
    cargo_args=(-Zbuild-std)
    parts=(storage)
    ;;

  *)
    usage
    ;;
esac

export CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_TEST_OPT_LEVEL=1
export RUSTFLAGS="-Z sanitizer=$sanitizer --cfg all_tests"
[ "$#" -eq 0 ] || parts=("$@")
# --tests includes the library. Use it once so each integration binary runs once too.
for part in "${parts[@]}"; do
  target=--lib
  if [ "$part" = storage ]; then target=--tests; fi
  ci/test-parts.sh "$part" cargo "${cargo_args[@]}" test "$target" \
    --target x86_64-unknown-linux-gnu --features "$features"
done
