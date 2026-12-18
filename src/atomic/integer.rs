//! Implementations of [`AtomicValue`] and per-storage inherent methods for [`Uint`] and [`Int`].

use core::marker::PhantomData;

use super::{
  Atomic, AtomicValue,
  sealed::{AtomicBits, AtomicCell},
};
use crate::{FitsBits, Int, Uint, layout::Token};

macro_rules! atomic_integers {
  ($([$($gate:tt)*] $uint:ident => $ucell:ty, $int:ident => $icell:ty, always_lock_free: $always:expr;)+) => {$(
    atomic_integers!(@impl [$($gate)*] Uint, $uint => $ucell, always_lock_free: $always);
    atomic_integers!(@impl [$($gate)*] Int, $int => $icell, always_lock_free: $always);
  )+};
  (@impl [$($gate:tt)*] $kind:ident, $raw:ident => $cell:ty, always_lock_free: $always:expr) => {
    #[cfg($($gate)*)]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<B: FitsBits<$raw> + AtomicBits> AtomicCell for $kind<B, $raw> {
      type Cell = $cell;

      #[inline(always)]
      fn into_raw(self, _: Token) -> $raw {
        self.repr
      }

      #[inline(always)]
      fn from_raw(raw: $raw, _: Token) -> Self {
        Self::wrap(raw)
      }
    }

    #[cfg($($gate)*)]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<B: FitsBits<$raw> + AtomicBits> AtomicValue for $kind<B, $raw> {}

    #[cfg($($gate)*)]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<B: FitsBits<$raw> + AtomicBits> Atomic<$kind<B, $raw>> {
      /// Creates a new atomic integer holding `value`.
      #[must_use]
      #[inline]
      pub const fn new(value: $kind<B, $raw>) -> Self {
        Self {
          cell: <$cell>::new(value.repr),
          value: PhantomData,
        }
      }

      /// Consumes the atomic and returns the contained value.
      #[must_use]
      #[inline]
      pub const fn into_inner(self) -> $kind<B, $raw> {
        let Self { cell, value: _ } = self;
        $kind::wrap(cell.into_inner())
      }

      /// Returns a mutable pointer to the underlying value.
      ///
      /// The cell has the layout of the integer's storage, so the pointer is valid for
      /// reading or writing a value of this type when no concurrent atomic access occurs.
      /// Reading or writing through it non-atomically while other threads access the atomic
      /// is a data race.
      #[must_use]
      #[inline]
      pub const fn as_ptr(&self) -> *mut $kind<B, $raw> {
        self.cell.as_ptr().cast()
      }

      /// Returns `true` if operations on this atomic type are always lock-free on this target.
      ///
      /// Always `true` for core's atomic cells.
      #[must_use]
      #[inline]
      pub const fn is_always_lock_free() -> bool {
        $always
      }
    }
  };
}

atomic_integers! {
  [target_has_atomic = "8"] u8 => core::sync::atomic::AtomicU8, i8 => core::sync::atomic::AtomicI8,
    always_lock_free: true;
  [target_has_atomic = "16"] u16 => core::sync::atomic::AtomicU16, i16 => core::sync::atomic::AtomicI16,
    always_lock_free: true;
  [target_has_atomic = "32"] u32 => core::sync::atomic::AtomicU32, i32 => core::sync::atomic::AtomicI32,
    always_lock_free: true;
  [target_has_atomic = "64"] u64 => core::sync::atomic::AtomicU64, i64 => core::sync::atomic::AtomicI64,
    always_lock_free: true;
}
