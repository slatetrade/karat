//! What every server does with karat's floats, the same through every driver. The file of a driver
//! takes these tests in as a module, and gives them its client.
//!
//! `FLOAT4` and `FLOAT8` are PostgreSQL's names for a column of 32 and of 64 bits, and the other
//! servers know them too.

use core::fmt::Debug;

use karat::{
  Float, Ieee,
  aliases::{f16, f128},
  bf16,
  db::{CanonicalText, DbError, TextValue},
  f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80,
  traits::BinaryFloat,
  typenum::{U5, U10},
};
use karat_db_tests::{ASCENDING, Form, VALUES, ask, tables, texts};

use super::{Bind, Client, Read, all, assert_unexpected_null, connect, insert, one, unread};

/// A session with a table that has a column for a float of 32 bits, one for a float of 64, and one
/// for a text.
fn session() -> Client {
  let mut client = connect();
  client
    .batch_execute("CREATE TEMPORARY TABLE x (r FLOAT4, d FLOAT8, t VARCHAR(45))")
    .unwrap();
  client
}

/// Puts one row in place of those of the table, whose column `column` holds `value`.
#[track_caller]
fn put<T: Bind>(client: &mut Client, column: &str, value: &T) {
  client.batch_execute("DELETE FROM x").unwrap();
  insert(client, &format!("x ({column})"), value).unwrap();
}

/// The server compares, sorts and adds floats, in a column of either size.
#[test]
fn a_column_of_floats_computes_with_floats() {
  for column in ["FLOAT4", "FLOAT8"] {
    let client = &mut connect();
    client
      .batch_execute(&tables(|name| format!("{name} {column} NOT NULL")))
      .unwrap();
    for value in VALUES {
      insert(client, "t", &f16::of(value)).unwrap();
    }
    assert_eq!(
      one::<i64>(client, ask::EQUAL, &[&f16::of("10")]).unwrap(),
      1
    );
    let above: Vec<f16> = all(client, ask::ABOVE, &[&f16::of("9")]).unwrap();
    assert_eq!(texts(&above), ["10", "100"]);
    let order: Vec<f16> = all(client, ask::ORDER, &[]).unwrap();
    assert_eq!(texts(&order), ASCENDING);
    // The mean is no value of the format, and reading rounds it.
    for (sql, answer) in [
      (ask::MAX, "100"),
      (ask::MIN, "-5"),
      (ask::SUM, "116.5"),
      ("SELECT avg(a) FROM t", "23.3"),
    ] {
      assert_eq!(
        one::<f16>(client, sql, &[]).unwrap().text(),
        answer,
        "{sql}"
      );
    }

    client
      .batch_execute("INSERT INTO o VALUES (2.5, 4), (3, 4), (1, 1), (1000000, 3), (2, 2)")
      .unwrap();
    let product: i64 = one(client, ask::PRODUCT, &[&f16::of("10")]).unwrap();
    assert_eq!(product, 3);
    insert(client, "b", &f16::of("2.5")).unwrap();
    client.batch_execute("UPDATE b SET a = a + 0.5").unwrap();
    let sum: f16 = one(client, "SELECT a FROM b", &[]).unwrap();
    assert_eq!(sum.text(), "3");
  }
}

/// Asserts that the largest and the smallest numbers of a format come back from both columns, and
/// that the server holds them as `max` and `least`: it hands over a product, a float of 64 bits.
#[track_caller]
fn assert_comes_back<T: BinaryFloat + Bind + Read>(client: &mut Client, max: f64, least: f64) {
  let values = [
    (T::MAX, max),
    (T::MIN, -max),
    (T::MIN_POSITIVE_SUBNORMAL, least),
  ];
  for column in ["r", "d"] {
    for (value, stored) in values {
      put(client, column, &value);
      let read: T = one(client, &format!("SELECT {column} FROM x"), &[]).unwrap();
      assert_eq!(read, value, "{column}");
      let read: f64 = one(client, &format!("SELECT {column} * 1e0 FROM x"), &[]).unwrap();
      assert_eq!(read, stored, "{column}: {value}");
    }
  }
}

#[test]
fn every_format_comes_back_from_both_columns() {
  type InBytes = Float<U5, U10, Ieee, [u8; 2]>;

  let client = &mut session();
  assert_comes_back::<f16>(client, 65504.0, 5.960464477539063e-8);
  assert_comes_back::<InBytes>(client, 65504.0, 5.960464477539063e-8);
  assert_comes_back::<bf16>(client, 3.3895313892515355e38, 9.183549615799121e-41);
  assert_comes_back::<f8e4m3>(client, 448.0, 0.001953125);
  assert_comes_back::<f8e5m2>(client, 57344.0, 0.0000152587890625);
  assert_comes_back::<f6e2m3>(client, 7.5, 0.125);
  assert_comes_back::<f6e3m2>(client, 28.0, 0.0625);
  assert_comes_back::<f4e2m1>(client, 6.0, 0.5);
}

