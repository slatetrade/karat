//! The heap storages of [`Uint`](crate::Uint) and [`Int`](crate::Int) and of their non-zero
//! integers: an array of limbs `[L; N]` in a `Box` or an `Rc`, and on a target with atomic
//! pointers in an `Arc`, with the `std` or the `alloc` feature; and on such a target in a
//! `triomphe::Arc`, with the `triomphe` feature.
//!
//! A heap row borrows its operands. The builder stages small boxed results inline and lends
//! larger results in their allocation. A row that already has an inline result lends it to
//! `from_inline`. A `Box` updates its own allocation. Shared pointers replace the pointer
//! and leave other owners alone.

#[cfg(any(feature = "std", feature = "alloc"))]
use core::borrow::BorrowMut;
use core::{borrow::Borrow, cmp::Ordering, fmt, hash::Hasher, num::ParseIntError};
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc, vec, vec::Vec};

use super::{
  BitsFill, BitsOf, InlineIntRepr, InlineUintRepr, IntCore, IntRepr, NonZeroIntRepr, NonZeroRepr,
  NonZeroUintRepr, ReprLimb, UintCore, UintRepr, View,
};
#[cfg(any(feature = "std", feature = "alloc"))]
use super::{IntReprMut, MutableRepr, UintReprMut};
use crate::{
  FromFloatError, Int, RoundingMode, Uint,
  int::{
    AssignMode, DivError, DivFlags, DivKind, DivMode, DivPlan, PowerDecision, ProductDecision,
    float::{FloatFormat, FloatParts, Leading, Rounded},
  },
  layout::{Token, Work},
};
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;

/// A limb type of an array storage, `u8`, `u16`, `u32`, `u64` or `u128`, whose zero builds the zero
/// of a heap storage in its allocation.
#[diagnostic::on_unimplemented(
  message = "`{Self}` is not a limb type of an array storage",
  label = "not a limb type",
  note = "the limb types are `u8`, `u16`, `u32`, `u64` and `u128`"
)]
pub trait ArrayLimb: Copy {
  /// Zero.
  const ZERO: Self;
  /// The limb with every bit set.
  const ONES: Self;
  /// Zeroes `slice` with writes that the compiler keeps even when nothing reads them.
  #[cfg(feature = "zeroize")]
  fn zeroize_slice(slice: &mut [Self]);
  /// Adds `rhs` into `acc` in place at `bits` bits under `mode`.
  #[track_caller]
  fn sum_assign_step<const N: usize, const SIGNED: bool>(
    acc: &mut [Self; N],
    rhs: &[Self; N],
    bits: u32,
    mode: AssignMode,
  );
  /// Multiplies owned items into `acc` in place under `mode`, keeping at most one work block.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[track_caller]
  fn product_fold_owned_at<const N: usize, const SIGNED: bool, Item, I>(
    acc: &mut [Self; N],
    iter: I,
    bits: u32,
    mode: AssignMode,
    place: Work,
  ) where
    Item: Borrow<[Self; N]>,
    I: Iterator<Item = Item>;
  /// Multiplies items from `iter` under `mode`, sharing one accumulator and at most one work block
  /// and building the result once at the end.
  #[track_caller]
  fn product_fold_at_with<const N: usize, const SIGNED: bool, Item, I, P>(
    iter: I,
    bits: u32,
    mode: AssignMode,
    place: Work,
    one: impl FnOnce() -> P,
    alloc_zero: fn() -> P,
    payload_mut: fn(&mut P) -> &mut [Self; N],
  ) -> P
  where
    Item: Borrow<[Self; N]>,
    I: Iterator<Item = Item>;
  /// Allocates a fitting `lhs + rhs` (or `lhs - rhs` when `SUB`) directly into a `Box`.
  #[cfg(any(feature = "std", feature = "alloc"))]
  fn boxed_add_sub_fit<const N: usize, const SUB: bool>(
    lhs: &[Self; N],
    rhs: &[Self; N],
  ) -> Box<[Self; N]>;
  /// Allocates a fitting `-value` directly into a `Box`.
  #[cfg(any(feature = "std", feature = "alloc"))]
  fn boxed_neg_fit<const N: usize>(value: &[Self; N]) -> Box<[Self; N]>;
  /// Returns `true` if `limbs` fits in `bits` bits, in two's complement if `signed`.
  fn limbs_fit_bits(limbs: &[Self], bits: u32, signed: bool) -> bool;
  /// Returns `true` if `limbs` is negative in two's complement when `signed`.
  fn limbs_is_negative(limbs: &[Self], signed: bool) -> bool;
  /// Writes `limbs` into `out`, extended by `fill`, overwriting every limb.
  fn read_limbs_into<const N: usize>(out: &mut [Self; N], limbs: &[Self], fill: Self);
  /// Writes the low `bits` bits of `word` into `out`, zero- or sign-extended, overwriting every limb.
  fn from_words_into<const N: usize>(
    out: &mut [Self; N],
    word: impl Fn(usize) -> u64,
    bits: u32,
    signed: bool,
  );
  /// Writes the low `bits` bits of `word` (whose words from `count` up are zero if `!fill_ones`
  /// or `u64::MAX` if `fill_ones`) into `out`, zero- or sign-extended, overwriting every limb.
  fn from_words_filled_into<const N: usize>(
    out: &mut [Self; N],
    word: impl Fn(usize) -> u64,
    count: usize,
    fill_ones: bool,
    bits: u32,
    signed: bool,
  );
  /// Negates `out` in place in two's complement.
  fn negate_in_place<const N: usize>(out: &mut [Self; N]);
  /// Copies a magnitude region into zeroed `out`, negates if `negative`, and extends to `bits`.
  fn finish_region_into<const N: usize, const SIGNED: bool>(
    out: &mut [Self; N],
    src: &[Self],
    negative: bool,
    bits: u32,
  );
  /// Decides a product by operand bit lengths before any result allocation.
  fn decide_product<const N: usize, const SIGNED: bool>(
    lhs: &[Self; N],
    rhs: &[Self; N],
    bits: u32,
  ) -> ProductDecision;
  /// Computes an open product inside working space and lends the region to `publish`.
  #[track_caller]
  fn open_product_at_with<const N: usize, const SIGNED: bool, R>(
    lhs: &[Self; N],
    rhs: &[Self; N],
    bits: u32,
    checked: bool,
    place: Work,
    publish: impl FnOnce(&[Self], bool, bool) -> R,
  ) -> Option<R>;
  /// Decides a power by operand bit lengths before any result allocation.
  fn decide_power<const N: usize, const SIGNED: bool>(
    base: &[Self; N],
    exp: u32,
    bits: u32,
  ) -> PowerDecision;
  /// Computes an open power inside working space and lends the finalized limbs to `publish`.
  #[track_caller]
  fn open_power_at_with<const N: usize, const SIGNED: bool, R>(
    base: &[Self; N],
    exp: u32,
    bits: u32,
    checked: bool,
    place: Work,
    publish: impl FnOnce(&[Self]) -> R,
  ) -> Option<R>;
  /// Computes an exact quotient for `DivKind::{Word, Estimate, Long}` inside working space.
  fn exact_division_at_with<const N: usize, const SIGNED: bool, R>(
    lhs: &[Self; N],
    rhs: &[Self; N],
    plan: DivPlan,
    place: Work,
    publish: impl FnOnce(&[Self], Self, bool) -> R,
  ) -> Option<R>;
  /// Computes a pending same-sign next multiple inside working space.
  #[allow(
    clippy::too_many_arguments,
    reason = "unboxed result-builder callbacks avoid allocating on failure"
  )]
  #[track_caller]
  fn multiple_at_with<const N: usize, const SIGNED: bool, R>(
    lhs: &[Self; N],
    rhs: &[Self; N],
    plan: DivPlan,
    bits: u32,
    checked: bool,
    place: Work,
    copy_lhs: impl FnOnce() -> R,
    add_limb: impl FnOnce(Self) -> R,
    publish: impl FnOnce(&[Self], bool, bool) -> R,
  ) -> Option<R>;
  /// Writes `|lhs| + delta` with `lhs`'s sign into zeroed `out`, extended to `bits`.
  fn write_mag_add_limb<const N: usize, const SIGNED: bool>(
    out: &mut [Self; N],
    lhs: &[Self; N],
    plan: DivPlan,
    delta: Self,
    bits: u32,
  );
  /// Least common multiple of `|lhs|` and `|rhs|` checked against `bits` bits inside working space.
  fn checked_lcm_at_with<const N: usize, const SIGNED: bool, R>(
    lhs: &[Self; N],
    rhs: &[Self; N],
    bits: u32,
    place: Work,
    zero: impl FnOnce() -> R,
    from_words: impl FnOnce([u64; 4]) -> R,
    publish: impl FnOnce(&[Self], usize) -> R,
  ) -> Option<R>;
  /// Multiplicative inverse of `value` modulo `|modulus|` inside working space.
  fn inv_mod_at_with<const N: usize, const SIGNED: bool, R>(
    value: &[Self; N],
    modulus: &[Self; N],
    place: Work,
    zero: impl FnOnce() -> R,
    from_u128_cb: impl FnOnce(u128) -> R,
    publish: impl FnOnce(&[Self]) -> R,
  ) -> Option<Option<R>>;
  /// Writes `|modulus| - 1` for a signed modulus into zeroed `out`.
  fn signed_mag_minus_one_into<const N: usize>(out: &mut [Self; N], modulus: &[Self; N]);
  /// Signed modular power for a negative exponent inside working space.
  #[allow(
    clippy::too_many_arguments,
    reason = "unboxed result-builder callbacks avoid allocating on failure"
  )]
  fn signed_pow_mod_neg_at_with<const N: usize, R>(
    base: &[Self; N],
    exp: &[Self; N],
    modulus: &[Self; N],
    place: Work,
    zero: impl FnOnce() -> R,
    one: impl FnOnce() -> R,
    minus_one: impl FnOnce() -> R,
    from_u128_cb: impl FnOnce(u128) -> R,
    publish: impl FnOnce(&[Self]) -> R,
  ) -> Option<Option<R>>;
  /// Writes a `u128` into zeroed `out`.
  fn write_u128_into<const N: usize>(out: &mut [Self; N], value: u128);
  /// Writes four 64-bit words into zeroed `out`.
  fn write_words4_into<const N: usize>(out: &mut [Self; N], words: [u64; 4]);
  /// Parses text in `radix` directly into a freshly allocated owner on success.
  fn from_str_radix_at_with<const N: usize, const SIGNED: bool, P>(
    bytes: &[u8],
    radix: u32,
    bits: u32,
    nonzero: bool,
    place: Work,
    alloc_zero: fn() -> P,
    payload_mut: fn(&mut P) -> &mut [Self; N],
  ) -> Result<P, ParseIntError>;
  /// Parses raw digits in `radix` directly into a freshly allocated owner on success.
  fn checked_read_digits_at_with<const N: usize, P>(
    digits: &[u8],
    be: bool,
    radix: u32,
    bits: u32,
    place: Work,
    alloc_zero: fn() -> P,
    payload_mut: fn(&mut P) -> &mut [Self; N],
  ) -> Option<P>;
  /// Parses a one-shot base iterator directly into a freshly allocated owner on success.
  fn read_base_at_with<const N: usize, I: Iterator<Item = u64>, P>(
    digits: I,
    base: u64,
    be: bool,
    bits: u32,
    place: Work,
    alloc_zero: fn() -> P,
    payload_mut: fn(&mut P) -> &mut [Self; N],
  ) -> Option<P>;
  /// Parses separated `ruint` digits directly into a freshly allocated owner on success.
  fn read_ruint_at_with<const N: usize, P>(
    digits: &[u8],
    radix: u32,
    bits: u32,
    nonzero: bool,
    place: Work,
    alloc_zero: fn() -> P,
    payload_mut: fn(&mut P) -> &mut [Self; N],
  ) -> Result<P, ParseIntError>;
  /// Parses unseparated hex digits directly into a freshly allocated owner on success.
  fn read_hex_digits_at_with<const N: usize, P>(
    digits: &[u8],
    bits: u32,
    alloc_zero: fn() -> P,
    payload_mut: fn(&mut P) -> &mut [Self; N],
  ) -> Result<P, ParseIntError>;
  /// Parses negative hex digits directly into a freshly allocated owner on success.
  #[cfg(feature = "async-graphql")]
  fn negative_hex_at_with<const N: usize, P>(
    digits: &[u8],
    bits: u32,
    nonzero: bool,
    alloc_zero: fn() -> P,
    payload_mut: fn(&mut P) -> &mut [Self; N],
  ) -> Result<P, ParseIntError>;
}

