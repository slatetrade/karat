//! Hexadecimal quantities, prefixed integers and fixed-width hexadecimal strings on byte
//! slices without `serde`. Decimal input follows the integer working-space policy.

use core::{
  fmt,
  num::{IntErrorKind, NonZero, ParseIntError},
};

use crate::{
  FixedBits, FixedBytes, FixedHash, Int, NonZeroInt, NonZeroUint, Uint,
  bytes::repr::BytesCore,
  format::{check_fixed_hex, eight_digits, hex_digit, hex_word},
  int::parse_errors,
  integer::Parts,
  layout::Token,
  traits::{BytesRepr, FitsBytes, IntegerBytes},
  width::{FitsBits, IntCore, IntRepr, NonZeroIntRepr, NonZeroUintRepr, UintCore, UintRepr},
};

mod sealed {
  use core::num::NonZero;

  use crate::{FixedBits, FixedBytes, FixedHash, Int, NonZeroInt, NonZeroUint, Uint};

  /// Seals [`QuantityText`](super::QuantityText) and [`FixedHexText`](super::FixedHexText).
  pub trait Sealed {}

  impl<B, R> Sealed for Uint<B, R> {}
  impl<B, R> Sealed for Int<B, R> {}
  impl<B, R> Sealed for NonZeroUint<B, R> {}
  impl<B, R> Sealed for NonZeroInt<B, R> {}
  impl<B, R> Sealed for FixedBits<B, R> {}
  impl<B, R> Sealed for FixedBytes<B, R> {}
  impl<B, R> Sealed for FixedHash<B, R> {}

  macro_rules! seal_natives {
    ($($ty:ident),+ $(,)?) => {$(
      impl Sealed for $ty {}
      impl Sealed for NonZero<$ty> {}
    )+};
  }

  seal_natives!(u8, u16, u32, u64, u128, i8, i16, i32, i64, i128);
}

/// Why a text is not a number, and at which byte the text first broke a rule.
///
/// Returned by [`QuantityText`] and [`FixedHexText`]. The error carries no copy of the input.
/// [`kind`](Self::kind) names the first rule that failed and [`index`](Self::index) gives its byte
/// offset in the input slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParseNumberError {
  kind: ParseNumberErrorKind,
  index: usize,
}

impl ParseNumberError {
  #[inline]
  const fn new(kind: ParseNumberErrorKind, index: usize) -> Self {
    Self { kind, index }
  }

  /// Returns the rule that the text first broke.
  #[must_use]
  #[inline]
  pub const fn kind(&self) -> ParseNumberErrorKind {
    self.kind
  }

  /// Returns the byte offset in the input slice where the error occurred.
  ///
  /// - [`Empty`](ParseNumberErrorKind::Empty) and [`Prefix`](ParseNumberErrorKind::Prefix): `0`.
  /// - [`NoDigits`](ParseNumberErrorKind::NoDigits) and
  ///   [`LeadingZero`](ParseNumberErrorKind::LeadingZero): `2`.
  /// - [`InvalidDigit`](ParseNumberErrorKind::InvalidDigit): index of the first invalid byte.
  /// - [`Length`](ParseNumberErrorKind::Length): `min(text.len(), FIXED_HEX_LEN)`, the index of
  ///   the first surplus byte or the end of a slice that is too short.
  /// - [`Overflow`](ParseNumberErrorKind::Overflow) and [`Zero`](ParseNumberErrorKind::Zero): the
  ///   index where the digits start (`2` after a prefix, `0` without one).
  #[must_use]
  #[inline]
  pub const fn index(&self) -> usize {
    self.index
  }
}

impl fmt::Display for ParseNumberError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self.kind {
      ParseNumberErrorKind::Empty => f.write_str("cannot parse number from empty input"),
      ParseNumberErrorKind::Prefix => f.write_str("hexadecimal text without the 0x prefix"),
      ParseNumberErrorKind::NoDigits => f.write_str("hexadecimal text without digits"),
      ParseNumberErrorKind::InvalidDigit => write!(f, "invalid digit at byte {}", self.index),
      ParseNumberErrorKind::LeadingZero => f.write_str("hexadecimal quantity with leading zero"),
      ParseNumberErrorKind::Length => {
        write!(
          f,
          "hexadecimal text does not match the width at byte {}",
          self.index
        )
      }
      ParseNumberErrorKind::Overflow => f.write_str("number too large to fit in target type"),
      ParseNumberErrorKind::Zero => f.write_str("number would be zero for non-zero type"),
    }
  }
}

impl core::error::Error for ParseNumberError {}

