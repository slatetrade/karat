//! Crate-private helpers and exact integer endpoints ([`DecimalInteger`]) supporting
//! [`DynamicDecimal`](crate::DynamicDecimal).

#[cfg(any(feature = "std", feature = "alloc"))]
use std::boxed::Box;

use super::{
  Int, Uint,
  cast::{CastSource, CheckedTarget},
};
use crate::{
  DynamicDecimalError, int,
  layout::Token,
  width::{FitsBits, IntCore, IntRepr, UintCore, UintRepr},
};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::{
  int::work::WorkBuf,
  width::{ArrayLimb, ArrayRepr, FillsRepr},
};

#[cfg(any(feature = "std", feature = "alloc"))]
impl<B, L, const N: usize> Int<B, Box<[L; N]>>
where
  B: FillsRepr<[L; N]>,
  L: ArrayLimb,
  [L; N]: ArrayRepr,
{
  /// Copies already validated limbs into this boxed integer's existing allocation in place.
  #[inline]
  pub(crate) fn store_checked(&mut self, limbs: &[L; N]) {
    IntCore::set_inline(&mut self.repr, limbs, Token::new());
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<B, L, const N: usize> Uint<B, Box<[L; N]>>
where
  B: FillsRepr<[L; N]>,
  L: ArrayLimb,
  [L; N]: ArrayRepr,
{
  /// Copies already validated limbs into this boxed integer's existing allocation in place.
  #[inline]
  pub(crate) fn store_checked(&mut self, limbs: &[L; N]) {
    UintCore::set_inline(&mut self.repr, limbs, Token::new());
  }
}

/// Returns the minimal used word count of `mag` with high zero words trimmed.
#[inline]
const fn trimmed_len(mag: &[u64]) -> usize {
  let mut used = mag.len();
  while used > 0 && mag[used - 1] == 0 {
    used -= 1;
  }
  used
}

/// Checks whether `(-1)^negative * mag` fits in an integer of `bits` bits with sign `signed`.
///
/// Uses bit-length and single-bit equality without unchecked shifts:
/// - `bits == 0` admits zero only;
/// - unsigned (`bits > 0`) requires `mag < 2^bits`;
/// - signed positive (`bits > 0`) requires `mag < 2^(bits - 1)`;
/// - signed negative (`bits > 0`) requires `mag <= 2^(bits - 1)`.
fn fits_bits_mag(negative: bool, mag: &[u64], bits: u32, signed: bool) -> bool {
  let used = trimmed_len(mag);
  if used == 0 {
    return true;
  }
  if bits == 0 {
    return false;
  }
  let top = mag[used - 1];
  let bit_len = ((used - 1) as u64) * 64 + u64::from(64 - top.leading_zeros());
  if !signed {
    return bit_len <= u64::from(bits);
  }
  let lim = u64::from(bits - 1);
  if !negative {
    return bit_len <= lim;
  }
  if bit_len <= lim {
    return true;
  }
  if bit_len > lim + 1 {
    return false;
  }
  let top_word = (lim / 64) as usize;
  let top_bit = (lim % 64) as u32;
  if mag[top_word] != (1_u64 << top_bit) {
    return false;
  }
  mag[..top_word].iter().all(|&w| w == 0)
}

/// Builds a [`CheckedTarget`] from validated unsigned magnitude words and sign by supplying
/// two's-complement words to [`CheckedTarget::from_words_filled`].
fn build_from_validated_words<T: CheckedTarget>(
  negative: bool,
  mag: &[u64],
) -> Result<T, DynamicDecimalError> {
  let used = trimmed_len(mag);
  if used == 0 {
    return <T as CheckedTarget>::from_words_filled(|_| 0, 0, false)
      .ok_or(DynamicDecimalError::OutOfRange);
  }
  if !negative {
    return <T as CheckedTarget>::from_words_filled(|i| mag[i], used, false)
      .ok_or(DynamicDecimalError::OutOfRange);
  }
  let first = mag[..used].iter().position(|&w| w != 0).unwrap_or(used);
  <T as CheckedTarget>::from_words_filled(
    |i| {
      if i < first {
        0
      } else if i == first {
        mag[i].wrapping_neg()
      } else {
        !mag[i]
      }
    },
    used,
    true,
  )
  .ok_or(DynamicDecimalError::OutOfRange)
}

/// Checks exact sign, truncated magnitude against target bit width, and discarded tail before
/// building `T`.
fn build_integer_direct<T: CheckedTarget>(
  negative: bool,
  mag: &[u64],
  lost: bool,
) -> Result<T, DynamicDecimalError> {
  let signed = <T as CheckedTarget>::SIGNED;
  if negative && !signed {
    return Err(DynamicDecimalError::Negative);
  }
  let bits = <T as CheckedTarget>::BITS;
  if !fits_bits_mag(negative, mag, bits, signed) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  if lost {
    return Err(DynamicDecimalError::Inexact);
  }
  build_from_validated_words(negative, mag)
}

/// Expands a nonzero fixed magnitude `mag16 * 10^k` (`k >= 1`) in the target's unsigned inline
/// magnitude `M` via [`UintCore::read_base`].
fn expand_into_inline<T: CheckedTarget, M: UintCore>(
  negative: bool,
  mag16: &[u64; 16],
  used: usize,
  k: u64,
) -> Result<T, DynamicDecimalError> {
  let signed = <T as CheckedTarget>::SIGNED;
  if negative && !signed {
    return Err(DynamicDecimalError::Negative);
  }
  let bits = <T as CheckedTarget>::BITS;
  // Since `k >= 1`, `mag * 10^k` is divisible by 5 and can never equal `2^(bits - 1)`.
  let limit_bits = if signed { bits.saturating_sub(1) } else { bits };
  if limit_bits == 0 || k.saturating_mul(3) >= u64::from(limit_bits) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  if !fits_bits_mag(false, &mag16[..used], limit_bits, false) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let mut dec_buf = [0_u8; 310];
  let start = int::unsigned::b64::write_digits_into(mag16, &mut dec_buf);
  let digits = dec_buf[start..]
    .iter()
    .map(|&b| u64::from(b - b'0'))
    .chain((0..k).map(|_| 0_u64));
  let expanded = M::read_base(digits, 10, true, limit_bits, Token::new())
    .ok_or(DynamicDecimalError::OutOfRange)?;
  let nwords = limit_bits.div_ceil(64) as usize;
  if !negative {
    return <T as CheckedTarget>::from_words_filled(
      |i| M::word(&expanded, i, Token::new()),
      nwords,
      false,
    )
    .ok_or(DynamicDecimalError::OutOfRange);
  }
  let mut first = 0;
  while first < nwords && M::word(&expanded, first, Token::new()) == 0 {
    first += 1;
  }
  <T as CheckedTarget>::from_words_filled(
    |i| {
      if i < first {
        0
      } else if i == first {
        M::word(&expanded, i, Token::new()).wrapping_neg()
      } else {
        !M::word(&expanded, i, Token::new())
      }
    },
    nwords,
    true,
  )
  .ok_or(DynamicDecimalError::OutOfRange)
}

/// Expands a nonzero fixed magnitude `mag * 10^k` (`k >= 1`) into a guarded [`WorkBuf`] word
/// accumulator for heap integer targets, avoiding width-sized stack copies.
#[cfg(any(feature = "std", feature = "alloc"))]
fn expand_into_heap<T: CheckedTarget>(
  negative: bool,
  mag: &[u64],
  k: u64,
) -> Result<T, DynamicDecimalError> {
  let signed = <T as CheckedTarget>::SIGNED;
  if negative && !signed {
    return Err(DynamicDecimalError::Negative);
  }
  let bits = <T as CheckedTarget>::BITS;
  // Since `k >= 1`, `mag * 10^k` is divisible by 5 and can never equal `2^(bits - 1)`.
  let limit_bits = if signed { bits.saturating_sub(1) } else { bits };
  if limit_bits == 0 || k.saturating_mul(3) >= u64::from(limit_bits) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let used = trimmed_len(mag);
  if !fits_bits_mag(false, &mag[..used], limit_bits, false) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let nwords = limit_bits.div_ceil(64) as usize;
  let bytes = nwords
    .checked_mul(size_of::<u64>())
    .ok_or(DynamicDecimalError::OutOfRange)?;
  if bytes > isize::MAX as usize {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let mut acc = WorkBuf::new(std::vec![0_u64; nwords]);
  acc[..used].copy_from_slice(&mag[..used]);
  let tail = limit_bits % 64;
  let mut rem_k = k;
  while rem_k > 0 {
    let chunk = if rem_k > 19 { 19 } else { rem_k as u32 };
    let carry = int::unsigned::b64::scale_assign(&mut acc, int::u64::pow10(chunk));
    if carry != 0 || (tail != 0 && (acc[nwords - 1] >> tail) != 0) {
      return Err(DynamicDecimalError::OutOfRange);
    }
    rem_k -= u64::from(chunk);
  }
  build_from_validated_words(negative, &acc)
}

/// Reads `(negative, magnitude_words_16, used_len)` from any [`CastSource`], rejecting negative
/// values for unsigned destinations first and rejecting any nonzero word at index `>= 16`.
fn read_magnitude_words<S: CastSource>(
  x: &S,
  dst_signed: bool,
) -> Result<(bool, [u64; 16], usize), DynamicDecimalError> {
  let bits = <S as CastSource>::BITS;
  if bits == 0 {
    return Ok((false, [0; 16], 0));
  }
  let nwords = bits.div_ceil(64) as usize;
  let signed = <S as CastSource>::SIGNED;
  let negative = signed && <S as CastSource>::word(x, nwords) != 0;
  if negative && !dst_signed {
    return Err(DynamicDecimalError::Negative);
  }
  let mut out = [0_u64; 16];
  let mut used = 0_usize;
  if !negative {
    for (i, slot) in out.iter_mut().enumerate().take(nwords) {
      let w = <S as CastSource>::word(x, i);
      if w != 0 {
        *slot = w;
        used = i + 1;
      }
    }
    for i in 16..nwords {
      if <S as CastSource>::word(x, i) != 0 {
        return Err(DynamicDecimalError::OutOfRange);
      }
    }
  } else {
    let mut seen_nonzero = false;
    for (i, slot) in out.iter_mut().enumerate().take(nwords) {
      let w = <S as CastSource>::word(x, i);
      let mag_w = if !seen_nonzero {
        if w == 0 {
          0
        } else {
          seen_nonzero = true;
          w.wrapping_neg()
        }
      } else {
        !w
      };
      if mag_w != 0 {
        *slot = mag_w;
        used = i + 1;
      }
    }
    let expected_tail = if seen_nonzero { u64::MAX } else { 0 };
    for i in 16..nwords {
      if <S as CastSource>::word(x, i) != expected_tail {
        return Err(DynamicDecimalError::OutOfRange);
      }
    }
  }
  Ok((if used == 0 { false } else { negative }, out, used))
}

/// Reads `(negative, guarded_words, used_len)` from any [`CastSource`] for growing decimal import,
/// rejecting sign mismatches and lengths above `max_words` before allocating.
/// Computes `(negative, used_words)` for any [`CastSource`] without allocating.
#[cfg(any(feature = "std", feature = "alloc"))]
fn magnitude_len_from_source<S: CastSource>(
  x: &S,
  dst_signed: bool,
) -> Result<(bool, usize), DynamicDecimalError> {
  let bits = <S as CastSource>::BITS;
  if bits == 0 {
    return Ok((false, 0));
  }
  let nwords = bits.div_ceil(64) as usize;
  let signed = <S as CastSource>::SIGNED;
  let negative = signed && <S as CastSource>::word(x, nwords) != 0;
  if negative && !dst_signed {
    return Err(DynamicDecimalError::Negative);
  }

  let used = if !negative {
    let mut top = 0_usize;
    for i in (0..nwords).rev() {
      if <S as CastSource>::word(x, i) != 0 {
        top = i + 1;
        break;
      }
    }
    top
  } else {
    let mut first = nwords;
    for i in 0..nwords {
      if <S as CastSource>::word(x, i) != 0 {
        first = i;
        break;
      }
    }
    let mut top = 0_usize;
    for i in (first..nwords).rev() {
      let w = <S as CastSource>::word(x, i);
      let mag_w = if i == first { w.wrapping_neg() } else { !w };
      if mag_w != 0 {
        top = i + 1;
        break;
      }
    }
    top
  };

  Ok((used != 0 && negative, used))
}

/// Copies the low `out.len()` little-endian unsigned magnitude words of `x` into `out`.
#[cfg(any(feature = "std", feature = "alloc"))]
fn copy_magnitude_from_source<S: CastSource>(x: &S, out: &mut [u64]) {
  let bits = <S as CastSource>::BITS;
  if bits == 0 || out.is_empty() {
    return;
  }
  let nwords = bits.div_ceil(64) as usize;
  let signed = <S as CastSource>::SIGNED;
  let negative = signed && <S as CastSource>::word(x, nwords) != 0;
  if !negative {
    for (i, slot) in out.iter_mut().enumerate() {
      *slot = <S as CastSource>::word(x, i);
    }
  } else {
    let mut first = nwords;
    for i in 0..nwords {
      if <S as CastSource>::word(x, i) != 0 {
        first = i;
        break;
      }
    }
    for (i, slot) in out.iter_mut().enumerate() {
      let w = <S as CastSource>::word(x, i);
      *slot = if i < first {
        0
      } else if i == first {
        w.wrapping_neg()
      } else {
        !w
      };
    }
  }
}

mod sealed {
  use crate::{DynamicDecimalError, layout::Token};

  /// Seals [`DecimalInteger`](super::DecimalInteger) and exposes crate-internal exact word
  /// transfer hooks.
  pub trait Integer: Sized {
    /// Extracts `(negative, words_le_16, used_len)` for a fixed-capacity decimal import.
    fn magnitude_words_fixed(
      &self,
      dst_signed: bool,
      token: Token,
    ) -> Result<(bool, [u64; 16], usize), DynamicDecimalError>;

    /// Returns `(negative, minimal_word_len)` for a growing decimal import without allocating.
    #[cfg(any(feature = "std", feature = "alloc"))]
    fn magnitude_len_growing(
      &self,
      dst_signed: bool,
      token: Token,
    ) -> Result<(bool, usize), DynamicDecimalError>;

    /// Copies the minimal little-endian unsigned magnitude words into `out`.
    #[cfg(any(feature = "std", feature = "alloc"))]
    fn copy_magnitude_growing(&self, out: &mut [u64], token: Token);

    /// Builds `Self` from a truncated magnitude `mag` and exact sign, rejecting overflow before
    /// a nonzero discarded tail `lost`.
    fn from_decimal_direct(
      negative: bool,
      mag: &[u64],
      lost: bool,
      token: Token,
    ) -> Result<Self, DynamicDecimalError>;

    /// Builds `Self` from a nonzero fixed magnitude multiplied by `10^k` (`k >= 1`).
    fn from_decimal_expanded(
      negative: bool,
      mag16: &[u64; 16],
      used: usize,
      k: u64,
      token: Token,
    ) -> Result<Self, DynamicDecimalError>;

    /// Builds `Self` from an arbitrary-length nonzero magnitude multiplied by `10^k` (`k >= 1`)
    /// in guarded word scratch, supporting widths above 1024 bits.
    #[cfg(any(feature = "std", feature = "alloc"))]
    fn from_decimal_expanded_growing(
      negative: bool,
      mag: &[u64],
      k: u64,
      token: Token,
    ) -> Result<Self, DynamicDecimalError>;
  }
}

/// An integer type that converts exactly to and from [`DynamicDecimal`](crate::DynamicDecimal).
///
/// Implemented for all primitive integer types (`u8` through `u128`, `i8` through `i128`, `usize`,
/// and `isize`) and for [`Uint`] and [`Int`] of every width and storage (inline or heap).
///
/// This trait is sealed and cannot be implemented outside this crate.
pub trait DecimalInteger: sealed::Integer + Sized {}

macro_rules! impl_native_decimal_integer {
  ($($native:ty),+ $(,)?) => {$(
    impl sealed::Integer for $native {
      #[inline]
      fn magnitude_words_fixed(
        &self,
        dst_signed: bool,
        _: Token,
      ) -> Result<(bool, [u64; 16], usize), DynamicDecimalError> {
        read_magnitude_words(self, dst_signed)
      }

      #[cfg(any(feature = "std", feature = "alloc"))]
      #[inline]
      fn magnitude_len_growing(
        &self,
        dst_signed: bool,
        _: Token,
      ) -> Result<(bool, usize), DynamicDecimalError> {
        magnitude_len_from_source(self, dst_signed)
      }

      #[cfg(any(feature = "std", feature = "alloc"))]
      #[inline]
      fn copy_magnitude_growing(&self, out: &mut [u64], _: Token) {
        copy_magnitude_from_source(self, out);
      }

      #[inline]
      fn from_decimal_direct(
        negative: bool,
        mag: &[u64],
        lost: bool,
        _: Token,
      ) -> Result<Self, DynamicDecimalError> {
        build_integer_direct(negative, mag, lost)
      }

      #[inline]
      fn from_decimal_expanded(
        negative: bool,
        mag16: &[u64; 16],
        used: usize,
        k: u64,
        _: Token,
      ) -> Result<Self, DynamicDecimalError> {
        expand_into_inline::<Self, u128>(negative, mag16, used, k)
      }

      #[cfg(any(feature = "std", feature = "alloc"))]
      #[inline]
      fn from_decimal_expanded_growing(
        negative: bool,
        mag: &[u64],
        k: u64,
        _: Token,
      ) -> Result<Self, DynamicDecimalError> {
        expand_into_heap(negative, mag, k)
      }
    }

    impl DecimalInteger for $native {}
  )+};
}

impl_native_decimal_integer!(
  u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize
);

impl<B, R> sealed::Integer for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn magnitude_words_fixed(
    &self,
    dst_signed: bool,
    _: Token,
  ) -> Result<(bool, [u64; 16], usize), DynamicDecimalError> {
    read_magnitude_words(self, dst_signed)
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  fn magnitude_len_growing(
    &self,
    dst_signed: bool,
    _: Token,
  ) -> Result<(bool, usize), DynamicDecimalError> {
    magnitude_len_from_source(self, dst_signed)
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  fn copy_magnitude_growing(&self, out: &mut [u64], _: Token) {
    copy_magnitude_from_source(self, out);
  }

  #[inline]
  fn from_decimal_direct(
    negative: bool,
    mag: &[u64],
    lost: bool,
    _: Token,
  ) -> Result<Self, DynamicDecimalError> {
    build_integer_direct(negative, mag, lost)
  }

  #[inline]
  fn from_decimal_expanded(
    negative: bool,
    mag16: &[u64; 16],
    used: usize,
    k: u64,
    _: Token,
  ) -> Result<Self, DynamicDecimalError> {
    #[cfg(any(feature = "std", feature = "alloc"))]
    if <R as UintCore>::HEAP {
      return expand_into_heap(negative, &mag16[..used], k);
    }
    expand_into_inline::<Self, <R as UintCore>::Inline>(negative, mag16, used, k)
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  fn from_decimal_expanded_growing(
    negative: bool,
    mag: &[u64],
    k: u64,
    _: Token,
  ) -> Result<Self, DynamicDecimalError> {
    expand_into_heap(negative, mag, k)
  }
}

impl<B, R> DecimalInteger for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
}

impl<B, R> sealed::Integer for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn magnitude_words_fixed(
    &self,
    dst_signed: bool,
    _: Token,
  ) -> Result<(bool, [u64; 16], usize), DynamicDecimalError> {
    read_magnitude_words(self, dst_signed)
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  fn magnitude_len_growing(
    &self,
    dst_signed: bool,
    _: Token,
  ) -> Result<(bool, usize), DynamicDecimalError> {
    magnitude_len_from_source(self, dst_signed)
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  fn copy_magnitude_growing(&self, out: &mut [u64], _: Token) {
    copy_magnitude_from_source(self, out);
  }

  #[inline]
  fn from_decimal_direct(
    negative: bool,
    mag: &[u64],
    lost: bool,
    _: Token,
  ) -> Result<Self, DynamicDecimalError> {
    build_integer_direct(negative, mag, lost)
  }

  #[inline]
  fn from_decimal_expanded(
    negative: bool,
    mag16: &[u64; 16],
    used: usize,
    k: u64,
    _: Token,
  ) -> Result<Self, DynamicDecimalError> {
    #[cfg(any(feature = "std", feature = "alloc"))]
    if <R as IntCore>::HEAP {
      return expand_into_heap(negative, &mag16[..used], k);
    }
    expand_into_inline::<Self, <<R as IntCore>::Inline as IntCore>::Magnitude>(
      negative, mag16, used, k,
    )
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  fn from_decimal_expanded_growing(
    negative: bool,
    mag: &[u64],
    k: u64,
    _: Token,
  ) -> Result<Self, DynamicDecimalError> {
    expand_into_heap(negative, mag, k)
  }
}

impl<B, R> DecimalInteger for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
}

/// Reads `(negative, magnitude_words_16, used_len)` from a [`DecimalInteger`] for fixed import.
#[inline]
pub(crate) fn magnitude_words<U: DecimalInteger>(
  x: &U,
  dst_signed: bool,
) -> Result<(bool, [u64; 16], usize), DynamicDecimalError> {
  x.magnitude_words_fixed(dst_signed, Token::new())
}

/// Reads `(negative, guarded_words, used_len)` from a [`DecimalInteger`] for growing import.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn magnitude_words_growing<U: DecimalInteger>(
  x: &U,
  dst_signed: bool,
  max_words: usize,
) -> Result<(bool, WorkBuf<u64>, usize), DynamicDecimalError> {
  let (negative, used) = x.magnitude_len_growing(dst_signed, Token::new())?;
  if used == 0 {
    return Ok((false, WorkBuf::default(), 0));
  }
  if used > max_words {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let bytes = used
    .checked_mul(size_of::<u64>())
    .ok_or(DynamicDecimalError::OutOfRange)?;
  if bytes > isize::MAX as usize {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let mut out = WorkBuf::new(std::vec![0_u64; used]);
  x.copy_magnitude_growing(&mut out, Token::new());
  Ok((negative, out, used))
}

/// Builds a [`DecimalInteger`] from a truncated magnitude `mag`, exact sign, and discarded-tail
/// indicator `lost`.
#[inline]
pub(crate) fn build_integer<U: DecimalInteger>(
  negative: bool,
  mag: &[u64],
  lost: bool,
) -> Result<U, DynamicDecimalError> {
  U::from_decimal_direct(negative, mag, lost, Token::new())
}

/// Builds a [`DecimalInteger`] from a nonzero fixed magnitude multiplied by `10^k` (`k >= 1`).
#[inline]
pub(crate) fn build_expanded_integer<U: DecimalInteger>(
  negative: bool,
  mag16: &[u64; 16],
  used: usize,
  k: u64,
) -> Result<U, DynamicDecimalError> {
  U::from_decimal_expanded(negative, mag16, used, k, Token::new())
}

/// Builds a [`DecimalInteger`] from an arbitrary-length nonzero magnitude multiplied by `10^k`
/// (`k >= 1`) in guarded scratch.
#[cfg(any(feature = "std", feature = "alloc"))]
#[inline]
pub(crate) fn build_expanded_growing_integer<U: DecimalInteger>(
  negative: bool,
  mag: &[u64],
  k: u64,
) -> Result<U, DynamicDecimalError> {
  U::from_decimal_expanded_growing(negative, mag, k, Token::new())
}
