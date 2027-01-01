//! Digit counts, trailing-zero stripping, normalization, exact numeric ordering, and value-based
//! hashing for [`DynamicDecimal<D, Growable>`].

use core::{
  cmp::Ordering,
  hash::{Hash, Hasher},
};

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  text::take19,
  words::{
    POW10_U64, bit_length, cmp_mag, less_than_pow10_fast, mul_pow10_assign, pow10_words, room,
    space, trim_slice,
  },
};
use crate::{
  DynamicDecimal, DynamicDecimalError,
  decimal::dynamic::{
    digits::{room_to_min, trailing_zeros_u64},
    order::{hash_nonzero_words, hash_zero},
  },
  int::{self, work::WorkBuf},
  width::Canonical,
};

/// Returns `true` iff the unsigned little-endian `u64` magnitude is divisible by 5
/// (`2^64 ≡ 1 (mod 5)`).
#[inline]
pub(crate) fn divisible_by_5_slice(words: &[u64]) -> bool {
  let mut sum = 0_u64;
  for &w in words {
    sum += w % 5;
    if sum >= 1_000_000_000 {
      sum %= 5;
    }
  }
  sum.is_multiple_of(5)
}

/// Counts decimal digits of a nonzero `u64` value (`1..=20`).
#[inline]
fn count_digits_u64(v: u64) -> u32 {
  let mut lo = 1_u32;
  let mut hi = 20_u32;
  while lo < hi {
    let mid = lo + (hi - lo) / 2;
    if v >= POW10_U64[mid as usize] {
      lo = mid + 1;
    } else {
      hi = mid;
    }
  }
  lo
}

/// Counts decimal digits of a nonzero `u128` value (`1..=39`).
#[inline]
fn count_digits_u128(v: u128) -> u32 {
  let mut lo = 1_u32;
  let mut hi = 39_u32;
  while lo < hi {
    let mid = lo + (hi - lo) / 2;
    if v >= int::u128::pow10(mid) {
      lo = mid + 1;
    } else {
      hi = mid;
    }
  }
  lo
}

/// Returns the exact decimal digit count of `words` (`1` for zero), without floating-point logs.
pub(crate) fn count_digits(words: &[u64]) -> Result<u32, DynamicDecimalError> {
  let words = trim_slice(words);
  match words.len() {
    0 => Ok(1),
    1 => Ok(count_digits_u64(words[0])),
    2 => Ok(count_digits_u128(
      u128::from(words[0]) | (u128::from(words[1]) << 64),
    )),
    _ => {
      let bits = bit_length(words);
      // 301_029_995 / 10^9 < log10(2) < 301_029_996 / 10^9, giving a bracket of width at most 1
      // across the full growable domain.
      let mut lo = ((u128::from(bits - 1) * 301_029_995) / 1_000_000_000) as u32 + 1;
      let hi = ((u128::from(bits) * 301_029_996) / 1_000_000_000) as u32 + 1;
      if lo == hi {
        return Ok(lo);
      }
      while lo < hi {
        match less_than_pow10_fast(words, lo) {
          Some(true) => return Ok(lo),
          Some(false) => lo += 1,
          None => break,
        }
      }
      if lo == hi {
        return Ok(lo);
      }
      let (mut pow, mut pow_used) = pow10_words(lo)?;
      while lo < hi {
        if matches!(cmp_mag(words, &pow[..pow_used]), Ordering::Less) {
          return Ok(lo);
        }
        lo += 1;
        if lo < hi {
          mul_pow10_assign(&mut pow, &mut pow_used, 1)?;
        }
      }
      Ok(lo)
    }
  }
}

