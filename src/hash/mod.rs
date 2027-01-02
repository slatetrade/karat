//! Fixed-width cryptographic hashes and identifiers [`FixedHash<Bits, Repr>`](FixedHash) and
//! explicit abbreviated formatting ([`Abbr`]).
//!
//! [`FixedHash`] is a `#[repr(transparent)]` strong-typed wrapper over
//! [`FixedBytes<Bits, Repr>`](FixedBytes) for digests, addresses, public keys, signatures, and
//! Kademlia DHT node identifiers. It shares [`FixedBytes`]'s optimal default inline storage
//! ([`ByteWidth`]), selectable native/array/heap storages ([`BytesRepr`]), canonical zero high-bit
//! invariant, storage-independent big-endian `Ord`/`Hash`, lossless `0x` fixed-width hexadecimal
//! formatting, and strict `FromStr` parsing, while adding Kademlia helpers (`xor_distance`,
//! `common_prefix_len`), branchless equality (`ct_eq`), `into_nonzero`, `const fn
//! try_from_hex_str` / `from_hex_str`, compile-time [`h!`](crate::h) literals, and zero-allocation
//! `.abbr()` / `.abbr_bytes::<HEAD, TAIL>()` formatting.

use core::{
  borrow::{Borrow, BorrowMut},
  cmp::Ordering,
  fmt,
  hash::{Hash, Hasher},
  ops::{Add, Deref, DerefMut, Sub},
  str::FromStr,
};

use typenum::{Diff, Sum};

pub use abbr::Abbr;
#[cfg(feature = "bs58")]
pub use base58::{Base58Display, ParseBase58Error};
#[cfg(feature = "eip55")]
pub use eip55::{Eip55Address, ParseEip55Error};

use crate::{
  BitWidth, ByteWidth, ByteWidthOf, BytesRepr, BytesReprMut, ConstFixedByteSeq, FillsBytes,
  FitsBytes, FixedBits, FixedByteSeq, FixedBytes, InlineBytesRepr, ParseBytesError,
  TryFromSliceError, Uint,
  layout::Token,
  width::{LimbArray, WholeBytes},
};

mod abbr;
#[cfg(feature = "bs58")]
mod base58;
#[cfg(feature = "eip55")]
mod eip55;
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
mod heap;
mod ops;

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests;

/// A fixed-width cryptographic hash, digest, or identifier of `Bits` bits, stored in `Repr`.
///
/// `FixedHash<Bits, Repr>` is `#[repr(transparent)]` over [`FixedBytes<Bits, Repr>`](FixedBytes)
/// with zero trait bounds on the struct definition. Without an explicit `Repr`, [`ByteWidth`]
/// chooses the optimal zero-padding inline storage for `0..=65536` bits:
///
/// - `0` bits: `[u8; 0]` (zero-sized, `align = 1`);
/// - `1..=128` bits: the smallest unsigned native register (`u8`, `u16`, `u32`, `u64`, `u128`);
/// - `> 128` bits and a multiple of 64 (such as [`H256`](crate::H256) and [`H512`](crate::H512)):
///   `[u64; Bits / 64]` (MSB-first words, zero padding);
/// - `129..=8192` bits and not a multiple of 64 (such as [`H160`](crate::H160),
///   [`H264`](crate::H264), and [`H520`](crate::H520)): `[u8; ceil(Bits / 8)]` (`align = 1`, zero
///   padding, direct `&[u8; N]` access);
/// - `8193..=65536` bits and not a multiple of 64: `[u64; ceil(Bits / 64)]`.
///
/// `==` and `cmp` stop at the first difference, so their time tells where two hashes differ.
/// Compare a secret, such as a key or a tag, with [`ct_eq`](FixedByteSeq::ct_eq), which has no
/// data-dependent branch, as far as the compiler allows.
///
/// A heap storage reaches some of the operations, such as `byte` and the bit queries, through
/// [`FixedByteSeq`] alone, which must be imported there, and allocates as that of
/// [`FixedBytes`](crate::FixedBytes#heap-storages) does.
///
/// ```
/// use karat::{H160, H256, HashBytes, h};
///
/// const ZERO_ADDR: H160 = h!("0x0000000000000000000000000000000000000000");
/// const VITALIK: HashBytes<20> = h!("d8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
///
/// assert_eq!(ZERO_ADDR.into_nonzero(), None);
/// assert_eq!(VITALIK.into_nonzero(), Some(VITALIK));
/// assert!(VITALIK.ct_eq(&VITALIK));
/// assert_eq!(VITALIK.abbr().to_string(), "0xd8da6bf2..7aa96045");
/// assert_eq!(VITALIK.to_string(), "0xd8da6bf26964af9d7eed9e03e53415d37aa96045");
///
/// let a: H256 = h!("0x8000000000000000000000000000000000000000000000000000000000000000");
/// let b: H256 = h!("0x8800000000000000000000000000000000000000000000000000000000000000");
/// assert_eq!(a.common_prefix_len(&b), 4);
/// assert_eq!(a.xor_distance(&b), a ^ b);
/// ```
///
/// Bitcoin prints its block and transaction digests with the bytes reversed:
///
/// ```
/// use karat::H256;
///
/// let digest = [
///   0x6f, 0xe2, 0x8c, 0x0a, 0xb6, 0xf1, 0xb3, 0x72,
///   0xc1, 0xa6, 0xa2, 0x46, 0xae, 0x63, 0xf7, 0x4f,
///   0x93, 0x1e, 0x83, 0x65, 0xe1, 0x5a, 0x08, 0x9c,
///   0x68, 0xd6, 0x19, 0x00, 0x00, 0x00, 0x00, 0x00,
/// ];
/// let genesis = H256::from_le_bytes(digest);
/// assert_eq!(
///   genesis.to_string(),
///   "0x000000000019d6689c085ae165831e934ff763ae46a2a6c172b3f1b60a8ce26f"
/// );
/// assert_eq!(genesis.to_le_bytes(), digest);
/// ```
#[cfg_attr(
  feature = "diesel",
  derive(::diesel::expression::AsExpression, ::diesel::deserialize::FromSqlRow),
  diesel(sql_type = ::diesel::sql_types::Binary)
)]
#[repr(transparent)]
pub struct FixedHash<Bits, Repr = <Bits as ByteWidth>::Repr> {
  pub(crate) bytes: FixedBytes<Bits, Repr>,
}

/// [`FixedHash`] of `N` bytes (`8 * N` bits), using the optimal default storage (`Repr`) by
/// default.
///
/// `HashBytes<20>` is identical to [`H160`](crate::H160) (`FixedHash<U160, [u8; 20]>`) and
/// `HashBytes<32>` is identical to [`H256`](crate::H256) (`FixedHash<U256, [u64; 4]>`).
pub type HashBytes<const N: usize, Repr = <ByteWidthOf<N> as ByteWidth>::Repr> =
  FixedHash<ByteWidthOf<N>, Repr>;

