//! Fixed-width big-endian byte sequences [`FixedBytes<Bits, Repr>`](FixedBytes).
//!
//! [`FixedBytes`] models big-endian wire-ordered binary data of arbitrary type-level bit width
//! `Bits` (`0..=65536` with the default storage from [`ByteWidth`], or any width `< 2^32` with an
//! explicit storage `Repr` satisfying [`FitsBytes`]). It selects the fastest zero-padding default
//! inline storage for each width — native unsigned registers for `1..=128` bits,
//! `[u64; Bits / 64]` for 64-bit multiples above 128 bits, and wire-order `[u8; ceil(Bits / 8)]`
//! (`align = 1`) for non-64-bit multiples up to 8192 bits — and supports selectable native, array,
//! and heap (`Box`, `Rc`, `Arc`, `triomphe::Arc`) storages.

use core::{
  borrow::{Borrow, BorrowMut},
  cmp::Ordering,
  fmt,
  hash::{Hash, Hasher},
  marker::PhantomData,
  ops::{
    Add, BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign, Deref, DerefMut, Not, Shl,
    ShlAssign, Shr, ShrAssign, Sub,
  },
  str::FromStr,
};

use typenum::{Diff, Sum, Unsigned};

pub use error::{ParseBytesError, TryFromSliceError};
pub use literal::{BytesLiteral, HashLiteral};
pub use repr::{BytesRepr, BytesReprMut, InlineBytesRepr};
pub use width::{
  ByteCount, ByteWidth, ByteWidthOf, FillsBytes, FitsBytes, FixedBytesArray, FixedBytesN,
};

use repr::{BytesCore, byte_index_panic, copy_len_panic, hex_str_panic};
use sealed::SealedByteSeq;

use crate::{
  Abbr, BitWidth, FixedBits, IntegerByteOrder, Uint,
  integer::byte_count,
  layout::Token,
  width::{LimbArray, UintCore, WholeBytes},
};

mod error;
mod format;
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
pub(crate) mod heap;
mod literal;
mod ops;
pub(crate) mod repr;
#[cfg(feature = "serde")]
mod serde;
mod width;

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests;

mod sealed {
  use super::FixedBytes;
  use crate::FixedHash;

  /// Seals [`FixedByteSeq`](super::FixedByteSeq) and
  /// [`ConstFixedByteSeq`](super::ConstFixedByteSeq).
  pub trait SealedByteSeq {}

  impl<B, R> SealedByteSeq for FixedBytes<B, R> {}
  impl<B, R> SealedByteSeq for FixedHash<B, R> {}
}

/// The 64-bit word `index`, least significant first, of a value shifted right by `shift` bits,
/// where `word` gives the words of the value, and zero beyond them.
#[inline]
fn word_shr(word: impl Fn(usize) -> u64, shift: u32, index: usize) -> u64 {
  let index = index + (shift / 64) as usize;
  match shift % 64 {
    0 => word(index),
    shift => word(index) >> shift | word(index + 1) << (64 - shift),
  }
}

/// The 64-bit word `index`, least significant first, of a value shifted left by `shift` bits,
/// where `word` gives the words of the value.
#[inline]
fn word_shl(word: impl Fn(usize) -> u64, shift: u32, index: usize) -> u64 {
  let Some(index) = index.checked_sub((shift / 64) as usize) else {
    return 0;
  };
  match shift % 64 {
    0 => word(index),
    shift if index == 0 => word(0) << shift,
    shift => word(index) << shift | word(index - 1) >> (64 - shift),
  }
}

/// Reverses the byte order of a fixed-size byte array.
#[inline]
pub(crate) const fn reversed<const M: usize>(mut bytes: [u8; M]) -> [u8; M] {
  bytes.reverse();
  bytes
}

