//! Plain Base58 over the exact big-endian bytes of a value.

use super::{MAX_BITS, WasmError, buffer::render, codec};
use crate::{BytesRepr, FitsBytes, FixedBytes, ParseBase58Error};

// 15681/91859 < log_58(2) < 20624/120815 by comparing integer powers. The cross-products
// differ by one, so any fraction strictly between has denominator at least 91859 + 120815.
// The upper fraction gives the exact ceiling even at a multiple of its denominator.
const _: () = assert!(MAX_BITS < 91_859 + 120_815 && MAX_BITS <= u32::MAX / 20_624);

/// The most characters a value of `bits` bits can write, including leading ones.
pub(super) const fn limit(bits: u32) -> Result<u32, WasmError> {
  if let Err(error) = codec::width(bits) {
    return Err(error);
  }
  if bits == 0 {
    return Ok(0);
  }
  const fn digits(bits: u32) -> u32 {
    (bits * 20_624).div_ceil(120_815)
  }
  // A leading zero can replace a partial byte. Each further zero costs a whole byte
  // of magnitude, at least one digit, and adds just one '1'.
  let full = digits(bits);
  let leading = 1 + digits((bits - 1) / 8 * 8);
  Ok(if full > leading { full } else { leading })
}

pub(super) fn decode<B: FitsBytes<R>, R: BytesRepr>(
  len: f64,
  unit: impl FnMut(u32) -> Result<u16, WasmError>,
) -> Result<FixedBytes<B, R>, WasmError> {
  let cap = limit(B::U32)?;
  // Each leading zero byte needs one '1'. A nonzero suffix of n bytes needs at least n digits.
  if len < f64::from(B::U32.div_ceil(8)) {
    return Err(WasmError::Length);
  }
  codec::text(len, cap, false, unit, |s| {
    FixedBytes::<B, R>::from_base58_str(s).map_err(|error| match error {
      ParseBase58Error::InvalidCharacter => WasmError::InvalidBase58,
      ParseBase58Error::Length => WasmError::Length,
      ParseBase58Error::Overflow => WasmError::HighBits,
    })
  })
}

pub(super) fn encode<B: FitsBytes<R>, R: BytesRepr, T>(
  bytes: &FixedBytes<B, R>,
  finish: impl FnOnce(&str) -> Result<T, WasmError>,
) -> Result<T, WasmError> {
  let cap = limit(B::U32)?;
  render(cap as usize, format_args!("{}", bytes.fmt_base58()), finish)
}
