//! Writes and reads a fixed-width byte or bit sequence as lowercase hexadecimal digits without a
//! `0x` prefix: `2 * ceil(Bits / 8)` digits, most significant first, with unused high bits of the
//! first byte equal to zero.
//!
//! A value is written as a string in every format (human-readable and binary alike), writing the
//! empty string at zero bits. It is read with `deserialize_str` from either bare
//! `2 * ceil(Bits / 8)` ASCII hexadecimal digits of either case or a `0x`/`0X`-prefixed
//! fixed-width hexadecimal string of the same digit count, rejecting non-zero bits above `Bits`.
//!
//! Every other input gets the fixed message `expected a hexadecimal string`. A string whose digit
//! count does not match `2 * ceil(Bits / 8)` gets `hexadecimal string does not match the width`,
//! a non-hexadecimal character gets `invalid digit found in string`, and non-zero bits above
//! `Bits` get `hexadecimal string sets bits above the bit width`.
//!
//! ```
//! # use serde_full as serde;
//! use karat::{B32, H256, b, h};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize, Debug, PartialEq)]
//! # #[serde(crate = "serde")]
//! struct Record {
//!   #[serde(with = "karat::serde::hex_no_prefix::required")]
//!   selector: B32,
//!   #[serde(default, with = "karat::serde::hex_no_prefix::optional")]
//!   digest: Option<H256>,
//! }
//!
//! let record = Record {
//!   selector: b!("0xa9059cbb"),
//!   digest: Some(h!("0x0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20")),
//! };
//! let json = serde_json::to_string(&record).unwrap();
//! assert!(json.starts_with(r#"{"selector":"a9059cbb","digest":"010203"#));
//! assert_eq!(serde_json::from_str::<Record>(&json).unwrap(), record);
//!
//! // Prefixed input is also accepted when deserializing.
//! let prefixed = r#"{"selector":"0xA9059CBB","digest":null}"#;
//! let parsed: Record = serde_json::from_str(prefixed).unwrap();
//! assert_eq!(parsed, Record { selector: b!("0xa9059cbb"), digest: None });
//! ```

use super::HexNoPrefixCore;

/// The types that [`hex_no_prefix`](self) writes and reads: [`FixedBytes`](crate::FixedBytes),
/// [`FixedHash`](crate::FixedHash), and [`FixedBits`](crate::FixedBits) at every width and in
/// every storage.
///
/// This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`karat::serde::hex_no_prefix` takes `FixedBytes`, `FixedHash`, or `FixedBits`",
  note = "an `Option` field takes `karat::serde::hex_no_prefix::optional`"
)]
pub trait HexNoPrefix: HexNoPrefixCore {}

/// The leaf for a required field, `#[serde(with = "karat::serde::hex_no_prefix::required")]`.
pub mod required {
  use serde_core::{Deserializer, Serializer};

  use super::HexNoPrefix;
  use crate::layout::Token;

  /// Writes `value` as `2 * BYTES` lowercase hexadecimal digits without a `0x` prefix, a string
  /// in every format.
  #[inline]
  pub fn serialize<T, S>(value: &T, serializer: S) -> Result<S::Ok, S::Error>
  where
    T: HexNoPrefix,
    S: Serializer,
  {
    T::write(value, serializer, Token::new())
  }

  /// Reads a value from bare `2 * BYTES` hexadecimal digits or `0x`/`0X`-prefixed hexadecimal
  /// digits of either case, rejecting non-zero bits above `Bits`. Every input but a string gets
  /// the fixed message `expected a hexadecimal string`.
  #[inline]
  pub fn deserialize<'de, T, D>(deserializer: D) -> Result<T, D::Error>
  where
    T: HexNoPrefix,
    D: Deserializer<'de>,
  {
    T::read(deserializer, Token::new())
  }
}

/// The leaf for an `Option` field,
/// `#[serde(default, with = "karat::serde::hex_no_prefix::optional")]`, where `default` reads a
/// missing field as `None`.
pub mod optional {
  use serde_core::{Deserializer, Serializer};

  use super::HexNoPrefix;
  use crate::layout::Token;

  /// Writes `None` as the format writes a none (`null` in JSON), and `Some` as `2 * BYTES`
  /// lowercase hexadecimal digits without a `0x` prefix, a string in every format.
  #[inline]
  pub fn serialize<T, S>(value: &Option<T>, serializer: S) -> Result<S::Ok, S::Error>
  where
    T: HexNoPrefix,
    S: Serializer,
  {
    T::write_option(value, serializer, Token::new())
  }

  /// Reads `None` from a none and from a unit (which serde's buffer gives for `null`), and `Some`
  /// of a value read as [`required`](super::required) reads it. Every other input gets the fixed
  /// message `expected a hexadecimal string`.
  #[inline]
  pub fn deserialize<'de, T, D>(deserializer: D) -> Result<Option<T>, D::Error>
  where
    T: HexNoPrefix,
    D: Deserializer<'de>,
  {
    T::read_option(deserializer, Token::new())
  }
}
