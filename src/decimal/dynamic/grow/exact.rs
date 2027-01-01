//! Exact terminating decimal division (`div_exact`, `checked_div_exact`) and significant-digit
//! division (`div_significant`) for [`DynamicDecimal<D, Growable>`].

use core::{cmp::Ordering, num::NonZeroU32};

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  add::add_in_place,
  div::{divide_in_place, with_quotient},
  order::{count_digits, divisible_by_5_slice},
  text::take19,
  words::{
    bit_length, cmp_mag, cmp_pow10, fits_decimal, pow10_bits, space, trailing_zero_bits,
    trim_slice, trimmed_len, with_scaled, with_space, words_for,
  },
};
use crate::{
  DynamicDecimal, DynamicDecimalError, RoundingMode, decimal::dynamic::exact::strip_fives_u64,
  int::unsigned::b64, width::Canonical,
};

/// Takes at most `most` factors of five out of `words[..used]`, a trimmed nonzero magnitude, and
/// returns its new length and how many went.
pub(crate) fn strip_fives(words: &mut [u64], mut used: usize, most: u32) -> (usize, u32) {
  let mut gone = 0;
  while gone < most && divisible_by_5_slice(&words[..used]) {
    // `5^27` is the largest power of five in a word.
    let step = (most - gone).min(27);
    let (next, rem) = b64::div_rem_chunk_assign(words, used, 5_u64.pow(step));
    if rem != 0 {
      // The remainder has the fives of the number, fewer than `step`. What went too far is
      // multiplied back.
      let (rest, last) = strip_fives_u64(rem, step);
      let carry = b64::scale_assign(&mut words[..used], 5_u64.pow(step - last));
      debug_assert_eq!(carry, 0);
      add_in_place(false, &mut words[..used], false, &[rest]);
      return (trimmed_len(&words[..used]), gone + last);
    }
    used = next;
    gone += step;
  }
  (used, gone)
}

/// Multiplies `words[..used]` in place by `5^exp` and returns the number of words of the product.
/// `words` has room for it.
fn mul_pow5_in_place(words: &mut [u64], mut used: usize, mut exp: u32) -> usize {
  while exp > 0 {
    let step = exp.min(27);
    let carry = b64::scale_assign(&mut words[..used], 5_u64.pow(step));
    if carry != 0 {
      words[used] = carry;
      used += 1;
    }
    exp -= step;
  }
  used
}

/// Writes `src * 2^left`, cut to an integer, over all of `dst`, which has room for it, and returns
/// its length.
fn copy_shifted(dst: &mut [u64], src: &[u64], left: i64) -> usize {
  let (skip, bits) = (left.div_euclid(64), left.rem_euclid(64) as u32);
  // `src` has zeros on both sides: as a `usize`, a negative index is past its end.
  let word_at = |at: i64| -> u64 { src.get(at as usize).copied().unwrap_or(0) };
  let mut below = word_at(-skip - 1);
  for (i, slot) in dst.iter_mut().enumerate() {
    let word = word_at(i as i64 - skip);
    *slot = (word << bits) | below.unbounded_shr(64 - bits);
    below = word;
  }
  trimmed_len(dst)
}

