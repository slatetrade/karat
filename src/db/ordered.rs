use super::{DbError, sealed::OrderedCore};
use crate::{
  Decimal, Int, NonZeroInt, NonZeroUint, Rounded, Saturating, Uint, Wrapping, i1024, int,
  integer::Parts,
  layout::{InlineCore, Layout, LayoutDigits, Storage, Token},
  u1024,
  width::{FitsBits, IntCore, IntRepr, NonZeroIntRepr, NonZeroUintRepr, UintCore, UintRepr},
};

/// A value as bytes of a fixed length that sort as the values do.
///
/// Compared byte by byte from the first one, as `<` compares slices of bytes, the bytes of two
/// values of a type are in the order of the values, and equal only if the values are. So a store
/// that knows nothing but bytes sorts a column of them and finds a value or a range in it.
///
/// ```
/// use karat::{
///   Decimal, Int,
///   db::{DbError, OrderedBytes},
///   typenum::{U8, U12, U16},
/// };
///
/// type Price = Decimal<U12, U8>;
///
/// // Two bytes for `Fraction`, and nine for 20 digits and a sign.
/// assert_eq!(OrderedBytes::<Price>::BYTES, 11);
/// let bytes = |price: &str| {
///   let mut bytes = [0; 11];
///   OrderedBytes(price.parse::<Price>().unwrap()).copy_bytes_to(&mut bytes);
///   bytes
/// };
/// assert_eq!(bytes("1"), [0x00, 0x08, 0x80, 0x00, 0x00, 0x00, 0x00, 0x05, 0xf5, 0xe1, 0x00]);
/// assert_eq!(bytes("-1"), [0x00, 0x08, 0x7f, 0xff, 0xff, 0xff, 0xff, 0xfa, 0x0a, 0x1f, 0x00]);
/// assert!(bytes("-1") < bytes("0") && bytes("9.5") < bytes("10"));
///
/// // The bytes of 1 with another number of fraction digits.
/// let other = [0x00, 0x09, 0x80, 0x00, 0x00, 0x00, 0x00, 0x05, 0xf5, 0xe1, 0x00];
/// assert_eq!(OrderedBytes::<Price>::try_from_slice(&other), Err(DbError::Scale));
///
/// let mut bytes = [0; 2];
/// OrderedBytes(Int::<U16>::new(-2)).copy_bytes_to(&mut bytes);
/// assert_eq!(bytes, [0x7f, 0xfe]);
/// ```
///
/// # Layout
///
/// The layout is fixed: other programs read it. It depends on the type and the value, and never on
/// the storage. Every number in it is big-endian, its most significant byte first.
///
/// | Type | Bytes |
/// |---|---|
/// | [`Decimal`] | `Fraction` in two bytes, then the coefficient, the value times `10^Fraction`, in two's complement, in the fewest bytes that hold `10^(Integral + Fraction) - 1` and a sign, with the top bit of its first byte flipped |
/// | [`Uint`] | the value in `ceil(Bits / 8)` bytes |
/// | [`Int`] | the value in two's complement, in `ceil(Bits / 8)` bytes, with the top bit of the first byte flipped |
/// | [`NonZeroUint`], [`NonZeroInt`] | those of the integer |
///
/// Bits above the width are zero for a `Uint` and copies of the sign for an `Int`. The flipped bit
/// puts the negative values before the others. A decimal has it over an unsigned storage too, so
/// that its bytes are the same over a signed and an unsigned storage.
///
/// # In a column
///
/// - Never compute with the column in SQL, and never compare it with a number there: the bytes are
///   not the number.
/// - Bind a parameter of the column's own type. The bytes of another number of fraction digits, or
///   of a number of digits with another [`BYTES`](Self::BYTES), compare as another number.
/// - The bytes of an integer do not say their type: those of 5 as a `Uint<U64>` are those of
///   -9223372036854775803 as an `Int<U64>`. When the integer type of a column changes its sign or
///   its width, write the column anew.
/// - A decimal type with more digits has the same bytes for the same value as long as `Fraction`
///   and `BYTES` do not change, as from 20 to 21 digits. Otherwise write the column anew.
///
/// | SQL on the column | PostgreSQL, `bytea` | MySQL and MariaDB, `VARBINARY` | SQLite, `BLOB` |
/// |---|---|---|---|
/// | `=`, `<>`, `IN`, joins, `UNIQUE`, `GROUP BY`, `DISTINCT`, `count` | right | right | right |
/// | `<`, `BETWEEN`, `ORDER BY`, range scans of an index | right | right | right |
/// | `max`, `min` | right from version 18 on; before that an error: `ORDER BY a DESC LIMIT 1` | right | right |
/// | `sum`, `avg`, `+`, `*` in a query | an error | **wrong, without an error:** the bytes are the number 0 | the same |
/// | `UPDATE t SET a = a + 1` | an error | error 1292; outside strict mode the `CHECK` refuses it | the `CHECK` refuses it |
/// | a number on the other side, `a > 5` | an error | **wrong, without an error,** in a `SELECT`, and on MariaDB in a `DELETE`; error 1292 in an `UPDATE`, and on MySQL in a `DELETE` | **wrong, without an error:** bytes are above every number |
///
/// The `CHECK` of the column refuses the bytes of another scale or length. For the `Price` above,
/// whose `BYTES` is 11 and whose first two bytes say 8:
///
/// ```sql
/// -- PostgreSQL
/// a bytea NOT NULL CHECK (octet_length(a) = 11 AND substring(a FROM 1 FOR 2) = '\x0008')
/// -- MySQL and MariaDB
/// a VARBINARY(12) NOT NULL CHECK (LENGTH(a) = 11 AND SUBSTRING(a, 1, 2) = x'0008')
/// -- SQLite
/// a BLOB NOT NULL CHECK (typeof(a) = 'blob' AND length(a) = 11 AND substr(a, 1, 2) = x'0008')
/// ```
///
/// A column that can be `NULL` leaves `NOT NULL` out, and on SQLite its `CHECK` begins with
/// `a IS NULL OR`.
///
/// On MySQL and MariaDB the column is one byte longer than `BYTES`. Outside strict mode and with
/// `IGNORE` the server cuts a longer value to the length of the column before it looks at the
/// `CHECK`, and a value that is cut to `BYTES` bytes would pass as another number. And never
/// `BINARY(n)`, which fills a shorter value up with zeros.
///
/// The bytes of an integer say no scale, so its `CHECK` is the length alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
  feature = "diesel",
  derive(::diesel::expression::AsExpression, ::diesel::deserialize::FromSqlRow),
  diesel(sql_type = ::diesel::sql_types::Binary)
)]
#[repr(transparent)]
pub struct OrderedBytes<T>(
  /// The value.
  pub T,
);

