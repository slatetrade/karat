//! The storage trait implementations and inherent `const fn`s of [`Float`] for each native
//! unsigned integer and array of unsigned limbs.

use core::{cmp::Ordering, num::FpCategory};

#[cfg(feature = "maths")]
use super::maths::methods::{float_functions, float_methods, float_pairs, pair_methods};
use super::{
  Float, FloatClass, FloatExceptions, ParseFloatError,
  constants::{self, float_constants},
  format::{
    Binary32, Binary64, Binary128, BinaryFormat, FloatCore, FloatLayout, FloatRepr, FloatValues,
    NanEncoding, Spec, Values,
  },
  parse, round, word,
};
use crate::{
  FromFloatError, LimbArray, RoundingMode, TryNewError, WholeBytes, aliases, int, layout::Token,
};

/// Dispatches a kernel on one or more float operands to the `small` (`u32`) or `wide` (`u128`)
/// family according to `Self::BITS`.
macro_rules! kernel {
  ($kernel:ident($($value:expr),+)) => {
    if Self::BITS <= u32::BITS {
      word::small::$kernel::<(E, M, C)>($($value.word() as u32),+)
    } else {
      word::wide::$kernel::<(E, M, C)>($($value.word()),+)
    }
  };
}

/// Dispatches a word-returning kernel on one or more float operands to the `small` (`u32`) or
/// `wide` (`u128`) family, returning the result word as a `u128`.
macro_rules! kernel_word {
  ($kernel:ident($($value:expr),+ $(; $argument:expr)*)) => {
    if Self::BITS <= u32::BITS {
      word::small::$kernel::<(E, M, C)>($($value.word() as u32),+ $(, $argument)*) as u128
    } else {
      word::wide::$kernel::<(E, M, C)>($($value.word()),+ $(, $argument)*)
    }
  };
}

/// Dispatches a kernel that returns a `Packed` as `kernel_word!` does, and returns the word of the
/// result as a `u128`, with the exceptions that the operation raised.
macro_rules! kernel_status {
  ($kernel:ident($($value:expr),+ $(; $argument:expr)*)) => {
    if Self::BITS <= u32::BITS {
      let packed = word::small::$kernel::<(E, M, C)>($($value.word() as u32),+ $(, $argument)*);
      (packed.bits as u128, packed.exceptions())
    } else {
      let packed = word::wide::$kernel::<(E, M, C)>($($value.word()),+ $(, $argument)*);
      (packed.bits, packed.exceptions())
    }
  };
}

/// Emits the twelve IEEE 754 classification methods for a storage impl.
macro_rules! float_classification_methods {
  () => {
    /// Returns `true` if this value is NaN.
    ///
    /// For [`X87`](crate::X87), unsupported encodings (unnormals, pseudo-infinities and
    /// pseudo-NaNs) behave as signaling NaNs and return `true`.
    #[must_use]
    #[inline]
    pub const fn is_nan(&self) -> bool {
      kernel!(is_nan(self))
    }

    /// Returns `true` if this value is positive infinity or negative infinity.
    #[must_use]
    #[inline]
    pub const fn is_infinite(&self) -> bool {
      kernel!(is_infinite(self))
    }

    /// Returns `true` if this value is neither infinite nor NaN.
    #[must_use]
    #[inline]
    pub const fn is_finite(&self) -> bool {
      kernel!(is_finite(self))
    }

    /// Returns `true` if this value is positive zero or negative zero.
    #[must_use]
    #[inline]
    pub const fn is_zero(&self) -> bool {
      kernel!(is_zero(self))
    }

    /// Returns `true` if this value is normal (neither zero, subnormal, infinite nor NaN).
    ///
    /// For [`X87`](crate::X87), pseudo-denormals represent normal values and return `true`.
    #[must_use]
    #[inline]
    pub const fn is_normal(&self) -> bool {
      kernel!(is_normal(self))
    }

    /// Returns `true` if this value is subnormal.
    #[must_use]
    #[inline]
    pub const fn is_subnormal(&self) -> bool {
      kernel!(is_subnormal(self))
    }

    /// Returns `true` if the sign bit is clear (`+0`, positive numbers, `+∞` and NaNs with a clear
    /// sign bit).
    #[must_use]
    #[inline]
    pub const fn is_sign_positive(&self) -> bool {
      kernel!(is_sign_positive(self))
    }

    /// Returns `true` if the sign bit is set (`-0`, negative numbers, `-∞` and NaNs with a set
    /// sign bit).
    #[must_use]
    #[inline]
    pub const fn is_sign_negative(&self) -> bool {
      kernel!(is_sign_negative(self))
    }

    /// Returns `true` if this value is a signaling NaN.
    ///
    /// For [`X87`](crate::X87), unsupported encodings (unnormals, pseudo-infinities and
    /// pseudo-NaNs) behave as signaling NaNs and return `true`. [`NanOnly`](crate::NanOnly) has
    /// no signaling NaN and [`FiniteOnly`](crate::FiniteOnly) has no NaN at all.
    #[must_use]
    #[inline]
    pub const fn is_signaling_nan(&self) -> bool {
      kernel!(is_signaling_nan(self))
    }

    /// Returns `true` if this encoding is canonical.
    ///
    /// Returns `false` only for [`X87`](crate::X87) pseudo-denormals and unsupported encodings
    /// (unnormals, pseudo-infinities and pseudo-NaNs), and `true` for every other encoding of
    /// every format.
    #[must_use]
    #[inline]
    pub const fn is_canonical(&self) -> bool {
      kernel!(is_canonical(self))
    }

    /// Returns the floating-point category of this value.
    ///
    /// For [`X87`](crate::X87), pseudo-denormals classify as [`FpCategory::Normal`], and
    /// unsupported encodings classify as [`FpCategory::Nan`].
    #[must_use]
    #[inline]
    pub const fn classify(&self) -> FpCategory {
      kernel!(classify(self))
    }

    /// Returns the IEEE 754 §5.7.2 class of this value.
    #[must_use]
    #[inline]
    pub const fn class(&self) -> FloatClass {
      kernel!(class(self))
    }
  };
}

/// Emits the four sign methods for a storage impl.
macro_rules! float_sign_methods {
  () => {
    /// Returns the absolute value of `self` by clearing the sign bit (bit `BITS - 1`), leaving
    /// every other bit unchanged for any encoding, including NaNs and unsupported
    /// [`X87`](crate::X87) encodings.
    #[must_use]
    #[inline]
    pub const fn abs(&self) -> Self {
      Self::of_word(kernel_word!(abs(self)))
    }

    /// Returns `-self` by flipping the sign bit (bit `BITS - 1`), leaving every other bit
    /// unchanged for any encoding, including NaNs and unsupported [`X87`](crate::X87) encodings.
    #[must_use]
    #[inline]
    pub const fn neg(&self) -> Self {
      Self::of_word(kernel_word!(neg(self)))
    }

    /// Returns a value with the magnitude and payload bits of `self` and the sign bit (bit
    /// `BITS - 1`) of `sign`, for any encodings, including NaNs and unsupported
    /// [`X87`](crate::X87) encodings.
    #[must_use]
    #[inline]
    pub const fn copysign(&self, sign: &Self) -> Self {
      Self::of_word(kernel_word!(copysign(self, sign)))
    }

    /// Returns a value that represents the sign of `self`:
    ///
    /// - [`ONE`](Self::ONE) if `self` is `+0`, a positive number (including positive
    ///   [`X87`](crate::X87) pseudo-denormals) or `+∞`;
    /// - [`NEG_ONE`](Self::NEG_ONE) if `self` is `-0`, a negative number or `-∞`;
    /// - `self` quieted (sign and payload preserved) if `self` is a NaN;
    /// - the default NaN (`NAN`) if `self` is an unsupported [`X87`](crate::X87) encoding.
    #[must_use]
    #[inline]
    pub const fn signum(&self) -> Self {
      Self::of_word(kernel_word!(signum(self)))
    }
  };
}

/// Panics when `clamp` receives `min > max` or a NaN bound.
#[cold]
#[track_caller]
pub(crate) const fn invalid_clamp() -> ! {
  panic!("min > max, or either was NaN")
}

