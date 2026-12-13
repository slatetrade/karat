//! Pure `no_std` mathematical functions and constants for [`Decimal`] and [`Scaled`].
//!
//! All kernels compute on stack-allocated limb buffers with zero heap allocation and zero external
//! dependencies, supporting every storage (inline and heap) across the full 1..=308 digit range.

use core::cmp::Ordering;

use bigfloat::BigFloat;

use super::{Decimal, FixedDecimal, MathsError, Scaled, rounded, scaled};
use crate::{
  int::{self, unsigned::b64},
  layout::{InlineCore, Layout, Storage, Token},
  rounding::{self, RoundingMode},
};

mod bigfloat;
mod consts;

mod sealed {
  use super::{Decimal, Scaled};

  /// Seals [`DecimalMaths`](super::DecimalMaths) to [`Decimal`] and [`Scaled`].
  pub trait SealedMaths {}

  impl<I, F, R> SealedMaths for Decimal<I, F, R> {}
  impl<D> SealedMaths for Scaled<D> {}
}

/// Mathematical functions and constants for fixed-point decimals ([`Decimal`] and [`Scaled`]).
///
/// Every method takes an explicit [`RoundingMode`] and rounds the result to the precision of
/// `Self`. For mode-free calls under a static rounding policy, wrap the decimal in
/// [`Rounded`](crate::Rounded).
///
/// This trait is sealed and cannot be implemented outside this crate.
#[cfg_attr(docsrs, doc(cfg(feature = "maths")))]
pub trait DecimalMaths: sealed::SealedMaths + FixedDecimal {
  /// Returns the square root of `self`, rounded once under `mode`, or `None` on domain error or
  /// overflow.
  #[must_use]
  #[inline]
  fn checked_sqrt(&self, mode: RoundingMode) -> Option<Self> {
    self.try_sqrt(mode).ok()
  }

  /// Returns the square root of `self`, rounded once under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is negative, or [`MathsError::Overflow`] if the
  /// rounded result exceeds the range of `Self`.
  fn try_sqrt(&self, mode: RoundingMode) -> Result<Self, MathsError>;

  /// Raises `self` to a signed integer power `exp`, rounded under `mode`, or returns `None` on
  /// domain error or overflow.
  #[must_use]
  #[inline]
  fn checked_powi(&self, exp: i64, mode: RoundingMode) -> Option<Self> {
    self.try_powi(exp, mode).ok()
  }

  /// Raises `self` to a signed integer power `exp`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is zero and `exp < 0`, or [`MathsError::Overflow`]
  /// if the rounded result exceeds the range of `Self`.
  fn try_powi(&self, exp: i64, mode: RoundingMode) -> Result<Self, MathsError>;

  /// Raises `self` to an unsigned integer power `exp`, rounded under `mode`, or returns `None` on
  /// overflow.
  #[must_use]
  #[inline]
  fn checked_powu(&self, exp: u64, mode: RoundingMode) -> Option<Self> {
    self.try_powu(exp, mode).ok()
  }

  /// Raises `self` to an unsigned integer power `exp`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `Self`.
  fn try_powu(&self, exp: u64, mode: RoundingMode) -> Result<Self, MathsError>;

  /// Raises `self` to a decimal power `exp`, rounded under `mode`, or returns `None` on domain
  /// error or overflow.
  #[must_use]
  #[inline]
  fn checked_powd(&self, exp: &Self, mode: RoundingMode) -> Option<Self> {
    self.try_powd(exp, mode).ok()
  }

  /// Raises `self` to a decimal power `exp`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is zero with negative `exp`, or negative with a
  /// non-integer `exp`; returns [`MathsError::Overflow`] if the rounded result exceeds the range
  /// of `Self`.
  fn try_powd(&self, exp: &Self, mode: RoundingMode) -> Result<Self, MathsError>;

  /// Raises `self` to an `f64` power `exp`, rounded under `mode`, or returns `None` on non-finite
  /// exponent, domain error, or overflow.
  #[must_use]
  #[inline]
  fn checked_powf(&self, exp: f64, mode: RoundingMode) -> Option<Self> {
    self.try_powf(exp, mode).ok()
  }

  /// Raises `self` to an `f64` power `exp`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::NonFiniteExponent`] if `exp` is `NaN` or infinite,
  /// [`MathsError::Domain`] on domain error, or [`MathsError::Overflow`] if the rounded result
  /// exceeds the range of `Self`.
  fn try_powf(&self, exp: f64, mode: RoundingMode) -> Result<Self, MathsError>;

  /// Returns `e^self`, rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  fn checked_exp(&self, mode: RoundingMode) -> Option<Self> {
    self.try_exp(mode).ok()
  }

  /// Returns `e^self`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `Self`.
  fn try_exp(&self, mode: RoundingMode) -> Result<Self, MathsError>;

  /// Returns `e^self - 1`, rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  fn checked_exp_m1(&self, mode: RoundingMode) -> Option<Self> {
    self.try_exp_m1(mode).ok()
  }

  /// Returns `e^self - 1`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `Self`.
  fn try_exp_m1(&self, mode: RoundingMode) -> Result<Self, MathsError>;

  /// Returns the natural logarithm `ln(self)`, rounded under `mode`, or `None` on domain error or
  /// overflow.
  #[must_use]
  #[inline]
  fn checked_ln(&self, mode: RoundingMode) -> Option<Self> {
    self.try_ln(mode).ok()
  }

  /// Returns the natural logarithm `ln(self)`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self <= 0`, or [`MathsError::Overflow`] if the rounded
  /// result exceeds the range of `Self`.
  fn try_ln(&self, mode: RoundingMode) -> Result<Self, MathsError>;

  /// Returns the base-10 logarithm `log10(self)`, rounded under `mode`, or `None` on domain error
  /// or overflow.
  #[must_use]
  #[inline]
  fn checked_log10(&self, mode: RoundingMode) -> Option<Self> {
    self.try_log10(mode).ok()
  }

  /// Returns the base-10 logarithm `log10(self)`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self <= 0`, or [`MathsError::Overflow`] if the rounded
  /// result exceeds the range of `Self`.
  fn try_log10(&self, mode: RoundingMode) -> Result<Self, MathsError>;

  /// Returns the base-2 logarithm `log2(self)`, rounded under `mode`, or `None` on domain error or
  /// overflow.
  #[must_use]
  #[inline]
  fn checked_log2(&self, mode: RoundingMode) -> Option<Self> {
    self.try_log2(mode).ok()
  }

  /// Returns the base-2 logarithm `log2(self)`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self <= 0`, or [`MathsError::Overflow`] if the rounded
  /// result exceeds the range of `Self`.
  fn try_log2(&self, mode: RoundingMode) -> Result<Self, MathsError>;

  /// Returns `sin(self)` (in radians), rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  fn checked_sin(&self, mode: RoundingMode) -> Option<Self> {
    self.try_sin(mode).ok()
  }

  /// Returns `sin(self)` (in radians), rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `Self`.
  fn try_sin(&self, mode: RoundingMode) -> Result<Self, MathsError>;

  /// Returns `cos(self)` (in radians), rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  fn checked_cos(&self, mode: RoundingMode) -> Option<Self> {
    self.try_cos(mode).ok()
  }

  /// Returns `cos(self)` (in radians), rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `Self`.
  fn try_cos(&self, mode: RoundingMode) -> Result<Self, MathsError>;

  /// Returns `tan(self)` (in radians), rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  fn checked_tan(&self, mode: RoundingMode) -> Option<Self> {
    self.try_tan(mode).ok()
  }

  /// Returns `tan(self)` (in radians), rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `Self`.
  fn try_tan(&self, mode: RoundingMode) -> Result<Self, MathsError>;

  /// Returns `(sin(self), cos(self))` (in radians), rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  fn checked_sin_cos(&self, mode: RoundingMode) -> Option<(Self, Self)> {
    self.try_sin_cos(mode).ok()
  }

  /// Returns `(sin(self), cos(self))` (in radians), rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if either rounded result exceeds the range of `Self`.
  fn try_sin_cos(&self, mode: RoundingMode) -> Result<(Self, Self), MathsError>;

  /// Returns `pi` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  fn try_pi(mode: RoundingMode) -> Option<Self>;

  /// Returns `tau = 2 * pi` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  fn try_tau(mode: RoundingMode) -> Option<Self>;

  /// Returns Euler's number `e` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  fn try_e(mode: RoundingMode) -> Option<Self>;

  /// Returns `ln(2)` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  fn try_ln2(mode: RoundingMode) -> Option<Self>;

  /// Returns `ln(10)` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  fn try_ln10(mode: RoundingMode) -> Option<Self>;

  /// Returns `sqrt(2)` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  fn try_sqrt2(mode: RoundingMode) -> Option<Self>;
}

