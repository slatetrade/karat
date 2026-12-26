//! The sine, the cosine and the tangent of an angle in radians, and of one in half turns, `x * π`.
//!
//! An angle is a number of quarter turns, which counts modulo four, and a rest of at most `π/4`.

use core::num::FpCategory;

use super::{
  super::{
    format::Spec,
    round::{self, Unpacked},
  },
  Approx, BigFloat, Value, beside, bit_length,
  ladder::{never, unary},
  number, odd_part, operand, special,
  table::TwoOverPi,
};
use crate::{
  int::unsigned::b64,
  maths::{consts, larger},
};

/// The angle of a fraction of a quarter turn: that times `π/2`.
const fn in_radians<const N: usize>(fraction: &Approx<N>) -> Approx<N> {
  let quarter = Approx::from_const(&consts::PI_OVER_2_MANT, consts::PI_OVER_2_EXP2, N);
  fraction.mul(&quarter)
}

/// The quarter turns next to `|x|`, modulo four, and the rest of `|x|` in radians, which is
/// negative before the quarter.
///
/// `|x| * 2/π` is the quarters and a fraction. The limbs of `2/π` that give multiples of four are
/// left out above, and most of the others below: a window of `N` limbs and two to four more
/// remains, more than the result has since the rest can be next to zero. What is left out below
/// makes the product too small by less than `2^(length - point)`, for a significand of `length`
/// bits.
const fn reduce<F: Spec, const N: usize>(x: &Unpacked) -> (u64, Approx<N>) {
  let lead = x.significand << x.significand.leading_zeros() >> 123;
  if bit_length(x) < 0 || bit_length(x) == 0 && lead < 25 {
    // Below 25/32, and so below `π/4`.
    let rest = number(false, x.significand, x.exponent, false);
    return (0, operand::<N>(&rest));
  }
  let limbs: &[u64] = if N == 1 {
    TwoOverPi::<4>::LIMBS
  } else if F::BITS <= 64 {
    TwoOverPi::<29>::LIMBS
  } else {
    TwoOverPi::<268>::LIMBS
  };
  let first = if x.exponent > 2 {
    (x.exponent as usize - 2) / 64
  } else {
    0
  };
  let count = N + if N < 3 { N + 1 } else { 4 };

  // The product of at most 14 limbs and two, and a limb above it.
  let mut product = [0u64; 17];
  let significand = [x.significand as u64, (x.significand >> 64) as u64];
  let words = F::PRECISION.div_ceil(64) as usize;
  let mut i = 0;
  while i < count {
    let limb = limbs[first + count - 1 - i];
    let mut carry = 0;
    let mut j = 0;
    while j < words {
      (product[i + j], carry) = b64::carrying_mul_add(limb, significand[j], product[i + j], carry);
      j += 1;
    }
    product[i + words] = carry;
    i += 1;
  }

  // How many bits are below the point, and the limb and the bit right above it.
  let point = 64 * (first + count) as i32 - x.exponent;
  let (top, bit) = (point as usize / 64, point as u32 % 64);
  let above = (product[top + 1] as u128) << 64 | product[top] as u128;
  let below = point as usize - 1;
  // From one half on, the rest is that to the next quarter.
  let is_past_half = product[below / 64] >> (below % 64) & 1 == 1;
  let quarters = (above >> bit) as u64 & 3;
  if is_past_half {
    let mut carry = true;
    let mut i = 0;
    while i <= top {
      (product[i], carry) = (!product[i]).overflowing_add(carry as u64);
      i += 1;
    }
  }
  product[top] &= (1 << bit) - 1;
  let fraction = product.split_at(top + 1).0;
  let value = BigFloat::from_limbs_slice(fraction, is_past_half, N, -(point as i64));
  let left_out = (bit_length(x) - x.exponent - point) as i64;
  let err = larger(left_out, value.bound(0)) + 1;
  let rest = in_radians(&Approx { value, err });
  (quarters + is_past_half as u64, rest)
}

