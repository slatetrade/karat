//! How a server gets a parameter, as the bytes of its wire form in a buffer of `diesel`'s.

extern crate alloc;
// `Output` implements `std::io::Write`, and the backend feature of `diesel` links the standard
// library, so every build of this module has it, whatever the features of this crate.
#[cfg(not(feature = "std"))]
extern crate std;

use std::io::Write as _;

use self::alloc::vec;
use ::diesel::{
  backend::Backend,
  query_builder::bind_collector::RawBytesBindCollector,
  serialize::{self, IsNull, Output, ToSql},
  sql_types::{BigInt, Integer, SmallInt},
};

use super::backend::Parameter;
use crate::int::work::WorkBuf;

/// Writes the `len` bytes that `fill` puts in the place of zeros.
pub(super) fn write_bytes<DB>(
  len: usize,
  fill: impl FnOnce(&mut [u8]),
  out: &mut Output<'_, '_, DB>,
) -> serialize::Result
where
  for<'c> DB: Backend<BindCollector<'c> = RawBytesBindCollector<DB>>,
{
  // The buffer is `diesel`'s own, which only appends to it.
  let mut bytes = WorkBuf::new(vec![0u8; len]);
  fill(&mut bytes);
  out.write_all(&bytes)?;
  Ok(IsNull::No)
}

/// Writes a parameter that is no bytes. An integer is written by `diesel`'s own impl, since a
/// client library may read as many bytes as the type has, whatever the buffer holds.
pub(super) fn write<DB>(parameter: Parameter<'_>, out: &mut Output<'_, '_, DB>) -> serialize::Result
where
  for<'c> DB: Backend<BindCollector<'c> = RawBytesBindCollector<DB>>,
  i16: ToSql<SmallInt, DB>,
  i32: ToSql<Integer, DB>,
  i64: ToSql<BigInt, DB>,
{
  match parameter {
    Parameter::Text(text) => write!(out, "{text}")?,
    Parameter::I16(native) => {
      return <i16 as ToSql<SmallInt, DB>>::to_sql(&native, &mut out.reborrow());
    }
    Parameter::I32(native) => {
      return <i32 as ToSql<Integer, DB>>::to_sql(&native, &mut out.reborrow());
    }
    Parameter::I64(native) => {
      return <i64 as ToSql<BigInt, DB>>::to_sql(&native, &mut out.reborrow());
    }
  }
  Ok(IsNull::No)
}