/// The first rule that failed when [`QuantityText`] or [`FixedHexText`] read the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParseNumberErrorKind {
  /// The input slice is empty.
  Empty,
  /// The input slice does not start with `0x` or `0X`.
  Prefix,
  /// Nothing follows the `0x` or `0X` prefix.
  NoDigits,
  /// A byte in the digits is invalid for the grammar and radix.
  InvalidDigit,
  /// A quantity begins with `0` followed by another byte.
  LeadingZero,
  /// A fixed-width hexadecimal text does not have two digits for each byte of the width.
  Length,
  /// The value exceeds the range of the target type or sets a bit at or above its width.
  Overflow,
  /// The value is zero and the target type is a non-zero integer.
  Zero,
}

impl ParseNumberErrorKind {
  /// Returns `true` if this value is of type `Empty`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_empty(&self) -> bool {
    matches!(self, Self::Empty)
  }

  /// Returns `true` if this value is of type `Prefix`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_prefix(&self) -> bool {
    matches!(self, Self::Prefix)
  }

  /// Returns `true` if this value is of type `NoDigits`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_no_digits(&self) -> bool {
    matches!(self, Self::NoDigits)
  }

  /// Returns `true` if this value is of type `InvalidDigit`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_invalid_digit(&self) -> bool {
    matches!(self, Self::InvalidDigit)
  }

  /// Returns `true` if this value is of type `LeadingZero`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_leading_zero(&self) -> bool {
    matches!(self, Self::LeadingZero)
  }

  /// Returns `true` if this value is of type `Length`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_length(&self) -> bool {
    matches!(self, Self::Length)
  }

  /// Returns `true` if this value is of type `Overflow`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_overflow(&self) -> bool {
    matches!(self, Self::Overflow)
  }

  /// Returns `true` if this value is of type `Zero`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_zero(&self) -> bool {
    matches!(self, Self::Zero)
  }
}

/// Unsigned integers that read and write Ethereum JSON-RPC hexadecimal quantities (`0x` without
/// leading zeros, `0x0` for zero) and read prefixed integers (`0x`, `0o`, `0b`, or decimal, with
/// optional `_` separators) directly on byte slices without `serde`.
///
/// Writing uses the caller's buffer. Binary, octal and hexadecimal reads allocate only
/// the result for a heap storage. Decimal input can also use temporary
/// [working space](crate#working-space) on the heap.
///
/// Implemented for [`Uint`] and [`NonZeroUint`] over every storage, and for `u8` through `u128`
/// and their [`NonZero`].
///
/// # Buffer length and time complexity
///
/// - For [`write_quantity`](Self::write_quantity), too short means shorter than
///   [`quantity_len`](Self::quantity_len) for **this** value, not shorter than
///   [`MAX_QUANTITY_LEN`](Self::MAX_QUANTITY_LEN): a buffer of `self.quantity_len()` bytes always
///   succeeds.
/// - Both [`from_quantity`](Self::from_quantity) and [`from_prefixed`](Self::from_prefixed) run
///   in time linear in `text.len()`, including on overflowing inputs: past an overflow, the
///   remaining bytes are only checked for an invalid digit.
///
/// # Examples
///
/// ```
/// use karat::{ParseNumberErrorKind, traits::QuantityText, u256};
///
/// let n = u256::from_quantity(b"0xdeadbeef")?;
/// assert_eq!(n, u256::from(0xdead_beef_u64));
/// assert_eq!(u256::from_prefixed(b"0xde_ad_be_ef")?, n);
/// assert_eq!(u256::from_prefixed(b"3_735_928_559")?, n);
///
/// // A buffer of `quantity_len()` bytes suffices; `MAX_QUANTITY_LEN` is not required.
/// let mut buf = [0u8; 10];
/// assert_eq!(n.quantity_len(), 10);
/// assert_eq!(n.write_quantity(&mut buf), Some("0xdeadbeef"));
/// assert_eq!(n.write_quantity(&mut buf[..9]), None);
///
/// let err = u256::from_quantity(b"0xdeadbeeg").unwrap_err();
/// assert_eq!((err.kind(), err.index()), (ParseNumberErrorKind::InvalidDigit, 9));
/// # Ok::<(), karat::ParseNumberError>(())
/// ```
///
/// This trait is sealed and cannot be implemented outside this crate.
pub trait QuantityText: sealed::Sealed + Sized {
  /// `0x` and the digits of the greatest value: 66 at 256 bits, 3 at zero bits (`0x0`).
  const MAX_QUANTITY_LEN: usize;

  /// Parses an Ethereum JSON-RPC hexadecimal quantity (`0x` or `0X`, at least one hexadecimal
  /// digit of either case, no leading zero except `0x0`, no `_` or sign).
  ///
  /// Rules are checked in order: [`Empty`](ParseNumberErrorKind::Empty) (index 0),
  /// [`Prefix`](ParseNumberErrorKind::Prefix) (0),
  /// [`NoDigits`](ParseNumberErrorKind::NoDigits) (2),
  /// [`LeadingZero`](ParseNumberErrorKind::LeadingZero) (2),
  /// [`InvalidDigit`](ParseNumberErrorKind::InvalidDigit) (index of the first invalid byte),
  /// [`Overflow`](ParseNumberErrorKind::Overflow) (2), and
  /// [`Zero`](ParseNumberErrorKind::Zero) (2, for non-zero types).
  ///
  /// Runs in linear time in `text.len()`.
  fn from_quantity(text: &[u8]) -> Result<Self, ParseNumberError>;

