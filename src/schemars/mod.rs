//! `schemars` (`1`, `no_std` + `alloc`, `target_has_atomic = "ptr"`) JSON Schema implementations
//! for karat's types.
//!
//! Every schema matches karat's canonical `serde` serialization output regardless of
//! `generator.contract()`:
//!
//! - [`Decimal`]: `"type": "string"` with an exact bounded decimal regex handling `I == 0`,
//!   `F == 0`, and general `(I, F)`, plus `"x-rust-type": "karat::Decimal"` and
//!   `"x-karat-digits"`. Signed and unsigned schemas carry distinct names and IDs.
//! - [`Scaled`]: the same, with any number of zeros after the `F` fraction digits,
//!   `(\.[0-9]{1,F}0*)?`, plus `"x-rust-type": "karat::Scaled"` and `"x-karat-digits"`. The only
//!   text that passes and does not read has more than 65535 fraction digits.
//! - [`DynamicDecimal`](crate::DynamicDecimal) (including `GrowableDecimal`): `"type": "string"`
//!   with a description, `maxLength` matching the longest `Display` string, and a pattern matching
//!   every canonical `serde` (`Display`) string including exponent notation
//!   (`^-?(0\.0*[0-9]{1,D}|[0-9]{1,D}(\.[0-9]{1,D-1}|e-?[0-9]{1,10})?)$` for signed rows, without
//!   `-?` for unsigned rows), plus `"x-rust-type": "karat::DynamicDecimal"` and
//!   `"x-karat-digits"`. Above 1000 digits, where some validators take no count, it is
//!   `^-?[0-9]+(\.[0-9]+|e-?[0-9]{1,10})?$`. The only texts that pass and do not read have more
//!   than `D` digits on the two sides of the point together, as `10.0` for two digits, an exponent
//!   of ten digits whose scale is no `i32`, or, above 1000 digits, more than `D` of them. Signed
//!   (including `GrowableDecimal`) and unsigned schemas carry distinct names
//!   (`DynamicDecimal_{D}`, `UnsignedDynamicDecimal_{D}`) and IDs.
//! - [`FixedBits`], [`FixedBytes`], and [`FixedHash`]: `"type": "string"` matching `"^0x$"` at
//!   zero bits or `"^0x[0-9a-fA-F]*$"`, whose first digits are bounded for a width that is no
//!   multiple of 8, with exact `minLength` and `maxLength`.
//! - [`Uint`], [`Int`], [`NonZeroUint`], and [`NonZeroInt`]: `"type": "integer"` with exact
//!   `minimum` / `maximum` up to 64 bits (`not: {"const": 0}` on signed non-zero `>= 2` bits,
//!   `[-1, -1]` on 1-bit signed non-zero, and `false` at 0 bits for non-zero). Above 64 bits a
//!   schema gives the digits of the largest magnitude, and not its value: for 65..=128 bits as the
//!   exclusive bounds of `"type": "integer"` with `format: "uint128"` / `"int128"`, powers of ten,
//!   and above 128 bits in the pattern and the `maxLength` of a decimal `"type": "string"`.
//! - [`Float`]: `"type": "number"` with `"format": "float"` for a format that an `f32` holds, whose
//!   `minimum` and `maximum` are the numbers that JSON has for the ends of the range, and
//!   `"type": "string"` with the pattern of the text for the others. The only texts that pass and
//!   do not read are beyond the range: they have the exponent of the largest value and a larger
//!   significand, or more than 4932 digits before the point.
//! - [`Rounded`], [`Wrapping`], and [`Saturating`]: transparent delegation to the inner type.
//! - [`RoundingMode`]: `"type": "string"` enum matching karat's lowercase `serde` variant names.
//!
//! The patterns are written for ECMA-262, the dialect that JSON Schema names, where `$` is the end
//! of the text. In Python `$` also matches before a last line feed, which karat does not read.

extern crate alloc;

mod dynamic;

use self::alloc::{borrow::Cow, format};
use ::schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use crate::{
  BinaryFloat, BytesRepr, Decimal, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedDecimal,
  FixedHash, Float, FloatLayout, FloatRepr, Int, IntRepr, Layout, NonZeroInt, NonZeroIntRepr,
  NonZeroUint, NonZeroUintRepr, Rounded, RoundingMode, Saturating, Scaled, Storage, Uint, UintRepr,
  Wrapping,
};