/// A type that [`OrderedBytes`] holds: [`Decimal`], [`Uint`], [`Int`], [`NonZeroUint`] and
/// [`NonZeroInt`], in every storage, and each of them in a [`Rounded`], a [`Wrapping`] or a
/// [`Saturating`].
///
/// A wrapper has the bytes of the value in it, and reading them neither rounds nor wraps nor
/// saturates: bytes that are no value of the type in the wrapper are an error.
///
/// A [`Scaled`](crate::Scaled) is none, since the bytes have no place for the scale of its text:
/// store its `value()` and its `scale()` in two columns. This trait is sealed and cannot be
/// implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`OrderedBytes` does not hold this type",
  note = "it holds a `Decimal`, a `Uint`, an `Int`, a `NonZeroUint` or a `NonZeroInt`, alone or in a `Rounded`, a `Wrapping` or a `Saturating`",
  note = "store a `Scaled` in two columns, its `value()` and its `scale()`, and a native integer as the `Uint` or the `Int` of its width"
)]
pub trait OrderedValue: OrderedCore {}

// Not `const`: the methods of a trait cannot be, and `into_inner` moves the field out of a value of
// a generic type, whose destructor a `const fn` cannot evaluate (E0493).
impl<T> OrderedBytes<T> {
  /// Returns the value.
  #[must_use]
  #[inline]
  pub fn into_inner(self) -> T {
    self.0
  }
}

impl<T> From<T> for OrderedBytes<T> {
  #[inline]
  fn from(value: T) -> Self {
    Self(value)
  }
}

impl<T: OrderedValue> OrderedBytes<T> {
  /// The number of bytes, the same for every value: 3 to 131 for a decimal, and `ceil(Bits / 8)`
  /// for an integer.
  pub const BYTES: usize = T::ORDERED_LEN;