/// [`FixedHash`] of `N` bytes explicitly pinned to wire-aligned `[u8; N]` storage.
pub type HashBytesArray<const N: usize> = FixedHash<ByteWidthOf<N>, [u8; N]>;

impl<B, R> FixedHash<B, R> {
  /// Wraps a [`FixedBytes<B, R>`](FixedBytes) as a `FixedHash` of the same width and storage.
  #[must_use]
  #[inline(always)]
  pub const fn from_fixed_bytes(bytes: FixedBytes<B, R>) -> Self {
    Self { bytes }
  }

  /// Borrows the underlying [`FixedBytes<B, R>`](FixedBytes).
  #[must_use]
  #[inline(always)]
  pub const fn as_fixed_bytes(&self) -> &FixedBytes<B, R> {
    &self.bytes
  }

  /// Mutably borrows the underlying [`FixedBytes<B, R>`](FixedBytes).
  #[must_use]
  #[inline(always)]
  pub const fn as_fixed_bytes_mut(&mut self) -> &mut FixedBytes<B, R> {
    &mut self.bytes
  }

  /// Unwraps `self` and returns the underlying [`FixedBytes<B, R>`](FixedBytes).
  ///
  /// On an inline `Copy` storage in a `const` context, dereference
  /// [`as_fixed_bytes`](Self::as_fixed_bytes) (`*hash.as_fixed_bytes()`).
  #[must_use]
  #[inline(always)]
  pub fn into_fixed_bytes(self) -> FixedBytes<B, R> {
    self.bytes
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> FixedHash<B, R> {
  /// The number of active bits, `Bits`.
  pub const BITS: u32 = FixedBytes::<B, R>::BITS;

  /// The number of canonical wire bytes, `ceil(Bits / 8)`.
  pub const BYTES: usize = FixedBytes::<B, R>::BYTES;

  /// Returns the [`BYTES`](Self::BYTES) canonical big-endian wire bytes in a newly allocated
  /// `Vec<u8>` (allocating nothing when `BYTES == 0`). Over words, the call holds these bytes on
  /// the stack, also for a heap storage.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[must_use]
  #[inline]
  pub fn to_vec(&self) -> std::vec::Vec<u8> {
    self.bytes.to_vec()
  }

  /// Concatenates `self` (most-significant bytes) with `tail` (least-significant bytes) at
  /// whole-byte widths, returning `FixedHash<Sum<B, B2>>` in its optimal default storage.
  #[must_use]
  #[inline]
  pub fn concat<B2, R2>(&self, tail: &FixedHash<B2, R2>) -> FixedHash<Sum<B, B2>>
  where
    B: WholeBytes + Add<B2>,
    B2: WholeBytes + FitsBytes<R2>,
    R2: BytesRepr,
    Sum<B, B2>: ByteWidth + WholeBytes,
  {
    FixedHash::from_fixed_bytes(self.bytes.concat(&tail.bytes))
  }

  /// Splits `self` at whole-byte widths into a most-significant prefix `FixedHash<B1>` and a
  /// least-significant suffix `FixedHash<B2>` where `B1 + B2 == Bits`.
  #[must_use]
  #[inline]
  pub fn split<B1, B2>(&self) -> (FixedHash<B1>, FixedHash<B2>)
  where
    B: WholeBytes,
    B1: ByteWidth + WholeBytes + Add<B2, Output = B>,
    B2: ByteWidth + WholeBytes,
  {
    let (head, tail) = self.bytes.split();
    (
      FixedHash::from_fixed_bytes(head),
      FixedHash::from_fixed_bytes(tail),
    )
  }

  /// Splits `self` at whole-byte bit offset `B1`, returning `(FixedHash<B1>, FixedHash<Diff<B,
  /// B1>>)` in their optimal default storages.
  #[must_use]
  #[inline]
  pub fn split_at<B1>(&self) -> (FixedHash<B1>, FixedHash<Diff<B, B1>>)
  where
    B: WholeBytes + Sub<B1>,
    B1: ByteWidth + WholeBytes,
    Diff<B, B1>: ByteWidth + WholeBytes,
  {
    let (head, tail) = self.bytes.split_at();
    (
      FixedHash::from_fixed_bytes(head),
      FixedHash::from_fixed_bytes(tail),
    )
  }

  /// Interprets the big-endian wire bytes of `self` as an unsigned integer [`Uint<B>`](Uint).
  #[must_use]
  #[inline]
  pub fn to_uint_be(&self) -> Uint<B>
  where
    B: BitWidth,
  {
    self.bytes.to_uint_be()
  }

  /// Constructs a `FixedHash` from the big-endian byte value of `uint`.
  #[must_use]
  #[inline]
  pub fn from_uint_be(uint: Uint<B>) -> Self
  where
    B: BitWidth,
  {
    Self::from_fixed_bytes(FixedBytes::from_uint_be(uint))
  }

  /// Interprets the big-endian wire bytes of `self` as a [`FixedBits<B>`](FixedBits).
  #[must_use]
  #[inline]
  pub fn to_fixed_bits_be(&self) -> FixedBits<B>
  where
    B: BitWidth,
  {
    self.bytes.to_fixed_bits_be()
  }

  /// Constructs a `FixedHash` from the big-endian byte value of `bits`.
  #[must_use]
  #[inline]
  pub fn from_fixed_bits_be(bits: FixedBits<B>) -> Self
  where
    B: BitWidth,
  {
    Self::from_fixed_bytes(FixedBytes::from_fixed_bits_be(bits))
  }

  /// Interprets the bytes of `self` as an unsigned integer [`Uint<B>`](Uint) with the first byte
  /// least significant, at whole-byte widths.
  #[must_use]
  #[inline]
  pub fn to_uint_le(&self) -> Uint<B>
  where
    B: BitWidth + WholeBytes,
  {
    self.bytes.to_uint_le()
  }

  /// Constructs a `FixedHash` from the little-endian bytes of `uint`, placing the least
  /// significant byte first, at whole-byte widths.
  #[must_use]
  #[inline]
  pub fn from_uint_le(uint: Uint<B>) -> Self
  where
    B: BitWidth + WholeBytes,
  {
    Self::from_fixed_bytes(FixedBytes::from_uint_le(uint))
  }

  /// Interprets the bytes of `self` as a [`FixedBits<B>`](FixedBits) with the first byte least
  /// significant, at whole-byte widths.
  #[must_use]
  #[inline]
  pub fn to_fixed_bits_le(&self) -> FixedBits<B>
  where
    B: BitWidth + WholeBytes,
  {
    self.bytes.to_fixed_bits_le()
  }

  /// Constructs a `FixedHash` from the little-endian bytes of `bits`, placing the least
  /// significant byte first, at whole-byte widths.
  #[must_use]
  #[inline]
  pub fn from_fixed_bits_le(bits: FixedBits<B>) -> Self
  where
    B: BitWidth + WholeBytes,
  {
    Self::from_fixed_bytes(FixedBytes::from_fixed_bits_le(bits))
  }

  /// Returns the number of matching leading bits from the MSB down
  /// (`(self ^ other).leading_zeros()`, in `0..=Self::BITS`), suitable for Kademlia k-bucket
  /// routing without heap allocation.
  #[must_use]
  #[inline]
  pub fn common_prefix_len(&self, other: &Self) -> u32 {
    self
      .bytes
      .repr
      .common_prefix_len_bits(&other.bytes.repr, Self::BITS, Token::new())
  }

  /// Returns a zero-allocation abbreviated formatter showing the first 4 bytes and last 4 bytes
  /// (`0x12345678..abcdef01`) when `BYTES > 8`, or the full `0x...` hex representation when
  /// `BYTES <= 8`.
  #[must_use]
  #[inline(always)]
  pub const fn abbr(&self) -> Abbr<'_, Self> {
    Abbr::new(self)
  }

  /// Returns a zero-allocation abbreviated formatter showing the first `HEAD` bytes and last
  /// `TAIL` bytes separated by `..` when `BYTES > HEAD + TAIL`, or the full `0x...` hex
  /// representation when `BYTES <= HEAD + TAIL`.
  #[must_use]
  #[inline(always)]
  pub const fn abbr_bytes<const HEAD: usize, const TAIL: usize>(
    &self,
  ) -> Abbr<'_, Self, HEAD, TAIL> {
    Abbr::new(self)
  }
}

