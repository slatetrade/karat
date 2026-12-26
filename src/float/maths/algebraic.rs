//! The functions that are roots of rational ones.

use core::num::FpCategory;

use super::{
  super::{
    format::Spec,
    round::{self, Unpacked},
  },
  Approx, Value, beside, bit_length,
  ladder::{ladder, never},
  nan, number, one, operand, special,
};

/// `sqrt(x^2 + y^2)`.
pub(in crate::float) const fn hypot<F: Spec>(x: u128, y: u128) -> Value {
  let (a, b) = (round::unpack::<F>(x), round::unpack::<F>(y));
  // An infinite side decides alone, beside a quiet NaN too.
  let infinite =
    matches!(a.category, FpCategory::Infinite) || matches!(b.category, FpCategory::Infinite);
  if infinite && !a.signaling && !b.signaling {
    return Value::Number(special(FpCategory::Infinite, false));
  }
  if let Some(nan) = nan::<F>(x, y) {
    return nan;
  }
  Value::Number(match (a.category, b.category) {
    (FpCategory::Zero, _) => Unpacked {
      negative: false,
      ..b
    },
    (_, FpCategory::Zero) => Unpacked {
      negative: false,
      ..a
    },
    _ => match hypot_cutoff::<F>(a, b) {
      Some(value) => value,
      None => hypot_ladder::<F>(a, b),
    },
  })
}

/// Where one side is so short that the result is right above the other one: with `d` the distance
/// of their exponents, it is above it by less than `2^(1 - 2 d)` of it, and the next breakpoint by
/// at least `2^-(PRECISION + 1)`.
pub(in crate::float) const fn hypot_cutoff<F: Spec>(x: Unpacked, y: Unpacked) -> Option<Unpacked> {
  let distance = bit_length(&x) - bit_length(&y);
  if distance.unsigned_abs() < F::PRECISION.div_ceil(2) + 2 {
    return None;
  }
  let long = if distance > 0 { x } else { y };
  Some(beside(false, long.significand, long.exponent, true))
}

pub(in crate::float) const fn hypot_at<const N: usize>(x: Unpacked, y: Unpacked) -> Approx<N> {
  let (x, y) = (operand::<N>(&x), operand::<N>(&y));
  x.mul(&x).add(&y.mul(&y)).sqrt()
}

/// The root of a sum of squares that has at most `PRECISION + 1` bits, as that of 9 and 16.
pub(in crate::float) const fn hypot_exact<F: Spec>(x: Unpacked, y: Unpacked) -> Option<Unpacked> {
  // The sum has at most `3 * PRECISION + 5` bits, by the cutoff.
  if F::BITS <= 32 {
    exact_root::<F, 2>(x, y)
  } else {
    exact_root::<F, 10>(x, y)
  }
}

/// [`hypot_exact`] in `N` limbs, which hold the sum of the squares and the square of a breakpoint.
const fn exact_root<F: Spec, const N: usize>(x: Unpacked, y: Unpacked) -> Option<Unpacked> {
  let (x, y) = (operand::<N>(&x).value, operand::<N>(&y).value);
  let sum = x.mul(&x).add(&y.mul(&y));
  let root = sum.sqrt();
  // The root is off by a few units of the last limb, so if it is a breakpoint, it is the nearest.
  let top = (root.mant[N - 1] as u128) << 64 | root.mant[N - 2] as u128;
  let dropped = u128::BITS - (F::PRECISION + 1);
  let nearest = ((top >> (dropped - 1)) + 1) >> 1;
  let exponent = (root.exp2 - F::PRECISION as i64 - 1) as i32;
  let nearest = number(false, nearest, exponent, false);
  let square = {
    let root = operand::<N>(&nearest).value;
    root.mul(&root)
  };
  if square.cmp_abs(&sum).is_eq() {
    Some(nearest)
  } else {
    None
  }
}

ladder!(
  hypot_ladder,
  hypot_again,
  hypot_at,
  hypot_exact,
  2,
  (x: Unpacked, y: Unpacked)
);

/// `1 / sqrt(x)`.
pub(in crate::float) const fn recip_sqrt<F: Spec>(x: u128) -> Value {
  let x = round::unpack::<F>(x);
  match x.category {
    FpCategory::Nan => Value::Number(x),
    FpCategory::Zero => Value::Pole(x.negative),
    _ if x.negative => Value::Invalid,
    FpCategory::Infinite => Value::Number(special(FpCategory::Zero, false)),
    FpCategory::Subnormal | FpCategory::Normal => Value::Number(match recip_sqrt_exact::<F>(x) {
      Some(value) => value,
      None => recip_sqrt_ladder::<F>(x),
    }),
  }
}

pub(in crate::float) const fn recip_sqrt_at<const N: usize>(x: Unpacked) -> Approx<N> {
  one().div(&operand::<N>(&x).sqrt())
}

/// The result for a power of four. No other one is a breakpoint: `r^2 * x = 1` leaves no odd factor
/// but one.
pub(in crate::float) const fn recip_sqrt_exact<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  let exponent = x.exponent + x.significand.trailing_zeros() as i32;
  if x.significand.is_power_of_two() && exponent % 2 == 0 {
    Some(number(false, 1, -exponent / 2, false))
  } else {
    None
  }
}

ladder!(
  recip_sqrt_ladder,
  recip_sqrt_again,
  recip_sqrt_at,
  never,
  1,
  (x: Unpacked)
);
