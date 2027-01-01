//! `arbitrary` support: [`Decimal`], [`Scaled`](crate::Scaled),
//! [`DynamicDecimal`](crate::DynamicDecimal) (including `GrowableDecimal`), [`Rounded`], [`Float`],
//! [`RoundingMode`], [`Uint`](crate::Uint), [`Int`](crate::Int),
//! [`NonZeroUint`](crate::NonZeroUint), [`NonZeroInt`](crate::NonZeroInt),
//! [`FixedBits`](crate::FixedBits), [`FixedBytes`], [`FixedHash`], [`Wrapping`](crate::Wrapping),
//! and [`Saturating`](crate::Saturating) from unstructured bytes, for fuzzing.
//!
//! Each choice of the generator reads the minimal number of bytes through
//! `Unstructured::int_in_range` (zero bytes for one value, one byte for up to 256 values, two
//! bytes for up to 65536 values, and so on). It maps the bytes to a choice by their remainder, so
//! a choice among `n` values is exactly uniform only when `n` divides a power of 256. Which bytes
//! give which value is not stable, as for `arbitrary` itself.

use ::arbitrary::{Arbitrary, Error, MaxRecursionReached, Result, Unstructured};

use crate::{
  BytesRepr, Decimal, FitsBytes, FixedBytes, FixedHash, Float, FloatLayout, FloatRepr, Rounded,
  RoundingMode, float,
  integer::byte_count,
  layout::{Layout, LayoutDigits, Storage, Token},
  sample::{self, Source},
};

mod integer;

/// A source that reads each choice from `data` in as few bytes as hold its range: one for up to 256
/// values, two for up to 65,536. It keeps the first error that reading reports, which the impls
/// return instead of the value.
pub(super) struct Bytes<'u, 'a> {
  data: &'u mut Unstructured<'a>,
  error: Option<Error>,
}

impl<'u, 'a> Bytes<'u, 'a> {
  /// Wraps `data` as a [`Source`].
  pub(super) fn new(data: &'u mut Unstructured<'a>) -> Self {
    Self { data, error: None }
  }

  /// Returns `value`, or the first error that reading the bytes for it reported.
  pub(super) fn finish<T>(self, value: T) -> Result<T> {
    match self.error {
      Some(error) => Err(error),
      None => Ok(value),
    }
  }
}

impl Source for Bytes<'_, '_> {
  fn below(&mut self, n: u32) -> u32 {
    self.below_wide(n)
  }

  fn below_wide(&mut self, n: u32) -> u32 {
    match self.data.int_in_range(0..=n - 1) {
      Ok(value) => value,
      Err(error) => {
        if self.error.is_none() {
          self.error = Some(error);
        }
        0
      }
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "arbitrary")))]
impl<'a, I, F, R> Arbitrary<'a> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Draws a decimal as the crate documentation describes, reading one byte per choice, or two for
  /// a choice among more than 256 values, which only a type of more than 256 digits makes. Once
  /// the data runs out, every further choice is the first one, so empty data gives zero.
  fn arbitrary(u: &mut Unstructured<'a>) -> Result<Self> {
    let mut source = Bytes {
      data: u,
      error: None,
    };
    let coeff = sample::coefficient::<I, F, R>(&mut source);
    // The coefficient has at most the digits of the type.
    source.finish(Decimal::from_coeff(R::from_twin(coeff, Token::new())))
  }

  fn size_hint(depth: usize) -> (usize, Option<usize>) {
    let _ = depth;
    let digits = <(I, F) as LayoutDigits<R>>::DIGITS as usize;
    // A choice among two to 256 values reads one byte, a choice among more reads two, and a choice
    // among one reads none, as the number of digits and the number of trailing zeros do for a
    // single digit. The shortest path is the edge value zero: the branch and the edge kind. The
    // longest is the digit-wise branch with all the digits and trailing zeros: the branch, the
    // number of digits, the digits, whether to zero trailing digits, how many, and the sign of a
    // signed storage. An edge value takes the branch, the kind, at most one byte for its exponent,
    // or two for a type of more than 256 digits, and the sign, never more.
    let count = usize::from(digits >= 2) + usize::from(digits > 256);
    let longest = 1 + count + digits + 1 + count + usize::from(R::SIGNED);
    (2, Some(longest))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "arbitrary")))]
impl<'a> Arbitrary<'a> for RoundingMode {
  /// Chooses a mode from one byte. Empty data gives [`Down`](RoundingMode::Down).
  fn arbitrary(u: &mut Unstructured<'a>) -> Result<Self> {
    let mut source = Bytes {
      data: u,
      error: None,
    };
    let mode = sample::mode(&mut source);
    source.finish(mode)
  }

