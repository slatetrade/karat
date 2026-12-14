//! Pure `core` (`no_std`, zero-allocation) decimal and integer text/primitive database codecs.
//!
//! Shared across `sqlx` (`Any`, `Postgres` text format, `MySql`, `Sqlite`) and `diesel` (`Mysql`,
//! `Sqlite`) so every text-based database path enforces identical exactness, single-rounding,
//! sign, range, and non-zero validation.

use core::{cmp::Ordering, fmt};

use crate::{
  Decimal, Int, IntRepr, Layout, ParseError, ParseErrorKind, RoundingMode, Scaled, Storage, Uint,
  UintRepr,
  layout::{InlineCore, Token},
  rounding,
  width::{FitsBits, IntCore, UintCore},
};

/// Crate-internal error returned by database decoders when a value violates type, sign, range,
/// exactness, or non-zero invariants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DbDecodeError {
  /// The database text does not match a valid decimal integer.
  #[cfg(any(feature = "sqlx", feature = "diesel-mysql", feature = "diesel-sqlite"))]
  InvalidSyntax,
  /// A negative value cannot be represented in an unsigned target type.
  NegativeUnsigned,
  /// Zero cannot be represented in a non-zero integer (`NonZeroUint` or `NonZeroInt`).
  ZeroForNonZero,
  /// A non-zero fractional part cannot be represented without precision loss.
  #[cfg(any(feature = "sqlx", feature = "diesel-mysql", feature = "diesel-sqlite"))]
  PrecisionLoss,
  /// The value exceeds the representable range of the target type.
  Overflow,
  /// A floating-point SQL column (`REAL`/`DOUBLE`) was rejected for an exact decimal target.
  #[cfg(any(feature = "sqlx", feature = "diesel-sqlite"))]
  LossyFloat,
  /// The database column storage class cannot be decoded into the target type.
  #[cfg(any(feature = "sqlx", feature = "diesel-sqlite"))]
  UnsupportedType,
}

impl fmt::Display for DbDecodeError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      #[cfg(any(feature = "sqlx", feature = "diesel-mysql", feature = "diesel-sqlite"))]
      Self::InvalidSyntax => "invalid database numeric text syntax",
      Self::NegativeUnsigned => "negative value cannot be converted to an unsigned target type",
      Self::ZeroForNonZero => "zero value cannot be converted to a non-zero integer type",
      #[cfg(any(feature = "sqlx", feature = "diesel-mysql", feature = "diesel-sqlite"))]
      Self::PrecisionLoss => "database numeric value cannot be represented without precision loss",
      Self::Overflow => "database value is out of range of the target type",
      #[cfg(any(feature = "sqlx", feature = "diesel-sqlite"))]
      Self::LossyFloat => {
        "floating-point database value rejected for exact decimal; wrap in Rounded<D, P> to round"
      }
      #[cfg(any(feature = "sqlx", feature = "diesel-sqlite"))]
      Self::UnsupportedType => "unsupported database storage type for target value",
    })
  }
}

impl core::error::Error for DbDecodeError {}

