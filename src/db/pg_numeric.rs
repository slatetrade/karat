//! Pure `core` (`no_std`, zero-allocation) PostgreSQL binary `NUMERIC` wire codec.
//!
//! PostgreSQL encodes binary `NUMERIC` values as an 8-byte big-endian header:
//! `[ndigits: i16, weight: i16, sign: u16, dscale: u16]` followed by `ndigits` big-endian `i16`
//! base-`10_000` digit groups (`0..=9999`), where group `k` has place value
//! `10_000^(weight - k)`.
//!
//! This kernel is shared across PostgreSQL database integrations and performs zero heap
//! allocations.

use core::{cmp::Ordering, fmt};

use crate::{
  Decimal, Int, IntRepr, Layout, RoundingMode, Scaled, Storage, Uint, UintRepr,
  decimal::extract_coeff_mag_sign,
  layout::{InlineCore, Token},
  rounding,
  width::{FitsBits, IntCore, UintCore},
};

/// PostgreSQL `NUMERIC_POS` sign tag (`0x0000`).
pub(crate) const NUMERIC_POS: u16 = 0x0000;
/// PostgreSQL `NUMERIC_NEG` sign tag (`0x4000`).
pub(crate) const NUMERIC_NEG: u16 = 0x4000;
/// PostgreSQL `NUMERIC_NAN` sign tag (`0xC000`).
const NUMERIC_NAN: u16 = 0xC000;
/// PostgreSQL `NUMERIC_PINF` sign tag (`0xD000`).
const NUMERIC_PINF: u16 = 0xD000;
/// PostgreSQL `NUMERIC_NINF` sign tag (`0xF000`).
const NUMERIC_NINF: u16 = 0xF000;
/// Maximum valid PostgreSQL binary `NUMERIC` display scale (`NUMERIC_DSCALE_MASK = 0x3FFF`).
const NUMERIC_DSCALE_MAX: u16 = 0x3FFF;

/// Base of PostgreSQL `NUMERIC` wire digits (`10_000`).
pub(crate) const NBASE: u64 = 10_000;
/// Four base-`10_000` groups (`10^16`), extracted per 64-bit limb division pass.
pub(crate) const CHUNK4: u64 = 10_000_000_000_000_000;

/// Stack digit capacity for [`Decimal`] and [`Scaled`] (up to 320 decimal digits; 168 B stack).
pub(crate) const DECIMAL_MAX_GROUPS: usize = 80;
/// Stack digit capacity for [`Uint`] and [`Int`] up to 4096 bits (1240 decimal digits; 628 B).
pub(crate) const INT_MAX_GROUPS: usize = 310;

/// Error returned when encoding or decoding PostgreSQL binary `NUMERIC` or integer values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, derive_more::IsVariant)]
#[non_exhaustive]
pub enum PgNumericError {
  /// The binary wire payload is truncated, has trailing bytes, invalid header fields, an
  /// unrecognized sign tag, a base-10000 digit outside `0..=9999`, or an invalid `INT2`/`INT4`/
  /// `INT8` byte length.
  InvalidWireFormat,
  /// The PostgreSQL `NUMERIC` value is `NaN`, which finite decimals and integers cannot represent.
  NotANumber,
  /// The PostgreSQL `NUMERIC` value is `+Infinity` or `-Infinity`, which finite decimals and
  /// integers cannot represent.
  Infinity,
  /// A negative non-zero value cannot be represented in an unsigned decimal or unsigned integer.
  NegativeUnsigned,
  /// Zero cannot be represented in a non-zero integer (`NonZeroUint` or `NonZeroInt`).
  ZeroForNonZero,
  /// The PostgreSQL `NUMERIC` value has non-zero fractional digits beyond the target type's
  /// precision.
  PrecisionLoss,
  /// The value exceeds the representable range of the target type or PostgreSQL's binary
  /// `NUMERIC` capacity.
  Overflow,
  /// The display scale of a [`Scaled`](crate::Scaled) decimal exceeds PostgreSQL's binary
  /// `NUMERIC` `dscale` limit (`16383`).
  ScaleOverflow,
}