/// An array of limbs, `[u8; N]` to `[u128; N]`, the inline storage of a heap storage. The
/// supertraits are what the rows of a heap storage call: the storage traits of the array, whose
/// associated storages are the array itself, as those of the pointer are the pointer.
// The zero of the limb comes from `ArrayLimb`, not from a supertrait `ReprLimb` of this trait,
// under which `<[L; N] as ReprLimb>::Limb` would no longer normalize to `L` in code bounded by
// `[L; N]: ArrayRepr`.
#[diagnostic::on_unimplemented(
  message = "`{Self}` is not an array of limbs",
  note = "a heap storage holds an array `[u8; N]` to `[u128; N]`"
)]
pub trait ArrayRepr:
  Destinations
  + InlineUintRepr
  + InlineIntRepr
  + UintRepr<Signed = Self, NonZero = Self>
  + IntRepr<Unsigned = Self, NonZero = Self>
  + UintCore<Inline = Self, Complement = Self, NonZeroStorage = Self, DigitState = Self>
  + IntCore<Inline = Self, Magnitude = Self, NonZeroStorage = Self>
{
}

/// Array destinations shared by both signs. The storage supplies the signedness and
/// the concrete limb layer supplies the same overwrite kernels as the const methods.
macro_rules! destinations {
  ([$($limb:ident => $layer:ident),+] $rows:tt) => {
    /// Overwrite kernels for the physical arrays of heap integers.
    pub trait Destinations: Sized {
      destinations!(@declare $rows);
    }

    $(
      impl<const N: usize> Destinations for [$limb; N] {
        destinations!(@implement $layer N $rows);
      }
    )+
  };
  (@declare {
    $($([$mode:ident])? fn $name:ident $(<$(const $flag:ident: bool),+>)?
      ($($arg:ident: $ty:ty),*) $(-> $ret:ty)?;)*
  }) => {
    $(
      #[doc = concat!("Array entry for `", stringify!($name), "` in the unsigned limb layer.")]
      fn $name $(<$(const $flag: bool),+>)? ($($arg: $ty),*) $(-> $ret)?;
    )*
  };
  (@implement $layer:ident $n:ident {
    $($([$mode:ident])? fn $name:ident $(<$(const $flag:ident: bool),+>)?
      ($($arg:ident: $ty:ty),*) $(-> $ret:ty)?;)*
  }) => {
    $(
      destinations!(
        @impl_fn $layer $n [$($mode)?] $name $(<$(const $flag: bool),+>)? ($($arg: $ty),*) $(-> $ret)?
      );
    )*
  };
  (@impl_fn $layer:ident $n:ident [] $name:ident $(<$(const $flag:ident: bool),+>)? ($($arg:ident: $ty:ty),*) $(-> $ret:ty)?) => {
    #[inline]
    fn $name $(<$(const $flag: bool),+>)? ($($arg: $ty),*) $(-> $ret)? {
      crate::int::unsigned::$layer::$name::<$n $(, $($flag),+)?>($($arg),*)
    }
  };
  (@impl_fn $layer:ident $n:ident [always] $name:ident $(<$(const $flag:ident: bool),+>)? ($($arg:ident: $ty:ty),*) $(-> $ret:ty)?) => {
    #[inline(always)]
    fn $name $(<$(const $flag: bool),+>)? ($($arg: $ty),*) $(-> $ret)? {
      crate::int::unsigned::$layer::$name::<$n $(, $($flag),+)?>($($arg),*)
    }
  };
  (@impl_fn $layer:ident $n:ident [signed] $name:ident $(<$(const $flag:ident: bool),+>)? ($($arg:ident: $ty:ty),*) $(-> $ret:ty)?) => {
    #[inline]
    fn $name $(<$(const $flag: bool),+>)? ($($arg: $ty),*) $(-> $ret)? {
      crate::int::signed::$layer::$name::<$n $(, $($flag),+)?>($($arg),*)
    }
  };
}

destinations!([u8 => b8, u16 => b16, u32 => b32, u64 => b64, u128 => b128] {
  fn bound_into(out: &mut Self, bits: u32, signed: bool, max: bool);
  fn set_bit_assign(out: &mut Self, index: u32, set: bool, bits: u32, signed: bool);
  fn extend_assign(out: &mut Self, bits: u32, signed: bool);
  fn extract_into(out: &mut Self, source: u128, start: u32, bits: u32, signed: bool);
  fn and_into(out: &mut Self, lhs: &Self, rhs: &Self);
  fn or_into(out: &mut Self, lhs: &Self, rhs: &Self);
  fn xor_into(out: &mut Self, lhs: &Self, rhs: &Self);
  fn not_into(out: &mut Self, value: &Self, bits: u32, signed: bool);
  fn reverse_into<const BYTES: bool>(out: &mut Self, value: &Self, bits: u32, signed: bool);
  fn rotate_into<const LEFT: bool>(out: &mut Self, value: &Self, n: u32, bits: u32, signed: bool);
  fn shift_into<const LEFT: bool>(out: &mut Self, value: &Self, n: u32, bits: u32, signed: bool);
  fn shift_is_exact<const LEFT: bool>(value: &Self, rhs: u32, bits: u32, signed: bool) -> bool;
  fn wrapping_shift_into<const LEFT: bool>(
    out: &mut Self, value: &Self, n: u32, bits: u32, signed: bool
  ) -> bool;
  fn add_sub_bits_into<const SUB: bool, const SIGNED: bool>(
    out: &mut Self, lhs: Option<&Self>, rhs: &Self, carry: bool, bits: u32
  ) -> bool;
  fn add_sub_fits<const SUB: bool, const SIGNED: bool>(
    lhs: &Self, rhs: &Self, bits: u32
  ) -> bool;
  fn neg_fits<const SIGNED: bool>(value: &Self, bits: u32) -> bool;
  fn add_sub_fit_into<const SUB: bool>(out: &mut Self, lhs: &Self, rhs: &Self);
  fn neg_fit_into(out: &mut Self, value: &Self);
  fn saturating_into<const SUB: bool, const SIGNED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, bits: u32
  );
  fn mixed_into<const SUB: bool, const SIGNED: bool>(
    out: Option<&mut Self>, lhs: &Self, rhs: &Self, bits: u32
  ) -> Ordering;
  fn signed_diff_into(out: Option<&mut Self>, lhs: &Self, rhs: &Self, bits: u32) -> bool;
  fn midpoint_into(out: &mut Self, lhs: &Self, rhs: &Self, signed: bool);
  fn abs_diff_into(out: &mut Self, lhs: &Self, rhs: &Self, signed: bool);
  fn magnitude_into(out: &mut Self, value: &Self);
  fn read_bytes_into(out: &mut Self, bytes: &[u8], big_endian: bool, fill: u8);
  fn place_wide_into(out: &mut Self, rounded: Rounded<u128>, signed: bool);
  fn place_u64_into(out: &mut Self, rounded: Rounded, signed: bool);
  fn product_into_at<const SIGNED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, bits: u32, saturate: bool, place: Work
  ) -> bool;
  fn carry_into_at<const SIGNED: bool>(
    low: &mut Self, high: &mut Self, lhs: &Self, rhs: &Self,
    extra: (&Self, Option<&Self>), bits: u32, place: Work
  );
  fn power_into_at<const SIGNED: bool>(
    out: &mut Self, base: &Self, exp: u32, bits: u32, saturate: bool, place: Work
  ) -> bool;
  [always] fn division_plan<const SIGNED: bool>(
    lhs: &Self, rhs: &Self, bits: u32
  ) -> Result<DivPlan, DivError>;
  [always] fn division_into_at<const SIGNED: bool, const ZEROED: bool>(
    q: Option<&mut Self>, r: Option<&mut Self>, lhs: &Self, rhs: &Self, plan: DivPlan,
    mode: DivMode, place: Work
  ) -> DivFlags;
  fn finish_multiple<const SIGNED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, bits: u32, plan: DivPlan, exact: bool
  ) -> bool;
  fn next_exponent(value: &Self) -> u32;
  fn root_result_at<const SIGNED: bool>(out: &mut Self, value: &Self, degree: u32, place: Work);
  fn gcd_into_at<const SIGNED: bool, const ZEROED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, place: Work
  );
  fn extended_gcd_into_at<const SIGNED: bool, const ZEROED: bool>(
    out: (&mut Self, &mut Self, &mut Self), lhs: &Self, rhs: &Self, place: Work
  );
  fn inv_ring_ready(value: &Self, bits: u32) -> bool;
  fn inv_ring_row_into<const ZEROED: bool>(
    out: &mut Self, value: &Self, bits: u32, place: Work
  );
  fn montgomery_ready(modulus: &Self, inv: u64, bits: u32) -> bool;
  fn mul_redc_row_into<const ZEROED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, modulus: &Self, params: (u64, u32), place: Work
  );
  fn square_redc_row_into<const ZEROED: bool>(
    out: &mut Self, value: &Self, modulus: &Self, params: (u64, u32), place: Work
  );
  fn add_mod_row_into<const ZEROED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, modulus: &Self, place: Work
  );
  fn sub_mod_row_into<const ZEROED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, modulus: &Self, place: Work
  );
  fn neg_mod_row_into<const ZEROED: bool>(
    out: &mut Self, value: &Self, modulus: &Self, place: Work
  );
  fn mul_mod_row_into<const ZEROED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, modulus: &Self, place: Work
  );
  fn pow_mod_row_into<const ZEROED: bool>(
    out: &mut Self, base: &Self, exp: &Self, modulus: &Self, place: Work
  );
  [signed] fn signed_add_mod_row_into<const ZEROED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, modulus: &Self, place: Work
  );
  [signed] fn signed_sub_mod_row_into<const ZEROED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, modulus: &Self, place: Work
  );
  [signed] fn signed_neg_mod_row_into<const ZEROED: bool>(
    out: &mut Self, value: &Self, modulus: &Self, place: Work
  );
  [signed] fn signed_mul_mod_row_into<const ZEROED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, modulus: &Self, place: Work
  );
  [signed] fn signed_pow_mod_nonneg_row_into<const ZEROED: bool>(
    out: &mut Self, base: &Self, exp: &Self, modulus: &Self, place: Work
  );
});