/// Decodes ASCII decimal text into `(Decimal<I, F, R>, text_scale, exact)` with minimal bounds.
///
/// When `mode` is `None`, decoding is strictly exact and matches `Decimal::parse`. When `mode` is
/// `Some(mode)`, excess fractional digits beyond `Fraction` are rounded once under `mode` with
/// exact guard-digit and sticky-bit tracking across arbitrary lengths and exponents.
pub(crate) fn decode_decimal_str<I, F, R>(
  s: &str,
  mode: Option<RoundingMode>,
) -> Result<(Decimal<I, F, R>, Option<u16>, bool), ParseError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let input = s.as_bytes();
  let len = input.len();
  if len == 0 {
    return Err(ParseError::new(ParseErrorKind::Empty));
  }

  let negative = input[0] == b'-';
  let mut pos = usize::from(negative || input[0] == b'+');

  if pos < len && !input[pos].is_ascii_digit() && input[pos] != b'.' {
    let kind = if is_nonfinite(input, pos) {
      ParseErrorKind::NotFinite
    } else {
      ParseErrorKind::InvalidSyntax
    };
    return Err(ParseError::new(kind));
  }

  let mut digits: usize = 0;
  let mut integral_digits = 0usize;
  let mut seen_point = false;
  let mut in_run = false;
  let mut leading_zeros = 0usize;
  let mut significant_end = 0usize;
  let mut start = 0usize;
  let mut end = 0usize;
  while pos < len {
    let byte = input[pos];
    if byte.is_ascii_digit() {
      if byte != b'0' {
        if end == 0 {
          leading_zeros = digits;
          start = pos;
        }
        significant_end = digits + 1;
        end = pos + 1;
      }
      digits += 1;
      in_run = true;
    } else if byte == b'.' && !seen_point {
      integral_digits = digits;
      seen_point = true;
      in_run = false;
    } else if byte != b'_' || !in_run {
      break;
    }
    pos += 1;
  }
  if digits == 0 {
    return Err(ParseError::new(ParseErrorKind::InvalidSyntax));
  }
  if !seen_point {
    integral_digits = digits;
  }

  let mut exponent: u64 = 0;
  let mut exponent_negative = false;
  if pos < len && (input[pos] == b'e' || input[pos] == b'E') {
    pos += 1;
    if pos < len && (input[pos] == b'+' || input[pos] == b'-') {
      exponent_negative = input[pos] == b'-';
      pos += 1;
    }
    let mut exponent_digits = false;
    while pos < len {
      let byte = input[pos];
      if byte.is_ascii_digit() {
        exponent = exponent
          .saturating_mul(10)
          .saturating_add(u64::from(byte - b'0'));
        exponent_digits = true;
      } else if byte != b'_' {
        break;
      }
      pos += 1;
    }
    if !exponent_digits {
      return Err(ParseError::new(ParseErrorKind::InvalidSyntax));
    }
  }
  if pos < len {
    return Err(ParseError::new(ParseErrorKind::InvalidSyntax));
  }

  if mode.is_none() && negative && !R::SIGNED {
    return Err(ParseError::new(ParseErrorKind::Negative));
  }

  let exponent = if exponent_negative {
    -(exponent as i128)
  } else {
    exponent as i128
  };
  let text_scale = match (digits - integral_digits) as i128 - exponent {
    scale if scale <= 0 => Some(0),
    scale if scale <= i128::from(u16::MAX) => Some(scale as u16),
    _ => None,
  };

  if end == 0 {
    let zero: R::Inline = 0u64.convert(Token::new());
    return Ok((
      Decimal::from_coeff(R::from_twin(zero, Token::new())),
      text_scale,
      true,
    ));
  }

  let integral = i128::from(Decimal::<I, F, R>::INTEGRAL);
  let fraction = i128::from(Decimal::<I, F, R>::FRACTION);
  let point = exponent + integral_digits as i128;
  if point - leading_zeros as i128 > integral {
    return Err(ParseError::new(if negative && !R::SIGNED {
      ParseErrorKind::Negative
    } else {
      ParseErrorKind::OutOfRange
    }));
  }

  let cut = fraction + point;
  let scale = cut - significant_end as i128;
  if scale >= 0 {
    if negative && !R::SIGNED {
      return Err(ParseError::new(ParseErrorKind::Negative));
    }
    let zero: R::Inline = 0u64.convert(Token::new());
    let mut coeff = zero.push_digits(input, start, end, Token::new());
    coeff = coeff.mul_pow10(scale as u32, Token::new());
    if negative {
      coeff = coeff
        .checked_neg(Token::new())
        .ok_or_else(|| ParseError::new(ParseErrorKind::OutOfRange))?;
    }
    return Ok((
      Decimal::from_coeff(R::from_twin(coeff, Token::new())),
      text_scale,
      true,
    ));
  }

  let Some(mode) = mode else {
    return Err(ParseError::new(ParseErrorKind::Inexact));
  };

  let mut mag = [0u64; 16];
  let mut guard = 0u8;
  let mut sticky = false;
  let mut d_idx = leading_zeros as i128;

  if d_idx > cut {
    sticky = true;
  } else {
    for &byte in &input[start..end] {
      if !byte.is_ascii_digit() {
        continue;
      }
      let d = byte - b'0';
      if d_idx < cut {
        mul_add_limbs_16(&mut mag, 10, u64::from(d));
      } else if d_idx == cut {
        guard = d;
      } else if d != 0 {
        sticky = true;
        break;
      }
      d_idx += 1;
    }
  }

  let half = if guard < 5 {
    Ordering::Less
  } else if guard > 5 || sticky {
    Ordering::Greater
  } else {
    Ordering::Equal
  };
  let quotient_is_odd = (mag[0] & 1) == 1;
  let quotient_ends_in_0_or_5 = rem_10_limbs_16(&mag).is_multiple_of(5);
  if rounding::increments(
    mode,
    negative,
    false,
    half,
    quotient_is_odd,
    quotient_ends_in_0_or_5,
  ) {
    mul_add_limbs_16(&mut mag, 1, 1);
  }

  if is_zero_16(&mag) {
    let zero: R::Inline = 0u64.convert(Token::new());
    return Ok((
      Decimal::from_coeff(R::from_twin(zero, Token::new())),
      text_scale,
      false,
    ));
  }
  if negative && !R::SIGNED {
    return Err(ParseError::new(ParseErrorKind::Negative));
  }
  let pos: R::Inline = R::Inline::checked_read_limbs(&mag, false, Token::new())
    .ok_or_else(|| ParseError::new(ParseErrorKind::OutOfRange))?;
  if !pos.within_layout::<(I, F), R>(Token::new()) {
    return Err(ParseError::new(ParseErrorKind::OutOfRange));
  }
  let coeff = if negative {
    pos
      .checked_neg(Token::new())
      .ok_or_else(|| ParseError::new(ParseErrorKind::OutOfRange))?
  } else {
    pos
  };
  Ok((
    Decimal::from_coeff(R::from_twin(coeff, Token::new())),
    text_scale,
    false,
  ))
}

/// Decodes ASCII decimal text into [`Scaled<Decimal<I, F, R>>`].
///
/// When `mode` is `None`, preserves the written scale (rejecting scales above `65535`). When
/// `mode` is `Some(mode)`, preserves the written scale if exact, or uses `Fraction` when rounding
/// occurred.
#[inline]
pub(crate) fn decode_scaled_str<I, F, R>(
  s: &str,
  mode: Option<RoundingMode>,
) -> Result<Scaled<Decimal<I, F, R>>, ParseError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let (dec, text_scale, exact) = decode_decimal_str::<I, F, R>(s, mode)?;
  let scale = if exact {
    text_scale.ok_or_else(|| ParseError::new(ParseErrorKind::ScaleTooLarge))?
  } else {
    Decimal::<I, F, R>::FRACTION as u16
  };
  Ok(Scaled::new(dec, scale))
}

