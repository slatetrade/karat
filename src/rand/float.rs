//! `rand` distributions and range samplers for [`Float`].
//!
//! The standard distributions give multiples of one power of two, as those of `rand` do for `f32`
//! and `f64`. A range takes 53 random bits, or 113 for [`f80`](crate::f80) and
//! [`f128`](crate::aliases::f128), to form a number from 0 to 1 on an even grid, scales it by the
//! width, adds it to the lower end as `rand` does for `f64`, and rounds the result into the
//! format. Values between the points of that grid do not come up, and the last bits of `f80` and
//! `f128` are not exactly even.

use ::rand::{
  Rng,
  distr::{
    Distribution, Open01, OpenClosed01, StandardUniform,
    uniform::{Error, SampleBorrow, SampleUniform, UniformSampler},
  },
};
use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use sealed::{RangeArithmetic, RangeFormat};

use crate::{
  BinaryFloat, FiniteOnly, Float, FloatLayout, FloatNan, FloatRepr, Ieee, NanOnly, RoundingMode,
  X87, aliases::f128,
};

mod sealed {
  use ::rand::Rng;

  use super::UniformFloat;
  use crate::BinaryFloat;

  /// The arithmetic that the ranges of a format compute in: `f64` or `f128`.
  pub trait RangeArithmetic: Copy {
    /// `bound`, which this type holds exactly.
    fn bound<T: BinaryFloat>(bound: &T) -> Self;

    /// `high - low` rounded to nearest, ties to even, or `None` where that is an infinity.
    fn width(low: Self, high: Self) -> Option<Self>;

    /// A sample of `range`.
    fn sample<T: BinaryFloat, RngT: Rng + ?Sized>(
      range: &UniformFloat<T, Self>,
      rng: &mut RngT,
    ) -> T;
  }

  /// A format, and the arithmetic of its ranges.
  pub trait RangeFormat {
    /// The arithmetic.
    type Real: RangeArithmetic;
  }
}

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

/// The sampler of a range of floats, for [`Uniform`](::rand::distr::Uniform) and `random_range`.
///
/// A sample takes 53 random bits, or 113 for [`f80`](crate::f80) and
/// [`f128`](crate::aliases::f128), to form a number `u` from 0 to 1 on an even grid (multiples of
/// `2^-53` or `2^-113` in `[0, 1)`), scales it by the width and adds it to the lower end as
/// `low + u * (high - low)`, as `rand` does for `f64`, and rounds the result into the format:
/// toward negative infinity in `low..high`, so that `high` is never drawn, and to nearest, ties to
/// even, in `low..=high`. Values between the points of that grid do not come up, and the last bits
/// of `f80` and `f128` are not exactly even. `Real` is the type that computes it: `f64` for the
/// formats of 16 bits or fewer, and `f128` for `f80` and `f128`. A zero is `+0`.
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UniformFloat<T, Real> {
  low: Real,
  width: Real,
  high: T,
  closed: bool,
}

impl<T, Real> UniformFloat<T, Real> {
  /// The rounding of a sample into the format.
  #[inline]
  const fn mode(&self) -> RoundingMode {
    if self.closed {
      RoundingMode::HalfEven
    } else {
      RoundingMode::Floor
    }
  }
}

impl<T: BinaryFloat, Real: RangeArithmetic> UniformFloat<T, Real> {
  /// The sampler of the range from `low` to `high`, `high` included if `closed`.
  #[inline]
  fn of_range(low: &T, high: &T, closed: bool) -> Result<Self, Error> {
    if !low.is_finite() || !high.is_finite() {
      return Err(Error::NonFinite);
    }
    if low > high || (low == high && !closed) {
      return Err(Error::EmptyRange);
    }
    let first = Real::bound(low);
    let width = Real::width(first, Real::bound(high)).ok_or(Error::NonFinite)?;
    Ok(Self {
      low: first,
      width,
      high: *high,
      closed,
    })
  }
}

/// `value`, with `+0` for a zero of either sign.
#[inline]
fn positive_zero<T: BinaryFloat>(value: T) -> T {
  if value.is_zero() { T::ZERO } else { value }
}

/// Whether the hardware rounds the result of an `f64` operation once. The x87 unit, which a 32-bit
/// x86 without SSE2 computes with, does not: there the operations of [`FloatNan`] do, on integers,
/// with the same results as every other target.
const HARDWARE: bool = !cfg!(all(target_arch = "x86", not(target_feature = "sse2")));

/// `high - low` rounded to nearest, ties to even, either in hardware or on integers.
#[inline]
fn f64_width(low: f64, high: f64, hardware: bool) -> f64 {
  if hardware {
    high - low
  } else {
    high.sub_round(&low, RoundingMode::HalfEven)
  }
}

/// `low + u * width`, with the product and the sum rounded one after the other, either in hardware
/// or on integers.
#[inline]
fn f64_number(low: f64, width: f64, u: f64, hardware: bool) -> f64 {
  if hardware {
    low + u * width
  } else {
    let part = u.mul_round(&width, RoundingMode::HalfEven);
    low.add_round(&part, RoundingMode::HalfEven)
  }
}

impl RangeArithmetic for f64 {
  #[inline]
  fn bound<T: BinaryFloat>(bound: &T) -> Self {
    bound.to_f64()
  }

  #[inline]
  fn width(low: Self, high: Self) -> Option<Self> {
    Some(f64_width(low, high, HARDWARE))
  }

