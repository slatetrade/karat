//! Guarded variable-length unsigned word storage and bounded decimal capacity helpers for
//! [`Growable`](super::Growable).

use core::cmp::Ordering;

use super::super::DynamicDecimalError;
use crate::{
  float::power::wide,
  int::{
    self,
    unsigned::b64,
    work::{WorkBuf, with_scratch},
  },
};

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

/// The words of a result that an operator computes on the stack, before they go into the block of a
/// value: sixteen, and one for a carry.
pub(super) const FAST_WORDS: usize = 17;

/// The bits of [`FAST_WORDS`] words.
pub(super) const FAST_BITS: u64 = 64 * FAST_WORDS as u64;

/// The words of working space that an operation takes on the stack before it takes a block: for a
/// division of two numbers of 1,024 bits, with the words for their shift and for a carry.
pub(super) const SPACE_WORDS: usize = 36;

/// The bits of [`SPACE_WORDS`] words.
pub(super) const SPACE_BITS: u64 = 64 * SPACE_WORDS as u64;

/// Wipes words on the stack when `zeroize` is enabled.
#[inline]
pub(super) fn wipe_stack(words: &mut [u64]) {
  #[cfg(feature = "zeroize")]
  ::zeroize::Zeroize::zeroize(words);
  #[cfg(not(feature = "zeroize"))]
  let _ = words;
}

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

/// Allocates `n` zeroed `u64` words immediately wrapped in [`WorkBuf`], for a block that becomes a
/// value. [`with_space`] lends working space.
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
pub(crate) fn ensure(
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

/// Counts trailing zero bits in a trimmed nonzero little-endian `u64` slice.
#[inline]
pub(crate) fn trailing_zero_bits(words: &[u64]) -> u64 {
  for (i, &w) in words.iter().enumerate() {
    if w != 0 {
      return (i as u64) * 64 + u64::from(w.trailing_zeros());
    }
  }
  (words.len() as u64) * 64
}

/// Returns the value of at most two words.
#[inline]
pub(crate) fn join_u128(words: &[u64]) -> u128 {
  debug_assert!(words.len() <= 2);
  let low = words.first().copied().unwrap_or(0);
  let high = words.get(1).copied().unwrap_or(0);
  u128::from(low) | (u128::from(high) << 64)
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
    let carry = b64::scale_assign(&mut buf[..*used], POW10_U64[step as usize]);
    if carry != 0 {
      let next_used = used.checked_add(1).ok_or(DynamicDecimalError::OutOfRange)?;
      ensure(buf, *used, next_used)?;
      buf[*used] = carry;
      *used = next_used;
    }
    exp -= step;
  }
  Ok(())
}

/// Multiplies `words[..used]` in place by `10^exp` and returns the number of words of the product.
/// `words` has room for it.
pub(crate) fn mul_pow10_in_place(words: &mut [u64], mut used: usize, mut exp: u32) -> usize {
  while exp > 0 {
    let step = exp.min(19);
    let carry = b64::scale_assign(&mut words[..used], POW10_U64[step as usize]);
    if carry != 0 {
      words[used] = carry;
      used += 1;
    }
    exp -= step;
  }
  used
}

/// Returns the most bits of `words * 10^gap`: a product has as many bits as its factors have
/// together, or one less.
#[inline]
pub(crate) fn scaled_bits(words: &[u64], gap: u32) -> u64 {
  bit_length(words) + pow10_bits(gap)
}

/// Returns the number of words that hold `bits` bits. It refuses what no block holds, so that the
/// lengths of a few numbers add up without overflow.
#[inline]
pub(crate) fn words_for(bits: u64) -> Result<usize, DynamicDecimalError> {
  const MOST: usize = isize::MAX as usize / size_of::<u64>();
  match usize::try_from(bits.div_ceil(64)) {
    Ok(len) if len <= MOST => Ok(len),
    _ => Err(DynamicDecimalError::OutOfRange),
  }
}

/// Returns `words * 10^gap` and its length in a block of `bits` bits, which has room for it.
pub(crate) fn scale_up(
  words: &[u64],
  gap: u32,
  bits: u64,
) -> Result<(WorkBuf<u64>, usize), DynamicDecimalError> {
  let mut scaled = space(words_for(bits)?)?;
  scaled[..words.len()].copy_from_slice(words);
  let used = mul_pow10_in_place(&mut scaled, words.len(), gap);
  Ok((scaled, used))
}

