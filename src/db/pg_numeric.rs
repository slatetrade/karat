//! PostgreSQL's binary `NUMERIC`.
//!
//! The wire form of a value is a header of four big-endian fields of 16 bits, the number of its
//! groups, its weight, its sign and its display scale, and then the groups, most significant first:
//! big-endian integers of 16 bits, each of four decimal digits, `0..=9999`. The first group counts
//! `10_000^weight`, and each later one the next lower power. The display scale is the number of
//! fraction digits that the value shows.
//!
//! This is the reader, for every driver: [`Number`](super::number::Number) has a `NUMERIC` among
//! its kinds. The writer is in `pg_wire`, for the drivers of PostgreSQL. The reader takes no heap
//! block but for a growable decimal of more than 308 digits: any other decimal and its groups fit
//! buffers on the stack.

use core::cmp::Ordering;

pub(super) mod dynamic;

use super::DbError;
use crate::{
  Decimal, Int, IntRepr, Layout, RoundingMode, Storage, Uint, UintRepr,
  int::unsigned::b64,
  layout::{InlineCore, Token},
  rounding,
  width::{FitsBits, IntCore, UintCore},
};

/// The sign of a value that is not negative.
pub(super) const NUMERIC_POS: u16 = 0x0000;
/// The sign of a negative value.
pub(super) const NUMERIC_NEG: u16 = 0x4000;
/// The sign of `NaN`.
const NUMERIC_NAN: u16 = 0xC000;
/// The sign of `Infinity`.
const NUMERIC_PINF: u16 = 0xD000;
/// The sign of `-Infinity`.
const NUMERIC_NINF: u16 = 0xF000;
/// The largest display scale, `NUMERIC_DSCALE_MASK` of the server.
pub(super) const NUMERIC_DSCALE_MAX: u16 = 0x3FFF;

/// The base of the groups.
pub(super) const NBASE: u64 = 10_000;
/// `NBASE^4`: the codec reads and writes four groups with one pass over the limbs of a value.
pub(super) const CHUNK: u64 = NBASE.pow(4);

/// The place of the first digit of a group that is not zero and counts `10_000^weight`: 0 for the
/// units, 1 for the tens and -1 for the tenths.
const fn highest_place(weight: i32, group: u16) -> i32 {
  4 * weight + group.ilog10() as i32
}

/// The place of the last digit that is not zero, as [`highest_place`] counts places.
pub(super) const fn lowest_place(weight: i32, group: u16) -> i32 {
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
  fn new(raw: &'a [u8]) -> Result<Self, DbError> {
    let (header, payload) = raw.split_first_chunk::<8>().ok_or(DbError::Malformed)?;
    let field = |index: usize| u16::from_be_bytes([header[index], header[index + 1]]);
    let (len, weight, sign, dscale) = (field(0), field(2) as i16, field(4), field(6));
    let negative = match sign {
      NUMERIC_POS => false,
      NUMERIC_NEG => true,
      // The sign alone makes a special value, as for the server's own reader: the other fields say
      // nothing, and a server writes the scale 32 with an infinity.
      NUMERIC_NAN => return Err(DbError::NotANumber),
      NUMERIC_PINF | NUMERIC_NINF => return Err(DbError::Infinity),
      _ => return Err(DbError::Malformed),
    };
    let (groups, odd) = payload.as_chunks::<2>();
    let malformed = |group: &[u8; 2]| u64::from(u16::from_be_bytes(*group)) >= NBASE;
    if groups.len() != usize::from(len)
      || !odd.is_empty()
      || dscale > NUMERIC_DSCALE_MAX
      || groups.iter().any(malformed)
    {
      return Err(DbError::Malformed);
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
      return Err(DbError::Malformed);
    }
    Ok(parsed)
  }

  /// The power of `10_000` that the last group counts. Requires a group.
  const fn last_weight(&self) -> i32 {
    self.weight - (self.groups.len() as i32 - 1)
  }
}