  /// Writes the bytes of the value to the start of `buf`, and returns their number,
  /// [`BYTES`](Self::BYTES); the rest of `buf` is unchanged.
  ///
  /// # Panics
  ///
  /// Panics if `buf` is shorter than `BYTES`, reporting the caller.
  #[inline]
  #[track_caller]
  pub fn copy_bytes_to(&self, buf: &mut [u8]) -> usize {
    match buf.split_at_mut_checked(Self::BYTES) {
      Some((head, _)) => {
        self.0.write_ordered(head, Token::new());
        Self::BYTES
      }
      None => short_buffer(),
    }
  }

  /// Reads the value whose bytes are `bytes`, all of them. Each value reads from its own bytes, and
  /// from no others.
  ///
  /// # Errors
  ///
  /// - [`DbError::Length`] if `bytes` has fewer or more than [`BYTES`](Self::BYTES) bytes;
  /// - [`DbError::Scale`] for the bytes of a decimal with another number of fraction digits;
  /// - [`DbError::OutOfRange`], [`DbError::Negative`] or [`DbError::Zero`] for a number that the
  ///   type does not hold: one beyond its limits, a negative one for a decimal over an unsigned
  ///   storage, and zero for a non-zero integer.
  #[inline]
  pub fn try_from_slice(bytes: &[u8]) -> Result<Self, DbError> {
    if bytes.len() != Self::BYTES {
      return Err(DbError::Length);
    }
    T::read_ordered(bytes, Token::new()).map(Self)
  }

  /// The bytes of the value in a `Vec`: [`BYTES`](Self::BYTES) of them, those that
  /// [`copy_bytes_to`](Self::copy_bytes_to) writes.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[must_use]
  #[inline]
  pub fn to_bytes_vec(&self) -> std::vec::Vec<u8> {
    let mut bytes = std::vec![0; Self::BYTES];
    self.0.write_ordered(&mut bytes, Token::new());
    bytes
  }
}

/// Panics on a buffer shorter than the bytes of the value in `copy_bytes_to`.
#[cold]
#[track_caller]
const fn short_buffer() -> ! {
  panic!("copy_bytes_to: the buffer is shorter than the bytes of the value")
}

/// Implements [`OrderedValue`] for a type that `held_types!` hands over, and the conversion from
/// the adapter back to it, which no impl for every type can give (E0210).
macro_rules! held {
  ([$($generics:tt)*] [$($held:tt)*] [$($bounds:tt)*]) => {
    impl<$($generics)*> OrderedValue for $($held)* where $($bounds)* {}

    impl<$($generics)*> From<OrderedBytes<$($held)*>> for $($held)* {
      #[inline]
      fn from(stored: OrderedBytes<Self>) -> Self {
        stored.0
      }
    }
  };
}

held_types!(held);

/// Implements the adapter for a wrapper, whose bytes are those of the value in it, written
/// `[parameters] type, constructor, wrapper => value`.
macro_rules! held_wrapper {
  ([$held:ident $(, $policy:ident)?] $wrapper:ty, $new:expr, $this:ident => $value:expr) => {
    impl<$held: OrderedValue $(, $policy)?> OrderedValue for $wrapper {}

    impl<$held: OrderedCore $(, $policy)?> OrderedCore for $wrapper {
      const ORDERED_LEN: usize = $held::ORDERED_LEN;

      #[inline]
      fn write_ordered(&self, out: &mut [u8], token: Token) {
        let $this = self;
        $value.write_ordered(out, token);
      }

      #[inline]
      fn read_ordered(bytes: &[u8], token: Token) -> Result<Self, DbError> {
        $held::read_ordered(bytes, token).map($new)
      }
    }

    impl<$held $(, $policy)?> From<OrderedBytes<$wrapper>> for $wrapper {
      #[inline]
      fn from(stored: OrderedBytes<Self>) -> Self {
        stored.0
      }
    }
  };
}

held_wrapper!([T, P] Rounded<T, P>, Rounded::new, this => this.as_inner());
held_wrapper!([T] Wrapping<T>, Wrapping, this => this.0);
held_wrapper!([T] Saturating<T>, Saturating, this => this.0);

/// The bytes of `Fraction`, before the coefficient of a decimal.
const SCALE_LEN: usize = 2;

/// The most digits of which an `i128` holds every coefficient.
const NATIVE_DIGITS: u32 = 38;

