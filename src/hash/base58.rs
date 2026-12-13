//! Base58 encoding and exact-width big-endian decoding for [`FixedBytes`] and [`FixedHash`].
//!
//! Uses `bs58` with the Bitcoin/Solana alphabet and `default-features = false`, supporting pure
//! `no_std` builds without an allocator. Widths up to `65` bytes (`520` bits, covering `H160`,
//! `H256` / Solana `Pubkey`, `H264`, `H512` / Solana `Signature`, and `H520`) encode and decode
//! through small inline stack buffers with zero heap allocation; wider widths isolate larger
//! buffers behind `#[inline(never)]` tiers so normal callers keep small stack frames.

use core::fmt;

use crate::{
  BytesRepr, FitsBytes, FixedBytes, FixedHash, TryFromSliceError, bytes::repr::BytesCore, format,
  layout::Token,
};

/// Maximum byte width handled directly in the inline fast path (`520` bits / `65` bytes).
const STACK_FAST_BYTES: usize = 65;

/// Inline stack buffer length for Base58 encoding of up to `65` bytes
/// (`ceil(65 * log_58(256)) = 89 <= 96`).
const STACK_FAST_BASE58: usize = 96;

/// Error returned when parsing a [`FixedBytes`] or [`FixedHash`] from Base58 text with
/// [`FixedBytes::from_base58_str`] or [`FixedHash::from_base58_str`].
///
/// Validation rules are checked in the order of the variants (`InvalidCharacter`, `Length`,
/// `Overflow`), so an input breaking multiple rules reports the first.
///
/// ```
/// use numo::{FixedBytes, H256, ParseBase58Error, typenum::U12};
///
/// assert_eq!(H256::from_base58_str("0OIl"), Err(ParseBase58Error::InvalidCharacter));
/// assert_eq!(H256::from_base58_str("1111"), Err(ParseBase58Error::Length));
/// assert_eq!(FixedBytes::<U12>::from_base58_str("2Dd"), Err(ParseBase58Error::Overflow));
/// assert!(ParseBase58Error::InvalidCharacter.is_invalid_character());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, derive_more::IsVariant)]
#[non_exhaustive]
#[cfg_attr(docsrs, doc(cfg(feature = "bs58")))]
pub enum ParseBase58Error {
  /// A character in the input is not in the Base58 alphabet (`1-9`, `A-H`, `J-N`, `P-Z`, `a-k`,
  /// `m-z`).
  InvalidCharacter,
  /// The decoded byte length does not equal `Self::BYTES`.
  Length,
  /// The decoded byte length equals `Self::BYTES`, but one or more unused bits above `Bits` (when
  /// `Bits` is not a multiple of 8) are non-zero.
  Overflow,
}

impl fmt::Display for ParseBase58Error {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::InvalidCharacter => "invalid character found in Base58 string",
      Self::Length => "Base58 string does not match the width",
      Self::Overflow => "Base58 string sets bits above the bit width",
    })
  }
}

impl core::error::Error for ParseBase58Error {}

/// Zero-allocation Base58 formatter returned by [`FixedBytes::fmt_base58`] and
/// [`FixedHash::fmt_base58`].
///
/// Encodes canonical big-endian wire bytes using the Bitcoin/Solana Base58 alphabet (preserving
/// leading `0x00` bytes as leading `'1'` characters, and formatting zero-bit values as `""`).
/// Both [`Display`](fmt::Display) and [`Debug`](fmt::Debug) honour formatter width, fill, and
/// alignment.
///
/// ```
/// use numo::H256;
///
/// let zero = H256::ZERO;
/// assert_eq!(format!("{}", zero.fmt_base58()), "11111111111111111111111111111111");
/// ```
#[cfg_attr(docsrs, doc(cfg(feature = "bs58")))]
pub struct Base58Display<'a, T: ?Sized>(&'a T);

impl<'a, T: ?Sized> Base58Display<'a, T> {
  #[inline(always)]
  pub(crate) const fn new(value: &'a T) -> Self {
    Self(value)
  }
}

impl<T: ?Sized> Clone for Base58Display<'_, T> {
  #[inline(always)]
  fn clone(&self) -> Self {
    *self
  }
}

impl<T: ?Sized> Copy for Base58Display<'_, T> {}