impl fmt::Display for PgNumericError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::InvalidWireFormat => "invalid PostgreSQL binary wire format",
      Self::NotANumber => "PostgreSQL NUMERIC NaN cannot be converted to the target type",
      Self::Infinity => "PostgreSQL NUMERIC infinity cannot be converted to the target type",
      Self::NegativeUnsigned => "negative value cannot be converted to an unsigned target type",
      Self::ZeroForNonZero => "zero value cannot be converted to a non-zero integer type",
      Self::PrecisionLoss => {
        "PostgreSQL NUMERIC value cannot be represented without precision loss"
      }
      Self::Overflow => "value is out of range of the target type",
      Self::ScaleOverflow => "decimal display scale exceeds PostgreSQL NUMERIC limit (16383)",
    })
  }
}

impl core::error::Error for PgNumericError {}

/// Stack-allocated canonical PostgreSQL binary `NUMERIC` value holding up to `MAX_GROUPS`
/// base-`10_000` digit groups (`4 * MAX_GROUPS` decimal digits) without heap allocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PgNumericBuf<const MAX_GROUPS: usize> {
  digits: [u16; MAX_GROUPS],
  ndigits: u16,
  weight: i16,
  dscale: u16,
  negative: bool,
}

impl<const MAX_GROUPS: usize> PgNumericBuf<MAX_GROUPS> {
  /// Constructs a canonical PostgreSQL `NUMERIC` zero with display scale `dscale`.
  #[inline]
  const fn zero(dscale: u16) -> Self {
    Self {
      digits: [0; MAX_GROUPS],
      ndigits: 0,
      weight: 0,
      dscale,
      negative: false,
    }
  }

  /// Returns the exact binary wire length in bytes (`8 + 2 * ndigits`).
  #[cfg(any(feature = "postgres-types", feature = "sqlx-postgres"))]
  #[inline]
  pub(crate) const fn wire_len(&self) -> usize {
    8 + 2 * (self.ndigits as usize)
  }

  /// Streams the canonical big-endian wire bytes (8-byte header followed by `ndigits` big-endian
  /// `i16` base-`10_000` groups) to `emit` through a 64-byte stack chunk buffer.
  #[cfg(any(feature = "postgres-types", feature = "sqlx-postgres"))]
  #[inline]
  pub(crate) fn write_wire(&self, mut emit: impl FnMut(&[u8])) {
    let Ok(()) = self.try_write_wire::<core::convert::Infallible>(|chunk| {
      emit(chunk);
      Ok(())
    });
  }

  /// Fallible variant of [`write_wire`](Self::write_wire) for sinks such as `std::io::Write`.
  pub(crate) fn try_write_wire<E>(
    &self,
    mut emit: impl FnMut(&[u8]) -> Result<(), E>,
  ) -> Result<(), E> {
    let sign = if self.negative && self.ndigits > 0 {
      NUMERIC_NEG
    } else {
      NUMERIC_POS
    };
    let mut chunk = [0u8; 64];
    chunk[0..2].copy_from_slice(&self.ndigits.to_be_bytes());
    chunk[2..4].copy_from_slice(&self.weight.to_be_bytes());
    chunk[4..6].copy_from_slice(&sign.to_be_bytes());
    chunk[6..8].copy_from_slice(&self.dscale.to_be_bytes());
    let mut pos = 8usize;
    for &digit in &self.digits[..usize::from(self.ndigits)] {
      if pos == chunk.len() {
        emit(&chunk)?;
        pos = 0;
      }
      chunk[pos..pos + 2].copy_from_slice(&digit.to_be_bytes());
      pos += 2;
    }
    emit(&chunk[..pos])
  }

