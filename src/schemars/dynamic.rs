//! `schemars` JSON Schema implementation for [`DynamicDecimal`] (including `GrowingDecimal`).

use super::alloc::{borrow::Cow, format};
use ::schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use crate::{DynamicDecimal, VariableScale, decimal::DynamicSealed};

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
    let prefix = if <Self as DynamicSealed>::IS_GROWING {
      "GrowableDecimal"
    } else if <Self as VariableScale>::SIGNED {
      "DynamicDecimal"
    } else {
      "UnsignedDynamicDecimal"
    };
    Cow::Owned(format!("{prefix}_{}", <Self as VariableScale>::DIGITS))
  }

  fn schema_id() -> Cow<'static, str> {
    if <Self as DynamicSealed>::IS_GROWING {
      return Cow::Owned(format!(
        "karat::GrowableDecimal<{}>",
        <Self as VariableScale>::DIGITS
      ));
    }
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
    let is_growing = <Self as DynamicSealed>::IS_GROWING;
    let signed = <Self as VariableScale>::SIGNED;
    let digits = <Self as VariableScale>::DIGITS;
    let pattern = if signed {
      SIGNED_DYNAMIC_PATTERN
    } else {
      UNSIGNED_DYNAMIC_PATTERN
    };
    let description = if is_growing {
      format!(
        "Signed growable decimal string with up to {digits} coefficient digits and a run-time i32 scale (plain or exponent notation)."
      )
    } else if signed {
      format!(
        "Signed decimal string with up to {digits} coefficient digits and a run-time i32 scale (plain or exponent notation)."
      )
    } else {
      format!(
        "Unsigned decimal string with up to {digits} coefficient digits and a run-time i32 scale (plain or exponent notation)."
      )
    };
    let rust_type = if is_growing {
      "karat::GrowableDecimal"
    } else {
      "karat::DynamicDecimal"
    };
    json_schema!({
      "type": "string",
      "description": description,
      "pattern": pattern,
      "x-rust-type": rust_type,
      "x-karat-digits": {
        "digits": digits,
        "signed": signed,
      },
    })
  }
}
