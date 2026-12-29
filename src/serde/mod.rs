//! `serde` support: the forms in which the types of this crate are written and read, and helper
//! modules that write and read an integer or a float in another form, for
//! `#[serde(with = "...")]`.
//!
//! The impls are written against `serde_core`, whose traits `serde` re-exports. The feature turns
//! on no feature of any other crate. Integer text follows the usual
//! [working-space limits](crate#working-space). For `be_bytes`, `le_bytes` and the byte form
//! of `ruint`, serialization and sequence input use a buffer of the width, at most 1024 bytes.
//! With `std` or `alloc`, a heap storage or `small-stack` may place it on the heap above
//! `WORK_STACK`. A borrowed byte string needs no temporary buffer.
//!
//! # The forms of the types
//!
//! A decimal is written as a string, the text that `Display` writes, and read from a string in the
//! syntax of [`parse`](Decimal::parse), in every format, human-readable or binary. Reading rejects
//! a number, so a decimal never passes through a binary floating-point value, and the coefficient
//! is never written alone, as read back into a type with another number of fraction digits it
//! would be off by a power of ten. A [`Scaled`] is written as its text with its scale and read with
//! the scale of the text, in the same way, and a [`DynamicDecimal`](crate::DynamicDecimal) is
//! likewise written through `collect_str` as its exact `Display` string and read from a string in
//! every format, preserving both coefficient and scale under its default parser limits. A
//! [`RoundingMode`] is written as its lowercase name, read from a name of any case. A decimal, and
//! a `Scaled` whose scale is at most the fraction digits of its decimal, is written through a
//! buffer on the stack of the length of its storage, and a `Scaled` with a larger scale through
//! `collect_str`.
//!
//! An integer, a [`Uint`](crate::Uint) or an [`Int`](crate::Int), is written in a form that depends
//! only on its width, its sign and its value, in every format and every storage: up to 128 bits as
//! a number, through the method of the smallest native integer of its sign that holds the width,
//! and above 128 bits as its decimal text. In a human-readable format, a value of up to 64 or of
//! more than 128 bits reads from any integer that the format gives and from a decimal string, and
//! one of 65 to 128 bits from a 128-bit integer, as `u128` reads; in other formats each class reads
//! through its own method. A [`NonZeroUint`](crate::NonZeroUint) or a
//! [`NonZeroInt`](crate::NonZeroInt) is written and read as its integer, and zero does not read;
//! [`Wrapping<T>`](crate::Wrapping) and [`Saturating<T>`](crate::Saturating) serialize and
//! deserialize transparently as `T`, while the helper modules below take the integer itself; and
//! [`FixedBits`](crate::FixedBits) is written and read as its fixed-width `0x` hexadecimal text in
//! every format (human-readable and binary alike), with [`fixed_hex`], [`be_bytes`], [`le_bytes`],
//! [`raw_bytes`], and [`hex_no_prefix`] also accepting it; and [`FixedBytes`](crate::FixedBytes)
//! and [`FixedHash`](crate::FixedHash) likewise serialize and deserialize deterministically as
//! fixed-width `0x` lowercase hexadecimal strings in every format (via an inline stack buffer up
//! to 520 bits and `collect_str` above), with [`fixed_hex`], [`raw_bytes`], and [`hex_no_prefix`]
//! also accepting them.
//! The table of the classes and the details are in [`serde`](crate::Uint#serde).
//!
//! A [`Float`](crate::Float) is written in a form that depends only on its format.
//! [`f80`](crate::f80) and [`f128`](crate::aliases::f128) are written as their shortest text and
//! read from a string, in every data format, as a decimal is. The other formats, whose values an
//! `f32` holds, are written as that `f32`; in a human-readable data format they read from any
//! number, rounded to the nearest value, ties to even, and from a string, and in another from an
//! `f32`. A number whose rounded value is beyond the finite range of the format is an error, and
//! so is an infinity or a NaN that the format does not have. The details are in
//! [`serde`](crate::Float#serde).
//!
//! The text of [`FixedBits`](crate::FixedBits), of an integer above 128 bits, and of a `Scaled`
//! whose scale is above the fraction digits of its decimal, is written through `collect_str`,
//! which streams the text to the format. A format that keeps serde's default `collect_str`,
//! such as bincode, ciborium,
//! rmp-serde or toml, collects the text in a `String` of its own.
//!
//! # Errors
//!
//! No error that karat builds names the rejected input. An input of the wrong kind gets the fixed
//! message of its path, such as `expected an integer` for the default of an integer, and so does an
//! error that the format builds from karat's description of the expected input. An input of the
//! right kind that karat rejects gets the text of std's error of its path: the text of
//! [`TryFromIntError`](core::num::TryFromIntError) for a number outside the range of an integer,
//! that of [`ParseIntError`](core::num::ParseIntError) for a string that does not parse as one,
//! the [`ParseError`] of a decimal, the [`DynamicDecimalError`](crate::DynamicDecimalError) of a
//! [`DynamicDecimal`](crate::DynamicDecimal), and for a float the text of
//! [`FromFloatError`](crate::FromFloatError) for a number and that of
//! [`ParseFloatError`](crate::ParseFloatError) for a string. A string that does not read as a
//! [`FixedBytes`](crate::FixedBytes) or a [`FixedHash`](crate::FixedHash), and in [`hex_no_prefix`]
//! as a [`FixedBits`](crate::FixedBits), gets the text of
//! [`ParseBytesError`](crate::ParseBytesError), such as
//! `hexadecimal string does not match the width` or
//! `hexadecimal string sets bits above the bit width`. The default of `FixedBits`, and
//! [`fixed_hex`] of every other type, say `expected n hexadecimal digits` and give std's text
//! instead. An error that a format builds without karat's description of the expected input passes
//! through as the format wrote it and may name the input: ciborium's type errors, toml's line of
//! the value, and serde's buffer of untagged enums and flattened structs when it meets a 128-bit
//! integer. So does every other error of the format, such as the end of the input, an I/O error or
//! a missing field, with its category.
//!
//! # Where the defaults of the integers fall short
//!
//! - A field of 65 to 128 bits fails in an untagged enum, an internally tagged enum or a flattened
//!   struct, as a `u128` field does: serde buffers the content of such a container, and its buffer
//!   holds no 128-bit integer. For the same reason, `serde_json::to_value` of such a value outside
//!   the 64-bit range fails. [`decimal`] writes a string, which reads there.
//! - A quoted value of 65 to 128 bits does not read from JSON, as for `u128`: serde_json reads
//!   digits alone when it is asked for a 128-bit integer. [`decimal`] reads it.
//! - A type above 128 bits reads a JSON number outside the 64-bit range only in a build whose
//!   serde_json has `arbitrary_precision`. Even then, `serde_json::Value` does not hand over a
//!   number outside the 128-bit range that a 64-bit float prints with the same digits, such as 1
//!   followed by 39 zeros. Quote such a value, or use [`decimal`]. With the feature, serde_json
//!   hands such a number over as a map of one entry, whose key is a token private to serde_json;
//!   karat reads a map of that one entry as the integer that its value writes, in every format and
//!   every build, and rejects it if serde_json changes the token.
//! - A JSON number above 2^53 loses its exact value in a reader whose numbers are 64-bit floats,
//!   such as JavaScript. [`decimal`] writes a string.
//! - A format that infers the type of a value from its text, as csv does, gives a value outside the
//!   128-bit range as a float, so the default of a type above 128 bits does not read such a value
//!   back from it: the text of `u256::MAX` does not read back from csv. [`decimal`] asks for a
//!   string and reads every value, and so does [`typed`] above 128 bits, in the form of the
//!   defaults.
//! - In a human-readable format the defaults need `deserialize_any`: a format without it, such as
//!   serde-json-core, reads no value of 0 to 64 bits or of more than 128 bits, and none of 65 to
//!   128 bits, as for `u128`. [`typed`] asks such a format for the type of the value, and so
//!   reads every value there but one of 65 to 128 bits.
//! - ciborium's `from_reader` reads a string or a byte string through a buffer of 4096 bytes and
//!   rejects a longer one: the decimal text of an integer above 4096 digits, a `0x` hexadecimal
//!   text above 16376 bits, and [`raw_bytes`] above 32768 bits. `from_reader_with_buffer` reads
//!   them with a larger buffer.
//! - serde_test's bare deserializer panics when it is asked whether it is human-readable, so a test
//!   wraps a value of 0 to 64 or of more than 128 bits with `readable()` or `compact()`.
//! - A karat integer takes a decimal string, so in an untagged enum of an integer and a string, the
//!   JSON string `"5"` selects the integer, where a native integer leaves it to the string.
//!
//! # Where the defaults of the floats fall short
//!
//! - JSON has neither infinity nor NaN: serde_json writes `null` for one of a format of 16 bits or
//!   fewer, which does not read back, and reads as `None` into an `Option` field. [`float_text`]
//!   writes its name.
//! - A JSON number reaches karat as an `f64`, which serde_json has rounded, so it can read as the
//!   neighbor of the value nearest to its text, and close to the end of the range be an error where
//!   its string is not, or the other way round. A string is rounded once.
//! - [`f80`](crate::f80) and [`f128`](crate::aliases::f128) read from a string alone, `"1"` and not
//!   `1`: a number arrives as an `f64`, which holds fewer digits than they do.
//! - A NaN keeps its sign and its payload only in a data format that keeps the bits of an `f32`,
//!   and a signaling NaN becomes quiet. [`float_bits`] keeps every encoding.
//! - In a human-readable data format, the formats of 16 bits or fewer need `deserialize_any`: one
//!   without it, such as serde-json-core, does not read them. It reads both helpers, but for the
//!   `float_bits` of 80 and 128 bits, as for `u128`.
//! - A float of 16 bits or fewer takes a string, so in an untagged enum of a float and a string,
//!   the JSON string `"5"` selects the float, where a native float leaves it to the string.
//!
//! # Helpers
//!
//! A helper is a module with two leaves, `required` for a field of an integer or a float and
//! `optional` for an `Option` of it, which a field names in `#[serde(with = "...")]`. Each takes
//! karat's integers and the native integers, or karat's floats and the native floats, through a
//! sealed trait, and each but `ruint`, whose form is ruint's, writes the same form in every
//! format:
//!
//! - [`decimal`]: the decimal text, as a string, at every width. Its trait
//!   [`DecimalString`](decimal::DecimalString) takes `Uint`, `Int`, `NonZeroUint` and `NonZeroInt`,
//!   the native integers from `u8` to `u128` and from `i8` to `i128`, and their `NonZero`.
//! - [`quantity`]: Ethereum's JSON-RPC QUANTITY, a string of `0x` and the lowercase hexadecimal
//!   digits without leading zeros, read as go-ethereum's `hexutil` decodes a number. Its trait
//!   [`Quantity`](quantity::Quantity) takes `Uint`, `NonZeroUint`, the native integers from `u8` to
//!   `u128`, and their `NonZero`.
//! - [`fixed_hex`]: `0x` and two lowercase hexadecimal digits for each byte of the width, the
//!   pattern of the `Bits` bits of a negative `Int` and the default form of
//!   [`FixedBits`](crate::FixedBits), [`FixedBytes`](crate::FixedBytes), and
//!   [`FixedHash`](crate::FixedHash). Its trait [`FixedHex`](fixed_hex::FixedHex) takes `Uint`,
//!   `Int`, `NonZeroUint`, `NonZeroInt`, `FixedBits`, `FixedBytes`, `FixedHash`, the native
//!   integers from `u8` to `u128` and from `i8` to `i128`, and their `NonZero`.
//! - [`raw_bytes`]: canonical big-endian wire bytes via `serialize_bytes` / `deserialize_bytes`
//!   (accepting byte slices/buffers and byte sequences such as JSON `[u8, ...]` arrays) at every
//!   width and in every storage. Its trait [`RawBytes`](raw_bytes::RawBytes) takes `FixedBytes`,
//!   `FixedHash`, and `FixedBits`.
//! - [`hex_no_prefix`]: `2 * BYTES` lowercase hexadecimal digits without a `0x` prefix, reading
//!   either bare hex digits or `0x`/`0X`-prefixed hex digits. Its trait
//!   [`HexNoPrefix`](hex_no_prefix::HexNoPrefix) takes `FixedBytes`, `FixedHash`, and `FixedBits`.
//! - `eip55` (requires the `eip55` feature): EIP-55 mixed-case checksummed `"0x..."` Ethereum
//!   addresses, accepting all-lowercase, all-uppercase, or valid mixed-case on read while
//!   rejecting bad mixed-case checksums. Its trait `eip55::Eip55` takes `FixedHash<U160, R>`.
//! - `eip55_strict` (requires the `eip55` feature): EIP-55 mixed-case checksummed `"0x..."`
//!   Ethereum addresses requiring exact EIP-55 capitalization on read. Its trait
//!   `eip55_strict::Eip55Strict` takes `FixedHash<U160, R>`.
//! - `base58` (requires the `bs58` feature): plain Base58 text (Bitcoin/Solana alphabet, preserving
//!   leading `0x00` bytes as `'1'`s, without the checksum of Base58Check), written from the stack
//!   at every width. Its trait `base58::Base58` takes `FixedBytes` and `FixedHash`.
//! - [`typed`]: the form of the defaults, read alone and by its type in every format: up to 128
//!   bits the native integer of the class of the width, and above a decimal string. Its trait
//!   [`Typed`](typed::Typed) takes `Uint`, `Int`, `NonZeroUint` and `NonZeroInt`.
//! - [`be_bytes`] and [`le_bytes`]: the bytes of the value, most or least significant first, in
//!   two's complement extended by copies of the sign for `Int`, as serde's bytes. Their traits
//!   [`BeBytes`](be_bytes::BeBytes) and [`LeBytes`](le_bytes::LeBytes) take `Uint`, `Int`,
//!   `NonZeroUint`, `NonZeroInt` and `FixedBits` of up to 8192 bits, the native integers from `u8`
//!   to `u128` and from `i8` to `i128`, and their `NonZero`.
//! - [`ruint`]: the form of ruint's `Uint`, which alloy's `U256` has: a QUANTITY in a
//!   human-readable format and the bytes of the value, most significant first, in another, read as
//!   ruint 1.21 reads it, and more. Its trait [`RuintForm`](ruint::RuintForm) takes `Uint` and
//!   `NonZeroUint` of up to 8192 bits, the native integers from `u8` to `u128`, and their
//!   `NonZero`.
//! - [`float_text`]: the shortest text of a float, as `{:?}` writes it, as a string in every data
//!   format, with `NaN`, `inf` and `-inf` by name. A text whose number is beyond the range is an
//!   error. Its trait [`FloatText`](float_text::FloatText) takes every
//!   [`Float`](crate::Float), `f32` and `f64`.
//! - [`float_bits`]: the bits of a float as an unsigned integer, in the form that [`typed`] gives
//!   an integer of the width of its format, which keeps every encoding. Its trait
//!   [`FloatBits`](float_bits::FloatBits) takes the same floats.
//!
//! `required` on an `Option` field does not compile, with a note that names `optional`, and
//! `optional` on a field that is not an `Option` is a mismatch of types. `optional` writes `None`
//! as the format writes a none, `null` in JSON, and reads `None` from a none and from a unit, which
//! serde's buffer gives for `null`. With `#[serde(default)]`, a missing field reads as `None`;
//! without it, the field is required.
//!
//! A transaction of Ethereum's JSON-RPC, with an `Option` field:
//!
//! ```
//! # use serde_full as serde;
//! use karat::u256;
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize)]
//! # #[serde(crate = "serde")]
//! struct Transaction {
//!   #[serde(with = "karat::serde::quantity::required")]
//!   value: u256,
//!   // `default` reads a missing field as `None`; the field is always written, `null` in JSON.
//!   #[serde(default, with = "karat::serde::quantity::optional")]
//!   gas: Option<u256>,
//! }
//!
//! let transaction = Transaction { value: u256::from(255u8), gas: None };
//! let json = serde_json::to_string(&transaction).unwrap();
//! assert_eq!(json, r#"{"value":"0xff","gas":null}"#);
//! let transaction = serde_json::from_str::<Transaction>(r#"{"value":"0x5"}"#).unwrap();
//! assert_eq!((transaction.value, transaction.gas), (u256::from(5u8), None));
//! ```
//!
//! `skip_serializing_if` may be added to such a field only when every format that the type is
//! written in names its fields, as JSON, TOML and YAML do: a positional format, such as postcard,
//! bincode or MessagePack's arrays, reads the next field in the place of a skipped one.
//!
//! # `use karat::*`
//!
//! A crate that imports all of karat with `use karat::*` brings this module into scope, where its
//! name collides with the `serde` crate: `use serde::Serialize` is then ambiguous, and
//! `use ::serde::Serialize` compiles. As features unify, such a crate breaks as soon as any crate
//! of its build turns the `serde` feature of karat on. Import karat's items by name, or through
//! [`aliases`](crate::aliases).