/// Calls `f` with `len` zeroed words of working space: on the stack up to [`SPACE_WORDS`], and in
/// one block above that, wiped at the end when `zeroize` is enabled.
///
/// An operation holds one such space at a time. So `f` calls nothing that asks for working space,
/// but it can fill a block that becomes a value.
pub(crate) fn with_space<T>(
  len: usize,
  f: impl FnOnce(&mut [u64]) -> Result<T, DynamicDecimalError>,
) -> Result<T, DynamicDecimalError> {
  with_scratch::<u64, SPACE_WORDS, _>(len, f).unwrap_or(Err(DynamicDecimalError::OutOfRange))
}

/// Calls `f` with the words of `words * 10^gap` in working space, for a trimmed nonzero magnitude.
pub(crate) fn with_scaled<T>(
  words: &[u64],
  gap: u32,
  f: impl FnOnce(&[u64]) -> T,
) -> Result<T, DynamicDecimalError> {
  with_space(words_for(scaled_bits(words, gap))?, |scaled| {
    scaled[..words.len()].copy_from_slice(words);
    let used = mul_pow10_in_place(scaled, words.len(), gap);
    Ok(f(&scaled[..used]))
  })
}

/// Builds the exact value `10^exp` in guarded `u64` words and returns `(buf, used)`.
#[cfg(test)]
pub(crate) fn pow10_words(exp: u32) -> Result<(WorkBuf<u64>, usize), DynamicDecimalError> {
  let cap = room_u64(u64::from(exp) + 1)?;
  let mut buf = space(cap)?;
  buf[0] = 1;
  let mut used = 1;
  mul_pow10_assign(&mut buf, &mut used, exp)?;
  Ok((buf, used))
}

/// Returns the bit length of `10^digits`, exact for every `u32`.
#[inline]
pub(crate) const fn pow10_bits(digits: u32) -> u64 {
  // `floor(log2(10) * 2^64)`. What is cut off changes a result first at 25_372_178_849 digits.
  const LOG2_10_Q64: u128 = 61_278_757_397_652_712_441;
  ((digits as u128 * LOG2_10_Q64) >> 64) as u64 + 1
}

/// Tells whether the trimmed `words` are `10^exp`, for `exp <= 1_048_576`. Only a value with the
/// length, the low zeros and the next 64 bits of the power is compared with it.
#[cfg(feature = "num-traits")]
pub(crate) fn is_pow10(words: &[u64], exp: u32) -> Result<bool, DynamicDecimalError> {
  if bit_length(words) != pow10_bits(exp) {
    return Ok(false);
  }
  if exp <= 38 {
    return Ok(join_u128(words) == int::u128::pow10(exp));
  }
  // The power is the odd number `5^exp` above `exp` zeros: first the 64 bits there and the zeros,
  // then all of it.
  let (at, shift) = ((exp / 64) as usize, exp % 64);
  let above = words
    .get(at + 1)
    .map_or(0, |word| word.checked_shl(64 - shift).unwrap_or(0));
  if ((words[at] >> shift) | above) != 5_u64.wrapping_pow(exp)
    || words[at].trailing_zeros() != shift
    || words[..at].iter().any(|&word| word != 0)
  {
    return Ok(false);
  }
  Ok(cmp_pow10(words, exp)?.is_eq())
}

/// Returns the leading 256 bits of a trimmed nonzero magnitude, the first of them set.
fn leading_bits(words: &[u64]) -> [u64; 4] {
  let word = |from_top: usize| -> u64 {
    let at = words.len().checked_sub(from_top + 1);
    at.map_or(0, |at| words[at])
  };
  let shift = word(0).leading_zeros();
  let mut lead = [0_u64; 4];
  for (i, slot) in lead.iter_mut().rev().enumerate() {
    *slot = (word(i) << shift) | word(i + 1).unbounded_shr(64 - shift);
  }
  lead
}

/// Returns the leading 256 bits of the product of two numbers of 256 bits whose first bits are set.
fn multiply_leading(a: &[u64; 4], b: &[u64; 4]) -> [u64; 4] {
  let mut product = [0_u64; 8];
  b64::multiply_basecase(&mut product, a, b);
  // The product has 511 or 512 bits.
  let shift = product[7].leading_zeros();
  core::array::from_fn(|i| (product[i + 4] << shift) | product[i + 3].unbounded_shr(64 - shift))
}