// ============================================================================
// Internal arithmetic helpers (zero heap allocation, inline output)
// ============================================================================

#[inline]
fn zero_inline<I, F, R>() -> Decimal<I, F, R::Inline>
where
  R: Storage,
{
  let zero: R::Inline = 0u64.convert(Token::new());
  Decimal::from_coeff(zero)
}

#[inline]
fn finish_inline<I, F, R>(
  neg: bool,
  mag: &[u64; 16],
) -> Result<Decimal<I, F, R::Inline>, MathsError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  rounded::from_mag_sign_inline::<I, F, R>(neg, mag).ok_or(MathsError::Overflow)
}

#[inline]
fn one_inline<I, F, R>() -> Result<Decimal<I, F, R::Inline>, MathsError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  if Decimal::<I, F, R>::INTEGRAL == 0 {
    return Err(MathsError::Overflow);
  }
  let p10: [u64; 16] = b64::pow10(Decimal::<I, F, R>::FRACTION);
  finish_inline::<I, F, R>(false, &p10)
}

/// Rounds a value whose exact magnitude is `base + eps` (`above = true`, `0 < eps < 0.5`) or
/// `base - eps` (`above = false`, `0 < eps < 0.5`, `base >= 1`) with sign `neg`.
fn round_epsilon_inline<I, F, R>(
  neg: bool,
  base: &[u64; 16],
  above: bool,
  mode: RoundingMode,
) -> Result<Decimal<I, F, R::Inline>, MathsError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let mag = if above {
    let odd = (base[0] & 1) == 1;
    let ends_0_5 = matches!(mode, RoundingMode::Up05) && b64::div_rem_limb(base, 5).1 == 0;
    let away = rounding::increments(mode, neg, false, Ordering::Less, odd, ends_0_5);
    if away {
      b64::checked_add(base, &b64::one()).ok_or(MathsError::Overflow)?
    } else {
      *base
    }
  } else {
    let q = b64::overflowing_sub(base, &b64::one()).0;
    let odd = (q[0] & 1) == 1;
    let ends_0_5 = matches!(mode, RoundingMode::Up05) && b64::div_rem_limb(&q, 5).1 == 0;
    let away = rounding::increments(mode, neg, false, Ordering::Greater, odd, ends_0_5);
    if away { *base } else { q }
  };
  finish_inline::<I, F, R>(neg, &mag)
}

/// Returns `true` when `x = mag * 10^-frac` satisfies `0 < x^2 < (1/16) * 10^-frac`, ensuring
/// that all quadratic and cubic Taylor remainders lie strictly below `0.5 * 10^-frac`.
fn is_tiny_for_quad(mag: &[u64; 16], frac: u32) -> bool {
  if frac < 2 {
    return false;
  }
  let Some(ilog2) = b64::checked_ilog2(mag) else {
    return false;
  };
  let c_bits = ilog2 + 1;
  2 * c_bits + 4 <= (frac * 3321) / 1000
}

fn finish_bf_inline<I, F, R>(
  bf: &BigFloat,
  mode: RoundingMode,
) -> Result<Decimal<I, F, R::Inline>, MathsError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let (neg, mag) = bf
    .round_to_decimal_mag_sign(
      Decimal::<I, F, R>::FRACTION,
      Decimal::<I, F, R>::DIGITS,
      mode,
    )
    .ok_or(MathsError::Overflow)?;
  finish_inline::<I, F, R>(neg, &mag)
}

/// Evaluates `(-1)^res_neg * exp(t)` with early overflow and underflow cutoffs.
fn eval_exp_signed_inline<I, F, R>(
  t: &BigFloat,
  res_neg: bool,
  mode: RoundingMode,
) -> Result<Decimal<I, F, R::Inline>, MathsError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let limit = BigFloat::from_u64(712, t.prec);
  if t.cmp_abs(&limit) == Ordering::Greater {
    return if !t.neg {
      Err(MathsError::Overflow)
    } else {
      round_epsilon_inline::<I, F, R>(res_neg, &[0; 16], true, mode)
    };
  }
  let mut val = bigfloat::exp(t);
  if res_neg {
    val = val.negated();
  }
  finish_bf_inline::<I, F, R>(&val, mode)
}

/// Computes `base^exp` in `[u64; 32]` (2048 bits), returning `None` if the result overflows.
fn checked_pow_limbs32(base: &[u64; 16], mut exp: u64) -> Option<[u64; 32]> {
  let mut acc = b64::one::<32>();
  let mut cur: [u64; 32] = b64::resize(base);
  while exp > 0 {
    if (exp & 1) == 1 {
      let (next, ovf) = b64::overflowing_mul(&acc, &cur);
      if ovf {
        return None;
      }
      acc = next;
    }
    exp >>= 1;
    if exp > 0 {
      let (sq, ovf) = b64::overflowing_mul(&cur, &cur);
      if ovf {
        return None;
      }
      cur = sq;
    }
  }
  Some(acc)
}

/// Strips trailing decimal zeros from `mag`, returning `(stripped_mag, zeros_removed)`.
fn strip_trailing_pow10(mut mag: [u64; 16]) -> ([u64; 16], u32) {
  let mut zeros = 0u32;
  loop {
    let (q, r) = b64::div_rem_limb(&mag, 10);
    if r != 0 {
      return (mag, zeros);
    }
    mag = q;
    zeros += 1;
  }
}

/// If `mag == 10^m`, returns `Some(m)`.
fn exact_pow10_exp(mut mag: [u64; 16]) -> Option<u32> {
  let mut exp = 0u32;
  loop {
    if b64::is_one(&mag) {
      return Some(exp);
    }
    let (q, r) = b64::div_rem_limb(&mag, 10);
    if r != 0 {
      return None;
    }
    mag = q;
    exp += 1;
  }
}

/// If `mag / 10^frac == 2^k` for an exact integer `k`, returns `Some(k)`.
fn exact_pow2_dec_exp(mut mag: [u64; 16], frac: u32) -> Option<i64> {
  let mut rem_f = frac;
  while rem_f > 0 {
    let step = rem_f.min(27);
    let div = 5u64.pow(step);
    let (q, r) = b64::div_rem_limb(&mag, div);
    if r != 0 {
      return None;
    }
    mag = q;
    rem_f -= step;
  }
  if b64::count_ones(&mag) != 1 {
    return None;
  }
  let log2 = b64::checked_ilog2(&mag)?;
  Some(i64::from(log2) - i64::from(frac))
}

