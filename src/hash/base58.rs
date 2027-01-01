//! Base58 encoding and exact-width big-endian decoding for [`FixedBytes`] and [`FixedHash`].
//!
//! Uses `bs58` with the Bitcoin/Solana alphabet and `default-features = false`, supporting pure
//! `no_std` builds without an allocator. Every width encodes and decodes on the stack, in buffers
//! that grow with the storage alone: the bytes of the value, which a byte array lends itself, and
//! for encoding a text of twice as many bytes.
//!
//! The text is plain Base58 and has no checksum, so a mistyped text of the right length reads as
//! another value. An address of Bitcoin or Tron needs Base58Check, which adds a version and a
//! checksum of four bytes.

use core::fmt;

use crate::{
  BytesRepr, FitsBytes, FixedBytes, FixedHash, bytes::repr::sets_unused_bits, format, layout::Token,
};

/// Error returned when parsing a [`FixedBytes`] or [`FixedHash`] from Base58 text with
/// [`FixedBytes::from_base58_str`] or [`FixedHash::from_base58_str`].
///
/// Validation rules are checked in the order of the variants (`InvalidCharacter`, `Length`,
/// `Overflow`), so an input breaking multiple rules reports the first.
///
/// ```
/// use karat::{FixedBytes, H256, ParseBase58Error, typenum::U12};
///
/// assert_eq!(H256::from_base58_str("0OIl"), Err(ParseBase58Error::InvalidCharacter));
/// assert_eq!(H256::from_base58_str("1111"), Err(ParseBase58Error::Length));
/// assert_eq!(FixedBytes::<U12>::from_base58_str("2Dd"), Err(ParseBase58Error::Overflow));
/// assert!(ParseBase58Error::InvalidCharacter.is_invalid_character());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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

impl ParseBase58Error {
  /// Returns `true` if this value is of type `InvalidCharacter`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_invalid_character(&self) -> bool {
    matches!(self, Self::InvalidCharacter)
  }

  /// Returns `true` if this value is of type `Length`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_length(&self) -> bool {
    matches!(self, Self::Length)
  }

  /// Returns `true` if this value is of type `Overflow`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_overflow(&self) -> bool {
    matches!(self, Self::Overflow)
  }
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
/// leading `0x00` bytes as leading `'1'` characters, and formatting zero-bit values as `""`),
/// without the version and the checksum of Base58Check. Both [`Display`](fmt::Display) and
/// [`Debug`](fmt::Debug) honour formatter width, fill, and alignment.
///
/// ```
/// use karat::H256;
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

/// Calls `read` with the Base58 text of `value`, or with an error if it did not fit in its buffer,
/// which holds every text.
fn with_base58<B: FitsBytes<R>, R: BytesRepr, T>(
  value: &FixedBytes<B, R>,
  read: impl FnOnce(Result<&str, fmt::Error>) -> T,
) -> T {
  value.repr.with_be_bytes(
    B::U32,
    |bytes| {
      R::with_text_buffer(
        |text| {
          read(match bs58::encode(bytes).onto(&mut *text) {
            Ok(len) => format::ascii(&text[..len]),
            Err(_) => Err(fmt::Error),
          })
        },
        Token::new(),
      )
    },
    Token::new(),
  )
}

/// Decodes a Base58 string into `FixedBytes<B, R>`, checking `InvalidCharacter`, `Length`, and
/// `Overflow` in order, without allocating but for a heap storage of the value.
fn decode_base58<B: FitsBytes<R>, R: BytesRepr>(
  src: &str,
) -> Result<FixedBytes<B, R>, ParseBase58Error> {
  if !src.bytes().all(is_base58_byte) {
    return Err(ParseBase58Error::InvalidCharacter);
  }
  let byte_len = FixedBytes::<B, R>::BYTES;
  if src.len() < byte_len || src.len() > max_base58_encoded_len(byte_len) {
    return Err(ParseBase58Error::Length);
  }
  let repr = R::try_from_be_bytes_with(
    B::U32,
    |bytes| match bs58::decode(src).onto(&mut *bytes) {
      Ok(len) if len == bytes.len() => {
        if sets_unused_bits(bytes, B::U32) {
          Err(ParseBase58Error::Overflow)
        } else {
          Ok(())
        }
      }
      Ok(_) | Err(bs58::decode::Error::BufferTooSmall) => Err(ParseBase58Error::Length),
      Err(_) => Err(ParseBase58Error::InvalidCharacter),
    },
    Token::new(),
  )?;
  Ok(FixedBytes::wrap(repr))
}

