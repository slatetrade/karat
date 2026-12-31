//! Shared generator and shrinking helpers for `Uint`, `Int`, `NonZeroUint`, `NonZeroInt`, and
//! `FixedBits`.
//!
//! `arbitrary`, `proptest`, and `quickcheck` all call into this module through [`Source`]:
//!
//! - [`uint`] and [`int`] draw an edge value with probability 1/8, a word-patterned value with
//!   probability 1/8 above 64 bits, and a uniform bit-length value otherwise, building the inline
//!   storage through `from_words` so unused high bits are canonical by construction.
//! - `nonzero_uint` and `nonzero_int` reuse the same draw and map zero to `1` (or `-1` at one
//!   signed bit).
//! - [`bits`] mirrors `sample::bytes` for `FixedBits`, reading the exact same sequence of choices
//!   from `Source` as `FixedBytes` at the same width.
//! - Shrinking helpers cover `quickcheck`'s native-integer halving chain (`UintChain`,
//!   `IntChain`), `proptest`'s overflow-free binary search (`UintSearch`, `IntSearch`), and
//!   `FixedBits` trailing-byte/bit clearing (`bits_shrink_candidate`, `BitsChain`).

use core::cell::RefCell;
#[cfg(feature = "proptest")]
use core::cmp::Ordering;
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
use core::marker::PhantomData;

#[cfg(feature = "proptest")]
use crate::Int;
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
use crate::{FixedBits, Uint};
use crate::{
  integer::byte_count,
  layout::Token,
  width::{FitsBits, IntCore, IntRepr, UintCore, UintRepr},
};

use super::{BytesEdge, Source};

/// Returns `bits.div_ceil(64)` as `usize`.
#[inline]
const fn word_count(bits: u32) -> usize {
  bits.div_ceil(64) as usize
}

/// Returns `2^k` in `V` (`0 <= k < bits`, `bits >= 1`).
fn uint_pow2<V: UintCore>(bits: u32, k: u32) -> V {
  let target = (k / 64) as usize;
  let mask = 1u64 << (k % 64);
  V::from_words(|i| if i == target { mask } else { 0 }, bits, Token::new())
}

/// Returns `2^k - 1` in `V` (`0 <= k <= bits`).
fn uint_low_ones<V: UintCore>(bits: u32, k: u32) -> V {
  if k == 0 {
    return V::zero(Token::new());
  }
  let full = (k / 64) as usize;
  let rem = k % 64;
  let tail = if rem == 0 { 0 } else { (1u64 << rem) - 1 };
  V::from_words(
    |i| {
      if i < full {
        u64::MAX
      } else if i == full {
        tail
      } else {
        0
      }
    },
    bits,
    Token::new(),
  )
}

/// Returns `2^k + 1` in `V` (`1 <= k < bits`, so bit `0` and bit `k` are distinct).
fn uint_pow2_plus_one<V: UintCore>(bits: u32, k: u32) -> V {
  let target = (k / 64) as usize;
  let mask = 1u64 << (k % 64);
  V::from_words(
    |i| {
      let mut word = 0u64;
      if i == 0 {
        word |= 1;
      }
      if i == target {
        word |= mask;
      }
      word
    },
    bits,
    Token::new(),
  )
}

/// Draws `1` in `V` (`bits >= 1`), canonical in every storage.
pub(crate) fn uint_one<V: UintCore>(bits: u32) -> V {
  V::from_words(|i| u64::from(i == 0), bits, Token::new())
}

/// Draws `-1` in `V` (`bits >= 1`), canonical in every storage.
pub(crate) fn int_neg_one<V: IntCore>(bits: u32) -> V {
  V::from_words(|_| u64::MAX, bits, Token::new())
}

/// Draws `1` in `V` (`bits >= 2`), canonical in every storage.
pub(crate) fn int_one<V: IntCore>(bits: u32) -> V {
  V::from_words(|i| u64::from(i == 0), bits, Token::new())
}

/// Draws a uniform `k` in `min_k..=max_k`. When `bits > 64` and at least one multiple of 64 lies
/// in `min_k..=max_k`, picks a multiple of 64 half of the time so limb borders are hit often.
fn choose_exponent(source: &mut impl Source, bits: u32, min_k: u32, max_k: u32) -> u32 {
  debug_assert!(min_k <= max_k);
  if bits > 64 {
    let first_mult = min_k.div_ceil(64) * 64;
    if first_mult <= max_k && source.below(2) == 1 {
      let count = (max_k - first_mult) / 64 + 1;
      return first_mult + source.below_wide(count) * 64;
    }
  }
  min_k + source.below_wide(max_k - min_k + 1)
}

/// Draws a uniform 64-bit word from `source`, consuming `byte_len` bytes (`1..=8`, LSB first).
fn draw_word_bytes(source: &mut impl Source, byte_len: usize) -> u64 {
  let mut word = 0u64;
  for j in 0..byte_len {
    word |= u64::from(source.byte()) << (8 * j);
  }
  word
}