/// As [`reduce`], for an angle in half turns that is no multiple of a quarter turn: `2 |x|` is the
/// quarters and a fraction, both exact.
const fn reduce_half_turns<const N: usize>(x: &Unpacked) -> (u64, Approx<N>) {
  let point = -1 - x.exponent;
  let (quarters, fraction) = if point < 128 {
    let quarters = x.significand >> point;
    (quarters as u64 & 3, x.significand ^ quarters << point)
  } else {
    (0, x.significand)
  };
  let is_past_half = point < 128 && fraction >> (point - 1) == 1;
  let fraction = if is_past_half {
    (1 << point) - fraction
  } else {
    fraction
  };
  let rest = operand::<N>(&number(is_past_half, fraction, -point, false));
  (quarters + is_past_half as u64, in_radians(&rest))
}

/// The sine and the cosine of `x` radians, or of `x` half turns if `HALF_TURNS`.
pub(in crate::float) const fn sin_cos_at<F: Spec, const N: usize, const HALF_TURNS: bool>(
  x: Unpacked,
) -> (Approx<N>, Approx<N>) {
  let (quarters, rest) = if HALF_TURNS {
    reduce_half_turns(&x)
  } else {
    reduce::<F, N>(&x)
  };
  let (sin, cos) = rest.sin_cos();
  let (sin, cos) = match quarters & 3 {
    0 => (sin, cos),
    1 => (cos, sin.signed(true)),
    2 => (sin.signed(true), cos.signed(true)),
    _ => (cos.signed(true), sin),
  };
  (sin.signed(x.negative), cos)
}

pub(in crate::float) const fn sin_at<F: Spec, const N: usize>(x: Unpacked) -> Approx<N> {
  sin_cos_at::<F, N, false>(x).0
}

pub(in crate::float) const fn cos_at<F: Spec, const N: usize>(x: Unpacked) -> Approx<N> {
  sin_cos_at::<F, N, false>(x).1
}

pub(in crate::float) const fn tan_at<F: Spec, const N: usize>(x: Unpacked) -> Approx<N> {
  let (sin, cos) = sin_cos_at::<F, N, false>(x);
  sin.div(&cos)
}

pub(in crate::float) const fn sin_pi_at<F: Spec, const N: usize>(x: Unpacked) -> Approx<N> {
  sin_cos_at::<F, N, true>(x).0
}

pub(in crate::float) const fn cos_pi_at<F: Spec, const N: usize>(x: Unpacked) -> Approx<N> {
  sin_cos_at::<F, N, true>(x).1
}

pub(in crate::float) const fn tan_pi_at<F: Spec, const N: usize>(x: Unpacked) -> Approx<N> {
  let (sin, cos) = sin_cos_at::<F, N, true>(x);
  sin.div(&cos)
}

const ONE: Unpacked = number(false, 1, 0, false);

/// The sine and the tangent of a NaN, a zero or an infinity.
const fn sin_special(x: &Unpacked) -> Option<Value> {
  match x.category {
    FpCategory::Infinite => Some(Value::Invalid),
    FpCategory::Nan | FpCategory::Zero => Some(Value::Number(*x)),
    FpCategory::Subnormal | FpCategory::Normal => None,
  }
}

/// The cosine of a NaN, a zero or an infinity.
const fn cos_special(x: &Unpacked) -> Option<Value> {
  match x.category {
    FpCategory::Zero => Some(Value::Number(ONE)),
    _ => sin_special(x),
  }
}

/// The quarter turns of `|x|` half turns, modulo four, if they are an integer.
const fn whole_quarters(x: &Unpacked) -> Option<u8> {
  let (odd, exponent) = odd_part(x);
  match exponent {
    i32::MIN..=-2 => None,
    -1 => Some(odd as u8 & 3),
    0 => Some(2),
    _ => Some(0),
  }
}

