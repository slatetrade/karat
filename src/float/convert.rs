//! The generic conversions of the floats: [`FloatSource`], what converts into one;
//! [`FloatWidenFrom`], the lossless conversions between formats, with `From`; and [`IntFromFloat`],
//! the integers that a float converts into. Every conversion into a float takes its source apart
//! whole and rounds it once, in `round`.

use core::num::FpCategory;

use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

pub(crate) use sealed::Source;
use sealed::Target;

pub(crate) use super::round::Unpacked;
use super::{
  Float,
  format::{
    Binary32, Binary64, Binary128, BinaryFormat, Encoding, FiniteOnly, FloatLayout, FloatRepr,
    Ieee, NanOnly, Spec, X87,
  },
  round::{self, Outcome},
  traits::BinaryFloat,
  word,
};
use crate::{FromFloatError, RoundingMode, aliases::f128, int::float::Leading, layout::Token};

mod sealed {
  use super::Unpacked;
  use crate::layout::Token;

  /// What a conversion into a float reads of its source.
  pub trait Source {
    /// The value taken apart, whole.
    fn unpacked(&self, token: Token) -> Unpacked;
  }

  /// What a conversion of a float into an integer builds.
  pub trait Target: Sized {
    /// The value of `source` truncated toward zero, or `None` if it is a NaN or an infinity, or
    /// outside the range of `Self`.
    fn truncated(source: Unpacked, token: Token) -> Option<Self>;

    /// The value of `source` truncated toward zero, or the bound of the range of `Self` that it
    /// passes, as an infinity passes the bound of its sign, or zero if it is a NaN.
    fn saturated(source: Unpacked, token: Token) -> Self;
  }
}

/// A value that converts into a float: what `round_from`, `saturating_from`, `checked_from` and
/// `exact_from` of [`BinaryFloat`] take.
///
/// The sources are every [`Float`] in every storage, `f32`, `f64`, [`Uint`](crate::Uint),
/// [`Int`](crate::Int), [`NonZeroUint`](crate::NonZeroUint) and [`NonZeroInt`](crate::NonZeroInt)
/// in every storage, the unsigned native integers `u8` to `u128` and `usize`, the signed native
/// integers `i8` to `i128` and `isize`, their [`core::num::NonZero`], and a reference `&S` to a
/// source `S`, through any number of references. A source gives its whole value, so a conversion
/// rounds once, whatever the two types are.
///
/// ```
/// use karat::{BinaryFloat, FloatSource, RoundingMode, f8e5m2};
///
/// /// The values in the format `T`, those beyond its range as its limits.
/// fn quantize<S: FloatSource, T: BinaryFloat>(values: impl IntoIterator<Item = S>) -> Vec<T> {
///   values
///     .into_iter()
///     .map(|value| T::saturating_from(value, RoundingMode::HalfEven))
///     .collect()
/// }
///
/// let small: Vec<f8e5m2> = quantize([1.0f32, 0.3, 1e9]);
/// assert_eq!(small.iter().map(|x| x.to_bits()).collect::<Vec<_>>(), [0x3c, 0x35, 0x7b]);
/// ```
///
/// This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`{Self}` does not convert into a float",
  label = "not a source of a float conversion",
  note = "the sources are every `Float`, `f32`, `f64`, `Uint`, `Int`, `NonZeroUint`, `NonZeroInt`, the native integers and their `NonZero`, and references to them"
)]
pub trait FloatSource: Source {}

impl<S: FloatSource> Source for &S {
  #[inline]
  fn unpacked(&self, token: Token) -> Unpacked {
    S::unpacked(self, token)
  }
}

impl<S: FloatSource> FloatSource for &S {}

impl<E, M, C, R> Source for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  #[inline]
  fn unpacked(&self, _: Token) -> Unpacked {
    round::unpack::<(E, M, C)>(self.repr.word(Token::new()))
  }
}

impl<E, M, C, R> FloatSource for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
}

impl Source for f32 {
  #[inline]
  fn unpacked(&self, _: Token) -> Unpacked {
    round::of_f32(*self)
  }
}

impl FloatSource for f32 {}

impl Source for f64 {
  #[inline]
  fn unpacked(&self, _: Token) -> Unpacked {
    round::of_f64(*self)
  }
}

impl FloatSource for f64 {}

/// The integer of `magnitude` with the sign `negative`, taken apart. A zero is positive.
pub(crate) const fn of_integer(negative: bool, magnitude: u128) -> Unpacked {
  let zero = magnitude == 0;
  Unpacked {
    category: if zero {
      FpCategory::Zero
    } else {
      FpCategory::Normal
    },
    negative: negative && !zero,
    exponent: 0,
    significand: magnitude,
    sticky: false,
  }
}