use core::{
  cell::Cell,
  fmt::{self, Write as _},
  str::FromStr,
};

use serde_core::{
  Deserialize, Deserializer, Serialize, Serializer,
  de::{self, DeserializeSeed, EnumAccess, MapAccess, SeqAccess, Visitor},
  ser,
};

use crate::{
  Decimal, FixedDecimal, ParseError, RoundingMode, Scaled,
  layout::{InlineCore, Layout, Storage},
  width::{Array, ArrayLength, ArraySize},
};

#[cfg(feature = "bs58")]
pub(crate) use sealed::Base58Core;
pub(crate) use sealed::{
  BeBytesCore, DecimalStringCore, FixedHexCore, FloatBitsCore, FloatTextCore, HexNoPrefixCore,
  LeBytesCore, QuantityCore, RawBytesCore, RuintFormCore, TypedCore,
};
#[cfg(feature = "eip55")]
pub(crate) use sealed::{Eip55Core, Eip55StrictCore};

#[cfg(feature = "bs58")]
#[cfg_attr(docsrs, doc(cfg(all(feature = "serde", feature = "bs58"))))]
pub mod base58;
pub mod be_bytes;
pub mod decimal;
#[cfg(feature = "eip55")]
#[cfg_attr(docsrs, doc(cfg(all(feature = "serde", feature = "eip55"))))]
pub mod eip55;
#[cfg(feature = "eip55")]
#[cfg_attr(docsrs, doc(cfg(all(feature = "serde", feature = "eip55"))))]
pub mod eip55_strict;
pub mod fixed_hex;
pub mod float_bits;
pub mod float_text;
pub mod hex_no_prefix;
pub mod le_bytes;
pub mod quantity;
pub mod raw_bytes;
pub mod ruint;
#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests;
pub mod typed;

