//! `num-traits` implementations for [`Decimal`], [`Scaled`], and [`Rounded`].

use core::str::FromStr;

use ::num_traits::{
  Bounded, CheckedAdd, CheckedDiv, CheckedMul, CheckedNeg, CheckedRem, CheckedSub, ConstOne,
  ConstZero, FromPrimitive, Num, One, Pow, Saturating as NumSaturating, SaturatingAdd,
  SaturatingMul, SaturatingSub, Signed, ToPrimitive, Unsigned, Zero,
};

use crate::{
  ConstDecimalOne, ConstFixedDecimal, Decimal, DecimalFloat, DecimalOne, FixedDecimal, ParseError,
  ParseErrorKind, Rounded, RoundingMode, RoundingPolicy, Scaled, SignedFixedDecimal,
  UnsignedFixedDecimal,
  decimal::{decimal_fraction_scale, mul_round_coeff, overflow},
  layout::{InlineCore, InlineStorage, Layout, Storage, Token},
};

/// Truncates `value` toward zero and converts its integral part into `Target`, returning `None`
/// if the integral part is outside `Target`'s range.
#[inline]
fn decimal_to_int<I, F, R, Target>(value: &Decimal<I, F, R>) -> Option<Target>
where
  R: Storage,
  (I, F): Layout<R>,
  Target: InlineCore,
{
  let coeff = value.repr.twin(Token::new());
  let frac = Decimal::<I, F, R>::FRACTION;
  let int_part = if frac == 0 {
    coeff
  } else if Decimal::<I, F, R>::INTEGRAL == 0 {
    0u64.convert(Token::new())
  } else {
    coeff.div_rem_pow10(frac, Token::new()).0
  };
  int_part.checked_convert(Token::new())
}

/// Converts an exact primitive integer into `Decimal<I, F, R>`, returning `None` if it is
/// negative for an unsigned storage or exceeds `Integral` digits.
#[inline]
fn decimal_from_int<I, F, R, Src>(value: Src) -> Option<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
  Src: InlineCore,
{
  if Decimal::<I, F, R>::INTEGRAL == 0 {
    return value.is_zero(Token::new()).then(|| {
      let zero: R::Inline = 0u64.convert(Token::new());
      Decimal::from_coeff(R::from_twin(zero, Token::new()))
    });
  }
  let coeff: R::Inline = value.checked_convert(Token::new())?;
  let scaled = coeff.checked_mul_pow10(Decimal::<I, F, R>::FRACTION, Token::new())?;
  if scaled.within_layout::<(I, F), R>(Token::new()) {
    Some(Decimal::from_coeff(R::from_twin(scaled, Token::new())))
  } else {
    None
  }
}

/// Raises an inline decimal to `exp` by binary exponentiation under policy `P::MODE`, panicking
/// on overflow (including `exp == 0` when `Integral == 0` cannot represent `1`).
#[track_caller]
fn pow_rounded_inline<I, F, R, P>(
  mut base: Decimal<I, F, R::Inline>,
  mut exp: u32,
) -> Decimal<I, F, R::Inline>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  if exp == 0 {
    if Decimal::<I, F, R>::INTEGRAL == 0 {
      overflow::mul();
    }
    let one: R::Inline = 1u64
      .convert::<R::Inline>(Token::new())
      .mul_pow10(Decimal::<I, F, R>::FRACTION, Token::new());
    return Decimal::from_coeff(one);
  }
  while exp & 1 == 0 {
    base = match mul_round_coeff::<I, F, R>(base.repr, base.repr, P::MODE) {
      Some(prod) => prod,
      None => overflow::mul(),
    };
    exp >>= 1;
  }
  if exp == 1 {
    return base;
  }
  let mut acc = base;
  exp >>= 1;
  while exp > 0 {
    base = match mul_round_coeff::<I, F, R>(base.repr, base.repr, P::MODE) {
      Some(prod) => prod,
      None => overflow::mul(),
    };
    if exp & 1 == 1 {
      acc = match mul_round_coeff::<I, F, R>(acc.repr, base.repr, P::MODE) {
        Some(prod) => prod,
        None => overflow::mul(),
      };
    }
    exp >>= 1;
  }
  acc
}

