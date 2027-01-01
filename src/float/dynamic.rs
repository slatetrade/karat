//! Crate-internal binary float bridges for [`DynamicDecimal`](crate::DynamicDecimal).
//!
//! Keeps `pub(super)` float internals (`digits`, `format`, `parse`, `round`, `text`) private to
//! `crate::float` while exposing validated scalar and streaming entry points for decimal input and
//! output.

use core::cmp::Ordering;

use super::{
  BinaryFloat, ParseFloatError, ParseFloatErrorKind, convert,
  digits::{CHUNK, Digits, LONG_LIMBS, SHORT_EXPONENT, SHORT_LIMBS},
  format, parse, round, text,
};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::int::work::WorkBuf;
use crate::{DynamicDecimalError, RoundingMode, int::float::FloatParts, layout::Token};

/// Upper bound on 19-digit chunks after the guard digit across all supported binary formats
/// (`binary128` emits at most 4,933 integer + 16,494 fractional = 21,427 decimal digits).
const MAX_TAIL_CHUNKS: u32 = 1_500;

/// Upper bound on decimal digits emitted before [`Digits::take`] ends across all binary formats.
#[cfg(any(feature = "std", feature = "alloc"))]
const MAX_EMITTED_DIGITS: usize = (MAX_TAIL_CHUNKS as usize) * (CHUNK as usize);

/// Exact streaming summary of `significand * 2^exponent` aligned to a target decimal scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BinaryDigits {
  /// Original sign bit of the nonzero finite binary float.
  pub(crate) negative: bool,
  /// Leading decimal digits written to the caller's ASCII slice (`0` when `total_digits == 0`).
  pub(crate) written: usize,
  /// Total retained decimal digit count (`0` when `n <= 0`; `total_digits - written` trailing
  /// positions are implicit zeros).
  pub(crate) total_digits: usize,
  /// `true` if any nonzero decimal digit was discarded after the retained `total_digits` digits.
  pub(crate) lost: bool,
  /// Comparison of the discarded tail against half a unit in the last retained decimal place.
  pub(crate) half: Ordering,
}

/// Extracts finite binary parts `(negative, significand, exponent)` from any [`BinaryFloat`],
/// rejecting NaN, infinity, and unsupported [`X87`](crate::X87) encodings as
/// [`DynamicDecimalError::NotFinite`].
#[inline]
pub(crate) fn finite_parts<B: BinaryFloat>(x: B) -> Result<FloatParts<u128>, DynamicDecimalError> {
  convert::finite(x.unpacked(Token::new())).map_err(|_| DynamicDecimalError::NotFinite)
}

/// `const` counterpart of [`finite_parts`] for `f64`.
#[inline]
pub(crate) const fn finite_parts_f64(x: f64) -> Result<FloatParts<u128>, DynamicDecimalError> {
  match convert::finite(round::of_f64(x)) {
    Ok(parts) => Ok(parts),
    Err(_) => Err(DynamicDecimalError::NotFinite),
  }
}

/// Returns `(negative, digits, scale)` for the shortest decimal identifying a finite
/// [`BinaryFloat`], mapping either zero to `(false, 0, 0)`.
#[inline]
pub(crate) fn shortest_parts<B: BinaryFloat>(
  x: B,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  let parts = finite_parts(x)?;
  if parts.significand == 0 {
    return Ok((false, 0, 0));
  }
  let shortest = x.shortest(Token::new());
  Ok((parts.negative, shortest.digits, -shortest.exponent))
}

/// `const` counterpart of [`shortest_parts`] for `f64`.
#[inline]
pub(crate) const fn shortest_parts_f64(x: f64) -> Result<(bool, u128, i32), DynamicDecimalError> {
  let parts = match finite_parts_f64(x) {
    Ok(parts) => parts,
    Err(err) => return Err(err),
  };
  if parts.significand == 0 {
    return Ok((false, 0, 0));
  }
  let shortest = text::shortest_of::<format::Binary64>(x.to_bits() as u128);
  Ok((parts.negative, shortest.digits, -shortest.exponent))
}

/// Computes the exact nonnegative decimal scale `max(0, -exponent - trailing_zeros(significand))`
/// required to represent nonzero `significand * 2^exponent` without rounding.
#[inline]
pub(crate) const fn exact_scale(parts: FloatParts<u128>) -> i32 {
  let needed = -(parts.exponent as i64) - (parts.significand.trailing_zeros() as i64);
  if needed > 0 { needed as i32 } else { 0 }
}

/// Writes `count` decimal ASCII digits of `chunk` (zero-padded on the left to exact width `count`,
/// `1 <= count <= 19`) starting at `out[offset]`.
#[inline]
const fn write_fixed_chunk(mut chunk: u64, count: u32, out: &mut [u8], offset: usize) {
  let mut i = count as usize;
  while i > 0 {
    i -= 1;
    out[offset + i] = b'0' + (chunk % 10) as u8;
    chunk /= 10;
  }
}