  /// Encodes an arbitrary unsigned integer magnitude with sign `negative` and `dscale = 0` into
  /// this stack buffer, returning `None` if the significant base-`10_000` groups exceed
  /// `MAX_GROUPS` or PostgreSQL's `i16` `ndigits`/`weight` limits.
  pub(crate) fn encode_uint_core<U: UintCore>(value: &U, negative: bool) -> Option<Self> {
    if value.is_zero(Token::new()) {
      return Some(Self::zero(0));
    }

    let mut digits = [0u16; MAX_GROUPS];
    let mut len = 0usize;
    let mut total_groups = 0usize;
    let mut seen_nonzero = false;

    let mut push = |g: u16| -> Option<()> {
      total_groups += 1;
      if !seen_nonzero {
        if g == 0 {
          return Some(());
        }
        seen_nonzero = true;
      }
      if len >= MAX_GROUPS {
        return None;
      }
      digits[len] = g;
      len += 1;
      Some(())
    };

    let (mut rest, mut chunk) = value.div_rem_u64(CHUNK4, Token::new());
    loop {
      if rest.is_zero(Token::new()) {
        while chunk > 0 {
          push((chunk % NBASE) as u16)?;
          chunk /= NBASE;
        }
        break;
      }
      for _ in 0..4 {
        push((chunk % NBASE) as u16)?;
        chunk /= NBASE;
      }
      (rest, chunk) = rest.div_rem_u64(CHUNK4, Token::new());
    }

    digits[..len].reverse();
    let ndigits = u16::try_from(len).ok()?;
    if ndigits > i16::MAX as u16 {
      return None;
    }
    let weight = i16::try_from(total_groups - 1).ok()?;

    Some(Self {
      digits,
      ndigits,
      weight,
      dscale: 0,
      negative,
    })
  }
}

impl PgNumericBuf<DECIMAL_MAX_GROUPS> {
  /// Encodes a [`Decimal`] canonically with `dscale = Fraction`.
  #[inline]
  pub(crate) fn encode_decimal<I, F, R>(value: &Decimal<I, F, R>) -> Self
  where
    R: Storage,
    (I, F): Layout<R>,
  {
    Self::encode_decimal_with_scale(value, None)
  }

  /// Encodes a [`Scaled`] decimal, preserving its display scale (raised to the value's actual
  /// fractional digits if smaller so PostgreSQL never truncates formatted digits) and rejecting
  /// scales above `16383` with [`PgNumericError::ScaleOverflow`].
  #[inline]
  pub(crate) fn encode_scaled<I, F, R>(
    scaled: &Scaled<Decimal<I, F, R>>,
  ) -> Result<Self, PgNumericError>
  where
    R: Storage,
    (I, F): Layout<R>,
  {
    let scale = scaled.scale();
    if scale > NUMERIC_DSCALE_MAX {
      return Err(PgNumericError::ScaleOverflow);
    }
    Ok(Self::encode_decimal_with_scale(scaled.value(), Some(scale)))
  }