mod sealed {
  use serde_core::{Deserializer, Serializer};

  use crate::layout::Token;

  /// Declares the sealed supertrait of the trait of each helper module, written
  /// `Core: helper::Trait;`. Its methods carry the work of the leaves `required` and `optional` of
  /// the helper and take a [`Token`], which only this crate can make, so that no other crate can
  /// implement the trait of the helper or call the methods.
  macro_rules! cores {
    ($($core:ident: $helper:ident::$trait:ident;)+) => {$(
      #[doc = concat!(
        "Seals [`",
        stringify!($trait),
        "`](super::",
        stringify!($helper),
        "::",
        stringify!($trait),
        ") and carries the work of the leaves of [`",
        stringify!($helper),
        "`](super::",
        stringify!($helper),
        ")."
      )]
      pub trait $core: Sized {
        /// Writes the value in the form of the helper.
        fn write<S: Serializer>(&self, serializer: S, token: Token) -> Result<S::Ok, S::Error>;

        /// Writes `value`: `None`, or `Some` of the value in the form of the helper.
        fn write_option<S: Serializer>(
          value: &Option<Self>,
          serializer: S,
          token: Token,
        ) -> Result<S::Ok, S::Error>;

        /// Reads a value in the form of the helper.
        fn read<'de, D: Deserializer<'de>>(deserializer: D, token: Token) -> Result<Self, D::Error>;

        /// Reads `None`, or `Some` of a value in the form of the helper.
        fn read_option<'de, D: Deserializer<'de>>(
          deserializer: D,
          token: Token,
        ) -> Result<Option<Self>, D::Error>;
      }
    )+};
  }

  cores! {
    DecimalStringCore: decimal::DecimalString;
    QuantityCore: quantity::Quantity;
    FixedHexCore: fixed_hex::FixedHex;
    FloatBitsCore: float_bits::FloatBits;
    FloatTextCore: float_text::FloatText;
    HexNoPrefixCore: hex_no_prefix::HexNoPrefix;
    TypedCore: typed::Typed;
    BeBytesCore: be_bytes::BeBytes;
    LeBytesCore: le_bytes::LeBytes;
    RawBytesCore: raw_bytes::RawBytes;
    RuintFormCore: ruint::RuintForm;
  }

  #[cfg(feature = "bs58")]
  cores! {
    Base58Core: base58::Base58;
  }

  #[cfg(feature = "eip55")]
  cores! {
    Eip55Core: eip55::Eip55;
    Eip55StrictCore: eip55_strict::Eip55Strict;
  }
}

