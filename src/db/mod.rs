//! One form of a value for a column, a key or a file: bytes that sort as the values do, and the
//! one canonical text of a value.
//!
//! [`OrderedBytes<T>`](OrderedBytes) and [`CanonicalText<T>`](CanonicalText) hold a
//! [`Decimal`](crate::Decimal), a [`Uint`](crate::Uint), an [`Int`](crate::Int), a
//! [`NonZeroUint`](crate::NonZeroUint) or a [`NonZeroInt`](crate::NonZeroInt), in any storage,
//! alone or in a [`Rounded`](crate::Rounded), a [`Wrapping`](crate::Wrapping) or a
//! [`Saturating`](crate::Saturating). The form depends on the type and the value, and never on the
//! storage. Within one type, equal values have equal forms and different values different ones, so
//! a store that compares bytes finds a value without knowing the type.
//!
//! | | [`OrderedBytes`] | [`CanonicalText`] |
//! |---|---|---|
//! | Length | always [`BYTES`](OrderedBytes::BYTES) | at most [`MAX_LEN`](CanonicalText::MAX_LEN) |
//! | Order, byte by byte | that of the values | that of the characters: `10` before `9` |
//! | Read by a person | no | yes |
//!
//! The bytes are for a column that is sorted or compared with `<`, and the text is for one that a
//! person reads.
//!
//! ```
//! use karat::{
//!   Decimal,
//!   db::{CanonicalText, DbError, OrderedBytes},
//!   typenum::{U8, U12},
//! };
//!
//! type Price = Decimal<U12, U8>;
//!
//! let price: Price = "64250.5".parse()?;
//!
//! let mut bytes = [0; OrderedBytes::<Price>::BYTES];
//! OrderedBytes(price).copy_bytes_to(&mut bytes);
//! assert_eq!(bytes, [0x00, 0x08, 0x80, 0x00, 0x00, 0x05, 0xd7, 0xf2, 0xd2, 0xaa, 0x80]);
//! assert_eq!(OrderedBytes::try_from_slice(&bytes), Ok(OrderedBytes(price)));
//!
//! let text = CanonicalText(price).to_string();
//! assert_eq!(text, "64250.5");
//! assert_eq!(text.parse(), Ok(CanonicalText(price)));
//! assert_eq!("64250.50".parse::<CanonicalText<Price>>(), Err(DbError::NotCanonical));
//! # Ok::<(), karat::ParseError>(())
//! ```

pub use error::DbError;
pub use ordered::{OrderedBytes, OrderedValue};
pub use text::{CanonicalText, TextValue};

/// Hands each type that the adapters hold to the macro `$each`, as three groups of tokens: its
/// generic parameters, the type and its bounds.
macro_rules! held_types {
  ($each:ident) => {
    $each! { [I, F, R] [Decimal<I, F, R>] [R: Storage, (I, F): Layout<R>] }
    $each! { [B, R] [Uint<B, R>] [B: FitsBits<R>, R: UintRepr] }
    $each! { [B, R] [Int<B, R>] [B: FitsBits<R>, R: IntRepr] }
    $each! { [B, R] [NonZeroUint<B, R>] [B: FitsBits<R::Integer>, R: NonZeroUintRepr] }
    $each! { [B, R] [NonZeroInt<B, R>] [B: FitsBits<R::Integer>, R: NonZeroIntRepr] }
  };
}

mod error;
mod ordered;
// What the drivers share, in a build that has one.
#[cfg(feature = "postgres-types")]
mod number;
#[cfg(feature = "postgres-types")]
mod pg_numeric;
#[cfg(feature = "postgres-types")]
mod pg_wire;
#[cfg(feature = "postgres-types")]
mod postgres_types;
mod text;

#[cfg(test)]
mod tests;

mod sealed {
  use core::fmt;

  use super::DbError;
  use crate::layout::Token;

  /// Seals [`OrderedValue`](super::OrderedValue) and carries the work of
  /// [`OrderedBytes`](super::OrderedBytes). The methods take a [`Token`], which only this crate can
  /// make, so that no other crate can call them, and each requires a slice of `ORDERED_LEN` bytes.
  pub trait OrderedCore: Sized {
    /// The number of bytes of every value.
    const ORDERED_LEN: usize;

    /// Writes the bytes of the value to `out`. Requires `out.len() == ORDERED_LEN`.
    fn write_ordered(&self, out: &mut [u8], token: Token);

    /// The value whose bytes are `bytes`. Requires `bytes.len() == ORDERED_LEN`.
    fn read_ordered(bytes: &[u8], token: Token) -> Result<Self, DbError>;
  }

  /// Seals [`TextValue`](super::TextValue) and carries the work of
  /// [`CanonicalText`](super::CanonicalText). The methods take a [`Token`], as those of
  /// [`OrderedCore`] do.
  pub trait TextCore: Sized {
    /// The length of the longest text of a value.
    const MAX_LEN: usize;

    /// Writes the one text of the value, whatever the flags of `f`.
    fn fmt_text(&self, f: &mut fmt::Formatter<'_>, token: Token) -> fmt::Result;

    /// The value that `text` writes, in any spelling that the type parses.
    fn read_text(text: &str, token: Token) -> Result<Self, DbError>;
  }
}