/// Computes the exact terminating quotient `(a / b)` at the minimal scale `>= a_scale - b_scale`.
pub(crate) fn exact_ratio(
  lhs: (bool, &[u64], i32),
  rhs: (bool, &[u64], i32),
  max_digits: u32,
) -> Result<(Growable, i32), DynamicDecimalError> {
  let (a_neg, a, a_scale) = lhs;
  let (b_neg, b, b_scale) = rhs;
  let a = trim_slice(a);
  let b = trim_slice(b);
  if b.is_empty() {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  if a.is_empty() {
    let scale = i32::try_from(i64::from(a_scale) - i64::from(b_scale))
      .map_err(|_| DynamicDecimalError::ScaleOutOfRange)?;
    return Ok((Growable::zero(), scale));
  }

  // `b` is `rest * 2^twos * 5^fives`, and `a / b` terminates when `rest` divides `a`. That division
  // takes the fives that stay in `rest` out of both numbers at once, while each `5^27` that leaves
  // `b` before takes a pass of its own. So at first only about as many fives leave as `b` has more
  // twos than `a`: in decimals it mostly has about as many more fives.
  let twos = trailing_zero_bits(b);
  let shared_twos = twos.min(trailing_zero_bits(a));
  let twos_left = twos - shared_twos;
  let m = b.len() - (twos / 64) as usize;
  let room = a.len().max(m) + 1;
  let (value, scale) = with_space(room + m, |words| {
    let (num, den) = words.split_at_mut(room);
    let mut most = (twos_left / 27 + 1) as u32 * 27;
    let (at, fives) = loop {
      let n = copy_shifted(num, a, -(shared_twos as i64));
      let used = copy_shifted(den, b, -(twos as i64));
      let (used, fives) = strip_fives(den, used, most);
      let rest = &mut den[..used];
      let at = if *rest == [1] {
        0
      } else {
        divide_in_place(num, n, rest);
        used
      };
      if num[..at].iter().all(|&word| word == 0) {
        break (at, fives);
      }
      if fives < most {
        return Err(DynamicDecimalError::NonTerminating);
      }
      // `rest` can have fives that `a` does not have.
      most = u32::MAX;
    };

    // The quotient lies above the remainder. The fives that it has cancel those of `5^fives`.
    let quotient = &mut num[at..];
    let used = trimmed_len(quotient);
    let (used, shared) = strip_fives(quotient, used, fives);
    let quotient = &quotient[..used];
    let fives_left = u64::from(fives - shared);
    let places = twos_left.max(fives_left);
    let scale = i32::try_from(i64::from(a_scale) - i64::from(b_scale) + places as i64)
      .map_err(|_| DynamicDecimalError::ScaleOutOfRange)?;

    // The coefficient is `quotient * 2^left * 5^more`. `5^more` has the bits of `10^more` without
    // its zeros, and the product as many as its factors have together, or one less.
    let (left, more) = (places - twos_left, (places - fives_left) as u32);
    let bits = bit_length(quotient) + left + pow10_bits(more) - u64::from(more);
    if bits - 1 > pow10_bits(max_digits) {
      return Err(DynamicDecimalError::OutOfRange);
    }
    let mut value = space(words_for(bits)?)?;
    let used = copy_shifted(&mut value, quotient, left as i64);
    let used = mul_pow5_in_place(&mut value, used, more);
    let value = Growable::from_parts_raw(a_neg ^ b_neg, used, value);
    Ok((value, scale))
  })?;
  if !fits_decimal(value.live(), max_digits)? {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok((value, scale))
}

/// Returns `floor(log10(a / b))` for trimmed positive magnitudes `a` and `b`.
fn order_ratio(a: &[u64], b: &[u64]) -> Result<i64, DynamicDecimalError> {
  let (la, lb) = (count_digits(a)?, count_digits(b)?);
  let order = match la.cmp(&lb) {
    Ordering::Equal => cmp_mag(a, b),
    Ordering::Greater => with_scaled(b, la - lb, |b| cmp_mag(a, b))?,
    Ordering::Less => with_scaled(a, lb - la, |a| cmp_mag(a, b))?,
  };
  Ok(i64::from(la) - i64::from(lb) - i64::from(order.is_lt()))
}

/// Divides `lhs` by `rhs` and rounds once to precisely `digits` significant digits under `mode`.
pub(crate) fn significant_ratio(
  lhs: (bool, &[u64], i32),
  rhs: (bool, &[u64], i32),
  digits: NonZeroU32,
  mode: RoundingMode,
  max_digits: u32,
) -> Result<(Growable, i32), DynamicDecimalError> {
  let (a_neg, a, a_scale) = lhs;
  let (b_neg, b, b_scale) = rhs;
  let a = trim_slice(a);
  let b = trim_slice(b);
  if b.is_empty() {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  let p = digits.get();
  if p > max_digits {
    return Err(DynamicDecimalError::OutOfRange);
  }
  if a.is_empty() {
    return Ok((Growable::zero(), 0));
  }

  let neg = a_neg ^ b_neg;
  let k = i64::from(p) - 1 - order_ratio(a, b)?;
  let (mut value, _) = with_quotient(neg, a, b, k, Some(mode), max_digits, |quotient| {
    Ok(Growable::from_words(neg, quotient))
  })?;
  let mut scale = i64::from(a_scale) - i64::from(b_scale) + k;
  if cmp_pow10(value.live(), p)?.is_eq() {
    // Rounding has carried to `10^p`, which is `10^(p - 1)` at one decimal place less.
    (value.used, _) = take19(&mut value.words, value.used, 1);
    scale -= 1;
  }
  let scale = i32::try_from(scale).map_err(|_| DynamicDecimalError::ScaleOutOfRange)?;
  Ok((value, scale))
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Computes the exact terminating decimal quotient `self / rhs`, adding only the minimal
  /// fractional places beyond `self.scale() - rhs.scale()` required for termination.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero,
  /// [`DynamicDecimalError::NonTerminating`] if the reduced denominator has any prime factor other
  /// than 2 or 5, [`DynamicDecimalError::ScaleOutOfRange`] if the required scale lies outside
  /// `i32`, or [`DynamicDecimalError::OutOfRange`] if the exact coefficient exceeds `DIGITS`
  /// digits.
  pub fn div_exact(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
    let (coeff, scale) = exact_ratio(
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
      Self::DIGITS,
    )?;
    Ok(Self::from_valid_parts(coeff, scale))
  }

  /// Returns `Some(self / rhs)` when the exact terminating quotient fits, or `None` otherwise.
  #[must_use]
  #[inline]
  pub fn checked_div_exact(&self, rhs: &Self) -> Option<Self> {
    self.div_exact(rhs).ok()
  }

  /// Divides `self` by `rhs` and rounds once to precisely `digits` coefficient digits under `mode`
  /// (returning `0` at scale `0` when `self` is zero).
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero,
  /// [`DynamicDecimalError::OutOfRange`] if `digits.get() > DIGITS`, or
  /// [`DynamicDecimalError::ScaleOutOfRange`] if the post-carry scale lies outside `i32`.
  pub fn div_significant(
    &self,
    rhs: &Self,
    digits: NonZeroU32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError> {
    let (coeff, scale) = significant_ratio(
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
      digits,
      mode,
      Self::DIGITS,
    )?;
    Ok(Self::from_valid_parts(coeff, scale))
  }
}
