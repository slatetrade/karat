//! Guarded variable-length unsigned word storage and bounded decimal capacity helpers for
//! [`Growing`](super::Growing).

use core::cmp::Ordering;

use super::super::DynamicDecimalError;
use crate::int::{self, work::WorkBuf};

/// Powers of ten `10^0` through `10^19`, each fitting in one `u64` limb.
pub(crate) const POW10_U64: [u64; 20] = [
  1,
  10,
  100,
  1_000,
  10_000,
  100_000,
  1_000_000,
  10_000_000,
  100_000_000,
  1_000_000_000,
  10_000_000_000,
  100_000_000_000,
  1_000_000_000_000,
  10_000_000_000_000,
  100_000_000_000_000,
  1_000_000_000_000_000,
  10_000_000_000_000_000,
  100_000_000_000_000_000,
  1_000_000_000_000_000_000,
  10_000_000_000_000_000_000,
];

/// Returns the trimmed prefix length of `words` with all high zero limbs removed.
#[inline]
pub(crate) fn trimmed_len(words: &[u64]) -> usize {
  let mut used = words.len();
  while used > 0 && words[used - 1] == 0 {
    used -= 1;
  }
  used
}

/// Returns `words` with trailing high zero limbs removed.
#[inline]
pub(crate) fn trim_slice(words: &[u64]) -> &[u64] {
  &words[..trimmed_len(words)]
}

/// Returns the number of `u64` words guaranteed to hold any `k`-digit unsigned decimal integer:
/// `ceil(3322 * k / 64000)`, because `10^1000 < 2^3322`.
#[inline]
pub(crate) fn room_u64(k: u64) -> Result<usize, DynamicDecimalError> {
  if k == 0 {
    return Ok(0);
  }
  let num = k
    .checked_mul(3322)
    .and_then(|v| v.checked_add(63_999))
    .ok_or(DynamicDecimalError::OutOfRange)?;
  let words = num / 64_000;
  usize::try_from(words).map_err(|_| DynamicDecimalError::OutOfRange)
}

/// Returns [`room_u64`] for a `u32` digit count (`54_428` at `1_048_576`).
#[inline]
pub(crate) fn room(k: u32) -> Result<usize, DynamicDecimalError> {
  room_u64(u64::from(k))
}