/// Converts a signed integer `k` into `Decimal<I, F, R::Inline>`.
fn int_to_decimal_inline<I, F, R>(k: i64) -> Result<Decimal<I, F, R::Inline>, MathsError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  if k == 0 {
    return Ok(zero_inline::<I, F, R>());
  }
  let mut mag = [0u64; 16];
  mag[0] = k.unsigned_abs();
  let scaled =
    b64::checked_mul_pow10(&mag, Decimal::<I, F, R>::FRACTION).ok_or(MathsError::Overflow)?;
  finish_inline::<I, F, R>(k < 0, &scaled)
}

/// Exact single-rounding `sqrt(mag / 10^frac)` for non-negative `mag`.
fn sqrt_inline<I, F, R>(
  neg: bool,
  mag: &[u64; 16],
  mode: RoundingMode,
) -> Result<Decimal<I, F, R::Inline>, MathsError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  if b64::is_zero(mag) {
    return Ok(zero_inline::<I, F, R>());
  }
  if neg {
    return Err(MathsError::Domain);
  }
  let frac = Decimal::<I, F, R>::FRACTION;
  let s: [u64; 32] = if frac == 0 {
    b64::resize(mag)
  } else {
    let p10: [u64; 16] = b64::pow10(frac);
    rounded::mul_wide_16(mag, &p10)
  };
  let r_wide = b64::isqrt(&s);
  let r: [u64; 16] = b64::resize(&r_wide);
  let r_sq = rounded::mul_wide_16(&r, &r);
  let (rem, borrow) = b64::overflowing_sub(&s, &r_sq);
  debug_assert!(!borrow);
  let rem_is_zero = b64::is_zero(&rem);
  let half = if b64::cmp(&rem, &r_wide) == Ordering::Greater {
    Ordering::Greater
  } else {
    Ordering::Less
  };
  let odd = (r[0] & 1) == 1;
  let ends_0_5 = matches!(mode, RoundingMode::Up05) && b64::div_rem_limb(&r, 5).1 == 0;
  let away = rounding::increments(mode, false, rem_is_zero, half, odd, ends_0_5);
  let mag_out = if away {
    b64::checked_add(&r, &b64::one()).ok_or(MathsError::Overflow)?
  } else {
    r
  };
  finish_inline::<I, F, R>(false, &mag_out)
}

/// Evaluates `x^(-0.5)` for positive `x`, using an exact division path when `x * 10^frac` is a
/// perfect square and falling back to `exp(-0.5 * ln(x))` otherwise.
fn inv_sqrt_inline<I, F, R>(
  mag: &[u64; 16],
  mode: RoundingMode,
) -> Result<Decimal<I, F, R::Inline>, MathsError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let frac = Decimal::<I, F, R>::FRACTION;
  let s: [u64; 32] = if frac == 0 {
    b64::resize(mag)
  } else {
    let p10: [u64; 16] = b64::pow10(frac);
    rounded::mul_wide_16(mag, &p10)
  };
  let r_wide = b64::isqrt(&s);
  let r: [u64; 16] = b64::resize(&r_wide);
  if b64::eq(&rounded::mul_wide_16(&r, &r), &s) {
    let num: [u64; 32] = b64::pow10(2 * frac);
    let (quot, rem) = b64::div_rem(&num, &r_wide);
    let away = b64::rounds_away(&quot, &rem, &r_wide, false, mode);
    let rounded_q = if away {
      b64::checked_add(&quot, &b64::one()).ok_or(MathsError::Overflow)?
    } else {
      quot
    };
    let mag_out: [u64; 16] = b64::checked_resize(&rounded_q).ok_or(MathsError::Overflow)?;
    return finish_inline::<I, F, R>(false, &mag_out);
  }
  let prec = bigfloat::prec_for_digits(Decimal::<I, F, R>::DIGITS);
  let t = bigfloat::ln_from_dec(mag, frac, prec).shl_exp(-1).negated();
  eval_exp_signed_inline::<I, F, R>(&t, false, mode)
}

/// Evaluates `x^(signed_exp)` using an exact 2048-bit integer path whenever the reduced power
/// fits, and falling back to `exp(exp * ln(|x|))` otherwise.
fn pow_signed_inline<I, F, R>(
  neg: bool,
  mag: &[u64; 16],
  exp_neg: bool,
  exp_abs: u64,
  mode: RoundingMode,
) -> Result<Decimal<I, F, R::Inline>, MathsError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  if exp_abs == 0 {
    return one_inline::<I, F, R>();
  }
  if b64::is_zero(mag) {
    return if exp_neg {
      Err(MathsError::Domain)
    } else {
      Ok(zero_inline::<I, F, R>())
    };
  }
  if exp_abs == 1 && !exp_neg {
    return finish_inline::<I, F, R>(neg, mag);
  }
  let frac = Decimal::<I, F, R>::FRACTION;
  let digits = Decimal::<I, F, R>::DIGITS;
  let res_neg = neg && (exp_abs & 1) == 1;
  let p10: [u64; 16] = b64::pow10(frac);
  if b64::eq(mag, &p10) {
    return finish_inline::<I, F, R>(res_neg, &p10);
  }
  let (c_s, zeros) = strip_trailing_pow10(*mag);
  let e_base = i64::from(zeros) - i64::from(frac);
  if b64::is_one(&c_s) {
    let signed_prod = if exp_neg {
      i128::from(e_base).saturating_mul(-i128::from(exp_abs))
    } else {
      i128::from(e_base).saturating_mul(i128::from(exp_abs))
    };
    let target_exp = signed_prod.saturating_add(i128::from(frac));
    if target_exp >= i128::from(digits) {
      return Err(MathsError::Overflow);
    }
    if target_exp >= 0 {
      let out: [u64; 16] = b64::pow10(target_exp as u32);
      return finish_inline::<I, F, R>(res_neg, &out);
    }
    return round_epsilon_inline::<I, F, R>(res_neg, &[0; 16], true, mode);
  }
  if let Some(pow_mag) = checked_pow_limbs32(&c_s, exp_abs) {
    if !exp_neg {
      let shift = i128::from(e_base)
        .saturating_mul(i128::from(exp_abs))
        .saturating_add(i128::from(frac));
      if shift >= 0 {
        if shift > 616 {
          return Err(MathsError::Overflow);
        }
        let val = b64::checked_mul_pow10(&pow_mag, shift as u32).ok_or(MathsError::Overflow)?;
        let out: [u64; 16] = b64::checked_resize(&val).ok_or(MathsError::Overflow)?;
        return finish_inline::<I, F, R>(res_neg, &out);
      }
      let drop = shift.unsigned_abs();
      if drop <= 616 {
        let divisor: [u64; 32] = b64::pow10(drop as u32);
        let (quot, rem) = b64::div_rem(&pow_mag, &divisor);
        let away = b64::rounds_away(&quot, &rem, &divisor, res_neg, mode);
        let rounded_q = if away {
          b64::checked_add(&quot, &b64::one()).ok_or(MathsError::Overflow)?
        } else {
          quot
        };
        let out: [u64; 16] = b64::checked_resize(&rounded_q).ok_or(MathsError::Overflow)?;
        return finish_inline::<I, F, R>(res_neg, &out);
      }
      return round_epsilon_inline::<I, F, R>(res_neg, &[0; 16], true, mode);
    }
    let num_exp =
      i128::from(frac).saturating_sub(i128::from(e_base).saturating_mul(i128::from(exp_abs)));
    if num_exp < 0 {
      return round_epsilon_inline::<I, F, R>(res_neg, &[0; 16], true, mode);
    }
    if num_exp <= 616 {
      let num: [u64; 32] = b64::pow10(num_exp as u32);
      let (quot, rem) = b64::div_rem(&num, &pow_mag);
      let away = b64::rounds_away(&quot, &rem, &pow_mag, res_neg, mode);
      let rounded_q = if away {
        b64::checked_add(&quot, &b64::one()).ok_or(MathsError::Overflow)?
      } else {
        quot
      };
      let out: [u64; 16] = b64::checked_resize(&rounded_q).ok_or(MathsError::Overflow)?;
      return finish_inline::<I, F, R>(res_neg, &out);
    }
  }
  let prec = bigfloat::prec_for_digits(digits);
  let mut t = bigfloat::ln_from_dec(mag, frac, prec).mul_u64(exp_abs);
  if exp_neg {
    t = t.negated();
  }
  eval_exp_signed_inline::<I, F, R>(&t, res_neg, mode)
}

