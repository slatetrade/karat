//! Writes and reads a fixed-width byte or bit sequence as raw big-endian wire bytes:
//! `ceil(Bits / 8)` bytes, most significant first, with unused high bits of the first byte equal
//! to zero.
//!
//! A value is written through `serialize_bytes` in every format: JSON writes an array of numbers,
//! postcard and bincode write the length and the bytes, CBOR writes a byte string, and MessagePack
//! writes a `bin`. Zero bits write an empty byte slice. It is read with `deserialize_bytes` in
//! every format, accepting a byte string (`visit_bytes`, `visit_borrowed_bytes`, and
//! `visit_byte_buf` when `serde_core` has allocation enabled) or a sequence of integers from `0`
//! to `255` (`visit_seq`, such as a JSON array), requiring exact `ceil(Bits / 8)` bytes and zero
//! unused bits above `Bits`. serde_json gives a string as its bytes when it reads the value
//! directly, so the JSON string `"abcd"` reads into a [`B32`](crate::B32) as `0x61626364`, while
//! through serde's buffer of an untagged enum or a flattened struct it stays a string, which is
//! rejected. No digits are read from such a string: `"0xa9059cbb"` is 10 bytes, not 4.
//!
//! No width allocates, but for a heap storage of the value read. Writing a value over words, and
//! reading any value from a sequence, holds the bytes of the value in a buffer of the size of its
//! storage. The buffer is on the stack, but a sequence that is read into a heap storage of more
//! than `min(512, WORK_STACK)` bytes can take a heap block for it.
//!
//! Every other input gets the fixed message `expected an array of bytes`, and so does a sequence
//! element that is not an integer from `0` to `255`. Bytes of another length get `expected n bytes`
//! (or `expected 1 byte` at a width of one byte), and non-zero bits above `Bits` get
//! `byte slice sets bits above the bit width`.
//!
//! ```
//! # use serde_full as serde;
//! use karat::{B32, H160, b16, h, n};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize, Debug, PartialEq)]
//! # #[serde(crate = "serde")]
//! struct Packet {
//!   #[serde(with = "karat::serde::raw_bytes::required")]
//!   selector: B32,
//!   #[serde(with = "karat::serde::raw_bytes::required")]
//!   sender: H160,
//!   #[serde(default, with = "karat::serde::raw_bytes::optional")]
//!   flags: Option<b16>,
//! }
//!
//! let packet = Packet {
//!   selector: B32::from_be_bytes([0xa9, 0x05, 0x9c, 0xbb]),
//!   sender: h!("0x1111111111111111111111111111111111111111"),
//!   flags: Some(n!(0x0102)),
//! };
//! let json = serde_json::to_string(&packet).unwrap();
//! assert_eq!(serde_json::from_str::<Packet>(&json).unwrap(), packet);
//! let wire = postcard::to_stdvec(&packet).unwrap();
//! assert_eq!(postcard::from_bytes::<Packet>(&wire).unwrap(), packet);
//! ```

use super::RawBytesCore;

/// The types that [`raw_bytes`](self) writes and reads: [`FixedBytes`](crate::FixedBytes),
/// [`FixedHash`](crate::FixedHash), and [`FixedBits`](crate::FixedBits) at every width and in
/// every storage.
///
/// This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`karat::serde::raw_bytes` takes `FixedBytes`, `FixedHash`, or `FixedBits`",
  note = "an `Option` field takes `karat::serde::raw_bytes::optional`"
)]
pub trait RawBytes: RawBytesCore {}

/// The leaf for a required field, `#[serde(with = "karat::serde::raw_bytes::required")]`.
pub mod required {
  use serde_core::{Deserializer, Serializer};

  use super::RawBytes;
  use crate::layout::Token;

  /// Writes `value` as its canonical big-endian wire bytes via `serialize_bytes` in every format.
  #[inline]
  pub fn serialize<T, S>(value: &T, serializer: S) -> Result<S::Ok, S::Error>
  where
    T: RawBytes,
    S: Serializer,
  {
    T::write(value, serializer, Token::new())
  }

  /// Reads a value from its canonical big-endian wire bytes via `deserialize_bytes` (a byte
  /// string, which serde_json also makes of a string, or a sequence of integers in `0..=255` of
  /// exact length `BYTES` with unused high bits zero). Every other input gets the fixed message
  /// `expected an array of bytes`.
  #[inline]
  pub fn deserialize<'de, T, D>(deserializer: D) -> Result<T, D::Error>
  where
    T: RawBytes,
    D: Deserializer<'de>,
  {
    T::read(deserializer, Token::new())
  }
}

/// The leaf for an `Option` field, `#[serde(default, with = "karat::serde::raw_bytes::optional")]`,
/// where `default` reads a missing field as `None`.
pub mod optional {
  use serde_core::{Deserializer, Serializer};

  use super::RawBytes;
  use crate::layout::Token;

  /// Writes `None` as the format writes a none (`null` in JSON), and `Some` as its canonical
  /// big-endian wire bytes via `serialize_bytes` in every format.
  #[inline]
  pub fn serialize<T, S>(value: &Option<T>, serializer: S) -> Result<S::Ok, S::Error>
  where
    T: RawBytes,
    S: Serializer,
  {
    T::write_option(value, serializer, Token::new())
  }

  /// Reads `None` from a none and from a unit (which serde's buffer gives for `null`), and `Some`
  /// of a value read as [`required`](super::required) reads it. Every other input gets the fixed
  /// message `expected an array of bytes`.
  #[inline]
  pub fn deserialize<'de, T, D>(deserializer: D) -> Result<Option<T>, D::Error>
  where
    T: RawBytes,
    D: Deserializer<'de>,
  {
    T::read_option(deserializer, Token::new())
  }
}
