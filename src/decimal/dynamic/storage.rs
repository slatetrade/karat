//! Inline storage rows (`i8..=i128`, `u8..=u128`, full `u32` and `u64` limb arrays) and shared
//! borrowed-input `load`, `finish`, and `pack` kernels for [`DynamicDecimal`].

use typenum::U0;

use super::{
  ConstVariableScale, DynamicDecimal, DynamicDecimalError, VariableScale,
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows, row_op},
  traits::sealed,
};
use crate::{
  Int, Uint, int,
  layout::{Layout, LayoutDigits},
  width::FillsRepr,
};

/// Writes little-endian `u32` limbs into `dst` (`dst.len() == 4 * N`).
#[cfg(any(
  feature = "borsh",
  feature = "parity-scale-codec",
  feature = "rkyv",
  feature = "rand"
))]
#[inline]
pub(super) fn write_limbs_u32<const N: usize>(limbs: &[u32; N], dst: &mut [u8]) {
  for (part, &limb) in dst.chunks_exact_mut(4).zip(limbs.iter()) {
    part.copy_from_slice(&limb.to_le_bytes());
  }
}

/// Writes little-endian `u64` limbs into `dst` (`dst.len() == 8 * N`).
#[cfg(any(
  feature = "borsh",
  feature = "parity-scale-codec",
  feature = "rkyv",
  feature = "rand"
))]
#[inline]
pub(super) fn write_limbs_u64<const N: usize>(limbs: &[u64; N], dst: &mut [u8]) {
  for (part, &limb) in dst.chunks_exact_mut(8).zip(limbs.iter()) {
    part.copy_from_slice(&limb.to_le_bytes());
  }
}

/// Reads `N` little-endian `u32` limbs from the first `4 * N` bytes of `bytes`.
#[cfg(any(
  feature = "borsh",
  feature = "parity-scale-codec",
  feature = "rkyv",
  feature = "rand"
))]
#[inline]
pub(super) fn read_limbs_u32<const N: usize>(bytes: &[u8]) -> [u32; N] {
  core::array::from_fn(|i| u32::from_le_bytes(core::array::from_fn(|j| bytes[4 * i + j])))
}

/// Reads `N` little-endian `u64` limbs from the first `8 * N` bytes of `bytes`.
#[cfg(any(
  feature = "borsh",
  feature = "parity-scale-codec",
  feature = "rkyv",
  feature = "rand"
))]
#[inline]
pub(super) fn read_limbs_u64<const N: usize>(bytes: &[u8]) -> [u64; N] {
  core::array::from_fn(|i| u64::from_le_bytes(core::array::from_fn(|j| bytes[8 * i + j])))
}

