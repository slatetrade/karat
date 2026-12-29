//! Heap-backed [`DynamicDecimal`] storages (`Box`, `Rc`, `Arc`, and `triomphe::Arc`) over full
//! `u32` and `u64` limb arrays through 1024 bits.
//!
//! Validation runs on borrowed limbs via [`ArrayInteger::as_limbs`] before any allocation is
//! constructed, and [`VariableScale::from_parts`] retains the caller's allocation on success.

use core::{borrow::Borrow, cmp::Ordering, num::NonZeroU32};
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use super::{
  DecimalLimits, DynamicDecimal, DynamicDecimalError, VariableScale,
  rows::dynamic_rows,
  storage::{
    finish_u128, load_signed_u32_small, load_signed_u64_small, load_unsigned_u32_small,
    load_unsigned_u64_small, pack_b32, pack_b64, pack_u32_small, pack_u64_small, unit_u32,
    unit_u64, validate_signed_b32, validate_signed_b64, validate_unsigned_b32,
    validate_unsigned_b64,
  },
  traits::sealed,
};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::width::{ArrayLimb, ArrayRepr};
use crate::{
  BinaryFloat, Decimal, Int, RoundingMode, Scaled, Uint, int,
  integer::{ArrayInteger, DecimalInteger, FromLimbs},
  layout::{Layout, LayoutDigits, Storage},
  width::{Canonical, FillsRepr},
};

macro_rules! impl_heap_dynamic {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_dynamic!(
      @row $pointer, [$cfg], $bound, $sign, $int, $bits, $limb, $mod, $tier, $n, $cap
    );
  )+};
  (
    @row $pointer:ident, [$cfg:meta], layout, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $mod:ident, $tier:ident, $n:literal, $cap:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      /// Maximum number of decimal coefficient digits, including trailing zeros.
      pub const DIGITS: u32 =
        <(D, U0) as LayoutDigits<$int<B, $pointer<[$limb; $n]>>>>::DIGITS;

      impl_heap_dynamic!(@body $pointer, $sign, $int, $bits, $limb, $mod, $tier, $n);
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> Default for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      /// Returns `0` at scale `0`.
      #[inline]
      fn default() -> Self {
        Self::zero()
      }
    }

    impl<D, B> sealed::Sealed for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
    }

    #[cfg(feature = "postgres-types")]
    impl<D, B> sealed::FixedRow for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> VariableScale for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      impl_heap_dynamic!(@variable_scale_body $int<B, $pointer<[$limb; $n]>>);
    }
  };
  (
    @row $pointer:ident, [$cfg:meta], cap, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $mod:ident, $tier:ident, $n:literal, $cap:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      /// Maximum number of decimal coefficient digits, including trailing zeros.
      pub const DIGITS: u32 = D::U32;

      impl_heap_dynamic!(@body $pointer, $sign, $int, $bits, $limb, $mod, $tier, $n);
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> Default for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      /// Returns `0` at scale `0`.
      #[inline]
      fn default() -> Self {
        Self::zero()
      }
    }

    impl<D, B> sealed::Sealed for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
    }

    #[cfg(feature = "postgres-types")]
    impl<D, B> sealed::FixedRow for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> VariableScale for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      impl_heap_dynamic!(@variable_scale_body $int<B, $pointer<[$limb; $n]>>);
    }
  };
  (
    @body $pointer:ident, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $mod:ident, $tier:ident, $n:literal
  ) => {
    /// Whether negative numbers are representable in this storage.
    pub const SIGNED: bool = impl_heap_dynamic!(@is_signed $sign);

    impl_heap_dynamic!(@max_mag $tier, $limb, $mod, $n);

    /// Returns `0` at scale `0`, allocating the heap coefficient once.
    #[must_use]
    #[inline]
    pub fn zero() -> Self {
      Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(
          impl_heap_dynamic!(@zero_limbs $tier, $limb, $n),
        ),
        0,
      )
    }

    /// Returns `1` at scale `0`, allocating the heap coefficient once.
    #[must_use]
    #[inline]
    pub fn one() -> Self {
      Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(
          impl_heap_dynamic!(@one_limbs $tier, $limb, $n),
        ),
        0,
      )
    }

    /// Checks that `|coefficient| <= 10^DIGITS - 1` and retains `coefficient` (including its heap
    /// allocation) paired with `scale`.
    ///
    /// Zero retains `scale` and has no sign.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::OutOfRange`] if `|coefficient|` exceeds `10^DIGITS - 1`,
    /// without allocating.
    #[inline]
    pub fn from_parts(
      coefficient: $int<B, $pointer<[$limb; $n]>>,
      scale: i32,
    ) -> Result<Self, DynamicDecimalError> {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&coefficient);
      let checked_scale = impl_heap_dynamic!(@validate $tier, $sign, $limb, $bits, limbs, scale)?;
      Ok(Self::from_valid_parts(coefficient, checked_scale))
    }

    /// Consumes `self` and moves `(coefficient, scale)` out without cloning or reallocating.
    #[must_use]
    #[inline]
    pub fn into_parts(self) -> ($int<B, $pointer<[$limb; $n]>>, i32) {
      (self.coefficient, self.scale)
    }

    /// Returns `true` if the value is zero at any scale.
    #[must_use]
    #[inline]
    pub fn is_zero(&self) -> bool {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      int::unsigned::$mod::is_zero(limbs)
    }

    /// Returns `true` if the value is strictly less than zero.
    #[must_use]
    #[inline]
    pub fn is_negative(&self) -> bool {
      impl_heap_dynamic!(@is_negative $sign, $int, $pointer, $limb, $mod, $n, &self.coefficient)
    }

    /// Returns `true` if the value is strictly greater than zero.
    #[must_use]
    #[inline]
    pub fn is_positive(&self) -> bool {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      impl_heap_dynamic!(@is_positive $sign, $mod, limbs)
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
    finish_u128(negative, magnitude, $scale as i64, true, Self::MAX_MAG)
      .map(|(_, _, checked_scale)| checked_scale)
  }};
  (@validate small, unsigned, u32, $_bits:literal, $limbs:ident, $scale:ident) => {{
    let (negative, magnitude) = load_unsigned_u32_small($limbs);
    finish_u128(negative, magnitude, $scale as i64, false, Self::MAX_MAG)
      .map(|(_, _, checked_scale)| checked_scale)
  }};
  (@validate small, signed, u64, $bits:literal, $limbs:ident, $scale:ident) => {{
    let (negative, magnitude) = load_signed_u64_small($limbs, $bits);
    finish_u128(negative, magnitude, $scale as i64, true, Self::MAX_MAG)
      .map(|(_, _, checked_scale)| checked_scale)
  }};
  (@validate small, unsigned, u64, $_bits:literal, $limbs:ident, $scale:ident) => {{
    let (negative, magnitude) = load_unsigned_u64_small($limbs);
    finish_u128(negative, magnitude, $scale as i64, false, Self::MAX_MAG)
      .map(|(_, _, checked_scale)| checked_scale)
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
  (@is_negative signed, $int:ident, $pointer:ident, $limb:ident, $mod:ident, $n:literal, $coeff:expr) => {
    int::signed::$mod::is_negative(
      <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs($coeff),
    )
  };
  (@is_negative unsigned, $_int:ident, $_pointer:ident, $_limb:ident, $_mod:ident, $_n:literal, $_coeff:expr) => {
    false
  };
  (@is_positive signed, $mod:ident, $limbs:expr) => {
    int::signed::$mod::is_positive($limbs)
  };
  (@is_positive unsigned, $mod:ident, $limbs:expr) => {
    !int::unsigned::$mod::is_zero($limbs)
  };
}

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_dynamic, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_dynamic, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_dynamic,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_dynamic,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);