/// Streams up to `total_digits` ASCII decimal digits plus guard and sticky state from `stream`
/// into `out`.
const fn stream_into(
  stream: &mut Digits<'_>,
  negative: bool,
  total_digits: usize,
  out: &mut [u8],
) -> Result<BinaryDigits, DynamicDecimalError> {
  let mut remaining = total_digits;
  let mut written = 0_usize;
  while remaining > 0 {
    let want = if remaining > CHUNK as usize {
      CHUNK
    } else {
      remaining as u32
    };
    let (chunk, count) = stream.take(want);
    if count == 0 {
      return Ok(BinaryDigits {
        negative,
        written,
        total_digits,
        lost: false,
        half: Ordering::Less,
      });
    }
    if written + count as usize > out.len() {
      return Err(DynamicDecimalError::BufferTooSmall);
    }
    write_fixed_chunk(chunk, count, out, written);
    written += count as usize;
    remaining -= count as usize;
  }

  let (guard, guard_count) = stream.take(1);
  if guard_count == 0 {
    return Ok(BinaryDigits {
      negative,
      written,
      total_digits,
      lost: false,
      half: Ordering::Less,
    });
  }
  let mut sticky = false;
  let mut steps = 0_u32;
  while steps < MAX_TAIL_CHUNKS {
    let (tail, count) = stream.take(CHUNK);
    if count == 0 {
      break;
    }
    if tail != 0 {
      sticky = true;
      break;
    }
    steps += 1;
  }
  let lost = guard != 0 || sticky;
  let half = if guard < 5 {
    Ordering::Less
  } else if guard > 5 || sticky {
    Ordering::Greater
  } else {
    Ordering::Equal
  };
  Ok(BinaryDigits {
    negative,
    written,
    total_digits,
    lost,
    half,
  })
}

/// Streams the retained digits, guard digit, and sticky bit of nonzero `parts` at decimal `scale`
/// using the caller-owned scratch `limbs`.
const fn read_in_limbs(
  limbs: &mut [u64],
  parts: FloatParts<u128>,
  scale: i32,
  max_digits: u32,
  signed: bool,
  out: &mut [u8],
) -> Result<BinaryDigits, DynamicDecimalError> {
  let mut stream = Digits::new(limbs, parts.significand, parts.exponent);
  let n = stream.first() as i64 + 1 + scale as i64;
  if n > max_digits as i64 {
    return Err(if parts.negative && !signed {
      DynamicDecimalError::Negative
    } else {
      DynamicDecimalError::OutOfRange
    });
  }
  if n < 0 {
    return Ok(BinaryDigits {
      negative: parts.negative,
      written: 0,
      total_digits: 0,
      lost: true,
      half: Ordering::Less,
    });
  }
  if n == 0 {
    let half = stream.compare_half();
    return Ok(BinaryDigits {
      negative: parts.negative,
      written: 0,
      total_digits: 0,
      lost: true,
      half,
    });
  }
  stream_into(&mut stream, parts.negative, n as usize, out)
}

/// Streams the retained digits of nonzero `parts` at `scale` into a guarded [`WorkBuf<u8>`],
/// rejecting `first + 1 + scale > max_digits` before allocating digit storage.
#[cfg(any(feature = "std", feature = "alloc"))]
fn read_in_limbs_alloc(
  limbs: &mut [u64],
  parts: FloatParts<u128>,
  scale: i32,
  max_digits: u32,
  signed: bool,
) -> Result<(BinaryDigits, WorkBuf<u8>), DynamicDecimalError> {
  let mut stream = Digits::new(limbs, parts.significand, parts.exponent);
  let n = i64::from(stream.first()) + 1 + i64::from(scale);
  if n > i64::from(max_digits) {
    return Err(if parts.negative && !signed {
      DynamicDecimalError::Negative
    } else {
      DynamicDecimalError::OutOfRange
    });
  }
  if n < 0 {
    return Ok((
      BinaryDigits {
        negative: parts.negative,
        written: 0,
        total_digits: 0,
        lost: true,
        half: Ordering::Less,
      },
      WorkBuf::default(),
    ));
  }
  if n == 0 {
    let half = stream.compare_half();
    return Ok((
      BinaryDigits {
        negative: parts.negative,
        written: 0,
        total_digits: 0,
        lost: true,
        half,
      },
      WorkBuf::default(),
    ));
  }
  let total_digits = usize::try_from(n).map_err(|_| DynamicDecimalError::OutOfRange)?;
  let cap = total_digits.min(MAX_EMITTED_DIGITS);
  let mut out = WorkBuf::new(std::vec![0_u8; cap]);
  let bd = stream_into(&mut stream, parts.negative, total_digits, &mut out)?;
  Ok((bd, out))
}

