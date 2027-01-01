//! Binary GCD, exact terminating decimal division (`div_exact`, `checked_div_exact`), and
//! significant-digit division (`div_significant`) for [`DynamicDecimal<D, Growable>`].

use core::{cmp::Ordering, num::NonZeroU32};

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  div::{divide, quotient_raw_growable},
  order::{count_digits, divisible_by_5_slice},
  text::take19,
  words::{
    bit_length, cmp_mag, ensure, fits_decimal, mul_pow10_assign, room, space, trim_slice,
    trimmed_len,
  },
};
use crate::{
  DynamicDecimal, DynamicDecimalError, RoundingMode,
  int::{self, work::WorkBuf},
  width::Canonical,
};

/// `5^27`, the largest power of five fitting in one `u64` limb.
const FIVE_CHUNK_U64: u64 = 7_450_580_596_923_828_125;

/// Counts trailing zero bits in a trimmed nonzero little-endian `u64` slice.
#[inline]
fn trailing_zero_bits(words: &[u64]) -> u64 {
  for (i, &w) in words.iter().enumerate() {
    if w != 0 {
      return (i as u64) * 64 + u64::from(w.trailing_zeros());
    }
  }
  (words.len() as u64) * 64
}

/// Right-shifts `buf[..*used]` in place by `bits`, moving whole words first and never shifting a
/// `u64` by 64.
fn shr_bits_in_place(buf: &mut [u64], used: &mut usize, bits: u64) {
  if *used == 0 || bits == 0 {
    return;
  }
  let word_shift = (bits / 64) as usize;
  let bit_shift = (bits % 64) as u32;
  if word_shift >= *used {
    buf[..*used].fill(0);
    *used = 0;
    return;
  }
  if word_shift > 0 {
    let new_len = *used - word_shift;
    buf.copy_within(word_shift..*used, 0);
    buf[new_len..*used].fill(0);
    *used = new_len;
  }
  if bit_shift > 0 {
    let inv = 64 - bit_shift;
    let n = *used;
    let mut i = 0;
    while i < n {
      let next = if i + 1 < n { buf[i + 1] } else { 0 };
      buf[i] = (buf[i] >> bit_shift) | (next << inv);
      i += 1;
    }
    *used = trimmed_len(&buf[..n]);
  }
}

/// Left-shifts `buf[..*used]` in place by `bits`, growing through guarded replacement as needed.
fn shl_bits_assign(
  buf: &mut WorkBuf<u64>,
  used: &mut usize,
  bits: u64,
) -> Result<(), DynamicDecimalError> {
  if *used == 0 || bits == 0 {
    return Ok(());
  }
  let new_bits = bit_length(&buf[..*used])
    .checked_add(bits)
    .ok_or(DynamicDecimalError::OutOfRange)?;
  let need = usize::try_from(new_bits.div_ceil(64)).map_err(|_| DynamicDecimalError::OutOfRange)?;
  ensure(buf, *used, need)?;

  let word_shift = (bits / 64) as usize;
  let bit_shift = (bits % 64) as u32;
  if word_shift > 0 {
    buf.copy_within(0..*used, word_shift);
    buf[..word_shift].fill(0);
    *used += word_shift;
  }
  if bit_shift > 0 {
    let carry = int::unsigned::b64::shl_assign(&mut buf[word_shift..*used], bit_shift);
    if carry != 0 {
      buf[*used] = carry;
      *used += 1;
    }
  }
  *used = trimmed_len(&buf[..*used]);
  Ok(())
}

/// Subtracts trimmed `b` from `a[..*a_used]` in place (`a >= b`) and updates `*a_used`.
fn sub_in_place(a: &mut [u64], a_used: &mut usize, b: &[u64]) {
  debug_assert!(!matches!(cmp_mag(&a[..*a_used], b), Ordering::Less));
  let mut borrow = false;
  for (i, slot) in a[..*a_used].iter_mut().enumerate() {
    let bv = b.get(i).copied().unwrap_or(0);
    let (d1, b1) = slot.overflowing_sub(bv);
    let (d2, b2) = d1.overflowing_sub(u64::from(borrow));
    *slot = d2;
    borrow = b1 || b2;
  }
  debug_assert!(!borrow);
  *a_used = trimmed_len(&a[..*a_used]);
}