impl<B: FitsBytes<R>, R: InlineBytesRepr> FixedHash<B, R> {
  /// All zero bits.
  pub const ZERO: Self = Self::from_fixed_bytes(FixedBytes::ZERO);
}

/// Emits the methods that the register and the array storages share as inherent `const fn`s of the
/// inline storage `$repr`, each through that of [`FixedBytes`].
macro_rules! common_fixed_hash_const_methods {
  ($repr:ty) => {
    /// Copies the [`BYTES`](Self::BYTES) canonical big-endian wire bytes into `dst`.
    ///
    /// # Panics
    ///
    /// Panics if `dst.len() != Self::BYTES`, leaving `dst` unchanged.
    #[inline]
    #[track_caller]
    pub const fn copy_be_bytes_to(&self, dst: &mut [u8]) {
      self.bytes.copy_be_bytes_to(dst);
    }

    /// Copies the [`BYTES`](Self::BYTES) canonical big-endian wire bytes into `dst`, returning
    /// [`TryFromSliceError::Length`] without modifying `dst` if `dst.len() != Self::BYTES`.
    #[inline]
    pub const fn try_copy_be_bytes_to(&self, dst: &mut [u8]) -> Result<(), TryFromSliceError> {
      self.bytes.try_copy_be_bytes_to(dst)
    }

    /// Copies the [`BYTES`](Self::BYTES) canonical bytes in little-endian order into `dst`.
    ///
    /// # Panics
    ///
    /// Panics if `dst.len() != Self::BYTES`, leaving `dst` unchanged.
    #[inline]
    #[track_caller]
    pub const fn copy_le_bytes_to(&self, dst: &mut [u8]) {
      self.bytes.copy_le_bytes_to(dst);
    }

    /// Copies the [`BYTES`](Self::BYTES) canonical bytes in little-endian order into `dst`,
    /// returning [`TryFromSliceError::Length`] without modifying `dst` if `dst.len() !=
    /// Self::BYTES`.
    #[inline]
    pub const fn try_copy_le_bytes_to(&self, dst: &mut [u8]) -> Result<(), TryFromSliceError> {
      self.bytes.try_copy_le_bytes_to(dst)
    }

    /// Constructs a hash from an exact-length big-endian wire byte slice.
    ///
    /// # Errors
    ///
    /// Returns [`TryFromSliceError::Length`] if `slice.len() != Self::BYTES`, or
    /// [`TryFromSliceError::Overflow`] if any bit above `Bits` is non-zero.
    #[inline]
    pub const fn try_from_slice(slice: &[u8]) -> Result<Self, TryFromSliceError> {
      match FixedBytes::<B, $repr>::try_from_slice(slice) {
        Ok(bytes) => Ok(Self::from_fixed_bytes(bytes)),
        Err(err) => Err(err),
      }
    }

    /// Left-pads `slice` with leading zero bytes to [`BYTES`](Self::BYTES) bytes at whole-byte
    /// widths, placing `slice` at the least-significant end.
    ///
    /// Returns `None` if `slice.len() > Self::BYTES`.
    #[must_use]
    #[inline]
    pub const fn left_padding_from(slice: &[u8]) -> Option<Self>
    where
      B: WholeBytes,
    {
      match FixedBytes::<B, $repr>::left_padding_from(slice) {
        Some(bytes) => Some(Self::from_fixed_bytes(bytes)),
        None => None,
      }
    }

    /// Right-pads `slice` with trailing zero bytes to [`BYTES`](Self::BYTES) bytes at whole-byte
    /// widths, placing `slice` at the most-significant end.
    ///
    /// Returns `None` if `slice.len() > Self::BYTES`.
    #[must_use]
    #[inline]
    pub const fn right_padding_from(slice: &[u8]) -> Option<Self>
    where
      B: WholeBytes,
    {
      match FixedBytes::<B, $repr>::right_padding_from(slice) {
        Some(bytes) => Some(Self::from_fixed_bytes(bytes)),
        None => None,
      }
    }

    /// Returns canonical big-endian wire byte `index` (`0` is the most significant byte).
    ///
    /// # Panics
    ///
    /// Panics if `index >= Self::BYTES`, reporting the caller.
    #[must_use]
    #[inline]
    #[track_caller]
    pub const fn byte(&self, index: usize) -> u8 {
      self.bytes.byte(index)
    }

    /// Returns the bit at `index` (`0` is least significant, `Bits - 1` is most significant), or
    /// `false` if `index >= Bits`.
    #[must_use]
    #[inline]
    pub const fn bit(&self, index: u32) -> bool {
      self.bytes.bit(index)
    }

    /// Sets the bit at `index` (`0` = LSB) to `value` in place.
    ///
    /// # Panics
    ///
    /// Panics if `index >= Self::BITS`, reporting the caller.
    #[inline]
    #[track_caller]
    pub const fn set_bit(&mut self, index: u32, value: bool) {
      self.bytes.set_bit(index, value);
    }

    /// Returns the number of one bits in `self`.
    #[must_use]
    #[inline]
    pub const fn count_ones(&self) -> u32 {
      self.bytes.count_ones()
    }

    /// Returns the number of zero bits in the `Bits` active bits of `self`.
    #[must_use]
    #[inline]
    pub const fn count_zeros(&self) -> u32 {
      self.bytes.count_zeros()
    }

    /// Returns the number of leading zero bits from the MSB (`Bits - 1`) down, or `Bits` when
    /// `self` is all zeros.
    #[must_use]
    #[inline]
    pub const fn leading_zeros(&self) -> u32 {
      self.bytes.leading_zeros()
    }

    /// Returns the number of trailing zero bits from the LSB (`0`) up, or `Bits` when `self` is
    /// all zeros.
    #[must_use]
    #[inline]
    pub const fn trailing_zeros(&self) -> u32 {
      self.bytes.trailing_zeros()
    }

    /// Returns the number of leading one bits from the MSB (`Bits - 1`) down.
    #[must_use]
    #[inline]
    pub const fn leading_ones(&self) -> u32 {
      self.bytes.leading_ones()
    }

    /// Returns the number of trailing one bits from the LSB (`0`) up.
    #[must_use]
    #[inline]
    pub const fn trailing_ones(&self) -> u32 {
      self.bytes.trailing_ones()
    }

    /// Returns the index (`0..Bits`) of the most significant one bit, or `None` if `self` is
    /// zero.
    #[must_use]
    #[inline]
    pub const fn highest_one(&self) -> Option<u32> {
      self.bytes.highest_one()
    }

    /// Returns the index (`0..Bits`) of the least significant one bit, or `None` if `self` is
    /// zero.
    #[must_use]
    #[inline]
    pub const fn lowest_one(&self) -> Option<u32> {
      self.bytes.lowest_one()
    }

    /// Reverses the order of the `Bits` active bits of `self`.
    #[must_use]
    #[inline]
    pub const fn reverse_bits(&self) -> Self {
      Self::from_fixed_bytes(self.bytes.reverse_bits())
    }

    /// Rotates the `Bits` active bits of `self` left (toward MSB) by `n` places modulo `Bits`. A
    /// place is a bit, while the `rotate_left` of a slice counts bytes.
    #[must_use]
    #[inline]
    pub const fn rotate_left(&self, n: u32) -> Self {
      Self::from_fixed_bytes(self.bytes.rotate_left(n))
    }

    /// Rotates the `Bits` active bits of `self` right (toward LSB) by `n` places modulo `Bits`. A
    /// place is a bit, while the `rotate_right` of a slice counts bytes.
    #[must_use]
    #[inline]
    pub const fn rotate_right(&self, n: u32) -> Self {
      Self::from_fixed_bytes(self.bytes.rotate_right(n))
    }

    /// Reverses the order of the [`BYTES`](Self::BYTES) bytes of `self` at whole-byte widths.
    #[must_use]
    #[inline]
    pub const fn swap_bytes(&self) -> Self
    where
      B: WholeBytes,
    {
      Self::from_fixed_bytes(self.bytes.swap_bytes())
    }
  };
}

