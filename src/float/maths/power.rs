//! Powers with a float and with an integer for the exponent, roots of any degree, and the powers of
//! one and a number. Each is `e^t`, for the logarithm of the base times the exponent.

use core::num::FpCategory;

use super::{
  super::{
    division,
    format::Spec,
    round::{self, Unpacked},
  },
  Approx, Value, beside, beyond, bit_length, is_integral, is_one,
  logarithm::one_plus,
  nan, number, odd_part, operand, special,
};
use crate::int;

/// Which power of a base the evaluations compute. The base is positive and is not one, but for
/// `Compound` it is above -1 and is not zero.
#[derive(Clone, Copy)]
pub(in crate::float) enum Power {
  /// To a number that is not zero.
  Float(Unpacked),
  /// To an integer that is not zero.
  Times(i32),
  /// To the inverse of an integer that is not zero.
  Root(i32),
  /// Of one and the base, to an integer that is not zero.
  Compound(i32),
}

/// The exponent `t` for which the power is `e^t`.
pub(in crate::float) const fn exponent_at<const N: usize>(x: Unpacked, power: Power) -> Approx<N> {
  let x = operand::<N>(&x);
  match power {
    Power::Float(y) => operand::<N>(&y).mul(&x.ln()),
    Power::Times(n) => x.ln().mul_int(n),
    Power::Root(n) => x.ln().div_int(n),
    Power::Compound(n) => x.ln_1p().mul_int(n),
  }
}

/// Where the exponent alone decides: from `2^15` on the power is beyond every format, and next to
/// zero it is right beside one.
pub(in crate::float) const fn power_cutoff<F: Spec, const N: usize>(
  t: &Approx<N>,
) -> Option<Unpacked> {
  let up = !t.value.neg;
  if t.value.exp2 > 15 {
    Some(beyond(false, up))
  } else if t.value.exp2 <= -(F::PRECISION as i64 + 2) {
    Some(beside(false, 1, 0, up))
  } else {
    None
  }
}

/// The power by an evaluation in `N` limbs, or `None` if that leaves its rounding open.
const fn power_step<F: Spec, const N: usize>(x: Unpacked, power: Power) -> Option<Unpacked> {
  let t = exponent_at::<N>(x, power);
  match power_cutoff::<F, N>(&t) {
    Some(value) => Some(value),
    None => t.exp().unrounded(F::PRECISION),
  }
}

/// As [`power_step`], for the last evaluation.
const fn power_last_step<F: Spec, const N: usize>(x: Unpacked, power: Power) -> Unpacked {
  let t = exponent_at::<N>(x, power);
  match power_cutoff::<F, N>(&t) {
    Some(value) => value,
    None => t.exp().last(F::PRECISION),
  }
}

/// The evaluations of a power, with the limbs that `ladder!` gives a function of two operands. It
/// is not that macro because the cutoffs read what each evaluation computes first.
const fn power_ladder<F: Spec>(x: Unpacked, power: Power) -> Unpacked {
  // The length of the base tells whether its power to an integer has few bits, and then it is a few
  // products. A root takes longer, so it waits for an evaluation that leaves the rounding open.
  let is_quick = match power {
    Power::Float(y) => is_integral(&y),
    Power::Times(_) | Power::Compound(_) => true,
    Power::Root(_) => false,
  };
  if is_quick && let Some(value) = power_exact::<F>(x, power) {
    return value;
  }
  let first = if F::BITS <= 32 {
    power_step::<F, 1>(x, power)
  } else if F::PRECISION <= 64 {
    power_step::<F, 2>(x, power)
  } else {
    power_step::<F, 3>(x, power)
  };
  if let Some(value) = first {
    return value;
  }
  if !is_quick && let Some(value) = power_exact::<F>(x, power) {
    return value;
  }
  power_again::<F>(x, power)
}

