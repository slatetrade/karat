//! The macros and the derives of `sqlx`, on PostgreSQL. A macro asks the server for the types of
//! its statement while this file is compiled, so the table of `schema/postgres.sql` is there
//! before.
#![cfg(feature = "sqlx-postgres")]

use karat_db_tests::{
  Balance, Form, Price,
  client::postgres::{Client, connect},
};
use sqlx::{Connection, FromRow, PgConnection, query, query_as};

/// A row, whose fields hold the types of the columns.
#[derive(Debug, PartialEq)]
struct Account {
  id: i64,
  price: Price,
  balance: Balance,
  reserve: Option<Balance>,
}

/// A row of the derive, whose field can hold the decimal without the adapter.
#[derive(Debug, PartialEq, FromRow)]
struct Balances {
  #[sqlx(try_from = "Balance")]
  balance: Price,
  reserve: Option<Balance>,
}

/// Writes `account` and reads it in each way, in a transaction that is never committed.
async fn check(connection: &mut PgConnection, account: &Account) -> sqlx::Result<()> {
  let mut open = connection.begin().await?;

  // The server says that it wants a `numeric` and two `bytea`, and no type that a macro knows is
  // one of karat's. With `as _` it takes the value as it is.
  query!(
    "INSERT INTO account VALUES ($1, $2, $3, $4)",
    account.id,
    account.price as _,
    account.balance as _,
    account.reserve as _
  )
  .execute(&mut *open)
  .await?;

  // `: _` is the type of the field, and the driver still checks that of the column.
  let read = query_as!(
    Account,
    r#"SELECT id, price AS "price: _", balance AS "balance: _", reserve AS "reserve: _"
       FROM account WHERE balance = $1"#,
    account.balance as _
  )
  .fetch_one(&mut *open)
  .await?;
  assert_eq!(read, *account);

  // A type in the statement, and the one that `sqlx.toml` gives the column.
  let row = query!(r#"SELECT price AS "price: Price", balance FROM account"#)
    .fetch_one(&mut *open)
    .await?;
  assert_eq!((row.price, row.balance), (account.price, account.balance));

  let row: Balances = query_as("SELECT balance, reserve FROM account")
    .fetch_one(&mut *open)
    .await?;
  assert_eq!(
    row,
    Balances {
      balance: account.balance.into_inner(),
      reserve: account.reserve,
    }
  );
  Ok(())
}

#[test]
fn a_row_is_written_and_read_in_each_way() {
  let Client {
    mut connection,
    runtime,
  } = connect();
  for reserve in [None, Some(Balance::of("-1"))] {
    let account = Account {
      id: 1,
      price: Price::of("1.5"),
      balance: Balance::of("2.5"),
      reserve,
    };
    runtime.block_on(check(&mut connection, &account)).unwrap();
  }
}
