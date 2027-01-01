# In a schema and in a query of `diesel`

**Load a `sum` of coefficients as a `Coefficient`, and nothing else.** `diesel` gives a `sum` and an
`avg` over a `BigInt` column the type `Numeric`, which is that of a decimal column too. So a plain
decimal that has room for the number reads it as well, without an error, as an amount
`10^Fraction` times too large. For a column `amount_e8` whose amounts are 116.5 together and 23.3
on average:

| | `Option<Coefficient<_>>` | the `Option` of a plain decimal |
|---|---|---|
| `sum(amount_e8)` | 116.5 | **11650000000** |
| `avg(amount_e8)` | [`UnexpectedType`](DbError::UnexpectedType) (see [`Coefficient`]) | **2330000000** |
| `sum(amount_e8).gt(…)` with 1000 | does not compile | **true: 1000 is compared with a coefficient** |

To compare such a `sum`, write it in SQL and bind the coefficient:
`sql::<Nullable<Bool>>("sum(amount_e8) > ").bind::<BigInt, _>(Coefficient(limit))`.

On SQLite such a `sum` does not compile, since no type of this crate reads a `Numeric` there. Write
its type: `sql::<Nullable<BigInt>>("sum(amount_e8)")`. An `avg` is a float there, which a
[`Rounded`](crate::Rounded) reads **as an amount `10^Fraction` times too large, without an error.**
A typed cast reads there without an error too: `amount_e8.cast::<Double>()` is such a float, and
`shown.fallible_cast::<BigInt>()` cuts the text of 2.5 to the integer 2.

A typed cast is read in the same way. `amount_e8.cast::<Numeric>()` is a `Numeric`, which a plain
decimal reads as an amount `10^Fraction` times too large, and so does a `CanonicalText` after
`cast::<Text>()`. The other way, `price.fallible_cast::<BigInt>()` is rounded by the server to a
whole number, which a `Coefficient` reads without an error: 2.5 as 0.00000003.

A schema says what each column holds, as `diesel print-schema` writes it, and these are the types.
`Int2`, `Int4`, `Int8`, `Bytea` and `Varchar` are other names of them:

| Type | In the schema | Reads |
|---|---|---|
| [`Decimal`](crate::Decimal), [`Scaled`](crate::Scaled) | `Numeric`; on MySQL and MariaDB with at most 65 digits, 30 of them after the point | `Numeric` |
| [`DynamicDecimal`](crate::DynamicDecimal), `GrowableDecimal` | `Numeric` (PostgreSQL: scales `0..=16383`; MySQL and MariaDB: fixed storages to 65 digits at compile time, `GrowableDecimal` to 65 digits at run time, scales `0..=30`) | `Numeric` |
| [`Rounded`](crate::Rounded) | `Numeric` | `Numeric`, `Float` and `Double`, rounded once |
| [`Uint`](crate::Uint) to 15, 31 and 63 bits, [`Int`](crate::Int) to 16, 32 and 64 | `SmallInt`, `Integer`, `BigInt`, and `Numeric` | the same four, whatever its width |
| the same on MySQL and MariaDB | also `TinyInt`, for a `Uint` to 7 bits and an `Int` to 8, and for a `Uint` to 8, 16, 32 and 64 bits `Unsigned<TinyInt>`, `Unsigned<SmallInt>`, `Unsigned<Integer>` and `Unsigned<BigInt>` | all of these |
| wider integers | `Numeric`; on MySQL and MariaDB a `Uint` to 215 bits and an `Int` to 216 | the same |
| [`NonZeroUint`](crate::NonZeroUint), [`NonZeroInt`](crate::NonZeroInt) | as the integer | as the integer; zero is an error |
| [`FixedBytes`](crate::FixedBytes), [`FixedHash`](crate::FixedHash), [`FixedBits`](crate::FixedBits), [`OrderedBytes`] | `Binary` | `Binary` |
| [`CanonicalText`] | `Text` | `Text` |
| [`Coefficient`] | `BigInt` | `BigInt`, and a `Numeric` without a scale |
| [`Wrapping`](crate::Wrapping), [`Saturating`](crate::Saturating) | as the value | as the value |

SQLite has no `Numeric`. A decimal has no type there, nor has an integer that an `i64` does not
hold, and neither compiles: hold one of the three forms for fixed decimals, or store
[`DynamicDecimal`](crate::DynamicDecimal) / `GrowableDecimal` as text via `to_string()` and `parse`.
A `Rounded` is only read, from a `Float` or a `Double`.

A field holds the form, or the plain decimal with the form in two attributes. The attributes do not
reach into an `Option`, so the field of a nullable column holds the form:

