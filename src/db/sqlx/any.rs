//! What a number is through `Any`: the integer of 16, 32 or 64 bits, or the float of 32 or 64, that
//! the driver behind it makes of the value.

use ::sqlx::{
  Any, Database, Decode, Encode, Type, ValueRef,
  any::{AnyTypeInfo, AnyTypeInfoKind, AnyValueRef},
  encode::IsNull,
  error::BoxDynError,
};

use super::refuse_null;
use crate::db::{DbError, number::Number};

/// The narrowest type of a signed integer of `bits` bits.
pub(super) fn integer(bits: u32) -> AnyTypeInfo {
  match bits {
    0..=16 => <i16 as Type<Any>>::type_info(),
    17..=32 => <i32 as Type<Any>>::type_info(),
    _ => <i64 as Type<Any>>::type_info(),
  }
}

/// The type of a float.
pub(super) fn float() -> AnyTypeInfo {
  <f64 as Type<Any>>::type_info()
}

pub(super) fn is_integer(ty: &AnyTypeInfo) -> bool {
  ty.kind().is_integer()
}

pub(super) fn is_float(ty: &AnyTypeInfo) -> bool {
  matches!(ty.kind(), AnyTypeInfoKind::Real | AnyTypeInfoKind::Double)
}

/// The number in `value`.
pub(super) fn number<'r>(value: AnyValueRef<'r>) -> Result<Number<'r>, BoxDynError> {
  refuse_null(&value)?;
  let kind = value.type_info().kind();
  Ok(match kind {
    AnyTypeInfoKind::SmallInt | AnyTypeInfoKind::Integer | AnyTypeInfoKind::BigInt => {
      <i64 as Decode<'r, Any>>::decode(value)?.into()
    }
    // An `f64` takes it too, and then 0.01 is 0.009999999776482582.
    AnyTypeInfoKind::Real => <f32 as Decode<'r, Any>>::decode(value)?.into(),
    AnyTypeInfoKind::Double => <f64 as Decode<'r, Any>>::decode(value)?.into(),
    _ => return Err(DbError::UnexpectedType.into()),
  })
}

/// Writes an integer of `bits` bits in its narrowest type.
pub(super) fn write(
  word: i64,
  bits: u32,
  buf: &mut <Any as Database>::ArgumentBuffer,
) -> Result<IsNull, BoxDynError> {
  match bits {
    0..=16 => <i16 as Encode<'_, Any>>::encode(word as i16, buf),
    17..=32 => <i32 as Encode<'_, Any>>::encode(word as i32, buf),
    _ => <i64 as Encode<'_, Any>>::encode(word, buf),
  }
}
