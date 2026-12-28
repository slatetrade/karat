use core::{
  fmt::{self, Write as _},
  str::FromStr,
};

use super::{DbError, sealed::TextCore};
use crate::{
  BinaryFloat, Decimal, Float, FloatLayout, FloatRepr, Int, NonZeroInt, NonZeroUint, ParseError,
  ParseErrorKind, ParseFloatErrorKind, Rounded, RoundingMode, Saturating, Uint, Wrapping,
  decimal::parse,
  integer::Parts,
  layout::{Layout, Storage, Token},
  width::{FitsBits, IntCore, IntRepr, NonZeroIntRepr, NonZeroUintRepr, UintCore, UintRepr},
};

/// A value as its one canonical text, in a column that SQL stores, finds and returns, but never
/// computes with.
///
/// The text is what `Display` of the value writes: for a [`Decimal`] the shortest one that is
/// exact, `1.5` and never `1.50`, and for an integer its decimal digits, after a `-` if it is
/// negative. `Display` of this type ignores the flags of the format, so `{:.2}` writes no second
/// spelling, and [`FromStr`] refuses every other one. So within one type two texts are equal
/// exactly if the values are.
///
/// The text of a [`Float`] is what `{:e}` writes, the shortest digits that identify the value, with
/// an exponent: `1e-1`, and `inf` for an infinity. It reads back as the value in the format that
/// wrote it, and is seldom the exact number of it: `1e-1` is 0.0999755859375 as an `f16` and
/// 0.10009765625 as a `bf16`, without an error, so read a column in the format that wrote it. Two
/// values are exceptions: 0 and -0 are equal and have two texts, `0e0` and `-0e0`, of which a
/// query finds one; and a NaN has none, so writing it to a column is an error, and the `NaN` that
/// `Display` writes does not read.
///
/// ```
/// use karat::{
///   Decimal,
///   db::{CanonicalText, DbError},
///   typenum::{U8, U12},
/// };
///
/// type Price = Decimal<U12, U8>;
///
/// let text = CanonicalText("1.50".parse::<Price>()?);
/// assert_eq!(text.to_string(), "1.5");
/// assert_eq!(format!("{text:.2}"), "1.5");
///
/// let read = |text: &str| text.parse::<CanonicalText<Price>>();
/// assert_eq!(read("1.5"), Ok(text));
/// assert_eq!(read("1.50"), Err(DbError::NotCanonical));
/// assert_eq!(read("1,5"), Err(DbError::Malformed));
///
/// // A sign, 12 digits, the point and 8 digits.
/// assert_eq!(CanonicalText::<Price>::MAX_LEN, 22);
/// assert_eq!(CanonicalText(Price::MIN).to_string(), "-999999999999.99999999");
/// # Ok::<(), karat::ParseError>(())
/// ```
///
/// ```
/// use karat::{
///   aliases::f128,
///   db::{CanonicalText, DbError},
/// };
///
/// let text = CanonicalText("0.1".parse::<f128>()?);
/// assert_eq!(text.to_string(), "1e-1");
/// assert_eq!("1e-1".parse(), Ok(text));
/// assert_eq!("0.1".parse::<CanonicalText<f128>>(), Err(DbError::NotCanonical));
/// assert_eq!("NaN".parse::<CanonicalText<f128>>(), Err(DbError::NotANumber));
/// # Ok::<(), karat::ParseFloatError>(())
/// ```
///
/// # In a column
///
/// - Never compute with the column in SQL: read the value, compute with it, and write the result.
/// - The texts sort by their characters, `10` before `9`. For the order of the values use
///   [`OrderedBytes`](super::OrderedBytes), and for that of floats [a column of
///   floats](super#floats).
/// - Give the column room for [`MAX_LEN`](Self::MAX_LEN) characters. A text that is cut can be the
///   canonical text of another value, as `123.45` is where `123.456` was written, or `1.5e-495`
///   where `1.5e-4951` was, and reading cannot tell.
/// - `sqlx`'s own adapter `Text<T>` takes every spelling: it reads `1.50` as 1.5, and then `=` does
///   not find the row.
///
/// | SQL on the column | PostgreSQL, `text` | MySQL and MariaDB, `VARCHAR` | SQLite, no type |
/// |---|---|---|---|
/// | `=`, `<>`, `IN`, joins, `UNIQUE`, `GROUP BY`, `DISTINCT`, `count` | right | right | right |
/// | `<`, `BETWEEN`, `ORDER BY`, range scans of an index, `max`, `min` | **by characters: 10 is less than 9** | the same | the same |
/// | `sum`, `avg`, `+`, `*` in a query | an error | a `DOUBLE`, right to 15 digits | a `REAL`, right to 15 digits; **a filter `price * qty <= ?` is true for every row** |
/// | `UPDATE t SET a = a + 1` | an error | **a rounded amount is stored, and reads without an error** | the `CHECK` refuses it |
/// | a number on the other side, `a > 5` | an error | compared as a `DOUBLE`, right to 15 digits | **wrong, without an error:** a text is above every number |
///
/// ```sql
/// -- PostgreSQL, in any deterministic collation. A `varchar(n)` refuses a text that is too long.
/// a text NOT NULL
/// -- MySQL and MariaDB, one character longer than `MAX_LEN`, and never `CHAR`
/// a VARCHAR(23) CHARACTER SET ascii COLLATE ascii_bin NOT NULL CHECK (CHAR_LENGTH(a) <= 22)
/// -- SQLite, without a type, or `ANY` in a `STRICT` table
/// a NOT NULL CHECK (typeof(a) = 'text')
/// ```
///
/// On MySQL `CHARACTER SET ascii` refuses non-ASCII bytes such as
/// [`OrderedBytes`](super::OrderedBytes); MariaDB stores them, and reading them back is an error.
///
/// A column that is declared `TEXT` on SQLite makes a text of the float that the server computed
/// before the `CHECK` can see it: 83495913.46989421 and 0.00000001 are stored as
/// `83495913.46989423`, which reads without an error. One that is declared `DECIMAL` stores
/// 1.000000000000000001 as the integer 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
  feature = "diesel",
  derive(::diesel::expression::AsExpression, ::diesel::deserialize::FromSqlRow),
  diesel(sql_type = ::diesel::sql_types::Text)
)]
#[repr(transparent)]
pub struct CanonicalText<T>(
  /// The value.
  pub T,
);

