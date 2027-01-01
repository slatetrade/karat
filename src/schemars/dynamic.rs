//! `schemars` JSON Schema implementation for [`DynamicDecimal`] (including `GrowingDecimal`).

use super::alloc::{borrow::Cow, format};
use ::schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use crate::{DynamicDecimal, VariableScale, decimal::dynamic_longest_text};

/// Pattern matching every signed [`DynamicDecimal`] / `GrowingDecimal` `Display` (`serde`) text,
/// including plain fixed-point strings and lowercase scientific exponent notation.
const SIGNED_DYNAMIC_PATTERN: &str = r"^-?[0-9]+(\.[0-9]+)?(e-?[0-9]+)?$";

/// Pattern matching every unsigned [`DynamicDecimal`] `Display` (`serde`) text, including plain
/// fixed-point strings and lowercase scientific exponent notation.
const UNSIGNED_DYNAMIC_PATTERN: &str = r"^[0-9]+(\.[0-9]+)?(e-?[0-9]+)?$";

#[cfg_attr(docsrs, doc(cfg(all(feature = "schemars", target_has_atomic = "ptr"))))]
impl<D, R> JsonSchema for DynamicDecimal<D, R>
where
  Self: VariableScale,
{
  fn schema_name() -> Cow<'static, str> {
    let prefix = if <Self as VariableScale>::SIGNED {
      "DynamicDecimal"
    } else {
      "UnsignedDynamicDecimal"
    };
    Cow::Owned(format!("{prefix}_{}", <Self as VariableScale>::DIGITS))
  }

  fn schema_id() -> Cow<'static, str> {
    let sign = if <Self as VariableScale>::SIGNED {
      "signed"
    } else {
      "unsigned"
    };
    Cow::Owned(format!(
      "karat::DynamicDecimal<{}, {sign}>",
      <Self as VariableScale>::DIGITS
    ))
  }

  fn json_schema(_: &mut SchemaGenerator) -> Schema {
    let signed = <Self as VariableScale>::SIGNED;
    let digits = <Self as VariableScale>::DIGITS;
    let pattern = if signed {
      SIGNED_DYNAMIC_PATTERN
    } else {
      UNSIGNED_DYNAMIC_PATTERN
    };
    let description = if signed {
      format!(
        "Signed decimal string with up to {digits} coefficient digits and a run-time i32 scale (plain or exponent notation)."
      )
    } else {
      format!(
        "Unsigned decimal string with up to {digits} coefficient digits and a run-time i32 scale (plain or exponent notation)."
      )
    };
    let max_length = dynamic_longest_text(digits) - u32::from(!signed);
    json_schema!({
      "type": "string",
      "description": description,
      "pattern": pattern,
      "maxLength": max_length,
      "x-rust-type": "karat::DynamicDecimal",
      "x-karat-digits": {
        "digits": digits,
        "signed": signed,
      },
    })
  }
}
