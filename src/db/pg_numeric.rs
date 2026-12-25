//! PostgreSQL's binary `NUMERIC`.
//!
//! The wire form of a value is a header of four big-endian fields of 16 bits, the number of its
//! groups, its weight, its sign and its display scale, and then the groups, most significant first:
//! big-endian integers of 16 bits, each of four decimal digits, `0..=9999`. The first group counts
//! `10_000^weight`, and each later one the next lower power. The display scale is the number of
//! fraction digits that the value shows.
//!
//! Nothing here takes the heap: a decimal and its groups fit buffers on the stack, and the encoder
//! of the integers, in `pg_wire`, chooses the place of theirs.

use core::{cmp::Ordering, convert::Infallible, fmt};

use crate::{
  Decimal, Int, IntRepr, Layout, RoundingMode, Scaled, Storage, Uint, UintRepr,
  decimal::extract_coeff_mag_sign,
  int::unsigned::b64,
  layout::{InlineCore, Token},
  rounding,
  width::{FitsBits, IntCore, UintCore},
};

/// The sign of a value that is not negative.
const NUMERIC_POS: u16 = 0x0000;
/// The sign of a negative value.
const NUMERIC_NEG: u16 = 0x4000;
/// The sign of `NaN`.
const NUMERIC_NAN: u16 = 0xC000;
/// The sign of `Infinity`.
const NUMERIC_PINF: u16 = 0xD000;
/// The sign of `-Infinity`.
const NUMERIC_NINF: u16 = 0xF000;
/// The largest display scale, `NUMERIC_DSCALE_MASK` of the server.
const NUMERIC_DSCALE_MAX: u16 = 0x3FFF;

/// The base of the groups.
const NBASE: u64 = 10_000;
/// `NBASE^4`: the codec reads and writes four groups with one pass over the limbs of a value.
const CHUNK: u64 = NBASE.pow(4);

/// The most groups of a decimal, whose 308 digits can start and end in a group that they do not
/// fill.
const DECIMAL_GROUPS: usize = 78;

/// Error returned when encoding or decoding PostgreSQL binary `NUMERIC` or integer values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PgNumericError {
  /// The binary wire payload is truncated, has trailing bytes, invalid header fields, an
  /// unrecognized sign tag, a base-10000 digit outside `0..=9999`, digits below its display scale,
  /// or an invalid `INT2`/`INT4`/`INT8` byte length.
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

impl PgNumericError {
  /// Returns `true` if this value is of type `InvalidWireFormat`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_invalid_wire_format(&self) -> bool {
    matches!(self, Self::InvalidWireFormat)
  }

  /// Returns `true` if this value is of type `NotANumber`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_not_a_number(&self) -> bool {
    matches!(self, Self::NotANumber)
  }

  /// Returns `true` if this value is of type `Infinity`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_infinity(&self) -> bool {
    matches!(self, Self::Infinity)
  }

  /// Returns `true` if this value is of type `NegativeUnsigned`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_negative_unsigned(&self) -> bool {
    matches!(self, Self::NegativeUnsigned)
  }

  /// Returns `true` if this value is of type `ZeroForNonZero`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_zero_for_non_zero(&self) -> bool {
    matches!(self, Self::ZeroForNonZero)
  }

  /// Returns `true` if this value is of type `PrecisionLoss`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_precision_loss(&self) -> bool {
    matches!(self, Self::PrecisionLoss)
  }

  /// Returns `true` if this value is of type `Overflow`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_overflow(&self) -> bool {
    matches!(self, Self::Overflow)
  }

  /// Returns `true` if this value is of type `ScaleOverflow`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_scale_overflow(&self) -> bool {
    matches!(self, Self::ScaleOverflow)
  }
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

/// A finite value in the parts of its wire form.
pub(crate) struct PgNumeric<'a> {
  /// The groups, most significant first, without a zero one at either end: none for zero.
  groups: &'a [u16],
  weight: i16,
  dscale: u16,
  negative: bool,
}