/// A type that [`CanonicalText`] holds: [`Decimal`], [`Uint`], [`Int`], [`NonZeroUint`],
/// [`NonZeroInt`] and [`Float`], in every storage, and each of them in a [`Rounded`], a
/// [`Wrapping`] or a [`Saturating`].
///
/// A wrapper has the text of the value in it, and reading it neither rounds nor wraps nor
/// saturates: a text that is no value of the type in the wrapper is an error.
///
/// A [`Scaled`](crate::Scaled) is none, since 1.5 and 1.50 are equal and have two texts: store its
/// `value()` and its `scale()` in two columns. This trait is sealed and cannot be implemented
/// outside this crate.
#[diagnostic::on_unimplemented(
  message = "`CanonicalText` does not hold this type",
  note = "it holds a `Decimal`, a `Uint`, an `Int`, a `NonZeroUint`, a `NonZeroInt` or a `Float`, alone or in a `Rounded`, a `Wrapping` or a `Saturating`",
  note = "store a `Scaled` in two columns, its `value()` and its `scale()`, and a native integer as the `Uint` or the `Int` of its width"
)]
pub trait TextValue: TextCore {}

// Not `const`: `into_inner` moves the field out of a value of a generic type, whose destructor a
// `const fn` cannot evaluate (E0493).
impl<T> CanonicalText<T> {
  /// Returns the value.
  #[must_use]
  #[inline]
  pub fn into_inner(self) -> T {
    self.0
  }
}

impl<T> From<T> for CanonicalText<T> {
  #[inline]
  fn from(value: T) -> Self {
    Self(value)
  }
}

