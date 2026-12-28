//! The powers of `e`, of 2 and of 10, and each of them less one.

use core::num::FpCategory;

use super::{
  super::{format::Spec, round::Unpacked},
  Approx, BigFloat, Value, beside, beyond, bit_length, integral_part, is_integral,
  ladder::{never, unary},
  number, one, operand, special,
};
use crate::maths::consts;

const fn ln_2<const N: usize>() -> Approx<N> {
  Approx::from_const(&consts::LN_2_MANT, consts::LN_2_EXP2, N)
}

const fn ln_10<const N: usize>() -> Approx<N> {
  Approx::from_const(&consts::LN_10_MANT, consts::LN_10_EXP2, N)
}

/// A power whose exponent is a NaN, a zero or an infinity: that NaN,
/// one, and an infinity or a zero.
const fn power_special(x: &Unpacked) -> Option<Value> {
  Some(Value::Number(match x.category {
    FpCategory::Zero => number(false, 1, 0, false),
    FpCategory::Infinite if x.negative => special(FpCategory::Zero, false),
    FpCategory::Nan | FpCategory::Infinite => *x,
    FpCategory::Subnormal | FpCategory::Normal => return None,
  }))
}

/// A power less one, for the same exponents: that NaN, that zero, and an infinity or -1.
const fn less_one_special(x: &Unpacked) -> Option<Value> {
  Some(Value::Number(match x.category {
    FpCategory::Infinite if x.negative => number(true, 1, 0, false),
    FpCategory::Nan | FpCategory::Zero | FpCategory::Infinite => *x,
    FpCategory::Subnormal | FpCategory::Normal => return None,
  }))
}

/// A power whose exponent is so small, below `2^-near`, that it is right beside one, or so large,
/// from `2^far` on, that it is beyond every format.
const fn power_cutoff(x: &Unpacked, near: u32, far: i32) -> Option<Unpacked> {
  let length = bit_length(x);
  if length <= -(near as i32) {
    Some(beside(false, 1, 0, !x.negative))
  } else if length > far {
    Some(beyond(false, !x.negative))
  } else {
    None
  }
}

/// A power less one whose exponent is `-low` or below, so that it is right above -1, or `2^far` or
/// above, so that it is beyond every format.
const fn less_one_cutoff(x: &Unpacked, low: u32, far: i32) -> Option<Unpacked> {
  if x.negative && integral_part(x) >= low {
    Some(beside(true, 1, 0, false))
  } else if bit_length(x) > far {
    Some(beyond(false, true))
  } else {
    None
  }
}

/// `e^x`: next to zero it is within `1.01 |x|` of one, nearer than a breakpoint, which is
/// `2^-(PRECISION + 1)` away below one and twice that above.
pub(in crate::float) const fn exp_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  power_cutoff(&x, F::PRECISION + 1, 15)
}

pub(in crate::float) const fn exp_at<const N: usize>(x: Unpacked) -> Approx<N> {
  operand::<N>(&x).exp()
}

unary!(
  exp,
  exp_ladder,
  exp_again,
  power_special,
  exp_cutoff,
  exp_at,
  never
);

/// `2^x`: next to zero it is within `|x|` of one.
pub(in crate::float) const fn exp2_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  power_cutoff(&x, F::PRECISION + 1, 15)
}

/// `2^k * e^((x - k) * ln(2))`, for the integer `k` below `x`.
pub(in crate::float) const fn exp2_at<const N: usize>(x: Unpacked) -> Approx<N> {
  let part = integral_part(&x) as i64;
  let below = match (x.negative, is_integral(&x)) {
    (false, _) => part,
    (true, true) => -part,
    (true, false) => -part - 1,
  };
  let integer = BigFloat::from_u64(below.unsigned_abs(), N);
  let value = if below < 0 {
    operand::<N>(&x).value.add(&integer)
  } else {
    operand::<N>(&x).value.sub(&integer)
  };
  if value.is_zero {
    return one().shl_exp(below);
  }
  // Next below an integer, the difference can have more bits than `N` limbs hold:
  // its lowest is that of `x`.
  let lowest = x.exponent + x.significand.trailing_zeros() as i32;
  let fraction = if value.exp2 - lowest as i64 <= 64 * N as i64 {
    Approx::exact(value)
  } else {
    Approx {
      value,
      err: value.bound(0),
    }
  };
  fraction.mul(&ln_2()).exp().shl_exp(below)
}

/// The power of an integer. No other exponent gives a rational number.
pub(in crate::float) const fn exp2_exact<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  if !is_integral(&x) {
    return None;
  }
  let part = integral_part(&x) as i32;
  let exponent = if x.negative { -part } else { part };
  Some(number(false, 1, exponent, false))
}