/// Returns the leading 256 bits of `10^exp` for `4967 < exp <= 2_097_152`, at most 2,538 units of
/// the last of them above the exact ones, and at most 844 below.
fn leading_pow10(exp: u32) -> [u64; 4] {
  // The largest exponent of `wide::power`, which is less than 3 units above the exact power. At
  // most 423 such powers are multiplied, in 422 products that each lose less than one unit. A unit
  // of any of them is at most two units of the result.
  const STEP: u32 = 4967;
  debug_assert!(exp <= 2_097_152);
  let (times, rest) = (exp / STEP, exp % STEP);
  let step = wide::power(STEP as i32);
  let mut lead = step;
  for bit in (0..times.ilog2()).rev() {
    lead = multiply_leading(&lead, &lead);
    if (times >> bit) & 1 != 0 {
      lead = multiply_leading(&lead, &step);
    }
  }
  multiply_leading(&lead, &wide::power(rest as i32))
}

/// Compares the trimmed `words` with `10^exp`, for `exp <= 2_097_152`, without the power itself.
///
/// Unequal bit lengths decide. Then the whole value does up to 38 digits, and its leading 256 bits
/// above that. Returns `None` for a value of more than 110 digits that agrees with the power in
/// about 240 bits.
pub(crate) fn cmp_pow10_in_place(words: &[u64], exp: u32) -> Option<Ordering> {
  match bit_length(words).cmp(&pow10_bits(exp)) {
    Ordering::Equal => {}
    order => return Some(order),
  }
  // A word holds both up to 19 digits, and two words do up to 38.
  if exp <= 19 {
    return Some(words[0].cmp(&POW10_U64[exp as usize]));
  }
  if exp <= 38 {
    return Some(join_u128(words).cmp(&int::u128::pow10(exp)));
  }
  cmp_leading(words, exp)
}

/// Compares a value of as many bits as `10^exp` with the power by their leading 256 bits, for
/// [`cmp_pow10_in_place`] and `exp > 38`.
///
/// It is not inlined, so that the shorter ways there do not pay for the frame of its arrays.
#[inline(never)]
fn cmp_leading(words: &[u64], exp: u32) -> Option<Ordering> {
  let lead = leading_bits(words);
  // `power` is at most `margin` units away from the exact leading bits of `10^exp`.
  let (power, margin): ([u64; 4], u64) = match exp {
    0..=110 => (wide::power(exp as i32), 0),
    111..=4967 => (wide::power(exp as i32), 3),
    _ => (leading_pow10(exp), 1 << 12),
  };
  let order = b64::cmp(&lead, &power);
  let (apart, _) = if order.is_lt() {
    b64::overflowing_sub(&power, &lead)
  } else {
    b64::overflowing_sub(&lead, &power)
  };
  if apart[1..] != [0; 3] || apart[0] > margin {
    return Some(order);
  }
  if margin == 0 {
    // `5^exp` has at most 256 bits, so that the power has zeros alone below the leading ones.
    return Some(if trailing_zero_bits(words) < u64::from(exp) {
      Ordering::Greater
    } else {
      Ordering::Equal
    });
  }
  None
}

/// Compares the trimmed `words` with `10^exp`, for `exp <= 2_097_152`. Only a value that
/// [`cmp_pow10_in_place`] leaves open is compared with the power itself, in working space.
pub(crate) fn cmp_pow10(words: &[u64], exp: u32) -> Result<Ordering, DynamicDecimalError> {
  match cmp_pow10_in_place(words, exp) {
    Some(order) => Ok(order),
    None => with_scaled(&[1], exp, |power| cmp_mag(words, power)),
  }
}

