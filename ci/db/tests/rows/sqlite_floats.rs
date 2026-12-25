//! What SQLite alone does with karat's floats, the same through each of its drivers.

use karat::{aliases::f16, bf16, db::DbError, f8e4m3};
use karat_db_tests::Form;

use super::{all, assert_type_refused, connect, insert, one, unread};

/// SQLite has infinities and no NaN, so nothing is sent for one.
#[test]
fn an_infinity_is_stored_and_a_nan_is_not_written() {
  let client = &mut connect();
  client
    .batch_execute("CREATE TEMPORARY TABLE x (a REAL)")
    .unwrap();
  let refused = insert(client, "x", &f16::NAN);
  assert_eq!(unread(refused), DbError::NotANumber);
  for value in [f16::INFINITY, f16::MAX, f16::NEG_INFINITY] {
    insert(client, "x", &value).unwrap();
  }
  let order: Vec<f16> = all(client, "SELECT a FROM x ORDER BY a", &[]).unwrap();
  assert_eq!(order, [f16::NEG_INFINITY, f16::MAX, f16::INFINITY]);
  let read = one::<f8e4m3>(client, "SELECT max(a) FROM x", &[]);
  assert_eq!(unread(read), DbError::Infinity);
}

/// A column that is declared `NUMERIC`, `DECIMAL` or `INTEGER` keeps a whole float as an integer,
/// which is the same number.
#[test]
fn a_whole_float_can_come_back_as_an_integer() {
  let client = &mut connect();
  for column in ["NUMERIC", "DECIMAL(10, 2)", "INTEGER"] {
    let table = format!("DROP TABLE IF EXISTS x; CREATE TEMPORARY TABLE x (a {column})");
    client.batch_execute(&table).unwrap();
    for value in ["2.5", "2", "-100"] {
      insert(client, "x", &f16::of(value)).unwrap();
    }
    let kinds: Vec<String> = all(client, "SELECT typeof(a) FROM x ORDER BY a", &[]).unwrap();
    assert_eq!(kinds, ["integer", "integer", "real"], "{column}");
    let read: Vec<f16> = all(client, "SELECT a FROM x ORDER BY a", &[]).unwrap();
    assert_eq!(read, ["-100", "2", "2.5"].map(f16::of), "{column}");
    // SQL divides the integers as integers: -100 / 8 is -12, and 2 / 8 is 0.
    let eighths: Vec<f16> = all(client, "SELECT a / 8 FROM x ORDER BY a", &[]).unwrap();
    assert_eq!(eighths, ["-12", "0", "0.3125"].map(f16::of), "{column}");
  }

  // It is rounded once too. This one lies a little above a middle, which an `f64` does not tell.
  let read: bf16 = one(client, "SELECT 4629700416936869889", &[]).unwrap();
  assert_eq!(read.text(), "4650000000000000000");
  let read = one::<f16>(client, "SELECT 65520", &[]);
  assert_eq!(unread(read), DbError::OutOfRange);
}

/// A column that is declared `TEXT` makes a text of a float, which sorts by its characters and does
/// not read.
#[test]
fn a_text_column_holds_no_floats() {
  let client = &mut connect();
  client
    .batch_execute("CREATE TEMPORARY TABLE x (a TEXT)")
    .unwrap();
  for value in ["9", "10"] {
    insert(client, "x", &f16::of(value)).unwrap();
  }
  let order: Vec<String> = all(client, "SELECT a FROM x ORDER BY a", &[]).unwrap();
  assert_eq!(order, ["10.0", "9.0"]);
  for value in ["a FROM x", "'1.5'", "x'3fc00000'"] {
    assert_type_refused::<f16>(client, &format!("SELECT {value}"));
  }
}
