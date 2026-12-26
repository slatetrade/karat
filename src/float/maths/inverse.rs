//! The inverse sine, cosine and tangent, and the angle of a point: in radians, and in half turns,
//! divided by `π`.
//!
//! Each is the angle of a point `(x, y)`, whose tangent is `y / x`.

use core::{cmp::Ordering, num::FpCategory};

use super::{
  super::{
    format::Spec,
    round::{self, Unpacked},
  },
  Approx, Value, beside, bit_length,
  circular::is_tiny,
  is_one,
  ladder::{ladder, never, unary},
  nan, number, odd_part, one, operand, special,
};
use crate::maths::consts;

const fn pi_over_2<const N: usize>() -> Approx<N> {
  Approx::from_const(&consts::PI_OVER_2_MANT, consts::PI_OVER_2_EXP2, N)
}

const fn inverse_pi<const N: usize>() -> Approx<N> {
  Approx::from_const(&consts::INVERSE_PI_MANT, consts::INVERSE_PI_EXP2, N)
}

const fn magnitude<const N: usize>(x: &Unpacked) -> Approx<N> {
  operand(&number(false, x.significand, x.exponent, false))
}

/// The angle of the point `(x, y)`, for two positive numbers. It is turned to that of `(-x, y)` if
/// `is_left`, and in half turns if `HALF_TURNS`.
const fn angle<const N: usize, const HALF_TURNS: bool>(
  y: &Approx<N>,
  x: &Approx<N>,
  is_left: bool,
) -> Approx<N> {
  let angle = if matches!(y.value.cmp_abs(&x.value), Ordering::Greater) {
    pi_over_2().sub(&x.atan(y))
  } else {
    y.atan(x)
  };
  let (angle, half_turn) = if HALF_TURNS {
    (angle.mul(&inverse_pi()), one())
  } else {
    (angle, pi_over_2().shl_exp(1))
  };
  if is_left {
    half_turn.sub(&angle)
  } else {
    angle
  }
}

/// `sqrt(1 - x^2)`, for a positive number below one. `1 - x` is exact next to one, and never zero.
const fn other_leg<const N: usize>(x: &Approx<N>) -> Approx<N> {
  one().sub(x).mul(&one().add(x)).sqrt()
}

const fn asin_in<const N: usize, const HALF_TURNS: bool>(x: &Unpacked) -> Approx<N> {
  let y = magnitude(x);
  angle::<N, HALF_TURNS>(&y, &other_leg(&y), false).signed(x.negative)
}

const fn acos_in<const N: usize, const HALF_TURNS: bool>(x: &Unpacked) -> Approx<N> {
  let magnitude = magnitude(x);
  angle::<N, HALF_TURNS>(&other_leg(&magnitude), &magnitude, x.negative)
}

const fn atan_in<const N: usize, const HALF_TURNS: bool>(x: &Unpacked) -> Approx<N> {
  angle::<N, HALF_TURNS>(&magnitude(x), &one(), false).signed(x.negative)
}

const fn atan2_in<const N: usize, const HALF_TURNS: bool>(y: &Unpacked, x: &Unpacked) -> Approx<N> {
  angle::<N, HALF_TURNS>(&magnitude(y), &magnitude(x), x.negative).signed(y.negative)
}

pub(in crate::float) const fn asin_at<const N: usize>(x: Unpacked) -> Approx<N> {
  asin_in::<N, false>(&x)
}

pub(in crate::float) const fn asin_pi_at<const N: usize>(x: Unpacked) -> Approx<N> {
  asin_in::<N, true>(&x)
}

pub(in crate::float) const fn acos_at<const N: usize>(x: Unpacked) -> Approx<N> {
  acos_in::<N, false>(&x)
}

pub(in crate::float) const fn acos_pi_at<const N: usize>(x: Unpacked) -> Approx<N> {
  acos_in::<N, true>(&x)
}

pub(in crate::float) const fn atan_at<const N: usize>(x: Unpacked) -> Approx<N> {
  atan_in::<N, false>(&x)
}

pub(in crate::float) const fn atan_pi_at<const N: usize>(x: Unpacked) -> Approx<N> {
  atan_in::<N, true>(&x)
}

pub(in crate::float) const fn atan2_at<const N: usize>(y: Unpacked, x: Unpacked) -> Approx<N> {
  atan2_in::<N, false>(&y, &x)
}

pub(in crate::float) const fn atan2_pi_at<const N: usize>(y: Unpacked, x: Unpacked) -> Approx<N> {
  atan2_in::<N, true>(&y, &x)
}

/// The top 128 bits of `π`, `π/2` and `π/4`.
pub(in crate::float) const PI: u128 =
  (consts::PI_OVER_2_MANT[79] as u128) << 64 | consts::PI_OVER_2_MANT[78] as u128;