/// Decodes an exact signed 64-bit integer into [`Decimal<I, F, R>`].
#[cfg(any(feature = "sqlx", feature = "diesel-sqlite", feature = "async-graphql"))]
pub(crate) fn decode_decimal_i64<I, F, R>(value: i64) -> Result<Decimal<I, F, R>, DbDecodeError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  if value == 0 {
    let zero: R::Inline = 0u64.convert(Token::new());
    return Ok(Decimal::from_coeff(R::from_twin(zero, Token::new())));
  }
  let negative = value < 0;
  if negative && !R::SIGNED {
    return Err(DbDecodeError::NegativeUnsigned);
  }
  let abs = value.unsigned_abs();
  if abs.ilog10() + 1 > Decimal::<I, F, R>::INTEGRAL {
    return Err(DbDecodeError::Overflow);
  }
  let pos: R::Inline = abs.convert(Token::new());
  let scaled = pos.mul_pow10(Decimal::<I, F, R>::FRACTION, Token::new());
  let coeff = if negative {
    scaled
      .checked_neg(Token::new())
      .ok_or(DbDecodeError::Overflow)?
  } else {
    scaled
  };
  Ok(Decimal::from_coeff(R::from_twin(coeff, Token::new())))
}

/// Decodes an exact unsigned 64-bit integer into [`Decimal<I, F, R>`].
#[cfg(feature = "async-graphql")]
pub(crate) fn decode_decimal_u64<I, F, R>(value: u64) -> Result<Decimal<I, F, R>, DbDecodeError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  if value == 0 {
    let zero: R::Inline = 0u64.convert(Token::new());
    return Ok(Decimal::from_coeff(R::from_twin(zero, Token::new())));
  }
  if value.ilog10() + 1 > Decimal::<I, F, R>::INTEGRAL {
    return Err(DbDecodeError::Overflow);
  }
  let pos: R::Inline = value.convert(Token::new());
  let scaled = pos.mul_pow10(Decimal::<I, F, R>::FRACTION, Token::new());
  Ok(Decimal::from_coeff(R::from_twin(scaled, Token::new())))
}

/// Decodes a signed 64-bit integer into [`Uint<B, R>`].
#[cfg(any(feature = "sqlx", feature = "diesel-mysql", feature = "diesel-sqlite"))]
pub(crate) fn decode_uint_i64<B, R>(
  value: i64,
  reject_zero: bool,
) -> Result<Uint<B, R>, DbDecodeError>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  if value < 0 {
    return Err(DbDecodeError::NegativeUnsigned);
  }
  if value == 0 {
    if reject_zero {
      return Err(DbDecodeError::ZeroForNonZero);
    }
    return Ok(Uint::wrap(R::zero(Token::new())));
  }
  let bits = B::U32;
  let u = value as u64;
  if bits == 0 || (bits < 64 && u >= (1u64 << bits)) {
    return Err(DbDecodeError::Overflow);
  }
  let inline =
    <R::Inline as UintCore>::from_words(|i| if i == 0 { u } else { 0 }, bits, Token::new());
  Ok(Uint::wrap(R::from_inline(inline, Token::new())))
}

/// Decodes a signed 64-bit integer into [`Int<B, R>`].
pub(crate) fn decode_int_i64<B, R>(
  value: i64,
  reject_zero: bool,
) -> Result<Int<B, R>, DbDecodeError>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  if value == 0 {
    if reject_zero {
      return Err(DbDecodeError::ZeroForNonZero);
    }
    return Ok(Int::wrap(R::zero(Token::new())));
  }
  let bits = B::U32;
  if bits == 0 {
    return Err(DbDecodeError::Overflow);
  }
  if bits < 64 {
    let min = -(1i64 << (bits - 1));
    let max = (1i64 << (bits - 1)) - 1;
    if value < min || value > max {
      return Err(DbDecodeError::Overflow);
    }
  }
  let low = value as u64;
  let sign_ext = if value < 0 { u64::MAX } else { 0 };
  let inline =
    <R::Inline as IntCore>::from_words(|i| if i == 0 { low } else { sign_ext }, bits, Token::new());
  Ok(Int::wrap(R::from_inline(inline, Token::new())))
}

/// Decodes an unsigned 64-bit integer into [`Uint<B, R>`].
#[cfg(any(
  feature = "sqlx-mysql",
  feature = "diesel-mysql",
  feature = "async-graphql"
))]
pub(crate) fn decode_uint_u64<B, R>(
  value: u64,
  reject_zero: bool,
) -> Result<Uint<B, R>, DbDecodeError>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  if value == 0 {
    if reject_zero {
      return Err(DbDecodeError::ZeroForNonZero);
    }
    return Ok(Uint::wrap(R::zero(Token::new())));
  }
  let bits = B::U32;
  if bits == 0 || (bits < 64 && value >= (1u64 << bits)) {
    return Err(DbDecodeError::Overflow);
  }
  let inline =
    <R::Inline as UintCore>::from_words(|i| if i == 0 { value } else { 0 }, bits, Token::new());
  Ok(Uint::wrap(R::from_inline(inline, Token::new())))
}