/// Rounds a precomputed irrational constant table entry to `Decimal<I, F, R::Inline>`.
fn constant_inline<I, F, R>(
  c: &consts::DecimalConstant,
  mode: RoundingMode,
) -> Option<Decimal<I, F, R::Inline>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let integral = Decimal::<I, F, R>::INTEGRAL;
  let frac = Decimal::<I, F, R>::FRACTION;
  if integral == 0 && c.int_part > 0 {
    return None;
  }
  let mut q = [0u64; 16];
  q[0] = u64::from(c.int_part);
  let target = frac as usize;
  let mut idx = 0usize;
  while idx < target {
    let end = (idx + 18).min(target);
    let mut chunk = 0u64;
    let mut mult = 1u64;
    for &byte in &c.frac_digits[idx..end] {
      chunk = chunk * 10 + u64::from(byte - b'0');
      mult *= 10;
    }
    let mut carry = u128::from(chunk);
    for limb in &mut q {
      let val = u128::from(*limb) * u128::from(mult) + carry;
      *limb = val as u64;
      carry = val >> 64;
    }
    debug_assert_eq!(carry, 0);
    idx = end;
  }
  // All six constants are irrational, so the truncated tail is never zero and a `'5'` next digit
  // is always strictly above one half.
  let next_digit = c.frac_digits[target] - b'0';
  let half = if next_digit < 5 {
    Ordering::Less
  } else {
    Ordering::Greater
  };
  let odd = (q[0] & 1) == 1;
  let ends_0_5 = matches!(mode, RoundingMode::Up05) && b64::div_rem_limb(&q, 5).1 == 0;
  let away = rounding::increments(mode, false, false, half, odd, ends_0_5);
  if away {
    q = b64::checked_add(&q, &b64::one())?;
  }
  rounded::from_mag_sign_inline::<I, F, R>(false, &q)
}