/// The column holds the `f16` that is nearest to 0.1, which is not the number 0.1.
#[test]
fn a_float_is_found_by_its_value() {
  let client = &mut session();
  let tenth = f16::of("0.1");
  put(client, "r", &tenth);
  let found = "SELECT count(*) FROM x WHERE r = ?";
  assert_eq!(one::<i64>(client, found, &[&tenth]).unwrap(), 1);
  for (number, count) in [("0.1", 0), ("0.0999755859375", 1)] {
    let found = format!("SELECT count(*) FROM x WHERE r = {number}");
    let found: i64 = one(client, &found, &[]).unwrap();
    assert_eq!(found, count, "{number}");
  }

  // To the server -0 is 0, and it can lose the sign.
  put(client, "r", &f16::NEG_ZERO);
  assert_eq!(one::<i64>(client, found, &[&f16::ZERO]).unwrap(), 1);
  let read: f16 = one(client, "SELECT r FROM x", &[]).unwrap();
  assert_eq!(read, f16::ZERO);
}

/// A number is rounded once, from what the server has. One beyond the range of the format is an
/// error, and neither an infinity, a NaN nor the largest value.
#[test]
fn a_number_is_rounded_once_or_refused() {
  let client = &mut session();
  // A little above the middle between 1 and the next `f16`, which a float of 32 bits does not tell.
  client
    .batch_execute("INSERT INTO x (d) VALUES (1.0004882812509095)")
    .unwrap();
  let read: f16 = one(client, "SELECT d FROM x", &[]).unwrap();
  assert_eq!(read.text(), "1.001");

  // 464 is the middle between the largest `f8e4m3` and the number that would follow it.
  client
    .batch_execute("DELETE FROM x; INSERT INTO x (r, d) VALUES (464, 465)")
    .unwrap();
  let read: f8e4m3 = one(client, "SELECT r FROM x", &[]).unwrap();
  assert_eq!(read, f8e4m3::MAX);
  let beyond = one::<f8e4m3>(client, "SELECT d FROM x", &[]);
  assert_eq!(unread(beyond), DbError::OutOfRange);

  client
    .batch_execute("DELETE FROM x; INSERT INTO x (r, d) VALUES (65520, -1e300)")
    .unwrap();
  let beyond = one::<f16>(client, "SELECT r FROM x", &[]);
  assert_eq!(unread(beyond), DbError::OutOfRange);
  let beyond = one::<bf16>(client, "SELECT d FROM x", &[]);
  assert_eq!(unread(beyond), DbError::OutOfRange);
}

#[test]
fn a_null_is_none_or_an_error() {
  let client = &mut session();
  for column in ["r", "d"] {
    let sql = format!("SELECT {column} FROM x");
    put(client, column, &None::<f16>);
    assert_eq!(one::<Option<f16>>(client, &sql, &[]).unwrap(), None);
    assert_unexpected_null(one::<f16>(client, &sql, &[]));
    let value = Some(f16::of("1.5"));
    put(client, column, &value);
    assert_eq!(one::<Option<f16>>(client, &sql, &[]).unwrap(), value);
  }
}

/// Asserts that `value` is stored as `text`, found by it, and read back from it.
#[track_caller]
fn assert_text<T>(client: &mut Client, value: T, text: &str)
where
  T: TextValue,
  CanonicalText<T>: Bind + Read + PartialEq + Debug,
{
  let value = CanonicalText(value);
  put(client, "t", &value);
  assert_eq!(one::<String>(client, "SELECT t FROM x", &[]).unwrap(), text);
  let read: CanonicalText<T> = one(client, "SELECT t FROM x", &[]).unwrap();
  assert_eq!(read, value, "{text}");
  let found = "SELECT count(*) FROM x WHERE t = ?";
  assert_eq!(one::<i64>(client, found, &[&value]).unwrap(), 1, "{text}");
}

#[test]
fn the_text_of_a_float_comes_back() {
  let client = &mut session();
  // The longest texts of the two formats that no column of floats holds.
  let longest = f128::from_bits(0x804e_fdfd_5c76_37f8_fc9c_5883_de09_c1e3);
  let text = "-1.01214359626681964666747751103773335e-4908";
  assert_eq!(text.len(), CanonicalText::<f128>::MAX_LEN);
  assert_text(client, longest, text);
  let longest = f80::from_bits(0x804e_ff8c_d381_1efd_ebb5);
  assert_text(client, longest, "-1.01434755867870138754e-4908");
  assert_text(client, f128::INFINITY, "inf");
  assert_text(client, f16::of("0.1"), "1e-1");
  assert_text(client, bf16::MAX, "3.39e38");
  assert_text(client, f8e4m3::NEG_ZERO, "-0e0");
  // 0 and -0 are equal, and have two texts.
  let zero = CanonicalText(f8e4m3::ZERO);
  let found = "SELECT count(*) FROM x WHERE t = ?";
  assert_eq!(one::<i64>(client, found, &[&zero]).unwrap(), 0);

  // A NaN has no text, and nothing is sent.
  client.batch_execute("DELETE FROM x").unwrap();
  let refused = insert(client, "x (t)", &CanonicalText(f128::NAN));
  assert_eq!(unread(refused), DbError::NotANumber);
  assert_eq!(
    one::<i64>(client, "SELECT count(*) FROM x", &[]).unwrap(),
    0
  );

  // Written by another program.
  for (text, error) in [
    ("0.1", DbError::NotCanonical),
    ("1e-1 ", DbError::Malformed),
    ("NaN", DbError::NotANumber),
    ("1e5", DbError::OutOfRange),
  ] {
    let sql = format!("DELETE FROM x; INSERT INTO x (t) VALUES ('{text}')");
    client.batch_execute(&sql).unwrap();
    let read = one::<CanonicalText<f16>>(client, "SELECT t FROM x", &[]);
    assert_eq!(unread(read), error, "{text}");
  }
}
