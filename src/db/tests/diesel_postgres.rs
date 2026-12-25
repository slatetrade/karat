//! What the bytes of a value from PostgreSQL are to `diesel`, by the OID of its type.

use std::{format, string::String};

use crate::db::{
  DbError,
  diesel::postgres::{is_bytes, is_text, number},
};

/// The kind of number that `raw` is as a value of the type `oid`, and the number.
fn read(oid: u32, raw: &[u8]) -> Result<String, DbError> {
  number(oid, raw).map(|number| format!("{number:?}"))
}

/// The OIDs of each type, of its array and of its range are those in `pg_type.dat` of the server.
#[test]
fn an_oid_says_what_the_bytes_are() {
  let rows: [(&[u32], &[u8], &str); 5] = [
    (&[21, 1005], &[0xff, 0xfe], "Int(-2)"),
    (&[23, 1007, 3904], &[0xff, 0xff, 0xff, 0xfe], "Int(-2)"),
    (
      &[20, 1016, 3926],
      &[0, 0, 0, 1, 0, 0, 0, 2],
      "Int(4294967298)",
    ),
    (&[700, 1021], &[0x3f, 0xc0, 0, 0], "Real(1.5)"),
    (&[701, 1022], &[0x3f, 0xf8, 0, 0, 0, 0, 0, 0], "Double(1.5)"),
  ];
  for (oids, raw, kind) in rows {
    for &oid in oids {
      assert_eq!(read(oid, raw).as_deref(), Ok(kind), "{oid}");
      assert_eq!(read(oid, &raw[1..]), Err(DbError::Malformed), "{oid}");
    }
  }
  // A `NUMERIC` has its length in it, which its reader looks at.
  for oid in [1700, 1231, 3906] {
    let raw = read(oid, &[0, 1]);
    assert_eq!(raw.as_deref(), Ok("Numeric([0, 1])"), "{oid}");
  }
  for oid in [17, 1001] {
    assert!(is_bytes(oid) && !is_text(oid), "{oid}");
  }
  for oid in [25, 1009, 1043, 1015] {
    assert!(is_text(oid) && !is_bytes(oid), "{oid}");
  }
  // `bool`, `"char"`, `name`, `oid`, `money`, `char(n)`, `bit(n)`, `jsonb`, and a type of a user.
  for oid in [16, 18, 19, 26, 790, 1042, 1560, 3802, 16_384] {
    assert_eq!(read(oid, &[0; 4]), Err(DbError::UnexpectedType), "{oid}");
    assert!(!is_bytes(oid) && !is_text(oid), "{oid}");
  }
}
