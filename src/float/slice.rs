//! Conversions between slices of floats, each element rounded once.
//!
//! Between the formats of 16 bits or fewer, `f32` and `f64`, an element goes through the bits of an
//! `f32`: [`lane`] reads them and [`encode`] rounds them into the target, both without a branch, a
//! table or a shift by a varying amount, so that a compiler can run the loop on the lanes of a
//! vector unit. Every other pair converts each element as the single value is converted. Both give
//! the same bits.

use super::{
  format::{Encoding, Spec},
  traits::BinaryFloat,
  word,
};
use crate::{RoundingMode, layout::Token};

mod sealed {
  /// Seals [`FloatSlice`](super::FloatSlice): only slices of floats implement it.
  pub trait Sealed {}

  impl<F: super::BinaryFloat> Sealed for [F] {}
}

/// Conversions between slices of floats, each element rounded once.
///
/// Implemented for `[T]` for every [`BinaryFloat`]: every [`Float`](crate::Float), `f32` and `f64`.
/// Each element is what the conversion of the single value gives, bit for bit, in every mode, for
/// an infinity and a NaN too. The buffer that a method writes is the slice that it is called on.
///
/// ```
/// use karat::{RoundingMode, bf16, f8e4m3, traits::FloatSlice};
///
/// let floats = [1.0_f32, 0.3, -500.0];
/// let mut weights = [bf16::ZERO; 3];
/// weights.cast_from_slice(&floats);
/// assert_eq!(weights.map(|x| x.to_bits()), [0x3f80, 0x3e9a, 0xc3fa]);
///
/// // 500 is beyond the format, so the element is its limit.
/// let mut small = [f8e4m3::ZERO; 3];
/// small.saturating_from_slice(&floats, RoundingMode::HalfEven);
/// assert_eq!(small.map(|x| x.to_bits()), [0x38, 0x2a, 0xfe]);
/// ```
///
/// This trait is sealed and cannot be implemented outside this crate.
pub trait FloatSlice: sealed::Sealed {
  /// Converts each element of `source` to the nearest value, ties to even, as
  /// [`cast`](crate::Float::cast) does.
  ///
  /// # Panics
  ///
  /// Panics if the two slices have different lengths, reporting the caller, before it writes
  /// anything.
  #[track_caller]
  fn cast_from_slice<S: BinaryFloat>(&mut self, source: &[S]);

  /// Converts each element of `source`, rounded with `mode`, as
  /// [`round_from`](BinaryFloat::round_from) does.
  ///
  /// # Panics
  ///
  /// Panics if the two slices have different lengths, reporting the caller, before it writes
  /// anything.
  #[track_caller]
  fn round_from_slice<S: BinaryFloat>(&mut self, source: &[S], mode: RoundingMode);

  /// Converts each element of `source`, rounded with `mode`, to `MAX` or `MIN` where it is beyond
  /// them, as [`saturating_from`](BinaryFloat::saturating_from) does.
  ///
  /// # Panics
  ///
  /// Panics if the two slices have different lengths, reporting the caller, before it writes
  /// anything.
  #[track_caller]
  fn saturating_from_slice<S: BinaryFloat>(&mut self, source: &[S], mode: RoundingMode);

  /// Returns the elements of `self`, each converted to the nearest value, ties to even, as
  /// [`cast`](crate::Float::cast) does.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[must_use]
  fn cast_to_vec<T: BinaryFloat>(&self) -> std::vec::Vec<T>;
}

impl<F: BinaryFloat> FloatSlice for [F] {
  #[inline]
  #[track_caller]
  fn cast_from_slice<S: BinaryFloat>(&mut self, source: &[S]) {
    check_lengths(self.len(), source.len());
    each(self, source, nearest::<S, F>);
  }

  #[inline]
  #[track_caller]
  fn round_from_slice<S: BinaryFloat>(&mut self, source: &[S], mode: RoundingMode) {
    check_lengths(self.len(), source.len());
    if through_lanes::<S::Format, F::Format>() {
      lanes::<S, F, false>(self, source, mode);
    } else {
      each(self, source, |value| F::round_from(value, mode));
    }
  }

