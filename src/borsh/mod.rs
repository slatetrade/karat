//! `borsh` (`1`, `no_std` + `alloc`) serialization and deserialization for karat's types.
//!
//! All fixed-width encodings are deterministic, length-prefix-free, and storage-independent
//! (inline and heap fixed storages of the same width produce identical wire bytes);
//! `GrowableDecimal` uses a canonical length-prefixed variable-width encoding. For
//! [`DynamicDecimal`](crate::DynamicDecimal), one `(coefficient, scale)` pair has one encoding,
//! whereas equal numeric values can have different bytes (`1.5` and `1.50`): call
//! [`normalize()`](crate::traits::VariableScale::normalize) before bytes are hashed, signed, or
//! compared.
//!
//! - [`FixedBytes`] and [`FixedHash`]: exact `BYTES` **big-endian** wire bytes (zero bytes at
//!   `Bits = U0`). Deserialization validates that unused top `8 * BYTES - Bits` bits are zero.
//! - [`Uint`], [`Int`], [`NonZeroUint`], [`NonZeroInt`], and [`FixedBits`]: exact `BYTES`
//!   **little-endian** wire bytes (zero bytes at `Bits = U0`), matching Borsh's little-endian
//!   integer specification. Deserialization validates unused high bits (zero for unsigned types
//!   and `FixedBits`, sign-extended for `Int`) and rejects zero for `NonZero*`.
//! - [`Decimal`]: exact little-endian bytes of the canonical `R::Inline` coefficient;
//!   deserialization checks `|c| <= 10^(Integral + Fraction) - 1`.
//! - [`Scaled`]: inner decimal bytes followed by `scale: u16` in little-endian (`0..=65535`).
//! - [`DynamicDecimal`](crate::DynamicDecimal): fixed storages write the full-width little-endian
//!   coefficient, in two's complement if the storage is signed, followed by `scale: i32`
//!   little-endian (constant size); `Growable` writes `sign: u8` (`0` or `1`), `len: u32` LE, `len`
//!   little-endian magnitude bytes (non-zero last byte; zero is `sign = 0, len = 0`), then
//!   `scale: i32` LE.
//! - [`Float`]: the `ceil(BITS / 8)` bytes of its encoding, **little-endian**. A NaN is refused in
//!   both directions, and a pseudo-denormal, which is written as the normal number of its value,
//!   when it is read.
//! - [`Rounded`], [`Wrapping`], and [`Saturating`]: transparent delegation to the inner value.
//! - [`RoundingMode`]: deterministic single-byte discriminant `0..=7` (`Up = 0` .. `Up05 = 7`).

use ::borsh::{BorshDeserialize, BorshSerialize, io};

use crate::{
  BinaryFloat, BytesRepr, Decimal, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedHash, Float,
  FloatLayout, FloatRepr, Int, IntRepr, Layout, NonZeroInt, NonZeroIntRepr, NonZeroUint,
  NonZeroUintRepr, Rounded, RoundingMode, Saturating, Scaled, Storage, Uint, UintRepr, Wrapping,
  bytes::repr::sets_unused_bits,
  integer::{Parts, byte_count},
  layout::{InlineCore, Token},
  width::{IntCore, UintCore},
};

pub(crate) mod dynamic;

/// The bytes of the buffer on the stack through which an integer is written.
const STACK_BUF: usize = 256;

/// Reads exactly `buf.len()` bytes from `reader`, mapping `UnexpectedEof` to `InvalidData` to
/// match Borsh's built-in fixed-size decoders.
#[inline]
fn read_exact_borsh<R: io::Read>(reader: &mut R, buf: &mut [u8]) -> io::Result<()> {
  reader.read_exact(buf).map_err(|err| {
    if err.kind() == io::ErrorKind::UnexpectedEof {
      io::Error::new(io::ErrorKind::InvalidData, "Unexpected length of input")
    } else {
      err
    }
  })
}

/// The unsigned integer of the size of a signed storage, which holds its two's complement.
type Bits<R> = <<R as IntCore>::Inline as IntCore>::Magnitude;

/// Reads the `bits` bits of an integer, least significant byte first, into a buffer on the stack of
/// the size of `U`, and returns them as an unsigned integer. The bits above them in the last byte
/// are zero, or for a `signed` integer copies of its sign: anything else is `InvalidData`.
fn read_bits<U: UintCore, R: io::Read>(reader: &mut R, bits: u32, signed: bool) -> io::Result<U> {
  let fill = |bytes: &mut [u8]| -> io::Result<()> {
    read_exact_borsh(reader, bytes)?;
    // The buffer takes the most significant byte first.
    bytes.reverse();
    let used = bits % 8;
    if used > 0 {
      let unused = u8::MAX << used;
      let negative = signed && (bytes[0] >> (used - 1)) & 1 == 1;
      let expected = if negative { unused } else { 0 };
      if bytes[0] & unused != expected {
        return Err(invalid_bits());
      }
      bytes[0] &= !unused;
    }
    Ok(())
  };
  U::try_from_be_bytes_with(bits, fill, Token::new())
}

