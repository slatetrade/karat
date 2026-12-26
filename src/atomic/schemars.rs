//! The JSON Schema of [`Atomic`], which `serde` writes and reads as its value.

extern crate alloc;

use self::alloc::borrow::Cow;

use ::schemars::{JsonSchema, Schema, SchemaGenerator};

use super::{Atomic, AtomicValue};

#[cfg_attr(docsrs, doc(cfg(all(feature = "schemars", target_has_atomic = "ptr"))))]
impl<T: AtomicValue + JsonSchema> JsonSchema for Atomic<T> {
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