/// Decodes an unsigned 64-bit integer into [`Int<B, R>`].
#[cfg(any(
  feature = "sqlx-mysql",
  feature = "diesel-mysql",
  feature = "async-graphql"
))]
pub(crate) fn decode_int_u64<B, R>(
  value: u64,
  reject_zero: bool,
) -> Result<Int<B, R>, DbDecodeError>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  if value == 0 {
    if reject_zero {
      return Err(DbDecodeError::ZeroForNonZero);
    }
    return Ok(Int::wrap(R::zero(Token::new())));
  }
  let bits = B::U32;
  if bits == 0 || (bits <= 64 && value >= (1u64 << (bits - 1))) {
    return Err(DbDecodeError::Overflow);
  }
  let inline =
    <R::Inline as IntCore>::from_words(|i| if i == 0 { value } else { 0 }, bits, Token::new());
  Ok(Int::wrap(R::from_inline(inline, Token::new())))
}

/// Parses an integer decimal string (allowing optional trailing `.000...` fractional zeros,
/// rejecting non-zero fractional digits with [`DbDecodeError::PrecisionLoss`]).
#[cfg(any(feature = "sqlx", feature = "diesel-mysql", feature = "diesel-sqlite"))]
fn parse_integer_text(s: &str) -> Result<(bool, &[u8]), DbDecodeError> {
  let bytes = s.as_bytes();
  if bytes.is_empty() {
    return Err(DbDecodeError::InvalidSyntax);
  }
  let negative = bytes[0] == b'-';
  let rest = if negative || bytes[0] == b'+' {
    &bytes[1..]
  } else {
    bytes
  };
  let (int_part, frac_part) = match rest.iter().position(|&b| b == b'.') {
    Some(dot) if dot > 0 && dot + 1 < rest.len() => (&rest[..dot], &rest[dot + 1..]),
    Some(_) => return Err(DbDecodeError::InvalidSyntax),
    None => (rest, &[][..]),
  };
  if int_part.is_empty()
    || !int_part.iter().all(u8::is_ascii_digit)
    || !frac_part.iter().all(u8::is_ascii_digit)
  {
    return Err(DbDecodeError::InvalidSyntax);
  }
  if frac_part.iter().any(|&b| b != b'0') {
    return Err(DbDecodeError::PrecisionLoss);
  }
  let first_nonzero = int_part
    .iter()
    .position(|&b| b != b'0')
    .unwrap_or(int_part.len());
  Ok((negative, &int_part[first_nonzero..]))
}

/// Accumulates a validated non-empty ASCII decimal digit slice (no leading zeros) into `U` bounded
/// to `max_bits` bits.
#[cfg(any(feature = "sqlx", feature = "diesel-mysql", feature = "diesel-sqlite"))]
fn accumulate_uint_ascii<U: UintCore>(digits: &[u8], max_bits: u32) -> Result<U, DbDecodeError> {
  if max_bits == 0 {
    return Err(DbDecodeError::Overflow);
  }
  if ((digits.len() - 1) as u128).saturating_mul(3) >= u128::from(max_bits) {
    return Err(DbDecodeError::Overflow);
  }
  let mut val = U::zero(Token::new());
  let mut chunk = 0u64;
  let mut factor = 1u64;
  let mut count = 0u32;
  for &b in digits {
    chunk = chunk * 10 + u64::from(b - b'0');
    factor *= 10;
    count += 1;
    if count == 18 {
      val = val
        .checked_mul_add_u64(factor, chunk, max_bits, Token::new())
        .ok_or(DbDecodeError::Overflow)?;
      chunk = 0;
      factor = 1;
      count = 0;
    }
  }
  if count > 0 {
    val = val
      .checked_mul_add_u64(factor, chunk, max_bits, Token::new())
      .ok_or(DbDecodeError::Overflow)?;
  }
  Ok(val)
}

/// Decodes an integer decimal string into [`Uint<B, R>`].
#[cfg(any(feature = "sqlx", feature = "diesel-mysql", feature = "diesel-sqlite"))]
pub(crate) fn decode_uint_str<B, R>(s: &str, reject_zero: bool) -> Result<Uint<B, R>, DbDecodeError>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  let (negative, digits) = parse_integer_text(s)?;
  if digits.is_empty() {
    if reject_zero {
      return Err(DbDecodeError::ZeroForNonZero);
    }
    return Ok(Uint::wrap(R::zero(Token::new())));
  }
  if negative {
    return Err(DbDecodeError::NegativeUnsigned);
  }
  let inline = accumulate_uint_ascii::<R::Inline>(digits, B::U32)?;
  Ok(Uint::wrap(R::from_inline(inline, Token::new())))
}

/// Decodes an integer decimal string into [`Int<B, R>`].
#[cfg(any(feature = "sqlx", feature = "diesel-mysql", feature = "diesel-sqlite"))]
pub(crate) fn decode_int_str<B, R>(s: &str, reject_zero: bool) -> Result<Int<B, R>, DbDecodeError>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  let (negative, digits) = parse_integer_text(s)?;
  if digits.is_empty() {
    if reject_zero {
      return Err(DbDecodeError::ZeroForNonZero);
    }
    return Ok(Int::wrap(R::zero(Token::new())));
  }
  let bits = B::U32;
  if bits == 0 {
    return Err(DbDecodeError::Overflow);
  }
  let inline = if negative {
    let mag = accumulate_uint_ascii::<<R::Inline as IntCore>::Magnitude>(digits, bits)?;
    if mag.bit(bits - 1, bits, Token::new())
      && mag.trailing_zeros_bits(bits, Token::new()) != bits - 1
    {
      return Err(DbDecodeError::Overflow);
    }
    let (twos, _) = mag.overflowing_neg_bits(bits, Token::new());
    <R::Inline as IntCore>::from_words(|i| twos.word(i, Token::new()), bits, Token::new())
  } else {
    let mag = accumulate_uint_ascii::<<R::Inline as IntCore>::Magnitude>(digits, bits - 1)?;
    <R::Inline as IntCore>::from_words(|i| mag.word(i, Token::new()), bits, Token::new())
  };
  Ok(Int::wrap(R::from_inline(inline, Token::new())))
}