/// Draws an unsigned integer of `bits` bits built from `len` active bits (`1 <= len <= bits`),
/// with bit `len - 1` set and every lower bit uniform.
fn draw_uint_len<V: UintCore>(source: &mut impl Source, bits: u32, len: u32) -> V {
  let words = word_count(len);
  let top_idx = words - 1;
  let top_rem = ((len - 1) % 64) + 1;
  let top_bytes = (top_rem - 1).div_ceil(8) as usize;
  let top_low_mask = if top_rem == 1 {
    0
  } else {
    (1u64 << (top_rem - 1)) - 1
  };
  let top_bit = 1u64 << (top_rem - 1);
  let src = RefCell::new(source);
  V::from_words(
    |i| {
      if i > top_idx {
        0
      } else if i < top_idx {
        draw_word_bytes(*src.borrow_mut(), 8)
      } else {
        let low = draw_word_bytes(*src.borrow_mut(), top_bytes) & top_low_mask;
        top_bit | low
      }
    },
    bits,
    Token::new(),
  )
}

/// Draws a word-patterned unsigned value of `bits > 64` bits: each 64-bit word is `0`, `u64::MAX`,
/// or uniform, one third each.
fn draw_uint_words<V: UintCore>(source: &mut impl Source, bits: u32) -> V {
  let words = word_count(bits);
  let last_rem = ((bits - 1) % 64) + 1;
  let last_bytes = last_rem.div_ceil(8) as usize;
  let src = RefCell::new(source);
  V::from_words(
    |i| {
      if i >= words {
        return 0;
      }
      let mut s = src.borrow_mut();
      match s.below(3) {
        0 => 0,
        1 => u64::MAX,
        _ => {
          let bytes = if i + 1 == words { last_bytes } else { 8 };
          draw_word_bytes(*s, bytes)
        }
      }
    },
    bits,
    Token::new(),
  )
}

/// Draws a word-patterned signed value of `bits > 64` bits: each 64-bit word is `0`, `u64::MAX`,
/// or uniform, one third each; `IntCore::from_words` sign-extends bit `bits - 1`.
fn draw_int_words<V: IntCore>(source: &mut impl Source, bits: u32) -> V {
  let words = word_count(bits);
  let last_rem = ((bits - 1) % 64) + 1;
  let last_bytes = last_rem.div_ceil(8) as usize;
  let src = RefCell::new(source);
  V::from_words(
    |i| {
      if i >= words {
        return 0;
      }
      let mut s = src.borrow_mut();
      match s.below(3) {
        0 => 0,
        1 => u64::MAX,
        _ => {
          let bytes = if i + 1 == words { last_bytes } else { 8 };
          draw_word_bytes(*s, bytes)
        }
      }
    },
    bits,
    Token::new(),
  )
}

/// Unsigned edge kinds, ordered with `Zero` first so empty `arbitrary` data yields zero.
#[derive(Clone, Copy)]
enum UintEdge {
  Zero,
  One,
  Max,
  Pow2,
  Pow2Minus1,
  Pow2Plus1,
}

impl UintEdge {
  const ALL: [Self; 6] = [
    Self::Zero,
    Self::One,
    Self::Max,
    Self::Pow2,
    Self::Pow2Minus1,
    Self::Pow2Plus1,
  ];

  const fn applies(self, bits: u32) -> bool {
    match self {
      Self::Zero | Self::One | Self::Max | Self::Pow2 | Self::Pow2Minus1 => bits >= 1,
      // `2^k + 1` requires `k >= 1` and `2^k + 1 <= 2^bits - 1`, i.e. `bits >= 2`.
      Self::Pow2Plus1 => bits >= 2,
    }
  }
}

/// Draws an unsigned edge value of `bits >= 1` bits.
fn uint_edge<V: UintCore>(source: &mut impl Source, bits: u32) -> V {
  let mut kinds = [UintEdge::Zero; UintEdge::ALL.len()];
  let mut count = 0;
  for kind in UintEdge::ALL {
    if kind.applies(bits) {
      kinds[count] = kind;
      count += 1;
    }
  }
  match kinds[source.below(count as u32) as usize] {
    UintEdge::Zero => V::zero(Token::new()),
    UintEdge::One => uint_one(bits),
    UintEdge::Max => V::bound_bits(bits, true, Token::new()),
    UintEdge::Pow2 => {
      let k = choose_exponent(source, bits, 0, bits - 1);
      uint_pow2(bits, k)
    }
    UintEdge::Pow2Minus1 => {
      let k = choose_exponent(source, bits, 0, bits);
      uint_low_ones(bits, k)
    }
    UintEdge::Pow2Plus1 => {
      let k = choose_exponent(source, bits, 1, bits - 1);
      uint_pow2_plus_one(bits, k)
    }
  }
}

