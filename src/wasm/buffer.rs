//! Temporary space for a single conversion.

use core::fmt;

use super::WasmError;

// The longest text of a growable decimal: 1,048,576 digits, and the 32 characters that its reader
// allows beside them.
#[cfg(any(feature = "std", feature = "alloc"))]
const MAX_LEN: usize = 1_048_576 + 32;

// The longest allowed input is a Scaled with 308 integral digits, a sign, a point,
// u16::MAX fractional digits and seven extra characters for an exponent.
#[cfg(not(any(feature = "std", feature = "alloc")))]
const MAX_LEN: usize = 308 + u16::MAX as usize + 9;

/// Hands `f` exactly `len` zero bytes.
pub(super) fn scratch<T>(
  len: usize,
  f: impl FnOnce(&mut [u8]) -> Result<T, WasmError>,
) -> Result<T, WasmError> {
  if len > MAX_LEN {
    return Err(WasmError::TooLong);
  }
  if len <= 512 {
    return local::<512, _>(len, f);
  }
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    let mut bytes = reserve(len)?;
    f(&mut bytes)
  }
  #[cfg(not(any(feature = "std", feature = "alloc")))]
  match len {
    ..=4096 => local::<4096, _>(len, f),
    4097..=16384 => local::<16384, _>(len, f),
    16385..=32770 => local::<32770, _>(len, f),
    _ => local::<MAX_LEN, _>(len, f),
  }
}

// Keep the longest text out of the frames of the common widths.
#[inline(never)]
fn local<const N: usize, T>(
  len: usize,
  f: impl FnOnce(&mut [u8]) -> Result<T, WasmError>,
) -> Result<T, WasmError> {
  let mut bytes = [0u8; N];
  f(bytes.get_mut(..len).ok_or(WasmError::Conversion)?)
}

#[cfg(any(feature = "std", feature = "alloc"))]
pub(super) fn reserve(len: usize) -> Result<crate::int::work::WorkBuf<u8>, WasmError> {
  let mut bytes = std::vec::Vec::new();
  bytes
    .try_reserve_exact(len)
    .map_err(|_| WasmError::Allocation)?;
  bytes.resize(len, 0);
  Ok(crate::int::work::WorkBuf::new(bytes))
}

struct Output<'a> {
  bytes: &'a mut [u8],
  used: usize,
}

impl fmt::Write for Output<'_> {
  fn write_str(&mut self, s: &str) -> fmt::Result {
    let end = self.used.checked_add(s.len()).ok_or(fmt::Error)?;
    self
      .bytes
      .get_mut(self.used..end)
      .ok_or(fmt::Error)?
      .copy_from_slice(s.as_bytes());
    self.used = end;
    Ok(())
  }
}

/// Lends the formatted text while its working space is still live.
pub(super) fn render<T>(
  cap: usize,
  args: fmt::Arguments<'_>,
  finish: impl FnOnce(&str) -> Result<T, WasmError>,
) -> Result<T, WasmError> {
  scratch(cap, |bytes| {
    let mut out = Output { bytes, used: 0 };
    fmt::write(&mut out, args).map_err(|_| WasmError::Conversion)?;
    let data = out.bytes.get(..out.used).ok_or(WasmError::Conversion)?;
    finish(core::str::from_utf8(data).map_err(|_| WasmError::Conversion)?)
  })
}
