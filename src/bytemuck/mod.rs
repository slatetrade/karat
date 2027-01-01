//! `bytemuck` (`1`, `no_std`): which values can be read from raw bytes and written to them.
//!
//! Every `unsafe impl` of a trait of `bytemuck` lives in this module. A wrong one lets safe code of
//! a user make a value that its type does not have, so each one goes through the points of the
//! `# Safety` section of its trait, in their order, without those on enums. They stand on four
//! facts:
//!
//! - **Layout.** Every type here but [`Scaled`] and [`DynamicDecimal`] is `#[repr(transparent)]`:
//!   it has the size, the alignment and the bytes of its one field that is no marker, and a marker
//!   is a `PhantomData`, of size 0 and alignment 1. A [`DynamicDecimal`] is `#[repr(C)]`: the
//!   coefficient, then the scale, an `i32`, then a marker. Over `i32`, `u32` and `[u32; N]` it has
//!   no padding, which `assert_unpadded` holds at compile time.
//! - **Storage.** The bounds [`InlineUintRepr`], [`InlineIntRepr`], [`InlineBytesRepr`],
//!   [`InlineStorage`] and [`FloatRepr`] hold for the integers and the arrays of limbs, and for no
//!   heap storage. The relation of the width does not keep those out: 256 bits fill a
//!   `Box<[u64; 4]>` too.
//! - **Width.** [`FillsRepr`] and [`FillsBytes`] hold where the width is all the bits of the
//!   storage, so that every bit pattern of the storage is a value.
//! - **Range.** `within_layout` takes every bit pattern of the storage of a [`Decimal`], its
//!   smallest value too, and returns `true` only for a coefficient that the digits of the type
//!   hold.
//!
//! # Left out
//!
//! - A width below the bits of its storage is not `Pod`: the byte `0x80` would be a `u7` of 128.
//!   Nor is it `NoUninit`, although all its bytes are initialized, or `CheckedBitPattern`:
//!   `bytemuck` implements both for every `Pod` type, and a second generic impl on the same type
//!   overlaps with that one. A format of a [`Float`] is a width too: `f80` leaves 48 bits of its
//!   `u128` unused.
//! - A [`Decimal`] never fills its storage, so it is not `Pod`. It has `NoUninit` and
//!   `CheckedBitPattern` instead: its bytes are written as they are, and read with a check of the
//!   range.
//! - [`NonZeroUint`] and [`NonZeroInt`] are not `Zeroable`. Their bytes are written as they are
//!   too, and read through `new`.
//! - The bytes of a [`Scaled`] are not written: it has padding, and the compiler orders its fields.
//! - Nor are those of a [`DynamicDecimal`] over any other storage. On most targets it has padding,
//!   before the scale over 8 and 16 bits, and behind it over 64 and more, or over limbs of 64 bits.
//!   It is `Zeroable` there, and has neither `NoUninit` nor `CheckedBitPattern`.
//! - A [`FixedBytes`] or a [`FixedHash`] over words of more than one byte has `Zeroable` alone. Its
//!   words are in the byte order of the target, so on a little-endian target its memory is not the
//!   sequence of bytes that it stands for, and a cast in either direction would give another one
//!   without an error. Over `u8` and `[u8; N]` the two are the same on every target.
//! - An atomic is not `Pod` and not `NoUninit`: both forbid a cell. Zero bytes are a value of it.
//! - A heap storage is a pointer, which bytes cannot make, and which frees what it points to.

use core::mem::{align_of, size_of};

use ::bytemuck::{
  AnyBitPattern, CheckedBitPattern, NoUninit, Pod, PodInOption, TransparentWrapper, Zeroable,
  ZeroableInOption,
};
use typenum::{NonZero, U0, U7, U8, U10, U16, U20, U32, U64, U80, U128, U160, U200, U256};

