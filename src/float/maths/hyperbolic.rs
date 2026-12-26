//! The hyperbolic sine, cosine and tangent, and their inverses.
//!
//! Next to zero, where a power is near one, they are made of `e^t - 1` and `ln(1 + t)`, which keep
//! the digits there.

use core::num::FpCategory;

use super::{
  super::{format::Spec, round::Unpacked},
  Approx, Value, beside, beyond, bit_length,
  circular::is_tiny,
  integral_part, is_one,
  ladder::{never, unary},
  magnitude, number, one, special,
};

const fn two<const N: usize>() -> Approx<N> {
  one().shl_exp(1)
}

/// `(a + a / (a + 1)) / 2`, for `a = e^|x| - 1`.
pub(in crate::float) const fn sinh_at<const N: usize>(x: Unpacked) -> Approx<N> {
  let a = magnitude(&x).exp_m1();
  let twice = a.add(&a.div(&a.add(&one())));
  twice.shl_exp(-1).signed(x.negative)
}

/// `(b + 1 / b) / 2`, for `b = e^|x|`.
pub(in crate::float) const fn cosh_at<const N: usize>(x: Unpacked) -> Approx<N> {
  let b = magnitude(&x).exp();
  b.add(&one().div(&b)).shl_exp(-1)
}

/// `a / (a + 2)`, for `a = e^(2 |x|) - 1`.
pub(in crate::float) const fn tanh_at<const N: usize>(x: Unpacked) -> Approx<N> {
  let a = magnitude(&x).shl_exp(1).exp_m1();
  a.div(&a.add(&two())).signed(x.negative)
}

/// `ln(|x| + sqrt(1 + x^2))`, as `ln(1 + t)` for `t = |x| + x^2 / (1 + sqrt(1 + x^2))`.
pub(in crate::float) const fn asinh_at<const N: usize>(x: Unpacked) -> Approx<N> {
  let magnitude = magnitude(&x);
  let square = magnitude.mul(&magnitude);
  let root = one().add(&square).sqrt();
  let rest = square.div(&one().add(&root));
  magnitude.add(&rest).ln_1p().signed(x.negative)
}

/// `ln(x + sqrt(x^2 - 1))`, as `ln(1 + t)` for `t = y + sqrt(y (y + 2))` and `y = x - 1`, for a
/// number above one: `y` is exact next to it, and never zero.
pub(in crate::float) const fn acosh_at<const N: usize>(x: Unpacked) -> Approx<N> {
  let y = magnitude(&x).sub(&one());
  let root = y.mul(&y.add(&two())).sqrt();
  y.add(&root).ln_1p()
}

/// `ln(1 + 2 |x| / (1 - |x|)) / 2`, for a number below one: `1 - |x|` is exact next to it, and
/// never zero.
pub(in crate::float) const fn atanh_at<const N: usize>(x: Unpacked) -> Approx<N> {
  let magnitude = magnitude(&x);
  let quotient = magnitude.shl_exp(1).div(&one().sub(&magnitude));
  quotient.ln_1p().shl_exp(-1).signed(x.negative)
}

const fn one_with(negative: bool) -> Value {
  Value::Number(number(negative, 1, 0, false))
}

/// What a function gives that has a zero in zero and an infinity in one.
const fn odd_special(x: &Unpacked) -> Option<Value> {
  match x.category {
    FpCategory::Nan | FpCategory::Zero | FpCategory::Infinite => Some(Value::Number(*x)),
    FpCategory::Subnormal | FpCategory::Normal => None,
  }
}

const fn cosh_special(x: &Unpacked) -> Option<Value> {
  match x.category {
    FpCategory::Zero => Some(one_with(false)),
    FpCategory::Infinite => Some(Value::Number(special(FpCategory::Infinite, false))),
    _ => odd_special(x),
  }
}

const fn tanh_special(x: &Unpacked) -> Option<Value> {
  match x.category {
    FpCategory::Infinite => Some(one_with(x.negative)),
    _ => odd_special(x),
  }
}

