//! The encodings, the nine standard binary formats and the layout traits
//! of [`Float`](super::Float).

use typenum::{
  U1, U2, U3, U4, U5, U6, U7, U8, U10, U11, U15, U16, U23, U52, U64, U80, U112, U128, Unsigned,
};

use crate::{BitWidth, FitsBits};

mod sealed {
  use core::marker::PhantomData;

  use super::super::constants::{declare_constants, float_constants};
  use crate::layout::Token;

  /// The four kinds of encoding, which the kernels match on.
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum Encoding {
    /// [`Ieee`](super::Ieee).
    Ieee,
    /// [`X87`](super::X87).
    X87,
    /// [`NanOnly`](super::NanOnly).
    NanOnly,
    /// [`FiniteOnly`](super::FiniteOnly).
    FiniteOnly,
  }

  /// Seals [`FloatEncoding`](super::FloatEncoding) and gives each marker its kind.
  pub trait EncodingKind {
    /// The kind of the encoding.
    const KIND: Encoding;
  }

  /// Seals [`BinaryFormat`](super::BinaryFormat) and carries the constants of a format that the
  /// kernels read. A `const fn` generic over `F: Spec` reads them, so every kernel is
  /// monomorphized per format.
  pub trait Spec {
    /// The width of the encoding, `1 + EXPONENT_BITS + SIGNIFICAND_BITS`.
    const BITS: u32;
    /// The bits of the biased exponent.
    const EXPONENT_BITS: u32;
    /// The significand bits that the encoding stores: the trailing significand field, and for
    /// `X87` also its explicit integer bit.
    const SIGNIFICAND_BITS: u32;
    /// The precision `p`, the leading bit included.
    const PRECISION: u32;
    /// The exponent bias, `2^(EXPONENT_BITS - 1) - 1`.
    const BIAS: i32;
    /// The exponent of the smallest normal value, `1 - BIAS`.
    const EMIN: i32;
    /// The exponent of the largest finite value.
    const EMAX: i32;
    /// The kind of the encoding.
    const ENCODING: Encoding;
    /// The index of the quiet bit of a NaN: the top bit of the trailing significand, and bit 62
    /// for `X87`. Read only for an encoding that has NaNs.
    const QUIET_BIT: u32;
    /// `floor((PRECISION - 1) * log10(2))`, std's `DIGITS`.
    const DIGITS: u32;
    /// The smallest `x` for which `10^x` is at least the smallest normal value, std's
    /// `MIN_10_EXP`.
    const MIN_10_EXP: i32;
    /// The largest `x` for which `10^x` is at most the largest finite value, std's `MAX_10_EXP`.
    const MAX_10_EXP: i32;
    /// The bits of the `f32` of every encoding of a format of at most 8 bits, by the encoding;
    /// empty for a wider one.
    // 256 entries take a few thousand calls of constant evaluation, far below the length at which
    // rustc's `long_running_const_eval` warns, in this crate and in those that depend on it.
    const DECODE: &'static [u32];
    /// The shortest decimals of a format of at most 8 bits, by the bits below the sign; empty for a
    /// wider one.
    const SHORTEST: &'static [super::super::text::Entry];
  }

  /// Seals [`FloatRepr`](super::FloatRepr): the storages of `Float`.
  pub trait FloatCore: Copy {
    /// The value constants of the format `F` in this storage.
    type Values<F: Spec>: FloatValues<Self>;

    /// The bits, zero above the format's, as a `u128`: the low 128 bits of the storage.
    fn word(&self, token: Token) -> u128;

    /// The storage of `word`, which holds the bits of a value of the format.
    fn from_word(word: u128, token: Token) -> Self;

    /// Returns `true` if every bit at index `bits` or above is zero.
    fn fits_bits(&self, bits: u32, token: Token) -> bool;

    /// The storage with every bit at index `bits` and above cleared.
    fn zero_extend(&self, bits: u32, token: Token) -> Self;
  }

