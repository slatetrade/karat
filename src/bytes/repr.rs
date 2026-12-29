//! Storage traits ([`BytesRepr`], [`BytesReprMut`], [`InlineBytesRepr`]) and core kernels for
//! native registers (`u8`..`u128`) and MSB-first word/byte arrays (`[u8; N]`..`[u128; N]`).

use core::{cmp::Ordering, hint::black_box};

use super::{ParseBytesError, TryFromSliceError};
use crate::{int::input::hex_eight, integer::byte_count, layout::Token};

pub(crate) use sealed::BytesCore;
pub(super) use sealed::{BytesCoreMut, InlineBytesConsts};

mod sealed {
  use core::cmp::Ordering;

  use super::{BytesRepr, ParseBytesError, TryFromSliceError};
  use crate::layout::Token;

  /// Seals [`BytesRepr`](super::BytesRepr) and provides storage-polymorphic operations on the
  /// canonical big-endian bit-sequence representation.
  ///
  /// Every method takes a [`Token`] so external crates cannot invoke sealed core methods even
  /// when `R: BytesRepr` is in scope.
  pub trait BytesCore: Sized {
    /// The inline storage that computes operations for this storage (`Self` for inline storages,
    /// `[L; N]` for heap storages).
    type Inline: BytesCore + Copy;

    /// Bytes of the block holding one value, including reference counts, or none if inline.
    #[cfg(feature = "parity-scale-codec")]
    const HEAP_BYTES: Option<usize> = None;

    /// Borrows the value in its inline storage.
    fn inline(&self, token: Token) -> &Self::Inline;

    /// Wraps an inline value in this storage (allocating once for heap storages).
    fn from_inline(value: &Self::Inline, token: Token) -> Self;

    /// Lends fresh, initialized result storage to a total writer exactly once.
    /// Only the storage escapes with the writer's scalar result.
    fn build<T>(fill: impl FnOnce(&mut Self::Inline) -> T, token: Token) -> (Self, T);

    /// Stores `value` into `self` (in place for inline storages and `Box`, or replacing the
    /// pointer with a new allocation for shared pointers).
    fn set_inline(&mut self, value: &Self::Inline, token: Token);

    /// Mutates the value's inline payload in place when this storage owns it uniquely (native
    /// integers, arrays of words/bytes, and `Box`), returning `None` for shared heap pointers.
    fn update<T>(&mut self, body: impl FnOnce(&mut Self::Inline) -> T, token: Token) -> Option<T>;

    /// Bitwise AND in place (`*self &= *rhs`).
    #[inline]
    fn and_assign(&mut self, rhs: &Self, token: Token) {
      *self = self.and(rhs, token);
    }

    /// Bitwise OR in place (`*self |= *rhs`).
    #[inline]
    fn or_assign(&mut self, rhs: &Self, token: Token) {
      *self = self.or(rhs, token);
    }

    /// Bitwise XOR in place (`*self ^= *rhs`).
    #[inline]
    fn xor_assign(&mut self, rhs: &Self, token: Token) {
      *self = self.xor(rhs, token);
    }

    /// Bitwise NOT in place (`*self = !*self`) masked to `bits` active bits.
    #[inline]
    fn not_bits_assign(&mut self, bits: u32, token: Token) {
      *self = self.not_bits(bits, token);
    }

    /// Logical left shift in place toward MSB by `rhs` bits, masked to `bits` active bits.
    #[inline]
    fn shl_bits_assign(&mut self, rhs: u32, bits: u32, token: Token) {
      *self = self.shl_bits(rhs, bits, token);
    }

    /// Logical right shift in place toward LSB by `rhs` bits, filling high bits with zero.
    #[inline]
    fn shr_bits_assign(&mut self, rhs: u32, bits: u32, token: Token) {
      *self = self.shr_bits(rhs, bits, token);
    }

    /// All zero bits.
    fn zero(token: Token) -> Self;

    /// Returns `true` if every bit is zero.
    fn is_zero(&self, token: Token) -> bool;

    /// Equality of all words, without a data-dependent branch as far as the compiler allows.
    fn ct_eq(&self, other: &Self, token: Token) -> bool;

    /// Compares two values in big-endian lexicographical order.
    fn compare(&self, other: &Self, token: Token) -> Ordering;

    /// Calls `read` with the `ceil(bits / 8)` canonical big-endian wire bytes of the value: its own
    /// bytes in the storages that hold them in wire order (`[u8; N]` and its heap wrappers), and
    /// for words a copy on the stack, in a buffer of the size of the inline storage.
    fn with_be_bytes<T>(&self, bits: u32, read: impl FnOnce(&[u8]) -> T, token: Token) -> T;

    /// The value whose `ceil(bits / 8)` big-endian wire bytes `fill` writes into a zeroed buffer,
    /// or the error of `fill`. The caller checks the bits at or above `bits`, with an error of its
    /// own: `fill` leaves them zero, as [`sets_unused_bits`](super::sets_unused_bits) tells.
    fn try_from_be_bytes_with<E>(
      bits: u32,
      fill: impl FnOnce(&mut [u8]) -> Result<(), E>,
      token: Token,
    ) -> Result<Self, E>;

    /// Calls `write` with a zeroed buffer on the stack of twice the bytes of the inline storage.
    /// It holds the Base58 text of every value, since two characters hold a byte:
    /// `58 * 58 > 256`.
    fn with_text_buffer<T>(write: impl FnOnce(&mut [u8]) -> T, token: Token) -> T;

    /// Fills all `bits / 8` active bytes (where `bits` is a multiple of 8) with `byte`, leaving
    /// any leading storage bytes zero.
    fn repeat_byte(byte: u8, bits: u32, token: Token) -> Self;

    /// Writes `out.len()` (`== ceil(bits / 8)`) canonical big-endian wire bytes into `out`.
    fn write_be_bytes(&self, out: &mut [u8], token: Token);

    /// Reads exact `ceil(bits / 8)` big-endian wire bytes from `src`, rejecting wrong lengths and
    /// non-zero bits at or above `bits`.
    fn try_read_be_bytes(src: &[u8], bits: u32, token: Token) -> Result<Self, TryFromSliceError>;

    /// The value of the big-endian bytes `src` followed by `zeros` zero bytes, which the storage
    /// holds together.
    fn from_be_slice(src: &[u8], zeros: usize, token: Token) -> Self;

    /// Parses optional `0x`/`0X` plus exact `2 * ceil(bits / 8)` ASCII hex digits, rejecting
    /// non-zero bits at or above `bits`.
    fn try_from_hex_str(src: &str, bits: u32, token: Token) -> Result<Self, ParseBytesError>;

    /// Returns canonical big-endian wire byte `index` (`0 <= index < ceil(bits / 8)`, `0` = MSB).
    fn be_byte_at(&self, index: usize, bits: u32, token: Token) -> u8;

    /// Returns the 64-bit word at `index` (LSB-first: bits `64 * index..64 * index + 64`), or
    /// zero beyond the storage.
    fn le_word(&self, index: usize, bits: u32, token: Token) -> u64;

    /// Builds a value of `bits` bits from LSB-first 64-bit words, masking bits at or above `bits`
    /// to zero. Each word is read once, since `word` can decode the digits of a text.
    fn from_le_words(word: impl Fn(usize) -> u64, bits: u32, token: Token) -> Self;

    /// Bitwise AND (`self & rhs`).
    fn and(&self, rhs: &Self, token: Token) -> Self;

    /// Bitwise OR (`self | rhs`).
    fn or(&self, rhs: &Self, token: Token) -> Self;

    /// Bitwise XOR (`self ^ rhs`).
    fn xor(&self, rhs: &Self, token: Token) -> Self;

    /// Bitwise NOT (`!self`) masked to `bits` active bits.
    fn not_bits(&self, bits: u32, token: Token) -> Self;

    /// Logical left shift toward MSB by `rhs` bits, masking bits `>= bits` to zero (`rhs >= bits`
    /// yields zero).
    fn shl_bits(&self, rhs: u32, bits: u32, token: Token) -> Self;

    /// Logical right shift toward LSB by `rhs` bits, filling high bits with zero (`rhs >= bits`
    /// yields zero).
    fn shr_bits(&self, rhs: u32, bits: u32, token: Token) -> Self;

    /// Returns bit `index` (`0` = LSB, `bits - 1` = MSB), or `false` if `index >= bits`.
    fn bit(&self, index: u32, bits: u32, token: Token) -> bool;

    /// Number of set bits.
    fn count_ones(&self, token: Token) -> u32;

    /// Number of leading zero bits from MSB (`bits - 1`) down, returning `bits` for zero.
    fn leading_zeros_bits(&self, bits: u32, token: Token) -> u32;

    /// Number of matching leading bits of `self` and `other` from MSB (`bits - 1`) down.
    fn common_prefix_len_bits(&self, other: &Self, bits: u32, token: Token) -> u32;

    /// Number of trailing zero bits from LSB (`0`) up, returning `bits` for zero.
    fn trailing_zeros_bits(&self, bits: u32, token: Token) -> u32;

    /// Number of leading one bits from MSB (`bits - 1`) down.
    fn leading_ones_bits(&self, bits: u32, token: Token) -> u32;

    /// Number of trailing one bits from LSB (`0`) up.
    fn trailing_ones_bits(&self, bits: u32, token: Token) -> u32;

    /// Reverses the `bits` active bits.
    fn reverse_bits_bits(&self, bits: u32, token: Token) -> Self;

    /// Rotates the `bits` active bits left by `n` places modulo `bits`.
    fn rotate_left_bits(&self, n: u32, bits: u32, token: Token) -> Self;

    /// Rotates the `bits` active bits right by `n` places modulo `bits`.
    fn rotate_right_bits(&self, n: u32, bits: u32, token: Token) -> Self;

    /// Reverses the `bits / 8` active bytes (requires `bits` to be a multiple of 8).
    fn swap_bytes_bits(&self, bits: u32, token: Token) -> Self;

    /// The `ceil(bits / 8)` canonical big-endian wire bytes as a `Vec`, which takes over the
    /// allocation of a `Box<[u8; N]>` that these bytes fill.
    #[cfg(any(feature = "std", feature = "alloc"))]
    #[inline]
    fn into_vec(self, bits: u32, token: Token) -> std::vec::Vec<u8> {
      self.with_be_bytes(bits, |bytes| bytes.to_vec(), token)
    }
  }

  /// Seals [`BytesReprMut`](super::BytesReprMut): storages that mutate their value in place.
  pub trait BytesCoreMut: BytesCore {
    /// Sets bit `index` (`0` = LSB) to `value`, panicking if `index >= bits`.
    #[track_caller]
    fn set_bit(&mut self, index: u32, value: bool, bits: u32, token: Token);

    /// Zeroes all bytes or words of this storage in place, without another allocation.
    #[cfg(feature = "zeroize")]
    fn zeroize_repr(&mut self, token: Token);
  }

  /// Seals [`InlineBytesRepr`](super::InlineBytesRepr) and supplies `const ZERO`.
  pub trait InlineBytesConsts: BytesRepr + Copy {
    /// All zero bits.
    const ZERO: Self;
  }
}

