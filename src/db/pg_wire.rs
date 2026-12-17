//! Shared PostgreSQL binary `NUMERIC` encoder helper for wide (`> 4096`-bit) integers.

extern crate alloc;

use self::alloc::vec::Vec;

use super::pg_numeric::{
  CHUNK4, INT_MAX_GROUPS, NBASE, NUMERIC_NEG, NUMERIC_POS, PgNumericBuf, PgNumericError,
};
use crate::{layout::Token, width::UintCore};

/// Encodes an arbitrary unsigned integer magnitude with sign `negative` and `dscale = 0` into a
/// fallible byte sink, using the zero-allocation stack codec up to 4096 bits and falling back to a
/// `Vec` only when a wider integer exceeds [`INT_MAX_GROUPS`] significant base-`10_000` groups.
#[inline]
pub(crate) fn encode_uint_numeric_with<U, E>(
  value: &U,
  negative: bool,
  mut emit: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<Result<(), E>, PgNumericError>
where
  U: UintCore,
{
  if let Some(buf) = PgNumericBuf::<INT_MAX_GROUPS>::encode_uint_core(value, negative) {
    Ok(buf.try_write_wire(emit))
  } else {
    encode_uint_wide_with(value, negative, &mut emit)
  }
}

/// Heap-backed fallback for encoding unsigned magnitudes with more than [`INT_MAX_GROUPS`]
/// base-`10_000` digit groups (reachable only for widths above 4096 bits).
#[cold]
fn encode_uint_wide_with<U, E>(
  value: &U,
  negative: bool,
  emit: &mut impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<Result<(), E>, PgNumericError>
where
  U: UintCore,
{
  let mut digits = Vec::new();
  let mut total_groups: usize = 0;
  let mut seen_nonzero = false;

  let mut push = |g: u16| -> Result<(), PgNumericError> {
    total_groups += 1;
    if !seen_nonzero {
      if g == 0 {
        return Ok(());
      }
      seen_nonzero = true;
    }
    if digits.len() >= usize::from(i16::MAX as u16) {
      return Err(PgNumericError::Overflow);
    }
    digits.push(g);
    Ok(())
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

  digits.reverse();
  let ndigits = u16::try_from(digits.len()).map_err(|_| PgNumericError::Overflow)?;
  let weight =
    i16::try_from(total_groups.saturating_sub(1)).map_err(|_| PgNumericError::Overflow)?;
  let sign = if negative && ndigits > 0 {
    NUMERIC_NEG
  } else {
    NUMERIC_POS
  };

  let mut buf = [0u8; 64];
  buf[0..2].copy_from_slice(&ndigits.to_be_bytes());
  buf[2..4].copy_from_slice(&weight.to_be_bytes());
  buf[4..6].copy_from_slice(&sign.to_be_bytes());
  buf[6..8].copy_from_slice(&0u16.to_be_bytes());
  let mut pos = 8usize;
  for digit in digits {
    if pos == buf.len() {
      if let Err(err) = emit(&buf) {
        return Ok(Err(err));
      }
      pos = 0;
    }
    buf[pos..pos + 2].copy_from_slice(&digit.to_be_bytes());
    pos += 2;
  }
  Ok(emit(&buf[..pos]))
}
