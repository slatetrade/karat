# In a statement of `rusqlite`

A parameter is a form of a value, in an array, a tuple or `params!`, and `row.get` reads a form:

```rust
use karat::{
  Decimal,
  db::OrderedBytes,
  typenum::{U8, U12},
};
use rusqlite::Connection;

type Price = Decimal<U12, U8>;
type Balance = OrderedBytes<Price>;

/// Pays `amount` out, unless somebody else has changed the balance since it was read.
fn pay(connection: &Connection, id: i64, amount: Price) -> rusqlite::Result<bool> {
  let read = "SELECT balance FROM account WHERE id = ?";
  let balance: Balance = connection.query_row(read, [id], |row| row.get(0))?;
  let Some(rest) = balance.0.checked_sub(&amount) else {
    return Ok(false);
  };
  let write = "UPDATE account SET balance = ? WHERE id = ? AND balance = ?";
  let written = connection.execute(write, (OrderedBytes(rest), id, balance))?;
  Ok(written == 1)
}

let connection = Connection::open_in_memory()?;
connection.execute_batch(
  "CREATE TABLE account (
     id INTEGER PRIMARY KEY,
     balance BLOB NOT NULL CHECK (typeof(balance) = 'blob' AND length(balance) = 11
       AND substr(balance, 1, 2) = x'0008')
   )",
)?;
let balance = OrderedBytes("2.5".parse::<Price>()?);
connection.execute("INSERT INTO account VALUES (?, ?)", (1, balance))?;

assert!(pay(&connection, 1, "0.01".parse()?)?);
let largest = "SELECT max(balance) FROM account";
let largest: Balance = connection.query_row(largest, [], |row| row.get(0))?;
assert_eq!(largest.0.to_string(), "2.49");
# Ok::<(), Box<dyn core::error::Error>>(())
```

- **A named parameter that a call leaves out keeps the value of the call before, without an error.**
  After a call with `:id` and `:amount`, one with `:id` alone gives another row the same amount.
  Name every parameter in every call, or bind by position in an array, a tuple or `params!`, where
  a value that is missing is an error.
- `query_map` gives a row that a type refuses as an `Err`. Collect the rows into a `Result`:
  `flatten` leaves such a row out, and then a total is wrong.
- `row.get("balance")` reads the first column of that name, without an error where a join has two.
  Give them names of their own with `AS`.
- `rusqlite` does not look at the type of a value. This crate does. A value of another type, one
  that the type does not hold, and a NaN, which is not written, are each a [`DbError`], which
  [`DbError::find`] finds in `rusqlite::Error`.
- A function that the program gives to SQLite reads and writes the same types. One that adds two
  [`CanonicalText`] adds them exactly, where `+` in SQL adds floats. An error of this crate inside
  it reaches the caller as a text, in which `find` finds nothing.
- `rarray` takes `Value`s, and each is compared as what it is. So give it the form of the column:
  `Value::Integer(coefficient.to_i64())`, `Value::Blob(bytes.to_bytes_vec())`,
  `Value::Text(text.to_string())` or, for a [`Float`](crate::Float) of at most 16 bits,
  `Value::Real(weight.into())`, which is a `NULL` where the float is a NaN.
