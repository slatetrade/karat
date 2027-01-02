//! Binary floating-point numbers of the nine standard formats.

use core::marker::PhantomData;

pub use convert::{FloatSource, FloatWidenFrom, IntFromFloat};
pub use error::{ParseFloatError, ParseFloatErrorKind};
pub use exceptions::FloatExceptions;
pub use format::{
  BinaryFormat, FiniteOnly, FloatEncoding, FloatLayout, FloatRepr, Ieee, InfinityEncoding,
  NanEncoding, NanOnly, X87,
};
#[cfg(feature = "maths")]
pub use maths::FloatMaths;
pub use slice::FloatSlice;
pub use traits::{BinaryFloat, FloatInfinity, FloatNan};

use constants::float_constants;
use format::{FloatValues, Spec};

mod arithmetic;
mod constants;
pub(crate) mod convert;
mod digits;
mod division;
pub(crate) mod dynamic;
mod error;
mod exceptions;
mod format;
#[cfg(feature = "maths")]
mod maths;
mod parse;
pub(crate) mod power;
mod round;
#[cfg(any(feature = "arbitrary", feature = "proptest", feature = "quickcheck"))]
pub(crate) mod sample;
#[cfg(feature = "serde")]
mod serde;
mod slice;
mod storage;
pub(crate) mod text;
mod traits;
mod views;
mod word;

