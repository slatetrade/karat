//! `schemars` (`1`, `no_std` + `alloc`, `target_has_atomic = "ptr"`) JSON Schema implementations
//! for karat's types.
//!
//! Every schema matches karat's canonical `serde` serialization output regardless of
//! `generator.contract()`:
//!
//! - [`Decimal`]: `"type": "string"` with an exact bounded decimal regex handling `I == 0`,
//!   `F == 0`, and general `(I, F)`, plus `"x-rust-type": "karat::Decimal"` and
//!   `"x-karat-digits"`. Signed and unsigned schemas carry distinct names and IDs.
//! - [`Scaled`]: `"type": "string"` with bounded integral digits and unbounded fractional digits
//!   `(\.[0-9]+)?`, plus `"x-rust-type": "karat::Scaled"` and `"x-karat-digits"`.
//! - [`FixedBits`], [`FixedBytes`], and [`FixedHash`]: `"type": "string"` matching `"^0x$"` at
//!   zero bits or `"^0x[0-9a-fA-F]{2*BYTES}$"` with exact `minLength` and `maxLength`.
//! - [`Uint`], [`Int`], [`NonZeroUint`], and [`NonZeroInt`]: `"type": "integer"` with exact
//!   `minimum` / `maximum` up to 64 bits (`not: {"const": 0}` on signed non-zero `>= 2` bits,
//!   `[-1, -1]` on 1-bit signed non-zero, and `false` at 0 bits for non-zero),
//!   `"type": "integer"` with `format: "uint128"` / `"int128"` for 65..=128 bits, and
//!   `"type": "string"` with exact decimal regexes above 128 bits.
//! - [`Rounded`], [`Wrapping`], and [`Saturating`]: transparent delegation to the inner type.
//! - [`RoundingMode`]: `"type": "string"` enum matching karat's lowercase `serde` variant names.

extern crate alloc;

use self::alloc::{borrow::Cow, format};
use ::schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use crate::{
  BytesRepr, Decimal, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedDecimal, FixedHash, Int,
  IntRepr, Layout, NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr, Rounded, RoundingMode,
  Saturating, Scaled, Storage, Uint, UintRepr, Wrapping,
};

/// Builds the JSON Schema for a fixed-point decimal (`Decimal` or `Scaled`).
fn decimal_schema(integral: u32, fraction: u32, digits: u32, signed: bool, scaled: bool) -> Schema {
  let sign = if signed { "-?" } else { "" };
  let pattern = if scaled {
    if integral == 0 {
      format!(r"^{sign}0(\.[0-9]+)?$")
    } else {
      format!(r"^{sign}[0-9]{{1,{integral}}}(\.[0-9]+)?$")
    }
  } else if integral == 0 {
    format!(r"^{sign}0(\.[0-9]{{1,{fraction}}})?$")
  } else if fraction == 0 {
    format!(r"^{sign}[0-9]{{1,{integral}}}$")
  } else {
    format!(r"^{sign}[0-9]{{1,{integral}}}(\.[0-9]{{1,{fraction}}})?$")
  };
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
/// `FixedBytes`, or `FixedHash`).
fn fixed_hex_schema(bits: u32) -> Schema {
  if bits == 0 {
    return json_schema!({
      "type": "string",
      "pattern": "^0x$",
      "minLength": 2,
      "maxLength": 2,
    });
  }
  let hex_digits = u64::from(bits.div_ceil(8)) * 2;
  let len = 2 + hex_digits;
  let pattern = format!("^0x[0-9a-fA-F]{{{hex_digits}}}$");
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
    }),
    _ => json_schema!({
      "type": "string",
      "pattern": "^[0-9]+$",
    }),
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
    65..=128 => json_schema!({
      "type": "integer",
      "format": "int128",
    }),
    _ => json_schema!({
      "type": "string",
      "pattern": "^-?[0-9]+$",
    }),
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
    }),
    _ => json_schema!({
      "type": "string",
      "pattern": "^[1-9][0-9]*$",
    }),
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
    65..=128 => json_schema!({
      "type": "integer",
      "format": "int128",
      "not": { "const": 0 },
    }),
    _ => json_schema!({
      "type": "string",
      "pattern": "^-?[1-9][0-9]*$",
    }),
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
