//! Exact finite decimal numbers whose scale is carried at run time.

use core::marker::PhantomData;

use typenum::U0;

pub use error::DynamicDecimalError;
pub use traits::{ConstVariableScale, VariableScale};

use crate::{
  int,
  layout::{DigitCount, Layout, LayoutDigits},
};

mod error;
mod traits;

/// An exact finite decimal number `coefficient * 10^(-scale)` with a compile-time digit capacity
/// `Digits` and a run-time signed `i32` scale.
///
/// `Digits` is a canonical nonzero [`typenum`] unsigned integer counting the maximum number of
/// decimal digits in the unscaled coefficient, including trailing zeros. With `M = 10^Digits - 1`,
/// a signed `Repr` holds coefficients in `-M..=M` and an unsigned `Repr` holds coefficients in
/// `0..=M`. Zero keeps its scale and has no sign.
///
/// `Repr` defaults to `<Digits as DigitCount>::Signed`, the smallest signed integer storage for
/// `Digits` digits (up to `U307`). Valid storages include native integers (`i8` through `i128` and
/// `u8` through `u128`).
///
/// ```
/// use karat::{DynamicDecimal, DynamicDecimalError, typenum::U18};
///
/// type Price = DynamicDecimal<U18>;
///
/// const TICK: Price = match Price::from_parts(25, 2) {
///   Ok(value) => value,
///   Err(_) => panic!("valid coefficient"),
/// };
///
/// assert_eq!(TICK.into_parts(), (25, 2));
/// assert_eq!(TICK.scale(), 2);
/// assert!(TICK.is_positive());
/// assert_eq!(Price::from_parts(1_000_000_000_000_000_000, 0), Err(DynamicDecimalError::OutOfRange));
/// ```
///
/// Invalid type arguments and direct field construction are rejected at compile time:
///
/// ```compile_fail
/// use karat::{DynamicDecimal, typenum::U0};
///
/// let _ = DynamicDecimal::<U0, i64>::ZERO;
/// ```
///
/// ```compile_fail
/// use karat::{
///   DynamicDecimal,
///   typenum::{B0, B1, UInt, UTerm},
/// };
///
/// type NonCanonicalOne = UInt<UInt<UTerm, B0>, B1>;
/// let _ = DynamicDecimal::<NonCanonicalOne, i64>::ZERO;
/// ```
///
/// ```compile_fail
/// use core::marker::PhantomData;
/// use karat::{DynamicDecimal, typenum::U18};
///
/// let _ = DynamicDecimal::<U18, i64> {
///   coefficient: 0,
///   scale: 0,
///   digits: PhantomData,
/// };
/// ```
#[repr(C)]
pub struct DynamicDecimal<Digits = typenum::U38, Repr = <Digits as DigitCount>::Signed> {
  coefficient: Repr,
  scale: i32,
  digits: PhantomData<Digits>,
}

impl<D, R> DynamicDecimal<D, R> {
  /// Constructs a value from parts whose capacity and sign invariants have already been proved.
  #[inline]
  const fn from_valid_parts(coefficient: R, scale: i32) -> Self {
    Self {
      coefficient,
      scale,
      digits: PhantomData,
    }
  }

  /// Borrows the unscaled integer coefficient.
  #[must_use]
  #[inline]
  pub const fn as_repr(&self) -> &R {
    &self.coefficient
  }

  /// Borrows the unscaled integer coefficient and copies the scale.
  #[must_use]
  #[inline]
  pub const fn as_parts(&self) -> (&R, i32) {
    (&self.coefficient, self.scale)
  }

  /// Returns the signed decimal scale `s`, where the value is `coefficient * 10^(-s)`.
  #[must_use]
  #[inline]
  pub const fn scale(&self) -> i32 {
    self.scale
  }
}

impl<D, R> Clone for DynamicDecimal<D, R>
where
  R: Clone,
{
  #[inline]
  fn clone(&self) -> Self {
    Self {
      coefficient: self.coefficient.clone(),
      scale: self.scale,
      digits: PhantomData,
    }
  }

  #[inline]
  fn clone_from(&mut self, source: &Self) {
    self.coefficient.clone_from(&source.coefficient);
    self.scale = source.scale;
  }
}

impl<D, R> Copy for DynamicDecimal<D, R> where R: Copy {}