/// Streams `len` bytes produced by `byte_at(index)` into `writer` in [`STACK_BUF`]-byte chunks
/// without allocating.
#[cold]
fn write_streamed<W: io::Write>(
  writer: &mut W,
  len: usize,
  mut byte_at: impl FnMut(usize) -> u8,
) -> io::Result<()> {
  let mut buf = [0u8; STACK_BUF];
  let mut offset = 0usize;
  while offset < len {
    let chunk = (len - offset).min(STACK_BUF);
    for (i, slot) in buf[..chunk].iter_mut().enumerate() {
      *slot = byte_at(offset + i);
    }
    writer.write_all(&buf[..chunk])?;
    offset += chunk;
  }
  Ok(())
}

/// Returns an `InvalidData` error for non-canonical unused high bits.
#[cold]
fn invalid_bits() -> io::Error {
  io::Error::new(
    io::ErrorKind::InvalidData,
    "unused high bits violate bit-width invariant",
  )
}

/// Returns an `InvalidData` error for zero decoded into a non-zero integer.
#[cold]
fn invalid_zero() -> io::Error {
  io::Error::new(
    io::ErrorKind::InvalidData,
    "zero value for non-zero integer",
  )
}

// ============================================================================
// `FixedBytes` and `FixedHash` (big-endian wire bytes)
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshSerialize for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  const ENCODES_TO_ZERO_BYTES: bool = B::U32 == 0;

  /// Writes the exact `BYTES` canonical big-endian wire bytes with no length prefix.
  #[inline]
  fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
    if B::U32 == 0 {
      return Ok(());
    }
    self
      .repr
      .with_be_bytes(B::U32, |bytes| writer.write_all(bytes), Token::new())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshDeserialize for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  const ENCODES_TO_ZERO_BYTES: bool = B::U32 == 0;

  /// Reads exact `BYTES` big-endian wire bytes, rejecting non-zero bits at or above `Bits` with
  /// `ErrorKind::InvalidData`.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    let fill = |bytes: &mut [u8]| -> io::Result<()> {
      read_exact_borsh(reader, bytes)?;
      if sets_unused_bits(bytes, B::U32) {
        return Err(invalid_bits());
      }
      Ok(())
    };
    R::try_from_be_bytes_with(B::U32, fill, Token::new()).map(Self::wrap)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshSerialize for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  const ENCODES_TO_ZERO_BYTES: bool = B::U32 == 0;

  /// Writes the exact `BYTES` canonical big-endian wire bytes with no length prefix.
  #[inline]
  fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
    self.bytes.serialize(writer)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshDeserialize for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  const ENCODES_TO_ZERO_BYTES: bool = B::U32 == 0;

  /// Reads exact `BYTES` big-endian wire bytes, rejecting non-zero bits at or above `Bits` with
  /// `ErrorKind::InvalidData`.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    FixedBytes::<B, R>::deserialize_reader(reader).map(Self::from_fixed_bytes)
  }
}