// ============================================================================
// Inherent methods on `Decimal<I, F, R>`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "maths")))]
impl<I, F, R> Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Returns the square root of `self`, rounded once under `mode`, or `None` on domain error or
  /// overflow.
  #[must_use]
  #[inline]
  pub fn checked_sqrt(&self, mode: RoundingMode) -> Option<Self> {
    self.try_sqrt(mode).ok()
  }

  /// Returns the square root of `self`, rounded once to 0.5 ULP under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is negative, or [`MathsError::Overflow`] if the
  /// rounded result exceeds the range of `Self`.
  pub fn try_sqrt(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let (neg, mag) = rounded::extract_mag_sign(self);
    sqrt_inline::<I, F, R>(neg, &mag, mode).map(Self::from_inline)
  }

  /// Raises `self` to a signed integer power `exp`, rounded under `mode`, or returns `None` on
  /// domain error or overflow.
  #[must_use]
  #[inline]
  pub fn checked_powi(&self, exp: i64, mode: RoundingMode) -> Option<Self> {
    self.try_powi(exp, mode).ok()
  }

  /// Raises `self` to a signed integer power `exp`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is zero and `exp < 0`, or [`MathsError::Overflow`]
  /// if the rounded result exceeds the range of `Self`.
  pub fn try_powi(&self, exp: i64, mode: RoundingMode) -> Result<Self, MathsError> {
    let (neg, mag) = rounded::extract_mag_sign(self);
    pow_signed_inline::<I, F, R>(neg, &mag, exp < 0, exp.unsigned_abs(), mode)
      .map(Self::from_inline)
  }

  /// Raises `self` to an unsigned integer power `exp`, rounded under `mode`, or returns `None` on
  /// overflow.
  #[must_use]
  #[inline]
  pub fn checked_powu(&self, exp: u64, mode: RoundingMode) -> Option<Self> {
    self.try_powu(exp, mode).ok()
  }

  /// Raises `self` to an unsigned integer power `exp`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `Self`.
  pub fn try_powu(&self, exp: u64, mode: RoundingMode) -> Result<Self, MathsError> {
    let (neg, mag) = rounded::extract_mag_sign(self);
    pow_signed_inline::<I, F, R>(neg, &mag, false, exp, mode).map(Self::from_inline)
  }

  /// Raises `self` to a decimal power `exp`, rounded under `mode`, or returns `None` on domain
  /// error or overflow.
  #[must_use]
  #[inline]
  pub fn checked_powd(&self, exp: &Self, mode: RoundingMode) -> Option<Self> {
    self.try_powd(exp, mode).ok()
  }

  /// Raises `self` to a decimal power `exp`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is zero with negative `exp`, or negative with a
  /// non-integer `exp`; returns [`MathsError::Overflow`] if the rounded result exceeds the range
  /// of `Self`.
  pub fn try_powd(&self, exp: &Self, mode: RoundingMode) -> Result<Self, MathsError> {
    let (neg_x, mag_x) = rounded::extract_mag_sign(self);
    let (neg_y, mag_y) = rounded::extract_mag_sign(exp);
    if b64::is_zero(&mag_y) {
      return one_inline::<I, F, R>().map(Self::from_inline);
    }
    if b64::is_zero(&mag_x) {
      return if neg_y {
        Err(MathsError::Domain)
      } else {
        Ok(Self::from_inline(zero_inline::<I, F, R>()))
      };
    }
    let frac = Self::FRACTION;
    let p10: [u64; 16] = b64::pow10(frac);
    let (y_int, y_rem) = if frac == 0 {
      (mag_y, [0u64; 16])
    } else {
      b64::div_rem(&mag_y, &p10)
    };
    let y_is_int = b64::is_zero(&y_rem);
    if y_is_int {
      let fits_u64 = y_int[1..].iter().all(|&limb| limb == 0);
      if fits_u64 {
        return pow_signed_inline::<I, F, R>(neg_x, &mag_x, neg_y, y_int[0], mode)
          .map(Self::from_inline);
      }
      let res_neg = neg_x && (y_int[0] & 1) == 1;
      if b64::eq(&mag_x, &p10) {
        return finish_inline::<I, F, R>(res_neg, &p10).map(Self::from_inline);
      }
      let prec = bigfloat::prec_for_digits(Self::DIGITS);
      let ln_x = bigfloat::ln_from_dec(&mag_x, frac, prec);
      let y_bf = BigFloat::from_limbs_slice(&y_int, neg_y, prec, 0);
      let t = y_bf.mul(&ln_x);
      return eval_exp_signed_inline::<I, F, R>(&t, res_neg, mode).map(Self::from_inline);
    }
    if neg_x {
      return Err(MathsError::Domain);
    }
    if frac > 0 && b64::is_zero(&y_int) {
      let (twice_rem, ovf) = b64::overflowing_add(&y_rem, &y_rem);
      if !ovf && b64::eq(&twice_rem, &p10) {
        return if neg_y {
          inv_sqrt_inline::<I, F, R>(&mag_x, mode).map(Self::from_inline)
        } else {
          sqrt_inline::<I, F, R>(false, &mag_x, mode).map(Self::from_inline)
        };
      }
    }
    let prec = bigfloat::prec_for_digits(Self::DIGITS);
    let ln_x = bigfloat::ln_from_dec(&mag_x, frac, prec);
    let y_bf = BigFloat::from_decimal(&mag_y, neg_y, frac, prec);
    let t = y_bf.mul(&ln_x);
    eval_exp_signed_inline::<I, F, R>(&t, false, mode).map(Self::from_inline)
  }

  /// Raises `self` to an `f64` power `exp`, rounded under `mode`, or returns `None` on non-finite
  /// exponent, domain error, or overflow.
  #[must_use]
  #[inline]
  pub fn checked_powf(&self, exp: f64, mode: RoundingMode) -> Option<Self> {
    self.try_powf(exp, mode).ok()
  }

  /// Raises `self` to an `f64` power `exp`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::NonFiniteExponent`] if `exp` is `NaN` or infinite,
  /// [`MathsError::Domain`] on domain error, or [`MathsError::Overflow`] if the rounded result
  /// exceeds the range of `Self`.
  pub fn try_powf(&self, exp: f64, mode: RoundingMode) -> Result<Self, MathsError> {
    let Ok(parts) = int::float::float_parts_f64(exp) else {
      return Err(MathsError::NonFiniteExponent);
    };
    if parts.significand == 0 {
      return one_inline::<I, F, R>().map(Self::from_inline);
    }
    let (neg_x, mag_x) = rounded::extract_mag_sign(self);
    if b64::is_zero(&mag_x) {
      return if parts.negative {
        Err(MathsError::Domain)
      } else {
        Ok(Self::from_inline(zero_inline::<I, F, R>()))
      };
    }
    let frac = Self::FRACTION;
    if parts.is_integer() {
      let tz = parts.significand.trailing_zeros();
      let sig = parts.significand >> tz;
      let shift = parts.exponent + tz as i32;
      let bit_len = (64 - sig.leading_zeros()) as i32 + shift;
      if bit_len <= 64 {
        let abs_u64 = sig << (shift as u32);
        return pow_signed_inline::<I, F, R>(neg_x, &mag_x, parts.negative, abs_u64, mode)
          .map(Self::from_inline);
      }
      // Every finite `f64` integer with magnitude >= 2^64 is even (53-bit significand).
      let p10: [u64; 16] = b64::pow10(frac);
      if b64::eq(&mag_x, &p10) {
        return one_inline::<I, F, R>().map(Self::from_inline);
      }
      let prec = bigfloat::prec_for_digits(Self::DIGITS);
      let ln_x = bigfloat::ln_from_dec(&mag_x, frac, prec);
      let y_bf = BigFloat::from_float_parts(parts, prec);
      let t = y_bf.mul(&ln_x);
      return eval_exp_signed_inline::<I, F, R>(&t, false, mode).map(Self::from_inline);
    }
    if neg_x {
      return Err(MathsError::Domain);
    }
    if exp.to_bits() == 0.5_f64.to_bits() {
      return sqrt_inline::<I, F, R>(false, &mag_x, mode).map(Self::from_inline);
    }
    if exp.to_bits() == (-0.5_f64).to_bits() {
      return inv_sqrt_inline::<I, F, R>(&mag_x, mode).map(Self::from_inline);
    }
    let prec = bigfloat::prec_for_digits(Self::DIGITS);
    let ln_x = bigfloat::ln_from_dec(&mag_x, frac, prec);
    let y_bf = BigFloat::from_float_parts(parts, prec);
    let t = y_bf.mul(&ln_x);
    eval_exp_signed_inline::<I, F, R>(&t, false, mode).map(Self::from_inline)
  }

  /// Returns `e^self`, rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_exp(&self, mode: RoundingMode) -> Option<Self> {
    self.try_exp(mode).ok()
  }

  /// Returns `e^self`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `Self`.
  pub fn try_exp(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let (neg, mag) = rounded::extract_mag_sign(self);
    if b64::is_zero(&mag) {
      return one_inline::<I, F, R>().map(Self::from_inline);
    }
    let frac = Self::FRACTION;
    if is_tiny_for_quad(&mag, frac) {
      let p10: [u64; 16] = b64::pow10(frac);
      let base = if !neg {
        b64::checked_add(&p10, &mag).ok_or(MathsError::Overflow)?
      } else {
        b64::overflowing_sub(&p10, &mag).0
      };
      return round_epsilon_inline::<I, F, R>(false, &base, true, mode).map(Self::from_inline);
    }
    let prec = bigfloat::prec_for_digits(Self::DIGITS);
    let x_bf = BigFloat::from_decimal(&mag, neg, frac, prec);
    eval_exp_signed_inline::<I, F, R>(&x_bf, false, mode).map(Self::from_inline)
  }

  /// Returns `e^self - 1`, rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_exp_m1(&self, mode: RoundingMode) -> Option<Self> {
    self.try_exp_m1(mode).ok()
  }

  /// Returns `e^self - 1`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `Self`.
  pub fn try_exp_m1(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let (neg, mag) = rounded::extract_mag_sign(self);
    if b64::is_zero(&mag) {
      return Ok(Self::from_inline(zero_inline::<I, F, R>()));
    }
    let frac = Self::FRACTION;
    if is_tiny_for_quad(&mag, frac) {
      return round_epsilon_inline::<I, F, R>(neg, &mag, !neg, mode).map(Self::from_inline);
    }
    let prec = bigfloat::prec_for_digits(Self::DIGITS);
    let x_bf = BigFloat::from_decimal(&mag, neg, frac, prec);
    let limit = BigFloat::from_u64(712, prec);
    if x_bf.cmp_abs(&limit) == Ordering::Greater {
      return if !neg {
        Err(MathsError::Overflow)
      } else {
        let p10: [u64; 16] = b64::pow10(frac);
        round_epsilon_inline::<I, F, R>(true, &p10, false, mode).map(Self::from_inline)
      };
    }
    let res = bigfloat::exp_m1(&x_bf);
    finish_bf_inline::<I, F, R>(&res, mode).map(Self::from_inline)
  }

  /// Returns the natural logarithm `ln(self)`, rounded under `mode`, or `None` on domain error or
  /// overflow.
  #[must_use]
  #[inline]
  pub fn checked_ln(&self, mode: RoundingMode) -> Option<Self> {
    self.try_ln(mode).ok()
  }

  /// Returns the natural logarithm `ln(self)`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self <= 0`, or [`MathsError::Overflow`] if the rounded
  /// result exceeds the range of `Self`.
  pub fn try_ln(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let (neg, mag) = rounded::extract_mag_sign(self);
    if neg || b64::is_zero(&mag) {
      return Err(MathsError::Domain);
    }
    let frac = Self::FRACTION;
    let p10: [u64; 16] = b64::pow10(frac);
    if b64::eq(&mag, &p10) {
      return Ok(Self::from_inline(zero_inline::<I, F, R>()));
    }
    let prec = bigfloat::prec_for_digits(Self::DIGITS);
    let res = bigfloat::ln_from_dec(&mag, frac, prec);
    finish_bf_inline::<I, F, R>(&res, mode).map(Self::from_inline)
  }

  /// Returns the base-10 logarithm `log10(self)`, rounded under `mode`, or `None` on domain error
  /// or overflow.
  #[must_use]
  #[inline]
  pub fn checked_log10(&self, mode: RoundingMode) -> Option<Self> {
    self.try_log10(mode).ok()
  }

  /// Returns the base-10 logarithm `log10(self)`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self <= 0`, or [`MathsError::Overflow`] if the rounded
  /// result exceeds the range of `Self`.
  pub fn try_log10(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let (neg, mag) = rounded::extract_mag_sign(self);
    if neg || b64::is_zero(&mag) {
      return Err(MathsError::Domain);
    }
    let frac = Self::FRACTION;
    if let Some(m) = exact_pow10_exp(mag) {
      return int_to_decimal_inline::<I, F, R>(i64::from(m) - i64::from(frac))
        .map(Self::from_inline);
    }
    let prec = bigfloat::prec_for_digits(Self::DIGITS);
    let ln10 = BigFloat::from_const(&consts::LN_10_MANT, consts::LN_10_EXP2, prec);
    let res = bigfloat::ln_from_dec(&mag, frac, prec).div(&ln10);
    finish_bf_inline::<I, F, R>(&res, mode).map(Self::from_inline)
  }

  /// Returns the base-2 logarithm `log2(self)`, rounded under `mode`, or `None` on domain error or
  /// overflow.
  #[must_use]
  #[inline]
  pub fn checked_log2(&self, mode: RoundingMode) -> Option<Self> {
    self.try_log2(mode).ok()
  }

  /// Returns the base-2 logarithm `log2(self)`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self <= 0`, or [`MathsError::Overflow`] if the rounded
  /// result exceeds the range of `Self`.
  pub fn try_log2(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let (neg, mag) = rounded::extract_mag_sign(self);
    if neg || b64::is_zero(&mag) {
      return Err(MathsError::Domain);
    }
    let frac = Self::FRACTION;
    if let Some(k) = exact_pow2_dec_exp(mag, frac) {
      return int_to_decimal_inline::<I, F, R>(k).map(Self::from_inline);
    }
    let prec = bigfloat::prec_for_digits(Self::DIGITS);
    let ln2 = BigFloat::from_const(&consts::LN_2_MANT, consts::LN_2_EXP2, prec);
    let res = bigfloat::ln_from_dec(&mag, frac, prec).div(&ln2);
    finish_bf_inline::<I, F, R>(&res, mode).map(Self::from_inline)
  }

  /// Returns `sin(self)` (in radians), rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_sin(&self, mode: RoundingMode) -> Option<Self> {
    self.try_sin(mode).ok()
  }

  /// Returns `sin(self)` (in radians), rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `Self`.
  pub fn try_sin(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let (neg, mag) = rounded::extract_mag_sign(self);
    if b64::is_zero(&mag) {
      return Ok(Self::from_inline(zero_inline::<I, F, R>()));
    }
    let frac = Self::FRACTION;
    if is_tiny_for_quad(&mag, frac) {
      return round_epsilon_inline::<I, F, R>(neg, &mag, false, mode).map(Self::from_inline);
    }
    let prec = bigfloat::prec_for_digits(Self::DIGITS);
    let (s_bf, _) = bigfloat::sin_cos_from_dec(&mag, neg, frac, Self::INTEGRAL, prec);
    finish_bf_inline::<I, F, R>(&s_bf, mode).map(Self::from_inline)
  }

  /// Returns `cos(self)` (in radians), rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_cos(&self, mode: RoundingMode) -> Option<Self> {
    self.try_cos(mode).ok()
  }

  /// Returns `cos(self)` (in radians), rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `Self`.
  pub fn try_cos(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let (neg, mag) = rounded::extract_mag_sign(self);
    if b64::is_zero(&mag) {
      return one_inline::<I, F, R>().map(Self::from_inline);
    }
    let frac = Self::FRACTION;
    if is_tiny_for_quad(&mag, frac) {
      let p10: [u64; 16] = b64::pow10(frac);
      return round_epsilon_inline::<I, F, R>(false, &p10, false, mode).map(Self::from_inline);
    }
    let prec = bigfloat::prec_for_digits(Self::DIGITS);
    let (_, c_bf) = bigfloat::sin_cos_from_dec(&mag, neg, frac, Self::INTEGRAL, prec);
    finish_bf_inline::<I, F, R>(&c_bf, mode).map(Self::from_inline)
  }

  /// Returns `tan(self)` (in radians), rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_tan(&self, mode: RoundingMode) -> Option<Self> {
    self.try_tan(mode).ok()
  }

  /// Returns `tan(self)` (in radians), rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `Self`.
  pub fn try_tan(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let (neg, mag) = rounded::extract_mag_sign(self);
    if b64::is_zero(&mag) {
      return Ok(Self::from_inline(zero_inline::<I, F, R>()));
    }
    let frac = Self::FRACTION;
    if is_tiny_for_quad(&mag, frac) {
      return round_epsilon_inline::<I, F, R>(neg, &mag, true, mode).map(Self::from_inline);
    }
    let prec = bigfloat::prec_for_digits(Self::DIGITS);
    let (s_bf, c_bf) = bigfloat::sin_cos_from_dec(&mag, neg, frac, Self::INTEGRAL, prec);
    if c_bf.is_zero {
      return Err(MathsError::Overflow);
    }
    let t_bf = s_bf.div(&c_bf);
    finish_bf_inline::<I, F, R>(&t_bf, mode).map(Self::from_inline)
  }

  /// Returns `(sin(self), cos(self))` (in radians), rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_sin_cos(&self, mode: RoundingMode) -> Option<(Self, Self)> {
    self.try_sin_cos(mode).ok()
  }

  /// Returns `(sin(self), cos(self))` (in radians), rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if either rounded result exceeds the range of `Self`.
  pub fn try_sin_cos(&self, mode: RoundingMode) -> Result<(Self, Self), MathsError> {
    let (neg, mag) = rounded::extract_mag_sign(self);
    if b64::is_zero(&mag) {
      let c = one_inline::<I, F, R>()?;
      return Ok((
        Self::from_inline(zero_inline::<I, F, R>()),
        Self::from_inline(c),
      ));
    }
    let frac = Self::FRACTION;
    let (s_in, c_in) = if is_tiny_for_quad(&mag, frac) {
      let p10: [u64; 16] = b64::pow10(frac);
      let s = round_epsilon_inline::<I, F, R>(neg, &mag, false, mode)?;
      let c = round_epsilon_inline::<I, F, R>(false, &p10, false, mode)?;
      (s, c)
    } else {
      let prec = bigfloat::prec_for_digits(Self::DIGITS);
      let (s_bf, c_bf) = bigfloat::sin_cos_from_dec(&mag, neg, frac, Self::INTEGRAL, prec);
      let s = finish_bf_inline::<I, F, R>(&s_bf, mode)?;
      let c = finish_bf_inline::<I, F, R>(&c_bf, mode)?;
      (s, c)
    };
    Ok((Self::from_inline(s_in), Self::from_inline(c_in)))
  }

  /// Returns `pi` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  #[inline]
  pub fn try_pi(mode: RoundingMode) -> Option<Self> {
    constant_inline::<I, F, R>(&consts::PI, mode).map(Self::from_inline)
  }

  /// Returns `tau = 2 * pi` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  #[inline]
  pub fn try_tau(mode: RoundingMode) -> Option<Self> {
    constant_inline::<I, F, R>(&consts::TAU, mode).map(Self::from_inline)
  }

  /// Returns Euler's number `e` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  #[inline]
  pub fn try_e(mode: RoundingMode) -> Option<Self> {
    constant_inline::<I, F, R>(&consts::E, mode).map(Self::from_inline)
  }

  /// Returns `ln(2)` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  #[inline]
  pub fn try_ln2(mode: RoundingMode) -> Option<Self> {
    constant_inline::<I, F, R>(&consts::LN2, mode).map(Self::from_inline)
  }

  /// Returns `ln(10)` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  #[inline]
  pub fn try_ln10(mode: RoundingMode) -> Option<Self> {
    constant_inline::<I, F, R>(&consts::LN10, mode).map(Self::from_inline)
  }

  /// Returns `sqrt(2)` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  #[inline]
  pub fn try_sqrt2(mode: RoundingMode) -> Option<Self> {
    constant_inline::<I, F, R>(&consts::SQRT2, mode).map(Self::from_inline)
  }
}