macro_rules! native_fixed_hash_const_methods {
  ($($native:ident),+ $(,)?) => {$(
    impl<B: FitsBytes<$native>> FixedHash<B, $native> {
      /// Returns an all-zero hash.
      #[must_use]
      #[inline(always)]
      pub const fn zero() -> Self {
        Self::ZERO
      }

      /// Returns `true` if every bit is zero.
      #[must_use]
      #[inline(always)]
      pub const fn is_zero(&self) -> bool {
        self.bytes.is_zero()
      }

      /// Returns `None` if every bit is zero, or `Some(self)` otherwise.
      #[must_use]
      #[inline(always)]
      pub const fn into_nonzero(self) -> Option<Self> {
        if self.is_zero() { None } else { Some(self) }
      }

      /// Returns `true` if `self` and `other` have identical bits, comparing them without a
      /// data-dependent branch, as far as the compiler allows.
      #[must_use]
      #[inline(always)]
      pub const fn ct_eq(&self, other: &Self) -> bool {
        self.bytes.ct_eq(&other.bytes)
      }

      /// Returns the Kademlia XOR distance `self ^ other`.
      #[must_use]
      #[inline(always)]
      pub const fn xor_distance(&self, other: &Self) -> Self {
        Self::from_fixed_bytes(FixedBytes::wrap(self.bytes.repr ^ other.bytes.repr))
      }

      /// Fills every active byte with `byte` at whole-byte widths.
      #[must_use]
      #[inline]
      pub const fn repeat_byte(byte: u8) -> Self
      where
        B: WholeBytes,
      {
        Self::from_fixed_bytes(FixedBytes::<B, $native>::repeat_byte(byte))
      }

      /// Returns the [`BYTES`](Self::BYTES) canonical big-endian wire bytes as a fixed-size array.
      #[must_use]
      #[inline]
      pub const fn to_be_bytes<const M: usize>(&self) -> [u8; M]
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        self.bytes.to_be_bytes()
      }

      /// Constructs a hash from its [`BYTES`](Self::BYTES) big-endian wire bytes, returning
      /// `None` if any bit at or above `Bits` is non-zero.
      #[must_use]
      #[inline]
      pub const fn checked_from_be_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        match FixedBytes::<B, $native>::checked_from_be_bytes(bytes) {
          Some(raw) => Some(Self::from_fixed_bytes(raw)),
          None => None,
        }
      }

      /// Constructs a hash from its [`BYTES`](Self::BYTES) big-endian wire bytes at whole-byte
      /// widths.
      #[must_use]
      #[inline]
      pub const fn from_be_bytes<const M: usize>(bytes: [u8; M]) -> Self
      where
        B: WholeBytes,
        u8: LimbArray<B, Array = [u8; M]>,
      {
        Self::from_fixed_bytes(FixedBytes::<B, $native>::from_be_bytes(bytes))
      }

      /// Returns the [`BYTES`](Self::BYTES) canonical bytes in little-endian order as a fixed-size
      /// array.
      #[must_use]
      #[inline]
      pub const fn to_le_bytes<const M: usize>(&self) -> [u8; M]
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        self.bytes.to_le_bytes()
      }

      /// Constructs a hash from its [`BYTES`](Self::BYTES) little-endian bytes, returning `None`
      /// if any bit at or above `Bits` (in the last byte) is non-zero.
      #[must_use]
      #[inline]
      pub const fn checked_from_le_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        match FixedBytes::<B, $native>::checked_from_le_bytes(bytes) {
          Some(raw) => Some(Self::from_fixed_bytes(raw)),
          None => None,
        }
      }

      /// Constructs a hash from its [`BYTES`](Self::BYTES) little-endian bytes at whole-byte
      /// widths.
      #[must_use]
      #[inline]
      pub const fn from_le_bytes<const M: usize>(bytes: [u8; M]) -> Self
      where
        B: WholeBytes,
        u8: LimbArray<B, Array = [u8; M]>,
      {
        Self::from_fixed_bytes(FixedBytes::<B, $native>::from_le_bytes(bytes))
      }

      /// Returns the [`BYTES`](Self::BYTES) canonical bytes in native byte order as a fixed-size
      /// array (big-endian on big-endian targets, little-endian on little-endian targets).
      #[must_use]
      #[inline]
      pub const fn to_ne_bytes<const M: usize>(&self) -> [u8; M]
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        self.bytes.to_ne_bytes()
      }

      /// Constructs a hash from its [`BYTES`](Self::BYTES) native-order bytes, returning `None`
      /// if any bit at or above `Bits` is non-zero.
      #[must_use]
      #[inline]
      pub const fn checked_from_ne_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        match FixedBytes::<B, $native>::checked_from_ne_bytes(bytes) {
          Some(raw) => Some(Self::from_fixed_bytes(raw)),
          None => None,
        }
      }

      /// Constructs a hash from its [`BYTES`](Self::BYTES) native-order bytes at whole-byte
      /// widths.
      #[must_use]
      #[inline]
      pub const fn from_ne_bytes<const M: usize>(bytes: [u8; M]) -> Self
      where
        B: WholeBytes,
        u8: LimbArray<B, Array = [u8; M]>,
      {
        Self::from_fixed_bytes(FixedBytes::<B, $native>::from_ne_bytes(bytes))
      }

      /// Parses an optional `0x` or `0X` prefix followed by exact `2 * BYTES` ASCII hexadecimal
      /// digits.
      #[inline]
      pub const fn try_from_hex_str(s: &str) -> Result<Self, ParseBytesError> {
        match FixedBytes::<B, $native>::try_from_hex_str(s) {
          Ok(raw) => Ok(Self::from_fixed_bytes(raw)),
          Err(err) => Err(err),
        }
      }

      /// Parses an optional `0x` or `0X` prefix followed by exact `2 * BYTES` ASCII hexadecimal
      /// digits, panicking on invalid input.
      ///
      /// # Panics
      ///
      /// Panics if the digit count does not equal `2 * BYTES`, any character is not an ASCII
      /// hexadecimal digit, or any bit at or above `Bits` is non-zero.
      #[must_use]
      #[inline]
      #[track_caller]
      pub const fn from_hex_str(s: &str) -> Self {
        Self::from_fixed_bytes(FixedBytes::<B, $native>::from_hex_str(s))
      }

      common_fixed_hash_const_methods!($native);
    }
  )+};
}

