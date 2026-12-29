//! Crate-private helpers and exact integer endpoints ([`DecimalInteger`]) supporting
//! [`DynamicDecimal`](crate::DynamicDecimal).

#[cfg(any(feature = "std", feature = "alloc"))]
use std::boxed::Box;

use super::{Int, Uint, cast::CastSource};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::width::{ArrayLimb, ArrayRepr, FillsRepr, IntCore, UintCore};
use crate::{
  DynamicDecimalError,
  layout::Token,
  width::{FitsBits, IntRepr, UintRepr},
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
    self.repr.set_inline(limbs, Token::new());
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
    self.repr.set_inline(limbs, Token::new());
  }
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
    for i in 0..nwords {
      let w = <S as CastSource>::word(x, i);
      if w != 0 {
        if i >= 16 {
          return Err(DynamicDecimalError::OutOfRange);
        }
        out[i] = w;
        used = i + 1;
      }
    }
  } else {
    let mut seen_nonzero = false;
    for i in 0..nwords {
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
        if i >= 16 {
          return Err(DynamicDecimalError::OutOfRange);
        }
        out[i] = mag_w;
        used = i + 1;
      }
    }
  }
  Ok((if used == 0 { false } else { negative }, out, used))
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
