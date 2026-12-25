use core::fmt::{self, Formatter};

use crate::format::{Parts, ascii, signed_exponent_text, write_parts};

/// Bytes of the longest exponent text, `e-309`: the marker, a sign and three digits. A coefficient
/// has between 1 and 308 digits and a decimal at most 308 fraction digits, so the exponent of
/// scientific notation is between -308 and 307, and engineering notation lowers an exponent by at
/// most two: the exponent of any text is between -309 and 307.
const EXPONENT_LEN: usize = 5;

/// Writes a decimal whose magnitude has the ASCII digits `digits`, without leading zeros (zero is
/// a single `0`), of which the last `fraction` are fraction digits.
///
/// The shortest exact form is padded like an integer: `+` adds a sign to non-negative values, `0`
/// pads with zeros after the sign, and otherwise the fill character pads to the width with the
/// requested alignment, right by default. `min_fraction` is the minimum number of fraction digits:
/// a shorter fraction is padded with zeros, which are written in chunks. The precision of `f` is
/// not read; the caller passes it in `min_fraction`.
pub(super) fn write(
  f: &mut Formatter<'_>,
  negative: bool,
  digits: &[u8],
  fraction: usize,
  min_fraction: usize,
) -> fmt::Result {
  let (integral, fraction_digits, leading_zeros) = match digits.len().checked_sub(fraction) {
    Some(integral_len) if integral_len > 0 => {
      let (integral, fraction_digits) = digits.split_at(integral_len);
      (integral, fraction_digits, 0)
    }
    _ => (&b"0"[..], digits, fraction - digits.len()),
  };

  let significant_len = fraction_digits
    .iter()
    .rposition(|&digit| digit != b'0')
    .map_or(0, |last| last + 1);
  let (leading_zeros, fraction_digits) = match significant_len {
    0 => (0, &fraction_digits[..0]),
    len => (leading_zeros, &fraction_digits[..len]),
  };
  let shown = leading_zeros + fraction_digits.len();
  let trailing_zeros = min_fraction.saturating_sub(shown);

  let sign = if negative {
    Some('-')
  } else if f.sign_plus() {
    Some('+')
  } else {
    None
  };

  let parts = Parts {
    sign,
    integral: ascii(integral)?,
    integral_zeros: 0,
    leading_zeros,
    fraction: ascii(fraction_digits)?,
    trailing_zeros,
    exponent: None,
  };
  write_parts(f, &parts)
}

/// Writes a decimal whose magnitude has the ASCII digits `digits`, as for `write`, in scientific
/// notation, with `marker` (`e` or `E`) between the mantissa and the exponent, or in engineering
/// notation with the alternate flag of `f`, `#`.
///
/// The mantissa has the significant digits, the first before the point. The exponent is the place
/// of the first digit, `digits.len() - 1 - fraction`, and is 0 for zero, whatever `fraction` is.
/// Engineering notation lowers the exponent to a multiple of three, by `exponent.rem_euclid(3)`,
/// and moves as many more digits before the point, so that the mantissa has one to three integral
/// digits, with zeros where the digits end before the point: `100e-156` for the digit `1`. Sign
/// and padding are as for `write`, over the whole text, exponent included. The precision is the
/// minimum number of mantissa fraction digits, so it never rounds.
pub(super) fn write_exp(
  f: &mut Formatter<'_>,
  negative: bool,
  digits: &[u8],
  fraction: usize,
  marker: u8,
) -> fmt::Result {
  if digits.is_empty() {
    return Err(fmt::Error);
  }
  // The digit writer gives zero a single `0`, which the formula would put at `-fraction`.
  let exponent = if digits == b"0" {
    0
  } else {
    digits.len() as i32 - 1 - fraction as i32
  };
  // The Euclidean remainder, because the exponent of a value below one is negative.
  let shift = if f.alternate() {
    exponent.rem_euclid(3)
  } else {
    0
  };
  let integral_len = 1 + shift as usize;
  let (integral, rest) = digits.split_at(integral_len.min(digits.len()));
  let significant_len = rest
    .iter()
    .rposition(|&digit| digit != b'0')
    .map_or(0, |last| last + 1);
  let rest = &rest[..significant_len];
  let trailing_zeros = f
    .precision()
    .map_or(0, |precision| precision.saturating_sub(rest.len()));

  let sign = if negative {
    Some('-')
  } else if f.sign_plus() {
    Some('+')
  } else {
    None
  };

  // The exponent is formatted once, here, so that the width counts the bytes that are written.
  let mut exponent_buf = [0; EXPONENT_LEN];
  let parts = Parts {
    sign,
    integral: ascii(integral)?,
    integral_zeros: integral_len - integral.len(),
    leading_zeros: 0,
    fraction: ascii(rest)?,
    trailing_zeros,
    exponent: Some(signed_exponent_text(
      &mut exponent_buf,
      marker,
      exponent - shift,
    )?),
  };
  write_parts(f, &parts)
}
