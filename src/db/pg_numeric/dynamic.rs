//! Scale-preserving PostgreSQL binary `NUMERIC` codec and MySQL `DECIMAL` bounds check for
//! [`DynamicDecimal`](crate::DynamicDecimal) and `GrowableDecimal`.
//!
//! Fixed-width storages (`<= 308` digits) use stack-only buffers (`[u64; 16]` and 78 base-10000
//! groups). A growable decimal of more than 308 digits is read into the block that it keeps, after
//! the digits and the groups are checked against `T::DIGITS`. One of more than sixteen words is
//! written by way of two guarded buffers.

#[cfg(any(feature = "std", feature = "alloc"))]
extern crate alloc;

#[cfg(any(
  feature = "diesel-postgres",
  feature = "postgres-types",
  feature = "sqlx-postgres"
))]
use super::NUMERIC_DSCALE_MAX;
#[cfg(all(
  any(feature = "std", feature = "alloc"),
  any(
    feature = "diesel-postgres",
    feature = "postgres-types",
    feature = "sqlx-postgres"
  )
))]
use super::{CHUNK, NBASE};
use super::{Parsed, append_digits, highest_place};
#[cfg(all(
  any(feature = "std", feature = "alloc"),
  any(
    feature = "diesel-postgres",
    feature = "postgres-types",
    feature = "sqlx-postgres"
  )
))]
use crate::db::pg_wire::NUMERIC_GROUPS;
#[cfg(any(
  feature = "diesel-postgres",
  feature = "postgres-types",
  feature = "sqlx-postgres"
))]
use crate::db::pg_wire::{PgNumeric, fill_groups};
use crate::{DynamicDecimalError, VariableScale, db::DbError, int::unsigned::b64};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::{Growable, int::work::WorkBuf, layout::Token};

/// Maximum number of fixed-width decimal digits (`u1024` holds 308).
pub(in crate::db) const MAX_FIXED_DIGITS: u32 = 308;

/// The most base-10000 groups of sixteen words, which hold at most 309 digits: up to three of them
/// stand in a group of their own (`1 + ceil(308 / 4) = 78`).
#[cfg(any(
  feature = "diesel-postgres",
  feature = "postgres-types",
  feature = "sqlx-postgres"
))]
const DECIMAL_GROUPS: usize = 78;

/// Maximum number of digits before the decimal point accepted by PostgreSQL `NUMERIC`.
#[cfg(all(
  any(feature = "std", feature = "alloc"),
  any(
    feature = "diesel-postgres",
    feature = "postgres-types",
    feature = "sqlx-postgres"
  )
))]
const PG_MAX_INT_DIGITS: u32 = 131_072;

/// Maps a [`DynamicDecimalError`] raised during validated wire construction onto [`DbError`].
#[inline]
pub(in crate::db) const fn map_dynamic_err(err: DynamicDecimalError) -> DbError {
  match err {
    DynamicDecimalError::Negative => DbError::Negative,
    DynamicDecimalError::OutOfRange | DynamicDecimalError::LimitExceeded => DbError::OutOfRange,
    DynamicDecimalError::ScaleOutOfRange => DbError::Scale,
    DynamicDecimalError::Inexact => DbError::Inexact,
    _ => DbError::Malformed,
  }
}

/// Maps a [`DynamicDecimalError`] raised while parsing text from a database driver onto
/// [`DbError`], distinguishing `NaN` from `Infinity`.
#[inline]
pub(in crate::db) fn map_dynamic_text_err(err: DynamicDecimalError, text: &str) -> DbError {
  match err {
    DynamicDecimalError::NotFinite => {
      let name = text.strip_prefix(['+', '-']).unwrap_or(text);
      if name.starts_with(['i', 'I']) {
        DbError::Infinity
      } else {
        DbError::NotANumber
      }
    }
    other => map_dynamic_err(other),
  }
}