/// Builds the JSON Schema for a fixed-point decimal (`Decimal` or `Scaled`).
fn decimal_schema(integral: u32, fraction: u32, digits: u32, signed: bool, scaled: bool) -> Schema {
  let sign = if signed { "-?" } else { "" };
  let before = if integral == 0 {
    Cow::Borrowed("0")
  } else {
    Cow::Owned(format!("[0-9]{{1,{integral}}}"))
  };
  // A `Scaled` shows zeros beyond the digits of its type, and no other digit there.
  let after = match (fraction, scaled) {
    (0, false) => Cow::Borrowed(""),
    (0, true) => Cow::Borrowed(r"(\.0+)?"),
    (_, false) => Cow::Owned(format!(r"(\.[0-9]{{1,{fraction}}})?")),
    (_, true) => Cow::Owned(format!(r"(\.[0-9]{{1,{fraction}}}0*)?")),
  };
  let pattern = format!("^{sign}{before}{after}$");
  let rust_type = if scaled {
    "karat::Scaled"
  } else {
    "karat::Decimal"
  };
  json_schema!({
    "type": "string",
    "pattern": pattern,
    "x-rust-type": rust_type,
    "x-karat-digits": {
      "integral": integral,
      "fraction": fraction,
      "digits": digits,
      "signed": signed,
    },
  })
}

/// Builds the JSON Schema for a fixed-width `0x`-prefixed hexadecimal string (`FixedBits`,
/// `FixedBytes`, or `FixedHash`). The lengths count the digits, and not the pattern: some
/// validators take no repeat count above 1000.
fn fixed_hex_schema(bits: u32) -> Schema {
  let len = 2 + 2 * u64::from(bits.div_ceil(8));
  // The first digits of a partial width, whose unused bits are zero.
  let first = match bits % 8 {
    0 => "",
    1 => "0[01]",
    2 => "0[0-3]",
    3 => "0[0-7]",
    4 => "0",
    5 => "[01]",
    6 => "[0-3]",
    _ => "[0-7]",
  };
  let pattern = if bits == 0 {
    Cow::Borrowed("^0x$")
  } else {
    Cow::Owned(format!("^0x{first}[0-9a-fA-F]*$"))
  };
  json_schema!({
    "type": "string",
    "pattern": pattern,
    "minLength": len,
    "maxLength": len,
  })
}

/// Returns exact `(min, max)` bounds for a signed integer of `0..=64` bits.
fn signed_bounds_le64(bits: u32) -> (i64, i64) {
  match bits {
    0 => (0, 0),
    1 => (-1, 0),
    64 => (i64::MIN, i64::MAX),
    _ => {
      let half = 1i64 << (bits - 1);
      (-half, half - 1)
    }
  }
}

/// The decimal digits of `2^bits - 1`, and of `2^bits`.
const fn digits_of_bits(bits: u32) -> u32 {
  // `log10(2) * 2^64`, rounded down, which gives the exact count for every `u32`.
  const LOG10_2: u128 = 5_553_023_288_523_357_132;
  ((bits as u128 * LOG10_2) >> 64) as u32 + 1
}

/// `10^digits` for an integer of 65 to 128 bits, whose largest value has 20 to 39 digits. JSON has
/// it as `1e20` to `1e39`: a `serde_json` number holds no integer above 64 bits.
fn power_of_ten(digits: u32) -> f64 {
  const POWERS: [f64; 20] = [
    1e20, 1e21, 1e22, 1e23, 1e24, 1e25, 1e26, 1e27, 1e28, 1e29, 1e30, 1e31, 1e32, 1e33, 1e34, 1e35,
    1e36, 1e37, 1e38, 1e39,
  ];
  POWERS[digits as usize - 20]
}

/// Builds the JSON Schema for an integer above 128 bits, a string of up to `digits` digits after
/// the sign of a `signed` one, without a leading zero if `nonzero`. The pattern counts them up to
/// 1000, above which some validators take no count, and the length counts them at every width.
fn wide_integer_schema(digits: u32, signed: bool, nonzero: bool) -> Schema {
  let sign = if signed { "-?" } else { "" };
  let pattern = match (nonzero, digits <= 1000) {
    (false, true) => format!("^{sign}[0-9]{{1,{digits}}}$"),
    (false, false) => format!("^{sign}[0-9]+$"),
    (true, true) => format!("^{sign}[1-9][0-9]{{0,{}}}$", digits - 1),
    (true, false) => format!("^{sign}[1-9][0-9]*$"),
  };
  json_schema!({
    "type": "string",
    "pattern": pattern,
    "maxLength": digits + u32::from(signed),
  })
}