#[cfg(all(
  any(
    target_has_atomic = "8",
    target_has_atomic = "16",
    target_has_atomic = "32",
    target_has_atomic = "64"
  ),
  not(all(test, loom))
))]
use crate::{Atomic, AtomicValue};
#[cfg(all(
  feature = "portable-atomic",
  not(any(
    target_has_atomic = "8",
    target_has_atomic = "16",
    target_has_atomic = "32",
    target_has_atomic = "64"
  )),
  not(all(test, loom))
))]
portable_atomic::cfg_has_atomic_cas! {
  use crate::{Atomic, AtomicValue};
}
use crate::{
  BinaryFormat, Decimal, DynamicDecimal, FillsBytes, FillsRepr, FitsBits, FitsBytes, FixedBits,
  FixedBytes, FixedHash, Float, FloatLayout, FloatRepr, HalfEven, Ieee, InlineBytesRepr,
  InlineIntRepr, InlineStorage, InlineUintRepr, Int, Layout, NonZeroInt, NonZeroIntRepr,
  NonZeroUint, NonZeroUintRepr, Rounded, Saturating, Scaled, Uint, VariableScale, Wrapping,
  layout::Token,
};

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Uint<B, R>` is inhabited: zero is a value of every width.
// 2. All zero bytes are that value. `Uint<B, R>` is `#[repr(transparent)]` over `R`, which is
//    `Zeroable`, and an integer or an array of limbs of zero bytes is zero.
unsafe impl<B, R> Zeroable for Uint<B, R>
where
  B: FitsBits<R>,
  R: InlineUintRepr + Zeroable,
{
}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Uint<B, R>` is inhabited: zero is a value.
// 2. Every bit pattern is a value: every pattern is an `R`, which is `Pod`, and `B` fills `R`, so
//    no bit of the storage lies above the value.
// 3. No byte is padding or uninitialized: `#[repr(transparent)]` gives `Uint<B, R>` the size and
//    the bytes of `R`, which is `Pod`.
// 4. Both fields are `Pod`: `R`, and `PhantomData<B>`, since a `typenum` number is `'static`.
// 5. `Uint<B, R>` is `#[repr(transparent)]`.
// 6. It holds no pointer and no cell: `R` is `Pod`, and the marker holds nothing.
// 7. A shared reference to it only reads, as one to `R` does.
unsafe impl<B, R> Pod for Uint<B, R>
where
  B: FillsRepr<R>,
  R: InlineUintRepr + Pod,
{
}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Int<B, R>` is inhabited: zero is a value of every width.
// 2. All zero bytes are that value. `Int<B, R>` is `#[repr(transparent)]` over `R`, which is
//    `Zeroable`, and an integer or an array of limbs of zero bytes is zero.
unsafe impl<B, R> Zeroable for Int<B, R>
where
  B: FitsBits<R>,
  R: InlineIntRepr + Zeroable,
{
}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Int<B, R>` is inhabited: zero is a value.
// 2. Every bit pattern is a value: every pattern is an `R`, which is `Pod`, and `B` fills `R`, so
//    the sign bit is the top bit of the storage and no bit above it has to copy it.
// 3. No byte is padding or uninitialized: `#[repr(transparent)]` gives `Int<B, R>` the size and the
//    bytes of `R`, which is `Pod`.
// 4. Both fields are `Pod`: `R`, and `PhantomData<B>`, since a `typenum` number is `'static`.
// 5. `Int<B, R>` is `#[repr(transparent)]`.
// 6. It holds no pointer and no cell: `R` is `Pod`, and the marker holds nothing.
// 7. A shared reference to it only reads, as one to `R` does.
unsafe impl<B, R> Pod for Int<B, R>
where
  B: FillsRepr<R>,
  R: InlineIntRepr + Pod,
{
}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `FixedBits<B, R>` is inhabited: `ZERO` is a value of every width.
// 2. All zero bytes are that value. `FixedBits<B, R>` is `#[repr(transparent)]` over `Uint<B, R>`,
//    which is `Zeroable` under these bounds, and every `Uint<B, R>` is the bits of a value.
unsafe impl<B, R> Zeroable for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: InlineUintRepr + Zeroable,
{
}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `FixedBits<B, R>` is inhabited: `ZERO` is a value.
// 2. Every bit pattern is a value: every pattern is a `Uint<B, R>`, which is `Pod` under these
//    bounds, and `FixedBits` asks nothing more of it.
// 3. No byte is padding or uninitialized: `#[repr(transparent)]` gives `FixedBits<B, R>` the size
//    and the bytes of `Uint<B, R>`, which is `Pod`.
// 4. Its one field is that `Uint<B, R>`.
// 5. `FixedBits<B, R>` is `#[repr(transparent)]`.
// 6. It holds no pointer and no cell: its field is `Pod`.
// 7. A shared reference to it only reads, as one to its field does.
unsafe impl<B, R> Pod for FixedBits<B, R>
where
  B: FillsRepr<R>,
  R: InlineUintRepr + Pod,
{
}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `FixedBytes<B, R>` is inhabited: `ZERO` is a value of every width.
// 2. All zero bytes are that value. `FixedBytes<B, R>` is `#[repr(transparent)]` over `R`, which is
//    `Zeroable`, and words of zero bytes are zero.
unsafe impl<B, R> Zeroable for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: InlineBytesRepr + Zeroable,
{
}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `FixedBytes<B, u8>` is inhabited: `ZERO` is a value.
// 2. Every bit pattern is a value: every pattern is a `u8`, and `B` fills it, so no bit of the
//    storage lies above the byte of the value.
// 3. No byte is padding or uninitialized: `#[repr(transparent)]` gives `FixedBytes<B, u8>` the size
//    and the byte of a `u8`.
// 4. Both fields are `Pod`: `u8`, and `PhantomData<B>`, since a `typenum` number is `'static`.
// 5. `FixedBytes<B, u8>` is `#[repr(transparent)]`.
// 6. It holds no pointer and no cell: it is a `u8` and a marker, which holds nothing.
// 7. A shared reference to it only reads, as one to a `u8` does.
unsafe impl<B> Pod for FixedBytes<B, u8> where B: FillsBytes<u8> {}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `FixedBytes<B, [u8; N]>` is inhabited: `ZERO` is a value.
// 2. Every bit pattern is a value: every pattern is a `[u8; N]`, and `B` fills it, so no bit of the
//    storage lies above the bytes of the value.
// 3. No byte is padding or uninitialized: `#[repr(transparent)]` gives `FixedBytes<B, [u8; N]>` the
//    size and the bytes of a `[u8; N]`.
// 4. Both fields are `Pod`: `[u8; N]`, and `PhantomData<B>`, since a `typenum` number is `'static`.
// 5. `FixedBytes<B, [u8; N]>` is `#[repr(transparent)]`.
// 6. It holds no pointer and no cell: it is a `[u8; N]` and a marker, which holds nothing.
// 7. A shared reference to it only reads, as one to a `[u8; N]` does.
unsafe impl<B, const N: usize> Pod for FixedBytes<B, [u8; N]> where B: FillsBytes<[u8; N]> {}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `FixedHash<B, R>` is inhabited: `ZERO` is a value of every width.
// 2. All zero bytes are that value. `FixedHash<B, R>` is `#[repr(transparent)]` over
//    `FixedBytes<B, R>`, which is `Zeroable` under these bounds, and every `FixedBytes<B, R>` is
//    the bytes of a value.
unsafe impl<B, R> Zeroable for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: InlineBytesRepr + Zeroable,
{
}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `FixedHash<B, u8>` is inhabited: `ZERO` is a value.
// 2. Every bit pattern is a value: every pattern is a `FixedBytes<B, u8>`, which is `Pod` under
//    this bound, and `FixedHash` asks nothing more of it.
// 3. No byte is padding or uninitialized: `#[repr(transparent)]` gives `FixedHash<B, u8>` the size
//    and the byte of its field, which is `Pod`.
// 4. Its one field is that `FixedBytes<B, u8>`.
// 5. `FixedHash<B, u8>` is `#[repr(transparent)]`.
// 6. It holds no pointer and no cell: its field is `Pod`.
// 7. A shared reference to it only reads, as one to its field does.
unsafe impl<B> Pod for FixedHash<B, u8> where B: FillsBytes<u8> {}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `FixedHash<B, [u8; N]>` is inhabited: `ZERO` is a value.
// 2. Every bit pattern is a value: every pattern is a `FixedBytes<B, [u8; N]>`, which is `Pod`
//    under this bound, and `FixedHash` asks nothing more of it.
// 3. No byte is padding or uninitialized: `#[repr(transparent)]` gives `FixedHash<B, [u8; N]>` the
//    size and the bytes of its field, which is `Pod`.
// 4. Its one field is that `FixedBytes<B, [u8; N]>`.
// 5. `FixedHash<B, [u8; N]>` is `#[repr(transparent)]`.
// 6. It holds no pointer and no cell: its field is `Pod`.
// 7. A shared reference to it only reads, as one to its field does.
unsafe impl<B, const N: usize> Pod for FixedHash<B, [u8; N]> where B: FillsBytes<[u8; N]> {}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `NonZeroUint<B, R>` is inhabited: `B` is at least one bit, so one is a value.
// 2. No byte is padding or uninitialized. `#[repr(transparent)]`, of this type over `Uint<B, R>`
//    and of `Uint<B, R>` over `R`, gives it the size and the bytes of `R`, which is `NoUninit`.
// 3. Its one field, a `Uint<B, R>`, is an `R` and a marker, which are `NoUninit` both. `Uint` has
//    an impl of the trait only where it is `Pod`: an impl for the rest would overlap with that of
//    `bytemuck` for every `Pod` type.
// 4. `NonZeroUint<B, R>` is `#[repr(transparent)]`.
// 5. It holds no pointer and no cell: `R` is `NoUninit`, and the marker holds nothing.
// 6. A shared reference to it only reads, as one to `R` does.
unsafe impl<B, R> NoUninit for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer> + NonZero,
  R: NonZeroUintRepr + NoUninit,
{
}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `NonZeroInt<B, R>` is inhabited: `B` is at least one bit, so -1 is a value.
// 2. No byte is padding or uninitialized. `#[repr(transparent)]`, of this type over `Int<B, R>` and
//    of `Int<B, R>` over `R`, gives it the size and the bytes of `R`, which is `NoUninit`.
// 3. Its one field, an `Int<B, R>`, is an `R` and a marker, which are `NoUninit` both. `Int` has an
//    impl of the trait only where it is `Pod`: an impl for the rest would overlap with that of
//    `bytemuck` for every `Pod` type.
// 4. `NonZeroInt<B, R>` is `#[repr(transparent)]`.
// 5. It holds no pointer and no cell: `R` is `NoUninit`, and the marker holds nothing.
// 6. A shared reference to it only reads, as one to `R` does.
unsafe impl<B, R> NoUninit for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer> + NonZero,
  R: NonZeroIntRepr + NoUninit,
{
}

