//! Pure `no_std` mathematical functions and constants for [`Decimal`] and [`Scaled`].
//!
//! Every function returns the exact result, rounded once under `mode`. The square root and the
//! powers that 2048 bits hold are rounded by an exact remainder, and the constants by their next
//! digit. Every other result comes from [`evaluate`]: an evaluation with a proved error bound,
//! repeated with more precision until the bound decides the rounding, up to 5,120 bits, about 1,000
//! more than any known operand needs.
//!
//! All of them compute on the stack, with zero heap allocation and zero external dependencies, for
//! every storage (inline and heap) across the full 1..=308 digit range. A first evaluation computes
//! in numbers of 8 or 20 limbs, by the digits of the type, and a repeated one in numbers of 80, in
//! a frame that only the few operands which need it take.

use core::cmp::Ordering;

use evaluate::{Base, Exp, ExpM1, Exponent, Function, Log, Operand, Power, Ratio, Target, Trig};

use super::{Decimal, FixedDecimal, MathsError, Scaled, rounded, scaled};
use crate::{
  int::{self, unsigned::b64},
  layout::{InlineCore, Layout, Storage, StorageCore, Token},
  rounding::{self, RoundingMode},
};

mod bigfloat;
mod consts;
mod evaluate;

#[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
mod tests;

mod sealed {
  use super::{Decimal, Scaled};

  /// Seals [`DecimalMaths`](super::DecimalMaths) to [`Decimal`] and [`Scaled`].
  pub trait SealedMaths {}

  impl<I, F, R> SealedMaths for Decimal<I, F, R> {}
  impl<D> SealedMaths for Scaled<D> {}
}

/// Mathematical functions and constants for fixed-point decimals ([`Decimal`] and [`Scaled`]).
///
/// Every method takes an explicit [`RoundingMode`] and returns the exact result, rounded once under
/// it to the fraction digits of `Self`. For mode-free calls under a static rounding policy, wrap
/// the decimal in [`Rounded`](crate::Rounded).
///
/// The square root and the powers that 2048 bits hold are rounded by an exact remainder, and the
/// constants by their next digit. Every other result comes from an evaluation with a proved bound
/// of its error. Where the bound leaves more than one rounding, the function is evaluated again
/// with twice the precision, up to 5,120 bits, about 1,000 more than any known operand needs.
///
/// The functions compute on the stack, and allocate only the result of a heap storage. An
/// evaluation holds its numbers in 64 or 160 bytes each, by the digits of the type, and a repeated
/// one, which few operands take, in 640, so that it takes up to about four times the stack of the
/// longest first one.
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

  /// Raises `self` to a signed integer power `exp`, rounded under `mode`. A power with the exponent
  /// zero is one, `0^0` too.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is zero and `exp < 0`, or [`MathsError::Overflow`] if
  /// the rounded result exceeds the range of `Self`, as one does where `Self` has no integral
  /// digits.
  fn try_powi(&self, exp: i64, mode: RoundingMode) -> Result<Self, MathsError>;

  /// Raises `self` to an unsigned integer power `exp`, rounded under `mode`, or returns `None` on
  /// overflow.
  #[must_use]
  #[inline]
  fn checked_powu(&self, exp: u64, mode: RoundingMode) -> Option<Self> {
    self.try_powu(exp, mode).ok()
  }

  /// Raises `self` to an unsigned integer power `exp`, rounded under `mode`. A power with the
  /// exponent zero is one, `0^0` too.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `Self`, as one
  /// does where `Self` has no integral digits.
  fn try_powu(&self, exp: u64, mode: RoundingMode) -> Result<Self, MathsError>;

  /// Raises `self` to a decimal power `exp`, rounded under `mode`, or returns `None` on domain
  /// error or overflow.
  #[must_use]
  #[inline]
  fn checked_powd<E: FixedDecimal>(&self, exp: &E, mode: RoundingMode) -> Option<Self> {
    self.try_powd(exp, mode).ok()
  }

  /// Raises `self` to a decimal power `exp`, rounded under `mode`. A power with the exponent zero
  /// is one, `0^0` too.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is zero with negative `exp`, or negative with a
  /// non-integer `exp`; returns [`MathsError::Overflow`] if the rounded result exceeds the range of
  /// `Self`, as one does where `Self` has no integral digits.
  fn try_powd<E: FixedDecimal>(&self, exp: &E, mode: RoundingMode) -> Result<Self, MathsError>;

  /// Raises `self` to an `f64` power `exp`, rounded under `mode`, or returns `None` on non-finite
  /// exponent, domain error, or overflow.
  #[must_use]
  #[inline]
  fn checked_powf(&self, exp: f64, mode: RoundingMode) -> Option<Self> {
    self.try_powf(exp, mode).ok()
  }

  /// Raises `self` to an `f64` power `exp`, rounded under `mode`. A power with the exponent zero is
  /// one, `0^0` too.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::NonFiniteExponent`] if `exp` is `NaN` or infinite,
  /// [`MathsError::Domain`] on domain error, or [`MathsError::Overflow`] if the rounded result
  /// exceeds the range of `Self`, as one does where `Self` has no integral digits.
  fn try_powf(&self, exp: f64, mode: RoundingMode) -> Result<Self, MathsError>;

  /// Returns `e^self`, rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  fn checked_exp(&self, mode: RoundingMode) -> Option<Self> {
    self.try_exp(mode).ok()
  }

  /// Returns `e^self`, rounded under `mode`. A result below one unit of the last place is no error:
  /// it rounds to zero or to one unit, as `mode` says.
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
  fn checked_pi(mode: RoundingMode) -> Option<Self>;

  /// Returns `tau = 2 * pi` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  fn checked_tau(mode: RoundingMode) -> Option<Self>;

  /// Returns Euler's number `e` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  fn checked_e(mode: RoundingMode) -> Option<Self>;

  /// Returns `ln(2)` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  fn checked_ln2(mode: RoundingMode) -> Option<Self>;

  /// Returns `ln(10)` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  fn checked_ln10(mode: RoundingMode) -> Option<Self>;

  /// Returns `sqrt(2)` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  fn checked_sqrt2(mode: RoundingMode) -> Option<Self>;
}