/// The top 128 bits of `3π/4`.
pub(in crate::float) const THREE_QUARTERS_OF_PI: u128 = 0x96cb_e3f9_990e_91a7_9394_c9e8_a0a5_159c;

/// So many quarters of `π`, from none to four, or of one if `HALF_TURNS`.
const fn quarters<const HALF_TURNS: bool>(negative: bool, count: u8) -> Value {
  Value::Number(if count == 0 {
    special(FpCategory::Zero, negative)
  } else if HALF_TURNS {
    number(negative, count as u128, -2, false)
  } else {
    let (significand, exponent) = match count {
      1 => (PI, -128),
      2 => (PI, -127),
      3 => (THREE_QUARTERS_OF_PI, -126),
      _ => (PI, -126),
    };
    number(negative, significand, exponent, true)
  })
}

/// Whether a number that is not zero is one or more in magnitude.
const fn is_from_one(x: &Unpacked) -> bool {
  bit_length(x) > 0
}

const fn asin_special_in<const HALF_TURNS: bool>(x: &Unpacked) -> Option<Value> {
  match x.category {
    FpCategory::Nan | FpCategory::Zero => Some(Value::Number(*x)),
    FpCategory::Infinite => Some(Value::Invalid),
    _ if !is_from_one(x) => None,
    _ if is_one(x) => Some(quarters::<HALF_TURNS>(x.negative, 2)),
    FpCategory::Subnormal | FpCategory::Normal => Some(Value::Invalid),
  }
}

const fn acos_special_in<const HALF_TURNS: bool>(x: &Unpacked) -> Option<Value> {
  match x.category {
    FpCategory::Nan => Some(Value::Number(*x)),
    FpCategory::Zero => Some(quarters::<HALF_TURNS>(false, 2)),
    FpCategory::Infinite => Some(Value::Invalid),
    _ if !is_from_one(x) => None,
    _ if is_one(x) => Some(quarters::<HALF_TURNS>(
      false,
      if x.negative { 4 } else { 0 },
    )),
    FpCategory::Subnormal | FpCategory::Normal => Some(Value::Invalid),
  }
}

const fn atan_special_in<const HALF_TURNS: bool>(x: &Unpacked) -> Option<Value> {
  match x.category {
    FpCategory::Nan | FpCategory::Zero => Some(Value::Number(*x)),
    FpCategory::Infinite => Some(quarters::<HALF_TURNS>(x.negative, 2)),
    FpCategory::Subnormal | FpCategory::Normal => None,
  }
}

const fn asin_special(x: &Unpacked) -> Option<Value> {
  asin_special_in::<false>(x)
}

const fn asin_pi_special(x: &Unpacked) -> Option<Value> {
  asin_special_in::<true>(x)
}

const fn acos_special(x: &Unpacked) -> Option<Value> {
  acos_special_in::<false>(x)
}

const fn acos_pi_special(x: &Unpacked) -> Option<Value> {
  acos_special_in::<true>(x)
}

const fn atan_special(x: &Unpacked) -> Option<Value> {
  atan_special_in::<false>(x)
}

const fn atan_pi_special(x: &Unpacked) -> Option<Value> {
  atan_special_in::<true>(x)
}

/// The quarters of a half turn in the angle of a point on an axis or at infinity, without the sign
/// of `y`. Neither operand is a NaN.
const fn axis(y: &Unpacked, x: &Unpacked) -> Option<u8> {
  match (y.category, x.category) {
    (FpCategory::Zero, _) => Some(if x.negative { 4 } else { 0 }),
    (_, FpCategory::Zero) => Some(2),
    (FpCategory::Infinite, FpCategory::Infinite) => Some(if x.negative { 3 } else { 1 }),
    (FpCategory::Infinite, _) => Some(2),
    (_, FpCategory::Infinite) => Some(if x.negative { 4 } else { 0 }),
    _ => None,
  }
}

/// Next to zero the inverse sine is right beside `x`, farther from zero by `x^3 / 6`.
pub(in crate::float) const fn asin_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  if is_tiny::<F>(&x) {
    Some(beside(x.negative, x.significand, x.exponent, true))
  } else {
    None
  }
}

/// Next to zero the inverse tangent is right beside `x`, nearer zero by `x^3 / 3`.
pub(in crate::float) const fn atan_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  if is_tiny::<F>(&x) {
    Some(beside(x.negative, x.significand, x.exponent, false))
  } else {
    None
  }
}

/// Next to zero the inverse cosine in half turns is right beside 1/2, by `x / π`.
pub(in crate::float) const fn acos_pi_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  if bit_length(&x) <= -(F::PRECISION as i32 + 1) {
    Some(beside(false, 1, -1, x.negative))
  } else {
    None
  }
}