/// Implements the traits of an `Option` for the non-zero integers over the native storages, whose
/// niche, zero, is `None`. An array of limbs has no niche: the `Option` of a non-zero integer over
/// one has a tag beside the value, whose place and values the compiler chooses.
macro_rules! native_options {
  ($($uint:ident, $int:ident);+ $(;)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
    // SAFETY: The points of `Zeroable`, for `Option<Self>`:
    // 1. It is inhabited: `None` is a value.
    // 2. All zero bytes are `None`. `core::option` guarantees it for a native `NonZero`, and for a
    //    `#[repr(transparent)]` struct around a type that has the guarantee, which `Self` is around
    //    `Uint<B, NonZero>`, and that around `NonZero`.
    unsafe impl<B> ZeroableInOption for NonZeroUint<B, core::num::NonZero<$uint>> {}

    #[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
    // SAFETY: The points of `Pod`, for `Option<Self>`:
    // 1. It is inhabited: `None` is a value.
    // 2. Every bit pattern is a value: zero bytes are `None`, and every other pattern is a native
    //    `NonZero`, all of whose bits `B` fills, so it is `Some` of a value.
    // 3. No byte is padding or uninitialized: `core::option` guarantees that `Option<Self>` has the
    //    size of `Self`, that `Some` of a value has its bytes, and that the bytes of `None` are
    //    zero.
    // 4. It holds a `Self` and nothing else, and `Self` is a native `NonZero` and markers.
    // 5. The guarantee of `core::option` stands for the `repr`, as in the impl of `bytemuck` for
    //    the native `NonZero`.
    // 6. It holds no pointer and no cell: `Self` is an integer.
    // 7. A shared reference to it only reads.
    unsafe impl<B> PodInOption for NonZeroUint<B, core::num::NonZero<$uint>>
    where
      B: FillsRepr<$uint>,
    {
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
    // SAFETY: The points of `Zeroable`, for `Option<Self>`:
    // 1. It is inhabited: `None` is a value.
    // 2. All zero bytes are `None`. `core::option` guarantees it for a native `NonZero`, and for a
    //    `#[repr(transparent)]` struct around a type that has the guarantee, which `Self` is around
    //    `Int<B, NonZero>`, and that around `NonZero`.
    unsafe impl<B> ZeroableInOption for NonZeroInt<B, core::num::NonZero<$int>> {}

    #[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
    // SAFETY: The points of `Pod`, for `Option<Self>`:
    // 1. It is inhabited: `None` is a value.
    // 2. Every bit pattern is a value: zero bytes are `None`, and every other pattern is a native
    //    `NonZero`, all of whose bits `B` fills, so it is `Some` of a value.
    // 3. No byte is padding or uninitialized: `core::option` guarantees that `Option<Self>` has the
    //    size of `Self`, that `Some` of a value has its bytes, and that the bytes of `None` are
    //    zero.
    // 4. It holds a `Self` and nothing else, and `Self` is a native `NonZero` and markers.
    // 5. The guarantee of `core::option` stands for the `repr`, as in the impl of `bytemuck` for
    //    the native `NonZero`.
    // 6. It holds no pointer and no cell: `Self` is an integer.
    // 7. A shared reference to it only reads.
    unsafe impl<B> PodInOption for NonZeroInt<B, core::num::NonZero<$int>>
    where
      B: FillsRepr<$int>,
    {
    }
  )+};
}

