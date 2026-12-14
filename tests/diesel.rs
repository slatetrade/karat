//! Integration tests for the `diesel` (`2.2`) features (`diesel`, `diesel-postgres`,
//! `diesel-mysql`, `diesel-sqlite`).
#![cfg(feature = "diesel")]

#[cfg(any(
  feature = "diesel-postgres",
  feature = "diesel-mysql",
  feature = "diesel-sqlite"
))]
use ::diesel::{
  Queryable,
  backend::Backend,
  deserialize::{FromSql, FromSqlRow},
  serialize::ToSql,
  sql_types::SingleValue,
};
use ::diesel::{
  expression::AsExpression,
  sql_types::{BigInt, Binary, Integer, Nullable, Numeric, SmallInt, Text},
};
use karat::{
  B160, B256, BytesRepr, Decimal, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedHash, H256,
  HalfEven, Int, Layout, NonZeroI15, NonZeroI31, NonZeroI63, NonZeroI256, NonZeroInt, NonZeroU15,
  NonZeroU31, NonZeroU63, NonZeroU256, NonZeroUint, Rounded, Saturating, Scaled, Storage, Uint,
  UintRepr, Wrapping, b256, i0, i1, i15, i31, i63, i65, i256,
  typenum::{U0, U2, U4, U10, U16, U18, U32, U60, U64},
  u0, u15, u31, u63, u256, u320,
  web3::{Address, Pubkey},
};

fn assert_as_expr<T, St>()
where
  T: AsExpression<St> + AsExpression<Nullable<St>>,
  for<'a> &'a T: AsExpression<St> + AsExpression<Nullable<St>>,
  for<'a, 'b> &'a &'b T: AsExpression<St> + AsExpression<Nullable<St>>,
{
}

#[cfg(any(
  feature = "diesel-postgres",
  feature = "diesel-mysql",
  feature = "diesel-sqlite"
))]
fn assert_sql_round_trip<T, St, Db>()
where
  Db: Backend,
  St: SingleValue,
  T: ToSql<St, Db>
    + ToSql<Nullable<St>, Db>
    + FromSql<St, Db>
    + Queryable<St, Db>
    + FromSqlRow<St, Db>,
  Option<T>: Queryable<Nullable<St>, Db> + FromSqlRow<Nullable<St>, Db>,
{
}

#[cfg(any(
  feature = "diesel-postgres",
  feature = "diesel-mysql",
  feature = "diesel-sqlite"
))]
fn assert_from_sql_only<T, St, Db>()
where
  Db: Backend,
  St: SingleValue,
  T: FromSql<St, Db> + Queryable<St, Db> + FromSqlRow<St, Db>,
{
}

#[test]
fn diesel_core_as_expression_and_minimal_bounds() {
  type D10x2 = Decimal<U10, U2>;
  type S10x4 = Scaled<Decimal<U10, U4>>;
  type R10x2 = Rounded<D10x2, HalfEven>;
  type RS10x4 = Rounded<S10x4, HalfEven>;
  type TokenAmount = Decimal<U60, U18, u320>;

  // Decimals support both `Numeric` and `Text` (and their `Nullable` forms).
  assert_as_expr::<D10x2, Numeric>();
  assert_as_expr::<D10x2, Text>();
  assert_as_expr::<S10x4, Numeric>();
  assert_as_expr::<S10x4, Text>();
  assert_as_expr::<R10x2, Numeric>();
  assert_as_expr::<R10x2, Text>();
  assert_as_expr::<RS10x4, Numeric>();
  assert_as_expr::<RS10x4, Text>();
  assert_as_expr::<TokenAmount, Numeric>();
  assert_as_expr::<TokenAmount, Text>();

  // Fixed binary types support `Binary` and `Nullable<Binary>`.
  assert_as_expr::<B160, Binary>();
  assert_as_expr::<B256, Binary>();
  assert_as_expr::<Address, Binary>();
  assert_as_expr::<Pubkey, Binary>();
  assert_as_expr::<H256, Binary>();
  assert_as_expr::<b256, Binary>();
  assert_as_expr::<FixedBytes<U0>, Binary>();
  assert_as_expr::<FixedHash<U0>, Binary>();
  assert_as_expr::<FixedBits<U0>, Binary>();

  // Integers support `Numeric`, `Text`, and lossless signed integer SQL types.
  assert_as_expr::<u0, SmallInt>();
  assert_as_expr::<u15, SmallInt>();
  assert_as_expr::<u15, Integer>();
  assert_as_expr::<u15, BigInt>();
  assert_as_expr::<u15, Numeric>();
  assert_as_expr::<u15, Text>();
  assert_as_expr::<Uint<U16>, Integer>();
  assert_as_expr::<u31, Integer>();
  assert_as_expr::<u31, BigInt>();
  assert_as_expr::<Uint<U32>, BigInt>();
  assert_as_expr::<u63, BigInt>();
  assert_as_expr::<Uint<U64>, Numeric>();
  assert_as_expr::<u256, Numeric>();
  assert_as_expr::<u256, Text>();

  assert_as_expr::<i0, SmallInt>();
  assert_as_expr::<i1, SmallInt>();
  assert_as_expr::<i15, SmallInt>();
  assert_as_expr::<Int<U16>, SmallInt>();
  assert_as_expr::<i31, Integer>();
  assert_as_expr::<Int<U32>, Integer>();
  assert_as_expr::<i63, BigInt>();
  assert_as_expr::<Int<U64>, BigInt>();
  assert_as_expr::<i65, Numeric>();
  assert_as_expr::<i256, Numeric>();
  assert_as_expr::<i256, Text>();

  assert_as_expr::<NonZeroU15, SmallInt>();
  assert_as_expr::<NonZeroU31, Integer>();
  assert_as_expr::<NonZeroU63, BigInt>();
  assert_as_expr::<NonZeroU256, Numeric>();
  assert_as_expr::<NonZeroUint<U64>, Text>();
  assert_as_expr::<NonZeroI15, SmallInt>();
  assert_as_expr::<NonZeroInt<U16>, SmallInt>();
  assert_as_expr::<NonZeroI31, Integer>();
  assert_as_expr::<NonZeroInt<U32>, Integer>();
  assert_as_expr::<NonZeroI63, BigInt>();
  assert_as_expr::<NonZeroInt<U64>, BigInt>();
  assert_as_expr::<NonZeroI256, Numeric>();

  // Wrappers delegate `AsExpression` transparently.
  assert_as_expr::<Wrapping<D10x2>, Numeric>();
  assert_as_expr::<Saturating<u256>, Numeric>();
  assert_as_expr::<Wrapping<i31>, Integer>();
  assert_as_expr::<Saturating<B256>, Binary>();

  // Minimal generic bounds: `Rounded` `AsExpression` does NOT require `P: RoundingPolicy`.
  fn generic_decimal<I, F, R>()
  where
    R: Storage,
    (I, F): Layout<R>,
  {
    assert_as_expr::<Decimal<I, F, R>, Numeric>();
    assert_as_expr::<Decimal<I, F, R>, Text>();
  }

  fn generic_rounded_as_expr<I, F, R, P>()
  where
    R: Storage,
    (I, F): Layout<R>,
  {
    assert_as_expr::<Rounded<Decimal<I, F, R>, P>, Numeric>();
  }

  fn generic_bytes<B, R>()
  where
    B: FitsBytes<R>,
    R: BytesRepr,
  {
    assert_as_expr::<FixedBytes<B, R>, Binary>();
  }

  fn generic_uint<B, R>()
  where
    B: FitsBits<R>,
    R: UintRepr,
  {
    assert_as_expr::<Uint<B, R>, Numeric>();
    assert_as_expr::<Uint<B, R>, Text>();
  }

  struct NonPolicy;
  generic_decimal::<U10, U2, i64>();
  generic_rounded_as_expr::<U10, U2, i64, NonPolicy>();
  generic_bytes::<U16, [u8; 2]>();
  generic_uint::<U64, u64>();
}

