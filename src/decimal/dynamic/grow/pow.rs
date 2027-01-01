//! Exact nonnegative integer powers for [`DynamicDecimal<D, Growable>`].

use core::cmp::Ordering;

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  mul::multiply,
  order::{count_digits, digit_bounds},
  words::{
    SPACE_WORDS, bit_length, cmp_pow10_in_place, fits_decimal, pow10_bits, with_space, words_for,
  },
};
use crate::{DynamicDecimal, DynamicDecimalError, width::Canonical};

/// Raises `base`, which is not zero, to `exponent` between the two halves of `words`. Returns
/// `None` if a product does not fit in one half.
///
/// A power that reaches `10^max_digits` is refused. One that nearly agrees with that limit can
/// pass: the caller compares it when the working space is free again.
fn raise(
  negative: bool,
  base: &[u64],
  exponent: u32,
  max_digits: u32,
  words: &mut [u64],
) -> Result<Option<Growable>, DynamicDecimalError> {
  let (mut power, mut next) = words.split_at_mut(words.len() / 2);
  let Some(head) = power.get_mut(..base.len()) else {
    return Ok(None);
  };
  head.copy_from_slice(base);
  let mut used = base.len();
  // Below the highest bit of the exponent, each bit squares the power, and each that is set then
  // multiplies it by the base.
  for bit in (0..exponent.ilog2()).rev() {
    for times_base in [false, true] {
      if times_base && (exponent >> bit) & 1 == 0 {
        continue;
      }
      let x = &power[..used];
      let y = if times_base { base } else { x };
      // A product has as many bits as its factors have together, or one less.
      if bit_length(x) + bit_length(y) - 1 > pow10_bits(max_digits) {
        return Err(DynamicDecimalError::OutOfRange);
      }
      let Some(product) = next.get_mut(..x.len() + y.len()) else {
        return Ok(None);
      };
      used = multiply(product, x, y);
      core::mem::swap(&mut power, &mut next);
    }
  }
  let power = &power[..used];
  if cmp_pow10_in_place(power, max_digits).is_some_and(Ordering::is_ge) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok(Some(Growable::from_words(negative, power)))
}

/// Raises `(neg, live)` at `scale` to `exponent` under digit cap `max_digits` without allocating
/// on an unchecked exponent.
fn pow_growable(
  neg: bool,
  live: &[u64],
  scale: i32,
  exponent: u32,
  max_digits: u32,
) -> Result<(Growable, i32), DynamicDecimalError> {
  if exponent == 0 {
    return Ok((Growable::one(), 0));
  }
  let target_scale = i64::from(scale) * i64::from(exponent);
  let scale = i32::try_from(target_scale).map_err(|_| DynamicDecimalError::ScaleOutOfRange)?;
  let negative = neg && (exponent & 1) != 0;
  // A power of zero or of one has the digits of its base, and so has a first power.
  if live.is_empty() || *live == [1] || exponent == 1 {
    return Ok((Growable::from_words(negative, live), scale));
  }

  let (bits, most) = (bit_length(live), pow10_bits(max_digits));
  let times = u64::from(exponent);
  // The base is at least `2^(bits - 1)`, and at least `10^(digits - 1)`. Its digits are counted
  // only where an upper bound leaves it open, because the count of a long power of ten builds it.
  let too_long = |digits: u32| u64::from(digits - 1) * times >= u64::from(max_digits);
  let (_, bound) = digit_bounds(live);
  if (bits - 1) * times >= most || (too_long(bound) && too_long(count_digits(live)?)) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let on_stack = with_space(SPACE_WORDS, |words| {
    raise(negative, live, exponent, max_digits, words)
  })?;
  let value = match on_stack {
    Some(value) => value,
    None => {
      // Two factors that are multiplied have at most `bits * times` bits together, and at most
      // `most + 1`. Two numbers of `n` bits together have at most `words_for(n - 1) + 1` words.
      let half = words_for((bits * times).min(most))? + 1;
      with_space(2 * half, |words| {
        raise(negative, live, exponent, max_digits, words)
      })?
      .ok_or(DynamicDecimalError::OutOfRange)?
    }
  };
  if !fits_decimal(value.live(), max_digits)? {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok((value, scale))
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Raises `self` to a nonnegative integer `exponent`, returning `1` at scale `0` for
  /// `exponent == 0` (including `0^0`).
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::ScaleOutOfRange`] if `exponent * self.scale()` lies outside
  /// `i32` (including for zero), or [`DynamicDecimalError::OutOfRange`] if the exact power exceeds
  /// `DIGITS` coefficient digits.
  pub fn try_pow(&self, exponent: u32) -> Result<Self, DynamicDecimalError> {
    let (coeff, scale) = pow_growable(
      self.coefficient.is_negative(),
      self.coefficient.live(),
      self.scale,
      exponent,
      Self::DIGITS,
    )?;
    Ok(Self::from_valid_parts(coeff, scale))
  }

  /// Returns `Some(self^exponent)` or `None` if exact exponentiation fails.
  #[must_use]
  #[inline]
  pub fn checked_pow(&self, exponent: u32) -> Option<Self> {
    self.try_pow(exponent).ok()
  }
}
