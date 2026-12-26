//! karat's types on SQLite, through `rusqlite`, in a database in memory.
#![cfg(feature = "rusqlite")]

use std::rc::Rc;

use karat::{
  Decimal, FixedHash, Int, Rounded, Scaled, Uint, Up,
  aliases::f16,
  db::{CanonicalText, Coefficient, DbError, OrderedBytes},
  traits::FixedByteSeq,
  typenum::{U0, U8, U10, U11, U63, U64, U65, U160, U256, U307},
  u0, u63, u256, u2048, u4096,
};
use karat_db_tests::{
  Form, Price, Small, VALUES,
  rusqlite_client::{
    Bind, Client, Parameters, all, assert_comes_back, assert_finds_and_sorts, assert_tells_apart,
    assert_type_refused, assert_unexpected_null, connect, insert, one, refusal, session, unread,
  },
  sqlite_code as code, sqlite_column,
};
use rusqlite::{
  Error, Result, Row,
  functions::FunctionFlags,
  named_params, params,
  types::{FromSql, ToSql, Type, Value},
  vtab::array,
};
use static_assertions::{assert_impl_all, assert_not_impl_any};

#[path = "rows/sqlite.rs"]
mod rows;

/// A row, whose fields hold the forms, or the decimal itself.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Entry {
  id: u63,
  balance: Price,
  amount: Small,
  shown: CanonicalText<Price>,
  reserve: Option<OrderedBytes<Price>>,
}

impl Entry {
  fn read(row: &Row<'_>) -> Result<Self> {
    Ok(Self {
      id: row.get("id")?,
      balance: row.get::<_, OrderedBytes<Price>>("balance")?.into_inner(),
      amount: row.get::<_, Coefficient<Small>>("amount_e8")?.into_inner(),
      shown: row.get("shown")?,
      reserve: row.get("reserve")?,
    })
  }
}

#[test]
fn a_row_is_written_and_read_in_each_way() -> Result<()> {
  let connection = connect().connection;
  connection.execute_batch(&format!(
    "CREATE TABLE ledger (id INTEGER PRIMARY KEY, {}, {}, {}, reserve BLOB)",
    sqlite_column::ordered_bytes("balance"),
    sqlite_column::coefficient("amount_e8"),
    sqlite_column::canonical_text("shown"),
  ))?;

  // The rows 1 to 5 hold 9, 10, 100, -5 and 2.5.
  let entries: Vec<Entry> = (1..)
    .zip(VALUES)
    .map(|(id, text)| Entry {
      id: u63::new(id),
      balance: Price::of(text),
      amount: Small::of(text),
      shown: CanonicalText::of(text),
      reserve: (id > 2).then(|| OrderedBytes::of(text)),
    })
    .collect();
  for entry in &entries {
    let written = connection.execute(
      "INSERT INTO ledger VALUES (?, ?, ?, ?, ?)",
      params![
        entry.id,
        OrderedBytes(entry.balance),
        Coefficient(entry.amount),
        entry.shown,
        entry.reserve,
      ],
    )?;
    assert_eq!(written, 1);
  }
  let mut statement = connection.prepare("SELECT * FROM ledger ORDER BY balance")?;
  let read: Vec<Entry> = statement
    .query_map([], Entry::read)?
    .collect::<Result<_>>()?;
  assert_eq!(read, [3, 4, 0, 1, 2].map(|index| entries[index]));

  // A tuple reads by position. The write asks for the balance that was read.
  let of_five = "SELECT balance, amount_e8 FROM ledger WHERE id = 5";
  let (balance, amount) = connection.query_row(of_five, [], |row| {
    <(OrderedBytes<Price>, Coefficient<Small>)>::try_from(row)
  })?;
  assert_eq!(balance.text(), "2.5");
  assert_eq!(amount.text(), "2.5");
  let rest = OrderedBytes::<Price>::of("1.5");
  let update = "UPDATE ledger SET balance = ? WHERE id = 5 AND balance = ?";
  assert_eq!(connection.execute(update, (rest, balance))?, 1);
  assert_eq!(connection.execute(update, (rest, balance))?, 0);

  // A name reads the first of the columns that have it.
  let two = "SELECT ? AS balance, ? AS balance";
  let read: OrderedBytes<Price> =
    connection.query_row(two, (balance, rest), |row| row.get("balance"))?;
  assert_eq!(read, balance);
  Ok(())
}