/// Any storage of [`FixedBytes`](crate::FixedBytes).
///
/// Implemented for native unsigned registers (`u8`, `u16`, `u32`, `u64`, `u128`), big-endian
/// byte and MSB-first word arrays (`[u8; N]`, `[u16; N]`, `[u32; N]`, `[u64; N]`, `[u128; N]`),
/// and — with the `std` or `alloc` feature — heap allocations `Box<[L; N]>`, `Rc<[L; N]>`, and
/// `Arc<[L; N]>` (plus `triomphe::Arc<[L; N]>` under the `triomphe` feature on targets with
/// atomic pointers). This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`{Self}` is not a storage of `FixedBytes`",
  note = "`FixedBytes` stores `u8` to `u128` or an array `[u8; N]` to `[u128; N]`",
  note = "heap storages wrap such an array in `Box`, `Rc`, `Arc`, or `triomphe::Arc`"
)]
pub trait BytesRepr: Eq + Clone + BytesCore {}

/// A [`BytesRepr`] that holds its bytes or words in place, enabling compound assignment operators
/// (`&=`, `|=`, `^=`, `<<=`, `>>=`) and [`FixedByteSeq::set_bit`](crate::FixedByteSeq::set_bit).
///
/// Implemented by `u8`..`u128`, `[u8; N]`..`[u128; N]`, and `Box<[L; N]>`. Not implemented by
/// shared pointers (`Rc`, `Arc`, `triomphe::Arc`). This trait is sealed and cannot be implemented
/// outside this crate.
pub trait BytesReprMut: BytesRepr + BytesCoreMut {}

/// An inline `Copy` [`BytesReprMut`] (`u8`..`u128` and `[u8; N]`..`[u128; N]`), enabling
/// [`FixedBytes::ZERO`](crate::FixedBytes::ZERO) and the inherent `const fn`s.
///
/// Heap storages do not implement this trait. This trait is sealed and cannot be implemented
/// outside this crate.
pub trait InlineBytesRepr: BytesReprMut + Copy + InlineBytesConsts {}

/// Panics when a bit index is `>= Bits`, reporting the caller.
#[cold]
#[track_caller]
pub(super) const fn bit_index_panic() -> ! {
  panic!("bit index out of range")
}

/// Panics when a byte index is `>= BYTES`, reporting the caller.
#[cold]
#[track_caller]
pub(super) const fn byte_index_panic() -> ! {
  panic!("byte index out of range")
}

/// Panics when `copy_be_bytes_to` receives a destination slice whose length is not `BYTES`.
#[cold]
#[track_caller]
pub(super) const fn copy_len_panic() -> ! {
  panic!("copy_be_bytes_to: destination slice length does not match `BYTES`")
}

/// Panics when `from_hex_str` receives an invalid hexadecimal string, reporting the caller.
#[cold]
#[track_caller]
pub(crate) const fn hex_str_panic(err: ParseBytesError) -> ! {
  match err {
    ParseBytesError::Prefix => panic!("hex string is missing the 0x prefix"),
    ParseBytesError::Length => panic!("hex string length does not match type width"),
    ParseBytesError::InvalidDigit => panic!("hex string contains a non-hexadecimal character"),
    ParseBytesError::Overflow => panic!("hex string sets bits above the bit width of the type"),
  }
}

/// Returns `true` if the canonical big-endian wire bytes `bytes` of a value of `bits` bits set a
/// bit at or above `bits`, which only the first byte of a partial width can.
#[inline]
pub(crate) const fn sets_unused_bits(bytes: &[u8], bits: u32) -> bool {
  let rem = bits % 8;
  rem != 0 && (bytes[0] >> rem) != 0
}

/// Decodes a single ASCII hexadecimal character (`0-9`, `a-f`, `A-F`) into its nibble `0..=15`.
#[inline]
pub(crate) const fn decode_hex_nibble(c: u8) -> Option<u8> {
  match c {
    b'0'..=b'9' => Some(c - b'0'),
    b'a'..=b'f' => Some(c - b'a' + 10),
    b'A'..=b'F' => Some(c - b'A' + 10),
    _ => None,
  }
}

/// Decodes two validated ASCII hexadecimal digits into one byte.
#[inline(always)]
const fn decode_hex_byte(hi: u8, lo: u8) -> u8 {
  let h = match decode_hex_nibble(hi) {
    Some(v) => v,
    None => 0,
  };
  let l = match decode_hex_nibble(lo) {
    Some(v) => v,
    None => 0,
  };
  (h << 4) | l
}

/// The value of up to 32 validated digits, most significant first.
#[inline(always)]
const fn decode_hex_group(digits: &[u8]) -> u128 {
  let (groups, tail) = digits.as_chunks::<8>();
  let mut value = 0u128;
  let mut i = 0;
  while i < groups.len() {
    let Some(word) = hex_eight(u64::from_be_bytes(groups[i])) else {
      return 0;
    };
    value = (value << 32) | word as u128;
    i += 1;
  }
  let mut i = 0;
  while i < tail.len() {
    let Some(nibble) = decode_hex_nibble(tail[i]) else {
      return 0;
    };
    value = (value << 4) | nibble as u128;
    i += 1;
  }
  value
}

/// Returns the next hexadecimal nibble in `bytes` starting at `i` (skipping `_` separators) and
/// the index immediately after it.
#[inline]
pub(crate) const fn next_hex_nibble(bytes: &[u8], mut i: usize) -> (u8, usize) {
  while i < bytes.len() {
    let b = bytes[i];
    i += 1;
    if let Some(v) = decode_hex_nibble(b) {
      return (v, i);
    }
  }
  (0, i)
}

/// Returns the next byte formed from two hexadecimal nibbles in `bytes` (skipping `_` separators)
/// and the index immediately after the second nibble.
#[inline]
pub(crate) const fn next_hex_byte(bytes: &[u8], i: usize) -> (u8, usize) {
  let (hi, i) = next_hex_nibble(bytes, i);
  let (lo, i) = next_hex_nibble(bytes, i);
  ((hi << 4) | lo, i)
}

/// Validates a hexadecimal string with optional `0x` or `0X` prefix and exact `2 * ceil(bits / 8)`
/// ASCII hex digits, checking rules in order: `Length`, `InvalidDigit`, `Overflow`.
#[inline]
pub(crate) const fn check_hex_str(src: &str, bits: u32) -> Result<&[u8], ParseBytesError> {
  let digits = match src.as_bytes() {
    [b'0', b'x' | b'X', rest @ ..] => rest,
    bytes => bytes,
  };
  let expected = 2 * (bits.div_ceil(8) as u64);
  if (digits.len() as u64) != expected {
    return Err(ParseBytesError::Length);
  }
  let (groups, tail) = digits.as_chunks::<8>();
  let mut i = 0;
  while i < groups.len() {
    if hex_eight(u64::from_be_bytes(groups[i])).is_none() {
      return Err(ParseBytesError::InvalidDigit);
    }
    i += 1;
  }
  let mut i = 0;
  while i < tail.len() {
    if decode_hex_nibble(tail[i]).is_none() {
      return Err(ParseBytesError::InvalidDigit);
    }
    i += 1;
  }
  if digits.len() >= 2 {
    let rem = bits % 8;
    if rem != 0 {
      let first = decode_hex_byte(digits[0], digits[1]);
      if (first >> rem) != 0 {
        return Err(ParseBytesError::Overflow);
      }
    }
  }
  Ok(digits)
}

