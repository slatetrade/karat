//! Standard operator implementations and the sealed generic traits [`BinaryFloat`], [`FloatNan`]
//! and [`FloatInfinity`].

use core::{
  cmp::Ordering,
  fmt::{Debug, Display, LowerExp, UpperExp},
  iter::{Product, Sum},
  num::FpCategory,
  ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Rem, RemAssign, Sub, SubAssign},
  str::FromStr,
};

use super::{
  Float, FloatClass, FloatSource, IntFromFloat, ParseFloatError,
  constants::{self, declare_constants, float_constants},
  convert,
  format::{
    Binary32, Binary64, Binary128, FloatLayout, FloatRepr, InfinityEncoding, NanEncoding, Spec,
  },
  parse, round,
  storage::{bits_out_of_range, invalid_clamp},
  word,
};
use crate::{
  FromFloatError, RoundingMode, TryNewError, aliases, integer::strict_float, layout::Token,
};

mod sealed {
  use crate::{
    float::{
      Float,
      format::{Binary32, Binary64, FloatLayout, FloatRepr, Spec},
      text::{self, Shortest},
    },
    layout::Token,
  };

  /// Seals the float traits: only `Float`, `f32` and `f64` implement them. It gives the conversions
  /// of slices the format and the bits of an element,
  /// and the decimals the shortest text of a value.
  pub trait Sealed: Sized {
    /// The format.
    type Format: Spec;

    /// The bits, zero above those of the format.
    fn word(self, token: Token) -> u128;

    /// The float with the bits `word`, which must be an encoding of the format.
    fn from_word(word: u128, token: Token) -> Self;

    /// The shortest decimal of the magnitude of the value, or zero for a zero. Requires a finite
    /// value.
    fn shortest(&self, token: Token) -> Shortest;
  }

  impl<E, M, C, R> Sealed for Float<E, M, C, R>
  where
    (E, M, C): FloatLayout<R>,
    R: FloatRepr,
  {
    type Format = (E, M, C);

    #[inline(always)]
    fn word(self, token: Token) -> u128 {
      self.repr.word(token)
    }

    #[inline(always)]
    fn from_word(word: u128, token: Token) -> Self {
      Self::wrap(R::from_word(word, token))
    }

    #[inline]
    fn shortest(&self, token: Token) -> Shortest {
      text::shortest_of::<(E, M, C)>(self.repr.word(token))
    }
  }

  impl Sealed for f32 {
    type Format = Binary32;

    #[inline(always)]
    fn word(self, _: Token) -> u128 {
      self.to_bits() as u128
    }

    #[inline(always)]
    fn from_word(word: u128, _: Token) -> Self {
      Self::from_bits(word as u32)
    }

    #[inline]
    fn shortest(&self, _: Token) -> Shortest {
      text::shortest_of::<Binary32>(u128::from(f32::to_bits(*self)))
    }
  }

  impl Sealed for f64 {
    type Format = Binary64;

    #[inline(always)]
    fn word(self, _: Token) -> u128 {
      self.to_bits() as u128
    }

    #[inline(always)]
    fn from_word(word: u128, _: Token) -> Self {
      Self::from_bits(word as u64)
    }

    #[inline]
    fn shortest(&self, _: Token) -> Shortest {
      text::shortest_of::<Binary64>(u128::from(f64::to_bits(*self)))
    }
  }
}

/// Dispatches a kernel on one or more `Float<E, M, C, R>` operands through `FloatCore::word`.
macro_rules! repr_kernel {
  ($kernel:ident($($value:expr),+)) => {
    if Self::BITS <= u32::BITS {
      word::small::$kernel::<(E, M, C)>($($value.repr.word(Token::new()) as u32),+)
    } else {
      word::wide::$kernel::<(E, M, C)>($($value.repr.word(Token::new())),+)
    }
  };
}

/// Dispatches a word-returning kernel on one or more `Float<E, M, C, R>` operands through
/// `FloatCore::word`, returning the result word as a `u128`.
macro_rules! repr_kernel_word {
  ($kernel:ident($($value:expr),+ $(; $argument:expr)*)) => {
    if Self::BITS <= u32::BITS {
      word::small::$kernel::<(E, M, C)>($($value.repr.word(Token::new()) as u32),+ $(, $argument)*) as u128
    } else {
      word::wide::$kernel::<(E, M, C)>($($value.repr.word(Token::new())),+ $(, $argument)*)
    }
  };
}

impl<E, M, C, R> Neg for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  type Output = Self;

  #[inline]
  fn neg(self) -> Self {
    Self::wrap(R::from_word(repr_kernel_word!(neg(self)), Token::new()))
  }
}

impl<E, M, C, R> Neg for &Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  type Output = Float<E, M, C, R>;

  #[inline]
  fn neg(self) -> Float<E, M, C, R> {
    let word = if Float::<E, M, C, R>::BITS <= u32::BITS {
      word::small::neg::<(E, M, C)>(self.repr.word(Token::new()) as u32) as u128
    } else {
      word::wide::neg::<(E, M, C)>(self.repr.word(Token::new()))
    };
    Float::wrap(R::from_word(word, Token::new()))
  }
}

impl<E, M, C, R> PartialEq for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    repr_kernel!(eq(self, other))
  }
}

impl<E, M, C, R> PartialOrd for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  #[inline]
  fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
    repr_kernel!(partial_cmp(self, other))
  }
}

impl<E, M, C, R> FromStr for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  type Err = ParseFloatError;

  /// Reads a text as `parse` does: see [Text](Float#text).
  #[inline]
  fn from_str(text: &str) -> Result<Self, ParseFloatError> {
    parse::rounded::<(E, M, C)>(text, RoundingMode::HalfEven)
      .map(|bits| Self::wrap(R::from_word(bits, Token::new())))
  }
}