/// Draws a canonical inline [`Uint<B, R>`](crate::Uint) value.
pub(crate) fn uint<B, R>(source: &mut impl Source) -> R::Inline
where
  B: FitsBits<R>,
  R: UintRepr,
{
  uint_generate::<R::Inline>(source, B::U32)
}

/// Draws a canonical `bits`-bit unsigned integer in inline storage `V`.
fn uint_generate<V: UintCore>(source: &mut impl Source, bits: u32) -> V {
  if bits == 0 {
    return V::zero(Token::new());
  }
  match source.below(8) {
    0 => uint_edge(source, bits),
    1 if bits > 64 => draw_uint_words(source, bits),
    _ => {
      let len = 1 + source.below_wide(bits);
      draw_uint_len(source, bits, len)
    }
  }
}

/// Signed edge kinds, ordered with `Zero` first so empty `arbitrary` data yields zero.
#[derive(Clone, Copy)]
enum IntEdge {
  Zero,
  One,
  NegOne,
  Min,
  Max,
  Pow2,
  Pow2Minus1,
  Pow2Plus1,
}

impl IntEdge {
  const ALL: [Self; 8] = [
    Self::Zero,
    Self::One,
    Self::NegOne,
    Self::Min,
    Self::Max,
    Self::Pow2,
    Self::Pow2Minus1,
    Self::Pow2Plus1,
  ];

  const fn applies(self, bits: u32) -> bool {
    match self {
      Self::Zero | Self::NegOne | Self::Min | Self::Max => bits >= 1,
      // Positive `1` fits only from 2 bits up (1 signed bit holds `-1` and `0`).
      Self::One => bits >= 2,
      // `±2^k`: for `bits == 1`, `-2^0 = -1` fits; for `bits >= 2`, `0..=bits - 2` fits both signs
      // and `k = bits - 1` fits negative (`MIN`).
      Self::Pow2 => bits >= 1,
      // `±(2^k - 1)`: `k = 0..=bits - 1` fits both signs (`0` at `bits == 1`).
      Self::Pow2Minus1 => bits >= 1,
      // `±(2^k + 1)`: requires `k >= 1` and `2^k + 1 <= 2^(bits - 1)`, i.e. `bits >= 3` (`±3`).
      Self::Pow2Plus1 => bits >= 3,
    }
  }
}

/// Converts a positive magnitude `mag` (`mag <= 2^(bits - 1) - 1`, or `mag == 2^(bits - 1)` when
/// `negate` is true) into inline signed storage `V`, negating when `negate` is true.
fn int_from_magnitude<V: IntCore>(bits: u32, mag: &V::Magnitude, negate: bool) -> V
where
  V::Magnitude: UintCore,
{
  let value = V::from_words(|i| mag.word(i, Token::new()), bits, Token::new());
  if negate {
    value.overflowing_neg_bits(bits, Token::new()).0
  } else {
    value
  }
}

/// Draws a signed edge value of `bits >= 1` bits.
fn int_edge<V: IntCore>(source: &mut impl Source, bits: u32) -> V
where
  V::Magnitude: UintCore,
{
  let mut kinds = [IntEdge::Zero; IntEdge::ALL.len()];
  let mut count = 0;
  for kind in IntEdge::ALL {
    if kind.applies(bits) {
      kinds[count] = kind;
      count += 1;
    }
  }
  match kinds[source.below(count as u32) as usize] {
    IntEdge::Zero => V::zero(Token::new()),
    IntEdge::One => int_one(bits),
    IntEdge::NegOne => int_neg_one(bits),
    IntEdge::Min => V::bound_bits(bits, false, Token::new()),
    IntEdge::Max => V::bound_bits(bits, true, Token::new()),
    IntEdge::Pow2 => {
      let k = choose_exponent(source, bits, 0, bits - 1);
      let mag = uint_pow2::<V::Magnitude>(bits, k);
      // `2^(bits - 1)` fits only as negative (`MIN`); smaller powers fit with either sign.
      let neg = k == bits - 1 || source.below(2) == 1;
      int_from_magnitude(bits, &mag, neg)
    }
    IntEdge::Pow2Minus1 => {
      let k = choose_exponent(source, bits, 0, bits - 1);
      let mag = uint_low_ones::<V::Magnitude>(bits, k);
      let neg = k != 0 && source.below(2) == 1;
      int_from_magnitude(bits, &mag, neg)
    }
    IntEdge::Pow2Plus1 => {
      // `bits >= 3`: `2^k + 1 <= 2^(bits - 1) - 1` holds for `1 <= k <= bits - 2`, and fits both
      // signs.
      let k = choose_exponent(source, bits, 1, bits - 2);
      let mag = uint_pow2_plus_one::<V::Magnitude>(bits, k);
      let neg = source.below(2) == 1;
      int_from_magnitude(bits, &mag, neg)
    }
  }
}

