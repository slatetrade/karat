//! What PostgreSQL alone does with karat's floats, the same through both of its drivers.

use karat::{aliases::f16, db::DbError, f6e2m3, f8e4m3};
use karat_db_tests::Form;

use super::{all, assert_type_refused, connect, insert, one, unread};

/// Its floats are those of IEEE 754, and it sorts the NaNs too.
#[test]
fn nan_infinity_and_the_sign_of_zero_are_kept() {
  for column in ["real", "double precision"] {
    let client = &mut connect();
    client
      .batch_execute(&format!("CREATE TEMPORARY TABLE x (a {column})"))
      .unwrap();
    for value in [
      f16::NAN,
      f16::INFINITY,
      f16::MAX,
      f16::NEG_ZERO,
      f16::NEG_INFINITY,
    ] {
      insert(client, "x", &value).unwrap();
    }
    let order: Vec<f16> = all(client, "SELECT a FROM x ORDER BY a", &[]).unwrap();
    let bits: Vec<u16> = order.iter().map(|value| value.to_bits()).collect();
    assert_eq!(bits, [0xfc00, 0x8000, 0x7bff, 0x7c00, 0x7e00]);
    // A NaN is equal to a NaN and above every number, and 0 is equal to -0.
    for (sql, value, count) in [
      ("SELECT count(*) FROM x WHERE a = ?", f16::NAN, 1),
      ("SELECT count(*) FROM x WHERE a > ?", f16::MAX, 2),
      ("SELECT count(*) FROM x WHERE a = ?", f16::ZERO, 1),
    ] {
      let found: i64 = one(client, sql, &[&value]).unwrap();
      assert_eq!(found, count, "{column}: {value}");
    }
  }

  // A format without a NaN or without an infinity does not read one.
  let client = &mut connect();
  let read: f8e4m3 = one(client, "SELECT 'NaN'::real", &[]).unwrap();
  assert!(read.is_nan());
  let read = one::<f8e4m3>(client, "SELECT '-Infinity'::real", &[]);
  assert_eq!(unread(read), DbError::Infinity);
  let read = one::<f6e2m3>(client, "SELECT 'NaN'::double precision", &[]);
  assert_eq!(unread(read), DbError::NotANumber);
}

/// A `sum` has the size of its column. In 32 bits this one is not 16777217.
#[test]
fn a_sum_over_reals_has_32_bits() {
  let client = &mut connect();
  for (column, sum) in [("real", 16_777_216.0), ("double precision", 16_777_217.0)] {
    let sql = format!("SELECT sum(a) * 1e0 FROM (VALUES (16777216::{column}), (1)) AS x (a)");
    assert_eq!(one::<f64>(client, &sql, &[]).unwrap(), sum, "{column}");
  }
}

#[test]
fn arrays_hold_floats() {
  let weights = vec![Some(f16::of("0.1")), None, Some(f16::MIN)];
  for (array, text) in [
    ("real[]", "{0.099975586,NULL,-65504}"),
    ("double precision[]", "{0.0999755859375,NULL,-65504}"),
  ] {
    let client = &mut connect();
    client
      .batch_execute(&format!("CREATE TEMPORARY TABLE x (a {array})"))
      .unwrap();
    insert(client, "x", &weights).unwrap();
    let stored: String = one(client, "SELECT a::text FROM x", &[]).unwrap();
    assert_eq!(stored, text);
    let read: Vec<Option<f16>> = one(client, "SELECT a FROM x", &[]).unwrap();
    assert_eq!(read, weights);
  }
  let client = &mut connect();
  let among: bool = one(
    client,
    "SELECT 2.5::real = ANY(?)",
    &[&vec![f16::of("2.5")]],
  )
  .unwrap();
  assert!(among);
}

/// An integer is no float here: the server has a type for each.
#[test]
fn a_column_of_another_type_is_no_float() {
  let client = &mut connect();
  for value in [
    "1.5::numeric",
    "1::smallint",
    "1::integer",
    "1::bigint",
    "'1.5'::text",
    "'\\x3fc00000'::bytea",
  ] {
    assert_type_refused::<f16>(client, &format!("SELECT {value}"));
  }
}
