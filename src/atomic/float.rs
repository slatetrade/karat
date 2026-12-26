//! Implementations of [`AtomicValue`] and per-storage inherent methods for [`Float`], `f32` and
//! `f64`.

use core::{
  ops::{Add, Sub},
  sync::atomic::Ordering,
};

#[cfg(any(
  target_has_atomic = "8",
  target_has_atomic = "16",
  target_has_atomic = "32",
  target_has_atomic = "64"
))]
use super::cell::cells;
use super::{
  Atomic, AtomicValue,
  sealed::{AtomicCell, RawCell},
};
use crate::{BinaryFloat, Float, FloatLayout, layout::Token};

impl<T: AtomicValue + BinaryFloat> Atomic<T> {
  /// Adds `value` to the current value, returning the previous value.
  ///
  /// Stores the sum as `+` of the type gives it, rounded once to nearest, ties to even; what an
  /// overflow and a NaN give is what `+` gives. Runs a compare-and-swap loop at every width,
  /// loading and failing with [`Ordering::Relaxed`] and succeeding with `order`, which stores also
  /// where the value does not change.
  ///
  /// The formats of [`FiniteOnly`](crate::FiniteOnly) have no `+`, so they do not have this
  /// method. [`update`](Self::update) with a closure adds in another rounding mode.
  #[inline]
  pub fn fetch_add(&self, value: T, order: Ordering) -> T
  where
    T: Add<Output = T>,
  {
    self.update(order, Ordering::Relaxed, |current| current + value)
  }

  /// Subtracts `value` from the current value, returning the previous value.
  ///
  /// Stores the difference as `-` of the type gives it, rounded once to nearest, ties to even;
  /// what an overflow and a NaN give is what `-` gives. Runs a compare-and-swap loop at every
  /// width, loading and failing with [`Ordering::Relaxed`] and succeeding with `order`, which
  /// stores also where the value does not change.
  ///
  /// The formats of [`FiniteOnly`](crate::FiniteOnly) have no `-`, so they do not have this
  /// method. [`update`](Self::update) with a closure subtracts in another rounding mode.
  #[inline]
  pub fn fetch_sub(&self, value: T, order: Ordering) -> T
  where
    T: Sub<Output = T>,
  {
    self.update(order, Ordering::Relaxed, |current| current - value)
  }

  /// Stores the maximum of the current value and `value`, returning the previous value.
  ///
  /// The maximum is that of [`BinaryFloat::max`]: `-0` is below `+0`, a NaN gives way to a number,
  /// and of two NaNs the current one stays, quieted, or the result is the default NaN if one of
  /// them is an unsupported [`X87`](crate::X87) encoding. Runs a compare-and-swap loop at every
  /// width, loading and failing with [`Ordering::Relaxed`] and succeeding with `order`, which
  /// stores also where the value does not change.
  #[inline]
  pub fn fetch_max(&self, value: T, order: Ordering) -> T {
    self.update(order, Ordering::Relaxed, |current| {
      BinaryFloat::max(&current, &value)
    })
  }

  /// Stores the minimum of the current value and `value`, returning the previous value.
  ///
  /// The minimum is that of [`BinaryFloat::min`]: `-0` is below `+0`, a NaN gives way to a number,
  /// and of two NaNs the current one stays, quieted, or the result is the default NaN if one of
  /// them is an unsupported [`X87`](crate::X87) encoding. Runs a compare-and-swap loop at every
  /// width, loading and failing with [`Ordering::Relaxed`] and succeeding with `order`, which
  /// stores also where the value does not change.
  #[inline]
  pub fn fetch_min(&self, value: T, order: Ordering) -> T {
    self.update(order, Ordering::Relaxed, |current| {
      BinaryFloat::min(&current, &value)
    })
  }

  /// Flips the sign of the current value, returning the previous value.
  ///
  /// Runs the cell's own `fetch_xor` on the sign bit, so it changes no other bit, of a NaN either.
  #[inline]
  pub fn fetch_neg(&self, order: Ordering) -> T {
    // The bits of `-0` are the sign bit alone, in every format.
    let sign = T::NEG_ZERO.into_raw(Token::new());
    T::from_raw(self.cell.fetch_xor(sign, order), Token::new())
  }

