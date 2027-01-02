//! Heap storages for [`FixedBytes`]: `Box<[L; N]>`, `Rc<[L; N]>`, and `Arc<[L; N]>` under the
//! `std` or `alloc` feature, and `triomphe::Arc<[L; N]>` under the `triomphe` feature on targets
//! with atomic pointers.

#[cfg(any(feature = "std", feature = "alloc"))]
use core::borrow::BorrowMut;
use core::{borrow::Borrow, cmp::Ordering};
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc, vec::Vec};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;

#[cfg(any(feature = "std", feature = "alloc"))]
use super::repr::{BytesCoreMut, BytesReprMut};
use super::{
  BytesRepr, FillsBytes, FitsBytes, FixedBytes, InlineBytesRepr, ParseBytesError,
  TryFromSliceError,
  repr::{BytesCore, check_hex_str, hex_str_panic, sets_unused_bits},
  reversed,
  width::{BytesFillOf, BytesFitOf},
};
use crate::{
  integer::byte_count,
  layout::Token,
  width::{ArrayLimb, LimbArray, WholeBytes},
};

/// Holds an unpublished unique owner whose byte payload is lent to a fallible closure.
/// `commit` hands out the pointer on success; dropping without committing frees it after wiping
/// the whole payload when `zeroize` is enabled, including when the closure panics.
struct Pending<P, const N: usize> {
  ptr: Option<P>,
  payload: fn(&mut P) -> &mut [u8; N],
}

impl<P, const N: usize> Pending<P, N> {
  #[inline]
  fn new(ptr: P, payload: fn(&mut P) -> &mut [u8; N]) -> Self {
    Self {
      ptr: Some(ptr),
      payload,
    }
  }

  #[inline]
  fn bytes_mut(&mut self) -> &mut [u8; N] {
    let ptr = self.ptr.as_mut().expect("pending owner is live");
    (self.payload)(ptr)
  }

  #[inline]
  fn commit(mut self) -> P {
    self.ptr.take().expect("pending owner is live")
  }
}

#[cfg(feature = "zeroize")]
impl<P, const N: usize> Drop for Pending<P, N> {
  #[inline]
  fn drop(&mut self) {
    if let Some(ref mut ptr) = self.ptr {
      ::zeroize::Zeroize::zeroize((self.payload)(ptr).as_mut_slice());
    }
  }
}