/// Emits the six ordering methods for a storage impl.
macro_rules! float_order_methods {
  () => {
    /// Returns the ordering between `self` and `other` using the IEEE 754 `totalOrder` predicate.
    ///
    /// Orders negative NaNs (descending in magnitude bits), `-∞`, negative numbers, `-0`, `+0`,
    /// positive numbers, `+∞`, and positive NaNs (ascending in magnitude bits). For
    /// [`X87`](crate::X87), a pseudo-denormal sorts immediately after the canonical normal of the
    /// same value on the positive side (and mirrored on the negative side), and every NaN-class
    /// encoding (canonical NaNs and unsupported encodings) sorts by its 79 bits below the sign.
    #[must_use]
    #[inline]
    pub const fn total_cmp(&self, other: &Self) -> Ordering {
      kernel!(total_cmp(self, other))
    }

    /// Returns the maximum of `self` and `other` (IEEE 754-2019 `maximumNumber`).
    ///
    /// If one operand is NaN, returns the other unchanged; if both are NaN, returns `self`
    /// quieted, or the default NaN if either is an unsupported [`X87`](crate::X87) encoding. Such
    /// an encoding is a NaN here, so a number beside it is returned. Orders `-0` below `+0`, unlike
    /// std's `f32::max` and `f64::max` which leave signed zeros unspecified. A number is returned
    /// as the operand holds it: an x87 pseudo-denormal stays one, which
    /// [`is_canonical`](Self::is_canonical) tells.
    #[must_use]
    #[inline]
    pub const fn max(&self, other: &Self) -> Self {
      Self::of_word(kernel_word!(max(self, other)))
    }

    /// Returns the minimum of `self` and `other` (IEEE 754-2019 `minimumNumber`).
    ///
    /// If one operand is NaN, returns the other unchanged; if both are NaN, returns `self`
    /// quieted, or the default NaN if either is an unsupported [`X87`](crate::X87) encoding. Such
    /// an encoding is a NaN here, so a number beside it is returned. Orders `-0` below `+0`, unlike
    /// std's `f32::min` and `f64::min` which leave signed zeros unspecified. A number is returned
    /// as the operand holds it: an x87 pseudo-denormal stays one, which
    /// [`is_canonical`](Self::is_canonical) tells.
    #[must_use]
    #[inline]
    pub const fn min(&self, other: &Self) -> Self {
      Self::of_word(kernel_word!(min(self, other)))
    }

    /// Returns the maximum of `self` and `other`, propagating NaNs (IEEE 754-2019 `maximum`).
    ///
    /// If either operand is NaN, returns the first NaN operand, quieted. Orders `-0` below `+0`.
    /// An unsupported [`X87`](crate::X87) operand takes precedence over every other operand and
    /// returns the default NaN. A number is returned as the operand holds it: an x87
    /// pseudo-denormal stays one, which [`is_canonical`](Self::is_canonical) tells.
    #[must_use]
    #[inline]
    pub const fn maximum(&self, other: &Self) -> Self {
      Self::of_word(kernel_word!(maximum(self, other)))
    }

    /// Returns the minimum of `self` and `other`, propagating NaNs (IEEE 754-2019 `minimum`).
    ///
    /// If either operand is NaN, returns the first NaN operand, quieted. Orders `-0` below `+0`.
    /// An unsupported [`X87`](crate::X87) operand takes precedence over every other operand and
    /// returns the default NaN. A number is returned as the operand holds it: an x87
    /// pseudo-denormal stays one, which [`is_canonical`](Self::is_canonical) tells.
    #[must_use]
    #[inline]
    pub const fn minimum(&self, other: &Self) -> Self {
      Self::of_word(kernel_word!(minimum(self, other)))
    }

    /// Restricts `self` to the interval `[min, max]` using IEEE 754 comparisons.
    ///
    /// Returns `max` if `self > max`, `min` if `self < min`, and `self` otherwise (so
    /// `clamp(-0, +0, +0)` is `-0`). If `self` is NaN, returns `self` quieted, or the default NaN
    /// if `self` is an unsupported [`X87`](crate::X87) encoding. A number is returned as the
    /// operand holds it: an x87 pseudo-denormal stays one, which
    /// [`is_canonical`](Self::is_canonical) tells.
    ///
    /// # Panics
    ///
    /// Panics in every build if `min > max` by IEEE 754 comparison, or if either `min` or `max`
    /// is NaN (including unsupported [`X87`](crate::X87) encodings).
    #[must_use]
    #[inline]
    #[track_caller]
    pub const fn clamp(&self, min: &Self, max: &Self) -> Self {
      if !kernel!(clamp_bounds(min, max)) {
        invalid_clamp();
      }
      Self::of_word(kernel_word!(clamp(self, min, max)))
    }
  };
}

/// Emits the five conversion constructors from one floating-point source type for a storage impl.
macro_rules! float_source_methods {
  (
    $source:ty, $unpack:ident;
    $from:ident, $round_from:ident, $saturating_from:ident, $checked_from:ident, $exact_from:ident
  ) => {
    /// Converts `value` to the nearest value of the format, ties to even.
    ///
    /// Equivalent to rounding once with [`RoundingMode::HalfEven`]. See
    /// [Conversions](Float#conversions) for the rules on overflow, infinities and NaNs.
    #[must_use]
    #[inline]
    pub const fn $from(value: $source) -> Self {
      Self::$round_from(value, RoundingMode::HalfEven)
    }

    /// Converts `value`, rounded once with `mode`.
    ///
    /// See [Conversions](Float#conversions) for the rules on overflow, infinities and NaNs.
    #[must_use]
    #[inline]
    pub const fn $round_from(value: $source, mode: RoundingMode) -> Self {
      Self::of_word(round::convert::<(E, M, C)>(round::$unpack(value), mode).bits)
    }

    /// Converts `value`, rounded with `mode`, or the limit of the finite range that it passes:
    /// `MAX` above it and `MIN` below it, in every mode.
    ///
    /// It never returns an infinity: an infinite `value` gives the limit of its sign too, as
    /// OFP8's saturating mode does. A NaN stays a NaN, and gives `+0` where the format has none.
    #[must_use]
    #[inline]
    pub const fn $saturating_from(value: $source, mode: RoundingMode) -> Self {
      Self::of_word(round::saturate::<(E, M, C)>(round::convert::<(E, M, C)>(
        round::$unpack(value),
        mode,
      )))
    }

    /// Converts `value`, rounded with `mode`, or returns `None` if the rounded value is beyond
    /// the finite range.
    ///
    /// It also returns `None` for an infinity or a NaN that the format does not have. A value
    /// that was rounded, to zero included, is `Some`.
    #[must_use]
    #[inline]
    pub const fn $checked_from(value: $source, mode: RoundingMode) -> Option<Self> {
      match round::checked(round::convert::<(E, M, C)>(round::$unpack(value), mode)) {
        Some(bits) => Some(Self::of_word(bits)),
        None => None,
      }
    }

    /// Converts `value` if the format holds it exactly.
    ///
    /// An infinity and a NaN convert where the format has them; a NaN keeps its sign and the top
    /// bits of its payload, and is quiet.
    ///
    /// # Errors
    ///
    /// Judged on the value itself:
    ///
    /// - [`FromFloatError::Nan`] if `value` is NaN and the format has no NaN;
    /// - [`FromFloatError::Infinite`] if `value` is infinite and the format has no infinity;
    /// - [`FromFloatError::PosOverflow`] if `value` is above `MAX`;
    /// - [`FromFloatError::NegOverflow`] if `value` is below `MIN`;
    /// - [`FromFloatError::Inexact`] if `value` is in range but the format does not hold it
    ///   exactly.
    #[inline]
    pub const fn $exact_from(value: $source) -> Result<Self, FromFloatError> {
      match round::exact::<(E, M, C)>(round::$unpack(value)) {
        Ok(bits) => Ok(Self::of_word(bits)),
        Err(error) => Err(error),
      }
    }
  };
}