/// Draws a canonical inline [`Int<B, R>`](crate::Int) value.
pub(crate) fn int<B, R>(source: &mut impl Source) -> R::Inline
where
  B: FitsBits<R>,
  R: IntRepr,
{
  int_generate::<R::Inline>(source, B::U32)
}

/// Draws a canonical `bits`-bit signed integer in inline storage `V`.
fn int_generate<V: IntCore>(source: &mut impl Source, bits: u32) -> V
where
  V::Magnitude: UintCore,
{
  if bits == 0 {
    return V::zero(Token::new());
  }
  match source.below(8) {
    0 => int_edge(source, bits),
    1 if bits > 64 => draw_int_words(source, bits),
    _ => {
      if bits == 1 {
        // Only `0` and `-1` exist at one signed bit; `0` comes first for empty `arbitrary` data.
        return if source.below(2) == 1 {
          int_neg_one(1)
        } else {
          V::zero(Token::new())
        };
      }
      let len = 1 + source.below_wide(bits - 1);
      let mag = draw_uint_len::<V::Magnitude>(source, bits, len);
      let neg = source.below(2) == 1;
      int_from_magnitude(bits, &mag, neg)
    }
  }
}

/// Draws a canonical non-zero inline unsigned integer (`bits >= 1`): maps zero to `1`.
#[cfg(any(
  all(test, not(any(karat_test_integers, karat_test_storage))),
  feature = "arbitrary",
  feature = "quickcheck"
))]
pub(crate) fn nonzero_uint_generate<V: UintCore>(source: &mut impl Source, bits: u32) -> V {
  debug_assert!(bits >= 1);
  let value = uint_generate::<V>(source, bits);
  if value.is_zero(Token::new()) {
    uint_one(bits)
  } else {
    value
  }
}

/// Draws a canonical non-zero inline signed integer (`bits >= 1`): maps zero to `1`, or to `-1` at
/// one signed bit whose only non-zero value is `-1`.
#[cfg(any(
  all(test, not(any(karat_test_integers, karat_test_storage))),
  feature = "arbitrary",
  feature = "quickcheck"
))]
pub(crate) fn nonzero_int_generate<V: IntCore>(source: &mut impl Source, bits: u32) -> V
where
  V::Magnitude: UintCore,
{
  debug_assert!(bits >= 1);
  let value = int_generate::<V>(source, bits);
  if value.is_zero(Token::new()) {
    if bits == 1 {
      int_neg_one(1)
    } else {
      int_one(bits)
    }
  } else {
    value
  }
}

/// Converts a canonical inline unsigned value into `R` and wraps it as `NonZeroUint`, mapping
/// zero to `1`. Requires `bits >= 1`.
#[cfg(any(feature = "arbitrary", feature = "quickcheck"))]
pub(crate) fn nonzero_uint<B, R>(source: &mut impl Source) -> crate::NonZeroUint<B, R>
where
  B: FitsBits<R::Integer> + typenum::NonZero,
  R: crate::NonZeroUintRepr,
{
  let inline = nonzero_uint_generate::<<R::Integer as UintCore>::Inline>(source, B::U32);
  let repr = <R::Integer as UintCore>::from_inline(&inline, Token::new());
  <crate::NonZeroUint<B, R> as crate::FixedNonZero>::new(crate::Uint::wrap(repr))
    .expect("nonzero_uint_generate never returns zero")
}

/// Converts a canonical inline signed value into `R` and wraps it as `NonZeroInt`, mapping zero to
/// `1` (or `-1` at one bit). Requires `bits >= 1`.
#[cfg(any(feature = "arbitrary", feature = "quickcheck"))]
pub(crate) fn nonzero_int<B, R>(source: &mut impl Source) -> crate::NonZeroInt<B, R>
where
  B: FitsBits<R::Integer> + typenum::NonZero,
  R: crate::NonZeroIntRepr,
{
  let inline = nonzero_int_generate::<<R::Integer as IntCore>::Inline>(source, B::U32);
  let repr = <R::Integer as IntCore>::from_inline(&inline, Token::new());
  <crate::NonZeroInt<B, R> as crate::FixedNonZero>::new(crate::Int::wrap(repr))
    .expect("nonzero_int_generate never returns zero")
}