/// Allocates `n` zeroed `u64` words immediately wrapped in [`WorkBuf`].
///
/// Checks both element and byte counts against `usize` and `isize` before allocating so no secret
/// ever lives in an unguarded `Vec`.
#[inline]
pub(crate) fn space(n: usize) -> Result<WorkBuf<u64>, DynamicDecimalError> {
  if n == 0 {
    return Ok(WorkBuf::default());
  }
  let bytes = n
    .checked_mul(size_of::<u64>())
    .ok_or(DynamicDecimalError::OutOfRange)?;
  if bytes > isize::MAX as usize {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok(WorkBuf::new(std::vec![0_u64; n]))
}

/// Allocates `n` zeroed bytes immediately wrapped in [`WorkBuf`].
#[inline]
pub(crate) fn byte_space(n: usize) -> Result<WorkBuf<u8>, DynamicDecimalError> {
  if n == 0 {
    return Ok(WorkBuf::default());
  }
  if n > isize::MAX as usize {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok(WorkBuf::new(std::vec![0_u8; n]))
}

/// Ensures `buf` holds at least `need` words by allocating a guarded replacement, copying
/// `buf[..used]`, and swapping so the previous guarded block is wiped on drop.
pub(crate) fn ensure_words(
  buf: &mut WorkBuf<u64>,
  used: usize,
  need: usize,
) -> Result<(), DynamicDecimalError> {
  if buf.len() >= need {
    return Ok(());
  }
  let mut replacement = space(need)?;
  replacement[..used].copy_from_slice(&buf[..used]);
  core::mem::swap(buf, &mut replacement);
  Ok(())
}

/// Returns the bit length of a trimmed little-endian `u64` slice (`0` for empty).
#[inline]
pub(crate) fn bit_length(words: &[u64]) -> u64 {
  let Some(&top) = words.last() else {
    return 0;
  };
  debug_assert!(top != 0);
  (words.len() as u64 - 1) * 64 + u64::from(64 - top.leading_zeros())
}

/// Compares two trimmed unsigned little-endian `u64` magnitudes.
#[inline]
pub(crate) fn cmp_mag(a: &[u64], b: &[u64]) -> Ordering {
  match a.len().cmp(&b.len()) {
    Ordering::Equal => {
      let mut i = a.len();
      while i > 0 {
        i -= 1;
        match a[i].cmp(&b[i]) {
          Ordering::Equal => {}
          ord => return ord,
        }
      }
      Ordering::Equal
    }
    ord => ord,
  }
}

/// Multiplies `buf[..*used]` in place by `10^exp` in chunks of up to 19 decimal digits, growing
/// through guarded replacement if a carry exceeds `buf.len()`.
pub(crate) fn mul_pow10_assign(
  buf: &mut WorkBuf<u64>,
  used: &mut usize,
  mut exp: u32,
) -> Result<(), DynamicDecimalError> {
  if *used == 0 || exp == 0 {
    return Ok(());
  }
  while exp > 0 {
    let step = exp.min(19);
    let carry = int::unsigned::b64::scale_assign(&mut buf[..*used], POW10_U64[step as usize]);
    if carry != 0 {
      let next_used = used.checked_add(1).ok_or(DynamicDecimalError::OutOfRange)?;
      ensure_words(buf, *used, next_used)?;
      buf[*used] = carry;
      *used = next_used;
    }
    exp -= step;
  }
  Ok(())
}

/// Builds the exact value `10^exp` in guarded `u64` words and returns `(buf, used)`.
pub(crate) fn pow10_words(exp: u32) -> Result<(WorkBuf<u64>, usize), DynamicDecimalError> {
  let cap = room_u64(u64::from(exp) + 1)?;
  let mut buf = space(cap)?;
  buf[0] = 1;
  let mut used = 1;
  mul_pow10_assign(&mut buf, &mut used, exp)?;
  Ok((buf, used))
}

/// Tests whether an unsigned magnitude `words` satisfies `words < 10^max_digits`.
///
/// Uses bit-length fast paths (`floor(3321 * D / 1000)` certain fit, `ceil(3322 * D / 1000)`
/// certain rejection) and constructs exact `10^D` in guarded words only in the narrow undecided
/// band.
pub(crate) fn fits_decimal(words: &[u64], max_digits: u32) -> Result<bool, DynamicDecimalError> {
  let words = trim_slice(words);
  if words.is_empty() {
    return Ok(true);
  }
  let bits = bit_length(words);
  let sure_fit_bits = (u64::from(max_digits) * 3321) / 1000;
  if bits <= sure_fit_bits {
    return Ok(true);
  }
  let max_bits = (u64::from(max_digits) * 3322).div_ceil(1000);
  if bits > max_bits {
    return Ok(false);
  }
  if max_digits <= 19 {
    return Ok(words.len() == 1 && words[0] < POW10_U64[max_digits as usize]);
  }
  if max_digits <= 38 {
    let val = if words.len() == 1 {
      u128::from(words[0])
    } else {
      u128::from(words[0]) | (u128::from(words[1]) << 64)
    };
    return Ok(val < int::u128::pow10(max_digits));
  }
  let (ten_d, ten_used) = pow10_words(max_digits)?;
  Ok(matches!(cmp_mag(words, &ten_d[..ten_used]), Ordering::Less))
}

/// Formats a trimmed multi-word unsigned magnitude (`words.len() >= 1`) into guarded ASCII decimal
/// digits, returning `(buf, start)` so `&buf[start..]` is the minimal digit slice without leading
/// zeros.
pub(crate) fn format_mag_digits(
  words: &[u64],
) -> Result<(WorkBuf<u8>, usize), DynamicDecimalError> {
  debug_assert!(!words.is_empty());
  let mut scratch = space(words.len())?;
  scratch.copy_from_slice(words);
  let mut cur_len = words.len();

  let cap = words
    .len()
    .checked_mul(20)
    .ok_or(DynamicDecimalError::OutOfRange)?;
  let mut out = byte_space(cap)?;
  let mut pos = cap;

  while cur_len > 0 {
    let (next_len, rem) =
      int::unsigned::b64::div_rem_chunk_assign(&mut scratch, cur_len, POW10_U64[19]);
    let mut chunk_buf = [0_u8; 20];
    let start = int::u64::write_digits(rem, &mut chunk_buf);
    let digits = &chunk_buf[start..];
    pos -= digits.len();
    out[pos..pos + digits.len()].copy_from_slice(digits);
    if next_len > 0 {
      let pad = 19 - digits.len();
      pos -= pad;
      out[pos..pos + pad].fill(b'0');
    }
    cur_len = next_len;
  }

  Ok((out, pos))
}
