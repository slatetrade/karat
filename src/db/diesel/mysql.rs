//! `diesel` MySQL (`Mysql`) `ToSql`, `FromSql`, and MySQL-specific `AsExpression` implementations
//! (zero `unsafe`).

use ::diesel::{
  backend::Backend,
  deserialize::{self, FromSql},
  expression::AsExpression,
  internal::derives::as_expression::Bound,
  mysql::{Mysql, MysqlValue},
  serialize::{self, IsNull, Output, ToSql},
  sql_types::{BigInt, Binary, Integer, Nullable, Numeric, SmallInt, TinyInt, Unsigned},
};
use typenum::{B1, IsLessOrEqual, U7, U8, U15, U16, U31, U32, U63, U64};

use super::{
  box_err, host_std::io::Write as _, impl_diesel_as_expression, write_fixed_bits_io,
  write_fixed_bytes_io,
};
use crate::{
  BytesRepr, Decimal, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedHash, Int, IntRepr, Layout,
  NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr, Rounded, RoundingPolicy, Scaled,
  Storage, Uint, UintRepr,
  db::{
    decode_fixed_bits_slice,
    text::{
      decode_decimal_str, decode_int_i64, decode_int_str, decode_int_u64, decode_scaled_str,
      decode_uint_i64, decode_uint_str, decode_uint_u64,
    },
  },
  integer::Parts,
  layout::Token,
};

// ============================================================================
// MySQL-specific `AsExpression` (`TinyInt` and `Unsigned<...>`)
// ============================================================================

impl_diesel_as_expression!(
  feature = "diesel-mysql";
  generics = [B, R];
  ty = Uint<B, R>;
  where = [B: FitsBits<R> + IsLessOrEqual<U7, Output = B1>, R: UintRepr,];
  sql_types = [TinyInt];
);
impl_diesel_as_expression!(
  feature = "diesel-mysql";
  generics = [B, R];
  ty = Uint<B, R>;
  where = [B: FitsBits<R> + IsLessOrEqual<U8, Output = B1>, R: UintRepr,];
  sql_types = [Unsigned<TinyInt>];
);
impl_diesel_as_expression!(
  feature = "diesel-mysql";
  generics = [B, R];
  ty = Uint<B, R>;
  where = [B: FitsBits<R> + IsLessOrEqual<U16, Output = B1>, R: UintRepr,];
  sql_types = [Unsigned<SmallInt>];
);
impl_diesel_as_expression!(
  feature = "diesel-mysql";
  generics = [B, R];
  ty = Uint<B, R>;
  where = [B: FitsBits<R> + IsLessOrEqual<U32, Output = B1>, R: UintRepr,];
  sql_types = [Unsigned<Integer>];
);
impl_diesel_as_expression!(
  feature = "diesel-mysql";
  generics = [B, R];
  ty = Uint<B, R>;
  where = [B: FitsBits<R> + IsLessOrEqual<U64, Output = B1>, R: UintRepr,];
  sql_types = [Unsigned<BigInt>];
);

impl_diesel_as_expression!(
  feature = "diesel-mysql";
  generics = [B, R];
  ty = Int<B, R>;
  where = [B: FitsBits<R> + IsLessOrEqual<U8, Output = B1>, R: IntRepr,];
  sql_types = [TinyInt];
);

impl_diesel_as_expression!(
  feature = "diesel-mysql";
  generics = [B, R];
  ty = NonZeroUint<B, R>;
  where = [B: FitsBits<R::Integer> + IsLessOrEqual<U7, Output = B1>, R: NonZeroUintRepr,];
  sql_types = [TinyInt];
);
impl_diesel_as_expression!(
  feature = "diesel-mysql";
  generics = [B, R];
  ty = NonZeroUint<B, R>;
  where = [B: FitsBits<R::Integer> + IsLessOrEqual<U8, Output = B1>, R: NonZeroUintRepr,];
  sql_types = [Unsigned<TinyInt>];
);
impl_diesel_as_expression!(
  feature = "diesel-mysql";
  generics = [B, R];
  ty = NonZeroUint<B, R>;
  where = [B: FitsBits<R::Integer> + IsLessOrEqual<U16, Output = B1>, R: NonZeroUintRepr,];
  sql_types = [Unsigned<SmallInt>];
);
impl_diesel_as_expression!(
  feature = "diesel-mysql";
  generics = [B, R];
  ty = NonZeroUint<B, R>;
  where = [B: FitsBits<R::Integer> + IsLessOrEqual<U32, Output = B1>, R: NonZeroUintRepr,];
  sql_types = [Unsigned<Integer>];
);
impl_diesel_as_expression!(
  feature = "diesel-mysql";
  generics = [B, R];
  ty = NonZeroUint<B, R>;
  where = [B: FitsBits<R::Integer> + IsLessOrEqual<U64, Output = B1>, R: NonZeroUintRepr,];
  sql_types = [Unsigned<BigInt>];
);