/// Reads the trailing four-byte little-endian `i32` scale from a validated dynamic archive slice.
#[cfg(feature = "rkyv")]
#[inline]
pub(super) const fn read_archive_scale(bytes: &[u8]) -> i32 {
  let n = bytes.len();
  i32::from_le_bytes([bytes[n - 4], bytes[n - 3], bytes[n - 2], bytes[n - 1]])
}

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
const fn load_signed_u32_small<const N: usize>(limbs: &[u32; N], bits: u32) -> (bool, u128) {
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
const fn load_unsigned_u32_small<const N: usize>(limbs: &[u32; N]) -> (bool, u128) {
  (false, pack_u32_le(limbs))
}

/// Loads `(negative, magnitude)` from a signed full-width `u64` limb array of at most 128 bits.
#[inline]
const fn load_signed_u64_small<const N: usize>(limbs: &[u64; N], bits: u32) -> (bool, u128) {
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
const fn load_unsigned_u64_small<const N: usize>(limbs: &[u64; N]) -> (bool, u128) {
  (false, pack_u64_le(limbs))
}

/// Loads `(negative, magnitude)` from a full-width `u32` limb array of at most 128 bits.
#[inline]
pub(super) const fn load_small_u32<const N: usize>(
  signed: bool,
  limbs: &[u32; N],
  bits: u32,
) -> (bool, u128) {
  if signed {
    load_signed_u32_small(limbs, bits)
  } else {
    load_unsigned_u32_small(limbs)
  }
}

/// Loads `(negative, magnitude)` from a full-width `u64` limb array of at most 128 bits.
#[inline]
pub(super) const fn load_small_u64<const N: usize>(
  signed: bool,
  limbs: &[u64; N],
  bits: u32,
) -> (bool, u128) {
  if signed {
    load_signed_u64_small(limbs, bits)
  } else {
    load_unsigned_u64_small(limbs)
  }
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

macro_rules! impl_wide_storage_kernels {
  (
    $limb:ident, $mod:ident,
    $finish:ident, $validate_signed:ident, $validate_unsigned:ident,
    $validate:ident, $pack:ident, $unit:ident
  ) => {
    /// Validates a widened scale, clears negative zero, checks unsigned sign, and checks a
    /// borrowed limb magnitude against `max_magnitude = 10^DIGITS - 1`.
    #[inline]
    pub(super) const fn $finish<const N: usize>(
      negative: bool,
      magnitude: &[$limb; N],
      scale: i64,
      signed: bool,
      max_magnitude: &[$limb; N],
    ) -> Result<(bool, i32), DynamicDecimalError> {
      if scale < i32::MIN as i64 || scale > i32::MAX as i64 {
        return Err(DynamicDecimalError::ScaleOutOfRange);
      }
      let negative = if int::unsigned::$mod::is_zero(magnitude) {
        false
      } else {
        negative
      };
      if negative && !signed {
        return Err(DynamicDecimalError::Negative);
      }
      if !int::unsigned::$mod::le(magnitude, max_magnitude) {
        return Err(DynamicDecimalError::OutOfRange);
      }
      Ok((negative, scale as i32))
    }

    /// Validates a signed wide limb array against `max_magnitude`, lending non-negative limbs
    /// without copying and taking `unsigned_abs` only for negative values.
    #[inline]
    const fn $validate_signed<const N: usize>(
      limbs: &[$limb; N],
      scale: i32,
      max_magnitude: &[$limb; N],
    ) -> Result<i32, DynamicDecimalError> {
      if int::signed::$mod::is_negative(limbs) {
        let mag = int::signed::$mod::unsigned_abs(limbs);
        match $finish(true, &mag, scale as i64, true, max_magnitude) {
          Ok((_, checked_scale)) => Ok(checked_scale),
          Err(err) => Err(err),
        }
      } else {
        match $finish(false, limbs, scale as i64, true, max_magnitude) {
          Ok((_, checked_scale)) => Ok(checked_scale),
          Err(err) => Err(err),
        }
      }
    }

    /// Validates an unsigned wide limb array against `max_magnitude` by borrowing its limbs.
    #[inline]
    const fn $validate_unsigned<const N: usize>(
      limbs: &[$limb; N],
      scale: i32,
      max_magnitude: &[$limb; N],
    ) -> Result<i32, DynamicDecimalError> {
      match $finish(false, limbs, scale as i64, false, max_magnitude) {
        Ok((_, checked_scale)) => Ok(checked_scale),
        Err(err) => Err(err),
      }
    }

    /// Validates a wide limb array against `max_magnitude` by borrowing its limbs.
    #[inline]
    pub(super) const fn $validate<const N: usize>(
      signed: bool,
      limbs: &[$limb; N],
      scale: i32,
      max_magnitude: &[$limb; N],
    ) -> Result<i32, DynamicDecimalError> {
      if signed {
        $validate_signed(limbs, scale, max_magnitude)
      } else {
        $validate_unsigned(limbs, scale, max_magnitude)
      }
    }

    /// Packs a validated `(negative, magnitude)` into `N` little-endian limbs, applying
    /// full-width two's complement when `negative` is `true`.
    #[inline]
    pub(super) const fn $pack<const N: usize>(
      negative: bool,
      magnitude: &[$limb; N],
    ) -> [$limb; N] {
      if negative {
        int::signed::$mod::neg(magnitude)
      } else {
        *magnitude
      }
    }

    /// Returns the little-endian limb encoding of `1`.
    #[inline]
    pub(super) const fn $unit<const N: usize>() -> [$limb; N] {
      let mut limbs = [0; N];
      limbs[0] = 1;
      limbs
    }
  };
}

impl_wide_storage_kernels!(
  u32,
  b32,
  finish_b32,
  validate_signed_b32,
  validate_unsigned_b32,
  validate_b32,
  pack_b32,
  unit_u32
);
impl_wide_storage_kernels!(
  u64,
  b64,
  finish_b64,
  validate_signed_b64,
  validate_unsigned_b64,
  validate_b64,
  pack_b64,
  unit_u64
);

/// Emits the forwarding body of [`VariableScale`] for any validated [`DynamicDecimal`] row.
macro_rules! variable_scale_body {
  ($repr:ty) => {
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
    fn from_parts(coefficient: $repr, scale: i32) -> Result<Self, $crate::DynamicDecimalError> {
      Self::from_parts(coefficient, scale)
    }

    #[inline]
    fn parse(text: &str) -> Result<Self, $crate::DynamicDecimalError> {
      Self::parse(text)
    }

    #[inline]
    fn parse_with_limits(
      text: &str,
      limits: $crate::DecimalLimits,
    ) -> Result<Self, $crate::DynamicDecimalError> {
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
    fn compare(&self, rhs: &Self) -> core::cmp::Ordering {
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
    fn rescale_exact(&self, scale: i32) -> Result<Self, $crate::DynamicDecimalError> {
      Self::rescale_exact(self, scale)
    }

    #[inline]
    fn rescale(
      &self,
      scale: i32,
      mode: $crate::RoundingMode,
    ) -> Result<Self, $crate::DynamicDecimalError> {
      Self::rescale(self, scale, mode)
    }

    #[inline]
    fn round_integer(
      &self,
      mode: $crate::RoundingMode,
    ) -> Result<Self, $crate::DynamicDecimalError> {
      Self::round_integer(self, mode)
    }

    #[inline]
    fn round_dp(
      &self,
      places: u32,
      mode: $crate::RoundingMode,
    ) -> Result<Self, $crate::DynamicDecimalError> {
      Self::round_dp(self, places, mode)
    }

    #[inline]
    fn round_significant(
      &self,
      digits: core::num::NonZeroU32,
      mode: $crate::RoundingMode,
    ) -> Result<Self, $crate::DynamicDecimalError> {
      Self::round_significant(self, digits, mode)
    }

    #[inline]
    fn try_add(&self, rhs: &Self) -> Result<Self, $crate::DynamicDecimalError> {
      Self::try_add(self, rhs)
    }

    #[inline]
    fn checked_add(&self, rhs: &Self) -> Option<Self> {
      Self::checked_add(self, rhs)
    }

    #[inline]
    fn try_sub(&self, rhs: &Self) -> Result<Self, $crate::DynamicDecimalError> {
      Self::try_sub(self, rhs)
    }

    #[inline]
    fn checked_sub(&self, rhs: &Self) -> Option<Self> {
      Self::checked_sub(self, rhs)
    }

    #[inline]
    fn try_neg(&self) -> Result<Self, $crate::DynamicDecimalError> {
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
    fn try_sum<I: IntoIterator>(iter: I) -> Result<Self, $crate::DynamicDecimalError>
    where
      I::Item: core::borrow::Borrow<Self>,
    {
      Self::try_sum(iter)
    }

    #[inline]
    fn checked_sum<I: IntoIterator>(iter: I) -> Option<Self>
    where
      I::Item: core::borrow::Borrow<Self>,
    {
      Self::checked_sum(iter)
    }

    #[inline]
    fn try_mul(&self, rhs: &Self) -> Result<Self, $crate::DynamicDecimalError> {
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
      mode: $crate::RoundingMode,
    ) -> Result<Self, $crate::DynamicDecimalError> {
      Self::mul_round(self, rhs, scale, mode)
    }

    #[inline]
    fn try_pow(&self, exponent: u32) -> Result<Self, $crate::DynamicDecimalError> {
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
      mode: $crate::RoundingMode,
    ) -> Result<Self, $crate::DynamicDecimalError> {
      Self::div_round(self, rhs, scale, mode)
    }

    #[inline]
    fn checked_div_round(
      &self,
      rhs: &Self,
      scale: i32,
      mode: $crate::RoundingMode,
    ) -> Option<Self> {
      Self::checked_div_round(self, rhs, scale, mode)
    }

    #[inline]
    fn div_exact_at(&self, rhs: &Self, scale: i32) -> Result<Self, $crate::DynamicDecimalError> {
      Self::div_exact_at(self, rhs, scale)
    }

    #[inline]
    fn div_exact(&self, rhs: &Self) -> Result<Self, $crate::DynamicDecimalError> {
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
      digits: core::num::NonZeroU32,
      mode: $crate::RoundingMode,
    ) -> Result<Self, $crate::DynamicDecimalError> {
      Self::div_significant(self, rhs, digits, mode)
    }

    #[inline]
    fn try_rem(&self, rhs: &Self) -> Result<Self, $crate::DynamicDecimalError> {
      Self::try_rem(self, rhs)
    }

    #[inline]
    fn checked_rem(&self, rhs: &Self) -> Option<Self> {
      Self::checked_rem(self, rhs)
    }

    #[inline]
    fn quantize(
      &self,
      step: &Self,
      mode: $crate::RoundingMode,
    ) -> Result<Self, $crate::DynamicDecimalError> {
      Self::quantize(self, step, mode)
    }

    #[inline]
    fn is_multiple_of(&self, step: &Self) -> bool {
      Self::is_multiple_of(self, step)
    }

    #[inline]
    fn from_le_words(
      magnitude: &[u64],
      negative: bool,
      scale: i32,
    ) -> Result<Self, $crate::DynamicDecimalError> {
      Self::from_le_words(magnitude, negative, scale)
    }

    #[inline]
    fn magnitude_len(&self) -> usize {
      Self::magnitude_len(self)
    }

    #[inline]
    fn copy_magnitude_to(&self, words: &mut [u64]) -> Result<usize, $crate::DynamicDecimalError> {
      Self::copy_magnitude_to(self, words)
    }

    #[inline]
    fn to_precision<U: $crate::VariableScale>(&self) -> Result<U, $crate::DynamicDecimalError> {
      Self::to_precision(self)
    }

    #[inline]
    fn from_decimal<I, F, S>(
      x: &$crate::Decimal<I, F, S>,
    ) -> Result<Self, $crate::DynamicDecimalError>
    where
      S: $crate::layout::Storage,
      (I, F): $crate::layout::Layout<S>,
    {
      Self::from_decimal(x)
    }

    #[inline]
    fn to_decimal<I, F, S>(&self) -> Result<$crate::Decimal<I, F, S>, $crate::DynamicDecimalError>
    where
      S: $crate::layout::Storage,
      (I, F): $crate::layout::Layout<S>,
    {
      Self::to_decimal(self)
    }

    #[inline]
    fn from_scaled<I, F, S>(
      x: &$crate::Scaled<$crate::Decimal<I, F, S>>,
    ) -> Result<Self, $crate::DynamicDecimalError>
    where
      S: $crate::layout::Storage,
      (I, F): $crate::layout::Layout<S>,
    {
      Self::from_scaled(x)
    }

    #[inline]
    fn to_scaled<I, F, S>(
      &self,
    ) -> Result<$crate::Scaled<$crate::Decimal<I, F, S>>, $crate::DynamicDecimalError>
    where
      S: $crate::layout::Storage,
      (I, F): $crate::layout::Layout<S>,
    {
      Self::to_scaled(self)
    }

    #[inline]
    fn from_integer<U: $crate::integer::DecimalInteger>(
      x: &U,
    ) -> Result<Self, $crate::DynamicDecimalError> {
      Self::from_integer(x)
    }

    #[inline]
    fn to_integer<U: $crate::integer::DecimalInteger>(
      &self,
    ) -> Result<U, $crate::DynamicDecimalError> {
      Self::to_integer(self)
    }

    #[inline]
    fn exact_from_float<F: $crate::BinaryFloat>(x: F) -> Result<Self, $crate::DynamicDecimalError> {
      Self::exact_from_float(x)
    }

    #[inline]
    fn shortest_from_float<F: $crate::BinaryFloat>(
      x: F,
    ) -> Result<Self, $crate::DynamicDecimalError> {
      Self::shortest_from_float(x)
    }

    #[inline]
    fn round_from_float<F: $crate::BinaryFloat>(
      x: F,
      scale: i32,
      mode: $crate::RoundingMode,
    ) -> Result<Self, $crate::DynamicDecimalError> {
      Self::round_from_float(x, scale, mode)
    }

    #[inline]
    fn exact_from_f64(x: f64) -> Result<Self, $crate::DynamicDecimalError> {
      Self::exact_from_f64(x)
    }

    #[inline]
    fn shortest_from_f64(x: f64) -> Result<Self, $crate::DynamicDecimalError> {
      Self::shortest_from_f64(x)
    }

    #[inline]
    fn round_from_f64(
      x: f64,
      scale: i32,
      mode: $crate::RoundingMode,
    ) -> Result<Self, $crate::DynamicDecimalError> {
      Self::round_from_f64(x, scale, mode)
    }

    #[inline]
    fn exact_to_float<F: $crate::BinaryFloat>(&self) -> Result<F, $crate::DynamicDecimalError> {
      Self::exact_to_float(self)
    }

    #[inline]
    fn shortest_to_float<F: $crate::BinaryFloat>(&self) -> Result<F, $crate::DynamicDecimalError> {
      Self::shortest_to_float(self)
    }

    #[inline]
    fn round_to_float<F: $crate::BinaryFloat>(
      &self,
      mode: $crate::RoundingMode,
    ) -> Result<F, $crate::DynamicDecimalError> {
      Self::round_to_float(self, mode)
    }

    #[inline]
    fn exact_to_f64(&self) -> Result<f64, $crate::DynamicDecimalError> {
      Self::exact_to_f64(self)
    }

    #[inline]
    fn shortest_to_f64(&self) -> Result<f64, $crate::DynamicDecimalError> {
      Self::shortest_to_f64(self)
    }

    #[inline]
    fn round_to_f64(&self, mode: $crate::RoundingMode) -> Result<f64, $crate::DynamicDecimalError> {
      Self::round_to_f64(self, mode)
    }
  };
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
pub(super) use variable_scale_body;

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

    impl<D> sealed::Sealed for DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      #[cfg(feature = "borsh")]
      #[inline]
      fn borsh_serialize_row<W: ::borsh::io::Write>(&self, writer: &mut W) -> ::borsh::io::Result<()> {
        crate::borsh::dynamic::serialize_fixed(self, writer)
      }

      #[cfg(feature = "borsh")]
      #[inline]
      fn borsh_deserialize_row<Rd: ::borsh::io::Read>(reader: &mut Rd) -> ::borsh::io::Result<Self> {
        crate::borsh::dynamic::deserialize_fixed(reader)
      }

      #[cfg(feature = "parity-scale-codec")]
      #[inline]
      fn scale_fixed_size() -> Option<usize> {
        Some(<Self as sealed::FixedRow>::COEFF_BYTES + 4)
      }

      #[cfg(feature = "parity-scale-codec")]
      #[inline]
      fn scale_encoded_size(&self) -> usize {
        <Self as sealed::FixedRow>::COEFF_BYTES + 4
      }

      #[cfg(feature = "parity-scale-codec")]
      #[inline]
      fn scale_encode_to<O: ::parity_scale_codec::Output + ?Sized>(&self, out: &mut O) {
        crate::scale::dynamic::encode_to_fixed(self, out);
      }

      #[cfg(feature = "parity-scale-codec")]
      #[inline]
      fn scale_using_encoded<T, F: FnOnce(&[u8]) -> T>(&self, f: F) -> T {
        crate::scale::dynamic::using_encoded_fixed(self, f)
      }

      #[cfg(feature = "parity-scale-codec")]
      #[inline]
      fn scale_decode_row<I: ::parity_scale_codec::Input>(
        input: &mut I,
      ) -> Result<Self, ::parity_scale_codec::Error> {
        crate::scale::dynamic::decode_fixed(input)
      }

      #[cfg(feature = "rand")]
      #[inline]
      fn rand_span(
        low: &Self,
        high: &Self,
        inclusive: bool,
      ) -> Result<(Self, $repr, u32), ::rand::distr::uniform::Error> {
        crate::rand::dynamic::span_fixed(low, high, inclusive)
      }

      #[cfg(feature = "rand")]
      #[inline]
      fn rand_sample<RngT: ::rand::Rng + ?Sized>(
        low: &Self,
        span: &$repr,
        span_bits: u32,
        rng: &mut RngT,
      ) -> Self {
        crate::rand::dynamic::sample_fixed(low, span, span_bits, rng)
      }

      #[cfg(feature = "rand")]
      #[inline]
      fn rand_sample_single<RngT: ::rand::Rng + ?Sized>(
        low: &Self,
        high: &Self,
        inclusive: bool,
        rng: &mut RngT,
      ) -> Result<Self, ::rand::distr::uniform::Error> {
        crate::rand::dynamic::sample_single_fixed(low, high, inclusive, rng)
      }
    }

    #[cfg(any(
      feature = "postgres-types",
      feature = "borsh",
      feature = "parity-scale-codec",
      feature = "rkyv",
      feature = "rand"
    ))]
    impl<D> sealed::FixedRow for DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      #[cfg(any(
        feature = "borsh",
        feature = "parity-scale-codec",
        feature = "rkyv",
        feature = "rand"
      ))]
      const COEFF_BYTES: usize = core::mem::size_of::<$repr>();

      #[cfg(feature = "parity-scale-codec")]
      const HEAP_BYTES: Option<usize> = None;

      #[cfg(feature = "rkyv")]
      type ArchiveLen = typenum::U<{ core::mem::size_of::<$repr>() + 4 }>;

      #[cfg(any(
        feature = "borsh",
        feature = "parity-scale-codec",
        feature = "rkyv",
        feature = "rand"
      ))]
      #[inline]
      fn write_coeff_le(&self, dst: &mut [u8]) {
        dst.copy_from_slice(&self.coefficient.to_le_bytes());
      }

      #[cfg(any(feature = "borsh", feature = "parity-scale-codec", feature = "rkyv"))]
      #[inline]
      fn validate_coeff_le(bytes: &[u8]) -> Result<(), DynamicDecimalError> {
        if bytes.len() != Self::COEFF_BYTES {
          return Err(DynamicDecimalError::OutOfRange);
        }
        let raw = <$repr>::from_le_bytes(core::array::from_fn(|i| bytes[i]));
        let (negative, magnitude) = impl_native_dynamic!(@load $sign raw);
        finish_u128(negative, magnitude, 0, Self::SIGNED, Self::MAX_MAG).map(|_| ())
      }

      #[cfg(any(
        feature = "borsh",
        feature = "parity-scale-codec",
        feature = "rkyv",
        feature = "rand"
      ))]
      #[inline]
      fn from_validated_coeff_le(bytes: &[u8], scale: i32) -> Self {
        let raw = <$repr>::from_le_bytes(core::array::from_fn(|i| bytes[i]));
        Self::from_valid_parts(raw, scale)
      }

      #[cfg(feature = "rand")]
      #[inline]
      fn raw_repr_from_le(bytes: &[u8]) -> $repr {
        <$repr>::from_le_bytes(core::array::from_fn(|i| bytes[i]))
      }

      #[cfg(feature = "rand")]
      #[inline]
      fn raw_repr_to_le(repr: &$repr, dst: &mut [u8]) {
        dst.copy_from_slice(&repr.to_le_bytes());
      }

      #[cfg(feature = "rkyv")]
      #[inline]
      fn cmp_archive_fields(a: &[u8], b: &[u8]) -> core::cmp::Ordering {
        let va = Self::from_validated_coeff_le(a, read_archive_scale(a));
        let vb = Self::from_validated_coeff_le(b, read_archive_scale(b));
        va.compare(&vb)
      }

      #[cfg(feature = "rkyv")]
      #[inline]
      fn cmp_archive_value(a: &[u8], b: &Self) -> core::cmp::Ordering {
        Self::from_validated_coeff_le(a, read_archive_scale(a)).compare(b)
      }

      #[cfg(feature = "rkyv")]
      #[inline]
      fn hash_archive_field<H: core::hash::Hasher>(bytes: &[u8], state: &mut H) {
        let v = Self::from_validated_coeff_le(bytes, read_archive_scale(bytes));
        core::hash::Hash::hash(&v, state);
      }

      #[cfg(feature = "rkyv")]
      #[inline]
      fn fmt_archive_field(
        bytes: &[u8],
        debug: bool,
        f: &mut core::fmt::Formatter<'_>,
      ) -> core::fmt::Result {
        let v = Self::from_validated_coeff_le(bytes, read_archive_scale(bytes));
        if debug {
          core::fmt::Debug::fmt(&v, f)
        } else {
          core::fmt::Display::fmt(&v, f)
        }
      }
    }

    impl<D> VariableScale for DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      variable_scale_body!($repr);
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
  ($($sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl<D, B, const N: usize> DynamicDecimal<D, $int<B, [$limb; N]>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, [$limb; N]>, $int<B, [$limb; N]>>,
    {
      /// Maximum number of decimal coefficient digits, including trailing zeros.
      pub const DIGITS: u32 = <D as RowDigits<$int<B, [$limb; N]>, $int<B, [$limb; N]>>>::DIGITS;

      /// Whether negative numbers are representable in this storage.
      pub const SIGNED: bool = row_op!(@is_signed $sign);

      /// Largest representable coefficient magnitude for 128-bit and narrower storages.
      pub(super) const MAX_SMALL: u128 = if core::mem::size_of::<[$limb; N]>() <= 16 {
        int::u128::max_magnitude(Self::DIGITS)
      } else {
        0
      };

      /// Largest representable coefficient magnitude for storages wider than 128 bits.
      pub(super) const MAX_WIDE: [$limb; N] = if core::mem::size_of::<[$limb; N]>() > 16 {
        int::unsigned::$mod::max_magnitude(Self::DIGITS)
      } else {
        [0; N]
      };

      /// Inline zero at scale zero.
      pub const ZERO: Self = Self::from_valid_parts($int::<B, [$limb; N]>::from_limbs([0; N]), 0);

      /// Inline one at scale zero.
      pub const ONE: Self = Self::from_valid_parts(
        $int::<B, [$limb; N]>::from_limbs(impl_array_dynamic!(@unit $limb)),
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
        coefficient: $int<B, [$limb; N]>,
        scale: i32,
      ) -> Result<Self, DynamicDecimalError> {
        let limbs = coefficient.as_limbs();
        let checked_scale = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (negative, magnitude) =
            impl_array_dynamic!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          match finish_u128(negative, magnitude, scale as i64, Self::SIGNED, Self::MAX_SMALL) {
            Ok((_, _, checked_scale)) => checked_scale,
            Err(err) => return Err(err),
          }
        } else {
          match impl_array_dynamic!(@validate_wide $mod, Self::SIGNED, limbs, scale, &Self::MAX_WIDE) {
            Ok(checked_scale) => checked_scale,
            Err(err) => return Err(err),
          }
        };
        Ok(Self::from_valid_parts(coefficient, checked_scale))
      }

      /// Consumes `self` and returns `(coefficient, scale)`.
      #[must_use]
      #[inline]
      pub const fn into_parts(self) -> ($int<B, [$limb; N]>, i32) {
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
    }

    impl<D, B, const N: usize> Default for DynamicDecimal<D, $int<B, [$limb; N]>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, [$limb; N]>, $int<B, [$limb; N]>>,
    {
      /// Returns `0` at scale `0`.
      #[inline]
      fn default() -> Self {
        Self::ZERO
      }
    }

    impl<D, B, const N: usize> sealed::Sealed for DynamicDecimal<D, $int<B, [$limb; N]>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, [$limb; N]>, $int<B, [$limb; N]>>,
    {
      #[cfg(feature = "borsh")]
      #[inline]
      fn borsh_serialize_row<W: ::borsh::io::Write>(&self, writer: &mut W) -> ::borsh::io::Result<()> {
        crate::borsh::dynamic::serialize_fixed(self, writer)
      }

      #[cfg(feature = "borsh")]
      #[inline]
      fn borsh_deserialize_row<Rd: ::borsh::io::Read>(reader: &mut Rd) -> ::borsh::io::Result<Self> {
        crate::borsh::dynamic::deserialize_fixed(reader)
      }

      #[cfg(feature = "parity-scale-codec")]
      #[inline]
      fn scale_fixed_size() -> Option<usize> {
        Some(<Self as sealed::FixedRow>::COEFF_BYTES + 4)
      }

      #[cfg(feature = "parity-scale-codec")]
      #[inline]
      fn scale_encoded_size(&self) -> usize {
        <Self as sealed::FixedRow>::COEFF_BYTES + 4
      }

      #[cfg(feature = "parity-scale-codec")]
      #[inline]
      fn scale_encode_to<O: ::parity_scale_codec::Output + ?Sized>(&self, out: &mut O) {
        crate::scale::dynamic::encode_to_fixed(self, out);
      }

      #[cfg(feature = "parity-scale-codec")]
      #[inline]
      fn scale_using_encoded<T, F: FnOnce(&[u8]) -> T>(&self, f: F) -> T {
        crate::scale::dynamic::using_encoded_fixed(self, f)
      }

      #[cfg(feature = "parity-scale-codec")]
      #[inline]
      fn scale_decode_row<I: ::parity_scale_codec::Input>(
        input: &mut I,
      ) -> Result<Self, ::parity_scale_codec::Error> {
        crate::scale::dynamic::decode_fixed(input)
      }

      #[cfg(feature = "rand")]
      #[inline]
      fn rand_span(
        low: &Self,
        high: &Self,
        inclusive: bool,
      ) -> Result<(Self, $int<B, [$limb; N]>, u32), ::rand::distr::uniform::Error> {
        crate::rand::dynamic::span_fixed(low, high, inclusive)
      }

      #[cfg(feature = "rand")]
      #[inline]
      fn rand_sample<RngT: ::rand::Rng + ?Sized>(
        low: &Self,
        span: &$int<B, [$limb; N]>,
        span_bits: u32,
        rng: &mut RngT,
      ) -> Self {
        crate::rand::dynamic::sample_fixed(low, span, span_bits, rng)
      }

      #[cfg(feature = "rand")]
      #[inline]
      fn rand_sample_single<RngT: ::rand::Rng + ?Sized>(
        low: &Self,
        high: &Self,
        inclusive: bool,
        rng: &mut RngT,
      ) -> Result<Self, ::rand::distr::uniform::Error> {
        crate::rand::dynamic::sample_single_fixed(low, high, inclusive, rng)
      }
    }

    #[cfg(any(
      feature = "postgres-types",
      feature = "borsh",
      feature = "parity-scale-codec",
      feature = "rkyv",
      feature = "rand"
    ))]
    impl<D, B, const N: usize> sealed::FixedRow for DynamicDecimal<D, $int<B, [$limb; N]>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, [$limb; N]>, $int<B, [$limb; N]>>,
    {
      #[cfg(any(
        feature = "borsh",
        feature = "parity-scale-codec",
        feature = "rkyv",
        feature = "rand"
      ))]
      const COEFF_BYTES: usize = core::mem::size_of::<[$limb; N]>();

      #[cfg(feature = "parity-scale-codec")]
      const HEAP_BYTES: Option<usize> = None;

      #[cfg(feature = "rkyv")]
      type ArchiveLen = <D as RowDigits<$int<B, [$limb; N]>, $int<B, [$limb; N]>>>::WireLen;

      #[cfg(any(
        feature = "borsh",
        feature = "parity-scale-codec",
        feature = "rkyv",
        feature = "rand"
      ))]
      #[inline]
      fn write_coeff_le(&self, dst: &mut [u8]) {
        impl_array_dynamic!(@write_limbs $limb, self.coefficient.as_limbs(), dst);
      }

      #[cfg(any(feature = "borsh", feature = "parity-scale-codec", feature = "rkyv"))]
      #[inline]
      fn validate_coeff_le(bytes: &[u8]) -> Result<(), DynamicDecimalError> {
        if bytes.len() != Self::COEFF_BYTES {
          return Err(DynamicDecimalError::OutOfRange);
        }
        let limbs = impl_array_dynamic!(@read_limbs $limb, bytes);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (negative, magnitude) =
            impl_array_dynamic!(@load_small $limb, Self::SIGNED, &limbs, B::U32);
          finish_u128(negative, magnitude, 0, Self::SIGNED, Self::MAX_SMALL).map(|_| ())
        } else {
          impl_array_dynamic!(@validate_wide $mod, Self::SIGNED, &limbs, 0, &Self::MAX_WIDE)
            .map(|_| ())
        }
      }

      #[cfg(any(
        feature = "borsh",
        feature = "parity-scale-codec",
        feature = "rkyv",
        feature = "rand"
      ))]
      #[inline]
      fn from_validated_coeff_le(bytes: &[u8], scale: i32) -> Self {
        let limbs = impl_array_dynamic!(@read_limbs $limb, bytes);
        Self::from_valid_parts($int::<B, [$limb; N]>::from_limbs(limbs), scale)
      }

      #[cfg(feature = "rand")]
      #[inline]
      fn raw_repr_from_le(bytes: &[u8]) -> $int<B, [$limb; N]> {
        let limbs = impl_array_dynamic!(@read_limbs $limb, bytes);
        $int::<B, [$limb; N]>::from_limbs(limbs)
      }

      #[cfg(feature = "rand")]
      #[inline]
      fn raw_repr_to_le(repr: &$int<B, [$limb; N]>, dst: &mut [u8]) {
        impl_array_dynamic!(@write_limbs $limb, repr.as_limbs(), dst);
      }

      #[cfg(feature = "rkyv")]
      #[inline]
      fn cmp_archive_fields(a: &[u8], b: &[u8]) -> core::cmp::Ordering {
        let va = Self::from_validated_coeff_le(a, read_archive_scale(a));
        let vb = Self::from_validated_coeff_le(b, read_archive_scale(b));
        va.compare(&vb)
      }

      #[cfg(feature = "rkyv")]
      #[inline]
      fn cmp_archive_value(a: &[u8], b: &Self) -> core::cmp::Ordering {
        Self::from_validated_coeff_le(a, read_archive_scale(a)).compare(b)
      }

      #[cfg(feature = "rkyv")]
      #[inline]
      fn hash_archive_field<H: core::hash::Hasher>(bytes: &[u8], state: &mut H) {
        let v = Self::from_validated_coeff_le(bytes, read_archive_scale(bytes));
        core::hash::Hash::hash(&v, state);
      }

      #[cfg(feature = "rkyv")]
      #[inline]
      fn fmt_archive_field(
        bytes: &[u8],
        debug: bool,
        f: &mut core::fmt::Formatter<'_>,
      ) -> core::fmt::Result {
        let v = Self::from_validated_coeff_le(bytes, read_archive_scale(bytes));
        if debug {
          core::fmt::Debug::fmt(&v, f)
        } else {
          core::fmt::Display::fmt(&v, f)
        }
      }
    }

    impl<D, B, const N: usize> VariableScale for DynamicDecimal<D, $int<B, [$limb; N]>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, [$limb; N]>, $int<B, [$limb; N]>>,
    {
      variable_scale_body!($int<B, [$limb; N]>);
    }

    impl<D, B, const N: usize> ConstVariableScale for DynamicDecimal<D, $int<B, [$limb; N]>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, [$limb; N]>, $int<B, [$limb; N]>>,
    {
      const ZERO: Self = Self::ZERO;
      const ONE: Self = Self::ONE;
    }
  )+};
  (@unit u32) => {
    unit_u32::<N>()
  };
  (@unit u64) => {
    unit_u64::<N>()
  };
  (@write_limbs u32, $limbs:expr, $dst:expr) => {
    write_limbs_u32($limbs, $dst)
  };
  (@write_limbs u64, $limbs:expr, $dst:expr) => {
    write_limbs_u64($limbs, $dst)
  };
  (@read_limbs u32, $bytes:expr) => {
    read_limbs_u32::<N>($bytes)
  };
  (@read_limbs u64, $bytes:expr) => {
    read_limbs_u64::<N>($bytes)
  };
  (@load_small u32, $signed:expr, $limbs:expr, $bits:expr) => {
    load_small_u32($signed, $limbs, $bits)
  };
  (@load_small u64, $signed:expr, $limbs:expr, $bits:expr) => {
    load_small_u64($signed, $limbs, $bits)
  };
  (@validate_wide b32, $signed:expr, $limbs:expr, $scale:expr, $max:expr) => {
    validate_b32($signed, $limbs, $scale, $max)
  };
  (@validate_wide b64, $signed:expr, $limbs:expr, $scale:expr, $max:expr) => {
    validate_b64($signed, $limbs, $scale, $max)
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
dynamic_array_shapes!(impl_array_dynamic);