/// An inline array storage `[L; N]` (`L` in `u8`, `u16`, `u32`, `u64`, `u128`) backing a heap
/// pointer storage of [`FixedBytes`].
pub trait ArrayBytesRepr: InlineBytesRepr + BytesCore<Inline = Self> {
  /// [`BytesCore::into_vec`] of the array in a `Box`.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  fn boxed_into_vec(boxed: Box<Self>, bits: u32, token: Token) -> Vec<u8> {
    <Self as BytesCore>::with_be_bytes(&boxed, bits, |bytes| bytes.to_vec(), token)
  }

  /// Fallible big-endian byte fill for heap storages above the inline staging limit.
  fn try_from_be_bytes_heap<P, E>(
    bits: u32,
    fill: impl FnOnce(&mut [u8]) -> Result<(), E>,
    alloc_zero: fn() -> P,
    payload_mut: fn(&mut P) -> &mut Self,
    build_from_slice: impl FnOnce(&[u8]) -> P,
    from_inline: fn(Self) -> P,
  ) -> Result<P, E>;

  /// Writes `byte` into the low `bytes` active bytes of `out` and zeroes leading words.
  fn repeat_byte_into(out: &mut Self, byte: u8, bytes: usize, token: Token);

  /// Writes big-endian `src` followed by `zeros` zero bytes into `out`, overwriting every word.
  fn from_be_slice_into(out: &mut Self, src: &[u8], zeros: usize, token: Token);

  /// Writes validated ASCII hexadecimal digits into `out`, overwriting every word.
  fn from_hex_digits_into(out: &mut Self, digits: &[u8], token: Token);

  /// Writes `bits` bits from ascending LSB-first 64-bit words into `out`, overwriting every word.
  fn from_le_words_into(out: &mut Self, word: impl Fn(usize) -> u64, bits: u32, token: Token);

  /// Writes `lhs & rhs` into `out`.
  fn and_into(out: &mut Self, lhs: &Self, rhs: &Self, token: Token);

  /// Writes `lhs | rhs` into `out`.
  fn or_into(out: &mut Self, lhs: &Self, rhs: &Self, token: Token);

  /// Writes `lhs ^ rhs` into `out`.
  fn xor_into(out: &mut Self, lhs: &Self, rhs: &Self, token: Token);

  /// Writes `!value` masked to `bits` bits into `out`.
  fn not_bits_into(out: &mut Self, value: &Self, bits: u32, token: Token);

  /// Writes `value << rhs` masked to `bits` bits into `out`.
  fn shl_into(out: &mut Self, value: &Self, rhs: u32, bits: u32, token: Token);

  /// Writes `value >> rhs` for `bits` bits into `out`.
  fn shr_into(out: &mut Self, value: &Self, rhs: u32, bits: u32, token: Token);

  /// Writes the `bits` active bits of `value` rotated left by `n` into `out`.
  fn rotate_left_into(out: &mut Self, value: &Self, n: u32, bits: u32, token: Token);

  /// Writes the `bits` active bits of `value` rotated right by `n` into `out`.
  fn rotate_right_into(out: &mut Self, value: &Self, n: u32, bits: u32, token: Token);

  /// Writes the `bits` active bits of `value` in reverse order into `out`.
  fn reverse_bits_into(out: &mut Self, value: &Self, bits: u32, token: Token);

  /// Writes the `bits / 8` active bytes of `value` in reverse order into `out`.
  fn swap_bytes_into(out: &mut Self, value: &Self, bits: u32, token: Token);
}

macro_rules! bytes_destinations {
  ($layer:ident) => {
    #[inline]
    fn repeat_byte_into(out: &mut Self, byte: u8, bytes: usize, _: Token) {
      super::repr::$layer::repeat_byte_into(out, byte, bytes);
    }

    #[inline]
    fn from_be_slice_into(out: &mut Self, src: &[u8], zeros: usize, _: Token) {
      super::repr::$layer::from_be_slice_into(out, src, zeros);
    }

    #[inline]
    fn from_hex_digits_into(out: &mut Self, digits: &[u8], _: Token) {
      super::repr::$layer::from_hex_digits_into(out, digits);
    }

    #[inline]
    fn from_le_words_into(out: &mut Self, word: impl Fn(usize) -> u64, bits: u32, _: Token) {
      super::repr::$layer::from_le_words_into(out, word, bits);
    }

    #[inline]
    fn and_into(out: &mut Self, lhs: &Self, rhs: &Self, _: Token) {
      super::repr::$layer::and_into(out, lhs, rhs);
    }

    #[inline]
    fn or_into(out: &mut Self, lhs: &Self, rhs: &Self, _: Token) {
      super::repr::$layer::or_into(out, lhs, rhs);
    }

    #[inline]
    fn xor_into(out: &mut Self, lhs: &Self, rhs: &Self, _: Token) {
      super::repr::$layer::xor_into(out, lhs, rhs);
    }

    #[inline]
    fn not_bits_into(out: &mut Self, value: &Self, bits: u32, _: Token) {
      super::repr::$layer::not_bits_into(out, value, bits);
    }

    #[inline]
    fn shl_into(out: &mut Self, value: &Self, rhs: u32, bits: u32, _: Token) {
      super::repr::$layer::shl_into(out, value, rhs, bits);
    }

    #[inline]
    fn shr_into(out: &mut Self, value: &Self, rhs: u32, bits: u32, _: Token) {
      super::repr::$layer::shr_into(out, value, rhs, bits);
    }

    #[inline]
    fn rotate_left_into(out: &mut Self, value: &Self, n: u32, bits: u32, _: Token) {
      super::repr::$layer::rotate_left_into(out, value, n, bits);
    }

    #[inline]
    fn rotate_right_into(out: &mut Self, value: &Self, n: u32, bits: u32, _: Token) {
      super::repr::$layer::rotate_right_into(out, value, n, bits);
    }

    #[inline]
    fn reverse_bits_into(out: &mut Self, value: &Self, bits: u32, _: Token) {
      super::repr::$layer::reverse_bits_into(out, value, bits);
    }

    #[inline]
    fn swap_bytes_into(out: &mut Self, value: &Self, bits: u32, _: Token) {
      super::repr::$layer::swap_bytes_into(out, value, bits);
    }
  };
}

