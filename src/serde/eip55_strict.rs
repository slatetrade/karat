//! Writes and reads a 160-bit Ethereum address ([`FixedHash<U160, R>`](crate::FixedHash)) as a
//! strictly validated EIP-55 mixed-case checksummed string.
//!
//! A value is written as a 42-byte `"0x..."` EIP-55 mixed-case string via a stack-allocated
//! [`Eip55Address`](crate::Eip55Address) in every format (human-readable and binary alike, with no
//! `is_human_readable()` branching and zero heap allocation). It is read with `deserialize_str`
//! via [`FixedHash::from_eip55_str`](crate::FixedHash::from_eip55_str), requiring a lowercase
//! `"0x"` prefix and exact EIP-55 capitalization on every input. To accept unchecksummed
//! all-lowercase or all-uppercase inputs as well, use [`eip55`](super::eip55).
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
//! struct Vault {
//!   #[serde(with = "karat::serde::eip55_strict::required")]
//!   owner: H160,
//!   #[serde(default, with = "karat::serde::eip55_strict::optional")]
//!   guardian: Option<H160>,
//! }
//!
//! let vault = Vault {
//!   owner: h!("0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed"),
//!   guardian: None,
//! };
//! let json = serde_json::to_string(&vault).unwrap();
//! assert_eq!(
//!   json,
//!   r#"{"owner":"0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed","guardian":null}"#
//! );
//! assert_eq!(serde_json::from_str::<Vault>(&json).unwrap(), vault);
//!
//! // Unchecksummed lowercase addresses are rejected in strict mode.
//! let lower = r#"{"owner":"0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed"}"#;
//! assert!(serde_json::from_str::<Vault>(lower).is_err());
//! ```

use super::Eip55StrictCore;

/// The types that [`eip55_strict`](self) writes and reads:
/// [`FixedHash<U160, R>`](crate::FixedHash) ([`H160`](crate::H160) /
/// [`web3::Address`](crate::web3::Address)) in every storage.
///
/// This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`karat::serde::eip55_strict` takes `FixedHash<U160, R>` (`H160` / `web3::Address`)",
  note = "an `Option` field takes `karat::serde::eip55_strict::optional`"
)]
pub trait Eip55Strict: Eip55StrictCore {}

/// The leaf for a required field, `#[serde(with = "karat::serde::eip55_strict::required")]`.
pub mod required {
  use serde_core::{Deserializer, Serializer};

  use super::Eip55Strict;
  use crate::layout::Token;

  /// Writes `value` as its EIP-55 mixed-case `"0x..."` string in every format.
  #[inline]
  pub fn serialize<T, S>(value: &T, serializer: S) -> Result<S::Ok, S::Error>
  where
    T: Eip55Strict,
    S: Serializer,
  {
    T::write(value, serializer, Token::new())
  }

  /// Reads a value from a strictly checksummed `"0x..."` EIP-55 address string. Every input but a
  /// string gets the fixed message `expected an EIP-55 address string`.
  #[inline]
  pub fn deserialize<'de, T, D>(deserializer: D) -> Result<T, D::Error>
  where
    T: Eip55Strict,
    D: Deserializer<'de>,
  {
    T::read(deserializer, Token::new())
  }
}

/// The leaf for an `Option` field,
/// `#[serde(default, with = "karat::serde::eip55_strict::optional")]`, where `default` reads a
/// missing field as `None`.
pub mod optional {
  use serde_core::{Deserializer, Serializer};

  use super::Eip55Strict;
  use crate::layout::Token;

  /// Writes `None` as the format writes a none (`null` in JSON), and `Some` as its EIP-55
  /// mixed-case `"0x..."` string in every format.
  #[inline]
  pub fn serialize<T, S>(value: &Option<T>, serializer: S) -> Result<S::Ok, S::Error>
  where
    T: Eip55Strict,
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
    T: Eip55Strict,
    D: Deserializer<'de>,
  {
    T::read_option(deserializer, Token::new())
  }
}