const fn acosh_special(x: &Unpacked) -> Option<Value> {
  match x.category {
    FpCategory::Nan => Some(Value::Number(*x)),
    _ if x.negative => Some(Value::Invalid),
    FpCategory::Zero => Some(Value::Invalid),
    FpCategory::Infinite => Some(Value::Number(*x)),
    _ if is_one(x) => Some(Value::Number(special(FpCategory::Zero, false))),
    FpCategory::Subnormal | FpCategory::Normal => {
      if bit_length(x) <= 0 {
        Some(Value::Invalid)
      } else {
        None
      }
    }
  }
}

const fn atanh_special(x: &Unpacked) -> Option<Value> {
  match x.category {
    FpCategory::Nan | FpCategory::Zero => Some(Value::Number(*x)),
    FpCategory::Infinite => Some(Value::Invalid),
    _ if is_one(x) => Some(Value::Pole(x.negative)),
    FpCategory::Subnormal | FpCategory::Normal => {
      if bit_length(x) > 0 {
        Some(Value::Invalid)
      } else {
        None
      }
    }
  }
}

/// A number right beside a tiny `x`: `farther` from zero, or nearer.
const fn beside_itself<F: Spec>(x: &Unpacked, farther: bool) -> Option<Unpacked> {
  if is_tiny::<F>(x) {
    Some(beside(x.negative, x.significand, x.exponent, farther))
  } else {
    None
  }
}

/// Next to zero the sine is right beside `x`, by `x^3 / 6`. From `2^15` on it is beyond every
/// format.
pub(in crate::float) const fn sinh_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  if bit_length(&x) > 15 {
    Some(beyond(x.negative, true))
  } else {
    beside_itself::<F>(&x, true)
  }
}

/// Next to zero the cosine is right above one, by `x^2 / 2`. From `2^15` on it is beyond every
/// format.
pub(in crate::float) const fn cosh_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  if bit_length(&x) > 15 {
    Some(beyond(false, true))
  } else if is_tiny::<F>(&x) {
    Some(beside(false, 1, 0, true))
  } else {
    None
  }
}

/// Next to zero the tangent is right beside `x`, by `x^3 / 3`. Of a large number it is right beside
/// one, by `2 e^(-2 |x|)`, which is below `2^-(PRECISION + 2)` from `(PRECISION + 3) ln(2) / 2` on.
pub(in crate::float) const fn tanh_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  if integral_part(&x) >= ((F::PRECISION + 3) * 3466).div_ceil(10_000) {
    Some(beside(x.negative, 1, 0, false))
  } else {
    beside_itself::<F>(&x, false)
  }
}

/// Next to zero the inverse sine is right beside `x`, by `x^3 / 6`.
pub(in crate::float) const fn asinh_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  beside_itself::<F>(&x, false)
}

/// Next to zero the inverse tangent is right beside `x`, by `x^3 / 3`.
pub(in crate::float) const fn atanh_cutoff<F: Spec>(x: Unpacked) -> Option<Unpacked> {
  beside_itself::<F>(&x, true)
}

unary!(
  sinh,
  sinh_ladder,
  sinh_again,
  odd_special,
  sinh_cutoff,
  sinh_at,
  never
);

unary!(
  cosh,
  cosh_ladder,
  cosh_again,
  cosh_special,
  cosh_cutoff,
  cosh_at,
  never
);

unary!(
  tanh,
  tanh_ladder,
  tanh_again,
  tanh_special,
  tanh_cutoff,
  tanh_at,
  never
);

unary!(
  asinh,
  asinh_ladder,
  asinh_again,
  odd_special,
  asinh_cutoff,
  asinh_at,
  never
);

unary!(
  acosh,
  acosh_ladder,
  acosh_again,
  acosh_special,
  never,
  acosh_at,
  never
);

unary!(
  atanh,
  atanh_ladder,
  atanh_again,
  atanh_special,
  atanh_cutoff,
  atanh_at,
  never
);