/// A binary floating-point number of one of the nine standard formats, stored in `Repr`.
///
/// The encoding takes `1 + Exponent + Significand` bits: one sign bit at the top, `Exponent`
/// biased exponent bits below it, and `Significand` stored significand bits at the bottom.
/// `Exponent` and `Significand` are [`typenum`] numbers. `Significand` counts the significand bits
/// stored in the encoding — the trailing significand field for encodings with an implicit leading
/// bit, and for [`X87`] also its explicit integer bit — so the precision `p` is `Significand + 1`
/// for [`Ieee`], [`NanOnly`] and [`FiniteOnly`], and `Significand` for [`X87`]. Only the nine
/// standard triples `(Exponent, Significand, Encoding)` below implement [`BinaryFormat`]; any
/// other triple is not a format and fails to compile.
///
/// # Formats
///
/// Every format has both signed zeros and gradual underflow. Its exponent bias is
/// `2^(Exponent - 1) - 1`; `emax` is the bias for [`Ieee`] and [`X87`], whose top exponent holds
/// special values, and `bias + 1` for [`NanOnly`] and [`FiniteOnly`], whose top exponent holds
/// finite numbers.
///
/// | Alias | Type | Standard | Bits | `p` | Bias | Largest finite | Smallest subnormal | Infinity | NaN |
/// |---|---|---|---|---|---|---|---|---|---|
/// | [`f16`](crate::aliases::f16) | `Float<U5, U10>` | IEEE 754 binary16 | 16 | 11 | 15 | 65504 (`0x7bff`) | `2^-24` | yes | yes |
/// | [`bf16`](crate::bf16) | `Float<U8, U7>` | bfloat16 | 16 | 8 | 127 | ~3.39e38 (`0x7f7f`) | `2^-133` | yes | yes |
/// | [`f128`](crate::aliases::f128) | `Float<U15, U112>` | IEEE 754 binary128 | 128 | 113 | 16383 | `(2 - 2^-112) * 2^16383` | `2^-16494` | yes | yes |
/// | [`f80`](crate::f80) | `Float<U15, U64, X87>` | x87 double extended | 80 | 64 | 16383 | `(2 - 2^-63) * 2^16383` | `2^-16445` | yes | yes |
/// | [`f8e4m3`](crate::f8e4m3) | `Float<U4, U3, NanOnly>` | OCP OFP8 E4M3 | 8 | 4 | 7 | 448 (`0x7e`) | `2^-9` | no | `S.1111.111` only |
/// | [`f8e5m2`](crate::f8e5m2) | `Float<U5, U2>` | OCP OFP8 E5M2 | 8 | 3 | 15 | 57344 (`0x7b`) | `2^-16` | `S.11111.00` | `S.11111.{01,10,11}` |
/// | [`f6e2m3`](crate::f6e2m3) | `Float<U2, U3, FiniteOnly>` | OCP MX FP6 E2M3 | 6 | 4 | 1 | 7.5 (`0x1f`) | 0.125 | no | no |
/// | [`f6e3m2`](crate::f6e3m2) | `Float<U3, U2, FiniteOnly>` | OCP MX FP6 E3M2 | 6 | 3 | 3 | 28 (`0x1f`) | 0.0625 | no | no |
/// | [`f4e2m1`](crate::f4e2m1) | `Float<U2, U1, FiniteOnly>` | OCP MX FP4 E2M1 | 4 | 2 | 1 | 6 (`0x7`) | 0.5 | no | no |
///
/// # Encodings
///
/// | Marker | Infinity | NaN | Leading bit | Formats |
/// |---|---|---|---|---|
/// | [`Ieee`] | top exponent, fraction 0 | top exponent, fraction != 0; quiet if its top bit is set | implicit | [`f16`](crate::aliases::f16), [`bf16`](crate::bf16), [`f128`](crate::aliases::f128), [`f8e5m2`](crate::f8e5m2) |
/// | [`X87`] | top exponent, `J = 1`, `F = 0` | top exponent, `J = 1`, `F != 0`; quiet if bit 62 is set; every unsupported encoding behaves as a signaling NaN | explicit | [`f80`](crate::f80) |
/// | [`NanOnly`] | none | exponent and fraction all ones, either sign; quiet, with a zero payload | implicit | [`f8e4m3`](crate::f8e4m3) |
/// | [`FiniteOnly`] | none | none | implicit | [`f6e2m3`](crate::f6e2m3), [`f6e3m2`](crate::f6e3m2), [`f4e2m1`](crate::f4e2m1) |
///
/// For [`X87`], `J` is the explicit integer bit (bit 63) and `F` is bits 62 to 0:
///
/// | Exponent | `J` | `F` | Class |
/// |---|---|---|---|
/// | 0 | 0 | 0 | zero |
/// | 0 | 0 | != 0 | denormal (subnormal): `0.F * 2^-16382` |
/// | 0 | 1 | any | pseudo-denormal: `1.F * 2^-16382`; normal, not canonical |
/// | 1 to 32766 | 1 | any | normal |
/// | 1 to 32766 | 0 | any | unnormal: unsupported, a signaling NaN, not canonical |
/// | 32767 | 1 | 0 | infinity |
/// | 32767 | 1 | != 0 | NaN: quiet if bit 62 is set |
/// | 32767 | 0 | any | pseudo-infinity (`F = 0`) or pseudo-NaN: unsupported, a signaling NaN, not canonical |
///
/// # Storage
///
/// `Repr` is any [`FloatRepr`] with at least `1 + Exponent + Significand` bits: an unsigned native
/// integer (`u8` to `u128`) or an array of unsigned limbs (`[u8; N]` to `[u128; N]`), least
/// significant limb first. Without `Repr`, the default is the smallest unsigned native integer
/// that holds the format's bits. The type is `#[repr(transparent)]` over `Repr`, so its size,
/// alignment and ABI are `Repr`'s, with no niche. Every bit of `Repr` at index [`BITS`](Self::BITS)
/// or above is zero.
///
/// `Float<U15, U64, X87, [u8; 10]>` is the packed 10-byte x87 layout,
/// `Float<U15, U64, X87, [u32; 3]>` the 12-byte `long double` layout of i386 System V, and
/// [`f80`](crate::f80)'s default `u128` the 16-byte layout of x86-64. C leaves the padding bits of
/// a `long double` undefined, whereas `[u32; 3]` and `u128` require the bits above bit 79 to be
/// zero, so such bits enter through `wrapping_from_bits` or the byte forms.
///
/// # Constants
///
/// Every format and storage provides the format constants:
///
/// | Constant | Meaning |
/// |---|---|
/// | [`BITS`](Self::BITS) | Total bits in the encoding, `1 + EXPONENT_BITS + SIGNIFICAND_BITS` |
/// | [`EXPONENT_BITS`](Self::EXPONENT_BITS) | Bits in the biased exponent field |
/// | [`SIGNIFICAND_BITS`](Self::SIGNIFICAND_BITS) | Stored significand bits (trailing field, plus `J` for [`X87`]) |
/// | [`EXPONENT_BIAS`](Self::EXPONENT_BIAS) | Exponent bias, `2^(EXPONENT_BITS - 1) - 1` |
/// | [`RADIX`](Self::RADIX) | Base of the representation, `2` |
/// | [`MANTISSA_DIGITS`](Self::MANTISSA_DIGITS) | Precision `p` in bits, leading bit included |
/// | [`DIGITS`](Self::DIGITS) | Approximate significant base-10 digits, `floor((p - 1) * log10(2))` |
/// | [`MIN_EXP`](Self::MIN_EXP) | One greater than the smallest normal exponent (`emin + 1`, matching std) |
/// | [`MAX_EXP`](Self::MAX_EXP) | One greater than the largest finite exponent (`emax + 1`, matching std) |
/// | [`MIN_10_EXP`](Self::MIN_10_EXP) | Smallest `x` such that `10^x` is at least the smallest normal value |
/// | [`MAX_10_EXP`](Self::MAX_10_EXP) | Largest `x` such that `10^x` is at most the largest finite value |
///
/// Every format and storage also provides the value constants [`ZERO`](Self::ZERO),
/// [`NEG_ZERO`](Self::NEG_ZERO), [`ONE`](Self::ONE), [`NEG_ONE`](Self::NEG_ONE),
/// [`MAX`](Self::MAX), [`MIN`](Self::MIN), [`MIN_POSITIVE`](Self::MIN_POSITIVE),
/// [`MIN_POSITIVE_SUBNORMAL`](Self::MIN_POSITIVE_SUBNORMAL),
/// [`MAX_SUBNORMAL`](Self::MAX_SUBNORMAL) and [`EPSILON`](Self::EPSILON). Formats whose encoding
/// implements [`NanEncoding`] ([`Ieee`], [`X87`] and [`NanOnly`]) provide [`NAN`](Self::NAN), and
/// formats whose encoding implements [`InfinityEncoding`] ([`Ieee`] and [`X87`]) provide
/// [`INFINITY`](Self::INFINITY) and [`NEG_INFINITY`](Self::NEG_INFINITY).
///
/// Formats whose encoding implements [`NanEncoding`] also have these mathematical constants, named
/// as in [`core::f64::consts`], each the value nearest to the constant: [`PI`](Self::PI),
/// [`TAU`](Self::TAU), [`E`](Self::E), [`GOLDEN_RATIO`](Self::GOLDEN_RATIO),
/// [`EULER_GAMMA`](Self::EULER_GAMMA), [`SQRT_2`](Self::SQRT_2),
/// [`FRAC_1_SQRT_2`](Self::FRAC_1_SQRT_2), [`LN_2`](Self::LN_2), [`LN_10`](Self::LN_10),
/// [`LOG2_E`](Self::LOG2_E), [`LOG2_10`](Self::LOG2_10), [`LOG10_E`](Self::LOG10_E),
/// [`LOG10_2`](Self::LOG10_2), [`FRAC_PI_2`](Self::FRAC_PI_2), [`FRAC_PI_3`](Self::FRAC_PI_3),
/// [`FRAC_PI_4`](Self::FRAC_PI_4), [`FRAC_PI_6`](Self::FRAC_PI_6), [`FRAC_PI_8`](Self::FRAC_PI_8),
/// [`FRAC_1_PI`](Self::FRAC_1_PI), [`FRAC_2_PI`](Self::FRAC_2_PI) and
/// [`FRAC_2_SQRT_PI`](Self::FRAC_2_SQRT_PI).
///
/// # Bits and bytes
///
/// Each storage provides `to_bits`, `from_bits`, `try_from_bits` and `wrapping_from_bits` as
/// `const fn`s. `from_bits` panics in every build if any bit at index [`BITS`](Self::BITS) or
/// above is set, `try_from_bits` returns [`TryNewError`](crate::TryNewError), and
/// `wrapping_from_bits` clears every bit above the format (for padded layouts such as C's
/// `long double`).
///
/// The byte forms `to_le_bytes`, `to_be_bytes`, `to_ne_bytes`, `checked_from_le_bytes`,
/// `checked_from_be_bytes` and `checked_from_ne_bytes` read and write the `ceil(BITS / 8)` low
/// bytes as an array `[u8; L]` whose length is inferred from the format (`10` bytes for
/// [`f80`](crate::f80) in every storage, `1` byte for [`f6e2m3`](crate::f6e2m3)). Formats whose
/// width is a whole number of bytes ([`WholeBytes`](crate::WholeBytes)) also provide
/// `from_le_bytes`, `from_be_bytes` and `from_ne_bytes`, which never fail.
///
/// # Views
///
/// Where the format fills its storage, every value of `Repr` is a float, and a slice of the one is
/// a slice of the other without a copy. `from_bits_slice`, `from_bits_slice_mut`, `as_bits_slice`
/// and `as_bits_slice_mut` are `const fn`s. With the `std` or the `alloc` feature, `from_bits_vec`
/// and `into_bits_vec` convert a `Vec` in place.
///
/// In their default storages these formats are [`f16`](crate::aliases::f16), [`bf16`](crate::bf16),
/// [`f128`](crate::aliases::f128), [`f8e4m3`](crate::f8e4m3) and [`f8e5m2`](crate::f8e5m2).
/// [`f80`](crate::f80) fills `[u8; 10]`, as in the packed `Float<U15, U64, X87, [u8; 10]>`. A
/// storage with bits to spare has no views, because those bits must be zero: the `u8` of
/// [`f6e2m3`](crate::f6e2m3), for example, and the default `u128` of [`f80`](crate::f80).
///
/// The bits are the integers of the target, in its byte order. A file has an order of its own:
/// read it with `from_le_bytes` or `from_be_bytes`.
///
/// ```
/// use karat::bf16;
///
/// // The weights of a model, as another library holds them.
/// let bits: Vec<u16> = vec![0x3f80, 0xbf80, 0x0000];
/// let weights: &[bf16] = bf16::from_bits_slice(&bits);
/// assert!(weights[0] == bf16::ONE && weights[1] == bf16::NEG_ONE && weights[2].is_zero());
/// ```
///
/// # Classification
///
/// Each storage provides the IEEE 754 classification methods as `const fn`s: `is_nan`,
/// `is_infinite`, `is_finite`, `is_zero`, `is_normal`, `is_subnormal`, `is_sign_positive`,
/// `is_sign_negative`, `is_signaling_nan`, `is_canonical`, `classify` (returning
/// [`core::num::FpCategory`]) and `class` (returning [`FloatClass`]).
///
/// For [`X87`], a pseudo-denormal classifies as normal and is not canonical, while unnormals,
/// pseudo-infinities and pseudo-NaNs classify as signaling NaNs and are not canonical.
///
/// # Sign
///
/// The sign bit is bit [`BITS`](Self::BITS)` - 1` of the encoding, which is the top bit of `Repr`
/// only when the format fills it: it is bit 5 of [`f6e2m3`](crate::f6e2m3) in a `u8`. Each storage
/// provides the sign methods as `const fn`s, and the unary `-` operator is implemented for `Float`
/// and `&Float`:
///
/// | Method | Result |
/// |---|---|
/// | `abs(&self)` | the bits with the sign bit cleared, for any encoding |
/// | `neg(&self)`, `-x`, `-&x` | the bits with the sign bit flipped, for any encoding |
/// | `copysign(&self, sign: &Self)` | the bits of `self` with the sign bit of `sign`, for any encodings |
/// | `signum(&self)` | [`ONE`](Self::ONE) with the sign of `self` for every number (`+0` gives `1`, `-0` gives `-1`) and for `±∞`; a NaN gives itself quieted (sign and payload kept); an unsupported [`X87`] encoding gives the default NaN |
///
/// # Order
///
/// Two orders apply to floats:
///
/// - **Value order:** compares numbers by numeric value with `-0 < +0`, and an [`X87`]
///   pseudo-denormal equal to the canonical normal of the same value (exponent 1, same fraction).
/// - **Total order (`total_cmp`):** IEEE 754 `totalOrder`. For [`Ieee`], [`NanOnly`] and
///   [`FiniteOnly`]: negative NaNs (greater magnitude bits sort lower), `-∞`, negative numbers,
///   `-0`, `+0`, positive numbers, `+∞`, positive NaNs (ascending magnitude bits); `f8e4m3`'s NaN
///   `0x7f` sorts above `MAX` (`0x7e`) and `0xff` below `MIN`. For [`X87`], on each sign side:
///   finite encodings by value with each pseudo-denormal right after its canonical normal, then
///   infinity, then every NaN-class encoding (canonical NaNs and unsupported encodings) by its 79
///   bits below the sign ascending, with the negative side mirroring the positive side below it.
///
/// An unsupported [`X87`] operand takes precedence over every other operand in `signum`,
/// `maximum`, `minimum` and `clamp` (as `self`): whatever its position and sign, they return the
/// default NaN. `max` and `min` treat it as the NaN that it is: beside a number they return the
/// number, and beside another NaN the default NaN. As a bound of `clamp`, it is a NaN and panics.
/// `abs`, `neg`, `copysign` and `total_cmp` preserve its bits.
///
/// | Item | Result |
/// |---|---|
/// | `PartialEq::eq` | `false` if either is NaN (unsupported included); `true` for `+0` and `-0`; otherwise equal values (a pseudo-denormal equals its normal) |
/// | `PartialOrd::partial_cmp` | `None` if either is NaN; `Some(Equal)` for two zeros; otherwise value order |
/// | `total_cmp(&self, other: &Self)` | IEEE 754 `totalOrder` |
/// | `max(&self, other: &Self)` | IEEE 754-2019 `maximumNumber`: one NaN (unsupported included) gives the other unchanged; two NaNs give `self` quieted, or the default NaN if either is unsupported; two numbers give the greater in value order (`-0 < +0`), or `self` when equal |
/// | `min(&self, other: &Self)` | IEEE 754-2019 `minimumNumber`, the same with the lesser |
/// | `maximum`, `minimum` | IEEE 754-2019 `maximum` and `minimum`: a NaN operand gives the first NaN quieted; two numbers as `max` and `min` |
/// | `clamp(&self, min: &Self, max: &Self)` | panics if `min` or `max` is NaN or `min > max` by IEEE comparison; otherwise a NaN `self` gives itself quieted; `max` if `self > max`, `min` if `self < min`, else `self` (`clamp(-0, +0, +0)` is `-0`) |
///
/// Like `f32` and `f64`, `Float` does not implement `Eq`, `Ord` or `Hash`.
///
/// # Rounding
///
/// An operation that can round takes a [`RoundingMode`](crate::RoundingMode), has its mode in its
/// name, as `floor` has, or rounds to nearest, ties to even. It rounds the exact result once. The
/// result has the precision of the format, or what the subnormal range leaves of it, and a value
/// that rounds to zero keeps its sign. [`RoundingMode::Up05`](crate::RoundingMode::Up05) is
/// round-to-odd in base 2: an inexact result has an odd last bit, so rounding it again, in any
/// mode, into a format that keeps at least two bits fewer at every magnitude of that format's
/// range gives what one rounding of the exact value gives.
///
/// Overflow is decided on the rounded value: 464 rounds to 448 in [`f8e4m3`](crate::f8e4m3) under
/// `HalfEven`, and 465 overflows. The result of an overflow:
///
/// | Mode | Positive | Negative |
/// |---|---|---|
/// | `HalfEven`, `HalfUp`, `HalfDown`, `Up` | `+∞` | `-∞` |
/// | `Ceiling` | `+∞` | `MIN` |
/// | `Floor` | `MAX` | `-∞` |
/// | `Down`, `Up05` | `MAX` | `MIN` |
///
/// An encoding without infinities gives in the place of `±∞`: [`NanOnly`] its NaN with the sign of
/// the infinity (`0x7f`, `0xff`), and [`FiniteOnly`] `±MAX`.
///
/// # Conversions
///
/// Each storage converts from `f32`, `f64` and [`f128`](crate::aliases::f128) in five `const fn`
/// forms:
///
/// | Form | Rounding | Overflow | `x = ±∞` | `x` a NaN, target without NaN | Returns |
/// |---|---|---|---|---|---|
/// | `from_f64` and its `f32` and `f128` forms | `HalfEven` | table above | `±∞`; without `∞`, the NaN with that sign (`NanOnly`) or `±MAX` (`FiniteOnly`) | `+0` | `Self` |
/// | `round_from_f64` and its `f32` and `f128` forms | `mode` | table above | the same, whatever the mode | `+0` | `Self` |
/// | `saturating_from_f64` and its `f32` and `f128` forms | `mode` | `±MAX` | `±MAX`, also where the target has infinities | `+0` | `Self` |
/// | `checked_from_f64` and its `f32` and `f128` forms | `mode` | `None` | `Some(±∞)`; without `∞`, `None` | `None` | `Option<Self>` |
/// | `exact_from_f64` and its `f32` and `f128` forms | none | `Err(PosOverflow)` / `Err(NegOverflow)` | `Ok(±∞)`; without `∞`, `Err(Infinite)` | `Err(Nan)` | `Result<Self, FromFloatError>` |
///
/// A NaN source into a target with NaNs gives the target's quiet NaN with the source's sign and
/// the top bits of its payload aligned below the quiet bit (cut or extended with zeros at the low
/// end; [`NanOnly`] has no payload as a source or target). An unsupported [`X87`] source gives the
/// target's default NaN. A zero converts with its sign in every form.
///
/// Each storage also provides `to_f32`, `round_to_f32`, `to_f64`, `round_to_f64` and `to_f128`.
/// `to_f128` is exact for every format, so `T::round_from_f128(x.to_f128(), mode)` converts `x`
/// into any format `T` with one rounding, also in a constant. Two conversions in a row can round
/// twice, as through `f32`; [`f128`](crate::aliases::f128) holds every value, so a conversion
/// through it rounds once.
///
/// `T::round_from(x, mode)` converts any [`FloatSource`] into the float `T`: a [`Float`] of any
/// format and storage, `f32`, `f64`, a [`Decimal`](crate::Decimal) or a [`Scaled`](crate::Scaled),
/// a [`Uint`](crate::Uint), an [`Int`](crate::Int) or a non-zero integer of any width and storage,
/// a native integer or its [`core::num::NonZero`], or a reference to one of them. It rounds the
/// exact value of `x` once, whatever the two types are. `saturating_from`, `checked_from` and
/// `exact_from` are the other forms of the table above, and `x.cast::<T>()` rounds to nearest,
/// ties to even. These functions are generic, so they are not `const`; in a constant, convert a
/// float, or an integer whose value `f128` holds, through `f128`. A wider integer (more than 113
/// significant bits) and a decimal can round twice that way: `2^113 + 1` into
/// [`bf16`](crate::bf16) with [`RoundingMode::Up`](crate::RoundingMode::Up) gives `0x7800` instead
/// of `0x7801`, and `65520 - 10^-30` into `f16` an infinity instead of 65504. In a constant,
/// convert their digits with `round_from_str` or `exact_from_str`, which are `const`. A decimal
/// reads a float back by its exact value or by its shortest text, with
/// [`round_from_float`](crate::Decimal::round_from_float) and
/// [`shortest_from_float`](crate::Decimal::shortest_from_float).
///
/// `x.widen::<T>()` converts into a format that holds every value of the format of `x`, which the
/// compiler checks; [`FloatWidenFrom`] lists the pairs. Between two storages of one format, such
/// as [`f80`](crate::f80) and its packed layout, it copies the bits, those of a signaling NaN and
/// of an unsupported [`X87`] encoding included.
///
/// `x.to_int_checked::<I>()`, `to_int_saturating` and `to_int_strict` truncate toward zero into a
/// native integer, a [`Uint`](crate::Uint) or an [`Int`](crate::Int), as the native methods of
/// these names do for `f32` and `f64`, still unstable
/// ([#159913](https://github.com/rust-lang/rust/issues/159913)).
///
/// `From` exists where every value converts exactly, in every storage of the `Float`:
///
/// | Into | From |
/// |---|---|
/// | `f32`, `f64` | the seven formats of 16 bits or fewer |
/// | [`f80`](crate::f80), [`f128`](crate::aliases::f128) | `f32`, `f64`, `u8` to `u64`, `i8` to `i64` |
/// | [`f16`](crate::aliases::f16), [`bf16`](crate::bf16) | `u8`, `i8` |
/// | every `Float` | `bool`: `true` is `1`, `false` is `+0` |
/// | every `Float` | a `Uint` and an `Int` of a width whose every value the format holds |
///
/// | | `f16` | `bf16` | `f128` | `f80` | `f8e4m3` | `f8e5m2` | `f6e2m3` | `f6e3m2` | `f4e2m1` |
/// |---|---|---|---|---|---|---|---|---|---|
/// | the most bits of a `Uint` | 11 | 8 | 113 | 64 | 4 | 3 | 3 | 3 | 2 |
/// | the most bits of an `Int` | 12 | 9 | 114 | 65 | 5 | 4 | 3 | 4 | 3 |
///
/// Between two formats of `Float`, `widen` is the lossless conversion.
///
/// # Arithmetic
///
/// Formats whose encoding has NaNs, [`Ieee`], [`X87`] and [`NanOnly`], have arithmetic.
/// [`FiniteOnly`] has none, because an invalid operation has no result there. `add_round`,
/// `sub_round`, `mul_round`, `div_round` and `sqrt_round`, `const fn`s of every storage, round the
/// exact result once in a [`RoundingMode`](crate::RoundingMode), as [Rounding](#rounding)
/// describes. The operators `+`, `-`, `*`, `/` and `%`, in every form of values and references,
/// with their assignments, round to nearest, ties to even, and so do `sqrt`, `recip` and
/// `midpoint`, the mean of two values, which does not overflow. No native float arithmetic takes
/// part, so the results, NaNs included, are the same on every target.
///
/// `x.mul_add(&y, &z)` is `x * y + z` with one rounding, to nearest, ties to even, and
/// `mul_add_round` takes the mode. The two operators round the product and then the sum, and where
/// the two nearly cancel nothing but the first rounding may be left. A zero times an infinity
/// gives the default NaN, whatever `z` is, a NaN included; otherwise the first NaN operand comes
/// back quieted, in the order `x`, `y`, `z`.
///
/// For `a + b` (and `a - b` as `a + (-b)`, with a NaN `b` keeping its sign), the first row that
/// fits decides:
///
/// | Operands | Result |
/// |---|---|
/// | either is an unsupported [`X87`] encoding | the default NaN, whatever the other is |
/// | either is a NaN | the first NaN operand, quieted; in `a - b` a NaN `b` keeps its own sign |
/// | two infinities of opposite signs | the default NaN |
/// | an infinity | that infinity |
/// | two zeros of one sign | the zero of that sign, in every mode |
/// | exact sum is zero otherwise | `+0`, and `-0` under [`RoundingMode::Floor`](crate::RoundingMode::Floor) |
/// | two finite numbers otherwise | the exact sum, rounded once with the mode |
///
/// For `a * b`, whose sign is the exclusive or of the signs of the operands:
///
/// | Operands | Result |
/// |---|---|
/// | either is an unsupported [`X87`] encoding | the default NaN, whatever the other is |
/// | either is a NaN | the first NaN operand, quieted |
/// | a zero and an infinity | the default NaN, positive whatever the signs |
/// | an infinity | the infinity of the product's sign |
/// | a zero | the zero of the product's sign |
/// | two nonzero finite numbers | the exact product, rounded once with the mode; one that rounds to zero keeps its sign |
///
/// For `a / b`, whose sign is the exclusive or of the signs of the operands:
///
/// | Operands | Result |
/// |---|---|
/// | either is an unsupported [`X87`] encoding | the default NaN, whatever the other is |
/// | either is a NaN | the first NaN operand, quieted |
/// | `0 / 0`, `∞ / ∞` | the default NaN |
/// | `∞ / y` for any other `y`, and `x / 0` for a nonzero number `x` | the infinity with the quotient's sign, in every mode; [`NanOnly`] gives its NaN with that sign |
/// | `0 / y` and `x / ∞` otherwise | the zero with the quotient's sign |
/// | two nonzero finite numbers | the exact quotient, rounded once with the mode; one that rounds to zero keeps its sign |
///
/// For `rem` and `remainder`:
///
/// | Operands | Result |
/// |---|---|
/// | either is an unsupported [`X87`] encoding | the default NaN, whatever the other is |
/// | either is a NaN | the first NaN operand, quieted |
/// | `x` is an infinity, or `y` is a zero | the default NaN |
/// | `y` is an infinity | `x` itself (canonical, for an [`X87`] pseudo-denormal) |
/// | two finite numbers | the exact value; a zero has the sign of `x` |
///
/// A nonzero number over a zero gives the infinity with the sign of the quotient in every mode, or
/// the NaN with that sign in [`NanOnly`]. The square root of `-0` is `-0`, and that of any other
/// negative value the default NaN.
///
/// `%` and `rem` give the remainder of the division rounded toward zero, as for `f32`, and
/// `remainder` that of the division to the nearest integer, ties to even, as IEEE 754's
/// `remainder`. Both are exact. `div_euclid` and `rem_euclid` give the integer `n` and the
/// remainder `r` with `x = n * y + r` and `0 <= r < |y|`, each the exact value rounded once to
/// nearest, ties to even: `div_euclid` gives the exact integer also where the quotient `x / y`
/// rounds up to the next one, and `rem_euclid` of a value just below zero can round to `|y|`
/// itself.
///
/// `scalbn` and `scalbn_round` multiply by a power of two, `ilogb` gives the exponent of the
/// leading bit, and `frexp` splits a value into a fraction from 0.5 to 1 and a power of two.
///
/// `Sum` adds in the order of the iterator, from `-0`, and `Product` multiplies from 1. Each step
/// rounds, so the result can depend on the order: in [`f16`](crate::aliases::f16) the sum of
/// 2048, 1 and 1 is 2048, and that of 1, 1 and 2048 is 2050. `to_degrees` and `to_radians`
/// multiply by the factor rounded into the format, as `f64` does.
///
/// # Exceptions
///
/// Many operations have a form that also returns the exceptions of IEEE 754 that they raised:
/// `add_status`, `sub_status`, `mul_status`, `div_status`, `rem_status`, `remainder_status`,
/// `sqrt_status`, `mul_add_status` and `scalbn_status` for the formats that have NaNs, and
/// `round_to_integral_status`, `round_from_status` and its forms for `f32`, `f64` and `f128`,
/// `round_to_f32_status`, `round_to_f64_status` and `round_from_str_status` for every format. With
/// the `maths` feature each mathematical function has one too, such as `exp_status`. The result is
/// that of the plain form, by the bits. [`FloatExceptions`] says when each is raised. The other
/// operations have no such form. What `x.recip()` raises, `div_status` of 1 by `x` tells.
///
/// # Integral values and neighbors
///
/// Each storage provides `round_to_integral(mode)` (IEEE 754 `roundToIntegral`), `floor`, `ceil`,
/// `trunc`, `round` (ties away from zero), `round_ties_even` and `fract` as `const fn`s. A zero
/// result keeps the sign of `self`, a NaN returns itself quieted, and an unsupported [`X87`]
/// encoding returns the default NaN. [`f6e2m3`](crate::f6e2m3), whose largest value is 7.5, does
/// not hold 8: `±7.5` rounded away from zero stays `±7.5`, so `ceil(x) >= x` holds for every
/// number. Here [`RoundingMode::Up05`](crate::RoundingMode::Up05) reads the last bit of the
/// integer, so 5.5 rounds to 5, while the conversions into the integers read its last decimal
/// digit and give 6. `fract` returns `self - self.trunc()` exactly (`+0` for integers and zeros,
/// the default NaN for `±∞`, and the canonical number for an [`X87`] pseudo-denormal).
///
/// `next_up` and `next_down` (IEEE 754 `nextUp` and `nextDown`) step to the adjacent representable
/// value. Both `+0` and `-0` step to the smallest subnormal of the direction. Beyond `MAX` and
/// `MIN` stand `±∞` for [`Ieee`] and [`X87`], the signed NaN for [`NanOnly`], and `MAX` and `MIN`
/// themselves for [`FiniteOnly`]. A NaN returns itself quieted, an unsupported [`X87`] encoding
/// returns the default NaN, and every [`X87`] result is canonical.
///
/// # Mathematical functions
///
/// With the `maths` feature, the formats that have NaNs have mathematical functions, `const fn`s of
/// every storage:
///
/// - `exp`, `exp2` and `exp10`, and the same less one: `exp_m1`, `exp2_m1` and `exp10_m1`;
/// - `ln`, `log2` and `log10`, the same of one and a number: `ln_1p`, `log2_1p` and `log10_1p`, and
///   `log` to any base;
/// - the powers `powf` and `powi`, the roots `nth_root` and `cbrt`, and `compound`, which is
///   `(1 + x)^n`;
/// - `sin`, `cos`, `tan` and the pair `sin_cos` of an angle in radians, and of one in half turns:
///   `sin_pi`, `cos_pi`, `tan_pi` and `sin_cos_pi`;
/// - `asin`, `acos`, `atan` and `atan2`, the angle of a point, in radians, and the same in half
///   turns: `asin_pi`, `acos_pi`, `atan_pi` and `atan2_pi`;
/// - `sinh`, `cosh` and `tanh`, and their inverses `asinh`, `acosh` and `atanh`;
/// - `hypot`, the length of a hypotenuse, and `recip_sqrt`, the reciprocal of a square root.
///
/// They are the functions that IEEE 754-2019 recommends, but for `powr`, and those of `f64` beside
/// them. The `_round` form of each, as `exp_round`, takes a [`RoundingMode`](crate::RoundingMode),
/// and the short one rounds to nearest, ties to even. The `_status` form, as `exp_status`, gives
/// the [exceptions](#exceptions) beside the result. The trait `FloatMaths` has the other two forms
/// for generic code, and for `f32` and `f64`.
///
/// Every function returns the exact mathematical value rounded once, as [Rounding](#rounding)
/// describes, with the same bits on every target, at run time and in a constant. It is evaluated in
/// 64 to 192 bits, by the format, with a proved bound of the error. If the bound does not decide
/// the rounding, and the value is not exact, it is evaluated again with more precision, up to 640
/// bits. No operand is known that needs more than 447 of them. In the formats of 16 bits or fewer,
/// 64 bits decide every operand of a function that has one, and an operand of [`f80`](crate::f80)
/// or [`f128`](crate::aliases::f128) picked at random needs a second evaluation about once in
/// `2^40` calls. That one takes some hundred times as long and, optimized, up to 6 KiB of stack,
/// but no heap.
///
/// ```
/// # #[cfg(feature = "maths")]
/// # {
/// use karat::{RoundingMode, aliases::f16, bf16, f8e4m3};
///
/// // The squares are beyond the range, and the root of their sum is not.
/// let (x, y) = (f16::from_f64(300.0), f16::from_f64(400.0));
/// assert!((x * x).is_infinite());
/// assert!(x.hypot(&y) == f16::from_f64(500.0));
/// // One rounding, where the root and its reciprocal round twice.
/// let x = f16::from_f64(17.0);
/// assert_eq!(x.recip_sqrt().to_bits(), 0x33c3);
/// assert_eq!(x.sqrt().recip().to_bits(), 0x33c2);
/// // In a constant, in any mode.
/// const E: f16 = f16::ONE.exp();
/// const BELOW_E: f16 = f16::ONE.exp_round(RoundingMode::Down);
/// assert_eq!((E.to_bits(), BELOW_E.to_bits()), (0x4170, 0x416f));
/// // The power itself rounds to one.
/// let x = f16::MIN_POSITIVE;
/// assert!(x.exp() == f16::ONE && x.exp_m1() == x);
/// // The logarithm of a power of ten is exact.
/// assert!(f16::from_f64(1000.0).log10() == f16::from_f64(3.0));
/// // 0.1% a day for a year: the sum of 1 and the interest would round to 1.
/// let interest = bf16::from_f64(0.001);
/// assert_eq!(interest.compound(365).to_bits(), 0x3fb8); // 1.4375
/// assert!((bf16::ONE + interest).powi(365) == bf16::ONE);
/// // Every digit of the angle counts: 65504 radians are 10425 turns and a rest.
/// assert_eq!(f16::MAX.sin().to_bits(), 0x3bce);
/// // In half turns, the sine and the cosine of a quarter turn are exact.
/// let (sin, cos) = f16::from_f64(0.5).sin_cos_pi();
/// assert!(sin == f16::ONE && cos == f16::ZERO);
/// // The angle of the point (-1, 1), in radians and in half turns.
/// assert_eq!(f16::ONE.atan2(&-f16::ONE).to_bits(), 0x40b6);
/// assert!(f16::ONE.atan2_pi(&-f16::ONE) == f16::from_f64(0.75));
/// // E4M3 has no infinity: the logarithm of a zero is its NaN, with a sign. It has a pole there.
/// assert_eq!(f8e4m3::ZERO.ln().to_bits(), 0xff);
/// let (_, raised) = f8e4m3::ZERO.ln_status(RoundingMode::HalfEven);
/// assert!(raised.is_divide_by_zero() && !raised.is_invalid());
/// # }
/// ```
///
/// # Text
///
/// [`Display`](core::fmt::Display), [`Debug`](core::fmt::Debug), [`LowerExp`](core::fmt::LowerExp)
/// and [`UpperExp`](core::fmt::UpperExp) write a float as those of `f32` and `f64` write theirs,
/// with the shortest digits that identify the value in its own format: of the decimals that round
/// to it, ties to even, one with the fewest digits, of those the nearest to it, and of two equally
/// near the larger. What rounds to `MAX` ends half a step above it, in a format without infinity
/// too. So an `f16` nearest to 0.1, whose value is 0.0999755859375, writes `0.1`, and
/// [`f8e4m3::MAX`](crate::f8e4m3), whose value is 448, writes `450`.
///
/// | Form | Text |
/// |---|---|
/// | `{}` | positional, with every zero before or after the digits |
/// | `{:?}` | the same, with `.0` after a whole number; as `{:e}` below `1e-4` and from `1e16` |
/// | `{:e}`, `{:E}` | the first digit, the others after a point, and the exponent |
///
/// `{:e}` writes at most 44 characters for [`f128`](crate::aliases::f128): a sign, 36 digits, a
/// point and `e-4966`. It writes at most 29 for [`f80`](crate::f80), 10 for `f16` and `bf16`, and 7
/// for the narrower formats. `{}` writes up to 4,969 characters for `f128` and 4,954 for `f80`.
///
/// A NaN writes `NaN`, whatever its sign and payload, and so does an unsupported [`X87`] encoding.
/// The infinities write `inf` and `-inf`, and negative zero `-0`. The flags work as for `f32`.
///
/// With a precision, as in `{:.3}` or `{:.3e}`, a number is written with exactly that many digits
/// after the point: its exact value, rounded once, half to even, as `f32` and `f64` are written.
/// Every digit asked for is exact, and zeros follow the last one that the value has. So
/// [`f8e4m3::MAX`](crate::f8e4m3) writes `450` with the shortest digits and `448` as `{:.0}`, and
/// an `f16` nearest to 0.1 writes `0.0999755859375` as `{:.13}`. `{:?}` with a precision is
/// positional.
///
/// Neither writing nor reading a float allocates. A precision takes a buffer on the stack, and so
/// does a text that is, or is very near to, a value or the middle between two: 64 bytes, or 2,112
/// for an [`f80`](crate::f80) or an [`f128`](crate::aliases::f128) whose lowest bit is below about
/// `2^-320` or above about `2^320`. This holds in every build: [`WORK_STACK`](crate::WORK_STACK)
/// does not apply to it.
///
/// `parse`, `round_from_str`, `saturating_from_str`, `checked_from_str` and `exact_from_str`,
/// `const fn`s of every storage, and [`FromStr`](core::str::FromStr) read the texts that `f64`
/// reads: a sign or none, then `inf`, `infinity` or `nan` in any case, or a number. A number is at
/// least one digit, with at most one point among, before or after the digits, and with an exponent
/// or without one: `e` or `E`, a sign or none, and at least one digit. Spaces and `_` are errors.
/// Neither the digits nor the exponent have a limit, and the number of the text is rounded once:
///
/// | Method | Rounds | A number beyond the finite range |
/// |---|---|---|
/// | `parse`, `FromStr` | to nearest, ties to even | as `from_f64` converts it |
/// | `round_from_str` | with any [`RoundingMode`](crate::RoundingMode) | as `round_from_f64` converts it |
/// | `saturating_from_str` | with any mode | `MAX` or `MIN`, for an infinity too |
/// | `checked_from_str` | with any mode | an error |
/// | `exact_from_str` | never: a number that the format does not hold is an error | an error |
///
/// `parse` reads back every value from its text without a precision, a NaN as the default NaN. A
/// `-` before `nan` sets the sign bit of that NaN. `exact_from_str` does not read every value back,
/// because the shortest text is seldom the exact value. The text of an infinity or a NaN is an
/// error in a format that has none. The error is a [`ParseFloatError`](crate::ParseFloatError).
///
/// # `serde`
///
/// With the `serde` feature, the form of a float depends only on its format, never on its storage
/// or on the data format:
///
/// | Format | Written | Read from |
/// |---|---|---|
/// | [`f16`](crate::aliases::f16), [`bf16`](crate::bf16) and the formats of 8 bits or fewer | the `f32` that holds the value, through `serialize_f32` | the number that the data format gives, or a string |
/// | [`f80`](crate::f80), [`f128`](crate::aliases::f128) | the shortest text, as `{:?}` writes it: a string of at most 44 characters | a string |
///
/// Every number and both zeros read back as they were. Any other number is rounded once, to the
/// nearest value, ties to even. If the rounded value is beyond the finite range, it is an error,
/// such as 1000 for [`f8e4m3`](crate::f8e4m3), which ends at 448. So is an infinity or a NaN for a
/// format that does not have it. [`from_f64`](Self::from_f64) has a value for each of these.
///
/// A JSON number has been rounded before that. serde_json makes an `f64` of its text, so a number
/// whose text lies within the rounding error of that `f64` from the middle between two values can
/// read as the neighbor of the nearest: the number `1.000488281250000001` reads into `f16` as 1,
/// and the string `"1.000488281250000001"`, which is rounded once, as 1.0009765625. The end of the
/// range is such a middle too: a number that close to it can be an error where its string is not,
/// or the other way round. In a build whose serde_json has `arbitrary_precision`, a number read
/// directly from JSON is read from its text as well, while one read out of a `serde_json::Value`
/// may have been converted through `f64` when that `f64`'s shortest text matches the number (for
/// example, `0.0009763240814208984` into `f16` is `0x13ff` directly and `0x1400` through a
/// `Value`); its text, or a JSON string, is rounded once.
///
/// `f80` and `f128` read from a string alone, `"1"` and not `1`, because a number arrives as an
/// `f64`, which holds fewer digits than they do: `0.1` would read as another value.
///
/// JSON has neither infinity nor NaN. serde_json writes `null` for them, as for an `f32`, which
/// does not read back; into an `Option` field it reads as `None`. In a data format that keeps the
/// bits of an `f32`, such as postcard, a NaN reads back quiet, with its sign and payload. A text
/// has only `NaN`, which reads as [`NAN`](Self::NAN), and an unsupported [`X87`] encoding writes it
/// too. [`float_text`] writes every float as its text, so JSON keeps the infinities and NaN, and
/// [`float_bits`] as the integer of its bits, which keeps every encoding.
///
/// A number that is refused gets the text of its [`FromFloatError`](crate::FromFloatError), and a
/// string that is refused that of its [`ParseFloatError`](crate::ParseFloatError). An input of
/// another kind gets the fixed message `expected a floating-point number`, or, where only a string
/// is read, `expected a floating-point number as a string, such as "0.1": a number can lose digits
/// on the way`. No error that karat builds names the input.
///
/// In a human-readable data format, the formats of 16 bits or fewer need `deserialize_any`, which
/// serde-json-core does not have; [`float_text`] reads there.
///
// The helper modules exist only with the feature; without it, their names link to the crate's
// section on the feature.
#[cfg_attr(feature = "serde", doc = "[`float_text`]: crate::serde::float_text")]
#[cfg_attr(feature = "serde", doc = "[`float_bits`]: crate::serde::float_bits")]
#[cfg_attr(not(feature = "serde"), doc = "[`float_text`]: crate#serde")]
#[cfg_attr(not(feature = "serde"), doc = "[`float_bits`]: crate#serde")]
///
/// ```
/// # #[cfg(feature = "serde")]
/// # {
/// use karat::{
///   aliases::{f16, f128},
///   f8e4m3,
/// };
///
/// // The `f32` that holds the value, and a string for the wide formats.
/// assert_eq!(serde_json::to_string(&f16::from_f64(0.1)).unwrap(), "0.099975586");
/// assert_eq!(serde_json::to_string(&f128::from_f64(0.5)).unwrap(), "\"0.5\"");
///
/// // A number is rounded to the nearest value, and a string from its text.
/// assert_eq!(serde_json::from_str::<f16>("0.1").unwrap().to_bits(), 0x2e66);
/// let tenth = serde_json::from_str::<f128>("\"0.1\"").unwrap();
/// assert_eq!(tenth.to_bits(), 0x3ffb_9999_9999_9999_9999_9999_9999_999a);
/// assert!(serde_json::from_str::<f128>("0.1").is_err());
///
/// // `f8e4m3` ends at 448. 460 rounds to it, and 1000 is an error, never the NaN of the format.
/// assert_eq!(serde_json::from_str::<f8e4m3>("460").unwrap().to_f64(), 448.0);
/// assert!(serde_json::from_str::<f8e4m3>("1000").is_err());
///
/// // JSON has no NaN: serde_json writes `null`, which does not read back.
/// assert_eq!(serde_json::to_string(&f8e4m3::NAN).unwrap(), "null");
/// assert!(serde_json::from_str::<f8e4m3>("null").is_err());
/// # }
/// ```
///
/// # Traits
///
/// [`BinaryFloat`] exposes the constants, bits, classification, sign, ordering, the roundings to
/// an integral value, the neighbors, the conversions into `f32`, `f64` and
/// [`f128`](crate::aliases::f128), the conversions from any [`FloatSource`] and into the native
/// integers, and the text of a value, written and read, to generic code for every [`Float`] and
/// for `f32` and `f64`.
/// [`FloatNan`] adds `NAN`, the mathematical constants, `is_signaling_nan` and the arithmetic for
/// formats with [`NanEncoding`] (plus `f32` and `f64`), and [`FloatInfinity`] adds `INFINITY` and
/// `NEG_INFINITY` for formats with [`InfinityEncoding`] (plus `f32` and `f64`). The single bound
/// `(E, M, C): BinaryFormat` gives `Float<E, M, C>` [`BinaryFloat`] in its default storage:
///
/// ```
/// use karat::{
///   Float, Ieee, NanOnly,
///   traits::{BinaryFloat, BinaryFormat},
///   typenum::{U3, U4, U7, U8},
/// };
///
/// /// Sorts the values into the total order.
/// fn sorted<E, M, C>(values: &mut [Float<E, M, C>])
/// where
///   (E, M, C): BinaryFormat,
/// {
///   values.sort_by(|a, b| a.total_cmp(b));
/// }
///
/// type Bf16 = Float<U8, U7, Ieee>;
/// let mut values = [Bf16::ONE, Bf16::NEG_ZERO, Bf16::ZERO, Bf16::MIN];
/// sorted(&mut values);
/// assert_eq!(values.map(|x| x.to_bits()), [0xff7f, 0x8000, 0x0000, 0x3f80]);
///
/// let e4m3 = Float::<U4, U3, NanOnly>::MAX;
/// assert!(BinaryFloat::max(&e4m3, &Float::<U4, U3, NanOnly>::from_bits(0x7f)) == e4m3);
/// ```
///
/// # Generic code
///
/// The single bound `(E, M, C): BinaryFormat` reaches every constant of `Float<E, M, C>` in its
/// default storage but [`NAN`](Self::NAN), the mathematical constants, [`INFINITY`](Self::INFINITY)
/// and [`NEG_INFINITY`](Self::NEG_INFINITY), which also need `C: NanEncoding` or
/// `C: InfinityEncoding`:
///
/// ```
/// use karat::{
///   Float, Ieee, NanOnly,
///   traits::BinaryFormat,
///   typenum::{U3, U4, U7, U8},
/// };
///
/// /// The largest finite value of a format, in its default storage.
/// fn largest<E, M, C>() -> Float<E, M, C>
/// where
///   (E, M, C): BinaryFormat,
/// {
///   Float::<E, M, C>::MAX
/// }
///
/// assert_eq!(largest::<U8, U7, Ieee>().to_bits(), 0x7f7f); // bf16
/// assert_eq!(largest::<U4, U3, NanOnly>().to_bits(), 0x7e); // f8e4m3
/// ```
///
/// # Examples
///
/// ```
/// use core::num::FpCategory;
///
/// use karat::{
///   Float, FloatClass, RoundingMode, X87, aliases::f16, bf16, f80, f8e4m3,
///   typenum::{U15, U64},
/// };
///
/// // Each format's storage is the smallest unsigned integer that holds its bits.
/// assert_eq!(size_of::<f16>(), 2);
/// assert_eq!(size_of::<f8e4m3>(), 1);
/// assert_eq!(f16::MAX.to_bits(), 0x7bff);
/// assert_eq!(bf16::ONE.to_bits(), 0x3f80);
/// assert_eq!(f8e4m3::MAX.to_bits(), 0x7e); // 448
///
/// // E4M3 has no infinity, and its one NaN is all ones.
/// assert!(f8e4m3::from_bits(0x7f).is_nan());
/// assert!(!f8e4m3::from_bits(0x7e).is_nan());
///
/// // The x87 format in its packed layout of ten bytes.
/// type F80Packed = Float<U15, U64, X87, [u8; 10]>;
/// let bytes = F80Packed::ONE.to_le_bytes();
/// assert_eq!(bytes, [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f]);
/// assert_eq!(
///   F80Packed::from_le_bytes(bytes).class(),
///   FloatClass::PositiveNormal
/// );
///
/// // A pseudo-denormal reads as its value, and is not canonical.
/// let pseudo = f80::from_bits(0x0000_8000_0000_0000_0000);
/// assert_eq!(pseudo.classify(), FpCategory::Normal);
/// assert!(!pseudo.is_canonical());
///
/// // Signed zeros compare equal under `==`, while `max`, `min` and `total_cmp` order `-0 < +0`.
/// assert!(f16::NEG_ZERO == f16::ZERO);
/// assert_eq!(f16::NEG_ZERO.max(&f16::ZERO).to_bits(), 0x0000);
/// assert_eq!(f16::ZERO.min(&f16::NEG_ZERO).to_bits(), 0x8000);
/// assert!(f16::NEG_ZERO.total_cmp(&f16::ZERO).is_lt());
///
/// // One rounding of the exact value, in every mode.
/// assert_eq!(f16::from_f64(0.1).to_bits(), 0x2e66);
/// assert_eq!(f16::round_from_f64(0.1, RoundingMode::Up).to_bits(), 0x2e67);
/// // E4M3 has no infinity: an overflow gives its NaN, or `MAX` in the saturating form.
/// assert!(f8e4m3::from_f64(465.0).is_nan());
/// assert_eq!(f8e4m3::saturating_from_f64(465.0, RoundingMode::HalfEven).to_bits(), 0x7e);
/// assert!(f8e4m3::checked_from_f64(465.0, RoundingMode::HalfEven).is_none());
/// // Between two formats in a constant, through `f128`, with one rounding.
/// const LARGE: bf16 = bf16::round_from_f128(f16::MAX.to_f128(), RoundingMode::Down);
/// assert_eq!(LARGE.to_bits(), 0x477f); // 65280
///
/// // From any format and from the native integers, rounded once.
/// assert_eq!(bf16::round_from(257u16, RoundingMode::Up).to_bits(), 0x4381); // 258
/// assert_eq!(f8e4m3::saturating_from(1000, RoundingMode::HalfEven).to_bits(), 0x7e); // 448
/// let x = f16::round_from(1003, RoundingMode::HalfEven); // exact: 1003 has 10 bits
/// assert_eq!(x.cast::<bf16>().to_bits(), 0x447b); // 1004
/// assert!(f8e4m3::checked_from(x, RoundingMode::HalfEven).is_none());
///
/// // Lossless, checked by the compiler.
/// let wide: f80 = x.widen();
/// assert!(bf16::exact_from(wide).is_err());
/// assert_eq!(f32::from(x), 1003.0);
///
/// // Into an integer, truncated toward zero.
/// assert_eq!(x.to_int_checked::<i16>(), Some(1003));
/// assert_eq!(x.to_int_checked::<u8>(), None);
/// assert_eq!(x.to_int_saturating::<u8>(), 255);
///
/// // The shortest digits that identify the value in its own format.
/// assert_eq!(f16::from_f64(0.1).to_string(), "0.1");
/// assert_eq!(format!("{:?} {:e}", f16::MAX, f16::MAX), "65500.0 6.55e4"); // 65504
/// assert_eq!(f8e4m3::MAX.to_string(), "450"); // 448
/// assert_eq!(format!("{:?}", f80::MIN_POSITIVE_SUBNORMAL), "4e-4951");
/// assert_eq!(format!("{:8}|{:+}", bf16::NEG_INFINITY, bf16::NEG_ZERO), "    -inf|-0");
///
/// // With a precision, the exact value, rounded once.
/// assert_eq!(
///   format!("{:.3} {:.13}", f16::from_f64(0.1), f16::from_f64(0.1)),
///   "0.100 0.0999755859375"
/// );
/// assert_eq!(format!("{} {:.0}", f8e4m3::MAX, f8e4m3::MAX), "450 448");
/// assert_eq!(format!("{:.3e}", f80::MIN_POSITIVE_SUBNORMAL), "3.645e-4951");
/// ```
///
/// ```
/// use karat::{RoundingMode, aliases::f16, f8e4m3};
///
/// // Each operation rounds the exact result once, in any mode.
/// let tiny = f16::MIN_POSITIVE_SUBNORMAL;
/// assert!(f16::ONE + tiny == f16::ONE);
/// assert_eq!(f16::ONE.add_round(&tiny, RoundingMode::Up).to_bits(), 0x3c01);
/// assert_eq!(f16::ONE.sub_round(&tiny, RoundingMode::Floor).to_bits(), 0x3bff);
/// // E4M3 has no infinity: an overflow gives its NaN, or `MAX` toward zero.
/// assert!((f8e4m3::MAX + f8e4m3::MAX).is_nan());
/// assert!(f8e4m3::MAX.add_round(&f8e4m3::MAX, RoundingMode::Down) == f8e4m3::MAX);
/// // The mean does not overflow.
/// assert!(f16::MAX.midpoint(&f16::MAX) == f16::MAX);
/// ```
///
/// ```
/// use karat::{
///   ParseFloatErrorKind, RoundingMode,
///   aliases::{f16, f128},
///   f8e4m3, f80,
/// };
///
/// // The number of the text is rounded once, however long the text is.
/// assert_eq!(f16::parse("0.1")?.to_bits(), 0x2e66);
/// assert_eq!(
///   f16::round_from_str("0.1", RoundingMode::Up)?.to_bits(),
///   0x2e67
/// );
/// assert_eq!(
///   "2049.000000000000000000000001".parse::<f16>()?.to_string(),
///   "2050"
/// );
///
/// // `450` is the shortest text of 448, and not its value.
/// assert_eq!(f8e4m3::parse("450")?.to_bits(), f8e4m3::MAX.to_bits());
/// let error = f8e4m3::exact_from_str("450").unwrap_err();
/// assert_eq!(error.kind(), ParseFloatErrorKind::Overflow);
/// let error = f8e4m3::parse("inf").unwrap_err();
/// assert_eq!(error.kind(), ParseFloatErrorKind::Unrepresentable);
///
/// // A text in a constant, and a constant of the format.
/// const TENTH: f80 = match f80::parse("0.1") {
///   Ok(tenth) => tenth,
///   Err(_) => panic!("not a number"),
/// };
/// assert_eq!(TENTH.to_string(), "0.1");
/// assert_eq!(f128::PI.to_string(), "3.1415926535897932384626433832795028");
/// # Ok::<(), karat::ParseFloatError>(())
/// ```
///
/// ```
/// use karat::{RoundingMode, aliases::f16, f8e4m3};
///
/// let (one, three) = (f16::ONE, f16::from_f64(3.0));
/// assert_eq!((one / three).to_bits(), 0x3555);
/// assert_eq!(one.div_round(&three, RoundingMode::Up).to_bits(), 0x3556);
/// assert_eq!(f16::from_f64(2.0).sqrt().to_bits(), 0x3da8);
/// // The remainders are exact.
/// let (x, y) = (f16::from_f64(-7.0), f16::from_f64(4.0));
/// assert!(x % y == f16::from_f64(-3.0));
/// assert!(x.remainder(&y) == one);
/// assert!(x.div_euclid(&y) == f16::from_f64(-2.0));
/// assert!(x.rem_euclid(&y) == one);
/// // 5 / 1.6669921875 rounds to 3, and the integer below the exact quotient is 2.
/// let y = f16::from_bits(0x3eab);
/// assert!(f16::from_f64(5.0) / y == three);
/// assert!(f16::from_f64(5.0).div_euclid(&y) == f16::from_f64(2.0));
/// // E4M3 has no infinity: a division by zero gives its NaN.
/// assert!((f8e4m3::ONE / f8e4m3::ZERO).is_nan());
/// assert_eq!(f16::from_f64(10.0).frexp().1, 4); // 0.625 * 2^4
/// ```
///
/// ```
/// use karat::aliases::f16;
///
/// // 1 + 2^-10 and 1 - 2^-10: the product rounds to 1, and `mul_add` keeps what it lacks.
/// let (x, y) = (f16::from_bits(0x3c01), f16::from_bits(0x3bfe));
/// assert!(x * y + f16::NEG_ONE == f16::ZERO);
/// assert_eq!(x.mul_add(&y, &f16::NEG_ONE).to_bits(), 0x8010); // -2^-20
/// ```
#[cfg_attr(
  feature = "zerocopy",
  derive(
    zerocopy::Immutable,
    zerocopy::IntoBytes,
    zerocopy::KnownLayout,
    zerocopy::Unaligned
  )
)]
#[repr(transparent)]
pub struct Float<
  Exponent,
  Significand,
  Encoding = Ieee,
  Repr = <(Exponent, Significand, Encoding) as BinaryFormat>::Repr,
