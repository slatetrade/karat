//! `borsh` (`1`, `no_std` + `alloc`) codecs for [`DynamicDecimal`] over fixed storages and
//! `Growable`.
//!
//! One `(coefficient, scale)` pair has one encoding, whereas equal numeric values can have
//! different bytes (`1.5` and `1.50`): call
//! [`normalize()`](crate::traits::VariableScale::normalize) before bytes are hashed, signed, or
//! compared.
//!
//! - **Fixed storages (`DynamicDecimal<D, R>: VariableScale + FixedRow`):** constant-size
//!   full-width little-endian coefficient, in two's complement if `R` is signed (`COEFF_BYTES`
//!   bytes, matching [`Decimal`](crate::Decimal) on shared storages), followed by `scale: i32`
//!   little-endian.
//! - **`Growable` (`GrowableDecimal<D>`):** `sign: u8` (`0` or `1`), `len: u32` little-endian
//!   magnitude byte count, `len` little-endian magnitude bytes (with a non-zero last byte; zero is
//!   `sign = 0, len = 0`), then `scale: i32` little-endian (matching Borsh's `(bool, Vec<u8>,
//!   i32)`). Reads reject invalid signs, negative zero, and lengths exceeding what `D` digits can
//!   hold before allocating, and trailing zero magnitude bytes and out-of-range coefficients once
//!   the bytes have arrived; a false length takes at most 4 KiB, or three times the bytes that have
//!   arrived if that is more.

use ::borsh::{BorshDeserialize, BorshSerialize, io};
#[cfg(any(feature = "std", feature = "alloc"))]
use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::read_exact_borsh;
use crate::{
  DynamicDecimal, VariableScale,
  decimal::{DynamicSealed, FixedRow},
};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::{Growable, width::Canonical};

/// Returns an `io::Error` with `ErrorKind::InvalidData`.
#[cold]
fn invalid_data(message: &'static str) -> io::Error {
  io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Writes a fixed-width [`DynamicDecimal`] as full-width LE coefficient followed by `scale: i32`
/// LE.
pub(crate) fn serialize_fixed<T, W>(value: &T, writer: &mut W) -> io::Result<()>
where
  T: VariableScale + FixedRow,
  W: io::Write,
{
  let width = T::COEFF_BYTES;
  let mut buf = [0u8; 128 + 4];
  value.write_coeff_le(&mut buf[..width]);
  buf[width..width + 4].copy_from_slice(&value.scale().to_le_bytes());
  writer.write_all(&buf[..width + 4])
}

/// Reads and validates a fixed-width [`DynamicDecimal`] from full-width LE coefficient followed by
/// `scale: i32` LE without allocating on failure.
pub(crate) fn deserialize_fixed<T, Rd>(reader: &mut Rd) -> io::Result<T>
where
  T: VariableScale + FixedRow,
  Rd: io::Read,
{
  let width = T::COEFF_BYTES;
  let mut buf = [0u8; 128];
  read_exact_borsh(reader, &mut buf[..width])?;
  T::validate_coeff_le(&buf[..width])
    .map_err(|_| invalid_data("decimal coefficient out of range"))?;
  let mut scale_bytes = [0u8; 4];
  read_exact_borsh(reader, &mut scale_bytes)?;
  let scale = i32::from_le_bytes(scale_bytes);
  Ok(T::from_validated_coeff_le(&buf[..width], scale))
}

/// Writes a `Growable` [`DynamicDecimal`] as `sign: u8`, `len: u32` LE, `len` LE magnitude bytes,
/// then `scale: i32` LE.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn serialize_growable<D, W>(
  value: &DynamicDecimal<D, Growable>,
  writer: &mut W,
) -> io::Result<()>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
  W: io::Write,
{
  value.as_repr().write_wire(
    writer,
    value.scale(),
    |w, len| w.write_all(&len.to_le_bytes()),
    |w, bytes| w.write_all(bytes),
  )
}

/// Reads and validates a `Growable` [`DynamicDecimal`], rejecting invalid signs, negative zero,
/// lengths exceeding `D` digits, trailing zero magnitude bytes, and out-of-range coefficients as
/// `InvalidData`; a false length takes at most 4 KiB, or three times the bytes that have arrived if
/// that is more.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn deserialize_growable<D, Rd>(
  reader: &mut Rd,
) -> io::Result<DynamicDecimal<D, Growable>>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
  Rd: io::Read,
{
  Growable::read_wire(
    reader,
    D::U32,
    |r| {
      let mut len_buf = [0u8; 4];
      read_exact_borsh(r, &mut len_buf)?;
      Ok(u32::from_le_bytes(len_buf))
    },
    |_, _| Ok(()),
    read_exact_borsh,
    |_, _| Ok(()),
    invalid_data,
  )
  .map(|(g, scale)| DynamicDecimal::from_validated_growable(g, scale))
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<D, R> BorshSerialize for DynamicDecimal<D, R>
where
  Self: VariableScale,
{
  /// Writes the exact coefficient and scale without rounding or normalization.
  #[inline]
  fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
    <Self as DynamicSealed>::borsh_serialize_row(self, writer)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<D, R> BorshDeserialize for DynamicDecimal<D, R>
where
  Self: VariableScale,
{
  /// Reads and validates the exact coefficient and scale, rejecting out-of-range or non-canonical
  /// encodings with `ErrorKind::InvalidData`. A fixed storage takes its heap block once every check
  /// has passed; that of a `GrowableDecimal` grows as the bytes arrive.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    <Self as DynamicSealed>::borsh_deserialize_row(reader)
  }
}