impl<B: FitsBytes<R>, R: BytesRepr> fmt::Display for Base58Display<'_, FixedBytes<B, R>> {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    with_base58(self.0, |text| {
      let text = text?;
      format::pad_fixed(f, "", text.len(), |f| f.write_str(text))
    })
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
  /// This is plain Base58, without the version and the checksum of Base58Check, which the addresses
  /// of Bitcoin and Tron have.
  ///
  /// It writes the text on the stack, without a heap allocation at any width, and formats zero-bit
  /// values as `""`. Its buffers take twice the bytes of the storage for the text, and over words
  /// once more for the bytes of the value, also for a heap storage.
  ///
  /// ```
  /// use karat::{B32, b};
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
  /// This is plain Base58, without the version and the checksum of Base58Check, which the addresses
  /// of Bitcoin and Tron have.
  ///
  /// ```
  /// use karat::{B32, b};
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
    match with_base58(self, |text| text.map(std::string::String::from)) {
      Ok(text) => text,
      Err(_) => unreachable!("two characters for each byte hold every text"),
    }
  }

  /// Decodes a Base58 string into exact [`BYTES`](Self::BYTES) canonical big-endian wire bytes,
  /// preserving leading `'1'` characters as leading `0x00` bytes. The text has no checksum, so a
  /// mistyped one of the right length reads as another value.
  ///
  /// Checks `InvalidCharacter`, `Length`, and `Overflow` in order. A value whose heap storage is
  /// larger than `min(512, WORK_STACK)` bytes can be decoded in a heap block, which is freed on an
  /// error. Any other call allocates nothing on an error, and over words it holds the bytes of the
  /// value on the stack.
  ///
  /// ```
  /// use karat::{B32, ParseBase58Error, b};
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
  /// This is plain Base58, without the version and the checksum of Base58Check, which the addresses
  /// of Bitcoin and Tron have.
  ///
  /// It writes the text on the stack, without a heap allocation at any width, and formats zero-bit
  /// values as `""`. Its buffers take twice the bytes of the storage for the text, and over words
  /// once more for the bytes of the value, also for a heap storage.
  ///
  /// ```
  /// use karat::{H256, h};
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
  /// This is plain Base58, without the version and the checksum of Base58Check, which the addresses
  /// of Bitcoin and Tron have.
  ///
  /// ```
  /// use karat::{H256, h};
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
  /// preserving leading `'1'` characters as leading `0x00` bytes. The text has no checksum, so a
  /// mistyped one of the right length reads as another value.
  ///
  /// Checks `InvalidCharacter`, `Length`, and `Overflow` in order. A value whose heap storage is
  /// larger than `min(512, WORK_STACK)` bytes can be decoded in a heap block, which is freed on an
  /// error. Any other call allocates nothing on an error, and over words it holds the bytes of the
  /// value on the stack.
  ///
  /// ```
  /// use karat::{H256, h};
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

  use super::with_base58;
  use crate::{
    BytesRepr, FitsBytes, FixedBytes, FixedHash,
    layout::Token,
    serde::{Base58Core, base58::Base58, read_str, read_str_option},
  };

  /// Fixed expectation message for Base58 string inputs.
  const BASE58_EXPECTED: &str = "a Base58 string";

  /// Serializes `FixedBytes` as its Base58 text on the stack via `serialize_str`.
  fn serialize_bytes_base58<B, R, S>(
    value: &FixedBytes<B, R>,
    serializer: S,
  ) -> Result<S::Ok, S::Error>
  where
    B: FitsBytes<R>,
    R: BytesRepr,
    S: Serializer,
  {
    with_base58(value, |text| match text {
      Ok(text) => serializer.serialize_str(text),
      Err(error) => Err(<S::Error as ser::Error>::custom(error)),
    })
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