native_options!(u8, i8; u16, i16; u32, i32; u64, i64; u128, i128);

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Decimal<I, F, R>` is inhabited: zero is a value at every number of digits.
// 2. All zero bytes are that value. `Decimal<I, F, R>` is `#[repr(transparent)]` over `R`, which is
//    `Zeroable`, and the coefficient of zero bytes is zero, which is in every range.
unsafe impl<I, F, R> Zeroable for Decimal<I, F, R>
where
  (I, F): Layout<R>,
  R: InlineStorage + Zeroable,
{
}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Decimal<I, F, R>` is inhabited: zero is a value.
// 2. No byte is padding or uninitialized: `#[repr(transparent)]` gives `Decimal<I, F, R>` the size
//    and the bytes of `R`, which is `NoUninit`.
// 3. Both fields are `NoUninit`: `R`, and `PhantomData<(I, F)>`, since `I` and `F` are `'static`.
// 4. `Decimal<I, F, R>` is `#[repr(transparent)]`.
// 5. It holds no pointer and no cell: `R` is `NoUninit`, and the marker holds nothing.
// 6. A shared reference to it only reads, as one to `R` does.
unsafe impl<I, F, R> NoUninit for Decimal<I, F, R>
where
  I: 'static,
  F: 'static,
  (I, F): Layout<R>,
  R: InlineStorage + NoUninit,
{
}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Decimal<I, F, R>` has the layout of its `Bits`, `R`, over which it is `#[repr(transparent)]`.
// 2. That representation is specified.
// 3. `is_valid_bit_pattern` returns `true` only for a coefficient in the range of the type, and
//    each of these is a value.
unsafe impl<I, F, R> CheckedBitPattern for Decimal<I, F, R>
where
  (I, F): Layout<R>,
  R: InlineStorage + AnyBitPattern,
{
  type Bits = R;

  /// Returns `true` if `bits` is a coefficient in the range of the type, as `from_repr` checks it.
  #[inline]
  fn is_valid_bit_pattern(bits: &R) -> bool {
    bits.within_layout::<(I, F), R>(Token::new())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `DynamicDecimal<D, R>` is inhabited: zero at the scale 0 is a value at every number of digits.
// 2. All zero bytes are that value. `DynamicDecimal<D, R>` is `#[repr(C)]` over `R`, an `i32` and a
//    marker. Of its storages, the integers in place alone are `Zeroable`, and one of zero bytes is
//    zero, which is in every range. A byte of padding holds nothing.
unsafe impl<D, R> Zeroable for DynamicDecimal<D, R>
where
  Self: VariableScale,
  R: Zeroable,
{
}

/// The memory of a [`DynamicDecimal`] over `i32`, `u32` or `[u32; N]` before its coefficient is
/// checked: `CheckedBitPattern::Bits` of `bytemuck`.
///
/// The functions of `bytemuck::checked` cast bytes to it, check it, and return the decimal, so a
/// program has no need to name it. It holds the coefficient and then the scale, as the decimal
/// does.
#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct DynamicDecimalBits<R> {
  coefficient: R,
  scale: i32,
}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `DynamicDecimalBits<R>` is inhabited, as `R` and `i32` are.
// 2. All zero bytes are a value of it: they are one of `R`, which is `Pod`, and of an `i32`.
unsafe impl<R> Zeroable for DynamicDecimalBits<R> where R: Pod {}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `DynamicDecimalBits<R>` is inhabited, as `R` and `i32` are.
// 2. Every bit pattern is a value: it is `#[repr(C)]` over an `R` and an `i32`, which are `Pod`,
//    and it asks nothing more of them.
// 3. Both fields are `AnyBitPattern`, as every `Pod` type is.
// 4. It holds no pointer and no cell: its fields are `Pod`.
// 5. A shared reference to it only reads, as one to its fields does.
unsafe impl<R> AnyBitPattern for DynamicDecimalBits<R> where R: Pod {}

/// Whether a [`DynamicDecimal`] over `R` is a coefficient and a scale without a byte of padding.
/// The digits are in its marker alone, so they do not matter here.
const fn is_unpadded<R>() -> bool {
  size_of::<DynamicDecimal<U0, R>>() == size_of::<R>() + size_of::<i32>()
}

/// Asserts it for the storages of `unpadded_decimals`, at every length that a run-time decimal has.
/// An `Int` and a `Uint` are `#[repr(transparent)]` over the array of limbs that stands for them.
macro_rules! assert_unpadded {
  ($($limbs:literal)+) => {
    const _: () = {
      assert!(is_unpadded::<i32>());
      assert!(is_unpadded::<u32>());
      $(assert!(is_unpadded::<[u32; $limbs]>());)+
    };
  };
}

assert_unpadded!(
  1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32
);

/// Implements the traits of a type that is written as it is and read with a check, for the run-time
/// decimals over the storages that leave no padding.
macro_rules! unpadded_decimals {
  ($([$($generic:tt)*] $repr:ty $(, $bits:ident: $fills:path)?);+ $(;)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
    // SAFETY:
    // 1. It is inhabited: zero at the scale 0 is a value.
    // 2. No byte is padding or uninitialized. The size of the storage is a multiple of that of an
    //    `i32`, and its alignment is that of a `u32` or an `i32`, so in this `#[repr(C)]` struct
    //    the scale follows the coefficient at once, and nothing follows the scale.
    //    `assert_unpadded` compares the sizes. Both fields are `Pod`, so no byte within them is
    //    uninitialized.
    // 3. Its fields are `NoUninit`: the storage, `i32`, and `PhantomData<D>`, since `D` is
    //    `'static`.
    // 4. It is `#[repr(C)]`.
    // 5. It holds no pointer and no cell: two of its fields are integers, and the marker holds
    //    nothing.
    // 6. A shared reference to it only reads, as one to its fields does.
    unsafe impl<D, $($generic)*> NoUninit for DynamicDecimal<D, $repr>
    where
      Self: VariableScale,
      D: 'static,
      $($bits: $fills,)?
    {
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
    // SAFETY:
    // 1. It has the layout of its `Bits`: both are `#[repr(C)]` over the storage and an `i32`, and
    //    the marker behind these has size 0 and alignment 1.
    // 2. That representation is specified.
    // 3. `is_valid_bit_pattern` returns `true` only for a coefficient in the range of the type, and
    //    each of these with any scale is a value.
    unsafe impl<D, $($generic)*> CheckedBitPattern for DynamicDecimal<D, $repr>
    where
      Self: VariableScale<Repr = $repr>,
      $($bits: $fills,)?
    {
      type Bits = DynamicDecimalBits<$repr>;

      /// Returns `true` if the coefficient of `bits` is in the range of the type, as `from_parts`
      /// checks it. Every scale is valid.
      #[inline]
      fn is_valid_bit_pattern(bits: &Self::Bits) -> bool {
        <Self as VariableScale>::from_parts(bits.coefficient, bits.scale).is_ok()
      }
    }
  )+};
}

unpadded_decimals!(
  [] i32;
  [] u32;
  [B, const N: usize] Int<B, [u32; N]>, B: FillsRepr<[u32; N]>;
  [B, const N: usize] Uint<B, [u32; N]>, B: FillsRepr<[u32; N]>;
);

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Float<E, M, C, R>` is inhabited: `+0` is a value of every format.
// 2. All zero bytes are that value. `Float<E, M, C, R>` is `#[repr(transparent)]` over `R`, which
//    is `Zeroable`, and the encoding without a bit set is `+0` in every format.
unsafe impl<E, M, C, R> Zeroable for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr + Zeroable,
{
}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Float<E, M, C, R>` is inhabited: `+0` is a value.
// 2. Every bit pattern is a value: every pattern is an `R`, which is `Pod`, and the format fills
//    `R`, so no bit of the storage lies above the encoding, and every encoding is a value, NaNs and
//    the unsupported encodings of `X87` among them, as `from_bits` takes it.
// 3. No byte is padding or uninitialized: `#[repr(transparent)]` gives `Float<E, M, C, R>` the size
//    and the bytes of `R`, which is `Pod`.
// 4. Both fields are `Pod`: `R`, and `PhantomData<(E, M, C)>`, since `E`, `M` and `C` are
//    `'static`.
// 5. `Float<E, M, C, R>` is `#[repr(transparent)]`.
// 6. It holds no pointer and no cell: `R` is `Pod`, and the marker holds nothing.
// 7. A shared reference to it only reads, as one to `R` does.
unsafe impl<E, M, C, R> Pod for Float<E, M, C, R>
where
  E: 'static,
  M: 'static,
  C: 'static,
  (E, M, C): FloatLayout<R>,
  <(E, M, C) as BinaryFormat>::Bits: FillsRepr<R>,
  R: FloatRepr + Pod,
{
}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Scaled<D>` is inhabited: `D` is, and every `u16` is a scale.
// 2. All zero bytes are a value: wherever its two fields lie, their bytes are zero, which is a `D`,
//    because `D` is `Zeroable`, and the scale 0. `Scaled` asks nothing of the pair, and the bytes
//    of the padding can be anything.
unsafe impl<D> Zeroable for Scaled<D> where D: Zeroable {}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Rounded<D, P>` is inhabited: `D` is, and `Rounded::new` takes every `D`.
// 2. All zero bytes are a value: `Rounded<D, P>` is `#[repr(transparent)]` over `D`, which is
//    `Zeroable`.
unsafe impl<D, P> Zeroable for Rounded<D, P> where D: Zeroable {}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Rounded<D, P>` is inhabited: `D` is, and `Rounded::new` takes every `D`.
// 2. No byte is padding or uninitialized: `#[repr(transparent)]` gives `Rounded<D, P>` the size and
//    the bytes of `D`, which is `NoUninit`.
// 3. Both fields are `NoUninit`: `D`, and `PhantomData<fn() -> P>`, since `P` is `'static`.
// 4. `Rounded<D, P>` is `#[repr(transparent)]`.
// 5. It holds no pointer and no cell: `D` is `NoUninit`, and the marker holds nothing.
// 6. A shared reference to it only reads, as one to `D` does.
unsafe impl<D, P> NoUninit for Rounded<D, P>
where
  D: NoUninit,
  P: 'static,
{
}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Rounded<D, P>` has the layout of its `Bits`, `D::Bits`: it is `#[repr(transparent)]` over
//    `D`, and the impl of `D` promises that `D` has the layout of `D::Bits`.
// 2. That representation is specified, and by the same promise so is that of `D`.
// 3. `is_valid_bit_pattern` returns `true` only where that of `D` does, so for the bits of a `D`,
//    and every `D` is a `Rounded<D, P>`: `Rounded::new` takes them all.
unsafe impl<D, P> CheckedBitPattern for Rounded<D, P>
where
  D: CheckedBitPattern,
{
  type Bits = D::Bits;

  /// Returns `true` if `bits` is a value of the type inside, as the check of that type says.
  #[inline]
  fn is_valid_bit_pattern(bits: &D::Bits) -> bool {
    D::is_valid_bit_pattern(bits)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Wrapping<T>` is inhabited: `T` is, and its field is public.
// 2. All zero bytes are a value: `Wrapping<T>` is `#[repr(transparent)]` over `T`, which is
//    `Zeroable`.
unsafe impl<T> Zeroable for Wrapping<T> where T: Zeroable {}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Wrapping<T>` is inhabited: `T` is, and its field is public.
// 2. Every bit pattern is a value: every pattern is a `T`, which is `Pod`, and `Wrapping` asks
//    nothing more of it.
// 3. No byte is padding or uninitialized: `#[repr(transparent)]` gives `Wrapping<T>` the size and
//    the bytes of `T`, which is `Pod`.
// 4. Its one field is that `T`.
// 5. `Wrapping<T>` is `#[repr(transparent)]`.
// 6. It holds no pointer and no cell: its field is `Pod`.
// 7. A shared reference to it only reads, as one to its field does.
unsafe impl<T> Pod for Wrapping<T> where T: Pod {}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Saturating<T>` is inhabited: `T` is, and its field is public.
// 2. All zero bytes are a value: `Saturating<T>` is `#[repr(transparent)]` over `T`, which is
//    `Zeroable`.
unsafe impl<T> Zeroable for Saturating<T> where T: Zeroable {}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Saturating<T>` is inhabited: `T` is, and its field is public.
// 2. Every bit pattern is a value: every pattern is a `T`, which is `Pod`, and `Saturating` asks
//    nothing more of it.
// 3. No byte is padding or uninitialized: `#[repr(transparent)]` gives `Saturating<T>` the size and
//    the bytes of `T`, which is `Pod`.
// 4. Its one field is that `T`.
// 5. `Saturating<T>` is `#[repr(transparent)]`.
// 6. It holds no pointer and no cell: its field is `Pod`.
// 7. A shared reference to it only reads, as one to its field does.
unsafe impl<T> Pod for Saturating<T> where T: Pod {}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Wrapping<T>` is `#[repr(transparent)]` over its one field, a `T`.
// 2. It has no other field.
// 3. It has the alignment of `T`.
// 4. No function of the trait is overridden.
// Every `T` is a `Wrapping<T>`: the field is public.
unsafe impl<T> TransparentWrapper<T> for Wrapping<T> {}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Saturating<T>` is `#[repr(transparent)]` over its one field, a `T`.
// 2. It has no other field.
// 3. It has the alignment of `T`.
// 4. No function of the trait is overridden.
// Every `T` is a `Saturating<T>`: the field is public.
unsafe impl<T> TransparentWrapper<T> for Saturating<T> {}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `FixedBits<B, R>` is `#[repr(transparent)]` over its one field, a `Uint<B, R>`.
// 2. It has no other field.
// 3. It has the alignment of `Uint<B, R>`.
// 4. No function of the trait is overridden.
// Every `Uint<B, R>` is a `FixedBits<B, R>`: `FixedBits::from_uint` takes them all.
unsafe impl<B, R> TransparentWrapper<Uint<B, R>> for FixedBits<B, R> {}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `FixedHash<B, R>` is `#[repr(transparent)]` over its one field, a `FixedBytes<B, R>`.
// 2. It has no other field.
// 3. It has the alignment of `FixedBytes<B, R>`.
// 4. No function of the trait is overridden.
// Every `FixedBytes<B, R>` is a `FixedHash<B, R>`: `FixedHash::from_fixed_bytes` takes them all.
unsafe impl<B, R> TransparentWrapper<FixedBytes<B, R>> for FixedHash<B, R> {}

#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Rounded<D, P>` is `#[repr(transparent)]` over its field that is no marker, a `D`.
// 2. Its other field is a `PhantomData`.
// 3. It has the alignment of `D`.
// 4. No function of the trait is overridden.
// Every `D` is a `Rounded<D, P>` for every policy `P`: `Rounded::new` takes them all.
unsafe impl<D, P> TransparentWrapper<D> for Rounded<D, P> {}

#[cfg(all(
  any(
    target_has_atomic = "8",
    target_has_atomic = "16",
    target_has_atomic = "32",
    target_has_atomic = "64"
  ),
  not(all(test, loom))
))]
#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
// SAFETY:
// 1. `Atomic<T>` is inhabited: `T` is, and `new` takes every `T`.
// 2. All zero bytes are a value. `Atomic<T>` is `#[repr(transparent)]` over its cell, which has the
//    size and the bit validity of the storage of `T` and holds it as `T` does, and zero bytes are a
//    `T`, because `T` is `Zeroable`. A cell of loom is a handle and not the storage, so a test
//    build under loom has no such impl.
unsafe impl<T> Zeroable for Atomic<T> where T: AtomicValue + Zeroable {}