  /// The value constants of a format in the storage `R`, which each storage computes with its
  /// own `const fn`s. A generic constant cannot call a trait method, but it can read the
  /// constants of an associated type.
  pub trait FloatValues<R> {
    /// Positive zero, `+0`.
    const ZERO: R;
    /// Negative zero, `-0`.
    const NEG_ZERO: R;
    /// Positive one, `+1`.
    const ONE: R;
    /// Negative one, `-1`.
    const NEG_ONE: R;
    /// The largest finite value.
    const MAX: R;
    /// The smallest finite value, `-MAX`.
    const MIN_VALUE: R;
    /// The smallest positive normal value.
    const MIN_POSITIVE: R;
    /// The smallest positive value, a subnormal.
    const MIN_POSITIVE_SUBNORMAL: R;
    /// The largest subnormal value.
    const MAX_SUBNORMAL: R;
    /// Machine epsilon, `2^(1 - PRECISION)`.
    const EPSILON: R;
    /// The default quiet NaN. Read only for an encoding that has NaNs.
    const NAN: R;
    /// Positive infinity. Read only for an encoding that has infinities.
    const INFINITY: R;
    /// Negative infinity. Read only for an encoding that has infinities.
    const NEG_INFINITY: R;
    float_constants!(declare_constants![R]);
  }

  /// Seals [`FloatLayout`](super::FloatLayout).
  pub trait LayoutOf<Repr> {}

  /// Carries the value constants of the format `F` in the storage `R`, as its impls of
  /// [`FloatValues`].
  pub struct Values<F, R>(PhantomData<(F, R)>);
}

pub(super) use sealed::{Encoding, FloatCore, FloatValues, Spec, Values};

/// The IEEE 754 binary interchange encoding: an implicit leading bit, infinities at the top
/// exponent with a zero fraction, and NaNs at the top exponent with a nonzero fraction, quiet when
/// the top fraction bit is set.
///
/// Used by [`f16`](crate::aliases::f16), [`bf16`](crate::bf16), [`f128`](crate::aliases::f128) and
/// [`f8e5m2`](crate::f8e5m2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ieee;

impl sealed::EncodingKind for Ieee {
  const KIND: Encoding = Encoding::Ieee;
}

/// The x87 double-extended encoding, with an explicit integer bit `J` at the top of the
/// significand field (bit 63 of [`f80`](crate::f80)) and the trailing fraction `F` in the bits
/// below it.
///
/// The top exponent with `J = 1` and `F = 0` holds the infinities; with `J = 1` and `F != 0`, the
/// NaNs, quiet when bit 62 is set. A zero exponent with `J = 1` is a pseudo-denormal, which reads
/// as the normal value `1.F * 2^-16382` and is not canonical. Any nonzero exponent with `J = 0` is
/// an unsupported encoding — an unnormal, a pseudo-infinity or a pseudo-NaN — which behaves as a
/// signaling NaN and is not canonical.
///
/// Used by [`f80`](crate::f80).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct X87;

impl sealed::EncodingKind for X87 {
  const KIND: Encoding = Encoding::X87;
}

/// An encoding with an implicit leading bit, no infinity, and a single quiet NaN per sign whose
/// exponent and fraction bits are all ones (with no payload).
///
/// Every other encoding at the top exponent represents a finite normal number, extending the
/// exponent range by one over [`Ieee`].
///
/// Used by [`f8e4m3`](crate::f8e4m3).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NanOnly;

impl sealed::EncodingKind for NanOnly {
  const KIND: Encoding = Encoding::NanOnly;
}

/// An encoding with an implicit leading bit, no infinity and no NaN: every bit pattern represents a
/// finite number, including both signed zeros and the top exponent.
///
/// Used by [`f6e2m3`](crate::f6e2m3), [`f6e3m2`](crate::f6e3m2) and [`f4e2m1`](crate::f4e2m1).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FiniteOnly;

impl sealed::EncodingKind for FiniteOnly {
  const KIND: Encoding = Encoding::FiniteOnly;
}

/// A marker for the encoding of a [`Float`](super::Float): [`Ieee`], [`X87`], [`NanOnly`] or
/// [`FiniteOnly`].
///
/// This trait is sealed and cannot be implemented outside this crate.
pub trait FloatEncoding: sealed::EncodingKind {}

impl FloatEncoding for Ieee {}
impl FloatEncoding for X87 {}
impl FloatEncoding for NanOnly {}
impl FloatEncoding for FiniteOnly {}

/// An encoding of [`Float`](super::Float) that has NaNs: [`Ieee`], [`X87`] and [`NanOnly`].
///
/// Bounds [`Float::NAN`](super::Float::NAN), the mathematical constants and operations that can
/// produce NaN, such as the arithmetic.
///
/// This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`{Self}` has no NaN",
  label = "the encoding has no NaN",
  note = "`Ieee`, `X87` and `NanOnly` have NaNs; `FiniteOnly` has none"
)]
pub trait NanEncoding: FloatEncoding {}