/// Emits the conversions with `f32`, `f64` and `f128` for a storage impl.
macro_rules! float_convert_methods {
  () => {
    float_source_methods!(
      f32, of_f32;
      from_f32, round_from_f32, saturating_from_f32, checked_from_f32, exact_from_f32
    );
    float_source_methods!(
      f64, of_f64;
      from_f64, round_from_f64, saturating_from_f64, checked_from_f64, exact_from_f64
    );
    float_source_methods!(
      aliases::f128, of_f128;
      from_f128, round_from_f128, saturating_from_f128, checked_from_f128, exact_from_f128
    );

    /// Converts the value to the nearest `f32`, ties to even, or to the infinity of its sign
    /// beyond the range of `f32`.
    ///
    /// It is exact for every format of 16 bits or fewer. A NaN keeps its sign and the top bits of
    /// its payload, and is quiet; an unsupported [`X87`](crate::X87) encoding gives the default
    /// NaN.
    #[must_use]
    #[inline]
    pub const fn to_f32(&self) -> f32 {
      self.round_to_f32(RoundingMode::HalfEven)
    }

    /// Converts the value to an `f32`, rounded once with `mode`.
    ///
    /// It is exact for every format of 16 bits or fewer. A NaN keeps its sign and the top bits of
    /// its payload, and is quiet; an unsupported [`X87`](crate::X87) encoding gives the default
    /// NaN.
    #[must_use]
    #[inline]
    pub const fn round_to_f32(&self, mode: RoundingMode) -> f32 {
      f32::from_bits(round::to_binary32::<(E, M, C)>(self.word(), mode))
    }

    /// Converts the value to the nearest `f64`, ties to even, or to the infinity of its sign
    /// beyond the range of `f64`.
    ///
    /// It is exact for every format of 16 bits or fewer. A NaN keeps its sign and the top bits of
    /// its payload, and is quiet; an unsupported [`X87`](crate::X87) encoding gives the default
    /// NaN.
    #[must_use]
    #[inline]
    pub const fn to_f64(&self) -> f64 {
      self.round_to_f64(RoundingMode::HalfEven)
    }

    /// Converts the value to an `f64`, rounded once with `mode`.
    ///
    /// It is exact for every format of 16 bits or fewer. A NaN keeps its sign and the top bits of
    /// its payload, and is quiet; an unsupported [`X87`](crate::X87) encoding gives the default
    /// NaN.
    #[must_use]
    #[inline]
    pub const fn round_to_f64(&self, mode: RoundingMode) -> f64 {
      f64::from_bits(
        round::convert::<Binary64>(round::unpack::<(E, M, C)>(self.word()), mode).bits as u64,
      )
    }

    /// Converts the value to an [`f128`](crate::aliases::f128), which holds every value of every
    /// format exactly.
    ///
    /// `T::round_from_f128(x.to_f128(), mode)` converts `x` into any format `T` with one
    /// rounding, also in a constant. A NaN keeps its sign and the top bits of its payload, and is
    /// quiet; an unsupported [`X87`](crate::X87) encoding gives the default NaN.
    #[must_use]
    #[inline]
    pub const fn to_f128(&self) -> aliases::f128 {
      Float::wrap(
        round::convert::<Binary128>(
          round::unpack::<(E, M, C)>(self.word()),
          RoundingMode::HalfEven,
        )
        .bits,
      )
    }
  };
}

/// Emits the integral rounding and fractional-part methods for a storage impl.
macro_rules! float_integral_methods {
  () => {
    /// Rounds the value to an integer with `mode`, as IEEE 754's `roundToIntegral` operations do.
    ///
    /// A zero and an infinity return themselves, and a result of zero keeps the sign of `self`.
    /// A NaN returns itself quieted (sign and payload kept), and an unsupported
    /// [`X87`](crate::X87) encoding returns the default NaN. [`f6e2m3`](crate::f6e2m3), whose
    /// largest value is 7.5, does not hold 8: `±7.5` rounded away from zero stays `±7.5`.
    ///
    /// Here [`RoundingMode::Up05`] reads the last bit of the integer, so 5.5 rounds to 5, while
    /// the conversions into the integers read its last decimal digit and give 6.
    #[must_use]
    #[inline]
    pub const fn round_to_integral(&self, mode: RoundingMode) -> Self {
      Self::of_word(kernel_word!(round_to_integral(self; mode)))
    }

    /// Returns the largest integer that is at most `self`.
    ///
    /// A result of zero keeps the sign of `self`. A NaN returns itself quieted, an unsupported
    /// [`X87`](crate::X87) encoding returns the default NaN, and an infinity returns itself.
    /// [`f6e2m3`](crate::f6e2m3), whose largest value is 7.5, does not hold 8: `±7.5` rounded away
    /// from zero stays `±7.5`.
    #[must_use]
    #[inline]
    pub const fn floor(&self) -> Self {
      self.round_to_integral(RoundingMode::Floor)
    }

    /// Returns the smallest integer that is at least `self`.
    ///
    /// A result of zero keeps the sign of `self`. A NaN returns itself quieted, an unsupported
    /// [`X87`](crate::X87) encoding returns the default NaN, and an infinity returns itself.
    /// [`f6e2m3`](crate::f6e2m3), whose largest value is 7.5, does not hold 8: `±7.5` rounded away
    /// from zero stays `±7.5`.
    #[must_use]
    #[inline]
    pub const fn ceil(&self) -> Self {
      self.round_to_integral(RoundingMode::Ceiling)
    }

    /// Returns the integer part of `self`, rounding toward zero.
    ///
    /// A result of zero keeps the sign of `self`. A NaN returns itself quieted, an unsupported
    /// [`X87`](crate::X87) encoding returns the default NaN, and an infinity returns itself.
    #[must_use]
    #[inline]
    pub const fn trunc(&self) -> Self {
      self.round_to_integral(RoundingMode::Down)
    }

    /// Returns the nearest integer to `self`, a tie away from zero.
    ///
    /// A result of zero keeps the sign of `self`. A NaN returns itself quieted, an unsupported
    /// [`X87`](crate::X87) encoding returns the default NaN, and an infinity returns itself.
    /// [`f6e2m3`](crate::f6e2m3), whose largest value is 7.5, does not hold 8: `±7.5` rounded away
    /// from zero stays `±7.5`.
    #[must_use]
    #[inline]
    pub const fn round(&self) -> Self {
      self.round_to_integral(RoundingMode::HalfUp)
    }

    /// Returns the nearest integer to `self`, a tie to the even one.
    ///
    /// A result of zero keeps the sign of `self`. A NaN returns itself quieted, an unsupported
    /// [`X87`](crate::X87) encoding returns the default NaN, and an infinity returns itself.
    /// [`f6e2m3`](crate::f6e2m3), whose largest value is 7.5, does not hold 8: `±7.5` rounded away
    /// from zero stays `±7.5`.
    #[must_use]
    #[inline]
    pub const fn round_ties_even(&self) -> Self {
      self.round_to_integral(RoundingMode::HalfEven)
    }

    /// Returns the fractional part of `self`, `self - self.trunc()`, exactly.
    ///
    /// The result has the sign of `self`, and is `+0` where `self` is an integer or a zero,
    /// whatever its sign. An infinity gives the default NaN (`∞ - ∞`), a NaN returns itself
    /// quieted, an unsupported [`X87`](crate::X87) encoding gives the default NaN, and a
    /// pseudo-denormal returns the canonical number of its value.
    #[must_use]
    #[inline]
    pub const fn fract(&self) -> Self {
      Self::of_word(kernel_word!(fract(self)))
    }
  };
}

/// Emits the neighbor stepping methods (`next_up` and `next_down`) for a storage impl.
macro_rules! float_neighbor_methods {
  () => {
    /// Returns the least value of the format that is greater than `self`, as IEEE 754's `nextUp`
    /// does.
    ///
    /// Both `+0` and `-0` step to [`MIN_POSITIVE_SUBNORMAL`](Self::MIN_POSITIVE_SUBNORMAL), and
    /// `-MIN_POSITIVE_SUBNORMAL` steps to `-0`. Above [`MAX`](Self::MAX) stands `+∞` for
    /// [`Ieee`](crate::Ieee) and [`X87`](crate::X87), the positive NaN for
    /// [`NanOnly`](crate::NanOnly), and `MAX` itself for [`FiniteOnly`](crate::FiniteOnly). A NaN
    /// returns itself quieted, an unsupported [`X87`](crate::X87) encoding returns the default
    /// NaN, and every [`X87`](crate::X87) result is canonical.
    #[must_use]
    #[inline]
    pub const fn next_up(&self) -> Self {
      Self::of_word(kernel_word!(neighbor(self; true)))
    }

    /// Returns the greatest value of the format that is less than `self`, as IEEE 754's
    /// `nextDown` does.
    ///
    /// Both `+0` and `-0` step to `-MIN_POSITIVE_SUBNORMAL`, and
    /// [`MIN_POSITIVE_SUBNORMAL`](Self::MIN_POSITIVE_SUBNORMAL) steps to `+0`. Below
    /// [`MIN`](Self::MIN) stands `-∞` for [`Ieee`](crate::Ieee) and [`X87`](crate::X87), the
    /// negative NaN for [`NanOnly`](crate::NanOnly), and `MIN` itself for
    /// [`FiniteOnly`](crate::FiniteOnly). A NaN returns itself quieted, an unsupported
    /// [`X87`](crate::X87) encoding returns the default NaN, and every [`X87`](crate::X87) result
    /// is canonical.
    #[must_use]
    #[inline]
    pub const fn next_down(&self) -> Self {
      Self::of_word(kernel_word!(neighbor(self; false)))
    }
  };
}