#[cfg(all(
  feature = "portable-atomic",
  not(any(
    target_has_atomic = "8",
    target_has_atomic = "16",
    target_has_atomic = "32",
    target_has_atomic = "64"
  )),
  not(all(test, loom))
))]
portable_atomic::cfg_has_atomic_cas! {
  #[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
  // SAFETY:
  // 1. `Atomic<T>` is inhabited: `T` is, and `new` takes every `T`.
  // 2. All zero bytes are a value. `Atomic<T>` is `#[repr(transparent)]` over its cell, which has
  //    the size and the bit validity of the storage of `T` and holds it as `T` does, and zero
  //    bytes are a `T`, because `T` is `Zeroable`. A cell of loom is a handle and not the
  //    storage, so a test build under loom has no such impl.
  unsafe impl<T> Zeroable for Atomic<T> where T: AtomicValue + Zeroable {}
}

/// Asserts that `T` has the size and the alignment of its storage `R`.
const fn has_the_layout_of<T, R>() {
  assert!(size_of::<T>() == size_of::<R>());
  assert!(align_of::<T>() == align_of::<R>());
}

/// Asserts that a width that fills the storage `R` of an integer is all the bits of `R`.
const fn fills_repr<B: FillsRepr<R>, R>() {
  assert!(B::USIZE == 8 * size_of::<R>());
}

