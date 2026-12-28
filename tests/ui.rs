//! Compile-failure diagnostics, compared against the `.stderr` snapshot next to each case.
//!
//! Compiler diagnostics change between releases, and nightly compilers change them first, so the
//! snapshots are compared only on stable compilers. On nightly, beta and development compilers
//! the test checks nothing and passes. `cargo test` leaves the suite out, and CI runs it in a job
//! of its own.
//!
//! Regenerate the snapshots with `TRYBUILD=overwrite cargo +stable test --test ui` after reviewing
//! a change in the compiler output. The cases in `tests/ui/serde` need `--features serde`. The
//! cases in `tests/ui/inline` and `tests/ui/heap` print lists of implementors, which the heap
//! storages of a build join: those in `tests/ui/inline` need a build without the `std`, the `alloc`
//! and the `triomphe` features, as `--no-default-features` gives, and those in `tests/ui/heap` one
//! with `std` or `alloc` and without `triomphe`. A build with `triomphe` takes neither.
//! `tests/ui/heap` also holds the cases that implement a trait whose items the `std` or the `alloc`
//! feature adds, which need those items to print one error. The cases in `tests/ui/atomic` list
//! the types that `Atomic` holds and run in builds without the `portable-atomic` feature. The cases
//! in `tests/ui/maths` need `--features maths`.
//!
//! A build with `alloy-primitives`, `parity-scale-codec`, `postgres-types`, `rkyv`, `schemars` or
//! `zerocopy` takes no case at all. The list of conversions into `u64` in `native_from_karat`
//! grows with `Compact<u64>`, `PgLsn` and the endian types of `rend`. A similarly named trait
//! such as the private `Sealed` of `dyn_clone`, which `schemars` depends on, can add a note.

use std::process::Command;

#[test]
#[cfg_attr(miri, ignore)]
fn ui() {
  // The archive integration enables the zerocopy dependency without its karat feature.
  #[allow(
    unexpected_cfgs,
    reason = "some manifests do not offer the rkyv feature"
  )]
  const RKYV: bool = cfg!(feature = "rkyv");
  if stable_compiler()
    && !RKYV
    && !cfg!(any(
      feature = "alloy-primitives",
      feature = "parity-scale-codec",
      feature = "postgres-types",
      feature = "schemars",
      feature = "zerocopy"
    ))
  {
    let cases = trybuild::TestCases::new();
    cases.compile_fail("tests/ui/*.rs");
    // The cases of `Atomic` list the types that it holds, which the `portable-atomic` feature
    // extends with 128 bits.
    #[cfg(not(feature = "portable-atomic"))]
    cases.compile_fail("tests/ui/atomic/*.rs");
    // trybuild builds the cases with the features of this test build, which it reads from the
    // fingerprint of the build, and a case can read them with `cfg(feature = "..")`, as the impl of
    // `tests/ui/fixed_non_zero_is_sealed.rs` does. Where trybuild cannot read them, it builds the
    // cases with the default features: the serde cases fail on `karat::serde`, which needs `serde`,
    // and a case that reads the features fails as well.
    #[cfg(feature = "serde")]
    cases.compile_fail("tests/ui/serde/*.rs");
    #[cfg(feature = "maths")]
    cases.compile_fail("tests/ui/maths/*.rs");
    // A list of implementors includes the heap storages in a build that has them.
    #[cfg(not(any(feature = "std", feature = "alloc", feature = "triomphe")))]
    cases.compile_fail("tests/ui/inline/*.rs");
    #[cfg(all(any(feature = "std", feature = "alloc"), not(feature = "triomphe")))]
    cases.compile_fail("tests/ui/heap/*.rs");
  }
}

/// Returns `true` if `rustc --version` reports a stable release, not a nightly, beta or
/// development build.
fn stable_compiler() -> bool {
  let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
  match Command::new(rustc).arg("--version").output() {
    Ok(output) if output.status.success() => {
      let version = String::from_utf8_lossy(&output.stdout);
      version.starts_with("rustc ")
        && !["-nightly", "-beta", "-dev"]
          .iter()
          .any(|channel| version.contains(channel))
    }
    _ => false,
  }
}
