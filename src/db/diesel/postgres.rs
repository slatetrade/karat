//! `diesel` PostgreSQL (`Pg`) `ToSql` and `FromSql` implementations (zero `unsafe`).

use ::diesel::{
  deserialize::{self, FromSql},
  pg::{Pg, PgValue},
  serialize::{self, IsNull, Output, ToSql},
  sql_types::{BigInt, Binary, Integer, Numeric, SmallInt},
};
use typenum::{B1, IsLessOrEqual, U15, U16, U31, U32, U63, U64};

use super::{box_err, host_std::io::Write as _, write_fixed_bits_io, write_fixed_bytes_io};
use crate::{
  BytesRepr, Decimal, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedHash, Int, IntRepr, Layout,
  NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr, Rounded, RoundingPolicy, Scaled,
  Storage, Uint, UintRepr,
  db::{
    decode_fixed_bits_slice,
    pg_numeric::{
      PgNumericBuf, PgNumericError, decode_decimal, decode_int_i64, decode_int_numeric,
      decode_uint_i64, decode_uint_numeric,
    },
    pg_wire::encode_uint_numeric_with,
  },
  integer::Parts,
  layout::Token,
  width::IntCore,
};

#[inline]
fn read_be_i16(raw: &[u8]) -> deserialize::Result<i64> {
  let bytes: [u8; 2] = raw
    .try_into()
    .map_err(|_| box_err(PgNumericError::InvalidWireFormat))?;
  Ok(i64::from(i16::from_be_bytes(bytes)))
}

#[inline]
fn read_be_i32(raw: &[u8]) -> deserialize::Result<i64> {
  let bytes: [u8; 4] = raw
    .try_into()
    .map_err(|_| box_err(PgNumericError::InvalidWireFormat))?;
  Ok(i64::from(i32::from_be_bytes(bytes)))
}

#[inline]
fn read_be_i64(raw: &[u8]) -> deserialize::Result<i64> {
  let bytes: [u8; 8] = raw
    .try_into()
    .map_err(|_| box_err(PgNumericError::InvalidWireFormat))?;
  Ok(i64::from_be_bytes(bytes))
}

#[inline]
fn write_uint_pg_numeric<B, R>(
  value: &Uint<B, R>,
  out: &mut Output<'_, '_, Pg>,
) -> serialize::Result
where
  B: FitsBits<R>,
  R: UintRepr,
{
  encode_uint_numeric_with(value.repr.inline(Token::new()), false, |chunk| {
    out.write_all(chunk)
  })
  .map_err(box_err)??;
  Ok(IsNull::No)
}

#[inline]
fn write_int_pg_numeric<B, R>(value: &Int<B, R>, out: &mut Output<'_, '_, Pg>) -> serialize::Result
where
  B: FitsBits<R>,
  R: IntRepr,
{
  let inline = value.repr.inline(Token::new());
  let negative = inline.is_negative(Token::new());
  let mag = inline.unsigned_abs(Token::new());
  encode_uint_numeric_with(&mag, negative, |chunk| out.write_all(chunk)).map_err(box_err)??;
  Ok(IsNull::No)
}

// ============================================================================
// `Decimal`, `Scaled`, and `Rounded` (`Numeric`)
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<I, F, R> ToSql<Numeric, Pg> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    PgNumericBuf::encode_decimal(self).try_write_wire(|chunk| out.write_all(chunk))?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<I, F, R> FromSql<Numeric, Pg> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_decimal::<I, F, R>(bytes.as_bytes(), None)
      .map(|(dec, _, _)| dec)
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<I, F, R> ToSql<Numeric, Pg> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    let pg = PgNumericBuf::encode_scaled(self).map_err(box_err)?;
    pg.try_write_wire(|chunk| out.write_all(chunk))?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<I, F, R> FromSql<Numeric, Pg> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_decimal::<I, F, R>(bytes.as_bytes(), None)
      .map(|(dec, dscale, _)| Self::new(dec, dscale))
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<I, F, R, P> ToSql<Numeric, Pg> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    self.as_inner().to_sql(out)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<I, F, R, P> FromSql<Numeric, Pg> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_decimal::<I, F, R>(bytes.as_bytes(), Some(P::MODE))
      .map(|(dec, _, _)| Self::new(dec))
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<I, F, R, P> ToSql<Numeric, Pg> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    self.as_inner().to_sql(out)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<I, F, R, P> FromSql<Numeric, Pg> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_decimal::<I, F, R>(bytes.as_bytes(), Some(P::MODE))
      .map(|(dec, dscale, exact)| {
        let scale = if exact {
          dscale
        } else {
          Decimal::<I, F, R>::FRACTION as u16
        };
        Self::new(Scaled::new(dec, scale))
      })
      .map_err(box_err)
  }
}

// ============================================================================
// `FixedBytes`, `FixedHash`, and `FixedBits` (`Binary`)
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<Binary, Pg> for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    write_fixed_bytes_io(self, out)?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<Binary, Pg> for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    Self::try_from_slice(bytes.as_bytes()).map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<Binary, Pg> for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    write_fixed_bytes_io(&self.bytes, out)?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<Binary, Pg> for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    FixedBytes::<B, R>::try_from_slice(bytes.as_bytes())
      .map(Self::from_fixed_bytes)
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<Binary, Pg> for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    write_fixed_bits_io(self, out)?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<Binary, Pg> for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_fixed_bits_slice(bytes.as_bytes()).map_err(box_err)
  }
}