  /// Parses an unsigned integer with an optional radix prefix (`0x`/`0X`, `0o`/`0O`, `0b`/`0B`,
  /// or decimal without a prefix), ignoring `_` separators and leading zeros, with no sign. An
  /// input with no digits (including the empty slice) parses as zero.
  ///
  /// [`InvalidDigit`](ParseNumberErrorKind::InvalidDigit) (at the index of the first invalid byte)
  /// takes precedence over [`Overflow`](ParseNumberErrorKind::Overflow) anywhere in the input.
  /// `Overflow` and [`Zero`](ParseNumberErrorKind::Zero) report the index where the digits start
  /// (`2` after a prefix, `0` without one).
  ///
  /// Runs in linear time in `text.len()`, even past an overflow.
  fn from_prefixed(text: &[u8]) -> Result<Self, ParseNumberError>;

  /// The bytes that [`write_quantity`](Self::write_quantity) writes for this value: 3 for `0x0`.
  #[must_use]
  fn quantity_len(&self) -> usize;

  /// Writes `0x` and the lowercase hexadecimal digits of `self` without leading zeros (`0x0` for
  /// zero) at the start of `buf`, returning the written slice and leaving the rest of `buf`
  /// unchanged.
  ///
  /// Returns `None`, leaving `buf` unchanged, if `buf.len() < self.quantity_len()`. A buffer of
  /// `self.quantity_len()` bytes always suffices, even when shorter than
  /// [`MAX_QUANTITY_LEN`](Self::MAX_QUANTITY_LEN).
  #[must_use]
  fn write_quantity<'b>(&self, buf: &'b mut [u8]) -> Option<&'b str>;
}

/// Fixed-width types that read and write `0x`-prefixed lowercase hexadecimal strings of two digits
/// per byte of the bit width directly over raw byte slices without `serde` or heap allocation
/// (beyond a heap storage result).
///
/// Implemented for [`Uint`], [`Int`], [`NonZeroUint`], [`NonZeroInt`], [`FixedBits`],
/// [`FixedBytes`], and [`FixedHash`] over every storage, and for `u8` through `u128`, `i8` through
/// `i128`, and their [`NonZero`]. Signed integers are encoded and decoded in two's complement of
/// their bit width with padding bits zero (for example, `Int<U12>` of `-1` is `0x0fff`).
///
/// # Examples
///
/// ```
/// use karat::{H160, Int, ParseNumberErrorKind, traits::FixedHexText, typenum::U12};
///
/// let neg_one = Int::<U12>::from_fixed_hex(b"0x0fff")?;
/// assert_eq!(neg_one, Int::<U12>::new(-1));
///
/// let mut small = [0u8; Int::<U12>::FIXED_HEX_LEN];
/// assert_eq!(neg_one.write_fixed_hex(&mut small), Some("0x0fff"));
/// assert_eq!(neg_one.write_fixed_hex(&mut small[..5]), None);
///
/// let addr = H160::from_fixed_hex(b"0x000000000000000000000000000000000000002a")?;
/// let mut buf = [0u8; H160::FIXED_HEX_LEN];
/// assert_eq!(
///   addr.write_fixed_hex(&mut buf),
///   Some("0x000000000000000000000000000000000000002a")
/// );
///
/// let err = Int::<U12>::from_fixed_hex(b"0x1000").unwrap_err();
/// assert_eq!((err.kind(), err.index()), (ParseNumberErrorKind::Overflow, 2));
/// # Ok::<(), karat::ParseNumberError>(())
/// ```
///
/// This trait is sealed and cannot be implemented outside this crate.
pub trait FixedHexText: sealed::Sealed + Sized {
  /// `0x` and two digits for each byte of the width: 42 for an address, 2 at zero bits.
  const FIXED_HEX_LEN: usize;

  /// Parses `0x` or `0X` followed by exactly `2 * ceil(bits / 8)` hexadecimal digits of either
  /// case, with every bit at or above the bit width zero (for both signs).
  ///
  /// Rules are checked in order: [`Empty`](ParseNumberErrorKind::Empty) (index 0),
  /// [`Prefix`](ParseNumberErrorKind::Prefix) (0),
  /// [`Length`](ParseNumberErrorKind::Length) (`min(text.len(), FIXED_HEX_LEN)`),
  /// [`InvalidDigit`](ParseNumberErrorKind::InvalidDigit) (index of the first invalid byte),
  /// [`Overflow`](ParseNumberErrorKind::Overflow) (2), and
  /// [`Zero`](ParseNumberErrorKind::Zero) (2, for non-zero types).
  fn from_fixed_hex(text: &[u8]) -> Result<Self, ParseNumberError>;