native_fixed_hash_const_methods!(u8, u16, u32, u64, u128);

macro_rules! array_fixed_hash_const_methods {
  ($($limb:ident => $mod_name:ident),+ $(,)?) => {$(
    impl<B: FitsBytes<[$limb; N]>, const N: usize> FixedHash<B, [$limb; N]> {
      /// Returns an all-zero hash.
      #[must_use]
      #[inline(always)]
      pub const fn zero() -> Self {
        Self::ZERO
      }

      /// Returns `true` if every bit is zero.
      #[must_use]
      #[inline]
      pub const fn is_zero(&self) -> bool {
        self.bytes.is_zero()
      }

      /// Returns `None` if every bit is zero, or `Some(self)` otherwise.
      #[must_use]
      #[inline]
      pub const fn into_nonzero(self) -> Option<Self> {
        if self.is_zero() { None } else { Some(self) }
      }

      /// Returns `true` if `self` and `other` have identical bits, comparing every word without a
      /// data-dependent branch, as far as the compiler allows.
      #[must_use]
      #[inline]
      pub const fn ct_eq(&self, other: &Self) -> bool {
        self.bytes.ct_eq(&other.bytes)
      }

      /// Returns the Kademlia XOR distance `self ^ other`.
      #[must_use]
      #[inline]
      pub const fn xor_distance(&self, other: &Self) -> Self {
        Self::from_fixed_bytes(FixedBytes::wrap(
          crate::bytes::repr::$mod_name::xor(&self.bytes.repr, &other.bytes.repr),
        ))
      }

      /// Fills every active byte with `byte` at whole-byte widths.
      #[must_use]
      #[inline]
      pub const fn repeat_byte(byte: u8) -> Self
      where
        B: WholeBytes,
      {
        Self::from_fixed_bytes(FixedBytes::<B, [$limb; N]>::repeat_byte(byte))
      }

      /// Returns the [`BYTES`](Self::BYTES) canonical big-endian wire bytes as a fixed-size array
      /// (up to 8192 bits).
      #[must_use]
      #[inline]
      pub const fn to_be_bytes<const M: usize>(&self) -> [u8; M]
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        self.bytes.to_be_bytes()
      }

      /// Constructs a hash from its [`BYTES`](Self::BYTES) big-endian wire bytes, returning
      /// `None` if any bit at or above `Bits` is non-zero.
      #[must_use]
      #[inline]
      pub const fn checked_from_be_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        match FixedBytes::<B, [$limb; N]>::checked_from_be_bytes(bytes) {
          Some(raw) => Some(Self::from_fixed_bytes(raw)),
          None => None,
        }
      }

      /// Constructs a hash from its [`BYTES`](Self::BYTES) big-endian wire bytes at whole-byte
      /// widths.
      #[must_use]
      #[inline]
      pub const fn from_be_bytes<const M: usize>(bytes: [u8; M]) -> Self
      where
        B: WholeBytes,
        u8: LimbArray<B, Array = [u8; M]>,
      {
        Self::from_fixed_bytes(FixedBytes::<B, [$limb; N]>::from_be_bytes(bytes))
      }

      /// Returns the [`BYTES`](Self::BYTES) canonical bytes in little-endian order as a fixed-size
      /// array (up to 8192 bits).
      #[must_use]
      #[inline]
      pub const fn to_le_bytes<const M: usize>(&self) -> [u8; M]
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        self.bytes.to_le_bytes()
      }

      /// Constructs a hash from its [`BYTES`](Self::BYTES) little-endian bytes, returning `None`
      /// if any bit at or above `Bits` (in the last byte) is non-zero.
      #[must_use]
      #[inline]
      pub const fn checked_from_le_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        match FixedBytes::<B, [$limb; N]>::checked_from_le_bytes(bytes) {
          Some(raw) => Some(Self::from_fixed_bytes(raw)),
          None => None,
        }
      }

      /// Constructs a hash from its [`BYTES`](Self::BYTES) little-endian bytes at whole-byte
      /// widths.
      #[must_use]
      #[inline]
      pub const fn from_le_bytes<const M: usize>(bytes: [u8; M]) -> Self
      where
        B: WholeBytes,
        u8: LimbArray<B, Array = [u8; M]>,
      {
        Self::from_fixed_bytes(FixedBytes::<B, [$limb; N]>::from_le_bytes(bytes))
      }

      /// Returns the [`BYTES`](Self::BYTES) canonical bytes in native byte order as a fixed-size
      /// array (up to 8192 bits; big-endian on big-endian targets, little-endian on little-endian
      /// targets).
      #[must_use]
      #[inline]
      pub const fn to_ne_bytes<const M: usize>(&self) -> [u8; M]
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        self.bytes.to_ne_bytes()
      }

      /// Constructs a hash from its [`BYTES`](Self::BYTES) native-order bytes, returning `None`
      /// if any bit at or above `Bits` is non-zero.
      #[must_use]
      #[inline]
      pub const fn checked_from_ne_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        match FixedBytes::<B, [$limb; N]>::checked_from_ne_bytes(bytes) {
          Some(raw) => Some(Self::from_fixed_bytes(raw)),
          None => None,
        }
      }

      /// Constructs a hash from its [`BYTES`](Self::BYTES) native-order bytes at whole-byte
      /// widths.
      #[must_use]
      #[inline]
      pub const fn from_ne_bytes<const M: usize>(bytes: [u8; M]) -> Self
      where
        B: WholeBytes,
        u8: LimbArray<B, Array = [u8; M]>,
      {
        Self::from_fixed_bytes(FixedBytes::<B, [$limb; N]>::from_ne_bytes(bytes))
      }

      /// Parses an optional `0x` or `0X` prefix followed by exact `2 * BYTES` ASCII hexadecimal
      /// digits.
      #[inline]
      pub const fn try_from_hex_str(s: &str) -> Result<Self, ParseBytesError> {
        match FixedBytes::<B, [$limb; N]>::try_from_hex_str(s) {
          Ok(raw) => Ok(Self::from_fixed_bytes(raw)),
          Err(err) => Err(err),
        }
      }

      /// Parses an optional `0x` or `0X` prefix followed by exact `2 * BYTES` ASCII hexadecimal
      /// digits, panicking on invalid input.
      ///
      /// # Panics
      ///
      /// Panics if the digit count does not equal `2 * BYTES`, any character is not an ASCII
      /// hexadecimal digit, or any bit at or above `Bits` is non-zero.
      #[must_use]
      #[inline]
      #[track_caller]
      pub const fn from_hex_str(s: &str) -> Self {
        Self::from_fixed_bytes(FixedBytes::<B, [$limb; N]>::from_hex_str(s))
      }

      common_fixed_hash_const_methods!([$limb; N]);

      /// Borrows the underlying MSB-first word array.
      #[must_use]
      #[inline(always)]
      pub const fn as_words(&self) -> &[$limb; N] {
        self.bytes.as_words()
      }
    }

    impl<B: FillsBytes<[$limb; N]>, const N: usize> FixedHash<B, [$limb; N]> {
      /// Mutably borrows the underlying MSB-first word array when `Bits` fills the storage
      /// completely.
      #[must_use]
      #[inline(always)]
      pub const fn as_words_mut(&mut self) -> &mut [$limb; N] {
        self.bytes.as_words_mut()
      }
    }
  )+};
}