/// A fixed buffer of `N` bytes that `Display` writes into, failing once it is full.
struct Text<N: ArraySize> {
  buf: Array<u8, N>,
  len: usize,
}

impl<N: ArraySize> fmt::Write for Text<N> {
  fn write_str(&mut self, s: &str) -> fmt::Result {
    let end = match self.len.checked_add(s.len()) {
      Some(end) if end <= self.buf.len() => end,
      _ => return Err(fmt::Error),
    };
    self.buf[self.len..end].copy_from_slice(s.as_bytes());
    self.len = end;
    Ok(())
  }
}

/// Serializes the text that `value` writes with [`Display`](fmt::Display) as a string, through a
/// buffer of `N` bytes.
pub(crate) fn serialize_text<N, T, S>(value: &T, serializer: S) -> Result<S::Ok, S::Error>
where
  N: ArrayLength,
  T: fmt::Display,
  S: Serializer,
{
  let mut text = Text::<N> {
    buf: Array::default(),
    len: 0,
  };
  // `Display` fails only when the buffer is full, which no value fills; the error is reported
  // rather than unwrapped all the same.
  write!(text, "{value}").map_err(<S::Error as ser::Error>::custom)?;
  let text =
    core::str::from_utf8(&text.buf[..text.len]).map_err(<S::Error as ser::Error>::custom)?;
  serializer.serialize_str(text)
}

