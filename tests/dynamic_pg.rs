//! Integration tests for `DynamicDecimal` through `postgres-types` (`0.2`).
#![cfg(feature = "postgres-types")]

use ::postgres_types::{FromSql, IsNull, ToSql, Type, WasNull, WrongType, private::BytesMut};
use karat::{
  DynamicDecimal, Int,
  aliases::{D18, D28},
  db::DbError,
  typenum::{U18, U28, U96, U308},
  u1024,
};

fn assert_db_err<T>(ty: &Type, raw: &[u8], expected: DbError)
where
  T: for<'a> FromSql<'a> + core::fmt::Debug,
{
  let err = T::from_sql(ty, raw).expect_err("expected DbError");
  assert_eq!(err.downcast_ref::<DbError>(), Some(&expected));
}

fn expect_to_sql_err(
  result: Result<IsNull, Box<dyn std::error::Error + Sync + Send>>,
) -> Box<dyn std::error::Error + Sync + Send> {
  match result {
    Ok(_) => panic!("expected ToSql error"),
    Err(err) => err,
  }
}

#[test]
fn literal_wire_round_trip_and_hidden_digit_rejection() {
  type U18Dec = DynamicDecimal<U18, u64>;
  type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;

  // Exact PostgreSQL binary NUMERIC bytes for 12.3400:
  // ndigits=2, weight=0, sign=0x0000, dscale=4, digits=[12 (0x000c), 3400 (0x0d48)].
  let wire = [
    0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x0c, 0x0d, 0x48,
  ];
  let decoded = D18::from_sql(&Type::NUMERIC, &wire).unwrap();
  assert_eq!(decoded.into_parts(), (123_400, 4));
  assert_eq!(decoded.to_string(), "12.3400");

  let mut out = BytesMut::new();
  assert!(matches!(
    decoded.to_sql_checked(&Type::NUMERIC, &mut out).unwrap(),
    IsNull::No
  ));
  assert_eq!(out.as_ref(), &wire);

  // Same literal bytes decode and re-encode identically across unsigned and compact array rows.
  let u = U18Dec::from_sql(&Type::NUMERIC, &wire).unwrap();
  assert_eq!(u.into_parts(), (123_400, 4));
  out.clear();
  u.to_sql(&Type::NUMERIC, &mut out).unwrap();
  assert_eq!(out.as_ref(), &wire);

  let c = Compact28::from_sql(&Type::NUMERIC, &wire).unwrap();
  assert_eq!(c.to_string(), "12.3400");
  assert_eq!(c.scale(), 4);
  out.clear();
  c.to_sql_checked(&Type::NUMERIC, &mut out).unwrap();
  assert_eq!(out.as_ref(), &wire);

  // Changing the last byte to 0x49 (3401) with dscale=2 hides a nonzero digit below dscale.
  let hidden = [
    0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x0c, 0x0d, 0x49,
  ];
  assert_db_err::<D18>(&Type::NUMERIC, &hidden, DbError::Malformed);
  assert_db_err::<U18Dec>(&Type::NUMERIC, &hidden, DbError::Malformed);
  assert_db_err::<Compact28>(&Type::NUMERIC, &hidden, DbError::Malformed);
}

