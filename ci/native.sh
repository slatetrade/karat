#!/bin/bash
set -euo pipefail

# Clang's own float.h suffices, including for the other architectures of the same OS.
check_abi() {
  clang --target="$1" -std=c11 -ffreestanding -fsyntax-only ci/float_abi.c
}

# A stale filter in a list must fail even when its neighbours match.
lib_tests() {
  local part=$1 filter
  shift
  bash ci/test-parts.sh "$part" cargo test --lib "$@" --color never --format pretty | tee "$log"
  while [ "$1" != -- ]; do shift; done
  shift
  for filter in "$@"; do
    if ! grep -Fq "test $filter" "$log"; then
      echo "No lib test matched $filter" >&2
      exit 1
    fi
  done
}

log=$(mktemp)
trap 'rm -f "$log"' EXIT
memory=bytemuck,zerocopy,zeroize,portable-atomic,triomphe

case "${1:-}" in
  probes)
    case "$RUNNER_OS" in
      macOS)
        python3 ci/stack/stack.py selftest
        check_abi arm64-apple-darwin
        check_abi x86_64-apple-darwin
        ;;
      Windows)
        python ci/stack/stack.py selftest
        check_abi x86_64-pc-windows-msvc
        check_abi i686-pc-windows-msvc
        check_abi aarch64-pc-windows-msvc
        ;;
      *) echo "Expected macOS or Windows" >&2; exit 2 ;;
    esac
    # measure.sh reads ELF sections and relocations. The probes themselves also build as Mach-O
    # and COFF archives. Never run them: their heap allocator is a stub.
    cargo build --manifest-path ci/stack/Cargo.toml
    cargo build --manifest-path ci/stack/Cargo.toml --features alloc
    cargo build --manifest-path ci/vector/Cargo.toml --release
    cargo test --manifest-path ci/atomics/Cargo.toml --test cells
    ;;

  memory)
    # A zero budget forces temporary limb buffers onto the heap, where the counting allocator
    # observes them before they are freed.
    cargo check --no-default-features
    RUSTFLAGS="$RUSTFLAGS --cfg karat_work_stack=\"0\"" \
      cargo test --no-default-features --features "alloc,small-stack,$memory" \
        --test bytemuck --test zerocopy --test zeroize --test allocations
    ;;

  release)
    # The integer and decimal panic hooks are process-wide. Run the two families separately.
    # Linux runs all 2^32 slice inputs and the exhaustive pairs. These filters exercise native
    # FMA, alignment, x87 padding, vector tails and atomic cells in optimized code.
    features=serde,triomphe,portable-atomic
    lib_tests integers --release --features "$features" -- integer::arithmetic
    lib_tests storage --release --features "$features" -- atomic::tests::
    lib_tests floats --release --features "$features" -- \
      decimal::tests::operators decimal::tests::floats decimal::tests::heap decimal::tests::rounded \
      float::tests::formats:: float::tests::bits:: float::tests::views:: \
      float::tests::slice::golden_rows float::tests::slice::every_length_and_offset \
      float::tests::fused::native_
    ;;

  windows)
    # WOW64 runs x86 executables. The ARM64 library needs no emulator or ARM64 client DLLs.
    x86=i686-pc-windows-msvc
    arm=aarch64-pc-windows-msvc
    features="$memory,maths,rand,serde"
    rustup target add "$x86" "$arm"
    cargo build --target "$arm" --lib --features "$features"
    cargo check --target "$arm" --manifest-path ci/atomics/Cargo.toml --tests
    cargo test --target "$x86" --manifest-path ci/atomics/Cargo.toml --test cells
    lib_tests storage --target "$x86" --features "$features" -- atomic::tests:: int::work::tests::
    lib_tests floats --target "$x86" --features "$features" -- \
      float::tests::formats:: float::tests::bits:: float::tests::views:: \
      float::tests::slice:: float::tests::fused::native_ float::tests::maths::native:: rand::float::tests::
    lib_tests integers --target "$x86" --features "$features" -- \
      integer::arithmetic::tests::views:: integer::tests::trait_surface_and_layout \
      integer::arithmetic::tests::heap::boxed_integers_have_the_layout_of_a_pointer
    cargo test --target "$x86" --features "$features" \
      --test bytemuck --test zerocopy --test zeroize --test allocations
    ;;

  clients)
    # The server tests connect in databases.yml. Listing them links the client libraries
    # and loads each binary without opening a connection.
    cargo test --manifest-path ci/db/Cargo.toml --features diesel-postgres,diesel-mysql,diesel-mariadb \
      --test diesel_postgres --test diesel_mysql --test diesel_mariadb -- --list
    ;;

  *) echo "usage: $0 <probes|memory|release|windows|clients>" >&2; exit 2 ;;
esac