/// Implements [`ArrayLimb`] for each limb type, and [`ArrayRepr`] for its arrays.
macro_rules! array_limbs {
  ($($limb:ident => $layer:ident),+ $(,)?) => {$(
    impl ArrayLimb for $limb {
      const ZERO: Self = 0;
      const ONES: Self = <$limb>::MAX;

      #[cfg(feature = "zeroize")]
      #[inline]
      fn zeroize_slice(slice: &mut [Self]) {
        ::zeroize::Zeroize::zeroize(slice);
      }

      #[inline]
      #[track_caller]
      fn sum_assign_step<const N: usize, const SIGNED: bool>(
        acc: &mut [Self; N],
        rhs: &[Self; N],
        bits: u32,
        mode: AssignMode,
      ) {
        crate::int::unsigned::$layer::sum_assign_step::<N, SIGNED>(acc, rhs, bits, mode);
      }

      #[cfg(any(feature = "std", feature = "alloc"))]
      #[inline]
      #[track_caller]
      fn product_fold_owned_at<const N: usize, const SIGNED: bool, Item, I>(
        acc: &mut [Self; N],
        iter: I,
        bits: u32,
        mode: AssignMode,
        place: Work,
      ) where
        Item: Borrow<[Self; N]>,
        I: Iterator<Item = Item>,
      {
        crate::int::unsigned::$layer::product_fold_owned_at::<N, SIGNED, Item, I>(
          acc, iter, bits, mode, place,
        );
      }

      #[inline]
      #[track_caller]
      fn product_fold_at_with<const N: usize, const SIGNED: bool, Item, I, P>(
        iter: I,
        bits: u32,
        mode: AssignMode,
        place: Work,
        one: impl FnOnce() -> P,
        alloc_zero: fn() -> P,
        payload_mut: fn(&mut P) -> &mut [Self; N],
      ) -> P
      where
        Item: Borrow<[Self; N]>,
        I: Iterator<Item = Item>,
      {
        crate::int::unsigned::$layer::product_fold_at_with::<N, SIGNED, Item, I, P>(
          iter,
          bits,
          mode,
          place,
          one,
          alloc_zero,
          payload_mut,
        )
      }

      #[cfg(any(feature = "std", feature = "alloc"))]
      #[inline]
      fn boxed_add_sub_fit<const N: usize, const SUB: bool>(
        lhs: &[Self; N],
        rhs: &[Self; N],
      ) -> Box<[Self; N]> {
        crate::int::unsigned::$layer::boxed_add_sub_fit::<N, SUB>(lhs, rhs)
      }

      #[cfg(any(feature = "std", feature = "alloc"))]
      #[inline]
      fn boxed_neg_fit<const N: usize>(value: &[Self; N]) -> Box<[Self; N]> {
        crate::int::unsigned::$layer::boxed_neg_fit::<N>(value)
      }

      #[inline]
      fn limbs_fit_bits(limbs: &[Self], bits: u32, signed: bool) -> bool {
        crate::int::unsigned::$layer::limbs_fit_bits(limbs, bits, signed)
      }

      #[inline]
      fn limbs_is_negative(limbs: &[Self], signed: bool) -> bool {
        crate::int::unsigned::$layer::limbs_fill(limbs, signed) != 0
      }

      #[inline]
      fn read_limbs_into<const N: usize>(out: &mut [Self; N], limbs: &[Self], fill: Self) {
        crate::int::unsigned::$layer::read_limbs_into(out, limbs, fill);
      }

      #[inline]
      fn from_words_into<const N: usize>(
        out: &mut [Self; N],
        word: impl Fn(usize) -> u64,
        bits: u32,
        signed: bool,
      ) {
        super::limbs_of_words_into(out, word, |low| low as $limb);
        if !(bits.is_multiple_of(<$limb>::BITS) && (bits / <$limb>::BITS) as u64 == N as u64) {
          crate::int::unsigned::$layer::extend_assign(out, bits, signed);
        }
      }

      #[inline]
      fn from_words_filled_into<const N: usize>(
        out: &mut [Self; N],
        word: impl Fn(usize) -> u64,
        count: usize,
        fill_ones: bool,
        bits: u32,
        signed: bool,
      ) {
        super::limbs_of_words_filled_into(out, word, count, fill_ones, |low| low as $limb);
        if !(bits.is_multiple_of(<$limb>::BITS) && (bits / <$limb>::BITS) as u64 == N as u64) {
          crate::int::unsigned::$layer::extend_assign(out, bits, signed);
        }
      }

      #[inline]
      fn negate_in_place<const N: usize>(out: &mut [Self; N]) {
        crate::int::unsigned::$layer::negate_in_place(out);
      }

      #[inline]
      fn finish_region_into<const N: usize, const SIGNED: bool>(
        out: &mut [Self; N],
        src: &[Self],
        negative: bool,
        bits: u32,
      ) {
        crate::int::unsigned::$layer::finish_region_into::<N, SIGNED>(out, src, negative, bits);
      }

      #[inline]
      fn decide_product<const N: usize, const SIGNED: bool>(
        lhs: &[Self; N],
        rhs: &[Self; N],
        bits: u32,
      ) -> ProductDecision {
        crate::int::unsigned::$layer::decide_product::<N, SIGNED>(lhs, rhs, bits)
      }

      #[inline]
      #[track_caller]
      fn open_product_at_with<const N: usize, const SIGNED: bool, R>(
        lhs: &[Self; N],
        rhs: &[Self; N],
        bits: u32,
        checked: bool,
        place: Work,
        publish: impl FnOnce(&[Self], bool, bool) -> R,
      ) -> Option<R> {
        crate::int::unsigned::$layer::open_product_at_with::<N, SIGNED, R>(
          lhs, rhs, bits, checked, place, publish,
        )
      }

      #[inline]
      fn decide_power<const N: usize, const SIGNED: bool>(
        base: &[Self; N],
        exp: u32,
        bits: u32,
      ) -> PowerDecision {
        crate::int::unsigned::$layer::decide_power::<N, SIGNED>(base, exp, bits)
      }

      #[inline]
      #[track_caller]
      fn open_power_at_with<const N: usize, const SIGNED: bool, R>(
        base: &[Self; N],
        exp: u32,
        bits: u32,
        checked: bool,
        place: Work,
        publish: impl FnOnce(&[Self]) -> R,
      ) -> Option<R> {
        crate::int::unsigned::$layer::open_power_at_with::<N, SIGNED, R>(
          base, exp, bits, checked, place, publish,
        )
      }

      #[inline]
      fn exact_division_at_with<const N: usize, const SIGNED: bool, R>(
        lhs: &[Self; N],
        rhs: &[Self; N],
        plan: DivPlan,
        place: Work,
        publish: impl FnOnce(&[Self], Self, bool) -> R,
      ) -> Option<R> {
        crate::int::unsigned::$layer::exact_division_at_with::<N, SIGNED, R>(
          lhs, rhs, plan, place, publish,
        )
      }

      #[inline]
      #[track_caller]
      fn multiple_at_with<const N: usize, const SIGNED: bool, R>(
        lhs: &[Self; N],
        rhs: &[Self; N],
        plan: DivPlan,
        bits: u32,
        checked: bool,
        place: Work,
        copy_lhs: impl FnOnce() -> R,
        add_limb: impl FnOnce(Self) -> R,
        publish: impl FnOnce(&[Self], bool, bool) -> R,
      ) -> Option<R> {
        crate::int::unsigned::$layer::multiple_at_with::<N, SIGNED, R>(
          lhs, rhs, plan, bits, checked, place, copy_lhs, add_limb, publish,
        )
      }

      #[inline]
      fn write_mag_add_limb<const N: usize, const SIGNED: bool>(
        out: &mut [Self; N],
        lhs: &[Self; N],
        plan: DivPlan,
        delta: Self,
        bits: u32,
      ) {
        crate::int::unsigned::$layer::write_mag_add_limb::<N, SIGNED>(out, lhs, plan, delta, bits);
      }

      #[inline]
      fn checked_lcm_at_with<const N: usize, const SIGNED: bool, R>(
        lhs: &[Self; N],
        rhs: &[Self; N],
        bits: u32,
        place: Work,
        zero: impl FnOnce() -> R,
        from_words: impl FnOnce([u64; 4]) -> R,
        publish: impl FnOnce(&[Self], usize) -> R,
      ) -> Option<R> {
        crate::int::unsigned::$layer::checked_lcm_at_with::<N, SIGNED, R>(
          lhs, rhs, bits, place, zero, from_words, publish,
        )
      }

      #[inline]
      fn inv_mod_at_with<const N: usize, const SIGNED: bool, R>(
        value: &[Self; N],
        modulus: &[Self; N],
        place: Work,
        zero: impl FnOnce() -> R,
        from_u128_cb: impl FnOnce(u128) -> R,
        publish: impl FnOnce(&[Self]) -> R,
      ) -> Option<Option<R>> {
        crate::int::unsigned::$layer::inv_mod_at_with::<N, SIGNED, R>(
          value, modulus, place, zero, from_u128_cb, publish,
        )
      }

      #[inline]
      fn signed_mag_minus_one_into<const N: usize>(out: &mut [Self; N], modulus: &[Self; N]) {
        crate::int::signed::$layer::mag_minus_one_into::<N>(out, modulus);
      }

      #[inline]
      fn signed_pow_mod_neg_at_with<const N: usize, R>(
        base: &[Self; N],
        exp: &[Self; N],
        modulus: &[Self; N],
        place: Work,
        zero: impl FnOnce() -> R,
        one: impl FnOnce() -> R,
        minus_one: impl FnOnce() -> R,
        from_u128_cb: impl FnOnce(u128) -> R,
        publish: impl FnOnce(&[Self]) -> R,
      ) -> Option<Option<R>> {
        crate::int::signed::$layer::pow_mod_neg_at_with::<N, R>(
          base, exp, modulus, place, zero, one, minus_one, from_u128_cb, publish,
        )
      }

      #[inline]
      fn write_u128_into<const N: usize>(out: &mut [Self; N], value: u128) {
        crate::int::unsigned::$layer::place_group(out, 0, value as u64);
        crate::int::unsigned::$layer::place_group(out, 64, (value >> 64) as u64);
      }

      #[inline]
      fn write_words4_into<const N: usize>(out: &mut [Self; N], words: [u64; 4]) {
        crate::int::unsigned::$layer::place_group(out, 0, words[0]);
        crate::int::unsigned::$layer::place_group(out, 64, words[1]);
        crate::int::unsigned::$layer::place_group(out, 128, words[2]);
        crate::int::unsigned::$layer::place_group(out, 192, words[3]);
      }

      #[inline]
      fn from_str_radix_at_with<const N: usize, const SIGNED: bool, P>(
        bytes: &[u8],
        radix: u32,
        bits: u32,
        nonzero: bool,
        place: Work,
        alloc_zero: fn() -> P,
        payload_mut: fn(&mut P) -> &mut [Self; N],
      ) -> Result<P, ParseIntError> {
        crate::int::unsigned::$layer::from_str_radix_at_with::<N, SIGNED, P>(
          bytes,
          radix,
          bits,
          nonzero,
          place,
          alloc_zero,
          payload_mut,
        )
      }

      #[inline]
      fn checked_read_digits_at_with<const N: usize, P>(
        digits: &[u8],
        be: bool,
        radix: u32,
        bits: u32,
        place: Work,
        alloc_zero: fn() -> P,
        payload_mut: fn(&mut P) -> &mut [Self; N],
      ) -> Option<P> {
        crate::int::unsigned::$layer::checked_read_digits_at_with::<N, P>(
          digits,
          be,
          radix,
          bits,
          place,
          alloc_zero,
          payload_mut,
        )
      }

      #[inline]
      fn read_base_at_with<const N: usize, I: Iterator<Item = u64>, P>(
        digits: I,
        base: u64,
        be: bool,
        bits: u32,
        place: Work,
        alloc_zero: fn() -> P,
        payload_mut: fn(&mut P) -> &mut [Self; N],
      ) -> Option<P> {
        crate::int::unsigned::$layer::read_base_at_with::<N, I, P>(
          digits,
          base,
          be,
          bits,
          place,
          alloc_zero,
          payload_mut,
        )
      }

      #[inline]
      fn read_ruint_at_with<const N: usize, P>(
        digits: &[u8],
        radix: u32,
        bits: u32,
        nonzero: bool,
        place: Work,
        alloc_zero: fn() -> P,
        payload_mut: fn(&mut P) -> &mut [Self; N],
      ) -> Result<P, ParseIntError> {
        crate::int::unsigned::$layer::read_ruint_at_with::<N, P>(
          digits,
          radix,
          bits,
          nonzero,
          place,
          alloc_zero,
          payload_mut,
        )
      }

      #[inline]
      fn read_hex_digits_at_with<const N: usize, P>(
        digits: &[u8],
        bits: u32,
        alloc_zero: fn() -> P,
        payload_mut: fn(&mut P) -> &mut [Self; N],
      ) -> Result<P, ParseIntError> {
        crate::int::unsigned::$layer::read_hex_digits_at_with::<N, P>(
          digits,
          bits,
          alloc_zero,
          payload_mut,
        )
      }

      #[cfg(feature = "async-graphql")]
      #[inline]
      fn negative_hex_at_with<const N: usize, P>(
        digits: &[u8],
        bits: u32,
        nonzero: bool,
        alloc_zero: fn() -> P,
        payload_mut: fn(&mut P) -> &mut [Self; N],
      ) -> Result<P, ParseIntError> {
        crate::int::unsigned::$layer::negative_hex_at_with::<N, P>(
          digits,
          bits,
          nonzero,
          alloc_zero,
          payload_mut,
        )
      }
    }

    impl<const N: usize> ArrayRepr for [$limb; N] {}
  )+};
}