/// Computes `gcd(a, b)` on two trimmed positive magnitudes in guarded `u64` words using binary
/// Stein's algorithm bounded by the initial sum of bit lengths.
pub(crate) fn gcd(a: &[u64], b: &[u64]) -> Result<(WorkBuf<u64>, usize), DynamicDecimalError> {
  let a = trim_slice(a);
  let b = trim_slice(b);
  debug_assert!(!a.is_empty() && !b.is_empty());

  if a.len() == 1 && b.len() == 1 {
    let mut g = space(1)?;
    g[0] = int::u64::gcd(a[0], b[0]);
    return Ok((g, 1));
  }

  let mut u = space(a.len())?;
  u.copy_from_slice(a);
  let mut u_used = a.len();

  let mut v = space(b.len())?;
  v.copy_from_slice(b);
  let mut v_used = b.len();

  let tz_u = trailing_zero_bits(&u[..u_used]);
  let tz_v = trailing_zero_bits(&v[..v_used]);
  let common = tz_u.min(tz_v);
  shr_bits_in_place(&mut u, &mut u_used, tz_u);
  shr_bits_in_place(&mut v, &mut v_used, tz_v);

  let budget = bit_length(&u[..u_used]) + bit_length(&v[..v_used]) + 2;
  let mut steps = 0_u64;
  loop {
    match cmp_mag(&u[..u_used], &v[..v_used]) {
      Ordering::Equal => break,
      Ordering::Greater => {
        sub_in_place(&mut u, &mut u_used, &v[..v_used]);
        let tz = trailing_zero_bits(&u[..u_used]);
        shr_bits_in_place(&mut u, &mut u_used, tz);
      }
      Ordering::Less => {
        sub_in_place(&mut v, &mut v_used, &u[..u_used]);
        let tz = trailing_zero_bits(&v[..v_used]);
        shr_bits_in_place(&mut v, &mut v_used, tz);
      }
    }
    steps += 1;
    debug_assert!(steps <= budget);
  }

  shl_bits_assign(&mut u, &mut u_used, common)?;
  Ok((u, u_used))
}

/// Factors a positive reduced denominator `b[..used]` into `2^i * 5^j`, returning
/// [`DynamicDecimalError::NonTerminating`] if any prime factor other than 2 or 5 remains.
fn factor_denominator(
  mut b: WorkBuf<u64>,
  mut used: usize,
) -> Result<(u32, u32), DynamicDecimalError> {
  let twos = trailing_zero_bits(&b[..used]);
  shr_bits_in_place(&mut b, &mut used, twos);
  let i = u32::try_from(twos).map_err(|_| DynamicDecimalError::OutOfRange)?;

  let mut j = 0_u32;
  if used > 0 && divisible_by_5_slice(&b[..used]) {
    let mut saved = space(used)?;
    while used > 1 || (used == 1 && b[0] >= FIVE_CHUNK_U64) {
      if !divisible_by_5_slice(&b[..used]) {
        break;
      }
      saved[..used].copy_from_slice(&b[..used]);
      let (next_used, rem) = int::unsigned::b64::div_rem_chunk_assign(&mut b, used, FIVE_CHUNK_U64);
      if rem == 0 {
        used = next_used;
        j += 27;
      } else {
        b[..used].copy_from_slice(&saved[..used]);
        break;
      }
    }
    while used > 0 && divisible_by_5_slice(&b[..used]) {
      let (next_used, rem) = int::unsigned::b64::div_rem_chunk_assign(&mut b, used, 5);
      debug_assert_eq!(rem, 0);
      used = next_used;
      j += 1;
    }
  }

  if used != 1 || b[0] != 1 {
    return Err(DynamicDecimalError::NonTerminating);
  }
  Ok((i, j))
}

