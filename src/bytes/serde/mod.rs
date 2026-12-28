//! Deterministic `serde` (`serde_core`) support for [`FixedBytes`], [`FixedHash`], and
//! [`FixedBits`]: default `Serialize` and `Deserialize` on `FixedBytes` and `FixedHash`, the
//! [`crate::serde::fixed_hex`] extension, and [`crate::serde::raw_bytes`] and
//! [`crate::serde::hex_no_prefix`].

use core::{fmt, marker::PhantomData, str::FromStr};

use serde_core::{
  Deserialize, Deserializer, Serialize, Serializer,
  de::{self, DeserializeSeed, EnumAccess, IgnoredAny, MapAccess, SeqAccess, Visitor},
  ser,
};

use super::{
  BytesRepr, FitsBytes, FixedBytes, ParseBytesError, TryFromSliceError,
  repr::{check_hex_str, sets_unused_bits},
};
use crate::{
  FixedBits, FixedHash, Uint, format,
  integer::byte_count,
  layout::Token,
  serde::{
    Expected, FixedHexCore, HexNoPrefixCore, RawBytesCore, fixed_hex::FixedHex,
    hex_no_prefix::HexNoPrefix, raw_bytes::RawBytes, read, reject_inputs,
  },
  width::{FitsBits, UintRepr},
};

/// Lowercase ASCII hexadecimal digits.
const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";

/// Maximum byte width serialized or deserialized via an inline stack buffer (`520` bits / `65`
/// bytes, covering `H160`, `H256`, `H264`, `H512`, and `H520` / `EthSignature`).
const STACK_FAST_BYTES: usize = 65;

/// Fixed expectation message for hexadecimal string inputs.
const HEX_STRING: &str = "a hexadecimal string";

/// Fixed expectation message for raw byte inputs.
const BYTE_ARRAY: &str = "an array of bytes";

/// Rejection reason for `raw_bytes` deserialization with fixed, input-redacting messages.
enum RawBytesRejection {
  Length(u64),
  Overflow,
}

impl fmt::Display for RawBytesRejection {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Length(1) => f.write_str("expected 1 byte"),
      Self::Length(count) => write!(f, "expected {count} bytes"),
      Self::Overflow => fmt::Display::fmt(&TryFromSliceError::Overflow, f),
    }
  }
}

/// Serializes up to `STACK_FAST_BYTES` big-endian bytes as lowercase hex into a stack buffer and
/// passes the `&str` directly to `serializer.serialize_str`.
fn serialize_hex_stack<S: Serializer>(
  bytes: &[u8],
  prefix: bool,
  serializer: S,
) -> Result<S::Ok, S::Error> {
  let offset = if prefix { 2 } else { 0 };
  let mut hex = [0u8; 2 + 2 * STACK_FAST_BYTES];
  if prefix {
    hex[0] = b'0';
    hex[1] = b'x';
  }
  let total = offset + 2 * bytes.len();
  let (pairs, _) = hex[offset..total].as_chunks_mut::<2>();
  for (&byte, pair) in bytes.iter().zip(pairs) {
    pair[0] = HEX_LOWER[usize::from(byte >> 4)];
    pair[1] = HEX_LOWER[usize::from(byte & 0x0f)];
  }
  let text = core::str::from_utf8(&hex[..total]).map_err(<S::Error as ser::Error>::custom)?;
  serializer.serialize_str(text)
}

/// Streams `FixedBytes` as `2 * BYTES` lowercase hexadecimal digits without a `0x` prefix.
struct BytesNoPrefixDisplay<'a, B, R>(&'a FixedBytes<B, R>);

impl<B: FitsBytes<R>, R: BytesRepr> fmt::Display for BytesNoPrefixDisplay<'_, B, R> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    format::write_fixed_hex_digits(
      B::U32,
      false,
      |index| self.0.repr.le_word(index, B::U32, Token::new()),
      f,
    )
  }
}

/// Streams `FixedBits` as `2 * BYTES` lowercase hexadecimal digits without a `0x` prefix.
struct BitsNoPrefixDisplay<'a, B, R>(&'a FixedBits<B, R>);

impl<B: FitsBits<R>, R: UintRepr> fmt::Display for BitsNoPrefixDisplay<'_, B, R> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    format::write_fixed_hex_digits(
      B::U32,
      false,
      |index| self.0.as_uint().repr.word(index, Token::new()),
      f,
    )
  }
}

