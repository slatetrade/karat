//! Bounded exact parsing and formatting for [`DynamicDecimal<D, Growable>`].

use core::{
  fmt::{self, Formatter},
  str::FromStr,
};

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  words::{POW10_U64, format_mag_digits, room, space},
};
use crate::{
  DecimalLimits, DynamicDecimal, DynamicDecimalError,
  decimal::dynamic::{
    format::{format_exp, format_pair},
    parse::{UNRESTRICTED, scan_pair},
    traits::sealed,
  },
  int::{self, work::WorkBuf},
  width::Canonical,
};

/// Divides the live prefix `words[..used]` in place by `10^k` (`1 <= k <= 19`) and returns
/// `(new_used, remainder)`.
#[inline]
pub(crate) fn take19(words: &mut [u64], used: usize, k: u32) -> (usize, u64) {
  debug_assert!((1..=19).contains(&k));
  int::unsigned::b64::div_rem_chunk_assign(words, used, POW10_U64[k as usize])
}

/// Parses nonzero mantissa digits from `bytes[start..end]` into guarded `u64` words in chunks of
/// up to 19 decimal digits using `b64::append_chunk_assign`.
pub(crate) fn append19(
  bytes: &[u8],
  start: usize,
  end: usize,
  digits: u32,
) -> Result<(WorkBuf<u64>, usize), DynamicDecimalError> {
  let cap = room(digits)?;
  let bits = u64::try_from(cap)
    .ok()
    .and_then(|w| w.checked_mul(64))
    .and_then(|b| u32::try_from(b).ok())
    .ok_or(DynamicDecimalError::OutOfRange)?;
  let limit = int::input::Limit::new(bits, false, false);
  let mut words = space(cap)?;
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
        used =
          int::unsigned::b64::append_chunk_assign(&mut words, used, POW10_U64[19], chunk, limit)
            .ok_or(DynamicDecimalError::OutOfRange)?;
        chunk = 0;
        count = 0;
      }
    }
    i += 1;
  }
  if count > 0 {
    used = int::unsigned::b64::append_chunk_assign(
      &mut words,
      used,
      POW10_U64[count as usize],
      chunk,
      limit,
    )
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
  let live = coeff.live();
  if live.is_empty() {
    return match marker {
      Some(m) => format_exp(f, false, b"0", scale, m),
      None => format_pair(f, false, b"0", scale),
    };
  }
  if live.len() == 1 {
    let mut buf = [0_u8; 20];
    let start = int::u64::write_digits(live[0], &mut buf);
    let digits = &buf[start..];
    return match marker {
      Some(m) => format_exp(f, coeff.is_negative(), digits, scale, m),
      None => format_pair(f, coeff.is_negative(), digits, scale),
    };
  }
  let (buf, start) = format_mag_digits(live).map_err(|_| fmt::Error)?;
  let digits = &buf[start..];
  match marker {
    Some(m) => format_exp(f, coeff.is_negative(), digits, scale, m),
    None => format_pair(f, coeff.is_negative(), digits, scale),
  }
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