```rust,no_run
use diesel::prelude::*;
use karat::{
  Decimal,
  db::OrderedBytes,
  typenum::{U8, U12},
};

type Price = Decimal<U12, U8>;
type Balance = OrderedBytes<Price>;

diesel::table! {
  account (id) {
    id -> BigInt,
    balance -> Binary,
    reserve -> Nullable<Binary>,
  }
}

#[derive(Queryable, Selectable, Insertable)]
#[diesel(table_name = account)]
struct Account {
  id: i64,
  #[diesel(serialize_as = Balance, deserialize_as = Balance)]
  balance: Price,
  reserve: Option<Balance>,
}

/// The accounts that hold more than `limit`, the largest first.
fn above(connection: &mut PgConnection, limit: Price) -> QueryResult<Vec<Account>> {
  account::table
    .filter(account::balance.gt(OrderedBytes(limit)))
    .order(account::balance.desc())
    .select(Account::as_select())
    .load(connection)
}
# fn main() {}
```

- A value for a column of another type does not compile: a decimal for a `BigInt`, or an integer for
  a column that does not hold all of its values, such as a `Uint<U64>` for a `BigInt`.
- `sql_query` has no schema. `bind` names the type of the parameter there, and the server converts
  the value to that of the column, without an error: 1.5 becomes 2 in an integer column, 16777217
  becomes 16777216 in a `real`, and a coefficient in a `numeric` column is an amount `10^Fraction`
  times too large. SQLite converts to what a column is declared as: 9007199254740993 becomes
  9007199254740992 in one that is declared `REAL`.
  The server does the same for the query builder where the schema names another type than the
  column has: karat refuses such a column when it is read, and nothing refuses it when it is
  written.
- What comes back is read by the type that the server gives it, and not by the one of the schema.
  One that the table does not name is [`UnexpectedType`](DbError::UnexpectedType). One wrong schema
  is not noticed: a `bytea[]` that is called a `Binary`. Before `diesel` 2.4 an element of an array
  comes with the type of its array, so that type is bytes too, and a whole array whose wire form has
  the length of the type reads as one value.
- `max`, `gt` and `order` go by the characters on a `Text` column. For a `Numeric` and a `Binary`
  `diesel` has no `max` and no `min`: `sql::<Nullable<Numeric>>("max(price)")`.
- **On MySQL and MariaDB a wrong schema is converted, and not refused,** before this crate sees the
  value: the table below.
- On MySQL and MariaDB `cast::<Numeric>()` is `CAST(… AS decimal)`, a `DECIMAL(10, 0)`: from 10^10
  on the server answers 9999999999, without an error, and a [`Coefficient`] reads that too.
- On SQLite the columns for a `CanonicalText` and for a `Coefficient` are declared without a type,
  so write `Text` and `BigInt` into the schema by hand. A value there has a type of its own, and
  one that the schema calls by another type is refused.
- `Vec<T>` and `Vec<Option<T>>` are the arrays of PostgreSQL. An array over a domain needs a cast,
  `prices::numeric[]`. A range of these types is written and not read, since `diesel` reads a range
  of its own types alone.
- `copy_from` writes these types, into columns of exactly the types of the schema.
  **`copy_to(…).load` does not read them:** a `COPY` sends no type with a value, and `diesel` panics
  where one is asked for. Load such rows with a query.
- The error of a value lies in the box of `diesel`'s own error, on reading and on writing. A `NULL`
  for a type that is no `Option` is `UnexpectedNullError` of `diesel`:

  ```rust
  use diesel::result::Error::{self, DeserializationError, SerializationError};
  use karat::db::DbError;

  /// Why a value was not read or not written, if this crate says it.
  fn refusal(error: &Error) -> Option<DbError> {
    match error {
      DeserializationError(inner) | SerializationError(inner) => DbError::find(&**inner),
      _ => None,
    }
  }
  # assert_eq!(refusal(&Error::NotFound), None);
  ```

On MySQL and MariaDB `diesel` hands over a number as the type of its column, whichever number the
schema names, but for `Double`. For every other pair the client library of the database converts the
value to what the schema says:

| The column | In the schema | Read, without an error |
|---|---|---|
| `VARCHAR` `12.50` | `BigInt`, or another integer type | 12, and as a [`Coefficient`] 0.00000012: the client library of MySQL reads the digits up to the first other character. That of MariaDB gives an error |
| `VARCHAR(32)` | `Binary` | an `H256` whose bytes are the characters |
| `BIGINT` 12345678 | `Binary` | its characters as the bytes of the `OrderedBytes<Uint<U64>>` 3544952156018063160. A decimal refuses bytes of another length, and those that do not begin with its scale |
| `BIGINT` 250000000, the coefficient of 2.5 | `Text` | the `CanonicalText` 250000000 |
| `BIGINT` 250000000 | `Double` | the [`Rounded`](crate::Rounded) 250000000, where an integer column is an error under every other type |
| `FLOAT` 0.1 | `Double` | 0.10000000149011612, which is 0.11 in two digits with [`Up`](crate::Up) |
| `DECIMAL` 1234567890.12345678 | `Double` | 1234567890.1234567 |

Under `Text` every number is its text, and under `Binary` the bytes of that text. Under `Double`
every number is a float first.

So let `diesel print-schema` write the schema. And `diesel` does not tell bytes from a text, in a
statement in SQL neither: a `BLOB` is read as a [`CanonicalText`], and the characters of a text as
the bytes of a [`FixedBytes`](crate::FixedBytes), a hash or an [`OrderedBytes`] of their length.