/// An integer taken apart, from its leading bits.
pub(crate) const fn of_leading(leading: Leading) -> Unpacked {
  // An integer of more bits than this overflows every format, whatever its exponent.
  const MOST: u32 = 1 << 20;
  let exponent = if leading.exponent < MOST {
    leading.exponent
  } else {
    MOST
  };
  Unpacked {
    exponent: exponent as i32,
    sticky: leading.sticky,
    ..of_integer(leading.negative, leading.significand)
  }
}

/// The `f128` nearest to the integer of `leading`, ties to even.
pub(crate) const fn f128_of(leading: Leading) -> f128 {
  Float::wrap(round::convert::<Binary128>(of_leading(leading), RoundingMode::HalfEven).bits)
}

/// Whether the format `T` holds every integer of `bits` bits, in two's complement if `signed`: the
/// largest one has every bit set, and the smallest is a power of two.
pub(crate) const fn holds_integers<T: BinaryFormat>(bits: u32, signed: bool) -> bool {
  let ones = if signed { bits - 1 } else { bits };
  holds_value::<T>(of_integer(false, (1 << ones) - 1))
    && (!signed || holds_value::<T>(of_integer(true, 1 << ones)))
}

/// Makes the native integers of each sign sources: an integer is its magnitude at the exponent
/// zero.
macro_rules! integer_sources {
  (unsigned $($native:ident)+) => {$(
    impl Source for $native {
      #[inline]
      fn unpacked(&self, _: Token) -> Unpacked {
        of_integer(false, *self as u128)
      }
    }

    impl FloatSource for $native {}
  )+};
  (signed $($native:ident)+) => {$(
    impl Source for $native {
      #[inline]
      fn unpacked(&self, _: Token) -> Unpacked {
        of_integer(*self < 0, self.unsigned_abs() as u128)
      }
    }

    impl FloatSource for $native {}
  )+};
}

integer_sources!(unsigned u8 u16 u32 u64 u128 usize);
integer_sources!(signed i8 i16 i32 i64 i128 isize);

impl<E, M, C, R> Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// Converts `source`, rounded once with `mode`.
  ///
  /// See [Conversions](Float#conversions) for the results on overflow, infinities and NaNs. It is
  /// generic, so it is not `const`: in a constant, `round_from_f128(x.to_f128(), mode)` converts
  /// any `Float`.
  #[must_use]
  #[inline]
  pub fn round_from<S: FloatSource>(source: S, mode: RoundingMode) -> Self {
    <Self as BinaryFloat>::round_from(source, mode)
  }

  /// Converts `source`, rounded with `mode`, or the limit of the finite range that it passes:
  /// `MAX` above it and `MIN` below it, in every mode.
  ///
  /// It never returns an infinity. A NaN stays a NaN, and gives `+0` where the format has none.
  #[must_use]
  #[inline]
  pub fn saturating_from<S: FloatSource>(source: S, mode: RoundingMode) -> Self {
    <Self as BinaryFloat>::saturating_from(source, mode)
  }

  /// Converts `source`, rounded with `mode`, or returns `None` if the rounded value is beyond the
  /// finite range.
  ///
  /// It also returns `None` for an infinity or a NaN that the format does not have. A value that
  /// was rounded, to zero included, is `Some`.
  #[must_use]
  #[inline]
  pub fn checked_from<S: FloatSource>(source: S, mode: RoundingMode) -> Option<Self> {
    <Self as BinaryFloat>::checked_from(source, mode)
  }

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
  #[inline]
  pub fn exact_from<S: FloatSource>(source: S) -> Result<Self, FromFloatError> {
    <Self as BinaryFloat>::exact_from(source)
  }

  /// Converts the value to the nearest value of the float `T`, ties to even, as the native `cast`
  /// does, still unstable ([#159913](https://github.com/rust-lang/rust/issues/159913)).
  ///
  /// It is `T::round_from(self, RoundingMode::HalfEven)`, with its results for an overflow, an
  /// infinity and a NaN.
  #[must_use]
  #[inline]
  pub fn cast<T: BinaryFloat>(self) -> T {
    T::round_from(self, RoundingMode::HalfEven)
  }

  /// Converts the value to the float `T`, which holds every value of this format, as the compiler
  /// checks.
  ///
  /// [`FloatWidenFrom`] lists the pairs; [`cast`](Self::cast) converts any other. Between two
  /// storages of one format it copies the bits.
  #[must_use]
  #[inline]
  pub fn widen<T: FloatWidenFrom<Self>>(self) -> T {
    T::widen_from(self)
  }

  /// Converts the value, truncated toward zero, to the integer `I`, or returns `None` if it is a
  /// NaN or an infinity, or if the truncated value is outside the range of `I`, as the native
  /// `to_int_checked` does, still unstable
  /// ([#159913](https://github.com/rust-lang/rust/issues/159913)).
  #[must_use]
  #[inline]
  pub fn to_int_checked<I: IntFromFloat>(&self) -> Option<I> {
    BinaryFloat::to_int_checked(self)
  }

  /// Converts the value, truncated toward zero, to the integer `I`, or to the bound of its range
  /// that the value passes, as `as` converts `f32` and `f64`: `MAX` above the range and for
  /// positive infinity, `MIN` below it and for negative infinity, and zero for a NaN.
  #[must_use]
  #[inline]
  pub fn to_int_saturating<I: IntFromFloat>(&self) -> I {
    BinaryFloat::to_int_saturating(self)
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
  pub fn to_int_strict<I: IntFromFloat>(&self) -> I {
    BinaryFloat::to_int_strict(self)
  }
}

