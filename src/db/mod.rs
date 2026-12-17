//! Database wire-protocol codecs and driver integrations.

#[cfg(any(
  feature = "postgres-types",
  feature = "sqlx-postgres",
  feature = "diesel-postgres"
))]
pub(crate) mod pg_numeric;

#[cfg(any(feature = "sqlx-postgres", feature = "diesel-postgres"))]
pub(crate) mod pg_wire;

#[cfg(any(
  feature = "sqlx",
  feature = "diesel-mysql",
  feature = "diesel-sqlite",
  feature = "async-graphql"
))]
pub(crate) mod text;

#[cfg(feature = "postgres-types")]
mod postgres_types;

#[cfg(feature = "sqlx")]
mod sqlx;

#[cfg(feature = "diesel")]
mod diesel;

#[cfg(any(
  feature = "postgres-types",
  feature = "sqlx-postgres",
  feature = "diesel-postgres"
))]
pub use pg_numeric::PgNumericError;

/// Decodes exact big-endian wire bytes into [`FixedBits`](crate::FixedBits), validating exact
/// length and zero unused high bits.
#[cfg(any(
  feature = "sqlx",
  feature = "diesel-postgres",
  feature = "diesel-mysql",
  feature = "diesel-sqlite",
  feature = "async-graphql"
))]
#[inline]
pub(crate) fn decode_fixed_bits_slice<B, R>(
  raw: &[u8],
) -> Result<crate::FixedBits<B, R>, crate::TryFromSliceError>
where
  B: crate::FitsBits<R>,
  R: crate::UintRepr,
{
  use crate::{
    FixedBits, TryFromSliceError, Uint, integer::byte_count, layout::Token, width::UintCore,
  };

  let bytes = byte_count(B::U32);
  if raw.len() != bytes {
    return Err(TryFromSliceError::Length);
  }
  let inline = <R::Inline as UintCore>::checked_read_bytes(raw, true, B::U32, Token::new())
    .ok_or(TryFromSliceError::Overflow)?;
  Ok(FixedBits::from_uint(Uint::wrap(R::from_inline(
    inline,
    Token::new(),
  ))))
}
