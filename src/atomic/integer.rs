//! Implementations of [`AtomicValue`] and per-storage inherent methods for [`Uint`], [`Int`] and
//! [`FixedBits`].

use core::sync::atomic::Ordering;

#[cfg(any(
  target_has_atomic = "8",
  target_has_atomic = "16",
  target_has_atomic = "32",
  target_has_atomic = "64"
))]
use super::cell::cells;
use super::{
  Atomic, AtomicValue, failure_ordering,
  sealed::{AtLeastOneBit, AtomicCell},
};
use crate::{FitsBits, FixedBits, Int, Uint, layout::Token};

macro_rules! atomic_integers {
  ($([$($gate:tt)*] $uint:ident => $ucell:ty, $int:ident => $icell:ty, always_lock_free: $always:expr;)+) => {$(
    atomic_integers!(@impl [$($gate)*] Uint, $uint => $ucell, always_lock_free: $always);
    atomic_integers!(@impl [$($gate)*] Int, $int => $icell, always_lock_free: $always);
    atomic_integers!(@bits [$($gate)*] $uint => $ucell, always_lock_free: $always);
  )+};
  (@portable $uint:ident $ucell:ident, $int:ident $icell:ident) => {
    atomic_integers! {
      [feature = "portable-atomic"] $uint => portable_atomic::$ucell, $int => portable_atomic::$icell,
        always_lock_free: portable_atomic::$ucell::is_always_lock_free();
    }
  };
  (@fetch_nand Uint, $raw:ident, $self:ident, $value:ident, $order:ident) => {
    if Uint::<B, $raw>::BITS == $raw::BITS {
      Uint::wrap($self.cell.fetch_nand($value.repr, $order))
    } else {
      $self.update($order, Ordering::Relaxed, |current| current.bitand($value).not())
    }
  };
  (@fetch_nand Int, $raw:ident, $self:ident, $value:ident, $order:ident) => {
    Int::wrap($self.cell.fetch_nand($value.repr, $order))
  };
  (@impl [$($gate:tt)*] $kind:ident, $raw:ident => $cell:ty, always_lock_free: $always:expr) => {
    #[cfg($($gate)*)]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<B: FitsBits<$raw> + AtLeastOneBit> AtomicCell for $kind<B, $raw> {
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
    impl<B: FitsBits<$raw> + AtLeastOneBit> AtomicValue for $kind<B, $raw> {}

    // loom's cells have no `const` `new` or `into_inner` and no `as_ptr`: a test build under loom
    // makes its cells with `From`.
    #[cfg(all($($gate)*, not(all(test, loom))))]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<B: FitsBits<$raw> + AtLeastOneBit> Atomic<$kind<B, $raw>> {
      /// Creates a new atomic integer holding `value`.
      #[must_use]
      #[inline]
      pub const fn new(value: $kind<B, $raw>) -> Self {
        Self {
          cell: <$cell>::new(value.repr),
          value: core::marker::PhantomData,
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
      /// `Atomic<T>` has the size and the bit patterns of `T`, and the alignment of the cell,
      /// which is its size: on some 32-bit targets that is more than `T`'s. `as_ptr` returns a
      /// `*mut T`, which is always aligned for `T`; a `*mut T` need not be aligned for
      /// `Atomic<T>`.
      ///
      /// The pointer is valid for reading or writing a value of this type when no concurrent
      /// atomic access occurs. Reading or writing through it non-atomically while other threads
      /// access the atomic is a data race.
      ///
      /// Where [`is_lock_free`](Self::is_lock_free) is `false`, karat's operations exclude one
      /// another by a lock that no access through the pointer takes, so even an atomic access
      /// through it, from C for example, does not exclude them.
      #[must_use]
      #[inline]
      pub const fn as_ptr(&self) -> *mut $kind<B, $raw> {
        self.cell.as_ptr().cast()
      }
    }

    #[cfg($($gate)*)]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<B: FitsBits<$raw> + AtLeastOneBit> Atomic<$kind<B, $raw>> {
      /// Returns `true` if operations on this atomic type are always lock-free on this target.
      ///
      /// Always `true` for core's cells, and `portable-atomic`'s answer for its own.
      #[must_use]
      #[inline]
      pub const fn is_always_lock_free() -> bool {
        $always
      }

      /// Adds `value` to the current value, returning the previous value.
      ///
      /// Wraps at `Bits` bits, as core's atomics wrap at theirs, in every build. At a full width
      /// this runs the cell's own `fetch_add`; at a partial width it runs a compare-and-swap loop
      /// loading and failing with [`Ordering::Relaxed`] and succeeding with `order`.
      ///
      /// A partial width computes `fetch_add` and `fetch_sub` by compare-and-swap, which costs
      /// about the same as the cell's own method without contention and more under heavy
      /// contention on one counter; a counter that many threads update should be a full-width
      /// type, such as `Atomic<Uint<U64, u64>>` or core's `AtomicU64`, whose add is one
      /// instruction on x86-64 and on AArch64 with LSE.
      #[inline]
      pub fn fetch_add(&self, value: $kind<B, $raw>, order: Ordering) -> $kind<B, $raw> {
        if $kind::<B, $raw>::BITS == $raw::BITS {
          $kind::wrap(self.cell.fetch_add(value.repr, order))
        } else {
          self.update(order, Ordering::Relaxed, |current| current.wrapping_add(&value))
        }
      }

      /// Subtracts `value` from the current value, returning the previous value.
      ///
      /// Wraps at `Bits` bits, as core's atomics wrap at theirs, in every build. At a full width
      /// this runs the cell's own `fetch_sub`; at a partial width it runs a compare-and-swap loop
      /// loading and failing with [`Ordering::Relaxed`] and succeeding with `order`.
      ///
      /// A partial width computes `fetch_add` and `fetch_sub` by compare-and-swap, which costs
      /// about the same as the cell's own method without contention and more under heavy
      /// contention on one counter; a counter that many threads update should be a full-width
      /// type, such as `Atomic<Uint<U64, u64>>` or core's `AtomicU64`, whose add is one
      /// instruction on x86-64 and on AArch64 with LSE.
      #[inline]
      pub fn fetch_sub(&self, value: $kind<B, $raw>, order: Ordering) -> $kind<B, $raw> {
        if $kind::<B, $raw>::BITS == $raw::BITS {
          $kind::wrap(self.cell.fetch_sub(value.repr, order))
        } else {
          self.update(order, Ordering::Relaxed, |current| current.wrapping_sub(&value))
        }
      }

      /// Bitwise "and" with the current value, returning the previous value.
      ///
      /// Runs the cell's own `fetch_and` at every width.
      #[inline]
      pub fn fetch_and(&self, value: $kind<B, $raw>, order: Ordering) -> $kind<B, $raw> {
        $kind::wrap(self.cell.fetch_and(value.repr, order))
      }

      /// Bitwise "or" with the current value, returning the previous value.
      ///
      /// Runs the cell's own `fetch_or` at every width.
      #[inline]
      pub fn fetch_or(&self, value: $kind<B, $raw>, order: Ordering) -> $kind<B, $raw> {
        $kind::wrap(self.cell.fetch_or(value.repr, order))
      }

      /// Bitwise "xor" with the current value, returning the previous value.
      ///
      /// Runs the cell's own `fetch_xor` at every width.
      #[inline]
      pub fn fetch_xor(&self, value: $kind<B, $raw>, order: Ordering) -> $kind<B, $raw> {
        $kind::wrap(self.cell.fetch_xor(value.repr, order))
      }

      /// Bitwise "nand" with the current value (`!(current & value)` within `Bits` bits),
      /// returning the previous value.
      ///
      /// Runs the cell's own `fetch_nand` for `Int` at every width and for full-width
      /// `Uint`; for a partial-width `Uint` it runs a compare-and-swap loop loading and failing
      /// with [`Ordering::Relaxed`] and succeeding with `order`.
      #[inline]
      pub fn fetch_nand(&self, value: $kind<B, $raw>, order: Ordering) -> $kind<B, $raw> {
        atomic_integers!(@fetch_nand $kind, $raw, self, value, order)
      }

      /// Stores the maximum of the current value and `value`, returning the previous value.
      ///
      /// A storage of 8 or 16 bits runs a compare-and-swap loop, loading and failing with
      /// [`Ordering::Relaxed`] and succeeding with `order`, which stores also where the value
      /// does not change; a wider storage runs the cell's own `fetch_max`.
      #[inline]
      pub fn fetch_max(&self, value: $kind<B, $raw>, order: Ordering) -> $kind<B, $raw> {
        self.fetch_extremum(
          order,
          |current| $kind::wrap(current.repr.max(value.repr)),
          |atom| $kind::wrap(atom.cell.fetch_max(value.repr, order)),
        )
      }

      /// Stores the minimum of the current value and `value`, returning the previous value.
      ///
      /// A storage of 8 or 16 bits runs a compare-and-swap loop, loading and failing with
      /// [`Ordering::Relaxed`] and succeeding with `order`, which stores also where the value
      /// does not change; a wider storage runs the cell's own `fetch_min`.
      #[inline]
      pub fn fetch_min(&self, value: $kind<B, $raw>, order: Ordering) -> $kind<B, $raw> {
        self.fetch_extremum(
          order,
          |current| $kind::wrap(current.repr.min(value.repr)),
          |atom| $kind::wrap(atom.cell.fetch_min(value.repr, order)),
        )
      }

      /// Adds `value` to the current value if the sum fits in `Bits` bits.
      ///
      /// Returns `Ok(previous)` if the update succeeded, or `Err(current)` leaving the stored
      /// value unchanged on overflow. Loads and fails with the strongest failure ordering allowed
      /// by `order` (`Release` to `Relaxed`, `AcqRel` to `Acquire`, others unchanged) and
      /// exchanges with `order`.
      #[inline]
      pub fn fetch_checked_add(
        &self,
        value: $kind<B, $raw>,
        order: Ordering,
      ) -> Result<$kind<B, $raw>, $kind<B, $raw>> {
        self.try_update(order, failure_ordering(order), |current| current.checked_add(&value))
      }

      /// Subtracts `value` from the current value if the difference fits in `Bits` bits.
      ///
      /// Returns `Ok(previous)` if the update succeeded, or `Err(current)` leaving the stored
      /// value unchanged on overflow. Loads and fails with the strongest failure ordering allowed
      /// by `order` (`Release` to `Relaxed`, `AcqRel` to `Acquire`, others unchanged) and
      /// exchanges with `order`.
      #[inline]
      pub fn fetch_checked_sub(
        &self,
        value: $kind<B, $raw>,
        order: Ordering,
      ) -> Result<$kind<B, $raw>, $kind<B, $raw>> {
        self.try_update(order, failure_ordering(order), |current| current.checked_sub(&value))
      }

      /// Adds `value` to the current value, saturating at the bounds of `Bits` bits, and returns
      /// the previous value.
      ///
      /// Always writes via compare-and-swap (loading and failing with [`Ordering::Relaxed`] and
      /// succeeding with `order`), even when already at a bound, so that it orders as one
      /// read-modify-write.
      #[inline]
      pub fn fetch_saturating_add(&self, value: $kind<B, $raw>, order: Ordering) -> $kind<B, $raw> {
        self.update(order, Ordering::Relaxed, |current| current.saturating_add(&value))
      }

      /// Subtracts `value` from the current value, saturating at the bounds of `Bits` bits, and
      /// returns the previous value.
      ///
      /// Always writes via compare-and-swap (loading and failing with [`Ordering::Relaxed`] and
      /// succeeding with `order`), even when already at a bound, so that it orders as one
      /// read-modify-write.
      #[inline]
      pub fn fetch_saturating_sub(&self, value: $kind<B, $raw>, order: Ordering) -> $kind<B, $raw> {
        self.update(order, Ordering::Relaxed, |current| current.saturating_sub(&value))
      }
    }
  };
  (@bits [$($gate:tt)*] $raw:ident => $cell:ty, always_lock_free: $always:expr) => {
    #[cfg($($gate)*)]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<B: FitsBits<$raw> + AtLeastOneBit> AtomicCell for FixedBits<B, $raw> {
      type Cell = $cell;

      #[inline(always)]
      fn into_raw(self, _: Token) -> $raw {
        self.into_uint().repr
      }

      #[inline(always)]
      fn from_raw(raw: $raw, _: Token) -> Self {
        Self::from_uint(Uint::wrap(raw))
      }
    }

    #[cfg($($gate)*)]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<B: FitsBits<$raw> + AtLeastOneBit> AtomicValue for FixedBits<B, $raw> {}

    // As for the integers, a test build under loom makes its cells with `From`.
    #[cfg(all($($gate)*, not(all(test, loom))))]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<B: FitsBits<$raw> + AtLeastOneBit> Atomic<FixedBits<B, $raw>> {
      /// Creates a new atomic set of flags holding `value`.
      #[must_use]
      #[inline]
      pub const fn new(value: FixedBits<B, $raw>) -> Self {
        Self {
          cell: <$cell>::new(value.as_uint().repr),
          value: core::marker::PhantomData,
        }
      }

      /// Consumes the atomic and returns the contained value.
      #[must_use]
      #[inline]
      pub const fn into_inner(self) -> FixedBits<B, $raw> {
        let Self { cell, value: _ } = self;
        FixedBits::from_uint(Uint::wrap(cell.into_inner()))
      }

      /// Returns a mutable pointer to the underlying value.
      ///
      /// `Atomic<T>` has the size and the bit patterns of `T`, and the alignment of the cell,
      /// which is its size: on some 32-bit targets that is more than `T`'s. `as_ptr` returns a
      /// `*mut T`, which is always aligned for `T`; a `*mut T` need not be aligned for
      /// `Atomic<T>`.
      ///
      /// The pointer is valid for reading or writing a value of this type when no concurrent
      /// atomic access occurs. Reading or writing through it non-atomically while other threads
      /// access the atomic is a data race.
      ///
      /// Where [`is_lock_free`](Self::is_lock_free) is `false`, karat's operations exclude one
      /// another by a lock that no access through the pointer takes, so even an atomic access
      /// through it, from C for example, does not exclude them.
      #[must_use]
      #[inline]
      pub const fn as_ptr(&self) -> *mut FixedBits<B, $raw> {
        self.cell.as_ptr().cast()
      }
    }

    #[cfg($($gate)*)]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<B: FitsBits<$raw> + AtLeastOneBit> Atomic<FixedBits<B, $raw>> {
      /// Returns `true` if operations on this atomic type are always lock-free on this target.
      ///
      /// Always `true` for core's cells, and `portable-atomic`'s answer for its own.
      #[must_use]
      #[inline]
      pub const fn is_always_lock_free() -> bool {
        $always
      }

      /// Bitwise "and" with the current value, returning the previous value.
      ///
      /// Runs the cell's own `fetch_and` at every width.
      #[inline]
      pub fn fetch_and(&self, value: FixedBits<B, $raw>, order: Ordering) -> FixedBits<B, $raw> {
        FixedBits::from_uint(Uint::wrap(self.cell.fetch_and(value.into_uint().repr, order)))
      }

      /// Bitwise "or" with the current value, returning the previous value.
      ///
      /// Runs the cell's own `fetch_or` at every width.
      #[inline]
      pub fn fetch_or(&self, value: FixedBits<B, $raw>, order: Ordering) -> FixedBits<B, $raw> {
        FixedBits::from_uint(Uint::wrap(self.cell.fetch_or(value.into_uint().repr, order)))
      }

      /// Bitwise "xor" with the current value, returning the previous value.
      ///
      /// Runs the cell's own `fetch_xor` at every width.
      #[inline]
      pub fn fetch_xor(&self, value: FixedBits<B, $raw>, order: Ordering) -> FixedBits<B, $raw> {
        FixedBits::from_uint(Uint::wrap(self.cell.fetch_xor(value.into_uint().repr, order)))
      }

      /// Bitwise "nand" with the current value (`!(current & value)` within `Bits` bits),
      /// returning the previous value.
      ///
      /// Runs the cell's own `fetch_nand` at a full width; at a partial width it runs a
      /// compare-and-swap loop loading and failing with [`Ordering::Relaxed`] and succeeding with
      /// `order`.
      #[inline]
      pub fn fetch_nand(&self, value: FixedBits<B, $raw>, order: Ordering) -> FixedBits<B, $raw> {
        if FixedBits::<B, $raw>::BITS == $raw::BITS {
          FixedBits::from_uint(Uint::wrap(self.cell.fetch_nand(value.into_uint().repr, order)))
        } else {
          self.update(order, Ordering::Relaxed, |current| !(current & value))
        }
      }

      /// The storage with the bit at `index` set and every other bit clear.
      #[inline]
      #[track_caller]
      fn mask(index: u32) -> $raw {
        let mut bits = FixedBits::<B, $raw>::ZERO;
        bits.set_bit(index, true);
        bits.into_uint().repr
      }

      /// Sets the bit at `index`, returning its previous value.
      ///
      /// Runs the cell's own `fetch_or` at every width.
      ///
      /// # Panics
      ///
      /// Panics if `index >= Bits`, reporting the caller, before it touches the cell.
      #[inline]
      #[track_caller]
      pub fn bit_set(&self, index: u32, order: Ordering) -> bool {
        let mask = Self::mask(index);
        self.cell.fetch_or(mask, order) & mask != 0
      }

      /// Clears the bit at `index`, returning its previous value.
      ///
      /// Runs the cell's own `fetch_and` at every width.
      ///
      /// # Panics
      ///
      /// Panics if `index >= Bits`, reporting the caller, before it touches the cell.
      #[inline]
      #[track_caller]
      pub fn bit_clear(&self, index: u32, order: Ordering) -> bool {
        let mask = Self::mask(index);
        // The bits of `!mask` above `Bits` are ones, over zeros in the cell.
        self.cell.fetch_and(!mask, order) & mask != 0
      }

      /// Inverts the bit at `index`, returning its previous value.
      ///
      /// Runs the cell's own `fetch_xor` at every width.
      ///
      /// # Panics
      ///
      /// Panics if `index >= Bits`, reporting the caller, before it touches the cell.
      #[inline]
      #[track_caller]
      pub fn bit_toggle(&self, index: u32, order: Ordering) -> bool {
        let mask = Self::mask(index);
        self.cell.fetch_xor(mask, order) & mask != 0
      }
    }
  };
}

atomic_integers! {
  [target_has_atomic = "8"] u8 => cells::AtomicU8, i8 => cells::AtomicI8,
    always_lock_free: true;
  [target_has_atomic = "16"] u16 => cells::AtomicU16, i16 => cells::AtomicI16,
    always_lock_free: true;
  [target_has_atomic = "32"] u32 => cells::AtomicU32, i32 => cells::AtomicI32,
    always_lock_free: true;
  [target_has_atomic = "64"] u64 => cells::AtomicU64, i64 => cells::AtomicI64,
    always_lock_free: true;
  [all(feature = "portable-atomic", target_has_atomic = "ptr")]
    u128 => portable_atomic::AtomicU128, i128 => portable_atomic::AtomicI128,
    always_lock_free: portable_atomic::AtomicU128::is_always_lock_free();
}

portable_rows!(atomic_integers);