  /// Writes `0x` and `2 * ceil(bits / 8)` lowercase hexadecimal digits at the start of `buf`,
  /// returning the written slice and leaving the rest of `buf` unchanged.
  ///
  /// Returns `None`, leaving `buf` unchanged, if `buf.len() < FIXED_HEX_LEN`.
  #[must_use]
  fn write_fixed_hex<'b>(&self, buf: &'b mut [u8]) -> Option<&'b str>;
}

/// The length in bytes of a quantity text for a value whose highest set bit is at `bit_len - 1`
/// (`0` for zero): `2 + max(ceil(bit_len / 4), 1)`.
#[inline]
const fn quantity_len_from_bits(bit_len: u32) -> usize {
  let digits = bit_len.div_ceil(4);
  let digits = if digits == 0 { 1 } else { digits };
  let len = 2u64 + digits as u64;
  assert!(
    len <= usize::MAX as u64,
    "the quantity text length does not fit in `usize`"
  );
  len as usize
}

/// The length in bytes of a fixed-width hexadecimal text for `bits` bits:
/// `2 + 2 * ceil(bits / 8)`.
#[inline]
const fn fixed_hex_len(bits: u32) -> usize {
  let len = 2u64 + 2u64 * bits.div_ceil(8) as u64;
  assert!(
    len <= usize::MAX as u64,
    "the fixed hexadecimal text length does not fit in `usize`"
  );
  len as usize
}

/// Splits an optional radix prefix (`0x`/`0X`, `0o`/`0O`, `0b`/`0B`) from `text`, returning
/// `(digits, radix, digit_start_index)`.
#[inline]
fn split_prefixed(text: &[u8]) -> (&[u8], u32, usize) {
  match text {
    [b'0', b'x' | b'X', digits @ ..] => (digits, 16, 2),
    [b'0', b'o' | b'O', digits @ ..] => (digits, 8, 2),
    [b'0', b'b' | b'B', digits @ ..] => (digits, 2, 2),
    digits => (digits, 10, 0),
  }
}

/// Writes `0x` followed by `digits` lowercase hexadecimal digits of a `bits`-bit value into the
/// start of `buf`, masking bits at or above `bits` to zero. Returns `None` and leaves `buf`
/// unchanged if `buf` is shorter than `2 + digits`.
fn write_hex_text<'b>(
  bits: u32,
  digits: usize,
  word: impl Fn(usize) -> u64,
  buf: &'b mut [u8],
) -> Option<&'b str> {
  let len = 2usize.checked_add(digits)?;
  let out = buf.get_mut(..len)?;
  out[0] = b'0';
  out[1] = b'x';
  let bits = u64::from(bits);
  let mut cursor = len;
  let mut index = 0usize;
  while cursor > 2 {
    let valid = bits.saturating_sub((index as u64).saturating_mul(64));
    let mask = if valid >= 64 {
      u64::MAX
    } else {
      (1u64 << valid) - 1
    };
    let w = word(index) & mask;
    let lo = eight_digits(w as u32, false);
    let rem = cursor - 2;
    if rem <= 8 {
      out[2..cursor].copy_from_slice(&lo[8 - rem..]);
      break;
    }
    cursor -= 8;
    out[cursor..cursor + 8].copy_from_slice(&lo);
    let hi = eight_digits((w >> 32) as u32, false);
    let rem = cursor - 2;
    if rem <= 8 {
      out[2..cursor].copy_from_slice(&hi[8 - rem..]);
      break;
    }
    cursor -= 8;
    out[cursor..cursor + 8].copy_from_slice(&hi);
    index += 1;
  }
  core::str::from_utf8(out).ok()
}

/// Finds the first broken rule and byte index for a refused quantity text.
#[cold]
fn reject_quantity(text: &[u8], bits: u32) -> ParseNumberError {
  if text.is_empty() {
    return ParseNumberError::new(ParseNumberErrorKind::Empty, 0);
  }
  let digits = match text {
    [b'0', b'x' | b'X', digits @ ..] => digits,
    _ => return ParseNumberError::new(ParseNumberErrorKind::Prefix, 0),
  };
  let first = match digits {
    [] => return ParseNumberError::new(ParseNumberErrorKind::NoDigits, 2),
    [b'0', _, ..] => return ParseNumberError::new(ParseNumberErrorKind::LeadingZero, 2),
    [first, ..] => *first,
  };
  if let Some(pos) = digits.iter().position(|&b| hex_digit(b).is_none()) {
    return ParseNumberError::new(ParseNumberErrorKind::InvalidDigit, 2 + pos);
  }
  // Every byte in `digits` is a valid hex digit. Compare bit lengths without multiplying or
  // casting `digits.len()` to `u32`.
  let first_bits = u64::BITS - hex_digit(first).unwrap_or(0).leading_zeros();
  let in_range =
    first_bits <= bits && (digits.len() - 1) as u64 <= u64::from((bits - first_bits) / 4);
  if !in_range {
    return ParseNumberError::new(ParseNumberErrorKind::Overflow, 2);
  }
  ParseNumberError::new(ParseNumberErrorKind::Zero, 2)
}