impl_diesel_as_expression!(
  feature = "diesel-mysql";
  generics = [B, R];
  ty = NonZeroInt<B, R>;
  where = [B: FitsBits<R::Integer> + IsLessOrEqual<U8, Output = B1>, R: NonZeroIntRepr,];
  sql_types = [TinyInt];
);

// ============================================================================
// `Decimal`, `Scaled`, and `Rounded` (`Numeric`)
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<I, F, R> ToSql<Numeric, Mysql> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Mysql>) -> serialize::Result {
    write!(out, "{self}")?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<I, F, R> FromSql<Numeric, Mysql> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn from_sql(bytes: MysqlValue<'_>) -> deserialize::Result<Self> {
    let s = core::str::from_utf8(bytes.as_bytes())?;
    decode_decimal_str::<I, F, R>(s, None)
      .map(|(dec, _, _)| dec)
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<I, F, R> ToSql<Numeric, Mysql> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Mysql>) -> serialize::Result {
    let prec = usize::from(self.scale());
    write!(out, "{:.prec$}", self.value())?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<I, F, R> FromSql<Numeric, Mysql> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn from_sql(bytes: MysqlValue<'_>) -> deserialize::Result<Self> {
    let s = core::str::from_utf8(bytes.as_bytes())?;
    decode_scaled_str::<I, F, R>(s, None).map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<I, F, R, P> ToSql<Numeric, Mysql> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Mysql>) -> serialize::Result {
    self.as_inner().to_sql(out)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<I, F, R, P> FromSql<Numeric, Mysql> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  #[inline]
  fn from_sql(bytes: MysqlValue<'_>) -> deserialize::Result<Self> {
    let s = core::str::from_utf8(bytes.as_bytes())?;
    decode_decimal_str::<I, F, R>(s, Some(P::MODE))
      .map(|(dec, _, _)| Self::new(dec))
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<I, F, R, P> ToSql<Numeric, Mysql> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Mysql>) -> serialize::Result {
    self.as_inner().to_sql(out)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<I, F, R, P> FromSql<Numeric, Mysql> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  #[inline]
  fn from_sql(bytes: MysqlValue<'_>) -> deserialize::Result<Self> {
    let s = core::str::from_utf8(bytes.as_bytes())?;
    decode_scaled_str::<I, F, R>(s, Some(P::MODE))
      .map(Self::new)
      .map_err(box_err)
  }
}

// ============================================================================
// `FixedBytes`, `FixedHash`, and `FixedBits` (`Binary`)
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<B, R> ToSql<Binary, Mysql> for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Mysql>) -> serialize::Result {
    write_fixed_bytes_io(self, out)?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<B, R> FromSql<Binary, Mysql> for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn from_sql(bytes: MysqlValue<'_>) -> deserialize::Result<Self> {
    Self::try_from_slice(bytes.as_bytes()).map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<B, R> ToSql<Binary, Mysql> for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Mysql>) -> serialize::Result {
    write_fixed_bytes_io(&self.bytes, out)?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<B, R> FromSql<Binary, Mysql> for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn from_sql(bytes: MysqlValue<'_>) -> deserialize::Result<Self> {
    FixedBytes::<B, R>::try_from_slice(bytes.as_bytes())
      .map(Self::from_fixed_bytes)
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<B, R> ToSql<Binary, Mysql> for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Mysql>) -> serialize::Result {
    write_fixed_bits_io(self, out)?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<B, R> FromSql<Binary, Mysql> for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn from_sql(bytes: MysqlValue<'_>) -> deserialize::Result<Self> {
    decode_fixed_bits_slice(bytes.as_bytes()).map_err(box_err)
  }
}

// ============================================================================
// `Uint`, `Int`, `NonZeroUint`, and `NonZeroInt` (`Numeric`, signed & unsigned ints)
// ============================================================================

macro_rules! cast_word {
  (u64, $w:expr) => {
    $w
  };
  ($ty:ty, $w:expr) => {
    $w as $ty
  };
}

macro_rules! widen_int {
  (i64, $v:expr) => {
    $v
  };
  (u64, $v:expr) => {
    $v
  };
  (i8, $v:expr) => {
    i64::from($v)
  };
  (i16, $v:expr) => {
    i64::from($v)
  };
  (i32, $v:expr) => {
    i64::from($v)
  };
  (u8, $v:expr) => {
    u64::from($v)
  };
  (u16, $v:expr) => {
    u64::from($v)
  };
  (u32, $v:expr) => {
    u64::from($v)
  };
}

macro_rules! impl_mysql_uint_int_types {
  ($($sql_ty:ty, $bound:ty, $prim:tt, $decode:ident);+ $(;)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
    impl<B, R> ToSql<$sql_ty, Mysql> for Uint<B, R>
    where
      B: FitsBits<R> + IsLessOrEqual<$bound, Output = B1>,
      R: UintRepr,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Mysql>) -> serialize::Result {
        let val = cast_word!($prim, self.repr.word(0, Token::new()));
        <$prim as ToSql<$sql_ty, Mysql>>::to_sql(&val, &mut out.reborrow())
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
    impl<B, R> FromSql<$sql_ty, Mysql> for Uint<B, R>
    where
      B: FitsBits<R>,
      R: UintRepr,
    {
      #[inline]
      fn from_sql(bytes: MysqlValue<'_>) -> deserialize::Result<Self> {
        let val = <$prim as FromSql<$sql_ty, Mysql>>::from_sql(bytes)?;
        $decode(widen_int!($prim, val), false).map_err(box_err)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
    impl<B, R> ToSql<$sql_ty, Mysql> for NonZeroUint<B, R>
    where
      B: FitsBits<R::Integer> + IsLessOrEqual<$bound, Output = B1>,
      R: NonZeroUintRepr,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Mysql>) -> serialize::Result {
        let val = cast_word!($prim, self.integer().repr.word(0, Token::new()));
        <$prim as ToSql<$sql_ty, Mysql>>::to_sql(&val, &mut out.reborrow())
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
    impl<B, R> FromSql<$sql_ty, Mysql> for NonZeroUint<B, R>
    where
      B: FitsBits<R::Integer>,
      R: NonZeroUintRepr,
    {
      #[inline]
      fn from_sql(bytes: MysqlValue<'_>) -> deserialize::Result<Self> {
        let val = <$prim as FromSql<$sql_ty, Mysql>>::from_sql(bytes)?;
        $decode::<B, R::Integer>(widen_int!($prim, val), true)
          .map(Self::known)
          .map_err(box_err)
      }
    }
  )+};
}

impl_mysql_uint_int_types!(
  TinyInt, U7, i8, decode_uint_i64;
  SmallInt, U15, i16, decode_uint_i64;
  Integer, U31, i32, decode_uint_i64;
  BigInt, U63, i64, decode_uint_i64;
  Unsigned<TinyInt>, U8, u8, decode_uint_u64;
  Unsigned<SmallInt>, U16, u16, decode_uint_u64;
  Unsigned<Integer>, U32, u32, decode_uint_u64;
  Unsigned<BigInt>, U64, u64, decode_uint_u64;
);

macro_rules! impl_mysql_signed_int_types {
  ($($sql_ty:ty, $bound:ty, $prim:tt);+ $(;)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
    impl<B, R> ToSql<$sql_ty, Mysql> for Int<B, R>
    where
      B: FitsBits<R> + IsLessOrEqual<$bound, Output = B1>,
      R: IntRepr,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Mysql>) -> serialize::Result {
        let val = cast_word!($prim, self.repr.word(0, Token::new()));
        <$prim as ToSql<$sql_ty, Mysql>>::to_sql(&val, &mut out.reborrow())
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
    impl<B, R> FromSql<$sql_ty, Mysql> for Int<B, R>
    where
      B: FitsBits<R>,
      R: IntRepr,
    {
      #[inline]
      fn from_sql(bytes: MysqlValue<'_>) -> deserialize::Result<Self> {
        let val = <$prim as FromSql<$sql_ty, Mysql>>::from_sql(bytes)?;
        decode_int_i64(widen_int!($prim, val), false).map_err(box_err)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
    impl<B, R> ToSql<$sql_ty, Mysql> for NonZeroInt<B, R>
    where
      B: FitsBits<R::Integer> + IsLessOrEqual<$bound, Output = B1>,
      R: NonZeroIntRepr,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Mysql>) -> serialize::Result {
        let val = cast_word!($prim, self.integer().repr.word(0, Token::new()));
        <$prim as ToSql<$sql_ty, Mysql>>::to_sql(&val, &mut out.reborrow())
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
    impl<B, R> FromSql<$sql_ty, Mysql> for NonZeroInt<B, R>
    where
      B: FitsBits<R::Integer>,
      R: NonZeroIntRepr,
    {
      #[inline]
      fn from_sql(bytes: MysqlValue<'_>) -> deserialize::Result<Self> {
        let val = <$prim as FromSql<$sql_ty, Mysql>>::from_sql(bytes)?;
        decode_int_i64::<B, R::Integer>(widen_int!($prim, val), true)
          .map(Self::known)
          .map_err(box_err)
      }
    }
  )+};
}

impl_mysql_signed_int_types!(
  TinyInt, U8, i8;
  SmallInt, U16, i16;
  Integer, U32, i32;
  BigInt, U64, i64;
);

macro_rules! impl_mysql_int_from_unsigned {
  ($($sql_ty:ty, $prim:tt);+ $(;)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
    impl<B, R> FromSql<$sql_ty, Mysql> for Int<B, R>
    where
      B: FitsBits<R>,
      R: IntRepr,
    {
      #[inline]
      fn from_sql(bytes: MysqlValue<'_>) -> deserialize::Result<Self> {
        let val = <$prim as FromSql<$sql_ty, Mysql>>::from_sql(bytes)?;
        decode_int_u64(widen_int!($prim, val), false).map_err(box_err)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
    impl<B, R> FromSql<$sql_ty, Mysql> for NonZeroInt<B, R>
    where
      B: FitsBits<R::Integer>,
      R: NonZeroIntRepr,
    {
      #[inline]
      fn from_sql(bytes: MysqlValue<'_>) -> deserialize::Result<Self> {
        let val = <$prim as FromSql<$sql_ty, Mysql>>::from_sql(bytes)?;
        decode_int_u64::<B, R::Integer>(widen_int!($prim, val), true)
          .map(Self::known)
          .map_err(box_err)
      }
    }
  )+};
}

impl_mysql_int_from_unsigned!(
  Unsigned<TinyInt>, u8;
  Unsigned<SmallInt>, u16;
  Unsigned<Integer>, u32;
  Unsigned<BigInt>, u64;
);

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<B, R> ToSql<Numeric, Mysql> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Mysql>) -> serialize::Result {
    write!(out, "{self}")?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<B, R> FromSql<Numeric, Mysql> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn from_sql(bytes: MysqlValue<'_>) -> deserialize::Result<Self> {
    let s = core::str::from_utf8(bytes.as_bytes())?;
    decode_uint_str(s, false).map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<B, R> ToSql<Numeric, Mysql> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Mysql>) -> serialize::Result {
    write!(out, "{self}")?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<B, R> FromSql<Numeric, Mysql> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn from_sql(bytes: MysqlValue<'_>) -> deserialize::Result<Self> {
    let s = core::str::from_utf8(bytes.as_bytes())?;
    decode_int_str(s, false).map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<B, R> ToSql<Numeric, Mysql> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Mysql>) -> serialize::Result {
    let inner = self.integer();
    write!(out, "{}", *inner)?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<B, R> FromSql<Numeric, Mysql> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn from_sql(bytes: MysqlValue<'_>) -> deserialize::Result<Self> {
    let s = core::str::from_utf8(bytes.as_bytes())?;
    decode_uint_str::<B, R::Integer>(s, true)
      .map(Self::known)
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<B, R> ToSql<Numeric, Mysql> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Mysql>) -> serialize::Result {
    let inner = self.integer();
    write!(out, "{}", *inner)?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-mysql")))]
impl<B, R> FromSql<Numeric, Mysql> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn from_sql(bytes: MysqlValue<'_>) -> deserialize::Result<Self> {
    let s = core::str::from_utf8(bytes.as_bytes())?;
    decode_int_str::<B, R::Integer>(s, true)
      .map(Self::known)
      .map_err(box_err)
  }
}