  #[inline]
  #[track_caller]
  fn saturating_from_slice<S: BinaryFloat>(&mut self, source: &[S], mode: RoundingMode) {
    check_lengths(self.len(), source.len());
    if through_lanes::<S::Format, F::Format>() {
      lanes::<S, F, true>(self, source, mode);
    } else {
      each(self, source, |value| F::saturating_from(value, mode));
    }
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  fn cast_to_vec<T: BinaryFloat>(&self) -> std::vec::Vec<T> {
    self.iter().map(|value| nearest(*value)).collect()
  }
}

#[inline]
#[track_caller]
const fn check_lengths(target: usize, source: usize) {
  if target != source {
    unequal_lengths();
  }
}

/// Panics when the slices of a conversion have different lengths.
#[cold]
#[track_caller]
const fn unequal_lengths() -> ! {
  panic!("the source and the target slice have different lengths")
}

/// Converts each element of `source` into the element of `target` beside it.
#[inline(always)]
fn each<S: Copy, T>(target: &mut [T], source: &[S], convert: impl Fn(S) -> T) {
  for (target, source) in target.iter_mut().zip(source) {
    *target = convert(*source);
  }
}

// The modes as const arguments, so that each has a loop of its own.
const UP: u8 = RoundingMode::Up as u8;
const DOWN: u8 = RoundingMode::Down as u8;
const CEILING: u8 = RoundingMode::Ceiling as u8;
const FLOOR: u8 = RoundingMode::Floor as u8;
const HALF_UP: u8 = RoundingMode::HalfUp as u8;
const HALF_DOWN: u8 = RoundingMode::HalfDown as u8;
const HALF_EVEN: u8 = RoundingMode::HalfEven as u8;
const UP05: u8 = RoundingMode::Up05 as u8;

/// Converts each element through the bits of an `f32`, in a loop of the mode.
#[inline]
fn lanes<S: BinaryFloat, T: BinaryFloat, const SATURATING: bool>(
  target: &mut [T],
  source: &[S],
  mode: RoundingMode,
) {
  match mode {
    RoundingMode::Up => each(target, source, element::<S, T, { UP }, SATURATING>),
    RoundingMode::Down => each(target, source, element::<S, T, { DOWN }, SATURATING>),
    RoundingMode::Ceiling => each(target, source, element::<S, T, { CEILING }, SATURATING>),
    RoundingMode::Floor => each(target, source, element::<S, T, { FLOOR }, SATURATING>),
    RoundingMode::HalfUp => each(target, source, element::<S, T, { HALF_UP }, SATURATING>),
    RoundingMode::HalfDown => each(target, source, element::<S, T, { HALF_DOWN }, SATURATING>),
    RoundingMode::HalfEven => each(target, source, element::<S, T, { HALF_EVEN }, SATURATING>),
    RoundingMode::Up05 => each(target, source, element::<S, T, { UP05 }, SATURATING>),
  }
}

/// Whether elements may go through the lanes on this target. [`lane`] and [`encode`] compute with
/// subnormal `f32`s and with the exact error of an `f32` addition, which takes IEEE 754 arithmetic
/// without flushing subnormals to zero.
///
/// Only targets outside bare metal (`none`, `espidf`, which have no vector unit to gain from and
/// where a second form of the rounding takes flash) on architectures known to round each operation
/// to `f32` and keep subnormal `f32`s are listed here, including `x86` with SSE2 and little-endian
/// 64-bit PowerPC, which always has VSX. Every other target — such as `x86` without SSE2 (x87),
/// 32-bit ARM, PowerPC without VSX (whose vector features are not exposed to a stable compiler),
/// and C-SKY — takes the integer path.
const LANES: bool = cfg!(all(
  not(any(target_os = "none", target_os = "espidf")),
  any(
    target_arch = "x86_64",
    all(target_arch = "x86", target_feature = "sse2"),
    target_arch = "aarch64",
    target_arch = "arm64ec",
    target_arch = "wasm32",
    target_arch = "wasm64",
    target_arch = "riscv64",
    target_arch = "loongarch64",
    target_arch = "s390x",
    all(target_arch = "powerpc64", target_endian = "little"),
  )
));

/// Whether an element of the format `S` goes into the format `T` through the bits of an `f32`: from
/// a format of 32 bits or fewer into one of 64 bits or fewer, and from `f64` into one of 16 bits or
/// fewer.
const fn through_lanes<S: Spec, T: Spec>() -> bool {
  LANES && ((S::BITS <= 32 && T::BITS <= 64) || (S::BITS == 64 && T::BITS <= 16))
}

/// Whether the two formats are those of `f64` and `f32`, which the hardware rounds between.
const fn narrows<S: Spec, T: Spec>() -> bool {
  LANES && S::BITS == 64 && T::BITS == 32
}

/// The value of `T` nearest to `value`, ties to even.
#[inline(always)]
fn nearest<S: BinaryFloat, T: BinaryFloat>(value: S) -> T {
  if through_lanes::<S::Format, T::Format>() {
    element::<S, T, { HALF_EVEN }, false>(value)
  } else if narrows::<S::Format, T::Format>() {
    let bits = narrowed(value.word(Token::new()) as u64);
    T::from_word(bits as u128, Token::new())
  } else {
    T::round_from(value, RoundingMode::HalfEven)
  }
}

/// `value` in the format of `T`, rounded once, for a pair that [`through_lanes`] takes.
#[inline(always)]
fn element<S: BinaryFloat, T: BinaryFloat, const MODE: u8, const SATURATING: bool>(value: S) -> T {
  let x = lane::<S::Format>(value.word(Token::new()));
  let word = if <T::Format as Spec>::BITS <= 16 {
    encode::<T::Format, MODE, SATURATING>(x) as u128
  } else if <T::Format as Spec>::BITS == 32 {
    limited::<SATURATING>(x) as u128
  } else {
    widened::<SATURATING>(x) as u128
  };
  T::from_word(word, Token::new())
}

/// The bits of positive infinity in an `f32`.
const INFINITY: u32 = 0x7f80_0000;

/// The quiet bit of a NaN in an `f32`.
const QUIET: u32 = 0x0040_0000;

/// `2^exponent`, a normal `f32`.
const fn power_of_two(exponent: i32) -> f32 {
  f32::from_bits(((exponent + 127) as u32) << 23)
}

/// The value of `word`, an encoding of a format of 64 bits or fewer, as the bits of an `f32`, with
/// a NaN quieted.
///
/// A format of 32 bits or fewer has no value that an `f32` does not hold. An `f64` is rounded to
/// odd, after which one rounding into a format of 16 bits or fewer gives, in every mode, what one
/// rounding of the `f64` gives: an `f32` has at least two bits more than such a format at every
/// magnitude of its range.
#[inline(always)]
fn lane<F: Spec>(word: u128) -> u32 {
  if F::BITS == 64 {
    to_odd(word as u64)
  } else if F::BITS == 32 {
    let bits = word as u32;
    if bits & 0x7fff_ffff > INFINITY {
      bits | QUIET
    } else {
      bits
    }
  } else {
    decode::<F>(word as u32)
  }
}

/// The magnitude, in a format of 16 bits or fewer, that an infinity and an overflow away from zero
/// give: the infinity, the NaN or `MAX`, as the encoding has them.
const fn beyond<F: Spec>() -> u32 {
  match F::ENCODING {
    Encoding::Ieee => word::infinity::<F>() as u32,
    Encoding::NanOnly => word::nan::<F>() as u32,
    Encoding::FiniteOnly | Encoding::X87 => word::max::<F>() as u32,
  }
}

/// The value of `bits`, an encoding of a format of 16 bits or fewer, as the bits of an `f32`.
#[inline(always)]
fn decode<F: Spec>(bits: u32) -> u32 {
  let shift = 23 - F::SIGNIFICAND_BITS;
  let sign = (bits >> (F::BITS - 1)) << 31;
  let magnitude = bits & ((1 << (F::BITS - 1)) - 1);

  // The exponent field stands where an `f32` has its own, but counts from another bias. A power of
  // two makes up for that: the product is exact, and normalizes a subnormal of the format.
  let moved = magnitude << shift;
  let number = if F::BIAS == 127 {
    moved
  } else {
    (f32::from_bits(moved) * power_of_two(127 - F::BIAS)).to_bits()
  };

  let special = const { beyond::<F>() };
  let value = match F::ENCODING {
    Encoding::Ieee => {
      let infinity = INFINITY | moved;
      let infinity_or_nan = if magnitude > special {
        infinity | QUIET
      } else {
        infinity
      };
      if magnitude >= special {
        infinity_or_nan
      } else {
        number
      }
    }
    Encoding::NanOnly => {
      if magnitude == special {
        INFINITY | QUIET
      } else {
        number
      }
    }
    Encoding::FiniteOnly | Encoding::X87 => number,
  };
  value | sign
}

/// The bits of an `f32` for the NaN `bits` of an `f64`: quiet, with its sign and the top of its
/// payload.
#[inline(always)]
const fn nan_of_f64(bits: u64) -> u32 {
  ((bits >> 32) as u32 & 0x8000_0000) | INFINITY | QUIET | ((bits >> 29) as u32 & 0x003f_ffff)
}

/// The `f64` of `bits` rounded to odd into an `f32`: toward zero, with the last bit set if anything
/// was cut off.
#[inline(always)]
fn to_odd(bits: u64) -> u32 {
  let value = f64::from_bits(bits);
  let nearest = value as f32;
  let back = f64::from(nearest);
  let toward_zero = nearest
    .to_bits()
    .wrapping_sub((back.abs() > value.abs()) as u32);
  if value.is_nan() {
    nan_of_f64(bits)
  } else {
    toward_zero | (back != value) as u32
  }
}

/// The `f64` of `bits` rounded to the nearest `f32`, ties to even.
#[inline(always)]
fn narrowed(bits: u64) -> u32 {
  let value = f64::from_bits(bits);
  if value.is_nan() {
    nan_of_f64(bits)
  } else {
    (value as f32).to_bits()
  }
}

/// The `f32` of the bits `x`, or with `SATURATING` the limit of its sign for an infinity.
#[inline(always)]
const fn limited<const SATURATING: bool>(x: u32) -> u32 {
  if SATURATING && x & 0x7fff_ffff == INFINITY {
    // The bits below those of an infinity are those of `MAX`.
    x - 1
  } else {
    x
  }
}

/// The bits of the `f64` with the value of the `f32` of the bits `x`, or with `SATURATING` the
/// limit of its sign for an infinity.
#[inline(always)]
fn widened<const SATURATING: bool>(x: u32) -> u64 {
  let magnitude = x & 0x7fff_ffff;
  let sign = ((x & 0x8000_0000) as u64) << 32;
  // Rust does not promise the bits of a NaN across a conversion.
  let nan = sign | 0x7ff0_0000_0000_0000 | (((x & 0x007f_ffff) as u64) << 29);
  let number = f64::from(f32::from_bits(x)).to_bits();
  if magnitude > INFINITY {
    nan
  } else if SATURATING && magnitude == INFINITY {
    sign | 0x7fef_ffff_ffff_ffff
  } else {
    number
  }
}

/// `z / 2^shift` rounded to an integer in the mode `MODE`, of a value with the sign `negative`.
/// Requires `z < 2^31` and `1 <= shift < 31`.
#[inline(always)]
pub(super) const fn round_shift<const MODE: u8>(z: u32, shift: u32, negative: bool) -> u32 {
  let kept = z >> shift;
  let rest = (1 << shift) - 1;
  let half = 1 << (shift - 1);
  // What is added carries into the kept bits exactly where the mode rounds away from zero.
  let increment = match MODE {
    // To odd, the rule of this mode in base 2.
    UP05 => return kept | (z & rest != 0) as u32,
    DOWN => 0,
    UP => rest,
    CEILING if negative => 0,
    CEILING => rest,
    FLOOR if negative => rest,
    FLOOR => 0,
    HALF_UP => half,
    HALF_DOWN => half - 1,
    _ => half - 1 + (kept & 1),
  };
  z.wrapping_add(increment) >> shift
}

/// The `f32` of the bits `x` rounded once into a format of 16 bits or fewer. A NaN in `x` is quiet,
/// as [`lane`] makes it, and its quiet bit lands on that of the format.
#[inline(always)]
fn encode<F: Spec, const MODE: u8, const SATURATING: bool>(x: u32) -> u32 {
  let shift = 23 - F::SIGNIFICAND_BITS;
  let negative = x >> 31 != 0;
  let a = x & 0x7fff_ffff;

  // `z >> shift` is the magnitude toward zero, `offset` too high, and the low `shift` bits of `z`
  // are what is left to round.
  let (z, offset) = if F::BIAS == 127 {
    (a, 0)
  } else {
    let offset = ((127 - F::BIAS) as u32) << F::SIGNIFICAND_BITS;
    let least = power_of_two(F::EMIN);
    // Below the smallest normal, adding it moves the last kept bit to a fixed place. The error of
    // that sum is exact, and corrects the sum to one rounded to odd, so that one rounding is left.
    let value = f32::from_bits(a);
    let sum = value + least;
    let error = value - (sum - least);
    let odd = sum.to_bits().wrapping_sub((error < 0.0) as u32) | (error != 0.0) as u32;
    if a < least.to_bits() {
      (odd, offset + (1 << F::SIGNIFICAND_BITS))
    } else {
      (a, offset)
    }
  };

  let magnitude = round_shift::<MODE>(z, shift, negative).wrapping_sub(offset);

  let max = const { word::max::<F>() as u32 };
  let special = const { beyond::<F>() };
  let limit = if SATURATING { max } else { special };
  let away = match MODE {
    DOWN | UP05 => false,
    CEILING => !negative,
    FLOOR => negative,
    _ => true,
  };
  let overflow = if away { limit } else { max };
  let magnitude = if magnitude > max { overflow } else { magnitude };
  let magnitude = if a == INFINITY { limit } else { magnitude };

  let nan = match F::ENCODING {
    Encoding::Ieee => special | ((a & 0x007f_ffff) >> shift),
    Encoding::NanOnly => special,
    Encoding::FiniteOnly | Encoding::X87 => 0,
  };
  let magnitude = if a > INFINITY { nan } else { magnitude };
  let sign = if matches!(F::ENCODING, Encoding::FiniteOnly) && a > INFINITY {
    0
  } else {
    (x >> 31) << (F::BITS - 1)
  };
  magnitude | sign
}
