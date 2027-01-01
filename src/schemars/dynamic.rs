//! `schemars` JSON Schema implementation for [`DynamicDecimal`] (including `GrowableDecimal`).

use super::alloc::{borrow::Cow, format, string::String};
use ::schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use crate::{DynamicDecimal, VariableScale, decimal::longest_text};

/// The pattern of every `Display` text of up to `digits` coefficient digits. It counts them up to
/// 1000, above which some validators take no count.
fn dynamic_pattern(digits: u32, signed: bool) -> String {
  let sign = if signed { "-?" } else { "" };
  if digits > 1000 {
    return format!(r"^{sign}[0-9]+(\.[0-9]+|e-?[0-9]{{1,10}})?$");
  }
  // One digit has no point behind it, except as `0.`.
  let point = if digits > 1 {
    format!(r"\.[0-9]{{1,{}}}|", digits - 1)
  } else {
    String::new()
  };
  format!(r"^{sign}(0\.0*[0-9]{{1,{digits}}}|[0-9]{{1,{digits}}}({point}e-?[0-9]{{1,10}})?)$")
}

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
    let pattern = dynamic_pattern(digits, signed);
    let description = if signed {
      format!(
        "Signed decimal string with up to {digits} coefficient digits and a run-time i32 scale (plain or exponent notation)."
      )
    } else {
      format!(
        "Unsigned decimal string with up to {digits} coefficient digits and a run-time i32 scale (plain or exponent notation)."
      )
    };
    let max_length = longest_text(digits) - u32::from(!signed);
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