/// Builds a `bits`-bit unsigned inline value from big-endian bytes given by `byte_at(0..byte_len)`
/// in ascending index order, masking any unused high bits of byte `0` to zero.
///
/// Consumes `byte_at` in the exact big-endian order `0, 1, ..., byte_len - 1` so `FixedBits`
/// agrees with `FixedBytes` on identical `Source` output.
fn bits_from_be_fn<V: UintCore>(bits: u32, mut byte_at: impl FnMut(usize) -> u8) -> V {
  let byte_len = byte_count(bits);
  if byte_len == 0 {
    return V::zero(Token::new());
  }
  let top_mask = u8::MAX >> (bits.wrapping_neg() % 8);
  // Build word-by-word without allocating for widths up to 64 bytes; for wider types, draw into a
  // small inline buffer or directly compute each word from big-endian bytes drawn once.
  let words = word_count(bits);
  if words <= 16 {
    let mut table = [0u64; 16];
    for index in 0..byte_len {
      let mut byte = byte_at(index);
      if index == 0 {
        byte &= top_mask;
      }
      let le_index = byte_len - 1 - index;
      table[le_index / 8] |= u64::from(byte) << (8 * (le_index % 8));
    }
    return V::from_words(|i| if i < words { table[i] } else { 0 }, bits, Token::new());
  }
  bits_from_be_wide::<V>(bits, byte_len, top_mask, byte_at)
}

/// Wide-width path of [`bits_from_be_fn`] (`bits > 1024`): fills `V` in big-endian byte order
/// using `V`'s own inline storage, never putting a large byte array on the stack.
fn bits_from_be_wide<V: UintCore>(
  bits: u32,
  byte_len: usize,
  top_mask: u8,
  mut byte_at: impl FnMut(usize) -> u8,
) -> V {
  let mut acc = V::zero(Token::new());
  let mut pending = 0u64;
  let mut count = 0u32;
  for index in 0..byte_len {
    let mut byte = byte_at(index);
    if index == 0 {
      byte &= top_mask;
    }
    pending = (pending << 8) | u64::from(byte);
    count += 1;
    if count == 8 || index + 1 == byte_len {
      let shift = count * 8;
      acc = acc.unbounded_shl_bits(shift, bits, Token::new());
      let chunk = V::from_words(|i| if i == 0 { pending } else { 0 }, bits, Token::new());
      acc = acc.or(&chunk, Token::new());
      pending = 0;
      count = 0;
    }
  }
  acc
}

/// Draws a structured boundary value of `bits >= 1` bits for [`FixedBits`](crate::FixedBits),
/// reading the exact same choices from `source` as `bytes_edge` does for
/// [`FixedBytes`](crate::FixedBytes).
fn bits_edge<V: UintCore>(source: &mut impl Source, bits: u32) -> V {
  let byte_len = byte_count(bits);
  let mut kinds = [BytesEdge::Zero; BytesEdge::ALL.len()];
  let mut count = 0;
  for kind in BytesEdge::ALL {
    if kind.applies(byte_len) {
      kinds[count] = kind;
      count += 1;
    }
  }
  match kinds[source.below(count as u32) as usize] {
    BytesEdge::Zero => V::zero(Token::new()),
    BytesEdge::AllOnes => V::zero(Token::new()).not_bits(bits, Token::new()),
    BytesEdge::SingleBit => {
      let bit = source.below_wide(bits);
      uint_pow2(bits, bit)
    }
    BytesEdge::Alt55 => bits_from_be_fn(bits, |_| 0x55),
    BytesEdge::AltAa => bits_from_be_fn(bits, |_| 0xaa),
    BytesEdge::LeadingZeroBytes => {
      let zeros = 1 + source.below_wide((byte_len - 1) as u32) as usize;
      bits_from_be_fn(bits, |i| {
        if i < zeros {
          0
        } else if i == zeros {
          1 + source.below(255) as u8
        } else {
          source.byte()
        }
      })
    }
    BytesEdge::TrailingZeroBytes => {
      let zeros = 1 + source.below_wide((byte_len - 1) as u32) as usize;
      let keep = byte_len - zeros;
      let rem = bits % 8;
      bits_from_be_fn(bits, |i| {
        if i + 1 < keep {
          source.byte()
        } else if i + 1 == keep {
          if keep == 1 && rem != 0 {
            let max_nonzero = (1u32 << rem) - 1;
            1 + source.below(max_nonzero) as u8
          } else {
            1 + source.below(255) as u8
          }
        } else {
          0
        }
      })
    }
  }
}

/// Draws a canonical inline [`FixedBits<B, R>`](crate::FixedBits) value, matching
/// [`bytes`](super::bytes) at the same width.
pub(crate) fn bits<B, R>(source: &mut impl Source) -> R::Inline
where
  B: FitsBits<R>,
  R: UintRepr,
{
  bits_generate::<R::Inline>(source, B::U32)
}

/// Draws a canonical `bits`-bit value for [`FixedBits`](crate::FixedBits) in inline storage `V`.
fn bits_generate<V: UintCore>(source: &mut impl Source, bits: u32) -> V {
  if bits == 0 {
    return V::zero(Token::new());
  }
  if source.below(8) == 0 {
    bits_edge(source, bits)
  } else {
    bits_from_be_fn(bits, |_| source.byte())
  }
}

/// Marks a type that produces `Uint<B, R>` without holding one.
#[cfg(feature = "proptest")]
pub(crate) type UintMarker<B, R> = PhantomData<fn() -> Uint<B, R>>;