impl<'a> PgNumeric<'a> {
  /// The value of `groups`, of which the last counts `10_000^last_weight`, negated if `negative`.
  /// It shows `dscale` fraction digits, or all that it has if those are more: a server drops the
  /// digits below the scale. Requires the weight of the first group to fit the header.
  pub(crate) fn new(groups: &'a [u16], last_weight: i32, dscale: u16, negative: bool) -> Self {
    let nonzero = |group: &u16| *group != 0;
    let (Some(first), Some(last)) = (
      groups.iter().position(nonzero),
      groups.iter().rposition(nonzero),
    ) else {
      return Self {
        groups: &[],
        weight: 0,
        dscale,
        negative: false,
      };
    };
    let weight = |index: usize| last_weight + (groups.len() - 1 - index) as i32;
    let fraction_digits = -lowest_place(weight(last), groups[last]);
    Self {
      groups: &groups[first..=last],
      weight: weight(first) as i16,
      dscale: dscale.max(fraction_digits.max(0) as u16),
      negative,
    }
  }

  /// The length of the wire form, in bytes.
  pub(crate) const fn wire_len(&self) -> usize {
    8 + 2 * self.groups.len()
  }

  /// Hands the wire form to `emit`, in pieces of at most 64 bytes.
  #[inline]
  pub(crate) fn write_wire(&self, mut emit: impl FnMut(&[u8])) {
    let Ok(()) = self.try_write_wire::<Infallible>(|piece| {
      emit(piece);
      Ok(())
    });
  }

  /// [`write_wire`](Self::write_wire) for a sink that can fail, up to its first error.
  pub(crate) fn try_write_wire<E>(
    &self,
    mut emit: impl FnMut(&[u8]) -> Result<(), E>,
  ) -> Result<(), E> {
    let sign = if self.negative {
      NUMERIC_NEG
    } else {
      NUMERIC_POS
    };
    let mut piece = [0u8; 64];
    piece[0..2].copy_from_slice(&(self.groups.len() as u16).to_be_bytes());
    piece[2..4].copy_from_slice(&self.weight.to_be_bytes());
    piece[4..6].copy_from_slice(&sign.to_be_bytes());
    piece[6..8].copy_from_slice(&self.dscale.to_be_bytes());
    let mut len = 8;
    for group in self.groups {
      if len == piece.len() {
        emit(&piece)?;
        len = 0;
      }
      piece[len..len + 2].copy_from_slice(&group.to_be_bytes());
      len += 2;
    }
    emit(&piece[..len])
  }
}

/// Writes the digits of `value` to the end of `groups`, four digits a group, and returns the index
/// of the first one. Requires `groups` to hold them all.
pub(crate) fn fill_groups<U: UintCore>(value: &U, groups: &mut [u16]) -> usize {
  let mut start = groups.len();
  let (mut rest, mut chunk) = value.div_rem_u64(CHUNK, Token::new());
  loop {
    let top = rest.is_zero(Token::new());
    for _ in 0..4 {
      // The top chunk ends at its first digit, and every other one has four groups.
      if top && chunk == 0 {
        break;
      }
      start -= 1;
      groups[start] = (chunk % NBASE) as u16;
      chunk /= NBASE;
    }
    if top {
      return start;
    }
    (rest, chunk) = rest.div_rem_u64(CHUNK, Token::new());
  }
}

