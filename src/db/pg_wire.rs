//! The encoder of the integers of every width as PostgreSQL's binary `NUMERIC`.

extern crate alloc;

use self::alloc::vec;

use super::pg_numeric::{PgNumeric, PgNumericError, fill_groups};
use crate::{int::work::WorkBuf, layout::Token, width::UintCore};

/// The groups of the buffer on the stack, 1240 digits.
const STACK_GROUPS: usize = 310;
/// The bits of an integer whose digits the buffer always holds: `2^4119 < 10^1240`.
const STACK_BITS: u32 = 4119;

/// The most groups that a `NUMERIC` has before its point.
const NUMERIC_GROUPS: usize = 32_768;
/// The bits of the largest integer in a `NUMERIC`, `10^131072 - 1`.
const NUMERIC_BITS: u32 = 435_412;

/// Calls `write` with the wire form of `value`, which has `bits` bits, negated if `negative`. An
/// integer above `10^131072 - 1` is [`PgNumericError::Overflow`].
///
/// The bit length of the value chooses the place of its groups before the first division: a buffer
/// on the stack, or, above [`STACK_BITS`], one heap block.
pub(crate) fn encode_integer<U: UintCore, T>(
  value: &U,
  bits: u32,
  negative: bool,
  write: impl FnOnce(&PgNumeric<'_>) -> T,
) -> Result<T, PgNumericError> {
  let len = value
    .highest_one_bits(bits, Token::new())
    .map_or(0, |index| index + 1);
  if len <= STACK_BITS {
    encode_in(value, negative, &mut [0u16; STACK_GROUPS], write)
  } else if len <= NUMERIC_BITS {
    // A group holds more than 13 bits.
    let mut groups = WorkBuf::new(vec![0u16; len as usize / 13 + 1]);
    encode_in(value, negative, &mut groups, write)
  } else {
    Err(PgNumericError::Overflow)
  }
}

/// [`encode_integer`] with the zeroed `groups` as the place of the groups. Requires them to hold
/// every digit of `value`.
fn encode_in<U: UintCore, T>(
  value: &U,
  negative: bool,
  groups: &mut [u16],
  write: impl FnOnce(&PgNumeric<'_>) -> T,
) -> Result<T, PgNumericError> {
  let start = fill_groups(value, groups);
  let groups = &groups[start..];
  if groups.len() > NUMERIC_GROUPS {
    return Err(PgNumericError::Overflow);
  }
  Ok(write(&PgNumeric::new(groups, 0, 0, negative)))
}