// ============================================================================
// `Uint`, `Int`, `NonZeroUint`, and `NonZeroInt` (`Numeric` + `SmallInt`/`Integer`/`BigInt`)
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<Numeric, Pg> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    write_uint_pg_numeric(self, out)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<Numeric, Pg> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_uint_numeric(bytes.as_bytes(), false).map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<SmallInt, Pg> for Uint<B, R>
where
  B: FitsBits<R> + IsLessOrEqual<U15, Output = B1>,
  R: UintRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    out.write_all(&(self.repr.word(0, Token::new()) as i16).to_be_bytes())?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<SmallInt, Pg> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_uint_i64(read_be_i16(bytes.as_bytes())?, false).map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<Integer, Pg> for Uint<B, R>
where
  B: FitsBits<R> + IsLessOrEqual<U31, Output = B1>,
  R: UintRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    out.write_all(&(self.repr.word(0, Token::new()) as i32).to_be_bytes())?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<Integer, Pg> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_uint_i64(read_be_i32(bytes.as_bytes())?, false).map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<BigInt, Pg> for Uint<B, R>
where
  B: FitsBits<R> + IsLessOrEqual<U63, Output = B1>,
  R: UintRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    out.write_all(&(self.repr.word(0, Token::new()) as i64).to_be_bytes())?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<BigInt, Pg> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_uint_i64(read_be_i64(bytes.as_bytes())?, false).map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<Numeric, Pg> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    write_int_pg_numeric(self, out)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<Numeric, Pg> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_int_numeric(bytes.as_bytes(), false).map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<SmallInt, Pg> for Int<B, R>
where
  B: FitsBits<R> + IsLessOrEqual<U16, Output = B1>,
  R: IntRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    out.write_all(&(self.repr.word(0, Token::new()) as i16).to_be_bytes())?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<SmallInt, Pg> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_int_i64(read_be_i16(bytes.as_bytes())?, false).map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<Integer, Pg> for Int<B, R>
where
  B: FitsBits<R> + IsLessOrEqual<U32, Output = B1>,
  R: IntRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    out.write_all(&(self.repr.word(0, Token::new()) as i32).to_be_bytes())?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<Integer, Pg> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_int_i64(read_be_i32(bytes.as_bytes())?, false).map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<BigInt, Pg> for Int<B, R>
where
  B: FitsBits<R> + IsLessOrEqual<U64, Output = B1>,
  R: IntRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    out.write_all(&(self.repr.word(0, Token::new()) as i64).to_be_bytes())?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<BigInt, Pg> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_int_i64(read_be_i64(bytes.as_bytes())?, false).map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<Numeric, Pg> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    write_uint_pg_numeric(&self.integer(), out)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<Numeric, Pg> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_uint_numeric::<B, R::Integer>(bytes.as_bytes(), true)
      .map(Self::known)
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<SmallInt, Pg> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer> + IsLessOrEqual<U15, Output = B1>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    out.write_all(&(self.integer().repr.word(0, Token::new()) as i16).to_be_bytes())?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<SmallInt, Pg> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_uint_i64::<B, R::Integer>(read_be_i16(bytes.as_bytes())?, true)
      .map(Self::known)
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<Integer, Pg> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer> + IsLessOrEqual<U31, Output = B1>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    out.write_all(&(self.integer().repr.word(0, Token::new()) as i32).to_be_bytes())?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<Integer, Pg> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_uint_i64::<B, R::Integer>(read_be_i32(bytes.as_bytes())?, true)
      .map(Self::known)
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<BigInt, Pg> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer> + IsLessOrEqual<U63, Output = B1>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    out.write_all(&(self.integer().repr.word(0, Token::new()) as i64).to_be_bytes())?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<BigInt, Pg> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_uint_i64::<B, R::Integer>(read_be_i64(bytes.as_bytes())?, true)
      .map(Self::known)
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<Numeric, Pg> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    write_int_pg_numeric(&self.integer(), out)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<Numeric, Pg> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_int_numeric::<B, R::Integer>(bytes.as_bytes(), true)
      .map(Self::known)
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<SmallInt, Pg> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer> + IsLessOrEqual<U16, Output = B1>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    out.write_all(&(self.integer().repr.word(0, Token::new()) as i16).to_be_bytes())?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<SmallInt, Pg> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_int_i64::<B, R::Integer>(read_be_i16(bytes.as_bytes())?, true)
      .map(Self::known)
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<Integer, Pg> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer> + IsLessOrEqual<U32, Output = B1>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    out.write_all(&(self.integer().repr.word(0, Token::new()) as i32).to_be_bytes())?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<Integer, Pg> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_int_i64::<B, R::Integer>(read_be_i32(bytes.as_bytes())?, true)
      .map(Self::known)
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<BigInt, Pg> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer> + IsLessOrEqual<U64, Output = B1>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    out.write_all(&(self.integer().repr.word(0, Token::new()) as i64).to_be_bytes())?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> FromSql<BigInt, Pg> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn from_sql(bytes: PgValue<'_>) -> deserialize::Result<Self> {
    decode_int_i64::<B, R::Integer>(read_be_i64(bytes.as_bytes())?, true)
      .map(Self::known)
      .map_err(box_err)
  }
}