/// Decodes a PostgreSQL binary `NUMERIC` payload into any [`VariableScale`] decimal (fixed-width
/// or `Growable`), preserving both the exact coefficient and display scale `dscale` without
/// rounding.
///
/// Checks group count and total digit count against `T::DIGITS` before allocating any buffer.
pub(in crate::db) fn decode_dynamic<T>(raw: &[u8]) -> Result<T, DbError>
where
  T: VariableScale,
{
  let parsed = Parsed::new(raw)?;
  let d = i32::from(parsed.dscale);
  if parsed.groups.is_empty() {
    return T::from_le_words(&[], false, d).map_err(map_dynamic_err);
  }
  if parsed.negative && !T::SIGNED {
    return Err(DbError::Negative);
  }

  // Check group count against `T::DIGITS` before touching any heap allocation.
  let max_groups = (T::DIGITS as usize).div_ceil(4) + 1;
  if parsed.groups.len() > max_groups {
    return Err(DbError::OutOfRange);
  }

  let first = u16::from_be_bytes(parsed.groups[0]);
  let place = highest_place(parsed.weight, first);
  let total_digits = i64::from(place) + i64::from(d) + 1;
  if total_digits > i64::from(T::DIGITS) {
    return Err(DbError::OutOfRange);
  }

  if total_digits <= i64::from(MAX_FIXED_DIGITS) {
    let mut mag = [0_u64; 16];
    let used = decode_magnitude(&parsed, d, &mut mag)?;
    T::from_le_words(&mag[..used], parsed.negative, d).map_err(map_dynamic_err)
  } else {
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      // 3322/1000 bounds log2(10) from above. The value keeps this block.
      let words = (total_digits as u64 * 3322).div_ceil(64_000) as usize;
      let mut mag = WorkBuf::new(alloc::vec![0_u64; words]);
      let used = decode_magnitude(&parsed, d, &mut mag)?;
      let coefficient = Growable::from_parts_raw(parsed.negative, used, mag);
      T::from_growable(coefficient, d, Token::new()).map_err(map_dynamic_err)
    }
    #[cfg(not(any(feature = "std", feature = "alloc")))]
    {
      Err(DbError::OutOfRange)
    }
  }
}

/// Decodes the magnitude of `parsed` at display scale `d` into little-endian words in `mag`,
/// returning how many words are used.
fn decode_magnitude(parsed: &Parsed<'_>, d: i32, mag: &mut [u64]) -> Result<usize, DbError> {
  let mut used = 0_usize;
  let append = |scale: u64, chunk: u64| -> Option<()> {
    let carry = b64::mul_limb_in_place(&mut mag[..used], scale, chunk);
    if carry != 0 {
      if used == mag.len() {
        return None;
      }
      mag[used] = carry;
      used += 1;
    }
    Some(())
  };

  let k = 4 * parsed.last_weight() + d;
  if k >= 0 {
    let zeros = u32::try_from(k).map_err(|_| DbError::OutOfRange)?;
    append_digits(parsed.groups, 0, zeros, append).ok_or(DbError::OutOfRange)?;
  } else {
    let drop = u32::try_from(-k).map_err(|_| DbError::Malformed)?;
    if drop > 3 {
      return Err(DbError::Malformed);
    }
    let (last_bytes, prefix) = parsed.groups.split_last().ok_or(DbError::Malformed)?;
    let last = u16::from_be_bytes(*last_bytes);
    let divisor = 10_u16.pow(drop);
    if !last.is_multiple_of(divisor) {
      return Err(DbError::Malformed);
    }
    let tail = last / divisor;
    let count = 4 - drop;
    append_digits(prefix, tail, count, append).ok_or(DbError::OutOfRange)?;
  }

  Ok(used)
}

