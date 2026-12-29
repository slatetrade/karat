//! Inline storage rows (`i8..=i128`, `u8..=u128`, full `u32` and `u64` limb arrays) and shared
//! borrowed-input `load`, `finish`, and `pack` kernels for [`DynamicDecimal`].

use core::{borrow::Borrow, cmp::Ordering, num::NonZeroU32};

use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use super::{
  ConstVariableScale, DecimalLimits, DynamicDecimal, DynamicDecimalError, VariableScale,
  rows::dynamic_rows, traits::sealed,
};
use crate::{
  BinaryFloat, Decimal, Int, RoundingMode, Scaled, Uint, int,
  integer::DecimalInteger,
  layout::{Layout, LayoutDigits, Storage},
  width::{Canonical, FillsRepr},
};

/// Packs `N` little-endian `u32` limbs (with `N <= 4`) into a `u128` using shifts strictly below
/// 128.
#[inline]
const fn pack_u32_le<const N: usize>(limbs: &[u32; N]) -> u128 {
  let mut raw = 0_u128;
  let mut i = 0;
  while i < N {
    raw |= (limbs[i] as u128) << (32 * i);
    i += 1;
  }
  raw
}

/// Packs `N` little-endian `u64` limbs (with `N <= 2`) into a `u128` using shifts strictly below
/// 128.
#[inline]
const fn pack_u64_le<const N: usize>(limbs: &[u64; N]) -> u128 {
  let mut raw = 0_u128;
  let mut i = 0;
  while i < N {
    raw |= (limbs[i] as u128) << (64 * i);
    i += 1;
  }
  raw
}

/// Loads `(negative, magnitude)` from a signed full-width `u32` limb array of at most 128 bits.
#[inline]
pub(super) const fn load_signed_u32_small<const N: usize>(
  limbs: &[u32; N],
  bits: u32,
) -> (bool, u128) {
  let raw = pack_u32_le(limbs);
  if (limbs[N - 1] as i32) < 0 {
    // Avoid shifting by 128 when the full 128-bit width is active.
    let mask = if bits == 128 {
      u128::MAX
    } else {
      (1_u128 << bits) - 1
    };
    (true, (!raw).wrapping_add(1) & mask)
  } else {
    (false, raw)
  }
}

/// Loads `(false, magnitude)` from an unsigned full-width `u32` limb array of at most 128 bits.
#[inline]
pub(super) const fn load_unsigned_u32_small<const N: usize>(limbs: &[u32; N]) -> (bool, u128) {
  (false, pack_u32_le(limbs))
}

/// Loads `(negative, magnitude)` from a signed full-width `u64` limb array of at most 128 bits.
#[inline]
pub(super) const fn load_signed_u64_small<const N: usize>(
  limbs: &[u64; N],
  bits: u32,
) -> (bool, u128) {
  let raw = pack_u64_le(limbs);
  if (limbs[N - 1] as i64) < 0 {
    let mask = if bits == 128 {
      u128::MAX
    } else {
      (1_u128 << bits) - 1
    };
    (true, (!raw).wrapping_add(1) & mask)
  } else {
    (false, raw)
  }
}

/// Loads `(false, magnitude)` from an unsigned full-width `u64` limb array of at most 128 bits.
#[inline]
pub(super) const fn load_unsigned_u64_small<const N: usize>(limbs: &[u64; N]) -> (bool, u128) {
  (false, pack_u64_le(limbs))
}