/// Serializes `FixedBytes` as fixed-width lowercase hex (`0x`-prefixed when `prefix` is `true`,
/// bare otherwise), using a stack buffer up to `STACK_FAST_BYTES` bytes and `collect_str` above.
fn serialize_bytes_hex<B, R, S>(
  value: &FixedBytes<B, R>,
  prefix: bool,
  serializer: S,
) -> Result<S::Ok, S::Error>
where
  B: FitsBytes<R>,
  R: BytesRepr,
  S: Serializer,
{
  if FixedBytes::<B, R>::BYTES <= STACK_FAST_BYTES {
    value.repr.with_be_bytes(
      B::U32,
      |bytes| serialize_hex_stack(bytes, prefix, serializer),
      Token::new(),
    )
  } else if prefix {
    serializer.collect_str(value)
  } else {
    serializer.collect_str(&BytesNoPrefixDisplay(value))
  }
}

/// Serializes `FixedBits` as bare lowercase hexadecimal digits without a `0x` prefix.
fn serialize_bits_hex_no_prefix<B, R, S>(
  value: &FixedBits<B, R>,
  serializer: S,
) -> Result<S::Ok, S::Error>
where
  B: FitsBits<R>,
  R: UintRepr,
  S: Serializer,
{
  if byte_count(B::U32) <= STACK_FAST_BYTES {
    value.as_uint().repr.with_be_bytes(
      B::U32,
      |bytes| serialize_hex_stack(bytes, false, serializer),
      Token::new(),
    )
  } else {
    serializer.collect_str(&BitsNoPrefixDisplay(value))
  }
}

/// Parses optional `0x`/`0X` plus exact `2 * BYTES` hexadecimal digits into `FixedBytes`.
fn parse_bytes_hex_no_prefix<B: FitsBytes<R>, R: BytesRepr>(
  src: &str,
) -> Result<FixedBytes<B, R>, ParseBytesError> {
  R::try_from_hex_str(src, B::U32, Token::new()).map(FixedBytes::wrap)
}

/// Parses optional `0x`/`0X` plus exact `2 * BYTES` hexadecimal digits into `FixedBits`.
fn parse_bits_hex_no_prefix<B: FitsBits<R>, R: UintRepr>(
  src: &str,
) -> Result<FixedBits<B, R>, ParseBytesError> {
  let digits = check_hex_str(src, B::U32)?;
  let repr = R::from_words(
    |index| format::hex_word(digits, index),
    B::U32,
    Token::new(),
  );
  Ok(FixedBits::from_uint(Uint::wrap(repr)))
}

/// Reads a hexadecimal string with `parse`, rejecting every non-string input with the fixed
/// message `expected a hexadecimal string`.
struct HexStrVisitor<'a, T> {
  expected: Expected<'a>,
  parse: fn(&str) -> Result<T, ParseBytesError>,
}

impl<'de, T> Visitor<'de> for HexStrVisitor<'_, T> {
  type Value = Result<T, ParseBytesError>;

  fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.expected.describe(f)
  }

  fn visit_str<E: de::Error>(self, text: &str) -> Result<Self::Value, E> {
    Ok((self.parse)(text))
  }

  // `visit_borrowed_str` and (when `serde_core` has `alloc`) `visit_string` forward to
  // `visit_str`. Every other kind of input is rejected with the fixed message.
  reject_inputs! {
    visit_bool(bool),
    visit_i64(i64),
    visit_i128(i128),
    visit_u64(u64),
    visit_u128(u128),
    visit_f64(f64),
    visit_char(char),
    visit_bytes(&[u8]),
    visit_borrowed_bytes(&'de [u8]),
  }

  fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
    Err(self.expected.reject())
  }

  fn visit_some<D: Deserializer<'de>>(self, _: D) -> Result<Self::Value, D::Error> {
    Err(self.expected.reject())
  }

  fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
    Err(self.expected.reject())
  }

  fn visit_newtype_struct<D: Deserializer<'de>>(self, _: D) -> Result<Self::Value, D::Error> {
    Err(self.expected.reject())
  }

  fn visit_seq<A: SeqAccess<'de>>(self, _: A) -> Result<Self::Value, A::Error> {
    Err(self.expected.reject())
  }

  fn visit_map<A: MapAccess<'de>>(self, _: A) -> Result<Self::Value, A::Error> {
    Err(self.expected.reject())
  }

  fn visit_enum<A: EnumAccess<'de>>(self, _: A) -> Result<Self::Value, A::Error> {
    Err(self.expected.reject())
  }
}