/// Finds the exact error kind and byte index for a refused prefixed-radix text.
#[cold]
fn reject_prefixed(
  digits: &[u8],
  radix: u32,
  start: usize,
  err: ParseIntError,
) -> ParseNumberError {
  match err.kind() {
    IntErrorKind::PosOverflow => ParseNumberError::new(ParseNumberErrorKind::Overflow, start),
    IntErrorKind::Zero => ParseNumberError::new(ParseNumberErrorKind::Zero, start),
    _ => {
      let pos = digits
        .iter()
        .position(|&b| b != b'_' && (b as char).to_digit(radix).is_none())
        .unwrap_or(0);
      ParseNumberError::new(ParseNumberErrorKind::InvalidDigit, start + pos)
    }
  }
}

/// Finds the first broken rule and byte index for a refused fixed-width hexadecimal text.
#[cold]
fn reject_fixed_hex(text: &[u8], bits: u32) -> ParseNumberError {
  if text.is_empty() {
    return ParseNumberError::new(ParseNumberErrorKind::Empty, 0);
  }
  let digits = match text {
    [b'0', b'x' | b'X', digits @ ..] => digits,
    _ => return ParseNumberError::new(ParseNumberErrorKind::Prefix, 0),
  };
  let expected_digits = 2 * u64::from(bits.div_ceil(8));
  if digits.len() as u64 != expected_digits {
    let expected_len = 2 + expected_digits;
    let index = (text.len() as u64).min(expected_len) as usize;
    return ParseNumberError::new(ParseNumberErrorKind::Length, index);
  }
  if let Some(pos) = digits.iter().position(|&b| hex_digit(b).is_none()) {
    return ParseNumberError::new(ParseNumberErrorKind::InvalidDigit, 2 + pos);
  }
  ParseNumberError::new(ParseNumberErrorKind::Overflow, 2)
}

/// Checks `text` against the fixed-width hexadecimal grammar of `bits` bits on the fast path,
/// delegating refused texts to [`reject_fixed_hex`].
#[inline]
fn check_fixed_hex_digits(text: &[u8], bits: u32) -> Result<&[u8], ParseNumberError> {
  match check_fixed_hex(text, bits) {
    Ok(digits) => Ok(digits),
    Err(_) => Err(reject_fixed_hex(text, bits)),
  }
}

/// The unsigned magnitude after an optional radix prefix. There is no sign and separators alone
/// represent zero.
trait RuintDigits: Sized {
  fn read_ruint(digits: &[u8], radix: u32) -> Result<Self, ParseIntError>;
}

impl<B: FitsBits<R>, R: UintRepr> RuintDigits for Uint<B, R> {
  #[inline]
  fn read_ruint(digits: &[u8], radix: u32) -> Result<Self, ParseIntError> {
    <R as UintCore>::read_ruint(digits, radix, B::U32, Token::with_heap(R::HEAP)).map(Self::wrap)
  }
}

impl<B: FitsBits<R::Integer>, R: NonZeroUintRepr> RuintDigits for NonZeroUint<B, R> {
  #[inline]
  fn read_ruint(digits: &[u8], radix: u32) -> Result<Self, ParseIntError> {
    let value = <<R::Integer as UintCore>::Inline as UintCore>::read_ruint(
      digits,
      radix,
      B::U32,
      Token::with_heap(<R::Integer as UintCore>::HEAP),
    )?;
    if value.is_zero(Token::new()) {
      return Err(parse_errors::ZERO);
    }
    let repr = <R::Integer as UintCore>::from_inline(&value, Token::new());
    Ok(<Self as Parts>::known(Uint::wrap(repr)))
  }
}

macro_rules! native_ruint {
  ($($native:ident),+ $(,)?) => {$(
    impl RuintDigits for $native {
      #[inline]
      fn read_ruint(digits: &[u8], radix: u32) -> Result<Self, ParseIntError> {
        <$native as UintCore>::read_ruint(digits, radix, $native::BITS, Token::new())
      }
    }

    impl RuintDigits for NonZero<$native> {
      #[inline]
      fn read_ruint(digits: &[u8], radix: u32) -> Result<Self, ParseIntError> {
        let n = <$native as RuintDigits>::read_ruint(digits, radix)?;
        NonZero::new(n).ok_or(parse_errors::ZERO)
      }
    }
  )+};
}

native_ruint!(u8, u16, u32, u64, u128);