/// The lossless conversion into `Self` from a float `S` whose every value `Self` holds, which the
/// compiler checks.
///
/// | Source | Targets |
/// |---|---|
/// | `f16`, `bf16` | `f32`, `f64`, `f80`, `f128` |
/// | `f8e4m3`, `f8e5m2` | `f16`, `bf16`, `f32`, `f64`, `f80`, `f128` |
/// | `f6e2m3` | `f16`, `bf16`, `f8e4m3`, `f32`, `f64`, `f80`, `f128` |
/// | `f6e3m2` | `f16`, `bf16`, `f8e4m3`, `f8e5m2`, `f32`, `f64`, `f80`, `f128` |
/// | `f4e2m1` | `f16`, `bf16`, `f8e4m3`, `f8e5m2`, `f6e2m3`, `f6e3m2`, `f32`, `f64`, `f80`, `f128` |
/// | `f32` | `f64`, `f80`, `f128` |
/// | `f64` | `f80`, `f128` |
/// | `f80` | `f128` |
/// | each of the eleven | itself; for a [`Float`], from every storage into every storage |
///
/// Between two formats the value is exact, and a NaN converts quiet, with its sign and the top
/// bits of its payload (an unsupported [`X87`] encoding gives the target's default NaN). Between
/// two storages of one format the bits are copied, whatever they encode: a signaling NaN stays
/// signaling, and an unsupported [`X87`] encoding and a pseudo-denormal stay as they are.
///
/// This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`{Self}` does not hold every value of `{S}`",
  label = "some value of the source is not a value of this float",
  note = "`cast` converts to the nearest value, and `round_from`, `saturating_from`, `checked_from` and `exact_from` of the target in the other ways"
)]
pub trait FloatWidenFrom<S: BinaryFloat>: BinaryFloat {
  /// Converts `value`, which `Self` holds exactly.
  #[must_use]
  #[inline]
  fn widen_from(value: S) -> Self {
    // Exact, so no mode changes the result.
    Self::round_from(value, RoundingMode::HalfEven)
  }
}

/// Two storages of one format: the bits are copied, whatever they encode.
impl<E, M, C, R, Q> FloatWidenFrom<Float<E, M, C, R>> for Float<E, M, C, Q>
where
  (E, M, C): FloatLayout<R> + FloatLayout<Q>,
  R: FloatRepr,
  Q: FloatRepr,
{
  #[inline]
  fn widen_from(value: Float<E, M, C, R>) -> Self {
    Self::wrap(Q::from_word(value.repr.word(Token::new()), Token::new()))
  }
}

impl FloatWidenFrom<f32> for f32 {
  #[inline]
  fn widen_from(value: f32) -> Self {
    value
  }
}

impl FloatWidenFrom<f64> for f64 {
  #[inline]
  fn widen_from(value: f64) -> Self {
    value
  }
}

/// Whether the format `T` holds the value of `source`.
const fn holds_value<T: Spec>(source: Unpacked) -> bool {
  matches!(
    round::convert::<T>(source, RoundingMode::Down).outcome,
    Outcome::Exact
  )
}

