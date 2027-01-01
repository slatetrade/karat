//! Bounded exact parsing and formatting for [`DynamicDecimal<D, Growable>`].

use core::{
  fmt::{self, Formatter},
  str::FromStr,
};

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  order::digit_bounds,
  words::{POW10_U64, pow10_bits, space, words_for},
};
use crate::{
  DecimalLimits, DynamicDecimal, DynamicDecimalError,
  decimal::dynamic::{
    format::{format_exp, format_pair},
    parse::{UNRESTRICTED, scan_pair},
    traits::sealed,
  },
  int::{
    self,
    unsigned::b64,
    work::{WorkBuf, with_scratch},
  },
  width::Canonical,
};

/// The bytes on the stack for the digits of a number: 308 of them, with what stands around them.
pub(crate) const TEXT_BYTES: usize = 336;

/// Calls `f` with the digits of a trimmed nonzero magnitude in `text[start..text.len() - tail]`,
/// without leading zeros. A byte before them and `tail <= 12` bytes behind them are free. `f` runs
/// while working space is taken, so it asks for none itself.
pub(crate) fn with_digits<T>(
  words: &[u64],
  tail: usize,
  f: impl FnOnce(&mut [u8], usize) -> T,
) -> Result<T, DynamicDecimalError> {
  const TEN_19: u64 = POW10_U64[19];
  const INVERSE: u64 = b64::reciprocal(TEN_19);
  if let [word] = *words {
    let lent = with_scratch::<u8, 33, _>(21 + tail, |text| {
      let start = int::u64::write_digits(word, &mut text[..21]);
      f(text, start)
    });
    return lent.ok_or(DynamicDecimalError::OutOfRange);
  }
  // One buffer holds the number, as bytes at the low end, and its digits, which are written from
  // the high end down while the number shrinks. A number of `d` digits takes at most `d + 7` bytes
  // in whole words, so that the digits never reach what is left of it, and a byte stays free.
  let size = usize::try_from(digit_bounds(words).1 + 8 + tail as u32)
    .map_err(|_| DynamicDecimalError::OutOfRange)?;
  let lent = with_scratch::<u8, TEXT_BYTES, _>(size, |text| {
    let (number, _) = text.as_chunks_mut::<8>();
    for (chunk, word) in number.iter_mut().zip(words) {
      *chunk = word.to_le_bytes();
    }
    let (mut len, mut start) = (words.len(), size - tail);
    while len > 0 {
      let (number, _) = text[..8 * len].as_chunks_mut::<8>();
      let mut rem = 0;
      for chunk in number.iter_mut().rev() {
        let (quotient, next) = b64::div_2by1(rem, u64::from_le_bytes(*chunk), TEN_19, INVERSE);
        *chunk = quotient.to_le_bytes();
        rem = next;
      }
      // One step takes at most one word away.
      len -= usize::from(number[len - 1] == [0; 8]);
      let first = int::u64::write_digits(rem, &mut text[..start]);
      start = if len == 0 { first } else { start - 19 };
      text[start..first].fill(b'0');
    }
    f(text, start)
  });
  lent.ok_or(DynamicDecimalError::OutOfRange)
}

/// Divides the live prefix `words[..used]` in place by `10^k` (`1 <= k <= 19`) and returns
/// `(new_used, remainder)`.
#[inline]
pub(crate) fn take19(words: &mut [u64], used: usize, k: u32) -> (usize, u64) {
  debug_assert!((1..=19).contains(&k));
  b64::div_rem_chunk_assign(words, used, POW10_U64[k as usize])
}

/// Parses the decimal digits of `bytes[start..end]`, the first of which is not zero, in chunks of
/// up to 19 into a block for every number of `digits` digits. Returns it with the length in use.
pub(crate) fn append19(
  bytes: &[u8],
  start: usize,
  end: usize,
  digits: u32,
) -> Result<(WorkBuf<u64>, usize), DynamicDecimalError> {
  let bits = u32::try_from(pow10_bits(digits)).map_err(|_| DynamicDecimalError::OutOfRange)?;
  let limit = int::input::Limit::new(bits, false, false);
  let mut words = space(words_for(u64::from(bits))?)?;
  let mut used = 0_usize;

  let mut chunk = 0_u64;
  let mut count = 0_u32;
  let mut i = start;
  while i < end {
    let b = bytes[i];
    if b.is_ascii_digit() {
      chunk = chunk * 10 + u64::from(b - b'0');
      count += 1;
      if count == 19 {
        used = b64::append_chunk_assign(&mut words, used, POW10_U64[19], chunk, limit)
          .ok_or(DynamicDecimalError::OutOfRange)?;
        chunk = 0;
        count = 0;
      }
    }
    i += 1;
  }
  if count > 0 {
    let scale = POW10_U64[count as usize];
    used = b64::append_chunk_assign(&mut words, used, scale, chunk, limit)
      .ok_or(DynamicDecimalError::OutOfRange)?;
  }
  Ok((words, used))
}

/// Formats `coeff` at `scale` in plain (`marker == None`) or exponent notation (`marker == Some`).
fn write_growable(
  f: &mut Formatter<'_>,
  coeff: &Growable,
  scale: i32,
  marker: Option<u8>,
) -> fmt::Result {
  let mut write = |digits: &[u8]| match marker {
    Some(marker) => format_exp(f, coeff.is_negative(), digits, scale, marker),
    None => format_pair(f, coeff.is_negative(), digits, scale),
  };
  if coeff.is_zero() {
    return write(b"0");
  }
  with_digits(coeff.live(), 0, |text, start| write(&text[start..])).unwrap_or(Err(fmt::Error))
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Parses a finite decimal string under the type's default byte ceiling `max(4096, DIGITS + 32)`,
  /// preserving the exact coefficient and scale without normalizing or rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError`] if the input exceeds the byte ceiling, is empty, has invalid
  /// syntax, is non-finite, has a scale outside `i32`, or has more than `DIGITS` coefficient
  /// digits.
  pub fn parse(text: &str) -> Result<Self, DynamicDecimalError> {
    Self::parse_with_limits(text, UNRESTRICTED)
  }

  /// Parses a finite decimal string with explicit [`DecimalLimits`], preserving the exact
  /// coefficient and scale without normalizing or rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError`] on byte-limit, syntax, scale, custom-limit, or type-capacity
  /// failure before allocating coefficient storage.
  pub fn parse_with_limits(text: &str, limits: DecimalLimits) -> Result<Self, DynamicDecimalError> {
    let bytes = text.as_bytes();
    let scanned = scan_pair(bytes, Self::DIGITS, true, limits)?;
    if scanned.is_zero {
      return Ok(Self::from_valid_parts(Growable::zero(), scanned.scale));
    }
    let (words, used) = append19(bytes, scanned.start, scanned.end, scanned.digits)?;
    Ok(Self::from_valid_parts(
      Growable::from_parts_raw(scanned.negative, used, words),
      scanned.scale,
    ))
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> FromStr for DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  type Err = DynamicDecimalError;

  #[inline]
  fn from_str(s: &str) -> Result<Self, Self::Err> {
    Self::parse(s)
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> fmt::Display for DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  #[inline]
  fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
    write_growable(f, &self.coefficient, self.scale, None)
  }
}

impl<D> sealed::DynamicExp for DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  #[inline]
  fn fmt_exp(&self, f: &mut Formatter<'_>, marker: u8) -> fmt::Result {
    write_growable(f, &self.coefficient, self.scale, Some(marker))
  }
}