  /// Encodes `value` into base-`10_000` groups with `dscale = Fraction` when `explicit_scale` is
  /// `None`, or `explicit_scale.max(actual_fraction_digits)` when `Some`.
  fn encode_decimal_with_scale<I, F, R>(
    value: &Decimal<I, F, R>,
    explicit_scale: Option<u16>,
  ) -> Self
  where
    R: Storage,
    (I, F): Layout<R>,
  {
    let fraction = Decimal::<I, F, R>::FRACTION;
    let (negative, mut mag) = extract_coeff_mag_sign(value.repr.twin(Token::new()));
    if is_zero_16(&mag) {
      let dscale = explicit_scale.unwrap_or(fraction as u16);
      return Self::zero(dscale);
    }

    let frac_groups = fraction.div_ceil(4) as i32;
    let rem4 = fraction % 4;
    let mut digits = [0u16; DECIMAL_MAX_GROUPS];
    let mut len = 0usize;
    let mut total_groups = 0usize;
    let mut seen_nonzero = false;

    let mut push = |g: u16| {
      total_groups += 1;
      if !seen_nonzero {
        if g == 0 {
          return;
        }
        seen_nonzero = true;
      }
      digits[len] = g;
      len += 1;
    };

    // Align fractional digits to a base-10000 boundary by splitting off the low `rem4` decimal
    // digits first rather than multiplying `mag` by `10^(4 - rem4)`, which would exceed 1024 bits
    // on 308-digit `u1024` decimals.
    if rem4 != 0 {
      let rem = div_rem_limbs_16(&mut mag, pow10_small(rem4));
      let low_group = (rem as u16) * (pow10_small(4 - rem4) as u16);
      push(low_group);
    }

    while !is_zero_16(&mag) {
      let mut chunk = div_rem_limbs_16(&mut mag, CHUNK4);
      if is_zero_16(&mag) {
        while chunk > 0 {
          push((chunk % NBASE) as u16);
          chunk /= NBASE;
        }
      } else {
        for _ in 0..4 {
          push((chunk % NBASE) as u16);
          chunk /= NBASE;
        }
      }
    }

    digits[..len].reverse();
    let weight = (total_groups as i32 - frac_groups - 1) as i16;
    let dscale = match explicit_scale {
      Some(scale) => {
        let last_weight = i32::from(weight) - (len as i32 - 1);
        let actual_frac = if last_weight >= 0 {
          0u16
        } else {
          (-(4 * last_weight + bot_decimal_offset(digits[len - 1]))) as u16
        };
        scale.max(actual_frac)
      }
      None => fraction as u16,
    };

    Self {
      digits,
      ndigits: len as u16,
      weight,
      dscale,
      negative,
    }
  }
}

/// Validated, trimmed view over a PostgreSQL binary `NUMERIC` wire payload.
struct ParsedPgNumeric<'a> {
  /// Big-endian `i16` bytes of the significant base-`10_000` groups (leading and trailing zero
  /// groups stripped). Empty iff the numeric value is zero.
  sig_bytes: &'a [u8],
  /// Base-`10_000` weight of the first significant group (0 when `sig_bytes` is empty).
  first_weight: i32,
  /// `true` iff the value is non-zero and `sign == NUMERIC_NEG`.
  negative: bool,
  /// Validated display scale (`0..=16383`).
  dscale: u16,
}

impl ParsedPgNumeric<'_> {
  #[inline]
  const fn sig_len(&self) -> usize {
    self.sig_bytes.len() / 2
  }

  #[inline]
  const fn digit_at(&self, index: usize) -> u16 {
    u16::from_be_bytes([self.sig_bytes[2 * index], self.sig_bytes[2 * index + 1]])
  }
}

/// Validates a raw PostgreSQL binary `NUMERIC` payload and trims leading/trailing zero groups.
fn parse_pg_numeric(raw: &[u8]) -> Result<ParsedPgNumeric<'_>, PgNumericError> {
  if raw.len() < 8 {
    return Err(PgNumericError::InvalidWireFormat);
  }
  let ndigits_i16 = i16::from_be_bytes([raw[0], raw[1]]);
  let weight = i16::from_be_bytes([raw[2], raw[3]]);
  let sign = u16::from_be_bytes([raw[4], raw[5]]);
  let dscale = u16::from_be_bytes([raw[6], raw[7]]);

  if ndigits_i16 < 0 {
    return Err(PgNumericError::InvalidWireFormat);
  }
  let ndigits = ndigits_i16 as u16;
  let payload = &raw[8..];
  if (payload.len() as u64) != u64::from(ndigits) * 2 {
    return Err(PgNumericError::InvalidWireFormat);
  }
  if dscale > NUMERIC_DSCALE_MAX {
    return Err(PgNumericError::InvalidWireFormat);
  }

  let negative = match sign {
    NUMERIC_POS => false,
    NUMERIC_NEG => true,
    NUMERIC_NAN => {
      return if ndigits == 0 && weight == 0 && dscale == 0 {
        Err(PgNumericError::NotANumber)
      } else {
        Err(PgNumericError::InvalidWireFormat)
      };
    }
    NUMERIC_PINF | NUMERIC_NINF => {
      return if ndigits == 0 && weight == 0 && dscale == 0 {
        Err(PgNumericError::Infinity)
      } else {
        Err(PgNumericError::InvalidWireFormat)
      };
    }
    _ => return Err(PgNumericError::InvalidWireFormat),
  };

  let mut first: Option<usize> = None;
  let mut last: usize = 0;
  for (i, pair) in payload.chunks_exact(2).enumerate() {
    let digit = i16::from_be_bytes([pair[0], pair[1]]);
    if !(0..10_000).contains(&digit) {
      return Err(PgNumericError::InvalidWireFormat);
    }
    if digit != 0 {
      if first.is_none() {
        first = Some(i);
      }
      last = i;
    }
  }

  let Some(first) = first else {
    return Ok(ParsedPgNumeric {
      sig_bytes: &[],
      first_weight: 0,
      negative: false,
      dscale,
    });
  };

  Ok(ParsedPgNumeric {
    sig_bytes: &payload[2 * first..2 * (last + 1)],
    first_weight: i32::from(weight) - (first as i32),
    negative,
    dscale,
  })
}