#[cfg(feature = "diesel-postgres")]
mod postgres_tests {
  use ::diesel::{
    ExpressionMethods, QueryDsl, debug_query,
    deserialize::FromSqlRow,
    pg::Pg,
    serialize::ToSql,
    sql_types::{Array, BigInt, Binary, Integer, Numeric, SmallInt},
  };
  use karat::{
    B256, Decimal, FixedBits, FixedBytes, FixedHash, H256, HalfEven, Int, NonZeroI15, NonZeroI31,
    NonZeroI63, NonZeroI256, NonZeroInt, NonZeroU15, NonZeroU31, NonZeroU63, NonZeroU256, Rounded,
    Saturating, Scaled, Uint, Wrapping, b256, dec, h, i0, i1, i15, i31, i63, i65, i256,
    typenum::{U0, U2, U4, U10, U16, U18, U32, U60, U64},
    u0, u15, u31, u63, u256, u320,
    web3::Address,
  };

  use super::{assert_from_sql_only, assert_sql_round_trip};

  ::diesel::table! {
    pg_items (id) {
      id -> Integer,
      price -> Numeric,
      opt_price -> Nullable<Numeric>,
      digest -> Binary,
      small_n -> SmallInt,
      big_n -> BigInt,
    }
  }

  fn assert_pg_array<T, St>()
  where
    Vec<T>: ToSql<Array<St>, Pg> + FromSqlRow<Array<St>, Pg>,
  {
  }