/// Builds the JSON Schema for `Uint<B, R>`.
fn uint_schema(bits: u32) -> Schema {
  match bits {
    0..=64 => {
      let max = match bits {
        0 => 0u64,
        64 => u64::MAX,
        _ => (1u64 << bits) - 1,
      };
      json_schema!({
        "type": "integer",
        "minimum": 0u64,
        "maximum": max,
      })
    }
    65..=128 => json_schema!({
      "type": "integer",
      "format": "uint128",
      "minimum": 0u64,
      "exclusiveMaximum": power_of_ten(digits_of_bits(bits)),
    }),
    _ => wide_integer_schema(digits_of_bits(bits), false, false),
  }
}

/// Builds the JSON Schema for `Int<B, R>`.
fn int_schema(bits: u32) -> Schema {
  match bits {
    0..=64 => {
      let (min, max) = signed_bounds_le64(bits);
      json_schema!({
        "type": "integer",
        "minimum": min,
        "maximum": max,
      })
    }
    65..=128 => {
      let limit = power_of_ten(digits_of_bits(bits - 1));
      json_schema!({
        "type": "integer",
        "format": "int128",
        "exclusiveMinimum": -limit,
        "exclusiveMaximum": limit,
      })
    }
    _ => wide_integer_schema(digits_of_bits(bits - 1), true, false),
  }
}

/// Builds the JSON Schema for `NonZeroUint<B, R>`.
fn nonzero_uint_schema(bits: u32) -> Schema {
  match bits {
    0 => Schema::from(false),
    1..=64 => {
      let max = if bits == 64 {
        u64::MAX
      } else {
        (1u64 << bits) - 1
      };
      json_schema!({
        "type": "integer",
        "minimum": 1u64,
        "maximum": max,
      })
    }
    65..=128 => json_schema!({
      "type": "integer",
      "format": "uint128",
      "minimum": 1u64,
      "exclusiveMaximum": power_of_ten(digits_of_bits(bits)),
    }),
    _ => wide_integer_schema(digits_of_bits(bits), false, true),
  }
}

/// Builds the JSON Schema for `NonZeroInt<B, R>`.
fn nonzero_int_schema(bits: u32) -> Schema {
  match bits {
    0 => Schema::from(false),
    1 => json_schema!({
      "type": "integer",
      "minimum": -1i64,
      "maximum": -1i64,
    }),
    2..=64 => {
      let (min, max) = signed_bounds_le64(bits);
      json_schema!({
        "type": "integer",
        "minimum": min,
        "maximum": max,
        "not": { "const": 0 },
      })
    }
    65..=128 => {
      let limit = power_of_ten(digits_of_bits(bits - 1));
      json_schema!({
        "type": "integer",
        "format": "int128",
        "exclusiveMinimum": -limit,
        "exclusiveMaximum": limit,
        "not": { "const": 0 },
      })
    }
    _ => wide_integer_schema(digits_of_bits(bits - 1), true, true),
  }
}

// ============================================================================
// `Decimal` and `Scaled`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(all(feature = "schemars", target_has_atomic = "ptr"))))]
impl<I, F, R> JsonSchema for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  fn schema_name() -> Cow<'static, str> {
    let prefix = if R::SIGNED {
      "Decimal"
    } else {
      "UnsignedDecimal"
    };
    Cow::Owned(format!("{prefix}_{}_{}", Self::INTEGRAL, Self::FRACTION))
  }

  fn schema_id() -> Cow<'static, str> {
    let sign = if R::SIGNED { "signed" } else { "unsigned" };
    Cow::Owned(format!(
      "karat::Decimal<{}, {}, {sign}>",
      Self::INTEGRAL,
      Self::FRACTION
    ))
  }

  fn json_schema(_: &mut SchemaGenerator) -> Schema {
    decimal_schema(
      Self::INTEGRAL,
      Self::FRACTION,
      Self::DIGITS,
      R::SIGNED,
      false,
    )
  }
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "schemars", target_has_atomic = "ptr"))))]
impl<D> JsonSchema for Scaled<D>
where
  D: FixedDecimal,
{
  fn schema_name() -> Cow<'static, str> {
    let prefix = if D::SIGNED {
      "ScaledDecimal"
    } else {
      "UnsignedScaledDecimal"
    };
    Cow::Owned(format!("{prefix}_{}_{}", D::INTEGRAL, D::FRACTION))
  }

  fn schema_id() -> Cow<'static, str> {
    let sign = if D::SIGNED { "signed" } else { "unsigned" };
    Cow::Owned(format!(
      "karat::Scaled<{}, {}, {sign}>",
      D::INTEGRAL,
      D::FRACTION
    ))
  }

  fn json_schema(_: &mut SchemaGenerator) -> Schema {
    decimal_schema(D::INTEGRAL, D::FRACTION, D::DIGITS, D::SIGNED, true)
  }
}