// ============================================================================
// `DecimalMaths` for `Decimal<I, F, R>` and `Scaled<D>`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "maths")))]
impl<I, F, R> DecimalMaths for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
  Self: FixedDecimal,
{
  #[inline]
  fn try_sqrt(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    Self::try_sqrt(self, mode)
  }

  #[inline]
  fn try_powi(&self, exp: i64, mode: RoundingMode) -> Result<Self, MathsError> {
    Self::try_powi(self, exp, mode)
  }

  #[inline]
  fn try_powu(&self, exp: u64, mode: RoundingMode) -> Result<Self, MathsError> {
    Self::try_powu(self, exp, mode)
  }

  #[inline]
  fn try_powd(&self, exp: &Self, mode: RoundingMode) -> Result<Self, MathsError> {
    Self::try_powd(self, exp, mode)
  }

  #[inline]
  fn try_powf(&self, exp: f64, mode: RoundingMode) -> Result<Self, MathsError> {
    Self::try_powf(self, exp, mode)
  }

  #[inline]
  fn try_exp(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    Self::try_exp(self, mode)
  }

  #[inline]
  fn try_exp_m1(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    Self::try_exp_m1(self, mode)
  }

  #[inline]
  fn try_ln(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    Self::try_ln(self, mode)
  }

  #[inline]
  fn try_log10(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    Self::try_log10(self, mode)
  }

  #[inline]
  fn try_log2(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    Self::try_log2(self, mode)
  }

  #[inline]
  fn try_sin(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    Self::try_sin(self, mode)
  }

  #[inline]
  fn try_cos(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    Self::try_cos(self, mode)
  }

  #[inline]
  fn try_tan(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    Self::try_tan(self, mode)
  }

  #[inline]
  fn try_sin_cos(&self, mode: RoundingMode) -> Result<(Self, Self), MathsError> {
    Self::try_sin_cos(self, mode)
  }

  #[inline]
  fn try_pi(mode: RoundingMode) -> Option<Self> {
    Self::try_pi(mode)
  }

  #[inline]
  fn try_tau(mode: RoundingMode) -> Option<Self> {
    Self::try_tau(mode)
  }

  #[inline]
  fn try_e(mode: RoundingMode) -> Option<Self> {
    Self::try_e(mode)
  }

  #[inline]
  fn try_ln2(mode: RoundingMode) -> Option<Self> {
    Self::try_ln2(mode)
  }

  #[inline]
  fn try_ln10(mode: RoundingMode) -> Option<Self> {
    Self::try_ln10(mode)
  }

  #[inline]
  fn try_sqrt2(mode: RoundingMode) -> Option<Self> {
    Self::try_sqrt2(mode)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "maths")))]