/// Decodes a PostgreSQL binary `NUMERIC` payload into `(Decimal<I, F, R>, wire_dscale, exact)`.
///
/// When `mode` is `None`, any non-zero fractional digit below `10^-F` returns
/// [`PgNumericError::PrecisionLoss`]. When `mode` is `Some(mode)`, excess fractional digits are
/// rounded once under `mode`, tracking exact guard digit and sticky bit across all trailing
/// base-`10_000` groups.
pub(crate) fn decode_decimal<I, F, R>(
  raw: &[u8],
  mode: Option<RoundingMode>,
) -> Result<(Decimal<I, F, R>, u16, bool), PgNumericError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let parsed = parse_pg_numeric(raw)?;
  if parsed.sig_bytes.is_empty() {
    let zero: R::Inline = 0u64.convert(Token::new());
    return Ok((
      Decimal::from_coeff(R::from_twin(zero, Token::new())),
      parsed.dscale,
      true,
    ));
  }

  let integral = Decimal::<I, F, R>::INTEGRAL as i32;
  let fraction = Decimal::<I, F, R>::FRACTION as i32;
  let sig_len = parsed.sig_len();
  let msb_exp = 4 * parsed.first_weight + top_decimal_offset(parsed.digit_at(0));

  if mode.is_none() {
    if parsed.negative && !R::SIGNED {
      return Err(PgNumericError::NegativeUnsigned);
    }
    if msb_exp >= integral {
      return Err(PgNumericError::Overflow);
    }
    let last_idx = sig_len - 1;
    let last_weight = parsed.first_weight - (last_idx as i32);
    let lsb_exp = 4 * last_weight + bot_decimal_offset(parsed.digit_at(last_idx));
    if lsb_exp < -fraction {
      return Err(PgNumericError::PrecisionLoss);
    }
  } else if msb_exp >= integral {
    return Err(if parsed.negative && !R::SIGNED {
      PgNumericError::NegativeUnsigned
    } else {
      PgNumericError::Overflow
    });
  }

  let mut mag = [0u64; 16];
  let mut q_scale = 0i32;
  let mut guard = 0u8;
  let mut sticky = false;

  for idx in 0..sig_len {
    let g = parsed.digit_at(idx);
    let w = parsed.first_weight - (idx as i32);
    let e_lo = 4 * w + fraction;
    let e_hi = e_lo + 3;

    if e_lo >= 0 {
      mul_add_limbs_16(&mut mag, NBASE, u64::from(g));
      q_scale = e_lo;
    } else if e_hi >= 0 {
      let kept = (e_hi + 1) as u32;
      let dropped = 4 - kept;
      let pow_kept = pow10_small(kept);
      let pow_drop = pow10_small(dropped) as u16;
      let hi = g / pow_drop;
      let lo = g % pow_drop;
      mul_add_limbs_16(&mut mag, pow_kept, u64::from(hi));
      q_scale = 0;
      let guard_div = pow_drop / 10;
      guard = (lo / guard_div) as u8;
      if !lo.is_multiple_of(guard_div) {
        sticky = true;
      }
    } else if e_hi == -1 {
      guard = (g / 1000) as u8;
      if !g.is_multiple_of(1000) {
        sticky = true;
      }
    } else {
      // `sig_bytes` is trimmed so its last group (`idx <= sig_len - 1`) is non-zero and lies at
      // exponent `<= e_hi <= -2`, guaranteeing a non-zero sticky tail.
      sticky = true;
      break;
    }
  }

  if q_scale > 0 {
    let mut exp = q_scale as u32;
    while exp >= 16 {
      mul_add_limbs_16(&mut mag, CHUNK4, 0);
      exp -= 16;
    }
    if exp > 0 {
      mul_add_limbs_16(&mut mag, 10u64.pow(exp), 0);
    }
  }

  let remainder_is_zero = guard == 0 && !sticky;
  if let Some(mode) = mode.filter(|_| !remainder_is_zero) {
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
      parsed.negative,
      false,
      half,
      quotient_is_odd,
      quotient_ends_in_0_or_5,
    ) {
      mul_add_limbs_16(&mut mag, 1, 1);
    }
  }

  if is_zero_16(&mag) {
    let zero: R::Inline = 0u64.convert(Token::new());
    return Ok((
      Decimal::from_coeff(R::from_twin(zero, Token::new())),
      parsed.dscale,
      remainder_is_zero,
    ));
  }
  if parsed.negative && !R::SIGNED {
    return Err(PgNumericError::NegativeUnsigned);
  }
  let pos: R::Inline =
    R::Inline::checked_read_limbs(&mag, false, Token::new()).ok_or(PgNumericError::Overflow)?;
  if !pos.within_layout::<(I, F), R>(Token::new()) {
    return Err(PgNumericError::Overflow);
  }
  let coeff = if parsed.negative {
    pos
      .checked_neg(Token::new())
      .ok_or(PgNumericError::Overflow)?
  } else {
    pos
  };

  Ok((
    Decimal::from_coeff(R::from_twin(coeff, Token::new())),
    parsed.dscale,
    remainder_is_zero,
  ))
}