/// Asserts that a width that fills the storage `R` of a byte sequence is all the bits of `R`.
const fn fills_bytes<B: FillsBytes<R>, R>() {
  assert!(B::USIZE == 8 * size_of::<R>());
}

// What the impls stand on, for each type and each kind of storage.
const _: () = {
  has_the_layout_of::<Uint<U0, [u64; 0]>, [u64; 0]>();
  has_the_layout_of::<Uint<U7, u8>, u8>();
  has_the_layout_of::<Uint<U200, [u64; 4]>, [u64; 4]>();
  has_the_layout_of::<Int<U128, i128>, i128>();
  has_the_layout_of::<Int<U256, [u128; 2]>, [u128; 2]>();
  has_the_layout_of::<NonZeroUint<U7, core::num::NonZero<u8>>, u8>();
  has_the_layout_of::<NonZeroInt<U256, [u64; 4]>, [u64; 4]>();
  has_the_layout_of::<Option<NonZeroUint<U7, core::num::NonZero<u8>>>, u8>();
  has_the_layout_of::<Option<NonZeroInt<U128, core::num::NonZero<i128>>>, i128>();
  has_the_layout_of::<FixedBits<U256, [u64; 4]>, [u64; 4]>();
  has_the_layout_of::<FixedBytes<U160, [u8; 20]>, [u8; 20]>();
  has_the_layout_of::<FixedHash<U256, [u64; 4]>, [u64; 4]>();
  has_the_layout_of::<Decimal<U10, U8, i64>, i64>();
  has_the_layout_of::<Decimal<U20, U20, Int<U256, [u64; 4]>>, [u64; 4]>();
  has_the_layout_of::<Float<U8, U7, Ieee, u16>, u16>();
  has_the_layout_of::<Float<U8, U7, Ieee, [u8; 2]>, [u8; 2]>();
  has_the_layout_of::<Rounded<Decimal<U10, U8, i64>, HalfEven>, i64>();
  has_the_layout_of::<Wrapping<Uint<U256, [u64; 4]>>, [u64; 4]>();
  has_the_layout_of::<Saturating<Int<U7, i8>>, i8>();

  fills_repr::<U8, u8>();
  fills_repr::<U16, u16>();
  fills_repr::<U32, u32>();
  fills_repr::<U64, u64>();
  fills_repr::<U128, u128>();
  fills_repr::<U8, i8>();
  fills_repr::<U16, i16>();
  fills_repr::<U32, i32>();
  fills_repr::<U64, i64>();
  fills_repr::<U128, i128>();
  fills_repr::<U0, [u64; 0]>();
  fills_repr::<U80, [u8; 10]>();
  fills_repr::<U80, [u16; 5]>();
  fills_repr::<U256, [u8; 32]>();
  fills_repr::<U256, [u16; 16]>();
  fills_repr::<U256, [u32; 8]>();
  fills_repr::<U256, [u64; 4]>();
  fills_repr::<U256, [u128; 2]>();

  fills_bytes::<U8, u8>();
  fills_bytes::<U0, [u8; 0]>();
  fills_bytes::<U160, [u8; 20]>();
};