impl<D> DecimalMaths for Scaled<D>
where
  D: DecimalMaths,
  Self: FixedDecimal,
{
  #[inline]
  fn try_sqrt(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let val = self.value().try_sqrt(mode)?;
    Ok(Self::new(val, scaled::fraction_scale::<Self>()))
  }

  #[inline]
  fn try_powi(&self, exp: i64, mode: RoundingMode) -> Result<Self, MathsError> {
    let val = self.value().try_powi(exp, mode)?;
    Ok(Self::new(val, scaled::fraction_scale::<Self>()))
  }

  #[inline]
  fn try_powu(&self, exp: u64, mode: RoundingMode) -> Result<Self, MathsError> {
    let val = self.value().try_powu(exp, mode)?;
    Ok(Self::new(val, scaled::fraction_scale::<Self>()))
  }

  #[inline]
  fn try_powd(&self, exp: &Self, mode: RoundingMode) -> Result<Self, MathsError> {
    let val = self.value().try_powd(exp.value(), mode)?;
    Ok(Self::new(val, scaled::fraction_scale::<Self>()))
  }

  #[inline]
  fn try_powf(&self, exp: f64, mode: RoundingMode) -> Result<Self, MathsError> {
    let val = self.value().try_powf(exp, mode)?;
    Ok(Self::new(val, scaled::fraction_scale::<Self>()))
  }

  #[inline]
  fn try_exp(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let val = self.value().try_exp(mode)?;
    Ok(Self::new(val, scaled::fraction_scale::<Self>()))
  }

  #[inline]
  fn try_exp_m1(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let val = self.value().try_exp_m1(mode)?;
    Ok(Self::new(val, scaled::fraction_scale::<Self>()))
  }

  #[inline]
  fn try_ln(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let val = self.value().try_ln(mode)?;
    Ok(Self::new(val, scaled::fraction_scale::<Self>()))
  }

  #[inline]
  fn try_log10(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let val = self.value().try_log10(mode)?;
    Ok(Self::new(val, scaled::fraction_scale::<Self>()))
  }

  #[inline]
  fn try_log2(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let val = self.value().try_log2(mode)?;
    Ok(Self::new(val, scaled::fraction_scale::<Self>()))
  }

  #[inline]
  fn try_sin(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let val = self.value().try_sin(mode)?;
    Ok(Self::new(val, scaled::fraction_scale::<Self>()))
  }

  #[inline]
  fn try_cos(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let val = self.value().try_cos(mode)?;
    Ok(Self::new(val, scaled::fraction_scale::<Self>()))
  }

  #[inline]
  fn try_tan(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    let val = self.value().try_tan(mode)?;
    Ok(Self::new(val, scaled::fraction_scale::<Self>()))
  }

  #[inline]
  fn try_sin_cos(&self, mode: RoundingMode) -> Result<(Self, Self), MathsError> {
    let (s, c) = self.value().try_sin_cos(mode)?;
    let scale = scaled::fraction_scale::<Self>();
    Ok((Self::new(s, scale), Self::new(c, scale)))
  }

  #[inline]
  fn try_pi(mode: RoundingMode) -> Option<Self> {
    Some(Self::new(
      D::try_pi(mode)?,
      scaled::fraction_scale::<Self>(),
    ))
  }

  #[inline]
  fn try_tau(mode: RoundingMode) -> Option<Self> {
    Some(Self::new(
      D::try_tau(mode)?,
      scaled::fraction_scale::<Self>(),
    ))
  }

  #[inline]
  fn try_e(mode: RoundingMode) -> Option<Self> {
    Some(Self::new(D::try_e(mode)?, scaled::fraction_scale::<Self>()))
  }

  #[inline]
  fn try_ln2(mode: RoundingMode) -> Option<Self> {
    Some(Self::new(
      D::try_ln2(mode)?,
      scaled::fraction_scale::<Self>(),
    ))
  }

  #[inline]
  fn try_ln10(mode: RoundingMode) -> Option<Self> {
    Some(Self::new(
      D::try_ln10(mode)?,
      scaled::fraction_scale::<Self>(),
    ))
  }

  #[inline]
  fn try_sqrt2(mode: RoundingMode) -> Option<Self> {
    Some(Self::new(
      D::try_sqrt2(mode)?,
      scaled::fraction_scale::<Self>(),
    ))
  }
}

