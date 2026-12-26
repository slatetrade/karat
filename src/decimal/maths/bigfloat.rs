//! What `Decimal` maths adds to the binary numbers and the series of [`crate::maths`]: the
//! conversions of its operands and of its results, the reduction of an angle, and the bounds of the
//! series for the operands that it gives them.
//!
//! Every kernel returns an [`Approx`]: its value, and a proved bound of the error of that value. The
//! bounds count in `u = 2^(-64 * prec)`, as those of the operations do. Relative to the exact
//! value, `from_decimal`, a quotient of two rounded integers, each within `u`, errs by at most
//! `3.01 u`.

use core::cmp::Ordering;

use super::consts;
use crate::{
  int::{self, unsigned::b64},
  maths::{self, series},
  rounding::{self, RoundingMode},
};

/// A number with a capacity of `M` limbs, whose precision is chosen at run time.
pub(super) type BigFloat<const M: usize> = maths::BigFloat<M, false>;
/// Such a number, and a bound of its error.
pub(super) type Approx<const M: usize> = maths::Approx<M, false>;

/// The capacity in limbs of the precision for 308 digits, the longest decimal: 1280 bits.
pub(super) const LARGE: usize = 20;
/// The limbs of the stored constants, and so of the highest precision: 5120 bits.
pub(super) const LAST: usize = 80;

/// The coefficient of a decimal: its magnitude, and its sign, which a zero does not have.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Coefficient {
  pub(super) neg: bool,
  pub(super) mag: [u64; 16],
}

impl Coefficient {
  /// Zero.
  pub(super) const ZERO: Self = Self {
    neg: false,
    mag: [0; 16],
  };
}

/// Returns the working precision in 64-bit limbs for a target of `digits` decimal digits.
///
/// Always returns at least `4` limbs (256 bits) and at most [`LARGE`] limbs (1280 bits), keeping at
/// least 55 decimal guard digits (~200 guard bits) beyond `digits`.
#[inline]
pub(super) const fn prec_for_digits(digits: u32) -> usize {
  let bits = digits.saturating_add(24).saturating_mul(3322) / 1000 + 128;
  let limbs = (bits as usize).div_ceil(64);
  if limbs < 4 {
    4
  } else if limbs > LARGE {
    LARGE
  } else {
    limbs
  }
}

impl<const M: usize> BigFloat<M> {
  /// Converts a decimal value `(-1)^neg * mag / 10^frac` into a `BigFloat`.
  pub(super) fn from_decimal(mag: &[u64; 16], neg: bool, frac: u32, prec: usize) -> Self {
    if b64::is_zero(mag) {
      return Self::zero(prec);
    }
    let c = Self::from_limbs_slice(mag, neg, prec, 0);
    if frac == 0 {
      return c;
    }
    let p10: [u64; 16] = b64::pow10(frac);
    let d = Self::from_limbs_slice(&p10, false, prec, 0);
    c.div(&d)
  }

  /// Converts finite IEEE-754 parts into an exact `BigFloat`.
  pub(super) fn from_float_parts(parts: int::float::FloatParts, prec: usize) -> Self {
    if parts.significand == 0 {
      return Self::zero(prec);
    }
    let lz = parts.significand.leading_zeros();
    let mut mant = [0u64; M];
    mant[prec - 1] = parts.significand << lz;
    let exp2 = i64::from(parts.exponent) + i64::from(64 - lz);
    Self {
      neg: parts.negative,
      mant,
      exp2,
      prec,
      is_zero: false,
    }
  }

  /// Rounds `self` to an integer under `mode`, or returns `None` where it has more bits than any
  /// integer of `digits` decimal digits, or 1024 bits do not hold the result.
  pub(super) fn round_to_integer(&self, digits: u32, mode: RoundingMode) -> Option<Coefficient> {
    if self.is_zero {
      return Some(Coefficient::ZERO);
    }
    let prec = self.prec;
    let e = self.exp2;
    let max_bits = (i64::from(digits) * 3322) / 1000 + 2;
    if e > max_bits || e > 1024 {
      return None;
    }
    if e <= 0 {
      let half = if e < 0 {
        Ordering::Less
      } else if self.mant[prec - 1] == (1u64 << 63)
        && self.mant[..prec - 1].iter().all(|&limb| limb == 0)
      {
        Ordering::Equal
      } else {
        Ordering::Greater
      };
      return Some(
        if rounding::increments(mode, self.neg, false, half, false, true) {
          Coefficient {
            neg: self.neg,
            mag: b64::one(),
          }
        } else {
          Coefficient::ZERO
        },
      );
    }
    let int_bits = e as usize;
    let total_bits = 64 * prec;
    debug_assert!(total_bits > int_bits);
    let frac_bits = total_bits - int_bits;
    let fl = frac_bits / 64;
    let fb = (frac_bits % 64) as u32;
    let mut q = [0u64; 16];
    for (i, slot) in q.iter_mut().enumerate() {
      let src = i + fl;
      let lo = if src < prec { self.mant[src] >> fb } else { 0 };
      let hi = if fb > 0 && src + 1 < prec {
        self.mant[src + 1] << (64 - fb)
      } else {
        0
      };
      *slot = lo | hi;
    }
    let msb_idx = frac_bits - 1;
    let msb_limb = msb_idx / 64;
    let msb_bit = (msb_idx % 64) as u32;
    let half_bit = ((self.mant[msb_limb] >> msb_bit) & 1) != 0;
    let low_mask = (1u64 << msb_bit) - 1;
    let sticky =
      (self.mant[msb_limb] & low_mask) != 0 || self.mant[..msb_limb].iter().any(|&limb| limb != 0);
    let remainder_is_zero = !half_bit && !sticky;
    let half = if !half_bit {
      Ordering::Less
    } else if sticky {
      Ordering::Greater
    } else {
      Ordering::Equal
    };
    let odd = (q[0] & 1) == 1;
    let ends_0_5 = matches!(mode, RoundingMode::Up05) && b64::div_rem_limb(&q, 5).1 == 0;
    let away = rounding::increments(mode, self.neg, remainder_is_zero, half, odd, ends_0_5);
    if away {
      q = b64::checked_add(&q, &b64::one())?;
    }
    Some(Coefficient {
      neg: self.neg,
      mag: q,
    })
  }
}