/// Returns `true` if `input[start..]` is `inf`, `infinity`, or `nan`/`snan` followed by digits.
fn is_nonfinite(input: &[u8], start: usize) -> bool {
  let rest = &input[start..];
  if rest.eq_ignore_ascii_case(b"inf") || rest.eq_ignore_ascii_case(b"infinity") {
    return true;
  }
  let rest = match rest.first() {
    Some(&b) if b.eq_ignore_ascii_case(&b's') => &rest[1..],
    _ => rest,
  };
  if rest.len() < 3 || !rest[..3].eq_ignore_ascii_case(b"nan") {
    return false;
  }
  rest[3..].iter().all(u8::is_ascii_digit)
}

#[inline]
fn is_zero_16(limbs: &[u64; 16]) -> bool {
  limbs.iter().all(|&l| l == 0)
}

#[inline]
fn mul_add_limbs_16(limbs: &mut [u64; 16], factor: u64, addend: u64) {
  let f = u128::from(factor);
  let mut carry = u128::from(addend);
  for limb in limbs.iter_mut() {
    let prod = u128::from(*limb) * f + carry;
    *limb = prod as u64;
    carry = prod >> 64;
  }
  debug_assert!(carry == 0, "decimal magnitude exceeded 1024 bits");
}

#[inline]
fn rem_10_limbs_16(limbs: &[u64; 16]) -> u8 {
  let mut rem = 0u64;
  let mut i = limbs.len();
  while i > 0 {
    i -= 1;
    rem = (rem * 6 + (limbs[i] % 10)) % 10;
  }
  rem as u8
}

#[cfg(test)]
mod tests {
  use std::{format, string::ToString};

  use crate::{
    Decimal, ParseErrorKind, RoundingMode, Scaled, dec,
    typenum::{U0, U2, U4, U308},
    u1024,
  };

  use super::{DbDecodeError, decode_decimal_str, decode_scaled_str};

  #[test]
  fn decimal_str_exact_and_errors() {
    type D4x2 = Decimal<U4, U2>;
    type U4x2 = Decimal<U4, U2, u32>;
    type D0x2 = Decimal<U0, U2>;

    assert_eq!(
      decode_decimal_str::<U4, U2, i32>("0", None).unwrap().0,
      D4x2::ZERO
    );
    assert_eq!(
      decode_decimal_str::<U4, U2, i32>("-0.00", None).unwrap().0,
      D4x2::ZERO
    );
    assert_eq!(
      decode_decimal_str::<U4, U2, i32>("12.3400", None).unwrap(),
      (dec!(12.34 as D4x2), Some(4), true)
    );
    assert_eq!(
      decode_decimal_str::<U4, U2, i32>("-1.25e2", None)
        .unwrap()
        .0,
      dec!(-125.00 as D4x2)
    );
    assert_eq!(
      decode_decimal_str::<U4, U2, u32>("12.34", None).unwrap().0,
      dec!(12.34 as U4x2)
    );
    assert_eq!(
      decode_decimal_str::<U0, U2, i16>("0.99", None).unwrap().0,
      dec!(0.99 as D0x2)
    );
    assert_eq!(
      decode_decimal_str::<U308, U0, u1024>(&Decimal::<U308, U0, u1024>::MAX.to_string(), None)
        .unwrap()
        .0,
      Decimal::<U308, U0, u1024>::MAX
    );

    assert_eq!(
      decode_decimal_str::<U4, U2, i32>("", None)
        .unwrap_err()
        .kind(),
      ParseErrorKind::Empty
    );
    for bad in [".", "+", "-", "12e", "12e+", "abc", "1.2.3", "_1"] {
      assert_eq!(
        decode_decimal_str::<U4, U2, i32>(bad, None)
          .unwrap_err()
          .kind(),
        ParseErrorKind::InvalidSyntax,
        "input {bad:?}"
      );
    }
    for nf in ["NaN", "-NaN", "sNaN12", "inf", "-Infinity", "+INF"] {
      assert_eq!(
        decode_decimal_str::<U4, U2, i32>(nf, None)
          .unwrap_err()
          .kind(),
        ParseErrorKind::NotFinite,
        "input {nf:?}"
      );
    }
    assert_eq!(
      decode_decimal_str::<U4, U2, u32>("-0.00", None)
        .unwrap_err()
        .kind(),
      ParseErrorKind::Negative
    );
    assert_eq!(
      decode_decimal_str::<U4, U2, i32>("10000", None)
        .unwrap_err()
        .kind(),
      ParseErrorKind::OutOfRange
    );
    assert_eq!(
      decode_decimal_str::<U0, U2, i16>("1.00", None)
        .unwrap_err()
        .kind(),
      ParseErrorKind::OutOfRange
    );
    assert_eq!(
      decode_decimal_str::<U4, U2, i32>("1.005", None)
        .unwrap_err()
        .kind(),
      ParseErrorKind::Inexact
    );
  }

