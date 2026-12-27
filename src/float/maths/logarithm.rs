//! The logarithms to the bases `e`, 2 and 10 of a number and of one and a number, and the logarithm
//! to any base.

use core::num::FpCategory;

use super::{
  super::{
    format::Spec,
    round::{self, Unpacked},
  },
  Approx, Value, beside, bit_length, is_one,
  ladder::{ladder, never, unary},
  nan, number, odd_part, operand, special,
};
use crate::maths::consts;

const fn inverse_ln_2<const N: usize>() -> Approx<N> {
  Approx::from_const(&consts::INVERSE_LN_2_MANT, consts::INVERSE_LN_2_EXP2, N)
}

const fn inverse_ln_10<const N: usize>() -> Approx<N> {
  Approx::from_const(&consts::INVERSE_LN_10_MANT, consts::INVERSE_LN_10_EXP2, N)
}

/// The logarithm of a NaN, a zero, an infinity, a negative number or one.
const fn log_special(x: &Unpacked) -> Option<Value> {
  match x.category {
    FpCategory::Nan => Some(Value::Number(*x)),
    FpCategory::Zero => Some(Value::Pole(true)),
    _ if x.negative => Some(Value::Invalid),
    FpCategory::Infinite => Some(Value::Number(*x)),
    _ if is_one(x) => Some(Value::Number(special(FpCategory::Zero, false))),
    FpCategory::Subnormal | FpCategory::Normal => None,
  }
}

/// The logarithm of one and a NaN, a zero, an infinity, or a number of -1 or below.
const fn one_plus_special(x: &Unpacked) -> Option<Value> {
  match x.category {
    FpCategory::Infinite if x.negative => Some(Value::Invalid),
    FpCategory::Nan | FpCategory::Zero | FpCategory::Infinite => Some(Value::Number(*x)),
    _ if !x.negative || bit_length(x) <= 0 => None,
    _ if is_one(x) => Some(Value::Pole(true)),
    FpCategory::Subnormal | FpCategory::Normal => Some(Value::Invalid),
  }
}

/// An integer that is not zero.
const fn integer(value: i32) -> Unpacked {
  number(value < 0, value.unsigned_abs() as u128, 0, false)
}

pub(in crate::float) const fn ln_at<const N: usize>(x: Unpacked) -> Approx<N> {
  operand::<N>(&x).ln()
}

unary!(ln, ln_ladder, ln_again, log_special, never, ln_at, never);

pub(in crate::float) const fn log2_at<const N: usize>(x: Unpacked) -> Approx<N> {
  operand::<N>(&x).ln().mul(&inverse_ln_2())
}

/// The logarithm of a power of two. No other number has a rational one.
pub(in crate::float) const fn log2_exact<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  let (odd, exponent) = odd_part(&x);
  if odd == 1 {
    Some(integer(exponent))
  } else {
    None
  }
}

unary!(
  log2,
  log2_ladder,
  log2_again,
  log_special,
  never,
  log2_at,
  log2_exact
);

pub(in crate::float) const fn log10_at<const N: usize>(x: Unpacked) -> Approx<N> {
  operand::<N>(&x).ln().mul(&inverse_ln_10())
}

/// The logarithm of a power of ten, `5^k * 2^k`. No other number has a rational one, and `5^49` has
/// more bits than any format.
pub(in crate::float) const fn log10_exact<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  let (odd, exponent) = odd_part(&x);
  if exponent >= 0 && exponent <= 48 && odd == 5u128.pow(exponent as u32) {
    Some(integer(exponent))
  } else {
    None
  }
}

unary!(
  log10,
  log10_ladder,
  log10_again,
  log_special,
  never,
  log10_at,
  log10_exact
);

/// `ln(1 + x)`: next to zero it is right below `x`, by `x^2 / 2`.
pub(in crate::float) const fn ln_1p_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  if bit_length(&x) <= -(F::PRECISION as i32) {
    Some(beside(x.negative, x.significand, x.exponent, x.negative))
  } else {
    None
  }
}

pub(in crate::float) const fn ln_1p_at<const N: usize>(x: Unpacked) -> Approx<N> {
  operand::<N>(&x).ln_1p()
}

unary!(
  ln_1p,
  ln_1p_ladder,
  ln_1p_again,
  one_plus_special,
  ln_1p_cutoff,
  ln_1p_at,
  never
);

/// `1 + x` for a number above -1, where it can be a power of 2 or of 10: then `x` is an integer below
/// `2^PRECISION`, or a multiple of `2^-PRECISION`.
const fn one_plus<F: Spec>(x: &Unpacked) -> Option<Unpacked> {
  let (odd, exponent) = odd_part(x);
  let precision = F::PRECISION as i32;
  if exponent < -precision || bit_length(x) > precision {
    return None;
  }
  let (one, part, lowest) = if exponent < 0 {
    (1u128 << -exponent, odd, exponent)
  } else {
    (1, odd << exponent, 0)
  };
  let sum = if x.negative { one - part } else { one + part };
  Some(number(false, sum, lowest, false))
}

/// `log2(1 + 2^j)`: for a large `j` it is right above `j`, by less than `2^(1 - j)`.
pub(in crate::float) const fn log2_1p_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  let (odd, exponent) = odd_part(&x);
  if !x.negative && odd == 1 && exponent >= F::PRECISION as i32 + 2 {
    Some(beside(false, exponent as u128, 0, true))
  } else {
    None
  }
}

pub(in crate::float) const fn log2_1p_at<const N: usize>(x: Unpacked) -> Approx<N> {
  operand::<N>(&x).ln_1p().mul(&inverse_ln_2())
}

pub(in crate::float) const fn log2_1p_exact<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  match one_plus::<F>(&x) {
    Some(sum) => log2_exact::<F>(sum),
    None => None,
  }
}

