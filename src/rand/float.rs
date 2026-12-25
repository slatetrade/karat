//! `rand` distributions and range samplers for [`Float`].
//!
//! The standard distributions give multiples of one power of two, as those of `rand` do for `f32`
//! and `f64`.

use ::rand::{
  Rng,
  distr::{Distribution, Open01, OpenClosed01, StandardUniform},
};

use crate::{BinaryFloat, Float, FloatLayout, FloatRepr};

/// The number `n` of random bits of a sample of the format `T`, a multiple of `2^-n`: its
/// precision, or fewer where its smallest subnormal number is above `2^-MANTISSA_DIGITS`.
const fn sample_bits<T: BinaryFloat>() -> u32 {
  // The smallest subnormal number is `2^(MIN_EXP - MANTISSA_DIGITS)`.
  if T::MIN_EXP > 0 {
    T::MANTISSA_DIGITS - T::MIN_EXP as u32
  } else {
    T::MANTISSA_DIGITS
  }
}

/// The top `bits` bits of a random word, as `rand` takes them for its floats: of a `u32` for up to
/// 32 bits, of a `u64` for up to 64, and of a `u128` for more, whose low half is drawn first.
#[inline]
fn top_bits<RngT: Rng + ?Sized>(bits: u32, rng: &mut RngT) -> u128 {
  if bits <= u32::BITS {
    // In a `u64`, because a sample can take no bit at all.
    u128::from(u64::from(rng.next_u32()) >> (u32::BITS - bits))
  } else if bits <= u64::BITS {
    u128::from(rng.next_u64() >> (u64::BITS - bits))
  } else {
    let low = u128::from(rng.next_u64());
    let high = u128::from(rng.next_u64());
    ((high << u64::BITS) | low) >> (u128::BITS - bits)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<E, M, C, R> Distribution<Float<E, M, C, R>> for StandardUniform
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// One of the multiples of `2^-n` from 0 to `1 - 2^-n`, each with the same probability. It is
  /// never 1.
  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Float<E, M, C, R> {
    let bits = sample_bits::<Float<E, M, C, R>>();
    Float::from_parts(top_bits(bits, rng), -(bits as i32))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<E, M, C, R> Distribution<Float<E, M, C, R>> for OpenClosed01
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// One of the multiples of `2^-n` from `2^-n` to 1, each with the same probability. It is never
  /// zero.
  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Float<E, M, C, R> {
    let bits = sample_bits::<Float<E, M, C, R>>();
    Float::from_parts(top_bits(bits, rng) + 1, -(bits as i32))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<E, M, C, R> Distribution<Float<E, M, C, R>> for Open01
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// One of the odd multiples of `2^-n` between 0 and 1, each with the same probability.
  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Float<E, M, C, R> {
    let bits = sample_bits::<Float<E, M, C, R>>();
    Float::from_parts(2 * top_bits(bits - 1, rng) + 1, -(bits as i32))
  }
}
