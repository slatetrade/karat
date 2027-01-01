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

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn growable_decimal_postgres_types_roundtrip_and_refusals() {
  use karat::{
    GrowableDecimal,
    db::DbError,
    typenum::{U18, U4096, U1048576},
  };

  // Golden wire bytes for `12.3400` (`ndigits=2, weight=0, sign=0, dscale=4, groups=[12, 3400]`).
  let wire = [
    0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x0c, 0x0d, 0x48,
  ];
  let g = GrowableDecimal::<U4096>::from_sql(&Type::NUMERIC, &wire).unwrap();
  assert_eq!(g.scale(), 4);
  assert_eq!(g.to_string(), "12.3400");

  let mut out = BytesMut::new();
  g.to_sql_checked(&Type::NUMERIC, &mut out).unwrap();
  assert_eq!(out.as_ref(), &wire);

  // Value exceeding fixed 308-digit capacity (`400` digits with scale `7`).
  let wide_text = format!("{}.1234500", "9".repeat(393));
  let wide = GrowableDecimal::<U4096>::parse(&wide_text).unwrap();
  out.clear();
  wide.to_sql_checked(&Type::NUMERIC, &mut out).unwrap();
  let back = GrowableDecimal::<U4096>::from_sql(&Type::NUMERIC, &out).unwrap();
  assert_eq!(back.into_parts(), wide.into_parts());

  // Negative scale -> DbError::Scale; scale > 16383 -> DbError::ScaleTooLarge.
  let neg_scale = GrowableDecimal::<U4096>::parse("1e3").unwrap();
  out.clear();
  let err = expect_to_sql_err(neg_scale.to_sql_checked(&Type::NUMERIC, &mut out));
  assert_eq!(DbError::find(err.as_ref()), Some(DbError::Scale));
  assert!(out.is_empty());

  let huge_scale = GrowableDecimal::<U4096>::from_le_words(&[1], false, 16_384).unwrap();
  out.clear();
  let err = expect_to_sql_err(huge_scale.to_sql_checked(&Type::NUMERIC, &mut out));
  assert_eq!(DbError::find(err.as_ref()), Some(DbError::ScaleTooLarge));
  assert!(out.is_empty());

  // Exactly 131,072 integral digits (all nines): 32,768 groups and weight 32,767 (`80 00 7F FF`).
  let max_int_text = "9".repeat(131_072);
  let max_int = GrowableDecimal::<U1048576>::parse(&max_int_text).unwrap();
  out.clear();
  max_int.to_sql_checked(&Type::NUMERIC, &mut out).unwrap();
  let raw: &[u8] = out.as_ref();
  assert_eq!(raw.len(), 8 + 2 * 32_768);
  assert_eq!(&raw[..8], &[0x80, 0x00, 0x7f, 0xff, 0x00, 0x00, 0x00, 0x00]);
  let (groups, rest) = raw[8..].as_chunks::<2>();
  assert!(rest.is_empty());
  assert!(groups.iter().all(|group| *group == [0x27, 0x0f]));
  let max_int_back = GrowableDecimal::<U1048576>::from_sql(&Type::NUMERIC, raw).unwrap();
  assert_eq!(max_int_back.into_parts(), max_int.into_parts());

  // More than 131,072 integral digits refused before writing.
  let huge_int_text = format!("1{}", "0".repeat(131_072));
  let huge_int = GrowableDecimal::<U1048576>::parse(&huge_int_text).unwrap();
  out.clear();
  let err = expect_to_sql_err(huge_int.to_sql_checked(&Type::NUMERIC, &mut out));
  assert_eq!(DbError::find(err.as_ref()), Some(DbError::OutOfRange));
  assert!(out.is_empty());

  // The longest value of all: 131,072 digits before the point and 16,383 after it.
  let longest_text = format!("{}.{}", "9".repeat(131_072), "9".repeat(16_383));
  let longest = GrowableDecimal::<U1048576>::parse(&longest_text).unwrap();
  out.clear();
  longest.to_sql_checked(&Type::NUMERIC, &mut out).unwrap();
  let longest_back = GrowableDecimal::<U1048576>::from_sql(&Type::NUMERIC, &out).unwrap();
  assert_eq!(longest_back.into_parts(), longest.into_parts());

  // One more digit before the point at that scale.
  let over_text = format!("1{}.{}", "0".repeat(131_072), "9".repeat(16_383));
  let over = GrowableDecimal::<U1048576>::parse(&over_text).unwrap();
  out.clear();
  let err = expect_to_sql_err(over.to_sql_checked(&Type::NUMERIC, &mut out));
  assert_eq!(DbError::find(err.as_ref()), Some(DbError::OutOfRange));
  assert!(out.is_empty());

  // 2^3321920, of about a million digits.
  let mut words = vec![0_u64; 51_906];
  words[51_905] = 1;
  let million = GrowableDecimal::<U1048576>::from_le_words(&words, false, 0).unwrap();
  out.clear();
  let err = expect_to_sql_err(million.to_sql_checked(&Type::NUMERIC, &mut out));
  assert_eq!(DbError::find(err.as_ref()), Some(DbError::OutOfRange));
  assert!(out.is_empty());

  // NaN and Infinity refused on read.
  let nan_wire = [0x00, 0x00, 0x00, 0x00, 0xc0, 0x00, 0x00, 0x00];
  let inf_wire = [0x00, 0x00, 0x00, 0x00, 0xd0, 0x00, 0x00, 0x00];
  assert_eq!(
    DbError::find(
      GrowableDecimal::<U4096>::from_sql(&Type::NUMERIC, &nan_wire)
        .unwrap_err()
        .as_ref()
    ),
    Some(DbError::NotANumber)
  );
  assert_eq!(
    DbError::find(
      GrowableDecimal::<U4096>::from_sql(&Type::NUMERIC, &inf_wire)
        .unwrap_err()
        .as_ref()
    ),
    Some(DbError::Infinity)
  );

  // Oversized group count for `GrowableDecimal<U18>` rejected before allocating.
  let mut too_many = Vec::with_capacity(8 + 20);
  too_many.extend_from_slice(&[0x00, 0x0a, 0x00, 0x09, 0x00, 0x00, 0x00, 0x00]);
  for _ in 0..10 {
    too_many.extend_from_slice(&1u16.to_be_bytes());
  }
  assert_eq!(
    DbError::find(
      GrowableDecimal::<U18>::from_sql(&Type::NUMERIC, &too_many)
        .unwrap_err()
        .as_ref()
    ),
    Some(DbError::OutOfRange)
  );

  // Array of Option<GrowableDecimal>.
  let arr = vec![Some(g.clone()), None];
  out.clear();
  arr.to_sql_checked(&Type::NUMERIC_ARRAY, &mut out).unwrap();
  let decoded =
    Vec::<Option<GrowableDecimal<U4096>>>::from_sql(&Type::NUMERIC_ARRAY, &out).unwrap();
  assert_eq!(decoded.len(), 2);
  assert_eq!(
    decoded[0].as_ref().unwrap().clone().into_parts(),
    g.into_parts()
  );
  assert!(decoded[1].is_none());
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
#[cfg_attr(miri, ignore)]
fn growable_decimal_postgres_types_integral_limit_at_every_alignment() {
  use karat::{GrowableDecimal, typenum::U1048576};

  let mut out = BytesMut::new();
  for scale in [1, 2, 3, 5] {
    // 131,072 digits before the point go there and back.
    let text = format!("{}.{}", "9".repeat(131_072), "9".repeat(scale));
    let value = GrowableDecimal::<U1048576>::parse(&text).unwrap();
    out.clear();
    value.to_sql_checked(&Type::NUMERIC, &mut out).unwrap();
    let back = GrowableDecimal::<U1048576>::from_sql(&Type::NUMERIC, &out).unwrap();
    assert_eq!(back.into_parts(), value.into_parts(), "scale {scale}");

    // One more is refused before anything is written.
    let text = format!("1{}.{}", "0".repeat(131_072), "0".repeat(scale));
    let value = GrowableDecimal::<U1048576>::parse(&text).unwrap();
    out.clear();
    let err = expect_to_sql_err(value.to_sql_checked(&Type::NUMERIC, &mut out));
    assert_eq!(
      DbError::find(err.as_ref()),
      Some(DbError::OutOfRange),
      "scale {scale}"
    );
    assert!(out.is_empty());
  }
}