array_limbs!(u8 => b8, u16 => b16, u32 => b32, u64 => b64, u128 => b128);

/// The privately owned quotient of a base iterator. Even an iterator
/// over a shared integer mutates only its own fresh allocation.
pub struct DigitOwner<L: ArrayLimb, const N: usize>
where
  [L; N]: ArrayRepr,
{
  #[cfg(any(feature = "std", feature = "alloc"))]
  data: Box<[L; N]>,
  #[cfg(not(any(feature = "std", feature = "alloc")))]
  data: TriompheArc<[L; N]>,
}

impl<L: ArrayLimb, const N: usize> DigitOwner<L, N>
where
  [L; N]: ArrayRepr,
{
  fn new(value: &[L; N]) -> Self {
    #[cfg(any(feature = "std", feature = "alloc"))]
    let data = boxed_zero();
    #[cfg(not(any(feature = "std", feature = "alloc")))]
    let data = triomphe_zero();
    let mut owner = Self { data };
    owner.array_mut().copy_from_slice(value);
    owner
  }

  fn array_mut(&mut self) -> &mut [L; N] {
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      &mut self.data
    }
    #[cfg(not(any(feature = "std", feature = "alloc")))]
    {
      TriompheArc::get_mut(&mut self.data).expect("the digit state is never shared")
    }
  }
}

#[cfg(feature = "zeroize")]
impl<L: ArrayLimb, const N: usize> Drop for DigitOwner<L, N>
where
  [L; N]: ArrayRepr,
{
  fn drop(&mut self) {
    <[L; N] as super::MutableRepr>::zeroize_repr(self.array_mut(), Token::new());
  }
}

// SCALE charges the full array, including padding limbs. Even a zero-sized Box counts as a
// reference, so Some(0) still calls both input hooks. Rc and Arc have strong and weak counts,
// and triomphe has only a strong count.
#[cfg(feature = "parity-scale-codec")]
macro_rules! heap_bytes {
  (Box, $array:ty) => {
    Some(size_of::<$array>())
  };
  (TriompheArc, $array:ty) => {
    Some(size_of::<(usize, $array)>())
  };
  (Rc, $array:ty) => {
    Some(size_of::<(usize, usize, $array)>())
  };
  (Arc, $array:ty) => {
    Some(size_of::<(usize, usize, $array)>())
  };
}

#[cfg(feature = "parity-scale-codec")]
pub(crate) use heap_bytes;

/// The zero of `N` limbs in a `Box`, built in its allocation: `vec!` of zero limbs takes zeroed
/// memory, and the conversion of the boxed slice into the boxed array keeps the allocation, so no
/// array of the limbs is on the stack.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn boxed_zero<L: ArrayLimb, const N: usize>() -> Box<[L; N]> {
  match vec![L::ZERO; N].into_boxed_slice().try_into() {
    Ok(zero) => zero,
    Err(_) => length(),
  }
}