/// A fixed-width big-endian binary sequence of `Bits` bits, stored in `Repr`.
///
/// `FixedBytes<Bits, Repr>` carries zero trait bounds on its struct definition and stores its
/// representation privately behind `#[repr(transparent)]`. Without an explicit `Repr`,
/// [`ByteWidth`] chooses the optimal inline storage for `0..=65536` bits:
///
/// - `0` bits: `[u8; 0]` (zero-sized, `align = 1`);
/// - `1..=128` bits: the smallest unsigned native register (`u8`, `u16`, `u32`, `u64`, `u128`);
/// - `> 128` bits and a multiple of 64: `[u64; Bits / 64]` (MSB-first words, zero padding);
/// - `129..=8192` bits and not a multiple of 64: `[u8; ceil(Bits / 8)]` (wire-order bytes,
///   `align = 1`, zero padding);
/// - `8193..=65536` bits and not a multiple of 64: `[u64; ceil(Bits / 64)]`.
///
/// Any storage `Repr: BytesRepr` with `Bits: FitsBytes<Repr>` can be selected explicitly,
/// including wire-aligned byte arrays (`FixedBytesArray<N>`), word arrays (`[u16; N]` to
/// `[u128; N]`), and heap allocations (`Box<[L; N]>`, `Rc<[L; N]>`, `Arc<[L; N]>`, and
/// `triomphe::Arc<[L; N]>`).
///
/// # Canonical partial-width invariant
///
/// Every bit at bit position `>= Bits` (leading unused storage bytes/words and the top `8 * BYTES
/// - Bits` bits of the most significant byte) is always `0`. Bitwise `!` flips only the `Bits`
/// active bits, `<<` masks shifted-out high bits above `Bits`, and `checked_from_be_bytes`,
/// `try_from_slice`, and `FromStr` reject any input with non-zero bits at or above `Bits`.
///
/// # Byte order
///
/// The first byte of a sequence is its most significant one in text, in comparisons, on the wire,
/// and in [`to_uint_be`](Self::to_uint_be). Three groups of conversions work with other byte
/// orders:
///
/// | Group | Functions | Meaning |
/// |---|---|---|
/// | Little-endian arrays and buffers | `to_le_bytes`, `checked_from_le_bytes`, `from_le_bytes`, `copy_le_bytes_to`, `try_copy_le_bytes_to` | Turn the canonical big-endian bytes round; for partial widths, unused bits sit in the last byte. |
/// | Native-order arrays | `to_ne_bytes`, `checked_from_ne_bytes`, `from_ne_bytes` | Match the `be` form on a big-endian target and the `le` form on a little-endian one. |
/// | Little-endian integer conversions | [`to_uint_le`](Self::to_uint_le), [`from_uint_le`](Self::from_uint_le), [`to_fixed_bits_le`](Self::to_fixed_bits_le), [`from_fixed_bits_le`](Self::from_fixed_bits_le) | Keep the bytes in place and interpret the first byte as least significant (whole-byte widths). |
///
/// Because `to_le_bytes` reverses the bytes while [`to_uint_le`](Self::to_uint_le) reads them in
/// place from the other end, for every whole-byte value `x`:
///
/// - `x.to_uint_le() == Uint::from_le_bytes(x.to_be_bytes())`
/// - `x.to_uint_be() == Uint::from_le_bytes(x.to_le_bytes())`
///
/// Bytes in the order of the target differ between machines, so they do not belong in a file or on
/// a wire.
///
/// # Ordering, hashing and `Deref`
///
/// Every storage produces identical `Eq`, `Ord` (lexicographical big-endian byte order), `Hash`
/// (matching `[u8]` and `[u8; BYTES]`), and lossless `0x`-prefixed fixed-width hexadecimal
/// `Display` / `Debug` output.
///
/// `==` and `cmp` stop at the first difference, so their time tells where two values differ.
/// Compare a secret, such as a key or a tag, with [`ct_eq`](FixedByteSeq::ct_eq), which has no
/// data-dependent branch, as far as the compiler allows.
///
/// When `Repr` is `[u8; N]` and `Bits` fills it completely (`Bits: FillsBytes<[u8; N]>`, i.e.,
/// `Bits == 8 * N`), `FixedBytes` implements [`Deref<Target = [u8; N]>`](Deref), [`DerefMut`],
/// [`Borrow<[u8]>`](Borrow), [`Borrow<[u8; N]>`](Borrow), [`BorrowMut<[u8]>`](BorrowMut),
/// [`BorrowMut<[u8; N]>`](BorrowMut), [`AsMut<[u8]>`](AsMut), [`AsMut<[u8; N]>`](AsMut), and
/// bidirectional `From<[u8; N]>`. Gating mutable byte access on [`FillsBytes`] ensures safe code
/// can never set unused high padding bits on partial-byte widths.
///
/// The methods of the type come before those of a slice with the same name: `rotate_left` and
/// `rotate_right` count bits here and bytes there, and `split` and `split_at` take widths in bits
/// as types. The slice itself, as in `value.as_mut_slice().rotate_left(4)`, keeps its own.
///
/// # Heap storages
///
/// An inline storage has the operations of [`FixedByteSeq`] as inherent functions, which are
/// `const` but for `to_vec`. A heap storage has inherent functions for zero, for the constructors
/// from an array, a text or a repeated byte, for `is_zero`, `into_nonzero`, `ct_eq`, `to_be_bytes`
/// and `to_vec`, and for the views of its words and bytes. It reaches the others through
/// [`FixedByteSeq`], which must be imported there: the copies from and to a slice, the paddings,
/// `byte`, `bit`, `set_bit`, the counts of bits, the rotations and the reversals.
///
/// ```
/// # #[cfg(any(feature = "std", feature = "alloc"))]
/// # {
/// use karat::{FixedBytes, traits::FixedByteSeq, typenum::U256};
///
/// type Boxed = FixedBytes<U256, Box<[u64; 4]>>;
///
/// let word = Boxed::left_padding_from(&[0x80, 0x01]).unwrap();
/// assert_eq!(word.byte(30), 0x80);
/// assert_eq!(word.highest_one(), Some(15));
/// # }
/// ```
///
/// A value takes one allocation, except for a zero-sized array in a `Box`. Constructors,
/// `clone` of a `Box`, operators on references, rotations, reversals and byte swaps allocate
/// their result. An operator with an owned box reuses it, choosing the left box if it owns
/// both. Compound assignments, `set_bit` and `clone_from` write into the box of their target.
/// An `Rc`, an `Arc` or a `triomphe::Arc` is shared. Cloning it allocates nothing. Operators
/// allocate a fresh result even with an owned operand. Comparing, hashing, formatting,
/// `concat`, `split` and the conversions to an integer allocate nothing, nor does a constructor
/// that fails. `to_vec` allocates the vector, and `Vec::from` takes over a `Box<[u8; N]>` that the
/// bytes fill.
///
/// Constructors (`repeat_byte`, `from_be_bytes`, `checked_from_be_bytes`, `try_from_slice`,
/// `left_padding_from`, `right_padding_from`, `try_from_hex_str`, `from_hex_str`, `FromStr`,
/// `from_uint_be` and `from_fixed_bits_be`), operators on references (`&a & &b`, `&a | &b`,
/// `&a ^ &b`, `!&a`, `&a << n` and `&a >> n`), rotations, reversals and byte swaps build their
/// result in its heap allocation. In this release a `Box` can stage up to `min(512, WORK_STACK)`
/// bytes inline, including padding, and a padded slice can use a temporary byte array of at most
/// 256 bytes. Together with any staged result it fits the same limit. A slice that fills the
/// storage needs no such array. Owned operators and compound assignments change a `Box` in place
/// without staging the full array on the stack. Fallible one-shot readers (such as Base58 and serde
/// sequence decoding) can still put the full array on the stack.
/// In an unoptimized build the initial fill of a `triomphe::Arc` can do so too.
///
/// # Examples
///
/// ```
/// use karat::{B32, B160, B256, FixedBytes, FixedBytesN, ParseBytesError, typenum::U12};
///
/// const SEL: B32 = B32::from_be_bytes([0xa9, 0x05, 0x9c, 0xbb]);
/// assert_eq!(SEL.to_string(), "0xa9059cbb");
/// assert_eq!(SEL.to_be_bytes(), [0xa9, 0x05, 0x9c, 0xbb]);
///
/// // `FixedBytesN<20>` is identical to `B160` (`[u8; 20]`, `align = 1`, `Deref<[u8; 20]>`).
/// let addr: FixedBytesN<20> = B160::repeat_byte(0x11);
/// assert_eq!(addr.len(), 20);
/// assert_eq!(addr[0], 0x11);
///
/// // Partial widths reject set bits above `Bits`.
/// let twelve: FixedBytes<U12> = "0x0abc".parse()?;
/// assert_eq!(twelve.to_be_bytes(), [0x0a, 0xbc]);
/// assert_eq!("0x1abc".parse::<FixedBytes<U12>>(), Err(ParseBytesError::Overflow));
///
/// // Concatenation, splitting, and explicit big-endian integer conversion.
/// let word = B256::left_padding_from(&addr[..]).unwrap();
/// assert_eq!(word.to_uint_be().to_be_bytes(), word.to_be_bytes());
/// # Ok::<(), ParseBytesError>(())
/// ```
#[cfg_attr(
  feature = "diesel",
  derive(::diesel::expression::AsExpression, ::diesel::deserialize::FromSqlRow),
  diesel(sql_type = ::diesel::sql_types::Binary)
)]
#[repr(transparent)]
pub struct FixedBytes<Bits, Repr = <Bits as ByteWidth>::Repr> {
  pub(crate) repr: Repr,
  _bits: PhantomData<Bits>,
}