/// Returns `true` if `b` is a valid ASCII byte in the Bitcoin/Solana Base58 alphabet.
#[inline]
const fn is_base58_byte(b: u8) -> bool {
  matches!(
    b,
    b'1'..=b'9' | b'A'..=b'H' | b'J'..=b'N' | b'P'..=b'Z' | b'a'..=b'k' | b'm'..=b'z'
  )
}

/// Strict upper bound on the Base58 encoded length of `byte_len` bytes.
///
/// Since `log_58(256) ≈ 1.36566 < 11 / 8 = 1.375`, `byte_len + ceil(3 * byte_len / 8) + 1`
/// upper-bounds `ceil(byte_len * log_58(256))` for every `byte_len >= 1` without overflowing.
#[inline]
const fn max_base58_encoded_len(byte_len: usize) -> usize {
  if byte_len == 0 {
    0
  } else {
    let q = byte_len / 8;
    let r = byte_len % 8;
    byte_len
      .saturating_add(q.saturating_mul(3))
      .saturating_add((r * 3).div_ceil(8))
      .saturating_add(1)
  }
}

/// Encodes `slice` into `out` and passes the resulting `&str` to `on_str`.
fn encode_slice_with<T, E>(
  slice: &[u8],
  out: &mut [u8],
  on_str: impl FnOnce(&str) -> Result<T, E>,
  on_err: impl FnOnce() -> E,
) -> Result<T, E> {
  let len = bs58::encode(slice).onto(&mut *out).map_err(|_| on_err())?;
  let text = core::str::from_utf8(&out[..len]).map_err(|_| on_err())?;
  on_str(text)
}

#[inline(never)]
fn encode_256<B: FitsBytes<R>, R: BytesRepr, T, E>(
  bytes: &FixedBytes<B, R>,
  byte_len: usize,
  on_str: impl FnOnce(&str) -> Result<T, E>,
  on_err: impl FnOnce() -> E,
) -> Result<T, E> {
  let mut raw = [0u8; 256];
  let slice = match bytes.repr.as_be_slice(B::U32, Token::new()) {
    Some(slice) => slice,
    None => {
      bytes
        .repr
        .write_be_bytes(&mut raw[..byte_len], Token::new());
      &raw[..byte_len]
    }
  };
  let mut out = [0u8; 384];
  encode_slice_with(slice, &mut out[..], on_str, on_err)
}