// ============================================================================
// `FixedBits`, `FixedBytes`, and `FixedHash`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(all(feature = "schemars", target_has_atomic = "ptr"))))]
impl<B, R> JsonSchema for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  fn schema_name() -> Cow<'static, str> {
    Cow::Owned(format!("FixedBits_{}", B::U32))
  }

  fn schema_id() -> Cow<'static, str> {
    Cow::Owned(format!("karat::FixedBits<{}>", B::U32))
  }

  fn json_schema(_: &mut SchemaGenerator) -> Schema {
    fixed_hex_schema(B::U32)
  }
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "schemars", target_has_atomic = "ptr"))))]
impl<B, R> JsonSchema for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  fn schema_name() -> Cow<'static, str> {
    Cow::Owned(format!("FixedBytes_{}", B::U32))
  }

  fn schema_id() -> Cow<'static, str> {
    Cow::Owned(format!("karat::FixedBytes<{}>", B::U32))
  }

  fn json_schema(_: &mut SchemaGenerator) -> Schema {
    fixed_hex_schema(B::U32)
  }
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "schemars", target_has_atomic = "ptr"))))]
impl<B, R> JsonSchema for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  fn schema_name() -> Cow<'static, str> {
    Cow::Owned(format!("FixedHash_{}", B::U32))
  }

  fn schema_id() -> Cow<'static, str> {
    Cow::Owned(format!("karat::FixedHash<{}>", B::U32))
  }

  fn json_schema(_: &mut SchemaGenerator) -> Schema {
    fixed_hex_schema(B::U32)
  }
}

// ============================================================================
// `Uint`, `Int`, `NonZeroUint`, and `NonZeroInt`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(all(feature = "schemars", target_has_atomic = "ptr"))))]
impl<B, R> JsonSchema for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  fn schema_name() -> Cow<'static, str> {
    Cow::Owned(format!("Uint_{}", B::U32))
  }

  fn schema_id() -> Cow<'static, str> {
    Cow::Owned(format!("karat::Uint<{}>", B::U32))
  }

  fn json_schema(_: &mut SchemaGenerator) -> Schema {
    uint_schema(B::U32)
  }
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "schemars", target_has_atomic = "ptr"))))]
impl<B, R> JsonSchema for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  fn schema_name() -> Cow<'static, str> {
    Cow::Owned(format!("Int_{}", B::U32))
  }

  fn schema_id() -> Cow<'static, str> {
    Cow::Owned(format!("karat::Int<{}>", B::U32))
  }

  fn json_schema(_: &mut SchemaGenerator) -> Schema {
    int_schema(B::U32)
  }
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "schemars", target_has_atomic = "ptr"))))]
impl<B, R> JsonSchema for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  fn schema_name() -> Cow<'static, str> {
    Cow::Owned(format!("NonZeroUint_{}", B::U32))
  }

  fn schema_id() -> Cow<'static, str> {
    Cow::Owned(format!("karat::NonZeroUint<{}>", B::U32))
  }

  fn json_schema(_: &mut SchemaGenerator) -> Schema {
    nonzero_uint_schema(B::U32)
  }
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "schemars", target_has_atomic = "ptr"))))]
impl<B, R> JsonSchema for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  fn schema_name() -> Cow<'static, str> {
    Cow::Owned(format!("NonZeroInt_{}", B::U32))
  }

  fn schema_id() -> Cow<'static, str> {
    Cow::Owned(format!("karat::NonZeroInt<{}>", B::U32))
  }

  fn json_schema(_: &mut SchemaGenerator) -> Schema {
    nonzero_int_schema(B::U32)
  }
}

