//! `FloatCore`, `Float` and `Pow` for [`Float`]: the traits that need its mathematical functions.
//!
//! Every method is written out, also those that `num-traits` gives a body: its bodies round at each
//! step of a power, and lose the sign of a zero.

// Names each provided method that an impl leaves out, also one that a later version adds.
#![deny(clippy::missing_trait_methods)]

use core::num::FpCategory;

use ::num_traits::{Pow, float::FloatCore};

use crate::{
  BinaryFloat, Float, FloatInfinity, FloatLayout, FloatMaths, FloatNan, FloatRepr,
  InfinityEncoding, NanEncoding, layout::Token,
};

/// The fields of `x` as `(significand, exponent, sign)`, the leading bit with the significand, and
/// that moved right as far as it has more than 64 bits: `x` is their product for a number, and
/// panics if the move drops a bit of one.
#[inline]
#[track_caller]
fn integer_decode<T: FloatInfinity + FloatNan>(x: T) -> (u64, i16, i8) {
  // An encoding that x87 does not support can have the fields of a number.
  let x = if x.is_nan() && !x.is_canonical() {
    T::NAN
  } else {
    x
  };
  let word = x.word(Token::new());
  let field = (word >> T::SIGNIFICAND_BITS) & ((1u128 << T::EXPONENT_BITS) - 1);
  let stored = word & ((1u128 << T::SIGNIFICAND_BITS) - 1);
  // The leading bit of a number that is not subnormal is not stored, but by x87.
  let leading = T::MANTISSA_DIGITS > T::SIGNIFICAND_BITS && field != 0;
  let significand = stored | u128::from(leading) << T::SIGNIFICAND_BITS;
  let excess = (u128::BITS - significand.leading_zeros()).saturating_sub(u64::BITS);
  let is_cut = excess > significand.trailing_zeros();
  assert!(
    x.is_nan() || !is_cut,
    "the number has more than 64 significant bits"
  );
  let lowest = field.max(1) as i32 - T::EXPONENT_BIAS - (T::MANTISSA_DIGITS as i32 - 1);
  (
    // A NaN stays one where the move drops all of its payload.
    (significand >> excess) as u64 | u64::from(is_cut),
    (lowest + excess as i32) as i16,
    if x.is_sign_negative() { -1 } else { 1 },
  )
}

/// Writes methods of a trait by the items of `$source` with their names, each with its operands
/// beside `self` and its result.
macro_rules! forward {
  ($source:ident: $($name:ident $(($($operand:ident),+))? -> $result:ty;)+) => {$(
    #[inline]
    fn $name(self $($(, $operand: Self)+)?) -> $result {
      $source::$name(&self $($(, &$operand)+)?)
    }
  )+};
}

/// Writes the methods that `FloatCore` and `num_traits::Float` have in common: all of the first.
macro_rules! common_methods {
  () => {
    #[inline]
    fn infinity() -> Self {
      <Self as FloatInfinity>::INFINITY
    }

    #[inline]
    fn neg_infinity() -> Self {
      <Self as FloatInfinity>::NEG_INFINITY
    }

    #[inline]
    fn nan() -> Self {
      <Self as FloatNan>::NAN
    }

    #[inline]
    fn neg_zero() -> Self {
      <Self as BinaryFloat>::NEG_ZERO
    }

    #[inline]
    fn min_value() -> Self {
      <Self as BinaryFloat>::MIN
    }

    #[inline]
    fn min_positive_value() -> Self {
      <Self as BinaryFloat>::MIN_POSITIVE
    }

    #[inline]
    fn epsilon() -> Self {
      <Self as BinaryFloat>::EPSILON
    }

    #[inline]
    fn max_value() -> Self {
      <Self as BinaryFloat>::MAX
    }

    forward! { BinaryFloat:
      is_nan -> bool;
      is_infinite -> bool;
      is_finite -> bool;
      is_normal -> bool;
      is_subnormal -> bool;
      classify -> FpCategory;
      floor -> Self;
      ceil -> Self;
      round -> Self;
      trunc -> Self;
      fract -> Self;
      abs -> Self;
      signum -> Self;
      is_sign_positive -> bool;
      is_sign_negative -> bool;
      min(other) -> Self;
      max(other) -> Self;
    }

    forward! { FloatNan:
      recip -> Self;
      to_degrees -> Self;
      to_radians -> Self;
    }

    /// `self` between `min` and `max`.
    ///
    /// # Panics
    ///
    /// Panics if `min` is above `max` or one of them is a NaN, in every build.
    #[inline]
    #[track_caller]
    fn clamp(self, min: Self, max: Self) -> Self {
      BinaryFloat::clamp(&self, &min, &max)
    }

    /// The exact power, rounded once to nearest, ties to even, as [`powi`](Float::powi) gives it.
    #[inline]
    fn powi(self, n: i32) -> Self {
      FloatMaths::powi(&self, n)
    }

    /// `(significand, exponent, sign)` with `self = sign * significand * 2^exponent`, exactly. The
    /// significand has every bit that the format has, the leading one included. An infinity and a
    /// NaN give the fields of their encoding, as an `f32` does in `num-traits`: an exponent above
    /// that of every number, and for an infinity the leading bit alone. The significand of a NaN
    /// of an [`f128`](crate::aliases::f128) is cut to 64 bits, with the lowest one set if the cut
    /// drops any. An unsupported [`X87`](crate::X87) encoding gives the fields of the default NaN.
    ///
    /// # Panics
    ///
    /// Panics for a number of an [`f128`](crate::aliases::f128) with more than 64 significant bits,
    /// such as 0.1, because the significand is a `u64`: cut, it would be another number. No other
    /// format has one. `num_rational::Ratio::from_float` calls this method, and so does the hash of
    /// `ordered_float::OrderedFloat`.
    #[inline]
    #[track_caller]
    fn integer_decode(self) -> (u64, i16, i8) {
      integer_decode(self)
    }
  };
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "maths", feature = "num-traits"))))]
impl<E, M, C: InfinityEncoding, R> FloatCore for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  common_methods!();
}