> {
  // The `1 + Exponent + Significand` bits of the encoding, sign on top; every bit of `Repr` at
  // index `BITS` or above is zero. A logical invariant, as `Uint`'s is: no `unsafe` code relies
  // on it. Only this module, its submodules, and the atomics in `atomic`, with the storage that a
  // cell holds, which is always that of a value of the format, write the field. A mutable view of
  // the bits writes it too, and exists only where the format fills `Repr`, so that every value of
  // `Repr` is a float. With the `bytemuck` feature other crates write the bytes of the storage:
  // zero bytes at any width, and other bytes only at a width that fills the storage.
  pub(crate) repr: Repr,
  format: PhantomData<(Exponent, Significand, Encoding)>,
}

impl<E, M, C, R> Float<E, M, C, R> {
  /// Wraps a raw storage value that already satisfies the bit-width invariant.
  #[inline(always)]
  pub(crate) const fn wrap(repr: R) -> Self {
    Self {
      repr,
      format: PhantomData,
    }
  }
}

impl<E, M, C, R: Clone> Clone for Float<E, M, C, R> {
  #[inline]
  fn clone(&self) -> Self {
    Self::wrap(self.repr.clone())
  }

  /// Copies the bits of `source` into the storage of `self`, as the `clone_from` of the storage
  /// does.
  #[inline]
  fn clone_from(&mut self, source: &Self) {
    self.repr.clone_from(&source.repr);
  }
}