/// Validates a widened scale, clears negative zero, checks unsigned sign, and checks the `u128`
/// magnitude against `max_magnitude = 10^DIGITS - 1`.
#[inline]
pub(super) const fn finish_u128(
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

/// Validates a widened scale, clears negative zero, checks unsigned sign, and checks a borrowed
/// `u32` limb magnitude against `max_magnitude = 10^DIGITS - 1`.
#[inline]
pub(super) const fn finish_b32<const N: usize>(
  negative: bool,
  magnitude: &[u32; N],
  scale: i64,
  signed: bool,
  max_magnitude: &[u32; N],
) -> Result<(bool, i32), DynamicDecimalError> {
  if scale < i32::MIN as i64 || scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  let negative = if int::unsigned::b32::is_zero(magnitude) {
    false
  } else {
    negative
  };
  if negative && !signed {
    return Err(DynamicDecimalError::Negative);
  }
  if !int::unsigned::b32::le(magnitude, max_magnitude) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok((negative, scale as i32))
}

/// Validates a widened scale, clears negative zero, checks unsigned sign, and checks a borrowed
/// `u64` limb magnitude against `max_magnitude = 10^DIGITS - 1`.
#[inline]
pub(super) const fn finish_b64<const N: usize>(
  negative: bool,
  magnitude: &[u64; N],
  scale: i64,
  signed: bool,
  max_magnitude: &[u64; N],
) -> Result<(bool, i32), DynamicDecimalError> {
  if scale < i32::MIN as i64 || scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  let negative = if int::unsigned::b64::is_zero(magnitude) {
    false
  } else {
    negative
  };
  if negative && !signed {
    return Err(DynamicDecimalError::Negative);
  }
  if !int::unsigned::b64::le(magnitude, max_magnitude) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok((negative, scale as i32))
}

/// Validates a signed wide `u32` limb array against `max_magnitude`, lending non-negative limbs
/// without copying and taking `unsigned_abs` only for negative values.
#[inline]
pub(super) const fn validate_signed_b32<const N: usize>(
  limbs: &[u32; N],
  scale: i32,
  max_magnitude: &[u32; N],
) -> Result<i32, DynamicDecimalError> {
  if int::signed::b32::is_negative(limbs) {
    let mag = int::signed::b32::unsigned_abs(limbs);
    match finish_b32(true, &mag, scale as i64, true, max_magnitude) {
      Ok((_, checked_scale)) => Ok(checked_scale),
      Err(err) => Err(err),
    }
  } else {
    match finish_b32(false, limbs, scale as i64, true, max_magnitude) {
      Ok((_, checked_scale)) => Ok(checked_scale),
      Err(err) => Err(err),
    }
  }
}

/// Validates an unsigned wide `u32` limb array against `max_magnitude` by borrowing its limbs.
#[inline]
pub(super) const fn validate_unsigned_b32<const N: usize>(
  limbs: &[u32; N],
  scale: i32,
  max_magnitude: &[u32; N],
) -> Result<i32, DynamicDecimalError> {
  match finish_b32(false, limbs, scale as i64, false, max_magnitude) {
    Ok((_, checked_scale)) => Ok(checked_scale),
    Err(err) => Err(err),
  }
}

/// Validates a signed wide `u64` limb array against `max_magnitude`, lending non-negative limbs
/// without copying and taking `unsigned_abs` only for negative values.
#[inline]
pub(super) const fn validate_signed_b64<const N: usize>(
  limbs: &[u64; N],
  scale: i32,
  max_magnitude: &[u64; N],
) -> Result<i32, DynamicDecimalError> {
  if int::signed::b64::is_negative(limbs) {
    let mag = int::signed::b64::unsigned_abs(limbs);
    match finish_b64(true, &mag, scale as i64, true, max_magnitude) {
      Ok((_, checked_scale)) => Ok(checked_scale),
      Err(err) => Err(err),
    }
  } else {
    match finish_b64(false, limbs, scale as i64, true, max_magnitude) {
      Ok((_, checked_scale)) => Ok(checked_scale),
      Err(err) => Err(err),
    }
  }
}

/// Validates an unsigned wide `u64` limb array against `max_magnitude` by borrowing its limbs.
#[inline]
pub(super) const fn validate_unsigned_b64<const N: usize>(
  limbs: &[u64; N],
  scale: i32,
  max_magnitude: &[u64; N],
) -> Result<i32, DynamicDecimalError> {
  match finish_b64(false, limbs, scale as i64, false, max_magnitude) {
    Ok((_, checked_scale)) => Ok(checked_scale),
    Err(err) => Err(err),
  }
}

/// Packs a validated `(negative, magnitude)` into `N` little-endian `u32` limbs (`N <= 4`),
/// applying full-width two's complement when `negative` is `true`.
#[inline]
pub(super) const fn pack_u32_small<const N: usize>(negative: bool, magnitude: u128) -> [u32; N] {
  let bits = if negative {
    magnitude.wrapping_neg()
  } else {
    magnitude
  };
  let mut limbs = [0_u32; N];
  let mut i = 0;
  while i < N {
    limbs[i] = (bits >> (32 * i)) as u32;
    i += 1;
  }
  limbs
}

/// Packs a validated `(negative, magnitude)` into `N` little-endian `u64` limbs (`N <= 2`),
/// applying full-width two's complement when `negative` is `true`.
#[inline]
pub(super) const fn pack_u64_small<const N: usize>(negative: bool, magnitude: u128) -> [u64; N] {
  let bits = if negative {
    magnitude.wrapping_neg()
  } else {
    magnitude
  };
  let mut limbs = [0_u64; N];
  let mut i = 0;
  while i < N {
    limbs[i] = (bits >> (64 * i)) as u64;
    i += 1;
  }
  limbs
}

/// Packs a validated `(negative, magnitude)` into `N` little-endian `u32` limbs, applying
/// full-width two's complement when `negative` is `true`.
#[inline]
pub(super) const fn pack_b32<const N: usize>(negative: bool, magnitude: &[u32; N]) -> [u32; N] {
  if negative {
    int::signed::b32::neg(magnitude)
  } else {
    *magnitude
  }
}

/// Packs a validated `(negative, magnitude)` into `N` little-endian `u64` limbs, applying
/// full-width two's complement when `negative` is `true`.
#[inline]
pub(super) const fn pack_b64<const N: usize>(negative: bool, magnitude: &[u64; N]) -> [u64; N] {
  if negative {
    int::signed::b64::neg(magnitude)
  } else {
    *magnitude
  }
}

/// Returns the little-endian `u32` limb encoding of `1`.
#[inline]
pub(super) const fn unit_u32<const N: usize>() -> [u32; N] {
  let mut limbs = [0_u32; N];
  limbs[0] = 1;
  limbs
}

/// Returns the little-endian `u64` limb encoding of `1`.
#[inline]
pub(super) const fn unit_u64<const N: usize>() -> [u64; N] {
  let mut limbs = [0_u64; N];
  limbs[0] = 1;
  limbs
}

macro_rules! impl_native_dynamic {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Maximum number of decimal coefficient digits, including trailing zeros.
      pub const DIGITS: u32 = <(D, U0) as LayoutDigits<$repr>>::DIGITS;

      /// Whether negative numbers are representable in this storage.
      pub const SIGNED: bool = impl_native_dynamic!(@is_signed $sign);

      /// Largest representable coefficient magnitude, `10^DIGITS - 1`.
      pub(super) const MAX_MAG: u128 = int::u128::max_magnitude(Self::DIGITS);

      /// Inline zero at scale zero.
      pub const ZERO: Self = Self::from_valid_parts(impl_native_dynamic!(@pack $sign $repr, false, 0), 0);

      /// Inline one at scale zero.
      pub const ONE: Self = Self::from_valid_parts(impl_native_dynamic!(@pack $sign $repr, false, 1), 0);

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
        let (negative, magnitude) = impl_native_dynamic!(@load $sign coefficient);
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
        impl_native_dynamic!(@is_negative $sign self.coefficient)
      }

      /// Returns `true` if the value is strictly greater than zero.
      #[must_use]
      #[inline]
      pub const fn is_positive(&self) -> bool {
        impl_native_dynamic!(@is_positive $sign self.coefficient)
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

    impl<D> sealed::Sealed for DynamicDecimal<D, $repr> where (D, U0): Layout<$repr> {}

    #[cfg(feature = "postgres-types")]
    impl<D> sealed::FixedRow for DynamicDecimal<D, $repr> where (D, U0): Layout<$repr> {}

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
      fn parse(text: &str) -> Result<Self, DynamicDecimalError> {
        Self::parse(text)
      }

      #[inline]
      fn parse_with_limits(text: &str, limits: DecimalLimits) -> Result<Self, DynamicDecimalError> {
        Self::parse_with_limits(text, limits)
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

      #[inline]
      fn is_integer(&self) -> bool {
        Self::is_integer(self)
      }

      #[inline]
      fn coefficient_digits(&self) -> u32 {
        Self::coefficient_digits(self)
      }

      #[inline]
      fn significant_digits(&self) -> u32 {
        Self::significant_digits(self)
      }

      #[inline]
      fn normalize(&self) -> Self {
        Self::normalize(self)
      }

      #[inline]
      fn compare(&self, rhs: &Self) -> Ordering {
        Self::compare(self, rhs)
      }

      #[inline]
      fn min_ref<'a>(&'a self, rhs: &'a Self) -> &'a Self {
        Self::min_ref(self, rhs)
      }

      #[inline]
      fn max_ref<'a>(&'a self, rhs: &'a Self) -> &'a Self {
        Self::max_ref(self, rhs)
      }

      #[inline]
      fn rescale_exact(&self, scale: i32) -> Result<Self, DynamicDecimalError> {
        Self::rescale_exact(self, scale)
      }

      #[inline]
      fn rescale(&self, scale: i32, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
        Self::rescale(self, scale, mode)
      }

      #[inline]
      fn round_integer(&self, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
        Self::round_integer(self, mode)
      }

      #[inline]
      fn round_dp(&self, places: u32, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
        Self::round_dp(self, places, mode)
      }

      #[inline]
      fn round_significant(
        &self,
        digits: NonZeroU32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        Self::round_significant(self, digits, mode)
      }

      #[inline]
      fn try_add(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
        Self::try_add(self, rhs)
      }

      #[inline]
      fn checked_add(&self, rhs: &Self) -> Option<Self> {
        Self::checked_add(self, rhs)
      }

      #[inline]
      fn try_sub(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
        Self::try_sub(self, rhs)
      }

      #[inline]
      fn checked_sub(&self, rhs: &Self) -> Option<Self> {
        Self::checked_sub(self, rhs)
      }

      #[inline]
      fn try_neg(&self) -> Result<Self, DynamicDecimalError> {
        Self::try_neg(self)
      }

      #[inline]
      fn checked_neg(&self) -> Option<Self> {
        Self::checked_neg(self)
      }

      #[inline]
      fn abs(&self) -> Self {
        Self::abs(self)
      }

      #[inline]
      fn try_sum<I: IntoIterator>(iter: I) -> Result<Self, DynamicDecimalError>
      where
        I::Item: Borrow<Self>,
      {
        Self::try_sum(iter)
      }

      #[inline]
      fn checked_sum<I: IntoIterator>(iter: I) -> Option<Self>
      where
        I::Item: Borrow<Self>,
      {
        Self::checked_sum(iter)
      }

      #[inline]
      fn try_mul(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
        Self::try_mul(self, rhs)
      }

      #[inline]
      fn checked_mul(&self, rhs: &Self) -> Option<Self> {
        Self::checked_mul(self, rhs)
      }

      #[inline]
      fn mul_round(
        &self,
        rhs: &Self,
        scale: i32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        Self::mul_round(self, rhs, scale, mode)
      }

      #[inline]
      fn try_pow(&self, exponent: u32) -> Result<Self, DynamicDecimalError> {
        Self::try_pow(self, exponent)
      }

      #[inline]
      fn checked_pow(&self, exponent: u32) -> Option<Self> {
        Self::checked_pow(self, exponent)
      }

      #[inline]
      fn div_round(
        &self,
        rhs: &Self,
        scale: i32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        Self::div_round(self, rhs, scale, mode)
      }

      #[inline]
      fn checked_div(&self, rhs: &Self, scale: i32, mode: RoundingMode) -> Option<Self> {
        Self::checked_div(self, rhs, scale, mode)
      }

      #[inline]
      fn div_exact_at(&self, rhs: &Self, scale: i32) -> Result<Self, DynamicDecimalError> {
        Self::div_exact_at(self, rhs, scale)
      }

      #[inline]
      fn div_exact(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
        Self::div_exact(self, rhs)
      }

      #[inline]
      fn checked_div_exact(&self, rhs: &Self) -> Option<Self> {
        Self::checked_div_exact(self, rhs)
      }

      #[inline]
      fn div_significant(
        &self,
        rhs: &Self,
        digits: NonZeroU32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        Self::div_significant(self, rhs, digits, mode)
      }

      #[inline]
      fn try_rem(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
        Self::try_rem(self, rhs)
      }

      #[inline]
      fn checked_rem(&self, rhs: &Self) -> Option<Self> {
        Self::checked_rem(self, rhs)
      }

      #[inline]
      fn quantize(&self, step: &Self, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
        Self::quantize(self, step, mode)
      }

      #[inline]
      fn is_multiple_of(&self, step: &Self) -> bool {
        Self::is_multiple_of(self, step)
      }

      #[inline]
      fn from_words_le(
        negative: bool,
        magnitude: &[u64],
        scale: i32,
      ) -> Result<Self, DynamicDecimalError> {
        Self::from_words_le(negative, magnitude, scale)
      }

      #[inline]
      fn magnitude_len(&self) -> usize {
        Self::magnitude_len(self)
      }

      #[inline]
      fn copy_magnitude_to(&self, words: &mut [u64]) -> Result<usize, DynamicDecimalError> {
        Self::copy_magnitude_to(self, words)
      }

      #[inline]
      fn to_precision<U: VariableScale>(&self) -> Result<U, DynamicDecimalError> {
        Self::to_precision(self)
      }

      #[inline]
      fn from_decimal<I, F, S>(x: &Decimal<I, F, S>) -> Result<Self, DynamicDecimalError>
      where
        S: Storage,
        (I, F): Layout<S>,
      {
        Self::from_decimal(x)
      }

      #[inline]
      fn to_decimal<I, F, S>(&self) -> Result<Decimal<I, F, S>, DynamicDecimalError>
      where
        S: Storage,
        (I, F): Layout<S>,
      {
        Self::to_decimal(self)
      }

      #[inline]
      fn from_scaled<I, F, S>(x: &Scaled<Decimal<I, F, S>>) -> Result<Self, DynamicDecimalError>
      where
        S: Storage,
        (I, F): Layout<S>,
      {
        Self::from_scaled(x)
      }

      #[inline]
      fn to_scaled<I, F, S>(&self) -> Result<Scaled<Decimal<I, F, S>>, DynamicDecimalError>
      where
        S: Storage,
        (I, F): Layout<S>,
      {
        Self::to_scaled(self)
      }

      #[inline]
      fn from_integer<U: DecimalInteger>(x: &U) -> Result<Self, DynamicDecimalError> {
        Self::from_integer(x)
      }

      #[inline]
      fn to_integer<U: DecimalInteger>(&self) -> Result<U, DynamicDecimalError> {
        Self::to_integer(self)
      }

      #[inline]
      fn from_float_exact<B: BinaryFloat>(x: B) -> Result<Self, DynamicDecimalError> {
        Self::from_float_exact(x)
      }

      #[inline]
      fn from_float_shortest<B: BinaryFloat>(x: B) -> Result<Self, DynamicDecimalError> {
        Self::from_float_shortest(x)
      }

      #[inline]
      fn round_from_float<B: BinaryFloat>(
        x: B,
        scale: i32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        Self::round_from_float(x, scale, mode)
      }

      #[inline]
      fn from_f64_exact(x: f64) -> Result<Self, DynamicDecimalError> {
        Self::from_f64_exact(x)
      }

      #[inline]
      fn from_f64_shortest(x: f64) -> Result<Self, DynamicDecimalError> {
        Self::from_f64_shortest(x)
      }

      #[inline]
      fn round_from_f64(
        x: f64,
        scale: i32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        Self::round_from_f64(x, scale, mode)
      }

      #[inline]
      fn to_float_exact<B: BinaryFloat>(&self) -> Result<B, DynamicDecimalError> {
        Self::to_float_exact(self)
      }

      #[inline]
      fn to_float_shortest<B: BinaryFloat>(&self) -> Result<B, DynamicDecimalError> {
        Self::to_float_shortest(self)
      }

      #[inline]
      fn round_to_float<B: BinaryFloat>(
        &self,
        mode: RoundingMode,
      ) -> Result<B, DynamicDecimalError> {
        Self::round_to_float(self, mode)
      }

      #[inline]
      fn to_f64_exact(&self) -> Result<f64, DynamicDecimalError> {
        Self::to_f64_exact(self)
      }

      #[inline]
      fn to_f64_shortest(&self) -> Result<f64, DynamicDecimalError> {
        Self::to_f64_shortest(self)
      }

      #[inline]
      fn round_to_f64(&self, mode: RoundingMode) -> Result<f64, DynamicDecimalError> {
        Self::round_to_f64(self, mode)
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
  (@pack signed $repr:ident, $neg:expr, $mag:expr) => {
    if $neg {
      (0 as $repr).wrapping_sub($mag as $repr)
    } else {
      $mag as $repr
    }
  };
  (@pack unsigned $repr:ident, $_neg:expr, $mag:expr) => {
    $mag as $repr
  };
  (@is_negative signed $raw:expr) => {
    $raw < 0
  };
  (@is_negative unsigned $_raw:expr) => {
    false
  };
  (@is_positive signed $raw:expr) => {
    $raw > 0
  };
  (@is_positive unsigned $raw:expr) => {
    $raw != 0
  };
}

macro_rules! impl_array_dynamic {
  ($(
    $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
    $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
  )+) => {$(
    impl_array_dynamic!(
      @row $bound, $sign, $int, $bits, $limb, $mod, $tier, $n, $cap
    );
  )+};
  (@row layout, $sign:ident, $int:ident, $bits:literal, $limb:ident, $mod:ident, $tier:ident, $n:literal, $cap:ident) => {
    impl<D, B> DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
      /// Maximum number of decimal coefficient digits, including trailing zeros.
      pub const DIGITS: u32 = <(D, U0) as LayoutDigits<$int<B, [$limb; $n]>>>::DIGITS;

      impl_array_dynamic!(@body $sign, $int, $bits, $limb, $mod, $tier, $n);
    }

    impl<D, B> Default for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
      /// Returns `0` at scale `0`.
      #[inline]
      fn default() -> Self {
        Self::ZERO
      }
    }

    impl<D, B> sealed::Sealed for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
    }

    #[cfg(feature = "postgres-types")]
    impl<D, B> sealed::FixedRow for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
    }

    impl<D, B> VariableScale for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
      impl_array_dynamic!(@variable_scale_body $int<B, [$limb; $n]>);
    }

    impl<D, B> ConstVariableScale for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
      const ZERO: Self = Self::ZERO;
      const ONE: Self = Self::ONE;
    }
  };
  (@row cap, $sign:ident, $int:ident, $bits:literal, $limb:ident, $mod:ident, $tier:ident, $n:literal, $cap:ident) => {
    impl<D, B> DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      /// Maximum number of decimal coefficient digits, including trailing zeros.
      pub const DIGITS: u32 = D::U32;

      impl_array_dynamic!(@body $sign, $int, $bits, $limb, $mod, $tier, $n);
    }

    impl<D, B> Default for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      /// Returns `0` at scale `0`.
      #[inline]
      fn default() -> Self {
        Self::ZERO
      }
    }

    impl<D, B> sealed::Sealed for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
    }

    #[cfg(feature = "postgres-types")]
    impl<D, B> sealed::FixedRow for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
    }

    impl<D, B> VariableScale for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      impl_array_dynamic!(@variable_scale_body $int<B, [$limb; $n]>);
    }

    impl<D, B> ConstVariableScale for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      const ZERO: Self = Self::ZERO;
      const ONE: Self = Self::ONE;
    }
  };
  (@body $sign:ident, $int:ident, $bits:literal, $limb:ident, $mod:ident, $tier:ident, $n:literal) => {
    /// Whether negative numbers are representable in this storage.
    pub const SIGNED: bool = impl_array_dynamic!(@is_signed $sign);

    impl_array_dynamic!(@max_mag $tier, $limb, $mod, $n);

    /// Inline zero at scale zero.
    pub const ZERO: Self = Self::from_valid_parts(
      $int::<B, [$limb; $n]>::from_limbs(impl_array_dynamic!(@zero_limbs $tier, $limb, $n)),
      0,
    );

    /// Inline one at scale zero.
    pub const ONE: Self = Self::from_valid_parts(
      $int::<B, [$limb; $n]>::from_limbs(impl_array_dynamic!(@one_limbs $tier, $limb, $n)),
      0,
    );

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
    pub const fn from_parts(
      coefficient: $int<B, [$limb; $n]>,
      scale: i32,
    ) -> Result<Self, DynamicDecimalError> {
      let limbs = coefficient.as_limbs();
      match impl_array_dynamic!(@validate $tier, $sign, $limb, $bits, limbs, scale) {
        Ok(checked_scale) => Ok(Self::from_valid_parts(coefficient, checked_scale)),
        Err(err) => Err(err),
      }
    }

    /// Consumes `self` and returns `(coefficient, scale)`.
    #[must_use]
    #[inline]
    pub const fn into_parts(self) -> ($int<B, [$limb; $n]>, i32) {
      (self.coefficient, self.scale)
    }

    /// Returns `true` if the value is zero at any scale.
    #[must_use]
    #[inline]
    pub const fn is_zero(&self) -> bool {
      int::unsigned::$mod::is_zero(self.coefficient.as_limbs())
    }

    /// Returns `true` if the value is strictly less than zero.
    #[must_use]
    #[inline]
    pub const fn is_negative(&self) -> bool {
      impl_array_dynamic!(@is_negative $sign, $mod, self.coefficient.as_limbs())
    }

    /// Returns `true` if the value is strictly greater than zero.
    #[must_use]
    #[inline]
    pub const fn is_positive(&self) -> bool {
      impl_array_dynamic!(@is_positive $sign, $mod, self.coefficient.as_limbs())
    }
  };
  (@variable_scale_body $repr:ty) => {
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
    fn parse(text: &str) -> Result<Self, DynamicDecimalError> {
      Self::parse(text)
    }

    #[inline]
    fn parse_with_limits(text: &str, limits: DecimalLimits) -> Result<Self, DynamicDecimalError> {
      Self::parse_with_limits(text, limits)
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

    #[inline]
    fn is_integer(&self) -> bool {
      Self::is_integer(self)
    }

    #[inline]
    fn coefficient_digits(&self) -> u32 {
      Self::coefficient_digits(self)
    }

    #[inline]
    fn significant_digits(&self) -> u32 {
      Self::significant_digits(self)
    }

    #[inline]
    fn normalize(&self) -> Self {
      Self::normalize(self)
    }

    #[inline]
    fn compare(&self, rhs: &Self) -> Ordering {
      Self::compare(self, rhs)
    }

    #[inline]
    fn min_ref<'a>(&'a self, rhs: &'a Self) -> &'a Self {
      Self::min_ref(self, rhs)
    }

    #[inline]
    fn max_ref<'a>(&'a self, rhs: &'a Self) -> &'a Self {
      Self::max_ref(self, rhs)
    }

    #[inline]
    fn rescale_exact(&self, scale: i32) -> Result<Self, DynamicDecimalError> {
      Self::rescale_exact(self, scale)
    }

    #[inline]
    fn rescale(&self, scale: i32, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
      Self::rescale(self, scale, mode)
    }

    #[inline]
    fn round_integer(&self, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
      Self::round_integer(self, mode)
    }

    #[inline]
    fn round_dp(&self, places: u32, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
      Self::round_dp(self, places, mode)
    }

    #[inline]
    fn round_significant(
      &self,
      digits: NonZeroU32,
      mode: RoundingMode,
    ) -> Result<Self, DynamicDecimalError> {
      Self::round_significant(self, digits, mode)
    }

    #[inline]
    fn try_add(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
      Self::try_add(self, rhs)
    }

    #[inline]
    fn checked_add(&self, rhs: &Self) -> Option<Self> {
      Self::checked_add(self, rhs)
    }

    #[inline]
    fn try_sub(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
      Self::try_sub(self, rhs)
    }

    #[inline]
    fn checked_sub(&self, rhs: &Self) -> Option<Self> {
      Self::checked_sub(self, rhs)
    }

    #[inline]
    fn try_neg(&self) -> Result<Self, DynamicDecimalError> {
      Self::try_neg(self)
    }

    #[inline]
    fn checked_neg(&self) -> Option<Self> {
      Self::checked_neg(self)
    }

    #[inline]
    fn abs(&self) -> Self {
      Self::abs(self)
    }

    #[inline]
    fn try_sum<I: IntoIterator>(iter: I) -> Result<Self, DynamicDecimalError>
    where
      I::Item: Borrow<Self>,
    {
      Self::try_sum(iter)
    }

    #[inline]
    fn checked_sum<I: IntoIterator>(iter: I) -> Option<Self>
    where
      I::Item: Borrow<Self>,
    {
      Self::checked_sum(iter)
    }

    #[inline]
    fn try_mul(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
      Self::try_mul(self, rhs)
    }

    #[inline]
    fn checked_mul(&self, rhs: &Self) -> Option<Self> {
      Self::checked_mul(self, rhs)
    }

    #[inline]
    fn mul_round(
      &self,
      rhs: &Self,
      scale: i32,
      mode: RoundingMode,
    ) -> Result<Self, DynamicDecimalError> {
      Self::mul_round(self, rhs, scale, mode)
    }

    #[inline]
    fn try_pow(&self, exponent: u32) -> Result<Self, DynamicDecimalError> {
      Self::try_pow(self, exponent)
    }

    #[inline]
    fn checked_pow(&self, exponent: u32) -> Option<Self> {
      Self::checked_pow(self, exponent)
    }

    #[inline]
    fn div_round(
      &self,
      rhs: &Self,
      scale: i32,
      mode: RoundingMode,
    ) -> Result<Self, DynamicDecimalError> {
      Self::div_round(self, rhs, scale, mode)
    }

    #[inline]
    fn checked_div(&self, rhs: &Self, scale: i32, mode: RoundingMode) -> Option<Self> {
      Self::checked_div(self, rhs, scale, mode)
    }

    #[inline]
    fn div_exact_at(&self, rhs: &Self, scale: i32) -> Result<Self, DynamicDecimalError> {
      Self::div_exact_at(self, rhs, scale)
    }

    #[inline]
    fn div_exact(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
      Self::div_exact(self, rhs)
    }

    #[inline]
    fn checked_div_exact(&self, rhs: &Self) -> Option<Self> {
      Self::checked_div_exact(self, rhs)
    }

    #[inline]
    fn div_significant(
      &self,
      rhs: &Self,
      digits: NonZeroU32,
      mode: RoundingMode,
    ) -> Result<Self, DynamicDecimalError> {
      Self::div_significant(self, rhs, digits, mode)
    }

    #[inline]
    fn try_rem(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
      Self::try_rem(self, rhs)
    }

    #[inline]
    fn checked_rem(&self, rhs: &Self) -> Option<Self> {
      Self::checked_rem(self, rhs)
    }

    #[inline]
    fn quantize(&self, step: &Self, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
      Self::quantize(self, step, mode)
    }

    #[inline]
    fn is_multiple_of(&self, step: &Self) -> bool {
      Self::is_multiple_of(self, step)
    }

    #[inline]
    fn from_words_le(
      negative: bool,
      magnitude: &[u64],
      scale: i32,
    ) -> Result<Self, DynamicDecimalError> {
      Self::from_words_le(negative, magnitude, scale)
    }

    #[inline]
    fn magnitude_len(&self) -> usize {
      Self::magnitude_len(self)
    }

    #[inline]
    fn copy_magnitude_to(&self, words: &mut [u64]) -> Result<usize, DynamicDecimalError> {
      Self::copy_magnitude_to(self, words)
    }

    #[inline]
    fn to_precision<U: VariableScale>(&self) -> Result<U, DynamicDecimalError> {
      Self::to_precision(self)
    }

    #[inline]
    fn from_decimal<I, F, S>(x: &Decimal<I, F, S>) -> Result<Self, DynamicDecimalError>
    where
      S: Storage,
      (I, F): Layout<S>,
    {
      Self::from_decimal(x)
    }

    #[inline]
    fn to_decimal<I, F, S>(&self) -> Result<Decimal<I, F, S>, DynamicDecimalError>
    where
      S: Storage,
      (I, F): Layout<S>,
    {
      Self::to_decimal(self)
    }

    #[inline]
    fn from_scaled<I, F, S>(x: &Scaled<Decimal<I, F, S>>) -> Result<Self, DynamicDecimalError>
    where
      S: Storage,
      (I, F): Layout<S>,
    {
      Self::from_scaled(x)
    }

    #[inline]
    fn to_scaled<I, F, S>(&self) -> Result<Scaled<Decimal<I, F, S>>, DynamicDecimalError>
    where
      S: Storage,
      (I, F): Layout<S>,
    {
      Self::to_scaled(self)
    }

    #[inline]
    fn from_integer<U: DecimalInteger>(x: &U) -> Result<Self, DynamicDecimalError> {
      Self::from_integer(x)
    }

    #[inline]
    fn to_integer<U: DecimalInteger>(&self) -> Result<U, DynamicDecimalError> {
      Self::to_integer(self)
    }

    #[inline]
    fn from_float_exact<F: BinaryFloat>(x: F) -> Result<Self, DynamicDecimalError> {
      Self::from_float_exact(x)
    }

    #[inline]
    fn from_float_shortest<F: BinaryFloat>(x: F) -> Result<Self, DynamicDecimalError> {
      Self::from_float_shortest(x)
    }

    #[inline]
    fn round_from_float<F: BinaryFloat>(
      x: F,
      scale: i32,
      mode: RoundingMode,
    ) -> Result<Self, DynamicDecimalError> {
      Self::round_from_float(x, scale, mode)
    }

    #[inline]
    fn from_f64_exact(x: f64) -> Result<Self, DynamicDecimalError> {
      Self::from_f64_exact(x)
    }

    #[inline]
    fn from_f64_shortest(x: f64) -> Result<Self, DynamicDecimalError> {
      Self::from_f64_shortest(x)
    }

    #[inline]
    fn round_from_f64(
      x: f64,
      scale: i32,
      mode: RoundingMode,
    ) -> Result<Self, DynamicDecimalError> {
      Self::round_from_f64(x, scale, mode)
    }

    #[inline]
    fn to_float_exact<F: BinaryFloat>(&self) -> Result<F, DynamicDecimalError> {
      Self::to_float_exact(self)
    }

    #[inline]
    fn to_float_shortest<F: BinaryFloat>(&self) -> Result<F, DynamicDecimalError> {
      Self::to_float_shortest(self)
    }

    #[inline]
    fn round_to_float<F: BinaryFloat>(
      &self,
      mode: RoundingMode,
    ) -> Result<F, DynamicDecimalError> {
      Self::round_to_float(self, mode)
    }

    #[inline]
    fn to_f64_exact(&self) -> Result<f64, DynamicDecimalError> {
      Self::to_f64_exact(self)
    }

    #[inline]
    fn to_f64_shortest(&self) -> Result<f64, DynamicDecimalError> {
      Self::to_f64_shortest(self)
    }

    #[inline]
    fn round_to_f64(&self, mode: RoundingMode) -> Result<f64, DynamicDecimalError> {
      Self::round_to_f64(self, mode)
    }
  };
  (@is_signed signed) => {
    true
  };
  (@is_signed unsigned) => {
    false
  };
  (@max_mag small, $limb:ident, $mod:ident, $n:literal) => {
    /// Largest representable coefficient magnitude, `10^DIGITS - 1`.
    pub(super) const MAX_MAG: u128 = int::u128::max_magnitude(Self::DIGITS);
  };
  (@max_mag wide, $limb:ident, $mod:ident, $n:literal) => {
    /// Largest representable coefficient magnitude, `10^DIGITS - 1`.
    pub(super) const MAX_MAG: [$limb; $n] = int::unsigned::$mod::max_magnitude(Self::DIGITS);
  };
  (@zero_limbs small, u32, $n:literal) => {
    pack_u32_small::<$n>(false, 0)
  };
  (@zero_limbs small, u64, $n:literal) => {
    pack_u64_small::<$n>(false, 0)
  };
  (@zero_limbs wide, u32, $n:literal) => {
    pack_b32::<$n>(false, &[0; $n])
  };
  (@zero_limbs wide, u64, $n:literal) => {
    pack_b64::<$n>(false, &[0; $n])
  };
  (@one_limbs small, u32, $n:literal) => {
    pack_u32_small::<$n>(false, 1)
  };
  (@one_limbs small, u64, $n:literal) => {
    pack_u64_small::<$n>(false, 1)
  };
  (@one_limbs wide, u32, $n:literal) => {
    pack_b32::<$n>(false, &unit_u32::<$n>())
  };
  (@one_limbs wide, u64, $n:literal) => {
    pack_b64::<$n>(false, &unit_u64::<$n>())
  };
  (@validate small, signed, u32, $bits:literal, $limbs:ident, $scale:ident) => {{
    let (negative, magnitude) = load_signed_u32_small($limbs, $bits);
    match finish_u128(negative, magnitude, $scale as i64, true, Self::MAX_MAG) {
      Ok((_, _, checked_scale)) => Ok(checked_scale),
      Err(err) => Err(err),
    }
  }};
  (@validate small, unsigned, u32, $_bits:literal, $limbs:ident, $scale:ident) => {{
    let (negative, magnitude) = load_unsigned_u32_small($limbs);
    match finish_u128(negative, magnitude, $scale as i64, false, Self::MAX_MAG) {
      Ok((_, _, checked_scale)) => Ok(checked_scale),
      Err(err) => Err(err),
    }
  }};
  (@validate small, signed, u64, $bits:literal, $limbs:ident, $scale:ident) => {{
    let (negative, magnitude) = load_signed_u64_small($limbs, $bits);
    match finish_u128(negative, magnitude, $scale as i64, true, Self::MAX_MAG) {
      Ok((_, _, checked_scale)) => Ok(checked_scale),
      Err(err) => Err(err),
    }
  }};
  (@validate small, unsigned, u64, $_bits:literal, $limbs:ident, $scale:ident) => {{
    let (negative, magnitude) = load_unsigned_u64_small($limbs);
    match finish_u128(negative, magnitude, $scale as i64, false, Self::MAX_MAG) {
      Ok((_, _, checked_scale)) => Ok(checked_scale),
      Err(err) => Err(err),
    }
  }};
  (@validate wide, signed, u32, $_bits:literal, $limbs:ident, $scale:ident) => {
    validate_signed_b32($limbs, $scale, &Self::MAX_MAG)
  };
  (@validate wide, unsigned, u32, $_bits:literal, $limbs:ident, $scale:ident) => {
    validate_unsigned_b32($limbs, $scale, &Self::MAX_MAG)
  };
  (@validate wide, signed, u64, $_bits:literal, $limbs:ident, $scale:ident) => {
    validate_signed_b64($limbs, $scale, &Self::MAX_MAG)
  };
  (@validate wide, unsigned, u64, $_bits:literal, $limbs:ident, $scale:ident) => {
    validate_unsigned_b64($limbs, $scale, &Self::MAX_MAG)
  };
  (@is_negative signed, $mod:ident, $limbs:expr) => {
    int::signed::$mod::is_negative($limbs)
  };
  (@is_negative unsigned, $_mod:ident, $_limbs:expr) => {
    false
  };
  (@is_positive signed, $mod:ident, $limbs:expr) => {
    int::signed::$mod::is_positive($limbs)
  };
  (@is_positive unsigned, $mod:ident, $limbs:expr) => {
    !int::unsigned::$mod::is_zero($limbs)
  };
}

dynamic_rows!(@natives impl_native_dynamic);
dynamic_rows!(@arrays impl_array_dynamic);