impl<B, R> FixedBytes<B, R> {
  #[inline(always)]
  pub(crate) const fn wrap(repr: R) -> Self {
    Self {
      repr,
      _bits: PhantomData,
    }
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> FixedBytes<B, R> {
  /// The number of active bits, `Bits`.
  pub const BITS: u32 = B::U32;

  /// The number of canonical wire bytes, `ceil(Bits / 8)`.
  pub const BYTES: usize = byte_count(B::U32);

  /// Returns the [`BYTES`](Self::BYTES) canonical big-endian wire bytes in a newly allocated
  /// `Vec<u8>` (allocating nothing when `BYTES == 0`). Over words, the call holds these bytes on
  /// the stack, also for a heap storage.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[must_use]
  #[inline]
  pub fn to_vec(&self) -> std::vec::Vec<u8> {
    self
      .repr
      .with_be_bytes(Self::BITS, |bytes| bytes.to_vec(), Token::new())
  }

  /// Concatenates `self` (most-significant bytes) with `tail` (least-significant bytes) at
  /// whole-byte widths, returning `FixedBytes<Sum<B, B2>>` in its optimal default storage.
  #[must_use]
  #[inline]
  pub fn concat<B2, R2>(&self, tail: &FixedBytes<B2, R2>) -> FixedBytes<Sum<B, B2>>
  where
    B: WholeBytes + Add<B2>,
    B2: WholeBytes + FitsBytes<R2>,
    R2: BytesRepr,
    Sum<B, B2>: ByteWidth + WholeBytes,
  {
    let head = |index| self.repr.le_word(index, Self::BITS, Token::new());
    let repr = <Sum<B, B2> as ByteWidth>::Repr::from_le_words(
      |index| word_shl(head, B2::U32, index) | tail.repr.le_word(index, B2::U32, Token::new()),
      <Sum<B, B2> as Unsigned>::U32,
      Token::new(),
    );
    FixedBytes::wrap(repr)
  }

  /// Splits `self` at whole-byte widths into a most-significant prefix `FixedBytes<B1>` and a
  /// least-significant suffix `FixedBytes<B2>` where `B1 + B2 == Bits`.
  #[must_use]
  #[inline]
  pub fn split<B1, B2>(&self) -> (FixedBytes<B1>, FixedBytes<B2>)
  where
    B: WholeBytes,
    B1: ByteWidth + WholeBytes + Add<B2, Output = B>,
    B2: ByteWidth + WholeBytes,
  {
    self.split_words::<B1, B2>()
  }

  /// Splits `self` at whole-byte bit offset `B1`, returning `(FixedBytes<B1>, FixedBytes<Diff<B,
  /// B1>>)` in their optimal default storages.
  #[must_use]
  #[inline]
  pub fn split_at<B1>(&self) -> (FixedBytes<B1>, FixedBytes<Diff<B, B1>>)
  where
    B: WholeBytes + Sub<B1>,
    B1: ByteWidth + WholeBytes,
    Diff<B, B1>: ByteWidth + WholeBytes,
  {
    self.split_words::<B1, Diff<B, B1>>()
  }

  /// The most significant `Head::U32` bits and the least significant `Tail::U32` bits of `self`,
  /// which has as many bits as both together.
  #[inline]
  fn split_words<Head: ByteWidth, Tail: ByteWidth>(&self) -> (FixedBytes<Head>, FixedBytes<Tail>) {
    let word = |index| self.repr.le_word(index, Self::BITS, Token::new());
    let head = <Head as ByteWidth>::Repr::from_le_words(
      |index| word_shr(word, Tail::U32, index),
      Head::U32,
      Token::new(),
    );
    // The mask of the width cuts the bits of the head from the words.
    let tail = <Tail as ByteWidth>::Repr::from_le_words(word, Tail::U32, Token::new());
    (FixedBytes::wrap(head), FixedBytes::wrap(tail))
  }

  /// Interprets the big-endian wire bytes of `self` as an unsigned integer [`Uint<B>`](Uint).
  #[must_use]
  #[inline]
  pub fn to_uint_be(&self) -> Uint<B>
  where
    B: BitWidth,
  {
    Uint::wrap(<B::Unsigned as UintCore>::from_words(
      |index| self.repr.le_word(index, Self::BITS, Token::new()),
      Self::BITS,
      Token::new(),
    ))
  }

  /// Constructs a `FixedBytes` from the big-endian byte value of `uint`.
  #[must_use]
  #[inline]
  pub fn from_uint_be(uint: Uint<B>) -> Self
  where
    B: BitWidth,
  {
    Self::wrap(R::from_le_words(
      |index| uint.repr.word(index, Token::new()),
      Self::BITS,
      Token::new(),
    ))
  }

  /// Interprets the big-endian wire bytes of `self` as a [`FixedBits<B>`](FixedBits).
  #[must_use]
  #[inline]
  pub fn to_fixed_bits_be(&self) -> FixedBits<B>
  where
    B: BitWidth,
  {
    FixedBits::from_uint(self.to_uint_be())
  }

  /// Constructs a `FixedBytes` from the big-endian byte value of `bits`.
  #[must_use]
  #[inline]
  pub fn from_fixed_bits_be(bits: FixedBits<B>) -> Self
  where
    B: BitWidth,
  {
    Self::from_uint_be(bits.into_uint())
  }

  /// Interprets the bytes of `self` as an unsigned integer [`Uint<B>`](Uint) with the first byte
  /// least significant, at whole-byte widths.
  #[must_use]
  #[inline]
  pub fn to_uint_le(&self) -> Uint<B>
  where
    B: BitWidth + WholeBytes,
  {
    IntegerByteOrder::swap_bytes(&self.to_uint_be())
  }

  /// Constructs a `FixedBytes` from the little-endian bytes of `uint`, placing the least
  /// significant byte first, at whole-byte widths.
  #[must_use]
  #[inline]
  pub fn from_uint_le(uint: Uint<B>) -> Self
  where
    B: BitWidth + WholeBytes,
  {
    Self::from_uint_be(IntegerByteOrder::swap_bytes(&uint))
  }

  /// Interprets the bytes of `self` as a [`FixedBits<B>`](FixedBits) with the first byte least
  /// significant, at whole-byte widths.
  #[must_use]
  #[inline]
  pub fn to_fixed_bits_le(&self) -> FixedBits<B>
  where
    B: BitWidth + WholeBytes,
  {
    FixedBits::from_uint(self.to_uint_le())
  }

  /// Constructs a `FixedBytes` from the little-endian bytes of `bits`, placing the least
  /// significant byte first, at whole-byte widths.
  #[must_use]
  #[inline]
  pub fn from_fixed_bits_le(bits: FixedBits<B>) -> Self
  where
    B: BitWidth + WholeBytes,
  {
    Self::from_uint_le(bits.into_uint())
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

impl<B: FitsBytes<R>, R: InlineBytesRepr> FixedBytes<B, R> {
  /// All zero bits.
  pub const ZERO: Self = Self::wrap(R::ZERO);
}

/// Emits the methods that the register and the array storages share, over the kernels of
/// `repr::$mod_name`, as inherent `const fn`s of one inline storage.
macro_rules! common_fixed_bytes_const_methods {
  ($mod_name:ident) => {
    /// Copies the [`BYTES`](Self::BYTES) canonical big-endian wire bytes into `dst`.
    ///
    /// # Panics
    ///
    /// Panics if `dst.len() != Self::BYTES`, leaving `dst` unchanged.
    #[inline]
    #[track_caller]
    pub const fn copy_be_bytes_to(&self, dst: &mut [u8]) {
      if dst.len() != Self::BYTES {
        copy_len_panic();
      }
      repr::$mod_name::write_be_bytes(&self.repr, dst);
    }

    /// Copies the [`BYTES`](Self::BYTES) canonical big-endian wire bytes into `dst`, returning
    /// [`TryFromSliceError::Length`] without modifying `dst` if `dst.len() != Self::BYTES`.
    #[inline]
    pub const fn try_copy_be_bytes_to(&self, dst: &mut [u8]) -> Result<(), TryFromSliceError> {
      if dst.len() != Self::BYTES {
        return Err(TryFromSliceError::Length);
      }
      repr::$mod_name::write_be_bytes(&self.repr, dst);
      Ok(())
    }

    /// Copies the [`BYTES`](Self::BYTES) canonical bytes in little-endian order into `dst`.
    ///
    /// # Panics
    ///
    /// Panics if `dst.len() != Self::BYTES`, leaving `dst` unchanged.
    #[inline]
    #[track_caller]
    pub const fn copy_le_bytes_to(&self, dst: &mut [u8]) {
      if dst.len() != Self::BYTES {
        copy_len_panic();
      }
      repr::$mod_name::write_be_bytes(&self.repr, dst);
      dst.reverse();
    }

    /// Copies the [`BYTES`](Self::BYTES) canonical bytes in little-endian order into `dst`,
    /// returning [`TryFromSliceError::Length`] without modifying `dst` if `dst.len() !=
    /// Self::BYTES`.
    #[inline]
    pub const fn try_copy_le_bytes_to(&self, dst: &mut [u8]) -> Result<(), TryFromSliceError> {
      if dst.len() != Self::BYTES {
        return Err(TryFromSliceError::Length);
      }
      repr::$mod_name::write_be_bytes(&self.repr, dst);
      dst.reverse();
      Ok(())
    }

    /// Constructs a value from an exact-length big-endian wire byte slice.
    ///
    /// # Errors
    ///
    /// Returns [`TryFromSliceError::Length`] if `slice.len() != Self::BYTES`, or
    /// [`TryFromSliceError::Overflow`] if any bit above `Bits` is non-zero.
    #[inline]
    pub const fn try_from_slice(slice: &[u8]) -> Result<Self, TryFromSliceError> {
      match repr::$mod_name::try_read_be_bytes(slice, Self::BITS) {
        Ok(raw) => Ok(Self::wrap(raw)),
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
      if slice.len() > Self::BYTES {
        return None;
      }
      Some(Self::wrap(repr::$mod_name::from_be_slice(slice, 0)))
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
      if slice.len() > Self::BYTES {
        return None;
      }
      let zeros = Self::BYTES - slice.len();
      Some(Self::wrap(repr::$mod_name::from_be_slice(slice, zeros)))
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
      if index >= Self::BYTES {
        byte_index_panic();
      }
      repr::$mod_name::byte(&self.repr, index, Self::BITS)
    }

    /// Returns the bit at `index` (`0` is least significant, `Bits - 1` is most significant), or
    /// `false` if `index >= Bits`.
    #[must_use]
    #[inline]
    pub const fn bit(&self, index: u32) -> bool {
      repr::$mod_name::bit(&self.repr, index, Self::BITS)
    }

    /// Sets the bit at `index` (`0` = LSB) to `value` in place.
    ///
    /// # Panics
    ///
    /// Panics if `index >= Self::BITS`, reporting the caller.
    #[inline]
    #[track_caller]
    pub const fn set_bit(&mut self, index: u32, value: bool) {
      repr::$mod_name::set_bit(&mut self.repr, index, value, Self::BITS);
    }

    /// Returns the number of one bits in `self`.
    #[must_use]
    #[inline]
    pub const fn count_ones(&self) -> u32 {
      repr::$mod_name::count_ones(&self.repr)
    }

    /// Returns the number of zero bits in the `Bits` active bits of `self`.
    #[must_use]
    #[inline]
    pub const fn count_zeros(&self) -> u32 {
      Self::BITS - self.count_ones()
    }

    /// Returns the number of leading zero bits from the MSB (`Bits - 1`) down, or `Bits` when
    /// `self` is all zeros.
    #[must_use]
    #[inline]
    pub const fn leading_zeros(&self) -> u32 {
      repr::$mod_name::leading_zeros(&self.repr, Self::BITS)
    }

    /// Returns the number of trailing zero bits from the LSB (`0`) up, or `Bits` when `self` is
    /// all zeros.
    #[must_use]
    #[inline]
    pub const fn trailing_zeros(&self) -> u32 {
      repr::$mod_name::trailing_zeros(&self.repr, Self::BITS)
    }

    /// Returns the number of leading one bits from the MSB (`Bits - 1`) down.
    #[must_use]
    #[inline]
    pub const fn leading_ones(&self) -> u32 {
      repr::$mod_name::leading_ones(&self.repr, Self::BITS)
    }

    /// Returns the number of trailing one bits from the LSB (`0`) up.
    #[must_use]
    #[inline]
    pub const fn trailing_ones(&self) -> u32 {
      repr::$mod_name::trailing_ones(&self.repr, Self::BITS)
    }

    /// Returns the index (`0..Bits`) of the most significant one bit, or `None` if `self` is
    /// zero.
    #[must_use]
    #[inline]
    pub const fn highest_one(&self) -> Option<u32> {
      (Self::BITS - self.leading_zeros()).checked_sub(1)
    }

    /// Returns the index (`0..Bits`) of the least significant one bit, or `None` if `self` is
    /// zero.
    #[must_use]
    #[inline]
    pub const fn lowest_one(&self) -> Option<u32> {
      let index = self.trailing_zeros();
      if index == Self::BITS {
        None
      } else {
        Some(index)
      }
    }

    /// Reverses the order of the `Bits` active bits of `self`.
    #[must_use]
    #[inline]
    pub const fn reverse_bits(&self) -> Self {
      Self::wrap(repr::$mod_name::reverse_bits(&self.repr, Self::BITS))
    }

    /// Rotates the `Bits` active bits of `self` left (toward MSB) by `n` places modulo `Bits`. A
    /// place is a bit, while the `rotate_left` of a slice counts bytes.
    #[must_use]
    #[inline]
    pub const fn rotate_left(&self, n: u32) -> Self {
      Self::wrap(repr::$mod_name::rotate_left(&self.repr, n, Self::BITS))
    }

    /// Rotates the `Bits` active bits of `self` right (toward LSB) by `n` places modulo `Bits`. A
    /// place is a bit, while the `rotate_right` of a slice counts bytes.
    #[must_use]
    #[inline]
    pub const fn rotate_right(&self, n: u32) -> Self {
      Self::wrap(repr::$mod_name::rotate_right(&self.repr, n, Self::BITS))
    }

    /// Reverses the order of the [`BYTES`](Self::BYTES) bytes of `self` at whole-byte widths.
    #[must_use]
    #[inline]
    pub const fn swap_bytes(&self) -> Self
    where
      B: WholeBytes,
    {
      Self::wrap(repr::$mod_name::swap_bytes(&self.repr, Self::BITS))
    }
  };
}

macro_rules! native_fixed_bytes_const_methods {
  ($($native:ident => $mod_name:ident),+ $(,)?) => {$(
    impl<B: FitsBytes<$native>> FixedBytes<B, $native> {
      /// Returns an all-zero value.
      #[must_use]
      #[inline(always)]
      pub const fn zero() -> Self {
        Self::ZERO
      }

      /// Returns `true` if every bit is zero.
      #[must_use]
      #[inline(always)]
      pub const fn is_zero(&self) -> bool {
        self.repr == 0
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
        repr::$mod_name::ct_eq(self.repr, other.repr)
      }

      /// Parses an optional `0x` or `0X` prefix followed by exact `2 * BYTES` ASCII hexadecimal
      /// digits.
      #[inline]
      pub const fn try_from_hex_str(s: &str) -> Result<Self, ParseBytesError> {
        match repr::$mod_name::try_from_hex_str(s, Self::BITS) {
          Ok(raw) => Ok(Self::wrap(raw)),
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
        match Self::try_from_hex_str(s) {
          Ok(value) => value,
          Err(err) => hex_str_panic(err),
        }
      }

      /// Fills every active byte with `byte` at whole-byte widths.
      #[must_use]
      #[inline]
      pub const fn repeat_byte(byte: u8) -> Self
      where
        B: WholeBytes,
      {
        Self::wrap(repr::$mod_name::repeat_byte(byte, Self::BYTES))
      }

      /// Returns the [`BYTES`](Self::BYTES) canonical big-endian wire bytes as a fixed-size array.
      #[must_use]
      #[inline]
      pub const fn to_be_bytes<const M: usize>(&self) -> [u8; M]
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        repr::$mod_name::to_be_bytes(self.repr)
      }

      /// Constructs a value from its [`BYTES`](Self::BYTES) big-endian wire bytes, returning
      /// `None` if any bit at or above `Bits` is non-zero.
      #[must_use]
      #[inline]
      pub const fn checked_from_be_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        match repr::$mod_name::checked_from_be_bytes(bytes, Self::BITS) {
          Some(raw) => Some(Self::wrap(raw)),
          None => None,
        }
      }

      /// Constructs a value from its [`BYTES`](Self::BYTES) big-endian wire bytes at whole-byte
      /// widths.
      #[must_use]
      #[inline]
      pub const fn from_be_bytes<const M: usize>(bytes: [u8; M]) -> Self
      where
        B: WholeBytes,
        u8: LimbArray<B, Array = [u8; M]>,
      {
        Self::wrap(repr::$mod_name::from_be_slice(&bytes, 0))
      }

      /// Returns the [`BYTES`](Self::BYTES) canonical bytes in little-endian order as a fixed-size
      /// array.
      #[must_use]
      #[inline]
      pub const fn to_le_bytes<const M: usize>(&self) -> [u8; M]
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        reversed(self.to_be_bytes())
      }

      /// Constructs a value from its [`BYTES`](Self::BYTES) little-endian bytes, returning `None`
      /// if any bit at or above `Bits` (in the last byte) is non-zero.
      #[must_use]
      #[inline]
      pub const fn checked_from_le_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        Self::checked_from_be_bytes(reversed(bytes))
      }

      /// Constructs a value from its [`BYTES`](Self::BYTES) little-endian bytes at whole-byte
      /// widths.
      #[must_use]
      #[inline]
      pub const fn from_le_bytes<const M: usize>(bytes: [u8; M]) -> Self
      where
        B: WholeBytes,
        u8: LimbArray<B, Array = [u8; M]>,
      {
        Self::from_be_bytes(reversed(bytes))
      }

      /// Returns the [`BYTES`](Self::BYTES) canonical bytes in native byte order as a fixed-size
      /// array (big-endian on big-endian targets, little-endian on little-endian targets).
      #[must_use]
      #[inline]
      pub const fn to_ne_bytes<const M: usize>(&self) -> [u8; M]
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        if cfg!(target_endian = "big") {
          self.to_be_bytes()
        } else {
          self.to_le_bytes()
        }
      }

      /// Constructs a value from its [`BYTES`](Self::BYTES) native-order bytes, returning `None`
      /// if any bit at or above `Bits` is non-zero.
      #[must_use]
      #[inline]
      pub const fn checked_from_ne_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        if cfg!(target_endian = "big") {
          Self::checked_from_be_bytes(bytes)
        } else {
          Self::checked_from_le_bytes(bytes)
        }
      }

      /// Constructs a value from its [`BYTES`](Self::BYTES) native-order bytes at whole-byte
      /// widths.
      #[must_use]
      #[inline]
      pub const fn from_ne_bytes<const M: usize>(bytes: [u8; M]) -> Self
      where
        B: WholeBytes,
        u8: LimbArray<B, Array = [u8; M]>,
      {
        if cfg!(target_endian = "big") {
          Self::from_be_bytes(bytes)
        } else {
          Self::from_le_bytes(bytes)
        }
      }

      common_fixed_bytes_const_methods!($mod_name);
    }
  )+};
}