/// Accumulates a validated, trimmed non-zero integer `NUMERIC` (`last_weight >= 0`) into an
/// unsigned inline storage `U` bounded to `max_bits` bits.
fn accumulate_uint_groups<U: UintCore>(
  parsed: &ParsedPgNumeric<'_>,
  max_bits: u32,
) -> Result<U, PgNumericError> {
  let sig_len = parsed.sig_len();
  let last_weight = parsed.first_weight - (sig_len as i32 - 1);
  if last_weight < 0 {
    return Err(PgNumericError::PrecisionLoss);
  }
  if max_bits == 0 {
    return Err(PgNumericError::Overflow);
  }
  let msb_exp = 4 * parsed.first_weight + top_decimal_offset(parsed.digit_at(0));
  if u64::from(msb_exp as u32) * 3 >= u64::from(max_bits) {
    return Err(PgNumericError::Overflow);
  }

  let mut val = U::zero(Token::new());
  let mut chunk = 0u64;
  let mut factor = 1u64;
  let mut count = 0u32;

  for idx in 0..sig_len {
    chunk = chunk * NBASE + u64::from(parsed.digit_at(idx));
    factor *= NBASE;
    count += 1;
    if count == 4 {
      val = val
        .checked_mul_add_u64(factor, chunk, max_bits, Token::new())
        .ok_or(PgNumericError::Overflow)?;
      chunk = 0;
      factor = 1;
      count = 0;
    }
  }
  if count > 0 {
    val = val
      .checked_mul_add_u64(factor, chunk, max_bits, Token::new())
      .ok_or(PgNumericError::Overflow)?;
  }

  let mut trailing = last_weight as u32;
  while trailing >= 4 {
    val = val
      .checked_mul_add_u64(CHUNK4, 0, max_bits, Token::new())
      .ok_or(PgNumericError::Overflow)?;
    trailing -= 4;
  }
  if trailing > 0 {
    val = val
      .checked_mul_add_u64(NBASE.pow(trailing), 0, max_bits, Token::new())
      .ok_or(PgNumericError::Overflow)?;
  }

  Ok(val)
}

