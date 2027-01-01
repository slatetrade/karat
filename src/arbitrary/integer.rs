//! `arbitrary` support for [`Uint`], [`Int`], [`NonZeroUint`], [`NonZeroInt`], [`FixedBits`],
//! [`Wrapping`], and [`Saturating`].

use ::arbitrary::{Arbitrary, MaxRecursionReached, Result, Unstructured};
use typenum::NonZero;

use super::{Bytes, bytes_size_hint, choice_bytes};
use crate::{
  FitsBits, FixedBits, Int, IntRepr, NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr,
  Saturating, Uint, UintRepr, Wrapping, layout::Token, sample::integer,
};

/// Exact byte-consumption `(lower, upper)` bounds for drawing a `bits`-bit unsigned or signed
/// integer via [`integer::uint`] / [`integer::int`].
const fn integer_size_hint(bits: u32, signed: bool) -> (usize, Option<usize>) {
  if bits == 0 {
    return (0, Some(0));
  }
  // Shortest path:
  // - `bits == 1` (unsigned): branch `1` (bit-length, 1 byte) reads `len = 1` (0 bytes) +
  //   `top_bytes = 0` bytes = 1 byte!
  // - `bits >= 2`, or `bits == 1` signed: branch `0` (edge, 1 byte) + edge kind `Zero` (`0`, 1
  //   byte) = 2 bytes.
  let lower = if !signed && bits == 1 { 1 } else { 2 };

  // Edge branch upper bound:
  // - branch (1) + kind (1) + optional multiple-of-64 coin (`bits > 64`, 1)
  // - exponent choice: `UintEdge::Pow2Minus1` draws `0..=bits` (`bits + 1` values), while signed
  //   `IntEdge::Pow2` and `Pow2Minus1` draw `0..=bits - 1` (`bits` values)
  // - sign coin for signed edges (1 when `signed` and `bits >= 2`, since at `bits == 1` only
  //   `Pow2` with `k == 0 == bits - 1` or `Pow2Minus1` with `k == 0` occur and neither draws a sign).
  let edge_exp = if signed {
    choice_bytes(bits)
  } else {
    choice_bytes(bits.saturating_add(1))
  };
  let edge_sign = if signed && bits >= 2 { 1 } else { 0 };
  let edge_upper = 2usize
    .saturating_add(if bits > 64 { 1 } else { 0 })
    .saturating_add(edge_exp)
    .saturating_add(edge_sign);

  // Word-pattern branch (`bits > 64`): branch (1) + per 64-bit word (1 byte for `below(3)` +
  // up to 8 uniform bytes, or `ceil(last_rem / 8)` for the last word).
  let words_upper: Option<usize> = if bits > 64 {
    let words = bits.div_ceil(64) as usize;
    let last_rem = ((bits - 1) % 64) + 1;
    let last_bytes = last_rem.div_ceil(8) as usize;
    match (words - 1).checked_mul(9) {
      Some(full) => full.checked_add(1 + 1 + last_bytes),
      None => None,
    }
  } else {
    Some(0)
  };

  // Bit-length branch:
  // - branch (1)
  // - for signed 1-bit: 1 byte for `below(2)` (total 2)
  // - otherwise: `len` choice (`below_wide(max_len)` where `max_len = bits - signed`), payload
  //   bytes for `len = max_len` (all `full_words * 8 + ceil((top_rem - 1) / 8)` bytes), plus 1
  //   sign byte when `signed`.
  let len_upper: Option<usize> = if signed && bits == 1 {
    Some(2)
  } else {
    let max_len = if signed { bits - 1 } else { bits };
    let len_choice = choice_bytes(max_len);
    let full_words = ((max_len - 1) / 64) as usize;
    let top_rem = ((max_len - 1) % 64) + 1;
    let top_bytes = (top_rem - 1).div_ceil(8) as usize;
    match full_words.checked_mul(8) {
      Some(body) => match 1usize.checked_add(len_choice) {
        Some(a) => match a.checked_add(body) {
          Some(b) => match b.checked_add(top_bytes) {
            Some(c) => c.checked_add(if signed { 1 } else { 0 }),
            None => None,
          },
          None => None,
        },
        None => None,
      },
      None => None,
    }
  };

  let upper = match (words_upper, len_upper) {
    (Some(w), Some(l)) => {
      let mut best = edge_upper;
      if w > best {
        best = w;
      }
      if l > best {
        best = l;
      }
      Some(best)
    }
    _ => None,
  };
  (lower, upper)
}