#[cold]
#[inline(never)]
const fn power_again<F: Spec>(x: Unpacked, power: Power) -> Unpacked {
  if F::BITS <= 16 {
    return power_last_step::<F, 2>(x, power);
  }
  if F::BITS == 32
    && let Some(value) = power_step::<F, 2>(x, power)
  {
    return value;
  }
  power_last_step::<F, 10>(x, power)
}

/// The power where it is a breakpoint, or right beside one for a reason that no evaluation sees.
/// One that is beyond every format may be left to [`power_cutoff`].
pub(in crate::float) const fn power_exact<F: Spec>(x: Unpacked, power: Power) -> Option<Unpacked> {
  match power {
    Power::Float(y) => powf_exact::<F>(&x, y.negative, odd_part(&y)),
    Power::Times(n) => powi_exact::<F>(&x, n),
    Power::Root(n) => nth_root_exact(&x, n),
    Power::Compound(n) => compound_exact::<F>(&x, n),
  }
}

/// `x^y` for `y = k * 2^f`, or `-k * 2^f` if `inverse`, with an odd `k`.
///
/// With `x = m * 2^e` and an odd `m` above one, a power below zero has no last bit, and one above
/// zero is rational only if `-f` square roots can be taken of `x`, one after another. It has at
/// most `PRECISION + 1` bits only for a `k * 2^f` up to that number.
const fn powf_exact<F: Spec>(
  x: &Unpacked,
  inverse: bool,
  (k, mut f): (u128, i32),
) -> Option<Unpacked> {
  let (mut m, mut e) = odd_part(x);
  if m == 1 {
    // The exponent of the power is `e * k * 2^f`. From `2^17` on it is beyond every format, and so
    // it is with a larger `k` or `2^f`. `e` is below `2^15`.
    if k >> 17 != 0 || f < -15 || f > 16 || f < 0 && e % (1 << -f) != 0 {
      return None;
    }
    let part = if f < 0 {
      (e >> -f) as i64
    } else {
      (e as i64) << f
    };
    let exponent = part * k as i64;
    if exponent.unsigned_abs() >> 17 != 0 {
      return None;
    }
    let exponent = exponent as i32;
    return Some(number(
      false,
      1,
      if inverse { -exponent } else { exponent },
      false,
    ));
  }
  let most = F::PRECISION as u128 + 1;
  if inverse || f < -7 || f > 7 || k > most || f > 0 && k << f > most {
    return None;
  }
  while f < 0 {
    let root = m.isqrt();
    if e % 2 != 0 || root * root != m {
      return None;
    }
    (m, e, f) = (root, e / 2, f + 1);
  }
  let times = (k << f) as i32;
  // With `l` bits, `m` is at least `2^(l - 1)`.
  let bits = u128::BITS - m.leading_zeros();
  if (bits - 1) * times.unsigned_abs() > F::PRECISION {
    return None;
  }
  let mut value = 1u128;
  let mut i = 0;
  while i < times {
    value = match value.checked_mul(m) {
      Some(value) if value >> most == 0 => value,
      _ => return None,
    };
    i += 1;
  }
  Some(number(false, value, e * times, false))
}

/// As [`powf_exact`], for `x^n`.
const fn powi_exact<F: Spec>(x: &Unpacked, n: i32) -> Option<Unpacked> {
  let zeros = n.trailing_zeros();
  let odd = n.unsigned_abs() >> zeros;
  powf_exact::<F>(x, n < 0, (odd as u128, zeros as i32))
}

/// The root of degree `n` of a number that is the `n`-th power of another one, which has fewer
/// bits. With a degree below zero, only the root of a power of two has a last bit.
const fn nth_root_exact(x: &Unpacked, n: i32) -> Option<Unpacked> {
  let (m, e) = odd_part(x);
  let degree = n.unsigned_abs();
  if !e.unsigned_abs().is_multiple_of(degree) {
    return None;
  }
  // `i32::MIN` divides only a zero, and has no magnitude in an `i32`.
  let exponent = (e as i64 / n as i64) as i32;
  if m == 1 {
    return Some(number(false, 1, exponent, false));
  }
  if n < 0 || degree >= u128::BITS - m.leading_zeros() {
    return None;
  }
  let root = int::u128::nth_root(m, degree);
  if root.pow(degree) == m {
    Some(number(false, root, exponent, false))
  } else {
    None
  }
}

