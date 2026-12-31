//! Shared generators and shrinking chains for [`DynamicDecimal`], `GrowingDecimal`, and
//! [`Scaled`](crate::Scaled).

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
use crate::RoundingMode;
use crate::{DynamicDecimal, decimal::is_growing, traits::VariableScale};

use super::Source;

/// Default upper bound on generated coefficient digits (and scale cap) for `GrowingDecimal`.
pub(crate) const GROWING_SMALL_CAP: u32 = 100;

/// Extended upper bound on generated coefficient digits (1/8 of draws) for `GrowingDecimal`.
pub(crate) const GROWING_LARGE_CAP: u32 = 1000;

/// Maximum fixed-width `DynamicDecimal` digit count (`u1024` holds 308 digits).
const MAX_FIXED_DIGITS: u32 = 308;

/// Stack buffer size for fixed-width dynamic decimal text: sign (1) + 308 digits + `e-616` (5)
/// plus headroom.
const FIXED_TEXT_BUF: usize = 320;

/// Stack buffer size for large `GrowingDecimal` text: sign (1) + 1000 digits + `e-200` (5) plus
/// headroom.
const GROWING_TEXT_BUF: usize = 1024;

/// Draws a [`DynamicDecimal<D, R>`](DynamicDecimal) using `source`, preserving both coefficient
/// and scale.
///
/// For `GrowingDecimal`, the digit cap is `min(DIGITS, 100)` with probability 7/8 and
/// `min(DIGITS, 1000)` with probability 1/8, and the scale cap is `min(DIGITS, 100)`.
/// When `source` returns `0` for every choice (such as empty `arbitrary` input), this produces
/// `0` at scale `0`.
pub(crate) fn dynamic_decimal<D, R>(source: &mut impl Source) -> DynamicDecimal<D, R>
where
  DynamicDecimal<D, R>: VariableScale,
{
  let digits = DynamicDecimal::<D, R>::DIGITS;
  let growing = is_growing::<DynamicDecimal<D, R>>();
  let cap = if growing {
    if digits > GROWING_SMALL_CAP {
      if source.below(8) < 7 {
        GROWING_SMALL_CAP
      } else if digits < GROWING_LARGE_CAP {
        digits
      } else {
        GROWING_LARGE_CAP
      }
    } else {
      digits
    }
  } else {
    digits
  };
  let scale_cap = if growing && digits > GROWING_SMALL_CAP {
    GROWING_SMALL_CAP
  } else {
    digits
  };

  if cap <= MAX_FIXED_DIGITS {
    let mut buf = [0u8; FIXED_TEXT_BUF];
    generate_into(source, cap, scale_cap, &mut buf)
  } else {
    generate_large(source, cap, scale_cap)
  }
}

/// Out-of-line helper so fixed-width callers never reserve a 1 KiB buffer on their stack frame.
#[inline(never)]
fn generate_large<D, R>(source: &mut impl Source, cap: u32, scale_cap: u32) -> DynamicDecimal<D, R>
where
  DynamicDecimal<D, R>: VariableScale,
{
  let mut buf = [0u8; GROWING_TEXT_BUF];
  generate_into(source, cap, scale_cap, &mut buf)
}

/// Writes a generated decimal into `buf` and parses it into `DynamicDecimal<D, R>`.
fn generate_into<D, R>(
  source: &mut impl Source,
  cap: u32,
  scale_cap: u32,
  buf: &mut [u8],
) -> DynamicDecimal<D, R>
where
  DynamicDecimal<D, R>: VariableScale,
{
  let cap_usize = cap as usize;
  let digits = &mut buf[1..1 + cap_usize];
  let len = if source.below(8) == 0 {
    write_edge(source, cap, digits)
  } else {
    write_digit_wise(source, cap, digits)
  };

  let is_zero = len == 1 && buf[1] == b'0';
  let negative = DynamicDecimal::<D, R>::SIGNED && !is_zero && source.below(2) == 1;

  // `source.below(8) < 7` (probability 7/8) includes `0`, so empty data chooses scale `0`.
  let scale: i32 = if source.below(8) < 7 {
    source.below_wide(scale_cap + 1) as i32
  } else {
    let span = scale_cap * 3 + 1;
    -(scale_cap as i32) + source.below_wide(span) as i32
  };

  let start = if negative {
    buf[0] = b'-';
    0
  } else {
    1
  };
  let mut end = 1 + len;
  if scale != 0 {
    buf[end] = b'e';
    end += 1;
    // `scale` lies in `-308..=616`, so `-scale` never overflows `i32`.
    let exp = -scale;
    if exp < 0 {
      buf[end] = b'-';
      end += 1;
    }
    end += write_u32_decimal(exp.unsigned_abs(), &mut buf[end..]);
  }
  let text = core::str::from_utf8(&buf[start..end]).expect("generated decimal text is ASCII");
  DynamicDecimal::<D, R>::parse(text).expect("generated dynamic decimal is valid")
}

