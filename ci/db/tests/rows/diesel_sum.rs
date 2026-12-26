//! The one place where a typed query of `diesel` reads another amount, on every server that has a
//! decimal.

use diesel::{
  dsl::{avg, sql, sum},
  prelude::*,
  sql_query,
  sql_types::{BigInt, Bool, Nullable, Numeric},
};
use karat::db::{Coefficient, DbError};
use karat_db_tests::{Form, Price, Small, VALUES, postgres_column, tables};

use super::{connect, insert, unread};

diesel::table! {
  /// A column of coefficients.
  t (a) {
    a -> BigInt,
  }
}

/// A row of a statement in SQL, whose field names the type of its column.
#[derive(QueryableByName)]
struct Total {
  #[diesel(sql_type = Nullable<Numeric>)]
  total: Option<Coefficient<Small>>,
}

/// `diesel` gives a `sum` and an `avg` over a `BigInt` the type `Numeric`, which the plain decimal
/// reads too.
#[test]
fn a_typed_sum_of_coefficients_reads_as_a_plain_decimal_too() {
  type Units = Coefficient<Small>;

  let client = &mut connect();
  client
    .batch_execute(&tables(postgres_column::coefficient))
    .unwrap();
  for value in VALUES {
    insert(client, "t", &Units::of(value)).unwrap();
  }
  let connection = &mut client.connection;

  let total: Option<Units> = t::table.select(sum(t::a)).get_result(connection).unwrap();
  assert_eq!(total, Some(Units::of("116.5")));
  let total: Total = sql_query("SELECT sum(a) AS total FROM t")
    .get_result(connection)
    .unwrap();
  assert_eq!(total.total, Some(Units::of("116.5")));
  // The amount is 116.5.
  let plain: Option<Price> = t::table.select(sum(t::a)).get_result(connection).unwrap();
  assert_eq!(plain, Some(Price::of("11650000000")));

  // 116.5 is not above 1000. An amount beside the typed sum is compared with its coefficient.
  let above = sum(t::a).gt(Price::of("1000"));
  let above: Option<bool> = t::table.select(above).get_result(connection).unwrap();
  assert_eq!(above, Some(true));
  let above = sql::<Nullable<Bool>>("sum(a) > ").bind::<BigInt, _>(Units::of("1000"));
  let above: Option<bool> = t::table.select(above).get_result(connection).unwrap();
  assert_eq!(above, Some(false));

  // The mean is 23.3. It shows a scale, so it is no coefficient, but it is a decimal.
  let mean: QueryResult<Option<Units>> = t::table.select(avg(t::a)).get_result(connection);
  assert_eq!(unread(mean), DbError::UnexpectedType);
  let mean: Option<Price> = t::table.select(avg(t::a)).get_result(connection).unwrap();
  assert_eq!(mean, Some(Price::of("2330000000")));
}