/// `(1 + x)^n` for a sum of few bits. For a large `x` it is `x^n` and about the part `n / x` of
/// that, so it is right beside `x^n` if that is a breakpoint.
const fn compound_exact<F: Spec>(x: &Unpacked, n: i32) -> Option<Unpacked> {
  let bits = (u32::BITS - n.unsigned_abs().leading_zeros()) as i32;
  if bit_length(x) >= F::PRECISION as i32 + 3 + bits {
    return match powi_exact::<F>(x, n) {
      Some(power) => Some(beside(false, power.significand, power.exponent, n > 0)),
      None => None,
    };
  }
  match one_plus::<F>(x) {
    Some(sum) => powi_exact::<F>(&sum, n),
    None => None,
  }
}

const ONE: Unpacked = number(false, 1, 0, false);

const fn is_zero(x: &Unpacked) -> bool {
  matches!(x.category, FpCategory::Zero)
}

const fn is_infinite(x: &Unpacked) -> bool {
  matches!(x.category, FpCategory::Infinite)
}

const fn is_number(x: &Unpacked) -> bool {
  matches!(x.category, FpCategory::Subnormal | FpCategory::Normal)
}

/// The power of a NaN, a zero, an infinity, one or minus one: to an exponent below zero if
/// `inverse`, and `negative` for a negative base and an odd exponent.
const fn power_special(x: &Unpacked, negative: bool, inverse: bool) -> Option<Value> {
  Some(match x.category {
    FpCategory::Nan => Value::Number(*x),
    FpCategory::Zero if inverse => Value::Pole(negative),
    FpCategory::Infinite if inverse => Value::Number(special(FpCategory::Zero, negative)),
    FpCategory::Zero | FpCategory::Infinite => Value::Number(special(x.category, negative)),
    _ if is_one(x) => Value::Number(number(negative, 1, 0, false)),
    FpCategory::Subnormal | FpCategory::Normal => return None,
  })
}

/// The square of a positive number.
const fn square(x: &Unpacked) -> Unpacked {
  let (low, high) = int::u128::carrying_mul_add(x.significand, x.significand, 0, 0);
  if high == 0 {
    return number(false, low, 2 * x.exponent, false);
  }
  // The top 128 bits, and a sticky bit for the bits below them.
  let free = high.leading_zeros();
  let dropped = u128::BITS - free;
  number(
    false,
    (high << free) | (low >> dropped),
    2 * x.exponent + dropped as i32,
    low << free != 0,
  )
}

/// The reciprocal of a positive number, with `PRECISION + 1` bits or one more.
const fn reciprocal<F: Spec>(x: &Unpacked) -> Unpacked {
  let shift = F::PRECISION + u128::BITS - x.significand.leading_zeros();
  let (quotient, rest) = if F::BITS <= u32::BITS {
    let (quotient, rest) = division::small::divide::<F>(1, x.significand as u32, shift);
    (quotient as u128, rest as u128)
  } else {
    division::wide::divide::<F>(1, x.significand, shift)
  };
  number(false, quotient, -x.exponent - shift as i32, rest != 0)
}

/// The power of the magnitude of `x`, negative if the flag is set.
const fn power<F: Spec>(x: Unpacked, power: Power, negative: bool) -> Value {
  let base = Unpacked {
    negative: false,
    ..x
  };
  let value = match power {
    // One division, nothing, or one product.
    Power::Times(-1) => reciprocal::<F>(&base),
    Power::Times(1) => base,
    Power::Times(2) => square(&base),
    _ => power_ladder::<F>(base, power),
  };
  Value::Number(Unpacked { negative, ..value })
}