array_fixed_hash_const_methods!(
  u8 => array_u8,
  u16 => array_u16,
  u32 => array_u32,
  u64 => array_u64,
  u128 => array_u128,
);

impl<B: FitsBytes<[u8; N]>, const N: usize> FixedHash<B, [u8; N]> {
  /// Borrows the underlying big-endian byte array.
  #[must_use]
  #[inline(always)]
  pub const fn as_bytes(&self) -> &[u8; N] {
    self.bytes.as_bytes()
  }

  /// Borrows the [`BYTES`](Self::BYTES) canonical big-endian wire bytes.
  #[must_use]
  #[inline(always)]
  pub const fn as_slice(&self) -> &[u8] {
    self.bytes.as_slice()
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> FixedHash<B, [u8; N]> {
  /// Mutably borrows the underlying big-endian byte array when `Bits == 8 * N`.
  #[must_use]
  #[inline(always)]
  pub const fn as_bytes_mut(&mut self) -> &mut [u8; N] {
    self.bytes.as_bytes_mut()
  }

  /// Mutably borrows the [`BYTES`](Self::BYTES) canonical big-endian wire bytes when
  /// `Bits == 8 * N`.
  #[must_use]
  #[inline(always)]
  pub const fn as_mut_slice(&mut self) -> &mut [u8] {
    self.bytes.as_mut_slice()
  }
}

impl<B, R: Clone> Clone for FixedHash<B, R> {
  #[inline]
  fn clone(&self) -> Self {
    Self::from_fixed_bytes(self.bytes.clone())
  }

  /// Copies the bytes of `source` into the storage of `self`, reusing a `Box` allocation in place.
  #[inline]
  fn clone_from(&mut self, source: &Self) {
    self.bytes.clone_from(&source.bytes);
  }
}

impl<B, R: Copy> Copy for FixedHash<B, R> {}

impl<B, R: PartialEq> PartialEq for FixedHash<B, R> {
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    self.bytes == other.bytes
  }
}

impl<B, R: Eq> Eq for FixedHash<B, R> {}

impl<B, R: BytesRepr> PartialOrd for FixedHash<B, R> {
  #[inline]
  fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
    Some(self.cmp(other))
  }
}