/// Generates `const fn` core helpers plus `BytesRepr`, `BytesReprMut`, `InlineBytesRepr`,
/// `BytesCore`, `BytesCoreMut`, and `InlineBytesConsts` for each native unsigned integer.
macro_rules! native_bytes_repr {
  ($($native:ident => $mod_name:ident),+ $(,)?) => {$(
    pub(crate) mod $mod_name {
      use super::*;

      #[inline(always)]
      pub(crate) const fn ct_eq(a: $native, b: $native) -> bool {
        black_box(a ^ b) == 0
      }

      #[inline]
      pub(crate) const fn from_hex_digits(digits: &[u8]) -> $native {
        decode_hex_group(digits) as $native
      }

      #[inline]
      pub(crate) const fn from_hex_digits_sep(digits: &[u8]) -> $native {
        let mut out: $native = 0;
        let mut i = 0;
        while i < digits.len() {
          if let Some(v) = decode_hex_nibble(digits[i]) {
            out = (out << 4) | (v as $native);
          }
          i += 1;
        }
        out
      }

      #[inline]
      pub(crate) const fn try_from_hex_str(
        src: &str,
        bits: u32,
      ) -> Result<$native, ParseBytesError> {
        match check_hex_str(src, bits) {
          Ok(digits) => Ok(from_hex_digits(digits)),
          Err(err) => Err(err),
        }
      }

      #[inline(always)]
      pub(in crate::bytes) const fn low_mask(bits: u32) -> $native {
        if bits == 0 {
          0
        } else if bits >= <$native>::BITS {
          <$native>::MAX
        } else {
          ((1 as $native) << bits) - 1
        }
      }

      #[inline]
      pub(in crate::bytes) const fn repeat_byte(byte: u8, bytes: usize) -> $native {
        let mut raw = [0u8; size_of::<$native>()];
        let offset = raw.len() - bytes;
        let mut i = offset;
        while i < raw.len() {
          raw[i] = byte;
          i += 1;
        }
        <$native>::from_be_bytes(raw)
      }

      /// Writes the low `out.len()` bytes of `value` to `out`, most significant first.
      #[inline]
      pub(in crate::bytes) const fn write_be_bytes(value: &$native, out: &mut [u8]) {
        let raw = value.to_be_bytes();
        let (_, low) = raw.split_at(raw.len() - out.len());
        out.copy_from_slice(low);
      }

      /// The value of the big-endian bytes `src` followed by `zeros` zero bytes.
      #[inline]
      pub(in crate::bytes) const fn from_be_slice(src: &[u8], zeros: usize) -> $native {
        let mut raw = [0u8; size_of::<$native>()];
        let start = raw.len() - zeros - src.len();
        let (_, tail) = raw.split_at_mut(start);
        let (target, _) = tail.split_at_mut(src.len());
        target.copy_from_slice(src);
        <$native>::from_be_bytes(raw)
      }

      #[inline]
      pub(in crate::bytes) const fn to_be_bytes<const M: usize>(value: $native) -> [u8; M] {
        let mut out = [0u8; M];
        write_be_bytes(&value, &mut out);
        out
      }

      #[inline]
      pub(in crate::bytes) const fn checked_from_be_bytes<const M: usize>(
        bytes: [u8; M],
        bits: u32,
      ) -> Option<$native> {
        if sets_unused_bits(&bytes, bits) {
          return None;
        }
        Some(from_be_slice(&bytes, 0))
      }

      #[inline]
      pub(in crate::bytes) const fn try_read_be_bytes(
        src: &[u8],
        bits: u32,
      ) -> Result<$native, TryFromSliceError> {
        if src.len() != byte_count(bits) {
          return Err(TryFromSliceError::Length);
        }
        if sets_unused_bits(src, bits) {
          return Err(TryFromSliceError::Overflow);
        }
        Ok(from_be_slice(src, 0))
      }

      #[inline]
      pub(in crate::bytes) const fn byte(value: &$native, index: usize, bits: u32) -> u8 {
        let raw = value.to_be_bytes();
        raw[raw.len() - byte_count(bits) + index]
      }

      #[inline]
      pub(in crate::bytes) const fn bit(value: &$native, index: u32, bits: u32) -> bool {
        index < bits && (*value >> index) & 1 != 0
      }

      #[inline]
      #[track_caller]
      pub(in crate::bytes) const fn set_bit(value: &mut $native, index: u32, on: bool, bits: u32) {
        if index >= bits {
          bit_index_panic();
        }
        let mask = (1 as $native) << index;
        if on {
          *value |= mask;
        } else {
          *value &= !mask;
        }
      }

      #[inline]
      pub(in crate::bytes) const fn count_ones(value: &$native) -> u32 {
        <$native>::count_ones(*value)
      }

      #[inline]
      pub(in crate::bytes) const fn leading_zeros(value: &$native, bits: u32) -> u32 {
        if bits == 0 {
          0
        } else {
          value.leading_zeros() - (<$native>::BITS - bits)
        }
      }

      #[inline]
      pub(in crate::bytes) const fn trailing_zeros(value: &$native, bits: u32) -> u32 {
        if *value == 0 {
          bits
        } else {
          value.trailing_zeros()
        }
      }

      #[inline]
      pub(in crate::bytes) const fn leading_ones(value: &$native, bits: u32) -> u32 {
        if bits == 0 {
          0
        } else {
          (*value << (<$native>::BITS - bits)).leading_ones()
        }
      }

      #[inline]
      pub(in crate::bytes) const fn trailing_ones(value: &$native, _: u32) -> u32 {
        // The unused bits are zeros, which end the ones.
        value.trailing_ones()
      }

      #[inline]
      const fn shl(value: &$native, rhs: u32, bits: u32) -> $native {
        if rhs >= bits {
          0
        } else {
          (*value << rhs) & low_mask(bits)
        }
      }

      #[inline]
      const fn shr(value: &$native, rhs: u32, bits: u32) -> $native {
        if rhs >= bits { 0 } else { *value >> rhs }
      }

      #[inline]
      pub(in crate::bytes) const fn rotate_left(value: &$native, n: u32, bits: u32) -> $native {
        if bits == 0 {
          return 0;
        }
        let n = n % bits;
        shl(value, n, bits) | shr(value, bits - n, bits)
      }

      #[inline]
      pub(in crate::bytes) const fn rotate_right(value: &$native, n: u32, bits: u32) -> $native {
        if bits == 0 {
          return 0;
        }
        rotate_left(value, bits - n % bits, bits)
      }

      #[inline]
      pub(in crate::bytes) const fn reverse_bits(value: &$native, bits: u32) -> $native {
        if bits == 0 {
          0
        } else {
          value.reverse_bits() >> (<$native>::BITS - bits)
        }
      }

      #[inline]
      pub(in crate::bytes) const fn swap_bytes(value: &$native, bits: u32) -> $native {
        if bits == 0 {
          0
        } else {
          value.swap_bytes() >> (<$native>::BITS - bits)
        }
      }

      impl BytesRepr for $native {}
      impl BytesReprMut for $native {}
      impl InlineBytesRepr for $native {}

      impl InlineBytesConsts for $native {
        const ZERO: Self = 0;
      }

      impl BytesCoreMut for $native {
        #[inline]
        #[track_caller]
        fn set_bit(&mut self, index: u32, value: bool, bits: u32, _: Token) {
          set_bit(self, index, value, bits);
        }

        #[cfg(feature = "zeroize")]
        #[inline]
        fn zeroize_repr(&mut self, _: Token) {
          ::zeroize::Zeroize::zeroize(self);
        }
      }

      impl BytesCore for $native {
        type Inline = Self;

        #[inline(always)]
        fn inline(&self, _: Token) -> &Self {
          self
        }

        #[inline(always)]
        fn from_inline(value: &Self, _: Token) -> Self {
          *value
        }

        #[inline]
        fn build<T>(fill: impl FnOnce(&mut Self) -> T, _: Token) -> (Self, T) {
          let mut value = 0;
          let result = fill(&mut value);
          (value, result)
        }

        #[inline(always)]
        fn set_inline(&mut self, value: &Self, _: Token) {
          *self = *value;
        }

        #[inline(always)]
        fn update<T>(&mut self, body: impl FnOnce(&mut Self) -> T, _: Token) -> Option<T> {
          Some(body(self))
        }

        #[inline(always)]
        fn zero(_: Token) -> Self {
          0
        }

        #[inline(always)]
        fn is_zero(&self, _: Token) -> bool {
          *self == 0
        }

        #[inline(always)]
        fn ct_eq(&self, other: &Self, _: Token) -> bool {
          ct_eq(*self, *other)
        }

        #[inline(always)]
        fn compare(&self, other: &Self, _: Token) -> Ordering {
          self.cmp(other)
        }

        #[inline]
        fn with_be_bytes<T>(&self, bits: u32, read: impl FnOnce(&[u8]) -> T, _: Token) -> T {
          let raw = self.to_be_bytes();
          read(&raw[raw.len() - byte_count(bits)..])
        }

        #[inline]
        fn try_from_be_bytes_with<E>(
          bits: u32,
          fill: impl FnOnce(&mut [u8]) -> Result<(), E>,
          _: Token,
        ) -> Result<Self, E> {
          let mut raw = [0u8; size_of::<$native>()];
          let offset = raw.len() - byte_count(bits);
          fill(&mut raw[offset..])?;
          Ok(<$native>::from_be_bytes(raw))
        }

        #[inline]
        fn with_text_buffer<T>(write: impl FnOnce(&mut [u8]) -> T, _: Token) -> T {
          let mut text = [0u8; 2 * size_of::<$native>()];
          write(&mut text)
        }

        #[inline]
        fn repeat_byte(byte: u8, bits: u32, _: Token) -> Self {
          repeat_byte(byte, byte_count(bits))
        }

        #[inline]
        fn write_be_bytes(&self, out: &mut [u8], _: Token) {
          write_be_bytes(self, out);
        }

        #[inline]
        fn try_read_be_bytes(src: &[u8], bits: u32, _: Token) -> Result<Self, TryFromSliceError> {
          try_read_be_bytes(src, bits)
        }

        #[inline]
        fn from_be_slice(src: &[u8], zeros: usize, _: Token) -> Self {
          from_be_slice(src, zeros)
        }

        #[inline]
        fn try_from_hex_str(src: &str, bits: u32, _: Token) -> Result<Self, ParseBytesError> {
          try_from_hex_str(src, bits)
        }

        #[inline]
        fn be_byte_at(&self, index: usize, bits: u32, _: Token) -> u8 {
          byte(self, index, bits)
        }

        native_bytes_repr!(@le_word $native);

        #[inline(always)]
        fn and(&self, rhs: &Self, _: Token) -> Self {
          *self & *rhs
        }

        #[inline(always)]
        fn or(&self, rhs: &Self, _: Token) -> Self {
          *self | *rhs
        }

        #[inline(always)]
        fn xor(&self, rhs: &Self, _: Token) -> Self {
          *self ^ *rhs
        }

        #[inline(always)]
        fn not_bits(&self, bits: u32, _: Token) -> Self {
          (!*self) & low_mask(bits)
        }

        #[inline]
        fn shl_bits(&self, rhs: u32, bits: u32, _: Token) -> Self {
          shl(self, rhs, bits)
        }

        #[inline]
        fn shr_bits(&self, rhs: u32, bits: u32, _: Token) -> Self {
          shr(self, rhs, bits)
        }

        #[inline]
        fn bit(&self, index: u32, bits: u32, _: Token) -> bool {
          bit(self, index, bits)
        }

        #[inline]
        fn count_ones(&self, _: Token) -> u32 {
          count_ones(self)
        }

        #[inline]
        fn leading_zeros_bits(&self, bits: u32, _: Token) -> u32 {
          leading_zeros(self, bits)
        }

        #[inline]
        fn common_prefix_len_bits(&self, other: &Self, bits: u32, _: Token) -> u32 {
          leading_zeros(&(*self ^ *other), bits)
        }

        #[inline]
        fn trailing_zeros_bits(&self, bits: u32, _: Token) -> u32 {
          trailing_zeros(self, bits)
        }

        #[inline]
        fn leading_ones_bits(&self, bits: u32, _: Token) -> u32 {
          leading_ones(self, bits)
        }

        #[inline]
        fn trailing_ones_bits(&self, bits: u32, _: Token) -> u32 {
          trailing_ones(self, bits)
        }

        #[inline]
        fn reverse_bits_bits(&self, bits: u32, _: Token) -> Self {
          reverse_bits(self, bits)
        }

        #[inline]
        fn rotate_left_bits(&self, n: u32, bits: u32, _: Token) -> Self {
          rotate_left(self, n, bits)
        }

        #[inline]
        fn rotate_right_bits(&self, n: u32, bits: u32, _: Token) -> Self {
          rotate_right(self, n, bits)
        }

        #[inline]
        fn swap_bytes_bits(&self, bits: u32, _: Token) -> Self {
          swap_bytes(self, bits)
        }
      }
    }
  )+};
  (@le_word u128) => {
    #[inline]
    fn le_word(&self, index: usize, _: u32, _: Token) -> u64 {
      match index {
        0 => *self as u64,
        1 => (*self >> 64) as u64,
        _ => 0,
      }
    }

    #[inline]
    fn from_le_words(word: impl Fn(usize) -> u64, bits: u32, _: Token) -> Self {
      if bits == 0 {
        return 0;
      }
      let low = u128::from(word(0));
      let combined = if bits > 64 {
        low | (u128::from(word(1)) << 64)
      } else {
        low
      };
      combined & low_mask(bits)
    }
  };
  (@le_word $native:ident) => {
    #[inline]
    fn le_word(&self, index: usize, _: u32, _: Token) -> u64 {
      if index == 0 {
        u64::from(*self)
      } else {
        0
      }
    }

    #[inline]
    fn from_le_words(word: impl Fn(usize) -> u64, bits: u32, _: Token) -> Self {
      if bits == 0 {
        0
      } else {
        (word(0) as $native) & low_mask(bits)
      }
    }
  };
}

native_bytes_repr!(
  u8 => native_u8,
  u16 => native_u16,
  u32 => native_u32,
  u64 => native_u64,
  u128 => native_u128,
);