/// Generic interface to every binary floating-point type: every [`Float`] (of any valid format and
/// storage) and the native floats `f32` and `f64`.
///
/// Every implementor is a [`FloatSource`], so generic code converts one into another, and writes
/// itself as text: a [`Float`] as its docs say (see [Text](Float#text)), `f32` and `f64` as core
/// writes them. Every implementor reads a text in every rounding mode, which core's `FromStr` for
/// `f32` and `f64` does not. Every method follows the rules documented on [`Float`] for every
/// implementor, including `f32` and `f64`. Where this trait differs from std's inherent methods on
/// `f32` and `f64`:
///
/// - [`max`](Self::max) and [`min`](Self::min) order `-0` below `+0` and return the first of two
///   NaNs quieted, whereas std leaves signed zeros unspecified and returns an unspecified NaN;
/// - [`signum`](Self::signum) of a NaN returns it quieted (preserving sign and payload), whereas
///   std returns `NAN`;
/// - [`clamp`](Self::clamp) of a NaN returns it quieted, whereas std returns it unchanged;
/// - [`maximum`](Self::maximum) and [`minimum`](Self::minimum) are available on stable Rust
///   through this trait;
/// - the roundings to an integral value and the neighbors return a NaN quieted, with its sign and
///   payload, and [`fract`](Self::fract) of an infinity the default NaN, where std leaves the bits
///   of a NaN result open; they need no `std`.
///
/// On `f32` and `f64`, call the trait's methods fully qualified, as in `BinaryFloat::max(&a, &b)`:
/// a method call reaches the inherent method of the same name where std has one, and
/// `a.maximum(&b)`, `a.minimum(&b)`, `a.to_int_checked()`, `a.to_int_saturating()` and
/// `a.to_int_strict()` raise the `unstable_name_collisions` lint while std's own are unstable.
///
/// ```
/// use karat::{bf16, traits::BinaryFloat};
///
/// fn max_abs<T: BinaryFloat>(a: &T, b: &T) -> T {
///   a.abs().max(&b.abs())
/// }
///
/// assert_eq!(max_abs(&-2.5_f32, &1.5_f32), 2.5_f32);
/// assert!(max_abs(&bf16::NEG_ONE, &bf16::ZERO) == bf16::ONE);
/// assert_eq!(format!("{:?}", max_abs(&bf16::NEG_ONE, &bf16::ZERO)), "1.0");
///
/// // Calling on `f32` directly uses the fully qualified trait method.
/// assert_eq!(BinaryFloat::max(&-0.0_f32, &0.0_f32).to_bits(), 0.0_f32.to_bits());
/// assert_eq!(BinaryFloat::maximum(&1.0_f32, &f32::from_bits(0x7f80_0001)).to_bits(), 0x7fc0_0001);
/// ```
///
/// This trait is sealed and cannot be implemented outside this crate.
pub trait BinaryFloat:
  sealed::Sealed
  + Copy
  + Default
  + Debug
  + Display
  + LowerExp
  + UpperExp
  + PartialEq
  + PartialOrd
  + Neg<Output = Self>
  + FloatSource
{
  /// The storage of the bits: `Repr` for [`Float`], `u32` for `f32` and `u64` for `f64`.
  type Repr: Copy;

  /// Total width of the encoding in bits, `1 + EXPONENT_BITS + SIGNIFICAND_BITS`.
  const BITS: u32;
  /// Number of bits in the biased exponent field.
  const EXPONENT_BITS: u32;
  /// Number of significand bits stored in the encoding.
  const SIGNIFICAND_BITS: u32;
  /// Exponent bias, `2^(EXPONENT_BITS - 1) - 1`.
  const EXPONENT_BIAS: i32;
  /// Radix (base) of the representation, `2`.
  const RADIX: u32;
  /// Number of significant digits in base 2, leading bit included.
  const MANTISSA_DIGITS: u32;
  /// Approximate number of significant digits in base 10.
  const DIGITS: u32;
  /// One greater than the minimum possible normal power of 2 exponent.
  const MIN_EXP: i32;
  /// One greater than the maximum possible finite power of 2 exponent.
  const MAX_EXP: i32;
  /// Minimum `x` such that `10^x` is at least the smallest normal value.
  const MIN_10_EXP: i32;
  /// Maximum `x` such that `10^x` is at most the largest finite value.
  const MAX_10_EXP: i32;

  /// Positive zero (`+0`).
  const ZERO: Self;
  /// Negative zero (`-0`).
  const NEG_ZERO: Self;
  /// Positive one (`+1`).
  const ONE: Self;
  /// Negative one (`-1`).
  const NEG_ONE: Self;
  /// The largest finite value.
  const MAX: Self;
  /// The smallest finite value (`-MAX`).
  const MIN: Self;
  /// The smallest positive normal value.
  const MIN_POSITIVE: Self;
  /// The smallest positive value, a subnormal.
  const MIN_POSITIVE_SUBNORMAL: Self;
  /// The largest subnormal value.
  const MAX_SUBNORMAL: Self;
  /// Machine epsilon, `2^(1 - MANTISSA_DIGITS)`.
  const EPSILON: Self;

  /// Returns the bit pattern of the float in its storage.
  #[must_use]
  fn to_bits(&self) -> Self::Repr;

  /// Creates a float from its bit pattern in the storage.
  ///
  /// # Panics
  ///
  /// Panics in every build if any bit at index [`BITS`](Self::BITS) or above is set in `bits`.
  #[must_use]
  #[track_caller]
  fn from_bits(bits: Self::Repr) -> Self;

  /// Creates a float from its bit pattern in the storage.
  ///
  /// # Errors
  ///
  /// Returns [`TryNewError`] if any bit at index [`BITS`](Self::BITS) or above is set in `bits`.
  fn try_from_bits(bits: Self::Repr) -> Result<Self, TryNewError>;

  /// Creates a float from the low [`BITS`](Self::BITS) bits of `bits`, clearing every bit at index
  /// `BITS` or above.
  #[must_use]
  fn wrapping_from_bits(bits: Self::Repr) -> Self;

  /// Returns `true` if this value is NaN.
  #[must_use]
  fn is_nan(&self) -> bool;

  /// Returns `true` if this value is positive infinity or negative infinity.
  #[must_use]
  fn is_infinite(&self) -> bool;

  /// Returns `true` if this value is neither infinite nor NaN.
  #[must_use]
  fn is_finite(&self) -> bool;

  /// Returns `true` if this value is positive zero or negative zero.
  #[must_use]
  fn is_zero(&self) -> bool;

  /// Returns `true` if this value is normal.
  #[must_use]
  fn is_normal(&self) -> bool;

  /// Returns `true` if this value is subnormal.
  #[must_use]
  fn is_subnormal(&self) -> bool;

  /// Returns `true` if the sign bit is clear.
  #[must_use]
  fn is_sign_positive(&self) -> bool;

  /// Returns `true` if the sign bit is set.
  #[must_use]
  fn is_sign_negative(&self) -> bool;

  /// Returns `true` if this encoding is canonical.
  #[must_use]
  fn is_canonical(&self) -> bool;

  /// Returns the floating-point category of this value.
  #[must_use]
  fn classify(&self) -> FpCategory;

  /// Returns the IEEE 754 §5.7.2 class of this value.
  #[must_use]
  fn class(&self) -> FloatClass;

  /// Returns the absolute value of `self` by clearing the sign bit.
  #[must_use]
  fn abs(&self) -> Self;

  /// Returns `-self` by flipping the sign bit.
  #[must_use]
  fn neg(&self) -> Self;

  /// Returns a value with the magnitude and payload bits of `self` and the sign bit of `sign`.
  #[must_use]
  fn copysign(&self, sign: &Self) -> Self;

  /// Returns a value representing the sign of `self`, quieting NaNs while keeping sign and payload
  /// (and returning the default NaN for unsupported [`X87`](crate::X87) encodings).
  #[must_use]
  fn signum(&self) -> Self;

  /// Returns the ordering between `self` and `other` under IEEE 754 `totalOrder`.
  #[must_use]
  fn total_cmp(&self, other: &Self) -> Ordering;

  /// Returns the maximum of `self` and `other` (IEEE 754-2019 `maximumNumber`), ordering `-0`
  /// below `+0`. A NaN operand, an unsupported [`X87`](crate::X87) encoding included, gives way to
  /// a number; two NaNs give `self` quieted, or the default NaN if either is unsupported.
  #[must_use]
  fn max(&self, other: &Self) -> Self;

  /// Returns the minimum of `self` and `other` (IEEE 754-2019 `minimumNumber`), ordering `-0`
  /// below `+0`. A NaN operand, an unsupported [`X87`](crate::X87) encoding included, gives way to
  /// a number; two NaNs give `self` quieted, or the default NaN if either is unsupported.
  #[must_use]
  fn min(&self, other: &Self) -> Self;

  /// Returns the maximum of `self` and `other`, propagating NaNs (IEEE 754-2019 `maximum`).
  #[must_use]
  fn maximum(&self, other: &Self) -> Self;

  /// Returns the minimum of `self` and `other`, propagating NaNs (IEEE 754-2019 `minimum`).
  #[must_use]
  fn minimum(&self, other: &Self) -> Self;

  /// Restricts `self` to `[min, max]` using IEEE 754 comparisons, quieting a NaN `self`.
  ///
  /// # Panics
  ///
  /// Panics in every build if `min > max` by IEEE 754 comparison or if either bound is NaN.
  #[must_use]
  #[track_caller]
  fn clamp(&self, min: &Self, max: &Self) -> Self;

  /// Rounds the value to an integer with `mode`, as IEEE 754's `roundToIntegral` operations do.
  #[must_use]
  fn round_to_integral(&self, mode: RoundingMode) -> Self;

  /// Returns the largest integer that is at most `self`.
  #[must_use]
  fn floor(&self) -> Self;

  /// Returns the smallest integer that is at least `self`.
  #[must_use]
  fn ceil(&self) -> Self;

  /// Returns the integer part of `self`, rounding toward zero.
  #[must_use]
  fn trunc(&self) -> Self;

  /// Returns the nearest integer to `self`, a tie away from zero.
  #[must_use]
  fn round(&self) -> Self;

  /// Returns the nearest integer to `self`, a tie to the even one.
  #[must_use]
  fn round_ties_even(&self) -> Self;

  /// Returns the fractional part of `self`, `self - self.trunc()`, exactly.
  #[must_use]
  fn fract(&self) -> Self;

  /// Returns the least value of the format that is greater than `self`, as IEEE 754's `nextUp`
  /// does.
  #[must_use]
  fn next_up(&self) -> Self;

  /// Returns the greatest value of the format that is less than `self`, as IEEE 754's `nextDown`
  /// does.
  #[must_use]
  fn next_down(&self) -> Self;

  /// Converts the value to the nearest `f32`, ties to even, or to the infinity of its sign beyond
  /// the range of `f32`.
  #[must_use]
  fn to_f32(&self) -> f32;

  /// Converts the value to the nearest `f64`, ties to even, or to the infinity of its sign beyond
  /// the range of `f64`.
  #[must_use]
  fn to_f64(&self) -> f64;

  /// Converts the value to an `f32`, rounded once with `mode`.
  #[must_use]
  fn round_to_f32(&self, mode: RoundingMode) -> f32;

  /// Converts the value to an `f64`, rounded once with `mode`.
  #[must_use]
  fn round_to_f64(&self, mode: RoundingMode) -> f64;

  /// Converts the value to an [`f128`](crate::aliases::f128), which holds every value of every
  /// format exactly.
  #[must_use]
  fn to_f128(&self) -> aliases::f128;

  /// Converts `source`, rounded once with `mode`.
  ///
  /// See [Conversions](Float#conversions) for the results on overflow, infinities and NaNs. It is
  /// generic, so it is not `const`: in a constant, `round_from_f128(x.to_f128(), mode)` converts
  /// any `Float`.
  #[must_use]
  fn round_from<S: FloatSource>(source: S, mode: RoundingMode) -> Self;

  /// Converts `source`, rounded with `mode`, or the limit of the finite range that it passes:
  /// `MAX` above it and `MIN` below it, in every mode.
  ///
  /// It never returns an infinity. A NaN stays a NaN, and gives `+0` where the format has none.
  #[must_use]
  fn saturating_from<S: FloatSource>(source: S, mode: RoundingMode) -> Self;

  /// Converts `source`, rounded with `mode`, or returns `None` if the rounded value is beyond the
  /// finite range.
  ///
  /// It also returns `None` for an infinity or a NaN that the format does not have. A value that
  /// was rounded, to zero included, is `Some`.
  #[must_use]
  fn checked_from<S: FloatSource>(source: S, mode: RoundingMode) -> Option<Self>;

  /// Converts `source` if the format holds it exactly.
  ///
  /// An infinity and a NaN convert where the format has them; a NaN keeps its sign and the top
  /// bits of its payload, and is quiet.
  ///
  /// # Errors
  ///
  /// - [`FromFloatError::Nan`] if `source` is a NaN that the format does not have;
  /// - [`FromFloatError::Infinite`] if `source` is an infinity that the format does not have;
  /// - [`FromFloatError::PosOverflow`] if `source` is above `MAX`, judged on the value itself;
  /// - [`FromFloatError::NegOverflow`] if `source` is below `MIN`, judged on the value itself;
  /// - [`FromFloatError::Inexact`] for any other value that the format does not hold.
  fn exact_from<S: FloatSource>(source: S) -> Result<Self, FromFloatError>;

  /// Converts the value, truncated toward zero, to the integer `I`, or returns `None` if it is a
  /// NaN or an infinity, or if the truncated value is outside the range of `I`, as the native
  /// `to_int_checked` does, still unstable
  /// ([#159913](https://github.com/rust-lang/rust/issues/159913)).
  #[must_use]
  #[inline]
  fn to_int_checked<I: IntFromFloat>(&self) -> Option<I> {
    convert::rounded(self.unpacked(Token::new()), RoundingMode::Down).ok()
  }

  /// Converts the value, truncated toward zero, to the integer `I`, or to the bound of its range
  /// that the value passes, as `as` converts `f32` and `f64`: `MAX` above the range and for
  /// positive infinity, `MIN` below it and for negative infinity, and zero for a NaN.
  #[must_use]
  #[inline]
  fn to_int_saturating<I: IntFromFloat>(&self) -> I {
    convert::saturated(self.unpacked(Token::new()))
  }

  /// Converts the value, truncated toward zero, to the integer `I`.
  ///
  /// # Panics
  ///
  /// Panics in every build, reporting the caller, if the value is a NaN or an infinity, or if the
  /// truncated value is outside the range of `I`, with the message of the native `to_int_strict`;
  /// [`to_int_checked`](Self::to_int_checked) returns `None` instead.
  #[must_use]
  #[inline]
  #[track_caller]
  fn to_int_strict<I: IntFromFloat>(&self) -> I {
    match self.to_int_checked() {
      Some(integer) => integer,
      None => strict_float(),
    }
  }

  /// Reads a number, an infinity or a NaN, rounded to nearest, ties to even.
  ///
  /// The number of the text is rounded once, however long the text is. It takes the forms that
  /// `f64` takes: see [Text](Float#text).
  ///
  /// # Errors
  ///
  /// Returns [`Empty`](crate::ParseFloatErrorKind::Empty) for an empty text,
  /// [`Invalid`](crate::ParseFloatErrorKind::Invalid) for one that is no number, infinity or NaN,
  /// and [`Unrepresentable`](crate::ParseFloatErrorKind::Unrepresentable) for an infinity or a NaN
  /// that the format does not have.
  #[inline]
  fn parse(text: &str) -> Result<Self, ParseFloatError> {
    Self::round_from_str(text, RoundingMode::HalfEven)
  }

  /// Reads a text as [`parse`](Self::parse) does, rounded once with `mode`.
  ///
  /// A number beyond the finite range gives what [`round_from_f64`](Float::round_from_f64) gives.
  ///
  /// # Errors
  ///
  /// Returns [`Empty`](crate::ParseFloatErrorKind::Empty) for an empty text,
  /// [`Invalid`](crate::ParseFloatErrorKind::Invalid) for one that is no number, infinity or NaN,
  /// and [`Unrepresentable`](crate::ParseFloatErrorKind::Unrepresentable) for an infinity or a NaN
  /// that the format does not have.
  fn round_from_str(text: &str, mode: RoundingMode) -> Result<Self, ParseFloatError>;

  /// Reads a text, rounded with `mode`, or the limit of the finite range that its number passes:
  /// `MAX` above it and `MIN` below it, in every mode.
  ///
  /// An infinity gives the limit of its sign too.
  ///
  /// # Errors
  ///
  /// Returns [`Empty`](crate::ParseFloatErrorKind::Empty) for an empty text,
  /// [`Invalid`](crate::ParseFloatErrorKind::Invalid) for one that is no number, infinity or NaN,
  /// and [`Unrepresentable`](crate::ParseFloatErrorKind::Unrepresentable) for an infinity or a NaN
  /// that the format does not have.
  fn saturating_from_str(text: &str, mode: RoundingMode) -> Result<Self, ParseFloatError>;

  /// Reads a text, rounded with `mode`, or returns an error if the rounded number is beyond the
  /// finite range.
  ///
  /// A number that was rounded, to zero included, is `Ok`.
  ///
  /// # Errors
  ///
  /// Returns [`Empty`](crate::ParseFloatErrorKind::Empty) for an empty text,
  /// [`Invalid`](crate::ParseFloatErrorKind::Invalid) for one that is no number, infinity or NaN,
  /// [`Unrepresentable`](crate::ParseFloatErrorKind::Unrepresentable) for an infinity or a NaN
  /// that the format does not have, and [`Overflow`](crate::ParseFloatErrorKind::Overflow) for a
  /// rounded number beyond the finite range.
  fn checked_from_str(text: &str, mode: RoundingMode) -> Result<Self, ParseFloatError>;

  /// Reads a text whose number the format holds exactly.
  ///
  /// The text that `{}` writes is the shortest one, and seldom the exact value:
  /// [`parse`](Self::parse) reads it back.
  ///
  /// # Errors
  ///
  /// Returns [`Empty`](crate::ParseFloatErrorKind::Empty) for an empty text,
  /// [`Invalid`](crate::ParseFloatErrorKind::Invalid) for one that is no number, infinity or NaN,
  /// [`Unrepresentable`](crate::ParseFloatErrorKind::Unrepresentable) for an infinity or a NaN
  /// that the format does not have, [`Overflow`](crate::ParseFloatErrorKind::Overflow) for a
  /// number beyond the finite range, and [`Inexact`](crate::ParseFloatErrorKind::Inexact) for one
  /// in it that the format does not hold.
  fn exact_from_str(text: &str) -> Result<Self, ParseFloatError>;
}

