//! `num-traits` implementations for [`Float`].
//!
//! Every method is written out, also those that `num-traits` gives a body: its bodies convert
//! through 64-bit integers or an `f64`, and divide rounded constants.

// Names each provided method that an impl leaves out, also one that a later version adds.
#![deny(clippy::missing_trait_methods)]

use core::cmp::Ordering;

use ::num_traits::{
  AsPrimitive, Bounded, ConstOne, ConstZero, Euclid, FloatConst, FromPrimitive, Inv, MulAdd,
  MulAddAssign, Num, NumCast, One, Signed, ToPrimitive, Zero, float::TotalOrder,
};

use crate::{
  BinaryFloat, Float, FloatLayout, FloatNan, FloatRepr, FloatSource, NanEncoding, ParseFloatError,
  ParseFloatErrorKind, RoundingMode,
};

/// `source` rounded once to nearest, ties to even: an infinity beyond the range of a format that
/// has one, and `None` where the format has no such value, for a number beyond its range or an
/// infinity in a format without infinities, and for a NaN in one without NaNs.
#[inline]
fn nearest<T: BinaryFloat, S: FloatSource>(source: S) -> Option<T> {
  // A format with infinities keeps its top exponent for them, so its largest exponent of a number
  // is the bias; in the others it is one more.
  if T::MAX_EXP == T::EXPONENT_BIAS + 1 {
    Some(T::round_from(source, RoundingMode::HalfEven))
  } else {
    T::checked_from(source, RoundingMode::HalfEven)
  }
}

// ============================================================================
// Every format
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E, M, C, R> Bounded for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  #[inline]
  fn min_value() -> Self {
    <Self as BinaryFloat>::MIN
  }

  #[inline]
  fn max_value() -> Self {
    <Self as BinaryFloat>::MAX
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E, M, C, R> TotalOrder for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  #[inline]
  fn total_cmp(&self, other: &Self) -> Ordering {
    BinaryFloat::total_cmp(self, other)
  }
}

/// Writes the methods of `ToPrimitive` into the integers: the value truncated toward zero, or
/// `None` if that is outside the range.
macro_rules! to_integers {
  ($($to:ident $int:ident)+) => {$(
    #[inline]
    fn $to(&self) -> Option<$int> {
      BinaryFloat::to_int_checked(self)
    }
  )+};
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E, M, C, R> ToPrimitive for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  to_integers! {
    to_isize isize to_i8 i8 to_i16 i16 to_i32 i32 to_i64 i64 to_i128 i128
    to_usize usize to_u8 u8 to_u16 u16 to_u32 u32 to_u64 u64 to_u128 u128
  }

  /// The nearest `f32`, ties to even. Beyond the range it is an infinity, as `num-traits` has it
  /// for an `f64`, and never `None`.
  #[inline]
  fn to_f32(&self) -> Option<f32> {
    Some(BinaryFloat::to_f32(self))
  }

  /// The nearest `f64`, ties to even. Beyond the range it is an infinity, and never `None`.
  #[inline]
  fn to_f64(&self) -> Option<f64> {
    Some(BinaryFloat::to_f64(self))
  }
}

