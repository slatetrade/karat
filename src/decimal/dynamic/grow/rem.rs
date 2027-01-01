//! Exact truncating remainder (`try_rem`, `checked_rem`), single-round tick quantization
//! (`quantize`), and exact tick divisibility (`is_multiple_of`) for
//! [`DynamicDecimal<D, Growable>`].

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  div::{divide_in_place, with_division, with_quotient},
  mul::full_product,
  ops::{from_stage, stage_rem},
  words::{bit_length, fits_decimal, pow10_bits, scaled_bits, trim_slice, trimmed_len, with_space},
};
use crate::{
  DynamicDecimal, DynamicDecimalError, RoundingMode, int::unsigned::b64, width::Canonical,
};

/// Shifts a remainder back by the bits by which its division has shifted it, and trims it.
fn shift_back(rem: &mut [u64], shift: u32) -> &[u64] {
  if shift > 0 {
    b64::shr_assign(rem, shift);
  }
  trim_slice(rem)
}

/// Puts the remainder of `x * y` by `den`, or of ten times that, into `num[..den.len()]`.
///
/// `x` and `y` are as long as `den`, whose top bit is set or which is one word. `num` has at least
/// two words more than the product.
fn reduce_product(num: &mut [u64], x: &[u64], y: &[u64], ten: bool, den: &mut [u64]) {
  let len = 2 * den.len();
  let (product, above) = num.split_at_mut(len);
  b64::multiply_basecase(product, x, y);
  above[0] = if ten {
    b64::scale_assign(product, 10)
  } else {
    0
  };
  above[1] = 0;
  let used = trimmed_len(&num[..=len]);
  if used > 0 {
    divide_in_place(&mut num[..len + 2], used, den);
  }
}

/// Calls `f` with the magnitude of the remainder of `a` by `b` at the finer of their scales, for
/// trimmed magnitudes, of which `b` is not zero. `f` runs while working space is taken, so it asks
/// for none itself.
pub(super) fn with_remainder<T>(
  (a, a_scale): (&[u64], i32),
  (b, b_scale): (&[u64], i32),
  f: impl FnOnce(&[u64]) -> T,
) -> Result<T, DynamicDecimalError> {
  let gap = a_scale.abs_diff(b_scale);
  if a_scale >= b_scale {
    // With more bits than `a`, the scaled divisor leaves `a` itself, which can be zero.
    if scaled_bits(b, gap) - 1 > bit_length(a) {
      return Ok(f(a));
    }
    return with_division((a, 0), (b, gap), |rem, _, _, shift| {
      Ok(f(shift_back(rem, shift)))
    });
  }
  if a.is_empty() || *b == [1] {
    return Ok(f(&[]));
  }
  // Either `a` gets its zeros, or `10^gap` is taken modulo `b`, whichever needs fewer words, give
  // or take two. The gap can be `2^32 - 1`.
  let (n, m) = (a.len(), b.len());
  let room = n.max(2 * m + 1) + 1;
  let scaled = scaled_bits(a, gap).div_ceil(64).max(m as u64) + m as u64 + 2;
  if scaled <= (room + 3 * m) as u64 {
    return with_division((a, gap), (b, 0), |rem, _, _, shift| {
      Ok(f(shift_back(rem, shift)))
    });
  }
  with_space(room + 3 * m, |words| {
    let (num, rest) = words.split_at_mut(room);
    let (den, rest) = rest.split_at_mut(m);
    let (start, power) = rest.split_at_mut(m);
    num[..n].copy_from_slice(a);
    den.copy_from_slice(b);
    // From here on `den` is `b` shifted to the left, and so is the remainder of `a` by it. The
    // power is taken modulo the shifted `den` too, so that the last product has the shift once.
    let shift = divide_in_place(num, n, den);
    start.copy_from_slice(&num[..m]);
    power[0] = 10;
    for bit in (0..gap.ilog2()).rev() {
      // `num` starts with the last remainder, of `a` or of a power. If that is zero, so is the
      // result.
      if trimmed_len(&num[..m]) == 0 {
        return Ok(f(&[]));
      }
      reduce_product(num, power, power, (gap >> bit) & 1 != 0, den);
      power.copy_from_slice(&num[..m]);
    }
    reduce_product(num, start, power, false, den);
    Ok(f(shift_back(&mut num[..m], shift)))
  })
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Computes the exact truncating remainder `self % rhs` at `max(self.scale(), rhs.scale())`,
  /// carrying the sign of `self` when nonzero.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero.
  pub fn try_rem(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
    from_stage(|words| stage_rem(self, rhs, words))
  }

  /// Returns `Some(self % rhs)` or `None` if `rhs` is zero.
  #[must_use]
  #[inline]
  pub fn checked_rem(&self, rhs: &Self) -> Option<Self> {
    self.try_rem(rhs).ok()
  }

  /// Rounds `self` once to a multiple of a strictly positive `step` under `mode`, returning the
  /// result at `step.scale()`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::InvalidStep`] if `step <= 0` (even when `self` is zero), or
  /// [`DynamicDecimalError::OutOfRange`] if the quantized multiple exceeds `DIGITS` coefficient
  /// digits.
  pub fn quantize(&self, step: &Self, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
    if step.is_zero() || step.is_negative() {
      return Err(DynamicDecimalError::InvalidStep);
    }
    if self.is_zero() {
      return Ok(Self::from_valid_parts(Growable::zero(), step.scale));
    }
    let neg = self.coefficient.is_negative();
    let unit = step.coefficient.live();
    let (value, _) = with_quotient(
      neg,
      self.coefficient.live(),
      unit,
      i64::from(step.scale) - i64::from(self.scale),
      Some(mode),
      Self::DIGITS,
      |quotient| {
        // A product has as many bits as its factors have together, or one less.
        if bit_length(quotient) + bit_length(unit) - 1 > pow10_bits(Self::DIGITS) {
          return Err(DynamicDecimalError::OutOfRange);
        }
        let (product, used) = full_product(quotient, unit)?;
        Ok(Growable::from_parts_raw(neg, used, product))
      },
    )?;
    // The step is at least one unit, so that a quotient above the limit has a product above it.
    if !fits_decimal(value.live(), Self::DIGITS)? {
      return Err(DynamicDecimalError::OutOfRange);
    }
    Ok(Self::from_valid_parts(value, step.scale))
  }

  /// Returns `true` if `step > 0` and `self` is an exact integer multiple of `step`.
  #[must_use]
  pub fn is_multiple_of(&self, step: &Self) -> bool {
    let (a, b) = (self.coefficient.live(), step.coefficient.live());
    step.is_positive()
      && with_remainder((a, self.scale), (b, step.scale), |rem| rem.is_empty())
        .expect("aligned remainder fits allocation")
  }
}