macro_rules! impl_array_bytes_repr {
  ($($limb:ident => $layer:ident),+ $(,)?) => {$(
    impl<const N: usize> ArrayBytesRepr for [$limb; N] {
      #[inline]
      fn try_from_be_bytes_heap<P, E>(
        bits: u32,
        fill: impl FnOnce(&mut [u8]) -> Result<(), E>,
        _alloc_zero: fn() -> P,
        _payload_mut: fn(&mut P) -> &mut Self,
        build_from_slice: impl FnOnce(&[u8]) -> P,
        from_inline: fn(Self) -> P,
      ) -> Result<P, E> {
        #[cfg(any(feature = "std", feature = "alloc"))]
        {
          let _ = from_inline;
          let mut buf = crate::int::work::WorkBuf::new(std::vec![0u8; byte_count(bits)]);
          fill(&mut buf)?;
          Ok(build_from_slice(&buf))
        }
        #[cfg(not(any(feature = "std", feature = "alloc")))]
        {
          let _ = build_from_slice;
          <Self as BytesCore>::try_from_be_bytes_with(bits, fill, Token::new()).map(from_inline)
        }
      }

      bytes_destinations!($layer);
    }
  )+};
}

impl_array_bytes_repr!(
  u16 => array_u16,
  u32 => array_u32,
  u64 => array_u64,
  u128 => array_u128,
);

impl<const N: usize> ArrayBytesRepr for [u8; N] {
  /// Moves the allocation into the vector where the wire bytes fill the array.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  fn boxed_into_vec(boxed: Box<Self>, bits: u32, token: Token) -> Vec<u8> {
    if byte_count(bits) == N {
      let bytes: Box<[u8]> = boxed;
      Vec::from(bytes)
    } else {
      <Self as BytesCore>::with_be_bytes(&boxed, bits, |bytes| bytes.to_vec(), token)
    }
  }

  #[inline]
  fn try_from_be_bytes_heap<P, E>(
    bits: u32,
    fill: impl FnOnce(&mut [u8]) -> Result<(), E>,
    alloc_zero: fn() -> P,
    payload_mut: fn(&mut P) -> &mut Self,
    _build_from_slice: impl FnOnce(&[u8]) -> P,
    _from_inline: fn(Self) -> P,
  ) -> Result<P, E> {
    let mut pending = Pending::new(alloc_zero(), payload_mut);
    let start = N - byte_count(bits);
    fill(&mut pending.bytes_mut()[start..])?;
    Ok(pending.commit())
  }

  bytes_destinations!(array_u8);
}