/// Reads an `Option<T>` encoded as a hexadecimal string: `None` from none or unit, and `Some` via
/// [`HexStrVisitor`].
struct HexStrOption<'a, T> {
  expected: Expected<'a>,
  parse: fn(&str) -> Result<T, ParseBytesError>,
}

impl<'de, T> Visitor<'de> for HexStrOption<'_, T> {
  type Value = Result<Option<T>, ParseBytesError>;

  fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.expected.describe(f)
  }

  fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
    Ok(Ok(None))
  }

  fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
    Ok(Ok(None))
  }

  fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
    Ok(
      deserializer
        .deserialize_str(HexStrVisitor {
          expected: self.expected,
          parse: self.parse,
        })?
        .map(Some),
    )
  }

  reject_inputs! {
    visit_bool(bool),
    visit_i64(i64),
    visit_i128(i128),
    visit_u64(u64),
    visit_u128(u128),
    visit_f64(f64),
    visit_char(char),
    visit_str(&str),
    visit_bytes(&[u8]),
    visit_borrowed_bytes(&'de [u8]),
  }

  fn visit_newtype_struct<D: Deserializer<'de>>(self, _: D) -> Result<Self::Value, D::Error> {
    Err(self.expected.reject())
  }

  fn visit_seq<A: SeqAccess<'de>>(self, _: A) -> Result<Self::Value, A::Error> {
    Err(self.expected.reject())
  }

  fn visit_map<A: MapAccess<'de>>(self, _: A) -> Result<Self::Value, A::Error> {
    Err(self.expected.reject())
  }

  fn visit_enum<A: EnumAccess<'de>>(self, _: A) -> Result<Self::Value, A::Error> {
    Err(self.expected.reject())
  }
}

/// Reads a hexadecimal string of type `T` through [`read`].
fn read_hex_str<'de, T, D>(
  deserializer: D,
  parse: fn(&str) -> Result<T, ParseBytesError>,
) -> Result<T, D::Error>
where
  D: Deserializer<'de>,
{
  read(deserializer, HEX_STRING, |deserializer, expected| {
    deserializer.deserialize_str(HexStrVisitor { expected, parse })
  })
}

/// Reads an `Option<T>` hexadecimal string through [`read`].
fn read_hex_str_option<'de, T, D>(
  deserializer: D,
  parse: fn(&str) -> Result<T, ParseBytesError>,
) -> Result<Option<T>, D::Error>
where
  D: Deserializer<'de>,
{
  read(deserializer, HEX_STRING, |deserializer, expected| {
    deserializer.deserialize_option(HexStrOption { expected, parse })
  })
}

/// Serializes `FixedBytes` in `Some` with or without the `0x` prefix.
struct BytesHexSome<'a, B, R> {
  value: &'a FixedBytes<B, R>,
  prefix: bool,
}

impl<B: FitsBytes<R>, R: BytesRepr> Serialize for BytesHexSome<'_, B, R> {
  fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
    serialize_bytes_hex(self.value, self.prefix, serializer)
  }
}

/// Serializes `FixedBits` in `Some` without the `0x` prefix.
struct BitsHexNoPrefixSome<'a, B, R>(&'a FixedBits<B, R>);

impl<B: FitsBits<R>, R: UintRepr> Serialize for BitsHexNoPrefixSome<'_, B, R> {
  fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
    serialize_bits_hex_no_prefix(self.0, serializer)
  }
}