/// Generates `const fn` core helpers plus `BytesRepr`, `BytesReprMut`, `InlineBytesRepr`,
/// `BytesCore`, `BytesCoreMut`, and `InlineBytesConsts` for MSB-first word/byte arrays
/// `[$limb; N]`.
macro_rules! array_bytes_repr {
  ($($limb:ident => $mod_name:ident, $byte_kind:ident, $word_kind:ident);+ $(;)?) => {$(
    pub(crate) mod $mod_name {
      use super::*;

      const WORD_BITS: u32 = <$limb>::BITS;
      const WORD_BYTES: usize = size_of::<$limb>();

      array_bytes_repr!(@byte_kernels $limb, $byte_kind);
      array_bytes_repr!(@word_kernels $limb, $word_kind);

      #[inline]
      pub(crate) const fn ct_eq<const N: usize>(a: &[$limb; N], b: &[$limb; N]) -> bool {
        let mut diff: $limb = 0;
        let mut i = 0;
        while i < N {
          diff |= a[i] ^ b[i];
          i += 1;
        }
        black_box(diff) == 0
      }

      #[inline]
      pub(in crate::bytes) const fn and_into<const N: usize>(
        out: &mut [$limb; N],
        a: &[$limb; N],
        b: &[$limb; N],
      ) {
        let mut i = 0;
        while i < N {
          out[i] = a[i] & b[i];
          i += 1;
        }
      }

      #[inline]
      pub(in crate::bytes) const fn and<const N: usize>(
        a: &[$limb; N],
        b: &[$limb; N],
      ) -> [$limb; N] {
        let mut out = [0; N];
        and_into(&mut out, a, b);
        out
      }

      #[inline]
      pub(in crate::bytes) const fn or_into<const N: usize>(
        out: &mut [$limb; N],
        a: &[$limb; N],
        b: &[$limb; N],
      ) {
        let mut i = 0;
        while i < N {
          out[i] = a[i] | b[i];
          i += 1;
        }
      }

      #[inline]
      pub(in crate::bytes) const fn or<const N: usize>(
        a: &[$limb; N],
        b: &[$limb; N],
      ) -> [$limb; N] {
        let mut out = [0; N];
        or_into(&mut out, a, b);
        out
      }

      #[inline]
      pub(in crate::bytes) const fn xor_into<const N: usize>(
        out: &mut [$limb; N],
        a: &[$limb; N],
        b: &[$limb; N],
      ) {
        let mut i = 0;
        while i < N {
          out[i] = a[i] ^ b[i];
          i += 1;
        }
      }

      #[inline]
      pub(crate) const fn xor<const N: usize>(a: &[$limb; N], b: &[$limb; N]) -> [$limb; N] {
        let mut out = [0; N];
        xor_into(&mut out, a, b);
        out
      }

      #[inline]
      pub(in crate::bytes) const fn not_bits_into<const N: usize>(
        out: &mut [$limb; N],
        a: &[$limb; N],
        bits: u32,
      ) {
        if bits == 0 {
          let mut i = 0;
          while i < N {
            out[i] = 0;
            i += 1;
          }
          return;
        }
        let (first, unused) = top_word::<N>(bits);
        let mut i = 0;
        while i < first {
          out[i] = 0;
          i += 1;
        }
        out[first] = (!a[first]) & (<$limb>::MAX >> unused);
        let mut i = first + 1;
        while i < N {
          out[i] = !a[i];
          i += 1;
        }
      }

      #[inline]
      pub(in crate::bytes) const fn not_bits<const N: usize>(
        a: &[$limb; N],
        bits: u32,
      ) -> [$limb; N] {
        let mut out = [0; N];
        not_bits_into(&mut out, a, bits);
        out
      }

      #[inline(always)]
      const fn write_hex_group(out: &mut [$limb], digits: &[u8]) {
        let value = decode_hex_group(digits);
        let mut i = 0;
        while i < out.len() {
          out[out.len() - 1 - i] = (value >> (i * WORD_BITS as usize)) as $limb;
          i += 1;
        }
      }

      #[inline]
      pub(in crate::bytes) const fn from_hex_digits_into<const N: usize>(
        out: &mut [$limb; N],
        digits: &[u8],
      ) {
        // Group the smaller limbs so each full group has 8, 16 or 32 digits.
        // Counting from the right leaves only the leading group short.
        const WORDS: usize = 4usize.div_ceil(WORD_BYTES);
        const DIGITS: usize = 2 * WORDS * WORD_BYTES;
        let (head, groups) = digits.as_rchunks::<DIGITS>();
        let (prefix, full) = out.split_at_mut(N - groups.len() * WORDS);
        let spare = prefix.len() - head.len().div_ceil(2 * WORD_BYTES);
        let mut i = 0;
        while i < spare {
          prefix[i] = 0;
          i += 1;
        }
        if !head.is_empty() {
          write_hex_group(prefix.split_at_mut(spare).1, head);
        }
        let (words, _) = full.as_chunks_mut::<WORDS>();
        let mut i = 0;
        while i < groups.len() {
          write_hex_group(&mut words[i], &groups[i]);
          i += 1;
        }
      }

      #[inline]
      pub(crate) const fn from_hex_digits<const N: usize>(digits: &[u8]) -> [$limb; N] {
        let mut out = [0; N];
        from_hex_digits_into(&mut out, digits);
        out
      }

      #[inline]
      pub(in crate::bytes) fn from_le_words<const N: usize>(
        word: impl Fn(usize) -> u64,
        bits: u32,
      ) -> [$limb; N] {
        let mut out = [0; N];
        from_le_words_into(&mut out, word, bits);
        out
      }

      #[inline]
      pub(crate) const fn from_hex_digits_sep<const N: usize>(
        digits: &[u8],
        bytes: usize,
      ) -> [$limb; N] {
        let mut out = [0; N];
        if bytes == 0 {
          return out;
        }
        let skip = N * WORD_BYTES - bytes;
        let (first_w, first_b) = word_and_byte(skip);
        let mut pos = 0usize;
        let mut first_buf = [0u8; WORD_BYTES];
        let mut b = first_b;
        while b < WORD_BYTES {
          let (byte, next) = next_hex_byte(digits, pos);
          first_buf[b] = byte;
          pos = next;
          b += 1;
        }
        out[first_w] = <$limb>::from_be_bytes(first_buf);
        let mut w = first_w + 1;
        while w < N {
          let mut buf = [0u8; WORD_BYTES];
          let mut j = 0;
          while j < WORD_BYTES {
            let (byte, next) = next_hex_byte(digits, pos);
            buf[j] = byte;
            pos = next;
            j += 1;
          }
          out[w] = <$limb>::from_be_bytes(buf);
          w += 1;
        }
        out
      }

      #[inline]
      pub(crate) const fn try_from_hex_str<const N: usize>(
        src: &str,
        bits: u32,
      ) -> Result<[$limb; N], ParseBytesError> {
        match check_hex_str(src, bits) {
          Ok(digits) => Ok(from_hex_digits(digits)),
          Err(err) => Err(err),
        }
      }

      #[inline]
      pub(in crate::bytes) const fn is_zero<const N: usize>(words: &[$limb; N]) -> bool {
        let mut i = 0;
        while i < N {
          if words[i] != 0 {
            return false;
          }
          i += 1;
        }
        true
      }

      #[inline]
      pub(in crate::bytes) const fn mask_top<const N: usize>(words: &mut [$limb; N], bits: u32) {
        if bits == 0 {
          let mut i = 0;
          while i < N {
            words[i] = 0;
            i += 1;
          }
          return;
        }
        let active = bits.div_ceil(WORD_BITS) as usize;
        let first = N - active;
        let mut i = 0;
        while i < first {
          words[i] = 0;
          i += 1;
        }
        let rem = bits % WORD_BITS;
        if rem != 0 {
          words[first] &= ((1 as $limb) << rem) - 1;
        }
      }

      #[inline]
      pub(in crate::bytes) const fn repeat_byte_into<const N: usize>(
        out: &mut [$limb; N],
        byte: u8,
        bytes: usize,
      ) {
        if bytes == 0 {
          let mut i = 0;
          while i < N {
            out[i] = 0;
            i += 1;
          }
          return;
        }
        let skip = N * WORD_BYTES - bytes;
        let (first_w, first_b) = word_and_byte(skip);
        let mut w = 0;
        while w < first_w {
          out[w] = 0;
          w += 1;
        }
        let mut first_buf = [0u8; WORD_BYTES];
        let mut b = first_b;
        while b < WORD_BYTES {
          first_buf[b] = byte;
          b += 1;
        }
        out[first_w] = <$limb>::from_be_bytes(first_buf);
        let full = <$limb>::from_be_bytes([byte; WORD_BYTES]);
        let mut w = first_w + 1;
        while w < N {
          out[w] = full;
          w += 1;
        }
      }

      #[inline]
      pub(in crate::bytes) const fn repeat_byte<const N: usize>(
        byte: u8,
        bytes: usize,
      ) -> [$limb; N] {
        let mut out = [0; N];
        repeat_byte_into(&mut out, byte, bytes);
        out
      }

      #[inline]
      pub(in crate::bytes) const fn to_be_bytes<const N: usize, const M: usize>(
        words: &[$limb; N],
      ) -> [u8; M] {
        let mut out = [0u8; M];
        write_be_bytes(words, &mut out);
        out
      }

      #[inline]
      pub(in crate::bytes) const fn checked_from_be_bytes<const N: usize, const M: usize>(
        bytes: [u8; M],
        bits: u32,
      ) -> Option<[$limb; N]> {
        if sets_unused_bits(&bytes, bits) {
          return None;
        }
        Some(from_be_slice(&bytes, 0))
      }

      #[inline]
      pub(in crate::bytes) const fn try_read_be_bytes<const N: usize>(
        src: &[u8],
        bits: u32,
      ) -> Result<[$limb; N], TryFromSliceError> {
        if src.len() != byte_count(bits) {
          return Err(TryFromSliceError::Length);
        }
        if sets_unused_bits(src, bits) {
          return Err(TryFromSliceError::Overflow);
        }
        Ok(from_be_slice(src, 0))
      }

      /// The index of the first word of a value of `bits` bits, and the number of the unused bits
      /// of that word: `N` and zero for a value without bits.
      #[inline(always)]
      const fn top_word<const N: usize>(bits: u32) -> (usize, u32) {
        let first = N - bits.div_ceil(WORD_BITS) as usize;
        (first, bits.wrapping_neg() % WORD_BITS)
      }

      #[inline]
      pub(in crate::bytes) const fn byte<const N: usize>(
        words: &[$limb; N],
        index: usize,
        bits: u32,
      ) -> u8 {
        let (w, b) = word_and_byte(N * WORD_BYTES - byte_count(bits) + index);
        words[w].to_be_bytes()[b]
      }

      #[inline]
      pub(in crate::bytes) const fn bit<const N: usize>(
        words: &[$limb; N],
        index: u32,
        bits: u32,
      ) -> bool {
        index < bits
          && (words[N - 1 - (index / WORD_BITS) as usize] >> (index % WORD_BITS)) & 1 != 0
      }

      #[inline]
      #[track_caller]
      pub(in crate::bytes) const fn set_bit<const N: usize>(
        words: &mut [$limb; N],
        index: u32,
        on: bool,
        bits: u32,
      ) {
        if index >= bits {
          bit_index_panic();
        }
        let mask = (1 as $limb) << (index % WORD_BITS);
        let word = &mut words[N - 1 - (index / WORD_BITS) as usize];
        if on {
          *word |= mask;
        } else {
          *word &= !mask;
        }
      }

      #[inline]
      pub(in crate::bytes) const fn count_ones<const N: usize>(words: &[$limb; N]) -> u32 {
        let mut count = 0;
        let mut i = 0;
        while i < N {
          count += words[i].count_ones();
          i += 1;
        }
        count
      }

      // Word `i` holds the bits of the value from `(N - 1 - i) * WORD_BITS` up. That index is below
      // the width for every word that the width reaches, so the counts never leave a `u32`.

      #[inline]
      pub(in crate::bytes) const fn leading_zeros<const N: usize>(
        words: &[$limb; N],
        bits: u32,
      ) -> u32 {
        let (mut i, _) = top_word::<N>(bits);
        while i < N {
          if words[i] != 0 {
            let low = (N - 1 - i) as u32 * WORD_BITS;
            return bits - low - (WORD_BITS - words[i].leading_zeros());
          }
          i += 1;
        }
        bits
      }

      #[inline]
      pub(in crate::bytes) const fn common_prefix_len<const N: usize>(
        a: &[$limb; N],
        b: &[$limb; N],
        bits: u32,
      ) -> u32 {
        let (mut i, _) = top_word::<N>(bits);
        while i < N {
          let diff = a[i] ^ b[i];
          if diff != 0 {
            let low = (N - 1 - i) as u32 * WORD_BITS;
            return bits - low - (WORD_BITS - diff.leading_zeros());
          }
          i += 1;
        }
        bits
      }

      #[inline]
      pub(in crate::bytes) const fn trailing_zeros<const N: usize>(
        words: &[$limb; N],
        bits: u32,
      ) -> u32 {
        let (first, _) = top_word::<N>(bits);
        let mut i = N;
        while i > first {
          i -= 1;
          if words[i] != 0 {
            return (N - 1 - i) as u32 * WORD_BITS + words[i].trailing_zeros();
          }
        }
        bits
      }

      #[inline]
      pub(in crate::bytes) const fn leading_ones<const N: usize>(
        words: &[$limb; N],
        bits: u32,
      ) -> u32 {
        let (mut i, _) = top_word::<N>(bits);
        // The bits of the value in the words from `i` on.
        let mut left = bits;
        while i < N {
          let low = (N - 1 - i) as u32 * WORD_BITS;
          let held = left - low;
          let ones = (words[i] << (WORD_BITS - held)).leading_ones();
          if ones < held {
            return bits - left + ones;
          }
          left = low;
          i += 1;
        }
        bits
      }

      #[inline]
      pub(in crate::bytes) const fn trailing_ones<const N: usize>(
        words: &[$limb; N],
        bits: u32,
      ) -> u32 {
        let (first, _) = top_word::<N>(bits);
        let mut i = N;
        while i > first {
          i -= 1;
          let ones = words[i].trailing_ones();
          // The unused bits of the first word are zeros, which end the ones.
          if ones < WORD_BITS {
            return (N - 1 - i) as u32 * WORD_BITS + ones;
          }
        }
        bits
      }

      #[inline(always)]
      const fn clear<const N: usize>(out: &mut [$limb; N]) {
        let mut i = 0;
        while i < N {
          out[i] = 0;
          i += 1;
        }
      }

      /// Writes `words << rhs`, cut to `bits` bits, overwriting every word of `out`.
      #[inline(always)]
      pub(in crate::bytes) const fn shl_into<const N: usize>(
        out: &mut [$limb; N],
        words: &[$limb; N],
        rhs: u32,
        bits: u32,
      ) {
        if rhs >= bits {
          clear(out);
          return;
        }
        let (skip, shift) = ((rhs / WORD_BITS) as usize, rhs % WORD_BITS);
        // A fixed-size clear leaves just the shift loop with an upper bound of N.
        // For long arrays, write only the vacated words after the shift.
        if const { N <= 32 } {
          clear(out);
          let mut i = 0;
          while i + skip < N {
            out[i] = words[i + skip] << shift;
            if i + skip + 1 < N {
              out[i] |= words[i + skip + 1] >> 1 >> (WORD_BITS - 1 - shift);
            }
            i += 1;
          }
          mask_top(out, bits);
          return;
        }
        let limit = N - skip;
        let mut i = 0;
        while i < limit {
          let mut word = words[i + skip] << shift;
          if i + 1 < limit {
            // Two shifts, as in `shr_words_into`.
            word |= words[i + skip + 1] >> 1 >> (WORD_BITS - 1 - shift);
          }
          out[i] = word;
          i += 1;
        }
        while i < N {
          out[i] = 0;
          i += 1;
        }
        mask_top(out, bits);
      }

      /// `words << rhs`, cut to `bits` bits.
      #[inline]
      pub(in crate::bytes) const fn shl<const N: usize>(
        words: &[$limb; N],
        rhs: u32,
        bits: u32,
      ) -> [$limb; N] {
        let mut out = [0; N];
        shl_into(&mut out, words, rhs, bits);
        out
      }

      /// Bitwise AND in place.
      #[inline]
      pub(in crate::bytes) const fn and_assign<const N: usize>(
        acc: &mut [$limb; N],
        rhs: &[$limb; N],
      ) {
        let mut i = 0;
        while i < N {
          acc[i] &= rhs[i];
          i += 1;
        }
      }

      /// Bitwise OR in place.
      #[inline]
      pub(in crate::bytes) const fn or_assign<const N: usize>(
        acc: &mut [$limb; N],
        rhs: &[$limb; N],
      ) {
        let mut i = 0;
        while i < N {
          acc[i] |= rhs[i];
          i += 1;
        }
      }

      /// Bitwise XOR in place.
      #[inline]
      pub(in crate::bytes) const fn xor_assign<const N: usize>(
        acc: &mut [$limb; N],
        rhs: &[$limb; N],
      ) {
        let mut i = 0;
        while i < N {
          acc[i] ^= rhs[i];
          i += 1;
        }
      }

      /// Bitwise NOT in place, masked to `bits` active bits.
      #[inline]
      pub(in crate::bytes) const fn not_bits_assign<const N: usize>(
        acc: &mut [$limb; N],
        bits: u32,
      ) {
        let mut i = 0;
        while i < N {
          acc[i] = !acc[i];
          i += 1;
        }
        mask_top(acc, bits);
      }

      /// Logical left shift in place toward MSB (index 0): reads higher indices before writing
      /// lower indices so no source word is overwritten before it is read.
      #[inline]
      pub(in crate::bytes) const fn shl_assign<const N: usize>(
        acc: &mut [$limb; N],
        rhs: u32,
        bits: u32,
      ) {
        if rhs >= bits {
          clear(acc);
          return;
        }
        if rhs == 0 {
          return;
        }
        let (skip, shift) = ((rhs / WORD_BITS) as usize, rhs % WORD_BITS);
        let limit = N - skip;
        let mut i = 0;
        while i < limit {
          let mut word = acc[i + skip] << shift;
          if i + 1 < limit {
            word |= acc[i + skip + 1] >> 1 >> (WORD_BITS - 1 - shift);
          }
          acc[i] = word;
          i += 1;
        }
        while i < N {
          acc[i] = 0;
          i += 1;
        }
        mask_top(acc, bits);
      }

      /// Logical right shift in place toward LSB (index `N - 1`): writes from the last word down
      /// so no source word is overwritten before it is read.
      #[inline]
      pub(in crate::bytes) const fn shr_assign<const N: usize>(
        acc: &mut [$limb; N],
        rhs: u32,
        bits: u32,
      ) {
        if rhs >= bits {
          clear(acc);
          return;
        }
        if rhs == 0 {
          return;
        }
        let (skip, shift) = ((rhs / WORD_BITS) as usize, rhs % WORD_BITS);
        let mut i = N;
        while i > skip {
          i -= 1;
          let mut word = acc[i - skip] >> shift;
          if i > skip {
            word |= acc[i - skip - 1] << 1 << (WORD_BITS - 1 - shift);
          }
          acc[i] = word;
        }
        let mut j = 0;
        while j < skip {
          acc[j] = 0;
          j += 1;
        }
      }

      /// Writes `words` shifted right by `skip` words and `rhs` bits.
      /// The caller has checked the shift, so `skip < N` and `rhs < WORD_BITS`.
      #[inline(always)]
      const fn shr_words_into<const N: usize>(
        out: &mut [$limb; N],
        words: &[$limb; N],
        skip: usize,
        rhs: u32,
      ) {
        if const { N <= 8 } {
          clear(out);
        } else {
          let mut i = 0;
          while i < skip {
            out[i] = 0;
            i += 1;
          }
        }
        let mut i = skip;
        while i < N {
          let mut word = words[i - skip] >> rhs;
          if i > skip {
            // Two shifts, as one by all bits of a word, for `rhs` zero, overflows.
            word |= words[i - skip - 1] << 1 << (WORD_BITS - 1 - rhs);
          }
          out[i] = word;
          i += 1;
        }
      }

      #[inline(always)]
      pub(in crate::bytes) const fn shr_into<const N: usize>(
        out: &mut [$limb; N],
        words: &[$limb; N],
        rhs: u32,
        bits: u32,
      ) {
        if rhs >= bits {
          clear(out);
          return;
        }
        shr_words_into(out, words, (rhs / WORD_BITS) as usize, rhs % WORD_BITS);
      }

      #[inline]
      pub(in crate::bytes) const fn shr<const N: usize>(
        words: &[$limb; N],
        rhs: u32,
        bits: u32,
      ) -> [$limb; N] {
        let mut out = [0; N];
        shr_into(&mut out, words, rhs, bits);
        out
      }

      /// Shift a nonempty run, bringing the bits of `next` into its last word.
      #[inline(always)]
      const fn rotate_run(out: &mut [$limb], words: &[$limb], next: $limb, shift: u32) {
        if shift == 0 {
          out.copy_from_slice(words);
          return;
        }
        let mut i = 0;
        while i + 1 < words.len() {
          out[i] = (words[i] << shift) | (words[i + 1] >> (WORD_BITS - shift));
          i += 1;
        }
        out[i] = (words[i] << shift) | (next >> (WORD_BITS - shift));
      }

      #[inline]
      pub(in crate::bytes) const fn rotate_left_into<const N: usize>(
        out: &mut [$limb; N],
        words: &[$limb; N],
        n: u32,
        bits: u32,
      ) {
        if bits == 0 {
          let mut i = 0;
          while i < N {
            out[i] = 0;
            i += 1;
          }
          return;
        }
        let n = n % bits;
        if n == 0 {
          let mut i = 0;
          while i < N {
            out[i] = words[i];
            i += 1;
          }
          return;
        }
        let (l_skip, l_shift) = ((n / WORD_BITS) as usize, n % WORD_BITS);
        // At full width the source runs to the end, then from the start.
        // Split there to keep the wrap check out of both long loops.
        if N > 32 && bits.is_multiple_of(WORD_BITS) && (bits / WORD_BITS) as u64 == N as u64 {
          let (head, tail) = words.split_at(l_skip);
          let (first, last) = out.split_at_mut(tail.len());
          rotate_run(first, tail, words[0], l_shift);
          if !head.is_empty() {
            rotate_run(last, head, tail[0], l_shift);
          }
          return;
        }
        let r = bits - n;
        let (r_skip, r_shift) = ((r / WORD_BITS) as usize, r % WORD_BITS);
        let l_limit = N - l_skip;
        let (first, unused) = top_word::<N>(bits);
        let mut i = 0;
        while i < first {
          out[i] = 0;
          i += 1;
        }
        while i < N {
          let mut hi: $limb = 0;
          if i < l_limit {
            hi = words[i + l_skip] << l_shift;
            if i + 1 < l_limit {
              hi |= words[i + l_skip + 1] >> 1 >> (WORD_BITS - 1 - l_shift);
            }
          }
          let mut lo: $limb = 0;
          if i >= r_skip {
            lo = words[i - r_skip] >> r_shift;
            if i > r_skip {
              lo |= words[i - r_skip - 1] << 1 << (WORD_BITS - 1 - r_shift);
            }
          }
          let mut word = hi | lo;
          if i == first {
            word &= <$limb>::MAX >> unused;
          }
          out[i] = word;
          i += 1;
        }
      }

      #[inline]
      pub(in crate::bytes) const fn rotate_left<const N: usize>(
        words: &[$limb; N],
        n: u32,
        bits: u32,
      ) -> [$limb; N] {
        let mut out = [0; N];
        rotate_left_into(&mut out, words, n, bits);
        out
      }

      #[inline]
      pub(in crate::bytes) const fn rotate_right_into<const N: usize>(
        out: &mut [$limb; N],
        words: &[$limb; N],
        n: u32,
        bits: u32,
      ) {
        if bits == 0 {
          let mut i = 0;
          while i < N {
            out[i] = 0;
            i += 1;
          }
          return;
        }
        rotate_left_into(out, words, bits - n % bits, bits);
      }

      #[inline]
      pub(in crate::bytes) const fn rotate_right<const N: usize>(
        words: &[$limb; N],
        n: u32,
        bits: u32,
      ) -> [$limb; N] {
        let mut out = [0; N];
        rotate_right_into(&mut out, words, n, bits);
        out
      }

      /// Writes the low `bits` bits of `words` in reverse order, overwriting every word of `out`.
      #[inline]
      pub(in crate::bytes) const fn reverse_bits_into<const N: usize>(
        out: &mut [$limb; N],
        words: &[$limb; N],
        bits: u32,
      ) {
        let (skip, rhs) = top_word::<N>(bits);
        let mut i = 0;
        while i < skip {
          out[i] = 0;
          i += 1;
        }
        let mut prev: $limb = 0;
        while i < N {
          let cur = words[N - 1 - (i - skip)].reverse_bits();
          let mut word = cur >> rhs;
          if i > skip {
            word |= prev << 1 << (WORD_BITS - 1 - rhs);
          }
          out[i] = word;
          prev = cur;
          i += 1;
        }
      }

      /// The low `bits` bits of `words` in reverse order.
      #[inline]
      pub(in crate::bytes) const fn reverse_bits<const N: usize>(
        words: &[$limb; N],
        bits: u32,
      ) -> [$limb; N] {
        let mut out = [0; N];
        reverse_bits_into(&mut out, words, bits);
        out
      }

      /// Writes the low `bits / 8` bytes of `words` in reverse order, overwriting every word of
      /// `out`.
      #[inline]
      pub(in crate::bytes) const fn swap_bytes_into<const N: usize>(
        out: &mut [$limb; N],
        words: &[$limb; N],
        bits: u32,
      ) {
        let (skip, rhs) = top_word::<N>(bits);
        let mut i = 0;
        while i < skip {
          out[i] = 0;
          i += 1;
        }
        let mut prev: $limb = 0;
        while i < N {
          let cur = words[N - 1 - (i - skip)].swap_bytes();
          let mut word = cur >> rhs;
          if i > skip {
            word |= prev << 1 << (WORD_BITS - 1 - rhs);
          }
          out[i] = word;
          prev = cur;
          i += 1;
        }
      }

      /// The low `bits / 8` bytes of `words` in reverse order.
      #[inline]
      pub(in crate::bytes) const fn swap_bytes<const N: usize>(
        words: &[$limb; N],
        bits: u32,
      ) -> [$limb; N] {
        let mut out = [0; N];
        swap_bytes_into(&mut out, words, bits);
        out
      }

      impl<const N: usize> BytesRepr for [$limb; N] {}
      impl<const N: usize> BytesReprMut for [$limb; N] {}
      impl<const N: usize> InlineBytesRepr for [$limb; N] {}

      impl<const N: usize> InlineBytesConsts for [$limb; N] {
        const ZERO: Self = [0; N];
      }

      impl<const N: usize> BytesCoreMut for [$limb; N] {
        #[inline]
        #[track_caller]
        fn set_bit(&mut self, index: u32, value: bool, bits: u32, _: Token) {
          set_bit(self, index, value, bits);
        }

        #[cfg(feature = "zeroize")]
        #[inline]
        fn zeroize_repr(&mut self, _: Token) {
          ::zeroize::Zeroize::zeroize(self.as_mut_slice());
        }
      }

      impl<const N: usize> BytesCore for [$limb; N] {
        type Inline = Self;

        #[inline(always)]
        fn inline(&self, _: Token) -> &Self {
          self
        }

        #[inline(always)]
        fn from_inline(value: &Self, _: Token) -> Self {
          *value
        }

        #[inline]
        fn build<T>(fill: impl FnOnce(&mut Self) -> T, _: Token) -> (Self, T) {
          let mut value = [0; N];
          let result = fill(&mut value);
          (value, result)
        }

        #[inline(always)]
        fn set_inline(&mut self, value: &Self, _: Token) {
          *self = *value;
        }

        #[inline(always)]
        fn update<T>(&mut self, body: impl FnOnce(&mut Self) -> T, _: Token) -> Option<T> {
          Some(body(self))
        }

        #[inline]
        fn and_assign(&mut self, rhs: &Self, _: Token) {
          and_assign(self, rhs);
        }

        #[inline]
        fn or_assign(&mut self, rhs: &Self, _: Token) {
          or_assign(self, rhs);
        }

        #[inline]
        fn xor_assign(&mut self, rhs: &Self, _: Token) {
          xor_assign(self, rhs);
        }

        #[inline]
        fn not_bits_assign(&mut self, bits: u32, _: Token) {
          not_bits_assign(self, bits);
        }

        #[inline]
        fn shl_bits_assign(&mut self, rhs: u32, bits: u32, _: Token) {
          shl_assign(self, rhs, bits);
        }

        #[inline]
        fn shr_bits_assign(&mut self, rhs: u32, bits: u32, _: Token) {
          shr_assign(self, rhs, bits);
        }

        #[inline]
        fn zero(_: Token) -> Self {
          [0; N]
        }

        #[inline]
        fn is_zero(&self, _: Token) -> bool {
          is_zero(self)
        }

        #[inline]
        fn ct_eq(&self, other: &Self, _: Token) -> bool {
          ct_eq(self, other)
        }

        #[inline]
        fn compare(&self, other: &Self, _: Token) -> Ordering {
          self.cmp(other)
        }

        array_bytes_repr!(@be_bytes $limb, $byte_kind);

        #[inline]
        fn repeat_byte(byte: u8, bits: u32, _: Token) -> Self {
          repeat_byte(byte, byte_count(bits))
        }

        #[inline]
        fn write_be_bytes(&self, out: &mut [u8], _: Token) {
          write_be_bytes(self, out);
        }

        #[inline]
        fn try_read_be_bytes(src: &[u8], bits: u32, _: Token) -> Result<Self, TryFromSliceError> {
          try_read_be_bytes(src, bits)
        }

        #[inline]
        fn from_be_slice(src: &[u8], zeros: usize, _: Token) -> Self {
          from_be_slice(src, zeros)
        }

        #[inline]
        fn try_from_hex_str(src: &str, bits: u32, _: Token) -> Result<Self, ParseBytesError> {
          try_from_hex_str(src, bits)
        }

        #[inline]
        fn be_byte_at(&self, index: usize, bits: u32, _: Token) -> u8 {
          byte(self, index, bits)
        }

        array_bytes_repr!(@le_word $limb, $word_kind);

        #[inline]
        fn from_le_words(word: impl Fn(usize) -> u64, bits: u32, _: Token) -> Self {
          from_le_words(word, bits)
        }

        // For wide inline results, build in the return slot without first
        // clearing a whole array. Small arrays can use the const kernels.
        #[inline]
        fn and(&self, rhs: &Self, _: Token) -> Self {
          if const { size_of::<Self>() > 512 } {
            core::array::from_fn(|i| self[i] & rhs[i])
          } else {
            and(self, rhs)
          }
        }

        #[inline]
        fn or(&self, rhs: &Self, _: Token) -> Self {
          if const { size_of::<Self>() > 512 } {
            core::array::from_fn(|i| self[i] | rhs[i])
          } else {
            or(self, rhs)
          }
        }

        #[inline]
        fn xor(&self, rhs: &Self, _: Token) -> Self {
          if const { size_of::<Self>() > 512 } {
            core::array::from_fn(|i| self[i] ^ rhs[i])
          } else {
            xor(self, rhs)
          }
        }

        #[inline]
        fn not_bits(&self, bits: u32, _: Token) -> Self {
          if const { size_of::<Self>() > 512 } {
            let mut out = core::array::from_fn(|i| !self[i]);
            mask_top(&mut out, bits);
            out
          } else {
            not_bits(self, bits)
          }
        }

        #[inline]
        fn shl_bits(&self, rhs: u32, bits: u32, _: Token) -> Self {
          shl(self, rhs, bits)
        }

        #[inline]
        fn shr_bits(&self, rhs: u32, bits: u32, _: Token) -> Self {
          shr(self, rhs, bits)
        }

        #[inline]
        fn bit(&self, index: u32, bits: u32, _: Token) -> bool {
          bit(self, index, bits)
        }

        #[inline]
        fn count_ones(&self, _: Token) -> u32 {
          count_ones(self)
        }

        #[inline]
        fn leading_zeros_bits(&self, bits: u32, _: Token) -> u32 {
          leading_zeros(self, bits)
        }

        #[inline]
        fn common_prefix_len_bits(&self, other: &Self, bits: u32, _: Token) -> u32 {
          common_prefix_len(self, other, bits)
        }

        #[inline]
        fn trailing_zeros_bits(&self, bits: u32, _: Token) -> u32 {
          trailing_zeros(self, bits)
        }

        #[inline]
        fn leading_ones_bits(&self, bits: u32, _: Token) -> u32 {
          leading_ones(self, bits)
        }

        #[inline]
        fn trailing_ones_bits(&self, bits: u32, _: Token) -> u32 {
          trailing_ones(self, bits)
        }

        #[inline]
        fn reverse_bits_bits(&self, bits: u32, _: Token) -> Self {
          reverse_bits(self, bits)
        }

        #[inline]
        fn rotate_left_bits(&self, n: u32, bits: u32, _: Token) -> Self {
          rotate_left(self, n, bits)
        }

        #[inline]
        fn rotate_right_bits(&self, n: u32, bits: u32, _: Token) -> Self {
          rotate_right(self, n, bits)
        }

        #[inline]
        fn swap_bytes_bits(&self, bits: u32, _: Token) -> Self {
          swap_bytes(self, bits)
        }
      }
    }
  )+};
  (@byte_kernels $limb:ident, direct_u8) => {
    #[inline(always)]
    const fn word_and_byte(byte_pos: usize) -> (usize, usize) {
      (byte_pos, 0)
    }

    /// Writes the last `out.len()` bytes of `bytes` to `out`.
    #[inline]
    pub(in crate::bytes) const fn write_be_bytes<const N: usize>(
      bytes: &[$limb; N],
      out: &mut [u8],
    ) {
      let (_, low) = bytes.split_at(N - out.len());
      out.copy_from_slice(low);
    }

    /// Writes the bytes `src` followed by `zeros` zero bytes at the end of `out`, overwriting
    /// every byte.
    #[inline]
    pub(in crate::bytes) const fn from_be_slice_into<const N: usize>(
      out: &mut [$limb; N],
      src: &[u8],
      zeros: usize,
    ) {
      let start = N - zeros - src.len();
      let end = start + src.len();
      let mut i = 0;
      while i < start {
        out[i] = 0;
        i += 1;
      }
      let (_, tail) = out.split_at_mut(start);
      let (target, _) = tail.split_at_mut(src.len());
      target.copy_from_slice(src);
      let mut i = end;
      while i < N {
        out[i] = 0;
        i += 1;
      }
    }

    /// The bytes `src` followed by `zeros` zero bytes, at the end of the array.
    #[inline]
    pub(in crate::bytes) const fn from_be_slice<const N: usize>(
      src: &[u8],
      zeros: usize,
    ) -> [$limb; N] {
      let mut out = [0; N];
      from_be_slice_into(&mut out, src, zeros);
      out
    }
  };
  (@byte_kernels $limb:ident, word_be) => {
    #[inline(always)]
    const fn word_and_byte(byte_pos: usize) -> (usize, usize) {
      (byte_pos / WORD_BYTES, byte_pos % WORD_BYTES)
    }

    /// Writes the low `out.len()` bytes of `words` to `out`, most significant first.
    #[inline]
    pub(in crate::bytes) const fn write_be_bytes<const N: usize>(
      words: &[$limb; N],
      out: &mut [u8],
    ) {
      let (mut w, mut skip) = word_and_byte(N * WORD_BYTES - out.len());
      let mut pos = 0;
      while w < N {
        let raw = words[w].to_be_bytes();
        let (_, low) = raw.split_at(skip);
        let (_, tail) = out.split_at_mut(pos);
        let (target, _) = tail.split_at_mut(low.len());
        target.copy_from_slice(low);
        pos += low.len();
        skip = 0;
        w += 1;
      }
    }

    /// Full words in wire order. The fixed trip count lets the byte swaps run in parallel.
    #[inline(always)]
    const fn read_words<const N: usize>(out: &mut [$limb; N], raw: &[[u8; WORD_BYTES]]) {
      let mut i = 0;
      while i < N {
        out[i] = <$limb>::from_be_bytes(raw[i]);
        i += 1;
      }
    }

    /// Writes `src` followed by `zeros` zero bytes, overwriting every word of `out`.
    #[inline(always)]
    pub(in crate::bytes) const fn from_be_slice_into<const N: usize>(
      out: &mut [$limb; N],
      src: &[u8],
      zeros: usize,
    ) {
      if zeros == 0 && src.len() == N * WORD_BYTES {
        read_words(out, src.as_chunks::<WORD_BYTES>().0);
        return;
      }
      // Allow for the result array too when the box builder stages it on the stack.
      const FLAT_BYTES: usize = if crate::WORK_STACK < 512 { crate::WORK_STACK / 2 } else { 256 };
      if const { N <= FLAT_BYTES / WORD_BYTES } {
        let mut raw = [[0u8; WORD_BYTES]; N];
        let start = N * WORD_BYTES - zeros - src.len();
        let (_, tail) = raw.as_flattened_mut().split_at_mut(start);
        let (target, _) = tail.split_at_mut(src.len());
        target.copy_from_slice(src);
        read_words(out, &raw);
        return;
      }
      read_padded_words(out, src, zeros);
    }

    /// With no room for a flat byte array, assemble the two boundary words separately.
    #[inline]
    const fn read_padded_words<const N: usize>(
      out: &mut [$limb; N],
      src: &[u8],
      zeros: usize,
    ) {
      if src.is_empty() {
        let mut w = 0;
        while w < N {
          out[w] = 0;
          w += 1;
        }
        return;
      }
      let start = N * WORD_BYTES - zeros - src.len();
      let end = start + src.len();
      let (first_w, first_b) = word_and_byte(start);
      let last_w = (end - 1) / WORD_BYTES;
      let mut w = 0;
      while w < first_w {
        out[w] = 0;
        w += 1;
      }
      if first_w == last_w {
        let mut buf = [0u8; WORD_BYTES];
        let (_, tail) = buf.split_at_mut(first_b);
        let (target, _) = tail.split_at_mut(src.len());
        target.copy_from_slice(src);
        out[first_w] = <$limb>::from_be_bytes(buf);
      } else {
        let mut buf = [0u8; WORD_BYTES];
        let take = WORD_BYTES - first_b;
        let (_, target) = buf.split_at_mut(first_b);
        let (head, mut rest) = src.split_at(take);
        target.copy_from_slice(head);
        out[first_w] = <$limb>::from_be_bytes(buf);
        let mut w = first_w + 1;
        while w < last_w {
          let (chunk, next) = rest.split_at(WORD_BYTES);
          let mut buf = [0u8; WORD_BYTES];
          buf.copy_from_slice(chunk);
          out[w] = <$limb>::from_be_bytes(buf);
          rest = next;
          w += 1;
        }
        let mut buf = [0u8; WORD_BYTES];
        let (target, _) = buf.split_at_mut(rest.len());
        target.copy_from_slice(rest);
        out[last_w] = <$limb>::from_be_bytes(buf);
      }
      let mut w = last_w + 1;
      while w < N {
        out[w] = 0;
        w += 1;
      }
    }

    /// The words of the big-endian bytes `src` followed by `zeros` zero bytes.
    #[inline]
    pub(in crate::bytes) const fn from_be_slice<const N: usize>(
      src: &[u8],
      zeros: usize,
    ) -> [$limb; N] {
      let mut out = [0; N];
      from_be_slice_into(&mut out, src, zeros);
      out
    }
  };
  (@word_kernels $limb:ident, bytes) => {
    #[inline]
    pub(in crate::bytes) fn from_le_words_into<const N: usize>(
      out: &mut [$limb; N],
      word: impl Fn(usize) -> u64,
      bits: u32,
    ) {
      let first = N - byte_count(bits);
      for (index, chunk) in out[first..].rchunks_mut(8).enumerate() {
        chunk.copy_from_slice(&word(index).to_be_bytes()[8 - chunk.len()..]);
      }
      mask_top(out, bits);
    }
  };
  (@word_kernels $limb:ident, sub64) => {
    #[inline]
    pub(in crate::bytes) fn from_le_words_into<const N: usize>(
      out: &mut [$limb; N],
      word: impl Fn(usize) -> u64,
      bits: u32,
    ) {
      let (first, _) = top_word::<N>(bits);
      for (index, limbs) in out[first..]
        .rchunks_mut((64 / WORD_BITS) as usize)
        .enumerate()
      {
        let mut rest = word(index);
        for limb in limbs.iter_mut().rev() {
          *limb = rest as $limb;
          rest >>= WORD_BITS;
        }
      }
      mask_top(out, bits);
    }
  };
  (@word_kernels $limb:ident, u64) => {
    #[inline]
    pub(in crate::bytes) fn from_le_words_into<const N: usize>(
      out: &mut [$limb; N],
      word: impl Fn(usize) -> u64,
      bits: u32,
    ) {
      let (first, _) = top_word::<N>(bits);
      for (index, slot) in out[first..].iter_mut().rev().enumerate() {
        *slot = word(index);
      }
      mask_top(out, bits);
    }
  };
  (@word_kernels $limb:ident, u128) => {
    #[inline]
    pub(in crate::bytes) fn from_le_words_into<const N: usize>(
      out: &mut [$limb; N],
      word: impl Fn(usize) -> u64,
      bits: u32,
    ) {
      let (first, _) = top_word::<N>(bits);
      let words = bits.div_ceil(64) as usize;
      for (from_lsb, slot) in out[first..].iter_mut().rev().enumerate() {
        let low = u128::from(word(2 * from_lsb));
        let high = if 2 * from_lsb + 1 < words {
          u128::from(word(2 * from_lsb + 1)) << 64
        } else {
          0
        };
        *slot = low | high;
      }
      mask_top(out, bits);
    }
  };
  (@be_bytes $limb:ident, direct_u8) => {
    #[inline]
    fn with_be_bytes<T>(&self, bits: u32, read: impl FnOnce(&[u8]) -> T, _: Token) -> T {
      read(&self[N - byte_count(bits)..])
    }

    #[inline]
    fn try_from_be_bytes_with<E>(
      bits: u32,
      fill: impl FnOnce(&mut [u8]) -> Result<(), E>,
      _: Token,
    ) -> Result<Self, E> {
      let mut out = [0; N];
      fill(&mut out[N - byte_count(bits)..])?;
      Ok(out)
    }

    #[inline]
    fn with_text_buffer<T>(write: impl FnOnce(&mut [u8]) -> T, _: Token) -> T {
      let mut text = [[0u8; 2]; N];
      write(text.as_flattened_mut())
    }
  };
  (@be_bytes $limb:ident, word_be) => {
    #[inline]
    fn with_be_bytes<T>(&self, bits: u32, read: impl FnOnce(&[u8]) -> T, _: Token) -> T {
      let raw: [[u8; WORD_BYTES]; N] = core::array::from_fn(|i| self[i].to_be_bytes());
      read(&raw.as_flattened()[N * WORD_BYTES - byte_count(bits)..])
    }

    #[inline]
    fn try_from_be_bytes_with<E>(
      bits: u32,
      fill: impl FnOnce(&mut [u8]) -> Result<(), E>,
      _: Token,
    ) -> Result<Self, E> {
      let mut raw = [[0u8; WORD_BYTES]; N];
      fill(&mut raw.as_flattened_mut()[N * WORD_BYTES - byte_count(bits)..])?;
      Ok(core::array::from_fn(|i| <$limb>::from_be_bytes(raw[i])))
    }

    #[inline]
    fn with_text_buffer<T>(write: impl FnOnce(&mut [u8]) -> T, _: Token) -> T {
      let mut text = [[[0u8; WORD_BYTES]; 2]; N];
      write(text.as_flattened_mut().as_flattened_mut())
    }
  };
  (@le_word $limb:ident, bytes) => {
    #[inline]
    fn le_word(&self, index: usize, _: u32, _: Token) -> u64 {
      // The bytes of the words below `index` end the array.
      let (head, _) = self.split_at(N.saturating_sub(index.saturating_mul(8)));
      match head.last_chunk::<8>() {
        Some(word) => u64::from_be_bytes(*word),
        None => head
          .iter()
          .fold(0, |word, &byte| word << 8 | u64::from(byte)),
      }
    }
  };
  (@le_word $limb:ident, sub64) => {
    #[inline]
    fn le_word(&self, index: usize, _: u32, _: Token) -> u64 {
      match self.rchunks((64 / WORD_BITS) as usize).nth(index) {
        Some(limbs) => limbs
          .iter()
          .fold(0, |word, &limb| word << WORD_BITS | u64::from(limb)),
        None => 0,
      }
    }
  };
  (@le_word $limb:ident, u64) => {
    #[inline]
    fn le_word(&self, index: usize, _: u32, _: Token) -> u64 {
      if index < N {
        self[N - 1 - index]
      } else {
        0
      }
    }
  };
  (@le_word $limb:ident, u128) => {
    #[inline]
    fn le_word(&self, index: usize, _: u32, _: Token) -> u64 {
      let from_lsb = index / 2;
      if from_lsb < N {
        (self[N - 1 - from_lsb] >> (64 * (index % 2))) as u64
      } else {
        0
      }
    }
  };
}