macro_rules! heap_bytes_storage {
  ($pointer:ident, $zero:ident, $build:ident, $kind:ident, [$cfg:meta]) => {
    impl<B, L, const N: usize> BytesFitOf<$pointer<[L; N]>> for B where B: BytesFitOf<[L; N]> {}

    impl<B, L, const N: usize> BytesFillOf<$pointer<[L; N]>> for B where B: BytesFillOf<[L; N]> {}

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<L: ArrayLimb, const N: usize> BytesRepr for $pointer<[L; N]>
    where
      [L; N]: ArrayBytesRepr,
    {
    }

    heap_bytes_storage!(@mut_impls $kind, $pointer, [$cfg]);

    impl<L: ArrayLimb, const N: usize> BytesCore for $pointer<[L; N]>
    where
      [L; N]: ArrayBytesRepr,
    {
      type Inline = [L; N];

      #[cfg(feature = "parity-scale-codec")]
      const HEAP_BYTES: Option<usize> = crate::width::heap_bytes!($pointer, [L; N]);

      #[inline(always)]
      fn inline(&self, _: Token) -> &[L; N] {
        self.borrow()
      }

      #[inline]
      fn from_inline(value: &[L; N], _: Token) -> Self {
        crate::width::heap::$build(L::ZERO, |out| out.copy_from_slice(value)).0
      }

      #[inline]
      fn build<T>(fill: impl FnOnce(&mut [L; N]) -> T, _: Token) -> (Self, T) {
        crate::width::heap::$build(L::ZERO, fill)
      }

      heap_bytes_storage!(@set_inline $kind);
      heap_bytes_storage!(@inline_mut $kind);

      heap_bytes_storage!(@into_vec $kind);

      #[inline]
      fn zero(_: Token) -> Self {
        crate::width::heap::$zero()
      }

      #[inline]
      fn is_zero(&self, token: Token) -> bool {
        <[L; N] as BytesCore>::is_zero(self.borrow(), token)
      }

      #[inline]
      fn ct_eq(&self, other: &Self, token: Token) -> bool {
        <[L; N] as BytesCore>::ct_eq(self.borrow(), other.borrow(), token)
      }

      #[inline]
      fn compare(&self, other: &Self, token: Token) -> Ordering {
        <[L; N] as BytesCore>::compare(self.borrow(), other.borrow(), token)
      }

      #[inline]
      fn with_be_bytes<T>(&self, bits: u32, read: impl FnOnce(&[u8]) -> T, token: Token) -> T {
        <[L; N] as BytesCore>::with_be_bytes(self.borrow(), bits, read, token)
      }

      #[inline]
      fn try_from_be_bytes_with<E>(
        bits: u32,
        fill: impl FnOnce(&mut [u8]) -> Result<(), E>,
        token: Token,
      ) -> Result<Self, E> {
        if const { crate::width::heap::stages_box::<[L; N]>() } {
          return <[L; N] as BytesCore>::try_from_be_bytes_with(bits, fill, token).map(Self::new);
        }
        <[L; N] as ArrayBytesRepr>::try_from_be_bytes_heap(
          bits,
          fill,
          crate::width::heap::$zero,
          heap_bytes_storage!(@payload_mut $kind),
          |bytes| {
            crate::width::heap::$build(L::ZERO, |out| {
              <[L; N] as ArrayBytesRepr>::from_be_slice_into(out, bytes, 0, token);
            })
            .0
          },
          Self::new,
        )
      }

      #[inline]
      fn with_text_buffer<T>(write: impl FnOnce(&mut [u8]) -> T, token: Token) -> T {
        <[L; N] as BytesCore>::with_text_buffer(write, token)
      }

      #[inline]
      fn repeat_byte(byte: u8, bits: u32, token: Token) -> Self {
        let bytes = byte_count(bits);
        crate::width::heap::$build(L::ZERO, |out| {
          <[L; N] as ArrayBytesRepr>::repeat_byte_into(out, byte, bytes, token);
        })
        .0
      }

      #[inline]
      fn write_be_bytes(&self, out: &mut [u8], token: Token) {
        <[L; N] as BytesCore>::write_be_bytes(self.borrow(), out, token);
      }

      #[inline]
      fn try_read_be_bytes(src: &[u8], bits: u32, token: Token) -> Result<Self, TryFromSliceError> {
        if src.len() != byte_count(bits) {
          return Err(TryFromSliceError::Length);
        }
        if sets_unused_bits(src, bits) {
          return Err(TryFromSliceError::Overflow);
        }
        Ok(
          crate::width::heap::$build(L::ZERO, |out| {
            <[L; N] as ArrayBytesRepr>::from_be_slice_into(out, src, 0, token);
          })
          .0,
        )
      }

      #[inline]
      fn from_be_slice(src: &[u8], zeros: usize, token: Token) -> Self {
        crate::width::heap::$build(L::ZERO, |out| {
          <[L; N] as ArrayBytesRepr>::from_be_slice_into(out, src, zeros, token);
        })
        .0
      }

      #[inline]
      fn try_from_hex_str(src: &str, bits: u32, token: Token) -> Result<Self, ParseBytesError> {
        let digits = check_hex_str(src, bits)?;
        Ok(
          crate::width::heap::$build(L::ZERO, |out| {
            <[L; N] as ArrayBytesRepr>::from_hex_digits_into(out, digits, token);
          })
          .0,
        )
      }

      #[inline]
      fn be_byte_at(&self, index: usize, bits: u32, token: Token) -> u8 {
        <[L; N] as BytesCore>::be_byte_at(self.borrow(), index, bits, token)
      }

      #[inline]
      fn le_word(&self, index: usize, bits: u32, token: Token) -> u64 {
        <[L; N] as BytesCore>::le_word(self.borrow(), index, bits, token)
      }

      #[inline]
      fn from_le_words(word: impl Fn(usize) -> u64, bits: u32, token: Token) -> Self {
        crate::width::heap::$build(L::ZERO, |out| {
          <[L; N] as ArrayBytesRepr>::from_le_words_into(out, word, bits, token);
        })
        .0
      }

      #[inline]
      fn and(&self, rhs: &Self, token: Token) -> Self {
        crate::width::heap::$build(L::ZERO, |out| {
          <[L; N] as ArrayBytesRepr>::and_into(out, self.borrow(), rhs.borrow(), token);
        })
        .0
      }

      #[inline]
      fn or(&self, rhs: &Self, token: Token) -> Self {
        crate::width::heap::$build(L::ZERO, |out| {
          <[L; N] as ArrayBytesRepr>::or_into(out, self.borrow(), rhs.borrow(), token);
        })
        .0
      }

      #[inline]
      fn xor(&self, rhs: &Self, token: Token) -> Self {
        crate::width::heap::$build(L::ZERO, |out| {
          <[L; N] as ArrayBytesRepr>::xor_into(out, self.borrow(), rhs.borrow(), token);
        })
        .0
      }

      #[inline]
      fn not_bits(&self, bits: u32, token: Token) -> Self {
        crate::width::heap::$build(L::ZERO, |out| {
          <[L; N] as ArrayBytesRepr>::not_bits_into(out, self.borrow(), bits, token);
        })
        .0
      }

      #[inline]
      fn shl_bits(&self, rhs: u32, bits: u32, token: Token) -> Self {
        crate::width::heap::$build(L::ZERO, |out| {
          <[L; N] as ArrayBytesRepr>::shl_into(out, self.borrow(), rhs, bits, token);
        })
        .0
      }

      #[inline]
      fn shr_bits(&self, rhs: u32, bits: u32, token: Token) -> Self {
        crate::width::heap::$build(L::ZERO, |out| {
          <[L; N] as ArrayBytesRepr>::shr_into(out, self.borrow(), rhs, bits, token);
        })
        .0
      }

      #[inline]
      fn bit(&self, index: u32, bits: u32, token: Token) -> bool {
        <[L; N] as BytesCore>::bit(self.borrow(), index, bits, token)
      }

      #[inline]
      fn count_ones(&self, token: Token) -> u32 {
        <[L; N] as BytesCore>::count_ones(self.borrow(), token)
      }

      #[inline]
      fn leading_zeros_bits(&self, bits: u32, token: Token) -> u32 {
        <[L; N] as BytesCore>::leading_zeros_bits(self.borrow(), bits, token)
      }

      #[inline]
      fn common_prefix_len_bits(&self, other: &Self, bits: u32, token: Token) -> u32 {
        <[L; N] as BytesCore>::common_prefix_len_bits(self.borrow(), other.borrow(), bits, token)
      }

      #[inline]
      fn trailing_zeros_bits(&self, bits: u32, token: Token) -> u32 {
        <[L; N] as BytesCore>::trailing_zeros_bits(self.borrow(), bits, token)
      }

      #[inline]
      fn leading_ones_bits(&self, bits: u32, token: Token) -> u32 {
        <[L; N] as BytesCore>::leading_ones_bits(self.borrow(), bits, token)
      }

      #[inline]
      fn trailing_ones_bits(&self, bits: u32, token: Token) -> u32 {
        <[L; N] as BytesCore>::trailing_ones_bits(self.borrow(), bits, token)
      }

      #[inline]
      fn reverse_bits_bits(&self, bits: u32, token: Token) -> Self {
        crate::width::heap::$build(L::ZERO, |out| {
          <[L; N] as ArrayBytesRepr>::reverse_bits_into(out, self.borrow(), bits, token);
        })
        .0
      }

      #[inline]
      fn rotate_left_bits(&self, n: u32, bits: u32, token: Token) -> Self {
        crate::width::heap::$build(L::ZERO, |out| {
          <[L; N] as ArrayBytesRepr>::rotate_left_into(out, self.borrow(), n, bits, token);
        })
        .0
      }

      #[inline]
      fn rotate_right_bits(&self, n: u32, bits: u32, token: Token) -> Self {
        crate::width::heap::$build(L::ZERO, |out| {
          <[L; N] as ArrayBytesRepr>::rotate_right_into(out, self.borrow(), n, bits, token);
        })
        .0
      }

      #[inline]
      fn swap_bytes_bits(&self, bits: u32, token: Token) -> Self {
        crate::width::heap::$build(L::ZERO, |out| {
          <[L; N] as ArrayBytesRepr>::swap_bytes_into(out, self.borrow(), bits, token);
        })
        .0
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<B, L, const N: usize> FixedBytes<B, $pointer<[L; N]>>
    where
      B: FitsBytes<$pointer<[L; N]>>,
      L: ArrayLimb,
      [L; N]: ArrayBytesRepr,
    {
      /// Returns an all-zero value allocated on the heap.
      #[must_use]
      #[inline]
      pub fn zero() -> Self {
        Self::wrap(crate::width::heap::$zero())
      }

      /// Returns `true` if every bit is zero.
      #[must_use]
      #[inline]
      pub fn is_zero(&self) -> bool {
        <[L; N] as BytesCore>::is_zero(self.repr.borrow(), Token::new())
      }

      /// Returns `None` if every bit is zero, or `Some(self)` otherwise.
      #[must_use]
      #[inline]
      pub fn into_nonzero(self) -> Option<Self> {
        if self.is_zero() { None } else { Some(self) }
      }

      /// Returns `true` if `self` and `other` have identical bits, comparing every word without a
      /// data-dependent branch, as far as the compiler allows.
      #[must_use]
      #[inline]
      pub fn ct_eq(&self, other: &Self) -> bool {
        <[L; N] as BytesCore>::ct_eq(self.repr.borrow(), other.repr.borrow(), Token::new())
      }

      /// Parses an optional `0x` or `0X` prefix followed by exact `2 * BYTES` ASCII hexadecimal
      /// digits, returning an error without allocating on invalid input.
      #[inline]
      pub fn try_from_hex_str(s: &str) -> Result<Self, ParseBytesError> {
        <$pointer<[L; N]> as BytesCore>::try_from_hex_str(s, Self::BITS, Token::new())
          .map(Self::wrap)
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
      pub fn from_hex_str(s: &str) -> Self {
        match Self::try_from_hex_str(s) {
          Ok(value) => value,
          Err(err) => hex_str_panic(err),
        }
      }

      /// Fills every active byte with `byte` at whole-byte widths.
      #[must_use]
      #[inline]
      pub fn repeat_byte(byte: u8) -> Self
      where
        B: WholeBytes,
      {
        Self::wrap(<$pointer<[L; N]> as BytesCore>::repeat_byte(
          byte,
          Self::BITS,
          Token::new(),
        ))
      }

      /// Returns the [`BYTES`](Self::BYTES) canonical big-endian wire bytes as a fixed-size array
      /// (up to 8192 bits).
      #[must_use]
      #[inline]
      pub fn to_be_bytes<const M: usize>(&self) -> [u8; M]
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        let mut out = [0u8; M];
        <[L; N] as BytesCore>::write_be_bytes(self.repr.borrow(), &mut out, Token::new());
        out
      }

      /// Constructs a value from its [`BYTES`](Self::BYTES) big-endian wire bytes, returning
      /// `None` without allocating if any bit at or above `Bits` is non-zero.
      #[must_use]
      #[inline]
      pub fn checked_from_be_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        <$pointer<[L; N]> as BytesCore>::try_read_be_bytes(&bytes, Self::BITS, Token::new())
          .ok()
          .map(Self::wrap)
      }

      /// Constructs a value from its [`BYTES`](Self::BYTES) big-endian wire bytes at whole-byte
      /// widths.
      #[must_use]
      #[inline]
      pub fn from_be_bytes<const M: usize>(bytes: [u8; M]) -> Self
      where
        B: WholeBytes,
        u8: LimbArray<B, Array = [u8; M]>,
      {
        Self::wrap(<$pointer<[L; N]> as BytesCore>::from_be_slice(
          &bytes,
          0,
          Token::new(),
        ))
      }

      /// Returns the [`BYTES`](Self::BYTES) canonical bytes in little-endian order as a fixed-size
      /// array (up to 8192 bits).
      #[must_use]
      #[inline]
      pub fn to_le_bytes<const M: usize>(&self) -> [u8; M]
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        reversed(self.to_be_bytes())
      }

      /// Constructs a value from its [`BYTES`](Self::BYTES) little-endian bytes, returning `None`
      /// without allocating if any bit at or above `Bits` (in the last byte) is non-zero.
      #[must_use]
      #[inline]
      pub fn checked_from_le_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
      where
        u8: LimbArray<B, Array = [u8; M]>,
      {
        Self::checked_from_be_bytes(reversed(bytes))
      }

      /// Constructs a value from its [`BYTES`](Self::BYTES) little-endian bytes at whole-byte
      /// widths.
      #[must_use]
      #[inline]
      pub fn from_le_bytes<const M: usize>(bytes: [u8; M]) -> Self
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
      pub fn to_ne_bytes<const M: usize>(&self) -> [u8; M]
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
      /// without allocating if any bit at or above `Bits` is non-zero.
      #[must_use]
      #[inline]
      pub fn checked_from_ne_bytes<const M: usize>(bytes: [u8; M]) -> Option<Self>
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
      pub fn from_ne_bytes<const M: usize>(bytes: [u8; M]) -> Self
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

      /// Borrows the underlying MSB-first word array on the heap.
      #[must_use]
      #[inline]
      pub fn as_words(&self) -> &[L; N] {
        self.repr.borrow()
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<B, const N: usize> FixedBytes<B, $pointer<[u8; N]>>
    where
      B: FitsBytes<$pointer<[u8; N]>>,
    {
      /// Borrows the underlying big-endian byte array on the heap.
      #[must_use]
      #[inline]
      pub fn as_bytes(&self) -> &[u8; N] {
        self.repr.borrow()
      }

      /// Borrows the [`BYTES`](Self::BYTES) canonical big-endian wire bytes on the heap.
      #[must_use]
      #[inline]
      pub fn as_slice(&self) -> &[u8] {
        let raw: &[u8; N] = self.repr.borrow();
        &raw[N - Self::BYTES..]
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<B, L, const N: usize> From<FixedBytes<B, $pointer<[L; N]>>> for $pointer<[L; N]> {
      /// Moves out the underlying heap pointer without copying.
      #[inline]
      fn from(value: FixedBytes<B, $pointer<[L; N]>>) -> Self {
        value.repr
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<B, L, const N: usize> From<$pointer<[L; N]>> for FixedBytes<B, $pointer<[L; N]>>
    where
      B: FillsBytes<$pointer<[L; N]>>,
      L: ArrayLimb,
      [L; N]: ArrayBytesRepr,
    {
      /// Wraps an existing heap pointer whose width fills the array without copying.
      #[inline]
      fn from(words: $pointer<[L; N]>) -> Self {
        Self::wrap(words)
      }
    }
  };
  (@payload_mut in_place) => {
    |ptr: &mut Self| &mut **ptr
  };
  (@payload_mut shared) => {
    |ptr: &mut Self| Self::get_mut(ptr).expect("fresh result is unique")
  };
  (@set_inline in_place) => {
    #[inline]
    fn set_inline(&mut self, value: &[L; N], _: Token) {
      BorrowMut::<[L; N]>::borrow_mut(self).copy_from_slice(value);
    }
  };
  (@set_inline shared) => {
    #[inline]
    fn set_inline(&mut self, value: &[L; N], token: Token) {
      *self = <Self as BytesCore>::from_inline(value, token);
    }
  };
  (@inline_mut in_place) => {
    #[inline(always)]
    fn inline_mut(&mut self, _: Token) -> Option<&mut [L; N]> {
      Some(BorrowMut::<[L; N]>::borrow_mut(self))
    }
  };
  (@inline_mut shared) => {
    #[inline(always)]
    fn inline_mut(&mut self, _: Token) -> Option<&mut [L; N]> {
      None
    }
  };
  (@into_vec in_place) => {
    #[inline]
    fn into_vec(self, bits: u32, token: Token) -> Vec<u8> {
      <[L; N] as ArrayBytesRepr>::boxed_into_vec(self, bits, token)
    }
  };
  (@into_vec shared) => {};
  (@mut_impls in_place, $pointer:ident, [$cfg:meta]) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<L: ArrayLimb, const N: usize> BytesReprMut for $pointer<[L; N]> where
      [L; N]: ArrayBytesRepr
    {
    }

    impl<L: ArrayLimb, const N: usize> BytesCoreMut for $pointer<[L; N]>
    where
      [L; N]: ArrayBytesRepr,
    {
      #[inline]
      #[track_caller]
      fn set_bit(&mut self, index: u32, value: bool, bits: u32, token: Token) {
        <[L; N] as BytesCoreMut>::set_bit(self.borrow_mut(), index, value, bits, token);
      }

      #[cfg(feature = "zeroize")]
      #[inline]
      fn zeroize_repr(&mut self, token: Token) {
        <[L; N] as BytesCoreMut>::zeroize_repr(BorrowMut::<[L; N]>::borrow_mut(self), token);
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<B, L, const N: usize> FixedBytes<B, $pointer<[L; N]>>
    where
      B: FillsBytes<$pointer<[L; N]>>,
      L: ArrayLimb,
      [L; N]: ArrayBytesRepr,
    {
      /// Mutably borrows the underlying MSB-first word array on the heap when `Bits` fills the
      /// storage completely.
      #[must_use]
      #[inline]
      pub fn as_words_mut(&mut self) -> &mut [L; N] {
        self.repr.borrow_mut()
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<B, const N: usize> FixedBytes<B, $pointer<[u8; N]>>
    where
      B: FillsBytes<$pointer<[u8; N]>>,
    {
      /// Mutably borrows the underlying big-endian byte array on the heap when `Bits` fills the
      /// storage completely.
      #[must_use]
      #[inline]
      pub fn as_bytes_mut(&mut self) -> &mut [u8; N] {
        self.repr.borrow_mut()
      }

      /// Mutably borrows the [`BYTES`](Self::BYTES) canonical big-endian wire bytes on the heap
      /// when `Bits` fills the storage completely.
      #[must_use]
      #[inline]
      pub fn as_mut_slice(&mut self) -> &mut [u8] {
        let raw: &mut [u8; N] = self.repr.borrow_mut();
        &mut raw[..]
      }
    }
  };
  (@mut_impls shared, $pointer:ident, [$cfg:meta]) => {};
}

#[cfg(any(feature = "std", feature = "alloc"))]
heap_bytes_storage!(
  Box,
  boxed_zero,
  boxed_build,
  in_place,
  [any(feature = "std", feature = "alloc")]
);

#[cfg(any(feature = "std", feature = "alloc"))]
heap_bytes_storage!(
  Rc,
  rc_zero,
  rc_build,
  shared,
  [any(feature = "std", feature = "alloc")]
);

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
heap_bytes_storage!(
  Arc,
  arc_zero,
  arc_build,
  shared,
  [all(
    any(feature = "std", feature = "alloc"),
    target_has_atomic = "ptr"
  )]
);

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
heap_bytes_storage!(
  TriompheArc,
  triomphe_zero,
  triomphe_build,
  shared,
  [all(feature = "triomphe", target_has_atomic = "ptr")]
);