/// Emits the five readings of a text for a storage impl.
macro_rules! float_parse_methods {
  () => {
    /// The float of the bits that the parser found.
    #[inline]
    const fn of_text(bits: Result<u128, ParseFloatError>) -> Result<Self, ParseFloatError> {
      match bits {
        Ok(bits) => Ok(Self::of_word(bits)),
        Err(error) => Err(error),
      }
    }

    /// Reads a number, an infinity or a NaN, rounded to nearest, ties to even.
    ///
    /// The number of the text is rounded once, however long the text is. It takes the forms that
    /// `f64` takes: see [Text](Float#text).
    ///
    /// In a constant, a text of several hundred thousand characters can reach the compiler's lint
    /// `long_running_const_eval`.
    ///
    /// # Errors
    ///
    /// Returns [`Empty`](crate::ParseFloatErrorKind::Empty) for an empty text,
    /// [`Invalid`](crate::ParseFloatErrorKind::Invalid) for one that is no number, infinity or
    /// NaN, and [`Unrepresentable`](crate::ParseFloatErrorKind::Unrepresentable) for an infinity
    /// or a NaN that the format does not have.
    #[inline]
    pub const fn parse(text: &str) -> Result<Self, ParseFloatError> {
      Self::round_from_str(text, RoundingMode::HalfEven)
    }

    /// Reads a text as [`parse`](Self::parse) does, rounded once with `mode`.
    ///
    /// A number beyond the finite range gives what [`round_from_f64`](Self::round_from_f64) gives.
    ///
    /// # Errors
    ///
    /// Returns [`Empty`](crate::ParseFloatErrorKind::Empty) for an empty text,
    /// [`Invalid`](crate::ParseFloatErrorKind::Invalid) for one that is no number, infinity or
    /// NaN, and [`Unrepresentable`](crate::ParseFloatErrorKind::Unrepresentable) for an infinity
    /// or a NaN that the format does not have.
    #[inline]
    pub const fn round_from_str(text: &str, mode: RoundingMode) -> Result<Self, ParseFloatError> {
      Self::of_text(parse::rounded::<(E, M, C)>(text, mode))
    }

    /// Reads a text as [`round_from_str`](Self::round_from_str) does, with the exceptions of IEEE
    /// 754 that the rounding raised.
    ///
    /// An overflow and an underflow are those of the number of the text. No text writes a
    /// signaling NaN, so it is never invalid.
    ///
    /// # Errors
    ///
    /// Returns [`Empty`](crate::ParseFloatErrorKind::Empty) for an empty text,
    /// [`Invalid`](crate::ParseFloatErrorKind::Invalid) for one that is no number, infinity or
    /// NaN, and [`Unrepresentable`](crate::ParseFloatErrorKind::Unrepresentable) for an infinity
    /// or a NaN that the format does not have.
    #[inline]
    pub const fn round_from_str_status(
      text: &str,
      mode: RoundingMode,
    ) -> Result<(Self, FloatExceptions), ParseFloatError> {
      match parse::status::<(E, M, C)>(text, mode) {
        Ok((bits, raised)) => Ok((Self::of_word(bits), raised)),
        Err(error) => Err(error),
      }
    }

    /// Reads a text, rounded with `mode`, or the limit of the finite range that its number passes:
    /// `MAX` above it and `MIN` below it, in every mode.
    ///
    /// An infinity gives the limit of its sign too.
    ///
    /// # Errors
    ///
    /// Returns [`Empty`](crate::ParseFloatErrorKind::Empty) for an empty text,
    /// [`Invalid`](crate::ParseFloatErrorKind::Invalid) for one that is no number, infinity or
    /// NaN, and [`Unrepresentable`](crate::ParseFloatErrorKind::Unrepresentable) for an infinity
    /// or a NaN that the format does not have.
    #[inline]
    pub const fn saturating_from_str(
      text: &str,
      mode: RoundingMode,
    ) -> Result<Self, ParseFloatError> {
      Self::of_text(parse::saturating::<(E, M, C)>(text, mode))
    }

    /// Reads a text, rounded with `mode`, or returns an error if the rounded number is beyond the
    /// finite range.
    ///
    /// A number that was rounded, to zero included, is `Ok`.
    ///
    /// # Errors
    ///
    /// Returns [`Empty`](crate::ParseFloatErrorKind::Empty) for an empty text,
    /// [`Invalid`](crate::ParseFloatErrorKind::Invalid) for one that is no number, infinity or
    /// NaN, [`Unrepresentable`](crate::ParseFloatErrorKind::Unrepresentable) for an infinity or a
    /// NaN that the format does not have, and [`Overflow`](crate::ParseFloatErrorKind::Overflow)
    /// for a rounded number beyond the finite range.
    #[inline]
    pub const fn checked_from_str(text: &str, mode: RoundingMode) -> Result<Self, ParseFloatError> {
      Self::of_text(parse::checked::<(E, M, C)>(text, mode))
    }

    /// Reads a text whose number the format holds exactly.
    ///
    /// The text that `{}` writes is the shortest one, and seldom the exact value:
    /// [`parse`](Self::parse) reads it back.
    ///
    /// # Errors
    ///
    /// Returns [`Empty`](crate::ParseFloatErrorKind::Empty) for an empty text,
    /// [`Invalid`](crate::ParseFloatErrorKind::Invalid) for one that is no number, infinity or
    /// NaN, [`Unrepresentable`](crate::ParseFloatErrorKind::Unrepresentable) for an infinity or a
    /// NaN that the format does not have, [`Overflow`](crate::ParseFloatErrorKind::Overflow) for a
    /// number beyond the finite range, and [`Inexact`](crate::ParseFloatErrorKind::Inexact) for
    /// one in it that the format does not hold.
    #[inline]
    pub const fn exact_from_str(text: &str) -> Result<Self, ParseFloatError> {
      Self::of_text(parse::exact::<(E, M, C)>(text))
    }
  };
}