  #[test]
  fn postgres_traits_arrays_and_dsl() {
    type D10x2 = Decimal<U10, U2>;
    type S10x4 = Scaled<Decimal<U10, U4>>;
    type R10x2 = Rounded<D10x2, HalfEven>;
    type RS10x4 = Rounded<S10x4, HalfEven>;
    type TokenAmount = Decimal<U60, U18, u320>;

    assert_sql_round_trip::<D10x2, Numeric, Pg>();
    assert_sql_round_trip::<S10x4, Numeric, Pg>();
    assert_sql_round_trip::<R10x2, Numeric, Pg>();
    assert_sql_round_trip::<RS10x4, Numeric, Pg>();
    assert_sql_round_trip::<TokenAmount, Numeric, Pg>();
    assert_pg_array::<D10x2, Numeric>();
    assert_pg_array::<S10x4, Numeric>();
    assert_pg_array::<R10x2, Numeric>();

    assert_sql_round_trip::<B256, Binary, Pg>();
    assert_sql_round_trip::<Address, Binary, Pg>();
    assert_sql_round_trip::<H256, Binary, Pg>();
    assert_sql_round_trip::<b256, Binary, Pg>();
    assert_sql_round_trip::<FixedBytes<U0>, Binary, Pg>();
    assert_sql_round_trip::<FixedHash<U0>, Binary, Pg>();
    assert_sql_round_trip::<FixedBits<U0>, Binary, Pg>();
    assert_pg_array::<B256, Binary>();
    assert_pg_array::<Address, Binary>();
    assert_pg_array::<b256, Binary>();

    // Lossless `SmallInt`/`Integer`/`BigInt` and `Numeric` round-trip, plus polymorphic `FromSql`.
    assert_sql_round_trip::<u0, SmallInt, Pg>();
    assert_sql_round_trip::<u15, SmallInt, Pg>();
    assert_sql_round_trip::<u15, Integer, Pg>();
    assert_sql_round_trip::<u15, BigInt, Pg>();
    assert_sql_round_trip::<u15, Numeric, Pg>();
    assert_sql_round_trip::<Uint<U16>, Integer, Pg>();
    assert_sql_round_trip::<u31, Integer, Pg>();
    assert_sql_round_trip::<Uint<U32>, BigInt, Pg>();
    assert_sql_round_trip::<u63, BigInt, Pg>();
    assert_sql_round_trip::<Uint<U64>, Numeric, Pg>();
    assert_sql_round_trip::<u256, Numeric, Pg>();
    assert_from_sql_only::<u256, SmallInt, Pg>();
    assert_from_sql_only::<u256, Integer, Pg>();
    assert_from_sql_only::<u256, BigInt, Pg>();

    assert_sql_round_trip::<i0, SmallInt, Pg>();
    assert_sql_round_trip::<i1, SmallInt, Pg>();
    assert_sql_round_trip::<i15, SmallInt, Pg>();
    assert_sql_round_trip::<Int<U16>, SmallInt, Pg>();
    assert_sql_round_trip::<i31, Integer, Pg>();
    assert_sql_round_trip::<Int<U32>, Integer, Pg>();
    assert_sql_round_trip::<i63, BigInt, Pg>();
    assert_sql_round_trip::<Int<U64>, BigInt, Pg>();
    assert_sql_round_trip::<i65, Numeric, Pg>();
    assert_sql_round_trip::<i256, Numeric, Pg>();
    assert_from_sql_only::<i256, SmallInt, Pg>();
    assert_from_sql_only::<i256, Integer, Pg>();
    assert_from_sql_only::<i256, BigInt, Pg>();

    assert_sql_round_trip::<NonZeroU15, SmallInt, Pg>();
    assert_sql_round_trip::<NonZeroU31, Integer, Pg>();
    assert_sql_round_trip::<NonZeroU63, BigInt, Pg>();
    assert_sql_round_trip::<NonZeroU256, Numeric, Pg>();
    assert_sql_round_trip::<NonZeroI15, SmallInt, Pg>();
    assert_sql_round_trip::<NonZeroInt<U16>, SmallInt, Pg>();
    assert_sql_round_trip::<NonZeroI31, Integer, Pg>();
    assert_sql_round_trip::<NonZeroInt<U32>, Integer, Pg>();
    assert_sql_round_trip::<NonZeroI63, BigInt, Pg>();
    assert_sql_round_trip::<NonZeroInt<U64>, BigInt, Pg>();
    assert_sql_round_trip::<NonZeroI256, Numeric, Pg>();

    assert_pg_array::<u15, SmallInt>();
    assert_pg_array::<u63, BigInt>();
    assert_pg_array::<u256, Numeric>();
    assert_sql_round_trip::<Wrapping<D10x2>, Numeric, Pg>();
    assert_sql_round_trip::<Saturating<u256>, Numeric, Pg>();

    // Minimal bound: `Rounded` `ToSql<Numeric, Pg>` does NOT require `P: RoundingPolicy`.
    struct NonPolicy;
    fn check_rounded_to_sql<T: ToSql<Numeric, Pg>>() {}
    check_rounded_to_sql::<Rounded<D10x2, NonPolicy>>();

    // Heap storages (`Box`, `Rc`, `Arc`, `triomphe::Arc`).
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use std::rc::Rc;

      use karat::typenum::{U256, U320};

      assert_sql_round_trip::<Uint<U256, Box<[u64; 4]>>, Numeric, Pg>();
      assert_sql_round_trip::<Int<U256, Rc<[u64; 4]>>, Numeric, Pg>();
      assert_sql_round_trip::<FixedBytes<U256, Box<[u64; 4]>>, Binary, Pg>();
      assert_sql_round_trip::<Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>, Numeric, Pg>();
      #[cfg(target_has_atomic = "ptr")]
      {
        use std::sync::Arc;

        assert_sql_round_trip::<Decimal<U60, U18, Uint<U320, Arc<[u64; 5]>>>, Numeric, Pg>();
      }
    }
    #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
    {
      use karat::typenum::{U256, U320};

      assert_sql_round_trip::<Uint<U256, triomphe::Arc<[u64; 4]>>, Numeric, Pg>();
      assert_sql_round_trip::<Decimal<U60, U18, Uint<U320, triomphe::Arc<[u64; 5]>>>, Numeric, Pg>(
      );
    }

    // Query DSL compilation & `debug_query::<Pg, _>` smoke check.
    let price = dec!(12.34 as D10x2);
    let addr: Address = h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
    let query = pg_items::table
      .filter(pg_items::price.eq(&price))
      .filter(pg_items::opt_price.eq(Some(price)))
      .filter(pg_items::digest.eq(&addr))
      .filter(pg_items::small_n.eq(u15::MAX))
      .filter(pg_items::big_n.eq(Wrapping(u63::MAX)));
    let sql = debug_query::<Pg, _>(&query).to_string();
    assert!(sql.contains("pg_items"));

    let insert = ::diesel::insert_into(pg_items::table).values((
      pg_items::id.eq(1),
      pg_items::price.eq(price),
      pg_items::opt_price.eq(None::<D10x2>),
      pg_items::digest.eq(addr),
      pg_items::small_n.eq(i15::MIN),
      pg_items::big_n.eq(Int::<U64>::MIN),
    ));
    assert!(debug_query::<Pg, _>(&insert).to_string().contains("INSERT"));
  }
}

#[cfg(feature = "diesel-mysql")]
mod mysql_tests {
  use ::diesel::{
    ExpressionMethods, QueryDsl, debug_query,
    mysql::Mysql,
    serialize::ToSql,
    sql_types::{BigInt, Binary, Integer, Numeric, SmallInt, TinyInt, Unsigned},
  };
  use karat::{
    B256, Decimal, FixedBits, FixedBytes, FixedHash, HalfEven, Int, NonZeroInt, NonZeroUint,
    Rounded, Saturating, Scaled, Uint, Wrapping, b256, dec, h, i0, i7, i15, i31, i63, i65, i256,
    typenum::{U0, U2, U4, U7, U8, U10, U16, U18, U32, U60, U64},
    u0, u7, u15, u31, u63, u256, u320,
    web3::Address,
  };

  use super::{assert_as_expr, assert_from_sql_only, assert_sql_round_trip};

  ::diesel::table! {
    mysql_items (id) {
      id -> Integer,
      price -> Numeric,
      digest -> Binary,
      tiny_i -> TinyInt,
      u8_col -> Unsigned<TinyInt>,
      u64_col -> Unsigned<BigInt>,
    }
  }

