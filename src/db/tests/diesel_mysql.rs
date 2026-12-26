//! What the bytes of a value from MySQL or MariaDB are to `diesel`, by the code of its type.

use diesel::mysql_like::MysqlType;
use std::{format, string::String, vec::Vec};

use crate::db::{DbError, diesel::mysql::number};

/// The kind of number that `raw` is as a value whose type has the code `code`, and the number.
fn read(code: MysqlType, raw: &[u8]) -> Result<String, DbError> {
  number(code, raw).map(|number| format!("{number:?}"))
}

#[test]
fn a_code_says_what_the_bytes_are() {
  // The values of a build of either byte order.
  let rows: [(MysqlType, Vec<u8>, &str); 10] = [
    (MysqlType::Tiny, (-2_i8).to_ne_bytes().into(), "Int(-2)"),
    (MysqlType::Short, (-2_i16).to_ne_bytes().into(), "Int(-2)"),
    (MysqlType::Long, (-2_i32).to_ne_bytes().into(), "Int(-2)"),
    (
      MysqlType::LongLong,
      (-2_i64).to_ne_bytes().into(),
      "Int(-2)",
    ),
    (
      MysqlType::UnsignedTiny,
      0xfe_u8.to_ne_bytes().into(),
      "Uint(254)",
    ),
    (
      MysqlType::UnsignedShort,
      0xfffe_u16.to_ne_bytes().into(),
      "Uint(65534)",
    ),
    (
      MysqlType::UnsignedLong,
      0xffff_fffe_u32.to_ne_bytes().into(),
      "Uint(4294967294)",
    ),
    (
      MysqlType::UnsignedLongLong,
      u64::MAX.to_ne_bytes().into(),
      "Uint(18446744073709551615)",
    ),
    (MysqlType::Float, 1.5_f32.to_ne_bytes().into(), "Real(1.5)"),
    (
      MysqlType::Double,
      1.5_f64.to_ne_bytes().into(),
      "Double(1.5)",
    ),
  ];
  for (code, raw, kind) in rows {
    assert_eq!(read(code, &raw).as_deref(), Ok(kind), "{code:?}");
    assert_eq!(read(code, &raw[1..]), Err(DbError::Malformed), "{code:?}");
  }
  let decimal = read(MysqlType::Numeric, b"12.50");
  assert_eq!(decimal.as_deref(), Ok("Text(\"12.50\")"));
  let broken = read(MysqlType::Numeric, &[0xff]);
  assert_eq!(broken, Err(DbError::Malformed));
  for code in [
    MysqlType::String,
    MysqlType::Blob,
    MysqlType::Bit,
    MysqlType::Date,
  ] {
    assert_eq!(read(code, b"12345678"), Err(DbError::UnexpectedType));
  }
}