/// The bytes of the coefficient of a decimal of `digits` digits: the fewest that hold
/// `10^digits - 1` and a sign. Requires `1 <= digits <= 308`, the digits that a decimal has.
pub(super) const fn coefficient_len(digits: u32) -> usize {
  // The bits of `10^digits - 1`: `1217359 / 2^19` is `log2(10) - 1` rounded down, which is close
  // enough up to 308 digits, and the product fits.
  let bits = digits + ((digits * 1_217_359) >> 19) + 1;
  // `ceil((bits + 1) / 8)`, with the bit of the sign.
  (bits / 8 + 1) as usize
}

impl<I, F, R> OrderedCore for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  const ORDERED_LEN: usize = SCALE_LEN + coefficient_len(Self::DIGITS);

  fn write_ordered(&self, out: &mut [u8], _: Token) {
    let (scale, out) = out.split_at_mut(SCALE_LEN);
    scale.copy_from_slice(&(Self::FRACTION as u16).to_be_bytes());
    let coefficient = self.repr.twin(Token::new());
    let negative = coefficient.is_negative(Token::new());
    if Self::DIGITS <= NATIVE_DIGITS {
      let native = coefficient.convert::<i128>(Token::new());
      write_coefficient(&int::i128::to_limbs(native), negative, out);
    } else if R::SIGNED {
      let wide = coefficient.convert::<i1024>(Token::new());
      write_coefficient(wide.as_limbs(), negative, out);
    } else {
      let wide = coefficient.convert::<u1024>(Token::new());
      write_coefficient(wide.as_limbs(), negative, out);
    }
  }

  fn read_ordered(bytes: &[u8], _: Token) -> Result<Self, DbError> {
    let (scale, coefficient) = bytes.split_at(SCALE_LEN);
    if scale != (Self::FRACTION as u16).to_be_bytes() {
      return Err(DbError::Scale);
    }
    // 2 limbs hold the 16 bytes of 38 digits, and 17 limbs the 129 bytes of 308.
    let coefficient = if Self::DIGITS <= NATIVE_DIGITS {
      read_coefficient::<(I, F), R, 2>(coefficient)?
    } else {
      read_coefficient::<(I, F), R, 17>(coefficient)?
    };
    Ok(Self::from_coeff(R::from_twin(coefficient, Token::new())))
  }
}

/// Writes the coefficient in `limbs`, least significant limb first, which is in two's complement
/// and negative if `negative`, to `out`, most significant byte first, and flips the top bit of the
/// first byte. Requires `out` to have the `coefficient_len` bytes of the digits of the type.
fn write_coefficient<const N: usize>(limbs: &[u64; N], negative: bool, out: &mut [u8]) {
  // 308 digits fill the 128 bytes of a `u1024`, and the sign has a byte of its own above them.
  let (sign, magnitude) = out.split_at_mut(out.len().saturating_sub(8 * N));
  sign.fill(if negative { 0xff } else { 0 });
  int::unsigned::b64::write_bytes(limbs, magnitude, true);
  out[0] ^= 0x80;
}

/// The coefficient that `write_coefficient` writes as `bytes`, in the inline storage of `R`, or the
/// error of one that a decimal with the layout `L` over `R` does not hold. Requires `bytes` to have
/// at least one byte and at most the bytes of `N` limbs.
fn read_coefficient<L, R, const N: usize>(bytes: &[u8]) -> Result<R::Inline, DbError>
where
  L: LayoutDigits<R>,
  R: Storage,
{
  // The flipped top bit is set for a coefficient that is not negative.
  let negative = bytes[0] < 0x80;
  if negative && !R::SIGNED {
    return Err(DbError::Negative);
  }
  // The limbs copy the sign above the bytes, and the flipped bit is flipped back in them.
  let fill = if negative { 0xff } else { 0 };
  let mut limbs: [u64; N] = int::unsigned::b64::read_bytes(bytes, true, fill);
  let top = 8 * bytes.len() - 1;
  limbs[top / 64] ^= 1 << (top % 64);
  <R::Inline as InlineCore>::checked_read_limbs(&limbs, true, Token::new())
    .filter(|coefficient| coefficient.within_layout::<L, R>(Token::new()))
    .ok_or(DbError::OutOfRange)
}

impl<B: FitsBits<R>, R: UintRepr> OrderedCore for Uint<B, R> {
  const ORDERED_LEN: usize = Self::BYTES;