/// `x^y`.
pub(in crate::float) const fn powf<F: Spec>(x: u128, y: u128) -> Value {
  let nan = nan::<F>(x, y);
  let (x, y) = (round::unpack::<F>(x), round::unpack::<F>(y));
  let one = is_number(&x) && !x.negative && is_one(&x);
  if (one || is_zero(&y)) && !x.signaling && !y.signaling {
    return Value::Number(ONE);
  }
  if let Some(nan) = nan {
    return nan;
  }
  if is_infinite(&y) {
    if is_number(&x) && is_one(&x) {
      return Value::Number(ONE);
    }
    let above_one = is_infinite(&x) || is_number(&x) && bit_length(&x) > 0;
    let category = if above_one == y.negative {
      FpCategory::Zero
    } else {
      FpCategory::Infinite
    };
    return Value::Number(special(category, false));
  }
  // `y` is an odd number times `2^exponent`: an odd integer at 0, an even one above, and no integer
  // below.
  let (odd, exponent) = odd_part(&y);
  if x.negative && is_number(&x) && exponent < 0 {
    return Value::Invalid;
  }
  let negative = x.negative && exponent == 0;
  if let Some(value) = power_special(&x, negative, y.negative) {
    return value;
  }
  // For 1 and 2 of either sign as integers, `power` has a shorter way.
  let exponent = if odd == 1 && (exponent == 0 || exponent == 1) {
    let n = 1 << exponent;
    Power::Times(if y.negative { -n } else { n })
  } else {
    Power::Float(y)
  };
  power::<F>(x, exponent, negative)
}

/// `x^n`.
pub(in crate::float) const fn powi<F: Spec>(x: u128, n: i32) -> Value {
  let x = round::unpack::<F>(x);
  if n == 0 && !x.signaling {
    return Value::Number(ONE);
  }
  let negative = x.negative && n % 2 != 0;
  match power_special(&x, negative, n < 0) {
    Some(value) => value,
    None => power::<F>(x, Power::Times(n), negative),
  }
}

/// The root of `x` of degree `n`.
pub(in crate::float) const fn nth_root<F: Spec>(x: u128, n: i32) -> Value {
  let x = round::unpack::<F>(x);
  let odd = n % 2 != 0;
  let below_zero = x.negative && (is_number(&x) || is_infinite(&x));
  if n == 0 || below_zero && !odd {
    return Value::Invalid;
  }
  let negative = x.negative && odd;
  match power_special(&x, negative, n < 0) {
    Some(value) => value,
    None => power::<F>(x, Power::Root(n), negative),
  }
}

/// The cube root of `x`.
pub(in crate::float) const fn cbrt<F: Spec>(x: u128) -> Value {
  nth_root::<F>(x, 3)
}

/// `(1 + x)^n`.
pub(in crate::float) const fn compound<F: Spec>(x: u128, n: i32) -> Value {
  let x = round::unpack::<F>(x);
  if matches!(x.category, FpCategory::Nan) && (n != 0 || x.signaling) {
    return Value::Number(x);
  }
  if x.negative && (is_infinite(&x) || is_number(&x) && bit_length(&x) > 0) {
    // One and a number of -1 or below.
    if is_infinite(&x) || !is_one(&x) {
      return Value::Invalid;
    }
    if n < 0 {
      return Value::Pole(false);
    }
    if n > 0 {
      return Value::Number(special(FpCategory::Zero, false));
    }
  }
  if n == 0 || is_zero(&x) {
    return Value::Number(ONE);
  }
  if is_infinite(&x) {
    let category = if n < 0 {
      FpCategory::Zero
    } else {
      FpCategory::Infinite
    };
    return Value::Number(special(category, false));
  }
  Value::Number(power_ladder::<F>(x, Power::Compound(n)))
}
