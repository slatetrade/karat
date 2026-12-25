//! Implementations of [`AtomicValue`] and per-storage inherent methods for [`Decimal`].

use core::sync::atomic::Ordering;

#[cfg(any(
  target_has_atomic = "8",
  target_has_atomic = "16",
  target_has_atomic = "32",
  target_has_atomic = "64"
))]
use super::cell::cells;
use super::{Atomic, AtomicValue, failure_ordering, sealed::AtomicCell};
use crate::{Decimal, Layout, layout::Token};

macro_rules! atomic_decimals {
  ($([$($gate:tt)*] $signed:ident => $scell:ty, $unsigned:ident => $ucell:ty, always_lock_free: $always:expr;)+) => {$(
    atomic_decimals!(@impl [$($gate)*] $signed => $scell, always_lock_free: $always);
    atomic_decimals!(@impl [$($gate)*] $unsigned => $ucell, always_lock_free: $always);
  )+};
  (@portable $uint:ident $ucell:ident, $int:ident $icell:ident) => {
    atomic_decimals! {
      [feature = "portable-atomic"] $int => portable_atomic::$icell, $uint => portable_atomic::$ucell,
        always_lock_free: portable_atomic::$ucell::is_always_lock_free();
    }
  };
  (@impl [$($gate:tt)*] $raw:ident => $cell:ty, always_lock_free: $always:expr) => {
    #[cfg($($gate)*)]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<I, F> AtomicCell for Decimal<I, F, $raw>
    where
      (I, F): Layout<$raw>,
    {
      type Cell = $cell;

      #[inline(always)]
      fn into_raw(self, _: Token) -> $raw {
        self.repr
      }

      #[inline(always)]
      fn from_raw(raw: $raw, _: Token) -> Self {
        Self::from_coeff(raw)
      }
    }

    #[cfg($($gate)*)]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<I, F> AtomicValue for Decimal<I, F, $raw> where (I, F): Layout<$raw> {}

    // loom's cells have no `const` `new` or `into_inner` and no `as_ptr`: a test build under loom
    // makes its cells with `From`.
    #[cfg(all($($gate)*, not(all(test, loom))))]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<I, F> Atomic<Decimal<I, F, $raw>>
    where
      (I, F): Layout<$raw>,
    {
      /// Creates a new atomic decimal holding `value`.
      #[must_use]
      #[inline]
      pub const fn new(value: Decimal<I, F, $raw>) -> Self {
        Self {
          cell: <$cell>::new(value.repr),
          value: core::marker::PhantomData,
        }
      }

      /// Consumes the atomic and returns the contained decimal.
      #[must_use]
      #[inline]
      pub const fn into_inner(self) -> Decimal<I, F, $raw> {
        let Self { cell, value: _ } = self;
        Decimal::from_coeff(cell.into_inner())
      }

      /// Returns a mutable pointer to the underlying decimal.
      ///
      /// `Atomic<T>` has the size and the bit patterns of `T`, and the alignment of the cell,
      /// which is its size: on some 32-bit targets that is more than `T`'s. `as_ptr` returns a
      /// `*mut T`, which is always aligned for `T`; a `*mut T` need not be aligned for
      /// `Atomic<T>`.
      ///
      /// Reading or writing through the pointer non-atomically while other threads access the
      /// atomic is a data race.
      ///
      /// Where [`is_lock_free`](Self::is_lock_free) is `false`, karat's operations exclude one
      /// another by a lock that no access through the pointer takes, so even an atomic access
      /// through it, from C for example, does not exclude them.
      #[must_use]
      #[inline]
      pub const fn as_ptr(&self) -> *mut Decimal<I, F, $raw> {
        self.cell.as_ptr().cast()
      }
    }

    #[cfg($($gate)*)]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<I, F> Atomic<Decimal<I, F, $raw>>
    where
      (I, F): Layout<$raw>,
    {
      /// Returns `true` if operations on this atomic type are always lock-free on this target.
      ///
      /// Always `true` for core's cells, and `portable-atomic`'s answer for its own.
      #[must_use]
      #[inline]
      pub const fn is_always_lock_free() -> bool {
        $always
      }

      /// Stores the maximum of the current value and `value` by value (the coefficients order as
      /// the values), and returns the previous value.
      ///
      /// A storage of 8 or 16 bits runs a compare-and-swap loop, loading and failing with
      /// [`Ordering::Relaxed`] and succeeding with `order`, which stores also where the value
      /// does not change; a wider storage runs the cell's own `fetch_max`.
      #[inline]
      pub fn fetch_max(
        &self,
        value: Decimal<I, F, $raw>,
        order: Ordering,
      ) -> Decimal<I, F, $raw> {
        self.fetch_extremum(
          order,
          |current| Decimal::from_coeff(current.repr.max(value.repr)),
          |atom| Decimal::from_coeff(atom.cell.fetch_max(value.repr, order)),
        )
      }

      /// Stores the minimum of the current value and `value` by value (the coefficients order as
      /// the values), and returns the previous value.
      ///
      /// A storage of 8 or 16 bits runs a compare-and-swap loop, loading and failing with
      /// [`Ordering::Relaxed`] and succeeding with `order`, which stores also where the value
      /// does not change; a wider storage runs the cell's own `fetch_min`.
      #[inline]
      pub fn fetch_min(
        &self,
        value: Decimal<I, F, $raw>,
        order: Ordering,
      ) -> Decimal<I, F, $raw> {
        self.fetch_extremum(
          order,
          |current| Decimal::from_coeff(current.repr.min(value.repr)),
          |atom| Decimal::from_coeff(atom.cell.fetch_min(value.repr, order)),
        )
      }

      /// Adds `value` to the current value if the sum fits in the range of the type (as
      /// [`Decimal::checked_add`] decides).
      ///
      /// Returns `Ok(previous)` if the update succeeded, or `Err(current)` leaving the stored
      /// value unchanged on overflow. Loads and fails with the strongest failure ordering allowed
      /// by `order` (`Release` to `Relaxed`, `AcqRel` to `Acquire`, others unchanged) and
      /// exchanges with `order`.
      #[inline]
      pub fn fetch_checked_add(
        &self,
        value: Decimal<I, F, $raw>,
        order: Ordering,
      ) -> Result<Decimal<I, F, $raw>, Decimal<I, F, $raw>> {
        self.try_update(order, failure_ordering(order), |current| {
          current.checked_add(&value)
        })
      }

      /// Subtracts `value` from the current value if the difference fits in the range of the type
      /// (as [`Decimal::checked_sub`] decides).
      ///
      /// Returns `Ok(previous)` if the update succeeded, or `Err(current)` leaving the stored
      /// value unchanged on overflow. Loads and fails with the strongest failure ordering allowed
      /// by `order` (`Release` to `Relaxed`, `AcqRel` to `Acquire`, others unchanged) and
      /// exchanges with `order`.
      #[inline]
      pub fn fetch_checked_sub(
        &self,
        value: Decimal<I, F, $raw>,
        order: Ordering,
      ) -> Result<Decimal<I, F, $raw>, Decimal<I, F, $raw>> {
        self.try_update(order, failure_ordering(order), |current| {
          current.checked_sub(&value)
        })
      }

      /// Adds `value` to the current value, saturating at the range of the type (as
      /// [`Decimal::saturating_add`] decides), and returns the previous value.
      ///
      /// Always writes via compare-and-swap (loading and failing with [`Ordering::Relaxed`] and
      /// succeeding with `order`), even when already at a bound, so that it orders as one
      /// read-modify-write.
      #[inline]
      pub fn fetch_saturating_add(
        &self,
        value: Decimal<I, F, $raw>,
        order: Ordering,
      ) -> Decimal<I, F, $raw> {
        self.update(order, Ordering::Relaxed, |current| {
          current.saturating_add(&value)
        })
      }

      /// Subtracts `value` from the current value, saturating at the range of the type (as
      /// [`Decimal::saturating_sub`] decides), and returns the previous value.
      ///
      /// Always writes via compare-and-swap (loading and failing with [`Ordering::Relaxed`] and
      /// succeeding with `order`), even when already at a bound, so that it orders as one
      /// read-modify-write.
      #[inline]
      pub fn fetch_saturating_sub(
        &self,
        value: Decimal<I, F, $raw>,
        order: Ordering,
      ) -> Decimal<I, F, $raw> {
        self.update(order, Ordering::Relaxed, |current| {
          current.saturating_sub(&value)
        })
      }
    }
  };
}

atomic_decimals! {
  [target_has_atomic = "8"] i8 => cells::AtomicI8, u8 => cells::AtomicU8,
    always_lock_free: true;
  [target_has_atomic = "16"] i16 => cells::AtomicI16, u16 => cells::AtomicU16,
    always_lock_free: true;
  [target_has_atomic = "32"] i32 => cells::AtomicI32, u32 => cells::AtomicU32,
    always_lock_free: true;
  [target_has_atomic = "64"] i64 => cells::AtomicI64, u64 => cells::AtomicU64,
    always_lock_free: true;
  [all(feature = "portable-atomic", target_has_atomic = "ptr")]
    i128 => portable_atomic::AtomicI128, u128 => portable_atomic::AtomicU128,
    always_lock_free: portable_atomic::AtomicU128::is_always_lock_free();
}

portable_rows!(atomic_decimals);