// ============================================================================
// Internal arithmetic helpers (zero heap allocation, inline output)
// ============================================================================

/// A `Decimal<I, F, R>` computed in the inline storage of `R`, or why there is none.
type InlineResult<I, F, R> = Result<Decimal<I, F, <R as Storage>::Inline>, MathsError>;

#[inline]
fn zero_inline<I, F, R>() -> Decimal<I, F, R::Inline>
where
  R: Storage,
{
  let zero: R::Inline = 0u64.convert(Token::new());
  Decimal::from_coeff(zero)
}

#[inline]
fn finish_inline<I, F, R>(neg: bool, mag: &[u64; 16]) -> InlineResult<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  rounded::from_mag_sign_inline::<I, F, R>(neg, mag).ok_or(MathsError::Overflow)
}

#[inline]
fn one_inline<I, F, R>() -> InlineResult<I, F, R>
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

/// Rounds a value less than half a unit from `base`, as [`evaluate::round_epsilon`] does.
fn round_epsilon_inline<I, F, R>(
  neg: bool,
  base: &[u64; 16],
  above: bool,
  mode: RoundingMode,
) -> InlineResult<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let c = evaluate::round_epsilon(neg, base, above, mode).ok_or(MathsError::Overflow)?;
  finish_inline::<I, F, R>(c.neg, &c.mag)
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

/// The type `Decimal<I, F, R>` and `mode`, as an evaluation needs them.
#[inline]
fn target<I, F, R>(mode: RoundingMode) -> Target
where
  R: Storage,
  (I, F): Layout<R>,
{
  Target {
    frac: Decimal::<I, F, R>::FRACTION,
    digits: Decimal::<I, F, R>::DIGITS,
    signed: R::SIGNED,
    mode,
  }
}

/// Evaluates `function`, from the precision for `digits` digits on, until its rounding is decided.
#[inline]
fn evaluate_inline<I, F, R>(
  function: &impl Function,
  digits: u32,
  mode: RoundingMode,
) -> InlineResult<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let c =
    evaluate::evaluate(function, digits, &target::<I, F, R>(mode)).ok_or(MathsError::Overflow)?;
  finish_inline::<I, F, R>(c.neg, &c.mag)
}