/// Separate stack frame holding the 2 KiB [`LONG_LIMBS`] buffer for growable binary float import.
#[cfg(any(feature = "std", feature = "alloc"))]
#[inline(never)]
fn read_in_long_limbs_alloc(
  parts: FloatParts<u128>,
  scale: i32,
  max_digits: u32,
  signed: bool,
) -> Result<(BinaryDigits, WorkBuf<u8>), DynamicDecimalError> {
  read_in_limbs_alloc(&mut [0_u64; LONG_LIMBS], parts, scale, max_digits, signed)
}

/// Streams the exact decimal digits of nonzero finite `parts` scaled by `10^scale` into guarded
/// bytes, checking `first + 1 + scale <= max_digits` before allocating digit storage.
#[cfg(any(feature = "std", feature = "alloc"))]
#[inline]
pub(crate) fn read_binary_digits_alloc(
  parts: FloatParts<u128>,
  scale: i32,
  max_digits: u32,
  signed: bool,
) -> Result<(BinaryDigits, WorkBuf<u8>), DynamicDecimalError> {
  if parts.exponent.unsigned_abs() <= SHORT_EXPONENT {
    read_in_limbs_alloc(&mut [0_u64; SHORT_LIMBS], parts, scale, max_digits, signed)
  } else {
    read_in_long_limbs_alloc(parts, scale, max_digits, signed)
  }
}

/// Separate stack frame holding the 2 KiB [`LONG_LIMBS`] buffer for extreme binary exponents.
#[inline(never)]
const fn read_in_long_limbs(
  parts: FloatParts<u128>,
  scale: i32,
  max_digits: u32,
  signed: bool,
  out: &mut [u8],
) -> Result<BinaryDigits, DynamicDecimalError> {
  read_in_limbs(
    &mut [0_u64; LONG_LIMBS],
    parts,
    scale,
    max_digits,
    signed,
    out,
  )
}

/// Streams the exact decimal digits of nonzero finite `parts` scaled by `10^scale` into `out`,
/// selecting the 64-byte [`SHORT_LIMBS`] frame whenever `|exponent| <= SHORT_EXPONENT` and
/// isolating the 2 KiB [`LONG_LIMBS`] frame otherwise.
#[inline]
pub(crate) const fn read_binary_digits(
  parts: FloatParts<u128>,
  scale: i32,
  max_digits: u32,
  signed: bool,
  out: &mut [u8],
) -> Result<BinaryDigits, DynamicDecimalError> {
  if parts.exponent.unsigned_abs() <= SHORT_EXPONENT {
    read_in_limbs(
      &mut [0_u64; SHORT_LIMBS],
      parts,
      scale,
      max_digits,
      signed,
      out,
    )
  } else {
    read_in_long_limbs(parts, scale, max_digits, signed, out)
  }
}

/// Maps a [`ParseFloatError`] from compact ASCII decimal text onto a [`DynamicDecimalError`]
/// without panicking on any variant.
#[inline]
pub(crate) const fn map_parse_error(err: ParseFloatError) -> DynamicDecimalError {
  match err.kind() {
    ParseFloatErrorKind::Overflow => DynamicDecimalError::OutOfRange,
    ParseFloatErrorKind::Inexact => DynamicDecimalError::Inexact,
    ParseFloatErrorKind::Unrepresentable => DynamicDecimalError::NotFinite,
    ParseFloatErrorKind::Empty => DynamicDecimalError::Empty,
    _ => DynamicDecimalError::InvalidSyntax,
  }
}

/// Parses exact compact decimal ASCII text directly into `f64` in `const` contexts.
#[inline]
pub(crate) const fn parse_f64_exact(text: &str) -> Result<f64, DynamicDecimalError> {
  match parse::exact::<format::Binary64>(text) {
    Ok(bits) => Ok(f64::from_bits(bits as u64)),
    Err(err) => Err(map_parse_error(err)),
  }
}

/// Parses compact decimal ASCII text directly into `f64`, rounding once under `mode` and
/// rejecting overflow, in `const` contexts.
#[inline]
pub(crate) const fn parse_f64_checked(
  text: &str,
  mode: RoundingMode,
) -> Result<f64, DynamicDecimalError> {
  match parse::checked::<format::Binary64>(text, mode) {
    Ok(bits) => Ok(f64::from_bits(bits as u64)),
    Err(err) => Err(map_parse_error(err)),
  }
}

/// Sends compact decimal ASCII text once to [`BinaryFloat::exact_from_str`].
#[inline]
pub(crate) fn read_target_exact<B: BinaryFloat>(text: &str) -> Result<B, DynamicDecimalError> {
  B::exact_from_str(text).map_err(map_parse_error)
}

/// Sends compact decimal ASCII text once to [`BinaryFloat::checked_from_str`].
#[inline]
pub(crate) fn read_target_checked<B: BinaryFloat>(
  text: &str,
  mode: RoundingMode,
) -> Result<B, DynamicDecimalError> {
  B::checked_from_str(text, mode).map_err(map_parse_error)
}