impl<B, R: BytesRepr> Ord for FixedHash<B, R> {
  /// Compares two hashes in lexicographical big-endian byte order, identically across every
  /// storage.
  #[inline]
  fn cmp(&self, other: &Self) -> Ordering {
    self.bytes.cmp(&other.bytes)
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> Hash for FixedHash<B, R> {
  /// Hashes the canonical [`BYTES`](Self::BYTES) big-endian wire bytes identically to `[u8]` and
  /// `[u8; BYTES]`, in every storage and in every build. Over words, the call holds these bytes on
  /// the stack, also for a heap storage.
  #[inline]
  fn hash<H: Hasher>(&self, state: &mut H) {
    self.bytes.hash(state);
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> Default for FixedHash<B, R> {
  /// Returns all zero bits.
  #[inline]
  fn default() -> Self {
    Self::from_fixed_bytes(FixedBytes::default())
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> fmt::Display for FixedHash<B, R> {
  /// Writes `0x` followed by `2 * BYTES` lowercase hexadecimal digits (`0x` at zero bits),
  /// honouring formatter width, fill, and alignment. For abbreviated formatting, call
  /// [`abbr`](Self::abbr) or [`abbr_bytes`](Self::abbr_bytes).
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Display::fmt(&self.bytes, f)
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> fmt::Debug for FixedHash<B, R> {
  /// Writes the same full lossless fixed-width hexadecimal text as [`Display`](fmt::Display).
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Debug::fmt(&self.bytes, f)
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> fmt::LowerHex for FixedHash<B, R> {
  /// Writes `2 * BYTES` lowercase hexadecimal digits without a prefix, or after `0x` under `#`,
  /// honouring formatter width, fill, and alignment. The `0` flag changes nothing: the padding is
  /// the fill character. [`left_padding_from`](FixedByteSeq::left_padding_from) widens a hash with
  /// zeros:
  ///
  /// ```
  /// use karat::{H160, H256};
  ///
  /// let address = H160::repeat_byte(0x11);
  /// assert_eq!(format!("{address:042x}"), format!("  {address:x}"));
  /// let word = H256::left_padding_from(address.as_slice()).unwrap();
  /// assert_eq!(format!("{word:x}"), format!("{}{address:x}", "0".repeat(24)));
  /// ```
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::LowerHex::fmt(&self.bytes, f)
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> fmt::UpperHex for FixedHash<B, R> {
  /// Writes `2 * BYTES` uppercase hexadecimal digits without a prefix, or after `0x` under `#`, as
  /// the native integers do, honouring formatter width, fill, and alignment. The `0` flag changes
  /// nothing: the padding is the fill character.
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::UpperHex::fmt(&self.bytes, f)
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> FromStr for FixedHash<B, R> {
  type Err = ParseBytesError;

  /// Parses `0x` or `0X` followed by exact `2 * BYTES` ASCII hexadecimal digits of either case,
  /// rejecting inputs where any bit at or above `Bits` is non-zero.
  ///
  /// It does not check the EIP-55 checksum that the case of the digits of an address can carry.
  /// `from_eip55_str`, under the `eip55` feature, does.
  #[inline]
  fn from_str(src: &str) -> Result<Self, Self::Err> {
    FixedBytes::from_str(src).map(Self::from_fixed_bytes)
  }
}

impl<B, R> From<FixedBytes<B, R>> for FixedHash<B, R> {
  #[inline(always)]
  fn from(bytes: FixedBytes<B, R>) -> Self {
    Self::from_fixed_bytes(bytes)
  }
}

impl<B, R> From<FixedHash<B, R>> for FixedBytes<B, R> {
  #[inline(always)]
  fn from(hash: FixedHash<B, R>) -> Self {
    hash.bytes
  }
}

impl<B, R> AsRef<FixedBytes<B, R>> for FixedHash<B, R> {
  #[inline(always)]
  fn as_ref(&self) -> &FixedBytes<B, R> {
    &self.bytes
  }
}

impl<B, R> AsMut<FixedBytes<B, R>> for FixedHash<B, R> {
  #[inline(always)]
  fn as_mut(&mut self) -> &mut FixedBytes<B, R> {
    &mut self.bytes
  }
}

impl<B, R> Borrow<FixedBytes<B, R>> for FixedHash<B, R> {
  #[inline(always)]
  fn borrow(&self) -> &FixedBytes<B, R> {
    &self.bytes
  }
}

impl<B, R> BorrowMut<FixedBytes<B, R>> for FixedHash<B, R> {
  #[inline(always)]
  fn borrow_mut(&mut self) -> &mut FixedBytes<B, R> {
    &mut self.bytes
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> TryFrom<&[u8]> for FixedHash<B, R> {
  type Error = TryFromSliceError;

  #[inline]
  fn try_from(slice: &[u8]) -> Result<Self, Self::Error> {
    <Self as FixedByteSeq>::try_from_slice(slice)
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> TryFrom<&mut [u8]> for FixedHash<B, R> {
  type Error = TryFromSliceError;

  #[inline]
  fn try_from(slice: &mut [u8]) -> Result<Self, Self::Error> {
    <Self as FixedByteSeq>::try_from_slice(slice)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<B: FitsBytes<R>, R: BytesRepr> From<FixedHash<B, R>> for std::vec::Vec<u8> {
  /// Takes over the allocation of a `Box<[u8; N]>` that the bytes fill, and copies the bytes of
  /// every other storage into a new one.
  #[inline]
  fn from(value: FixedHash<B, R>) -> Self {
    Self::from(value.bytes)
  }
}

impl<B: FitsBytes<[u8; N]>, const N: usize> AsRef<[u8; N]> for FixedHash<B, [u8; N]> {
  #[inline(always)]
  fn as_ref(&self) -> &[u8; N] {
    self.bytes.as_ref()
  }
}

impl<B: FitsBytes<[u8; N]>, const N: usize> AsRef<[u8]> for FixedHash<B, [u8; N]> {
  #[inline(always)]
  fn as_ref(&self) -> &[u8] {
    self.bytes.as_ref()
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> Deref for FixedHash<B, [u8; N]> {
  type Target = [u8; N];

  /// Borrows the bytes, with the methods of a slice. Those with a name that the type has itself are
  /// hidden: its [`rotate_left`](FixedByteSeq::rotate_left) and
  /// [`rotate_right`](FixedByteSeq::rotate_right) count bits, while those of a slice count bytes.
  #[inline(always)]
  fn deref(&self) -> &[u8; N] {
    self.bytes.deref()
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> DerefMut for FixedHash<B, [u8; N]> {
  #[inline(always)]
  fn deref_mut(&mut self) -> &mut [u8; N] {
    self.bytes.deref_mut()
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> AsMut<[u8; N]> for FixedHash<B, [u8; N]> {
  #[inline(always)]
  fn as_mut(&mut self) -> &mut [u8; N] {
    self.bytes.as_mut()
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> AsMut<[u8]> for FixedHash<B, [u8; N]> {
  #[inline(always)]
  fn as_mut(&mut self) -> &mut [u8] {
    self.bytes.as_mut()
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> Borrow<[u8; N]> for FixedHash<B, [u8; N]> {
  #[inline(always)]
  fn borrow(&self) -> &[u8; N] {
    self.bytes.borrow()
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> Borrow<[u8]> for FixedHash<B, [u8; N]> {
  #[inline(always)]
  fn borrow(&self) -> &[u8] {
    self.bytes.borrow()
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> BorrowMut<[u8; N]> for FixedHash<B, [u8; N]> {
  #[inline(always)]
  fn borrow_mut(&mut self) -> &mut [u8; N] {
    self.bytes.borrow_mut()
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> BorrowMut<[u8]> for FixedHash<B, [u8; N]> {
  #[inline(always)]
  fn borrow_mut(&mut self) -> &mut [u8] {
    self.bytes.borrow_mut()
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> From<[u8; N]> for FixedHash<B, [u8; N]> {
  #[inline(always)]
  fn from(bytes: [u8; N]) -> Self {
    Self::from_fixed_bytes(FixedBytes::from(bytes))
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> From<FixedHash<B, [u8; N]>> for [u8; N] {
  #[inline(always)]
  fn from(value: FixedHash<B, [u8; N]>) -> Self {
    value.bytes.into()
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> FixedByteSeq for FixedHash<B, R> {
  type Bits = B;
  type Repr = R;

  const BITS: u32 = Self::BITS;
  const BYTES: usize = Self::BYTES;

  #[inline]
  fn zero() -> Self {
    Self::from_fixed_bytes(<FixedBytes<B, R> as FixedByteSeq>::zero())
  }

  #[inline]
  fn is_zero(&self) -> bool {
    <FixedBytes<B, R> as FixedByteSeq>::is_zero(&self.bytes)
  }

  #[inline]
  fn into_nonzero(self) -> Option<Self> {
    <FixedBytes<B, R> as FixedByteSeq>::into_nonzero(self.bytes).map(Self::from_fixed_bytes)
  }

  #[inline]
  fn ct_eq(&self, other: &Self) -> bool {
    <FixedBytes<B, R> as FixedByteSeq>::ct_eq(&self.bytes, &other.bytes)
  }

  #[inline]
  fn try_from_hex_str(s: &str) -> Result<Self, ParseBytesError> {
    <FixedBytes<B, R> as FixedByteSeq>::try_from_hex_str(s).map(Self::from_fixed_bytes)
  }

  #[inline]
  #[track_caller]
  fn from_hex_str(s: &str) -> Self {
    Self::from_fixed_bytes(<FixedBytes<B, R> as FixedByteSeq>::from_hex_str(s))
  }

  #[inline]
  fn repeat_byte(byte: u8) -> Self
  where
    B: WholeBytes,
  {
    Self::from_fixed_bytes(<FixedBytes<B, R> as FixedByteSeq>::repeat_byte(byte))
  }

  #[inline]
  fn to_be_bytes<const M: usize>(&self) -> [u8; M]
  where
    u8: LimbArray<B, Array = [u8; M]>,
  {
    <FixedBytes<B, R> as FixedByteSeq>::to_be_bytes(&self.bytes)
  }

  #[inline]
  fn checked_from_be_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
  where
    u8: LimbArray<B, Array = [u8; M]>,
  {
    <FixedBytes<B, R> as FixedByteSeq>::checked_from_be_bytes(bytes).map(Self::from_fixed_bytes)
  }

  #[inline]
  fn from_be_bytes<const M: usize>(bytes: [u8; M]) -> Self
  where
    B: WholeBytes,
    u8: LimbArray<B, Array = [u8; M]>,
  {
    Self::from_fixed_bytes(<FixedBytes<B, R> as FixedByteSeq>::from_be_bytes(bytes))
  }

  #[inline]
  #[track_caller]
  fn copy_be_bytes_to(&self, dst: &mut [u8]) {
    <FixedBytes<B, R> as FixedByteSeq>::copy_be_bytes_to(&self.bytes, dst);
  }

  #[inline]
  fn try_copy_be_bytes_to(&self, dst: &mut [u8]) -> Result<(), TryFromSliceError> {
    <FixedBytes<B, R> as FixedByteSeq>::try_copy_be_bytes_to(&self.bytes, dst)
  }

  #[inline]
  fn try_from_slice(slice: &[u8]) -> Result<Self, TryFromSliceError> {
    <FixedBytes<B, R> as FixedByteSeq>::try_from_slice(slice).map(Self::from_fixed_bytes)
  }

  #[inline]
  fn left_padding_from(slice: &[u8]) -> Option<Self>
  where
    B: WholeBytes,
  {
    <FixedBytes<B, R> as FixedByteSeq>::left_padding_from(slice).map(Self::from_fixed_bytes)
  }

  #[inline]
  fn right_padding_from(slice: &[u8]) -> Option<Self>
  where
    B: WholeBytes,
  {
    <FixedBytes<B, R> as FixedByteSeq>::right_padding_from(slice).map(Self::from_fixed_bytes)
  }

  #[inline]
  #[track_caller]
  fn byte(&self, index: usize) -> u8 {
    <FixedBytes<B, R> as FixedByteSeq>::byte(&self.bytes, index)
  }

  #[inline]
  fn bit(&self, index: u32) -> bool {
    <FixedBytes<B, R> as FixedByteSeq>::bit(&self.bytes, index)
  }

  #[inline]
  #[track_caller]
  fn set_bit(&mut self, index: u32, value: bool)
  where
    R: BytesReprMut,
  {
    <FixedBytes<B, R> as FixedByteSeq>::set_bit(&mut self.bytes, index, value);
  }

  #[inline]
  fn count_ones(&self) -> u32 {
    <FixedBytes<B, R> as FixedByteSeq>::count_ones(&self.bytes)
  }

  #[inline]
  fn count_zeros(&self) -> u32 {
    <FixedBytes<B, R> as FixedByteSeq>::count_zeros(&self.bytes)
  }

  #[inline]
  fn leading_zeros(&self) -> u32 {
    <FixedBytes<B, R> as FixedByteSeq>::leading_zeros(&self.bytes)
  }

  #[inline]
  fn trailing_zeros(&self) -> u32 {
    <FixedBytes<B, R> as FixedByteSeq>::trailing_zeros(&self.bytes)
  }

  #[inline]
  fn leading_ones(&self) -> u32 {
    <FixedBytes<B, R> as FixedByteSeq>::leading_ones(&self.bytes)
  }

  #[inline]
  fn trailing_ones(&self) -> u32 {
    <FixedBytes<B, R> as FixedByteSeq>::trailing_ones(&self.bytes)
  }

  #[inline]
  fn highest_one(&self) -> Option<u32> {
    <FixedBytes<B, R> as FixedByteSeq>::highest_one(&self.bytes)
  }

  #[inline]
  fn lowest_one(&self) -> Option<u32> {
    <FixedBytes<B, R> as FixedByteSeq>::lowest_one(&self.bytes)
  }

  #[inline]
  fn reverse_bits(&self) -> Self {
    Self::from_fixed_bytes(<FixedBytes<B, R> as FixedByteSeq>::reverse_bits(
      &self.bytes,
    ))
  }

  #[inline]
  fn rotate_left(&self, n: u32) -> Self {
    Self::from_fixed_bytes(<FixedBytes<B, R> as FixedByteSeq>::rotate_left(
      &self.bytes,
      n,
    ))
  }

  #[inline]
  fn rotate_right(&self, n: u32) -> Self {
    Self::from_fixed_bytes(<FixedBytes<B, R> as FixedByteSeq>::rotate_right(
      &self.bytes,
      n,
    ))
  }

  #[inline]
  fn swap_bytes(&self) -> Self
  where
    B: WholeBytes,
  {
    Self::from_fixed_bytes(<FixedBytes<B, R> as FixedByteSeq>::swap_bytes(&self.bytes))
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  fn to_vec(&self) -> std::vec::Vec<u8> {
    FixedHash::to_vec(self)
  }
}

impl<B: FitsBytes<R>, R: InlineBytesRepr> ConstFixedByteSeq for FixedHash<B, R> {
  const ZERO: Self = Self::ZERO;
}