/// Of a large number, the inverse tangent in half turns is right beside 1/2, nearer zero by
/// `1 / (π x)`.
pub(in crate::float) const fn atan_pi_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  if bit_length(&x) >= F::PRECISION as i32 + 2 {
    Some(beside(x.negative, 1, -1, false))
  } else {
    None
  }
}

/// In half turns, the angle next to the ordinate is right beside 1/2, and the one next to the left
/// half of the abscissa right beside one.
pub(in crate::float) const fn atan2_pi_cutoff<F: Spec>(
  y: Unpacked,
  x: Unpacked,
) -> Option<Unpacked> {
  let (above, precision) = (bit_length(&y) - bit_length(&x), F::PRECISION as i32);
  if above >= precision + 3 {
    Some(beside(y.negative, 1, -1, x.negative))
  } else if above <= -(precision + 2) && x.negative {
    Some(beside(y.negative, 1, 0, false))
  } else {
    None
  }
}

/// The inverse tangent of one. That of no other number is a rational part of `π`.
pub(in crate::float) const fn atan_pi_exact<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  if is_one(&x) {
    Some(number(x.negative, 1, -2, false))
  } else {
    None
  }
}

/// The angle of a small quotient `q = y / x` is right beside that, nearer zero by `q^3 / 3`, which
/// no evaluation sees where the quotient is a number of the format.
pub(in crate::float) const fn atan2_exact<F: Spec>(y: Unpacked, x: Unpacked) -> Option<Unpacked> {
  if x.negative || bit_length(&y) - bit_length(&x) > -(F::PRECISION as i32 + 3) {
    return None;
  }
  let ((m, e), (n, f)) = (odd_part(&y), odd_part(&x));
  if m % n == 0 {
    Some(beside(y.negative, m / n, e - f, false))
  } else {
    None
  }
}

/// The angle on a diagonal. No other one is a number of the format or the middle of two.
pub(in crate::float) const fn atan2_pi_exact<F: Spec>(
  y: Unpacked,
  x: Unpacked,
) -> Option<Unpacked> {
  let ((m, e), (n, f)) = (odd_part(&y), odd_part(&x));
  if m == n && e == f {
    Some(number(
      y.negative,
      if x.negative { 3 } else { 1 },
      -2,
      false,
    ))
  } else {
    None
  }
}

unary!(
  asin,
  asin_ladder,
  asin_again,
  asin_special,
  asin_cutoff,
  asin_at,
  never
);

unary!(
  asin_pi,
  asin_pi_ladder,
  asin_pi_again,
  asin_pi_special,
  never,
  asin_pi_at,
  never
);

unary!(
  acos,
  acos_ladder,
  acos_again,
  acos_special,
  never,
  acos_at,
  never
);

unary!(
  acos_pi,
  acos_pi_ladder,
  acos_pi_again,
  acos_pi_special,
  acos_pi_cutoff,
  acos_pi_at,
  never
);

unary!(
  atan,
  atan_ladder,
  atan_again,
  atan_special,
  atan_cutoff,
  atan_at,
  never
);

unary!(
  atan_pi,
  atan_pi_ladder,
  atan_pi_again,
  atan_pi_special,
  atan_pi_cutoff,
  atan_pi_at,
  atan_pi_exact
);

/// The angle of the point `(x, y)`.
pub(in crate::float) const fn atan2<F: Spec>(y: u128, x: u128) -> Value {
  if let Some(nan) = nan::<F>(y, x) {
    return nan;
  }
  let (y, x) = (round::unpack::<F>(y), round::unpack::<F>(x));
  match axis(&y, &x) {
    Some(count) => quarters::<false>(y.negative, count),
    None => Value::Number(atan2_ladder::<F>(y, x)),
  }
}

ladder!(
  atan2_ladder,
  atan2_again,
  atan2_at,
  atan2_exact,
  2,
  (y: Unpacked, x: Unpacked)
);

/// The angle of the point `(x, y)` in half turns.
pub(in crate::float) const fn atan2_pi<F: Spec>(y: u128, x: u128) -> Value {
  if let Some(nan) = nan::<F>(y, x) {
    return nan;
  }
  let (y, x) = (round::unpack::<F>(y), round::unpack::<F>(x));
  if let Some(count) = axis(&y, &x) {
    return quarters::<true>(y.negative, count);
  }
  match atan2_pi_cutoff::<F>(y, x) {
    Some(value) => Value::Number(value),
    None => Value::Number(atan2_pi_ladder::<F>(y, x)),
  }
}

ladder!(
  atan2_pi_ladder,
  atan2_pi_again,
  atan2_pi_at,
  atan2_pi_exact,
  2,
  (y: Unpacked, x: Unpacked)
);