/// Calls `write` with the wire form of `value`, which shows every fraction digit of its type.
#[inline]
pub(crate) fn encode_decimal<I, F, R, T>(
  value: &Decimal<I, F, R>,
  write: impl FnOnce(&PgNumeric<'_>) -> T,
) -> T
where
  R: Storage,
  (I, F): Layout<R>,
{
  encode_with_scale(value, Decimal::<I, F, R>::FRACTION as u16, write)
}

/// Calls `write` with the wire form of `value`, which shows its scale, or every fraction digit that
/// it has if those are more. A scale above that of the wire form is
/// [`PgNumericError::ScaleOverflow`].
#[inline]
pub(crate) fn encode_scaled<I, F, R, T>(
  value: &Scaled<Decimal<I, F, R>>,
  write: impl FnOnce(&PgNumeric<'_>) -> T,
) -> Result<T, PgNumericError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  if value.scale() > NUMERIC_DSCALE_MAX {
    return Err(PgNumericError::ScaleOverflow);
  }
  Ok(encode_with_scale(value.value(), value.scale(), write))
}

fn encode_with_scale<I, F, R, T>(
  value: &Decimal<I, F, R>,
  scale: u16,
  write: impl FnOnce(&PgNumeric<'_>) -> T,
) -> T
where
  R: Storage,
  (I, F): Layout<R>,
{
  let fraction = Decimal::<I, F, R>::FRACTION;
  let (negative, magnitude) = extract_coeff_mag_sign(value.repr.twin(Token::new()));
  let mut groups = [0u16; DECIMAL_GROUPS];
  let start = if fraction.is_multiple_of(4) {
    fill_groups(&magnitude, &mut groups)
  } else {
    // The point stands between two groups, so the last digits, fewer than four, are a group with
    // zeros after them. To scale the value up instead could pass 1024 bits.
    let digits = fraction % 4;
    let (above, last) = b64::div_rem_chunk(&magnitude, 10u64.pow(digits));
    groups[DECIMAL_GROUPS - 1] = last as u16 * 10u16.pow(4 - digits);
    fill_groups(&above, &mut groups[..DECIMAL_GROUPS - 1])
  };
  write(&PgNumeric::new(
    &groups[start..],
    -(fraction.div_ceil(4) as i32),
    scale,
    negative,
  ))
}

/// The place of the first digit of a group that is not zero and counts `10_000^weight`: 0 for the
/// units, 1 for the tens and -1 for the tenths.
const fn highest_place(weight: i32, group: u16) -> i32 {
  4 * weight + group.ilog10() as i32
}

/// The place of the last digit that is not zero, as [`highest_place`] counts places.
const fn lowest_place(weight: i32, group: u16) -> i32 {
  let zeros = if !group.is_multiple_of(10) {
    0
  } else if !group.is_multiple_of(100) {
    1
  } else if !group.is_multiple_of(1000) {
    2
  } else {
    3
  };
  4 * weight + zeros
}

/// A finite value that a server sent, with its wire form checked.
struct Parsed<'a> {
  /// The big-endian groups, most significant first, without a zero one at either end: none for
  /// zero.
  groups: &'a [[u8; 2]],
  /// The power of `10_000` that the first group counts.
  weight: i32,
  dscale: u16,
  negative: bool,
}

impl<'a> Parsed<'a> {
  fn new(raw: &'a [u8]) -> Result<Self, PgNumericError> {
    let (header, payload) = raw
      .split_first_chunk::<8>()
      .ok_or(PgNumericError::InvalidWireFormat)?;
    let field = |index: usize| u16::from_be_bytes([header[index], header[index + 1]]);
    let (len, weight, sign, dscale) = (field(0), field(2) as i16, field(4), field(6));
    let negative = match sign {
      NUMERIC_POS => false,
      NUMERIC_NEG => true,
      // The sign alone makes a special value, as for the server's own reader: the other fields say
      // nothing, and a server writes the scale 32 with an infinity.
      NUMERIC_NAN => return Err(PgNumericError::NotANumber),
      NUMERIC_PINF | NUMERIC_NINF => return Err(PgNumericError::Infinity),
      _ => return Err(PgNumericError::InvalidWireFormat),
    };
    let (groups, odd) = payload.as_chunks::<2>();
    let malformed = |group: &[u8; 2]| u64::from(u16::from_be_bytes(*group)) >= NBASE;
    if groups.len() != usize::from(len)
      || !odd.is_empty()
      || dscale > NUMERIC_DSCALE_MAX
      || groups.iter().any(malformed)
    {
      return Err(PgNumericError::InvalidWireFormat);
    }

    let nonzero = |group: &[u8; 2]| *group != [0, 0];
    let (Some(first), Some(last)) = (
      groups.iter().position(nonzero),
      groups.iter().rposition(nonzero),
    ) else {
      return Ok(Self {
        groups: &[],
        weight: 0,
        dscale,
        negative: false,
      });
    };
    let parsed = Self {
      groups: &groups[first..=last],
      weight: i32::from(weight) - first as i32,
      dscale,
      negative,
    };
    // A scale that hides digits: the server's reader would drop them, and store another value.
    let last = u16::from_be_bytes(groups[last]);
    if lowest_place(parsed.last_weight(), last) < -i32::from(dscale) {
      return Err(PgNumericError::InvalidWireFormat);
    }
    Ok(parsed)
  }

  /// The power of `10_000` that the last group counts. Requires a group.
  const fn last_weight(&self) -> i32 {
    self.weight - (self.groups.len() as i32 - 1)
  }
}

/// Appends to a number the digits of `groups` and then `count` digits of the value `tail`: calls
/// `append(scale, chunk)` for each step, which makes `number * scale + chunk` of the number, and
/// stops where it returns `None`. A step has up to 19 digits, those of four groups and of a tail of
/// up to three. Requires a longer tail to be zeros.
fn append_digits(
  groups: &[[u8; 2]],
  tail: u16,
  mut count: u32,
  mut append: impl FnMut(u64, u64) -> Option<()>,
) -> Option<()> {
  let (mut scale, mut chunk) = (1u64, 0u64);
  for group in groups {
    if scale == CHUNK {
      append(scale, chunk)?;
      (scale, chunk) = (1, 0);
    }
    scale *= NBASE;
    chunk = chunk * NBASE + u64::from(u16::from_be_bytes(*group));
  }
  loop {
    // `10^19` is the largest power of ten in a `u64`.
    let digits = count.min(19 - scale.ilog10());
    let power = 10u64.pow(digits);
    append(scale * power, chunk * power + u64::from(tail))?;
    count -= digits;
    if count == 0 {
      return Some(());
    }
    (scale, chunk) = (1, 0);
  }
}

/// A decimal read from a PostgreSQL binary `NUMERIC` payload.
pub(crate) struct DecodedDecimal<I, F, R> {
  /// The value.
  pub(crate) value: Decimal<I, F, R>,
  /// The display scale of the payload.
  pub(crate) dscale: u16,
  /// `true` if the value is that of the payload, and `false` if it was rounded.
  pub(crate) exact: bool,
}

/// Decodes a PostgreSQL binary `NUMERIC` payload into a decimal, with the display scale of the
/// payload.
///
/// Digits below `10^-F` that are not zero are [`PgNumericError::PrecisionLoss`] without a `mode`,
/// and otherwise the value is rounded once, by `mode`.
pub(crate) fn decode_decimal<I, F, R>(
  raw: &[u8],
  mode: Option<RoundingMode>,
) -> Result<DecodedDecimal<I, F, R>, PgNumericError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let parsed = Parsed::new(raw)?;
  let (integral, fraction) = (Decimal::<I, F, R>::INTEGRAL, Decimal::<I, F, R>::FRACTION);
  let below_zero = parsed.negative && !R::SIGNED;
  if let Some(first) = parsed.groups.first() {
    let place = highest_place(parsed.weight, u16::from_be_bytes(*first));
    let too_large = place >= integral as i32;
    if below_zero && (too_large || mode.is_none()) {
      return Err(PgNumericError::NegativeUnsigned);
    }
    if too_large {
      return Err(PgNumericError::Overflow);
    }
  }

  // The type holds the groups down to the one that counts `10_000^-(F / 4)` whole, and the first
  // `F % 4` digits of the next one. `whole` is negative where the first group is below that one.
  let len = parsed.groups.len() as i32;
  let whole = parsed.weight + 1 + (fraction / 4) as i32;
  let (kept, dropped) = parsed.groups.split_at(whole.clamp(0, len) as usize);
  // The digits after the whole groups and their number, how what is dropped compares with half a
  // unit of the last digit, and whether nothing is dropped.
  let (tail, count, half, exact) = match dropped {
    [] => {
      let zeros = 4 * (whole - len) as u32 + fraction % 4;
      (0, zeros, Ordering::Less, true)
    }
    [split, rest @ ..] if whole >= 0 => {
      let unit = 10u16.pow(4 - fraction % 4);
      let split = u16::from_be_bytes(*split);
      let half = match (split % unit).cmp(&(unit / 2)) {
        // The last group is not zero, so any group after the split one is above the half.
        Ordering::Equal if !rest.is_empty() => Ordering::Greater,
        half => half,
      };
      let exact = split.is_multiple_of(unit) && rest.is_empty();
      (split / unit, fraction % 4, half, exact)
    }
    _ => (0, 0, Ordering::Less, false),
  };
  if !exact && mode.is_none() {
    return Err(PgNumericError::PrecisionLoss);
  }

  // The magnitude is below `10^308`, and one pass goes over the limbs in use.
  let mut magnitude = [0u64; 16];
  let mut used = 0;
  append_digits(kept, tail, count, |scale, chunk| {
    let carry = b64::mul_limb_in_place(&mut magnitude[..used], scale, chunk);
    if carry != 0 {
      magnitude[used] = carry;
      used += 1;
    }
    Some(())
  })
  .ok_or(PgNumericError::Overflow)?;

  let away = mode.is_some_and(|mode| {
    rounding::increments(
      mode,
      parsed.negative,
      exact,
      half,
      magnitude[0] % 2 == 1,
      matches!(mode, RoundingMode::Up05) && b64::div_rem_limb(&magnitude, 5).1 == 0,
    )
  });
  if away {
    magnitude = b64::overflowing_add(&magnitude, &b64::one()).0;
  }
  // What rounds to zero has no sign, so an unsigned type holds it.
  if below_zero && !b64::is_zero(&magnitude) {
    return Err(PgNumericError::NegativeUnsigned);
  }

  let coeff = R::Inline::checked_read_limbs(&magnitude, false, Token::new())
    .filter(|coeff| coeff.within_layout::<(I, F), R>(Token::new()))
    .ok_or(PgNumericError::Overflow)?;
  let coeff = if parsed.negative {
    coeff
      .checked_neg(Token::new())
      .ok_or(PgNumericError::Overflow)?
  } else {
    coeff
  };
  Ok(DecodedDecimal {
    value: Decimal::from_coeff(R::from_twin(coeff, Token::new())),
    dscale: parsed.dscale,
    exact,
  })
}

