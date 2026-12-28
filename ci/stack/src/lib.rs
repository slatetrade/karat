//! Probes of the stack that karat's operations take, for a CI job that reads them and never runs
//! them. Each probe is an exported function that receives its operands, calls one operation and
//! keeps the result in its own frame. The job reads every function's frame from the sections that
//! `-Z emit-stack-sizes` writes, and every call from the disassembly, and sums the deepest chain
//! below each probe.
//!
//! The features choose the build: with none, the inline integers, decimals and floats, through
//! their inherent `const fn`s and through the operators and the traits; with `alloc`, the same
//! operations on `Box` storages. With `small-stack` the operators and traits use inline integers
//! with heap working space enabled. The canaries are in every build.

#![no_std]

#[cfg(all(feature = "alloc", not(feature = "small-stack")))]
extern crate alloc as std;

/// Fixed wire size and byte order across the targets, including `usize::MAX`.
#[used]
pub static KARAT_PROBE_WORK_STACK: [u8; 8] = (karat::WORK_STACK as u64).to_le_bytes();

/// One probe: an exported function that is never inlined, whose operands reach the operation
/// through `black_box`, and whose result stays in its frame. Its name carries the family, the path,
/// the operation, the storage's bits, the arrays of results that the layer returns (`l`) and those
/// that the probe keeps (`p`).
macro_rules! probe {
  (
    $family:literal, $path:literal, $op:literal, $bits:literal, l $l:literal, p $p:literal;
    fn($($arg:ident: $ty:ty),*) $call:expr
  ) => {
    const _: () = {
      // SAFETY: no other symbol of the build has this name: the probes' names differ in their
      // fields, and nothing else starts with `karat_probe__`.
      #[unsafe(export_name = concat!(
        "karat_probe__", $family, "__", $path, "__", $op, "__", $bits, "__l", $l, "__p", $p
      ))]
      #[inline(never)]
      fn probe($($arg: $ty),*) {
        $(let $arg = core::hint::black_box($arg);)*
        let result = $call;
        core::hint::black_box(&result);
      }
    };
  };
}

mod canary;
#[cfg(not(feature = "small-stack"))]
mod decimals;
#[cfg(not(feature = "alloc"))]
mod floats;
mod integers;

/// Nothing runs, so no probe panics; the handler only completes the library.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
  loop {}
}

#[cfg(feature = "alloc")]
mod allocator {
  use core::{
    alloc::{GlobalAlloc, Layout},
    hint::black_box,
    ptr,
  };

  /// The allocator of a library that is analysed and never run. Its result is hidden from the
  /// optimizer, which would otherwise see that every allocation fails and remove the code after
  /// it, the computation of the result included.
  struct Opaque;

  // SAFETY: `alloc` returns null, a failure that every caller handles, behind `black_box`;
  // `dealloc` is never given a block, since `alloc` returns none.
  unsafe impl GlobalAlloc for Opaque {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
      black_box(layout);
      black_box(ptr::null_mut())
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
      black_box((block, layout));
    }
  }

  #[global_allocator]
  static ALLOCATOR: Opaque = Opaque;
}