/// Binary floating-point types whose encoding has NaNs, and with them the mathematical constants
/// and the arithmetic: every [`Float`] with a [`NanEncoding`] ([`Ieee`](crate::Ieee),
/// [`X87`](crate::X87) and [`NanOnly`](crate::NanOnly)), and `f32` and `f64`.
///
/// The supertraits give generic code the operators `+`, `-`, `*`, `/` and `%` with a value on the
/// right, their assignments, `Sum` and `Product`. For `f32` and `f64` those are the native ones,
/// which round to nearest, ties to even, and leave the bits of a NaN result open;
/// [`add_round`](Self::add_round) and the other methods follow the rules of [`Float`] for them
/// too. Call [`midpoint`](Self::midpoint), [`to_degrees`](Self::to_degrees),
/// [`to_radians`](Self::to_radians), [`sqrt`](Self::sqrt), [`mul_add`](Self::mul_add),
/// [`recip`](Self::recip), [`div_euclid`](Self::div_euclid) and [`rem_euclid`](Self::rem_euclid)
/// on them fully qualified: they have inherent methods of these names.
/// [`div_euclid`](Self::div_euclid) differs from that of `f32` and `f64`, which rounds the
/// quotient before it takes the integer and so can give the next one.
///
/// This trait is sealed and cannot be implemented outside this crate.
pub trait FloatNan:
  BinaryFloat
  + Add<Output = Self>
  + Sub<Output = Self>
  + Mul<Output = Self>
  + Div<Output = Self>
  + Rem<Output = Self>
  + AddAssign
  + SubAssign
  + MulAssign
  + DivAssign
  + RemAssign
  + Sum
  + Product
{
  /// The default quiet NaN: positive, quiet, with a zero payload.
  const NAN: Self;
  float_constants!(declare_constants![Self]);

  /// Returns `true` if this value is a signaling NaN (including unsupported [`X87`](crate::X87)
  /// encodings).
  #[must_use]
  fn is_signaling_nan(&self) -> bool;

  /// Returns `self + rhs`, the exact sum rounded once with `mode`.
  ///
  /// The first NaN operand comes back quieted, and infinities of opposite signs give the default
  /// NaN. An exact sum of zero is `+0`, or `-0` under [`RoundingMode::Floor`], but two zeros of
  /// one sign keep it. An unsupported [`X87`](crate::X87) operand gives the default NaN.
  #[must_use]
  fn add_round(&self, rhs: &Self, mode: RoundingMode) -> Self;

  /// Returns `self - rhs`, the exact difference rounded once with `mode`.
  ///
  /// It is the sum of `self` and `-rhs`, but a NaN `rhs` keeps its own sign. See
  /// [`add_round`](Self::add_round) for the rules on NaNs, infinities, zeros and unsupported
  /// [`X87`](crate::X87) operands.
  #[must_use]
  fn sub_round(&self, rhs: &Self, mode: RoundingMode) -> Self;

  /// Returns `self * rhs`, the exact product rounded once with `mode`.
  ///
  /// The first NaN operand comes back quieted, and a zero times an infinity gives the default NaN.
  /// A product that is zero or rounds to zero has the sign of the exact product. An unsupported
  /// [`X87`](crate::X87) operand gives the default NaN.
  #[must_use]
  fn mul_round(&self, rhs: &Self, mode: RoundingMode) -> Self;

  /// Returns the mean of `self` and `rhs`, `(self + rhs) / 2`, the exact value rounded once to
  /// nearest, ties to even.
  ///
  /// It does not overflow for two finite operands. NaNs, infinities and zeros behave as in
  /// [`add_round`](Self::add_round).
  #[must_use]
  fn midpoint(&self, rhs: &Self) -> Self;

  /// Converts radians to degrees: `self` times `180 / π`, as `f64` does.
  ///
  /// The factor is rounded into the format, and the product is rounded once more, each to nearest,
  /// ties to even, so the result can be a few units of its last place off. NaNs, infinities and
  /// zeros behave as in [`mul_round`](Self::mul_round).
  #[must_use]
  fn to_degrees(&self) -> Self;

  /// Converts degrees to radians: `self` times `π / 180`, as `f64` does.
  ///
  /// The factor is rounded into the format, and the product is rounded once more, each to nearest,
  /// ties to even, so the result can be a few units of its last place off. NaNs, infinities and
  /// zeros behave as in [`mul_round`](Self::mul_round).
  #[must_use]
  fn to_radians(&self) -> Self;

  /// Returns `self / rhs`, the exact quotient rounded once with `mode`.
  ///
  /// The first NaN operand comes back quieted. A zero over a zero and an infinity over an infinity
  /// give the default NaN. A nonzero number over a zero gives the infinity with the sign of the
  /// quotient, whatever the mode, or the NaN with that sign in a format without infinities. A
  /// quotient that is zero or rounds to zero has the sign of the exact quotient. An unsupported
  /// [`X87`](crate::X87) operand gives the default NaN.
  #[must_use]
  fn div_round(&self, rhs: &Self, mode: RoundingMode) -> Self;

  /// Returns `1 / self`, the exact reciprocal rounded once to nearest, ties to even.
  ///
  /// See [`div_round`](Self::div_round) for the rules on NaNs, infinities, zeros and unsupported
  /// [`X87`](crate::X87) operands.
  #[must_use]
  #[inline]
  fn recip(&self) -> Self {
    Self::ONE.div_round(self, RoundingMode::HalfEven)
  }

  /// Returns `self - n * rhs`, exactly, for the integer `n` nearest to `self / rhs`, the even one
  /// of two, as IEEE 754's `remainder` does.
  ///
  /// Its magnitude is at most half that of `rhs`, and a zero has the sign of `self`. The special
  /// operands are those of `%` ([`Rem::rem`]).
  #[must_use]
  fn remainder(&self, rhs: &Self) -> Self;

  /// Returns the integer `n` for which `self - n * rhs` is at least zero and less than the
  /// magnitude of `rhs`, rounded once to nearest, ties to even.
  ///
  /// It is exact while `n` has at most [`MANTISSA_DIGITS`](BinaryFloat::MANTISSA_DIGITS) bits,
  /// also where `self / rhs` rounds up to the next integer. The `div_euclid` of `f32` and `f64`
  /// rounds the quotient before it takes the integer, and so can give the next one; this method
  /// does not. A zero, an infinity and a zero `rhs` give what `self / rhs` gives; a finite `self`
  /// over an infinity gives zero, or a one for a negative `self`, with the sign of the quotient.
  #[must_use]
  fn div_euclid(&self, rhs: &Self) -> Self;

  /// Returns the remainder of `self` by `rhs` that is at least zero and less than the magnitude of
  /// `rhs`, rounded once to nearest, ties to even.
  ///
  /// A negative `self` that is small beside `rhs` can round to the magnitude of `rhs` itself. A
  /// zero has the sign of `self`. The special operands are those of `%` ([`Rem::rem`]), but a
  /// negative number gives infinity for an infinite `rhs`.
  #[must_use]
  fn rem_euclid(&self, rhs: &Self) -> Self;

  /// Returns the square root of `self`, the exact root rounded once with `mode`.
  ///
  /// The root of `-0` is `-0`, and that of any other negative value, negative infinity included,
  /// is the default NaN. A NaN comes back quieted. An unsupported [`X87`](crate::X87) operand
  /// gives the default NaN.
  #[must_use]
  fn sqrt_round(&self, mode: RoundingMode) -> Self;

  /// Returns the square root of `self`, the exact root rounded once to nearest, ties to even.
  ///
  /// See [`sqrt_round`](Self::sqrt_round) for the rules on negative values, NaNs and unsupported
  /// [`X87`](crate::X87) operands.
  #[must_use]
  #[inline]
  fn sqrt(&self) -> Self {
    self.sqrt_round(RoundingMode::HalfEven)
  }

  /// Returns `self * a + b`, the exact value rounded once with `mode`.
  ///
  /// The two operators round twice, and can lose every digit where the product and `b` nearly
  /// cancel. A zero times an infinity gives the default NaN, whatever `b` is, a NaN included;
  /// otherwise the first NaN operand comes back quieted, in the order `self`, `a`, `b`. An exact
  /// sum of zero is `+0`, or `-0` under [`RoundingMode::Floor`], but a zero product and a zero `b`
  /// of one sign keep it. An unsupported [`X87`](crate::X87) operand gives the default NaN.
  #[must_use]
  fn mul_add_round(&self, a: &Self, b: &Self, mode: RoundingMode) -> Self;

  /// Returns `self * a + b`, the exact value rounded once to nearest, ties to even.
  ///
  /// See [`mul_add_round`](Self::mul_add_round) for the rules on NaNs, infinities, zeros and
  /// unsupported [`X87`](crate::X87) operands.
  #[must_use]
  #[inline]
  fn mul_add(&self, a: &Self, b: &Self) -> Self {
    self.mul_add_round(a, b, RoundingMode::HalfEven)
  }

  /// Returns `self * 2^n`, rounded once with `mode`.
  ///
  /// It rounds only where the result is subnormal, and overflows as any other operation. A zero
  /// and an infinity come back unchanged, and a NaN quieted. An unsupported [`X87`](crate::X87)
  /// operand gives the default NaN.
  #[must_use]
  fn scalbn_round(&self, n: i32, mode: RoundingMode) -> Self;

  /// Returns `self * 2^n`, rounded once to nearest, ties to even.
  ///
  /// See [`scalbn_round`](Self::scalbn_round) for the rules on overflow, zeros, infinities, NaNs
  /// and unsupported [`X87`](crate::X87) operands.
  #[must_use]
  #[inline]
  fn scalbn(&self, n: i32) -> Self {
    self.scalbn_round(n, RoundingMode::HalfEven)
  }

  /// Returns the exponent of the leading bit of `self`, the integer `e` with
  /// `2^e <= |self| < 2^(e + 1)`, or `None` if `self` is a zero, an infinity or a NaN.
  ///
  /// It is the true exponent of a subnormal number too. For `f32` and `f64` this differs from
  /// their unstable method of the same name, which has a value for a zero and for an infinity.
  #[must_use]
  fn ilogb(&self) -> Option<i32>;

  /// Splits `self` into a fraction and a power of two: the pair `(m, e)` with `self = m * 2^e` and
  /// `0.5 <= |m| < 1`, exactly.
  ///
  /// A zero and an infinity come back unchanged, and a NaN quieted, each with the exponent 0.
  #[must_use]
  #[inline]
  fn frexp(&self) -> (Self, i32) {
    let exponent = match self.ilogb() {
      Some(exponent) => exponent + 1,
      None => 0,
    };
    (self.scalbn(-exponent), exponent)
  }
}