/// Parses `text` as a prefixed-radix number for any [`RuintDigits`] type.
#[inline]
fn parse_prefixed_digits<T: RuintDigits>(text: &[u8]) -> Result<T, ParseNumberError> {
  let (digits, radix, start) = split_prefixed(text);
  match T::read_ruint(digits, radix) {
    Ok(value) => Ok(value),
    Err(err) => Err(reject_prefixed(digits, radix, start, err)),
  }
}

impl<B: FitsBits<R>, R: UintRepr> QuantityText for Uint<B, R> {
  const MAX_QUANTITY_LEN: usize = quantity_len_from_bits(B::U32);

  #[inline]
  fn from_quantity(text: &[u8]) -> Result<Self, ParseNumberError> {
    let digits = match text {
      [b'0', b'x' | b'X', digits @ ..] => digits,
      _ => return Err(reject_quantity(text, B::U32)),
    };
    match digits {
      [b'0'] => return Ok(Self::wrap(<R as UintCore>::zero(Token::new()))),
      [] | [b'0', _, ..] => return Err(reject_quantity(text, B::U32)),
      _ => {}
    }
    if digits.len() as u64 > u64::from(B::U32.div_ceil(4)) {
      return Err(reject_quantity(text, B::U32));
    }
    match <R as UintCore>::read_hex_digits(digits, B::U32, Token::new()) {
      Ok(repr) => Ok(Self::wrap(repr)),
      Err(_) => Err(reject_quantity(text, B::U32)),
    }
  }

  #[inline]
  fn from_prefixed(text: &[u8]) -> Result<Self, ParseNumberError> {
    parse_prefixed_digits(text)
  }

  #[inline]
  fn quantity_len(&self) -> usize {
    let bit_len = B::U32 - <R as UintCore>::leading_zeros_bits(&self.repr, B::U32, Token::new());
    quantity_len_from_bits(bit_len)
  }

  #[inline]
  fn write_quantity<'b>(&self, buf: &'b mut [u8]) -> Option<&'b str> {
    let digits = self.quantity_len() - 2;
    write_hex_text(
      B::U32,
      digits,
      |index| <R as UintCore>::word(&self.repr, index, Token::new()),
      buf,
    )
  }
}

impl<B: FitsBits<R::Integer>, R: NonZeroUintRepr> QuantityText for NonZeroUint<B, R> {
  const MAX_QUANTITY_LEN: usize = quantity_len_from_bits(B::U32);

  #[inline]
  fn from_quantity(text: &[u8]) -> Result<Self, ParseNumberError> {
    let digits = match text {
      [b'0', b'x' | b'X', digits @ ..] => digits,
      _ => return Err(reject_quantity(text, B::U32)),
    };
    match digits {
      [b'0'] => return Err(ParseNumberError::new(ParseNumberErrorKind::Zero, 2)),
      [] | [b'0', _, ..] => return Err(reject_quantity(text, B::U32)),
      _ => {}
    }
    if digits.len() as u64 > u64::from(B::U32.div_ceil(4)) {
      return Err(reject_quantity(text, B::U32));
    }
    match <<R::Integer as UintCore>::Inline as UintCore>::read_hex_digits(
      digits,
      B::U32,
      Token::new(),
    ) {
      Ok(value) => {
        if value.is_zero(Token::new()) {
          Err(ParseNumberError::new(ParseNumberErrorKind::Zero, 2))
        } else {
          let repr = <R::Integer as UintCore>::from_inline(&value, Token::new());
          Ok(<Self as Parts>::known(Uint::wrap(repr)))
        }
      }
      Err(_) => Err(reject_quantity(text, B::U32)),
    }
  }

  #[inline]
  fn from_prefixed(text: &[u8]) -> Result<Self, ParseNumberError> {
    parse_prefixed_digits(text)
  }

  #[inline]
  fn quantity_len(&self) -> usize {
    <Uint<B, R::Integer> as QuantityText>::quantity_len(&*Parts::integer(self))
  }

  #[inline]
  fn write_quantity<'b>(&self, buf: &'b mut [u8]) -> Option<&'b str> {
    <Uint<B, R::Integer> as QuantityText>::write_quantity(&*Parts::integer(self), buf)
  }
}