// ============================================================================
// `Float`
// ============================================================================

/// The texts of [`f80`](crate::f80) and [`f128`](crate::aliases::f128): those of `{:?}`, with any
/// number of digits. An exponent is at most the 4932 of their largest values.
const FLOAT_TEXT: &str = concat!(
  r"^(NaN|-?(inf|[0-9]+(\.[0-9]+)?(e-[0-9]+)?|[0-9](\.[0-9]+)?",
  r"e([0-9]{1,3}|[1-3][0-9]{3}|4[0-8][0-9]{2}|49[0-2][0-9]|493[0-2])))$",
);

/// Builds the JSON Schema for a float that is written as an `f32`, whose largest value is `max`.
fn float_schema(max: f32) -> Schema {
  // The number that JSON has for `max`: its shortest digits, which can name one a little above it.
  let bound = format!("{max:?}").parse::<f64>().unwrap_or(f64::from(max));
  json_schema!({
    "type": "number",
    "format": "float",
    "minimum": -bound,
    "maximum": bound,
  })
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "schemars", target_has_atomic = "ptr"))))]
impl<E, M, C, R> JsonSchema for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  fn schema_name() -> Cow<'static, str> {
    let bits = <Self as BinaryFloat>::BITS;
    let exponent = <Self as BinaryFloat>::EXPONENT_BITS;
    let significand = <Self as BinaryFloat>::SIGNIFICAND_BITS;
    // The aliases: one of 8 bits or fewer names both fields, and `bf16` is as wide as `f16`.
    match (bits, exponent) {
      (16, 8) => Cow::Borrowed("Bf16"),
      (..=8, _) => Cow::Owned(format!("F{bits}E{exponent}M{significand}")),
      _ => Cow::Owned(format!("F{bits}")),
    }
  }

  fn schema_id() -> Cow<'static, str> {
    Cow::Owned(format!("karat::{}", Self::schema_name()))
  }

  fn json_schema(_: &mut SchemaGenerator) -> Schema {
    if Self::IN_F32 {
      float_schema(BinaryFloat::to_f32(&<Self as BinaryFloat>::MAX))
    } else {
      json_schema!({
        "type": "string",
        "pattern": FLOAT_TEXT,
      })
    }
  }
}

// ============================================================================
// Transparent wrappers (`Rounded`, `Wrapping`, `Saturating`) and `RoundingMode`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(all(feature = "schemars", target_has_atomic = "ptr"))))]
impl<D, P> JsonSchema for Rounded<D, P>
where
  D: JsonSchema,
{
  #[inline]
  fn inline_schema() -> bool {
    D::inline_schema()
  }

  #[inline]
  fn schema_name() -> Cow<'static, str> {
    D::schema_name()
  }

  #[inline]
  fn schema_id() -> Cow<'static, str> {
    D::schema_id()
  }

  #[inline]
  fn json_schema(generator: &mut SchemaGenerator) -> Schema {
    D::json_schema(generator)
  }
}

macro_rules! wrapper_schemars {
  ($($wrapper:ident),+ $(,)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(all(feature = "schemars", target_has_atomic = "ptr"))))]
    impl<T> JsonSchema for $wrapper<T>
    where
      T: JsonSchema,
    {
      #[inline]
      fn inline_schema() -> bool {
        T::inline_schema()
      }

      #[inline]
      fn schema_name() -> Cow<'static, str> {
        T::schema_name()
      }

      #[inline]
      fn schema_id() -> Cow<'static, str> {
        T::schema_id()
      }

      #[inline]
      fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        T::json_schema(generator)
      }
    }
  )+};
}

wrapper_schemars!(Wrapping, Saturating);

#[cfg_attr(docsrs, doc(cfg(all(feature = "schemars", target_has_atomic = "ptr"))))]
impl JsonSchema for RoundingMode {
  #[inline]
  fn schema_name() -> Cow<'static, str> {
    Cow::Borrowed("RoundingMode")
  }

  #[inline]
  fn schema_id() -> Cow<'static, str> {
    Cow::Borrowed("karat::RoundingMode")
  }

  fn json_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
      "type": "string",
      "enum": [
        "up",
        "down",
        "ceiling",
        "floor",
        "halfup",
        "halfdown",
        "halfeven",
        "up05",
      ],
    })
  }
}
