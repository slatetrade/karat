//! Writes a float as the unsigned integer of its bits, in the form that [`typed`](super::typed)
//! writes an integer of the width of its format, and reads that integer alone.
//!
//! The integer class is determined by the width of the format, never by the storage: `u8` for the
//! formats of 8 bits or fewer, `u16` for [`f16`](crate::aliases::f16) and [`bf16`](crate::bf16),
//! `u32` for `f32`, `u64` for `f64`, and `u128` for [`f80`](crate::f80) and
//! [`f128`](crate::aliases::f128). Every encoding reads back as it is — signaling NaNs, NaN signs
//! and payloads, x87 pseudo-denormals, and unsupported [`X87`](crate::X87) encodings included.
//!
//! Reading asks every data format for that integer type and checks that no bit above the format's
//! width is set. Bits above the width get the text of std's
//! [`TryFromIntError`](core::num::TryFromIntError); any input that is not an integer — including a
//! float or a string — gets the fixed message `expected an integer`. No error that karat builds
//! names the input.
//!
//! [`f80`](crate::f80) and [`f128`](crate::aliases::f128) write a `u128`, which carries the limits
//! of a `u128` field (see [`typed`](super::typed)): serde's buffer for untagged enums and flattened
//! structs does not hold a `u128`, and a JSON number above 2^53 loses precision in a reader whose
//! numbers are 64-bit floats, such as JavaScript.
//!
//! ```
//! # use serde_full as serde;
//! use karat::{bf16, f80};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize)]
//! # #[serde(crate = "serde")]
//! struct Weights {
//!   #[serde(with = "karat::serde::float_bits::required")]
//!   scale: bf16,
//!   #[serde(with = "karat::serde::float_bits::required")]
//!   total: f80,
//! }
//!
//! // A NaN with a payload, and one.
//! let weights = Weights {
//!   scale: bf16::from_bits(0xffa1),
//!   total: f80::ONE,
//! };
//! let json = serde_json::to_string(&weights).unwrap();
//! assert_eq!(json, r#"{"scale":65441,"total":302222231531620438900736}"#);
//! let weights = serde_json::from_str::<Weights>(&json).unwrap();
//! assert_eq!(weights.scale.to_bits(), 0xffa1);
//! ```

use super::FloatBitsCore;

/// The floats that [`float_bits`](self) writes and reads: every [`Float`](crate::Float) in every
/// storage, `f32` and `f64`.
///
/// This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`karat::serde::float_bits` takes a float",
  note = "it takes every `Float`, `f32` and `f64`",
  note = "an `Option` field takes `karat::serde::float_bits::optional`"
)]
pub trait FloatBits: FloatBitsCore {}

/// The leaf for a field of a float, `#[serde(with = "karat::serde::float_bits::required")]`.
pub mod required {
  use serde_core::{Deserializer, Serializer};

  use super::FloatBits;
  use crate::layout::Token;

  /// Writes `value` as the unsigned integer of its bits, in the class of the width of its format.
  #[inline]
  pub fn serialize<T, S>(value: &T, serializer: S) -> Result<S::Ok, S::Error>
  where
    T: FloatBits,
    S: Serializer,
  {
    T::write(value, serializer, Token::new())
  }

  /// Reads the bits of a float as the unsigned integer of the class of its width, checked against
  /// the width. Every non-integer input gets the fixed message `expected an integer`.
  #[inline]
  pub fn deserialize<'de, T, D>(deserializer: D) -> Result<T, D::Error>
  where
    T: FloatBits,
    D: Deserializer<'de>,
  {
    T::read(deserializer, Token::new())
  }
}

/// The leaf for an `Option` field of a float,
/// `#[serde(default, with = "karat::serde::float_bits::optional")]`, where `default` reads a
/// missing field as `None`.
pub mod optional {
  use serde_core::{Deserializer, Serializer};

  use super::FloatBits;
  use crate::layout::Token;

  /// Writes `None` as the data format writes a none, `null` in JSON, and `Some` as the unsigned
  /// integer of its bits, in the class of the width of its format.
  #[inline]
  pub fn serialize<T, S>(value: &Option<T>, serializer: S) -> Result<S::Ok, S::Error>
  where
    T: FloatBits,
    S: Serializer,
  {
    T::write_option(value, serializer, Token::new())
  }

  /// Reads `None` from a none and from a unit, which serde's buffer gives for `null`, and `Some` of
  /// a value read as [`required`](super::required) reads it. Every other input gets the fixed
  /// message `expected an integer`.
  #[inline]
  pub fn deserialize<'de, T, D>(deserializer: D) -> Result<Option<T>, D::Error>
  where
    T: FloatBits,
    D: Deserializer<'de>,
  {
    T::read_option(deserializer, Token::new())
  }
}