/// Whether the format `T` holds every value of the format `S`: an infinity and a NaN where `S` has
/// them, at least its precision, its smallest value, which is its finest step, and its largest.
const fn holds<S: Spec, T: Spec>() -> bool {
  let infinity = match S::ENCODING {
    Encoding::Ieee | Encoding::X87 => matches!(T::ENCODING, Encoding::Ieee | Encoding::X87),
    Encoding::NanOnly | Encoding::FiniteOnly => true,
  };
  let nan = match S::ENCODING {
    Encoding::Ieee | Encoding::X87 | Encoding::NanOnly => {
      !matches!(T::ENCODING, Encoding::FiniteOnly)
    }
    Encoding::FiniteOnly => true,
  };
  infinity
    && nan
    && S::PRECISION <= T::PRECISION
    && holds_value::<T>(round::unpack::<S>(word::min_positive_subnormal::<S>()))
    && holds_value::<T>(round::unpack::<S>(word::max::<S>()))
}

/// The descriptor of a format that a row of `widens!` names.
macro_rules! spec_of {
  (f32) => {
    Binary32
  };
  (f64) => {
    Binary64
  };
  (($e:ty, $m:ty, $c:ty)) => {
    ($e, $m, $c)
  };
}

/// Implements [`FloatWidenFrom`] for each source and each target of its row, and `From` where one
/// of the two is `f32` or `f64`. A row whose target does not hold every value of its source fails
/// to compile.
macro_rules! widens {
  // Between two formats of `Float`.
  (@pair ($e:ty, $m:ty, $c:ty) ($f:ty, $n:ty, $d:ty)) => {
    impl<R, Q> FloatWidenFrom<Float<$e, $m, $c, R>> for Float<$f, $n, $d, Q>
    where
      ($e, $m, $c): FloatLayout<R>,
      ($f, $n, $d): FloatLayout<Q>,
      R: FloatRepr,
      Q: FloatRepr,
    {
    }
  };
  (@pair ($e:ty, $m:ty, $c:ty) f32) => {
    widens!(@into ($e, $m, $c) f32 to_f32);
  };
  (@pair ($e:ty, $m:ty, $c:ty) f64) => {
    widens!(@into ($e, $m, $c) f64 to_f64);
  };
  // `to_f32` reads the decoding table of a format of 8 bits or fewer.
  (@into ($e:ty, $m:ty, $c:ty) $native:ident $to:ident) => {
    impl<R> From<Float<$e, $m, $c, R>> for $native
    where
      ($e, $m, $c): FloatLayout<R>,
      R: FloatRepr,
    {
      /// Converts `value`, which the float holds, as it holds every value of the format.
      #[inline]
      fn from(value: Float<$e, $m, $c, R>) -> Self {
        BinaryFloat::$to(&value)
      }
    }

    impl<R> FloatWidenFrom<Float<$e, $m, $c, R>> for $native
    where
      ($e, $m, $c): FloatLayout<R>,
      R: FloatRepr,
    {
      #[inline]
      fn widen_from(value: Float<$e, $m, $c, R>) -> Self {
        Self::from(value)
      }
    }
  };
  // `f32` into `f64`, whose `From` is std's.
  (@pair f32 f64) => {
    impl FloatWidenFrom<f32> for f64 {}
  };
  (@pair $native:ident ($e:ty, $m:ty, $c:ty)) => {
    impl<R> From<$native> for Float<$e, $m, $c, R>
    where
      ($e, $m, $c): FloatLayout<R>,
      R: FloatRepr,
    {
      /// Converts `value`, which the format holds, as it holds every value of the native float.
      #[inline]
      fn from(value: $native) -> Self {
        Self::round_from(value, RoundingMode::HalfEven)
      }
    }

    impl<R> FloatWidenFrom<$native> for Float<$e, $m, $c, R>
    where
      ($e, $m, $c): FloatLayout<R>,
      R: FloatRepr,
    {
    }
  };
  ($($source:tt => $($target:tt),+;)+) => {$($(
    const _: () = assert!(
      holds::<spec_of!($source), spec_of!($target)>(),
      "the target does not hold every value of the source"
    );

    widens!(@pair $source $target);
  )+)+};
}

