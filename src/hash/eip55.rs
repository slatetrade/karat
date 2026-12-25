//! EIP-55 mixed-case checksum address encoding and parsing for [`FixedHash<U160, R>`](FixedHash).
//!
//! Uses `sha3` (`Keccak256`) with `default-features = false`, requiring neither `std` nor `alloc`.

use core::{
  borrow::Borrow,
  fmt,
  hash::{Hash, Hasher},
  ops::Deref,
};

use sha3::{Digest as _, Keccak256};
use typenum::U160;

use crate::{
  BytesRepr, FitsBytes, FixedBytes, FixedHash, bytes::repr::decode_hex_nibble, layout::Token,
};

/// Lowercase ASCII hexadecimal digits.
const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";

/// Error returned when parsing a [`FixedHash<U160, R>`](FixedHash) from an EIP-55 checksummed
/// Ethereum address string with [`FixedHash::from_eip55_str`] or
/// [`FixedHash::from_eip55_str_lenient`].
///
/// Validation rules are checked in the order of the variants (`Prefix`, `Length`, `InvalidDigit`,
/// `Checksum`), so an input breaking multiple rules reports the first.
///
/// ```
/// use karat::{H160, ParseEip55Error};
///
/// assert_eq!(
///   H160::from_eip55_str("5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed"),
///   Err(ParseEip55Error::Prefix)
/// );
/// assert_eq!(H160::from_eip55_str("0x1234"), Err(ParseEip55Error::Length));
/// assert_eq!(
///   H160::from_eip55_str("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAeG"),
///   Err(ParseEip55Error::InvalidDigit)
/// );
/// assert_eq!(
///   H160::from_eip55_str("0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed"),
///   Err(ParseEip55Error::Checksum)
/// );
/// assert!(ParseEip55Error::Checksum.is_checksum());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
#[cfg_attr(docsrs, doc(cfg(feature = "eip55")))]
pub enum ParseEip55Error {
  /// Expected a leading `0x` prefix (`0x` or `0X` in lenient parsing) and none was present.
  Prefix,
  /// The number of hexadecimal digits after the prefix does not equal 40.
  Length,
  /// A byte after the prefix is not an ASCII hexadecimal digit (`0..=9`, `a..=f`, `A..=F`).
  InvalidDigit,
  /// The capitalization does not match the EIP-55 Keccak-256 checksum.
  Checksum,
}

impl ParseEip55Error {
  /// Returns `true` if this value is of type `Prefix`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_prefix(&self) -> bool {
    matches!(self, Self::Prefix)
  }

  /// Returns `true` if this value is of type `Length`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_length(&self) -> bool {
    matches!(self, Self::Length)
  }

  /// Returns `true` if this value is of type `InvalidDigit`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_invalid_digit(&self) -> bool {
    matches!(self, Self::InvalidDigit)
  }

  /// Returns `true` if this value is of type `Checksum`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_checksum(&self) -> bool {
    matches!(self, Self::Checksum)
  }
}

impl fmt::Display for ParseEip55Error {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Prefix => "EIP-55 address without the 0x prefix",
      Self::Length => "EIP-55 address does not have 40 hexadecimal digits",
      Self::InvalidDigit => "invalid hexadecimal digit in EIP-55 address",
      Self::Checksum => "invalid EIP-55 address checksum",
    })
  }
}

impl core::error::Error for ParseEip55Error {}

/// Stack-allocated 42-byte EIP-55 mixed-case checksummed Ethereum address (`"0x..."`).
///
/// Returned by [`FixedHash::to_eip55`] without heap allocation. Implements `Deref<Target = str>`,
/// `AsRef<str>`, `AsRef<[u8]>`, `Borrow<str>`, [`Display`](fmt::Display), and
/// [`Debug`](fmt::Debug), with `Eq`, `Ord`, and `Hash` matching `str`.
///
/// ```
/// use karat::{Eip55Address, H160, h};
///
/// const VITALIK: H160 = h!("0xd8da6bf26964af9d7eed9e03e53415d37aa96045");
/// let checksummed: Eip55Address = VITALIK.to_eip55();
/// assert_eq!(checksummed.as_str(), "0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
/// assert_eq!(checksummed.len(), 42);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(docsrs, doc(cfg(feature = "eip55")))]
pub struct Eip55Address {
  buf: [u8; 42],
}