// ============================================================================
// Inherent methods on `Scaled<D>`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "maths")))]
impl<D> Scaled<D>
where
  D: DecimalMaths,
  Self: FixedDecimal,
{
  /// Returns the square root of `self`, rounded once under `mode`, or `None` on domain error or
  /// overflow. The result takes the fraction digits of `D` as its scale.
  #[must_use]
  #[inline]
  pub fn checked_sqrt(&self, mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_sqrt(self, mode)
  }

  /// Returns the square root of `self`, rounded once under `mode`. The result takes the fraction
  /// digits of `D` as its scale.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is negative, or [`MathsError::Overflow`] if the
  /// rounded result exceeds the range of `D`.
  #[inline]
  pub fn try_sqrt(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    <Self as DecimalMaths>::try_sqrt(self, mode)
  }

  /// Raises `self` to a signed integer power `exp`, rounded under `mode`, or returns `None` on
  /// domain error or overflow.
  #[must_use]
  #[inline]
  pub fn checked_powi(&self, exp: i64, mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_powi(self, exp, mode)
  }

  /// Raises `self` to a signed integer power `exp`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is zero and `exp < 0`, or [`MathsError::Overflow`]
  /// if the rounded result exceeds the range of `D`.
  #[inline]
  pub fn try_powi(&self, exp: i64, mode: RoundingMode) -> Result<Self, MathsError> {
    <Self as DecimalMaths>::try_powi(self, exp, mode)
  }

  /// Raises `self` to an unsigned integer power `exp`, rounded under `mode`, or returns `None` on
  /// overflow.
  #[must_use]
  #[inline]
  pub fn checked_powu(&self, exp: u64, mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_powu(self, exp, mode)
  }

  /// Raises `self` to an unsigned integer power `exp`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `D`.
  #[inline]
  pub fn try_powu(&self, exp: u64, mode: RoundingMode) -> Result<Self, MathsError> {
    <Self as DecimalMaths>::try_powu(self, exp, mode)
  }

  /// Raises `self` to a decimal power `exp`, rounded under `mode`, or returns `None` on domain
  /// error or overflow.
  #[must_use]
  #[inline]
  pub fn checked_powd(&self, exp: &Self, mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_powd(self, exp, mode)
  }

  /// Raises `self` to a decimal power `exp`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is zero with negative `exp`, or negative with a
  /// non-integer `exp`; returns [`MathsError::Overflow`] if the rounded result exceeds the range
  /// of `D`.
  #[inline]
  pub fn try_powd(&self, exp: &Self, mode: RoundingMode) -> Result<Self, MathsError> {
    <Self as DecimalMaths>::try_powd(self, exp, mode)
  }

  /// Raises `self` to an `f64` power `exp`, rounded under `mode`, or returns `None` on non-finite
  /// exponent, domain error, or overflow.
  #[must_use]
  #[inline]
  pub fn checked_powf(&self, exp: f64, mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_powf(self, exp, mode)
  }

  /// Raises `self` to an `f64` power `exp`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::NonFiniteExponent`] if `exp` is `NaN` or infinite,
  /// [`MathsError::Domain`] on domain error, or [`MathsError::Overflow`] if the rounded result
  /// exceeds the range of `D`.
  #[inline]
  pub fn try_powf(&self, exp: f64, mode: RoundingMode) -> Result<Self, MathsError> {
    <Self as DecimalMaths>::try_powf(self, exp, mode)
  }

  /// Returns `e^self`, rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_exp(&self, mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_exp(self, mode)
  }

  /// Returns `e^self`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `D`.
  #[inline]
  pub fn try_exp(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    <Self as DecimalMaths>::try_exp(self, mode)
  }

  /// Returns `e^self - 1`, rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_exp_m1(&self, mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_exp_m1(self, mode)
  }

  /// Returns `e^self - 1`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `D`.
  #[inline]
  pub fn try_exp_m1(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    <Self as DecimalMaths>::try_exp_m1(self, mode)
  }

  /// Returns the natural logarithm `ln(self)`, rounded under `mode`, or `None` on domain error or
  /// overflow.
  #[must_use]
  #[inline]
  pub fn checked_ln(&self, mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_ln(self, mode)
  }

  /// Returns the natural logarithm `ln(self)`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self <= 0`, or [`MathsError::Overflow`] if the rounded
  /// result exceeds the range of `D`.
  #[inline]
  pub fn try_ln(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    <Self as DecimalMaths>::try_ln(self, mode)
  }

  /// Returns the base-10 logarithm `log10(self)`, rounded under `mode`, or `None` on domain error
  /// or overflow.
  #[must_use]
  #[inline]
  pub fn checked_log10(&self, mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_log10(self, mode)
  }

  /// Returns the base-10 logarithm `log10(self)`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self <= 0`, or [`MathsError::Overflow`] if the rounded
  /// result exceeds the range of `D`.
  #[inline]
  pub fn try_log10(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    <Self as DecimalMaths>::try_log10(self, mode)
  }

  /// Returns the base-2 logarithm `log2(self)`, rounded under `mode`, or `None` on domain error or
  /// overflow.
  #[must_use]
  #[inline]
  pub fn checked_log2(&self, mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_log2(self, mode)
  }

  /// Returns the base-2 logarithm `log2(self)`, rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self <= 0`, or [`MathsError::Overflow`] if the rounded
  /// result exceeds the range of `D`.
  #[inline]
  pub fn try_log2(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    <Self as DecimalMaths>::try_log2(self, mode)
  }

  /// Returns `sin(self)` (in radians), rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_sin(&self, mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_sin(self, mode)
  }

  /// Returns `sin(self)` (in radians), rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `D`.
  #[inline]
  pub fn try_sin(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    <Self as DecimalMaths>::try_sin(self, mode)
  }

  /// Returns `cos(self)` (in radians), rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_cos(&self, mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_cos(self, mode)
  }

  /// Returns `cos(self)` (in radians), rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `D`.
  #[inline]
  pub fn try_cos(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    <Self as DecimalMaths>::try_cos(self, mode)
  }

  /// Returns `tan(self)` (in radians), rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_tan(&self, mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_tan(self, mode)
  }

  /// Returns `tan(self)` (in radians), rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `D`.
  #[inline]
  pub fn try_tan(&self, mode: RoundingMode) -> Result<Self, MathsError> {
    <Self as DecimalMaths>::try_tan(self, mode)
  }

  /// Returns `(sin(self), cos(self))` (in radians), rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_sin_cos(&self, mode: RoundingMode) -> Option<(Self, Self)> {
    <Self as DecimalMaths>::checked_sin_cos(self, mode)
  }

  /// Returns `(sin(self), cos(self))` (in radians), rounded under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if either rounded result exceeds the range of `D`.
  #[inline]
  pub fn try_sin_cos(&self, mode: RoundingMode) -> Result<(Self, Self), MathsError> {
    <Self as DecimalMaths>::try_sin_cos(self, mode)
  }

  /// Returns `pi` rounded under `mode`, or `None` if it does not fit in `D`.
  #[must_use]
  #[inline]
  pub fn try_pi(mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::try_pi(mode)
  }

  /// Returns `tau = 2 * pi` rounded under `mode`, or `None` if it does not fit in `D`.
  #[must_use]
  #[inline]
  pub fn try_tau(mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::try_tau(mode)
  }

  /// Returns Euler's number `e` rounded under `mode`, or `None` if it does not fit in `D`.
  #[must_use]
  #[inline]
  pub fn try_e(mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::try_e(mode)
  }

  /// Returns `ln(2)` rounded under `mode`, or `None` if it does not fit in `D`.
  #[must_use]
  #[inline]
  pub fn try_ln2(mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::try_ln2(mode)
  }

  /// Returns `ln(10)` rounded under `mode`, or `None` if it does not fit in `D`.
  #[must_use]
  #[inline]
  pub fn try_ln10(mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::try_ln10(mode)
  }

  /// Returns `sqrt(2)` rounded under `mode`, or `None` if it does not fit in `D`.
  #[must_use]
  #[inline]
  pub fn try_sqrt2(mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::try_sqrt2(mode)
  }
}