/// Binary floating-point types whose encoding has infinities: every [`Float`] with an
/// [`InfinityEncoding`] ([`Ieee`](crate::Ieee) and [`X87`](crate::X87)), and `f32` and `f64`.
///
/// This trait is sealed and cannot be implemented outside this crate.
pub trait FloatInfinity: BinaryFloat {
  /// Positive infinity (`+∞`).
  const INFINITY: Self;
  /// Negative infinity (`-∞`).
  const NEG_INFINITY: Self;
}

/// Emits the four conversions from a source into a float of the format `$format`, which `$value`
/// makes of its bits, `$bits`, a `u128`.
macro_rules! from_source_methods {
  ($format:ty, $bits:ident => $value:expr) => {
    #[inline]
    fn round_from<S: FloatSource>(source: S, mode: RoundingMode) -> Self {
      let $bits = round::convert::<$format>(source.unpacked(Token::new()), mode).bits;
      $value
    }

    #[inline]
    fn saturating_from<S: FloatSource>(source: S, mode: RoundingMode) -> Self {
      let converted = round::convert::<$format>(source.unpacked(Token::new()), mode);
      let $bits = round::saturate::<$format>(converted);
      $value
    }

    #[inline]
    fn checked_from<S: FloatSource>(source: S, mode: RoundingMode) -> Option<Self> {
      let converted = round::convert::<$format>(source.unpacked(Token::new()), mode);
      round::checked(converted).map(|$bits| $value)
    }

    #[inline]
    fn exact_from<S: FloatSource>(source: S) -> Result<Self, FromFloatError> {
      round::exact::<$format>(source.unpacked(Token::new())).map(|$bits| $value)
    }
  };
}