impl Eip55Address {
  /// Returns the 42-byte EIP-55 checksummed address as a string slice (`"0x..."`).
  #[must_use]
  #[inline]
  pub const fn as_str(&self) -> &str {
    match core::str::from_utf8(&self.buf) {
      Ok(s) => s,
      Err(_) => unreachable!(),
    }
  }

  /// Returns the 42 ASCII bytes of the EIP-55 checksummed address (`"0x..."`).
  #[must_use]
  #[inline]
  pub const fn as_bytes(&self) -> &[u8; 42] {
    &self.buf
  }
}

impl Hash for Eip55Address {
  /// Hashes identically to `str`, upholding [`Borrow<str>`](Borrow).
  #[inline]
  fn hash<H: Hasher>(&self, state: &mut H) {
    self.as_str().hash(state);
  }
}

impl AsRef<str> for Eip55Address {
  #[inline]
  fn as_ref(&self) -> &str {
    self.as_str()
  }
}

impl AsRef<[u8]> for Eip55Address {
  #[inline]
  fn as_ref(&self) -> &[u8] {
    &self.buf
  }
}

impl Borrow<str> for Eip55Address {
  #[inline]
  fn borrow(&self) -> &str {
    self.as_str()
  }
}

impl Deref for Eip55Address {
  type Target = str;

  #[inline]
  fn deref(&self) -> &str {
    self.as_str()
  }
}

impl fmt::Display for Eip55Address {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Display::fmt(self.as_str(), f)
  }
}

impl fmt::Debug for Eip55Address {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Debug::fmt(self.as_str(), f)
  }
}

/// Applies EIP-55 capitalization in place to 40 lowercase ASCII hex digits given the Keccak-256
/// digest of those digits.
fn apply_eip55_case(digits: &mut [u8], hash: &[u8]) {
  for (i, byte) in digits.iter_mut().enumerate() {
    if byte.is_ascii_lowercase() {
      let nibble = if (i & 1) == 0 {
        hash[i / 2] >> 4
      } else {
        hash[i / 2] & 0x0f
      };
      if nibble >= 8 {
        byte.make_ascii_uppercase();
      }
    }
  }
}

/// Formats 20 big-endian address bytes into an [`Eip55Address`] without heap allocation.
fn encode_eip55(raw: &[u8]) -> Eip55Address {
  let mut buf = [0u8; 42];
  buf[0] = b'0';
  buf[1] = b'x';
  let (pairs, _) = buf[2..].as_chunks_mut::<2>();
  for (&byte, pair) in raw.iter().zip(pairs) {
    pair[0] = HEX_LOWER[usize::from(byte >> 4)];
    pair[1] = HEX_LOWER[usize::from(byte & 0x0f)];
  }
  let hash = Keccak256::digest(&buf[2..]);
  apply_eip55_case(&mut buf[2..], &hash);
  Eip55Address { buf }
}

/// Validates and decodes an EIP-55 address string into 20 big-endian bytes without allocating.
///
/// Checks `Prefix`, `Length`, `InvalidDigit`, and `Checksum` in order. When `strict` is `true`,
/// requires lowercase `"0x"` and exact EIP-55 capitalization; when `strict` is `false`, accepts
/// `"0x"` or `"0X"` and skips the checksum check for all-lowercase or all-uppercase inputs while
/// enforcing it on mixed-case inputs.
fn parse_eip55_bytes(src: &str, strict: bool) -> Result<[u8; 20], ParseEip55Error> {
  let digits = match (strict, src.as_bytes()) {
    (true, [b'0', b'x', rest @ ..]) => rest,
    (false, [b'0', b'x' | b'X', rest @ ..]) => rest,
    _ => return Err(ParseEip55Error::Prefix),
  };
  if digits.len() != 40 {
    return Err(ParseEip55Error::Length);
  }
  let mut lower = [0u8; 40];
  let mut raw = [0u8; 20];
  let mut has_lower = false;
  let mut has_upper = false;
  let (digit_pairs, _) = digits.as_chunks::<2>();
  let (lower_pairs, _) = lower.as_chunks_mut::<2>();
  for ((pair, out_lower), out_byte) in digit_pairs.iter().zip(lower_pairs).zip(&mut raw) {
    let hi = decode_hex_nibble(pair[0]).ok_or(ParseEip55Error::InvalidDigit)?;
    let lo = decode_hex_nibble(pair[1]).ok_or(ParseEip55Error::InvalidDigit)?;
    has_lower |= pair[0].is_ascii_lowercase() | pair[1].is_ascii_lowercase();
    has_upper |= pair[0].is_ascii_uppercase() | pair[1].is_ascii_uppercase();
    out_lower[0] = HEX_LOWER[usize::from(hi)];
    out_lower[1] = HEX_LOWER[usize::from(lo)];
    *out_byte = (hi << 4) | lo;
  }
  if strict || (has_lower && has_upper) {
    let hash = Keccak256::digest(lower.as_slice());
    let mut expected = lower;
    apply_eip55_case(&mut expected, &hash);
    if digits != expected.as_slice() {
      return Err(ParseEip55Error::Checksum);
    }
  }
  Ok(raw)
}