array_bytes_repr!(
  u8 => array_u8, direct_u8, bytes;
  u16 => array_u16, word_be, sub64;
  u32 => array_u32, word_be, sub64;
  u64 => array_u64, word_be, u64;
  u128 => array_u128, word_be, u128;
);

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests {
  use core::cell::Cell;

  use super::*;

  macro_rules! check_limb {
    ($name:ident, $mod_name:ident, $limb:ty) => {
      // Keep the arrays for each storage in their own frame in debug builds.
      #[inline(never)]
      fn $name<const N: usize>(widths: &[u32]) {
        const WORD_BITS: u32 = <$limb>::BITS;
        const WORD_BYTES: usize = size_of::<$limb>();

        let alt_lo = <$limb>::from_be_bytes([0x55; WORD_BYTES]);
        let alt_hi = <$limb>::from_be_bytes([0xaa; WORD_BYTES]);
        let alternating: [$limb; N] =
          core::array::from_fn(|i| if i.is_multiple_of(2) { alt_lo } else { alt_hi });
        let dirty_patterns = [[0; N], [<$limb>::MAX; N], alternating];

        let mut seed = 0x9e37_79b9_7f4a_7c15_u64 ^ u64::from(WORD_BITS);
        let mut next_byte = || -> u8 {
          seed ^= seed << 13;
          seed ^= seed >> 7;
          seed ^= seed << 17;
          seed as u8
        };

        let mut raw_a = [[0u8; WORD_BYTES]; N];
        let mut raw_b = [[0u8; WORD_BYTES]; N];
        for slot in raw_a.as_flattened_mut() {
          *slot = next_byte();
        }
        for slot in raw_b.as_flattened_mut() {
          *slot = next_byte();
        }

        let hex_table = b"0123456789abcdef";
        let mut hex_buf = [[0u8; 2 * WORD_BYTES]; N];
        let hex_buf = hex_buf.as_flattened_mut();

        for &bits in widths {
          let bytes_len = byte_count(bits);
          let mut slice_a = raw_a;
          let mut slice_b = raw_b;
          let start = N * WORD_BYTES - bytes_len;
          let slice_a = &mut slice_a.as_flattened_mut()[start..];
          let slice_b = &mut slice_b.as_flattened_mut()[start..];
          if !bits.is_multiple_of(8) {
            let mask = (1u8 << (bits % 8)) - 1;
            slice_a[0] &= mask;
            slice_b[0] &= mask;
          }
          let a = $mod_name::from_be_slice::<N>(slice_a, 0);
          let b = $mod_name::from_be_slice::<N>(slice_b, 0);
          let zero_val: [$limb; N] = [0; N];

          for (idx, &byte) in slice_a.iter().enumerate() {
            hex_buf[2 * idx] = hex_table[usize::from(byte >> 4)];
            hex_buf[2 * idx + 1] = hex_table[usize::from(byte & 0x0f)];
          }
          let digits = &hex_buf[..2 * bytes_len];

          let shifts = [
            0,
            1,
            WORD_BITS - 1,
            WORD_BITS,
            WORD_BITS + 1,
            bits / 3,
            bits.saturating_sub(1),
            bits,
            bits.saturating_add(1),
            u32::MAX,
          ];

          for &dirty in &dirty_patterns {
            let mut out = dirty;
            $mod_name::and_into(&mut out, &a, &b);
            assert_eq!(out, BytesCore::and(&a, &b, Token::new()));

            out = dirty;
            $mod_name::or_into(&mut out, &a, &b);
            assert_eq!(out, BytesCore::or(&a, &b, Token::new()));

            out = dirty;
            $mod_name::xor_into(&mut out, &a, &b);
            assert_eq!(out, BytesCore::xor(&a, &b, Token::new()));

            out = dirty;
            $mod_name::not_bits_into(&mut out, &a, bits);
            assert_eq!(out, BytesCore::not_bits(&a, bits, Token::new()));

            out = dirty;
            $mod_name::not_bits_into(&mut out, &zero_val, bits);
            assert_eq!(out, BytesCore::not_bits(&zero_val, bits, Token::new()));

            out = dirty;
            $mod_name::from_hex_digits_into(&mut out, digits);
            assert_eq!(out, $mod_name::from_hex_digits(digits));
            assert_eq!(out, a);

            if bits.is_multiple_of(8) {
              for byte in [0x00, 0x55, 0xaa, 0xff] {
                out = dirty;
                $mod_name::repeat_byte_into(&mut out, byte, bytes_len);
                assert_eq!(out, $mod_name::repeat_byte(byte, bytes_len));
              }

              out = dirty;
              $mod_name::swap_bytes_into(&mut out, &a, bits);
              assert_eq!(out, $mod_name::swap_bytes(&a, bits));
            }

            // Exercise `from_be_slice_into` with zero, partial, and maximum trailing zero padding.
            for &src_len in &[0, bytes_len.min(1), bytes_len / 2, bytes_len] {
              let src = &slice_a[bytes_len - src_len..];
              for &zeros in &[0, (bytes_len - src_len) / 2, bytes_len - src_len] {
                out = dirty;
                $mod_name::from_be_slice_into(&mut out, src, zeros);
                assert_eq!(out, $mod_name::from_be_slice(src, zeros));
                let mut expected = [[0u8; WORD_BYTES]; N];
                let end = N * WORD_BYTES - zeros;
                expected.as_flattened_mut()[end - src_len..end].copy_from_slice(src);
                assert_eq!(out.map(<$limb>::to_be_bytes), expected);
              }
            }

            // `from_le_words_into` reads each 64-bit word once in ascending order.
            let expected_words = bits.div_ceil(64) as usize;
            let next_index = Cell::new(0usize);
            let word = |index: usize| {
              assert_eq!(
                index,
                next_index.get(),
                "words must be read in ascending order"
              );
              next_index.set(index + 1);
              0x0123_4567_89ab_cdef_u64.wrapping_mul(index as u64 + 1)
            };
            out = dirty;
            $mod_name::from_le_words_into(&mut out, word, bits);
            assert_eq!(next_index.get(), expected_words);
            let want = $mod_name::from_le_words(
              |index| 0x0123_4567_89ab_cdef_u64.wrapping_mul(index as u64 + 1),
              bits,
            );
            assert_eq!(out, want);

            out = dirty;
            $mod_name::reverse_bits_into(&mut out, &a, bits);
            assert_eq!(out, $mod_name::reverse_bits(&a, bits));

            for &n in &shifts {
              out = dirty;
              $mod_name::shl_into(&mut out, &a, n, bits);
              assert_eq!(out, $mod_name::shl(&a, n, bits));

              out = dirty;
              $mod_name::shr_into(&mut out, &a, n, bits);
              assert_eq!(out, $mod_name::shr(&a, n, bits));

              out = dirty;
              $mod_name::rotate_left_into(&mut out, &a, n, bits);
              assert_eq!(out, $mod_name::rotate_left(&a, n, bits));
              if bits != 0 {
                let k = n % bits;
                let hi = $mod_name::shl(&a, k, bits);
                let lo = $mod_name::shr(&a, bits - k, bits);
                assert_eq!(out, $mod_name::or(&hi, &lo));
              }

              out = dirty;
              $mod_name::rotate_right_into(&mut out, &a, n, bits);
              assert_eq!(out, $mod_name::rotate_right(&a, n, bits));
            }
          }

          assert_eq!(
            $mod_name::common_prefix_len(&a, &b, bits),
            $mod_name::leading_zeros(&$mod_name::xor(&a, &b), bits),
          );
          assert_eq!($mod_name::common_prefix_len(&a, &a, bits), bits);
        }
      }
    };
  }

  /// Verifies that every overwrite kernel of `array_bytes_repr!` overwrites every word of `out`,
  /// including spare leading words and partial-width padding bits, starting from zeros, ones, and
  /// alternating words.
  #[test]
  fn bytes_dirty_destinations() {
    check_limb!(check_u8, array_u8, u8);
    check_limb!(check_u16, array_u16, u16);
    check_limb!(check_u32, array_u32, u32);
    check_limb!(check_u64, array_u64, u64);
    check_limb!(check_u128, array_u128, u128);

    check_u8::<0>(&[0]);
    check_u16::<0>(&[0]);
    check_u32::<0>(&[0]);
    check_u64::<0>(&[0]);
    check_u128::<0>(&[0]);
    check_u8::<4>(&[0, 1, 7, 8, 9, 12, 16, 24, 31, 32]);
    check_u8::<9>(&[33, 63, 64, 65, 72]);
    check_u16::<3>(&[0, 1, 8, 12, 16, 17, 24, 32, 47, 48]);
    check_u32::<3>(&[0, 1, 8, 31, 32, 33, 64, 65, 95, 96]);
    check_u64::<1>(&[0, 1, 63, 64]);
    check_u64::<3>(&[0, 1, 7, 8, 63, 64, 65, 127, 128, 160, 192]);
    check_u128::<3>(&[0, 1, 7, 64, 65, 127, 128, 129, 160, 256, 384]);

    check_u64::<4>(&[256]);
    check_u64::<7>(&[448]);
    check_u64::<8>(&[509, 512]);
    check_u64::<9>(&[513, 576]);
    check_u64::<15>(&[960]);
    check_u64::<16>(&[1024]);
    check_u64::<17>(&[1088]);
    check_u64::<31>(&[1984]);
    check_u64::<32>(&[2047, 2048]);
    check_u64::<33>(&[2048, 2111, 2112]);
    check_u64::<63>(&[4032]);
    check_u64::<64>(&[4096]);
    check_u64::<65>(&[0, 4093, 4160]);
    if !cfg!(miri) {
      check_u64::<1024>(&[65_536]);
    }
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn boxed_bytes_build_placement() {
    fn check<const N: usize>(staged: bool) {
      let (owner, filled_at) = <std::boxed::Box<[u8; N]> as BytesCore>::build(
        |out| {
          out.fill(0xb5);
          core::ptr::from_ref(out)
        },
        Token::new(),
      );
      assert_eq!(core::ptr::from_ref(owner.as_ref()) != filled_at, staged);
      assert_eq!(*owner, [0xb5; N]);
    }
    check::<255>(crate::WORK_STACK >= 255);
    check::<256>(crate::WORK_STACK >= 256);
    check::<257>(crate::WORK_STACK >= 257);
    check::<511>(crate::WORK_STACK >= 511);
    check::<512>(crate::WORK_STACK >= 512);
    check::<513>(false);
  }
}
