//! Writes and reads [`FixedBytes`](crate::FixedBytes) and [`FixedHash`](crate::FixedHash) as
//! Base58 text (Bitcoin/Solana alphabet, preserving leading `0x00` bytes as leading `'1'`s). The
//! text is plain Base58, without the version and the checksum of Base58Check, which the addresses
//! of Bitcoin and Tron have.
//!
//! A value is written as a Base58 string in every format (human-readable and binary alike, with no
//! `is_human_readable()` branching), directly from the stack via `serialize_str` with zero heap
//! allocation at every width. Zero-bit values write `""`. The buffers take twice the bytes of the
//! storage for the text, and over words once more for the bytes of the value, also for a heap
//! storage.
//!
//! Values are read with `deserialize_str` via
//! [`FixedBytes::from_base58_str`](crate::FixedBytes::from_base58_str) /
//! [`FixedHash::from_base58_str`](crate::FixedHash::from_base58_str), requiring exact `BYTES`
//! decoded bytes and zero unused bits above `Bits`. Every non-string input gets the fixed message
//! `expected a Base58 string`, and an invalid string reports its
//! [`ParseBase58Error`](crate::ParseBase58Error) message without naming the input.
//!
//! ```
//! # use serde_full as serde;
//! use karat::{
//!   h,
//!   web3::{Pubkey, Signature},
//! };
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize, Debug, PartialEq)]
//! # #[serde(crate = "serde")]
//! struct SolanaTx {
//!   #[serde(with = "karat::serde::base58::required")]
//!   program_id: Pubkey,
//!   #[serde(default, with = "karat::serde::base58::optional")]
//!   signature: Option<Signature>,
//! }
//!
//! let tx = SolanaTx {
//!   program_id: h!("0x06ddf6e1d765a193d9cbe146ceeb79ac1cb485ed5f5b37913a8cf5857eff00a9"),
//!   signature: None,
//! };
//! let json = serde_json::to_string(&tx).unwrap();
//! assert_eq!(
//!   json,
//!   r#"{"program_id":"TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA","signature":null}"#
//! );
//! assert_eq!(serde_json::from_str::<SolanaTx>(&json).unwrap(), tx);
//! ```

use super::Base58Core;

/// The types that [`base58`](self) writes and reads: [`FixedBytes`](crate::FixedBytes) and
/// [`FixedHash`](crate::FixedHash) at every width and in every storage.
///
/// This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`karat::serde::base58` takes `FixedBytes` or `FixedHash`",
  note = "an `Option` field takes `karat::serde::base58::optional`"
)]
pub trait Base58: Base58Core {}

/// The leaf for a required field, `#[serde(with = "karat::serde::base58::required")]`.
pub mod required {
  use serde_core::{Deserializer, Serializer};

  use super::Base58;
  use crate::layout::Token;

  /// Writes `value` as its Base58 string in every format.
  #[inline]
  pub fn serialize<T, S>(value: &T, serializer: S) -> Result<S::Ok, S::Error>
  where
    T: Base58,
    S: Serializer,
  {
    T::write(value, serializer, Token::new())
  }

  /// Reads a value from a Base58 string decoding to exact `BYTES` big-endian bytes with unused
  /// high bits equal to zero. Every input but a string gets the fixed message
  /// `expected a Base58 string`.
  #[inline]
  pub fn deserialize<'de, T, D>(deserializer: D) -> Result<T, D::Error>
  where
    T: Base58,
    D: Deserializer<'de>,
  {
    T::read(deserializer, Token::new())
  }
}

/// The leaf for an `Option` field, `#[serde(default, with = "karat::serde::base58::optional")]`,
/// where `default` reads a missing field as `None`.
pub mod optional {
  use serde_core::{Deserializer, Serializer};

  use super::Base58;
  use crate::layout::Token;

  /// Writes `None` as the format writes a none (`null` in JSON), and `Some` as its Base58 string
  /// in every format.
  #[inline]
  pub fn serialize<T, S>(value: &Option<T>, serializer: S) -> Result<S::Ok, S::Error>
  where
    T: Base58,
    S: Serializer,
  {
    T::write_option(value, serializer, Token::new())
  }

  /// Reads `None` from a none and from a unit (which serde's buffer gives for `null`), and `Some`
  /// of a value read as [`required`](super::required) reads it. Every other input gets the fixed
  /// message `expected a Base58 string`.
  #[inline]
  pub fn deserialize<'de, T, D>(deserializer: D) -> Result<Option<T>, D::Error>
  where
    T: Base58,
    D: Deserializer<'de>,
  {
    T::read_option(deserializer, Token::new())
  }
}