impl<const M: usize> Approx<M> {
  /// The decimal `(-1)^neg * mag / 10^frac`, within `3.01 u` relative to it.
  pub(super) fn from_decimal(mag: &[u64; 16], neg: bool, frac: u32, prec: usize) -> Self {
    let value = BigFloat::from_decimal(mag, neg, frac, prec);
    Self {
      value,
      err: value.bound(2),
    }
  }

  /// A finite float, which is exact.
  pub(super) fn from_float_parts(parts: int::float::FloatParts, prec: usize) -> Self {
    let value = BigFloat::from_float_parts(parts, prec);
    Self {
      value,
      err: value.bound(0),
    }
  }
}

/// `e^x` for `|x| <= 712`.
///
/// Bound: `2^12 u` relative, and twice the absolute error of `x`. The multiple of `ln(2)` errs by at
/// most `3 u (|x| + 1)`, the rest by about `400 u` together, and an error `d <= 1` of the exponent
/// multiplies the power by at most `e^d < 1 + 2 d`.
pub(super) fn exp<const M: usize>(x: &Approx<M>) -> Approx<M> {
  debug_assert!(x.err <= 0);
  let value = series::exp(&x.value);
  let err = value.bound(12).max(value.exp2 + x.err + 1) + 1;
  Approx { value, err }
}

/// `e^x - 1` for `|x| <= 712`.
///
/// Bound, below 1/2 in magnitude: `2^10 u` relative, and 1.3 times the relative error of `x`.
/// Elsewhere: that of `e^x`, and `1.01 u` of the difference.
pub(super) fn exp_m1<const M: usize>(x: &Approx<M>) -> Approx<M> {
  if x.value.exp2 <= -1 {
    let value = series::exp_m1_series(&x.value);
    let err = value.bound(10).max(value.exp2 - x.value.exp2 + x.err + 2);
    return Approx {
      value,
      err: err + 1,
    };
  }
  let power = exp(x);
  let value = power.value.sub(&BigFloat::from_u64(1, x.value.prec));
  let err = value.bound(1).max(power.err) + 1;
  Approx { value, err }
}
/// `ln(mag / 10^frac)` for positive `mag`.
///
/// Bound, for an operand nearer to one than 1/32: `2^10 u` relative, since the argument of the
/// series is a quotient of two integers, within `3 u`. Elsewhere: `2^13 u` absolute, since the
/// multiples of `ln(2)` and `ln(10)`, at most 710 each, err by `3 u` relative, their sums by at
/// most as much again, and the series, of a root whose distance to one errs by `4 u`, by about
/// `300 u`.
pub(super) fn ln<const M: usize>(mag: &[u64; 16], frac: u32, prec: usize) -> Approx<M> {
  debug_assert!(!b64::is_zero(mag));
  let p10: [u64; 16] = b64::pow10(frac);
  let (diff, diff_neg) = if b64::cmp(mag, &p10) == Ordering::Less {
    (b64::overflowing_sub(&p10, mag).0, true)
  } else {
    (b64::overflowing_sub(mag, &p10).0, false)
  };
  let threshold = b64::shr(&p10, 5);
  if b64::cmp(&diff, &threshold) == Ordering::Less {
    let (sum_lo, carry) = b64::overflowing_add(mag, &p10);
    let mut sum17 = [0u64; 17];
    sum17[..16].copy_from_slice(&sum_lo);
    sum17[16] = u64::from(carry);
    let t = BigFloat::from_limbs_slice(&diff, diff_neg, prec, 0)
      .div(&BigFloat::from_limbs_slice(&sum17, false, prec, 0));
    let value = series::two_atanh(&t);
    return Approx {
      value,
      err: value.bound(10),
    };
  }
  let x = BigFloat::<M>::from_limbs_slice(mag, false, prec, 0);
  let mut value = series::ln(&x);
  if frac != 0 {
    let ln10 = BigFloat::from_const(&consts::LN_10_MANT, consts::LN_10_EXP2, prec);
    value = value.sub(&ln10.mul_u64(u64::from(frac)));
  }
  Approx {
    value,
    err: 13 - (64 * prec) as i64,
  }
}

