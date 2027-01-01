//! Multi-word unsigned division and explicit-scale decimal division (`div_round`,
//! `checked_div_round`, and `div_exact_at`) for [`DynamicDecimal<D, Growable>`].

use core::cmp::Ordering;

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  add::add_in_place,
  order::{count_digits, digit_bounds, divisible_by_5_slice},
  words::{
    cmp_mag, cmp_pow10_in_place, fits_decimal, mul_pow10_in_place, scaled_bits, trim_slice,
    with_space, words_for,
  },
};
use crate::{
  DynamicDecimal, DynamicDecimalError, RoundingMode, int::unsigned::b64, rounding, width::Canonical,
};

/// Divides `num[..n]` by `den`. The remainder goes to `num[..den.len()]`, and the quotient to the
/// words above it. Returns by how many bits the remainder, and `den` itself, are shifted to the
/// left.
///
/// `num[..n]` and `den` are trimmed and not zero. `num` is longer than both, and zero from `n` on.
pub(crate) fn divide_in_place(num: &mut [u64], n: usize, den: &mut [u64]) -> u32 {
  let m = den.len();
  debug_assert!(n > 0 && num.len() > n.max(m));
  if m == 1 {
    let (len, rem) = b64::div_rem_chunk_assign(num, n, den[0]);
    num.copy_within(..len, 1);
    num[0] = rem;
    return 0;
  }
  let shift = den[m - 1].leading_zeros();
  if shift > 0 {
    let carry = b64::shl_assign(den, shift);
    debug_assert_eq!(carry, 0);
    num[n] = b64::shl_assign(&mut num[..n], shift);
  }
  // The top of the numerator must be below `den`, so that every word of the quotient has its place.
  // The word of the carry sees to that. It stays out where it is not needed, since each word of the
  // quotient costs a pass over `den`, also if it is zero.
  let carried = num[n] != 0 || num[n - 1] >= den[m - 1];
  let len = (n + usize::from(carried)).max(m);
  let inverse = b64::reciprocal_pair(den[m - 1], den[m - 2]);
  let top = b64::divide_schoolbook(&mut num[..len], den, inverse);
  debug_assert_eq!(top, 0);
  shift
}

/// Divides `a * 10^a_gap` by `b * 10^b_gap`, both trimmed and not zero, in working space, and calls
/// `f` with the remainder, the quotient with a word to spare, the divisor, and the bits by which
/// the remainder and the divisor are shifted to the left. `f` runs while the space is taken, so it
/// asks for none itself.
pub(super) fn with_division<T>(
  (a, a_gap): (&[u64], u32),
  (b, b_gap): (&[u64], u32),
  f: impl FnOnce(&mut [u64], &mut [u64], &mut [u64], u32) -> Result<T, DynamicDecimalError>,
) -> Result<T, DynamicDecimalError> {
  // A number without zeros keeps its length.
  let len = |words: &[u64], gap| match gap {
    0 => Ok(words.len()),
    _ => words_for(scaled_bits(words, gap)),
  };
  let (n, m) = (len(a, a_gap)?, len(b, b_gap)?);
  // One word for the shift of the division, and one to spare: the carry of rounding takes it.
  let room = n.max(m) + 2;
  with_space(room + m, |words| {
    let (num, den) = words.split_at_mut(room);
    num[..a.len()].copy_from_slice(a);
    let n = mul_pow10_in_place(num, a.len(), a_gap);
    den[..b.len()].copy_from_slice(b);
    let m = mul_pow10_in_place(den, b.len(), b_gap);
    let den = &mut den[..m];
    // What is below the divisor is the remainder itself, and equal numbers leave none.
    let shift = match cmp_mag(&num[..n], den) {
      Ordering::Less => 0,
      Ordering::Equal => {
        num[..m].fill(0);
        num[m] = 1;
        0
      }
      Ordering::Greater => divide_in_place(num, n, den),
    };
    let (rem, quotient) = num.split_at_mut(m);
    f(rem, quotient, den, shift)
  })
}