/// Marks a type that produces `Int<B, R>` without holding one.
#[cfg(feature = "proptest")]
pub(crate) type IntMarker<B, R> = PhantomData<fn() -> Int<B, R>>;

/// Marks a type that produces `FixedBits<B, R>` without holding one.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
pub(crate) type FixedBitsMarker<B, R> = PhantomData<fn() -> FixedBits<B, R>>;

/// Returns shrinking candidate `index` for `FixedBits` inline value `value` (`bits` active bits),
/// mirroring [`bytes_shrink_candidate`](super::bytes_shrink_candidate).
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
pub(crate) fn bits_shrink_candidate<V: UintCore + Copy>(
  value: &V,
  bits: u32,
  index: usize,
) -> Option<V> {
  if bits == 0 || value.is_zero(Token::new()) {
    return None;
  }
  if index == 0 {
    return Some(V::zero(Token::new()));
  }
  let byte_len = byte_count(bits);
  let tz = value.trailing_zeros_bits(bits, Token::new());
  let last_nz = byte_len - 1 - (tz / 8) as usize;
  let mut seen = 0usize;
  for i in 0..last_nz {
    let le_index = byte_len - 1 - i;
    if value.byte_at(le_index, Token::new()) != 0 {
      seen += 1;
      if seen == index {
        let shift = ((byte_len - 1 - i) * 8) as u32;
        return Some(
          value
            .unbounded_shr_bits(shift, bits, Token::new())
            .unbounded_shl_bits(shift, bits, Token::new()),
        );
      }
    }
  }
  let bit_index = index - 1 - seen;
  let last_byte = value.byte_at(byte_len - 1 - last_nz, Token::new());
  let ones = last_byte.count_ones() as usize;
  if bit_index + 1 >= ones {
    return None;
  }
  let keep_ones = bit_index + 1;
  let mut rem = last_byte;
  let mut kept = 0u8;
  for _ in 0..keep_ones {
    let bit = 0x80u8 >> rem.leading_zeros();
    kept |= bit;
    rem &= !bit;
  }
  let byte_shift = ((byte_len - 1 - last_nz) * 8) as u32;
  let bit_shift = byte_shift + kept.trailing_zeros();
  Some(
    value
      .unbounded_shr_bits(bit_shift, bits, Token::new())
      .unbounded_shl_bits(bit_shift, bits, Token::new()),
  )
}

/// Iterator yielding shrinking candidates of [`FixedBits<B, R>`](FixedBits) toward `ZERO`.
#[cfg(feature = "quickcheck")]
pub(crate) struct BitsChain<B, R, V> {
  value: V,
  next: usize,
  bits: FixedBitsMarker<B, R>,
}

#[cfg(feature = "quickcheck")]
impl<B, R, V> BitsChain<B, R, V> {
  /// Returns the shrinking iterator for `value` in inline storage `V`.
  pub(crate) fn new(value: V) -> Self {
    Self {
      value,
      next: 0,
      bits: PhantomData,
    }
  }
}

#[cfg(feature = "quickcheck")]
impl<B, R, V> Iterator for BitsChain<B, R, V>
where
  B: FitsBits<R>,
  R: UintRepr + UintCore<Inline = V>,
  V: UintCore + Copy,
{
  type Item = FixedBits<B, R>;

  fn next(&mut self) -> Option<FixedBits<B, R>> {
    let candidate = bits_shrink_candidate(&self.value, B::U32, self.next)?;
    self.next += 1;
    Some(FixedBits::from_uint(Uint::wrap(R::from_inline(
      &candidate,
      Token::new(),
    ))))
  }
}

/// `quickcheck`-compatible unsigned halving chain: `0`, then `x - x/2`, `x - x/4`, ... toward `x`,
/// never yielding `x` itself.
#[cfg(feature = "quickcheck")]
pub(crate) struct UintChain<V> {
  value: V,
  step: V,
  yield_zero: bool,
  bits: u32,
}

#[cfg(feature = "quickcheck")]
impl<V: UintCore + Copy> UintChain<V> {
  /// Returns the shrinking chain for `value` (`bits` bits). When `include_zero` is `false` (for
  /// non-zero unsigned integers), zero is omitted.
  pub(crate) fn new(value: V, bits: u32, include_zero: bool) -> Self {
    if bits == 0 || value.is_zero(Token::new()) {
      return Self {
        value,
        step: V::zero(Token::new()),
        yield_zero: false,
        bits,
      };
    }
    let step = value.unbounded_shr_bits(1, bits, Token::new());
    Self {
      value,
      step,
      yield_zero: include_zero,
      bits,
    }
  }
}

#[cfg(feature = "quickcheck")]
impl<V: UintCore + Copy> Iterator for UintChain<V> {
  type Item = V;