macro_rules! native_quantity_text {
  ($($native:ident),+ $(,)?) => {$(
    impl QuantityText for $native {
      const MAX_QUANTITY_LEN: usize = quantity_len_from_bits($native::BITS);

      #[inline]
      fn from_quantity(text: &[u8]) -> Result<Self, ParseNumberError> {
        let digits = match text {
          [b'0', b'x' | b'X', digits @ ..] => digits,
          _ => return Err(reject_quantity(text, $native::BITS)),
        };
        match digits {
          [b'0'] => return Ok(0),
          [] | [b'0', _, ..] => return Err(reject_quantity(text, $native::BITS)),
          _ => {}
        }
        if digits.len() as u64 > u64::from($native::BITS.div_ceil(4)) {
          return Err(reject_quantity(text, $native::BITS));
        }
        match <$native as UintCore>::read_hex_digits(digits, $native::BITS, Token::new()) {
          Ok(value) => Ok(value),
          Err(_) => Err(reject_quantity(text, $native::BITS)),
        }
      }

      #[inline]
      fn from_prefixed(text: &[u8]) -> Result<Self, ParseNumberError> {
        parse_prefixed_digits(text)
      }

      #[inline]
      fn quantity_len(&self) -> usize {
        quantity_len_from_bits($native::BITS - self.leading_zeros())
      }

      #[inline]
      fn write_quantity<'b>(&self, buf: &'b mut [u8]) -> Option<&'b str> {
        let digits = self.quantity_len() - 2;
        write_hex_text($native::BITS, digits, |index| IntegerBytes::word(self, index), buf)
      }
    }

    impl QuantityText for NonZero<$native> {
      const MAX_QUANTITY_LEN: usize = <$native as QuantityText>::MAX_QUANTITY_LEN;

      #[inline]
      fn from_quantity(text: &[u8]) -> Result<Self, ParseNumberError> {
        let value = <$native as QuantityText>::from_quantity(text)?;
        NonZero::new(value).ok_or_else(|| ParseNumberError::new(ParseNumberErrorKind::Zero, 2))
      }

      #[inline]
      fn from_prefixed(text: &[u8]) -> Result<Self, ParseNumberError> {
        parse_prefixed_digits(text)
      }

      #[inline]
      fn quantity_len(&self) -> usize {
        <$native as QuantityText>::quantity_len(&self.get())
      }

      #[inline]
      fn write_quantity<'b>(&self, buf: &'b mut [u8]) -> Option<&'b str> {
        <$native as QuantityText>::write_quantity(&self.get(), buf)
      }
    }
  )+};
}

native_quantity_text!(u8, u16, u32, u64, u128);

impl<B: FitsBits<R>, R: UintRepr> FixedHexText for Uint<B, R> {
  const FIXED_HEX_LEN: usize = fixed_hex_len(B::U32);

  #[inline]
  fn from_fixed_hex(text: &[u8]) -> Result<Self, ParseNumberError> {
    let digits = check_fixed_hex_digits(text, B::U32)?;
    Ok(Self::wrap(<R as UintCore>::from_words(
      |index| hex_word(digits, index),
      B::U32,
      Token::new(),
    )))
  }

  #[inline]
  fn write_fixed_hex<'b>(&self, buf: &'b mut [u8]) -> Option<&'b str> {
    write_hex_text(
      B::U32,
      Self::FIXED_HEX_LEN - 2,
      |index| <R as UintCore>::word(&self.repr, index, Token::new()),
      buf,
    )
  }
}

impl<B: FitsBits<R>, R: IntRepr> FixedHexText for Int<B, R> {
  const FIXED_HEX_LEN: usize = fixed_hex_len(B::U32);

  #[inline]
  fn from_fixed_hex(text: &[u8]) -> Result<Self, ParseNumberError> {
    let digits = check_fixed_hex_digits(text, B::U32)?;
    Ok(Self::wrap(<R as IntCore>::from_words(
      |index| hex_word(digits, index),
      B::U32,
      Token::new(),
    )))
  }

  #[inline]
  fn write_fixed_hex<'b>(&self, buf: &'b mut [u8]) -> Option<&'b str> {
    write_hex_text(
      B::U32,
      Self::FIXED_HEX_LEN - 2,
      |index| <R as IntCore>::word(&self.repr, index, Token::new()),
      buf,
    )
  }
}

impl<B: FitsBits<R::Integer>, R: NonZeroUintRepr> FixedHexText for NonZeroUint<B, R> {
  const FIXED_HEX_LEN: usize = fixed_hex_len(B::U32);

  #[inline]
  fn from_fixed_hex(text: &[u8]) -> Result<Self, ParseNumberError> {
    let digits = check_fixed_hex_digits(text, B::U32)?;
    let value = <<R::Integer as UintCore>::Inline as UintCore>::from_words(
      |index| hex_word(digits, index),
      B::U32,
      Token::new(),
    );
    if value.is_zero(Token::new()) {
      return Err(ParseNumberError::new(ParseNumberErrorKind::Zero, 2));
    }
    let repr = <R::Integer as UintCore>::from_inline(&value, Token::new());
    Ok(<Self as Parts>::known(Uint::wrap(repr)))
  }

  #[inline]
  fn write_fixed_hex<'b>(&self, buf: &'b mut [u8]) -> Option<&'b str> {
    <Uint<B, R::Integer> as FixedHexText>::write_fixed_hex(&*Parts::integer(self), buf)
  }
}

