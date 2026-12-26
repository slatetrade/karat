//! karat's atomics by their names, for CI, which builds this library for bare-metal targets in each
//! way that a binary can provide compare-and-swap.

#![no_std]

// Where one of these holds, every atomic below exists, so one that karat leaves out is an error of
// this build.
#[cfg(any(
  target_has_atomic = "ptr",
  feature = "critical-section",
  portable_atomic_unsafe_assume_single_core
))]
pub mod cells {
  use core::sync::atomic::Ordering;

  use karat::{
    AtomicBits, AtomicDecimal, AtomicF16, AtomicF32, AtomicF64, AtomicI12, AtomicI48, AtomicU7,
    AtomicU24, AtomicU48, AtomicU100, Decimal, FixedBits,
    aliases::f16,
    i12, i48,
    typenum::{U8, U10, U12, U48},
    u7, u24, u48, u100,
  };

  /// A cell in a `static`, which needs a `const` `new`.
  pub static COUNTER: AtomicU48 = AtomicU48::new(u48::ZERO);

  /// Calls one method of each kind that every atomic has.
  macro_rules! every_atomic {
    ($atomic:ident, $value:ident) => {{
      $atomic.swap($value, Ordering::AcqRel);
      let _ = $atomic.compare_exchange($value, $value, Ordering::AcqRel, Ordering::Acquire);
      let _ = $atomic.fetch_checked_add($value, Ordering::AcqRel);
      let _ = $atomic.as_ptr();
      $atomic.load(Ordering::Acquire)
    }};
  }

  macro_rules! integers {
    ($($name:ident: $atomic:ident, $value:ident;)+) => {$(
      pub fn $name(value: $value) -> $value {
        let atomic = $atomic::new(value);
        atomic.fetch_add(value, Ordering::AcqRel);
        atomic.fetch_nand(value, Ordering::AcqRel);
        every_atomic!(atomic, value)
      }
    )+};
  }

  integers! {
    atomic_u7: AtomicU7, u7;
    atomic_i12: AtomicI12, i12;
    atomic_u24: AtomicU24, u24;
    atomic_u48: AtomicU48, u48;
    atomic_i48: AtomicI48, i48;
    atomic_u100: AtomicU100, u100;
  }

  pub fn atomic_decimal(value: Decimal<U10, U8>) -> Decimal<U10, U8> {
    let atomic = AtomicDecimal::<U10, U8>::new(value);
    every_atomic!(atomic, value)
  }

  pub fn atomic_flags_12(index: u32) -> FixedBits<U12> {
    let flags = AtomicBits::<U12>::new(FixedBits::ZERO);
    flags.bit_set(index, Ordering::AcqRel);
    flags.load(Ordering::Acquire)
  }

  pub fn atomic_flags_48(index: u32) -> FixedBits<U48> {
    let flags = AtomicBits::<U48>::new(FixedBits::ZERO);
    flags.bit_set(index, Ordering::AcqRel);
    flags.load(Ordering::Acquire)
  }

  macro_rules! floats {
    ($($name:ident: $atomic:ident, $value:ty;)+) => {$(
      pub fn $name(value: $value) -> $value {
        let atomic = $atomic::new(value);
        atomic.fetch_add(value, Ordering::AcqRel);
        atomic.fetch_max(value, Ordering::AcqRel);
        atomic.fetch_neg(Ordering::AcqRel);
        atomic.swap(value, Ordering::AcqRel);
        let _ = atomic.compare_exchange(value, value, Ordering::AcqRel, Ordering::Acquire);
        let _ = atomic.as_ptr();
        atomic.load(Ordering::Acquire)
      }
    )+};
  }

  floats! {
    atomic_f16: AtomicF16, f16;
    atomic_f32: AtomicF32, f32;
    atomic_f64: AtomicF64, f64;
  }
}
