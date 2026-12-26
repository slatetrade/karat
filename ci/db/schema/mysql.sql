-- What `tests/sqlx_mysql_macros.rs` and `ci/query-decimal` ask for while they are compiled. A step of
-- CI makes it before.
CREATE TABLE account (
  id BIGINT PRIMARY KEY,
  price DECIMAL(20, 8) NOT NULL,
  balance VARBINARY(12) NOT NULL,
  reserve VARBINARY(12)
);
CREATE TABLE query_decimal (price DECIMAL(38, 18) NOT NULL);
