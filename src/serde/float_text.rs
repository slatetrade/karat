//! Writes a float as its shortest text, the text of `Debug`, as a string in every data format,
//! and reads it from a string alone.
//!
//! Every number, both zeros and both infinities read back as they were. A NaN writes `"NaN"`,
//! without its sign or payload, and reads back as the default NaN of the format, and an
//! unsupported [`X87`](crate::X87) encoding writes `"NaN"` too. Because JSON has neither infinity
//! nor NaN, the default of a float of 16 bits or fewer writes `null` for them, as `f32` and `f64`
//! do; this module writes their names so JSON keeps them.
//!
//! Reading asks every data format for a string (`deserialize_str`) and parses it in the syntax of
//! `parse`, rounded once, ties to even. A text whose rounded number is beyond the finite range is
//! an error — for `f32` and `f64` too, whose own `parse` gives an infinity — and `inf` and `NaN`
//! are an error for a format that does not have them. A number is refused, an integer as well as a
//! fraction, because a number arrives as an `f64`, which holds fewer digits than wide formats and
//! can round twice before karat sees it.
//!
//! Every input that is not a string gets the fixed message
//! `expected a floating-point number as a string, such as "0.1":
//! a number can lose digits on the way`.
//! A string that is refused gets the text of its [`ParseFloatError`](crate::ParseFloatError). No
//! error that karat builds names the input.
//!
//! ```
//! # use serde_full as serde;
//! use karat::aliases::f16;
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize)]
//! # #[serde(crate = "serde")]
//! struct Sample {
//!   #[serde(with = "karat::serde::float_text::required")]
//!   weight: f16,
//!   // `default` reads a missing field as `None`.
//!   #[serde(default, with = "karat::serde::float_text::optional")]
//!   error: Option<f64>,
//! }
//!
//! let sample = Sample {
//!   weight: f16::from_f64(0.1),
//!   error: Some(f64::NAN),
//! };
//! let json = serde_json::to_string(&sample).unwrap();
//! assert_eq!(json, r#"{"weight":"0.1","error":"NaN"}"#);
//! let sample = serde_json::from_str::<Sample>(&json).unwrap();
//! assert_eq!(sample.weight.to_bits(), 0x2e66);
//! assert!(sample.error.unwrap().is_nan());
//!
//! // A text beyond the range is an error, for a native float too.
//! assert!(serde_json::from_str::<Sample>(r#"{"weight":"1","error":"1e400"}"#).is_err());
//!
//! // A number is rejected, with a message that names nothing of it.
//! let error = serde_json::from_str::<Sample>(r#"{"weight":0.1}"#).err().unwrap();
//! assert!(error.to_string().starts_with("expected a floating-point number as a string"));
//! ```

use super::FloatTextCore;

/// The floats that [`float_text`](self) writes and reads: every [`Float`](crate::Float) in every
/// storage, `f32` and `f64`.
///
/// This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`karat::serde::float_text` takes a float",
  note = "it takes every `Float`, `f32` and `f64`",
  note = "an `Option` field takes `karat::serde::float_text::optional`"
)]
pub trait FloatText: FloatTextCore {}

/// The leaf for a field of a float, `#[serde(with = "karat::serde::float_text::required")]`.
pub mod required {
  use serde_core::{Deserializer, Serializer};

  use super::FloatText;
  use crate::layout::Token;

  /// Writes `value` as its shortest text, the text of `Debug`, a string in every data format.
  #[inline]
  pub fn serialize<T, S>(value: &T, serializer: S) -> Result<S::Ok, S::Error>
  where
    T: FloatText,
    S: Serializer,
  {
    T::write(value, serializer, Token::new())
  }

  /// Reads a float from a string in the syntax of `parse`, rounded once, ties to even, rejecting
  /// any number whose rounded value is beyond the finite range. Every non-string input gets the
  /// fixed message asking for a string.
  #[inline]
  pub fn deserialize<'de, T, D>(deserializer: D) -> Result<T, D::Error>
  where
    T: FloatText,
    D: Deserializer<'de>,
  {
    T::read(deserializer, Token::new())
  }
}

/// The leaf for an `Option` field of a float,
/// `#[serde(default, with = "karat::serde::float_text::optional")]`, where `default` reads a
/// missing field as `None`.
pub mod optional {
  use serde_core::{Deserializer, Serializer};

  use super::FloatText;
  use crate::layout::Token;

  /// Writes `None` as the data format writes a none, `null` in JSON, and `Some` as the shortest
  /// text of its value, a string in every data format.
  #[inline]
  pub fn serialize<T, S>(value: &Option<T>, serializer: S) -> Result<S::Ok, S::Error>
  where
    T: FloatText,
    S: Serializer,
  {
    T::write_option(value, serializer, Token::new())
  }

  /// Reads `None` from a none and from a unit, which serde's buffer gives for `null`, and `Some` of
  /// a value read as [`required`](super::required) reads it. Every other input gets the fixed
  /// message asking for a string.
  #[inline]
  pub fn deserialize<'de, T, D>(deserializer: D) -> Result<Option<T>, D::Error>
  where
    T: FloatText,
    D: Deserializer<'de>,
  {
    T::read_option(deserializer, Token::new())
  }
}
