//! Scale-preserving PostgreSQL binary `NUMERIC` codec for fixed-width
//! [`DynamicDecimal`](crate::DynamicDecimal) storages.
//!
//! Uses a fixed 16-word (`1024`-bit) stack magnitude buffer and 78-group base-10000 buffer
//! (`ceil((308 + 3) / 4) = 78`), keeping the codec structurally restricted to [`FixedRow`].

use super::{NUMERIC_DSCALE_MAX, Parsed, append_digits, highest_place};
use crate::{
  DynamicDecimalError, VariableScale,
  db::{
    DbError,
    pg_wire::{PgNumeric, fill_groups},
  },
  decimal::FixedRow,
  int::unsigned::b64,
};

/// Maximum number of base-10000 groups for a 308-digit fixed dynamic decimal when misaligned by up
/// to 3 trailing zero digits (`ceil((308 + 3) / 4) = 78`).
const DECIMAL_GROUPS: usize = 78;

/// Maps a [`DynamicDecimalError`] raised during validated wire construction onto [`DbError`].
#[inline]
const fn map_dynamic_err(err: DynamicDecimalError) -> DbError {
  match err {
    DynamicDecimalError::Negative => DbError::Negative,
    DynamicDecimalError::OutOfRange => DbError::OutOfRange,
    DynamicDecimalError::ScaleOutOfRange => DbError::Scale,
    DynamicDecimalError::Inexact => DbError::Inexact,
    _ => DbError::Malformed,
  }
}

/// Decodes a PostgreSQL binary `NUMERIC` payload into a fixed-width [`VariableScale`] decimal,
/// preserving both the exact coefficient and display scale `dscale` without rounding.
pub(in crate::db) fn decode_dynamic<T>(raw: &[u8]) -> Result<T, DbError>
where
  T: VariableScale + FixedRow,
{
  let parsed = Parsed::new(raw)?;
  let d = i32::from(parsed.dscale);
  if parsed.groups.is_empty() {
    return T::from_words_le(false, &[], d).map_err(map_dynamic_err);
  }
  if parsed.negative && !T::SIGNED {
    return Err(DbError::Negative);
  }

  let first = u16::from_be_bytes(parsed.groups[0]);
  let place = highest_place(parsed.weight, first);
  if place + d + 1 > T::DIGITS as i32 {
    return Err(DbError::OutOfRange);
  }

  let mut mag = [0_u64; 16];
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

  T::from_words_le(parsed.negative, &mag[..used], d).map_err(map_dynamic_err)
}

/// Validates and encodes a fixed-width [`VariableScale`] decimal into a borrowed PostgreSQL binary
/// [`PgNumeric`], handing it to `write` before local stack groups expire.
///
/// Rejects negative scales as [`DbError::Scale`] and scales above `16383` as
/// [`DbError::ScaleTooLarge`], even for zero.
pub(in crate::db) fn with_dynamic_wire<T, R>(
  value: &T,
  write: impl FnOnce(&PgNumeric<'_>) -> R,
) -> Result<R, DbError>
where
  T: VariableScale + FixedRow,
{
  let scale = value.scale();
  if scale < 0 {
    return Err(DbError::Scale);
  }
  if scale > i32::from(NUMERIC_DSCALE_MAX) {
    return Err(DbError::ScaleTooLarge);
  }
  let s = scale as u32;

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
}