/// Calls `f` with the quotient `a / b * 10^shift`, without its sign, for nonzero trimmed
/// magnitudes: cut to an integer, or with a `mode` rounded once. Returns what `f` does, and whether
/// the quotient is exact.
///
/// A quotient above `10^max_digits` is refused, and an inexact one without a `mode`. One that
/// nearly agrees with that power passes: the caller compares it with the limit when the working
/// space is free again. `f` runs while that is taken, so it asks for none itself.
pub(crate) fn with_quotient<T>(
  negative: bool,
  a: &[u64],
  b: &[u64],
  shift: i64,
  mode: Option<RoundingMode>,
  max_digits: u32,
  f: impl FnOnce(&[u64]) -> Result<T, DynamicDecimalError>,
) -> Result<(T, bool), DynamicDecimalError> {
  // The quotient of numbers with `a` and `b` digits has as many digits as this, or one more.
  let length = |a: u32, b: u32| i64::from(a) + shift - i64::from(b);
  let ((a_least, a_most), (b_least, b_most)) = (digit_bounds(a), digit_bounds(b));
  let (least, most) = (length(a_least, b_most), length(a_most, b_least));
  let limit = i64::from(max_digits);
  // The digits are counted only where the limit or a tenth of a unit lies between the bounds,
  // because the count of a long power of ten builds it.
  let digits = if (least <= limit && limit < most) || (least < -1 && -1 <= most) {
    length(count_digits(a)?, count_digits(b)?)
  } else {
    most
  };
  if digits > limit {
    return Err(DynamicDecimalError::OutOfRange);
  }
  if digits < -1 {
    // Below a tenth of a unit.
    let Some(mode) = mode else {
      return Err(DynamicDecimalError::Inexact);
    };
    let up = rounding::increments(mode, negative, false, Ordering::Less, false, true);
    let quotient: &[u64] = if up { &[1] } else { &[] };
    return Ok((f(quotient)?, false));
  }
  // The digits of `a` and `b` and the limit bound the shift now, by 2_097_152.
  let (a_gap, b_gap) = (shift.max(0) as u32, (-shift).max(0) as u32);
  with_division((a, a_gap), (b, b_gap), |rem, quotient, den, _| {
    let exact = rem.iter().all(|&word| word == 0);
    if let (Some(mode), false) = (mode, exact) {
      let odd = quotient[0] & 1 != 0;
      let ends05 = matches!(mode, RoundingMode::Up05) && divisible_by_5_slice(quotient);
      // `den - rem`, in the place of `den`: what is missing to the next quotient.
      add_in_place(false, den, true, rem);
      let half = cmp_mag(trim_slice(rem), trim_slice(den));
      if rounding::increments(mode, negative, false, half, odd, ends05) {
        add_in_place(false, quotient, false, &[1]);
      }
    }
    let quotient = trim_slice(quotient);
    match cmp_pow10_in_place(quotient, max_digits) {
      Some(Ordering::Greater) => Err(DynamicDecimalError::OutOfRange),
      Some(Ordering::Less) if mode.is_none() && !exact => Err(DynamicDecimalError::Inexact),
      _ => Ok((f(quotient)?, exact)),
    }
  })
}

/// Divides `lhs` by `rhs` at `target_scale`, checking `rhs == 0` first and enforcing `max_digits`
/// on the final quotient.
pub(crate) fn divide_at(
  lhs: (bool, &[u64], i32),
  rhs: (bool, &[u64], i32),
  target_scale: i32,
  mode: Option<RoundingMode>,
  max_digits: u32,
) -> Result<Growable, DynamicDecimalError> {
  let (a_neg, a, a_scale) = lhs;
  let (b_neg, b, b_scale) = rhs;
  let a = trim_slice(a);
  let b = trim_slice(b);
  if b.is_empty() {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  if a.is_empty() {
    return Ok(Growable::zero());
  }
  let neg = a_neg ^ b_neg;
  let shift = i64::from(target_scale) + i64::from(b_scale) - i64::from(a_scale);
  let (value, exact) = with_quotient(neg, a, b, shift, mode, max_digits, |quotient| {
    Ok(Growable::from_words(neg, quotient))
  })?;
  if !fits_decimal(value.live(), max_digits)? {
    return Err(DynamicDecimalError::OutOfRange);
  }
  if mode.is_none() && !exact {
    return Err(DynamicDecimalError::Inexact);
  }
  Ok(value)
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Divides `self` by `rhs` and rounds the exact quotient once to `scale` under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero, or
  /// [`DynamicDecimalError::OutOfRange`] if the rounded quotient at `scale` exceeds `DIGITS`
  /// coefficient digits.
  pub fn div_round(
    &self,
    rhs: &Self,
    scale: i32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError> {
    let coeff = divide_at(
      (
        self.coefficient.is_negative(),
        self.coefficient.live(),
        self.scale,
      ),
      (
        rhs.coefficient.is_negative(),
        rhs.coefficient.live(),
        rhs.scale,
      ),
      scale,
      Some(mode),
      Self::DIGITS,
    )?;
    Ok(Self::from_valid_parts(coeff, scale))
  }

  /// Returns `Some(self / rhs)` rounded once to `scale` under `mode`, or `None` on failure.
  #[must_use]
  #[inline]
  pub fn checked_div_round(&self, rhs: &Self, scale: i32, mode: RoundingMode) -> Option<Self> {
    self.div_round(rhs, scale, mode).ok()
  }

  /// Computes the exact quotient `self / rhs` at `scale` without rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero,
  /// [`DynamicDecimalError::OutOfRange`] if the truncated quotient exceeds `DIGITS` coefficient
  /// digits, or [`DynamicDecimalError::Inexact`] if the quotient is not exact at `scale`.
  pub fn div_exact_at(&self, rhs: &Self, scale: i32) -> Result<Self, DynamicDecimalError> {
    let coeff = divide_at(
      (
        self.coefficient.is_negative(),
        self.coefficient.live(),
        self.scale,
      ),
      (
        rhs.coefficient.is_negative(),
        rhs.coefficient.live(),
        rhs.scale,
      ),
      scale,
      None,
      Self::DIGITS,
    )?;
    Ok(Self::from_valid_parts(coeff, scale))
  }
}