// ============================================================================
// Default `Serialize` and `Deserialize` for `FixedBytes` and `FixedHash`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<B: FitsBytes<R>, R: BytesRepr> Serialize for FixedBytes<B, R> {
  /// Writes `0x` followed by `2 * BYTES` lowercase hexadecimal digits (`0x` at zero bits) in
  /// every format, human-readable and binary alike.
  #[inline]
  fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
    serialize_bytes_hex(self, true, serializer)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<'de, B: FitsBytes<R>, R: BytesRepr> Deserialize<'de> for FixedBytes<B, R> {
  /// Reads a `0x`/`0X`-prefixed fixed-width hexadecimal string of `2 * BYTES` digits with unused
  /// bits above `Bits` equal to zero, in every format, without allocating on error.
  #[inline]
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    read_hex_str(deserializer, Self::from_str)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<B: FitsBytes<R>, R: BytesRepr> Serialize for FixedHash<B, R> {
  /// Writes `0x` followed by `2 * BYTES` lowercase hexadecimal digits (`0x` at zero bits) in
  /// every format, human-readable and binary alike.
  #[inline]
  fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
    self.bytes.serialize(serializer)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<'de, B: FitsBytes<R>, R: BytesRepr> Deserialize<'de> for FixedHash<B, R> {
  /// Reads a `0x`/`0X`-prefixed fixed-width hexadecimal string of `2 * BYTES` digits with unused
  /// bits above `Bits` equal to zero, in every format, without allocating on error. The digits may
  /// be of either case: the EIP-55 checksum of an address is not checked, which
  /// `karat::serde::eip55` does under the `eip55` feature.
  #[inline]
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    FixedBytes::<B, R>::deserialize(deserializer).map(Self::from_fixed_bytes)
  }
}

// ============================================================================
// `karat::serde::fixed_hex` extension for `FixedBytes` and `FixedHash`
// ============================================================================

impl<B: FitsBytes<R>, R: BytesRepr> FixedHexCore for FixedBytes<B, R> {
  #[inline]
  fn write<S: Serializer>(&self, serializer: S, _: Token) -> Result<S::Ok, S::Error> {
    serialize_bytes_hex(self, true, serializer)
  }

  #[inline]
  fn write_option<S: Serializer>(
    value: &Option<Self>,
    serializer: S,
    _: Token,
  ) -> Result<S::Ok, S::Error> {
    match value {
      Some(bytes) => serializer.serialize_some(&BytesHexSome {
        value: bytes,
        prefix: true,
      }),
      None => serializer.serialize_none(),
    }
  }

  #[inline]
  fn read<'de, D: Deserializer<'de>>(deserializer: D, _: Token) -> Result<Self, D::Error> {
    read_hex_str(deserializer, Self::from_str)
  }

  #[inline]
  fn read_option<'de, D: Deserializer<'de>>(
    deserializer: D,
    _: Token,
  ) -> Result<Option<Self>, D::Error> {
    read_hex_str_option(deserializer, Self::from_str)
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> FixedHexCore for FixedHash<B, R> {
  #[inline]
  fn write<S: Serializer>(&self, serializer: S, token: Token) -> Result<S::Ok, S::Error> {
    <FixedBytes<B, R> as FixedHexCore>::write(&self.bytes, serializer, token)
  }

  #[inline]
  fn write_option<S: Serializer>(
    value: &Option<Self>,
    serializer: S,
    _: Token,
  ) -> Result<S::Ok, S::Error> {
    match value {
      Some(hash) => serializer.serialize_some(&BytesHexSome {
        value: &hash.bytes,
        prefix: true,
      }),
      None => serializer.serialize_none(),
    }
  }

  #[inline]
  fn read<'de, D: Deserializer<'de>>(deserializer: D, token: Token) -> Result<Self, D::Error> {
    <FixedBytes<B, R> as FixedHexCore>::read(deserializer, token).map(Self::from_fixed_bytes)
  }

  #[inline]
  fn read_option<'de, D: Deserializer<'de>>(
    deserializer: D,
    token: Token,
  ) -> Result<Option<Self>, D::Error> {
    <FixedBytes<B, R> as FixedHexCore>::read_option(deserializer, token)
      .map(|option| option.map(Self::from_fixed_bytes))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<B: FitsBytes<R>, R: BytesRepr> FixedHex for FixedBytes<B, R> {}

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<B: FitsBytes<R>, R: BytesRepr> FixedHex for FixedHash<B, R> {}

// ============================================================================
// `karat::serde::hex_no_prefix` for `FixedBytes`, `FixedHash`, and `FixedBits`
// ============================================================================

impl<B: FitsBytes<R>, R: BytesRepr> HexNoPrefixCore for FixedBytes<B, R> {
  #[inline]
  fn write<S: Serializer>(&self, serializer: S, _: Token) -> Result<S::Ok, S::Error> {
    serialize_bytes_hex(self, false, serializer)
  }

  #[inline]
  fn write_option<S: Serializer>(
    value: &Option<Self>,
    serializer: S,
    _: Token,
  ) -> Result<S::Ok, S::Error> {
    match value {
      Some(bytes) => serializer.serialize_some(&BytesHexSome {
        value: bytes,
        prefix: false,
      }),
      None => serializer.serialize_none(),
    }
  }

  #[inline]
  fn read<'de, D: Deserializer<'de>>(deserializer: D, _: Token) -> Result<Self, D::Error> {
    read_hex_str(deserializer, parse_bytes_hex_no_prefix::<B, R>)
  }

  #[inline]
  fn read_option<'de, D: Deserializer<'de>>(
    deserializer: D,
    _: Token,
  ) -> Result<Option<Self>, D::Error> {
    read_hex_str_option(deserializer, parse_bytes_hex_no_prefix::<B, R>)
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> HexNoPrefixCore for FixedHash<B, R> {
  #[inline]
  fn write<S: Serializer>(&self, serializer: S, token: Token) -> Result<S::Ok, S::Error> {
    <FixedBytes<B, R> as HexNoPrefixCore>::write(&self.bytes, serializer, token)
  }

  #[inline]
  fn write_option<S: Serializer>(
    value: &Option<Self>,
    serializer: S,
    _: Token,
  ) -> Result<S::Ok, S::Error> {
    match value {
      Some(hash) => serializer.serialize_some(&BytesHexSome {
        value: &hash.bytes,
        prefix: false,
      }),
      None => serializer.serialize_none(),
    }
  }

  #[inline]
  fn read<'de, D: Deserializer<'de>>(deserializer: D, token: Token) -> Result<Self, D::Error> {
    <FixedBytes<B, R> as HexNoPrefixCore>::read(deserializer, token).map(Self::from_fixed_bytes)
  }

  #[inline]
  fn read_option<'de, D: Deserializer<'de>>(
    deserializer: D,
    token: Token,
  ) -> Result<Option<Self>, D::Error> {
    <FixedBytes<B, R> as HexNoPrefixCore>::read_option(deserializer, token)
      .map(|option| option.map(Self::from_fixed_bytes))
  }
}

impl<B: FitsBits<R>, R: UintRepr> HexNoPrefixCore for FixedBits<B, R> {
  #[inline]
  fn write<S: Serializer>(&self, serializer: S, _: Token) -> Result<S::Ok, S::Error> {
    serialize_bits_hex_no_prefix(self, serializer)
  }

  #[inline]
  fn write_option<S: Serializer>(
    value: &Option<Self>,
    serializer: S,
    _: Token,
  ) -> Result<S::Ok, S::Error> {
    match value {
      Some(bits) => serializer.serialize_some(&BitsHexNoPrefixSome(bits)),
      None => serializer.serialize_none(),
    }
  }

  #[inline]
  fn read<'de, D: Deserializer<'de>>(deserializer: D, _: Token) -> Result<Self, D::Error> {
    read_hex_str(deserializer, parse_bits_hex_no_prefix::<B, R>)
  }

  #[inline]
  fn read_option<'de, D: Deserializer<'de>>(
    deserializer: D,
    _: Token,
  ) -> Result<Option<Self>, D::Error> {
    read_hex_str_option(deserializer, parse_bits_hex_no_prefix::<B, R>)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<B: FitsBytes<R>, R: BytesRepr> HexNoPrefix for FixedBytes<B, R> {}

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<B: FitsBytes<R>, R: BytesRepr> HexNoPrefix for FixedHash<B, R> {}

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<B: FitsBits<R>, R: UintRepr> HexNoPrefix for FixedBits<B, R> {}

// ============================================================================
// `karat::serde::raw_bytes` for `FixedBytes`, `FixedHash`, and `FixedBits`
// ============================================================================

/// A type that `raw_bytes` writes and reads
/// as its `ceil(BITS / 8)` canonical big-endian wire bytes.
trait WireBytes: Sized {
  /// The number of active bits.
  const BITS: u32;

  /// Calls `read` with the wire bytes of the value, held on the stack over words.
  fn with_wire_bytes<T>(&self, read: impl FnOnce(&[u8]) -> T) -> T;

  /// The value of the wire bytes `bytes`, as many as the width has, or `None` if they set a bit
  /// above the width.
  fn from_wire_bytes(bytes: &[u8]) -> Option<Self>;

  /// The value whose wire bytes `fill` writes into a zeroed buffer on the stack, or its error,
  /// which it also gives for a set bit above the width.
  fn from_wire_bytes_with<E>(fill: impl FnOnce(&mut [u8]) -> Result<(), E>) -> Result<Self, E>;
}

impl<B: FitsBytes<R>, R: BytesRepr> WireBytes for FixedBytes<B, R> {
  const BITS: u32 = B::U32;

  #[inline]
  fn with_wire_bytes<T>(&self, read: impl FnOnce(&[u8]) -> T) -> T {
    self.repr.with_be_bytes(B::U32, read, Token::new())
  }

  #[inline]
  fn from_wire_bytes(bytes: &[u8]) -> Option<Self> {
    match R::try_read_be_bytes(bytes, B::U32, Token::new()) {
      Ok(repr) => Some(Self::wrap(repr)),
      Err(_) => None,
    }
  }

  #[inline]
  fn from_wire_bytes_with<E>(fill: impl FnOnce(&mut [u8]) -> Result<(), E>) -> Result<Self, E> {
    R::try_from_be_bytes_with(B::U32, fill, Token::new()).map(Self::wrap)
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> WireBytes for FixedHash<B, R> {
  const BITS: u32 = B::U32;

  #[inline]
  fn with_wire_bytes<T>(&self, read: impl FnOnce(&[u8]) -> T) -> T {
    self.bytes.with_wire_bytes(read)
  }

  #[inline]
  fn from_wire_bytes(bytes: &[u8]) -> Option<Self> {
    FixedBytes::<B, R>::from_wire_bytes(bytes).map(Self::from_fixed_bytes)
  }

  #[inline]
  fn from_wire_bytes_with<E>(fill: impl FnOnce(&mut [u8]) -> Result<(), E>) -> Result<Self, E> {
    FixedBytes::<B, R>::from_wire_bytes_with(fill).map(Self::from_fixed_bytes)
  }
}

impl<B: FitsBits<R>, R: UintRepr> WireBytes for FixedBits<B, R> {
  const BITS: u32 = B::U32;

  #[inline]
  fn with_wire_bytes<T>(&self, read: impl FnOnce(&[u8]) -> T) -> T {
    self
      .as_uint()
      .repr
      .with_be_bytes(B::U32, read, Token::new())
  }

  #[inline]
  fn from_wire_bytes(bytes: &[u8]) -> Option<Self> {
    R::checked_read_bytes(bytes, true, B::U32, Token::new())
      .map(|repr| Self::from_uint(Uint::wrap(repr)))
  }

  #[inline]
  fn from_wire_bytes_with<E>(fill: impl FnOnce(&mut [u8]) -> Result<(), E>) -> Result<Self, E> {
    R::try_from_be_bytes_with(B::U32, fill, Token::new())
      .map(|repr| Self::from_uint(Uint::wrap(repr)))
  }
}

/// Reads a single element of a byte sequence (`0..=255`), rejecting out-of-range integers and
/// non-integers with the fixed message of the path.
struct ByteSeed<'a> {
  expected: Expected<'a>,
}

impl ByteSeed<'_> {
  fn byte<V, E: de::Error>(self, value: V) -> Result<u8, E>
  where
    u8: TryFrom<V>,
  {
    u8::try_from(value).map_err(|_| self.expected.reject())
  }
}

impl<'de> DeserializeSeed<'de> for ByteSeed<'_> {
  type Value = u8;

  fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<u8, D::Error> {
    deserializer.deserialize_u8(self)
  }
}

impl<'de> Visitor<'de> for ByteSeed<'_> {
  type Value = u8;

  fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.expected.describe(f)
  }

  fn visit_i64<E: de::Error>(self, value: i64) -> Result<u8, E> {
    self.byte(value)
  }

  fn visit_i128<E: de::Error>(self, value: i128) -> Result<u8, E> {
    self.byte(value)
  }

  fn visit_u64<E: de::Error>(self, value: u64) -> Result<u8, E> {
    self.byte(value)
  }

  fn visit_u128<E: de::Error>(self, value: u128) -> Result<u8, E> {
    self.byte(value)
  }

  reject_inputs! {
    visit_bool(bool),
    visit_f64(f64),
    visit_char(char),
    visit_str(&str),
    visit_bytes(&[u8]),
    visit_borrowed_bytes(&'de [u8]),
  }

  fn visit_none<E: de::Error>(self) -> Result<u8, E> {
    Err(self.expected.reject())
  }

  fn visit_some<D: Deserializer<'de>>(self, _: D) -> Result<u8, D::Error> {
    Err(self.expected.reject())
  }

  fn visit_unit<E: de::Error>(self) -> Result<u8, E> {
    Err(self.expected.reject())
  }

  fn visit_newtype_struct<D: Deserializer<'de>>(self, _: D) -> Result<u8, D::Error> {
    Err(self.expected.reject())
  }

  fn visit_seq<A: SeqAccess<'de>>(self, _: A) -> Result<u8, A::Error> {
    Err(self.expected.reject())
  }

  fn visit_map<A: MapAccess<'de>>(self, _: A) -> Result<u8, A::Error> {
    Err(self.expected.reject())
  }

  fn visit_enum<A: EnumAccess<'de>>(self, _: A) -> Result<u8, A::Error> {
    Err(self.expected.reject())
  }
}

/// Why a sequence does not read as wire bytes: an error of the format, or the rejection of its
/// elements.
enum SeqError<E> {
  Format(E),
  Rejected(RawBytesRejection),
}

/// Reads the wire bytes `bytes` of a width of `bits` bits from `seq`, and drains any surplus
/// elements so the stream stays aligned.
fn read_wire_bytes<'de, A: SeqAccess<'de>>(
  mut seq: A,
  bytes: &mut [u8],
  bits: u32,
  expected: Expected<'_>,
) -> Result<(), SeqError<A::Error>> {
  let wrong_length = SeqError::Rejected(RawBytesRejection::Length(bytes.len() as u64));
  for slot in bytes.iter_mut() {
    match seq
      .next_element_seed(ByteSeed { expected })
      .map_err(SeqError::Format)?
    {
      Some(byte) => *slot = byte,
      None => return Err(wrong_length),
    }
  }
  let mut surplus = false;
  while seq
    .next_element::<IgnoredAny>()
    .map_err(SeqError::Format)?
    .is_some()
  {
    surplus = true;
  }
  if surplus {
    return Err(wrong_length);
  }
  if sets_unused_bits(bytes, bits) {
    return Err(SeqError::Rejected(RawBytesRejection::Overflow));
  }
  Ok(())
}

/// Reads canonical big-endian wire bytes from a byte slice/buffer (`visit_bytes`,
/// `visit_borrowed_bytes`, and `visit_byte_buf` via `serde_core` forwarding) or a sequence of
/// `0..=255` integers (`visit_seq`, e.g. JSON arrays).
struct RawBytesVisitor<'a, T> {
  expected: Expected<'a>,
  marker: PhantomData<T>,
}

impl<'de, T: WireBytes> Visitor<'de> for RawBytesVisitor<'_, T> {
  type Value = Result<T, RawBytesRejection>;

  fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.expected.describe(f)
  }

  // `visit_borrowed_bytes` and (when `serde_core` has `alloc`) `visit_byte_buf` forward here.
  fn visit_bytes<E: de::Error>(self, bytes: &[u8]) -> Result<Self::Value, E> {
    let expected_len = byte_count(T::BITS);
    if bytes.len() != expected_len {
      return Ok(Err(RawBytesRejection::Length(expected_len as u64)));
    }
    Ok(T::from_wire_bytes(bytes).ok_or(RawBytesRejection::Overflow))
  }

  fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
    match T::from_wire_bytes_with(|bytes| read_wire_bytes(seq, bytes, T::BITS, self.expected)) {
      Ok(value) => Ok(Ok(value)),
      Err(SeqError::Rejected(rejection)) => Ok(Err(rejection)),
      Err(SeqError::Format(error)) => Err(error),
    }
  }

  reject_inputs! {
    visit_bool(bool),
    visit_i64(i64),
    visit_i128(i128),
    visit_u64(u64),
    visit_u128(u128),
    visit_f64(f64),
    visit_char(char),
    visit_str(&str),
  }

  fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
    Err(self.expected.reject())
  }

  fn visit_some<D: Deserializer<'de>>(self, _: D) -> Result<Self::Value, D::Error> {
    Err(self.expected.reject())
  }

  fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
    Err(self.expected.reject())
  }

  fn visit_newtype_struct<D: Deserializer<'de>>(self, _: D) -> Result<Self::Value, D::Error> {
    Err(self.expected.reject())
  }

  fn visit_map<A: MapAccess<'de>>(self, _: A) -> Result<Self::Value, A::Error> {
    Err(self.expected.reject())
  }

  fn visit_enum<A: EnumAccess<'de>>(self, _: A) -> Result<Self::Value, A::Error> {
    Err(self.expected.reject())
  }
}