// ============================================================================
// `Uint`, `Int`, `NonZeroUint`, `NonZeroInt`, and `FixedBits` (little-endian)
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshSerialize for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  const ENCODES_TO_ZERO_BYTES: bool = B::U32 == 0;

  /// Writes the exact `BYTES` little-endian wire bytes with no length prefix.
  #[inline]
  fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
    let bytes = byte_count(B::U32);
    if bytes == 0 {
      return Ok(());
    }
    if bytes <= STACK_BUF {
      let mut buf = [0u8; STACK_BUF];
      let slice = &mut buf[..bytes];
      self.repr.write_bytes(slice, false, Token::new());
      writer.write_all(slice)
    } else {
      write_streamed(writer, bytes, |index| {
        self.repr.byte_at(index, Token::new())
      })
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshDeserialize for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  const ENCODES_TO_ZERO_BYTES: bool = B::U32 == 0;

  /// Reads exact `BYTES` little-endian wire bytes, rejecting non-zero bits at or above `Bits`
  /// with `ErrorKind::InvalidData`.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    read_bits::<R, _>(reader, B::U32, false).map(Self::wrap)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshSerialize for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  const ENCODES_TO_ZERO_BYTES: bool = B::U32 == 0;

  /// Writes the exact `BYTES` two's-complement little-endian wire bytes with no length prefix.
  #[inline]
  fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
    let bytes = byte_count(B::U32);
    if bytes == 0 {
      return Ok(());
    }
    if bytes <= STACK_BUF {
      let mut buf = [0u8; STACK_BUF];
      let slice = &mut buf[..bytes];
      self.repr.write_bytes(slice, false, Token::new());
      writer.write_all(slice)
    } else {
      write_streamed(writer, bytes, |index| {
        self.repr.byte_at(index, Token::new())
      })
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshDeserialize for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  const ENCODES_TO_ZERO_BYTES: bool = B::U32 == 0;

  /// Reads exact `BYTES` two's-complement little-endian wire bytes, rejecting non-sign-extended
  /// unused high bits with `ErrorKind::InvalidData`.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    let bits = read_bits::<Bits<R>, _>(reader, B::U32, true)?;
    let word = |index| bits.word(index, Token::new());
    Ok(Self::wrap(R::from_words(word, B::U32, Token::new())))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshSerialize for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  const ENCODES_TO_ZERO_BYTES: bool = B::U32 == 0;

  /// Writes the exact `BYTES` little-endian wire bytes of the underlying unsigned integer.
  #[inline]
  fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
    self.integer().serialize(writer)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshDeserialize for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  const ENCODES_TO_ZERO_BYTES: bool = B::U32 == 0;

  /// Reads exact `BYTES` little-endian wire bytes, rejecting non-zero unused high bits and zero
  /// with `ErrorKind::InvalidData` before allocating any heap storage.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    let inline = read_bits::<<R::Integer as UintCore>::Inline, _>(reader, B::U32, false)?;
    if inline.is_zero(Token::new()) {
      return Err(invalid_zero());
    }
    let repr = <R::Integer as UintCore>::from_inline(&inline, Token::new());
    Ok(Self::known(Uint::wrap(repr)))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshSerialize for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  const ENCODES_TO_ZERO_BYTES: bool = B::U32 == 0;

  /// Writes the exact `BYTES` two's-complement little-endian wire bytes of the underlying signed
  /// integer.
  #[inline]
  fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
    self.integer().serialize(writer)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshDeserialize for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  const ENCODES_TO_ZERO_BYTES: bool = B::U32 == 0;

  /// Reads exact `BYTES` two's-complement little-endian wire bytes, rejecting non-sign-extended
  /// unused high bits and zero with `ErrorKind::InvalidData` before allocating any heap storage.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    let bits = read_bits::<Bits<R::Integer>, _>(reader, B::U32, true)?;
    if bits.is_zero(Token::new()) {
      return Err(invalid_zero());
    }
    let word = |index| bits.word(index, Token::new());
    let repr = <R::Integer as IntCore>::from_words(word, B::U32, Token::new());
    Ok(Self::known(Int::wrap(repr)))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshSerialize for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  const ENCODES_TO_ZERO_BYTES: bool = B::U32 == 0;

  /// Writes the exact `BYTES` little-endian wire bytes of the underlying bit array.
  #[inline]
  fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
    self.as_uint().serialize(writer)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshDeserialize for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  const ENCODES_TO_ZERO_BYTES: bool = B::U32 == 0;

  /// Reads exact `BYTES` little-endian wire bytes, rejecting non-zero bits at or above `Bits`
  /// with `ErrorKind::InvalidData`.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    Uint::<B, R>::deserialize_reader(reader).map(Self::from_uint)
  }
}

// ============================================================================
// `Float` (little-endian)
// ============================================================================

/// Returns an `InvalidData` error for a NaN, or for an encoding that is not the one of its value.
#[cold]
fn invalid_float(message: &'static str) -> io::Error {
  io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<E, M, C, R> BorshSerialize for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// Writes the `ceil(BITS / 8)` bytes of the encoding, least significant byte first. A NaN is
  /// `ErrorKind::InvalidData`, as for `f32`, and a pseudo-denormal is written as the normal number
  /// of its value.
  #[inline]
  fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
    if BinaryFloat::is_nan(self) {
      return Err(invalid_float(
        "For portability reasons we do not allow to serialize NaNs.",
      ));
    }
    let value = if BinaryFloat::is_canonical(self) {
      *self
    } else {
      BinaryFloat::round_from(*self, RoundingMode::HalfEven)
    };
    let word = value.repr.word(Token::new());
    writer.write_all(&word.to_le_bytes()[..byte_count(<Self as BinaryFloat>::BITS)])
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<E, M, C, R> BorshDeserialize for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// Reads the `ceil(BITS / 8)` bytes of the encoding, least significant byte first, and rejects
  /// with `ErrorKind::InvalidData` all that no float writes: a NaN, bits at or above `BITS`, and a
  /// pseudo-denormal.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    let word = read_bits::<u128, _>(reader, <Self as BinaryFloat>::BITS, false)?;
    let value = Self::wrap(R::from_word(word, Token::new()));
    if BinaryFloat::is_nan(&value) {
      return Err(invalid_float(
        "For portability reasons we do not allow to deserialize NaNs.",
      ));
    }
    if !BinaryFloat::is_canonical(&value) {
      return Err(invalid_float(
        "non-canonical encoding of a floating-point number",
      ));
    }
    Ok(value)
  }
}