/// Writes an edge coefficient magnitude into `digits[..]` and returns its length (`1..=cap`).
///
/// Edge kind `0` is `"0"`, so empty `arbitrary` input yields zero.
fn write_edge(source: &mut impl Source, cap: u32, digits: &mut [u8]) -> usize {
  let count = if cap >= 2 { 7 } else { 6 };
  match source.below(count) {
    // 0
    0 => {
      digits[0] = b'0';
      1
    }
    // 1
    1 => {
      digits[0] = b'1';
      1
    }
    // All nines (`10^cap - 1`)
    2 => {
      let n = cap as usize;
      digits[..n].fill(b'9');
      n
    }
    // Power of ten (`10^k` for `k` in `0..cap`)
    3 => {
      let k = source.below_wide(cap) as usize;
      digits[0] = b'1';
      digits[1..=k].fill(b'0');
      k + 1
    }
    // `k` nines (`10^k - 1` for `k` in `1..=cap`)
    4 => {
      let k = 1 + source.below_wide(cap) as usize;
      digits[..k].fill(b'9');
      k
    }
    // Half: `5 * 10^k` for `k` in `0..cap`
    5 => {
      let k = source.below_wide(cap) as usize;
      digits[0] = b'5';
      digits[1..=k].fill(b'0');
      k + 1
    }
    // Half: `15 * 10^k` for `k` in `0..cap - 1` (only when `cap >= 2`)
    _ => {
      let k = source.below_wide(cap - 1) as usize;
      digits[0] = b'1';
      digits[1] = b'5';
      digits[2..2 + k].fill(b'0');
      k + 2
    }
  }
}

/// Writes a digit-wise coefficient magnitude of uniform length `1..=cap` into `digits[..]`,
/// zeroing a uniform number of trailing digits (fewer than `len`) with probability 1/4.
fn write_digit_wise(source: &mut impl Source, cap: u32, digits: &mut [u8]) -> usize {
  let len = 1 + source.below_wide(cap) as usize;
  let first = if len >= 2 {
    1 + source.below(9)
  } else {
    source.below(10)
  };
  digits[0] = b'0' + first as u8;
  for byte in &mut digits[1..len] {
    *byte = b'0' + source.below(10) as u8;
  }
  if source.below(4) == 0 {
    let zeros = source.below_wide(len as u32) as usize;
    digits[len - zeros..len].fill(b'0');
  }
  len
}

/// Formats a positive `u32` as ASCII decimal digits into `out`, returning the bytes written.
fn write_u32_decimal(mut value: u32, out: &mut [u8]) -> usize {
  let mut tmp = [0u8; 10];
  let mut i = tmp.len();
  while value > 0 {
    i -= 1;
    tmp[i] = b'0' + (value % 10) as u8;
    value /= 10;
  }
  let len = tmp.len() - i;
  out[..len].copy_from_slice(&tmp[i..]);
  len
}

/// Draws a presentation scale for [`Scaled`](crate::Scaled): uniform in `0..=fraction` with
/// probability 7/8, else uniform in `fraction..=min(fraction + 8, u16::MAX)`.
///
/// When `source` returns `0` for every choice, this returns `0`.
pub(crate) fn scaled_scale(fraction: u32, source: &mut impl Source) -> u16 {
  let base = if fraction > u16::MAX as u32 {
    u16::MAX as u32
  } else {
    fraction
  };
  if source.below(8) < 7 {
    source.below_wide(base + 1) as u16
  } else {
    let ext_hi = if base.saturating_add(8) > u16::MAX as u32 {
      u16::MAX as u32
    } else {
      base + 8
    };
    (base + source.below_wide(ext_hi - base + 1)) as u16
  }
}