/// Strips up to `max_drop` trailing factors of ten from a trimmed nonzero `u64` slice in guarded
/// scratch, returning `(normalized_words, used, dropped_zeros)`.
pub(crate) fn strip_growable(
  words: &[u64],
  max_drop: u32,
) -> Result<(WorkBuf<u64>, usize, u32), DynamicDecimalError> {
  debug_assert!(!words.is_empty());
  let mut cur = space(words.len())?;
  cur.copy_from_slice(words);
  let mut cur_len = words.len();

  if max_drop == 0 || (cur[0] & 1) != 0 || !divisible_by_5_slice(&cur[..cur_len]) {
    return Ok((cur, cur_len, 0));
  }

  let mut saved = space(cur_len)?;
  let mut dropped = 0_u32;

  while dropped < max_drop && cur_len > 0 && (cur[0] & 1) == 0 {
    let step = (max_drop - dropped).min(19);
    saved[..cur_len].copy_from_slice(&cur[..cur_len]);
    let (next_len, rem) = take19(&mut cur, cur_len, step);
    if rem == 0 {
      cur_len = next_len;
      dropped += step;
    } else {
      cur[..cur_len].copy_from_slice(&saved[..cur_len]);
      let z = trailing_zeros_u64(rem, step);
      if z > 0 {
        let (final_len, final_rem) = take19(&mut cur, cur_len, z);
        debug_assert_eq!(final_rem, 0);
        cur_len = final_len;
        dropped += z;
      }
      break;
    }
  }

  Ok((cur, cur_len, dropped))
}

/// Counts trailing decimal zeros of a trimmed nonzero slice up to `cap`, skipping division when
/// odd or not divisible by 5.
pub(crate) fn count_trailing_zeros_up_to(
  words: &[u64],
  cap: u32,
) -> Result<u32, DynamicDecimalError> {
  if words.is_empty() || cap == 0 || (words[0] & 1) != 0 || !divisible_by_5_slice(words) {
    return Ok(0);
  }
  let mut scratch = space(words.len())?;
  scratch.copy_from_slice(words);
  let mut cur_len = words.len();
  let mut dropped = 0_u32;

  while dropped < cap && cur_len > 0 && (scratch[0] & 1) == 0 {
    let step = (cap - dropped).min(19);
    let (next_len, rem) = take19(&mut scratch, cur_len, step);
    if rem == 0 {
      cur_len = next_len;
      dropped += step;
    } else {
      dropped += trailing_zeros_u64(rem, step);
      break;
    }
  }
  Ok(dropped)
}