impl<I, F, R> Serialize for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Writes the decimal as a string, the text that [`Display`](fmt::Display) writes, in every
  /// format.
  fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: Serializer,
  {
    serialize_text::<<R::Inline as InlineCore>::TextLen, _, _>(self, serializer)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<D> Serialize for Scaled<D>
where
  D: FixedDecimal,
{
  /// Writes the value as a string, the text that [`Display`](fmt::Display) writes with the scale,
  /// in every format. A value whose scale is above the fraction digits of `D` is written through
  /// `collect_str`.
  fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: Serializer,
  {
    // A scale of at most the fraction digits of `D` gives a text with no more fraction digits than
    // a text of `D`, which the text buffer of its storage holds. A larger scale asks for up to
    // 65535 fraction digits, which `collect_str` streams with no buffer.
    if u32::from(self.scale()) <= D::FRACTION {
      serialize_text::<<<D::Repr as Storage>::Inline as InlineCore>::TextLen, _, _>(
        self, serializer,
      )
    } else {
      serializer.collect_str(self)
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<'de, D> Deserialize<'de> for Scaled<D>
where
  Self: FromStr<Err = ParseError>,
{
  /// Reads a value and the scale of its text from a string in the syntax of `parse`, in every
  /// format. Any other input, such as a number, is rejected with a fixed message that names
  /// nothing of the input; a string that does not parse reports its [`ParseError`].
  fn deserialize<De>(deserializer: De) -> Result<Self, De::Error>
  where
    De: Deserializer<'de>,
  {
    deserialize_text(deserializer)
  }
}

/// What the visitors of a reading path share with [`read`]: whether the format asked for the
/// description of the expected input, and that description.
#[derive(Clone, Copy)]
pub(crate) struct Expected<'a> {
  consulted: &'a Cell<bool>,
  description: &'static str,
}

impl Expected<'_> {
  /// Writes the description of the expected input, for `Visitor::expecting`, and records that the
  /// format asked for it.
  pub(crate) fn describe(self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.consulted.set(true);
    f.write_str(self.description)
  }

  /// The error of a wrong kind of input: the fixed message of the path, `expected` and the
  /// description, which names nothing of the input.
  pub(crate) fn reject<E: de::Error>(self) -> E {
    E::custom(format_args!("expected {}", self.description))
  }
}

/// Reads a value of type `T` through `drive`, which hands `deserializer` the visitor of a reading
/// path, whose fixed message is `expected` followed by `description`.
///
/// The visitors of the path share an [`Expected`], which records whether the format asked for the
/// description of the expected input. A format error built after that is replaced with the fixed
/// message: serde builds that way every error that names a rejected input, with `invalid_type`,
/// `invalid_value` or `invalid_length`. Every other format error, such as the end of the input, an
/// I/O error, invalid UTF-8 or a missing field, passes through unchanged, with its category. A
/// visitor rejects a wrong kind of input with the fixed message itself, and gives the error of a
/// value that it rejects, which names no input either, as `Ok(Err(..))`.
pub(crate) fn read<'de, T, R, D>(
  deserializer: D,
  description: &'static str,
  drive: impl FnOnce(D, Expected<'_>) -> Result<Result<T, R>, D::Error>,
) -> Result<T, D::Error>
where
  R: fmt::Display,
  D: Deserializer<'de>,
{
  let consulted = Cell::new(false);
  let expected = Expected {
    consulted: &consulted,
    description,
  };
  match drive(deserializer, expected) {
    Ok(Ok(value)) => Ok(value),
    // The error of a value leaves the format as a value, so that nothing the format does with the
    // errors of a visitor can make it a format error, which could be replaced.
    Ok(Err(rejected)) => Err(de::Error::custom(rejected)),
    Err(_) if consulted.get() => Err(expected.reject()),
    Err(error) => Err(error),
  }
}

/// What a decimal is read from, whose fixed message is `expected a decimal value as a string`.
const DECIMAL: &str = "a decimal value as a string";

/// Reads a decimal of type `T` from a string with its `FromStr`, which every decimal type
/// implements with `parse`, through [`read`]: every other kind of input gets the fixed message
/// `expected a decimal value as a string`, and a string that does not parse reports its
/// [`ParseError`].
pub(crate) fn deserialize_text<'de, T, D>(deserializer: D) -> Result<T, D::Error>
where
  T: FromStr<Err = ParseError>,
  D: Deserializer<'de>,
{
  read_str(deserializer, DECIMAL, str::parse)
}

/// Implements the visit methods of inputs that carry a value, written `method(input)`, as
/// rejections with the fixed message of the path, which the field `expected` of the visitor holds.
macro_rules! reject_inputs {
  ($($method:ident($input:ty)),+ $(,)?) => {$(
    fn $method<E: serde_core::de::Error>(self, _: $input) -> Result<Self::Value, E> {
      Err(self.expected.reject())
    }
  )+};
}

pub(crate) use reject_inputs;

/// Reads a string and parses it with `parse`, and rejects every other kind of input with the fixed
/// message of its path.
struct ParsedStrVisitor<'a, T, Err> {
  expected: Expected<'a>,
  parse: fn(&str) -> Result<T, Err>,
}

impl<'de, T, Err> Visitor<'de> for ParsedStrVisitor<'_, T, Err> {
  type Value = Result<T, Err>;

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

/// Reads an `Option` whose `Some` is such a string: `None` from a none and from a unit, which
/// serde's buffer gives for `null`. Every other input gets the fixed message.
struct ParsedStrOption<'a, T, Err> {
  expected: Expected<'a>,
  parse: fn(&str) -> Result<T, Err>,
}