unary!(
  exp2,
  exp2_ladder,
  exp2_again,
  power_special,
  exp2_cutoff,
  exp2_at,
  exp2_exact
);

/// `10^x`: next to zero it is within `2.4 |x|` of one.
pub(in crate::float) const fn exp10_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  power_cutoff(&x, F::PRECISION + 3, 13)
}

pub(in crate::float) const fn exp10_at<const N: usize>(x: Unpacked) -> Approx<N> {
  operand::<N>(&x).mul(&ln_10()).exp()
}

/// The power of a positive integer, `5^x * 2^x`, if `5^x` has at most `PRECISION + 1` bits, as it
/// has up to 49 in `f128`. No other exponent gives a breakpoint.
pub(in crate::float) const fn exp10_exact<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  let part = integral_part(&x);
  if x.negative || !is_integral(&x) || part > 49 {
    return None;
  }
  let odd = 5u128.pow(part);
  if odd >> (F::PRECISION + 1) == 0 {
    Some(number(false, odd, part as i32, false))
  } else {
    None
  }
}

unary!(
  exp10,
  exp10_ladder,
  exp10_again,
  power_special,
  exp10_cutoff,
  exp10_at,
  exp10_exact
);

/// `e^x - 1`: next to zero it is right above `x`, by `x^2 / 2`.
pub(in crate::float) const fn exp_m1_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  if bit_length(&x) <= -(F::PRECISION as i32) {
    return Some(beside(x.negative, x.significand, x.exponent, !x.negative));
  }
  // `(PRECISION + 2) * ln(2)`, rounded up.
  less_one_cutoff(&x, ((F::PRECISION + 2) * 6932).div_ceil(10_000), 15)
}

pub(in crate::float) const fn exp_m1_at<const N: usize>(x: Unpacked) -> Approx<N> {
  operand::<N>(&x).exp_m1()
}

unary!(
  exp_m1,
  exp_m1_ladder,
  exp_m1_again,
  less_one_special,
  exp_m1_cutoff,
  exp_m1_at,
  never
);

/// `2^x - 1`: above -1 by `2^x`, which `-(PRECISION + 1)` itself makes a breakpoint, and for a
/// large integer right below `2^x`.
pub(in crate::float) const fn exp2_m1_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  let low = F::PRECISION + 1 + is_integral(&x) as u32;
  if let Some(value) = less_one_cutoff(&x, low, 15) {
    return Some(value);
  }
  if !x.negative && is_integral(&x) && integral_part(&x) >= F::PRECISION + 2 {
    return Some(beside(false, 1, integral_part(&x) as i32, false));
  }
  None
}

pub(in crate::float) const fn exp2_m1_at<const N: usize>(x: Unpacked) -> Approx<N> {
  operand::<N>(&x).mul(&ln_2()).exp_m1()
}

/// The result for an integer up to `PRECISION + 1` in magnitude: `2^x - 1`, or `-(2^-x - 1) * 2^x`.
pub(in crate::float) const fn exp2_m1_exact<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  let part = integral_part(&x);
  if !is_integral(&x) || part > F::PRECISION + 1 {
    return None;
  }
  let exponent = if x.negative { -(part as i32) } else { 0 };
  Some(number(x.negative, (1 << part) - 1, exponent, false))
}

unary!(
  exp2_m1,
  exp2_m1_ladder,
  exp2_m1_again,
  less_one_special,
  exp2_m1_cutoff,
  exp2_m1_at,
  exp2_m1_exact
);

/// `10^x - 1`: above -1 by `10^x`.
pub(in crate::float) const fn exp10_m1_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  // `(PRECISION + 2) * log10(2)`, rounded up.
  less_one_cutoff(&x, ((F::PRECISION + 2) * 3011).div_ceil(10_000), 13)
}

pub(in crate::float) const fn exp10_m1_at<const N: usize>(x: Unpacked) -> Approx<N> {
  operand::<N>(&x).mul(&ln_10()).exp_m1()
}

/// The result for a positive integer, if it has at most `PRECISION + 1` bits, as it has up to 34 in
/// `f128`.
pub(in crate::float) const fn exp10_m1_exact<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  let part = integral_part(&x);
  if x.negative || !is_integral(&x) || part > 34 {
    return None;
  }
  let value = 10u128.pow(part) - 1;
  if value >> (F::PRECISION + 1) == 0 {
    Some(number(false, value, 0, false))
  } else {
    None
  }
}

unary!(
  exp10_m1,
  exp10_m1_ladder,
  exp10_m1_again,
  less_one_special,
  exp10_m1_cutoff,
  exp10_m1_at,
  exp10_m1_exact
);