/// Reads an `Option<T>` encoded via `raw_bytes`: `None` from none or unit, and `Some` via
/// [`RawBytesVisitor`].
struct RawBytesOption<'a, T> {
  expected: Expected<'a>,
  marker: PhantomData<T>,
}

impl<'de, T: WireBytes> Visitor<'de> for RawBytesOption<'_, T> {
  type Value = Result<Option<T>, RawBytesRejection>;

  fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.expected.describe(f)
  }

  fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
    Ok(Ok(None))
  }

  fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
    Ok(Ok(None))
  }

  fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
    Ok(
      deserializer
        .deserialize_bytes(RawBytesVisitor {
          expected: self.expected,
          marker: PhantomData::<T>,
        })?
        .map(Some),
    )
  }

  reject_inputs! {
    visit_bool(bool),
    visit_i64(i64),
    visit_i128(i128),
    visit_u64(u64),
    visit_u128(u128),
    visit_f64(f64),
    visit_char(char),
    visit_str(&str),
    visit_bytes(&[u8]),
    visit_borrowed_bytes(&'de [u8]),
  }

  fn visit_newtype_struct<D: Deserializer<'de>>(self, _: D) -> Result<Self::Value, D::Error> {
    Err(self.expected.reject())
  }

  fn visit_seq<A: SeqAccess<'de>>(self, _: A) -> Result<Self::Value, A::Error> {
    Err(self.expected.reject())
  }

  fn visit_map<A: MapAccess<'de>>(self, _: A) -> Result<Self::Value, A::Error> {
    Err(self.expected.reject())
  }

  fn visit_enum<A: EnumAccess<'de>>(self, _: A) -> Result<Self::Value, A::Error> {
    Err(self.expected.reject())
  }
}