/// The integer of `parsed`, without its sign, as a value of `bits` bits. Requires a value that is
/// not zero.
fn read_integer<U: UintCore>(parsed: &Parsed<'_>, bits: u32) -> Result<U, PgNumericError> {
  let last_weight = parsed.last_weight();
  if last_weight < 0 {
    return Err(PgNumericError::PrecisionLoss);
  }
  // `10^place` has more than `3 * place` bits: a value far above the range costs no pass.
  let place = highest_place(parsed.weight, u16::from_be_bytes(parsed.groups[0]));
  if 3 * i64::from(place) >= i64::from(bits) {
    return Err(PgNumericError::Overflow);
  }
  let mut value = U::zero(Token::new());
  append_digits(parsed.groups, 0, 4 * last_weight as u32, |scale, chunk| {
    value = value.checked_mul_add_u64(scale, chunk, bits, Token::new())?;
    Some(())
  })
  .ok_or(PgNumericError::Overflow)?;
  Ok(value)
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
  let parsed = Parsed::new(raw)?;
  if parsed.groups.is_empty() {
    if reject_zero {
      return Err(PgNumericError::ZeroForNonZero);
    }
    return Ok(Uint::wrap(R::zero(Token::new())));
  }
  if parsed.negative {
    return Err(PgNumericError::NegativeUnsigned);
  }
  let inline = read_integer::<R::Inline>(&parsed, B::U32)?;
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
  let parsed = Parsed::new(raw)?;
  if parsed.groups.is_empty() {
    if reject_zero {
      return Err(PgNumericError::ZeroForNonZero);
    }
    return Ok(Int::wrap(R::zero(Token::new())));
  }
  let bits = B::U32;
  let inline = if parsed.negative {
    let mag = read_integer::<<R::Inline as IntCore>::Magnitude>(&parsed, bits)?;
    if mag.bit(bits - 1, bits, Token::new())
      && mag.trailing_zeros_bits(bits, Token::new()) != bits - 1
    {
      return Err(PgNumericError::Overflow);
    }
    let (twos, _) = mag.overflowing_neg_bits(bits, Token::new());
    <R::Inline as IntCore>::from_words(|i| twos.word(i, Token::new()), bits, Token::new())
  } else {
    let mag = read_integer::<<R::Inline as IntCore>::Magnitude>(&parsed, bits.saturating_sub(1))?;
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