  #[test]
  fn decimal_str_single_rounding_all_modes() {
    type D4x2 = Decimal<U4, U2>;
    type D2x2 = Decimal<U2, U2>;
    type U4x2 = Decimal<U4, U2, u32>;

    let r = |s: &str, mode: RoundingMode| -> D4x2 {
      decode_decimal_str::<U4, U2, i32>(s, Some(mode)).unwrap().0
    };

    // Positive even tie (`1.005`).
    assert_eq!(r("1.005", RoundingMode::Up), dec!(1.01));
    assert_eq!(r("1.005", RoundingMode::Down), dec!(1.00));
    assert_eq!(r("1.005", RoundingMode::Ceiling), dec!(1.01));
    assert_eq!(r("1.005", RoundingMode::Floor), dec!(1.00));
    assert_eq!(r("1.005", RoundingMode::HalfUp), dec!(1.01));
    assert_eq!(r("1.005", RoundingMode::HalfDown), dec!(1.00));
    assert_eq!(r("1.005", RoundingMode::HalfEven), dec!(1.00));
    assert_eq!(r("1.005", RoundingMode::Up05), dec!(1.01));

    // Positive odd tie (`1.015`, quotient does not end in 0 or 5) & `1.055` (ends in 5).
    assert_eq!(r("1.015", RoundingMode::HalfEven), dec!(1.02));
    assert_eq!(r("1.015", RoundingMode::Up05), dec!(1.01));
    assert_eq!(r("1.055", RoundingMode::Up05), dec!(1.06));

    // Negative even tie (`-1.005`).
    assert_eq!(r("-1.005", RoundingMode::Up), dec!(-1.01));
    assert_eq!(r("-1.005", RoundingMode::Down), dec!(-1.00));
    assert_eq!(r("-1.005", RoundingMode::Ceiling), dec!(-1.00));
    assert_eq!(r("-1.005", RoundingMode::Floor), dec!(-1.01));
    assert_eq!(r("-1.005", RoundingMode::HalfUp), dec!(-1.01));
    assert_eq!(r("-1.005", RoundingMode::HalfDown), dec!(-1.00));
    assert_eq!(r("-1.005", RoundingMode::HalfEven), dec!(-1.00));
    assert_eq!(r("-1.005", RoundingMode::Up05), dec!(-1.01));

    // Deep sticky tail breaks tie above half in one rounding; below half never double-rounds.
    let sticky = "1.005000000000000000000000000000000000000000000001";
    assert_eq!(r(sticky, RoundingMode::HalfDown), dec!(1.01));
    assert_eq!(r(sticky, RoundingMode::HalfEven), dec!(1.01));
    assert_eq!(r(sticky, RoundingMode::Down), dec!(1.00));
    let below = "1.004999999999999999999999999999999999999999999999";
    assert_eq!(r(below, RoundingMode::HalfUp), dec!(1.00));
    assert_eq!(r(below, RoundingMode::HalfEven), dec!(1.00));
    assert_eq!(r(below, RoundingMode::Up), dec!(1.01));

    // Extreme negative exponents (`1e-50000` and `-1e-50000`).
    assert_eq!(r("1e-50000", RoundingMode::Up), dec!(0.01));
    assert_eq!(r("1e-50000", RoundingMode::Ceiling), dec!(0.01));
    assert_eq!(r("1e-50000", RoundingMode::Up05), dec!(0.01));
    assert_eq!(r("1e-50000", RoundingMode::HalfUp), dec!(0.00));
    assert_eq!(r("-1e-50000", RoundingMode::Floor), dec!(-0.01));
    assert_eq!(r("-1e-50000", RoundingMode::Ceiling), dec!(0.00));

    // Carry overflow on both narrow and 308-digit decimals.
    assert_eq!(
      decode_decimal_str::<U2, U2, i16>("99.995", Some(RoundingMode::HalfUp))
        .unwrap_err()
        .kind(),
      ParseErrorKind::OutOfRange
    );
    assert_eq!(
      decode_decimal_str::<U2, U2, i16>("99.995", Some(RoundingMode::Down))
        .unwrap()
        .0,
      dec!(99.99 as D2x2)
    );
    let max308_half = format!("{}.5", Decimal::<U308, U0, u1024>::MAX);
    assert_eq!(
      decode_decimal_str::<U308, U0, u1024>(&max308_half, Some(RoundingMode::HalfUp))
        .unwrap_err()
        .kind(),
      ParseErrorKind::OutOfRange
    );
    assert_eq!(
      decode_decimal_str::<U308, U0, u1024>(&max308_half, Some(RoundingMode::Down))
        .unwrap()
        .0,
      Decimal::<U308, U0, u1024>::MAX
    );

    // Unsigned negative value rounding to zero succeeds; rounding away from zero fails.
    assert_eq!(
      decode_decimal_str::<U4, U2, u32>("-0.001", Some(RoundingMode::Down))
        .unwrap()
        .0,
      U4x2::ZERO
    );
    assert_eq!(
      decode_decimal_str::<U4, U2, u32>("-0.001", Some(RoundingMode::HalfEven))
        .unwrap()
        .0,
      U4x2::ZERO
    );
    assert_eq!(
      decode_decimal_str::<U4, U2, u32>("-0.001", Some(RoundingMode::Up))
        .unwrap_err()
        .kind(),
      ParseErrorKind::Negative
    );
    assert_eq!(
      decode_decimal_str::<U4, U2, u32>("-100000", Some(RoundingMode::Down))
        .unwrap_err()
        .kind(),
      ParseErrorKind::Negative
    );

    // `decode_scaled_str` preserves exact scale and uses `FRACTION` when rounded.
    let exact: Scaled<D4x2> = decode_scaled_str("1.2000", Some(RoundingMode::HalfEven)).unwrap();
    assert_eq!(exact.value(), &dec!(1.20 as D4x2));
    assert_eq!(exact.scale(), 4);
    let rounded: Scaled<D4x2> = decode_scaled_str("1.235", Some(RoundingMode::HalfEven)).unwrap();
    assert_eq!(rounded.value(), &dec!(1.24 as D4x2));
    assert_eq!(rounded.scale(), 2);
    assert_eq!(
      decode_scaled_str::<U4, U2, i32>("0e-70000", None)
        .unwrap_err()
        .kind(),
      ParseErrorKind::ScaleTooLarge
    );
  }

