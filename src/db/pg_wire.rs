//! The writer of PostgreSQL's binary `NUMERIC`, whose wire form `pg_numeric` describes: decimals,
//! and integers of every width.
//!
//! A decimal and its groups fit buffers on the stack, and an integer of many digits takes one heap
//! block for its groups.

extern crate alloc;

use self::alloc::vec;

#[cfg(any(feature = "postgres-types", feature = "sqlx-postgres"))]
use super::number::Number;
use super::{
  DbError,
  pg_numeric::{CHUNK, NBASE, NUMERIC_DSCALE_MAX, NUMERIC_NEG, NUMERIC_POS, lowest_place},
};
use crate::{
  Decimal, Layout, Scaled, Storage,
  decimal::extract_coeff_mag_sign,
  int::{unsigned::b64, work::WorkBuf},
  layout::Token,
  width::{IntCore, UintCore},
};

/// At 4119 bits the final 1240 digits need at most 310 groups,
/// while the initial binary magnitude needs 317 slots.
const STACK_BITS: u32 = 4119;
const SLOT_BITS: u32 = 13;
const SLOT_MASK: u16 = (1 << SLOT_BITS) - 1;
const STACK_SLOTS: usize = STACK_BITS.div_ceil(SLOT_BITS) as usize;

/// The most groups that a `NUMERIC` has before its point.
const NUMERIC_GROUPS: usize = 32_768;
/// The bits of the largest integer in a `NUMERIC`, `10^131072 - 1`.
const NUMERIC_BITS: u32 = 435_412;

/// The most groups of a decimal, whose 308 digits can start and end in a group that they do not
/// fill.
const DECIMAL_GROUPS: usize = 78;

/// A finite value in the parts of its wire form.
pub(crate) struct PgNumeric<'a> {
  /// The groups, most significant first, without a zero one at either end: none for zero.
  groups: &'a [u16],
  weight: i16,
  dscale: u16,
  negative: bool,
}

impl<'a> PgNumeric<'a> {
  /// Count the whole place span before removing trailing zeros.
  /// At 435412 bits both a legal and an excessive count are possible.
  pub(super) fn integer(groups: &'a [u16], negative: bool) -> Result<Self, DbError> {
    if groups.len() > NUMERIC_GROUPS {
      return Err(DbError::OutOfRange);
    }
    Ok(Self::new(groups, 0, 0, negative))
  }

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
  #[cfg(any(feature = "postgres-types", feature = "sqlx-postgres"))]
  pub(crate) const fn wire_len(&self) -> usize {
    8 + 2 * self.groups.len()
  }

  /// Hands the wire form to `emit`, in pieces of at most 64 bytes.
  #[cfg(any(feature = "postgres-types", feature = "sqlx-postgres"))]
  #[inline]
  pub(crate) fn write_wire(&self, mut emit: impl FnMut(&[u8])) {
    let Ok(()) = self.try_write_wire::<core::convert::Infallible>(|piece| {
      emit(piece);
      Ok(())
    });
  }

