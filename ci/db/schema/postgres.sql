-- What `tests/sqlx_postgres_macros.rs` asks for while it is compiled. A step of CI makes it before.
CREATE TABLE account (
  id bigint PRIMARY KEY,
  price numeric(20, 8) NOT NULL,
  balance bytea NOT NULL,
  reserve bytea
);