impl<T: TextValue> CanonicalText<T> {
  /// The length of the longest text of a value, in bytes, each of which is one ASCII character: for
  /// a decimal a sign if its storage is signed, the integral digits, at least one, and if it has
  /// fraction digits the point and those; for an integer the length of the text of its largest
  /// value, or of its smallest one for a signed integer.
  ///
  /// For a float it is 44 (`f128`), 29 (`f80`), 10 (`f16` and `bf16`), 7 (`f8e4m3`, `f8e5m2` and
  /// `f6e3m2`) or 6 (`f6e2m3` and `f4e2m1`): a sign, the most digits with their point, and the
  /// longest exponent.
  pub const MAX_LEN: usize = T::MAX_LEN;
}

impl<T: TextValue> fmt::Display for CanonicalText<T> {
  /// Writes the canonical text of the value, whatever the flags of the format.
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.0.fmt_text(f, Token::new())
  }
}

impl<T: TextValue> FromStr for CanonicalText<T> {
  type Err = DbError;

  /// Reads the value whose canonical text is `text`, all of it.
  ///
  /// # Errors
  ///
  /// - [`DbError::Malformed`] for a text that is no number: for a decimal what
  ///   [`Decimal::parse`] does not take, and for an integer everything but decimal digits after an
  ///   optional sign;
  /// - [`DbError::NotCanonical`] for another spelling of a number that the type holds, such as one
  ///   with a `+`, an exponent, a `_` or a zero too many;
  /// - [`DbError::NotANumber`] or [`DbError::Infinity`] for the names that [`Decimal::parse`] knows
  ///   and refuses;
  /// - [`DbError::OutOfRange`], [`DbError::Inexact`], [`DbError::Negative`] or [`DbError::Zero`]
  ///   for a number that the type does not hold.
  ///
  /// For a float, a text that `f64` does not parse is `Malformed`, a number that the format would
  /// round is `NotCanonical` like every other spelling, one beyond its range `OutOfRange`, the name
  /// of a NaN `NotANumber`, and that of an infinity `Infinity` where the format has none.
  ///
  /// An integer allocates a heap result only after the spelling is checked. A long input can
  /// still take temporary [working space](crate#working-space). A decimal or float is built
  /// before its canonical text is compared.
  fn from_str(text: &str) -> Result<Self, DbError> {
    T::read_text(text, Token::new()).map(Self)
  }
}

fn check_rendering<T: TextValue>(value: T, text: &str) -> Result<T, DbError> {
  let mut rest = Rest(text);
  let stored = CanonicalText(value);
  match write!(rest, "{stored}") {
    Ok(()) if rest.0.is_empty() => Ok(stored.0),
    _ => Err(DbError::NotCanonical),
  }
}

/// The part of a text that is still to be written again. Writing takes what it writes off the
/// front, and fails where the text differs.
struct Rest<'a>(&'a str);

impl fmt::Write for Rest<'_> {
  fn write_str(&mut self, part: &str) -> fmt::Result {
    self.0 = self.0.strip_prefix(part).ok_or(fmt::Error)?;
    Ok(())
  }
}

/// Implements [`TextValue`] for a type that `held_types!` hands over, and the conversion from the
/// adapter back to it, which no impl for every type can give (E0210).
macro_rules! held {
  ([$($generics:tt)*] [$($held:tt)*] [$($bounds:tt)*]) => {
    impl<$($generics)*> TextValue for $($held)* where $($bounds)* {}

    impl<$($generics)*> From<CanonicalText<$($held)*>> for $($held)* {
      #[inline]
      fn from(stored: CanonicalText<Self>) -> Self {
        stored.0
      }
    }
  };
}

held_types!(held);
held! { [E, M, C, R] [Float<E, M, C, R>] [(E, M, C): FloatLayout<R>, R: FloatRepr] }

/// Implements the adapter for a wrapper, whose text is that of the value in it, written
/// `[parameters] type, constructor, wrapper => value`.
macro_rules! held_wrapper {
  ([$held:ident $(, $policy:ident)?] $wrapper:ty, $new:expr, $this:ident => $value:expr) => {
    impl<$held: TextValue $(, $policy)?> TextValue for $wrapper {}

    impl<$held: TextCore $(, $policy)?> TextCore for $wrapper {
      const MAX_LEN: usize = $held::MAX_LEN;

      #[inline]
      fn fmt_text(&self, f: &mut fmt::Formatter<'_>, token: Token) -> fmt::Result {
        let $this = self;
        $value.fmt_text(f, token)
      }

      #[inline]
      fn read_text(text: &str, token: Token) -> Result<Self, DbError> {
        $held::read_text(text, token).map($new)
      }

      #[inline]
      fn check(&self, token: Token) -> Result<(), DbError> {
        let $this = self;
        $value.check(token)
      }
    }

    impl<$held $(, $policy)?> From<CanonicalText<$wrapper>> for $wrapper {
      #[inline]
      fn from(stored: CanonicalText<Self>) -> Self {
        stored.0
      }
    }
  };
}