  fn next(&mut self) -> Option<V> {
    if self.yield_zero {
      self.yield_zero = false;
      return Some(V::zero(Token::new()));
    }
    if self.step.is_zero(Token::new()) {
      return None;
    }
    let (candidate, _) = self
      .value
      .overflowing_sub_bits(&self.step, self.bits, Token::new());
    self.step = self.step.unbounded_shr_bits(1, self.bits, Token::new());
    Some(candidate)
  }
}

/// `quickcheck`-compatible signed halving chain: `0`, then `|x|` when `x <= -2` and `-x` fits
/// (i.e. `x != MIN`), then `x - x/2`, `x - x/4`, ... toward `x` (truncating division by powers of
/// two), never yielding `x` itself and terminating cleanly at `MIN` and at one bit.
#[cfg(feature = "quickcheck")]
pub(crate) struct IntChain<V: IntCore> {
  value: V,
  /// Magnitude of the current halving step `|x / 2^k|` (truncating toward zero).
  step_mag: V::Magnitude,
  negative: bool,
  yield_zero: bool,
  yield_abs: Option<V>,
  bits: u32,
}

#[cfg(feature = "quickcheck")]
impl<V: IntCore + Copy> IntChain<V>
where
  V::Magnitude: UintCore,
{
  /// Returns the shrinking chain for `value` (`bits` bits). When `include_zero` is `false` (for
  /// non-zero signed integers), zero is omitted.
  pub(crate) fn new(value: V, bits: u32, include_zero: bool) -> Self {
    if bits == 0 || value.is_zero(Token::new()) {
      return Self {
        value,
        step_mag: V::Magnitude::zero(Token::new()),
        negative: false,
        yield_zero: false,
        yield_abs: None,
        bits,
      };
    }
    let negative = value.is_negative(Token::new());
    let abs_mag = value.unsigned_abs(Token::new());
    let step_mag = abs_mag.unbounded_shr_bits(1, bits, Token::new());
    // Matches `quickcheck`: emit `|x|` when `x / 2 < 0` (i.e. `negative && step_mag != 0`, which
    // means `x <= -2`) and `-x` fits (`x != MIN`).
    let yield_abs = if negative && !step_mag.is_zero(Token::new()) {
      value.checked_neg_bits(bits, Token::new())
    } else {
      None
    };
    Self {
      value,
      step_mag,
      negative,
      yield_zero: include_zero,
      yield_abs,
      bits,
    }
  }
}

#[cfg(feature = "quickcheck")]
impl<V: IntCore + Copy> Iterator for IntChain<V>
where
  V::Magnitude: UintCore,
{
  type Item = V;

  fn next(&mut self) -> Option<V> {
    if self.yield_zero {
      self.yield_zero = false;
      return Some(V::zero(Token::new()));
    }
    if let Some(pos) = self.yield_abs.take() {
      return Some(pos);
    }
    if self.step_mag.is_zero(Token::new()) {
      return None;
    }
    // For positive `x`: `x - step_mag`. For negative `x`: `x - (-step_mag) = x + step_mag`.
    // Both results stay strictly between `0` and `x`, so wrapping arithmetic never overflows.
    let candidate = if self.negative {
      self
        .value
        .add_unsigned_bits(&self.step_mag, self.bits, Token::new())
        .0
    } else {
      self
        .value
        .sub_unsigned_bits(&self.step_mag, self.bits, Token::new())
        .0
    };
    self.step_mag = self.step_mag.unbounded_shr_bits(1, self.bits, Token::new());
    Some(candidate)
  }
}

/// Rebuilds a copy of `value` in `V` without requiring `V: Copy`.
#[cfg(feature = "proptest")]
#[inline]
fn copy_uint<V: UintCore>(value: &V, bits: u32) -> V {
  V::from_words(|i| value.word(i, Token::new()), bits, Token::new())
}

/// Binary-search shrinking state for an unsigned inline value `V` (`lo <= curr <= hi`), matching
/// `proptest::num::u*::BinarySearch`.
#[cfg(feature = "proptest")]
pub(crate) struct UintSearch<V> {
  pub(crate) lo: V,
  pub(crate) curr: V,
  pub(crate) hi: V,
}

#[cfg(feature = "proptest")]
impl<V: UintCore> UintSearch<V> {
  /// Constructs a search from explicit `(lo, curr, hi)` endpoints (`lo <= curr <= hi`).
  pub(crate) fn from_parts(lo: V, curr: V, hi: V) -> Self {
    Self { lo, curr, hi }
  }

  /// Starts searching from `start` down to `0`.
  pub(crate) fn new(start: V, bits: u32) -> Self {
    let hi = copy_uint(&start, bits);
    Self {
      lo: V::zero(Token::new()),
      curr: start,
      hi,
    }
  }

  /// Starts searching from `start` down to `lo` (`lo <= start`).
  pub(crate) fn new_above(lo: V, start: V, bits: u32) -> Self {
    let hi = copy_uint(&start, bits);
    Self {
      lo,
      curr: start,
      hi,
    }
  }