#[test]
fn write_scale_errors_wrong_type_and_unchanged_prefix() {
  type MaxU308 = DynamicDecimal<U308, u1024>;

  // Negative scales (including on zero) fail with DbError::Scale and leave prefix untouched.
  for val in [
    D18::from_parts(0, -1).unwrap(),
    D18::from_parts(12, -3).unwrap(),
    D18::from_parts(-5, i32::MIN).unwrap(),
  ] {
    let mut out = BytesMut::from(&b"prefix"[..]);
    let err = expect_to_sql_err(val.to_sql_checked(&Type::NUMERIC, &mut out));
    assert_eq!(err.downcast_ref::<DbError>(), Some(&DbError::Scale));
    assert_eq!(out.as_ref(), b"prefix");

    let err_direct = expect_to_sql_err(val.to_sql(&Type::NUMERIC, &mut out));
    assert_eq!(err_direct.downcast_ref::<DbError>(), Some(&DbError::Scale));
    assert_eq!(out.as_ref(), b"prefix");
  }

  // Scales above 16383 (including on zero) fail with DbError::ScaleTooLarge and preserve prefix.
  for val in [
    D18::from_parts(0, 16_384).unwrap(),
    D18::from_parts(1, 16_384).unwrap(),
    D18::from_parts(7, i32::MAX).unwrap(),
  ] {
    let mut out = BytesMut::from(&b"prefix"[..]);
    let err = expect_to_sql_err(val.to_sql_checked(&Type::NUMERIC, &mut out));
    assert_eq!(err.downcast_ref::<DbError>(), Some(&DbError::ScaleTooLarge));
    assert_eq!(out.as_ref(), b"prefix");
  }

  // Wrong column type is rejected BEFORE inspecting malformed content or invalid scale.
  let bad_scale = D18::from_parts(1, -1).unwrap();
  for bad_ty in [
    Type::INT2,
    Type::INT4,
    Type::INT8,
    Type::FLOAT4,
    Type::FLOAT8,
    Type::TEXT,
    Type::BYTEA,
  ] {
    assert!(!<D18 as ToSql>::accepts(&bad_ty));
    assert!(!<D18 as FromSql<'_>>::accepts(&bad_ty));

    let mut out = BytesMut::from(&b"keep"[..]);
    let err_checked = expect_to_sql_err(bad_scale.to_sql_checked(&bad_ty, &mut out));
    assert!(err_checked.is::<WrongType>());
    assert_eq!(out.as_ref(), b"keep");

    let err_direct = expect_to_sql_err(bad_scale.to_sql(&bad_ty, &mut out));
    assert!(err_direct.is::<WrongType>());
    assert_eq!(out.as_ref(), b"keep");

    // Empty and malformed raw bytes still yield WrongType on non-NUMERIC columns.
    assert!(D18::from_sql(&bad_ty, &[]).unwrap_err().is::<WrongType>());
    assert!(
      D18::from_sql(&bad_ty, &[0xff])
        .unwrap_err()
        .is::<WrongType>()
    );
  }

  // Max 308-digit unsigned value at scale 1 round-trips cleanly.
  let max308_str = format!("{}.9", "9".repeat(307));
  let max308: MaxU308 = max308_str.parse().unwrap();
  let mut out = BytesMut::new();
  max308.to_sql_checked(&Type::NUMERIC, &mut out).unwrap();
  let back = MaxU308::from_sql(&Type::NUMERIC, &out).unwrap();
  assert_eq!(back.scale(), 1);
  assert_eq!(back.to_string(), max308_str);
}

#[test]
fn option_null_and_numeric_array_round_trip() {
  assert!(
    D18::from_sql_null(&Type::NUMERIC)
      .unwrap_err()
      .is::<WasNull>()
  );
  assert_eq!(Option::<D18>::from_sql_null(&Type::NUMERIC).unwrap(), None);

  let a = D18::from_parts(123_400, 4).unwrap();
  let b = D18::from_parts(0, 2).unwrap();
  let c = D28::from_parts(-500, 4).unwrap();
  let arr = vec![Some(a), None, Some(b)];

  let mut out = BytesMut::new();
  assert!(<Vec<Option<D18>> as ToSql>::accepts(&Type::NUMERIC_ARRAY));
  assert!(<Vec<Option<D18>> as FromSql<'_>>::accepts(
    &Type::NUMERIC_ARRAY
  ));
  arr.to_sql_checked(&Type::NUMERIC_ARRAY, &mut out).unwrap();
  let decoded = Vec::<Option<D18>>::from_sql(&Type::NUMERIC_ARRAY, &out).unwrap();
  assert_eq!(decoded.len(), 3);
  assert_eq!(decoded[0].unwrap().into_parts(), (123_400, 4));
  assert_eq!(decoded[1], None);
  assert_eq!(decoded[2].unwrap().into_parts(), (0, 2));

  let mut out2 = BytesMut::new();
  c.to_sql_checked(&Type::NUMERIC, &mut out2).unwrap();
  assert_eq!(
    D28::from_sql(&Type::NUMERIC, &out2).unwrap().into_parts(),
    (-500, 4)
  );
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_box_and_rc_postgres_types() {
  use std::rc::Rc;

  use karat::typenum::{U76, U256};

  type BoxWide = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

  let wire = [
    0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x0c, 0x0d, 0x48,
  ];
  let b = BoxWide::from_sql(&Type::NUMERIC, &wire).unwrap();
  let r = RcWide::from_sql(&Type::NUMERIC, &wire).unwrap();
  assert_eq!(b.scale(), 4);
  assert_eq!(b.to_string(), "12.3400");
  assert_eq!(r.scale(), 4);
  assert_eq!(r.to_string(), "12.3400");

  let mut out = BytesMut::new();
  b.to_sql_checked(&Type::NUMERIC, &mut out).unwrap();
  assert_eq!(out.as_ref(), &wire);
  out.clear();
  r.to_sql_checked(&Type::NUMERIC, &mut out).unwrap();
  assert_eq!(out.as_ref(), &wire);
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn heap_arc_postgres_types() {
  use std::sync::Arc;

  use karat::typenum::{U76, U256};

  type ArcWide = DynamicDecimal<U76, Int<U256, Arc<[u64; 4]>>>;

  let wire = [
    0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x0c, 0x0d, 0x48,
  ];
  let a = ArcWide::from_sql(&Type::NUMERIC, &wire).unwrap();
  assert_eq!(a.scale(), 4);
  assert_eq!(a.to_string(), "12.3400");
  let mut out = BytesMut::new();
  a.to_sql_checked(&Type::NUMERIC, &mut out).unwrap();
  assert_eq!(out.as_ref(), &wire);
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn heap_triomphe_arc_postgres_types() {
  use karat::typenum::{U76, U256};
  use triomphe::Arc as TriompheArc;

  type TriWide = DynamicDecimal<U76, Int<U256, TriompheArc<[u64; 4]>>>;

  let wire = [
    0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x0c, 0x0d, 0x48,
  ];
  let t = TriWide::from_sql(&Type::NUMERIC, &wire).unwrap();
  assert_eq!(t.scale(), 4);
  assert_eq!(t.to_string(), "12.3400");
  let mut out = BytesMut::new();
  t.to_sql_checked(&Type::NUMERIC, &mut out).unwrap();
  assert_eq!(out.as_ref(), &wire);
}