/// Emits the readings of a text into a float of the format `$format`, which `$value` makes of its
/// bits, `$bits`, a `u128`.
macro_rules! from_text_methods {
  ($format:ty, $bits:ident => $value:expr) => {
    #[inline]
    fn round_from_str(text: &str, mode: RoundingMode) -> Result<Self, ParseFloatError> {
      parse::rounded::<$format>(text, mode).map(|$bits| $value)
    }

    #[inline]
    fn saturating_from_str(text: &str, mode: RoundingMode) -> Result<Self, ParseFloatError> {
      parse::saturating::<$format>(text, mode).map(|$bits| $value)
    }

    #[inline]
    fn checked_from_str(text: &str, mode: RoundingMode) -> Result<Self, ParseFloatError> {
      parse::checked::<$format>(text, mode).map(|$bits| $value)
    }

    #[inline]
    fn exact_from_str(text: &str) -> Result<Self, ParseFloatError> {
      parse::exact::<$format>(text).map(|$bits| $value)
    }
  };
}

impl<E, M, C, R> BinaryFloat for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  type Repr = R;

  const BITS: u32 = Self::BITS;
  const EXPONENT_BITS: u32 = Self::EXPONENT_BITS;
  const SIGNIFICAND_BITS: u32 = Self::SIGNIFICAND_BITS;
  const EXPONENT_BIAS: i32 = Self::EXPONENT_BIAS;
  const RADIX: u32 = Self::RADIX;
  const MANTISSA_DIGITS: u32 = Self::MANTISSA_DIGITS;
  const DIGITS: u32 = Self::DIGITS;
  const MIN_EXP: i32 = Self::MIN_EXP;
  const MAX_EXP: i32 = Self::MAX_EXP;
  const MIN_10_EXP: i32 = Self::MIN_10_EXP;
  const MAX_10_EXP: i32 = Self::MAX_10_EXP;

  const ZERO: Self = Self::ZERO;
  const NEG_ZERO: Self = Self::NEG_ZERO;
  const ONE: Self = Self::ONE;
  const NEG_ONE: Self = Self::NEG_ONE;
  const MAX: Self = Self::MAX;
  const MIN: Self = Self::MIN;
  const MIN_POSITIVE: Self = Self::MIN_POSITIVE;
  const MIN_POSITIVE_SUBNORMAL: Self = Self::MIN_POSITIVE_SUBNORMAL;
  const MAX_SUBNORMAL: Self = Self::MAX_SUBNORMAL;
  const EPSILON: Self = Self::EPSILON;

  #[inline]
  fn to_bits(&self) -> Self::Repr {
    self.repr
  }

  #[inline]
  #[track_caller]
  fn from_bits(bits: Self::Repr) -> Self {
    if bits.fits_bits(Self::BITS, Token::new()) {
      Self::wrap(bits)
    } else {
      bits_out_of_range()
    }
  }

  #[inline]
  fn try_from_bits(bits: Self::Repr) -> Result<Self, TryNewError> {
    if bits.fits_bits(Self::BITS, Token::new()) {
      Ok(Self::wrap(bits))
    } else {
      Err(TryNewError::new(Self::BITS))
    }
  }

  #[inline]
  fn wrapping_from_bits(bits: Self::Repr) -> Self {
    Self::wrap(bits.zero_extend(Self::BITS, Token::new()))
  }

  #[inline]
  fn is_nan(&self) -> bool {
    repr_kernel!(is_nan(self))
  }

  #[inline]
  fn is_infinite(&self) -> bool {
    repr_kernel!(is_infinite(self))
  }

  #[inline]
  fn is_finite(&self) -> bool {
    repr_kernel!(is_finite(self))
  }

  #[inline]
  fn is_zero(&self) -> bool {
    repr_kernel!(is_zero(self))
  }

  #[inline]
  fn is_normal(&self) -> bool {
    repr_kernel!(is_normal(self))
  }

  #[inline]
  fn is_subnormal(&self) -> bool {
    repr_kernel!(is_subnormal(self))
  }

  #[inline]
  fn is_sign_positive(&self) -> bool {
    repr_kernel!(is_sign_positive(self))
  }

  #[inline]
  fn is_sign_negative(&self) -> bool {
    repr_kernel!(is_sign_negative(self))
  }

  #[inline]
  fn is_canonical(&self) -> bool {
    repr_kernel!(is_canonical(self))
  }

  #[inline]
  fn classify(&self) -> FpCategory {
    repr_kernel!(classify(self))
  }

  #[inline]
  fn class(&self) -> FloatClass {
    repr_kernel!(class(self))
  }

  #[inline]
  fn abs(&self) -> Self {
    Self::wrap(R::from_word(repr_kernel_word!(abs(self)), Token::new()))
  }

  #[inline]
  fn neg(&self) -> Self {
    Self::wrap(R::from_word(repr_kernel_word!(neg(self)), Token::new()))
  }

  #[inline]
  fn copysign(&self, sign: &Self) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(copysign(self, sign)),
      Token::new(),
    ))
  }

  #[inline]
  fn signum(&self) -> Self {
    Self::wrap(R::from_word(repr_kernel_word!(signum(self)), Token::new()))
  }

  #[inline]
  fn total_cmp(&self, other: &Self) -> Ordering {
    repr_kernel!(total_cmp(self, other))
  }

  #[inline]
  fn max(&self, other: &Self) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(max(self, other)),
      Token::new(),
    ))
  }

  #[inline]
  fn min(&self, other: &Self) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(min(self, other)),
      Token::new(),
    ))
  }

  #[inline]
  fn maximum(&self, other: &Self) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(maximum(self, other)),
      Token::new(),
    ))
  }

  #[inline]
  fn minimum(&self, other: &Self) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(minimum(self, other)),
      Token::new(),
    ))
  }

  #[inline]
  #[track_caller]
  fn clamp(&self, min: &Self, max: &Self) -> Self {
    if !repr_kernel!(clamp_bounds(min, max)) {
      invalid_clamp();
    }
    Self::wrap(R::from_word(
      repr_kernel_word!(clamp(self, min, max)),
      Token::new(),
    ))
  }

  #[inline]
  fn round_to_integral(&self, mode: RoundingMode) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(round_to_integral(self; mode)),
      Token::new(),
    ))
  }

  #[inline]
  fn floor(&self) -> Self {
    BinaryFloat::round_to_integral(self, RoundingMode::Floor)
  }

  #[inline]
  fn ceil(&self) -> Self {
    BinaryFloat::round_to_integral(self, RoundingMode::Ceiling)
  }

  #[inline]
  fn trunc(&self) -> Self {
    BinaryFloat::round_to_integral(self, RoundingMode::Down)
  }

  #[inline]
  fn round(&self) -> Self {
    BinaryFloat::round_to_integral(self, RoundingMode::HalfUp)
  }

  #[inline]
  fn round_ties_even(&self) -> Self {
    BinaryFloat::round_to_integral(self, RoundingMode::HalfEven)
  }

  #[inline]
  fn fract(&self) -> Self {
    Self::wrap(R::from_word(repr_kernel_word!(fract(self)), Token::new()))
  }

  #[inline]
  fn next_up(&self) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(neighbor(self; true)),
      Token::new(),
    ))
  }

  #[inline]
  fn next_down(&self) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(neighbor(self; false)),
      Token::new(),
    ))
  }

  #[inline]
  fn to_f32(&self) -> f32 {
    BinaryFloat::round_to_f32(self, RoundingMode::HalfEven)
  }

  #[inline]
  fn to_f64(&self) -> f64 {
    BinaryFloat::round_to_f64(self, RoundingMode::HalfEven)
  }

  #[inline]
  fn round_to_f32(&self, mode: RoundingMode) -> f32 {
    f32::from_bits(round::to_binary32::<(E, M, C)>(
      self.repr.word(Token::new()),
      mode,
    ))
  }

  #[inline]
  fn round_to_f64(&self, mode: RoundingMode) -> f64 {
    f64::from_bits(
      round::convert::<Binary64>(
        round::unpack::<(E, M, C)>(self.repr.word(Token::new())),
        mode,
      )
      .bits as u64,
    )
  }

  #[inline]
  fn to_f128(&self) -> aliases::f128 {
    Float::wrap(
      round::convert::<Binary128>(
        round::unpack::<(E, M, C)>(self.repr.word(Token::new())),
        RoundingMode::HalfEven,
      )
      .bits,
    )
  }

  from_source_methods!((E, M, C), bits => Self::wrap(R::from_word(bits, Token::new())));
  from_text_methods!((E, M, C), bits => Self::wrap(R::from_word(bits, Token::new())));
}