impl<'de, T, Err> Visitor<'de> for ParsedStrOption<'_, T, Err> {
  type Value = Result<Option<T>, Err>;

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
        .deserialize_str(ParsedStrVisitor {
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

/// Reads a value from a string with `parse`, through [`read`]: every other kind of input gets the
/// fixed message `expected` and `description`, and a string that `parse` refuses its error.
pub(crate) fn read_str<'de, T, Err, D>(
  deserializer: D,
  description: &'static str,
  parse: fn(&str) -> Result<T, Err>,
) -> Result<T, D::Error>
where
  Err: fmt::Display,
  D: Deserializer<'de>,
{
  read(deserializer, description, |deserializer, expected| {
    deserializer.deserialize_str(ParsedStrVisitor { expected, parse })
  })
}

/// Reads an `Option` from a string with `parse`, through [`read`]: `None` from a none or unit,
/// `Some` from a string parsed with `parse`, and every other kind of input gets the fixed message
/// `expected` and `description`.
pub(crate) fn read_str_option<'de, T, Err, D>(
  deserializer: D,
  description: &'static str,
  parse: fn(&str) -> Result<T, Err>,
) -> Result<Option<T>, D::Error>
where
  Err: fmt::Display,
  D: Deserializer<'de>,
{
  read(deserializer, description, |deserializer, expected| {
    deserializer.deserialize_option(ParsedStrOption { expected, parse })
  })
}