#[inline(never)]
fn encode_1024<B: FitsBytes<R>, R: BytesRepr, T, E>(
  bytes: &FixedBytes<B, R>,
  byte_len: usize,
  on_str: impl FnOnce(&str) -> Result<T, E>,
  on_err: impl FnOnce() -> E,
) -> Result<T, E> {
  let mut raw = [0u8; 1024];
  let slice = match bytes.repr.as_be_slice(B::U32, Token::new()) {
    Some(slice) => slice,
    None => {
      bytes
        .repr
        .write_be_bytes(&mut raw[..byte_len], Token::new());
      &raw[..byte_len]
    }
  };
  let mut out = [0u8; 1536];
  encode_slice_with(slice, &mut out[..], on_str, on_err)
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[inline(never)]
fn encode_wide<B: FitsBytes<R>, R: BytesRepr, T, E>(
  bytes: &FixedBytes<B, R>,
  byte_len: usize,
  on_str: impl FnOnce(&str) -> Result<T, E>,
  on_err: impl FnOnce() -> E,
) -> Result<T, E> {
  let mut out = std::vec![0u8; max_base58_encoded_len(byte_len)];
  if let Some(slice) = bytes.repr.as_be_slice(B::U32, Token::new()) {
    return encode_slice_with(slice, &mut out[..], on_str, on_err);
  }
  let mut raw = std::vec![0u8; byte_len];
  bytes.repr.write_be_bytes(&mut raw, Token::new());
  encode_slice_with(&raw, &mut out[..], on_str, on_err)
}

#[cfg(not(any(feature = "std", feature = "alloc")))]
#[inline(never)]
fn encode_wide<B: FitsBytes<R>, R: BytesRepr, T, E>(
  bytes: &FixedBytes<B, R>,
  byte_len: usize,
  on_str: impl FnOnce(&str) -> Result<T, E>,
  on_err: impl FnOnce() -> E,
) -> Result<T, E> {
  if byte_len <= 8192 {
    let mut raw = [0u8; 8192];
    let slice = match bytes.repr.as_be_slice(B::U32, Token::new()) {
      Some(slice) => slice,
      None => {
        bytes
          .repr
          .write_be_bytes(&mut raw[..byte_len], Token::new());
        &raw[..byte_len]
      }
    };
    let mut out = [0u8; 11_265];
    encode_slice_with(slice, &mut out[..], on_str, on_err)
  } else {
    Err(on_err())
  }
}

/// Encodes `bytes` to Base58 using tiered buffers and invokes `on_str` with the encoded `&str`.
fn with_base58_str<B: FitsBytes<R>, R: BytesRepr, T, E>(
  bytes: &FixedBytes<B, R>,
  on_str: impl FnOnce(&str) -> Result<T, E>,
  on_err: impl FnOnce() -> E,
) -> Result<T, E> {
  let byte_len = FixedBytes::<B, R>::BYTES;
  if byte_len == 0 {
    return on_str("");
  }
  if byte_len <= STACK_FAST_BYTES {
    let mut raw = [0u8; STACK_FAST_BYTES];
    let slice = match bytes.repr.as_be_slice(B::U32, Token::new()) {
      Some(slice) => slice,
      None => {
        bytes
          .repr
          .write_be_bytes(&mut raw[..byte_len], Token::new());
        &raw[..byte_len]
      }
    };
    let mut out = [0u8; STACK_FAST_BASE58];
    encode_slice_with(slice, &mut out[..], on_str, on_err)
  } else if byte_len <= 256 {
    encode_256(bytes, byte_len, on_str, on_err)
  } else if byte_len <= 1024 {
    encode_1024(bytes, byte_len, on_str, on_err)
  } else {
    encode_wide(bytes, byte_len, on_str, on_err)
  }
}

/// Decodes a validated Base58 string into `buf` (`buf.len() == BYTES`) and constructs `FixedBytes`.
fn decode_into_slice<B: FitsBytes<R>, R: BytesRepr>(
  src: &str,
  buf: &mut [u8],
) -> Result<FixedBytes<B, R>, ParseBase58Error> {
  let decoded = match bs58::decode(src).onto(&mut *buf) {
    Ok(len) => len,
    Err(bs58::decode::Error::BufferTooSmall) => return Err(ParseBase58Error::Length),
    Err(_) => return Err(ParseBase58Error::InvalidCharacter),
  };
  if decoded != buf.len() {
    return Err(ParseBase58Error::Length);
  }
  FixedBytes::<B, R>::try_from_slice(buf).map_err(|err| match err {
    TryFromSliceError::Length => ParseBase58Error::Length,
    TryFromSliceError::Overflow => ParseBase58Error::Overflow,
  })
}

#[inline(never)]
fn decode_256<B: FitsBytes<R>, R: BytesRepr>(
  src: &str,
  byte_len: usize,
) -> Result<FixedBytes<B, R>, ParseBase58Error> {
  let mut buf = [0u8; 256];
  decode_into_slice(src, &mut buf[..byte_len])
}

#[inline(never)]
fn decode_1024<B: FitsBytes<R>, R: BytesRepr>(
  src: &str,
  byte_len: usize,
) -> Result<FixedBytes<B, R>, ParseBase58Error> {
  let mut buf = [0u8; 1024];
  decode_into_slice(src, &mut buf[..byte_len])
}

#[inline(never)]
fn decode_8192<B: FitsBytes<R>, R: BytesRepr>(
  src: &str,
  byte_len: usize,
) -> Result<FixedBytes<B, R>, ParseBase58Error> {
  let mut buf = [0u8; 8192];
  decode_into_slice(src, &mut buf[..byte_len])
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[inline(never)]
fn decode_wide<B: FitsBytes<R>, R: BytesRepr>(
  src: &str,
  byte_len: usize,
) -> Result<FixedBytes<B, R>, ParseBase58Error> {
  let mut buf = std::vec![0u8; byte_len];
  decode_into_slice(src, &mut buf)
}

#[cfg(not(any(feature = "std", feature = "alloc")))]
#[cold]
fn no_std_decode_width_panic() -> ! {
  panic!("byte width exceeds no_std Base58 decode buffer")
}

#[cfg(not(any(feature = "std", feature = "alloc")))]
#[inline(never)]
fn decode_wide<B: FitsBytes<R>, R: BytesRepr>(
  src: &str,
  byte_len: usize,
) -> Result<FixedBytes<B, R>, ParseBase58Error> {
  if byte_len <= 16_384 {
    let mut buf = [0u8; 16_384];
    decode_into_slice(src, &mut buf[..byte_len])
  } else {
    no_std_decode_width_panic()
  }
}

/// Decodes a Base58 string into `FixedBytes<B, R>`, checking `InvalidCharacter`, `Length`, and
/// `Overflow` in order without allocating on error for widths up to `65536` bits.
fn decode_base58<B: FitsBytes<R>, R: BytesRepr>(
  src: &str,
) -> Result<FixedBytes<B, R>, ParseBase58Error> {
  if !src.bytes().all(is_base58_byte) {
    return Err(ParseBase58Error::InvalidCharacter);
  }
  let byte_len = FixedBytes::<B, R>::BYTES;
  if byte_len == 0 {
    return if src.is_empty() {
      FixedBytes::<B, R>::try_from_slice(&[]).map_err(|_| ParseBase58Error::Length)
    } else {
      Err(ParseBase58Error::Length)
    };
  }
  if src.len() < byte_len || src.len() > max_base58_encoded_len(byte_len) {
    return Err(ParseBase58Error::Length);
  }
  if byte_len <= STACK_FAST_BYTES {
    let mut buf = [0u8; STACK_FAST_BYTES];
    decode_into_slice(src, &mut buf[..byte_len])
  } else if byte_len <= 256 {
    decode_256(src, byte_len)
  } else if byte_len <= 1024 {
    decode_1024(src, byte_len)
  } else if byte_len <= 8192 {
    decode_8192(src, byte_len)
  } else {
    decode_wide(src, byte_len)
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> fmt::Display for Base58Display<'_, FixedBytes<B, R>> {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    with_base58_str(
      self.0,
      |text| format::pad_fixed(f, "", text.len(), |f| f.write_str(text)),
      || fmt::Error,
    )
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> fmt::Debug for Base58Display<'_, FixedBytes<B, R>> {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Display::fmt(self, f)
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> fmt::Display for Base58Display<'_, FixedHash<B, R>> {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Display::fmt(&Base58Display::new(self.0.as_fixed_bytes()), f)
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> fmt::Debug for Base58Display<'_, FixedHash<B, R>> {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Display::fmt(self, f)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "bs58")))]
impl<B: FitsBytes<R>, R: BytesRepr> FixedBytes<B, R> {
  /// Returns a Base58 display formatter for the canonical big-endian wire bytes of `self`.
  ///
  /// Uses a stack buffer with zero heap allocation for widths up to `65` bytes (`520` bits) and
  /// formats zero-bit values as `""`.
  ///
  /// ```
  /// use numo::{B32, b};
  ///
  /// let val: B32 = b!("0x00000001");
  /// assert_eq!(format!("{}", val.fmt_base58()), "1112");
  /// ```
  #[must_use]
  #[inline(always)]
  pub const fn fmt_base58(&self) -> Base58Display<'_, Self> {
    Base58Display::new(self)
  }

  /// Encodes the canonical big-endian wire bytes of `self` as a Base58 `String`.
  ///
  /// ```
  /// use numo::{B32, b};
  ///
  /// let val: B32 = b!("0x00000001");
  /// assert_eq!(val.to_base58_string(), "1112");
  /// ```
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(
    docsrs,
    doc(cfg(all(feature = "bs58", any(feature = "std", feature = "alloc"))))
  )]
  #[must_use]
  #[inline]
  pub fn to_base58_string(&self) -> std::string::String {
    if Self::BYTES == 0 {
      return std::string::String::new();
    }
    match with_base58_str(
      self,
      |text| Ok::<_, ()>(std::string::String::from(text)),
      || (),
    ) {
      Ok(text) => text,
      Err(()) => unreachable!(),
    }
  }

  /// Decodes a Base58 string into exact [`BYTES`](Self::BYTES) canonical big-endian wire bytes,
  /// preserving leading `'1'` characters as leading `0x00` bytes.
  ///
  /// Checks `InvalidCharacter`, `Length`, and `Overflow` in order, performing zero heap
  /// allocations on error even for heap storages (up to `65536` bits).
  ///
  /// ```
  /// use numo::{B32, ParseBase58Error, b};
  ///
  /// assert_eq!(B32::from_base58_str("1112"), Ok(b!("0x00000001")));
  /// assert_eq!(B32::from_base58_str("1110"), Err(ParseBase58Error::InvalidCharacter));
  /// assert_eq!(B32::from_base58_str("112"), Err(ParseBase58Error::Length));
  /// ```
  #[inline]
  pub fn from_base58_str(s: &str) -> Result<Self, ParseBase58Error> {
    decode_base58(s)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "bs58")))]