  #[inline]
  fn sample<T: BinaryFloat, RngT: Rng + ?Sized>(
    range: &UniformFloat<T, Self>,
    rng: &mut RngT,
  ) -> T {
    const UNIT: f64 = 1.0 / (1u64 << f64::MANTISSA_DIGITS) as f64;
    // Exact: an integer of 53 bits times a power of two.
    let u = (rng.next_u64() >> (u64::BITS - f64::MANTISSA_DIGITS)) as f64 * UNIT;
    // The product and the sum are rounded one after the other. A fused operation would give other
    // samples on the targets that have it.
    let number = f64_number(range.low, range.width, u, HARDWARE);
    let value = T::round_from(number, range.mode());
    // The sum can round up to `high`.
    positive_zero(if value < range.high {
      value
    } else if range.closed {
      range.high
    } else {
      range.high.next_down()
    })
  }
}

impl RangeArithmetic for f128 {
  #[inline]
  fn bound<T: BinaryFloat>(bound: &T) -> Self {
    bound.to_f128()
  }

  #[inline]
  fn width(low: Self, high: Self) -> Option<Self> {
    // At most `1 + 2^-113` times the exact width, and `u` is at most `1 - 2^-113`: the product of a
    // sample is below the exact width, so the number is below `high`.
    let width = high.sub_round(&low, RoundingMode::HalfEven);
    width.is_finite().then_some(width)
  }

  #[inline]
  fn sample<T: BinaryFloat, RngT: Rng + ?Sized>(
    range: &UniformFloat<T, Self>,
    rng: &mut RngT,
  ) -> T {
    let u: Self = StandardUniform.sample(rng);
    // For an `f128` this rounding is that of the range, and the conversion below changes nothing.
    // An `f80` has 49 bits fewer at every magnitude, so a number that is rounded to odd here rounds
    // into it as the exact one does.
    let mode = if T::BITS == Self::BITS {
      range.mode()
    } else {
      RoundingMode::Up05
    };
    let number = u.mul_add_round(&range.width, &range.low, mode);
    positive_zero(T::round_from(number, range.mode()))
  }
}

/// Gives each format the arithmetic of its ranges.
macro_rules! range_formats {
  ($(($e:ty, $m:ty, $c:ty): $real:ty;)+) => {$(
    impl RangeFormat for ($e, $m, $c) {
      type Real = $real;
    }
  )+};
}

range_formats! {
  (U5, U10, Ieee): f64;
  (U8, U7, Ieee): f64;
  (U4, U3, NanOnly): f64;
  (U5, U2, Ieee): f64;
  (U2, U3, FiniteOnly): f64;
  (U3, U2, FiniteOnly): f64;
  (U2, U1, FiniteOnly): f64;
  (U15, U64, X87): f128;
  (U15, U112, Ieee): f128;
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<E, M, C, R> SampleUniform for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R> + RangeFormat,
  R: FloatRepr,
{
  type Sampler = UniformFloat<Self, <(E, M, C) as RangeFormat>::Real>;
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<E, M, C, R, Real> UniformSampler for UniformFloat<Float<E, M, C, R>, Real>
where
  (E, M, C): FloatLayout<R> + RangeFormat<Real = Real>,
  R: FloatRepr,
  Real: RangeArithmetic,
{
  type X = Float<E, M, C, R>;

  /// The sampler of `low..high`.
  ///
  /// # Errors
  ///
  /// Returns [`Error::NonFinite`] if a bound is a NaN or an infinity, [`Error::EmptyRange`] if
  /// `low` is not below `high`, and `NonFinite` if `high - low` is an infinity in `f128`, as it is
  /// from `MIN` to `MAX` of `f80` and `f128`.
  #[inline]
  fn new<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    Self::of_range(low.borrow(), high.borrow(), false)
  }

  /// The sampler of `low..=high`.
  ///
  /// # Errors
  ///
  /// Returns the errors of [`new`](Self::new), but takes a `low` that is equal to `high`.
  #[inline]
  fn new_inclusive<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    Self::of_range(low.borrow(), high.borrow(), true)
  }

  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Self::X {
    Real::sample(self, rng)
  }
}

#[cfg(all(
  test,
  not(any(karat_test_integers, karat_test_storage)),
  not(all(target_arch = "x86", not(target_feature = "sse2")))
))]
mod tests {
  use super::{f64_number, f64_width};
  use crate::{bf16, bigint::floats::Words};

  fn next_bound(words: &mut Words, index: usize) -> f64 {
    if index.is_multiple_of(2) {
      loop {
        let candidate = bf16::from_bits(words.next() as u16);
        if candidate.is_finite() {
          return candidate.to_f64();
        }
      }
    } else {
      let raw = words.next();
      let sign = raw & (1u64 << 63);
      // Biased exponent in `0..=2044` keeps `|x| < 2^1022`, so `high - low` is finite.
      let exp = ((raw >> 52) & 0x7ff) % 2045;
      let mant = raw & ((1u64 << 52) - 1);
      f64::from_bits(sign | (exp << 52) | mant)
    }
  }

  #[test]
  fn software_f64_matches_hardware() {
    const UNIT: f64 = 1.0 / (1u64 << f64::MANTISSA_DIGITS) as f64;
    let mut words = Words::new(0x5261_6e64_6636_3401);
    for index in 0..10_000 {
      let a = next_bound(&mut words, index);
      let b = next_bound(&mut words, index);
      let (low, high) = if a <= b { (a, b) } else { (b, a) };
      let u = (words.next() >> (u64::BITS - f64::MANTISSA_DIGITS)) as f64 * UNIT;
      let hw_width = f64_width(low, high, true);
      let sw_width = f64_width(low, high, false);
      assert_eq!(
        sw_width.to_bits(),
        hw_width.to_bits(),
        "width({low:?}, {high:?})"
      );
      let hw_number = f64_number(low, hw_width, u, true);
      let sw_number = f64_number(low, sw_width, u, false);
      assert_eq!(
        sw_number.to_bits(),
        hw_number.to_bits(),
        "number({low:?}, {hw_width:?}, {u:?})"
      );
    }
  }
}