/// Emits the arithmetic of the encodings that have NaNs, in the second impl block of a storage.
macro_rules! float_arithmetic_methods {
  () => {
    /// Returns `self + rhs`, the exact sum rounded once with `mode`.
    ///
    /// The first NaN operand comes back quieted, and infinities of opposite signs give the default
    /// NaN. An exact sum of zero is `+0`, or `-0` under [`RoundingMode::Floor`], but two zeros of
    /// one sign keep it. An unsupported [`X87`](crate::X87) operand gives the default NaN.
    #[must_use]
    #[inline]
    pub const fn add_round(&self, rhs: &Self, mode: RoundingMode) -> Self {
      Self::of_word(kernel_word!(add(self, rhs; mode)))
    }

    /// Returns `self - rhs`, the exact difference rounded once with `mode`.
    ///
    /// It is the sum of `self` and `-rhs`, but a NaN `rhs` keeps its own sign. See
    /// [`add_round`](Self::add_round) for the rules on NaNs, infinities, zeros and unsupported
    /// [`X87`](crate::X87) operands.
    #[must_use]
    #[inline]
    pub const fn sub_round(&self, rhs: &Self, mode: RoundingMode) -> Self {
      Self::of_word(kernel_word!(sub(self, rhs; mode)))
    }

    /// Returns `self * rhs`, the exact product rounded once with `mode`.
    ///
    /// The first NaN operand comes back quieted, and a zero times an infinity gives the default
    /// NaN. A product that is zero or rounds to zero has the sign of the exact product. An
    /// unsupported [`X87`](crate::X87) operand gives the default NaN.
    #[must_use]
    #[inline]
    pub const fn mul_round(&self, rhs: &Self, mode: RoundingMode) -> Self {
      Self::of_word(kernel_word!(mul(self, rhs; mode)))
    }

    /// Returns the mean of `self` and `rhs`, `(self + rhs) / 2`, the exact value rounded once to
    /// nearest, ties to even.
    ///
    /// It does not overflow for two finite operands. NaNs, infinities and zeros behave as in
    /// [`add_round`](Self::add_round).
    #[must_use]
    #[inline]
    pub const fn midpoint(&self, rhs: &Self) -> Self {
      Self::of_word(kernel_word!(midpoint(self, rhs)))
    }

    /// Converts radians to degrees: `self` times `180 / π`, as `f64` does.
    ///
    /// The factor is rounded into the format, and the product is rounded once more, each to
    /// nearest, ties to even, so the result can be a few units of its last place off. NaNs,
    /// infinities and zeros behave as in [`mul_round`](Self::mul_round).
    #[must_use]
    #[inline]
    pub const fn to_degrees(&self) -> Self {
      let factor = Self::of_word(const { constants::bits::<(E, M, C)>(constants::DEGREES) });
      self.mul_round(&factor, RoundingMode::HalfEven)
    }

    /// Converts degrees to radians: `self` times `π / 180`, as `f64` does.
    ///
    /// The factor is rounded into the format, and the product is rounded once more, each to
    /// nearest, ties to even, so the result can be a few units of its last place off. NaNs,
    /// infinities and zeros behave as in [`mul_round`](Self::mul_round).
    #[must_use]
    #[inline]
    pub const fn to_radians(&self) -> Self {
      let factor = Self::of_word(const { constants::bits::<(E, M, C)>(constants::RADIANS) });
      self.mul_round(&factor, RoundingMode::HalfEven)
    }

    /// Returns `self / rhs`, the exact quotient rounded once with `mode`.
    ///
    /// The first NaN operand comes back quieted. A zero over a zero and an infinity over an
    /// infinity give the default NaN. A nonzero number over a zero gives the infinity with the sign
    /// of the quotient, whatever the mode, or the NaN with that sign in a format without
    /// infinities. A quotient that is zero or rounds to zero has the sign of the exact quotient. An
    /// unsupported [`X87`](crate::X87) operand gives the default NaN.
    #[must_use]
    #[inline]
    pub const fn div_round(&self, rhs: &Self, mode: RoundingMode) -> Self {
      Self::of_word(kernel_word!(div(self, rhs; mode)))
    }

    /// Returns `1 / self`, the exact reciprocal rounded once to nearest, ties to even.
    ///
    /// See [`div_round`](Self::div_round) for the rules on NaNs, infinities, zeros and unsupported
    /// [`X87`](crate::X87) operands.
    #[must_use]
    #[inline]
    pub const fn recip(&self) -> Self {
      Self::ONE.div_round(self, RoundingMode::HalfEven)
    }

    /// Returns the remainder of the division of `self` by `rhs` rounded toward zero, exactly, as
    /// `%` does.
    ///
    /// It has the sign of `self`, a zero included, and is smaller in magnitude than `rhs`. An
    /// infinite `self` and a zero `rhs` give the default NaN, and an infinite `rhs` gives `self`.
    /// For [`f80`](crate::f80) and [`f128`](crate::aliases::f128), the time grows with the
    /// distance of the exponents, one step for every 64 binades. An unsupported
    /// [`X87`](crate::X87) operand gives the default NaN.
    #[must_use]
    #[inline]
    pub const fn rem(&self, rhs: &Self) -> Self {
      Self::of_word(kernel_word!(rem(self, rhs)))
    }

    /// Returns `self - n * rhs`, exactly, for the integer `n` nearest to `self / rhs`, the even
    /// one of two, as IEEE 754's `remainder` does.
    ///
    /// Its magnitude is at most half that of `rhs`, and a zero has the sign of `self`. The special
    /// operands are those of [`rem`](Self::rem).
    #[must_use]
    #[inline]
    pub const fn remainder(&self, rhs: &Self) -> Self {
      Self::of_word(kernel_word!(remainder(self, rhs)))
    }

    /// Returns the integer `n` for which `self - n * rhs` is at least zero and less than the
    /// magnitude of `rhs`, rounded once to nearest, ties to even.
    ///
    /// It is exact while `n` has at most [`MANTISSA_DIGITS`](Self::MANTISSA_DIGITS) bits, also
    /// where `self / rhs` rounds up to the next integer. The `div_euclid` of `f32` and `f64`
    /// rounds the quotient before it takes the integer, and so can give the next one; this method
    /// does not. A zero, an infinity and a zero `rhs` give what `self / rhs` gives; a finite
    /// `self` over an infinity gives zero, or a one for a negative `self`, with the sign of the
    /// quotient.
    #[must_use]
    #[inline]
    pub const fn div_euclid(&self, rhs: &Self) -> Self {
      Self::of_word(kernel_word!(div_euclid(self, rhs)))
    }

    /// Returns the remainder of `self` by `rhs` that is at least zero and less than the magnitude
    /// of `rhs`, rounded once to nearest, ties to even.
    ///
    /// A negative `self` that is small beside `rhs` can round to the magnitude of `rhs` itself. A
    /// zero has the sign of `self`. The special operands are those of [`rem`](Self::rem), but a
    /// negative number gives infinity for an infinite `rhs`.
    #[must_use]
    #[inline]
    pub const fn rem_euclid(&self, rhs: &Self) -> Self {
      Self::of_word(kernel_word!(rem_euclid(self, rhs)))
    }

    /// Returns the square root of `self`, the exact root rounded once with `mode`.
    ///
    /// The root of `-0` is `-0`, and that of any other negative value, negative infinity included,
    /// is the default NaN. A NaN comes back quieted. An unsupported [`X87`](crate::X87) operand
    /// gives the default NaN.
    #[must_use]
    #[inline]
    pub const fn sqrt_round(&self, mode: RoundingMode) -> Self {
      Self::of_word(kernel_word!(sqrt(self; mode)))
    }

    /// Returns the square root of `self`, the exact root rounded once to nearest, ties to even.
    ///
    /// See [`sqrt_round`](Self::sqrt_round) for the rules on negative values, NaNs and unsupported
    /// [`X87`](crate::X87) operands.
    #[must_use]
    #[inline]
    pub const fn sqrt(&self) -> Self {
      self.sqrt_round(RoundingMode::HalfEven)
    }

    /// Returns `self * a + b`, the exact value rounded once with `mode`.
    ///
    /// The two operators round twice, and can lose every digit where the product and `b` nearly
    /// cancel. A zero times an infinity gives the default NaN, whatever `b` is, a NaN included;
    /// otherwise the first NaN operand comes back quieted, in the order `self`, `a`, `b`. An exact
    /// sum of zero is `+0`, or `-0` under [`RoundingMode::Floor`], but a zero product and a zero
    /// `b` of one sign keep it. An unsupported [`X87`](crate::X87) operand gives the default NaN.
    #[must_use]
    #[inline]
    pub const fn mul_add_round(&self, a: &Self, b: &Self, mode: RoundingMode) -> Self {
      Self::of_word(kernel_word!(mul_add(self, a, b; mode)))
    }

    /// Returns `self * a + b`, the exact value rounded once to nearest, ties to even.
    ///
    /// See [`mul_add_round`](Self::mul_add_round) for the rules on NaNs, infinities, zeros and
    /// unsupported [`X87`](crate::X87) operands.
    #[must_use]
    #[inline]
    pub const fn mul_add(&self, a: &Self, b: &Self) -> Self {
      self.mul_add_round(a, b, RoundingMode::HalfEven)
    }

    /// Returns `self * 2^n`, rounded once with `mode`.
    ///
    /// It rounds only where the result is subnormal, and overflows as any other operation. A zero
    /// and an infinity come back unchanged, and a NaN quieted. An unsupported [`X87`](crate::X87)
    /// operand gives the default NaN.
    #[must_use]
    #[inline]
    pub const fn scalbn_round(&self, n: i32, mode: RoundingMode) -> Self {
      Self::of_word(kernel_word!(scalbn(self; n; mode)))
    }

    /// Returns `self * 2^n`, rounded once to nearest, ties to even.
    ///
    /// See [`scalbn_round`](Self::scalbn_round) for the rules on overflow, zeros, infinities, NaNs
    /// and unsupported [`X87`](crate::X87) operands.
    #[must_use]
    #[inline]
    pub const fn scalbn(&self, n: i32) -> Self {
      self.scalbn_round(n, RoundingMode::HalfEven)
    }

    /// Returns the exponent of the leading bit of `self`, the integer `e` with
    /// `2^e <= |self| < 2^(e + 1)`, or `None` if `self` is a zero, an infinity or a NaN.
    ///
    /// It is the true exponent of a subnormal number too.
    #[must_use]
    #[inline]
    pub const fn ilogb(&self) -> Option<i32> {
      kernel!(ilogb(self))
    }

    /// Splits `self` into a fraction and a power of two: the pair `(m, e)` with `self = m * 2^e`
    /// and `0.5 <= |m| < 1`, exactly.
    ///
    /// A zero and an infinity come back unchanged, and a NaN quieted, each with the exponent 0.
    #[must_use]
    #[inline]
    pub const fn frexp(&self) -> (Self, i32) {
      let exponent = match self.ilogb() {
        Some(exponent) => exponent + 1,
        None => 0,
      };
      (self.scalbn(-exponent), exponent)
    }
  };
}

/// Emits the status form of the conversion from one source into every format.
macro_rules! float_source_status_method {
  ($source:ty, $unpack:ident, $plain:ident, $status:ident) => {
    #[doc = concat!(
      "Returns [`",
      stringify!($plain),
      "`](Self::",
      stringify!($plain),
      ") and the exceptions that it raised.\n\n",
      "It is invalid for a signaling NaN, and for an infinity or a NaN that the format does not have."
    )]
    #[must_use]
    #[inline]
    pub const fn $status(value: $source, mode: RoundingMode) -> (Self, FloatExceptions) {
      let source = round::$unpack(value);
      let converted = round::convert::<(E, M, C)>(source, mode);
      (
        Self::of_word(converted.bits),
        round::exceptions(&source, &converted),
      )
    }
  };
}