/// Validates and encodes any [`VariableScale`] decimal (fixed-width or `Growable`) into a borrowed
/// PostgreSQL binary [`PgNumeric`], handing it to `write` before temporary buffers expire.
///
/// Rejects negative scales as [`DbError::Scale`], scales above `16383` as
/// [`DbError::ScaleTooLarge`], and more than `131,072` digits before the decimal point as
/// [`DbError::OutOfRange`], before anything is written.
#[cfg(any(
  feature = "diesel-postgres",
  feature = "postgres-types",
  feature = "sqlx-postgres"
))]
pub(in crate::db) fn with_dynamic_wire<T, R>(
  value: &T,
  write: impl FnOnce(&PgNumeric<'_>) -> R,
) -> Result<R, DbError>
where
  T: VariableScale,
{
  let scale = value.scale();
  if scale < 0 {
    return Err(DbError::Scale);
  }
  if scale > i32::from(NUMERIC_DSCALE_MAX) {
    return Err(DbError::ScaleTooLarge);
  }
  let s = scale as u32;

  if value.is_zero() {
    let numeric = PgNumeric::new(&[], 0, scale as u16, false);
    return Ok(write(&numeric));
  }

  // Counting the digits of a growable coefficient can take a power of ten as long as it.
  // 3322/1000 bounds log2(10) from above: no value that fits has more words.
  #[cfg(any(feature = "std", feature = "alloc"))]
  if value.magnitude_len() > ((PG_MAX_INT_DIGITS + s) * 3322).div_ceil(64_000) as usize {
    return Err(DbError::OutOfRange);
  }

  // Sixteen words hold at most 309 digits, which fit the groups wherever the point falls.
  if value.magnitude_len() <= 16 {
    let mut mag = [0_u64; 16];
    value
      .copy_magnitude_to(&mut mag)
      .map_err(|_| DbError::OutOfRange)?;
    let negative = value.is_negative();

    let mut groups = [0_u16; DECIMAL_GROUPS];
    let start = if s.is_multiple_of(4) {
      fill_groups(&mag, &mut groups)
    } else {
      let r = s % 4;
      let (above, rem) = b64::div_rem_chunk(&mag, 10_u64.pow(r));
      groups[DECIMAL_GROUPS - 1] = rem as u16 * 10_u16.pow(4 - r);
      fill_groups(&above, &mut groups[..DECIMAL_GROUPS - 1])
    };

    let last_weight = -(s.div_ceil(4) as i32);
    let numeric = PgNumeric::new(&groups[start..], last_weight, scale as u16, negative);
    Ok(write(&numeric))
  } else {
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      with_dynamic_growable_wire(value, s, write)
    }
    #[cfg(not(any(feature = "std", feature = "alloc")))]
    {
      Err(DbError::OutOfRange)
    }
  }
}

/// Heap-backed PostgreSQL binary `NUMERIC` encoder for `Growable` values of more than sixteen
/// words.
#[cfg(all(
  any(feature = "std", feature = "alloc"),
  any(
    feature = "diesel-postgres",
    feature = "postgres-types",
    feature = "sqlx-postgres"
  )
))]
fn with_dynamic_growable_wire<T, R>(
  value: &T,
  s: u32,
  write: impl FnOnce(&PgNumeric<'_>) -> R,
) -> Result<R, DbError>
where
  T: VariableScale,
{
  let n_words = value.magnitude_len();
  let mut mag = WorkBuf::new(alloc::vec![0_u64; n_words]);
  let mut len = value
    .copy_magnitude_to(&mut mag)
    .map_err(|_| DbError::OutOfRange)?;

  // A word has fewer than twenty digits, so this leaves room for a group at each end that is not
  // full.
  let groups_cap = 5 * n_words;
  let mut groups = WorkBuf::new(alloc::vec![0_u16; groups_cap]);
  let mut end = groups_cap;

  if !s.is_multiple_of(4) {
    let r = s % 4;
    let (new_len, rem) = b64::div_rem_chunk_assign(&mut mag, len, 10_u64.pow(r));
    len = new_len;
    end -= 1;
    groups[end] = rem as u16 * 10_u16.pow(4 - r);
  }

  while len > 0 {
    let (new_len, mut chunk) = b64::div_rem_chunk_assign(&mut mag, len, CHUNK);
    len = new_len;
    let top = len == 0;
    for _ in 0..4 {
      if top && chunk == 0 {
        break;
      }
      end -= 1;
      groups[end] = (chunk % NBASE) as u16;
      chunk /= NBASE;
    }
  }

  let fraction_groups = s.div_ceil(4);
  // The header holds the weight of the first group in sixteen bits.
  if (groups_cap - end).saturating_sub(fraction_groups as usize) > NUMERIC_GROUPS {
    return Err(DbError::OutOfRange);
  }
  let last_weight = -(fraction_groups as i32);
  let numeric = PgNumeric::new(&groups[end..], last_weight, s as u16, value.is_negative());
  Ok(write(&numeric))
}

/// Checks that `value` fits a MySQL `DECIMAL` column: scale in `0..=30` and at most 65 coefficient
/// digits.
#[cfg(any(
  feature = "diesel-mariadb",
  feature = "diesel-mysql",
  feature = "sqlx-mysql"
))]
pub(in crate::db) fn check_mysql_dynamic<T: VariableScale>(value: &T) -> Result<(), DbError> {
  let scale = value.scale();
  if scale < 0 {
    return Err(DbError::Scale);
  }
  if scale > 30 {
    return Err(DbError::ScaleTooLarge);
  }
  // 65 digits take at most four words; the digits of a longer coefficient are not counted.
  if value.magnitude_len() > 4 || value.coefficient_digits() > 65 {
    return Err(DbError::OutOfRange);
  }
  Ok(())
}
