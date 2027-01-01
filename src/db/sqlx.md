# In a struct and in a query of `sqlx`

A field holds the adapter, or the plain decimal with the adapter in the attribute `try_from`. The
attribute does not reach into an `Option`, so the field of a nullable column holds the adapter:

```rust,no_run
use karat::{
  Decimal,
  db::OrderedBytes,
  typenum::{U8, U12},
};

type Price = Decimal<U12, U8>;
type Balance = OrderedBytes<Price>;

#[derive(sqlx::FromRow)]
struct Account {
  id: i64,
  #[sqlx(try_from = "Balance")]
  balance: Price,
  reserve: Option<Balance>,
}

/// Pays `amount` out, unless somebody else has changed the balance since it was read.
async fn pay(connection: &mut sqlx::PgConnection, id: i64, amount: Price) -> sqlx::Result<bool> {
  let account: Account = sqlx::query_as("SELECT id, balance, reserve FROM account WHERE id = $1")
    .bind(id)
    .fetch_one(&mut *connection)
    .await?;
  let Some(rest) = account.balance.checked_sub(&amount) else {
    return Ok(false);
  };
  let paid = sqlx::query("UPDATE account SET balance = $1 WHERE id = $2 AND balance = $3")
    .bind(OrderedBytes(rest))
    .bind(account.id)
    .bind(OrderedBytes(account.balance))
    .execute(connection)
    .await?;
  Ok(paid.rows_affected() == 1)
}
```

`#[derive(FromRow)]` and `row.try_get("balance")` find a column by its name. Where two columns of a
statement have that name, as after a join, `sqlx` reads the last one, without an error. Give them
names of their own with `AS`.

The macros `query!` and `query_as!` know no type of another crate, so a statement names it:

- `SELECT balance AS "balance: _"` takes the type of the field of the struct that `query_as!` fills.
  `sqlx` still checks the type of the column.
- `SELECT balance AS "balance: Balance"` names the type, for `query!` too. `sqlx` then leaves out
  its own check, and this crate looks at the type of each value: another one is
  [`UnexpectedType`](DbError::UnexpectedType).
- One line in `sqlx.toml` names the type of a column for every statement, without `sqlx`'s own check
  too. The file needs the feature `sqlx-toml` of `sqlx`:

  ```toml
  [macros.table-overrides.'account']
  'balance' = "crate::Balance"
  ```

- PostgreSQL also checks the parameters, so they are given with `as _`: `price as _`,
  `OrderedBytes(limit) as _`.
- On MySQL and MariaDB a parameter is a `?`, the name of a column with its type stands in
  backticks, ``SELECT balance AS `balance: _` ``, and the key in `sqlx.toml` begins with the
  database: `'shop.account'`.
- A [`Float`](crate::Float) of at most 16 bits is a field of its own type, `weight: f16`. A field of
  an `f128` holds the number of its text by `#[sqlx(try_from = "CanonicalText<f128>")]`.
- [`DynamicDecimal`](crate::DynamicDecimal) and `GrowableDecimal` are direct `NUMERIC` / `DECIMAL`
  fields on PostgreSQL, MySQL, and MariaDB. On SQLite, store `to_string()` in a text column and
  read back with `parse`.