unary!(
  log2_1p,
  log2_1p_ladder,
  log2_1p_again,
  one_plus_special,
  log2_1p_cutoff,
  log2_1p_at,
  log2_1p_exact
);

pub(in crate::float) const fn log10_1p_at<const N: usize>(x: Unpacked) -> Approx<N> {
  operand::<N>(&x).ln_1p().mul(&inverse_ln_10())
}

pub(in crate::float) const fn log10_1p_exact<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  match one_plus::<F>(&x) {
    Some(sum) => log10_exact::<F>(sum),
    None => None,
  }
}

unary!(
  log10_1p,
  log10_1p_ladder,
  log10_1p_again,
  one_plus_special,
  never,
  log10_1p_at,
  log10_1p_exact
);

/// The kind of the logarithm of an operand that is no NaN.
#[derive(Clone, Copy)]
enum Kind {
  /// There is none, of a negative number.
  Invalid,
  /// An infinity, of a zero or an infinity.
  Infinite,
  /// Zero, of one.
  Zero,
  /// Any other number.
  Number,
}

const fn kind(x: &Unpacked) -> Kind {
  match x.category {
    FpCategory::Zero => Kind::Infinite,
    _ if x.negative => Kind::Invalid,
    FpCategory::Nan | FpCategory::Infinite => Kind::Infinite,
    _ if is_one(x) => Kind::Zero,
    FpCategory::Subnormal | FpCategory::Normal => Kind::Number,
  }
}

/// Whether an operand that is no NaN is below one, so that its logarithm is negative.
const fn is_below_one(x: &Unpacked) -> bool {
  match x.category {
    FpCategory::Zero => true,
    FpCategory::Nan | FpCategory::Infinite => false,
    FpCategory::Subnormal | FpCategory::Normal => bit_length(x) <= 0,
  }
}

/// `ln(x) / ln(base)`: for operands whose logarithms are infinite or zero, what the division of the
/// two gives.
pub(in crate::float) const fn log<F: Spec>(x: u128, base: u128) -> Value {
  if let Some(nan) = nan::<F>(x, base) {
    return nan;
  }
  let (x, base) = (round::unpack::<F>(x), round::unpack::<F>(base));
  let negative = is_below_one(&x) != is_below_one(&base);
  let infinite =
    matches!(x.category, FpCategory::Infinite) || matches!(base.category, FpCategory::Infinite);
  match (kind(&x), kind(&base)) {
    (Kind::Invalid, _) | (_, Kind::Invalid) => Value::Invalid,
    (Kind::Infinite, Kind::Infinite) | (Kind::Zero, Kind::Zero) => Value::Invalid,
    (Kind::Infinite, _) | (_, Kind::Zero) if infinite => {
      Value::Number(special(FpCategory::Infinite, negative))
    }
    (Kind::Infinite, _) | (_, Kind::Zero) => Value::Pole(negative),
    (Kind::Zero, _) | (_, Kind::Infinite) => Value::Number(special(FpCategory::Zero, negative)),
    (Kind::Number, Kind::Number) => Value::Number(log_ladder::<F>(x, base)),
  }
}

pub(in crate::float) const fn log_at<const N: usize>(x: Unpacked, base: Unpacked) -> Approx<N> {
  operand::<N>(&x).ln().div(&operand::<N>(&base).ln())
}

/// The quotient of two positive integers below `2^16`, to 128 bits.
const fn ratio(negative: bool, dividend: u32, divisor: u32) -> Unpacked {
  let (mut n, mut d, mut shift) = (dividend as u64, divisor as u64, 0);
  while n < d {
    n <<= 1;
    shift += 1;
  }
  while n >= 2 * d {
    d <<= 1;
    shift -= 1;
  }
  // `n / d` is one and a fraction, whose bits come in two steps.
  let (rest, d) = ((n - d) as u128, d as u128);
  let (high, rest) = ((rest << 64) / d, (rest << 64) % d);
  let (low, rest) = ((rest << 63) / d, (rest << 63) % d);
  let significand = 1 << 127 | high << 63 | low;
  number(negative, significand, -127 - shift, rest != 0)
}

/// The logarithm of a power of a number to another power of it. No other one is rational.
pub(in crate::float) const fn log_exact<F: Spec>(x: Unpacked, base: Unpacked) -> Option<Unpacked> {
  let ((m, e), (n, f)) = (odd_part(&x), odd_part(&base));
  if m == 1 && n == 1 {
    let negative = (e < 0) != (f < 0);
    return Some(ratio(negative, e.unsigned_abs(), f.unsigned_abs()));
  }
  // Euclid's algorithm on two powers `m^i * n^j` of the odd parts, each with its `i` and `j`: the
  // larger one is divided by the smaller until one of them is 1.
  let (mut u, mut v) = ((m, 1i32, 0i32), (n, 0i32, 1i32));
  while u.0 != 1 && v.0 != 1 {
    if u.0 < v.0 {
      (u, v) = (v, u);
    }
    if u.0 % v.0 != 0 {
      return None;
    }
    u = (u.0 / v.0, u.1 - v.1, u.2 - v.2);
  }
  // `m^i * n^j = 1` for odd parts above one, so `i` and `j` have opposite signs, and `m^|i| = n^|j|`.
  let (_, i, j) = if v.0 == 1 { v } else { u };
  let (i, j) = (i.unsigned_abs(), j.unsigned_abs());
  if m == 1 || n == 1 || i as i64 * e as i64 != j as i64 * f as i64 {
    return None;
  }
  Some(ratio(false, j, i))
}

ladder!(
  log_ladder,
  log_again,
  log_at,
  log_exact,
  2,
  (x: Unpacked, base: Unpacked)
);
