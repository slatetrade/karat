//! `serde` string serialization and deserialization for [`DynamicDecimal`].
//!
//! Every [`VariableScale`] storage serializes as its exact `Display` string (preserving both
//! coefficient and scale) and deserializes only from a string through the default parser, across
//! both human-readable and binary formats.

use serde_core::{Deserialize, Deserializer, Serialize, Serializer};

use super::{DynamicDecimal, VariableScale};

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<D, R> Serialize for DynamicDecimal<D, R>
where
  Self: VariableScale,
{
  /// Serializes the decimal as its exact [`Display`](core::fmt::Display) string in every format,
  /// preserving both coefficient and scale.
  #[inline]
  fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
    s.collect_str(self)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<'de, D, R> Deserialize<'de> for DynamicDecimal<D, R>
where
  Self: VariableScale,
{
  /// Deserializes a finite decimal from a string in every format, preserving exact coefficient and
  /// scale under the default parser limits.
  ///
  /// Non-string inputs (such as numbers, maps, or byte strings) are rejected with the fixed message
  /// `expected a decimal value as a string`, and rejected strings report their
  /// [`DynamicDecimalError`](super::DynamicDecimalError) without echoing input.
  #[inline]
  fn deserialize<Ds: Deserializer<'de>>(d: Ds) -> Result<Self, Ds::Error> {
    crate::serde::read_str(d, "a decimal value as a string", str::parse::<Self>)
  }
}