/// Multiplies `mag[..*used]` in place by `5^exp`, stopping early if bit length exceeds `max_bits`.
fn mul_pow5_bounded(
  buf: &mut WorkBuf<u64>,
  used: &mut usize,
  mut exp: u32,
  max_bits: u64,
) -> Result<(), DynamicDecimalError> {
  if *used == 0 || exp == 0 {
    return Ok(());
  }
  // 5^1000 > 2^2321, so reject guaranteed overflow before iterating.
  let min_added = (u64::from(exp) * 2321) / 1000;
  if (bit_length(&buf[..*used]) - 1).saturating_add(min_added) >= max_bits {
    return Err(DynamicDecimalError::OutOfRange);
  }
  while exp > 0 {
    let step = exp.min(27);
    let factor = 5_u64.pow(step);
    let carry = int::unsigned::b64::scale_assign(&mut buf[..*used], factor);
    if carry != 0 {
      let next_used = used.checked_add(1).ok_or(DynamicDecimalError::OutOfRange)?;
      ensure(buf, *used, next_used)?;
      buf[*used] = carry;
      *used = next_used;
    }
    if bit_length(&buf[..*used]) > max_bits {
      return Err(DynamicDecimalError::OutOfRange);
    }
    exp -= step;
  }
  Ok(())
}