impl<E, M, C, R: Copy> Copy for Float<E, M, C, R> {}

impl<E, M, C, R> Default for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// Returns positive zero (`+0`).
  #[inline]
  fn default() -> Self {
    Self::ZERO
  }
}

impl<E, M, C, R> Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// The width of the encoding in bits, `1 + EXPONENT_BITS + SIGNIFICAND_BITS`.
  pub const BITS: u32 = <(E, M, C) as Spec>::BITS;
  /// The number of bits in the biased exponent field.
  pub const EXPONENT_BITS: u32 = <(E, M, C) as Spec>::EXPONENT_BITS;
  /// The number of significand bits stored in the encoding (the trailing significand field, plus
  /// the explicit integer bit for [`X87`]).
  pub const SIGNIFICAND_BITS: u32 = <(E, M, C) as Spec>::SIGNIFICAND_BITS;
  /// The exponent bias, `2^(EXPONENT_BITS - 1) - 1`.
  pub const EXPONENT_BIAS: i32 = <(E, M, C) as Spec>::BIAS;
  /// The radix (base) of the internal representation, `2`.
  pub const RADIX: u32 = 2;
  /// The number of significant digits in base 2, leading bit included.
  pub const MANTISSA_DIGITS: u32 = <(E, M, C) as Spec>::PRECISION;
  /// Approximate number of significant digits in base 10.
  pub const DIGITS: u32 = <(E, M, C) as Spec>::DIGITS;
  /// One greater than the minimum possible normal power of 2 exponent.
  pub const MIN_EXP: i32 = <(E, M, C) as Spec>::EMIN + 1;
  /// One greater than the maximum possible finite power of 2 exponent.
  pub const MAX_EXP: i32 = <(E, M, C) as Spec>::EMAX + 1;
  /// Minimum `x` value such that `10^x` is at least the smallest normal value.
  pub const MIN_10_EXP: i32 = <(E, M, C) as Spec>::MIN_10_EXP;
  /// Maximum `x` value such that `10^x` is at most the largest finite value.
  pub const MAX_10_EXP: i32 = <(E, M, C) as Spec>::MAX_10_EXP;

  /// Positive zero (`+0`).
  pub const ZERO: Self = Self::wrap(<R::Values<(E, M, C)> as FloatValues<R>>::ZERO);
  /// Negative zero (`-0`).
  pub const NEG_ZERO: Self = Self::wrap(<R::Values<(E, M, C)> as FloatValues<R>>::NEG_ZERO);
  /// Positive one (`+1`).
  pub const ONE: Self = Self::wrap(<R::Values<(E, M, C)> as FloatValues<R>>::ONE);
  /// Negative one (`-1`).
  pub const NEG_ONE: Self = Self::wrap(<R::Values<(E, M, C)> as FloatValues<R>>::NEG_ONE);
  /// The largest finite value.
  pub const MAX: Self = Self::wrap(<R::Values<(E, M, C)> as FloatValues<R>>::MAX);
  /// The smallest finite value (`-MAX`).
  pub const MIN: Self = Self::wrap(<R::Values<(E, M, C)> as FloatValues<R>>::MIN_VALUE);
  /// The smallest positive normal value.
  pub const MIN_POSITIVE: Self = Self::wrap(<R::Values<(E, M, C)> as FloatValues<R>>::MIN_POSITIVE);
  /// The smallest positive value, a subnormal.
  pub const MIN_POSITIVE_SUBNORMAL: Self =
    Self::wrap(<R::Values<(E, M, C)> as FloatValues<R>>::MIN_POSITIVE_SUBNORMAL);
  /// The largest subnormal value.
  pub const MAX_SUBNORMAL: Self =
    Self::wrap(<R::Values<(E, M, C)> as FloatValues<R>>::MAX_SUBNORMAL);
  /// Machine epsilon, `2^(1 - MANTISSA_DIGITS)`.
  pub const EPSILON: Self = Self::wrap(<R::Values<(E, M, C)> as FloatValues<R>>::EPSILON);
}