impl NanEncoding for Ieee {}
impl NanEncoding for X87 {}
impl NanEncoding for NanOnly {}

/// An encoding of [`Float`](super::Float) that has infinities: [`Ieee`] and [`X87`].
///
/// Bounds [`Float::INFINITY`](super::Float::INFINITY) and
/// [`Float::NEG_INFINITY`](super::Float::NEG_INFINITY).
///
/// This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`{Self}` has no infinity",
  label = "the encoding has no infinity",
  note = "`Ieee` and `X87` have infinities; `NanOnly` and `FiniteOnly` have none"
)]
pub trait InfinityEncoding: NanEncoding {}

impl InfinityEncoding for Ieee {}
impl InfinityEncoding for X87 {}

/// One of the nine standard binary floating-point formats of [`Float`](super::Float), named as the
/// triple `(Exponent, Significand, Encoding)`.
///
/// Implemented for `(U5, U10, Ieee)` ([`f16`](crate::aliases::f16)), `(U8, U7, Ieee)`
/// ([`bf16`](crate::bf16)), `(U15, U112, Ieee)` ([`f128`](crate::aliases::f128)),
/// `(U15, U64, X87)` ([`f80`](crate::f80)), `(U4, U3, NanOnly)` ([`f8e4m3`](crate::f8e4m3)),
/// `(U5, U2, Ieee)` ([`f8e5m2`](crate::f8e5m2)), `(U2, U3, FiniteOnly)`
/// ([`f6e2m3`](crate::f6e2m3)), `(U3, U2, FiniteOnly)` ([`f6e3m2`](crate::f6e3m2)) and
/// `(U2, U1, FiniteOnly)` ([`f4e2m1`](crate::f4e2m1)).
///
/// The single bound `(E, M, C): BinaryFormat` satisfies [`FloatLayout`] for the default storage
/// and reaches every generic constant of `Float<E, M, C>` but `NAN`, the mathematical constants,
/// `INFINITY` and `NEG_INFINITY`, which also need `C: NanEncoding` or `C: InfinityEncoding`.
///
/// This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`{Self}` is not a binary format of `Float`",
  label = "not one of the nine standard formats",
  note = "the formats are `(U5, U10, Ieee)`, `(U8, U7, Ieee)`, `(U15, U112, Ieee)`, `(U15, U64, X87)`, `(U4, U3, NanOnly)`, `(U5, U2, Ieee)`, `(U2, U3, FiniteOnly)`, `(U3, U2, FiniteOnly)` and `(U2, U1, FiniteOnly)`, the aliases `f16`, `bf16`, `f128`, `f80`, `f8e4m3`, `f8e5m2`, `f6e2m3`, `f6e3m2` and `f4e2m1`"
)]
pub trait BinaryFormat: sealed::Spec {
  /// The width of the encoding, `1 + Exponent + Significand`.
  type Bits: BitWidth + FitsBits<Self::Repr>;
  /// The default storage: the smallest unsigned native integer that holds `Bits` bits,
  /// `<Bits as BitWidth>::Unsigned`.
  type Repr: FloatRepr;
}

/// A storage type that holds the bits of a [`Float`](super::Float): an unsigned native integer
/// (`u8`, `u16`, `u32`, `u64` or `u128`) or an array of unsigned limbs (`[u8; N]`, `[u16; N]`,
/// `[u32; N]`, `[u64; N]` or `[u128; N]`).
///
/// Signed integers and heap storages do not implement this trait.
///
/// This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`{Self}` is not a storage of `Float`",
  note = "`Float` stores its bits in an unsigned native integer, `u8` to `u128`, or an array `[u8; N]` to `[u128; N]`"
)]
pub trait FloatRepr: sealed::FloatCore {}

/// Relates a [`BinaryFormat`] to a [`FloatRepr`] that has at least
/// [`Bits`](BinaryFormat::Bits) bits to store it.
///
/// Implemented by one blanket implementation whenever `F: BinaryFormat`, `R: FloatRepr` and
/// `F::Bits: FitsBits<R>`.
///
/// This trait is sealed and cannot be implemented outside this crate.
pub trait FloatLayout<Repr>: BinaryFormat + sealed::LayoutOf<Repr> {}

impl<F, R> sealed::LayoutOf<R> for F
where
  F: BinaryFormat,
  R: FloatRepr,
  F::Bits: FitsBits<R>,
{
}