// ============================================================================
// `Decimal`, `Scaled`, `Rounded`, `Wrapping`, `Saturating`, and `RoundingMode`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<I, F, R> BorshSerialize for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Writes the canonical little-endian bytes of the underlying `R::Inline` coefficient.
  #[inline]
  fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
    self
      .repr
      .twin(Token::new())
      .borsh_serialize(writer, Token::new())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<I, F, R> BorshDeserialize for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Reads the canonical little-endian coefficient and rejects values outside
  /// `|c| <= 10^(Integral + Fraction) - 1` with `ErrorKind::InvalidData`.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    let coeff = <R::Inline as InlineCore>::borsh_deserialize(reader, Token::new())?;
    if coeff.within_layout::<(I, F), R>(Token::new()) {
      Ok(Self::from_coeff(R::from_twin(coeff, Token::new())))
    } else {
      Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "decimal coefficient out of range",
      ))
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<D> BorshSerialize for Scaled<D>
where
  D: BorshSerialize,
{
  /// Writes the inner decimal's Borsh bytes followed by `scale: u16` in little-endian.
  #[inline]
  fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
    self.value().serialize(writer)?;
    self.scale().serialize(writer)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<D> BorshDeserialize for Scaled<D>
where
  D: BorshDeserialize,
{
  /// Reads and validates the inner decimal followed by `scale: u16` in little-endian.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    let value = D::deserialize_reader(reader)?;
    let scale = u16::deserialize_reader(reader)?;
    Ok(Self::new(value, scale))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<D, P> BorshSerialize for Rounded<D, P>
where
  D: BorshSerialize,
{
  const ENCODES_TO_ZERO_BYTES: bool = D::ENCODES_TO_ZERO_BYTES;

  /// Transparently writes the wrapped decimal.
  #[inline]
  fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
    self.as_inner().serialize(writer)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<D, P> BorshDeserialize for Rounded<D, P>
where
  D: BorshDeserialize,
{
  const ENCODES_TO_ZERO_BYTES: bool = D::ENCODES_TO_ZERO_BYTES;

  /// Transparently reads the wrapped decimal.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    D::deserialize_reader(reader).map(Self::new)
  }
}

macro_rules! wrapper_borsh {
  ($($wrapper:ident),+ $(,)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
    impl<T> BorshSerialize for $wrapper<T>
    where
      T: BorshSerialize,
    {
      const ENCODES_TO_ZERO_BYTES: bool = T::ENCODES_TO_ZERO_BYTES;

      /// Transparently writes the wrapped value.
      #[inline]
      fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
        self.0.serialize(writer)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
    impl<T> BorshDeserialize for $wrapper<T>
    where
      T: BorshDeserialize,
    {
      const ENCODES_TO_ZERO_BYTES: bool = T::ENCODES_TO_ZERO_BYTES;

      /// Transparently reads the wrapped value.
      #[inline]
      fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
        T::deserialize_reader(reader).map($wrapper)
      }
    }
  )+};
}

wrapper_borsh!(Wrapping, Saturating);

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl BorshSerialize for RoundingMode {
  /// Writes the mode as a deterministic single-byte tag (`0..=7`).
  #[inline]
  fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
    let tag: u8 = match self {
      Self::Up => 0,
      Self::Down => 1,
      Self::Ceiling => 2,
      Self::Floor => 3,
      Self::HalfUp => 4,
      Self::HalfDown => 5,
      Self::HalfEven => 6,
      Self::Up05 => 7,
    };
    tag.serialize(writer)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl BorshDeserialize for RoundingMode {
  /// Reads a deterministic single-byte tag (`0..=7`), rejecting any tag `>= 8` with
  /// `ErrorKind::InvalidData`.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    match u8::deserialize_reader(reader)? {
      0 => Ok(Self::Up),
      1 => Ok(Self::Down),
      2 => Ok(Self::Ceiling),
      3 => Ok(Self::Floor),
      4 => Ok(Self::HalfUp),
      5 => Ok(Self::HalfDown),
      6 => Ok(Self::HalfEven),
      7 => Ok(Self::Up05),
      _ => Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid rounding mode tag",
      )),
    }
  }
}
