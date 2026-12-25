//! The generator and the shrinking of the floats that the `arbitrary`, `proptest` and `quickcheck`
//! features share, beside `crate::sample`, which holds those of the decimals and the [`Source`] of
//! the random choices.
//!
//! A float is an edge value of its format with probability 1/8, with either sign. Otherwise its
//! bits are uniform, so that every encoding can occur. With uniform bits, half of the `X87`
//! encodings would be unsupported and read as NaN, so seven in eight of those have the integer bit
//! that their exponent asks for.

use super::{
  Float,
  format::{Encoding, FloatLayout, FloatRepr, Spec},
  word,
};
use crate::{layout::Token, sample::Source};

/// Returns a float drawn from `source` as the module describes.
pub(crate) fn float<E, M, C, R>(source: &mut impl Source) -> Float<E, M, C, R>
where
  R: FloatRepr,
  (E, M, C): FloatLayout<R>,
{
  Float::wrap(R::from_word(bits::<(E, M, C)>(source), Token::new()))
}

/// The most choices that [`float`] draws: the first one, the bytes of a pattern, and for `X87` what
/// becomes of its integer bit. An edge value takes two.
#[cfg(feature = "arbitrary")]
pub(crate) const fn choices<E, M, C, R>() -> usize
where
  R: FloatRepr,
  (E, M, C): FloatLayout<R>,
{
  let bytes = <(E, M, C) as Spec>::BITS.div_ceil(8) as usize;
  let x87 = matches!(<(E, M, C) as Spec>::ENCODING, Encoding::X87);
  1 + bytes + x87 as usize
}

/// The bits of a float of the format `F`, drawn as the module describes.
pub(super) fn bits<F: Spec>(source: &mut impl Source) -> u128 {
  if source.below(8) != 0 {
    return pattern::<F>(source);
  }
  let (edges, count) = edges::<F>();
  // One choice for the value and its sign.
  let choice = source.below(2 * count);
  let sign = if choice.is_multiple_of(2) {
    0
  } else {
    word::neg_zero::<F>()
  };
  sign | edges[(choice / 2) as usize]
}

/// The edge values of `F` without their signs, zero first, and how many there are.
fn edges<F: Spec>() -> ([u128; 9], u32) {
  let mut edges = [
    word::zero::<F>(),
    word::min_positive_subnormal::<F>(),
    word::max_subnormal::<F>(),
    word::min_positive::<F>(),
    word::one::<F>(),
    word::max::<F>(),
    0,
    0,
    0,
  ];
  let count = match F::ENCODING {
    Encoding::FiniteOnly => 6,
    Encoding::NanOnly => {
      edges[6] = word::nan::<F>();
      7
    }
    Encoding::Ieee => {
      edges[6] = word::nan::<F>();
      edges[7] = word::infinity::<F>();
      8
    }
    Encoding::X87 => {
      edges[6] = word::nan::<F>();
      edges[7] = word::infinity::<F>();
      // A pseudo-denormal, which has the value of the smallest normal number.
      edges[8] = 1 << (F::SIGNIFICAND_BITS - 1);
      9
    }
  };
  (edges, count)
}

/// Uniform bits, the most significant byte first, so that a source that runs out leaves the low
/// bits zero.
fn pattern<F: Spec>(source: &mut impl Source) -> u128 {
  let mut bits = 0u128;
  for _ in 0..F::BITS.div_ceil(8) {
    bits = (bits << 8) | u128::from(source.below(256));
  }
  bits &= u128::MAX >> (128 - F::BITS);
  // The integer bit that the exponent asks for, in seven of eight patterns.
  if matches!(F::ENCODING, Encoding::X87) && source.below(8) != 0 {
    let integer = 1u128 << (F::SIGNIFICAND_BITS - 1);
    let field = (bits >> F::SIGNIFICAND_BITS) & ((1 << F::EXPONENT_BITS) - 1);
    if field == 0 {
      bits &= !integer;
    } else {
      bits |= integer;
    }
  }
  bits
}