/// The key of the one entry of the map through which serde_json with its feature
/// `arbitrary_precision` hands over a number that no 64-bit integer holds, whose value is the text
/// of the number. It is private to serde_json: if it changes, such a map is rejected.
const NUMBER_TOKEN: &str = "$serde_json::private::Number";

/// A part of serde_json's number token, its key or its value: reads a string with `read`, which
/// gives `None` for a text that the part does not hold, and rejects such a text and every other
/// kind of input with the fixed message of its path.
struct TokenPart<'a, F> {
  expected: Expected<'a>,
  read: F,
}

impl<'de, F, V> DeserializeSeed<'de> for TokenPart<'_, F>
where
  F: FnOnce(&str) -> Option<V>,
{
  type Value = V;

  fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<V, D::Error> {
    deserializer.deserialize_str(self)
  }
}

impl<'de, F, V> Visitor<'de> for TokenPart<'_, F>
where
  F: FnOnce(&str) -> Option<V>,
{
  type Value = V;

  fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.expected.describe(f)
  }

  fn visit_str<E: de::Error>(self, text: &str) -> Result<V, E> {
    let Self { expected, read } = self;
    read(text).ok_or_else(|| expected.reject())
  }

  // Every other kind of input is rejected below. The narrower integers and `f32` reach these
  // through serde's forwarding, and the other forms of a string read through `visit_str`.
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

  fn visit_none<E: de::Error>(self) -> Result<V, E> {
    Err(self.expected.reject())
  }

  fn visit_some<D: Deserializer<'de>>(self, _: D) -> Result<V, D::Error> {
    Err(self.expected.reject())
  }

  fn visit_unit<E: de::Error>(self) -> Result<V, E> {
    Err(self.expected.reject())
  }

  fn visit_newtype_struct<D: Deserializer<'de>>(self, _: D) -> Result<V, D::Error> {
    Err(self.expected.reject())
  }

  fn visit_seq<A: SeqAccess<'de>>(self, _: A) -> Result<V, A::Error> {
    Err(self.expected.reject())
  }

  fn visit_map<A: MapAccess<'de>>(self, _: A) -> Result<V, A::Error> {
    Err(self.expected.reject())
  }

  fn visit_enum<A: EnumAccess<'de>>(self, _: A) -> Result<V, A::Error> {
    Err(self.expected.reject())
  }
}