/// Computes `base^exp` in `[u64; 32]` (2048 bits), returning `None` if the result overflows.
///
/// A base of `l` bits is at least `2^(l - 1)`, so where `(l - 1) * exp` reaches the width, the bit
/// length alone proves the overflow.
fn checked_pow_limbs32(base: &[u64; 16], mut exp: u64) -> Option<[u64; 32]> {
  let log2 = u64::from(b64::checked_ilog2(base).unwrap_or(0));
  if log2.saturating_mul(exp) >= 2048 {
    return None;
  }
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

/// If `mag == 5^b` for `b >= 1`, returns `Some(b)`.
fn exact_pow5_exp(mut mag: [u64; 16]) -> Option<u32> {
  if b64::is_zero(&mag) || b64::is_one(&mag) {
    return None;
  }
  let mut exp = 0u32;
  loop {
    if b64::is_one(&mag) {
      return Some(exp);
    }
    let (q, r) = b64::div_rem_limb(&mag, 5);
    if r != 0 {
      return None;
    }
    mag = q;
    exp += 1;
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
fn int_to_decimal_inline<I, F, R>(k: i64) -> InlineResult<I, F, R>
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
fn sqrt_inline<I, F, R>(neg: bool, mag: &[u64; 16], mode: RoundingMode) -> InlineResult<I, F, R>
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

/// Scales a positive 2048-bit integer `pow_mag` by `10^shift`, rounds under `mode`, and builds
/// `Decimal<I, F, R::Inline>`.
fn finish_pos_pow32<I, F, R>(
  res_neg: bool,
  pow_mag: &[u64; 32],
  shift: i128,
  mode: RoundingMode,
) -> InlineResult<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  if shift >= 0 {
    if shift > 616 {
      return Err(MathsError::Overflow);
    }
    let val = b64::checked_mul_pow10(pow_mag, shift as u32).ok_or(MathsError::Overflow)?;
    let out: [u64; 16] = b64::checked_resize(&val).ok_or(MathsError::Overflow)?;
    return finish_inline::<I, F, R>(res_neg, &out);
  }
  let drop = shift.unsigned_abs();
  if drop <= 616 {
    let divisor: [u64; 32] = b64::pow10(drop as u32);
    let (quot, rem) = b64::div_rem(pow_mag, &divisor);
    let away = b64::rounds_away(&quot, &rem, &divisor, res_neg, mode);
    let rounded_q = if away {
      b64::checked_add(&quot, &b64::one()).ok_or(MathsError::Overflow)?
    } else {
      quot
    };
    let out: [u64; 16] = b64::checked_resize(&rounded_q).ok_or(MathsError::Overflow)?;
    return finish_inline::<I, F, R>(res_neg, &out);
  }
  if drop == 617 {
    // `2^2048 / 10^617 ~= 3.23`, so divide by `10^616` first and split the last decimal digit.
    let divisor: [u64; 32] = b64::pow10(616);
    let (quot, rem) = b64::div_rem(pow_mag, &divisor);
    let q_u64 = quot[0];
    let q0 = q_u64 / 10;
    let d = q_u64 % 10;
    let rem_is_zero = d == 0 && b64::is_zero(&rem);
    let half = match d.cmp(&5) {
      Ordering::Less => Ordering::Less,
      Ordering::Greater => Ordering::Greater,
      Ordering::Equal => {
        if b64::is_zero(&rem) {
          Ordering::Equal
        } else {
          Ordering::Greater
        }
      }
    };
    let odd = (q0 & 1) == 1;
    let ends_0_5 = matches!(mode, RoundingMode::Up05) && q0.is_multiple_of(5);
    let away = rounding::increments(mode, res_neg, rem_is_zero, half, odd, ends_0_5);
    let mut out = [0u64; 16];
    out[0] = q0 + u64::from(away);
    return finish_inline::<I, F, R>(res_neg, &out);
  }
  // `pow_mag < 2^2048 < 0.324 * 10^618`, so `0 < pow_mag / 10^drop < 0.5`.
  round_epsilon_inline::<I, F, R>(res_neg, &[0; 16], true, mode)
}

/// Evaluates `((-1)^neg * mag / 10^orig_frac)^(signed_exp)` using an exact 2048-bit integer path
/// whenever the reduced power fits, and falling back to `exp(exp * ln(|x|))` otherwise.
fn pow_signed_from_dec<I, F, R>(
  neg: bool,
  mag: &[u64; 16],
  orig_frac: u32,
  exp_neg: bool,
  exp_abs: u64,
  mode: RoundingMode,
) -> InlineResult<I, F, R>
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
  let out_frac = Decimal::<I, F, R>::FRACTION;
  if exp_abs == 1 && !exp_neg && orig_frac == out_frac {
    return finish_inline::<I, F, R>(neg, mag);
  }
  let digits = Decimal::<I, F, R>::DIGITS;
  let res_neg = neg && (exp_abs & 1) == 1;
  let (c_s, zeros) = strip_trailing_pow10(*mag);
  let e_base = i64::from(zeros) - i64::from(orig_frac);
  if b64::is_one(&c_s) {
    let signed_prod = if exp_neg {
      i128::from(e_base).saturating_mul(-i128::from(exp_abs))
    } else {
      i128::from(e_base).saturating_mul(i128::from(exp_abs))
    };
    let target_exp = signed_prod.saturating_add(i128::from(out_frac));
    if target_exp >= i128::from(digits) {
      return Err(MathsError::Overflow);
    }
    if target_exp >= 0 {
      let out: [u64; 16] = b64::pow10(target_exp as u32);
      return finish_inline::<I, F, R>(res_neg, &out);
    }
    return round_epsilon_inline::<I, F, R>(res_neg, &[0; 16], true, mode);
  }
  if exp_neg {
    if let Some(b) = exact_pow5_exp(c_s) {
      let total_bits = u128::from(b) * u128::from(exp_abs);
      if total_bits < 2048 {
        let pow_mag: [u64; 32] = b64::pow2(total_bits as u32);
        let inv_e = -i128::from(b) - i128::from(e_base);
        let shift = inv_e
          .saturating_mul(i128::from(exp_abs))
          .saturating_add(i128::from(out_frac));
        return finish_pos_pow32::<I, F, R>(res_neg, &pow_mag, shift, mode);
      }
    } else if b64::count_ones(&c_s) == 1 {
      let a = b64::checked_ilog2(&c_s).unwrap_or(0);
      let total_exp = u128::from(a) * u128::from(exp_abs);
      if total_exp <= 882 {
        let mut five = [0u64; 16];
        five[0] = 5;
        if let Some(pow_mag) = checked_pow_limbs32(&five, total_exp as u64) {
          let inv_e = -i128::from(a) - i128::from(e_base);
          let shift = inv_e
            .saturating_mul(i128::from(exp_abs))
            .saturating_add(i128::from(out_frac));
          return finish_pos_pow32::<I, F, R>(res_neg, &pow_mag, shift, mode);
        }
      }
    }
  }
  if let Some(pow_mag) = checked_pow_limbs32(&c_s, exp_abs) {
    if !exp_neg {
      let shift = i128::from(e_base)
        .saturating_mul(i128::from(exp_abs))
        .saturating_add(i128::from(out_frac));
      return finish_pos_pow32::<I, F, R>(res_neg, &pow_mag, shift, mode);
    }
    let num_exp =
      i128::from(out_frac).saturating_sub(i128::from(e_base).saturating_mul(i128::from(exp_abs)));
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
  let mut exp_mag = [0u64; 16];
  exp_mag[0] = exp_abs;
  let power = Power {
    base: Operand {
      neg: false,
      mag,
      frac: orig_frac,
    },
    exponent: Exponent::Decimal(Operand {
      neg: exp_neg,
      mag: &exp_mag,
      frac: 0,
    }),
    neg: res_neg,
  };
  evaluate_inline::<I, F, R>(&power, digits, mode)
}

/// Evaluates `x^(signed_exp)` for `x` at the scale of `Decimal<I, F, R>`.
#[inline]
fn pow_signed_inline<I, F, R>(
  neg: bool,
  mag: &[u64; 16],
  exp_neg: bool,
  exp_abs: u64,
  mode: RoundingMode,
) -> InlineResult<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  pow_signed_from_dec::<I, F, R>(
    neg,
    mag,
    Decimal::<I, F, R>::FRACTION,
    exp_neg,
    exp_abs,
    mode,
  )
}

/// If positive `mag_x / 10^frac_x` has an exact rational `q`-th root (`2 <= q <= 1023`), evaluates
/// `(mag_x / 10^frac_x)^(±p / q)` via exact integer arithmetic. Returns `None` when the `q`-th
/// root is irrational.
fn try_exact_rational_pow<I, F, R>(
  mag_x: &[u64; 16],
  frac_x: u32,
  exp_neg: bool,
  p: u64,
  q: u32,
  mode: RoundingMode,
) -> Option<InlineResult<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  debug_assert!(q >= 2 && !b64::is_zero(mag_x));
  let mut num = *mag_x;
  let tz2 = b64::lowest_one(&num).unwrap_or(0).min(frac_x);
  if tz2 > 0 {
    num = b64::shift_right(&num, tz2);
  }
  let a_x = frac_x - tz2;
  if !a_x.is_multiple_of(q) {
    return None;
  }
  let mut b_x = frac_x;
  while b_x > 0 {
    let (quot, rem) = b64::div_rem_limb(&num, 5);
    if rem == 0 {
      num = quot;
      b_x -= 1;
    } else {
      break;
    }
  }
  if !b_x.is_multiple_of(q) {
    return None;
  }
  let n = b64::nth_root(&num, q);
  let (pow_n, ovf) = b64::overflowing_pow(&n, q);
  if ovf || !b64::eq(&pow_n, &num) {
    return None;
  }
  let a_r = a_x / q;
  let b_r = b_x / q;
  let f_r = a_r.max(b_r);
  let mut n_dec = if f_r > a_r {
    b64::shift_left(&n, f_r - a_r)
  } else {
    n
  };
  let mut rem_5 = f_r - b_r;
  while rem_5 > 0 {
    let step = rem_5.min(27);
    let mul = u128::from(5u64.pow(step));
    let mut carry = 0u128;
    for limb in &mut n_dec {
      let val = u128::from(*limb) * mul + carry;
      *limb = val as u64;
      carry = val >> 64;
    }
    debug_assert_eq!(carry, 0);
    rem_5 -= step;
  }
  Some(pow_signed_from_dec::<I, F, R>(
    false, &n_dec, f_r, exp_neg, p, mode,
  ))
}