/// Complexity key ordering shrink candidates strictly simpler than their source:
/// `(nonzero, negative, coefficient_digits, |scale|, scale < 0)`.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
fn complexity<D, R>(value: &DynamicDecimal<D, R>) -> (bool, bool, u32, u32, bool)
where
  DynamicDecimal<D, R>: VariableScale,
{
  let scale = value.scale();
  (
    !value.is_zero(),
    value.is_negative(),
    value.coefficient_digits(),
    scale.unsigned_abs(),
    scale < 0,
  )
}

/// Returns `true` when `candidate` is strictly simpler than `original`.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
pub(crate) fn is_simpler<D, R>(
  candidate: &DynamicDecimal<D, R>,
  original: &DynamicDecimal<D, R>,
) -> bool
where
  DynamicDecimal<D, R>: VariableScale,
{
  complexity(candidate) < complexity(original)
}

/// Shared shrinking candidate list for [`DynamicDecimal<D, R>`](DynamicDecimal) and
/// `GrowingDecimal`:
///
/// 1. `0` at scale `0`;
/// 2. the magnitude of a negative value;
/// 3. the same coefficient at scale `0`;
/// 4. the value truncated toward zero to its first `1, 2, ..., d - 1` digits, with the scale
///    lowered by the digits dropped (`rescale` with [`RoundingMode::Down`]).
///
/// Candidates that are not strictly simpler or whose lowered scale does not fit `i32` are skipped,
/// and the value itself is never yielded.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
pub(crate) struct DynamicChain<D, R> {
  value: DynamicDecimal<D, R>,
  digits: u32,
  #[cfg(feature = "quickcheck")]
  next: u32,
}

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
impl<D, R> DynamicChain<D, R>
where
  DynamicDecimal<D, R>: VariableScale,
{
  /// Returns the shrink chain for `value`.
  pub(crate) fn new(value: DynamicDecimal<D, R>) -> Self {
    let digits = value.coefficient_digits();
    Self {
      value,
      digits,
      #[cfg(feature = "quickcheck")]
      next: 0,
    }
  }

  /// Finds the next valid candidate at or after `slot`, returning `(found_slot, candidate)`.
  pub(crate) fn next_from(&self, mut slot: u32) -> Option<(u32, DynamicDecimal<D, R>)> {
    let max_slot = 2 + self.digits.saturating_sub(1);
    while slot <= max_slot {
      match slot {
        0 => {
          if !(self.value.is_zero() && self.value.scale() == 0) {
            return Some((0, <DynamicDecimal<D, R> as VariableScale>::zero()));
          }
        }
        1 => {
          if self.value.is_negative() {
            let cand = self.value.abs();
            if is_simpler(&cand, &self.value) {
              return Some((1, cand));
            }
          }
        }
        2 => {
          if !self.value.is_zero() && self.value.scale() != 0 {
            if let Ok(cand) = <DynamicDecimal<D, R> as VariableScale>::from_parts(
              <DynamicDecimal<D, R> as VariableScale>::as_repr(&self.value).clone(),
              0,
            ) {
              if is_simpler(&cand, &self.value) {
                return Some((2, cand));
              }
            }
          }
        }
        _ => {
          let keep = slot - 2;
          let cut = self.digits - keep;
          if let Ok(cut_i32) = i32::try_from(cut) {
            if let Some(target_scale) = self.value.scale().checked_sub(cut_i32) {
              if let Ok(cand) = self.value.rescale(target_scale, RoundingMode::Down) {
                if is_simpler(&cand, &self.value) {
                  return Some((slot, cand));
                }
              }
            }
          }
        }
      }
      slot += 1;
    }
    None
  }
}

#[cfg(feature = "quickcheck")]
impl<D, R> Iterator for DynamicChain<D, R>
where
  DynamicDecimal<D, R>: VariableScale,
{
  type Item = DynamicDecimal<D, R>;

  fn next(&mut self) -> Option<Self::Item> {
    let (found, cand) = self.next_from(self.next)?;
    self.next = found + 1;
    Some(cand)
  }
}

#[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
mod tests;