/// Compares two nonzero trimmed magnitudes `a` (at `a_scale`) and `b` (at `b_scale`), knowing both
/// have at most `max_digits` decimal digits.
fn cmp_nonzero_mag(a: &[u64], a_scale: i32, b: &[u64], b_scale: i32, max_digits: u32) -> Ordering {
  if a_scale == b_scale {
    return cmp_mag(a, b);
  }
  if a_scale < b_scale {
    let gap = (i64::from(b_scale) - i64::from(a_scale)) as u64;
    if gap >= u64::from(max_digits) {
      return Ordering::Greater;
    }
    let a_digits = count_digits(a).expect("existing growable magnitude has valid digit count");
    let b_digits = count_digits(b).expect("existing growable magnitude has valid digit count");
    match (u64::from(a_digits) + gap).cmp(&u64::from(b_digits)) {
      Ordering::Equal => {
        let cap = room(b_digits).expect("aligned comparison fits growable room");
        let mut scaled = space(cap.max(a.len())).expect("aligned comparison fits allocation");
        scaled[..a.len()].copy_from_slice(a);
        let mut used = a.len();
        mul_pow10_assign(&mut scaled, &mut used, gap as u32)
          .expect("equal-order alignment fits growable room");
        cmp_mag(&scaled[..used], b)
      }
      ord => ord,
    }
  } else {
    cmp_nonzero_mag(b, b_scale, a, a_scale, max_digits).reverse()
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Returns the number of decimal digits in `|coefficient|`, including trailing zeros.
  ///
  /// Zero has length `1`.
  #[must_use]
  pub fn coefficient_digits(&self) -> u32 {
    count_digits(self.coefficient.live()).expect("validated growable decimal has bounded digits")
  }

  /// Returns the number of significant decimal digits in `|coefficient|`, excluding trailing zeros.
  ///
  /// Zero has `1` significant digit.
  #[must_use]
  pub fn significant_digits(&self) -> u32 {
    let live = self.coefficient.live();
    if live.is_empty() {
      return 1;
    }
    let total = self.coefficient_digits();
    let zeros = count_trailing_zeros_up_to(live, total)
      .expect("validated growable decimal fits trailing-zero scratch");
    total - zeros
  }

  /// Returns `true` if the value has no nonzero fractional digits.
  #[must_use]
  pub fn is_integer(&self) -> bool {
    if self.is_zero() || self.scale <= 0 {
      return true;
    }
    let needed = self.scale as u32;
    if needed >= Self::DIGITS {
      return false;
    }
    let live = self.coefficient.live();
    let zeros = count_trailing_zeros_up_to(live, needed)
      .expect("validated growable decimal fits trailing-zero scratch");
    zeros == needed
  }

  /// Removes trailing factors of ten from the coefficient, decreasing the scale down to
  /// `i32::MIN`.
  ///
  /// Any zero normalizes to `0` at scale `0`.
  #[must_use]
  pub fn normalize(&self) -> Self {
    if self.is_zero() {
      return Self::zero();
    }
    let room = room_to_min(self.scale);
    let (words, used, dropped) = strip_growable(self.coefficient.live(), room)
      .expect("validated growable decimal fits normalization scratch");
    let norm_scale = (i64::from(self.scale) - i64::from(dropped)) as i32;
    Self::from_valid_parts(
      Growable::from_parts_raw(self.coefficient.is_negative(), used, words),
      norm_scale,
    )
  }

  /// Compares two growable dynamic decimals by exact numeric value.
  #[must_use]
  pub fn compare(&self, rhs: &Self) -> Ordering {
    let a = self.coefficient.live();
    let b = rhs.coefficient.live();
    match (a.is_empty(), b.is_empty()) {
      (true, true) => Ordering::Equal,
      (true, false) => {
        if rhs.coefficient.is_negative() {
          Ordering::Greater
        } else {
          Ordering::Less
        }
      }
      (false, true) => {
        if self.coefficient.is_negative() {
          Ordering::Less
        } else {
          Ordering::Greater
        }
      }
      (false, false) => {
        let a_neg = self.coefficient.is_negative();
        let b_neg = rhs.coefficient.is_negative();
        if a_neg != b_neg {
          return if a_neg {
            Ordering::Less
          } else {
            Ordering::Greater
          };
        }
        let mag_ord = cmp_nonzero_mag(a, self.scale, b, rhs.scale, Self::DIGITS);
        if a_neg { mag_ord.reverse() } else { mag_ord }
      }
    }
  }

  /// Returns a reference to the smaller value, choosing `self` when equal.
  #[must_use]
  #[inline]
  pub fn min_ref<'a>(&'a self, rhs: &'a Self) -> &'a Self {
    match self.compare(rhs) {
      Ordering::Greater => rhs,
      Ordering::Less | Ordering::Equal => self,
    }
  }

  /// Returns a reference to the larger value, choosing `rhs` when equal.
  #[must_use]
  #[inline]
  pub fn max_ref<'a>(&'a self, rhs: &'a Self) -> &'a Self {
    match self.compare(rhs) {
      Ordering::Greater => self,
      Ordering::Less | Ordering::Equal => rhs,
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> PartialEq for DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    matches!(self.compare(other), Ordering::Equal)
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> Eq for DynamicDecimal<D, Growable> where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>
{
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> PartialOrd for DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  #[inline]
  fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
    Some(self.cmp(other))
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> Ord for DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  #[inline]
  fn cmp(&self, other: &Self) -> Ordering {
    self.compare(other)
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> Hash for DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  fn hash<H: Hasher>(&self, state: &mut H) {
    let live = self.coefficient.live();
    if live.is_empty() {
      hash_zero(state);
      return;
    }
    let neg = self.coefficient.is_negative();
    let room = room_to_min(self.scale);
    if room == 0 || (live[0] & 1) != 0 || !divisible_by_5_slice(live) {
      hash_nonzero_words(neg, self.scale, live, state);
      return;
    }
    let (norm, used, dropped) =
      strip_growable(live, room).expect("validated growable decimal fits hash scratch");
    let norm_scale = (i64::from(self.scale) - i64::from(dropped)) as i32;
    hash_nonzero_words(neg, norm_scale, &norm[..used], state);
  }
}

#[cfg(test)]
mod tests {
  use super::{super::words::format_mag_digits, *};

  fn count_digits_exact(words: &[u64]) -> u32 {
    let words = trim_slice(words);
    match words.len() {
      0 => 1,
      1 => count_digits_u64(words[0]),
      2 => count_digits_u128(u128::from(words[0]) | (u128::from(words[1]) << 64)),
      _ => {
        let bits = bit_length(words);
        let mut lo = ((u128::from(bits - 1) * 301_029_995) / 1_000_000_000) as u32 + 1;
        let hi = ((u128::from(bits) * 301_029_996) / 1_000_000_000) as u32 + 1;
        if lo == hi {
          return lo;
        }
        let (mut pow, mut pow_used) = pow10_words(lo).unwrap();
        while lo < hi {
          if matches!(cmp_mag(words, &pow[..pow_used]), Ordering::Less) {
            return lo;
          }
          lo += 1;
          if lo < hi {
            mul_pow10_assign(&mut pow, &mut pow_used, 1).unwrap();
          }
        }
        lo
      }
    }
  }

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
  fn count_digits_matches_text_and_exact_from_39_to_5000() {
    let max_k: u32 = if cfg!(miri) { 60 } else { 5_000 };
    let (mut pow, mut used) = pow10_words(39).unwrap();
    let mut state = 0x1234_5678_9abc_def1_u64;
    for k in 39..=max_k {
      let exact = &pow[..used];
      let below = sub_one(exact);
      let above = add_one(exact);

      assert_eq!(count_digits(&below).unwrap(), k, "10^{k} - 1");
      assert_eq!(count_digits(exact).unwrap(), k + 1, "10^{k}");
      assert_eq!(count_digits(&above).unwrap(), k + 1, "10^{k} + 1");

      // Check text length for every boundary in full runs (and every step under Miri).
      if cfg!(miri) || k <= 200 || k >= 4_960 || k.is_multiple_of(25) {
        let (b_text, b_start) = format_mag_digits(&below).unwrap();
        assert_eq!(b_text.len() - b_start, k as usize);
        let (e_text, e_start) = format_mag_digits(exact).unwrap();
        assert_eq!(e_text.len() - e_start, k as usize + 1);
        let (a_text, a_start) = format_mag_digits(&above).unwrap();
        assert_eq!(a_text.len() - a_start, k as usize + 1);
      }

      // Cross-check a few hundred values in between against the exact power-building method.
      if k.is_multiple_of(16) {
        state = state
          .wrapping_mul(6_364_136_223_846_793_005)
          .wrapping_add(1);
        let mut mid = exact.to_vec();
        let top = mid.len() - 1;
        mid[0] ^= state;
        if top >= 1 {
          mid[top - 1] = mid[top - 1].wrapping_add(state >> 32);
        }
        let got = count_digits(&mid).unwrap();
        let expected = count_digits_exact(&mid);
        assert_eq!(got, expected, "mid value near 10^{k}");
      }

      if k < max_k {
        mul_pow10_assign(&mut pow, &mut used, 1).unwrap();
      }
    }
  }
}