/// Evaluates `((-1)^neg_x * mag_x / 10^F)^((-1)^neg_y * mag_y / 10^frac_y)` for an exponent of
/// any decimal layout `(frac_y, digits_y)`.
fn powd_parts_inline<I, F, R>(
  neg_x: bool,
  mag_x: &[u64; 16],
  neg_y: bool,
  mag_y: &[u64; 16],
  frac_y: u32,
  digits_y: u32,
  mode: RoundingMode,
) -> InlineResult<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  if b64::is_zero(mag_y) {
    return one_inline::<I, F, R>();
  }
  if b64::is_zero(mag_x) {
    return if neg_y {
      Err(MathsError::Domain)
    } else {
      Ok(zero_inline::<I, F, R>())
    };
  }
  let frac_x = Decimal::<I, F, R>::FRACTION;
  let base = Operand {
    neg: false,
    mag: mag_x,
    frac: frac_x,
  };
  // The digits of the exponent take part in the precision that a near tie can need.
  let digits = Decimal::<I, F, R>::DIGITS.max(digits_y);
  let p10_x: [u64; 16] = b64::pow10(frac_x);
  let (y_int, y_rem) = if frac_y == 0 {
    (*mag_y, [0u64; 16])
  } else {
    let p10_y: [u64; 16] = b64::pow10(frac_y);
    b64::div_rem(mag_y, &p10_y)
  };
  if b64::is_zero(&y_rem) {
    let fits_u64 = y_int[1..].iter().all(|&limb| limb == 0);
    if fits_u64 {
      return pow_signed_from_dec::<I, F, R>(neg_x, mag_x, frac_x, neg_y, y_int[0], mode);
    }
    let res_neg = neg_x && (y_int[0] & 1) == 1;
    if b64::eq(mag_x, &p10_x) {
      return finish_inline::<I, F, R>(res_neg, &p10_x);
    }
    let power = Power {
      base,
      exponent: Exponent::Decimal(Operand {
        neg: neg_y,
        mag: &y_int,
        frac: 0,
      }),
      neg: res_neg,
    };
    return evaluate_inline::<I, F, R>(&power, digits, mode);
  }
  if neg_x {
    return Err(MathsError::Domain);
  }
  if b64::eq(mag_x, &p10_x) {
    return one_inline::<I, F, R>();
  }
  let mut p_limbs = *mag_y;
  let tz2 = b64::lowest_one(&p_limbs).unwrap_or(0).min(frac_y);
  if tz2 > 0 {
    p_limbs = b64::shift_right(&p_limbs, tz2);
  }
  let a_y = frac_y - tz2;
  let mut b_y = frac_y;
  while b_y > 0 {
    let (quot, rem) = b64::div_rem_limb(&p_limbs, 5);
    if rem == 0 {
      p_limbs = quot;
      b_y -= 1;
    } else {
      break;
    }
  }
  if a_y <= 9 && b_y <= 4 {
    let q = (1u32 << a_y) * 5u32.pow(b_y);
    if q <= 1023 && p_limbs[1..].iter().all(|&limb| limb == 0) {
      let p = p_limbs[0];
      if q == 2 && !neg_y && p == 1 {
        return sqrt_inline::<I, F, R>(false, mag_x, mode);
      }
      if let Some(res) = try_exact_rational_pow::<I, F, R>(mag_x, frac_x, neg_y, p, q, mode) {
        return res;
      }
    }
  }
  let power = Power {
    base,
    exponent: Exponent::Decimal(Operand {
      neg: neg_y,
      mag: mag_y,
      frac: frac_y,
    }),
    neg: false,
  };
  evaluate_inline::<I, F, R>(&power, digits, mode)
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

  /// Returns the square root of `self`, rounded once under `mode`.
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

  /// Raises `self` to a signed integer power `exp`, rounded under `mode`. A power with the exponent
  /// zero is one, `0^0` too.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is zero and `exp < 0`, or [`MathsError::Overflow`] if
  /// the rounded result exceeds the range of `Self`, as one does where `Self` has no integral
  /// digits.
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

  /// Raises `self` to an unsigned integer power `exp`, rounded under `mode`. A power with the
  /// exponent zero is one, `0^0` too.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `Self`, as one
  /// does where `Self` has no integral digits.
  pub fn try_powu(&self, exp: u64, mode: RoundingMode) -> Result<Self, MathsError> {
    let (neg, mag) = rounded::extract_mag_sign(self);
    pow_signed_inline::<I, F, R>(neg, &mag, false, exp, mode).map(Self::from_inline)
  }

  /// Raises `self` to a decimal power `exp`, rounded under `mode`, or returns `None` on domain
  /// error or overflow.
  #[must_use]
  #[inline]
  pub fn checked_powd<I2, F2, R2>(
    &self,
    exp: &Decimal<I2, F2, R2>,
    mode: RoundingMode,
  ) -> Option<Self>
  where
    R2: Storage,
    (I2, F2): Layout<R2>,
  {
    self.try_powd(exp, mode).ok()
  }

  /// Raises `self` to a decimal power `exp`, rounded under `mode`. A power with the exponent zero
  /// is one, `0^0` too.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is zero with negative `exp`, or negative with a
  /// non-integer `exp`; returns [`MathsError::Overflow`] if the rounded result exceeds the range of
  /// `Self`, as one does where `Self` has no integral digits.
  pub fn try_powd<I2, F2, R2>(
    &self,
    exp: &Decimal<I2, F2, R2>,
    mode: RoundingMode,
  ) -> Result<Self, MathsError>
  where
    R2: Storage,
    (I2, F2): Layout<R2>,
  {
    let (neg_x, mag_x) = rounded::extract_mag_sign(self);
    let (neg_y, mag_y) = rounded::extract_mag_sign(exp);
    powd_parts_inline::<I, F, R>(
      neg_x,
      &mag_x,
      neg_y,
      &mag_y,
      Decimal::<I2, F2, R2>::FRACTION,
      Decimal::<I2, F2, R2>::DIGITS,
      mode,
    )
    .map(Self::from_inline)
  }

  /// Raises `self` to an `f64` power `exp`, rounded under `mode`, or returns `None` on non-finite
  /// exponent, domain error, or overflow.
  #[must_use]
  #[inline]
  pub fn checked_powf(&self, exp: f64, mode: RoundingMode) -> Option<Self> {
    self.try_powf(exp, mode).ok()
  }

  /// Raises `self` to an `f64` power `exp`, rounded under `mode`. A power with the exponent zero is
  /// one, `0^0` too.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::NonFiniteExponent`] if `exp` is `NaN` or infinite,
  /// [`MathsError::Domain`] on domain error, or [`MathsError::Overflow`] if the rounded result
  /// exceeds the range of `Self`, as one does where `Self` has no integral digits.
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
    let power = Power {
      base: Operand {
        neg: false,
        mag: &mag_x,
        frac,
      },
      exponent: Exponent::Float(parts),
      neg: false,
    };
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
      return evaluate_inline::<I, F, R>(&power, Self::DIGITS, mode).map(Self::from_inline);
    }
    if neg_x {
      return Err(MathsError::Domain);
    }
    let p10: [u64; 16] = b64::pow10(frac);
    if b64::eq(&mag_x, &p10) {
      return one_inline::<I, F, R>().map(Self::from_inline);
    }
    let tz = parts.significand.trailing_zeros();
    let sig = parts.significand >> tz;
    let e2 = parts.exponent + tz as i32;
    debug_assert!(e2 < 0);
    let k = (-e2) as u32;
    if k == 1 && !parts.negative && sig == 1 {
      return sqrt_inline::<I, F, R>(false, &mag_x, mode).map(Self::from_inline);
    }
    if k <= 9
      && let Some(res) =
        try_exact_rational_pow::<I, F, R>(&mag_x, frac, parts.negative, sig, 1u32 << k, mode)
    {
      return res.map(Self::from_inline);
    }
    evaluate_inline::<I, F, R>(&power, Self::DIGITS, mode).map(Self::from_inline)
  }

  /// Returns `e^self`, rounded under `mode`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_exp(&self, mode: RoundingMode) -> Option<Self> {
    self.try_exp(mode).ok()
  }

  /// Returns `e^self`, rounded under `mode`. A result below one unit of the last place is no error:
  /// it rounds to zero or to one unit, as `mode` says.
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
    let x = Operand {
      neg,
      mag: &mag,
      frac,
    };
    evaluate_inline::<I, F, R>(&Exp { x }, Self::DIGITS, mode).map(Self::from_inline)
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
    let x = Operand {
      neg,
      mag: &mag,
      frac,
    };
    evaluate_inline::<I, F, R>(&ExpM1 { x }, Self::DIGITS, mode).map(Self::from_inline)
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
    let log = Log {
      x: Operand {
        neg,
        mag: &mag,
        frac,
      },
      base: Base::E,
    };
    evaluate_inline::<I, F, R>(&log, Self::DIGITS, mode).map(Self::from_inline)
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
    let log = Log {
      x: Operand {
        neg,
        mag: &mag,
        frac,
      },
      base: Base::Ten,
    };
    evaluate_inline::<I, F, R>(&log, Self::DIGITS, mode).map(Self::from_inline)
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
    let log = Log {
      x: Operand {
        neg,
        mag: &mag,
        frac,
      },
      base: Base::Two,
    };
    evaluate_inline::<I, F, R>(&log, Self::DIGITS, mode).map(Self::from_inline)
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
    let trig = Trig {
      x: Operand {
        neg,
        mag: &mag,
        frac,
      },
      ratio: Ratio::Sin,
    };
    evaluate_inline::<I, F, R>(&trig, Self::DIGITS, mode).map(Self::from_inline)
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
    let trig = Trig {
      x: Operand {
        neg,
        mag: &mag,
        frac,
      },
      ratio: Ratio::Cos,
    };
    evaluate_inline::<I, F, R>(&trig, Self::DIGITS, mode).map(Self::from_inline)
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
    let trig = Trig {
      x: Operand {
        neg,
        mag: &mag,
        frac,
      },
      ratio: Ratio::Tan,
    };
    evaluate_inline::<I, F, R>(&trig, Self::DIGITS, mode).map(Self::from_inline)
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
      let x = Operand {
        neg,
        mag: &mag,
        frac,
      };
      let (s, c) =
        evaluate::evaluate_sin_cos(x, &target::<I, F, R>(mode)).ok_or(MathsError::Overflow)?;
      (
        finish_inline::<I, F, R>(s.neg, &s.mag)?,
        finish_inline::<I, F, R>(c.neg, &c.mag)?,
      )
    };
    Ok((Self::from_inline(s_in), Self::from_inline(c_in)))
  }

  /// Returns `pi` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  #[inline]
  pub fn checked_pi(mode: RoundingMode) -> Option<Self> {
    constant_inline::<I, F, R>(&consts::PI, mode).map(Self::from_inline)
  }

  /// Returns `tau = 2 * pi` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  #[inline]
  pub fn checked_tau(mode: RoundingMode) -> Option<Self> {
    constant_inline::<I, F, R>(&consts::TAU, mode).map(Self::from_inline)
  }

  /// Returns Euler's number `e` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  #[inline]
  pub fn checked_e(mode: RoundingMode) -> Option<Self> {
    constant_inline::<I, F, R>(&consts::E, mode).map(Self::from_inline)
  }

  /// Returns `ln(2)` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  #[inline]
  pub fn checked_ln2(mode: RoundingMode) -> Option<Self> {
    constant_inline::<I, F, R>(&consts::LN2, mode).map(Self::from_inline)
  }

  /// Returns `ln(10)` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  #[inline]
  pub fn checked_ln10(mode: RoundingMode) -> Option<Self> {
    constant_inline::<I, F, R>(&consts::LN10, mode).map(Self::from_inline)
  }

  /// Returns `sqrt(2)` rounded under `mode`, or `None` if it does not fit in `Self`.
  #[must_use]
  #[inline]
  pub fn checked_sqrt2(mode: RoundingMode) -> Option<Self> {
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
  fn try_powd<E: FixedDecimal>(&self, exp: &E, mode: RoundingMode) -> Result<Self, MathsError> {
    let (neg_x, mag_x) = rounded::extract_mag_sign(self);
    let repr = FixedDecimal::into_repr(exp.to_inline());
    let (neg_y, mag_y) = rounded::extract_coeff_mag_sign(StorageCore::twin(&repr, Token::new()));
    powd_parts_inline::<I, F, R>(neg_x, &mag_x, neg_y, &mag_y, E::FRACTION, E::DIGITS, mode)
      .map(Self::from_inline)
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
  fn checked_pi(mode: RoundingMode) -> Option<Self> {
    Self::checked_pi(mode)
  }

  #[inline]
  fn checked_tau(mode: RoundingMode) -> Option<Self> {
    Self::checked_tau(mode)
  }

  #[inline]
  fn checked_e(mode: RoundingMode) -> Option<Self> {
    Self::checked_e(mode)
  }

  #[inline]
  fn checked_ln2(mode: RoundingMode) -> Option<Self> {
    Self::checked_ln2(mode)
  }

  #[inline]
  fn checked_ln10(mode: RoundingMode) -> Option<Self> {
    Self::checked_ln10(mode)
  }

  #[inline]
  fn checked_sqrt2(mode: RoundingMode) -> Option<Self> {
    Self::checked_sqrt2(mode)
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
  fn try_powd<E: FixedDecimal>(&self, exp: &E, mode: RoundingMode) -> Result<Self, MathsError> {
    let val = self.value().try_powd(exp, mode)?;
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
  fn checked_pi(mode: RoundingMode) -> Option<Self> {
    Some(Self::new(
      D::checked_pi(mode)?,
      scaled::fraction_scale::<Self>(),
    ))
  }

  #[inline]
  fn checked_tau(mode: RoundingMode) -> Option<Self> {
    Some(Self::new(
      D::checked_tau(mode)?,
      scaled::fraction_scale::<Self>(),
    ))
  }

  #[inline]
  fn checked_e(mode: RoundingMode) -> Option<Self> {
    Some(Self::new(
      D::checked_e(mode)?,
      scaled::fraction_scale::<Self>(),
    ))
  }

  #[inline]
  fn checked_ln2(mode: RoundingMode) -> Option<Self> {
    Some(Self::new(
      D::checked_ln2(mode)?,
      scaled::fraction_scale::<Self>(),
    ))
  }

  #[inline]
  fn checked_ln10(mode: RoundingMode) -> Option<Self> {
    Some(Self::new(
      D::checked_ln10(mode)?,
      scaled::fraction_scale::<Self>(),
    ))
  }

  #[inline]
  fn checked_sqrt2(mode: RoundingMode) -> Option<Self> {
    Some(Self::new(
      D::checked_sqrt2(mode)?,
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

  /// Raises `self` to a signed integer power `exp`, rounded under `mode`. A power with the exponent
  /// zero is one, `0^0` too.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is zero and `exp < 0`, or [`MathsError::Overflow`] if
  /// the rounded result exceeds the range of `D`, as one does where `D` has no integral digits.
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

  /// Raises `self` to an unsigned integer power `exp`, rounded under `mode`. A power with the
  /// exponent zero is one, `0^0` too.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `D`, as one does
  /// where `D` has no integral digits.
  #[inline]
  pub fn try_powu(&self, exp: u64, mode: RoundingMode) -> Result<Self, MathsError> {
    <Self as DecimalMaths>::try_powu(self, exp, mode)
  }

  /// Raises `self` to a decimal power `exp`, rounded under `mode`, or returns `None` on domain
  /// error or overflow.
  #[must_use]
  #[inline]
  pub fn checked_powd<E: FixedDecimal>(&self, exp: &E, mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_powd(self, exp, mode)
  }

  /// Raises `self` to a decimal power `exp`, rounded under `mode`. A power with the exponent zero
  /// is one, `0^0` too.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is zero with negative `exp`, or negative with a
  /// non-integer `exp`; returns [`MathsError::Overflow`] if the rounded result exceeds the range of
  /// `D`, as one does where `D` has no integral digits.
  #[inline]
  pub fn try_powd<E: FixedDecimal>(&self, exp: &E, mode: RoundingMode) -> Result<Self, MathsError> {
    <Self as DecimalMaths>::try_powd(self, exp, mode)
  }

  /// Raises `self` to an `f64` power `exp`, rounded under `mode`, or returns `None` on non-finite
  /// exponent, domain error, or overflow.
  #[must_use]
  #[inline]
  pub fn checked_powf(&self, exp: f64, mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_powf(self, exp, mode)
  }

  /// Raises `self` to an `f64` power `exp`, rounded under `mode`. A power with the exponent zero is
  /// one, `0^0` too.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::NonFiniteExponent`] if `exp` is `NaN` or infinite,
  /// [`MathsError::Domain`] on domain error, or [`MathsError::Overflow`] if the rounded result
  /// exceeds the range of `D`, as one does where `D` has no integral digits.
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

  /// Returns `e^self`, rounded under `mode`. A result below one unit of the last place is no error:
  /// it rounds to zero or to one unit, as `mode` says.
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
  pub fn checked_pi(mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_pi(mode)
  }

  /// Returns `tau = 2 * pi` rounded under `mode`, or `None` if it does not fit in `D`.
  #[must_use]
  #[inline]
  pub fn checked_tau(mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_tau(mode)
  }

  /// Returns Euler's number `e` rounded under `mode`, or `None` if it does not fit in `D`.
  #[must_use]
  #[inline]
  pub fn checked_e(mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_e(mode)
  }

  /// Returns `ln(2)` rounded under `mode`, or `None` if it does not fit in `D`.
  #[must_use]
  #[inline]
  pub fn checked_ln2(mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_ln2(mode)
  }

  /// Returns `ln(10)` rounded under `mode`, or `None` if it does not fit in `D`.
  #[must_use]
  #[inline]
  pub fn checked_ln10(mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_ln10(mode)
  }

  /// Returns `sqrt(2)` rounded under `mode`, or `None` if it does not fit in `D`.
  #[must_use]
  #[inline]
  pub fn checked_sqrt2(mode: RoundingMode) -> Option<Self> {
    <Self as DecimalMaths>::checked_sqrt2(mode)
  }
}