// ============================================================================
// Bare `Decimal<I, F, R>`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R> Zero for Decimal<I, F, R>
where
  Self: FixedDecimal,
{
  #[inline]
  fn zero() -> Self {
    <Self as FixedDecimal>::zero()
  }

  #[inline]
  fn is_zero(&self) -> bool {
    <Self as FixedDecimal>::is_zero(self)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R> ConstZero for Decimal<I, F, R>
where
  Self: ConstFixedDecimal,
{
  const ZERO: Self = <Self as ConstFixedDecimal>::ZERO;
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R> Bounded for Decimal<I, F, R>
where
  Self: FixedDecimal,
{
  #[inline]
  fn min_value() -> Self {
    <Self as FixedDecimal>::min_value()
  }

  #[inline]
  fn max_value() -> Self {
    <Self as FixedDecimal>::max_value()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R> CheckedAdd for Decimal<I, F, R>
where
  Self: FixedDecimal,
{
  #[inline]
  fn checked_add(&self, v: &Self) -> Option<Self> {
    <Self as FixedDecimal>::checked_add(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R> CheckedSub for Decimal<I, F, R>
where
  Self: FixedDecimal,
{
  #[inline]
  fn checked_sub(&self, v: &Self) -> Option<Self> {
    <Self as FixedDecimal>::checked_sub(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R> CheckedNeg for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn checked_neg(&self) -> Option<Self> {
    let negated = self.repr.twin(Token::new()).checked_neg(Token::new())?;
    Some(Self::from_coeff(R::from_twin(negated, Token::new())))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R> NumSaturating for Decimal<I, F, R>
where
  Self: FixedDecimal,
{
  #[inline]
  fn saturating_add(self, v: Self) -> Self {
    <Self as FixedDecimal>::saturating_add(&self, &v)
  }

  #[inline]
  fn saturating_sub(self, v: Self) -> Self {
    <Self as FixedDecimal>::saturating_sub(&self, &v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R> SaturatingAdd for Decimal<I, F, R>
where
  Self: FixedDecimal,
{
  #[inline]
  fn saturating_add(&self, v: &Self) -> Self {
    <Self as FixedDecimal>::saturating_add(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R> SaturatingSub for Decimal<I, F, R>
where
  Self: FixedDecimal,
{
  #[inline]
  fn saturating_sub(&self, v: &Self) -> Self {
    <Self as FixedDecimal>::saturating_sub(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R> ToPrimitive for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
  Self: DecimalFloat,
{
  #[inline]
  fn to_isize(&self) -> Option<isize> {
    decimal_to_int::<I, F, R, i128>(self).and_then(|v| isize::try_from(v).ok())
  }

  #[inline]
  fn to_i8(&self) -> Option<i8> {
    decimal_to_int(self)
  }

  #[inline]
  fn to_i16(&self) -> Option<i16> {
    decimal_to_int(self)
  }

  #[inline]
  fn to_i32(&self) -> Option<i32> {
    decimal_to_int(self)
  }

  #[inline]
  fn to_i64(&self) -> Option<i64> {
    decimal_to_int(self)
  }

  #[inline]
  fn to_i128(&self) -> Option<i128> {
    decimal_to_int(self)
  }

  #[inline]
  fn to_usize(&self) -> Option<usize> {
    decimal_to_int::<I, F, R, u128>(self).and_then(|v| usize::try_from(v).ok())
  }

  #[inline]
  fn to_u8(&self) -> Option<u8> {
    decimal_to_int(self)
  }

  #[inline]
  fn to_u16(&self) -> Option<u16> {
    decimal_to_int(self)
  }

  #[inline]
  fn to_u32(&self) -> Option<u32> {
    decimal_to_int(self)
  }

  #[inline]
  fn to_u64(&self) -> Option<u64> {
    decimal_to_int(self)
  }

  #[inline]
  fn to_u128(&self) -> Option<u128> {
    decimal_to_int(self)
  }

  #[inline]
  fn to_f32(&self) -> Option<f32> {
    let value = <Self as DecimalFloat>::to_f32(self);
    value.is_finite().then_some(value)
  }

  #[inline]
  fn to_f64(&self) -> Option<f64> {
    Some(<Self as DecimalFloat>::to_f64(self))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R> FromPrimitive for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
  Self: DecimalFloat,
{
  #[inline]
  fn from_isize(n: isize) -> Option<Self> {
    decimal_from_int(i128::try_from(n).ok()?)
  }

  #[inline]
  fn from_i8(n: i8) -> Option<Self> {
    decimal_from_int(n)
  }

  #[inline]
  fn from_i16(n: i16) -> Option<Self> {
    decimal_from_int(n)
  }

  #[inline]
  fn from_i32(n: i32) -> Option<Self> {
    decimal_from_int(n)
  }

  #[inline]
  fn from_i64(n: i64) -> Option<Self> {
    decimal_from_int(n)
  }

  #[inline]
  fn from_i128(n: i128) -> Option<Self> {
    decimal_from_int(n)
  }

  #[inline]
  fn from_usize(n: usize) -> Option<Self> {
    decimal_from_int(u128::try_from(n).ok()?)
  }

  #[inline]
  fn from_u8(n: u8) -> Option<Self> {
    decimal_from_int(n)
  }

  #[inline]
  fn from_u16(n: u16) -> Option<Self> {
    decimal_from_int(n)
  }

  #[inline]
  fn from_u32(n: u32) -> Option<Self> {
    decimal_from_int(n)
  }

  #[inline]
  fn from_u64(n: u64) -> Option<Self> {
    decimal_from_int(n)
  }

  #[inline]
  fn from_u128(n: u128) -> Option<Self> {
    decimal_from_int(n)
  }

  #[inline]
  fn from_f32(n: f32) -> Option<Self> {
    <Self as DecimalFloat>::round_from_f32(n, RoundingMode::HalfEven).ok()
  }

  #[inline]
  fn from_f64(n: f64) -> Option<Self> {
    <Self as DecimalFloat>::round_from_f64(n, RoundingMode::HalfEven).ok()
  }
}

// ============================================================================
// Bare `Scaled<D>`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D> Zero for Scaled<D>
where
  Self: FixedDecimal,
{
  #[inline]
  fn zero() -> Self {
    <Self as FixedDecimal>::zero()
  }

  #[inline]
  fn is_zero(&self) -> bool {
    <Self as FixedDecimal>::is_zero(self)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D> ConstZero for Scaled<D>
where
  Self: ConstFixedDecimal,
{
  const ZERO: Self = <Self as ConstFixedDecimal>::ZERO;
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D> Bounded for Scaled<D>
where
  Self: FixedDecimal,
{
  #[inline]
  fn min_value() -> Self {
    <Self as FixedDecimal>::min_value()
  }

  #[inline]
  fn max_value() -> Self {
    <Self as FixedDecimal>::max_value()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D> CheckedAdd for Scaled<D>
where
  Self: FixedDecimal,
{
  #[inline]
  fn checked_add(&self, v: &Self) -> Option<Self> {
    <Self as FixedDecimal>::checked_add(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D> CheckedSub for Scaled<D>
where
  Self: FixedDecimal,
{
  #[inline]
  fn checked_sub(&self, v: &Self) -> Option<Self> {
    <Self as FixedDecimal>::checked_sub(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D: CheckedNeg> CheckedNeg for Scaled<D> {
  #[inline]
  fn checked_neg(&self) -> Option<Self> {
    self
      .value()
      .checked_neg()
      .map(|v| Self::new(v, self.scale()))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D> NumSaturating for Scaled<D>
where
  Self: FixedDecimal,
{
  #[inline]
  fn saturating_add(self, v: Self) -> Self {
    <Self as FixedDecimal>::saturating_add(&self, &v)
  }

  #[inline]
  fn saturating_sub(self, v: Self) -> Self {
    <Self as FixedDecimal>::saturating_sub(&self, &v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D> SaturatingAdd for Scaled<D>
where
  Self: FixedDecimal,
{
  #[inline]
  fn saturating_add(&self, v: &Self) -> Self {
    <Self as FixedDecimal>::saturating_add(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D> SaturatingSub for Scaled<D>
where
  Self: FixedDecimal,
{
  #[inline]
  fn saturating_sub(&self, v: &Self) -> Self {
    <Self as FixedDecimal>::saturating_sub(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D: ToPrimitive> ToPrimitive for Scaled<D> {
  #[inline]
  fn to_isize(&self) -> Option<isize> {
    self.value().to_isize()
  }

  #[inline]
  fn to_i8(&self) -> Option<i8> {
    self.value().to_i8()
  }

  #[inline]
  fn to_i16(&self) -> Option<i16> {
    self.value().to_i16()
  }

  #[inline]
  fn to_i32(&self) -> Option<i32> {
    self.value().to_i32()
  }

  #[inline]
  fn to_i64(&self) -> Option<i64> {
    self.value().to_i64()
  }

  #[inline]
  fn to_i128(&self) -> Option<i128> {
    self.value().to_i128()
  }

  #[inline]
  fn to_usize(&self) -> Option<usize> {
    self.value().to_usize()
  }

  #[inline]
  fn to_u8(&self) -> Option<u8> {
    self.value().to_u8()
  }

  #[inline]
  fn to_u16(&self) -> Option<u16> {
    self.value().to_u16()
  }

  #[inline]
  fn to_u32(&self) -> Option<u32> {
    self.value().to_u32()
  }

  #[inline]
  fn to_u64(&self) -> Option<u64> {
    self.value().to_u64()
  }

  #[inline]
  fn to_u128(&self) -> Option<u128> {
    self.value().to_u128()
  }

  #[inline]
  fn to_f32(&self) -> Option<f32> {
    self.value().to_f32()
  }

  #[inline]
  fn to_f64(&self) -> Option<f64> {
    self.value().to_f64()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D: FromPrimitive> FromPrimitive for Scaled<D>
where
  Self: DecimalFloat,
{
  #[inline]
  fn from_isize(n: isize) -> Option<Self> {
    D::from_isize(n).map(|v| Self::new(v, 0))
  }

  #[inline]
  fn from_i8(n: i8) -> Option<Self> {
    D::from_i8(n).map(|v| Self::new(v, 0))
  }

  #[inline]
  fn from_i16(n: i16) -> Option<Self> {
    D::from_i16(n).map(|v| Self::new(v, 0))
  }

  #[inline]
  fn from_i32(n: i32) -> Option<Self> {
    D::from_i32(n).map(|v| Self::new(v, 0))
  }

  #[inline]
  fn from_i64(n: i64) -> Option<Self> {
    D::from_i64(n).map(|v| Self::new(v, 0))
  }

  #[inline]
  fn from_i128(n: i128) -> Option<Self> {
    D::from_i128(n).map(|v| Self::new(v, 0))
  }

  #[inline]
  fn from_usize(n: usize) -> Option<Self> {
    D::from_usize(n).map(|v| Self::new(v, 0))
  }

  #[inline]
  fn from_u8(n: u8) -> Option<Self> {
    D::from_u8(n).map(|v| Self::new(v, 0))
  }

  #[inline]
  fn from_u16(n: u16) -> Option<Self> {
    D::from_u16(n).map(|v| Self::new(v, 0))
  }

  #[inline]
  fn from_u32(n: u32) -> Option<Self> {
    D::from_u32(n).map(|v| Self::new(v, 0))
  }

  #[inline]
  fn from_u64(n: u64) -> Option<Self> {
    D::from_u64(n).map(|v| Self::new(v, 0))
  }

  #[inline]
  fn from_u128(n: u128) -> Option<Self> {
    D::from_u128(n).map(|v| Self::new(v, 0))
  }

  #[inline]
  fn from_f32(n: f32) -> Option<Self> {
    <Self as DecimalFloat>::round_from_f32(n, RoundingMode::HalfEven).ok()
  }

  #[inline]
  fn from_f64(n: f64) -> Option<Self> {
    <Self as DecimalFloat>::round_from_f64(n, RoundingMode::HalfEven).ok()
  }
}

// ============================================================================
// Generic `Rounded<D, P>` delegations (no closed-ring operators needed)
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D: Bounded, P> Bounded for Rounded<D, P> {
  #[inline]
  fn min_value() -> Self {
    Self::new(D::min_value())
  }

  #[inline]
  fn max_value() -> Self {
    Self::new(D::max_value())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D: CheckedNeg, P> CheckedNeg for Rounded<D, P> {
  #[inline]
  fn checked_neg(&self) -> Option<Self> {
    self.as_inner().checked_neg().map(Self::new)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D: ToPrimitive, P> ToPrimitive for Rounded<D, P> {
  #[inline]
  fn to_isize(&self) -> Option<isize> {
    self.as_inner().to_isize()
  }

  #[inline]
  fn to_i8(&self) -> Option<i8> {
    self.as_inner().to_i8()
  }

  #[inline]
  fn to_i16(&self) -> Option<i16> {
    self.as_inner().to_i16()
  }

  #[inline]
  fn to_i32(&self) -> Option<i32> {
    self.as_inner().to_i32()
  }

  #[inline]
  fn to_i64(&self) -> Option<i64> {
    self.as_inner().to_i64()
  }

  #[inline]
  fn to_i128(&self) -> Option<i128> {
    self.as_inner().to_i128()
  }

  #[inline]
  fn to_usize(&self) -> Option<usize> {
    self.as_inner().to_usize()
  }

  #[inline]
  fn to_u8(&self) -> Option<u8> {
    self.as_inner().to_u8()
  }

  #[inline]
  fn to_u16(&self) -> Option<u16> {
    self.as_inner().to_u16()
  }

  #[inline]
  fn to_u32(&self) -> Option<u32> {
    self.as_inner().to_u32()
  }

  #[inline]
  fn to_u64(&self) -> Option<u64> {
    self.as_inner().to_u64()
  }

  #[inline]
  fn to_u128(&self) -> Option<u128> {
    self.as_inner().to_u128()
  }

  #[inline]
  fn to_f32(&self) -> Option<f32> {
    self.as_inner().to_f32()
  }

  #[inline]
  fn to_f64(&self) -> Option<f64> {
    self.as_inner().to_f64()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D: FromPrimitive + DecimalFloat, P: RoundingPolicy> FromPrimitive for Rounded<D, P> {
  #[inline]
  fn from_isize(n: isize) -> Option<Self> {
    D::from_isize(n).map(Self::new)
  }

  #[inline]
  fn from_i8(n: i8) -> Option<Self> {
    D::from_i8(n).map(Self::new)
  }

  #[inline]
  fn from_i16(n: i16) -> Option<Self> {
    D::from_i16(n).map(Self::new)
  }

  #[inline]
  fn from_i32(n: i32) -> Option<Self> {
    D::from_i32(n).map(Self::new)
  }

  #[inline]
  fn from_i64(n: i64) -> Option<Self> {
    D::from_i64(n).map(Self::new)
  }

  #[inline]
  fn from_i128(n: i128) -> Option<Self> {
    D::from_i128(n).map(Self::new)
  }

  #[inline]
  fn from_usize(n: usize) -> Option<Self> {
    D::from_usize(n).map(Self::new)
  }

  #[inline]
  fn from_u8(n: u8) -> Option<Self> {
    D::from_u8(n).map(Self::new)
  }

  #[inline]
  fn from_u16(n: u16) -> Option<Self> {
    D::from_u16(n).map(Self::new)
  }

  #[inline]
  fn from_u32(n: u32) -> Option<Self> {
    D::from_u32(n).map(Self::new)
  }

  #[inline]
  fn from_u64(n: u64) -> Option<Self> {
    D::from_u64(n).map(Self::new)
  }

  #[inline]
  fn from_u128(n: u128) -> Option<Self> {
    D::from_u128(n).map(Self::new)
  }

  #[inline]
  fn from_f32(n: f32) -> Option<Self> {
    <D as DecimalFloat>::round_from_f32(n, P::MODE)
      .ok()
      .map(Self::new)
  }

  #[inline]
  fn from_f64(n: f64) -> Option<Self> {
    <D as DecimalFloat>::round_from_f64(n, P::MODE)
      .ok()
      .map(Self::new)
  }
}

// ============================================================================
// `Rounded<Decimal<I, F, R>, P>` closed-ring traits
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> Zero for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[inline]
  fn zero() -> Self {
    Self::new(Decimal::from_inline(FixedDecimal::zero()))
  }

  #[inline]
  fn set_zero(&mut self) {
    let zero: R::Inline = 0u64.convert(Token::new());
    self.as_inner_mut().repr.set_twin(zero, Token::new());
  }

  #[inline]
  fn is_zero(&self) -> bool {
    self
      .as_inner()
      .repr
      .twin(Token::new())
      .is_zero(Token::new())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> ConstZero for Rounded<Decimal<I, F, R>, P>
where
  R: InlineStorage,
  Decimal<I, F, R>: ConstFixedDecimal,
{
  const ZERO: Self = Self::new(<Decimal<I, F, R> as ConstFixedDecimal>::ZERO);
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> One for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R::Inline>: DecimalOne,
  P: RoundingPolicy,
{
  #[inline]
  fn one() -> Self {
    Self::new(Decimal::from_inline(DecimalOne::one()))
  }

  #[inline]
  fn set_one(&mut self) {
    let one = <Decimal<I, F, R::Inline> as DecimalOne>::one();
    self.as_inner_mut().repr.set_twin(one.repr, Token::new());
  }

  #[inline]
  fn is_one(&self) -> bool
  where
    Self: PartialEq,
  {
    self.as_inner().to_inline() == <Decimal<I, F, R::Inline> as DecimalOne>::one()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> ConstOne for Rounded<Decimal<I, F, R>, P>
where
  R: InlineStorage,
  (I, F): Layout<R>,
  Decimal<I, F, R>: ConstDecimalOne,
  P: RoundingPolicy,
{
  const ONE: Self = Self::new(<Decimal<I, F, R> as ConstDecimalOne>::ONE);
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> Num for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R::Inline>: DecimalOne,
  P: RoundingPolicy,
{
  type FromStrRadixErr = ParseError;

  #[inline]
  fn from_str_radix(str: &str, radix: u32) -> Result<Self, Self::FromStrRadixErr> {
    if radix != 10 {
      return Err(ParseError::new(ParseErrorKind::InvalidSyntax));
    }
    <Decimal<I, F, R::Inline> as FromStr>::from_str(str)
      .map(Decimal::from_inline)
      .map(Self::new)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> Unsigned for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R::Inline>: UnsignedFixedDecimal + DecimalOne,
  P: RoundingPolicy,
{
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> Signed for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R::Inline>: SignedFixedDecimal + DecimalOne,
  P: RoundingPolicy,
{
  #[inline]
  fn abs(&self) -> Self {
    Self::new(Decimal::from_inline(SignedFixedDecimal::abs(
      &self.as_inner().to_inline(),
    )))
  }

  #[inline]
  #[track_caller]
  fn abs_sub(&self, other: &Self) -> Self {
    if self <= other {
      <Self as Zero>::zero()
    } else {
      self - other
    }
  }

  #[inline]
  fn signum(&self) -> Self {
    let inline = self.as_inner().to_inline();
    if FixedDecimal::is_positive(&inline) {
      <Self as One>::one()
    } else if SignedFixedDecimal::is_negative(&inline) {
      Self::new(Decimal::from_inline(SignedFixedDecimal::neg(
        &<Decimal<I, F, R::Inline> as DecimalOne>::one(),
      )))
    } else {
      <Self as Zero>::zero()
    }
  }

  #[inline]
  fn is_positive(&self) -> bool {
    FixedDecimal::is_positive(&self.as_inner().to_inline())
  }

  #[inline]
  fn is_negative(&self) -> bool {
    SignedFixedDecimal::is_negative(&self.as_inner().to_inline())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> CheckedAdd for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[inline]
  fn checked_add(&self, v: &Self) -> Option<Self> {
    Self::checked_add(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> CheckedSub for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[inline]
  fn checked_sub(&self, v: &Self) -> Option<Self> {
    Self::checked_sub(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> CheckedMul for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  #[inline]
  fn checked_mul(&self, v: &Self) -> Option<Self> {
    Self::checked_mul(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> CheckedDiv for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  #[inline]
  fn checked_div(&self, v: &Self) -> Option<Self> {
    Self::checked_div(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> CheckedRem for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[inline]
  fn checked_rem(&self, v: &Self) -> Option<Self> {
    Self::checked_rem(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> NumSaturating for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[inline]
  fn saturating_add(self, v: Self) -> Self {
    <Self as SaturatingAdd>::saturating_add(&self, &v)
  }

  #[inline]
  fn saturating_sub(self, v: Self) -> Self {
    <Self as SaturatingSub>::saturating_sub(&self, &v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> SaturatingAdd for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[inline]
  fn saturating_add(&self, v: &Self) -> Self {
    let sum = FixedDecimal::saturating_add(&self.as_inner().to_inline(), &v.as_inner().to_inline());
    Self::new(Decimal::from_inline(sum))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> SaturatingSub for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[inline]
  fn saturating_sub(&self, v: &Self) -> Self {
    let diff =
      FixedDecimal::saturating_sub(&self.as_inner().to_inline(), &v.as_inner().to_inline());
    Self::new(Decimal::from_inline(diff))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> SaturatingMul for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R::Inline>: FixedDecimal,
  P: RoundingPolicy,
{
  #[inline]
  fn saturating_mul(&self, v: &Self) -> Self {
    let lhs = self.as_inner().repr.twin(Token::new());
    let rhs = v.as_inner().repr.twin(Token::new());
    match mul_round_coeff::<I, F, R>(lhs, rhs, P::MODE) {
      Some(prod) => Self::new(Decimal::from_inline(prod)),
      None => {
        let neg = lhs.is_negative(Token::new()) ^ rhs.is_negative(Token::new());
        let bound = if neg {
          <Decimal<I, F, R::Inline> as FixedDecimal>::min_value()
        } else {
          <Decimal<I, F, R::Inline> as FixedDecimal>::max_value()
        };
        Self::new(Decimal::from_inline(bound))
      }
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> Pow<u32> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  type Output = Self;

  #[inline]
  #[track_caller]
  fn pow(mut self, rhs: u32) -> Self {
    let res = pow_rounded_inline::<I, F, R, P>(self.as_inner().to_inline(), rhs);
    self.as_inner_mut().repr.set_twin(res.repr, Token::new());
    self
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> Pow<&u32> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  type Output = Self;

  #[inline]
  #[track_caller]
  fn pow(self, rhs: &u32) -> Self {
    Pow::pow(self, *rhs)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> Pow<u32> for &Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  type Output = Rounded<Decimal<I, F, R>, P>;

  #[inline]
  #[track_caller]
  fn pow(self, rhs: u32) -> Self::Output {
    let res = pow_rounded_inline::<I, F, R, P>(self.as_inner().to_inline(), rhs);
    Rounded::new(Decimal::from_inline(res))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> Pow<&u32> for &Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  type Output = Rounded<Decimal<I, F, R>, P>;

  #[inline]
  #[track_caller]
  fn pow(self, rhs: &u32) -> Self::Output {
    Pow::pow(self, *rhs)
  }
}

// ============================================================================
// `Rounded<Scaled<Decimal<I, F, R>>, P>` closed-ring traits
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> Zero for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[inline]
  fn zero() -> Self {
    Self::new(Scaled::new(Decimal::from_inline(FixedDecimal::zero()), 0))
  }

  #[inline]
  fn set_zero(&mut self) {
    let zero: R::Inline = 0u64.convert(Token::new());
    self
      .as_inner_mut()
      .value_mut()
      .repr
      .set_twin(zero, Token::new());
    self.as_inner_mut().set_scale(0);
  }

  #[inline]
  fn is_zero(&self) -> bool {
    self
      .as_inner()
      .value()
      .repr
      .twin(Token::new())
      .is_zero(Token::new())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> ConstZero for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: InlineStorage,
  Decimal<I, F, R>: ConstFixedDecimal,
{
  const ZERO: Self = Self::new(Scaled::new(
    <Decimal<I, F, R> as ConstFixedDecimal>::ZERO,
    0,
  ));
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> One for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R::Inline>: DecimalOne,
  P: RoundingPolicy,
{
  #[inline]
  fn one() -> Self {
    Self::new(Scaled::new(Decimal::from_inline(DecimalOne::one()), 0))
  }

  #[inline]
  fn set_one(&mut self) {
    let one = <Decimal<I, F, R::Inline> as DecimalOne>::one();
    self
      .as_inner_mut()
      .value_mut()
      .repr
      .set_twin(one.repr, Token::new());
    self.as_inner_mut().set_scale(0);
  }

  #[inline]
  fn is_one(&self) -> bool
  where
    Self: PartialEq,
  {
    self.as_inner().value().to_inline() == <Decimal<I, F, R::Inline> as DecimalOne>::one()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> ConstOne for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: InlineStorage,
  (I, F): Layout<R>,
  Decimal<I, F, R>: ConstDecimalOne,
  P: RoundingPolicy,
{
  const ONE: Self = Self::new(Scaled::new(<Decimal<I, F, R> as ConstDecimalOne>::ONE, 0));
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> Num for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R::Inline>: DecimalOne,
  Scaled<Decimal<I, F, R>>: FromStr<Err = ParseError>,
  P: RoundingPolicy,
{
  type FromStrRadixErr = ParseError;

  #[inline]
  fn from_str_radix(str: &str, radix: u32) -> Result<Self, Self::FromStrRadixErr> {
    if radix != 10 {
      return Err(ParseError::new(ParseErrorKind::InvalidSyntax));
    }
    <Scaled<Decimal<I, F, R>> as FromStr>::from_str(str).map(Self::new)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> Unsigned for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R::Inline>: UnsignedFixedDecimal + DecimalOne,
  Scaled<Decimal<I, F, R>>: FromStr<Err = ParseError>,
  P: RoundingPolicy,
{
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> Signed for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R::Inline>: SignedFixedDecimal + DecimalOne,
  Scaled<Decimal<I, F, R>>: FromStr<Err = ParseError>,
  P: RoundingPolicy,
{
  #[inline]
  fn abs(&self) -> Self {
    let abs = SignedFixedDecimal::abs(&self.as_inner().value().to_inline());
    Self::new(Scaled::new(
      Decimal::from_inline(abs),
      self.as_inner().scale(),
    ))
  }

  #[inline]
  #[track_caller]
  fn abs_sub(&self, other: &Self) -> Self {
    if self <= other {
      <Self as Zero>::zero()
    } else {
      self - other
    }
  }

  #[inline]
  fn signum(&self) -> Self {
    let inline = self.as_inner().value().to_inline();
    if FixedDecimal::is_positive(&inline) {
      <Self as One>::one()
    } else if SignedFixedDecimal::is_negative(&inline) {
      let neg_one = SignedFixedDecimal::neg(&<Decimal<I, F, R::Inline> as DecimalOne>::one());
      Self::new(Scaled::new(Decimal::from_inline(neg_one), 0))
    } else {
      <Self as Zero>::zero()
    }
  }

  #[inline]
  fn is_positive(&self) -> bool {
    FixedDecimal::is_positive(&self.as_inner().value().to_inline())
  }

  #[inline]
  fn is_negative(&self) -> bool {
    SignedFixedDecimal::is_negative(&self.as_inner().value().to_inline())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> CheckedAdd for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[inline]
  fn checked_add(&self, v: &Self) -> Option<Self> {
    Self::checked_add(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> CheckedSub for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[inline]
  fn checked_sub(&self, v: &Self) -> Option<Self> {
    Self::checked_sub(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> CheckedMul for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  #[inline]
  fn checked_mul(&self, v: &Self) -> Option<Self> {
    Self::checked_mul(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> CheckedDiv for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  #[inline]
  fn checked_div(&self, v: &Self) -> Option<Self> {
    Self::checked_div(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> CheckedRem for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[inline]
  fn checked_rem(&self, v: &Self) -> Option<Self> {
    Self::checked_rem(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> NumSaturating for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[inline]
  fn saturating_add(self, v: Self) -> Self {
    <Self as SaturatingAdd>::saturating_add(&self, &v)
  }

  #[inline]
  fn saturating_sub(self, v: Self) -> Self {
    <Self as SaturatingSub>::saturating_sub(&self, &v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> SaturatingAdd for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[inline]
  fn saturating_add(&self, v: &Self) -> Self {
    let sum = FixedDecimal::saturating_add(
      &self.as_inner().value().to_inline(),
      &v.as_inner().value().to_inline(),
    );
    let scale = self.as_inner().scale().max(v.as_inner().scale());
    Self::new(Scaled::new(Decimal::from_inline(sum), scale))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> SaturatingSub for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[inline]
  fn saturating_sub(&self, v: &Self) -> Self {
    let diff = FixedDecimal::saturating_sub(
      &self.as_inner().value().to_inline(),
      &v.as_inner().value().to_inline(),
    );
    let scale = self.as_inner().scale().max(v.as_inner().scale());
    Self::new(Scaled::new(Decimal::from_inline(diff), scale))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> SaturatingMul for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R::Inline>: FixedDecimal,
  P: RoundingPolicy,
{
  #[inline]
  fn saturating_mul(&self, v: &Self) -> Self {
    let lhs = self.as_inner().value().repr.twin(Token::new());
    let rhs = v.as_inner().value().repr.twin(Token::new());
    let scale = decimal_fraction_scale::<I, F, R>();
    match mul_round_coeff::<I, F, R>(lhs, rhs, P::MODE) {
      Some(prod) => Self::new(Scaled::new(Decimal::from_inline(prod), scale)),
      None => {
        let neg = lhs.is_negative(Token::new()) ^ rhs.is_negative(Token::new());
        let bound = if neg {
          <Decimal<I, F, R::Inline> as FixedDecimal>::min_value()
        } else {
          <Decimal<I, F, R::Inline> as FixedDecimal>::max_value()
        };
        Self::new(Scaled::new(Decimal::from_inline(bound), scale))
      }
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> Pow<u32> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  type Output = Self;

  #[inline]
  #[track_caller]
  fn pow(mut self, rhs: u32) -> Self {
    let res = pow_rounded_inline::<I, F, R, P>(self.as_inner().value().to_inline(), rhs);
    let scale = match rhs {
      0 => 0,
      1 => self.as_inner().scale(),
      _ => decimal_fraction_scale::<I, F, R>(),
    };
    self
      .as_inner_mut()
      .value_mut()
      .repr
      .set_twin(res.repr, Token::new());
    self.as_inner_mut().set_scale(scale);
    self
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> Pow<&u32> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  type Output = Self;

  #[inline]
  #[track_caller]
  fn pow(self, rhs: &u32) -> Self {
    Pow::pow(self, *rhs)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> Pow<u32> for &Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  type Output = Rounded<Scaled<Decimal<I, F, R>>, P>;

  #[inline]
  #[track_caller]
  fn pow(self, rhs: u32) -> Self::Output {
    let res = pow_rounded_inline::<I, F, R, P>(self.as_inner().value().to_inline(), rhs);
    let scale = match rhs {
      0 => 0,
      1 => self.as_inner().scale(),
      _ => decimal_fraction_scale::<I, F, R>(),
    };
    Rounded::new(Scaled::new(Decimal::from_inline(res), scale))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<I, F, R, P> Pow<&u32> for &Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  type Output = Rounded<Scaled<Decimal<I, F, R>>, P>;

  #[inline]
  #[track_caller]
  fn pow(self, rhs: &u32) -> Self::Output {
    Pow::pow(self, *rhs)
  }
}