  #[test]
  fn mysql_traits_unsigned_and_dsl() {
    type D10x2 = Decimal<U10, U2>;
    type S10x4 = Scaled<Decimal<U10, U4>>;
    type R10x2 = Rounded<D10x2, HalfEven>;
    type RS10x4 = Rounded<S10x4, HalfEven>;
    type TokenAmount = Decimal<U60, U18, u320>;

    assert_sql_round_trip::<D10x2, Numeric, Mysql>();
    assert_sql_round_trip::<S10x4, Numeric, Mysql>();
    assert_sql_round_trip::<R10x2, Numeric, Mysql>();
    assert_sql_round_trip::<RS10x4, Numeric, Mysql>();
    assert_sql_round_trip::<TokenAmount, Numeric, Mysql>();

    assert_sql_round_trip::<B256, Binary, Mysql>();
    assert_sql_round_trip::<Address, Binary, Mysql>();
    assert_sql_round_trip::<b256, Binary, Mysql>();
    assert_sql_round_trip::<FixedBytes<U0>, Binary, Mysql>();
    assert_sql_round_trip::<FixedHash<U0>, Binary, Mysql>();
    assert_sql_round_trip::<FixedBits<U0>, Binary, Mysql>();

    // MySQL signed (`TinyInt`/`SmallInt`/`Integer`/`BigInt`) and `Unsigned<...>` up to 64 bits.
    assert_as_expr::<u7, TinyInt>();
    assert_as_expr::<Uint<U8>, Unsigned<TinyInt>>();
    assert_as_expr::<Uint<U16>, Unsigned<SmallInt>>();
    assert_as_expr::<Uint<U32>, Unsigned<Integer>>();
    assert_as_expr::<Uint<U64>, Unsigned<BigInt>>();
    assert_as_expr::<Int<U8>, TinyInt>();
    assert_as_expr::<NonZeroUint<U7>, TinyInt>();
    assert_as_expr::<NonZeroUint<U64>, Unsigned<BigInt>>();
    assert_as_expr::<NonZeroInt<U8>, TinyInt>();

    assert_sql_round_trip::<u0, TinyInt, Mysql>();
    assert_sql_round_trip::<u7, TinyInt, Mysql>();
    assert_sql_round_trip::<Uint<U8>, Unsigned<TinyInt>, Mysql>();
    assert_sql_round_trip::<u15, SmallInt, Mysql>();
    assert_sql_round_trip::<Uint<U16>, Unsigned<SmallInt>, Mysql>();
    assert_sql_round_trip::<u31, Integer, Mysql>();
    assert_sql_round_trip::<Uint<U32>, Unsigned<Integer>, Mysql>();
    assert_sql_round_trip::<u63, BigInt, Mysql>();
    assert_sql_round_trip::<Uint<U64>, Unsigned<BigInt>, Mysql>();
    assert_sql_round_trip::<u256, Numeric, Mysql>();
    assert_from_sql_only::<u256, Unsigned<BigInt>, Mysql>();
    assert_from_sql_only::<u256, TinyInt, Mysql>();

    assert_sql_round_trip::<i0, TinyInt, Mysql>();
    assert_sql_round_trip::<i7, TinyInt, Mysql>();
    assert_sql_round_trip::<Int<U8>, TinyInt, Mysql>();
    assert_sql_round_trip::<i15, SmallInt, Mysql>();
    assert_sql_round_trip::<Int<U16>, SmallInt, Mysql>();
    assert_sql_round_trip::<i31, Integer, Mysql>();
    assert_sql_round_trip::<Int<U32>, Integer, Mysql>();
    assert_sql_round_trip::<i63, BigInt, Mysql>();
    assert_sql_round_trip::<Int<U64>, BigInt, Mysql>();
    assert_sql_round_trip::<i65, Numeric, Mysql>();
    assert_sql_round_trip::<i256, Numeric, Mysql>();
    assert_from_sql_only::<i256, Unsigned<BigInt>, Mysql>();

    assert_sql_round_trip::<NonZeroUint<U64>, Unsigned<BigInt>, Mysql>();
    assert_sql_round_trip::<NonZeroInt<U64>, BigInt, Mysql>();
    assert_sql_round_trip::<Wrapping<Uint<U64>>, Unsigned<BigInt>, Mysql>();
    assert_sql_round_trip::<Saturating<D10x2>, Numeric, Mysql>();

    struct NonPolicy;
    fn check_rounded_to_sql<T: ToSql<Numeric, Mysql>>() {}
    check_rounded_to_sql::<Rounded<D10x2, NonPolicy>>();

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use karat::typenum::{U256, U320};

      assert_sql_round_trip::<Uint<U256, Box<[u64; 4]>>, Numeric, Mysql>();
      assert_sql_round_trip::<Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>, Numeric, Mysql>();
    }
    #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
    {
      use karat::typenum::U320;

      type TriDec = Decimal<U60, U18, Uint<U320, triomphe::Arc<[u64; 5]>>>;
      assert_sql_round_trip::<TriDec, Numeric, Mysql>();
    }

    let price = dec!(99.95 as D10x2);
    let addr: Address = h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
    let query = mysql_items::table
      .filter(mysql_items::price.eq(&price))
      .filter(mysql_items::digest.eq(&addr))
      .filter(mysql_items::tiny_i.eq(Int::<U8>::MIN))
      .filter(mysql_items::u8_col.eq(Uint::<U8>::MAX))
      .filter(mysql_items::u64_col.eq(Uint::<U64>::MAX));
    assert!(
      debug_query::<Mysql, _>(&query)
        .to_string()
        .contains("mysql_items")
    );
  }
}