/// Computes the exact terminating quotient `(a / b)` at the minimal scale `>= a_scale - b_scale`.
pub(crate) fn exact_ratio(
  lhs: (bool, &[u64], i32),
  rhs: (bool, &[u64], i32),
  max_digits: u32,
) -> Result<(Growable, i32), DynamicDecimalError> {
  let (a_neg, a, a_scale) = lhs;
  let (b_neg, b, b_scale) = rhs;
  let a = trim_slice(a);
  let b = trim_slice(b);
  if b.is_empty() {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  if a.is_empty() {
    let scale = i32::try_from(i64::from(a_scale) - i64::from(b_scale))
      .map_err(|_| DynamicDecimalError::ScaleOutOfRange)?;
    return Ok((Growable::zero(), scale));
  }

  let (g, g_used) = gcd(a, b)?;
  let (mut a_red, mut a_red_used, b_red, b_red_used) = if g_used == 1 && g[0] == 1 {
    let mut ac = space(a.len())?;
    ac.copy_from_slice(a);
    let mut bc = space(b.len())?;
    bc.copy_from_slice(b);
    (ac, a.len(), bc, b.len())
  } else {
    let (aq, aq_used, _, ar_used) = divide(a, &g[..g_used])?;
    debug_assert_eq!(ar_used, 0);
    let (bq, bq_used, _, br_used) = divide(b, &g[..g_used])?;
    debug_assert_eq!(br_used, 0);
    (aq, aq_used, bq, bq_used)
  };

  let (i, j) = factor_denominator(b_red, b_red_used)?;
  let l = i.max(j);
  let final_scale = i32::try_from(i64::from(a_scale) - i64::from(b_scale) + i64::from(l))
    .map_err(|_| DynamicDecimalError::ScaleOutOfRange)?;

  let max_bits = (u64::from(max_digits) * 3322).div_ceil(1000);
  if l > i {
    let extra_twos = u64::from(l - i);
    if bit_length(&a_red[..a_red_used]).saturating_add(extra_twos) > max_bits {
      return Err(DynamicDecimalError::OutOfRange);
    }
    shl_bits_assign(&mut a_red, &mut a_red_used, extra_twos)?;
  } else if l > j {
    mul_pow5_bounded(&mut a_red, &mut a_red_used, l - j, max_bits)?;
  }

  if !fits_decimal(&a_red[..a_red_used], max_digits)? {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok((
    Growable::from_parts_raw(a_neg ^ b_neg, a_red_used, a_red),
    final_scale,
  ))
}

/// Returns `floor(log10(a / b))` for trimmed positive magnitudes `a` and `b`.
fn order_ratio(a: &[u64], b: &[u64]) -> Result<i64, DynamicDecimalError> {
  let la = count_digits(a)?;
  let lb = count_digits(b)?;
  let f = i64::from(la) - i64::from(lb);
  let smaller = if f == 0 {
    matches!(cmp_mag(a, b), Ordering::Less)
  } else if f > 0 {
    let gap = f as u32;
    let cap = room(la)?.max(b.len());
    let mut scaled_b = space(cap)?;
    scaled_b[..b.len()].copy_from_slice(b);
    let mut used = b.len();
    mul_pow10_assign(&mut scaled_b, &mut used, gap)?;
    matches!(cmp_mag(a, &scaled_b[..used]), Ordering::Less)
  } else {
    let gap = (-f) as u32;
    let cap = room(lb)?.max(a.len());
    let mut scaled_a = space(cap)?;
    scaled_a[..a.len()].copy_from_slice(a);
    let mut used = a.len();
    mul_pow10_assign(&mut scaled_a, &mut used, gap)?;
    matches!(cmp_mag(&scaled_a[..used], b), Ordering::Less)
  };
  Ok(if smaller { f - 1 } else { f })
}

/// Divides `lhs` by `rhs` and rounds once to precisely `digits` significant digits under `mode`.
pub(crate) fn significant_ratio(
  lhs: (bool, &[u64], i32),
  rhs: (bool, &[u64], i32),
  digits: NonZeroU32,
  mode: RoundingMode,
  max_digits: u32,
) -> Result<(Growable, i32), DynamicDecimalError> {
  let (a_neg, a, a_scale) = lhs;
  let (b_neg, b, b_scale) = rhs;
  let a = trim_slice(a);
  let b = trim_slice(b);
  if b.is_empty() {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  let p = digits.get();
  if p > max_digits {
    return Err(DynamicDecimalError::OutOfRange);
  }
  if a.is_empty() {
    return Ok((Growable::zero(), 0));
  }

  let neg = a_neg ^ b_neg;
  let order = order_ratio(a, b)?;
  let k = i64::from(p) - 1 - order;
  let mut target_scale = i64::from(a_scale) - i64::from(b_scale) + k;
  let (mut q, mut q_used) = quotient_raw_growable(neg, a, b, k, Some(mode), max_digits)?;
  if count_digits(&q[..q_used])? > p {
    // Rounding carried to 10^p: drop one zero to 10^(p - 1) and decrease scale by 1.
    let (next_used, rem10) = take19(&mut q, q_used, 1);
    debug_assert_eq!(rem10, 0);
    q_used = next_used;
    target_scale -= 1;
  }

  let checked_scale =
    i32::try_from(target_scale).map_err(|_| DynamicDecimalError::ScaleOutOfRange)?;
  if !fits_decimal(&q[..q_used], max_digits)? {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok((Growable::from_parts_raw(neg, q_used, q), checked_scale))
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Computes the exact terminating decimal quotient `self / rhs`, adding only the minimal
  /// fractional places beyond `self.scale() - rhs.scale()` required for termination.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero,
  /// [`DynamicDecimalError::NonTerminating`] if the reduced denominator has any prime factor other
  /// than 2 or 5, [`DynamicDecimalError::ScaleOutOfRange`] if the required scale lies outside
  /// `i32`, or [`DynamicDecimalError::OutOfRange`] if the exact coefficient exceeds `DIGITS`
  /// digits.
  pub fn div_exact(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
    let (coeff, scale) = exact_ratio(
      (
        self.coefficient.is_negative(),
        self.coefficient.live(),
        self.scale,
      ),
      (
        rhs.coefficient.is_negative(),
        rhs.coefficient.live(),
        rhs.scale,
      ),
      Self::DIGITS,
    )?;
    Ok(Self::from_valid_parts(coeff, scale))
  }

  /// Returns `Some(self / rhs)` when the exact terminating quotient fits, or `None` otherwise.
  #[must_use]
  #[inline]
  pub fn checked_div_exact(&self, rhs: &Self) -> Option<Self> {
    self.div_exact(rhs).ok()
  }

  /// Divides `self` by `rhs` and rounds once to precisely `digits` coefficient digits under `mode`
  /// (returning `0` at scale `0` when `self` is zero).
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero,
  /// [`DynamicDecimalError::OutOfRange`] if `digits.get() > DIGITS`, or
  /// [`DynamicDecimalError::ScaleOutOfRange`] if the post-carry scale lies outside `i32`.
  pub fn div_significant(
    &self,
    rhs: &Self,
    digits: NonZeroU32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError> {
    let (coeff, scale) = significant_ratio(
      (
        self.coefficient.is_negative(),
        self.coefficient.live(),
        self.scale,
      ),
      (
        rhs.coefficient.is_negative(),
        rhs.coefficient.live(),
        rhs.scale,
      ),
      digits,
      mode,
      Self::DIGITS,
    )?;
    Ok(Self::from_valid_parts(coeff, scale))
  }
}