/// The cache keeps a statement by its text, without a type for its parameter.
#[test]
fn a_cached_statement_takes_values_of_every_type() -> Result<()> {
  let connection = connect().connection;
  let ten: [(&dyn ToSql, &str); 3] = [
    (&OrderedBytes(Price::of("10")), "blob"),
    (&Coefficient(Small::of("10")), "integer"),
    (&CanonicalText(Price::of("10")), "text"),
  ];
  for (value, kind) in ten {
    let mut statement = connection.prepare_cached("SELECT typeof(?)")?;
    let read: String = statement.query_row([value], |row| row.get(0))?;
    assert_eq!(read, kind);
  }
  Ok(())
}

/// The driver binds what a call names, and leaves the rest as the call before had it.
#[test]
fn a_named_parameter_that_is_left_out_keeps_its_value() -> Result<()> {
  let connection = connect().connection;
  connection.execute_batch("CREATE TABLE ledger (id INTEGER PRIMARY KEY, amount_e8 NOT NULL)")?;
  let mut statement = connection.prepare("INSERT INTO ledger VALUES (:id, :amount)")?;
  let amount = Coefficient(Small::of("2.5"));
  statement.execute(named_params! { ":id": u63::new(1), ":amount": amount })?;
  statement.execute(named_params! { ":id": u63::new(2) })?;
  let of_two = "SELECT amount_e8 FROM ledger WHERE id = 2";
  let read: Coefficient<Small> = connection.query_row(of_two, [], |row| row.get(0))?;
  assert_eq!(read, amount);

  // By position a value that is missing is an error.
  let missing = statement.execute([u63::new(3)]);
  assert_eq!(missing, Err(Error::InvalidParameterCount(1, 2)));
  Ok(())
}

/// SQLite adds a text as a float, and a function of the program adds it as what it is.
#[test]
fn a_function_reads_and_writes_the_forms() -> Result<()> {
  type Text = CanonicalText<Price>;

  let client = &mut session::<Text>(sqlite_column::canonical_text);
  let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
  client
    .connection
    .create_scalar_function("plus", 2, flags, |context| {
      let (left, right): (Text, Text) = (context.get(0)?, context.get(1)?);
      Ok(CanonicalText(left.0 + right.0))
    })?;
  insert(client, "b", &Text::of("83495913.46989421"))?;
  let step = Text::of("0.00000001");
  client.execute("UPDATE b SET a = plus(a, ?)", &[&step])?;
  let sum: Text = one(client, "SELECT a FROM b", &[])?;
  assert_eq!(sum.text(), "83495913.46989422");

  // The error in the function is a text of SQLite's outside, in which `find` finds nothing.
  let error = one::<Text>(client, "SELECT plus('1.50', '1')", &[]).unwrap_err();
  let reason = DbError::NotCanonical.to_string();
  assert!(error.to_string().contains(&reason), "{error}");
  assert_eq!(DbError::find(&error), None);
  Ok(())
}

/// The program makes the values of an array itself, and each is compared as what it is.
#[test]
fn an_array_needs_the_form_of_the_column() -> Result<()> {
  type Units = Coefficient<Small>;

  let connection = session::<Units>(sqlite_column::coefficient).connection;
  array::load_module(&connection)?;
  let found = |values: [i64; 2]| {
    let values = Rc::new(Vec::from(values.map(Value::Integer)));
    let sql = "SELECT count(*) FROM t WHERE a IN rarray(?)";
    connection.query_row(sql, [values], |row| row.get::<_, i64>(0))
  };
  let units = [Units::of("10").to_i64(), Units::of("100").to_i64()];
  assert_eq!(found(units), Ok(2));
  assert_eq!(found([10, 100]), Ok(0));
  Ok(())
}