#[cfg(feature = "diesel-sqlite")]
mod sqlite_tests {
  use ::diesel::{
    Connection, ExpressionMethods, QueryDsl, RunQueryDsl, SqliteConnection,
    dsl::sql,
    serialize::ToSql,
    sql_types::{BigInt, Binary, Integer, Numeric, SmallInt, Text},
    sqlite::Sqlite,
  };
  use karat::{
    B256, Ceiling, Decimal, Down, FixedBits, FixedBytes, FixedHash, Floor, H1, HalfDown, HalfEven,
    HalfUp, Int, NonZeroI1, NonZeroI7, NonZeroI63, NonZeroI256, NonZeroU1, NonZeroU7, NonZeroU63,
    NonZeroU256, Rounded, RoundingPolicy, Saturating, Scaled, Uint, Up, Up05, Wrapping, b0, b1,
    b256, b4096, dec, h, i0, i1, i7, i15, i31, i63, i256, i4096,
    typenum::{U0, U1, U2, U4, U10, U12, U18, U60, U64, U308},
    u0, u1, u7, u15, u31, u63, u256, u320, u1024, u4096,
    web3::{Address, Pubkey},
  };

  use super::{assert_from_sql_only, assert_sql_round_trip};

  ::diesel::table! {
    sqlite_items (id) {
      id -> Integer,
      txt -> Nullable<Text>,
      num -> Nullable<Numeric>,
      bin -> Nullable<Binary>,
      i16_col -> Nullable<SmallInt>,
      i32_col -> Nullable<Integer>,
      i64_col -> Nullable<BigInt>,
    }
  }

  fn open_memory() -> SqliteConnection {
    let mut conn = SqliteConnection::establish(":memory:").expect("open in-memory SQLite");
    ::diesel::sql_query(
      "CREATE TABLE sqlite_items (\
        id INTEGER PRIMARY KEY, \
        txt TEXT, \
        num NUMERIC, \
        bin BLOB, \
        i16_col INTEGER, \
        i32_col INTEGER, \
        i64_col INTEGER\
      )",
    )
    .execute(&mut conn)
    .expect("create table");
    conn
  }

  #[test]
  fn sqlite_live_decimals_exact_scaled_rounded_and_floats() {
    type D10x2 = Decimal<U10, U2>;
    type D2x2 = Decimal<U2, U2>;
    type U4x2 = Decimal<U4, U2, u32>;
    type S10x4 = Scaled<Decimal<U10, U4>>;
    type TokenAmount = Decimal<U60, U18, u320>;

    assert_sql_round_trip::<D10x2, Text, Sqlite>();
    assert_sql_round_trip::<D10x2, Numeric, Sqlite>();
    assert_sql_round_trip::<S10x4, Text, Sqlite>();
    assert_sql_round_trip::<S10x4, Numeric, Sqlite>();
    assert_sql_round_trip::<Rounded<D2x2, HalfEven>, Text, Sqlite>();
    assert_sql_round_trip::<Rounded<D2x2, HalfEven>, Numeric, Sqlite>();
    assert_sql_round_trip::<B256, Binary, Sqlite>();
    assert_sql_round_trip::<u15, SmallInt, Sqlite>();
    assert_sql_round_trip::<u31, Integer, Sqlite>();
    assert_sql_round_trip::<u63, BigInt, Sqlite>();
    assert_sql_round_trip::<u256, Text, Sqlite>();
    assert_sql_round_trip::<u256, Numeric, Sqlite>();
    assert_from_sql_only::<u256, BigInt, Sqlite>();
    assert_from_sql_only::<i256, SmallInt, Sqlite>();
    struct NonPolicy;
    fn check_rounded_to_sql<T: ToSql<Text, Sqlite> + ToSql<Numeric, Sqlite>>() {}
    check_rounded_to_sql::<Rounded<D10x2, NonPolicy>>();

    let mut conn = open_memory();
    let d1 = dec!(12345.67 as D10x2);
    let d2 = dec!(-0.05 as D10x2);
    let s1: S10x4 = "-42.500000".parse().unwrap();
    let tok: TokenAmount = "1234567890.000000000000000001".parse().unwrap();
    let max308 = Decimal::<U308, U0, u1024>::MAX;

    // Insert via `Text` and `Numeric` columns (owned, borrowed, and `NULL`).
    ::diesel::insert_into(sqlite_items::table)
      .values((
        sqlite_items::id.eq(1),
        sqlite_items::txt.eq(d1),
        sqlite_items::num.eq(&d2),
      ))
      .execute(&mut conn)
      .unwrap();
    ::diesel::insert_into(sqlite_items::table)
      .values((
        sqlite_items::id.eq(2),
        sqlite_items::txt.eq(s1),
        sqlite_items::num.eq(None::<D10x2>),
      ))
      .execute(&mut conn)
      .unwrap();
    ::diesel::insert_into(sqlite_items::table)
      .values((sqlite_items::id.eq(3), sqlite_items::txt.eq(tok)))
      .execute(&mut conn)
      .unwrap();
    ::diesel::insert_into(sqlite_items::table)
      .values((sqlite_items::id.eq(4), sqlite_items::txt.eq(max308)))
      .execute(&mut conn)
      .unwrap();

    let got_d1: Option<D10x2> = sqlite_items::table
      .filter(sqlite_items::txt.eq(&d1))
      .select(sqlite_items::txt)
      .first(&mut conn)
      .unwrap();
    assert_eq!(got_d1, Some(d1));

    let got_d2: Option<D10x2> = sqlite_items::table
      .filter(sqlite_items::id.eq(1))
      .select(sqlite_items::num)
      .first(&mut conn)
      .unwrap();
    assert_eq!(got_d2, Some(d2));

    let got_s1: Option<S10x4> = sqlite_items::table
      .filter(sqlite_items::id.eq(2))
      .select(sqlite_items::txt)
      .first(&mut conn)
      .unwrap();
    assert_eq!(got_s1, Some(s1));
    assert_eq!(got_s1.unwrap().scale(), 6);

    let got_null: Option<D10x2> = sqlite_items::table
      .filter(sqlite_items::id.eq(2))
      .select(sqlite_items::num)
      .first(&mut conn)
      .unwrap();
    assert_eq!(got_null, None);

    let got_tok: Option<TokenAmount> = sqlite_items::table
      .filter(sqlite_items::id.eq(3))
      .select(sqlite_items::txt)
      .first(&mut conn)
      .unwrap();
    assert_eq!(got_tok, Some(tok));

    let got_max308: Option<Decimal<U308, U0, u1024>> = sqlite_items::table
      .filter(sqlite_items::id.eq(4))
      .select(sqlite_items::txt)
      .first(&mut conn)
      .unwrap();
    assert_eq!(got_max308, Some(max308));

    // Lossless SQLite `INTEGER` decodes into `Decimal` and `Scaled`.
    let from_int: D10x2 = ::diesel::select(sql::<Numeric>("-42"))
      .get_result(&mut conn)
      .unwrap();
    assert_eq!(from_int, dec!(-42 as D10x2));
    let from_int_sc: S10x4 = ::diesel::select(sql::<Numeric>("7"))
      .get_result(&mut conn)
      .unwrap();
    assert_eq!(from_int_sc.value(), &dec!(7 as Decimal<U10, U4>));
    assert_eq!(from_int_sc.scale(), 0);

    // Strict `Decimal` / `Scaled` reject SQLite `REAL` (`LossyFloat`), precision loss, negative
    // unsigned, and BLOB values.
    assert!(
      ::diesel::select(sql::<Numeric>("0.1"))
        .get_result::<D10x2>(&mut conn)
        .is_err()
    );
    assert!(
      ::diesel::select(sql::<Text>("1.5"))
        .get_result::<S10x4>(&mut conn)
        .is_err()
    );
    assert!(
      ::diesel::select(sql::<Text>("'1.005'"))
        .get_result::<D2x2>(&mut conn)
        .is_err()
    );
    assert!(
      ::diesel::select(sql::<Numeric>("-1"))
        .get_result::<U4x2>(&mut conn)
        .is_err()
    );
    assert!(
      ::diesel::select(sql::<Text>("X'0102'"))
        .get_result::<D2x2>(&mut conn)
        .is_err()
    );

    // `Rounded` performs exact single-rounding on excess TEXT digits and SQLite `REAL` floats.
    fn select_rounded<P: RoundingPolicy>(conn: &mut SqliteConnection, expr: &str) -> D2x2 {
      ::diesel::select(sql::<Text>(expr))
        .get_result::<Rounded<D2x2, P>>(conn)
        .unwrap()
        .into_inner()
    }

    assert_eq!(select_rounded::<Up>(&mut conn, "'1.005'"), dec!(1.01));
    assert_eq!(select_rounded::<Down>(&mut conn, "'1.005'"), dec!(1.00));
    assert_eq!(select_rounded::<Ceiling>(&mut conn, "'1.005'"), dec!(1.01));
    assert_eq!(select_rounded::<Floor>(&mut conn, "'1.005'"), dec!(1.00));
    assert_eq!(select_rounded::<HalfUp>(&mut conn, "'1.005'"), dec!(1.01));
    assert_eq!(select_rounded::<HalfDown>(&mut conn, "'1.005'"), dec!(1.00));
    assert_eq!(select_rounded::<HalfEven>(&mut conn, "'1.005'"), dec!(1.00));
    assert_eq!(select_rounded::<Up05>(&mut conn, "'1.005'"), dec!(1.01));

    // SQLite `REAL` `0.1` (`f64` > 0.1) rounds up under `Up`/`Ceiling` and to `0.10` under
    // `HalfEven`.
    assert_eq!(select_rounded::<HalfEven>(&mut conn, "0.1"), dec!(0.10));
    assert_eq!(select_rounded::<Up>(&mut conn, "0.1"), dec!(0.11));
    assert_eq!(select_rounded::<Floor>(&mut conn, "0.1"), dec!(0.10));

    type RS2x2 = Rounded<Scaled<D2x2>, HalfEven>;
    let rs_exact: RS2x2 = ::diesel::select(sql::<Text>("'1.2000'"))
      .get_result(&mut conn)
      .unwrap();
    assert_eq!(rs_exact.as_inner().value(), &dec!(1.20 as D2x2));
    assert_eq!(rs_exact.as_inner().scale(), 4);

    let rs_rounded: RS2x2 = ::diesel::select(sql::<Text>("'1.235'"))
      .get_result(&mut conn)
      .unwrap();
    assert_eq!(rs_rounded.as_inner().value(), &dec!(1.24 as D2x2));
    assert_eq!(rs_rounded.as_inner().scale(), 2);

    let rs_float: RS2x2 = ::diesel::select(sql::<Numeric>("1.5"))
      .get_result(&mut conn)
      .unwrap();
    assert_eq!(rs_float.as_inner().value(), &dec!(1.50 as D2x2));
    assert_eq!(rs_float.as_inner().scale(), 2);
  }