/// The sine of a multiple of a quarter turn, beside what [`sin_special`] has.
const fn sin_pi_special(x: &Unpacked) -> Option<Value> {
  if let Some(value) = sin_special(x) {
    return Some(value);
  }
  Some(Value::Number(match whole_quarters(x) {
    None => return None,
    Some(0 | 2) => special(FpCategory::Zero, x.negative),
    Some(quarters) => number(x.negative != (quarters == 3), 1, 0, false),
  }))
}

/// The cosine of a multiple of a quarter turn, beside what [`cos_special`] has.
const fn cos_pi_special(x: &Unpacked) -> Option<Value> {
  if let Some(value) = cos_special(x) {
    return Some(value);
  }
  Some(Value::Number(match whole_quarters(x) {
    None => return None,
    Some(1 | 3) => special(FpCategory::Zero, false),
    Some(quarters) => number(quarters == 2, 1, 0, false),
  }))
}

/// The tangent of a multiple of a quarter turn, beside what [`sin_special`] has: a zero or an
/// infinity with the sign that the quotient of the sine and the cosine has there.
const fn tan_pi_special(x: &Unpacked) -> Option<Value> {
  if let Some(value) = sin_special(x) {
    return Some(value);
  }
  match whole_quarters(x) {
    None => None,
    Some(1) => Some(Value::Pole(x.negative)),
    Some(3) => Some(Value::Pole(!x.negative)),
    Some(quarters) => {
      let negative = x.negative != (quarters == 2);
      Some(Value::Number(special(FpCategory::Zero, negative)))
    }
  }
}

/// Whether `|x|` is so small that `x^2` is below the precision.
pub(super) const fn is_tiny<F: Spec>(x: &Unpacked) -> bool {
  bit_length(x) <= -(F::PRECISION.div_ceil(2) as i32)
}

/// Next to zero the sine is right beside `x`, nearer zero by `x^3 / 6`.
pub(in crate::float) const fn sin_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  if is_tiny::<F>(&x) {
    Some(beside(x.negative, x.significand, x.exponent, false))
  } else {
    None
  }
}

/// Next to zero the cosine is right below one, by `x^2 / 2`.
pub(in crate::float) const fn cos_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  if is_tiny::<F>(&x) {
    Some(beside(false, 1, 0, false))
  } else {
    None
  }
}

/// Next to zero the tangent is right beside `x`, farther from zero by `x^3 / 3`.
pub(in crate::float) const fn tan_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  if is_tiny::<F>(&x) {
    Some(beside(x.negative, x.significand, x.exponent, true))
  } else {
    None
  }
}

/// As [`cos_cutoff`], for `4 x`, which is above `x * π`.
pub(in crate::float) const fn cos_pi_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  cos_cutoff::<F>(number(false, x.significand, x.exponent + 2, false))
}

/// The tangent of an odd multiple of an eighth of a turn is one or minus one. No other one is
/// rational but those of [`tan_pi_special`].
pub(in crate::float) const fn tan_pi_exact<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  let (odd, exponent) = odd_part(&x);
  if exponent == -2 {
    let negative = x.negative != (odd & 3 == 3);
    Some(number(negative, 1, 0, false))
  } else {
    None
  }
}

unary!(
  sin,
  sin_ladder,
  sin_again,
  sin_special,
  sin_cutoff,
  sin_at<F>,
  never
);

unary!(
  cos,
  cos_ladder,
  cos_again,
  cos_special,
  cos_cutoff,
  cos_at<F>,
  never
);

unary!(
  tan,
  tan_ladder,
  tan_again,
  sin_special,
  tan_cutoff,
  tan_at<F>,
  never
);

unary!(
  sin_pi,
  sin_pi_ladder,
  sin_pi_again,
  sin_pi_special,
  never,
  sin_pi_at<F>,
  never
);

unary!(
  cos_pi,
  cos_pi_ladder,
  cos_pi_again,
  cos_pi_special,
  cos_pi_cutoff,
  cos_pi_at<F>,
  never
);

