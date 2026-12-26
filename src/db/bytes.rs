//! One reader of the bytes of a column, for every driver: those of the type, all of them, the most
//! significant first.

use super::DbError;
use crate::{FitsBits, FixedBits, FixedByteSeq, TryFromSliceError, UintRepr};

/// The `FixedBytes` or the `FixedHash` whose bytes are `bytes`. Another length is
/// [`DbError::Length`], and a bit above the width that is not zero [`DbError::OutOfRange`].
pub(crate) fn read_seq<T: FixedByteSeq>(bytes: &[u8]) -> Result<T, DbError> {
  T::try_from_slice(bytes).map_err(|error| match error {
    TryFromSliceError::Length => DbError::Length,
    TryFromSliceError::Overflow => DbError::OutOfRange,
  })
}

/// The `FixedBits` whose bytes are `bytes`, with the errors of [`read_seq`].
pub(crate) fn read_bits<B: FitsBits<R>, R: UintRepr>(
  bytes: &[u8],
) -> Result<FixedBits<B, R>, DbError> {
  if bytes.len() != FixedBits::<B, R>::BYTES {
    return Err(DbError::Length);
  }
  FixedBits::checked_from_be_slice(bytes).ok_or(DbError::OutOfRange)
}