#[cfg_attr(docsrs, doc(cfg(feature = "arbitrary")))]
impl<'a, B, R> Arbitrary<'a> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  /// Draws a `Uint` as the crate documentation describes. Empty data gives zero.
  fn arbitrary(u: &mut Unstructured<'a>) -> Result<Self> {
    let mut source = Bytes::new(u);
    let inline = integer::uint::<B, R>(&mut source);
    source
      .finish(inline)
      .map(|value| Self::wrap(R::from_inline(&value, Token::new())))
  }

  fn size_hint(depth: usize) -> (usize, Option<usize>) {
    let _ = depth;
    integer_size_hint(B::U32, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "arbitrary")))]
impl<'a, B, R> Arbitrary<'a> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  /// Draws an `Int` as the crate documentation describes. Empty data gives zero.
  fn arbitrary(u: &mut Unstructured<'a>) -> Result<Self> {
    let mut source = Bytes::new(u);
    let inline = integer::int::<B, R>(&mut source);
    source
      .finish(inline)
      .map(|value| Self::wrap(R::from_inline(&value, Token::new())))
  }

  fn size_hint(depth: usize) -> (usize, Option<usize>) {
    let _ = depth;
    integer_size_hint(B::U32, true)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "arbitrary")))]
impl<'a, B, R> Arbitrary<'a> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer> + NonZero,
  R: NonZeroUintRepr,
{
  /// Draws a `NonZeroUint` using the [`Uint`] generator, mapping zero to one. Empty data gives
  /// one.
  fn arbitrary(u: &mut Unstructured<'a>) -> Result<Self> {
    let mut source = Bytes::new(u);
    let value = integer::nonzero_uint::<B, R>(&mut source);
    source.finish(value)
  }

  fn size_hint(depth: usize) -> (usize, Option<usize>) {
    let _ = depth;
    integer_size_hint(B::U32, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "arbitrary")))]
impl<'a, B, R> Arbitrary<'a> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer> + NonZero,
  R: NonZeroIntRepr,
{
  /// Draws a `NonZeroInt` using the [`Int`] generator, mapping zero to one (or `-1` at one bit).
  /// Empty data gives one, or `-1` at one bit.
  fn arbitrary(u: &mut Unstructured<'a>) -> Result<Self> {
    let mut source = Bytes::new(u);
    let value = integer::nonzero_int::<B, R>(&mut source);
    source.finish(value)
  }

  fn size_hint(depth: usize) -> (usize, Option<usize>) {
    let _ = depth;
    integer_size_hint(B::U32, true)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "arbitrary")))]
impl<'a, B, R> Arbitrary<'a> for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  /// Draws a `FixedBits` with the same structured boundary and uniform distribution as
  /// [`FixedBytes`](crate::FixedBytes) at the same width. Empty data gives zero.
  fn arbitrary(u: &mut Unstructured<'a>) -> Result<Self> {
    let mut source = Bytes::new(u);
    let inline = integer::bits::<B, R>(&mut source);
    source
      .finish(inline)
      .map(|value| Self::from_uint(Uint::wrap(R::from_inline(&value, Token::new()))))
  }

  fn size_hint(depth: usize) -> (usize, Option<usize>) {
    let _ = depth;
    bytes_size_hint(B::U32)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "arbitrary")))]
impl<'a, T> Arbitrary<'a> for Wrapping<T>
where
  T: Arbitrary<'a>,
{
  /// Draws an inner value `T` and wraps it in [`Wrapping`].
  #[inline]
  fn arbitrary(u: &mut Unstructured<'a>) -> Result<Self> {
    T::arbitrary(u).map(Self)
  }

  #[inline]
  fn size_hint(depth: usize) -> (usize, Option<usize>) {
    Self::try_size_hint(depth).unwrap_or_default()
  }

  #[inline]
  fn try_size_hint(depth: usize) -> Result<(usize, Option<usize>), MaxRecursionReached> {
    T::try_size_hint(depth)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "arbitrary")))]
impl<'a, T> Arbitrary<'a> for Saturating<T>
where
  T: Arbitrary<'a>,
{
  /// Draws an inner value `T` and wraps it in [`Saturating`].
  #[inline]
  fn arbitrary(u: &mut Unstructured<'a>) -> Result<Self> {
    T::arbitrary(u).map(Self)
  }

  #[inline]
  fn size_hint(depth: usize) -> (usize, Option<usize>) {
    Self::try_size_hint(depth).unwrap_or_default()
  }

  #[inline]
  fn try_size_hint(depth: usize) -> Result<(usize, Option<usize>), MaxRecursionReached> {
    T::try_size_hint(depth)
  }
}

#[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
mod tests;