  #[test]
  fn sqlite_live_bytes_integers_wrappers_and_heaps() {
    let mut conn = open_memory();

    let addr: Address = h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
    let pk: Pubkey = h!("0x0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20");
    let b256_val = B256::from_be_bytes(pk.to_be_bytes());
    let bits256 = b256::from_uint(u256::from_be_bytes(pk.to_be_bytes()));

    // Binary columns (`FixedBytes`, `FixedHash`, `FixedBits`), integer columns, and text wide ints.
    ::diesel::insert_into(sqlite_items::table)
      .values((
        sqlite_items::id.eq(1),
        sqlite_items::txt.eq(u256::MAX),
        sqlite_items::num.eq(i256::MIN),
        sqlite_items::bin.eq(&addr),
        sqlite_items::i16_col.eq(u15::MAX),
        sqlite_items::i32_col.eq(u31::MAX),
        sqlite_items::i64_col.eq(u63::MAX),
      ))
      .execute(&mut conn)
      .unwrap();

    let got_addr: Option<Address> = sqlite_items::table
      .filter(sqlite_items::bin.eq(&addr))
      .select(sqlite_items::bin)
      .first(&mut conn)
      .unwrap();
    assert_eq!(got_addr, Some(addr));

    let got_u15: Option<u15> = sqlite_items::table
      .filter(sqlite_items::id.eq(1))
      .select(sqlite_items::i16_col)
      .first(&mut conn)
      .unwrap();
    assert_eq!(got_u15, Some(u15::MAX));

    let got_u31: Option<u31> = sqlite_items::table
      .filter(sqlite_items::id.eq(1))
      .select(sqlite_items::i32_col)
      .first(&mut conn)
      .unwrap();
    assert_eq!(got_u31, Some(u31::MAX));

    let got_u63: Option<u63> = sqlite_items::table
      .filter(sqlite_items::id.eq(1))
      .select(sqlite_items::i64_col)
      .first(&mut conn)
      .unwrap();
    assert_eq!(got_u63, Some(u63::MAX));

    let got_u256: Option<u256> = sqlite_items::table
      .filter(sqlite_items::id.eq(1))
      .select(sqlite_items::txt)
      .first(&mut conn)
      .unwrap();
    assert_eq!(got_u256, Some(u256::MAX));

    let got_i256: Option<i256> = sqlite_items::table
      .filter(sqlite_items::id.eq(1))
      .select(sqlite_items::num)
      .first(&mut conn)
      .unwrap();
    assert_eq!(got_i256, Some(i256::MIN));

    // Polymorphic `INTEGER` -> `u256` and `TEXT` -> `u7`.
    let poly_u256: Option<u256> = sqlite_items::table
      .filter(sqlite_items::id.eq(1))
      .select(sqlite_items::i64_col)
      .first(&mut conn)
      .unwrap();
    assert_eq!(poly_u256, Some(u256::from(i64::MAX as u64)));
    assert_eq!(
      ::diesel::select(sql::<Text>("'127.00'"))
        .get_result::<u7>(&mut conn)
        .unwrap(),
      u7::MAX
    );

    // Zero-bit, partial-byte (`U1`, `U12`), and wide 4096-bit binary + integer round-trips.
    let fb12: FixedBytes<U12> = "0x0abc".parse().unwrap();
    let wide_be: Vec<u8> = (0..512u32).map(|i| (i as u8).wrapping_mul(19)).collect();
    let bits4096 = b4096::from_uint(u4096::checked_from_be_slice(&wide_be).unwrap());

    ::diesel::insert_into(sqlite_items::table)
      .values((
        sqlite_items::id.eq(2),
        sqlite_items::txt.eq(u4096::MAX),
        sqlite_items::num.eq(i4096::MIN),
        sqlite_items::bin.eq(b256_val),
        sqlite_items::i16_col.eq(i15::MIN),
        sqlite_items::i32_col.eq(i31::MIN),
        sqlite_items::i64_col.eq(Int::<U64>::MIN),
      ))
      .execute(&mut conn)
      .unwrap();
    ::diesel::insert_into(sqlite_items::table)
      .values((
        sqlite_items::id.eq(3),
        sqlite_items::txt.eq(Wrapping(NonZeroU256::MAX)),
        sqlite_items::num.eq(Saturating(NonZeroI256::MIN)),
        sqlite_items::bin.eq(bits256),
        sqlite_items::i16_col.eq(NonZeroI1::MIN),
        sqlite_items::i32_col.eq(NonZeroU1::ONE),
        sqlite_items::i64_col.eq(NonZeroI63::MAX),
      ))
      .execute(&mut conn)
      .unwrap();
    ::diesel::insert_into(sqlite_items::table)
      .values((
        sqlite_items::id.eq(4),
        sqlite_items::bin.eq(fb12),
        sqlite_items::i16_col.eq(u0::ZERO),
        sqlite_items::i32_col.eq(i0::ZERO),
        sqlite_items::i64_col.eq(NonZeroU63::MAX),
      ))
      .execute(&mut conn)
      .unwrap();
    ::diesel::insert_into(sqlite_items::table)
      .values((sqlite_items::id.eq(5), sqlite_items::bin.eq(bits4096)))
      .execute(&mut conn)
      .unwrap();
    ::diesel::insert_into(sqlite_items::table)
      .values((
        sqlite_items::id.eq(6),
        sqlite_items::bin.eq(FixedBytes::<U0>::ZERO),
      ))
      .execute(&mut conn)
      .unwrap();
    ::diesel::insert_into(sqlite_items::table)
      .values((
        sqlite_items::id.eq(7),
        sqlite_items::bin.eq(b1::from_uint(u1::ONE)),
      ))
      .execute(&mut conn)
      .unwrap();

    assert_eq!(
      sqlite_items::table
        .filter(sqlite_items::id.eq(2))
        .select((
          sqlite_items::txt,
          sqlite_items::num,
          sqlite_items::bin,
          sqlite_items::i16_col,
          sqlite_items::i32_col,
          sqlite_items::i64_col,
        ))
        .first::<(
          Option<u4096>,
          Option<i4096>,
          Option<B256>,
          Option<i15>,
          Option<i31>,
          Option<Int<U64>>,
        )>(&mut conn)
        .unwrap(),
      (
        Some(u4096::MAX),
        Some(i4096::MIN),
        Some(b256_val),
        Some(i15::MIN),
        Some(i31::MIN),
        Some(Int::<U64>::MIN),
      )
    );
    assert_eq!(
      sqlite_items::table
        .filter(sqlite_items::id.eq(3))
        .select((
          sqlite_items::txt,
          sqlite_items::num,
          sqlite_items::bin,
          sqlite_items::i16_col,
          sqlite_items::i32_col,
          sqlite_items::i64_col,
        ))
        .first::<(
          Option<Wrapping<NonZeroU256>>,
          Option<Saturating<NonZeroI256>>,
          Option<b256>,
          Option<NonZeroI1>,
          Option<NonZeroU1>,
          Option<NonZeroI63>,
        )>(&mut conn)
        .unwrap(),
      (
        Some(Wrapping(NonZeroU256::MAX)),
        Some(Saturating(NonZeroI256::MIN)),
        Some(bits256),
        Some(NonZeroI1::MIN),
        Some(NonZeroU1::ONE),
        Some(NonZeroI63::MAX),
      )
    );
    assert_eq!(
      sqlite_items::table
        .filter(sqlite_items::id.eq(4))
        .select((
          sqlite_items::bin,
          sqlite_items::i16_col,
          sqlite_items::i32_col,
          sqlite_items::i64_col,
        ))
        .first::<(
          Option<FixedBytes<U12>>,
          Option<u0>,
          Option<i0>,
          Option<NonZeroU63>
        )>(&mut conn)
        .unwrap(),
      (
        Some(fb12),
        Some(u0::ZERO),
        Some(i0::ZERO),
        Some(NonZeroU63::MAX)
      )
    );
    assert_eq!(
      sqlite_items::table
        .filter(sqlite_items::id.eq(5))
        .select(sqlite_items::bin)
        .first::<Option<b4096>>(&mut conn)
        .unwrap(),
      Some(bits4096)
    );
    assert_eq!(
      sqlite_items::table
        .filter(sqlite_items::id.eq(6))
        .select(sqlite_items::bin)
        .first::<Option<b0>>(&mut conn)
        .unwrap(),
      Some(b0::ZERO)
    );
    assert_eq!(
      sqlite_items::table
        .filter(sqlite_items::id.eq(7))
        .select(sqlite_items::bin)
        .first::<Option<H1>>(&mut conn)
        .unwrap(),
      Some(H1::from_fixed_bytes(
        FixedBytes::<U1>::try_from_slice(&[0x01]).unwrap()
      ))
    );

    // Binary and integer error paths (dirty high bits, wrong length, overflow, negative, zero,
    // fractional text, and float storage class).
    assert!(
      ::diesel::select(sql::<Binary>("X'1abc'"))
        .get_result::<FixedBytes<U12>>(&mut conn)
        .is_err()
    );
    assert!(
      ::diesel::select(sql::<Binary>("X'1abc'"))
        .get_result::<FixedHash<U12>>(&mut conn)
        .is_err()
    );
    assert!(
      ::diesel::select(sql::<Binary>("X'1abc'"))
        .get_result::<FixedBits<U12>>(&mut conn)
        .is_err()
    );
    assert!(
      ::diesel::select(sql::<Binary>("X'0a'"))
        .get_result::<FixedBytes<U12>>(&mut conn)
        .is_err()
    );
    assert!(
      ::diesel::select(sql::<BigInt>("-1"))
        .get_result::<u7>(&mut conn)
        .is_err()
    );
    assert!(
      ::diesel::select(sql::<BigInt>("128"))
        .get_result::<u7>(&mut conn)
        .is_err()
    );
    assert!(
      ::diesel::select(sql::<BigInt>("64"))
        .get_result::<i7>(&mut conn)
        .is_err()
    );
    assert!(
      ::diesel::select(sql::<BigInt>("0"))
        .get_result::<NonZeroU7>(&mut conn)
        .is_err()
    );
    assert!(
      ::diesel::select(sql::<Text>("'0.00'"))
        .get_result::<NonZeroI7>(&mut conn)
        .is_err()
    );
    assert!(
      ::diesel::select(sql::<Text>("'1.5'"))
        .get_result::<u7>(&mut conn)
        .is_err()
    );
    assert!(
      ::diesel::select(sql::<Numeric>("1.0"))
        .get_result::<u7>(&mut conn)
        .is_err()
    );
    assert_eq!(
      ::diesel::select(sql::<BigInt>("-1"))
        .get_result::<i1>(&mut conn)
        .unwrap(),
      i1::MIN
    );
    assert_eq!(
      ::diesel::select(sql::<BigInt>("-1"))
        .get_result::<i63>(&mut conn)
        .unwrap(),
      i63::new(-1)
    );

    // Heap storages (`Box`, `Rc`, `Arc`, `triomphe::Arc`).
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use std::rc::Rc;

      use karat::typenum::{U256, U320};

      type BoxU256 = Uint<U256, Box<[u64; 4]>>;
      type RcI256 = Int<U256, Rc<[u64; 4]>>;
      type BoxDec = Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>;

      let inline_d: Decimal<U60, U18, u320> = "42.125".parse().unwrap();
      let box_d = BoxDec::from_inline(inline_d);
      ::diesel::insert_into(sqlite_items::table)
        .values((sqlite_items::id.eq(10), sqlite_items::txt.eq(&box_d)))
        .execute(&mut conn)
        .unwrap();
      assert_eq!(
        sqlite_items::table
          .filter(sqlite_items::id.eq(10))
          .select(sqlite_items::txt)
          .first::<Option<BoxDec>>(&mut conn)
          .unwrap(),
        Some(box_d)
      );

      let box_u: Option<BoxU256> = sqlite_items::table
        .filter(sqlite_items::id.eq(1))
        .select(sqlite_items::txt)
        .first(&mut conn)
        .unwrap();
      assert!(box_u.is_some());

      let rc_i: Option<RcI256> = sqlite_items::table
        .filter(sqlite_items::id.eq(1))
        .select(sqlite_items::num)
        .first(&mut conn)
        .unwrap();
      assert!(rc_i.is_some());

      #[cfg(target_has_atomic = "ptr")]
      {
        use std::sync::Arc;

        type ArcDec = Decimal<U60, U18, Uint<U320, Arc<[u64; 5]>>>;
        let arc_d = ArcDec::from_inline(inline_d);
        assert_eq!(
          sqlite_items::table
            .filter(sqlite_items::id.eq(10))
            .select(sqlite_items::txt)
            .first::<Option<ArcDec>>(&mut conn)
            .unwrap(),
          Some(arc_d)
        );
      }
    }

    #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
    {
      use karat::typenum::U320;

      type TriDec = Decimal<U60, U18, Uint<U320, triomphe::Arc<[u64; 5]>>>;
      let inline_d: Decimal<U60, U18, u320> = "42.125".parse().unwrap();
      let tri_d = TriDec::from_inline(inline_d);
      ::diesel::insert_into(sqlite_items::table)
        .values((sqlite_items::id.eq(11), sqlite_items::txt.eq(&tri_d)))
        .execute(&mut conn)
        .unwrap();
      assert_eq!(
        sqlite_items::table
          .filter(sqlite_items::id.eq(11))
          .select(sqlite_items::txt)
          .first::<Option<TriDec>>(&mut conn)
          .unwrap(),
        Some(tri_d)
      );
    }
  }
}