/// Shared pointers collect an exact number of limbs in their final allocation.
/// Only the fresh owner can see the payload during the write.
#[cfg(any(feature = "std", feature = "alloc"))]
fn rc_repeat<L: ArrayLimb, const N: usize>(word: L) -> Rc<[L; N]> {
  match core::iter::repeat_n(word, N)
    .collect::<Rc<[L]>>()
    .try_into()
  {
    Ok(value) => value,
    Err(_) => length(),
  }
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
fn arc_repeat<L: ArrayLimb, const N: usize>(word: L) -> Arc<[L; N]> {
  match core::iter::repeat_n(word, N)
    .collect::<Arc<[L]>>()
    .try_into()
  {
    Ok(value) => value,
    Err(_) => length(),
  }
}

/// Triomphe has no slice-to-array conversion. An unoptimized build can put the
/// repeated array on the stack before moving it into the allocation.
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
fn triomphe_repeat<L: ArrayLimb, const N: usize>(word: L) -> TriompheArc<[L; N]> {
  TriompheArc::new([word; N])
}

/// Stage at most one small array before boxing or sharing. Count the entire
/// physical array, including padding, and respect smaller work limits.
const BOX_INLINE_BYTES: usize = if crate::WORK_STACK < 512 {
  crate::WORK_STACK
} else {
  512
};

#[cfg(any(feature = "std", feature = "alloc"))]
const LINEAR_INLINE_BYTES: usize = if crate::WORK_STACK < 64 {
  crate::WORK_STACK
} else {
  64
};

/// Holds an unpublished unique owner whose limb payload is accumulated in place.
/// `commit` hands out the pointer on success; dropping without committing frees it after wiping
/// the whole payload when `zeroize` is enabled, including on panic or unwind.
struct PendingLimbs<P, L: ArrayLimb, const N: usize> {
  ptr: Option<P>,
  payload: fn(&mut P) -> &mut [L; N],
}

impl<P, L: ArrayLimb, const N: usize> PendingLimbs<P, L, N> {
  #[inline]
  fn new(ptr: P, payload: fn(&mut P) -> &mut [L; N]) -> Self {
    Self {
      ptr: Some(ptr),
      payload,
    }
  }

  #[inline]
  fn limbs_mut(&mut self) -> &mut [L; N] {
    let ptr = self.ptr.as_mut().expect("pending owner is live");
    (self.payload)(ptr)
  }

  #[inline]
  fn commit(mut self) -> P {
    self.ptr.take().expect("pending owner is live")
  }
}

#[cfg(feature = "zeroize")]
impl<P, L: ArrayLimb, const N: usize> Drop for PendingLimbs<P, L, N> {
  #[inline]
  fn drop(&mut self) {
    if let Some(ref mut ptr) = self.ptr {
      L::zeroize_slice((self.payload)(ptr).as_mut_slice());
    }
  }
}

pub(crate) const fn stages_box<T>() -> bool {
  size_of::<T>() <= BOX_INLINE_BYTES
}

/// Initialize the payload to the requested word. A total writer can overwrite
/// it all, while a constant needs only its exceptional limbs written.
#[cfg(any(feature = "std", feature = "alloc"))]
#[inline(always)]
pub(crate) fn boxed_build<L: ArrayLimb, const N: usize, T>(
  word: L,
  fill: impl FnOnce(&mut [L; N]) -> T,
) -> (Box<[L; N]>, T) {
  if const { stages_box::<[L; N]>() } {
    let mut value = [word; N];
    let result = fill(&mut value);
    return (Box::new(value), result);
  }

  boxed_in_place(word, fill)
}

/// Also used for the outer result of a pair, so at most one small result
/// is staged while both destinations are live.
#[cfg(any(feature = "std", feature = "alloc"))]
#[inline]
fn boxed_in_place<L: ArrayLimb, const N: usize, T>(
  word: L,
  fill: impl FnOnce(&mut [L; N]) -> T,
) -> (Box<[L; N]>, T) {
  // Allocate once and keep the initialization visible to the optimizer so
  // that subsequent stores can subsume it. Only the zero constructor requests zeroed memory.
  let mut limbs = Vec::with_capacity(N);
  limbs.resize(N, word);
  let mut value: Box<[L; N]> = match limbs.into_boxed_slice().try_into() {
    Ok(value) => value,
    Err(_) => length(),
  };
  let result = fill(&mut value);
  (value, result)
}

/// Copies an array straight into a fresh box without zeroing the allocation first.
#[cfg(any(feature = "std", feature = "alloc"))]
#[inline]
fn boxed_copy<L: ArrayLimb, const N: usize>(value: &[L; N]) -> Box<[L; N]> {
  if const { stages_box::<[L; N]>() } {
    return Box::new(*value);
  }
  match Box::<[L]>::from(value.as_slice()).try_into() {
    Ok(copy) => copy,
    Err(_) => length(),
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
type BoxedTriple<L, const N: usize> = (Box<[L; N]>, Box<[L; N]>, Box<[L; N]>);

/// Allocates three zeroed boxes up front and lends them together, avoiding three
/// staged stack arrays at once.
#[cfg(any(feature = "std", feature = "alloc"))]
#[inline]
fn boxed_triple<L: ArrayLimb, const N: usize>(
  fill: impl FnOnce(&mut [L; N], &mut [L; N], &mut [L; N]),
) -> BoxedTriple<L, N> {
  let (mut a, mut b, mut c) = if const { stages_box::<[L; N]>() } {
    (
      Box::new([L::ZERO; N]),
      Box::new([L::ZERO; N]),
      Box::new([L::ZERO; N]),
    )
  } else {
    (boxed_zero(), boxed_zero(), boxed_zero())
  };
  fill(&mut a, &mut b, &mut c);
  (a, b, c)
}

macro_rules! shared_build {
  ($build:ident, $zero:ident, $repeat:ident, $pointer:ident) => {
    #[inline]
    pub(crate) fn $zero<L: ArrayLimb, const N: usize>() -> $pointer<[L; N]> {
      $repeat(L::ZERO)
    }

    #[inline]
    pub(crate) fn $build<L: ArrayLimb, const N: usize, T>(
      word: L,
      fill: impl FnOnce(&mut [L; N]) -> T,
    ) -> ($pointer<[L; N]>, T) {
      let mut value = $repeat(word);
      let result = fill($pointer::get_mut(&mut value).expect("fresh result is unique"));
      (value, result)
    }
  };
}

#[cfg(any(feature = "std", feature = "alloc"))]
shared_build!(rc_build, rc_zero, rc_repeat, Rc);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
shared_build!(arc_build, arc_zero, arc_repeat, Arc);
/// Panics on a slice of limbs whose length is not that of its array: a bug of this crate, as the
/// slice is made with the length of the array.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cold]
fn length() -> ! {
  panic!("a slice of limbs does not have the length of its array")
}

/// The unsigned storage of `value`, the array that a row returns, in an allocation of its own: the
/// `from_inline` of [`UintCore`].
#[inline(always)]
fn uint<P: UintCore>(value: P::Inline) -> P {
  P::from_inline(value, Token::new())
}

/// The signed storage of `value`, the array that a row returns, in an allocation of its own: the
/// `from_inline` of [`IntCore`].
#[inline(always)]
fn int<P: IntCore>(value: P::Inline) -> P {
  P::from_inline(value, Token::new())
}

/// Emits the rows that the storage cores of a heap storage of the array `[L; N]` share, written
/// `Core, new, zero`, where `new` puts an array that a row returns in an allocation of its own and
/// `zero` builds zero in its allocation. Each row lends the arrays of the receiver and of every
/// operand to the row of the same name of the array, and passes its result on with each array in
/// it put in an allocation of its own.
macro_rules! heap_rows {
  ($core:ident, $new:ident, $zero:ident) => {
    #[inline(always)]
    fn inline(&self, _: Token) -> &[L; N] {
      self.borrow()
    }

    #[inline]
    fn from_inline(value: [L; N], _: Token) -> Self {
      Self::new(value)
    }

    #[inline]
    fn zero(_: Token) -> Self {
      $zero()
    }

    #[inline]
    fn compare(&self, other: &Self, token: Token) -> Ordering {
      <[L; N] as $core>::compare(self.borrow(), other.borrow(), token)
    }

    #[inline]
    fn compare_u128(&self, rhs: u128, token: Token) -> Ordering {
      <[L; N] as $core>::compare_u128(self.borrow(), rhs, token)
    }

    #[inline]
    fn compare_i128(&self, rhs: i128, token: Token) -> Ordering {
      <[L; N] as $core>::compare_i128(self.borrow(), rhs, token)
    }

    #[inline]
    fn hash_limbs<H: Hasher>(&self, bits: u32, state: &mut H, token: Token) {
      <[L; N] as $core>::hash_limbs(self.borrow(), bits, state, token);
    }

    #[inline]
    fn fmt_decimal(&self, f: &mut fmt::Formatter<'_>, token: Token) -> fmt::Result {
      <[L; N] as $core>::fmt_decimal(self.borrow(), f, token)
    }

    #[inline]
    fn fmt_exp(&self, upper: bool, f: &mut fmt::Formatter<'_>, token: Token) -> fmt::Result {
      <[L; N] as $core>::fmt_exp(self.borrow(), upper, f, token)
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    #[inline]
    fn radix_bytes(
      &self,
      radix: u32,
      kind: crate::int::output::OutputKind,
      token: Token,
    ) -> std::vec::Vec<u8> {
      <[L; N] as $core>::radix_bytes(self.borrow(), radix, kind, token)
    }

    #[inline]
    fn from_str_radix_bits(
      src: &[u8],
      radix: u32,
      bits: u32,
      token: Token,
    ) -> Result<Self, ParseIntError> {
      <[L; N] as $core>::from_str_radix_bits(src, radix, bits, token).map($new)
    }

    #[inline]
    fn write_bytes(&self, out: &mut [u8], big_endian: bool, token: Token) {
      <[L; N] as $core>::write_bytes(self.borrow(), out, big_endian, token);
    }

    #[inline]
    fn checked_read_bytes(bytes: &[u8], big_endian: bool, bits: u32, token: Token) -> Option<Self> {
      <[L; N] as $core>::checked_read_bytes(bytes, big_endian, bits, token).map($new)
    }

    #[inline]
    fn wrapping_read_bytes(bytes: &[u8], big_endian: bool, bits: u32, token: Token) -> Self {
      $new(<[L; N] as $core>::wrapping_read_bytes(
        bytes, big_endian, bits, token,
      ))
    }

    #[inline]
    fn saturating_read_bytes(bytes: &[u8], big_endian: bool, bits: u32, token: Token) -> Self {
      $new(<[L; N] as $core>::saturating_read_bytes(
        bytes, big_endian, bits, token,
      ))
    }

    #[inline]
    fn from_field_bits(source: u128, start: u32, bits: u32, token: Token) -> Self {
      $new(<[L; N] as $core>::from_field_bits(
        source, start, bits, token,
      ))
    }

    #[inline]
    fn byte_at(&self, index: usize, token: Token) -> u8 {
      <[L; N] as $core>::byte_at(self.borrow(), index, token)
    }

    #[inline]
    fn swap_bytes_bits(&self, bits: u32, token: Token) -> Self {
      $new(<[L; N] as $core>::swap_bytes_bits(
        self.borrow(),
        bits,
        token,
      ))
    }

    #[inline]
    fn is_zero(&self, token: Token) -> bool {
      <[L; N] as $core>::is_zero(self.borrow(), token)
    }

    #[inline]
    fn fits_bits(&self, bits: u32, token: Token) -> bool {
      <[L; N] as $core>::fits_bits(self.borrow(), bits, token)
    }

    #[inline]
    fn overflowing_add_bits(&self, rhs: &Self, bits: u32, token: Token) -> (Self, bool) {
      let (value, overflow) =
        <[L; N] as $core>::overflowing_add_bits(self.borrow(), rhs.borrow(), bits, token);
      ($new(value), overflow)
    }

    #[inline]
    fn overflowing_sub_bits(&self, rhs: &Self, bits: u32, token: Token) -> (Self, bool) {
      let (value, overflow) =
        <[L; N] as $core>::overflowing_sub_bits(self.borrow(), rhs.borrow(), bits, token);
      ($new(value), overflow)
    }

    #[inline]
    fn overflowing_mul_bits(&self, rhs: &Self, bits: u32, token: Token) -> (Self, bool) {
      let (value, overflow) =
        <[L; N] as $core>::overflowing_mul_bits(self.borrow(), rhs.borrow(), bits, token);
      ($new(value), overflow)
    }

    #[inline]
    fn overflowing_mul_bits_in_fold(
      &self,
      rhs: &Self,
      bits: u32,
      work: &mut Self::ProductWork,
      token: Token,
    ) -> (Self, bool) {
      let (value, overflow) = <[L; N] as $core>::overflowing_mul_bits_in_fold(
        self.borrow(),
        rhs.borrow(),
        bits,
        work,
        token,
      );
      ($new(value), overflow)
    }

    #[inline]
    fn checked_mul_bits(&self, rhs: &Self, bits: u32, token: Token) -> Option<Self> {
      <[L; N] as $core>::checked_mul_bits(self.borrow(), rhs.borrow(), bits, token).map($new)
    }

    #[inline]
    fn checked_mul_bits_in_fold(
      &self,
      rhs: &Self,
      bits: u32,
      work: &mut Self::ProductWork,
      token: Token,
    ) -> Option<Self> {
      <[L; N] as $core>::checked_mul_bits_in_fold(self.borrow(), rhs.borrow(), bits, work, token)
        .map($new)
    }

    #[inline]
    fn overflowing_neg_bits(&self, bits: u32, token: Token) -> (Self, bool) {
      let (value, overflow) = <[L; N] as $core>::overflowing_neg_bits(self.borrow(), bits, token);
      ($new(value), overflow)
    }

    #[inline]
    fn carrying_add_bits(&self, rhs: &Self, carry: bool, bits: u32, token: Token) -> (Self, bool) {
      let (value, overflow) =
        <[L; N] as $core>::carrying_add_bits(self.borrow(), rhs.borrow(), carry, bits, token);
      ($new(value), overflow)
    }

    #[inline]
    fn borrowing_sub_bits(
      &self,
      rhs: &Self,
      borrow: bool,
      bits: u32,
      token: Token,
    ) -> (Self, bool) {
      let (value, overflow) =
        <[L; N] as $core>::borrowing_sub_bits(self.borrow(), rhs.borrow(), borrow, bits, token);
      ($new(value), overflow)
    }

    #[inline]
    fn is_one(&self, token: Token) -> bool {
      <[L; N] as $core>::is_one(self.borrow(), token)
    }

    #[inline]
    fn div_rem_bits(&self, rhs: &Self, bits: u32, token: Token) -> Option<(Self, Self, bool)> {
      <[L; N] as $core>::div_rem_bits(self.borrow(), rhs.borrow(), bits, token)
        .map(|(quotient, remainder, overflow)| ($new(quotient), $new(remainder), overflow))
    }

    #[inline]
    fn div_rem_euclid_bits(
      &self,
      rhs: &Self,
      bits: u32,
      token: Token,
    ) -> Option<(Self, Self, bool)> {
      <[L; N] as $core>::div_rem_euclid_bits(self.borrow(), rhs.borrow(), bits, token)
        .map(|(quotient, remainder, overflow)| ($new(quotient), $new(remainder), overflow))
    }

    #[inline]
    fn div_floor_bits(&self, rhs: &Self, bits: u32, token: Token) -> Option<(Self, bool)> {
      <[L; N] as $core>::div_floor_bits(self.borrow(), rhs.borrow(), bits, token)
        .map(|(quotient, overflow)| ($new(quotient), overflow))
    }

    #[inline]
    fn div_ceil_bits(&self, rhs: &Self, bits: u32, token: Token) -> Option<(Self, bool)> {
      <[L; N] as $core>::div_ceil_bits(self.borrow(), rhs.borrow(), bits, token)
        .map(|(quotient, overflow)| ($new(quotient), overflow))
    }

    #[inline]
    fn next_multiple_of_bits(&self, rhs: &Self, bits: u32, token: Token) -> Option<(Self, bool)> {
      <[L; N] as $core>::next_multiple_of_bits(self.borrow(), rhs.borrow(), bits, token)
        .map(|(multiple, overflow)| ($new(multiple), overflow))
    }

    #[inline]
    fn checked_div_exact_bits(&self, rhs: &Self, bits: u32, token: Token) -> Option<Self> {
      <[L; N] as $core>::checked_div_exact_bits(self.borrow(), rhs.borrow(), bits, token).map($new)
    }

    #[inline]
    fn overflowing_pow_bits(&self, exp: u32, bits: u32, token: Token) -> (Self, bool) {
      let (value, overflow) =
        <[L; N] as $core>::overflowing_pow_bits(self.borrow(), exp, bits, token);
      ($new(value), overflow)
    }

    #[inline]
    fn checked_pow_bits(&self, exp: u32, bits: u32, token: Token) -> Option<Self> {
      <[L; N] as $core>::checked_pow_bits(self.borrow(), exp, bits, token).map($new)
    }

    #[inline]
    fn checked_isqrt(&self, token: Token) -> Option<Self> {
      <[L; N] as $core>::checked_isqrt(self.borrow(), token).map($new)
    }

    #[inline]
    fn checked_nth_root(&self, n: u32, token: Token) -> Option<Self> {
      <[L; N] as $core>::checked_nth_root(self.borrow(), n, token).map($new)
    }

    #[inline]
    fn checked_ilog(&self, base: &Self, token: Token) -> Option<u32> {
      <[L; N] as $core>::checked_ilog(self.borrow(), base.borrow(), token)
    }

    #[inline]
    fn checked_ilog2(&self, token: Token) -> Option<u32> {
      <[L; N] as $core>::checked_ilog2(self.borrow(), token)
    }

    #[inline]
    fn checked_ilog10(&self, token: Token) -> Option<u32> {
      <[L; N] as $core>::checked_ilog10(self.borrow(), token)
    }

    #[inline]
    fn midpoint(&self, rhs: &Self, token: Token) -> Self {
      $new(<[L; N] as $core>::midpoint(
        self.borrow(),
        rhs.borrow(),
        token,
      ))
    }

    #[inline]
    fn and(&self, rhs: &Self, token: Token) -> Self {
      $new(<[L; N] as $core>::and(self.borrow(), rhs.borrow(), token))
    }

    #[inline]
    fn or(&self, rhs: &Self, token: Token) -> Self {
      $new(<[L; N] as $core>::or(self.borrow(), rhs.borrow(), token))
    }

    #[inline]
    fn xor(&self, rhs: &Self, token: Token) -> Self {
      $new(<[L; N] as $core>::xor(self.borrow(), rhs.borrow(), token))
    }

    #[inline]
    fn not_bits(&self, bits: u32, token: Token) -> Self {
      $new(<[L; N] as $core>::not_bits(self.borrow(), bits, token))
    }

    #[inline]
    fn count_ones_bits(&self, bits: u32, token: Token) -> u32 {
      <[L; N] as $core>::count_ones_bits(self.borrow(), bits, token)
    }

    #[inline]
    fn leading_zeros_bits(&self, bits: u32, token: Token) -> u32 {
      <[L; N] as $core>::leading_zeros_bits(self.borrow(), bits, token)
    }

    #[inline]
    fn trailing_zeros_bits(&self, bits: u32, token: Token) -> u32 {
      <[L; N] as $core>::trailing_zeros_bits(self.borrow(), bits, token)
    }

    #[inline]
    fn leading_ones_bits(&self, bits: u32, token: Token) -> u32 {
      <[L; N] as $core>::leading_ones_bits(self.borrow(), bits, token)
    }

    #[inline]
    fn trailing_ones_bits(&self, bits: u32, token: Token) -> u32 {
      <[L; N] as $core>::trailing_ones_bits(self.borrow(), bits, token)
    }

    #[inline]
    fn highest_one_bits(&self, bits: u32, token: Token) -> Option<u32> {
      <[L; N] as $core>::highest_one_bits(self.borrow(), bits, token)
    }

    #[inline]
    fn lowest_one(&self, token: Token) -> Option<u32> {
      <[L; N] as $core>::lowest_one(self.borrow(), token)
    }

    #[inline]
    fn isolate_highest_one_bits(&self, bits: u32, token: Token) -> Self {
      $new(<[L; N] as $core>::isolate_highest_one_bits(
        self.borrow(),
        bits,
        token,
      ))
    }

    #[inline]
    fn isolate_lowest_one_bits(&self, bits: u32, token: Token) -> Self {
      $new(<[L; N] as $core>::isolate_lowest_one_bits(
        self.borrow(),
        bits,
        token,
      ))
    }

    #[inline]
    fn reverse_bits_bits(&self, bits: u32, token: Token) -> Self {
      $new(<[L; N] as $core>::reverse_bits_bits(
        self.borrow(),
        bits,
        token,
      ))
    }

    #[inline]
    fn rotate_left_bits(&self, n: u32, bits: u32, token: Token) -> Self {
      $new(<[L; N] as $core>::rotate_left_bits(
        self.borrow(),
        n,
        bits,
        token,
      ))
    }

    #[inline]
    fn rotate_right_bits(&self, n: u32, bits: u32, token: Token) -> Self {
      $new(<[L; N] as $core>::rotate_right_bits(
        self.borrow(),
        n,
        bits,
        token,
      ))
    }

    #[inline]
    fn overflowing_shl_bits(&self, rhs: u32, bits: u32, token: Token) -> (Self, bool) {
      let (value, overflow) =
        <[L; N] as $core>::overflowing_shl_bits(self.borrow(), rhs, bits, token);
      ($new(value), overflow)
    }

    #[inline]
    fn overflowing_shr_bits(&self, rhs: u32, bits: u32, token: Token) -> (Self, bool) {
      let (value, overflow) =
        <[L; N] as $core>::overflowing_shr_bits(self.borrow(), rhs, bits, token);
      ($new(value), overflow)
    }

    #[inline]
    fn unbounded_shl_bits(&self, rhs: u32, bits: u32, token: Token) -> Self {
      $new(<[L; N] as $core>::unbounded_shl_bits(
        self.borrow(),
        rhs,
        bits,
        token,
      ))
    }

    #[inline]
    fn unbounded_shr_bits(&self, rhs: u32, bits: u32, token: Token) -> Self {
      $new(<[L; N] as $core>::unbounded_shr_bits(
        self.borrow(),
        rhs,
        bits,
        token,
      ))
    }

    #[inline]
    fn shl_exact_bits(&self, rhs: u32, bits: u32, token: Token) -> Option<Self> {
      <[L; N] as $core>::shl_exact_bits(self.borrow(), rhs, bits, token).map($new)
    }

    #[inline]
    fn shr_exact_bits(&self, rhs: u32, bits: u32, token: Token) -> Option<Self> {
      <[L; N] as $core>::shr_exact_bits(self.borrow(), rhs, bits, token).map($new)
    }

    #[inline]
    fn bit(&self, index: u32, bits: u32, token: Token) -> bool {
      <[L; N] as $core>::bit(self.borrow(), index, bits, token)
    }

    #[inline]
    fn with_bit(&self, index: u32, set: bool, bits: u32, token: Token) -> Option<Self> {
      <[L; N] as $core>::with_bit(self.borrow(), index, set, bits, token).map($new)
    }

    // The pointer is its own non-zero storage, so the conversions with the non-zero storage pass it
    // on, test it and lend it, and never allocate.
    #[inline]
    fn to_nonzero(self, token: Token) -> Option<Self> {
      if <[L; N] as $core>::is_zero(self.borrow(), token) {
        None
      } else {
        Some(self)
      }
    }

    #[inline]
    fn from_nonzero(nonzero: Self, _: Token) -> Self {
      nonzero
    }

    #[inline]
    fn with_nonzero<T>(nonzero: &Self, f: impl FnOnce(&Self) -> T, _: Token) -> T {
      f(nonzero)
    }

    #[inline]
    fn known_nonzero(self, token: Token) -> Self {
      debug_assert!(
        !<[L; N] as $core>::is_zero(self.borrow(), token),
        "a non-zero result is zero"
      );
      self
    }

    #[inline]
    fn word(&self, index: usize, token: Token) -> u64 {
      <[L; N] as $core>::word(self.borrow(), index, token)
    }

    #[inline]
    fn from_words(word: impl Fn(usize) -> u64, bits: u32, token: Token) -> Self {
      $new(<[L; N] as $core>::from_words(word, bits, token))
    }

    #[inline]
    fn float_bits(&self, format: FloatFormat, token: Token) -> u64 {
      <[L; N] as $core>::float_bits(self.borrow(), format, token)
    }

    #[inline]
    fn from_float(
      parts: FloatParts,
      mode: RoundingMode,
      bits: u32,
      token: Token,
    ) -> Result<Self, FromFloatError> {
      <[L; N] as $core>::from_float(parts, mode, bits, token).map($new)
    }

    #[inline]
    fn leading(&self, token: Token) -> Leading {
      <[L; N] as $core>::leading(self.borrow(), token)
    }

    #[inline]
    fn place_wide(rounded: Rounded<u128>, token: Token) -> Self {
      $new(<[L; N] as $core>::place_wide(rounded, token))
    }

    // The readers of limbs leave out the clause `where Self: ReprLimb` of the trait, as those of
    // the arrays do: under it, `<Self as ReprLimb>::Limb` would not normalize to `L`.
    #[inline]
    fn checked_read_limbs(
      limbs: &[<Self as ReprLimb>::Limb],
      bits: u32,
      token: Token,
    ) -> Option<Self> {
      <[L; N] as $core>::checked_read_limbs(limbs, bits, token).map($new)
    }

    #[inline]
    fn wrapping_read_limbs(limbs: &[<Self as ReprLimb>::Limb], bits: u32, token: Token) -> Self {
      $new(<[L; N] as $core>::wrapping_read_limbs(limbs, bits, token))
    }

    #[inline]
    fn saturating_read_limbs(limbs: &[<Self as ReprLimb>::Limb], bits: u32, token: Token) -> Self {
      $new(<[L; N] as $core>::saturating_read_limbs(limbs, bits, token))
    }
  };
}

/// Implements the storage traits of [`Uint`], [`Int`] and their non-zero integers, the storage
/// cores and the width relations, for the arrays of limbs in the heap pointer `$pointer`, written
/// `pointer, zero, kind, [cfg]`, where `zero` builds zero in its allocation, `kind` is `in_place`
/// for a pointer that writes its array through `BorrowMut` and `shared` for one that never writes
/// it, and `cfg` is the predicate of the features and the target that give the pointer, which the
/// docs show. Each storage core delegates to the array through `heap_rows!`, and the rows that
/// differ between the cores are written for each.
macro_rules! heap_storage {
  ($pointer:ident, $zero:ident, $kind:ident, [$cfg:meta]) => {
    // The width relations of the array, so that generic code bounded by `B: FitsBits<[L; N]>` has
    // `B: FitsBits<$pointer<[L; N]>>`, and a width that the array does not hold reports the error
    // of the array.
    impl<B, L, const N: usize> BitsOf<$pointer<[L; N]>> for B where B: BitsOf<[L; N]> {}

    impl<B, L, const N: usize> BitsFill<$pointer<[L; N]>> for B where B: BitsFill<[L; N]> {}

    impl<L, const N: usize> ReprLimb for $pointer<[L; N]> {
      type Limb = L;
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<L: ArrayLimb, const N: usize> UintRepr for $pointer<[L; N]>
    where
      [L; N]: ArrayRepr,
    {
      type Signed = Self;
      type NonZero = Self;
    }

    impl<L: ArrayLimb, const N: usize> UintCore for $pointer<[L; N]>
    where
      [L; N]: ArrayRepr,
    {
      type Complement = Self;
      type NonZeroStorage = Self;
      type Inline = [L; N];
      type ProductWork = <[L; N] as UintCore>::ProductWork;
      type DigitState = DigitOwner<L, N>;

      #[cfg(feature = "serde")]
      #[inline]
      fn read_ruint(
        digits: &[u8], radix: u32, bits: u32, token: Token,
      ) -> Result<Self, ParseIntError> {
        <[L; N] as UintCore>::read_ruint(digits, radix, bits, token).map(uint)
      }

      fn digit_state(&self, _: Token) -> Self::DigitState {
        DigitOwner::new(self.borrow())
      }

      #[inline]
      fn digit_word(state: &Self::DigitState, index: usize, token: Token) -> u64 {
        <[L; N] as UintCore>::word(&state.data, index, token)
      }

      #[inline]
      fn take_chunk(
        state: &mut Self::DigitState, words: usize, divisor: u64, token: Token,
      ) -> (usize, u64) {
        <[L; N] as UintCore>::take_chunk(state.array_mut(), words, divisor, token)
      }

      #[cfg(any(feature = "std", feature = "alloc"))]
      fn base_tree(&self, base: u32, digits: &mut [u64], token: Token) -> Option<usize> {
        <[L; N] as UintCore>::base_tree(self.borrow(), base, digits, token)
      }

      const HEAP: bool = true;

      #[cfg(feature = "parity-scale-codec")]
      const HEAP_BYTES: Option<usize> = heap_bytes!($pointer, [L; N]);

      heap_rows!(UintCore, uint, $zero);
      heap_storage!(@writes $kind, UintCore, cast_signed_bits, saturating_cast_signed_bits);

      #[inline]
      fn fmt_pow2(
        &self,
        shift: u32,
        upper: bool,
        f: &mut fmt::Formatter<'_>,
        token: Token,
      ) -> fmt::Result {
        <[L; N] as UintCore>::fmt_pow2(self.borrow(), shift, upper, f, token)
      }

      #[inline]
      fn add_signed_bits(
        &self,
        rhs: &Self::Complement,
        bits: u32,
        token: Token,
      ) -> (Self::Inline, Ordering) {
        <[L; N] as UintCore>::add_signed_bits(self.borrow(), rhs.borrow(), bits, token)
      }

      #[inline]
      fn sub_signed_bits(
        &self,
        rhs: &Self::Complement,
        bits: u32,
        token: Token,
      ) -> (Self::Inline, Ordering) {
        <[L; N] as UintCore>::sub_signed_bits(self.borrow(), rhs.borrow(), bits, token)
      }

      #[inline]
      fn checked_signed_diff_bits(
        &self,
        rhs: &Self,
        bits: u32,
        token: Token,
      ) -> Option<Self::Complement> {
        <[L; N] as UintCore>::checked_signed_diff_bits(self.borrow(), rhs.borrow(), bits, token)
          .map(int)
      }

      // No method of `Uint` calls the two products of a heap storage, as the rows of `Uint`
      // compute them on the arrays that the operands lend: the core requires them, and each puts
      // both halves in allocations of their own.
      #[inline]
      fn carrying_mul_bits(
        &self,
        rhs: &Self,
        carry: &Self,
        bits: u32,
        token: Token,
      ) -> (Self, Self) {
        let (low, high) = <[L; N] as UintCore>::carrying_mul_bits(
          self.borrow(),
          rhs.borrow(),
          carry.borrow(),
          bits,
          token,
        );
        (uint(low), uint(high))
      }

      #[inline]
      fn carrying_mul_add_bits(
        &self,
        rhs: &Self,
        carry: &Self,
        add: &Self,
        bits: u32,
        token: Token,
      ) -> (Self, Self) {
        let (low, high) = <[L; N] as UintCore>::carrying_mul_add_bits(
          self.borrow(),
          rhs.borrow(),
          carry.borrow(),
          add.borrow(),
          bits,
          token,
        );
        (uint(low), uint(high))
      }

      // As the products above, the Montgomery rows are reached by no method of `Uint`, whose rows
      // compute them on the arrays that the operands lend: the core requires them, and each puts
      // its result in an allocation of its own.
      #[inline]
      fn inv_ring_bits(&self, bits: u32, token: Token) -> Option<Self> {
        <[L; N] as UintCore>::inv_ring_bits(self.borrow(), bits, token).map(uint)
      }

      #[inline]
      fn mul_redc_bits(
        &self,
        rhs: &Self,
        modulus: &Self,
        inv: u64,
        bits: u32,
        token: Token,
      ) -> Option<Self> {
        <[L; N] as UintCore>::mul_redc_bits(
          self.borrow(),
          rhs.borrow(),
          modulus.borrow(),
          inv,
          bits,
          token,
        )
        .map(uint)
      }

      #[inline]
      fn square_redc_bits(
        &self,
        modulus: &Self,
        inv: u64,
        bits: u32,
        token: Token,
      ) -> Option<Self> {
        <[L; N] as UintCore>::square_redc_bits(self.borrow(), modulus.borrow(), inv, bits, token)
          .map(uint)
      }

      #[inline]
      fn add_mod(&self, rhs: &Self, modulus: &Self, token: Token) -> Option<Self> {
        <[L; N] as UintCore>::add_mod(self.borrow(), rhs.borrow(), modulus.borrow(), token)
          .map(uint)
      }

      #[inline]
      fn sub_mod(&self, rhs: &Self, modulus: &Self, token: Token) -> Option<Self> {
        <[L; N] as UintCore>::sub_mod(self.borrow(), rhs.borrow(), modulus.borrow(), token)
          .map(uint)
      }

      #[inline]
      fn mul_mod(&self, rhs: &Self, modulus: &Self, token: Token) -> Option<Self> {
        <[L; N] as UintCore>::mul_mod(self.borrow(), rhs.borrow(), modulus.borrow(), token)
          .map(uint)
      }

      #[inline]
      fn neg_mod(&self, modulus: &Self, token: Token) -> Option<Self> {
        <[L; N] as UintCore>::neg_mod(self.borrow(), modulus.borrow(), token).map(uint)
      }

      #[inline]
      fn pow_mod(&self, exp: &Self, modulus: &Self, token: Token) -> Option<Self> {
        <[L; N] as UintCore>::pow_mod(self.borrow(), exp.borrow(), modulus.borrow(), token)
          .map(uint)
      }

      #[inline]
      fn inv_mod(&self, modulus: &Self, token: Token) -> Option<Option<Self>> {
        <[L; N] as UintCore>::inv_mod(self.borrow(), modulus.borrow(), token)
          .map(|inverse| inverse.map(uint))
      }

      #[inline]
      fn abs_diff(&self, rhs: &Self, token: Token) -> Self {
        uint(<[L; N] as UintCore>::abs_diff(
          self.borrow(),
          rhs.borrow(),
          token,
        ))
      }

      #[inline]
      fn gcd(&self, rhs: &Self, token: Token) -> Self {
        uint(<[L; N] as UintCore>::gcd(self.borrow(), rhs.borrow(), token))
      }

      #[inline]
      fn checked_lcm_bits(&self, rhs: &Self, bits: u32, token: Token) -> Option<Self> {
        match <[L; N] as UintCore>::checked_lcm_bits(self.borrow(), rhs.borrow(), bits, token) {
          Some(lcm) => Some(uint(lcm)),
          None => None,
        }
      }

      #[inline]
      fn extended_gcd(
        &self,
        rhs: &Self,
        token: Token,
      ) -> (Self::Inline, Self::Complement, Self::Complement) {
        let (gcd, x, y) = <[L; N] as UintCore>::extended_gcd(self.borrow(), rhs.borrow(), token);
        (gcd, int(x), int(y))
      }

      #[inline]
      fn is_multiple_of(&self, rhs: &Self, token: Token) -> bool {
        <[L; N] as UintCore>::is_multiple_of(self.borrow(), rhs.borrow(), token)
      }

      #[inline]
      fn next_power_of_two_bits(&self, bits: u32, token: Token) -> (Self, bool) {
        let (value, overflow) =
          <[L; N] as UintCore>::next_power_of_two_bits(self.borrow(), bits, token);
        (uint(value), overflow)
      }

      #[inline]
      fn checked_read_digits(
        digits: &[u8],
        big_endian: bool,
        radix: u32,
        bits: u32,
        token: Token,
      ) -> Option<Self> {
        <[L; N] as UintCore>::checked_read_digits(digits, big_endian, radix, bits, token).map(uint)
      }

      #[inline]
      fn read_base<I: Iterator<Item = u64>>(
        digits: I,
        base: u64,
        be: bool,
        bits: u32,
        token: Token,
      ) -> Option<Self> {
        <[L; N] as UintCore>::read_base(digits, base, be, bits, token).map(uint)
      }

      #[inline]
      fn with_be_bytes<T>(&self, bits: u32, read: impl FnOnce(&[u8]) -> T, token: Token) -> T {
        <[L; N] as UintCore>::with_be_bytes(self.borrow(), bits, read, token)
      }

      #[cfg(any(feature = "num-bigint", feature = "parity-scale-codec"))]
      #[inline]
      fn with_byte_buffer<T>(bits: u32, use_buf: impl FnOnce(&mut [u8]) -> T, token: Token) -> T {
        <[L; N] as UintCore>::with_byte_buffer(bits, use_buf, token)
      }

      #[inline]
      fn try_from_be_bytes_with<E>(
        bits: u32,
        fill: impl FnOnce(&mut [u8]) -> Result<(), E>,
        token: Token,
      ) -> Result<Self, E> {
        <[L; N] as UintCore>::try_from_be_bytes_with(bits, fill, token).map(uint)
      }

      #[inline]
      fn checked_mul_add_u64(
        &self,
        factor: u64,
        addend: u64,
        bits: u32,
        token: Token,
      ) -> Option<Self> {
        <[L; N] as UintCore>::checked_mul_add_u64(self.borrow(), factor, addend, bits, token)
          .map(uint)
      }

      #[inline]
      fn checked_from_chunks(
        seed: u64,
        chunks: impl Iterator<Item = (u64, u64)>,
        bits: u32,
        token: Token,
      ) -> Option<Self> {
        <[L; N] as UintCore>::checked_from_chunks(seed, chunks, bits, token).map(uint)
      }

      #[inline]
      fn div_rem_u64(&self, divisor: u64, token: Token) -> (Self, u64) {
        let (quotient, remainder) =
          <[L; N] as UintCore>::div_rem_u64(self.borrow(), divisor, token);
        (uint(quotient), remainder)
      }

      #[inline]
      fn lend_nonzero<B>(nonzero: &Uint<B, Self>, _: Token) -> View<'_, Uint<B, Self>> {
        View::Lent(nonzero)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<L: ArrayLimb, const N: usize> IntRepr for $pointer<[L; N]>
    where
      [L; N]: ArrayRepr,
    {
      type Unsigned = Self;
      type NonZero = Self;
    }

    impl<L: ArrayLimb, const N: usize> IntCore for $pointer<[L; N]>
    where
      [L; N]: ArrayRepr,
    {
      type Magnitude = Self;
      type NonZeroStorage = Self;
      type Inline = [L; N];
      type ProductWork = <[L; N] as IntCore>::ProductWork;

      const HEAP: bool = true;

      #[cfg(feature = "parity-scale-codec")]
      const HEAP_BYTES: Option<usize> = <Self as UintCore>::HEAP_BYTES;

      heap_rows!(IntCore, int, $zero);

      #[cfg(feature = "async-graphql")]
      #[inline]
      fn negative_hex(digits: &[u8], bits: u32, token: Token) -> Result<Self, ParseIntError> {
        <[L; N] as IntCore>::negative_hex(digits, bits, token).map(int)
      }

      heap_storage!(@writes $kind, IntCore, cast_unsigned_bits, saturating_cast_unsigned_bits);

      #[inline]
      fn fmt_pow2(
        &self,
        bits: u32,
        shift: u32,
        upper: bool,
        f: &mut fmt::Formatter<'_>,
        token: Token,
      ) -> fmt::Result {
        <[L; N] as IntCore>::fmt_pow2(self.borrow(), bits, shift, upper, f, token)
      }

      #[inline]
      fn is_negative(&self, token: Token) -> bool {
        <[L; N] as IntCore>::is_negative(self.borrow(), token)
      }

      #[inline]
      fn is_positive(&self, token: Token) -> bool {
        <[L; N] as IntCore>::is_positive(self.borrow(), token)
      }

      #[inline]
      fn signum(&self, token: Token) -> Self {
        int(<[L; N] as IntCore>::signum(self.borrow(), token))
      }

      // The magnitudes are unsigned storages, which are the pointer too.
      #[inline]
      fn unsigned_abs(&self, token: Token) -> Self {
        uint(<[L; N] as IntCore>::unsigned_abs(self.borrow(), token))
      }

      #[inline]
      fn add_unsigned_bits(
        &self,
        rhs: &Self::Magnitude,
        bits: u32,
        token: Token,
      ) -> (Self::Inline, bool) {
        <[L; N] as IntCore>::add_unsigned_bits(self.borrow(), rhs.borrow(), bits, token)
      }

      #[inline]
      fn sub_unsigned_bits(
        &self,
        rhs: &Self::Magnitude,
        bits: u32,
        token: Token,
      ) -> (Self::Inline, bool) {
        <[L; N] as IntCore>::sub_unsigned_bits(self.borrow(), rhs.borrow(), bits, token)
      }

      // The low half is a magnitude in an allocation of its own, as `unsigned_abs` returns it, and
      // the high half the array, which the integer of the row wraps.
      #[inline]
      fn carrying_mul_bits(
        &self,
        rhs: &Self,
        carry: &Self,
        bits: u32,
        token: Token,
      ) -> (Self::Magnitude, Self::Inline) {
        let (low, high) = <[L; N] as IntCore>::carrying_mul_bits(
          self.borrow(),
          rhs.borrow(),
          carry.borrow(),
          bits,
          token,
        );
        (uint(low), high)
      }

      #[inline]
      fn carrying_mul_add_bits(
        &self,
        rhs: &Self,
        carry: &Self,
        add: &Self,
        bits: u32,
        token: Token,
      ) -> (Self::Magnitude, Self::Inline) {
        let (low, high) = <[L; N] as IntCore>::carrying_mul_add_bits(
          self.borrow(),
          rhs.borrow(),
          carry.borrow(),
          add.borrow(),
          bits,
          token,
        );
        (uint(low), high)
      }

      #[inline]
      fn abs_diff(&self, rhs: &Self, token: Token) -> Self {
        uint(<[L; N] as IntCore>::abs_diff(
          self.borrow(),
          rhs.borrow(),
          token,
        ))
      }

      #[inline]
      fn gcd(&self, rhs: &Self, token: Token) -> Self {
        uint(<[L; N] as IntCore>::gcd(self.borrow(), rhs.borrow(), token))
      }

      #[inline]
      fn checked_lcm_bits(&self, rhs: &Self, bits: u32, token: Token) -> Option<Self> {
        match <[L; N] as IntCore>::checked_lcm_bits(self.borrow(), rhs.borrow(), bits, token) {
          Some(lcm) => Some(uint(lcm)),
          None => None,
        }
      }

      #[inline]
      fn extended_gcd(
        &self,
        rhs: &Self,
        token: Token,
      ) -> (Self::Magnitude, Self::Inline, Self::Inline) {
        let (gcd, x, y) = <[L; N] as IntCore>::extended_gcd(self.borrow(), rhs.borrow(), token);
        (uint(gcd), x, y)
      }

      #[inline]
      fn add_mod(&self, rhs: &Self, modulus: &Self, token: Token) -> Option<Self> {
        <[L; N] as IntCore>::add_mod(self.borrow(), rhs.borrow(), modulus.borrow(), token)
          .map(int)
      }

      #[inline]
      fn sub_mod(&self, rhs: &Self, modulus: &Self, token: Token) -> Option<Self> {
        <[L; N] as IntCore>::sub_mod(self.borrow(), rhs.borrow(), modulus.borrow(), token)
          .map(int)
      }

      #[inline]
      fn mul_mod(&self, rhs: &Self, modulus: &Self, token: Token) -> Option<Self> {
        <[L; N] as IntCore>::mul_mod(self.borrow(), rhs.borrow(), modulus.borrow(), token)
          .map(int)
      }

      #[inline]
      fn neg_mod(&self, modulus: &Self, token: Token) -> Option<Self> {
        <[L; N] as IntCore>::neg_mod(self.borrow(), modulus.borrow(), token).map(int)
      }

      #[inline]
      fn pow_mod(&self, exp: &Self, modulus: &Self, token: Token) -> Option<Option<Self>> {
        <[L; N] as IntCore>::pow_mod(self.borrow(), exp.borrow(), modulus.borrow(), token)
          .map(|power| power.map(int))
      }

      #[inline]
      fn inv_mod(&self, modulus: &Self, token: Token) -> Option<Option<Self>> {
        <[L; N] as IntCore>::inv_mod(self.borrow(), modulus.borrow(), token)
          .map(|inverse| inverse.map(int))
      }

      #[inline]
      fn lend_nonzero<B>(nonzero: &Int<B, Self>, _: Token) -> View<'_, Int<B, Self>> {
        View::Lent(nonzero)
      }
    }

    impl<L: ArrayLimb, const N: usize> NonZeroRepr for $pointer<[L; N]> where [L; N]: ArrayRepr {}

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<L: ArrayLimb, const N: usize> NonZeroUintRepr for $pointer<[L; N]>
    where
      [L; N]: ArrayRepr,
    {
      type Integer = Self;
      type Signed = Self;
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<L: ArrayLimb, const N: usize> NonZeroIntRepr for $pointer<[L; N]>
    where
      [L; N]: ArrayRepr,
    {
      type Integer = Self;
      type Unsigned = Self;
    }

    heap_storage!(@mutable $kind, $pointer, [$cfg]);
  };
  // A pointer that holds its value in place stores a value in its allocation, and the casts between
  // the signs, the saturating ones among them, whose storage is the pointer again, store their
  // result in the allocation that they consume.
  (@writes in_place, $core:ident, $($cast:ident),+) => {
    #[inline]
    fn set_inline(&mut self, value: [L; N], _: Token) {
      *BorrowMut::<[L; N]>::borrow_mut(self) = value;
    }

    $(
      #[inline]
      fn $cast(mut self, bits: u32, token: Token) -> Self {
        let array: &mut [L; N] = self.borrow_mut();
        *array = <[L; N] as $core>::$cast(*array, bits, token);
        self
      }
    )+
  };
  // A shared pointer never writes the array that it holds, which other owners may read: a value
  // replaces the pointer with a new allocation, and so does the result of each cast.
  (@writes shared, $core:ident, $($cast:ident),+) => {
    #[inline]
    fn set_inline(&mut self, value: [L; N], _: Token) {
      *self = Self::new(value);
    }

    $(
      #[inline]
      fn $cast(self, bits: u32, token: Token) -> Self {
        let array: &[L; N] = self.borrow();
        Self::new(<[L; N] as $core>::$cast(*array, bits, token))
      }
    )+
  };
  (@mutable in_place, $pointer:ident, [$cfg:meta]) => {
    impl<L: ArrayLimb, const N: usize> MutableRepr for $pointer<[L; N]>
    where
      [L; N]: ArrayRepr,
    {
      #[cfg(feature = "zeroize")]
      #[inline]
      fn zeroize_repr(&mut self, token: Token) {
        <[L; N] as MutableRepr>::zeroize_repr(BorrowMut::<[L; N]>::borrow_mut(self), token);
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<L: ArrayLimb, const N: usize> UintReprMut for $pointer<[L; N]> where [L; N]: ArrayRepr {}

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<L: ArrayLimb, const N: usize> IntReprMut for $pointer<[L; N]> where [L; N]: ArrayRepr {}
  };
  (@mutable shared, $pointer:ident, [$cfg:meta]) => {};
}

#[cfg(any(feature = "std", feature = "alloc"))]
heap_storage!(
  Box,
  boxed_zero,
  in_place,
  [any(feature = "std", feature = "alloc")]
);
#[cfg(any(feature = "std", feature = "alloc"))]
heap_storage!(
  Rc,
  rc_zero,
  shared,
  [any(feature = "std", feature = "alloc")]
);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
heap_storage!(
  Arc,
  arc_zero,
  shared,
  [all(
    any(feature = "std", feature = "alloc"),
    target_has_atomic = "ptr"
  )]
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
heap_storage!(
  TriompheArc,
  triomphe_zero,
  shared,
  [all(feature = "triomphe", target_has_atomic = "ptr")]
);