native_fixed_bytes_const_methods!(
  u8 => native_u8,
  u16 => native_u16,
  u32 => native_u32,
  u64 => native_u64,
  u128 => native_u128,
);

macro_rules! array_fixed_bytes_const_methods {
  ($($limb:ident => $mod_name:ident),+ $(,)?) => {$(
    impl<B: FitsBytes<[$limb; N]>, const N: usize> FixedBytes<B, [$limb; N]> {
      /// Returns an all-zero value.
      #[must_use]
      #[inline(always)]
      pub const fn zero() -> Self {
        Self::ZERO
      }

      /// Returns `true` if every bit is zero.
      #[must_use]
      #[inline]
      pub const fn is_zero(&self) -> bool {
        repr::$mod_name::is_zero(&self.repr)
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
        repr::$mod_name::ct_eq(&self.repr, &other.repr)
      }

      /// Parses an optional `0x` or `0X` prefix followed by exact `2 * BYTES` ASCII hexadecimal
      /// digits.
      #[inline]
      pub const fn try_from_hex_str(s: &str) -> Result<Self, ParseBytesError> {
        match repr::$mod_name::try_from_hex_str(s, Self::BITS) {
          Ok(raw) => Ok(Self::wrap(raw)),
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
        match Self::try_from_hex_str(s) {
          Ok(value) => value,
          Err(err) => hex_str_panic(err),
        }
      }

      /// Fills every active byte with `byte` at whole-byte widths.
      #[must_use]
      #[inline]
      pub const fn repeat_byte(byte: u8) -> Self
      where
        B: WholeBytes,
      {
        Self::wrap(repr::$mod_name::repeat_byte(byte, Self::BYTES))
      }

      /// Returns the [`BYTES`](Self::BYTES) canonical big-endian wire bytes as a fixed-size array
      /// (up to 8192 bits).
      #[must_use]
      #[inline]
      pub const fn to_be_bytes<const M: usize>(&self) -> [u8; M]
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        repr::$mod_name::to_be_bytes(&self.repr)
      }

      /// Constructs a value from its [`BYTES`](Self::BYTES) big-endian wire bytes, returning
      /// `None` if any bit at or above `Bits` is non-zero.
      #[must_use]
      #[inline]
      pub const fn checked_from_be_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        match repr::$mod_name::checked_from_be_bytes(bytes, Self::BITS) {
          Some(raw) => Some(Self::wrap(raw)),
          None => None,
        }
      }

      /// Constructs a value from its [`BYTES`](Self::BYTES) big-endian wire bytes at whole-byte
      /// widths.
      #[must_use]
      #[inline]
      pub const fn from_be_bytes<const M: usize>(bytes: [u8; M]) -> Self
      where
        B: WholeBytes,
        u8: LimbArray<B, Array = [u8; M]>,
      {
        Self::wrap(repr::$mod_name::from_be_slice(&bytes, 0))
      }

      /// Returns the [`BYTES`](Self::BYTES) canonical bytes in little-endian order as a fixed-size
      /// array (up to 8192 bits).
      #[must_use]
      #[inline]
      pub const fn to_le_bytes<const M: usize>(&self) -> [u8; M]
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        reversed(self.to_be_bytes())
      }

      /// Constructs a value from its [`BYTES`](Self::BYTES) little-endian bytes, returning `None`
      /// if any bit at or above `Bits` (in the last byte) is non-zero.
      #[must_use]
      #[inline]
      pub const fn checked_from_le_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        Self::checked_from_be_bytes(reversed(bytes))
      }

      /// Constructs a value from its [`BYTES`](Self::BYTES) little-endian bytes at whole-byte
      /// widths.
      #[must_use]
      #[inline]
      pub const fn from_le_bytes<const M: usize>(bytes: [u8; M]) -> Self
      where
        B: WholeBytes,
        u8: LimbArray<B, Array = [u8; M]>,
      {
        Self::from_be_bytes(reversed(bytes))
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
        if cfg!(target_endian = "big") {
          self.to_be_bytes()
        } else {
          self.to_le_bytes()
        }
      }

      /// Constructs a value from its [`BYTES`](Self::BYTES) native-order bytes, returning `None`
      /// if any bit at or above `Bits` is non-zero.
      #[must_use]
      #[inline]
      pub const fn checked_from_ne_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        if cfg!(target_endian = "big") {
          Self::checked_from_be_bytes(bytes)
        } else {
          Self::checked_from_le_bytes(bytes)
        }
      }

      /// Constructs a value from its [`BYTES`](Self::BYTES) native-order bytes at whole-byte
      /// widths.
      #[must_use]
      #[inline]
      pub const fn from_ne_bytes<const M: usize>(bytes: [u8; M]) -> Self
      where
        B: WholeBytes,
        u8: LimbArray<B, Array = [u8; M]>,
      {
        if cfg!(target_endian = "big") {
          Self::from_be_bytes(bytes)
        } else {
          Self::from_le_bytes(bytes)
        }
      }

      common_fixed_bytes_const_methods!($mod_name);

      /// Borrows the underlying MSB-first word array.
      #[must_use]
      #[inline(always)]
      pub const fn as_words(&self) -> &[$limb; N] {
        &self.repr
      }
    }

    impl<B: FillsBytes<[$limb; N]>, const N: usize> FixedBytes<B, [$limb; N]> {
      /// Mutably borrows the underlying MSB-first word array when `Bits` fills the storage
      /// completely.
      #[must_use]
      #[inline(always)]
      pub const fn as_words_mut(&mut self) -> &mut [$limb; N] {
        &mut self.repr
      }
    }
  )+};
}