unary!(
  tan_pi,
  tan_pi_ladder,
  tan_pi_again,
  tan_pi_special,
  never,
  tan_pi_at<F>,
  tan_pi_exact
);

/// The sine and the cosine of `x` radians.
pub(in crate::float) const fn sin_cos<F: Spec>(x: u128) -> (Value, Value) {
  let x = round::unpack::<F>(x);
  if let (Some(sin), Some(cos)) = (sin_special(&x), cos_special(&x)) {
    return (sin, cos);
  }
  pair_ladder::<F, false>(x, (sin_cutoff::<F>(x), cos_cutoff::<F>(x)))
}

/// The sine and the cosine of `x` half turns.
pub(in crate::float) const fn sin_cos_pi<F: Spec>(x: u128) -> (Value, Value) {
  let x = round::unpack::<F>(x);
  if let (Some(sin), Some(cos)) = (sin_pi_special(&x), cos_pi_special(&x)) {
    return (sin, cos);
  }
  pair_ladder::<F, true>(x, (None, cos_pi_cutoff::<F>(x)))
}

/// The sine and the cosine, each once it is decided.
type Pair = (Option<Unpacked>, Option<Unpacked>);

/// Decides what is open of a pair by an evaluation in `N` limbs, or leaves it open.
const fn pair_step<F: Spec, const N: usize, const HALF_TURNS: bool>(
  x: Unpacked,
  pair: Pair,
) -> Pair {
  if pair.0.is_some() && pair.1.is_some() {
    return pair;
  }
  let (sin, cos) = sin_cos_at::<F, N, HALF_TURNS>(x);
  let sin = match pair.0 {
    Some(value) => Some(value),
    None => sin.unrounded(F::PRECISION),
  };
  let cos = match pair.1 {
    Some(value) => Some(value),
    None => cos.unrounded(F::PRECISION),
  };
  (sin, cos)
}

/// As [`pair_step`], for the last evaluation.
const fn pair_last_step<F: Spec, const N: usize, const HALF_TURNS: bool>(
  x: Unpacked,
  pair: Pair,
) -> (Value, Value) {
  if let (Some(sin), Some(cos)) = pair {
    return (Value::Number(sin), Value::Number(cos));
  }
  let (sin, cos) = sin_cos_at::<F, N, HALF_TURNS>(x);
  let sin = match pair.0 {
    Some(value) => value,
    None => sin.last(F::PRECISION),
  };
  let cos = match pair.1 {
    Some(value) => value,
    None => cos.last(F::PRECISION),
  };
  (Value::Number(sin), Value::Number(cos))
}

/// The evaluations of a sine and a cosine together, with the limbs that `ladder!` gives a function
/// of one operand. The second one decides what the first left open, which hardly ever is both.
const fn pair_ladder<F: Spec, const HALF_TURNS: bool>(x: Unpacked, pair: Pair) -> (Value, Value) {
  if F::BITS <= 16 {
    return pair_last_step::<F, 1, HALF_TURNS>(x, pair);
  }
  let pair = if F::BITS <= 32 {
    pair_step::<F, 1, HALF_TURNS>(x, pair)
  } else if F::PRECISION <= 64 {
    pair_step::<F, 2, HALF_TURNS>(x, pair)
  } else {
    pair_step::<F, 3, HALF_TURNS>(x, pair)
  };
  if let (Some(sin), Some(cos)) = pair {
    return (Value::Number(sin), Value::Number(cos));
  }
  pair_again::<F, HALF_TURNS>(x, pair)
}

#[cold]
#[inline(never)]
const fn pair_again<F: Spec, const HALF_TURNS: bool>(x: Unpacked, pair: Pair) -> (Value, Value) {
  let pair = if F::BITS == 32 {
    pair_step::<F, 2, HALF_TURNS>(x, pair)
  } else {
    pair
  };
  pair_last_step::<F, 10, HALF_TURNS>(x, pair)
}