held_wrapper!([T, P] Rounded<T, P>, Rounded::new, this => this.as_inner());
held_wrapper!([T] Wrapping<T>, Wrapping, this => this.0);
held_wrapper!([T] Saturating<T>, Saturating, this => this.0);

impl<I, F, R> TextCore for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  const MAX_LEN: usize = {
    let sign = R::SIGNED as u32;
    // Zero integral digits are written as one zero.
    let integral = Self::INTEGRAL + (Self::INTEGRAL == 0) as u32;
    // The point stands only before a digit.
    let fraction = Self::FRACTION + (Self::FRACTION != 0) as u32;
    (sign + integral + fraction) as usize
  };

  #[inline]
  fn fmt_text(&self, f: &mut fmt::Formatter<'_>, _: Token) -> fmt::Result {
    // A format of its own, without the flags of `f`.
    write!(f, "{self}")
  }

  fn read_text(text: &str, _: Token) -> Result<Self, DbError> {
    let (value, ..) =
      parse::read(text.as_bytes(), None).map_err(|error| decimal_error(error, text))?;
    check_rendering(value, text)
  }
}

/// The error of `text`, which [`parse::read`] refuses as a decimal with `error`.
pub(super) fn decimal_error(error: ParseError, text: &str) -> DbError {
  match error.kind() {
    ParseErrorKind::Empty | ParseErrorKind::InvalidSyntax => DbError::Malformed,
    ParseErrorKind::NotFinite if names_infinity(text) => DbError::Infinity,
    ParseErrorKind::NotFinite => DbError::NotANumber,
    ParseErrorKind::Negative => DbError::Negative,
    ParseErrorKind::OutOfRange => DbError::OutOfRange,
    ParseErrorKind::Inexact => DbError::Inexact,
    ParseErrorKind::ScaleTooLarge => DbError::ScaleTooLarge,
  }
}

/// Returns `true` if `text`, the name of an infinity or of a NaN after an optional sign, names an
/// infinity: `inf` or `infinity`, in any case. A NaN starts with an `n` or an `s`.
fn names_infinity(text: &str) -> bool {
  let name = text.strip_prefix(['+', '-']).unwrap_or(text);
  name.starts_with(['i', 'I'])
}

impl<E, M, C, R> TextCore for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// The most digits of a shortest text, with a sign, a point and the longest exponent beside them.
  const MAX_LEN: usize = match (Self::BITS, Self::EXPONENT_BITS) {
    (128, _) => 44,
    (80, _) => 29,
    (16, _) => 10,
    (8, _) | (6, 3) => 7,
    _ => 6,
  };

  /// Writes the shortest text with an exponent. That of `Display` can have 4969 characters.
  #[inline]
  fn fmt_text(&self, f: &mut fmt::Formatter<'_>, _: Token) -> fmt::Result {
    write!(f, "{self:e}")
  }

  fn read_text(text: &str, _: Token) -> Result<Self, DbError> {
    let read = <Self as BinaryFloat>::checked_from_str(text, RoundingMode::HalfEven);
    let value = read.map_err(|error| match error.kind() {
      ParseFloatErrorKind::Overflow => DbError::OutOfRange,
      // The format has no infinity, or no NaN.
      ParseFloatErrorKind::Unrepresentable if names_infinity(text) => DbError::Infinity,
      ParseFloatErrorKind::Unrepresentable => DbError::NotANumber,
      _ => DbError::Malformed,
    })?;
    value.check(Token::new())?;
    check_rendering(value, text)
  }

  /// A NaN has a sign and a payload, and its text shows neither.
  fn check(&self, _: Token) -> Result<(), DbError> {
    if BinaryFloat::is_nan(self) {
      return Err(DbError::NotANumber);
    }
    Ok(())
  }
}