// `num-traits` has this trait only with its own `std`, which that of this crate turns on.
#[cfg(feature = "std")]
#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "maths", feature = "num-traits", feature = "std")))
)]
impl<E, M, C: InfinityEncoding, R> ::num_traits::Float for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  common_methods!();

  forward! { BinaryFloat:
    copysign(sign) -> Self;
  }

  forward! { FloatNan:
    mul_add(a, b) -> Self;
    sqrt -> Self;
  }

  forward! { FloatMaths:
    powf(n) -> Self;
    exp -> Self;
    exp2 -> Self;
    ln -> Self;
    log(base) -> Self;
    log2 -> Self;
    log10 -> Self;
    cbrt -> Self;
    hypot(other) -> Self;
    sin -> Self;
    cos -> Self;
    tan -> Self;
    asin -> Self;
    acos -> Self;
    atan -> Self;
    atan2(other) -> Self;
    sin_cos -> (Self, Self);
    exp_m1 -> Self;
    ln_1p -> Self;
    sinh -> Self;
    cosh -> Self;
    tanh -> Self;
    asinh -> Self;
    acosh -> Self;
    atanh -> Self;
  }

  /// The difference `self - other`, rounded to nearest, ties to even, or `+0` if `self` is at most
  /// `other`. A NaN operand gives a NaN.
  #[inline]
  fn abs_sub(self, other: Self) -> Self {
    ::num_traits::Signed::abs_sub(&self, &other)
  }
}

/// Implements `Pow` for a float and a reference to one, with an exponent and a reference to one, by
/// the function `$power`, which takes the exponent by a reference after `&`. The names of the four
/// parameters of the type come first.
macro_rules! powers {
  (
    [$e:ident $m:ident $c:ident $r:ident] $exponent:ty => $power:ident($($by_reference:tt)?)
  ) => {
    #[cfg_attr(docsrs, doc(cfg(all(feature = "maths", feature = "num-traits"))))]
    impl<$e, $m, $c: NanEncoding, $r> Pow<$exponent> for Float<$e, $m, $c, $r>
    where
      ($e, $m, $c): FloatLayout<$r>,
      $r: FloatRepr,
    {
      type Output = Self;

      #[doc = concat!(
        "Raises `self` to the power `rhs`: the exact power, rounded once to nearest, ties to\n",
        "even, as [`", stringify!($power), "`](Float::", stringify!($power), ") gives it."
      )]
      #[inline]
      fn pow(self, rhs: $exponent) -> Self {
        FloatMaths::$power(&self, $($by_reference)? rhs)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(all(feature = "maths", feature = "num-traits"))))]
    impl<$e, $m, $c: NanEncoding, $r> Pow<&$exponent> for Float<$e, $m, $c, $r>
    where
      ($e, $m, $c): FloatLayout<$r>,
      $r: FloatRepr,
    {
      type Output = Self;

      /// Raises `self` to the power `rhs`, as the power of a value by a value does.
      #[inline]
      fn pow(self, rhs: &$exponent) -> Self {
        Pow::pow(self, *rhs)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(all(feature = "maths", feature = "num-traits"))))]
    impl<$e, $m, $c: NanEncoding, $r> Pow<$exponent> for &Float<$e, $m, $c, $r>
    where
      ($e, $m, $c): FloatLayout<$r>,
      $r: FloatRepr,
    {
      type Output = Float<$e, $m, $c, $r>;

      /// Raises `self` to the power `rhs`, as the power of a value by a value does.
      #[inline]
      fn pow(self, rhs: $exponent) -> Self::Output {
        Pow::pow(*self, rhs)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(all(feature = "maths", feature = "num-traits"))))]
    impl<$e, $m, $c: NanEncoding, $r> Pow<&$exponent> for &Float<$e, $m, $c, $r>
    where
      ($e, $m, $c): FloatLayout<$r>,
      $r: FloatRepr,
    {
      type Output = Float<$e, $m, $c, $r>;

      /// Raises `self` to the power `rhs`, as the power of a value by a value does.
      #[inline]
      fn pow(self, rhs: &$exponent) -> Self::Output {
        Pow::pow(*self, *rhs)
      }
    }
  };
}

powers!([E M C R] i32 => powi());
powers!([E M C R] Float<E, M, C, R> => powf(&));