/// Serializes a value in `Some` as raw big-endian bytes.
struct RawBytesSome<'a, T>(&'a T);

impl<T: WireBytes> Serialize for RawBytesSome<'_, T> {
  fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
    self
      .0
      .with_wire_bytes(|bytes| serializer.serialize_bytes(bytes))
  }
}

impl<T: WireBytes> RawBytesCore for T {
  #[inline]
  fn write<S: Serializer>(&self, serializer: S, _: Token) -> Result<S::Ok, S::Error> {
    self.with_wire_bytes(|bytes| serializer.serialize_bytes(bytes))
  }

  #[inline]
  fn write_option<S: Serializer>(
    value: &Option<Self>,
    serializer: S,
    _: Token,
  ) -> Result<S::Ok, S::Error> {
    match value {
      Some(value) => serializer.serialize_some(&RawBytesSome(value)),
      None => serializer.serialize_none(),
    }
  }

  #[inline]
  fn read<'de, D: Deserializer<'de>>(deserializer: D, _: Token) -> Result<Self, D::Error> {
    read(deserializer, BYTE_ARRAY, |deserializer, expected| {
      deserializer.deserialize_bytes(RawBytesVisitor {
        expected,
        marker: PhantomData::<T>,
      })
    })
  }

  #[inline]
  fn read_option<'de, D: Deserializer<'de>>(
    deserializer: D,
    _: Token,
  ) -> Result<Option<Self>, D::Error> {
    read(deserializer, BYTE_ARRAY, |deserializer, expected| {
      deserializer.deserialize_option(RawBytesOption {
        expected,
        marker: PhantomData::<T>,
      })
    })
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<B: FitsBytes<R>, R: BytesRepr> RawBytes for FixedBytes<B, R> {}

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<B: FitsBytes<R>, R: BytesRepr> RawBytes for FixedHash<B, R> {}

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<B: FitsBits<R>, R: UintRepr> RawBytes for FixedBits<B, R> {}