  /// Hands the wire form to `emit`, in pieces of at most 64 bytes, up to its first error.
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
/// [`DbError::ScaleTooLarge`].
#[inline]
pub(crate) fn encode_scaled<I, F, R, T>(
  value: &Scaled<Decimal<I, F, R>>,
  write: impl FnOnce(&PgNumeric<'_>) -> T,
) -> Result<T, DbError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  if value.scale() > NUMERIC_DSCALE_MAX {
    return Err(DbError::ScaleTooLarge);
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

/// Through 1024 storage bits the fixed quotient is small and a 78-group
/// buffer holds every integer. Both integer encoders borrow inline storage.
#[inline]
pub(crate) fn encode_integer<U: UintCore, T>(
  value: &U,
  bits: u32,
  write: impl FnOnce(&PgNumeric<'_>) -> T,
) -> Result<T, DbError> {
  if const { size_of::<U>() <= 128 } {
    return Ok(encode_small(value, false, write));
  }
  let len = bits - value.leading_zeros_bits(bits, Token::new());
  encode_words(len, false, |i| value.word(i, Token::new()), write)
}

/// In a negative value the carry of complement plus one stops at
/// the first nonzero word. Words above that one need only inversion.
#[inline]
pub(crate) fn encode_signed<I: IntCore<Magnitude: UintCore>, T>(
  value: &I,
  bits: u32,
  write: impl FnOnce(&PgNumeric<'_>) -> T,
) -> Result<T, DbError> {
  let negative = value.is_negative(Token::new());
  if const { size_of::<I>() <= 128 } {
    return Ok(encode_small(
      &value.unsigned_abs(Token::new()),
      negative,
      write,
    ));
  }
  if !negative {
    let len = bits - value.leading_zeros_bits(bits, Token::new());
    return encode_words(len, false, |i| value.word(i, Token::new()), write);
  }
  let first = (value.trailing_zeros_bits(bits, Token::new()) / 64) as usize;
  let word = |i| {
    let raw = value.word(i, Token::new());
    if i <= first { raw.wrapping_neg() } else { !raw }
  };
  let mut last = (bits.div_ceil(64) - 1) as usize;
  while last > first && word(last) == 0 {
    last -= 1;
  }
  let len = last as u32 * 64 + (64 - word(last).leading_zeros());
  encode_words(len, true, word, write)
}

#[inline]
fn encode_small<U: UintCore, T>(
  value: &U,
  negative: bool,
  write: impl FnOnce(&PgNumeric<'_>) -> T,
) -> T {
  let mut groups = [0u16; 78];
  let start = fill_groups(value, &mut groups);
  write(&PgNumeric::new(&groups[start..], 0, 0, negative))
}

fn encode_words<T>(
  len: u32,
  negative: bool,
  word: impl Fn(usize) -> u64,
  write: impl FnOnce(&PgNumeric<'_>) -> T,
) -> Result<T, DbError> {
  if len > NUMERIC_BITS {
    return Err(DbError::OutOfRange);
  }
  if len <= 64 {
    return Ok(encode_small(&word(0), negative, write));
  }
  let slots = len.div_ceil(SLOT_BITS) as usize;
  let run = |storage: &mut [u16]| {
    let groups = &mut storage[..slots];
    pack(groups, word);
    let start = convert_groups(groups);
    Ok(write(&PgNumeric::integer(&groups[start..], negative)?))
  };
  if len <= STACK_BITS {
    run(&mut [0; STACK_SLOTS])
  } else {
    let mut storage = WorkBuf::new(vec![0; slots]);
    run(&mut storage)
  }
}

/// Pack a zero-extended magnitude low end first. Before a refill at
/// most 12 bits remain, so adding a word always fits the reservoir.
fn pack(slots: &mut [u16], word: impl Fn(usize) -> u64) {
  let mut reservoir = 0u128;
  let mut live = 0;
  let mut i = 0;
  for slot in slots {
    if live < SLOT_BITS {
      reservoir |= u128::from(word(i)) << live;
      live += 64;
      i += 1;
    }
    *slot = reservoir as u16 & SLOT_MASK;
    reservoir >>= SLOT_BITS;
    live -= SLOT_BITS;
  }
}

/// Divide four base-8192 slots at a time by 10^16. A leading partial
/// block has at most 39 bits, so it starts the remainder. Each further
/// window is below 10^16 * 2^52. Its normalized high word is below D
/// and its quotient fits in the same four slots.
fn take_four(slots: &mut [u16]) -> u64 {
  const SHIFT: u32 = CHUNK.leading_zeros();
  const D: u64 = CHUNK << SHIFT;
  const V: u64 = b64::reciprocal(D);

  let (blocks, high) = slots.as_chunks_mut::<4>();
  let mut rem = 0u64;
  for &slot in high.iter().rev() {
    rem = (rem << SLOT_BITS) | u64::from(slot);
  }
  for block in blocks.iter_mut().rev() {
    let [a, b, c, d] = (*block).map(u64::from);
    let part = a | (b << 13) | (c << 26) | (d << 39);
    let window = ((u128::from(rem) << 52) | u128::from(part)) << SHIFT;
    let (q, r) = b64::div_2by1((window >> 64) as u64, window as u64, D, V);
    *block = [
      q as u16 & SLOT_MASK,
      (q >> 13) as u16 & SLOT_MASK,
      (q >> 26) as u16 & SLOT_MASK,
      (q >> 39) as u16,
    ];
    rem = r >> SHIFT;
  }
  rem
}

/// Replace the packed magnitude with the suffix of big-endian groups.
/// Since 10^16 > 2^52, a step frees at least four slots or ends the
/// conversion. The last remainder needs at most as many groups as the
/// remaining magnitude had slots, since 10000 > 8192.
fn convert_groups(storage: &mut [u16]) -> usize {
  let mut used = storage.len();
  let mut start = used;
  while used != 0 {
    let mut chunk = take_four(&mut storage[..used]);
    used = used.saturating_sub(4);
    while used != 0 && storage[used - 1] == 0 {
      used -= 1;
    }
    for _ in 0..4 {
      if used == 0 && chunk == 0 {
        break;
      }
      start -= 1;
      debug_assert!(start >= used);
      storage[start] = (chunk % NBASE) as u16;
      chunk /= NBASE;
    }
  }
  start
}

/// The number in `raw`, in PostgreSQL's binary format for the built-in type `oid`: exact
/// big-endian bytes for fixed-width integers and floats, or [`DbError::Malformed`] for any other
/// length.
#[cfg(any(feature = "postgres-types", feature = "sqlx-postgres"))]
pub(crate) fn binary_number(oid: u32, raw: &[u8]) -> Result<Number<'_>, DbError> {
  Ok(match oid {
    21 => i64::from(i16::from_be_bytes(all_of(raw)?)).into(),
    23 => i64::from(i32::from_be_bytes(all_of(raw)?)).into(),
    20 => i64::from_be_bytes(all_of(raw)?).into(),
    700 => f32::from_be_bytes(all_of(raw)?).into(),
    701 => f64::from_be_bytes(all_of(raw)?).into(),
    1700 => Number::Numeric(raw),
    _ => return Err(DbError::UnexpectedType),
  })
}

/// `raw` as an array, or the error of a value with more or fewer bytes than its type has.
#[cfg(any(feature = "postgres-types", feature = "sqlx-postgres"))]
fn all_of<const N: usize>(raw: &[u8]) -> Result<[u8; N], DbError> {
  raw.try_into().map_err(|_| DbError::Malformed)
}

#[cfg(all(
  test,
  not(any(karat_test_integers, karat_test_floats)),
  any(feature = "postgres-types", feature = "sqlx-postgres")
))]
mod tests {
  use super::{DbError, Number, binary_number};

  #[test]
  fn binary_numbers_require_exact_wire_lengths() {
    let zeros = [0u8; 16];
    let cases: [(u32, usize); 5] = [
      (21, 2),  // INT2
      (23, 4),  // INT4
      (20, 8),  // INT8
      (700, 4), // FLOAT4
      (701, 8), // FLOAT8
    ];
    for (oid, len) in cases {
      for bad_len in [0, len - 1, len + 1, 2 * len] {
        assert_eq!(
          binary_number(oid, &zeros[..bad_len]).err(),
          Some(DbError::Malformed),
          "oid {oid}, len {bad_len}"
        );
      }
    }

    assert!(matches!(
      binary_number(21, &(-1234_i16).to_be_bytes()),
      Ok(Number::Int(-1234))
    ));
    assert!(matches!(
      binary_number(23, &(-123_456_i32).to_be_bytes()),
      Ok(Number::Int(-123_456))
    ));
    assert!(matches!(
      binary_number(20, &(-1_234_567_890_123_i64).to_be_bytes()),
      Ok(Number::Int(-1_234_567_890_123))
    ));
    assert!(matches!(
      binary_number(700, &1.5_f32.to_be_bytes()),
      Ok(Number::Real(v)) if v.to_bits() == 1.5_f32.to_bits()
    ));
    assert!(matches!(
      binary_number(701, &(-2.5_f64).to_be_bytes()),
      Ok(Number::Double(v)) if v.to_bits() == (-2.5_f64).to_bits()
    ));
    assert!(matches!(
      binary_number(1700, &[1, 2]),
      Ok(Number::Numeric(bytes)) if bytes == [1, 2]
    ));
    assert_eq!(binary_number(25, &[]).err(), Some(DbError::UnexpectedType));
  }
}