array_fixed_bytes_const_methods!(
  u8 => array_u8,
  u16 => array_u16,
  u32 => array_u32,
  u64 => array_u64,
  u128 => array_u128,
);

impl<B: FitsBytes<[u8; N]>, const N: usize> FixedBytes<B, [u8; N]> {
  /// Borrows the underlying big-endian byte array.
  #[must_use]
  #[inline(always)]
  pub const fn as_bytes(&self) -> &[u8; N] {
    &self.repr
  }

  /// Borrows the [`BYTES`](Self::BYTES) canonical big-endian wire bytes.
  #[must_use]
  #[inline(always)]
  pub const fn as_slice(&self) -> &[u8] {
    (&self.repr as &[u8]).split_at(N - Self::BYTES).1
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> FixedBytes<B, [u8; N]> {
  /// Mutably borrows the underlying big-endian byte array when `Bits == 8 * N`.
  #[must_use]
  #[inline(always)]
  pub const fn as_bytes_mut(&mut self) -> &mut [u8; N] {
    &mut self.repr
  }

  /// Mutably borrows the [`BYTES`](Self::BYTES) canonical big-endian wire bytes when
  /// `Bits == 8 * N`.
  #[must_use]
  #[inline(always)]
  pub const fn as_mut_slice(&mut self) -> &mut [u8] {
    &mut self.repr
  }
}

impl<B, R: Clone> Clone for FixedBytes<B, R> {
  #[inline]
  fn clone(&self) -> Self {
    Self::wrap(self.repr.clone())
  }

  /// Copies the bytes of `source` into the storage of `self`, reusing a `Box` allocation in place.
  #[inline]
  fn clone_from(&mut self, source: &Self) {
    self.repr.clone_from(&source.repr);
  }
}

impl<B, R: Copy> Copy for FixedBytes<B, R> {}

impl<B, R: PartialEq> PartialEq for FixedBytes<B, R> {
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    self.repr == other.repr
  }
}

impl<B, R: Eq> Eq for FixedBytes<B, R> {}

impl<B, R: BytesRepr> PartialOrd for FixedBytes<B, R> {
  #[inline]
  fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
    Some(self.cmp(other))
  }
}