  /// Clears the sign of the current value, returning the previous value.
  ///
  /// Runs the cell's own `fetch_and` on the sign bit, so it changes no other bit, of a NaN either.
  #[inline]
  pub fn fetch_abs(&self, order: Ordering) -> T {
    // The bits of `-0` are the sign bit alone, in every format.
    let sign = T::NEG_ZERO.into_raw(Token::new());
    T::from_raw(self.cell.fetch_and(!sign, order), Token::new())
  }
}

macro_rules! atomic_floats {
  (@portable $uint:ident $ucell:ident, $int:ident $icell:ident) => {
    atomic_floats! {
      [feature = "portable-atomic"] $uint => portable_atomic::$ucell,
        always_lock_free: portable_atomic::$ucell::is_always_lock_free();
    }
  };
  (@value [$($gate:tt)*] $raw:ident => $cell:ty, always_lock_free: $always:expr) => {
    #[cfg($($gate)*)]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<E, M, C> AtomicCell for Float<E, M, C, $raw>
    where
      (E, M, C): FloatLayout<$raw>,
    {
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
    impl<E, M, C> AtomicValue for Float<E, M, C, $raw> where (E, M, C): FloatLayout<$raw> {}

    // loom's cells have no `const` `new` or `into_inner` and no `as_ptr`: a test build under loom
    // makes its cells with `From`.
    #[cfg(all($($gate)*, not(all(test, loom))))]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<E, M, C> Atomic<Float<E, M, C, $raw>>
    where
      (E, M, C): FloatLayout<$raw>,
    {
      /// Creates a new atomic float holding `value`.
      #[must_use]
      #[inline]
      pub const fn new(value: Float<E, M, C, $raw>) -> Self {
        Self {
          cell: <$cell>::new(value.repr),
          value: core::marker::PhantomData,
        }
      }

      /// Consumes the atomic and returns the contained value.
      #[must_use]
      #[inline]
      pub const fn into_inner(self) -> Float<E, M, C, $raw> {
        let Self { cell, value: _ } = self;
        Float::wrap(cell.into_inner())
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
      pub const fn as_ptr(&self) -> *mut Float<E, M, C, $raw> {
        self.cell.as_ptr().cast()
      }
    }

    #[cfg($($gate)*)]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<E, M, C> Atomic<Float<E, M, C, $raw>>
    where
      (E, M, C): FloatLayout<$raw>,
    {
      /// Returns `true` if operations on this atomic type are always lock-free on this target.
      ///
      /// Always `true` for core's cells, and `portable-atomic`'s answer for its own.
      #[must_use]
      #[inline]
      pub const fn is_always_lock_free() -> bool {
        $always
      }
    }
  };
  (@as_bits [$($gate:tt)*] $raw:ident => $cell:ty) => {
    #[cfg(all($($gate)*, not(all(test, loom))))]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl<E, M, C> Atomic<Float<E, M, C, $raw>>
    where
      (E, M, C): FloatLayout<$raw>,
      <(E, M, C) as crate::BinaryFormat>::Bits: crate::FillsRepr<$raw>,
    {
      /// Returns the cell itself, as an atomic of the float's bits.
      ///
      /// It is there only where the format fills its storage, so that every pattern that a store
      /// through it can leave is an encoding of the format.
      #[must_use]
      #[inline]
      pub const fn as_bits(&self) -> &$cell {
        &self.cell
      }
    }
  };
  ($($gate:tt $raw:ident => $cell:ty, always_lock_free: $always:expr $(, $bits:ident)?;)+) => {$(
    atomic_floats!(@value $gate $raw => $cell, always_lock_free: $always);
    $(atomic_floats!(@$bits $gate $raw => $cell);)?
  )+};
}

atomic_floats! {
  [target_has_atomic = "8"] u8 => cells::AtomicU8, always_lock_free: true, as_bits;
  [target_has_atomic = "16"] u16 => cells::AtomicU16, always_lock_free: true, as_bits;
  [target_has_atomic = "32"] u32 => cells::AtomicU32, always_lock_free: true, as_bits;
  [target_has_atomic = "64"] u64 => cells::AtomicU64, always_lock_free: true, as_bits;
  [all(feature = "portable-atomic", target_has_atomic = "ptr")] u128 => portable_atomic::AtomicU128,
    always_lock_free: portable_atomic::AtomicU128::is_always_lock_free();
}

portable_rows!(atomic_floats);

macro_rules! atomic_native_floats {
  (@portable u32 $cell:ident, $($signed:tt)*) => {
    atomic_native_floats! {
      [feature = "portable-atomic"] f32, u32 => portable_atomic::$cell,
        always_lock_free: portable_atomic::$cell::is_always_lock_free();
    }
  };
  (@portable u64 $cell:ident, $($signed:tt)*) => {
    atomic_native_floats! {
      [feature = "portable-atomic"] f64, u64 => portable_atomic::$cell,
        always_lock_free: portable_atomic::$cell::is_always_lock_free();
    }
  };
  (@portable $($row:tt)*) => {};
  (@value [$($gate:tt)*] $float:ident, $raw:ident => $cell:ty, always_lock_free: $always:expr) => {
    #[cfg($($gate)*)]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl AtomicCell for $float {
      type Cell = $cell;

      #[inline(always)]
      fn into_raw(self, _: Token) -> $raw {
        self.to_bits()
      }

      #[inline(always)]
      fn from_raw(raw: $raw, _: Token) -> Self {
        $float::from_bits(raw)
      }
    }

    #[cfg($($gate)*)]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl AtomicValue for $float {}

    // loom's cells have no `const` `new` or `into_inner` and no `as_ptr`: a test build under loom
    // makes its cells with `From`.
    #[cfg(all($($gate)*, not(all(test, loom))))]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl Atomic<$float> {
      /// Creates a new atomic float holding `value`.
      #[must_use]
      #[inline]
      pub const fn new(value: $float) -> Self {
        Self {
          cell: <$cell>::new(value.to_bits()),
          value: core::marker::PhantomData,
        }
      }

      /// Consumes the atomic and returns the contained value.
      #[must_use]
      #[inline]
      pub const fn into_inner(self) -> $float {
        let Self { cell, value: _ } = self;
        $float::from_bits(cell.into_inner())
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
      pub const fn as_ptr(&self) -> *mut $float {
        self.cell.as_ptr().cast()
      }
    }

    #[cfg($($gate)*)]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl Atomic<$float> {
      /// Returns `true` if operations on this atomic type are always lock-free on this target.
      ///
      /// Always `true` for core's cells, and `portable-atomic`'s answer for its own.
      #[must_use]
      #[inline]
      pub const fn is_always_lock_free() -> bool {
        $always
      }
    }
  };
  (@as_bits [$($gate:tt)*] $float:ident => $cell:ty) => {
    #[cfg(all($($gate)*, not(all(test, loom))))]
    #[cfg_attr(docsrs, doc(cfg($($gate)*)))]
    impl Atomic<$float> {
      /// Returns the cell itself, as an atomic of the float's bits.
      #[must_use]
      #[inline]
      pub const fn as_bits(&self) -> &$cell {
        &self.cell
      }
    }
  };
  ($($gate:tt $float:ident, $raw:ident => $cell:ty, always_lock_free: $always:expr $(, $bits:ident)?;)+) => {$(
    atomic_native_floats!(@value $gate $float, $raw => $cell, always_lock_free: $always);
    $(atomic_native_floats!(@$bits $gate $float => $cell);)?
  )+};
}

atomic_native_floats! {
  [target_has_atomic = "32"] f32, u32 => cells::AtomicU32, always_lock_free: true, as_bits;
  [target_has_atomic = "64"] f64, u64 => cells::AtomicU64, always_lock_free: true, as_bits;
}

portable_rows!(atomic_native_floats);