/// Takes the mathematical constants of `Float` into the trait.
macro_rules! own_constants {
  ([] $($(#[$doc:meta])+ $name:ident = $digits:literal;)+) => {$(
    const $name: Self = Self::$name;
  )+};
}

/// Defines the mathematical constants of `f32` or `f64`, whose format is `$format`.
macro_rules! core_constants {
  ([$bits:ident, $format:ident] $($(#[$doc:meta])+ $name:ident = $digits:literal;)+) => {$(
    const $name: Self = Self::from_bits(constants::bits::<$format>($digits) as $bits);
  )+};
}

impl<E, M, C, R> FloatNan for Float<E, M, C, R>
where
  C: NanEncoding,
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  const NAN: Self = Self::NAN;
  float_constants!(own_constants![]);

  #[inline]
  fn is_signaling_nan(&self) -> bool {
    repr_kernel!(is_signaling_nan(self))
  }

  #[inline]
  fn add_round(&self, rhs: &Self, mode: RoundingMode) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(add(self, rhs; mode)),
      Token::new(),
    ))
  }

  #[inline]
  fn sub_round(&self, rhs: &Self, mode: RoundingMode) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(sub(self, rhs; mode)),
      Token::new(),
    ))
  }

  #[inline]
  fn mul_round(&self, rhs: &Self, mode: RoundingMode) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(mul(self, rhs; mode)),
      Token::new(),
    ))
  }

  #[inline]
  fn midpoint(&self, rhs: &Self) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(midpoint(self, rhs)),
      Token::new(),
    ))
  }

  #[inline]
  fn to_degrees(&self) -> Self {
    let factor = Self::wrap(R::from_word(
      const { constants::bits::<(E, M, C)>(constants::DEGREES) },
      Token::new(),
    ));
    FloatNan::mul_round(self, &factor, RoundingMode::HalfEven)
  }

  #[inline]
  fn to_radians(&self) -> Self {
    let factor = Self::wrap(R::from_word(
      const { constants::bits::<(E, M, C)>(constants::RADIANS) },
      Token::new(),
    ));
    FloatNan::mul_round(self, &factor, RoundingMode::HalfEven)
  }

  #[inline]
  fn div_round(&self, rhs: &Self, mode: RoundingMode) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(div(self, rhs; mode)),
      Token::new(),
    ))
  }

  #[inline]
  fn remainder(&self, rhs: &Self) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(remainder(self, rhs)),
      Token::new(),
    ))
  }

  #[inline]
  fn div_euclid(&self, rhs: &Self) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(div_euclid(self, rhs)),
      Token::new(),
    ))
  }

  #[inline]
  fn rem_euclid(&self, rhs: &Self) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(rem_euclid(self, rhs)),
      Token::new(),
    ))
  }

  #[inline]
  fn sqrt_round(&self, mode: RoundingMode) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(sqrt(self; mode)),
      Token::new(),
    ))
  }

  #[inline]
  fn mul_add_round(&self, a: &Self, b: &Self, mode: RoundingMode) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(mul_add(self, a, b; mode)),
      Token::new(),
    ))
  }

  #[inline]
  fn scalbn_round(&self, n: i32, mode: RoundingMode) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(scalbn(self; n; mode)),
      Token::new(),
    ))
  }

  #[inline]
  fn ilogb(&self) -> Option<i32> {
    repr_kernel!(ilogb(self))
  }
}

impl<E, M, C: NanEncoding, R> Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// The remainder of the division of `self` by `rhs` rounded toward zero, for `%`.
  #[inline]
  pub(super) fn rem_toward_zero(&self, rhs: &Self) -> Self {
    Self::wrap(R::from_word(
      repr_kernel_word!(rem(self, rhs)),
      Token::new(),
    ))
  }
}

impl<E, M, C, R> FloatInfinity for Float<E, M, C, R>
where
  C: InfinityEncoding,
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  const INFINITY: Self = Self::INFINITY;
  const NEG_INFINITY: Self = Self::NEG_INFINITY;
}

impl BinaryFloat for f32 {
  type Repr = u32;

  const BITS: u32 = <Binary32 as Spec>::BITS;
  const EXPONENT_BITS: u32 = <Binary32 as Spec>::EXPONENT_BITS;
  const SIGNIFICAND_BITS: u32 = <Binary32 as Spec>::SIGNIFICAND_BITS;
  const EXPONENT_BIAS: i32 = <Binary32 as Spec>::BIAS;
  const RADIX: u32 = f32::RADIX;
  const MANTISSA_DIGITS: u32 = f32::MANTISSA_DIGITS;
  const DIGITS: u32 = f32::DIGITS;
  const MIN_EXP: i32 = f32::MIN_EXP;
  const MAX_EXP: i32 = f32::MAX_EXP;
  const MIN_10_EXP: i32 = f32::MIN_10_EXP;
  const MAX_10_EXP: i32 = f32::MAX_10_EXP;

  const ZERO: Self = 0.0;
  const NEG_ZERO: Self = -0.0;
  const ONE: Self = 1.0;
  const NEG_ONE: Self = -1.0;
  const MAX: Self = f32::MAX;
  const MIN: Self = f32::MIN;
  const MIN_POSITIVE: Self = f32::MIN_POSITIVE;
  const MIN_POSITIVE_SUBNORMAL: Self = f32::from_bits(1);
  const MAX_SUBNORMAL: Self = f32::from_bits(0x007f_ffff);
  const EPSILON: Self = f32::EPSILON;

  #[inline]
  fn to_bits(&self) -> u32 {
    f32::to_bits(*self)
  }

  #[inline]
  #[track_caller]
  fn from_bits(bits: u32) -> Self {
    f32::from_bits(bits)
  }

  #[inline]
  fn try_from_bits(bits: u32) -> Result<Self, TryNewError> {
    Ok(f32::from_bits(bits))
  }

  #[inline]
  fn wrapping_from_bits(bits: u32) -> Self {
    f32::from_bits(bits)
  }

  #[inline]
  fn is_nan(&self) -> bool {
    f32::is_nan(*self)
  }

  #[inline]
  fn is_infinite(&self) -> bool {
    f32::is_infinite(*self)
  }

  #[inline]
  fn is_finite(&self) -> bool {
    f32::is_finite(*self)
  }

  #[inline]
  fn is_zero(&self) -> bool {
    f32::to_bits(*self) << 1 == 0
  }

  #[inline]
  fn is_normal(&self) -> bool {
    f32::is_normal(*self)
  }

  #[inline]
  fn is_subnormal(&self) -> bool {
    f32::is_subnormal(*self)
  }

  #[inline]
  fn is_sign_positive(&self) -> bool {
    f32::is_sign_positive(*self)
  }

  #[inline]
  fn is_sign_negative(&self) -> bool {
    f32::is_sign_negative(*self)
  }

  #[inline]
  fn is_canonical(&self) -> bool {
    true
  }

  #[inline]
  fn classify(&self) -> FpCategory {
    f32::classify(*self)
  }

  #[inline]
  fn class(&self) -> FloatClass {
    word::small::class::<Binary32>(f32::to_bits(*self))
  }

  #[inline]
  fn abs(&self) -> Self {
    f32::abs(*self)
  }

  #[inline]
  fn neg(&self) -> Self {
    -*self
  }

  #[inline]
  fn copysign(&self, sign: &Self) -> Self {
    f32::copysign(*self, *sign)
  }

  #[inline]
  fn signum(&self) -> Self {
    f32::from_bits(word::small::signum::<Binary32>(f32::to_bits(*self)))
  }

  #[inline]
  fn total_cmp(&self, other: &Self) -> Ordering {
    f32::total_cmp(self, other)
  }

  #[inline]
  fn max(&self, other: &Self) -> Self {
    f32::from_bits(word::small::max::<Binary32>(
      f32::to_bits(*self),
      f32::to_bits(*other),
    ))
  }

  #[inline]
  fn min(&self, other: &Self) -> Self {
    f32::from_bits(word::small::min::<Binary32>(
      f32::to_bits(*self),
      f32::to_bits(*other),
    ))
  }

  #[inline]
  fn maximum(&self, other: &Self) -> Self {
    f32::from_bits(word::small::maximum::<Binary32>(
      f32::to_bits(*self),
      f32::to_bits(*other),
    ))
  }

  #[inline]
  fn minimum(&self, other: &Self) -> Self {
    f32::from_bits(word::small::minimum::<Binary32>(
      f32::to_bits(*self),
      f32::to_bits(*other),
    ))
  }

  #[inline]
  #[track_caller]
  fn clamp(&self, min: &Self, max: &Self) -> Self {
    let lo = f32::to_bits(*min);
    let hi = f32::to_bits(*max);
    if !word::small::clamp_bounds::<Binary32>(lo, hi) {
      invalid_clamp();
    }
    f32::from_bits(word::small::clamp::<Binary32>(f32::to_bits(*self), lo, hi))
  }

  #[inline]
  fn round_to_integral(&self, mode: RoundingMode) -> Self {
    f32::from_bits(word::small::round_to_integral::<Binary32>(
      f32::to_bits(*self),
      mode,
    ))
  }