/// The remainder `r` and the quotient modulo 4 of `x = mag / 10^frac` by `pi / 2`, with
/// `|r| <= pi / 4`, after Payne and Hanek. `integral` is the integral digits of the type of `x`.
///
/// Bound: `3.01 u` relative below 1/2, where `r` is `x`. Elsewhere `1.58 (x + 1) * 2^(-64 * n)`
/// absolute, for the `n` limbs of `2 / pi` that the product takes, since its floors are one floor,
/// and `4.01 u` relative for the product with `pi / 2`. A repeated evaluation takes all the limbs
/// that there are.
pub(super) fn reduce<const M: usize>(
  mag: &[u64; 16],
  frac: u32,
  integral: u32,
  prec: usize,
) -> (Approx<M>, u8) {
  let p10: [u64; 16] = b64::pow10(frac);
  if frac > 0 && b64::cmp(mag, &b64::shr(&p10, 1)) == Ordering::Less {
    return (Approx::from_decimal(mag, false, frac, prec), 0);
  }
  let limbs = if M == LAST {
    consts::TWO_OVER_PI.len()
  } else {
    let ibits = (integral * 3322).div_ceil(1000) as usize;
    let fbits = (frac * 3322).div_ceil(1000) as usize;
    ((3 * ibits + fbits + 256) / 64 + 2).clamp(8, consts::TWO_OVER_PI.len())
  };
  let mut c_len = 16;
  while c_len > 0 && mag[c_len - 1] == 0 {
    c_len -= 1;
  }
  let sl = &consts::TWO_OVER_PI[consts::TWO_OVER_PI.len() - limbs..];
  let prod_len = c_len + limbs;
  let mut prod = [0u64; 70];
  for i in 0..c_len {
    let ai = u128::from(mag[i]);
    if ai == 0 {
      continue;
    }
    let mut carry = 0u128;
    for j in 0..limbs {
      let sum = ai * u128::from(sl[j]) + u128::from(prod[i + j]) + carry;
      prod[i + j] = sum as u64;
      carry = sum >> 64;
    }
    prod[i + limbs] = carry as u64;
  }
  let mut rem_f = frac;
  while rem_f > 0 {
    let step = rem_f.min(19);
    let div = u128::from(10u64.pow(step));
    let mut rem = 0u128;
    let mut i = prod_len;
    while i > 0 {
      i -= 1;
      let cur = (rem << 64) | u128::from(prod[i]);
      prod[i] = (cur / div) as u64;
      rem = cur % div;
    }
    rem_f -= step;
  }
  let mut quarter = (prod[limbs] & 3) as u8;
  let f_neg = if (prod[limbs - 1] >> 63) != 0 {
    quarter = (quarter + 1) & 3;
    let mut carry = 1u128;
    for limb in prod.iter_mut().take(limbs) {
      let sum = u128::from(!*limb) + carry;
      *limb = sum as u64;
      carry = sum >> 64;
    }
    true
  } else {
    false
  };
  let f_bf = BigFloat::from_limbs_slice(&prod[..limbs], f_neg, prec, -((64 * limbs) as i64));
  let pi2 = BigFloat::from_const(&consts::PI_OVER_2_MANT, consts::PI_OVER_2_EXP2, prec);
  let value = f_bf.mul(&pi2);
  // `x < 2^whole`, or `x < 1` where that is negative, so `1.58 (x + 1) < 2^(max(whole, 0) + 2)`.
  let whole = bit_len(mag) - bit_len(&p10) + 1;
  let floor = whole.max(0) + 2 - (64 * limbs) as i64;
  let err = floor.max(value.bound(3)) + 1;
  (Approx { value, err }, quarter)
}

/// `(sin(r), cos(r))` for `|r| < 1`.
///
/// Bound of each: `2^10 u` relative, and the absolute error of `r`.
pub(super) fn sin_cos<const M: usize>(r: &Approx<M>) -> (Approx<M>, Approx<M>) {
  let (sin_v, cos_v) = series::sin_cos(&r.value);
  let bounded = |value: BigFloat<M>| Approx {
    value,
    err: value.bound(10).max(r.err) + 1,
  };
  (bounded(sin_v), bounded(cos_v))
}

/// The number of bits of `mag`: none for zero.
pub(super) fn bit_len(mag: &[u64; 16]) -> i64 {
  match b64::checked_ilog2(mag) {
    Some(log2) => i64::from(log2) + 1,
    None => 0,
  }
}