/// Emits the status forms that every encoding has.
macro_rules! float_status_methods {
  () => {
    float_source_status_method!(f32, of_f32, round_from_f32, round_from_f32_status);
    float_source_status_method!(f64, of_f64, round_from_f64, round_from_f64_status);
    float_source_status_method!(
      aliases::f128,
      of_f128,
      round_from_f128,
      round_from_f128_status
    );

    /// Returns [`round_to_f32`](Self::round_to_f32) and the exceptions that it raised.
    ///
    /// It is invalid for a signaling NaN (including an unsupported [`X87`](crate::X87) encoding).
    #[must_use]
    #[inline]
    pub const fn round_to_f32_status(&self, mode: RoundingMode) -> (f32, FloatExceptions) {
      let source = round::unpack::<(E, M, C)>(self.word());
      let converted = round::convert::<Binary32>(source, mode);
      (
        f32::from_bits(converted.bits as u32),
        round::exceptions(&source, &converted),
      )
    }

    /// Returns [`round_to_f64`](Self::round_to_f64) and the exceptions that it raised.
    ///
    /// It is invalid for a signaling NaN (including an unsupported [`X87`](crate::X87) encoding).
    #[must_use]
    #[inline]
    pub const fn round_to_f64_status(&self, mode: RoundingMode) -> (f64, FloatExceptions) {
      let source = round::unpack::<(E, M, C)>(self.word());
      let converted = round::convert::<Binary64>(source, mode);
      (
        f64::from_bits(converted.bits as u64),
        round::exceptions(&source, &converted),
      )
    }

    /// Returns [`round_to_integral`](Self::round_to_integral) and the exceptions that it raised.
    ///
    /// It is inexact where the value is not an integer, as IEEE 754's `roundToIntegralExact`, and
    /// invalid for a signaling NaN (including an unsupported [`X87`](crate::X87) encoding).
    #[must_use]
    #[inline]
    pub const fn round_to_integral_status(&self, mode: RoundingMode) -> (Self, FloatExceptions) {
      let (word, raised) = kernel_status!(integral(self; mode));
      (Self::of_word(word), raised)
    }
  };
}

/// Emits the status forms of the arithmetic, for the encodings that have NaNs.
macro_rules! float_arithmetic_status_methods {
  () => {
    /// Returns [`add_round`](Self::add_round) and the exceptions that it raised.
    ///
    /// It is invalid for infinities whose sum has no value and for a signaling NaN (including an
    /// unsupported [`X87`](crate::X87) encoding), and it never underflows.
    #[must_use]
    #[inline]
    pub const fn add_status(&self, rhs: &Self, mode: RoundingMode) -> (Self, FloatExceptions) {
      let (word, raised) = kernel_status!(sum(self, rhs; false; 0; mode));
      (Self::of_word(word), raised)
    }

    /// Returns [`sub_round`](Self::sub_round) and the exceptions that it raised.
    ///
    /// It is invalid for infinities whose sum has no value and for a signaling NaN (including an
    /// unsupported [`X87`](crate::X87) encoding), and it never underflows.
    #[must_use]
    #[inline]
    pub const fn sub_status(&self, rhs: &Self, mode: RoundingMode) -> (Self, FloatExceptions) {
      let (word, raised) = kernel_status!(sum(self, rhs; true; 0; mode));
      (Self::of_word(word), raised)
    }

    /// Returns [`mul_round`](Self::mul_round) and the exceptions that it raised.
    ///
    /// It is invalid for a zero times an infinity and for a signaling NaN (including an
    /// unsupported [`X87`](crate::X87) encoding).
    #[must_use]
    #[inline]
    pub const fn mul_status(&self, rhs: &Self, mode: RoundingMode) -> (Self, FloatExceptions) {
      let (word, raised) = kernel_status!(product(self, rhs; mode));
      (Self::of_word(word), raised)
    }

    /// Returns [`div_round`](Self::div_round) and the exceptions that it raised.
    ///
    /// It is invalid for a zero over a zero, an infinity over an infinity and a signaling NaN
    /// (including an unsupported [`X87`](crate::X87) encoding), and a number other than zero over
    /// a zero raises the division by zero.
    #[must_use]
    #[inline]
    pub const fn div_status(&self, rhs: &Self, mode: RoundingMode) -> (Self, FloatExceptions) {
      let (word, raised) = kernel_status!(quotient(self, rhs; mode));
      (Self::of_word(word), raised)
    }

    /// Returns [`rem`](Self::rem) and the exceptions that it raised.
    ///
    /// It is exact, and raises only that it is invalid: for an infinite `self`, a zero `rhs` and a
    /// signaling NaN (including an unsupported [`X87`](crate::X87) encoding).
    #[must_use]
    #[inline]
    pub const fn rem_status(&self, rhs: &Self) -> (Self, FloatExceptions) {
      let (word, raised) = kernel_status!(residue(self, rhs; false));
      (Self::of_word(word), raised)
    }

    /// Returns [`remainder`](Self::remainder) and the exceptions that it raised.
    ///
    /// It is exact, and raises only that it is invalid: for an infinite `self`, a zero `rhs` and a
    /// signaling NaN (including an unsupported [`X87`](crate::X87) encoding).
    #[must_use]
    #[inline]
    pub const fn remainder_status(&self, rhs: &Self) -> (Self, FloatExceptions) {
      let (word, raised) = kernel_status!(residue(self, rhs; true));
      (Self::of_word(word), raised)
    }

    /// Returns [`sqrt_round`](Self::sqrt_round) and the exceptions that it raised.
    ///
    /// It is invalid for a negative value other than `-0` and for a signaling NaN (including an
    /// unsupported [`X87`](crate::X87) encoding), and it neither overflows nor underflows.
    #[must_use]
    #[inline]
    pub const fn sqrt_status(&self, mode: RoundingMode) -> (Self, FloatExceptions) {
      let (word, raised) = kernel_status!(root(self; mode));
      (Self::of_word(word), raised)
    }

    /// Returns [`mul_add_round`](Self::mul_add_round) and the exceptions that it raised.
    ///
    /// It is invalid for a zero times an infinity, whatever `b` is, for infinities whose sum has
    /// no value, and for a signaling NaN (including an unsupported [`X87`](crate::X87) encoding).
    #[must_use]
    #[inline]
    pub const fn mul_add_status(
      &self,
      a: &Self,
      b: &Self,
      mode: RoundingMode,
    ) -> (Self, FloatExceptions) {
      let (word, raised) = kernel_status!(fused(self, a, b; mode));
      (Self::of_word(word), raised)
    }

    /// Returns [`scalbn_round`](Self::scalbn_round) and the exceptions that it raised.
    ///
    /// It is invalid for a signaling NaN (including an unsupported [`X87`](crate::X87) encoding).
    #[must_use]
    #[inline]
    pub const fn scalbn_status(&self, n: i32, mode: RoundingMode) -> (Self, FloatExceptions) {
      let (word, raised) = kernel_status!(scale(self; n; mode));
      (Self::of_word(word), raised)
    }
  };
}

/// Panics when `from_bits` receives a storage value with a bit set at index `BITS` or above.
#[cold]
#[track_caller]
pub(crate) const fn bits_out_of_range() -> ! {
  panic!("the bits do not fit in `BITS` bits")
}