impl<B: FitsBytes<R>, R: BytesRepr> FixedHash<B, R> {
  /// Returns a Base58 display formatter for the canonical big-endian wire bytes of `self`.
  ///
  /// Uses a stack buffer with zero heap allocation for widths up to `65` bytes (`520` bits,
  /// covering `H160`, `H256` / Solana `Pubkey`, `H264`, `H512` / Solana `Signature`, and `H520`)
  /// and formats zero-bit values as `""`.
  ///
  /// ```
  /// use numo::{H256, h};
  ///
  /// let token: H256 = h!("0x06ddf6e1d765a193d9cbe146ceeb79ac1cb485ed5f5b37913a8cf5857eff00a9");
  /// assert_eq!(
  ///   format!("{}", token.fmt_base58()),
  ///   "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
  /// );
  /// ```
  #[must_use]
  #[inline(always)]
  pub const fn fmt_base58(&self) -> Base58Display<'_, Self> {
    Base58Display::new(self)
  }

  /// Encodes the canonical big-endian wire bytes of `self` as a Base58 `String`.
  ///
  /// ```
  /// use numo::{H256, h};
  ///
  /// let token: H256 = h!("0x06ddf6e1d765a193d9cbe146ceeb79ac1cb485ed5f5b37913a8cf5857eff00a9");
  /// assert_eq!(token.to_base58_string(), "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA");
  /// ```
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(
    docsrs,
    doc(cfg(all(feature = "bs58", any(feature = "std", feature = "alloc"))))
  )]
  #[must_use]
  #[inline]
  pub fn to_base58_string(&self) -> std::string::String {
    self.bytes.to_base58_string()
  }

  /// Decodes a Base58 string into exact [`BYTES`](Self::BYTES) canonical big-endian wire bytes,
  /// preserving leading `'1'` characters as leading `0x00` bytes.
  ///
  /// Checks `InvalidCharacter`, `Length`, and `Overflow` in order, performing zero heap
  /// allocations on error even for heap storages (up to `65536` bits).
  ///
  /// ```
  /// use numo::{H256, h};
  ///
  /// let parsed = H256::from_base58_str("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA").unwrap();
  /// assert_eq!(
  ///   parsed,
  ///   h!("0x06ddf6e1d765a193d9cbe146ceeb79ac1cb485ed5f5b37913a8cf5857eff00a9")
  /// );
  /// ```
  #[inline]
  pub fn from_base58_str(s: &str) -> Result<Self, ParseBase58Error> {
    FixedBytes::<B, R>::from_base58_str(s).map(Self::from_fixed_bytes)
  }
}