/// Defines the mathematical constants of `Float`.
macro_rules! inherent_constants {
  ([] $($(#[$doc:meta])+ $name:ident = $digits:literal;)+) => {$(
    $(#[$doc])+
    pub const $name: Self = Self::wrap(<R::Values<(E, M, C)> as FloatValues<R>>::$name);
  )+};
}

impl<E, M, C: NanEncoding, R> Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// The default NaN: positive, quiet, with a zero payload.
  pub const NAN: Self = Self::wrap(<R::Values<(E, M, C)> as FloatValues<R>>::NAN);
  float_constants!(inherent_constants![]);
}

impl<E, M, C: InfinityEncoding, R> Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// Positive infinity (`+∞`).
  pub const INFINITY: Self = Self::wrap(<R::Values<(E, M, C)> as FloatValues<R>>::INFINITY);
  /// Negative infinity (`-∞`).
  pub const NEG_INFINITY: Self = Self::wrap(<R::Values<(E, M, C)> as FloatValues<R>>::NEG_INFINITY);
}

/// The class of a float, as IEEE 754 §5.7.2 names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FloatClass {
  /// A signaling NaN (including unsupported x87 encodings).
  SignalingNan,
  /// A quiet NaN.
  QuietNan,
  /// Negative infinity (`-∞`).
  NegativeInfinity,
  /// A negative normal number (including negative x87 pseudo-denormals).
  NegativeNormal,
  /// A negative subnormal number.
  NegativeSubnormal,
  /// Negative zero (`-0`).
  NegativeZero,
  /// Positive zero (`+0`).
  PositiveZero,
  /// A positive subnormal number.
  PositiveSubnormal,
  /// A positive normal number (including positive x87 pseudo-denormals).
  PositiveNormal,
  /// Positive infinity (`+∞`).
  PositiveInfinity,
}