#[test]
fn the_errors_say_which_column_and_why() -> Result<()> {
  let connection = connect().connection;
  connection.execute_batch(
    "CREATE TABLE x (a); \
     INSERT INTO x VALUES (NULL), ('2.5'), (1000000000000000000), (250000000)",
  )?;
  let mut statement = connection.prepare("SELECT a FROM x")?;
  let rows = statement.query_map([], |row| row.get::<_, Coefficient<Small>>(0))?;
  let rows: Vec<Result<_>> = rows.collect();

  let null = Error::InvalidColumnType(0, "a".to_owned(), Type::Null);
  assert_eq!(rows[0], Err(null));
  for (index, kind, reason) in [
    (1, Type::Text, DbError::UnexpectedType),
    (2, Type::Integer, DbError::OutOfRange),
  ] {
    let error = rows[index].as_ref().unwrap_err();
    let is_kind = matches!(error, Error::FromSqlConversionFailure(0, found, _) if *found == kind);
    assert!(is_kind, "{error:?}");
    assert_eq!(DbError::find(error), Some(reason));
  }
  // Without the rows that are refused, a total is wrong.
  assert_eq!(rows.iter().flatten().count(), 1);

  // A NaN has no text, and nothing is sent.
  let sql = "INSERT INTO x VALUES (?)";
  let refused = connection.execute(sql, [CanonicalText(f16::NAN)]);
  let error = refused.unwrap_err();
  let on_writing = matches!(error, Error::ToSqlConversionFailure(_));
  assert!(on_writing, "{error:?}");
  assert_eq!(DbError::find(&error), Some(DbError::NotANumber));
  let count: i64 = connection.query_row("SELECT count(*) FROM x", [], |row| row.get(0))?;
  assert_eq!(count, 4);
  Ok(())
}

/// The longest values, and one without a byte, which is no `NULL`.
#[test]
fn values_of_every_length_come_back() {
  let client = &mut connect();
  assert_comes_back(client, "BLOB NOT NULL", OrderedBytes(u0::MAX));
  assert_comes_back(client, "BLOB", OrderedBytes(u2048::MAX));
  assert_comes_back(client, "BLOB", OrderedBytes(u4096::MAX));
  assert_comes_back(client, "", CanonicalText(Decimal::<U0, U307>::MIN));
  assert_comes_back(client, "", CanonicalText(u2048::MAX));
}

/// The column of a value does not depend on its storage.
#[test]
fn values_on_the_heap_come_back() {
  type Boxed = Decimal<U10, U8, Int<U256, Box<[u64; 4]>>>;

  let client = &mut connect();
  let amount = Boxed::of("-2.5");
  assert_comes_back(client, "BLOB", OrderedBytes(amount.clone()));
  assert_comes_back(client, "", CanonicalText(amount.clone()));
  assert_comes_back(client, "", Coefficient(amount));
  let id: Uint<U63, Box<[u64; 1]>> = u63::MAX.to_string().parse().unwrap();
  assert_comes_back(client, "INTEGER", id);
  let address: FixedHash<U160, Box<[u8; 20]>> = FixedByteSeq::repeat_byte(0xa5);
  assert_comes_back(client, "BLOB", address);
}

// SQLite has no type for a decimal, nor for an integer that an `i64` does not hold.
assert_not_impl_any!(Price: ToSql, FromSql);
assert_not_impl_any!(Scaled<Price>: ToSql, FromSql);
assert_not_impl_any!(Rounded<Price, Up>: ToSql);
assert_impl_all!(Rounded<Price, Up>: FromSql);
assert_not_impl_any!(Uint<U64>: ToSql, FromSql);
assert_not_impl_any!(Int<U65>: ToSql, FromSql);
assert_not_impl_any!(u256: ToSql, FromSql);
// 19 digits are read, as a sum can have them, and never written.
type Longer = Coefficient<Decimal<U11, U8>>;
assert_not_impl_any!(Longer: ToSql);
assert_impl_all!(Longer: FromSql);
// Neither a scale of its own nor an integer has a coefficient.
assert_not_impl_any!(Coefficient<Scaled<Price>>: ToSql, FromSql);
assert_not_impl_any!(Coefficient<Uint<U64>>: ToSql, FromSql);
assert_not_impl_any!(OrderedBytes<Scaled<Price>>: ToSql, FromSql);
assert_not_impl_any!(CanonicalText<Scaled<Price>>: ToSql, FromSql);