  #[inline]
  fn write_ordered(&self, out: &mut [u8], _: Token) {
    self.repr.write_bytes(out, true, Token::new());
  }

  #[inline]
  fn read_ordered(bytes: &[u8], _: Token) -> Result<Self, DbError> {
    let value = read_unsigned::<R::Inline>(bytes, B::U32)?;
    Ok(Self::wrap(R::from_inline(&value, Token::new())))
  }
}

impl<B: FitsBits<R>, R: IntRepr> OrderedCore for Int<B, R> {
  const ORDERED_LEN: usize = Self::BYTES;

  #[inline]
  fn write_ordered(&self, out: &mut [u8], _: Token) {
    self.repr.write_bytes(out, true, Token::new());
    // An integer of no bits has no bytes.
    if let Some(first) = out.first_mut() {
      *first ^= 0x80;
    }
  }

  #[inline]
  fn read_ordered(bytes: &[u8], _: Token) -> Result<Self, DbError> {
    let value = read_signed::<R::Inline>(bytes, B::U32)?;
    Ok(Self::wrap(R::from_inline(&value, Token::new())))
  }
}

/// The unsigned integer of `bits` bits in `bytes`, most significant byte first. Requires `bits` to
/// be at most the bits of the storage, and `bytes` to have `ceil(bits / 8)` bytes.
#[inline]
fn read_unsigned<R: UintCore>(bytes: &[u8], bits: u32) -> Result<R, DbError> {
  R::checked_read_bytes(bytes, true, bits, Token::new()).ok_or(DbError::OutOfRange)
}

/// The signed integer of `bits` bits in `bytes`, most significant byte first, in two's complement
/// with the top bit of the first byte flipped. Requires what [`read_unsigned`] does.
#[inline]
fn read_signed<R: IntCore>(bytes: &[u8], bits: u32) -> Result<R, DbError> {
  // An integer of no bits has no bytes, and is zero.
  let Some(&first) = bytes.first() else {
    return Ok(R::zero(Token::new()));
  };
  let top = (first ^ 0x80) as i8;
  // The bits of the first byte above the width, and the top bit of the width: all the sign.
  let unused = (8 - bits % 8) % 8;
  if !matches!(top >> (7 - unused), 0 | -1) {
    return Err(DbError::OutOfRange);
  }
  // Undo the order bit in its source word, before sign extension.
  let at = bytes.len() - 1;
  let mask = 0x80u64 << (8 * (at % 8));
  Ok(R::from_words(
    |i| {
      let word = int::input::byte_word(bytes, true, i);
      if i == at / 8 { word ^ mask } else { word }
    },
    bits,
    Token::new(),
  ))
}

impl<B: FitsBits<R::Integer>, R: NonZeroUintRepr> OrderedCore for NonZeroUint<B, R> {
  const ORDERED_LEN: usize = Uint::<B, R::Integer>::BYTES;

  #[inline]
  fn write_ordered(&self, out: &mut [u8], _: Token) {
    self.integer().write_ordered(out, Token::new());
  }

  #[inline]
  fn read_ordered(bytes: &[u8], _: Token) -> Result<Self, DbError> {
    let value = read_unsigned::<<R::Integer as UintCore>::Inline>(bytes, B::U32)?;
    // Tested before the storage is built, so that an error builds none.
    if value.is_zero(Token::new()) {
      return Err(DbError::Zero);
    }
    let value = <R::Integer as UintCore>::from_inline(&value, Token::new());
    Ok(<Self as Parts>::known(Uint::wrap(value)))
  }
}

impl<B: FitsBits<R::Integer>, R: NonZeroIntRepr> OrderedCore for NonZeroInt<B, R> {
  const ORDERED_LEN: usize = Int::<B, R::Integer>::BYTES;

  #[inline]
  fn write_ordered(&self, out: &mut [u8], _: Token) {
    self.integer().write_ordered(out, Token::new());
  }

  #[inline]
  fn read_ordered(bytes: &[u8], _: Token) -> Result<Self, DbError> {
    let value = read_signed::<<R::Integer as IntCore>::Inline>(bytes, B::U32)?;
    // Tested before the storage is built, so that an error builds none.
    if value.is_zero(Token::new()) {
      return Err(DbError::Zero);
    }
    let value = <R::Integer as IntCore>::from_inline(&value, Token::new());
    Ok(<Self as Parts>::known(Int::wrap(value)))
  }
}
