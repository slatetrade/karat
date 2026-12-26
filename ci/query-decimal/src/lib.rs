//! A `DECIMAL` column in `query!`, without a type for it. It does not compile, unless the macros of
//! `sqlx` see the feature `bigdecimal` that karat turns on in the driver.

/// Reads the column as whatever the macro makes of it.
pub async fn price(connection: &mut sqlx::MySqlConnection) -> sqlx::Result<String> {
  let row = sqlx::query!("SELECT price FROM query_decimal")
    .fetch_one(connection)
    .await?;
  Ok(row.price.to_string())
}