widens! {
  (U5, U10, Ieee) => f32, f64, (U15, U64, X87), (U15, U112, Ieee);
  (U8, U7, Ieee) => f32, f64, (U15, U64, X87), (U15, U112, Ieee);
  (U4, U3, NanOnly) => (U5, U10, Ieee), (U8, U7, Ieee), f32, f64, (U15, U64, X87), (U15, U112, Ieee);
  (U5, U2, Ieee) => (U5, U10, Ieee), (U8, U7, Ieee), f32, f64, (U15, U64, X87), (U15, U112, Ieee);
  (U2, U3, FiniteOnly) => (U5, U10, Ieee), (U8, U7, Ieee), (U4, U3, NanOnly), f32, f64,
    (U15, U64, X87), (U15, U112, Ieee);
  (U3, U2, FiniteOnly) => (U5, U10, Ieee), (U8, U7, Ieee), (U4, U3, NanOnly), (U5, U2, Ieee), f32,
    f64, (U15, U64, X87), (U15, U112, Ieee);
  (U2, U1, FiniteOnly) => (U5, U10, Ieee), (U8, U7, Ieee), (U4, U3, NanOnly), (U5, U2, Ieee),
    (U2, U3, FiniteOnly), (U3, U2, FiniteOnly), f32, f64, (U15, U64, X87), (U15, U112, Ieee);
  f32 => f64, (U15, U64, X87), (U15, U112, Ieee);
  f64 => (U15, U64, X87), (U15, U112, Ieee);
  (U15, U64, X87) => (U15, U112, Ieee);
}

/// An integer that a float converts into: the native integers `u8` to `u128`, `i8` to `i128`,
/// `usize` and `isize`.
///
/// This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`{Self}` is not an integer that a float converts into",
  note = "the integers are `u8` to `u128`, `i8` to `i128`, `usize` and `isize`"
)]
pub trait IntFromFloat: Target {}

/// The magnitude of `source` truncated toward zero, or `None` for a NaN, an infinity, and a
/// magnitude of more than 128 bits, which no native integer holds.
const fn truncate(source: Unpacked) -> Option<u128> {
  match source.category {
    FpCategory::Nan | FpCategory::Infinite => None,
    FpCategory::Zero => Some(0),
    FpCategory::Subnormal | FpCategory::Normal => {
      let shift = source.exponent.unsigned_abs();
      if source.exponent < 0 {
        Some(source.significand.unbounded_shr(shift))
      } else if shift <= source.significand.leading_zeros() {
        Some(source.significand << shift)
      } else {
        None
      }
    }
  }
}

/// Makes the native integers targets, by the magnitude and the bound of the range on its side.
macro_rules! integer_targets {
  ($($native:ident)+) => {$(
    impl Target for $native {
      #[inline]
      fn truncated(source: Unpacked, _: Token) -> Option<Self> {
        let magnitude = truncate(source)?;
        // The magnitude of `MIN`, zero for an unsigned integer, or of `MAX`.
        let bound = if source.negative {
          $native::MIN.abs_diff(0)
        } else {
          $native::MAX.abs_diff(0)
        };
        if magnitude > bound as u128 {
          None
        } else if source.negative {
          // The magnitude of `MIN` reads as `MIN`, and negates to it.
          Some((magnitude as $native).wrapping_neg())
        } else {
          Some(magnitude as $native)
        }
      }

      #[inline]
      fn saturated(source: Unpacked, token: Token) -> Self {
        match Self::truncated(source, token) {
          Some(integer) => integer,
          None if matches!(source.category, FpCategory::Nan) => 0,
          None if source.negative => $native::MIN,
          None => $native::MAX,
        }
      }
    }

    impl IntFromFloat for $native {}
  )+};
}

integer_targets!(u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize);

/// Implements `From` of each native integer of a row for the format of the row. A row whose format
/// does not hold every value of the integer fails to compile.
macro_rules! from_integers {
  ($(($e:ty, $m:ty, $c:ty): $($native:ident),+;)+) => {$($(
    // `MAX` has every bit of the magnitudes below it.
    const _: () = assert!(
      holds_value::<($e, $m, $c)>(of_integer(false, $native::MAX.abs_diff(0) as u128))
        && holds_value::<($e, $m, $c)>(of_integer(true, $native::MIN.abs_diff(0) as u128)),
      "the format does not hold every value of the integer"
    );

    impl<R> From<$native> for Float<$e, $m, $c, R>
    where
      ($e, $m, $c): FloatLayout<R>,
      R: FloatRepr,
    {
      /// Converts `value`, which the format holds, as it holds every value of the integer type.
      #[inline]
      fn from(value: $native) -> Self {
        Self::round_from(value, RoundingMode::HalfEven)
      }
    }
  )+)+};
}

from_integers! {
  (U5, U10, Ieee): u8, i8;
  (U8, U7, Ieee): u8, i8;
  (U15, U64, X87): u8, u16, u32, u64, i8, i16, i32, i64;
  (U15, U112, Ieee): u8, u16, u32, u64, i8, i16, i32, i64;
}

impl<E, M, C, R> From<bool> for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// Converts `false` to `+0` and `true` to `1`.
  #[inline]
  fn from(value: bool) -> Self {
    if value { Self::ONE } else { Self::ZERO }
  }
}