macro_rules! float_storage_methods {
  ($repr:ty, $fits:expr, $zero_extend:expr, $write_bytes:expr, $checked_read_bytes:expr, $wrapping_read_bytes:expr) => {
    /// Returns the bit pattern of the float in its storage, with every bit at index
    /// [`BITS`](Self::BITS) or above cleared.
    #[must_use]
    #[inline]
    pub const fn to_bits(&self) -> $repr {
      self.repr
    }

    /// Creates a float from its bit pattern in the storage.
    ///
    /// # Panics
    ///
    /// Panics in every build if any bit at index [`BITS`](Self::BITS) or above is set in `bits`.
    #[must_use]
    #[inline]
    #[track_caller]
    pub const fn from_bits(bits: $repr) -> Self {
      if $fits(bits, Self::BITS) {
        Self::wrap(bits)
      } else {
        bits_out_of_range()
      }
    }

    /// Creates a float from its bit pattern in the storage.
    ///
    /// # Errors
    ///
    /// Returns [`TryNewError`] if any bit at index [`BITS`](Self::BITS) or above is set in `bits`.
    #[must_use]
    #[inline]
    pub const fn try_from_bits(bits: $repr) -> Result<Self, TryNewError> {
      if $fits(bits, Self::BITS) {
        Ok(Self::wrap(bits))
      } else {
        Err(TryNewError::new(Self::BITS))
      }
    }

    /// Creates a float from the low [`BITS`](Self::BITS) bits of `bits`, clearing every bit at
    /// index `BITS` or above.
    #[must_use]
    #[inline]
    pub const fn wrapping_from_bits(bits: $repr) -> Self {
      Self::wrap($zero_extend(bits, Self::BITS))
    }

    /// Returns the encoding as a byte array in little-endian order: the `ceil(BITS / 8)` low
    /// bytes, with any bits above [`BITS`](Self::BITS) in the most significant byte cleared.
    #[must_use]
    #[inline]
    pub const fn to_le_bytes<const L: usize>(&self) -> [u8; L]
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
    {
      let mut bytes = [0u8; L];
      $write_bytes(self.repr, &mut bytes, false);
      bytes
    }

    /// Returns the encoding as a byte array in big-endian order: the bytes of
    /// [`to_le_bytes`](Self::to_le_bytes) in reverse order.
    #[must_use]
    #[inline]
    pub const fn to_be_bytes<const L: usize>(&self) -> [u8; L]
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
    {
      let mut bytes = [0u8; L];
      $write_bytes(self.repr, &mut bytes, true);
      bytes
    }

    /// Returns the encoding as a byte array in the byte order of the target:
    /// [`to_be_bytes`](Self::to_be_bytes) on a big-endian target and
    /// [`to_le_bytes`](Self::to_le_bytes) on a little-endian one.
    #[must_use]
    #[inline]
    pub const fn to_ne_bytes<const L: usize>(&self) -> [u8; L]
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
    {
      let mut bytes = [0u8; L];
      $write_bytes(self.repr, &mut bytes, cfg!(target_endian = "big"));
      bytes
    }

    /// Creates a float from its little-endian bytes, or returns `None` if a bit above
    /// [`BITS`](Self::BITS) is set in the most significant byte.
    #[must_use]
    #[inline]
    pub const fn checked_from_le_bytes<const L: usize>(bytes: [u8; L]) -> Option<Self>
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
    {
      match $checked_read_bytes(&bytes, false, Self::BITS) {
        Some(repr) => Some(Self::wrap(repr)),
        None => None,
      }
    }

    /// Creates a float from its big-endian bytes, or returns `None` if a bit above
    /// [`BITS`](Self::BITS) is set in the most significant byte.
    #[must_use]
    #[inline]
    pub const fn checked_from_be_bytes<const L: usize>(bytes: [u8; L]) -> Option<Self>
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
    {
      match $checked_read_bytes(&bytes, true, Self::BITS) {
        Some(repr) => Some(Self::wrap(repr)),
        None => None,
      }
    }

    /// Creates a float from its bytes in the byte order of the target, or returns `None` if a bit
    /// above [`BITS`](Self::BITS) is set in the most significant byte.
    #[must_use]
    #[inline]
    pub const fn checked_from_ne_bytes<const L: usize>(bytes: [u8; L]) -> Option<Self>
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
    {
      match $checked_read_bytes(&bytes, cfg!(target_endian = "big"), Self::BITS) {
        Some(repr) => Some(Self::wrap(repr)),
        None => None,
      }
    }

    /// Creates a float from its little-endian bytes, for formats whose width is a whole number of
    /// bytes.
    #[must_use]
    #[inline]
    pub const fn from_le_bytes<const L: usize>(bytes: [u8; L]) -> Self
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      <(E, M, C) as BinaryFormat>::Bits: WholeBytes,
    {
      Self::wrap($wrapping_read_bytes(&bytes, false, Self::BITS))
    }

    /// Creates a float from its big-endian bytes, for formats whose width is a whole number of
    /// bytes.
    #[must_use]
    #[inline]
    pub const fn from_be_bytes<const L: usize>(bytes: [u8; L]) -> Self
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      <(E, M, C) as BinaryFormat>::Bits: WholeBytes,
    {
      Self::wrap($wrapping_read_bytes(&bytes, true, Self::BITS))
    }

    /// Creates a float from its bytes in the byte order of the target, for formats whose width is
    /// a whole number of bytes.
    #[must_use]
    #[inline]
    pub const fn from_ne_bytes<const L: usize>(bytes: [u8; L]) -> Self
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      <(E, M, C) as BinaryFormat>::Bits: WholeBytes,
    {
      Self::wrap($wrapping_read_bytes(
        &bytes,
        cfg!(target_endian = "big"),
        Self::BITS,
      ))
    }
  };
}