#[cfg(feature = "serde")]
mod serde_impl {
  use serde_core::{Deserializer, Serialize, Serializer, ser};

  use super::{STACK_FAST_BASE58, STACK_FAST_BYTES};
  use crate::{
    BytesRepr, FitsBytes, FixedBytes, FixedHash,
    bytes::repr::BytesCore,
    layout::Token,
    serde::{Base58Core, base58::Base58, read_str, read_str_option},
  };

  /// Fixed expectation message for Base58 string inputs.
  const BASE58_EXPECTED: &str = "a Base58 string";

  /// Serializes `FixedBytes` as Base58 via stack buffer `serialize_str` for `BYTES <= 65` and
  /// `collect_str` above.
  fn serialize_bytes_base58<B, R, S>(
    value: &FixedBytes<B, R>,
    serializer: S,
  ) -> Result<S::Ok, S::Error>
  where
    B: FitsBytes<R>,
    R: BytesRepr,
    S: Serializer,
  {
    let byte_len = FixedBytes::<B, R>::BYTES;
    if byte_len == 0 {
      return serializer.serialize_str("");
    }
    if byte_len <= STACK_FAST_BYTES {
      let mut raw = [0u8; STACK_FAST_BYTES];
      let slice = match value.repr.as_be_slice(B::U32, Token::new()) {
        Some(slice) => slice,
        None => {
          value
            .repr
            .write_be_bytes(&mut raw[..byte_len], Token::new());
          &raw[..byte_len]
        }
      };
      let mut out = [0u8; STACK_FAST_BASE58];
      let len = bs58::encode(slice)
        .onto(&mut out[..])
        .map_err(<S::Error as ser::Error>::custom)?;
      let text = core::str::from_utf8(&out[..len]).map_err(<S::Error as ser::Error>::custom)?;
      serializer.serialize_str(text)
    } else {
      serializer.collect_str(&value.fmt_base58())
    }
  }