impl<B, R: BytesRepr> Ord for FixedBytes<B, R> {
  /// Compares two values in lexicographical big-endian byte order, identically across every
  /// storage.
  #[inline]
  fn cmp(&self, other: &Self) -> Ordering {
    self.repr.compare(&other.repr, Token::new())
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> Hash for FixedBytes<B, R> {
  /// Hashes the canonical [`BYTES`](Self::BYTES) big-endian wire bytes identically to `[u8]` and
  /// `[u8; BYTES]`, in every storage and in every build. Over words, the call holds these bytes on
  /// the stack, also for a heap storage.
  #[inline]
  fn hash<H: Hasher>(&self, state: &mut H) {
    self
      .repr
      .with_be_bytes(B::U32, |bytes| bytes.hash(state), Token::new());
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> Default for FixedBytes<B, R> {
  /// Returns all zero bits.
  #[inline]
  fn default() -> Self {
    Self::wrap(R::zero(Token::new()))
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> TryFrom<&[u8]> for FixedBytes<B, R> {
  type Error = TryFromSliceError;

  #[inline]
  fn try_from(slice: &[u8]) -> Result<Self, Self::Error> {
    <Self as FixedByteSeq>::try_from_slice(slice)
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> TryFrom<&mut [u8]> for FixedBytes<B, R> {
  type Error = TryFromSliceError;

  #[inline]
  fn try_from(slice: &mut [u8]) -> Result<Self, Self::Error> {
    <Self as FixedByteSeq>::try_from_slice(slice)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<B: FitsBytes<R>, R: BytesRepr> From<FixedBytes<B, R>> for std::vec::Vec<u8> {
  /// Takes over the allocation of a `Box<[u8; N]>` that the bytes fill, and copies the bytes of
  /// every other storage into a new one.
  #[inline]
  fn from(value: FixedBytes<B, R>) -> Self {
    value.repr.into_vec(B::U32, Token::new())
  }
}

impl<B: FitsBytes<[u8; N]>, const N: usize> AsRef<[u8; N]> for FixedBytes<B, [u8; N]> {
  #[inline(always)]
  fn as_ref(&self) -> &[u8; N] {
    &self.repr
  }
}

impl<B: FitsBytes<[u8; N]>, const N: usize> AsRef<[u8]> for FixedBytes<B, [u8; N]> {
  #[inline(always)]
  fn as_ref(&self) -> &[u8] {
    self.as_slice()
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> Deref for FixedBytes<B, [u8; N]> {
  type Target = [u8; N];

  /// Borrows the bytes, with the methods of a slice. Those with a name that the type has itself are
  /// hidden: its [`rotate_left`](FixedByteSeq::rotate_left) and
  /// [`rotate_right`](FixedByteSeq::rotate_right) count bits, while those of a slice count bytes.
  #[inline(always)]
  fn deref(&self) -> &[u8; N] {
    &self.repr
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> DerefMut for FixedBytes<B, [u8; N]> {
  #[inline(always)]
  fn deref_mut(&mut self) -> &mut [u8; N] {
    &mut self.repr
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> AsMut<[u8; N]> for FixedBytes<B, [u8; N]> {
  #[inline(always)]
  fn as_mut(&mut self) -> &mut [u8; N] {
    &mut self.repr
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> AsMut<[u8]> for FixedBytes<B, [u8; N]> {
  #[inline(always)]
  fn as_mut(&mut self) -> &mut [u8] {
    &mut self.repr
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> Borrow<[u8; N]> for FixedBytes<B, [u8; N]> {
  #[inline(always)]
  fn borrow(&self) -> &[u8; N] {
    &self.repr
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> Borrow<[u8]> for FixedBytes<B, [u8; N]> {
  #[inline(always)]
  fn borrow(&self) -> &[u8] {
    &self.repr
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> BorrowMut<[u8; N]> for FixedBytes<B, [u8; N]> {
  #[inline(always)]
  fn borrow_mut(&mut self) -> &mut [u8; N] {
    &mut self.repr
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> BorrowMut<[u8]> for FixedBytes<B, [u8; N]> {
  #[inline(always)]
  fn borrow_mut(&mut self) -> &mut [u8] {
    &mut self.repr
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> From<[u8; N]> for FixedBytes<B, [u8; N]> {
  #[inline(always)]
  fn from(bytes: [u8; N]) -> Self {
    Self::wrap(bytes)
  }
}

impl<B: FillsBytes<[u8; N]>, const N: usize> From<FixedBytes<B, [u8; N]>> for [u8; N] {
  #[inline(always)]
  fn from(value: FixedBytes<B, [u8; N]>) -> Self {
    value.repr
  }
}

/// Generic interface over [`FixedBytes<Bits, Repr>`](FixedBytes) for every storage (inline and
/// heap alike).
///
/// Concrete inline types reach the same operations as inherent `const fn`s, `to_vec` as an inherent
/// function, without importing this trait. Generic code bounded by `T: FixedByteSeq` or
/// `B: ByteWidth` calls them through this trait, and so does a heap storage those that it does not
/// have as [inherent functions](FixedBytes#heap-storages). This trait is sealed and cannot be
/// implemented outside this crate.
pub trait FixedByteSeq:
  Sized
  + Clone
  + Eq
  + Ord
  + Hash
  + Default
  + fmt::Display
  + fmt::Debug
  + fmt::LowerHex
  + fmt::UpperHex
  + FromStr<Err = ParseBytesError>
  + Not<Output = Self>
  + BitAnd<Output = Self>
  + BitOr<Output = Self>
  + BitXor<Output = Self>
  + Shl<u32, Output = Self>
  + Shr<u32, Output = Self>
  + SealedByteSeq
{
  /// The [`typenum`] bit width of this sequence.
  type Bits: Unsigned;

  /// The underlying storage representation.
  type Repr: BytesRepr;

  /// The number of active bits.
  const BITS: u32;

  /// The number of canonical big-endian wire bytes, `ceil(BITS / 8)`.
  const BYTES: usize;

  /// Returns an all-zero value.
  #[must_use]
  fn zero() -> Self;

  /// Returns `true` if every bit is zero.
  #[must_use]
  fn is_zero(&self) -> bool;

  /// Returns `None` if every bit is zero, or `Some(self)` otherwise.
  #[must_use]
  fn into_nonzero(self) -> Option<Self>;

  /// Returns `true` if `self` and `other` have identical bits, comparing every word without a
  /// data-dependent branch, as far as the compiler allows.
  #[must_use]
  fn ct_eq(&self, other: &Self) -> bool;

  /// Parses an optional `0x` or `0X` prefix followed by exact `2 * BYTES` ASCII hexadecimal
  /// digits.
  fn try_from_hex_str(s: &str) -> Result<Self, ParseBytesError>;

  /// Parses an optional `0x` or `0X` prefix followed by exact `2 * BYTES` ASCII hexadecimal
  /// digits, panicking on invalid input.
  ///
  /// # Panics
  ///
  /// Panics if the digit count does not equal `2 * BYTES`, any character is not an ASCII
  /// hexadecimal digit, or any bit at or above `Bits` is non-zero.
  #[must_use]
  #[track_caller]
  fn from_hex_str(s: &str) -> Self;

  /// Fills every active byte with `byte` at whole-byte widths.
  #[must_use]
  fn repeat_byte(byte: u8) -> Self
  where
    Self::Bits: WholeBytes;

  /// Returns the [`BYTES`](Self::BYTES) canonical big-endian wire bytes as a fixed-size array (up
  /// to 8192 bits).
  #[must_use]
  fn to_be_bytes<const M: usize>(&self) -> [u8; M]
  where
    u8: LimbArray<Self::Bits, Array = [u8; M]>;

  /// Constructs a value from its [`BYTES`](Self::BYTES) big-endian wire bytes, returning `None` if
  /// any bit at or above `BITS` is non-zero.
  #[must_use]
  fn checked_from_be_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
  where
    u8: LimbArray<Self::Bits, Array = [u8; M]>;

  /// Constructs a value from its [`BYTES`](Self::BYTES) big-endian wire bytes at whole-byte
  /// widths.
  #[must_use]
  fn from_be_bytes<const M: usize>(bytes: [u8; M]) -> Self
  where
    Self::Bits: WholeBytes,
    u8: LimbArray<Self::Bits, Array = [u8; M]>;

  /// Returns the [`BYTES`](Self::BYTES) canonical bytes in little-endian order as a fixed-size
  /// array (up to 8192 bits).
  #[must_use]
  #[inline]
  fn to_le_bytes<const M: usize>(&self) -> [u8; M]
  where
    u8: LimbArray<Self::Bits, Array = [u8; M]>,
  {
    reversed(self.to_be_bytes())
  }

  /// Constructs a value from its [`BYTES`](Self::BYTES) little-endian bytes, returning `None` if
  /// any bit at or above `BITS` (in the last byte) is non-zero.
  #[must_use]
  #[inline]
  fn checked_from_le_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
  where
    u8: LimbArray<Self::Bits, Array = [u8; M]>,
  {
    Self::checked_from_be_bytes(reversed(bytes))
  }

  /// Constructs a value from its [`BYTES`](Self::BYTES) little-endian bytes at whole-byte widths.
  #[must_use]
  #[inline]
  fn from_le_bytes<const M: usize>(bytes: [u8; M]) -> Self
  where
    Self::Bits: WholeBytes,
    u8: LimbArray<Self::Bits, Array = [u8; M]>,
  {
    Self::from_be_bytes(reversed(bytes))
  }

  /// Returns the [`BYTES`](Self::BYTES) canonical bytes in native byte order as a fixed-size array
  /// (up to 8192 bits; big-endian on big-endian targets, little-endian on little-endian targets).
  #[must_use]
  #[inline]
  fn to_ne_bytes<const M: usize>(&self) -> [u8; M]
  where
    u8: LimbArray<Self::Bits, Array = [u8; M]>,
  {
    if cfg!(target_endian = "big") {
      self.to_be_bytes()
    } else {
      self.to_le_bytes()
    }
  }

  /// Constructs a value from its [`BYTES`](Self::BYTES) native-order bytes, returning `None` if
  /// any bit at or above `BITS` is non-zero.
  #[must_use]
  #[inline]
  fn checked_from_ne_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
  where
    u8: LimbArray<Self::Bits, Array = [u8; M]>,
  {
    if cfg!(target_endian = "big") {
      Self::checked_from_be_bytes(bytes)
    } else {
      Self::checked_from_le_bytes(bytes)
    }
  }

  /// Constructs a value from its [`BYTES`](Self::BYTES) native-order bytes at whole-byte widths.
  #[must_use]
  #[inline]
  fn from_ne_bytes<const M: usize>(bytes: [u8; M]) -> Self
  where
    Self::Bits: WholeBytes,
    u8: LimbArray<Self::Bits, Array = [u8; M]>,
  {
    if cfg!(target_endian = "big") {
      Self::from_be_bytes(bytes)
    } else {
      Self::from_le_bytes(bytes)
    }
  }

  /// Copies the [`BYTES`](Self::BYTES) canonical big-endian wire bytes into `dst`.
  ///
  /// # Panics
  ///
  /// Panics if `dst.len() != Self::BYTES`.
  #[track_caller]
  fn copy_be_bytes_to(&self, dst: &mut [u8]);

  /// Copies the [`BYTES`](Self::BYTES) canonical big-endian wire bytes into `dst`, returning an
  /// error if `dst.len() != Self::BYTES`.
  fn try_copy_be_bytes_to(&self, dst: &mut [u8]) -> Result<(), TryFromSliceError>;

  /// Copies the [`BYTES`](Self::BYTES) canonical bytes in little-endian order into `dst`.
  ///
  /// # Panics
  ///
  /// Panics if `dst.len() != Self::BYTES`, leaving `dst` unchanged.
  #[inline]
  #[track_caller]
  fn copy_le_bytes_to(&self, dst: &mut [u8]) {
    self.copy_be_bytes_to(dst);
    dst.reverse();
  }

  /// Copies the [`BYTES`](Self::BYTES) canonical bytes in little-endian order into `dst`, returning
  /// an error without modifying `dst` if `dst.len() != Self::BYTES`.
  #[inline]
  fn try_copy_le_bytes_to(&self, dst: &mut [u8]) -> Result<(), TryFromSliceError> {
    self.try_copy_be_bytes_to(dst)?;
    dst.reverse();
    Ok(())
  }

  /// Constructs a value from an exact-length big-endian wire byte slice.
  ///
  /// # Errors
  ///
  /// Returns [`TryFromSliceError::Length`] if `slice.len() != Self::BYTES`, or
  /// [`TryFromSliceError::Overflow`] if any bit at or above `BITS` is non-zero. On error, heap
  /// storages perform zero allocations.
  fn try_from_slice(slice: &[u8]) -> Result<Self, TryFromSliceError>;

  /// Left-pads `slice` with leading zero bytes to [`BYTES`](Self::BYTES) bytes at whole-byte
  /// widths, placing `slice` at the least-significant end.
  ///
  /// Returns `None` without allocating if `slice.len() > Self::BYTES`.
  #[must_use]
  fn left_padding_from(slice: &[u8]) -> Option<Self>
  where
    Self::Bits: WholeBytes;

  /// Right-pads `slice` with trailing zero bytes to [`BYTES`](Self::BYTES) bytes at whole-byte
  /// widths, placing `slice` at the most-significant end.
  ///
  /// Returns `None` without allocating if `slice.len() > Self::BYTES`.
  #[must_use]
  fn right_padding_from(slice: &[u8]) -> Option<Self>
  where
    Self::Bits: WholeBytes;

  /// Returns canonical big-endian wire byte `index` (`0` is the most significant byte).
  ///
  /// # Panics
  ///
  /// Panics if `index >= Self::BYTES`, reporting the caller.
  #[must_use]
  #[track_caller]
  fn byte(&self, index: usize) -> u8;

  /// Returns the bit at `index` (`0` = LSB), or `false` if `index >= BITS`.
  #[must_use]
  fn bit(&self, index: u32) -> bool;

  /// Sets the bit at `index` (`0` = LSB) to `value` in place, in the storages that hold their
  /// value themselves or in a `Box`.
  ///
  /// # Panics
  ///
  /// Panics if `index >= Self::BITS`, reporting the caller.
  #[track_caller]
  fn set_bit(&mut self, index: u32, value: bool)
  where
    Self::Repr: BytesReprMut;

  /// Returns the number of one bits.
  #[must_use]
  fn count_ones(&self) -> u32;

  /// Returns the number of zero bits in `BITS` bits.
  #[must_use]
  fn count_zeros(&self) -> u32;

  /// Returns the number of leading zero bits from MSB down (`BITS` for zero).
  #[must_use]
  fn leading_zeros(&self) -> u32;

  /// Returns the number of trailing zero bits from LSB up (`BITS` for zero).
  #[must_use]
  fn trailing_zeros(&self) -> u32;

  /// Returns the number of leading one bits from MSB down.
  #[must_use]
  fn leading_ones(&self) -> u32;

  /// Returns the number of trailing one bits from LSB up.
  #[must_use]
  fn trailing_ones(&self) -> u32;

  /// Returns the index (`0..BITS`) of the most significant one bit, or `None` for zero.
  #[must_use]
  fn highest_one(&self) -> Option<u32>;

  /// Returns the index (`0..BITS`) of the least significant one bit, or `None` for zero.
  #[must_use]
  fn lowest_one(&self) -> Option<u32>;

  /// Reverses the order of the `BITS` active bits.
  #[must_use]
  fn reverse_bits(&self) -> Self;

  /// Rotates the `BITS` active bits left (toward MSB) by `n` places modulo `BITS`. A place is a
  /// bit, while the `rotate_left` of a slice counts bytes.
  #[must_use]
  fn rotate_left(&self, n: u32) -> Self;

  /// Rotates the `BITS` active bits right (toward LSB) by `n` places modulo `BITS`. A place is a
  /// bit, while the `rotate_right` of a slice counts bytes.
  #[must_use]
  fn rotate_right(&self, n: u32) -> Self;

  /// Reverses the order of the [`BYTES`](Self::BYTES) bytes at whole-byte widths.
  #[must_use]
  fn swap_bytes(&self) -> Self
  where
    Self::Bits: WholeBytes;

  /// Returns the [`BYTES`](Self::BYTES) canonical big-endian wire bytes in a `Vec<u8>`.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[must_use]
  fn to_vec(&self) -> std::vec::Vec<u8>;
}

/// Const-layer extension of [`FixedByteSeq`] for inline `Copy` storages (`R: InlineBytesRepr`),
/// exposing [`ZERO`](Self::ZERO) and compound assignment operators.
///
/// This trait is sealed and cannot be implemented outside this crate.
pub trait ConstFixedByteSeq:
  FixedByteSeq<Repr: InlineBytesRepr>
  + Copy
  + BitAndAssign<Self>
  + for<'a> BitAndAssign<&'a Self>
  + BitOrAssign<Self>
  + for<'a> BitOrAssign<&'a Self>
  + BitXorAssign<Self>
  + for<'a> BitXorAssign<&'a Self>
  + ShlAssign<u32>
  + for<'a> ShlAssign<&'a u32>
  + ShrAssign<u32>
  + for<'a> ShrAssign<&'a u32>
{
  /// All zero bits.
  const ZERO: Self;
}

impl<B: FitsBytes<R>, R: BytesRepr> FixedByteSeq for FixedBytes<B, R> {
  type Bits = B;
  type Repr = R;

  const BITS: u32 = Self::BITS;
  const BYTES: usize = Self::BYTES;

  #[inline]
  fn zero() -> Self {
    Self::wrap(R::zero(Token::new()))
  }

  #[inline]
  fn is_zero(&self) -> bool {
    self.repr.is_zero(Token::new())
  }

  #[inline]
  fn into_nonzero(self) -> Option<Self> {
    if self.repr.is_zero(Token::new()) {
      None
    } else {
      Some(self)
    }
  }

  #[inline]
  fn ct_eq(&self, other: &Self) -> bool {
    self.repr.ct_eq(&other.repr, Token::new())
  }

  #[inline]
  fn try_from_hex_str(s: &str) -> Result<Self, ParseBytesError> {
    R::try_from_hex_str(s, Self::BITS, Token::new()).map(Self::wrap)
  }

  #[inline]
  #[track_caller]
  fn from_hex_str(s: &str) -> Self {
    match <Self as FixedByteSeq>::try_from_hex_str(s) {
      Ok(value) => value,
      Err(err) => hex_str_panic(err),
    }
  }

  #[inline]
  fn repeat_byte(byte: u8) -> Self
  where
    B: WholeBytes,
  {
    Self::wrap(R::repeat_byte(byte, Self::BITS, Token::new()))
  }

  #[inline]
  fn to_be_bytes<const M: usize>(&self) -> [u8; M]
  where
    u8: LimbArray<B, Array = [u8; M]>,
  {
    let mut out = [0u8; M];
    self.repr.write_be_bytes(&mut out, Token::new());
    out
  }

  #[inline]
  fn checked_from_be_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
  where
    u8: LimbArray<B, Array = [u8; M]>,
  {
    <Self as FixedByteSeq>::try_from_slice(&bytes).ok()
  }

  #[inline]
  fn from_be_bytes<const M: usize>(bytes: [u8; M]) -> Self
  where
    B: WholeBytes,
    u8: LimbArray<B, Array = [u8; M]>,
  {
    Self::wrap(R::from_be_slice(&bytes, 0, Token::new()))
  }

  #[inline]
  #[track_caller]
  fn copy_be_bytes_to(&self, dst: &mut [u8]) {
    if dst.len() != Self::BYTES {
      copy_len_panic();
    }
    self.repr.write_be_bytes(dst, Token::new());
  }

  #[inline]
  fn try_copy_be_bytes_to(&self, dst: &mut [u8]) -> Result<(), TryFromSliceError> {
    if dst.len() != Self::BYTES {
      return Err(TryFromSliceError::Length);
    }
    self.repr.write_be_bytes(dst, Token::new());
    Ok(())
  }

  #[inline]
  fn try_from_slice(slice: &[u8]) -> Result<Self, TryFromSliceError> {
    R::try_read_be_bytes(slice, Self::BITS, Token::new()).map(Self::wrap)
  }

  #[inline]
  fn left_padding_from(slice: &[u8]) -> Option<Self>
  where
    B: WholeBytes,
  {
    if slice.len() > Self::BYTES {
      return None;
    }
    Some(Self::wrap(R::from_be_slice(slice, 0, Token::new())))
  }

  #[inline]
  fn right_padding_from(slice: &[u8]) -> Option<Self>
  where
    B: WholeBytes,
  {
    if slice.len() > Self::BYTES {
      return None;
    }
    let zeros = Self::BYTES - slice.len();
    Some(Self::wrap(R::from_be_slice(slice, zeros, Token::new())))
  }

  #[inline]
  #[track_caller]
  fn byte(&self, index: usize) -> u8 {
    if index >= Self::BYTES {
      byte_index_panic();
    }
    self.repr.be_byte_at(index, Self::BITS, Token::new())
  }

  #[inline]
  fn bit(&self, index: u32) -> bool {
    self.repr.bit(index, Self::BITS, Token::new())
  }

  #[inline]
  #[track_caller]
  fn set_bit(&mut self, index: u32, value: bool)
  where
    R: BytesReprMut,
  {
    self.repr.set_bit(index, value, Self::BITS, Token::new());
  }

  #[inline]
  fn count_ones(&self) -> u32 {
    self.repr.count_ones(Token::new())
  }

  #[inline]
  fn count_zeros(&self) -> u32 {
    Self::BITS - self.repr.count_ones(Token::new())
  }

  #[inline]
  fn leading_zeros(&self) -> u32 {
    self.repr.leading_zeros_bits(Self::BITS, Token::new())
  }

  #[inline]
  fn trailing_zeros(&self) -> u32 {
    self.repr.trailing_zeros_bits(Self::BITS, Token::new())
  }

  #[inline]
  fn leading_ones(&self) -> u32 {
    self.repr.leading_ones_bits(Self::BITS, Token::new())
  }

  #[inline]
  fn trailing_ones(&self) -> u32 {
    self.repr.trailing_ones_bits(Self::BITS, Token::new())
  }

  #[inline]
  fn highest_one(&self) -> Option<u32> {
    (Self::BITS - self.repr.leading_zeros_bits(Self::BITS, Token::new())).checked_sub(1)
  }

  #[inline]
  fn lowest_one(&self) -> Option<u32> {
    let index = self.repr.trailing_zeros_bits(Self::BITS, Token::new());
    if index == Self::BITS {
      None
    } else {
      Some(index)
    }
  }

  #[inline]
  fn reverse_bits(&self) -> Self {
    Self::wrap(self.repr.reverse_bits_bits(Self::BITS, Token::new()))
  }

  #[inline]
  fn rotate_left(&self, n: u32) -> Self {
    Self::wrap(self.repr.rotate_left_bits(n, Self::BITS, Token::new()))
  }

  #[inline]
  fn rotate_right(&self, n: u32) -> Self {
    Self::wrap(self.repr.rotate_right_bits(n, Self::BITS, Token::new()))
  }

  #[inline]
  fn swap_bytes(&self) -> Self
  where
    B: WholeBytes,
  {
    Self::wrap(self.repr.swap_bytes_bits(Self::BITS, Token::new()))
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  fn to_vec(&self) -> std::vec::Vec<u8> {
    FixedBytes::to_vec(self)
  }
}

impl<B: FitsBytes<R>, R: InlineBytesRepr> ConstFixedByteSeq for FixedBytes<B, R> {
  const ZERO: Self = Self::ZERO;
}