/// Writes the methods of `FromPrimitive`, each by [`nearest`].
macro_rules! from_natives {
  ($($from:ident $native:ident)+) => {$(
    #[inline]
    fn $from(n: $native) -> Option<Self> {
      nearest(n)
    }
  )+};
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E, M, C, R> FromPrimitive for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  from_natives! {
    from_isize isize from_i8 i8 from_i16 i16 from_i32 i32 from_i64 i64 from_i128 i128
    from_usize usize from_u8 u8 from_u16 u16 from_u32 u32 from_u64 u64 from_u128 u128
    from_f32 f32 from_f64 f64
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E, M, C, R> NumCast for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// The value of `n`, rounded to nearest, ties to even, or `None` where the format has no such
  /// value, as `FromPrimitive` gives it.
  ///
  /// `ToPrimitive` hands `n` over as an integer, truncated, or as an `f64`. So a native number is
  /// rounded once. A value that needs more, such as one of an [`f80`](crate::f80) or an
  /// [`f128`](crate::aliases::f128) or an integer of more than 128 bits, is cut or rounded on the
  /// way: [`round_from`](Float::round_from) rounds a float once.
  #[inline]
  fn from<T: ToPrimitive>(n: T) -> Option<Self> {
    // An `f64` holds every integer up to here, and beyond it no fraction.
    const INTEGERS: u128 = 1 << f64::MANTISSA_DIGITS;
    if let Some(integer) = n.to_i128().filter(|n| n.unsigned_abs() >= INTEGERS) {
      return nearest(integer);
    }
    if let Some(integer) = n.to_u128().filter(|n| *n >= INTEGERS) {
      return nearest(integer);
    }
    nearest(n.to_f64()?)
  }
}

/// Implements `AsPrimitive` between [`Float`] and native numbers, both ways, as `as` converts
/// between a native float and them: `$to` is the method of [`BinaryFloat`] out of the float.
macro_rules! as_natives {
  ($to:ident: $($native:ident)+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<E, M, C, R> AsPrimitive<$native> for Float<E, M, C, R>
    where
      (E, M, C): FloatLayout<R>,
      E: 'static,
      M: 'static,
      C: 'static,
      R: FloatRepr + 'static,
    {
      #[inline]
      fn as_(self) -> $native {
        BinaryFloat::$to(&self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<E, M, C, R> AsPrimitive<Float<E, M, C, R>> for $native
    where
      (E, M, C): FloatLayout<R>,
      E: 'static,
      M: 'static,
      C: 'static,
      R: FloatRepr + 'static,
    {
      #[inline]
      fn as_(self) -> Float<E, M, C, R> {
        BinaryFloat::round_from(self, RoundingMode::HalfEven)
      }
    }
  )+};
}

as_natives!(to_int_saturating: u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize);
as_natives!(to_f32: f32);
as_natives!(to_f64: f64);

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E1, M1, C1, R1, E2, M2, C2, R2> AsPrimitive<Float<E2, M2, C2, R2>> for Float<E1, M1, C1, R1>
where
  (E1, M1, C1): FloatLayout<R1>,
  E1: 'static,
  M1: 'static,
  C1: 'static,
  R1: FloatRepr + 'static,
  (E2, M2, C2): FloatLayout<R2>,
  E2: 'static,
  M2: 'static,
  C2: 'static,
  R2: FloatRepr + 'static,
{
  #[inline]
  fn as_(self) -> Float<E2, M2, C2, R2> {
    BinaryFloat::round_from(self, RoundingMode::HalfEven)
  }
}

// ============================================================================
// The formats with arithmetic, whose encoding has NaNs
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E, M, C: NanEncoding, R> Zero for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  #[inline]
  fn zero() -> Self {
    <Self as BinaryFloat>::ZERO
  }

  #[inline]
  fn set_zero(&mut self) {
    *self = <Self as BinaryFloat>::ZERO;
  }

  /// Whether the value is `+0` or `-0`.
  #[inline]
  fn is_zero(&self) -> bool {
    BinaryFloat::is_zero(self)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E, M, C: NanEncoding, R> ConstZero for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  const ZERO: Self = <Self as BinaryFloat>::ZERO;
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E, M, C: NanEncoding, R> One for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  #[inline]
  fn one() -> Self {
    <Self as BinaryFloat>::ONE
  }

  #[inline]
  fn set_one(&mut self) {
    *self = <Self as BinaryFloat>::ONE;
  }

  #[inline]
  fn is_one(&self) -> bool {
    *self == <Self as BinaryFloat>::ONE
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E, M, C: NanEncoding, R> ConstOne for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  const ONE: Self = <Self as BinaryFloat>::ONE;
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E, M, C: NanEncoding, R> Num for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  type FromStrRadixErr = ParseFloatError;

  /// Reads a text as [`parse`](Float::parse) does. 10 is the only radix.
  ///
  /// # Errors
  ///
  /// Returns the error of `parse`, and [`ParseFloatErrorKind::UnsupportedRadix`] for every other
  /// radix, whatever the text is.
  #[inline]
  fn from_str_radix(str: &str, radix: u32) -> Result<Self, ParseFloatError> {
    if radix != 10 {
      return Err(ParseFloatError::new(ParseFloatErrorKind::UnsupportedRadix));
    }
    BinaryFloat::parse(str)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E, M, C: NanEncoding, R> Signed for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  #[inline]
  fn abs(&self) -> Self {
    BinaryFloat::abs(self)
  }

  /// The difference `self - other`, rounded to nearest, ties to even, or `+0` if `self` is at most
  /// `other`. A NaN operand gives a NaN.
  #[inline]
  fn abs_sub(&self, other: &Self) -> Self {
    if self <= other {
      <Self as BinaryFloat>::ZERO
    } else {
      *self - *other
    }
  }

  #[inline]
  fn signum(&self) -> Self {
    BinaryFloat::signum(self)
  }

  /// Whether the sign bit is clear, as it is for `+0` and for a NaN of that sign too.
  #[inline]
  fn is_positive(&self) -> bool {
    BinaryFloat::is_sign_positive(self)
  }

  /// Whether the sign bit is set, as it is for `-0` and for a NaN of that sign too.
  #[inline]
  fn is_negative(&self) -> bool {
    BinaryFloat::is_sign_negative(self)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E, M, C: NanEncoding, R> Inv for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  type Output = Self;

  #[inline]
  fn inv(self) -> Self {
    FloatNan::recip(&self)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E, M, C: NanEncoding, R> Inv for &Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  type Output = Float<E, M, C, R>;

  #[inline]
  fn inv(self) -> Float<E, M, C, R> {
    FloatNan::recip(self)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E, M, C: NanEncoding, R> MulAdd for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  type Output = Self;

  #[inline]
  fn mul_add(self, a: Self, b: Self) -> Self {
    FloatNan::mul_add(&self, &a, &b)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E, M, C: NanEncoding, R> MulAddAssign for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  #[inline]
  fn mul_add_assign(&mut self, a: Self, b: Self) {
    *self = FloatNan::mul_add(self, &a, &b);
  }
}

/// No method panics: a zero divisor gives an infinity or a NaN, as the operators do.
#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E, M, C: NanEncoding, R> Euclid for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  #[inline]
  fn div_euclid(&self, v: &Self) -> Self {
    FloatNan::div_euclid(self, v)
  }

  #[inline]
  fn rem_euclid(&self, v: &Self) -> Self {
    FloatNan::rem_euclid(self, v)
  }

  #[inline]
  fn div_rem_euclid(&self, v: &Self) -> (Self, Self) {
    (FloatNan::div_euclid(self, v), FloatNan::rem_euclid(self, v))
  }
}

/// Writes the methods of `FloatConst`, each by the constant of its name.
macro_rules! constants {
  ($($name:ident)+) => {$(
    #[inline]
    fn $name() -> Self {
      <Self as FloatNan>::$name
    }
  )+};
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<E, M, C: NanEncoding, R> FloatConst for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  constants! {
    E FRAC_1_PI FRAC_1_SQRT_2 FRAC_2_PI FRAC_2_SQRT_PI FRAC_PI_2 FRAC_PI_3 FRAC_PI_4 FRAC_PI_6
    FRAC_PI_8 LN_10 LN_2 LOG10_2 LOG10_E LOG2_10 LOG2_E PI SQRT_2 TAU
  }
}