  /// Serializes `FixedBytes` inside `Some` as Base58.
  struct BytesBase58Some<'a, B, R>(&'a FixedBytes<B, R>);

  impl<B: FitsBytes<R>, R: BytesRepr> Serialize for BytesBase58Some<'_, B, R> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
      serialize_bytes_base58(self.0, serializer)
    }
  }

  impl<B: FitsBytes<R>, R: BytesRepr> Base58Core for FixedBytes<B, R> {
    #[inline]
    fn write<S: Serializer>(&self, serializer: S, _: Token) -> Result<S::Ok, S::Error> {
      serialize_bytes_base58(self, serializer)
    }

    #[inline]
    fn write_option<S: Serializer>(
      value: &Option<Self>,
      serializer: S,
      _: Token,
    ) -> Result<S::Ok, S::Error> {
      match value {
        Some(bytes) => serializer.serialize_some(&BytesBase58Some(bytes)),
        None => serializer.serialize_none(),
      }
    }

    #[inline]
    fn read<'de, D: Deserializer<'de>>(deserializer: D, _: Token) -> Result<Self, D::Error> {
      read_str(deserializer, BASE58_EXPECTED, Self::from_base58_str)
    }

    #[inline]
    fn read_option<'de, D: Deserializer<'de>>(
      deserializer: D,
      _: Token,
    ) -> Result<Option<Self>, D::Error> {
      read_str_option(deserializer, BASE58_EXPECTED, Self::from_base58_str)
    }
  }

  impl<B: FitsBytes<R>, R: BytesRepr> Base58Core for FixedHash<B, R> {
    #[inline]
    fn write<S: Serializer>(&self, serializer: S, token: Token) -> Result<S::Ok, S::Error> {
      <FixedBytes<B, R> as Base58Core>::write(&self.bytes, serializer, token)
    }

    #[inline]
    fn write_option<S: Serializer>(
      value: &Option<Self>,
      serializer: S,
      _: Token,
    ) -> Result<S::Ok, S::Error> {
      match value {
        Some(hash) => serializer.serialize_some(&BytesBase58Some(&hash.bytes)),
        None => serializer.serialize_none(),
      }
    }

    #[inline]
    fn read<'de, D: Deserializer<'de>>(deserializer: D, token: Token) -> Result<Self, D::Error> {
      <FixedBytes<B, R> as Base58Core>::read(deserializer, token).map(Self::from_fixed_bytes)
    }

    #[inline]
    fn read_option<'de, D: Deserializer<'de>>(
      deserializer: D,
      token: Token,
    ) -> Result<Option<Self>, D::Error> {
      <FixedBytes<B, R> as Base58Core>::read_option(deserializer, token)
        .map(|option| option.map(Self::from_fixed_bytes))
    }
  }

  #[cfg_attr(docsrs, doc(cfg(all(feature = "serde", feature = "bs58"))))]
  impl<B: FitsBytes<R>, R: BytesRepr> Base58 for FixedBytes<B, R> {}

  #[cfg_attr(docsrs, doc(cfg(all(feature = "serde", feature = "bs58"))))]
  impl<B: FitsBytes<R>, R: BytesRepr> Base58 for FixedHash<B, R> {}
}