  /// Starts searching from `start` down to `lo` (`lo <= start`) when `bits >= 1`, or `0` when
  /// `bits == 0`.
  pub(crate) fn new_with_min(start: V, bits: u32, nonzero: bool) -> Self {
    if nonzero && bits >= 1 {
      let one = uint_one::<V>(bits);
      let start = if start.is_zero(Token::new()) {
        copy_uint(&one, bits)
      } else {
        start
      };
      Self::new_above(one, start, bits)
    } else {
      Self::new(start, bits)
    }
  }

  fn reposition(&mut self, bits: u32) -> bool {
    let (interval, _) = self.hi.overflowing_sub_bits(&self.lo, bits, Token::new());
    let half = interval.unbounded_shr_bits(1, bits, Token::new());
    let (new_mid, _) = self.lo.overflowing_add_bits(&half, bits, Token::new());
    if new_mid.compare(&self.curr, Token::new()) == Ordering::Equal {
      false
    } else {
      self.curr = new_mid;
      true
    }
  }

  pub(crate) fn simplify(&mut self, bits: u32) -> bool {
    if self.hi.compare(&self.lo, Token::new()) != Ordering::Greater {
      return false;
    }
    self.hi = copy_uint(&self.curr, bits);
    self.reposition(bits)
  }

  pub(crate) fn complicate(&mut self, bits: u32) -> bool {
    if self.curr.compare(&self.hi, Token::new()) != Ordering::Less {
      return false;
    }
    // `curr < hi <= MAX`, so `curr + 1` never overflows; `bits >= 1` because `hi > curr`.
    let one = uint_one::<V>(bits);
    self.lo = self.curr.overflowing_add_bits(&one, bits, Token::new()).0;
    self.reposition(bits)
  }
}

/// Binary-search shrinking state for a signed inline value `V`, searching by unsigned magnitude
/// `UintSearch<V::Magnitude>` while keeping the sign of the starting value.
///
/// Working in `V::Magnitude` avoids every signed overflow at `MIN`, `MAX`, and 1-bit widths:
/// `|MIN| = 2^(bits - 1)` fits in `V::Magnitude`, and negating any `mag <= |start|` yields a
/// canonical `V` (`-2^(bits - 1) == MIN` modulo `2^bits`).
#[cfg(feature = "proptest")]
pub(crate) struct IntSearch<V: IntCore> {
  pub(crate) mag: UintSearch<V::Magnitude>,
  pub(crate) negative: bool,
}

#[cfg(feature = "proptest")]
impl<V: IntCore + Copy> IntSearch<V>
where
  V::Magnitude: UintCore,
{
  /// Constructs a signed magnitude search from explicit `(lo, curr, hi)` values where `lo`,
  /// `curr`, and `hi` share the sign of `hi` (or are zero) and `|lo| <= |curr| <= |hi|`.
  pub(crate) fn from_parts(lo: V, curr: V, hi: V) -> Self {
    Self {
      mag: UintSearch::from_parts(
        lo.unsigned_abs(Token::new()),
        curr.unsigned_abs(Token::new()),
        hi.unsigned_abs(Token::new()),
      ),
      negative: hi.is_negative(Token::new()),
    }
  }

  /// Starts searching from `start` toward `0`, keeping `start`'s sign.
  pub(crate) fn new(start: V, bits: u32) -> Self {
    Self {
      mag: UintSearch::new(start.unsigned_abs(Token::new()), bits),
      negative: start.is_negative(Token::new()),
    }
  }

  /// Starts searching from `start` toward `0`, or toward `1`/`-1` when `nonzero` is `true`
  /// (`bits >= 1`), keeping sign.
  pub(crate) fn new_with_min(start: V, bits: u32, nonzero: bool) -> Self {
    if nonzero && bits >= 1 {
      let start = if start.is_zero(Token::new()) {
        if bits == 1 {
          int_neg_one(1)
        } else {
          int_one(bits)
        }
      } else {
        start
      };
      let one = uint_one::<V::Magnitude>(bits);
      Self {
        mag: UintSearch::new_above(one, start.unsigned_abs(Token::new()), bits),
        negative: start.is_negative(Token::new()),
      }
    } else {
      Self::new(start, bits)
    }
  }

  pub(crate) fn lo(&self, bits: u32) -> V {
    int_from_magnitude(bits, &self.mag.lo, self.negative)
  }

  pub(crate) fn current(&self, bits: u32) -> V {
    int_from_magnitude(bits, &self.mag.curr, self.negative)
  }

  pub(crate) fn hi(&self, bits: u32) -> V {
    int_from_magnitude(bits, &self.mag.hi, self.negative)
  }

  pub(crate) fn simplify(&mut self, bits: u32) -> bool {
    self.mag.simplify(bits)
  }

  pub(crate) fn complicate(&mut self, bits: u32) -> bool {
    self.mag.complicate(bits)
  }
}

#[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
pub(crate) mod tests;