impl FloatClass {
  /// Returns `true` if this value is of type `SignalingNan`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_signaling_nan(&self) -> bool {
    matches!(self, Self::SignalingNan)
  }

  /// Returns `true` if this value is of type `QuietNan`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_quiet_nan(&self) -> bool {
    matches!(self, Self::QuietNan)
  }

  /// Returns `true` if this value is of type `NegativeInfinity`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_negative_infinity(&self) -> bool {
    matches!(self, Self::NegativeInfinity)
  }

  /// Returns `true` if this value is of type `NegativeNormal`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_negative_normal(&self) -> bool {
    matches!(self, Self::NegativeNormal)
  }

  /// Returns `true` if this value is of type `NegativeSubnormal`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_negative_subnormal(&self) -> bool {
    matches!(self, Self::NegativeSubnormal)
  }

  /// Returns `true` if this value is of type `NegativeZero`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_negative_zero(&self) -> bool {
    matches!(self, Self::NegativeZero)
  }

  /// Returns `true` if this value is of type `PositiveZero`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_positive_zero(&self) -> bool {
    matches!(self, Self::PositiveZero)
  }

  /// Returns `true` if this value is of type `PositiveSubnormal`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_positive_subnormal(&self) -> bool {
    matches!(self, Self::PositiveSubnormal)
  }

  /// Returns `true` if this value is of type `PositiveNormal`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_positive_normal(&self) -> bool {
    matches!(self, Self::PositiveNormal)
  }

  /// Returns `true` if this value is of type `PositiveInfinity`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_positive_infinity(&self) -> bool {
    matches!(self, Self::PositiveInfinity)
  }
}

#[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
pub(crate) mod tests;