  #[inline]
  fn floor(&self) -> Self {
    BinaryFloat::round_to_integral(self, RoundingMode::Floor)
  }

  #[inline]
  fn ceil(&self) -> Self {
    BinaryFloat::round_to_integral(self, RoundingMode::Ceiling)
  }

  #[inline]
  fn trunc(&self) -> Self {
    BinaryFloat::round_to_integral(self, RoundingMode::Down)
  }

  #[inline]
  fn round(&self) -> Self {
    BinaryFloat::round_to_integral(self, RoundingMode::HalfUp)
  }

  #[inline]
  fn round_ties_even(&self) -> Self {
    BinaryFloat::round_to_integral(self, RoundingMode::HalfEven)
  }

  #[inline]
  fn fract(&self) -> Self {
    f32::from_bits(word::small::fract::<Binary32>(f32::to_bits(*self)))
  }

  #[inline]
  fn next_up(&self) -> Self {
    f32::from_bits(word::small::neighbor::<Binary32>(f32::to_bits(*self), true))
  }

  #[inline]
  fn next_down(&self) -> Self {
    f32::from_bits(word::small::neighbor::<Binary32>(
      f32::to_bits(*self),
      false,
    ))
  }

  #[inline]
  fn to_f32(&self) -> f32 {
    BinaryFloat::round_to_f32(self, RoundingMode::HalfEven)
  }

  #[inline]
  fn to_f64(&self) -> f64 {
    BinaryFloat::round_to_f64(self, RoundingMode::HalfEven)
  }

  #[inline]
  fn round_to_f32(&self, mode: RoundingMode) -> f32 {
    f32::from_bits(round::convert::<Binary32>(round::of_f32(*self), mode).bits as u32)
  }

  #[inline]
  fn round_to_f64(&self, mode: RoundingMode) -> f64 {
    f64::from_bits(round::convert::<Binary64>(round::of_f32(*self), mode).bits as u64)
  }

  #[inline]
  fn to_f128(&self) -> aliases::f128 {
    Float::wrap(round::convert::<Binary128>(round::of_f32(*self), RoundingMode::HalfEven).bits)
  }

  from_source_methods!(Binary32, bits => f32::from_bits(bits as u32));
  from_text_methods!(Binary32, bits => f32::from_bits(bits as u32));
}

impl FloatNan for f32 {
  const NAN: Self = f32::from_bits(0x7fc0_0000);
  float_constants!(core_constants![u32, Binary32]);

  #[inline]
  fn is_signaling_nan(&self) -> bool {
    word::small::is_signaling_nan::<Binary32>(f32::to_bits(*self))
  }

  #[inline]
  fn add_round(&self, rhs: &Self, mode: RoundingMode) -> Self {
    f32::from_bits(word::small::add::<Binary32>(
      f32::to_bits(*self),
      f32::to_bits(*rhs),
      mode,
    ))
  }

  #[inline]
  fn sub_round(&self, rhs: &Self, mode: RoundingMode) -> Self {
    f32::from_bits(word::small::sub::<Binary32>(
      f32::to_bits(*self),
      f32::to_bits(*rhs),
      mode,
    ))
  }

  #[inline]
  fn mul_round(&self, rhs: &Self, mode: RoundingMode) -> Self {
    f32::from_bits(word::small::mul::<Binary32>(
      f32::to_bits(*self),
      f32::to_bits(*rhs),
      mode,
    ))
  }

  #[inline]
  fn midpoint(&self, rhs: &Self) -> Self {
    f32::from_bits(word::small::midpoint::<Binary32>(
      f32::to_bits(*self),
      f32::to_bits(*rhs),
    ))
  }

  #[inline]
  fn to_degrees(&self) -> Self {
    let factor = Self::from_bits(const { constants::bits::<Binary32>(constants::DEGREES) as u32 });
    FloatNan::mul_round(self, &factor, RoundingMode::HalfEven)
  }

  #[inline]
  fn to_radians(&self) -> Self {
    let factor = Self::from_bits(const { constants::bits::<Binary32>(constants::RADIANS) as u32 });
    FloatNan::mul_round(self, &factor, RoundingMode::HalfEven)
  }

  #[inline]
  fn div_round(&self, rhs: &Self, mode: RoundingMode) -> Self {
    f32::from_bits(word::small::div::<Binary32>(
      f32::to_bits(*self),
      f32::to_bits(*rhs),
      mode,
    ))
  }

  #[inline]
  fn remainder(&self, rhs: &Self) -> Self {
    f32::from_bits(word::small::remainder::<Binary32>(
      f32::to_bits(*self),
      f32::to_bits(*rhs),
    ))
  }

  #[inline]
  fn div_euclid(&self, rhs: &Self) -> Self {
    f32::from_bits(word::small::div_euclid::<Binary32>(
      f32::to_bits(*self),
      f32::to_bits(*rhs),
    ))
  }

  #[inline]
  fn rem_euclid(&self, rhs: &Self) -> Self {
    f32::from_bits(word::small::rem_euclid::<Binary32>(
      f32::to_bits(*self),
      f32::to_bits(*rhs),
    ))
  }

  #[inline]
  fn sqrt_round(&self, mode: RoundingMode) -> Self {
    f32::from_bits(word::small::sqrt::<Binary32>(f32::to_bits(*self), mode))
  }

  #[inline]
  fn mul_add_round(&self, a: &Self, b: &Self, mode: RoundingMode) -> Self {
    f32::from_bits(word::small::mul_add::<Binary32>(
      f32::to_bits(*self),
      f32::to_bits(*a),
      f32::to_bits(*b),
      mode,
    ))
  }

  #[inline]
  fn scalbn_round(&self, n: i32, mode: RoundingMode) -> Self {
    f32::from_bits(word::small::scalbn::<Binary32>(
      f32::to_bits(*self),
      n,
      mode,
    ))
  }

  #[inline]
  fn ilogb(&self) -> Option<i32> {
    word::small::ilogb::<Binary32>(f32::to_bits(*self))
  }
}

impl FloatInfinity for f32 {
  const INFINITY: Self = f32::INFINITY;
  const NEG_INFINITY: Self = f32::NEG_INFINITY;
}

impl BinaryFloat for f64 {
  type Repr = u64;

  const BITS: u32 = <Binary64 as Spec>::BITS;
  const EXPONENT_BITS: u32 = <Binary64 as Spec>::EXPONENT_BITS;
  const SIGNIFICAND_BITS: u32 = <Binary64 as Spec>::SIGNIFICAND_BITS;
  const EXPONENT_BIAS: i32 = <Binary64 as Spec>::BIAS;
  const RADIX: u32 = f64::RADIX;
  const MANTISSA_DIGITS: u32 = f64::MANTISSA_DIGITS;
  const DIGITS: u32 = f64::DIGITS;
  const MIN_EXP: i32 = f64::MIN_EXP;
  const MAX_EXP: i32 = f64::MAX_EXP;
  const MIN_10_EXP: i32 = f64::MIN_10_EXP;
  const MAX_10_EXP: i32 = f64::MAX_10_EXP;

  const ZERO: Self = 0.0;
  const NEG_ZERO: Self = -0.0;
  const ONE: Self = 1.0;
  const NEG_ONE: Self = -1.0;
  const MAX: Self = f64::MAX;
  const MIN: Self = f64::MIN;
  const MIN_POSITIVE: Self = f64::MIN_POSITIVE;
  const MIN_POSITIVE_SUBNORMAL: Self = f64::from_bits(1);
  const MAX_SUBNORMAL: Self = f64::from_bits(0x000f_ffff_ffff_ffff);
  const EPSILON: Self = f64::EPSILON;

  #[inline]
  fn to_bits(&self) -> u64 {
    f64::to_bits(*self)
  }

  #[inline]
  #[track_caller]
  fn from_bits(bits: u64) -> Self {
    f64::from_bits(bits)
  }

  #[inline]
  fn try_from_bits(bits: u64) -> Result<Self, TryNewError> {
    Ok(f64::from_bits(bits))
  }

  #[inline]
  fn wrapping_from_bits(bits: u64) -> Self {
    f64::from_bits(bits)
  }

  #[inline]
  fn is_nan(&self) -> bool {
    f64::is_nan(*self)
  }

  #[inline]
  fn is_infinite(&self) -> bool {
    f64::is_infinite(*self)
  }

  #[inline]
  fn is_finite(&self) -> bool {
    f64::is_finite(*self)
  }

  #[inline]
  fn is_zero(&self) -> bool {
    f64::to_bits(*self) << 1 == 0
  }

  #[inline]
  fn is_normal(&self) -> bool {
    f64::is_normal(*self)
  }

  #[inline]
  fn is_subnormal(&self) -> bool {
    f64::is_subnormal(*self)
  }

  #[inline]
  fn is_sign_positive(&self) -> bool {
    f64::is_sign_positive(*self)
  }

  #[inline]
  fn is_sign_negative(&self) -> bool {
    f64::is_sign_negative(*self)
  }

  #[inline]
  fn is_canonical(&self) -> bool {
    true
  }

  #[inline]
  fn classify(&self) -> FpCategory {
    f64::classify(*self)
  }