#[cfg(any(feature = "std", feature = "alloc"))]
impl<D, B, L, const N: usize> DynamicDecimal<D, Int<B, Box<[L; N]>>>
where
  B: FillsRepr<[L; N]>,
  L: ArrayLimb,
  [L; N]: ArrayRepr,
{
  /// Overwrites this boxed decimal's limbs and scale in place with already validated parts.
  #[inline]
  pub(super) fn store_valid_parts(&mut self, limbs: &[L; N], scale: i32) {
    self.coefficient.store_checked(limbs);
    self.scale = scale;
  }

  /// Reuses `self`'s boxed allocation to publish already validated limbs and scale.
  #[inline]
  pub(super) fn reuse_valid_parts(self, limbs: [L; N], scale: i32) -> Self {
    let mut boxed: Box<[L; N]> = self.coefficient.into();
    *boxed = limbs;
    Self::from_valid_parts(Int::from(boxed), scale)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<D, B, L, const N: usize> DynamicDecimal<D, Uint<B, Box<[L; N]>>>
where
  B: FillsRepr<[L; N]>,
  L: ArrayLimb,
  [L; N]: ArrayRepr,
{
  /// Overwrites this boxed decimal's limbs and scale in place with already validated parts.
  #[inline]
  pub(super) fn store_valid_parts(&mut self, limbs: &[L; N], scale: i32) {
    self.coefficient.store_checked(limbs);
    self.scale = scale;
  }

  /// Reuses `self`'s boxed allocation to publish already validated limbs and scale.
  #[inline]
  pub(super) fn reuse_valid_parts(self, limbs: [L; N], scale: i32) -> Self {
    let mut boxed: Box<[L; N]> = self.coefficient.into();
    *boxed = limbs;
    Self::from_valid_parts(Uint::from(boxed), scale)
  }
}

/// Boxed dynamic decimals own heap storage and therefore do not implement `Copy`.
///
/// ```
/// use karat::{
///   DynamicDecimal, Int,
///   typenum::{U76, U256},
/// };
///
/// let value = DynamicDecimal::<U76, Int<U256, Box<[u64; 4]>>>::zero();
/// assert!(value.is_zero());
/// ```
///
/// ```compile_fail,E0277
/// use karat::{
///   DynamicDecimal, Int,
///   typenum::{U76, U256},
/// };
///
/// fn assert_copy<T: Copy>(_: T) {}
///
/// let value = DynamicDecimal::<U76, Int<U256, Box<[u64; 4]>>>::zero();
/// assert_copy(value);
/// ```
#[cfg(all(doctest, any(feature = "std", feature = "alloc")))]
mod boxed_not_copy {}