  #[cfg(any(feature = "sqlx", feature = "diesel-sqlite"))]
  #[test]
  fn decimal_from_i64_exact() {
    use super::decode_decimal_i64;
    use crate::typenum::{U10, U19};

    type D19x2 = Decimal<U19, U2>;
    type D0x2 = Decimal<U0, U2>;

    assert_eq!(decode_decimal_i64::<U19, U2, i128>(0).unwrap(), D19x2::ZERO);
    assert_eq!(
      decode_decimal_i64::<U19, U2, i128>(i64::MAX)
        .unwrap()
        .to_string(),
      "9223372036854775807"
    );
    assert_eq!(
      decode_decimal_i64::<U19, U2, i128>(i64::MIN)
        .unwrap()
        .to_string(),
      "-9223372036854775808"
    );
    assert_eq!(
      decode_decimal_i64::<U10, U2, u64>(-1).unwrap_err(),
      DbDecodeError::NegativeUnsigned
    );
    assert_eq!(
      decode_decimal_i64::<U0, U2, i16>(1).unwrap_err(),
      DbDecodeError::Overflow
    );
    assert_eq!(decode_decimal_i64::<U0, U2, i16>(0).unwrap(), D0x2::ZERO);
    assert_eq!(
      decode_decimal_i64::<U10, U2, u64>(10_000_000_000).unwrap_err(),
      DbDecodeError::Overflow
    );
    assert!(!DbDecodeError::LossyFloat.to_string().is_empty());
    assert!(!DbDecodeError::UnsupportedType.to_string().is_empty());
  }

  #[cfg(feature = "async-graphql")]
  #[test]
  fn decimal_from_u64_exact() {
    use super::{decode_decimal_i64, decode_decimal_u64};
    use crate::typenum::{U10, U19, U20};

    assert_eq!(
      decode_decimal_u64::<U20, U2, i128>(0).unwrap(),
      Decimal::<U20, U2, i128>::ZERO
    );
    assert_eq!(
      decode_decimal_u64::<U20, U2, i128>(u64::MAX)
        .unwrap()
        .to_string(),
      "18446744073709551615"
    );
    assert_eq!(
      decode_decimal_u64::<U19, U0, u64>(u64::MAX).unwrap_err(),
      DbDecodeError::Overflow
    );
    assert_eq!(
      decode_decimal_u64::<U0, U2, i16>(1).unwrap_err(),
      DbDecodeError::Overflow
    );
    assert_eq!(
      decode_decimal_i64::<U10, U2, u64>(-1).unwrap_err(),
      DbDecodeError::NegativeUnsigned
    );
  }