  fn size_hint(depth: usize) -> (usize, Option<usize>) {
    let _ = depth;
    (1, Some(1))
  }
}

/// Minimal number of bytes that `Unstructured::int_in_range(0..=n - 1)` reads for `n >= 1`.
pub(super) const fn choice_bytes(n: u32) -> usize {
  if n <= 1 {
    0
  } else {
    (u32::BITS - (n - 1).leading_zeros()).div_ceil(8) as usize
  }
}

/// Exact `(lower, upper)` byte consumption bounds for generating a `bits`-bit `FixedBytes`,
/// `FixedHash`, or `FixedBits`.
pub(super) const fn bytes_size_hint(bits: u32) -> (usize, Option<usize>) {
  if bits == 0 {
    return (0, Some(0));
  }
  let bytes = byte_count(bits);
  let uniform = bytes.checked_add(1);
  let single_bit = choice_bytes(bits).checked_add(2);
  let edge_zeros = if bytes >= 2 {
    // Branch (1) + edge kind (1) + zero-count choice + at most `bytes - 1` payload bytes.
    match bytes.checked_add(1) {
      Some(n) => n.checked_add(choice_bytes((bytes - 1) as u32)),
      None => None,
    }
  } else {
    Some(2)
  };
  let upper = match (uniform, single_bit, edge_zeros) {
    (Some(a), Some(b), Some(c)) => {
      let ab = if a > b { a } else { b };
      Some(if ab > c { ab } else { c })
    }
    _ => None,
  };
  (2, upper)
}

#[cfg_attr(docsrs, doc(cfg(feature = "arbitrary")))]
impl<'a, B, R> Arbitrary<'a> for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  /// Draws a `FixedBytes` with probability 1/8 structured boundary values (`ZERO`, `!ZERO`,
  /// single-bit flags, `0x55..` / `0xaa..`, leading/trailing zero-byte prefixes) and probability
  /// 7/8 uniform bytes with unused top bits masked to `0`.
  fn arbitrary(u: &mut Unstructured<'a>) -> Result<Self> {
    let mut source = Bytes {
      data: u,
      error: None,
    };
    let inline = sample::bytes::<B, R>(&mut source);
    source
      .finish(inline)
      .map(|value| FixedBytes::wrap(R::from_inline(&value, Token::new())))
  }

  fn size_hint(depth: usize) -> (usize, Option<usize>) {
    let _ = depth;
    bytes_size_hint(B::U32)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "arbitrary")))]
impl<'a, B, R> Arbitrary<'a> for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  /// Draws a `FixedHash` with the same boundary and uniform distribution as [`FixedBytes`].
  fn arbitrary(u: &mut Unstructured<'a>) -> Result<Self> {
    FixedBytes::<B, R>::arbitrary(u).map(Self::from_fixed_bytes)
  }

  fn size_hint(depth: usize) -> (usize, Option<usize>) {
    FixedBytes::<B, R>::size_hint(depth)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "arbitrary")))]
impl<'a, D, P> Arbitrary<'a> for Rounded<D, P>
where
  D: Arbitrary<'a>,
{
  /// Draws an inner value `D` and wraps it with policy `P`.
  #[inline]
  fn arbitrary(u: &mut Unstructured<'a>) -> Result<Self> {
    D::arbitrary(u).map(Self::new)
  }

  #[inline]
  fn size_hint(depth: usize) -> (usize, Option<usize>) {
    Self::try_size_hint(depth).unwrap_or_default()
  }

  #[inline]
  fn try_size_hint(depth: usize) -> Result<(usize, Option<usize>), MaxRecursionReached> {
    D::try_size_hint(depth)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "arbitrary")))]
impl<'a, E, M, C, R> Arbitrary<'a> for Float<E, M, C, R>
where
  R: FloatRepr,
  (E, M, C): FloatLayout<R>,
{
  /// Draws a float as the crate documentation describes, reading one byte per choice. Once the data
  /// runs out, every further choice is the first one, so empty data gives `+0`.
  fn arbitrary(u: &mut Unstructured<'a>) -> Result<Self> {
    let mut source = Bytes {
      data: u,
      error: None,
    };
    let value = float::sample::float(&mut source);
    source.finish(value)
  }

  fn size_hint(depth: usize) -> (usize, Option<usize>) {
    let _ = depth;
    // Each choice reads one byte. An edge value takes two choices, and no pattern fewer.
    (2, Some(float::sample::choices::<E, M, C, R>()))
  }
}

mod dynamic;

#[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
mod tests;