#[cfg_attr(docsrs, doc(cfg(feature = "eip55")))]
impl<R> FixedHash<U160, R>
where
  R: BytesRepr,
  U160: FitsBytes<R>,
{
  /// Encodes this 20-byte hash as an EIP-55 mixed-case checksummed address in a stack-allocated
  /// [`Eip55Address`] without heap allocation.
  ///
  /// ```
  /// use karat::{H160, h};
  ///
  /// let addr: H160 = h!("0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed");
  /// assert_eq!(addr.to_eip55().as_str(), "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed");
  /// ```
  #[must_use]
  #[inline]
  pub fn to_eip55(&self) -> Eip55Address {
    self
      .bytes
      .repr
      .with_be_bytes(Self::BITS, encode_eip55, Token::new())
  }

  /// Encodes this 20-byte hash as an EIP-55 mixed-case checksummed address `String`.
  ///
  /// ```
  /// use karat::{H160, h};
  ///
  /// let addr: H160 = h!("0xd8da6bf26964af9d7eed9e03e53415d37aa96045");
  /// assert_eq!(addr.to_eip55_string(), "0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
  /// ```
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(
    docsrs,
    doc(cfg(all(feature = "eip55", any(feature = "std", feature = "alloc"))))
  )]
  #[must_use]
  #[inline]
  pub fn to_eip55_string(&self) -> std::string::String {
    std::string::String::from(self.to_eip55().as_str())
  }

  /// Parses an address requiring a lowercase `"0x"` prefix followed by 40 hexadecimal digits whose
  /// capitalization matches the exact EIP-55 Keccak-256 checksum.
  ///
  /// Checks `Prefix`, `Length`, `InvalidDigit`, and `Checksum` in order, performing zero heap
  /// allocations on error even for heap storages.
  ///
  /// ```
  /// use karat::{H160, ParseEip55Error};
  ///
  /// let ok = H160::from_eip55_str("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed").unwrap();
  /// assert_eq!(ok.to_eip55().as_str(), "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed");
  /// assert_eq!(
  ///   H160::from_eip55_str("0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed"),
  ///   Err(ParseEip55Error::Checksum)
  /// );
  /// ```
  #[inline]
  pub fn from_eip55_str(s: &str) -> Result<Self, ParseEip55Error> {
    let raw = parse_eip55_bytes(s, true)?;
    let repr = R::from_be_slice(&raw, 0, Token::new());
    Ok(Self::from_fixed_bytes(FixedBytes::wrap(repr)))
  }

  /// Parses an address accepting `"0x"` or `"0X"` followed by 40 hexadecimal digits that are
  /// all-lowercase, all-uppercase, or valid EIP-55 mixed-case, rejecting invalid mixed-case
  /// checksums with [`ParseEip55Error::Checksum`].
  ///
  /// Checks `Prefix`, `Length`, `InvalidDigit`, and `Checksum` in order, performing zero heap
  /// allocations on error even for heap storages.
  ///
  /// ```
  /// use karat::{H160, ParseEip55Error};
  ///
  /// let lower =
  ///   H160::from_eip55_str_lenient("0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed").unwrap();
  /// let upper =
  ///   H160::from_eip55_str_lenient("0X5AAEB6053F3E94C9B9A09F33669435E7EF1BEAED").unwrap();
  /// let mixed =
  ///   H160::from_eip55_str_lenient("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed").unwrap();
  /// assert_eq!(lower, upper);
  /// assert_eq!(lower, mixed);
  /// assert_eq!(
  ///   H160::from_eip55_str_lenient("0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaeD"),
  ///   Err(ParseEip55Error::Checksum)
  /// );
  /// ```
  #[inline]
  pub fn from_eip55_str_lenient(s: &str) -> Result<Self, ParseEip55Error> {
    let raw = parse_eip55_bytes(s, false)?;
    let repr = R::from_be_slice(&raw, 0, Token::new());
    Ok(Self::from_fixed_bytes(FixedBytes::wrap(repr)))
  }
}