impl<F, R> FloatLayout<R> for F
where
  F: BinaryFormat,
  R: FloatRepr,
  F::Bits: FitsBits<R>,
{
}

macro_rules! spec {
  ($(($e:ty, $m:ty, $c:ty): $digits:expr, $min_10:expr, $max_10:expr, $entries:tt;)+) => {$(
    impl Spec for ($e, $m, $c) {
      const BITS: u32 = 1 + <$e as Unsigned>::U32 + <$m as Unsigned>::U32;
      const EXPONENT_BITS: u32 = <$e as Unsigned>::U32;
      const SIGNIFICAND_BITS: u32 = <$m as Unsigned>::U32;
      const ENCODING: Encoding = <$c as sealed::EncodingKind>::KIND;
      const PRECISION: u32 = match Self::ENCODING {
        Encoding::X87 => <$m as Unsigned>::U32,
        Encoding::Ieee | Encoding::NanOnly | Encoding::FiniteOnly => <$m as Unsigned>::U32 + 1,
      };
      const BIAS: i32 = (1 << (<$e as Unsigned>::U32 - 1)) - 1;
      const EMIN: i32 = 1 - Self::BIAS;
      const EMAX: i32 = match Self::ENCODING {
        Encoding::Ieee | Encoding::X87 => Self::BIAS,
        Encoding::NanOnly | Encoding::FiniteOnly => Self::BIAS + 1,
      };
      const QUIET_BIT: u32 = match Self::ENCODING {
        Encoding::X87 => <$m as Unsigned>::U32 - 2,
        Encoding::Ieee | Encoding::NanOnly | Encoding::FiniteOnly => <$m as Unsigned>::U32 - 1,
      };
      const DIGITS: u32 = $digits;
      const MIN_10_EXP: i32 = $min_10;
      const MAX_10_EXP: i32 = $max_10;
      const DECODE: &'static [u32] = &super::round::decode_table::<Self, $entries>();
      const SHORTEST: &'static [super::text::Entry] =
        &super::text::shortest_table::<Self, { $entries / 2 }>();
    }
  )+};
}

spec! {
  (U5, U10, Ieee): 3, -4, 4, 0;
  (U8, U7, Ieee): 2, -37, 38, 0;
  (U15, U112, Ieee): 33, -4931, 4932, 0;
  (U15, U64, X87): 18, -4931, 4932, 0;
  (U4, U3, NanOnly): 0, -1, 2, 256;
  (U5, U2, Ieee): 0, -4, 4, 256;
  (U2, U3, FiniteOnly): 0, 0, 0, 64;
  (U3, U2, FiniteOnly): 0, 0, 1, 64;
  (U2, U1, FiniteOnly): 0, 0, 0, 16;
  (U8, U23, Ieee): 6, -37, 38, 0;
  (U11, U52, Ieee): 15, -307, 308, 0;
}

/// Format descriptor of IEEE 754 binary32 (`f32`) for the float kernels.
pub(crate) type Binary32 = (U8, U23, Ieee);

/// Format descriptor of IEEE 754 binary64 (`f64`) for the float kernels.
pub(crate) type Binary64 = (U11, U52, Ieee);

/// Format descriptor of IEEE 754 binary128 (`f128`) for the float kernels.
pub(crate) type Binary128 = (U15, U112, Ieee);

#[cfg(test)]
spec! {
  (U3, U4, X87): 0, 0, 1, 0;
}

macro_rules! formats {
  ($(($e:ty, $m:ty, $c:ty) => $bits:ty, $repr:ty;)+) => {$(
    impl BinaryFormat for ($e, $m, $c) {
      type Bits = $bits;
      type Repr = $repr;
    }

    // Where `Bits` fills a storage, `unsafe` code takes every bit of it for a bit of the encoding.
    const _: () = assert!(<$bits as Unsigned>::U32 == <($e, $m, $c) as Spec>::BITS);
  )+};
}

formats! {
  (U5, U10, Ieee) => U16, u16;
  (U8, U7, Ieee) => U16, u16;
  (U15, U112, Ieee) => U128, u128;
  (U15, U64, X87) => U80, u128;
  (U4, U3, NanOnly) => U8, u8;
  (U5, U2, Ieee) => U8, u8;
  (U2, U3, FiniteOnly) => U6, u8;
  (U3, U2, FiniteOnly) => U6, u8;
  (U2, U1, FiniteOnly) => U4, u8;
}
