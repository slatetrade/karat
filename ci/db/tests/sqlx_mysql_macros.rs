//! The macros and the derives of `sqlx`, on MySQL and MariaDB. A macro asks the server for the
//! types of its statement while this file is compiled, so the table of `schema/mysql.sql` is there
//! before.
#![cfg(feature = "sqlx-mysql")]

use karat_db_tests::{
  Balance, Form, Price,
  client::mysql::{Client, connect},
};
use sqlx::{Connection, FromRow, MySqlConnection, query, query_as};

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
async fn check(connection: &mut MySqlConnection, account: &Account) -> sqlx::Result<()> {
  let mut open = connection.begin().await?;

  // The server does not say which types it wants, so a macro takes every value as it is.
  query!(
    "INSERT INTO account VALUES (?, ?, ?, ?)",
    account.id,
    account.price,
    account.balance,
    account.reserve
  )
  .execute(&mut *open)
  .await?;

  // `: _` is the type of the field, and the driver still checks that of the column.
  let read = query_as!(
    Account,
    "SELECT id, price AS `price: _`, balance AS `balance: _`, reserve AS `reserve: _`
       FROM account WHERE balance = ?",
    account.balance
  )
  .fetch_one(&mut *open)
  .await?;
  assert_eq!(read, *account);

  // A type in the statement, and the one that `sqlx.toml` gives the column.
  let row = query!("SELECT price AS `price: Price`, balance FROM account")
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