/// Reads serde_json's number token from `map`: one entry, whose key is the token and whose value is
/// the text of a number, of which `read` makes a value, or `None` for a text that the path does not
/// take. Such a text, a map without an entry, with another key or with a second entry gets the
/// fixed message. karat cannot tell the token from a map of that one entry.
pub(crate) fn read_number_token<'de, A, V>(
  mut map: A,
  expected: Expected<'_>,
  read: impl FnOnce(&str) -> Option<V>,
) -> Result<V, A::Error>
where
  A: MapAccess<'de>,
{
  let key = || TokenPart {
    expected,
    read: |key: &str| (key == NUMBER_TOKEN).then_some(()),
  };
  if map.next_key_seed(key())?.is_none() {
    return Err(expected.reject());
  }
  let value = map.next_value_seed(TokenPart { expected, read })?;
  match map.next_key_seed(key())? {
    None => Ok(value),
    Some(()) => Err(expected.reject()),
  }
}

/// The names of the rounding modes, in the order of the variants.
const MODE_NAMES: &[&str] = &[
  "up", "down", "ceiling", "floor", "halfup", "halfdown", "halfeven", "up05",
];

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl Serialize for RoundingMode {
  /// Writes the lowercase name of the mode, such as `"halfeven"`, as a string in every format. The
  /// name is the one that [`as_str`](RoundingMode::as_str) returns.
  fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: Serializer,
  {
    serializer.serialize_str(match self {
      Self::Up => "up",
      Self::Down => "down",
      Self::Ceiling => "ceiling",
      Self::Floor => "floor",
      Self::HalfUp => "halfup",
      Self::HalfDown => "halfdown",
      Self::HalfEven => "halfeven",
      Self::Up05 => "up05",
    })
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<'de> Deserialize<'de> for RoundingMode {
  /// Reads the name of a mode from a string. Surrounding whitespace is ignored and the case does
  /// not matter, so `"halfeven"`, `"HalfEven"` and `" HALFEVEN "` all read as `HalfEven`. The names
  /// of the half modes may also separate their two words with one space, `-` or `_`, as in
  /// `"half even"`, `"half-even"` and `"half_even"`, and so may `up` and `05` in `"up05"`, as in
  /// `"up 05"`. Any other input is rejected.
  fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
  where
    D: Deserializer<'de>,
  {
    deserializer.deserialize_str(ModeVisitor)
  }
}

/// Reads a rounding mode from its name, ignoring surrounding whitespace and case.
struct ModeVisitor;

impl Visitor<'_> for ModeVisitor {
  type Value = RoundingMode;

  fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("the name of a rounding mode as a string")
  }

  fn visit_str<E>(self, name: &str) -> Result<RoundingMode, E>
  where
    E: de::Error,
  {
    let name = name.trim();
    Ok(match () {
      () if name.eq_ignore_ascii_case("up") => RoundingMode::Up,
      () if name.eq_ignore_ascii_case("down") => RoundingMode::Down,
      () if name.eq_ignore_ascii_case("ceiling") => RoundingMode::Ceiling,
      () if name.eq_ignore_ascii_case("floor") => RoundingMode::Floor,
      () if name.eq_ignore_ascii_case("halfup")
        || name.eq_ignore_ascii_case("half up")
        || name.eq_ignore_ascii_case("half-up")
        || name.eq_ignore_ascii_case("half_up") =>
      {
        RoundingMode::HalfUp
      }
      () if name.eq_ignore_ascii_case("halfdown")
        || name.eq_ignore_ascii_case("half down")
        || name.eq_ignore_ascii_case("half-down")
        || name.eq_ignore_ascii_case("half_down") =>
      {
        RoundingMode::HalfDown
      }
      () if name.eq_ignore_ascii_case("halfeven")
        || name.eq_ignore_ascii_case("half even")
        || name.eq_ignore_ascii_case("half-even")
        || name.eq_ignore_ascii_case("half_even") =>
      {
        RoundingMode::HalfEven
      }
      () if name.eq_ignore_ascii_case("up05")
        || name.eq_ignore_ascii_case("up 05")
        || name.eq_ignore_ascii_case("up-05")
        || name.eq_ignore_ascii_case("up_05") =>
      {
        RoundingMode::Up05
      }
      _ => return Err(E::unknown_variant(name, MODE_NAMES)),
    })
  }
}
