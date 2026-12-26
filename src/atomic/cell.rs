//! Implementations of [`RawCell`] for core's atomics of 8 to 64 bits, and `portable-atomic`'s of
//! 128 bits and of the widths that core lacks on the target.

use core::sync::atomic::Ordering;

use super::sealed::RawCell;

// The atomics of 8 to 64 bits that the cells are where the target has compare-and-swap: core's, and
// loom's in a test build under loom.
#[cfg(all(
  any(
    target_has_atomic = "8",
    target_has_atomic = "16",
    target_has_atomic = "32",
    target_has_atomic = "64"
  ),
  not(all(test, loom))
))]
pub(super) use core::sync::atomic as cells;
#[cfg(all(test, loom))]
pub(super) use loom::sync::atomic as cells;

// Each row names an atomic integer whose documentation gives it the size and the bit validity of
// the integer beside it. The casts in `view::atomic` rely on that, for every row.
macro_rules! raw_cells {
  ($([$($gate:tt)*] $ucell:ty: $uraw:ty, $icell:ty: $iraw:ty, lock_free: $lock_free:expr;)+) => {$(
    raw_cells!(@cell [$($gate)*] $ucell: $uraw, lock_free: $lock_free);
    raw_cells!(@cell [$($gate)*] $icell: $iraw, lock_free: $lock_free);
  )+};
  (@portable $uint:ident $ucell:ident, $int:ident $icell:ident) => {
    raw_cells! {
      [feature = "portable-atomic"] portable_atomic::$ucell: $uint, portable_atomic::$icell: $int,
        lock_free: portable_atomic::$ucell::is_lock_free();
    }
  };
  (@cell [$($gate:tt)*] $cell:ty: $raw:ty, lock_free: $lock_free:expr) => {
    #[cfg($($gate)*)]
    impl RawCell for $cell {
      type Raw = $raw;

      #[inline(always)]
      fn new(raw: Self::Raw) -> Self {
        <$cell>::new(raw)
      }

      #[inline(always)]
      fn load(&self, order: Ordering) -> Self::Raw {
        <$cell>::load(self, order)
      }

      #[inline(always)]
      fn store(&self, raw: Self::Raw, order: Ordering) {
        <$cell>::store(self, raw, order);
      }

      #[inline(always)]
      fn swap(&self, raw: Self::Raw, order: Ordering) -> Self::Raw {
        <$cell>::swap(self, raw, order)
      }

      #[inline(always)]
      fn compare_exchange(
        &self,
        current: Self::Raw,
        new: Self::Raw,
        success: Ordering,
        failure: Ordering,
      ) -> Result<Self::Raw, Self::Raw> {
        <$cell>::compare_exchange(self, current, new, success, failure)
      }

      #[inline(always)]
      fn compare_exchange_weak(
        &self,
        current: Self::Raw,
        new: Self::Raw,
        success: Ordering,
        failure: Ordering,
      ) -> Result<Self::Raw, Self::Raw> {
        <$cell>::compare_exchange_weak(self, current, new, success, failure)
      }

      #[cfg(all(feature = "zeroize", not(all(test, loom))))]
      #[inline(always)]
      fn wipe(&mut self) {
        ::zeroize::Zeroize::zeroize(<$cell>::get_mut(self));
      }

      #[inline(always)]
      fn fetch_xor(&self, raw: Self::Raw, order: Ordering) -> Self::Raw {
        <$cell>::fetch_xor(self, raw, order)
      }

      #[inline(always)]
      fn fetch_and(&self, raw: Self::Raw, order: Ordering) -> Self::Raw {
        <$cell>::fetch_and(self, raw, order)
      }

      #[inline(always)]
      fn is_lock_free() -> bool {
        $lock_free
      }
    }

    // What the casts in `view::atomic` rest on, for each cell in every build. loom's cells do not
    // hold the integer, and a build under loom has no casts.
    #[cfg(all($($gate)*, not(all(test, loom))))]
    const _: () = {
      assert!(size_of::<$cell>() == size_of::<$raw>());
      assert!(align_of::<$cell>() == size_of::<$cell>());
    };
  };
}

raw_cells! {
  [target_has_atomic = "8"] cells::AtomicU8: u8, cells::AtomicI8: i8,
    lock_free: true;
  [target_has_atomic = "16"] cells::AtomicU16: u16, cells::AtomicI16: i16,
    lock_free: true;
  [target_has_atomic = "32"] cells::AtomicU32: u32, cells::AtomicI32: i32,
    lock_free: true;
  [target_has_atomic = "64"] cells::AtomicU64: u64, cells::AtomicI64: i64,
    lock_free: true;
  [all(feature = "portable-atomic", target_has_atomic = "ptr")]
    portable_atomic::AtomicU128: u128, portable_atomic::AtomicI128: i128,
    lock_free: portable_atomic::AtomicU128::is_lock_free();
}

portable_rows!(raw_cells);

/// Implements [`PrimitiveAlignment`](super::sealed::PrimitiveAlignment) for core's two atomics of a
/// width where they have the alignment of their integers.
#[cfg(not(all(test, loom)))]
macro_rules! primitive_alignment {
  ($($bits:tt: $ucell:ident, $icell:ident;)+) => {$(
    #[cfg(all(target_has_atomic = $bits, target_has_atomic_primitive_alignment = $bits))]
    impl super::sealed::PrimitiveAlignment for core::sync::atomic::$ucell {}

    #[cfg(all(target_has_atomic = $bits, target_has_atomic_primitive_alignment = $bits))]
    impl super::sealed::PrimitiveAlignment for core::sync::atomic::$icell {}
  )+};
}

#[cfg(not(all(test, loom)))]
primitive_alignment! {
  "8": AtomicU8, AtomicI8;
  "16": AtomicU16, AtomicI16;
  "32": AtomicU32, AtomicI32;
  "64": AtomicU64, AtomicI64;
}
