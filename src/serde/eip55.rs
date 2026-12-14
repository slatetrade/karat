//! Writes and reads a 160-bit Ethereum address ([`FixedHash<U160, R>`](crate::FixedHash)) as an
//! EIP-55 mixed-case checksummed string.
//!
//! A value is written as a 42-byte `"0x..."` EIP-55 mixed-case string via a stack-allocated
//! [`Eip55Address`](crate::Eip55Address) in every format (human-readable and binary alike, with no
//! `is_human_readable()` branching and zero heap allocation). It is read with `deserialize_str`
//! via [`FixedHash::from_eip55_str_lenient`](crate::FixedHash::from_eip55_str_lenient): accepting
//! `"0x"` or `"0X"` followed by 40 hexadecimal digits that are all-lowercase, all-uppercase, or
//! valid EIP-55 mixed-case, while rejecting invalid mixed-case checksums. To require exact EIP-55
//! capitalization on every input, use [`eip55_strict`](super::eip55_strict).
//!
//! Every non-string input gets the fixed message `expected an EIP-55 address string`, and an
//! invalid string reports its [`ParseEip55Error`](crate::ParseEip55Error) message without naming
//! the input.
//!
//! ```
//! # use serde_full as serde;
//! use karat::{H160, h};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize, Debug, PartialEq)]
//! # #[serde(crate = "serde")]
//! struct Transfer {
//!   #[serde(with = "karat::serde::eip55::required")]
//!   from: H160,
//!   #[serde(default, with = "karat::serde::eip55::optional")]
//!   to: Option<H160>,
//! }
//!
//! let transfer = Transfer {
//!   from: h!("0xd8da6bf26964af9d7eed9e03e53415d37aa96045"),
//!   to: Some(h!("0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed")),
//! };
//! let json = serde_json::to_string(&transfer).unwrap();
//! assert_eq!(
//!   json,
//!   concat!(
//!     r#"{"from":"0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045","#,
//!     r#""to":"0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed"}"#
//!   )
//! );
//! assert_eq!(serde_json::from_str::<Transfer>(&json).unwrap(), transfer);
//!
//! // All-lowercase and all-uppercase addresses are accepted on deserialization.
//! let lower = r#"{"from":"0xd8da6bf26964af9d7eed9e03e53415d37aa96045","to":null}"#;
//! let parsed: Transfer = serde_json::from_str(lower).unwrap();
//! assert_eq!(parsed, Transfer { from: transfer.from, to: None });
//! ```

use super::Eip55Core;

/// The types that [`eip55`](self) writes and reads: [`FixedHash<U160, R>`](crate::FixedHash)
/// ([`H160`](crate::H160) / [`web3::Address`](crate::web3::Address)) in every storage.
///
/// This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`karat::serde::eip55` takes `FixedHash<U160, R>` (`H160` / `web3::Address`)",
  note = "an `Option` field takes `karat::serde::eip55::optional`"
)]
pub trait Eip55: Eip55Core {}

/// The leaf for a required field, `#[serde(with = "karat::serde::eip55::required")]`.
pub mod required {
  use serde_core::{Deserializer, Serializer};

  use super::Eip55;
  use crate::layout::Token;

  /// Writes `value` as its EIP-55 mixed-case `"0x..."` string in every format.
  #[inline]
  pub fn serialize<T, S>(value: &T, serializer: S) -> Result<S::Ok, S::Error>
  where
    T: Eip55,
    S: Serializer,
  {
    T::write(value, serializer, Token::new())
  }

  /// Reads a value from an `"0x"`/`"0X"`-prefixed 40-hex-digit address string, validating the
  /// EIP-55 checksum when mixed-case while accepting all-lowercase and all-uppercase inputs. Every
  /// input but a string gets the fixed message `expected an EIP-55 address string`.
  #[inline]
  pub fn deserialize<'de, T, D>(deserializer: D) -> Result<T, D::Error>
  where
    T: Eip55,
    D: Deserializer<'de>,
  {
    T::read(deserializer, Token::new())
  }
}

/// The leaf for an `Option` field, `#[serde(default, with = "karat::serde::eip55::optional")]`,
/// where `default` reads a missing field as `None`.
pub mod optional {
  use serde_core::{Deserializer, Serializer};

  use super::Eip55;
  use crate::layout::Token;

  /// Writes `None` as the format writes a none (`null` in JSON), and `Some` as its EIP-55
  /// mixed-case `"0x..."` string in every format.
  #[inline]
  pub fn serialize<T, S>(value: &Option<T>, serializer: S) -> Result<S::Ok, S::Error>
  where
    T: Eip55,
    S: Serializer,
  {
    T::write_option(value, serializer, Token::new())
  }

  /// Reads `None` from a none and from a unit (which serde's buffer gives for `null`), and `Some`
  /// of a value read as [`required`](super::required) reads it. Every other input gets the fixed
  /// message `expected an EIP-55 address string`.
  #[inline]
  pub fn deserialize<'de, T, D>(deserializer: D) -> Result<Option<T>, D::Error>
  where
    T: Eip55,
    D: Deserializer<'de>,
  {
    T::read_option(deserializer, Token::new())
  }
}