/// Tests whether an unsigned magnitude `words` satisfies `words < 10^max_digits`.
pub(crate) fn fits_decimal(words: &[u64], max_digits: u32) -> Result<bool, DynamicDecimalError> {
  Ok(cmp_pow10(trim_slice(words), max_digits)?.is_lt())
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
    let (next_len, rem) = b64::div_rem_chunk_assign(&mut scratch, cur_len, POW10_U64[19]);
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

#[cfg(test)]
mod tests {
  use num_bigint::BigUint;

  use super::*;

  fn sub_one(words: &[u64]) -> std::vec::Vec<u64> {
    let mut out = words.to_vec();
    for w in &mut out {
      let (next, borrow) = w.overflowing_sub(1);
      *w = next;
      if !borrow {
        break;
      }
    }
    while out.last() == Some(&0) {
      out.pop();
    }
    out
  }

  fn add_one(words: &[u64]) -> std::vec::Vec<u64> {
    let mut out = words.to_vec();
    let mut carry = true;
    for w in &mut out {
      let (next, c) = w.overflowing_add(1);
      *w = next;
      carry = c;
      if !carry {
        break;
      }
    }
    if carry {
      out.push(1);
    }
    out
  }

  #[test]
  fn fits_decimal_matches_exact_at_boundaries_and_midpoints() {
    let widths: &[u32] = if cfg!(miri) {
      &[100, 1000]
    } else {
      // `10^693` is the last power that is compared on the stack.
      &[100, 327, 328, 693, 694, 1000, 4096, 4968]
    };
    for &d in widths {
      let (ten_d, used) = pow10_words(d).unwrap();
      let exact = &ten_d[..used];
      let below = sub_one(exact);
      let above = add_one(exact);

      assert!(fits_decimal(&below, d).unwrap(), "10^{d} - 1 must fit");
      assert!(!fits_decimal(exact, d).unwrap(), "10^{d} must not fit");
      assert!(!fits_decimal(&above, d).unwrap(), "10^{d} + 1 must not fit");

      let (b_text, b_start) = format_mag_digits(&below).unwrap();
      assert_eq!(b_text.len() - b_start, d as usize);
      let (e_text, e_start) = format_mag_digits(exact).unwrap();
      assert_eq!(e_text.len() - e_start, d as usize + 1);
      let (a_text, a_start) = format_mag_digits(&above).unwrap();
      assert_eq!(a_text.len() - a_start, d as usize + 1);

      // Values with the same bit length as 10^d on both sides of the boundary.
      let mut probe = exact.to_vec();
      let len = probe.len();
      let step_count = if cfg!(miri) { 4 } else { 32 };
      for step in 1_u64..=step_count {
        let low_delta = step.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        probe.copy_from_slice(exact);
        probe[0] ^= low_delta;
        if len >= 2 {
          probe[len - 2] = probe[len - 2].wrapping_sub(step);
        }
        let expected = matches!(cmp_mag(trim_slice(&probe), exact), Ordering::Less);
        assert_eq!(fits_decimal(&probe, d).unwrap(), expected);

        probe.copy_from_slice(exact);
        probe[0] ^= low_delta;
        if len >= 2 {
          probe[len - 2] = probe[len - 2].wrapping_add(step);
        }
        let expected = matches!(cmp_mag(trim_slice(&probe), exact), Ordering::Less);
        assert_eq!(fits_decimal(&probe, d).unwrap(), expected);
      }
    }
  }

  /// The exponents are the ends of the ranges that are compared in the same way.
  #[test]
  fn cmp_pow10_agrees_with_the_power_itself() {
    let exponents: &[u32] = if cfg!(miri) {
      &[0, 19, 38, 39, 110, 111, 328]
    } else {
      &[
        0, 1, 19, 20, 38, 39, 76, 77, 78, 97, 110, 111, 327, 328, 692, 693, 694, 4967, 4968, 9934,
        16_384,
      ]
    };
    for &exp in exponents {
      let power = BigUint::from(10_u32).pow(exp);
      let check = |value: &BigUint| {
        let (words, expected) = (value.to_u64_digits(), value.cmp(&power));
        let order = cmp_pow10(&words, exp).unwrap();
        assert_eq!(order, expected, "{value} and 10^{exp}");
        // Only a value that is less than a 2^240th of the power away from it is left open.
        let apart = if expected.is_lt() {
          &power - value
        } else {
          value - &power
        };
        match cmp_pow10_in_place(&words, exp) {
          Some(order) => assert_eq!(order, expected, "{value} and 10^{exp}"),
          None => assert!(
            exp > 110 && apart << 240_u32 < power,
            "{value} and 10^{exp}"
          ),
        }
      };
      check(&power);
      // The last of the leading 256 bits, the next one, and the last bit of all.
      let unit = power.bits().saturating_sub(256);
      for place in [unit, unit.saturating_sub(1), 0] {
        for units in [1_u32, 3, 4, 4096, 4097] {
          let apart = BigUint::from(units) << place;
          check(&(&power + &apart));
          if apart <= power {
            check(&(&power - &apart));
          }
        }
      }
      // The least and the greatest number with as many bits, and their neighbors.
      let least = BigUint::from(1_u32) << (power.bits() - 1);
      for value in [
        &least - 1_u32,
        least.clone(),
        &least * 2_u32 - 1_u32,
        &least * 2_u32,
      ] {
        check(&value);
      }
      check(&BigUint::ZERO);
    }
  }

  /// Returns the leading 256 bits of `10^exp`, which two bounds of it with 512 bits share.
  fn leading_bits_of_pow10(exp: u32) -> BigUint {
    let (mut low, mut high) = (BigUint::from(1_u32), BigUint::from(1_u32));
    for bit in (0..u32::BITS).rev() {
      let factor = if (exp >> bit) & 1 != 0 { 10_u32 } else { 1 };
      low = &low * &low * factor;
      high = &high * &high * factor;
      let cut = high.bits().saturating_sub(512);
      if cut > 0 {
        low >>= cut;
        high = (high >> cut) + 1_u32;
      }
    }
    let [low, high] = [low, high].map(|bound| {
      let cut = bound.bits() - 256;
      bound >> cut
    });
    assert_eq!(low, high, "10^{exp}");
    low
  }

  #[test]
  fn leading_pow10_is_close_to_the_leading_bits_of_the_power() {
    for exp in [
      4968, 9933, 9934, 9935, 16_384, 524_287, 1_048_576, 2_097_151, 2_097_152,
    ] {
      let exact = leading_bits_of_pow10(exp);
      let lead = leading_pow10(exp);
      assert_eq!(lead[3] >> 63, 1, "10^{exp}");
      let lead = lead
        .iter()
        .rev()
        .fold(BigUint::ZERO, |bits, &word| (bits << 64_u32) + word);
      assert!(lead <= &exact + 2538_u32, "10^{exp}");
      assert!(exact <= &lead + 844_u32, "10^{exp}");
    }
  }

  #[test]
  fn pow10_bits_is_the_bit_length_of_the_power() {
    let last = if cfg!(miri) { 60 } else { 5000 };
    let (mut pow, mut used) = pow10_words(0).unwrap();
    for d in 1..=last {
      mul_pow10_assign(&mut pow, &mut used, 1).unwrap();
      assert_eq!(pow10_bits(d), bit_length(&pow[..used]), "10^{d}");
    }
    assert_eq!(pow10_bits(1_048_576), 3_483_295);
    assert_eq!(pow10_bits(2_097_152), 6_966_589);
    assert_eq!(pow10_bits(u32::MAX), 14_267_572_524);
  }

  // One bit to either side of `10^1048576` decides without building it.
  #[test]
  fn bit_lengths_decide_at_the_greatest_budget() {
    let digits = 1_048_576;
    let bits = pow10_bits(digits);
    let mut below = std::vec![u64::MAX; ((bits - 1) / 64) as usize];
    below.push((1_u64 << ((bits - 1) % 64)) - 1);
    assert_eq!(bit_length(&below), bits - 1);
    assert!(fits_decimal(&below, digits).unwrap());

    let mut above = std::vec![0_u64; (bits / 64) as usize];
    above.push(1_u64 << (bits % 64));
    assert_eq!(bit_length(&above), bits + 1);
    assert!(!fits_decimal(&above, digits).unwrap());
  }

  #[cfg(feature = "num-traits")]
  #[test]
  fn is_pow10_tells_a_power_of_ten_from_its_neighbors() {
    let last = if cfg!(miri) { 10 } else { 200 };
    for e in (0..=last).chain([1000, 4967]) {
      let (power, used) = pow10_words(e).unwrap();
      let power = &power[..used];
      assert!(is_pow10(power, e).unwrap(), "10^{e}");
      assert!(!is_pow10(power, e + 1).unwrap(), "10^{e} at {}", e + 1);
      for word in [0, used / 2, used - 1] {
        let mut off = power.to_vec();
        off[word] += 1;
        assert!(
          !is_pow10(&off, e).unwrap(),
          "10^{e} plus one in word {word}"
        );
      }
      // The lowest bit that only the comparison with the whole power sees.
      let place = u64::from(e) + 64;
      if place + 1 < bit_length(power) {
        let mut off = power.to_vec();
        off[(place / 64) as usize] ^= 1 << (place % 64);
        assert!(
          !is_pow10(&off, e).unwrap(),
          "10^{e} with another bit {place}"
        );
      }
    }
    assert!(!is_pow10(&[], 0).unwrap());
  }
}