/// Defines the mathematical constants of the format `F` in the native integer `$repr`.
macro_rules! native_constants {
  ([$repr:ident] $($(#[$doc:meta])+ $name:ident = $digits:literal;)+) => {$(
    const $name: $repr = constants::bits::<F>($digits) as $repr;
  )+};
}

/// Defines the mathematical constants of the format `F` in an array of `$len` limbs.
macro_rules! array_constants {
  ([$limb:ident, $layer:ident, $len:ident] $($(#[$doc:meta])+ $name:ident = $digits:literal;)+) => {$(
    const $name: [$limb; $len] = int::unsigned::$layer::read_bytes(
      &constants::bits::<F>($digits).to_le_bytes(),
      false,
      0,
    );
  )+};
}

macro_rules! float_storage {
  ($repr:ident) => {
    impl FloatCore for $repr {
      type Values<F: Spec> = Values<F, $repr>;

      #[inline(always)]
      fn word(&self, _: Token) -> u128 {
        *self as u128
      }

      #[inline(always)]
      fn from_word(word: u128, _: Token) -> Self {
        word as $repr
      }

      #[inline(always)]
      fn fits_bits(&self, bits: u32, _: Token) -> bool {
        int::$repr::fits_bits(*self, bits)
      }

      #[inline(always)]
      fn zero_extend(&self, bits: u32, _: Token) -> Self {
        int::$repr::zero_extend(*self, bits)
      }
    }

    impl FloatRepr for $repr {}

    impl<F: Spec> FloatValues<$repr> for Values<F, $repr> {
      const ZERO: $repr = word::zero::<F>() as $repr;
      const NEG_ZERO: $repr = word::neg_zero::<F>() as $repr;
      const ONE: $repr = word::one::<F>() as $repr;
      const NEG_ONE: $repr = word::neg_one::<F>() as $repr;
      const MAX: $repr = word::max::<F>() as $repr;
      const MIN_VALUE: $repr = word::min::<F>() as $repr;
      const MIN_POSITIVE: $repr = word::min_positive::<F>() as $repr;
      const MIN_POSITIVE_SUBNORMAL: $repr = word::min_positive_subnormal::<F>() as $repr;
      const MAX_SUBNORMAL: $repr = word::max_subnormal::<F>() as $repr;
      const EPSILON: $repr = word::epsilon::<F>() as $repr;
      const NAN: $repr = word::nan::<F>() as $repr;
      const INFINITY: $repr = word::infinity::<F>() as $repr;
      const NEG_INFINITY: $repr = word::neg_infinity::<F>() as $repr;
      float_constants!(native_constants![$repr]);
    }

    impl<E, M, C> Float<E, M, C, $repr>
    where
      (E, M, C): FloatLayout<$repr>,
    {
      /// The bits, zero above `BITS`, as a word of the `wide` family.
      #[inline(always)]
      const fn word(&self) -> u128 {
        self.repr as u128
      }

      /// Wraps the bits of a value from a word of the `wide` family.
      #[inline(always)]
      const fn of_word(word: u128) -> Self {
        Self::wrap(word as $repr)
      }

      float_storage_methods!(
        $repr,
        int::$repr::fits_bits,
        int::$repr::zero_extend,
        int::$repr::write_bytes,
        int::$repr::checked_read_bytes,
        int::$repr::wrapping_read_bytes
      );

      float_classification_methods!();
      float_sign_methods!();
      float_order_methods!();
      float_convert_methods!();
      float_integral_methods!();
      float_neighbor_methods!();
      float_parse_methods!();
      float_status_methods!();
    }

    impl<E, M, C: NanEncoding> Float<E, M, C, $repr>
    where
      (E, M, C): FloatLayout<$repr>,
    {
      float_arithmetic_methods!();
      float_arithmetic_status_methods!();
    }

    #[cfg(feature = "maths")]
    #[cfg_attr(docsrs, doc(cfg(feature = "maths")))]
    impl<E, M, C: NanEncoding> Float<E, M, C, $repr>
    where
      (E, M, C): FloatLayout<$repr>,
    {
      float_functions!(float_methods![]);
      float_pairs!(pair_methods![]);
    }
  };
  ([$limb:ident; N], $layer:ident) => {
    impl<const N: usize> FloatCore for [$limb; N] {
      type Values<F: Spec> = Values<F, [$limb; N]>;

      #[inline(always)]
      fn word(&self, _: Token) -> u128 {
        int::unsigned::$layer::low_u128(self, 0).0
      }

      #[inline(always)]
      fn from_word(word: u128, _: Token) -> Self {
        int::unsigned::$layer::read_bytes(&word.to_le_bytes(), false, 0)
      }

      #[inline(always)]
      fn fits_bits(&self, bits: u32, _: Token) -> bool {
        int::unsigned::$layer::fits_bits(self, bits)
      }

      #[inline(always)]
      fn zero_extend(&self, bits: u32, _: Token) -> Self {
        int::unsigned::$layer::zero_extend(self, bits)
      }
    }

    impl<const N: usize> FloatRepr for [$limb; N] {}

    impl<F: Spec, const N: usize> FloatValues<[$limb; N]> for Values<F, [$limb; N]> {
      const ZERO: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::zero::<F>().to_le_bytes(), false, 0);
      const NEG_ZERO: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::neg_zero::<F>().to_le_bytes(), false, 0);
      const ONE: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::one::<F>().to_le_bytes(), false, 0);
      const NEG_ONE: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::neg_one::<F>().to_le_bytes(), false, 0);
      const MAX: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::max::<F>().to_le_bytes(), false, 0);
      const MIN_VALUE: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::min::<F>().to_le_bytes(), false, 0);
      const MIN_POSITIVE: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::min_positive::<F>().to_le_bytes(), false, 0);
      const MIN_POSITIVE_SUBNORMAL: [$limb; N] = int::unsigned::$layer::read_bytes(
        &word::min_positive_subnormal::<F>().to_le_bytes(),
        false,
        0,
      );
      const MAX_SUBNORMAL: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::max_subnormal::<F>().to_le_bytes(), false, 0);
      const EPSILON: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::epsilon::<F>().to_le_bytes(), false, 0);
      const NAN: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::nan::<F>().to_le_bytes(), false, 0);
      const INFINITY: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::infinity::<F>().to_le_bytes(), false, 0);
      const NEG_INFINITY: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::neg_infinity::<F>().to_le_bytes(), false, 0);
      float_constants!(array_constants![$limb, $layer, N]);
    }

    impl<E, M, C, const N: usize> Float<E, M, C, [$limb; N]>
    where
      (E, M, C): FloatLayout<[$limb; N]>,
    {
      /// The bits, zero above `BITS`, as a word of the `wide` family.
      #[inline(always)]
      const fn word(&self) -> u128 {
        int::unsigned::$layer::low_u128(&self.repr, 0).0
      }

      /// Wraps the bits of a value from a word of the `wide` family.
      #[inline(always)]
      const fn of_word(word: u128) -> Self {
        Self::wrap(int::unsigned::$layer::read_bytes(
          &word.to_le_bytes(),
          false,
          0,
        ))
      }

      /// Returns the bit pattern of the float in its storage, least significant limb first, with
      /// every bit at index [`BITS`](Self::BITS) or above cleared.
      #[must_use]
      #[inline]
      pub const fn to_bits(&self) -> [$limb; N] {
        self.repr
      }

      /// Creates a float from its bit pattern in the storage, least significant limb first.
      ///
      /// # Panics
      ///
      /// Panics in every build if any bit at index [`BITS`](Self::BITS) or above is set in `bits`.
      #[must_use]
      #[inline]
      #[track_caller]
      pub const fn from_bits(bits: [$limb; N]) -> Self {
        if int::unsigned::$layer::fits_bits(&bits, Self::BITS) {
          Self::wrap(bits)
        } else {
          bits_out_of_range()
        }
      }

      /// Creates a float from its bit pattern in the storage, least significant limb first.
      ///
      /// # Errors
      ///
      /// Returns [`TryNewError`] if any bit at index [`BITS`](Self::BITS) or above is set in
      /// `bits`.
      #[must_use]
      #[inline]
      pub const fn try_from_bits(bits: [$limb; N]) -> Result<Self, TryNewError> {
        if int::unsigned::$layer::fits_bits(&bits, Self::BITS) {
          Ok(Self::wrap(bits))
        } else {
          Err(TryNewError::new(Self::BITS))
        }
      }

      /// Creates a float from the low [`BITS`](Self::BITS) bits of `bits`, clearing every bit at
      /// index `BITS` or above.
      #[must_use]
      #[inline]
      pub const fn wrapping_from_bits(bits: [$limb; N]) -> Self {
        Self::wrap(int::unsigned::$layer::zero_extend(&bits, Self::BITS))
      }

      /// Returns the encoding as a byte array in little-endian order: the `ceil(BITS / 8)` low
      /// bytes, with any bits above [`BITS`](Self::BITS) in the most significant byte cleared.
      #[must_use]
      #[inline]
      pub const fn to_le_bytes<const L: usize>(&self) -> [u8; L]
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      {
        let mut bytes = [0u8; L];
        int::unsigned::$layer::write_bytes(&self.repr, &mut bytes, false);
        bytes
      }

      /// Returns the encoding as a byte array in big-endian order: the bytes of
      /// [`to_le_bytes`](Self::to_le_bytes) in reverse order.
      #[must_use]
      #[inline]
      pub const fn to_be_bytes<const L: usize>(&self) -> [u8; L]
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      {
        let mut bytes = [0u8; L];
        int::unsigned::$layer::write_bytes(&self.repr, &mut bytes, true);
        bytes
      }

      /// Returns the encoding as a byte array in the byte order of the target:
      /// [`to_be_bytes`](Self::to_be_bytes) on a big-endian target and
      /// [`to_le_bytes`](Self::to_le_bytes) on a little-endian one.
      #[must_use]
      #[inline]
      pub const fn to_ne_bytes<const L: usize>(&self) -> [u8; L]
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      {
        let mut bytes = [0u8; L];
        int::unsigned::$layer::write_bytes(&self.repr, &mut bytes, cfg!(target_endian = "big"));
        bytes
      }

      /// Creates a float from its little-endian bytes, or returns `None` if a bit above
      /// [`BITS`](Self::BITS) is set in the most significant byte.
      #[must_use]
      #[inline]
      pub const fn checked_from_le_bytes<const L: usize>(bytes: [u8; L]) -> Option<Self>
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      {
        match int::unsigned::$layer::checked_read_bytes(&bytes, false, Self::BITS) {
          Some(repr) => Some(Self::wrap(repr)),
          None => None,
        }
      }

      /// Creates a float from its big-endian bytes, or returns `None` if a bit above
      /// [`BITS`](Self::BITS) is set in the most significant byte.
      #[must_use]
      #[inline]
      pub const fn checked_from_be_bytes<const L: usize>(bytes: [u8; L]) -> Option<Self>
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      {
        match int::unsigned::$layer::checked_read_bytes(&bytes, true, Self::BITS) {
          Some(repr) => Some(Self::wrap(repr)),
          None => None,
        }
      }

      /// Creates a float from its bytes in the byte order of the target, or returns `None` if a
      /// bit above [`BITS`](Self::BITS) is set in the most significant byte.
      #[must_use]
      #[inline]
      pub const fn checked_from_ne_bytes<const L: usize>(bytes: [u8; L]) -> Option<Self>
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      {
        match int::unsigned::$layer::checked_read_bytes(
          &bytes,
          cfg!(target_endian = "big"),
          Self::BITS,
        ) {
          Some(repr) => Some(Self::wrap(repr)),
          None => None,
        }
      }

      /// Creates a float from its little-endian bytes, for formats whose width is a whole number
      /// of bytes.
      #[must_use]
      #[inline]
      pub const fn from_le_bytes<const L: usize>(bytes: [u8; L]) -> Self
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
        <(E, M, C) as BinaryFormat>::Bits: WholeBytes,
      {
        Self::wrap(int::unsigned::$layer::wrapping_read_bytes(
          &bytes,
          false,
          Self::BITS,
        ))
      }

      /// Creates a float from its big-endian bytes, for formats whose width is a whole number of
      /// bytes.
      #[must_use]
      #[inline]
      pub const fn from_be_bytes<const L: usize>(bytes: [u8; L]) -> Self
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
        <(E, M, C) as BinaryFormat>::Bits: WholeBytes,
      {
        Self::wrap(int::unsigned::$layer::wrapping_read_bytes(
          &bytes,
          true,
          Self::BITS,
        ))
      }

      /// Creates a float from its bytes in the byte order of the target, for formats whose width
      /// is a whole number of bytes.
      #[must_use]
      #[inline]
      pub const fn from_ne_bytes<const L: usize>(bytes: [u8; L]) -> Self
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
        <(E, M, C) as BinaryFormat>::Bits: WholeBytes,
      {
        Self::wrap(int::unsigned::$layer::wrapping_read_bytes(
          &bytes,
          cfg!(target_endian = "big"),
          Self::BITS,
        ))
      }

      float_classification_methods!();
      float_sign_methods!();
      float_order_methods!();
      float_convert_methods!();
      float_integral_methods!();
      float_neighbor_methods!();
      float_parse_methods!();
      float_status_methods!();
    }

    impl<E, M, C: NanEncoding, const N: usize> Float<E, M, C, [$limb; N]>
    where
      (E, M, C): FloatLayout<[$limb; N]>,
    {
      float_arithmetic_methods!();
      float_arithmetic_status_methods!();
    }

    #[cfg(feature = "maths")]
    #[cfg_attr(docsrs, doc(cfg(feature = "maths")))]
    impl<E, M, C: NanEncoding, const N: usize> Float<E, M, C, [$limb; N]>
    where
      (E, M, C): FloatLayout<[$limb; N]>,
    {
      float_functions!(float_methods![]);
      float_pairs!(pair_methods![]);
    }
  };
}

float_storage!(u8);
float_storage!(u16);
float_storage!(u32);
float_storage!(u64);
float_storage!(u128);
float_storage!([u8; N], b8);
float_storage!([u16; N], b16);
float_storage!([u32; N], b32);
float_storage!([u64; N], b64);
float_storage!([u128; N], b128);