/// Implements [`TextCore`] for the integer `$integer`, whose storage `$repr` holds the integers of
/// `$integers`, and which is signed if `$signed`.
macro_rules! integer_text {
  ($integer:ident, $repr:ident, $integers:ty, $core:ident,
   $signed:literal, $nonzero:literal, $value:ident => $build:expr) => {
    impl<B: FitsBits<$integers>, R: $repr> TextCore for $integer<B, R> {
      const MAX_LEN: usize = integer_text_len(B::U32, $signed);

      #[inline]
      fn fmt_text(&self, f: &mut fmt::Formatter<'_>, _: Token) -> fmt::Result {
        write!(f, "{self}")
      }

      #[inline]
      fn read_text(text: &str, _: Token) -> Result<Self, DbError> {
        check_integer(text, $signed)?;
        let inline = <<$integers as $core>::Inline as $core>::from_str_radix_bits(
          text.as_bytes(),
          10,
          B::U32,
          Token::with_heap(<$integers as $core>::HEAP),
        )
        .map_err(|_| DbError::OutOfRange)?;
        if $nonzero && inline.is_zero(Token::new()) {
          return Err(DbError::Zero);
        }
        // After grammar, range and zero, only an extra plus, a leading
        // zero or negative zero can differ from Display.
        if matches!(
          text.as_bytes(),
          [b'+', ..] | [b'-', b'0', ..] | [b'0', _, ..]
        ) {
          return Err(DbError::NotCanonical);
        }
        let $value = <$integers as $core>::from_inline(&inline, Token::new());
        Ok($build)
      }
    }
  };
}

integer_text!(Uint, UintRepr, R, UintCore, false, false, repr => Uint::wrap(repr));
integer_text!(Int, IntRepr, R, IntCore, true, false, repr => Int::wrap(repr));
integer_text!(NonZeroUint, NonZeroUintRepr, R::Integer, UintCore, false, true,
  repr => <Self as Parts>::known(Uint::wrap(repr)));
integer_text!(NonZeroInt, NonZeroIntRepr, R::Integer, IntCore, true, true,
  repr => <Self as Parts>::known(Int::wrap(repr)));

/// The length of the longest text of an integer of `bits` bits: the digits of `2^bits - 1`, or for
/// a signed integer the sign and the digits of `-2^(bits - 1)`, and one for the zero of no bits.
///
/// It is computed in `u32`, which holds it for every width, and not in `usize`, which can have
/// fewer bits. A length that `usize` cannot hold fails the evaluation of `MAX_LEN`, and so the
/// build, instead of giving a wrong length.
const fn integer_text_len(bits: u32, signed: bool) -> usize {
  let len = if signed && bits > 0 {
    1 + decimal_digits(bits - 1)
  } else {
    decimal_digits(bits)
  };
  // Compared in `u64`, which holds both sides on every target.
  assert!(
    len as u64 <= usize::MAX as u64,
    "the length of the longest text does not fit in `usize`"
  );
  len as usize
}

/// The decimal digits of `2^bits - 1`, one for zero bits, which hold zero. For more bits they are
/// also those of `2^bits`, which no power of ten is.
pub(super) const fn decimal_digits(bits: u32) -> u32 {
  // `5553023288523357132 / 2^64` is `log10(2)` rounded down, which is close enough for every width
  // of 32 bits. The product has at most 95 bits.
  ((bits as u128 * 5_553_023_288_523_357_132) >> 64) as u32 + 1
}

/// Grammar and sign shared by canonical text and SQL numbers.
pub(super) fn check_integer(text: &str, signed: bool) -> Result<(), DbError> {
  // The syntax and the sign come before the parser of the integer, which reports the overflow of
  // `1000x` before it reaches the `x`, and the minus of an unsigned integer as no digit.
  let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
  if digits.is_empty() || !digits.bytes().all(|digit| digit.is_ascii_digit()) {
    return Err(DbError::Malformed);
  }
  if !signed && text.starts_with('-') {
    return Err(DbError::Negative);
  }
  Ok(())
}