/// Whether `raw` shows a scale: a number of fraction digits that is not zero, whatever the digits.
pub(crate) fn has_scale(raw: &[u8]) -> Result<bool, DbError> {
  Ok(Parsed::new(raw)?.dscale != 0)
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
/// Digits below `10^-F` that are not zero are [`DbError::Inexact`] without a `mode`,
/// and otherwise the value is rounded once, by `mode`.
pub(crate) fn decode_decimal<I, F, R>(
  raw: &[u8],
  mode: Option<RoundingMode>,
) -> Result<DecodedDecimal<I, F, R>, DbError>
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
      return Err(DbError::Negative);
    }
    if too_large {
      return Err(DbError::OutOfRange);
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
    return Err(DbError::Inexact);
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
  .ok_or(DbError::OutOfRange)?;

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
    return Err(DbError::Negative);
  }

  let coeff = R::Inline::checked_read_limbs(&magnitude, false, Token::new())
    .filter(|coeff| coeff.within_layout::<(I, F), R>(Token::new()))
    .ok_or(DbError::OutOfRange)?;
  let coeff = if parsed.negative {
    coeff.checked_neg(Token::new()).ok_or(DbError::OutOfRange)?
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
fn read_integer<U: UintCore>(parsed: &Parsed<'_>, bits: u32) -> Result<U, DbError> {
  let last_weight = parsed.last_weight();
  if last_weight < 0 {
    return Err(DbError::Inexact);
  }
  // `10^place` has more than `3 * place` bits: a value far above the range costs no pass.
  let place = highest_place(parsed.weight, u16::from_be_bytes(parsed.groups[0]));
  if 3 * i64::from(place) >= i64::from(bits) {
    return Err(DbError::OutOfRange);
  }
  // Seed with one to four groups. Every subsequent complete step
  // multiplies by the same constant, including implicit zero groups.
  let first = 1 + (parsed.groups.len() - 1) % 4;
  let (head, rest) = parsed.groups.split_at(first);
  let seed = head
    .iter()
    .fold(0u64, |v, &g| v * NBASE + u64::from(u16::from_be_bytes(g)));
  if u64::BITS - seed.leading_zeros() > bits {
    return Err(DbError::OutOfRange);
  }
  let (blocks, tail) = rest.as_chunks::<4>();
  debug_assert!(tail.is_empty());
  let chunks = blocks.iter().map(|&group| {
    let [a, b, c, d] = group.map(|x| u64::from(u16::from_be_bytes(x)));
    (a * NBASE + b) * (NBASE * NBASE) + (c * NBASE + d)
  });
  let zeros = last_weight as u32;
  if const { size_of::<U>() > 64 } {
    // Beyond eight words multiplying the full storage for every block
    // costs more than tracking the live prefix of the result.
    let full = chunks
      .chain(core::iter::repeat_n(0, (zeros / 4) as usize))
      .map(|chunk| (CHUNK, chunk));
    let last = (!zeros.is_multiple_of(4)).then(|| (NBASE.pow(zeros % 4), 0));
    return U::checked_from_chunks(seed, full.chain(last), bits, Token::new())
      .ok_or(DbError::OutOfRange);
  }
  let mut value = U::from_words(|i| if i == 0 { seed } else { 0 }, bits, Token::new());
  for chunk in chunks {
    value = value
      .checked_mul_add_u64(CHUNK, chunk, bits, Token::new())
      .ok_or(DbError::OutOfRange)?;
  }
  for _ in 0..zeros / 4 {
    value = value
      .checked_mul_add_u64(CHUNK, 0, bits, Token::new())
      .ok_or(DbError::OutOfRange)?;
  }
  if !zeros.is_multiple_of(4) {
    let power = NBASE.pow(zeros % 4);
    value = value
      .checked_mul_add_u64(power, 0, bits, Token::new())
      .ok_or(DbError::OutOfRange)?;
  }
  Ok(value)
}

/// Decodes a PostgreSQL binary `NUMERIC` payload into [`Uint<B, R>`], rejecting negative values,
/// non-zero fractional digits, overflow, and (when `reject_zero` is `true`) zero.
pub(crate) fn decode_uint_numeric<B, R>(
  raw: &[u8],
  reject_zero: bool,
) -> Result<Uint<B, R>, DbError>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  let parsed = Parsed::new(raw)?;
  if parsed.groups.is_empty() {
    if reject_zero {
      return Err(DbError::Zero);
    }
    return Ok(Uint::wrap(R::zero(Token::new())));
  }
  if parsed.negative {
    return Err(DbError::Negative);
  }
  let inline = read_integer::<R::Inline>(&parsed, B::U32)?;
  Ok(Uint::wrap(R::from_inline(&inline, Token::new())))
}

/// Decodes a PostgreSQL binary `NUMERIC` payload into [`Int<B, R>`], rejecting non-zero fractional
/// digits, overflow, and (when `reject_zero` is `true`) zero.
pub(crate) fn decode_int_numeric<B, R>(raw: &[u8], reject_zero: bool) -> Result<Int<B, R>, DbError>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  let parsed = Parsed::new(raw)?;
  if parsed.groups.is_empty() {
    if reject_zero {
      return Err(DbError::Zero);
    }
    return Ok(Int::wrap(R::zero(Token::new())));
  }
  let bits = B::U32;
  let repr = if parsed.negative {
    let mag = read_integer::<<R::Inline as IntCore>::Magnitude>(&parsed, bits)?;
    if mag.bit(bits - 1, bits, Token::new())
      && mag.trailing_zeros_bits(bits, Token::new()) != bits - 1
    {
      return Err(DbError::OutOfRange);
    }
    let (twos, _) = mag.overflowing_neg_bits(bits, Token::new());
    R::from_words(|i| twos.word(i, Token::new()), bits, Token::new())
  } else {
    let mag = read_integer::<<R::Inline as IntCore>::Magnitude>(&parsed, bits.saturating_sub(1))?;
    R::from_words(|i| mag.word(i, Token::new()), bits, Token::new())
  };

  Ok(Int::wrap(repr))
}