  #[inline]
  fn class(&self) -> FloatClass {
    word::wide::class::<Binary64>(u128::from(f64::to_bits(*self)))
  }

  #[inline]
  fn abs(&self) -> Self {
    f64::abs(*self)
  }

  #[inline]
  fn neg(&self) -> Self {
    -*self
  }

  #[inline]
  fn copysign(&self, sign: &Self) -> Self {
    f64::copysign(*self, *sign)
  }

  #[inline]
  fn signum(&self) -> Self {
    f64::from_bits(word::wide::signum::<Binary64>(u128::from(f64::to_bits(*self))) as u64)
  }

  #[inline]
  fn total_cmp(&self, other: &Self) -> Ordering {
    f64::total_cmp(self, other)
  }

  #[inline]
  fn max(&self, other: &Self) -> Self {
    f64::from_bits(word::wide::max::<Binary64>(
      u128::from(f64::to_bits(*self)),
      u128::from(f64::to_bits(*other)),
    ) as u64)
  }

  #[inline]
  fn min(&self, other: &Self) -> Self {
    f64::from_bits(word::wide::min::<Binary64>(
      u128::from(f64::to_bits(*self)),
      u128::from(f64::to_bits(*other)),
    ) as u64)
  }

  #[inline]
  fn maximum(&self, other: &Self) -> Self {
    f64::from_bits(word::wide::maximum::<Binary64>(
      u128::from(f64::to_bits(*self)),
      u128::from(f64::to_bits(*other)),
    ) as u64)
  }

  #[inline]
  fn minimum(&self, other: &Self) -> Self {
    f64::from_bits(word::wide::minimum::<Binary64>(
      u128::from(f64::to_bits(*self)),
      u128::from(f64::to_bits(*other)),
    ) as u64)
  }

  #[inline]
  #[track_caller]
  fn clamp(&self, min: &Self, max: &Self) -> Self {
    let lo = u128::from(f64::to_bits(*min));
    let hi = u128::from(f64::to_bits(*max));
    if !word::wide::clamp_bounds::<Binary64>(lo, hi) {
      invalid_clamp();
    }
    f64::from_bits(word::wide::clamp::<Binary64>(u128::from(f64::to_bits(*self)), lo, hi) as u64)
  }

  #[inline]
  fn round_to_integral(&self, mode: RoundingMode) -> Self {
    f64::from_bits(
      word::wide::round_to_integral::<Binary64>(u128::from(f64::to_bits(*self)), mode) as u64,
    )
  }

  #[inline]
  fn floor(&self) -> Self {
    BinaryFloat::round_to_integral(self, RoundingMode::Floor)
  }

  #[inline]
  fn ceil(&self) -> Self {
    BinaryFloat::round_to_integral(self, RoundingMode::Ceiling)
  }

  #[inline]
  fn trunc(&self) -> Self {
    BinaryFloat::round_to_integral(self, RoundingMode::Down)
  }

  #[inline]
  fn round(&self) -> Self {
    BinaryFloat::round_to_integral(self, RoundingMode::HalfUp)
  }

  #[inline]
  fn round_ties_even(&self) -> Self {
    BinaryFloat::round_to_integral(self, RoundingMode::HalfEven)
  }

  #[inline]
  fn fract(&self) -> Self {
    f64::from_bits(word::wide::fract::<Binary64>(u128::from(f64::to_bits(*self))) as u64)
  }

  #[inline]
  fn next_up(&self) -> Self {
    f64::from_bits(word::wide::neighbor::<Binary64>(u128::from(f64::to_bits(*self)), true) as u64)
  }

  #[inline]
  fn next_down(&self) -> Self {
    f64::from_bits(word::wide::neighbor::<Binary64>(u128::from(f64::to_bits(*self)), false) as u64)
  }

  #[inline]
  fn to_f32(&self) -> f32 {
    BinaryFloat::round_to_f32(self, RoundingMode::HalfEven)
  }

  #[inline]
  fn to_f64(&self) -> f64 {
    BinaryFloat::round_to_f64(self, RoundingMode::HalfEven)
  }

  #[inline]
  fn round_to_f32(&self, mode: RoundingMode) -> f32 {
    f32::from_bits(round::convert::<Binary32>(round::of_f64(*self), mode).bits as u32)
  }

  #[inline]
  fn round_to_f64(&self, mode: RoundingMode) -> f64 {
    f64::from_bits(round::convert::<Binary64>(round::of_f64(*self), mode).bits as u64)
  }

  #[inline]
  fn to_f128(&self) -> aliases::f128 {
    Float::wrap(round::convert::<Binary128>(round::of_f64(*self), RoundingMode::HalfEven).bits)
  }

  from_source_methods!(Binary64, bits => f64::from_bits(bits as u64));
  from_text_methods!(Binary64, bits => f64::from_bits(bits as u64));
}

impl FloatNan for f64 {
  const NAN: Self = f64::from_bits(0x7ff8_0000_0000_0000);
  float_constants!(core_constants![u64, Binary64]);

  #[inline]
  fn is_signaling_nan(&self) -> bool {
    word::wide::is_signaling_nan::<Binary64>(u128::from(f64::to_bits(*self)))
  }

  #[inline]
  fn add_round(&self, rhs: &Self, mode: RoundingMode) -> Self {
    f64::from_bits(word::wide::add::<Binary64>(
      u128::from(f64::to_bits(*self)),
      u128::from(f64::to_bits(*rhs)),
      mode,
    ) as u64)
  }

  #[inline]
  fn sub_round(&self, rhs: &Self, mode: RoundingMode) -> Self {
    f64::from_bits(word::wide::sub::<Binary64>(
      u128::from(f64::to_bits(*self)),
      u128::from(f64::to_bits(*rhs)),
      mode,
    ) as u64)
  }

  #[inline]
  fn mul_round(&self, rhs: &Self, mode: RoundingMode) -> Self {
    f64::from_bits(word::wide::mul::<Binary64>(
      u128::from(f64::to_bits(*self)),
      u128::from(f64::to_bits(*rhs)),
      mode,
    ) as u64)
  }

  #[inline]
  fn midpoint(&self, rhs: &Self) -> Self {
    f64::from_bits(word::wide::midpoint::<Binary64>(
      u128::from(f64::to_bits(*self)),
      u128::from(f64::to_bits(*rhs)),
    ) as u64)
  }

  #[inline]
  fn to_degrees(&self) -> Self {
    let factor = Self::from_bits(const { constants::bits::<Binary64>(constants::DEGREES) as u64 });
    FloatNan::mul_round(self, &factor, RoundingMode::HalfEven)
  }

  #[inline]
  fn to_radians(&self) -> Self {
    let factor = Self::from_bits(const { constants::bits::<Binary64>(constants::RADIANS) as u64 });
    FloatNan::mul_round(self, &factor, RoundingMode::HalfEven)
  }

  #[inline]
  fn div_round(&self, rhs: &Self, mode: RoundingMode) -> Self {
    f64::from_bits(word::wide::div::<Binary64>(
      u128::from(f64::to_bits(*self)),
      u128::from(f64::to_bits(*rhs)),
      mode,
    ) as u64)
  }

  #[inline]
  fn remainder(&self, rhs: &Self) -> Self {
    f64::from_bits(word::wide::remainder::<Binary64>(
      u128::from(f64::to_bits(*self)),
      u128::from(f64::to_bits(*rhs)),
    ) as u64)
  }

  #[inline]
  fn div_euclid(&self, rhs: &Self) -> Self {
    f64::from_bits(word::wide::div_euclid::<Binary64>(
      u128::from(f64::to_bits(*self)),
      u128::from(f64::to_bits(*rhs)),
    ) as u64)
  }

  #[inline]
  fn rem_euclid(&self, rhs: &Self) -> Self {
    f64::from_bits(word::wide::rem_euclid::<Binary64>(
      u128::from(f64::to_bits(*self)),
      u128::from(f64::to_bits(*rhs)),
    ) as u64)
  }

  #[inline]
  fn sqrt_round(&self, mode: RoundingMode) -> Self {
    f64::from_bits(word::wide::sqrt::<Binary64>(u128::from(f64::to_bits(*self)), mode) as u64)
  }

  #[inline]
  fn mul_add_round(&self, a: &Self, b: &Self, mode: RoundingMode) -> Self {
    f64::from_bits(word::wide::mul_add::<Binary64>(
      u128::from(f64::to_bits(*self)),
      u128::from(f64::to_bits(*a)),
      u128::from(f64::to_bits(*b)),
      mode,
    ) as u64)
  }

  #[inline]
  fn scalbn_round(&self, n: i32, mode: RoundingMode) -> Self {
    f64::from_bits(word::wide::scalbn::<Binary64>(u128::from(f64::to_bits(*self)), n, mode) as u64)
  }

  #[inline]
  fn ilogb(&self) -> Option<i32> {
    word::wide::ilogb::<Binary64>(u128::from(f64::to_bits(*self)))
  }
}

impl FloatInfinity for f64 {
  const INFINITY: Self = f64::INFINITY;
  const NEG_INFINITY: Self = f64::NEG_INFINITY;
}