/// Decodes a PostgreSQL binary `NUMERIC` payload into [`Uint<B, R>`], rejecting negative values,
/// non-zero fractional digits, overflow, and (when `reject_zero` is `true`) zero.
pub(crate) fn decode_uint_numeric<B, R>(
  raw: &[u8],
  reject_zero: bool,
) -> Result<Uint<B, R>, PgNumericError>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  let parsed = parse_pg_numeric(raw)?;
  if parsed.sig_bytes.is_empty() {
    if reject_zero {
      return Err(PgNumericError::ZeroForNonZero);
    }
    return Ok(Uint::wrap(R::zero(Token::new())));
  }
  if parsed.negative {
    return Err(PgNumericError::NegativeUnsigned);
  }
  let inline = accumulate_uint_groups::<R::Inline>(&parsed, B::U32)?;
  Ok(Uint::wrap(R::from_inline(inline, Token::new())))
}

/// Decodes a PostgreSQL binary `NUMERIC` payload into [`Int<B, R>`], rejecting non-zero fractional
/// digits, overflow, and (when `reject_zero` is `true`) zero.
pub(crate) fn decode_int_numeric<B, R>(
  raw: &[u8],
  reject_zero: bool,
) -> Result<Int<B, R>, PgNumericError>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  let parsed = parse_pg_numeric(raw)?;
  if parsed.sig_bytes.is_empty() {
    if reject_zero {
      return Err(PgNumericError::ZeroForNonZero);
    }
    return Ok(Int::wrap(R::zero(Token::new())));
  }
  let bits = B::U32;
  if bits == 0 {
    let last_weight = parsed.first_weight - (parsed.sig_len() as i32 - 1);
    return Err(if last_weight < 0 {
      PgNumericError::PrecisionLoss
    } else {
      PgNumericError::Overflow
    });
  }

  let inline = if parsed.negative {
    let mag = accumulate_uint_groups::<<R::Inline as IntCore>::Magnitude>(&parsed, bits)?;
    if mag.bit(bits - 1, bits, Token::new())
      && mag.trailing_zeros_bits(bits, Token::new()) != bits - 1
    {
      return Err(PgNumericError::Overflow);
    }
    let (twos, _) = mag.overflowing_neg_bits(bits, Token::new());
    <R::Inline as IntCore>::from_words(|i| twos.word(i, Token::new()), bits, Token::new())
  } else {
    let mag = accumulate_uint_groups::<<R::Inline as IntCore>::Magnitude>(&parsed, bits - 1)?;
    <R::Inline as IntCore>::from_words(|i| mag.word(i, Token::new()), bits, Token::new())
  };

  Ok(Int::wrap(R::from_inline(inline, Token::new())))
}

/// Decodes a signed 64-bit PostgreSQL `INT2`/`INT4`/`INT8` integer into [`Uint<B, R>`].
pub(crate) fn decode_uint_i64<B, R>(
  value: i64,
  reject_zero: bool,
) -> Result<Uint<B, R>, PgNumericError>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  if value < 0 {
    return Err(PgNumericError::NegativeUnsigned);
  }
  if value == 0 {
    if reject_zero {
      return Err(PgNumericError::ZeroForNonZero);
    }
    return Ok(Uint::wrap(R::zero(Token::new())));
  }
  let bits = B::U32;
  let u = value as u64;
  if bits == 0 || (bits < 64 && u >= (1u64 << bits)) {
    return Err(PgNumericError::Overflow);
  }
  let inline =
    <R::Inline as UintCore>::from_words(|i| if i == 0 { u } else { 0 }, bits, Token::new());
  Ok(Uint::wrap(R::from_inline(inline, Token::new())))
}