  #[cfg(any(feature = "sqlx", feature = "diesel-mysql", feature = "diesel-sqlite"))]
  #[test]
  fn integer_str_and_i64_codecs() {
    use super::{decode_int_i64, decode_int_str, decode_uint_i64, decode_uint_str};
    use crate::{
      Int, i0, i1, i7, i65, i256, i4096,
      typenum::{U1, U7, U63, U64, U65, U128, U256, U4096},
      u0, u7, u63, u256, u4096,
    };
    assert_eq!(
      decode_uint_str::<U0, [u64; 0]>("0", false).unwrap(),
      u0::ZERO
    );
    assert_eq!(
      decode_uint_str::<U0, [u64; 0]>("-0.000", false).unwrap(),
      u0::ZERO
    );
    assert_eq!(
      decode_int_str::<U0, [u64; 0]>("-0.0", false).unwrap(),
      i0::ZERO
    );
    assert_eq!(decode_uint_str::<U7, u8>("127.00", false).unwrap(), u7::MAX);
    assert_eq!(decode_int_str::<U1, i8>("-1", true).unwrap(), i1::MIN);
    assert_eq!(
      decode_uint_str::<U256, [u64; 4]>(&u256::MAX.to_string(), true).unwrap(),
      u256::MAX
    );
    assert_eq!(
      decode_int_str::<U256, [u64; 4]>(&i256::MIN.to_string(), true).unwrap(),
      i256::MIN
    );
    assert_eq!(
      decode_int_str::<U256, [u64; 4]>(&i256::MAX.to_string(), true).unwrap(),
      i256::MAX
    );
    assert_eq!(
      decode_uint_str::<U4096, [u64; 64]>(&u4096::MAX.to_string(), true).unwrap(),
      u4096::MAX
    );
    assert_eq!(
      decode_int_str::<U4096, [u64; 64]>(&i4096::MIN.to_string(), true).unwrap(),
      i4096::MIN
    );

    assert_eq!(
      decode_uint_str::<U7, u8>("1.5", false).unwrap_err(),
      DbDecodeError::PrecisionLoss
    );
    assert_eq!(
      decode_int_str::<U7, i8>("-1.01", false).unwrap_err(),
      DbDecodeError::PrecisionLoss
    );
    for bad in ["", ".", "1.", ".0", "+.0", "abc", "1e2"] {
      assert_eq!(
        decode_uint_str::<U7, u8>(bad, false).unwrap_err(),
        DbDecodeError::InvalidSyntax,
        "input {bad:?}"
      );
    }
    assert_eq!(
      decode_uint_str::<U7, u8>("-1", false).unwrap_err(),
      DbDecodeError::NegativeUnsigned
    );
    assert_eq!(
      decode_uint_str::<U7, u8>("0", true).unwrap_err(),
      DbDecodeError::ZeroForNonZero
    );
    assert_eq!(
      decode_int_str::<U7, i8>("0.00", true).unwrap_err(),
      DbDecodeError::ZeroForNonZero
    );
    assert_eq!(
      decode_uint_str::<U7, u8>("128", false).unwrap_err(),
      DbDecodeError::Overflow
    );
    assert_eq!(
      decode_int_str::<U7, i8>("-65", false).unwrap_err(),
      DbDecodeError::Overflow
    );
    assert_eq!(
      decode_int_str::<U7, i8>("64", false).unwrap_err(),
      DbDecodeError::Overflow
    );
    assert_eq!(
      decode_uint_str::<U0, [u64; 0]>("1", false).unwrap_err(),
      DbDecodeError::Overflow
    );

    assert_eq!(
      decode_uint_i64::<U63, u64>(i64::MAX, true).unwrap(),
      u63::MAX
    );
    assert_eq!(
      decode_uint_i64::<U1, u8>(2, false).unwrap_err(),
      DbDecodeError::Overflow
    );
    assert_eq!(
      decode_uint_i64::<U7, u8>(-1, false).unwrap_err(),
      DbDecodeError::NegativeUnsigned
    );
    assert_eq!(
      decode_uint_i64::<U7, u8>(0, true).unwrap_err(),
      DbDecodeError::ZeroForNonZero
    );
    assert_eq!(
      decode_int_i64::<U64, i64>(i64::MIN, true).unwrap(),
      Int::<U64>::MIN
    );
    assert_eq!(
      decode_int_i64::<U64, i64>(i64::MAX, true).unwrap(),
      Int::<U64>::MAX
    );
    assert_eq!(decode_int_i64::<U7, i8>(-64, true).unwrap(), i7::MIN);
    assert_eq!(
      decode_int_i64::<U7, i8>(-65, false).unwrap_err(),
      DbDecodeError::Overflow
    );
    assert_eq!(
      decode_int_i64::<U0, [u64; 0]>(1, false).unwrap_err(),
      DbDecodeError::Overflow
    );
    assert_eq!(
      decode_int_i64::<U128, i128>(0, true).unwrap_err(),
      DbDecodeError::ZeroForNonZero
    );
    assert_eq!(
      decode_int_i64::<U65, i128>(i64::MIN, true).unwrap(),
      "-9223372036854775808".parse::<i65>().unwrap()
    );
    assert!(!DbDecodeError::InvalidSyntax.to_string().is_empty());
  }

  #[cfg(any(
    feature = "sqlx-mysql",
    feature = "diesel-mysql",
    feature = "async-graphql"
  ))]
  #[test]
  fn integer_u64_codecs() {
    use super::{decode_int_u64, decode_uint_u64};
    use crate::{
      Int, Uint, i0, i65,
      typenum::{U1, U7, U38, U64, U65},
    };

    assert_eq!(
      decode_uint_u64::<U64, u64>(u64::MAX, true).unwrap(),
      Uint::<U64>::MAX
    );
    assert_eq!(
      decode_uint_u64::<U7, u8>(128, false).unwrap_err(),
      DbDecodeError::Overflow
    );
    assert_eq!(
      decode_uint_u64::<U0, [u64; 0]>(1, false).unwrap_err(),
      DbDecodeError::Overflow
    );
    assert_eq!(
      decode_uint_u64::<U7, u8>(0, true).unwrap_err(),
      DbDecodeError::ZeroForNonZero
    );
    assert_eq!(
      decode_int_u64::<U64, i64>(i64::MAX as u64, true).unwrap(),
      Int::<U64>::MAX
    );
    assert_eq!(
      decode_int_u64::<U64, i64>((i64::MAX as u64) + 1, false).unwrap_err(),
      DbDecodeError::Overflow
    );
    assert_eq!(
      decode_int_u64::<U65, i128>(u64::MAX, true).unwrap(),
      "18446744073709551615".parse::<i65>().unwrap()
    );
    assert_eq!(
      decode_int_u64::<U1, i8>(1, false).unwrap_err(),
      DbDecodeError::Overflow
    );
    assert_eq!(decode_int_u64::<U0, [u64; 0]>(0, false).unwrap(), i0::ZERO);
    assert_eq!(
      decode_int_u64::<U38, i64>(0, true).unwrap_err(),
      DbDecodeError::ZeroForNonZero
    );
  }
}
