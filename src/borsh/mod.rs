//! Fixed-size `borsh` (`1`, `no_std` + `alloc`) serialization and deserialization for karat's
//! types.
//!
//! All encodings are deterministic, length-prefix-free, and storage-independent (inline and heap
//! storages produce identical wire bytes):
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
//! - [`Rounded`], [`Wrapping`], and [`Saturating`]: transparent delegation to the inner value.
//! - [`RoundingMode`]: deterministic single-byte discriminant `0..=7` (`Up = 0` .. `Up05 = 7`).

extern crate alloc;

use self::alloc::vec;
use ::borsh::{BorshDeserialize, BorshSerialize, io};

use crate::{
  BytesRepr, Decimal, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedHash, Int, IntRepr, Layout,
  NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr, Rounded, RoundingMode, Saturating,
  Scaled, Storage, Uint, UintRepr, Wrapping,
  integer::{Parts, byte_count},
  layout::{InlineCore, Token},
  width::{IntCore, UintCore},
};

/// Maximum byte width serialized or deserialized via a stack buffer without touching the heap.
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

/// Reads `len` wire bytes (on the stack up to [`STACK_BUF`] bytes, or into a `Vec` for wider
/// types) and passes the slice to `parse`.
#[inline]
fn read_borsh_bytes<R: io::Read, T>(
  reader: &mut R,
  len: usize,
  parse: impl FnOnce(&[u8]) -> io::Result<T>,
) -> io::Result<T> {
  if len == 0 {
    parse(&[])
  } else if len <= STACK_BUF {
    let mut buf = [0u8; STACK_BUF];
    let slice = &mut buf[..len];
    read_exact_borsh(reader, slice)?;
    parse(slice)
  } else {
    let mut buf = vec![0u8; len];
    read_exact_borsh(reader, &mut buf)?;
    parse(&buf)
  }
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
  /// Writes the exact `BYTES` canonical big-endian wire bytes with no length prefix.
  #[inline]
  fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
    let bytes = byte_count(B::U32);
    if bytes == 0 {
      return Ok(());
    }
    if let Some(slice) = self.repr.as_be_slice(B::U32, Token::new()) {
      return writer.write_all(slice);
    }
    if bytes <= STACK_BUF {
      let mut buf = [0u8; STACK_BUF];
      let slice = &mut buf[..bytes];
      self.repr.write_be_bytes(slice, Token::new());
      writer.write_all(slice)
    } else {
      write_streamed(writer, bytes, |index| {
        self.repr.be_byte_at(index, B::U32, Token::new())
      })
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshDeserialize for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  /// Reads exact `BYTES` big-endian wire bytes, rejecting non-zero bits at or above `Bits` with
  /// `ErrorKind::InvalidData`.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    let bytes = byte_count(B::U32);
    read_borsh_bytes(reader, bytes, |slice| {
      Self::try_from_slice(slice).map_err(|_| invalid_bits())
    })
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshSerialize for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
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
  /// Reads exact `BYTES` little-endian wire bytes, rejecting non-zero bits at or above `Bits`
  /// with `ErrorKind::InvalidData`.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    let bytes = byte_count(B::U32);
    read_borsh_bytes(reader, bytes, |slice| {
      R::checked_read_bytes(slice, false, B::U32, Token::new())
        .map(Self::wrap)
        .ok_or_else(invalid_bits)
    })
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshSerialize for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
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
  /// Reads exact `BYTES` two's-complement little-endian wire bytes, rejecting non-sign-extended
  /// unused high bits with `ErrorKind::InvalidData`.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    let bytes = byte_count(B::U32);
    read_borsh_bytes(reader, bytes, |slice| {
      R::checked_read_bytes(slice, false, B::U32, Token::new())
        .map(Self::wrap)
        .ok_or_else(invalid_bits)
    })
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshSerialize for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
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
  /// Reads exact `BYTES` little-endian wire bytes, rejecting non-zero unused high bits and zero
  /// with `ErrorKind::InvalidData` before allocating any heap storage.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    let bytes = byte_count(B::U32);
    read_borsh_bytes(reader, bytes, |slice| {
      let inline = <<R::Integer as UintCore>::Inline as UintCore>::checked_read_bytes(
        slice,
        false,
        B::U32,
        Token::new(),
      )
      .ok_or_else(invalid_bits)?;
      if inline.is_zero(Token::new()) {
        return Err(invalid_zero());
      }
      let repr = <R::Integer as UintCore>::from_inline(inline, Token::new());
      Ok(Self::known(Uint::wrap(repr)))
    })
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshSerialize for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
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
  /// Reads exact `BYTES` two's-complement little-endian wire bytes, rejecting non-sign-extended
  /// unused high bits and zero with `ErrorKind::InvalidData` before allocating any heap storage.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    let bytes = byte_count(B::U32);
    read_borsh_bytes(reader, bytes, |slice| {
      let inline = <<R::Integer as IntCore>::Inline as IntCore>::checked_read_bytes(
        slice,
        false,
        B::U32,
        Token::new(),
      )
      .ok_or_else(invalid_bits)?;
      if inline.is_zero(Token::new()) {
        return Err(invalid_zero());
      }
      let repr = <R::Integer as IntCore>::from_inline(inline, Token::new());
      Ok(Self::known(Int::wrap(repr)))
    })
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<B, R> BorshSerialize for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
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
  /// Reads exact `BYTES` little-endian wire bytes, rejecting non-zero bits at or above `Bits`
  /// with `ErrorKind::InvalidData`.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    Uint::<B, R>::deserialize_reader(reader).map(Self::from_uint)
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