/// Decodes a signed 64-bit PostgreSQL `INT2`/`INT4`/`INT8` integer into [`Int<B, R>`].
pub(crate) fn decode_int_i64<B, R>(
  value: i64,
  reject_zero: bool,
) -> Result<Int<B, R>, PgNumericError>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  if value == 0 {
    if reject_zero {
      return Err(PgNumericError::ZeroForNonZero);
    }
    return Ok(Int::wrap(R::zero(Token::new())));
  }
  let bits = B::U32;
  if bits == 0 {
    return Err(PgNumericError::Overflow);
  }
  if bits < 64 {
    let min = -(1i64 << (bits - 1));
    let max = (1i64 << (bits - 1)) - 1;
    if value < min || value > max {
      return Err(PgNumericError::Overflow);
    }
  }
  let low = value as u64;
  let sign_ext = if value < 0 { u64::MAX } else { 0 };
  let inline =
    <R::Inline as IntCore>::from_words(|i| if i == 0 { low } else { sign_ext }, bits, Token::new());
  Ok(Int::wrap(R::from_inline(inline, Token::new())))
}

/// Returns `10^exp` for `exp in 0..=4`.
#[inline]
const fn pow10_small(exp: u32) -> u64 {
  match exp {
    0 => 1,
    1 => 10,
    2 => 100,
    3 => 1_000,
    _ => 10_000,
  }
}

/// Decimal digit offset (`0..=3`) of the most significant non-zero digit in a non-zero
/// base-`10_000` group (`1..=9999`).
#[inline]
const fn top_decimal_offset(digit: u16) -> i32 {
  if digit >= 1000 {
    3
  } else if digit >= 100 {
    2
  } else if digit >= 10 {
    1
  } else {
    0
  }
}

/// Decimal digit offset (`0..=3`) of the least significant non-zero digit in a non-zero
/// base-`10_000` group (`1..=9999`).
#[inline]
const fn bot_decimal_offset(digit: u16) -> i32 {
  if !digit.is_multiple_of(10) {
    0
  } else if !digit.is_multiple_of(100) {
    1
  } else if !digit.is_multiple_of(1000) {
    2
  } else {
    3
  }
}

/// Returns `true` if every limb of `limbs` is zero.
#[inline]
fn is_zero_16(limbs: &[u64; 16]) -> bool {
  limbs.iter().all(|&l| l == 0)
}

/// Divides a 1024-bit unsigned integer (little-endian `u64` limbs) in place by `divisor > 0`,
/// returning the remainder.
#[inline]
fn div_rem_limbs_16(limbs: &mut [u64; 16], divisor: u64) -> u64 {
  let mut hi = limbs.len();
  while hi > 0 && limbs[hi - 1] == 0 {
    hi -= 1;
  }
  let d = u128::from(divisor);
  let mut rem = 0u128;
  while hi > 0 {
    hi -= 1;
    let cur = (rem << 64) | u128::from(limbs[hi]);
    limbs[hi] = (cur / d) as u64;
    rem = cur % d;
  }
  rem as u64
}

/// Computes `*limbs = *limbs * factor + addend` in place.
///
/// Callers ensure the result fits in 1024 bits (`<= 10^308 < 2^1024`).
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

/// Returns `limbs % 10` for a 1024-bit unsigned integer (little-endian `u64` limbs).
#[inline]
fn rem_10_limbs_16(limbs: &[u64; 16]) -> u8 {
  let mut rem = 0u64;
  let mut i = limbs.len();
  while i > 0 {
    i -= 1;
    // `2^64 mod 10 == 6`, so `(rem * 2^64 + limb) mod 10 == (rem * 6 + limb % 10) % 10`.
    rem = (rem * 6 + (limbs[i] % 10)) % 10;
  }
  rem as u8
}