#[cfg(feature = "serde")]
mod serde_impl {
  use serde_core::{Deserializer, Serialize, Serializer};
  use typenum::U160;

  use crate::{
    BytesRepr, FitsBytes, FixedHash,
    layout::Token,
    serde::{
      Eip55Core, Eip55StrictCore, eip55::Eip55, eip55_strict::Eip55Strict, read_str,
      read_str_option,
    },
  };

  /// Fixed expectation message for EIP-55 address string inputs.
  const EIP55_EXPECTED: &str = "an EIP-55 address string";

  /// Serializes `FixedHash<U160, R>` inside `Some` as its stack-allocated EIP-55 address string.
  struct Eip55Some<'a, R>(&'a FixedHash<U160, R>);

  impl<R> Serialize for Eip55Some<'_, R>
  where
    R: BytesRepr,
    U160: FitsBytes<R>,
  {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
      let addr = self.0.to_eip55();
      serializer.serialize_str(addr.as_str())
    }
  }

  impl<R> Eip55Core for FixedHash<U160, R>
  where
    R: BytesRepr,
    U160: FitsBytes<R>,
  {
    #[inline]
    fn write<S: Serializer>(&self, serializer: S, _: Token) -> Result<S::Ok, S::Error> {
      let addr = self.to_eip55();
      serializer.serialize_str(addr.as_str())
    }

    #[inline]
    fn write_option<S: Serializer>(
      value: &Option<Self>,
      serializer: S,
      _: Token,
    ) -> Result<S::Ok, S::Error> {
      match value {
        Some(hash) => serializer.serialize_some(&Eip55Some(hash)),
        None => serializer.serialize_none(),
      }
    }

    #[inline]
    fn read<'de, D: Deserializer<'de>>(deserializer: D, _: Token) -> Result<Self, D::Error> {
      read_str(deserializer, EIP55_EXPECTED, Self::from_eip55_str_lenient)
    }

    #[inline]
    fn read_option<'de, D: Deserializer<'de>>(
      deserializer: D,
      _: Token,
    ) -> Result<Option<Self>, D::Error> {
      read_str_option(deserializer, EIP55_EXPECTED, Self::from_eip55_str_lenient)
    }
  }

  impl<R> Eip55StrictCore for FixedHash<U160, R>
  where
    R: BytesRepr,
    U160: FitsBytes<R>,
  {
    #[inline]
    fn write<S: Serializer>(&self, serializer: S, _: Token) -> Result<S::Ok, S::Error> {
      let addr = self.to_eip55();
      serializer.serialize_str(addr.as_str())
    }

    #[inline]
    fn write_option<S: Serializer>(
      value: &Option<Self>,
      serializer: S,
      _: Token,
    ) -> Result<S::Ok, S::Error> {
      match value {
        Some(hash) => serializer.serialize_some(&Eip55Some(hash)),
        None => serializer.serialize_none(),
      }
    }

    #[inline]
    fn read<'de, D: Deserializer<'de>>(deserializer: D, _: Token) -> Result<Self, D::Error> {
      read_str(deserializer, EIP55_EXPECTED, Self::from_eip55_str)
    }

    #[inline]
    fn read_option<'de, D: Deserializer<'de>>(
      deserializer: D,
      _: Token,
    ) -> Result<Option<Self>, D::Error> {
      read_str_option(deserializer, EIP55_EXPECTED, Self::from_eip55_str)
    }
  }

  #[cfg_attr(docsrs, doc(cfg(all(feature = "serde", feature = "eip55"))))]
  impl<R> Eip55 for FixedHash<U160, R>
  where
    R: BytesRepr,
    U160: FitsBytes<R>,
  {
  }

  #[cfg_attr(docsrs, doc(cfg(all(feature = "serde", feature = "eip55"))))]
  impl<R> Eip55Strict for FixedHash<U160, R>
  where
    R: BytesRepr,
    U160: FitsBytes<R>,
  {
  }
}