impl<B: FitsBits<R::Integer>, R: NonZeroIntRepr> FixedHexText for NonZeroInt<B, R> {
  const FIXED_HEX_LEN: usize = fixed_hex_len(B::U32);

  #[inline]
  fn from_fixed_hex(text: &[u8]) -> Result<Self, ParseNumberError> {
    let digits = check_fixed_hex_digits(text, B::U32)?;
    let value = <<R::Integer as IntCore>::Inline as IntCore>::from_words(
      |index| hex_word(digits, index),
      B::U32,
      Token::new(),
    );
    if value.is_zero(Token::new()) {
      return Err(ParseNumberError::new(ParseNumberErrorKind::Zero, 2));
    }
    let repr = <R::Integer as IntCore>::from_inline(&value, Token::new());
    Ok(<Self as Parts>::known(Int::wrap(repr)))
  }

  #[inline]
  fn write_fixed_hex<'b>(&self, buf: &'b mut [u8]) -> Option<&'b str> {
    <Int<B, R::Integer> as FixedHexText>::write_fixed_hex(&*Parts::integer(self), buf)
  }
}

impl<B: FitsBits<R>, R: UintRepr> FixedHexText for FixedBits<B, R> {
  const FIXED_HEX_LEN: usize = fixed_hex_len(B::U32);

  #[inline]
  fn from_fixed_hex(text: &[u8]) -> Result<Self, ParseNumberError> {
    <Uint<B, R> as FixedHexText>::from_fixed_hex(text).map(Self::from_uint)
  }

  #[inline]
  fn write_fixed_hex<'b>(&self, buf: &'b mut [u8]) -> Option<&'b str> {
    <Uint<B, R> as FixedHexText>::write_fixed_hex(self.as_uint(), buf)
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> FixedHexText for FixedBytes<B, R> {
  const FIXED_HEX_LEN: usize = fixed_hex_len(B::U32);

  #[inline]
  fn from_fixed_hex(text: &[u8]) -> Result<Self, ParseNumberError> {
    let digits = check_fixed_hex_digits(text, B::U32)?;
    Ok(Self::wrap(<R as BytesCore>::from_le_words(
      |index| hex_word(digits, index),
      B::U32,
      Token::new(),
    )))
  }

  #[inline]
  fn write_fixed_hex<'b>(&self, buf: &'b mut [u8]) -> Option<&'b str> {
    write_hex_text(
      B::U32,
      Self::FIXED_HEX_LEN - 2,
      |index| <R as BytesCore>::le_word(&self.repr, index, B::U32, Token::new()),
      buf,
    )
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> FixedHexText for FixedHash<B, R> {
  const FIXED_HEX_LEN: usize = fixed_hex_len(B::U32);

  #[inline]
  fn from_fixed_hex(text: &[u8]) -> Result<Self, ParseNumberError> {
    <FixedBytes<B, R> as FixedHexText>::from_fixed_hex(text).map(Self::from_fixed_bytes)
  }

  #[inline]
  fn write_fixed_hex<'b>(&self, buf: &'b mut [u8]) -> Option<&'b str> {
    <FixedBytes<B, R> as FixedHexText>::write_fixed_hex(&self.bytes, buf)
  }
}

macro_rules! native_fixed_hex_text {
  ($($native:ident),+ $(,)?) => {$(
    impl FixedHexText for $native {
      const FIXED_HEX_LEN: usize = fixed_hex_len($native::BITS);

      #[inline]
      fn from_fixed_hex(text: &[u8]) -> Result<Self, ParseNumberError> {
        let digits = check_fixed_hex_digits(text, $native::BITS)?;
        Ok(crate::width::u128_of_words(|index| hex_word(digits, index), $native::BITS) as $native)
      }

      #[inline]
      fn write_fixed_hex<'b>(&self, buf: &'b mut [u8]) -> Option<&'b str> {
        write_hex_text(
          $native::BITS,
          Self::FIXED_HEX_LEN - 2,
          |index| IntegerBytes::word(self, index),
          buf,
        )
      }
    }

    impl FixedHexText for NonZero<$native> {
      const FIXED_HEX_LEN: usize = <$native as FixedHexText>::FIXED_HEX_LEN;

      #[inline]
      fn from_fixed_hex(text: &[u8]) -> Result<Self, ParseNumberError> {
        let value = <$native as FixedHexText>::from_fixed_hex(text)?;
        NonZero::new(value).ok_or_else(|| ParseNumberError::new(ParseNumberErrorKind::Zero, 2))
      }

      #[inline]
      fn write_fixed_hex<'b>(&self, buf: &'b mut [u8]) -> Option<&'b str> {
        <$native as FixedHexText>::write_fixed_hex(&self.get(), buf)
      }
    }
  )+};
}

native_fixed_hex_text!(u8, u16, u32, u64, u128, i8, i16, i32, i64, i128);