/// Validates a widened scale, normalizes zero's sign, checks unsigned sign, and checks the
/// unsigned magnitude against `max_magnitude = 10^DIGITS - 1`.
const fn finish_u128(
  negative: bool,
  magnitude: u128,
  scale: i64,
  signed: bool,
  max_magnitude: u128,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  if scale < i32::MIN as i64 || scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  let negative = if magnitude == 0 { false } else { negative };
  if negative && !signed {
    return Err(DynamicDecimalError::Negative);
  }
  if magnitude > max_magnitude {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok((negative, magnitude, scale as i32))
}

macro_rules! native_dynamic {
  ($($sign:ident $repr:ident),+ $(,)?) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Maximum number of decimal coefficient digits, including trailing zeros.
      pub const DIGITS: u32 = <(D, U0) as LayoutDigits<$repr>>::DIGITS;

      /// Whether negative numbers are representable in this storage.
      pub const SIGNED: bool = native_dynamic!(@is_signed $sign);

      /// Largest representable coefficient magnitude, `10^DIGITS - 1`.
      const MAX_MAG: u128 = int::u128::max_magnitude(Self::DIGITS);

      /// Inline zero at scale zero.
      pub const ZERO: Self = Self::from_valid_parts(0, 0);

      /// Inline one at scale zero.
      pub const ONE: Self = Self::from_valid_parts(1, 0);

      /// Returns `0` at scale `0`.
      #[must_use]
      #[inline]
      pub const fn zero() -> Self {
        Self::ZERO
      }

      /// Returns `1` at scale `0`.
      #[must_use]
      #[inline]
      pub const fn one() -> Self {
        Self::ONE
      }

      /// Checks that `|coefficient| <= 10^DIGITS - 1` and pairs it with `scale`.
      ///
      /// Zero retains `scale` and has no sign.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] if `|coefficient|` exceeds `10^DIGITS - 1`,
      /// even when `coefficient` fits in the underlying binary storage.
      #[inline]
      pub const fn from_parts(coefficient: $repr, scale: i32) -> Result<Self, DynamicDecimalError> {
        let (negative, magnitude) = native_dynamic!(@load $sign coefficient);
        match finish_u128(negative, magnitude, scale as i64, Self::SIGNED, Self::MAX_MAG) {
          Ok((_, _, checked_scale)) => Ok(Self::from_valid_parts(coefficient, checked_scale)),
          Err(err) => Err(err),
        }
      }

      /// Consumes `self` and returns `(coefficient, scale)`.
      #[must_use]
      #[inline]
      pub const fn into_parts(self) -> ($repr, i32) {
        (self.coefficient, self.scale)
      }

      /// Returns `true` if the value is zero at any scale.
      #[must_use]
      #[inline]
      pub const fn is_zero(&self) -> bool {
        self.coefficient == 0
      }

      /// Returns `true` if the value is strictly less than zero.
      #[must_use]
      #[inline]
      pub const fn is_negative(&self) -> bool {
        native_dynamic!(@is_negative $sign self.coefficient)
      }

      /// Returns `true` if the value is strictly greater than zero.
      #[must_use]
      #[inline]
      pub const fn is_positive(&self) -> bool {
        native_dynamic!(@is_positive $sign self.coefficient)
      }
    }

    impl<D> Default for DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Returns `0` at scale `0`.
      #[inline]
      fn default() -> Self {
        Self::ZERO
      }
    }

    impl<D> traits::sealed::Sealed for DynamicDecimal<D, $repr> where (D, U0): Layout<$repr> {}

    impl<D> VariableScale for DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      const DIGITS: u32 = Self::DIGITS;
      const SIGNED: bool = Self::SIGNED;

      type Repr = $repr;

      #[inline]
      fn zero() -> Self {
        Self::zero()
      }

      #[inline]
      fn one() -> Self {
        Self::one()
      }

      #[inline]
      fn from_parts(coefficient: $repr, scale: i32) -> Result<Self, DynamicDecimalError> {
        Self::from_parts(coefficient, scale)
      }

      #[inline]
      fn as_repr(&self) -> &$repr {
        Self::as_repr(self)
      }

      #[inline]
      fn as_parts(&self) -> (&$repr, i32) {
        Self::as_parts(self)
      }

      #[inline]
      fn into_parts(self) -> ($repr, i32) {
        Self::into_parts(self)
      }

      #[inline]
      fn scale(&self) -> i32 {
        Self::scale(self)
      }

      #[inline]
      fn is_zero(&self) -> bool {
        Self::is_zero(self)
      }

      #[inline]
      fn is_negative(&self) -> bool {
        Self::is_negative(self)
      }

      #[inline]
      fn is_positive(&self) -> bool {
        Self::is_positive(self)
      }
    }

    impl<D> ConstVariableScale for DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      const ZERO: Self = Self::ZERO;
      const ONE: Self = Self::ONE;
    }
  )+};
  (@is_signed signed) => {
    true
  };
  (@is_signed unsigned) => {
    false
  };
  (@load signed $raw:expr) => {
    ($raw < 0, $raw.unsigned_abs() as u128)
  };
  (@load unsigned $raw:expr) => {
    (false, $raw as u128)
  };
  (@is_negative signed $raw:expr) => {
    $raw < 0
  };
  (@is_negative unsigned $raw:expr) => {
    false
  };
  (@is_positive signed $raw:expr) => {
    $raw > 0
  };
  (@is_positive unsigned $raw:expr) => {
    $raw != 0
  };
}

native_dynamic!(
  signed i8,
  signed i16,
  signed i32,
  signed i64,
  signed i128,
  unsigned u8,
  unsigned u16,
  unsigned u32,
  unsigned u64,
  unsigned u128,
);
