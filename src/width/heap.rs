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
  /// `true` if [`from_str_radix_at_with`](Self::from_str_radix_at_with) reads `bytes`. Allocates
  /// nothing but the working space of a long text.
  #[cfg(feature = "async-graphql")]
  fn reads_str_radix_at<const N: usize>(
    bytes: &[u8],
    radix: u32,
    bits: u32,
    signed: bool,
    nonzero: bool,
    place: Work,
  ) -> bool;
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
  /// `true` if [`negative_hex_at_with`](Self::negative_hex_at_with) reads `digits`. Allocates
  /// nothing.
  #[cfg(feature = "async-graphql")]
  fn reads_negative_hex_at(digits: &[u8], bits: u32, nonzero: bool) -> bool;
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
  fn place_wide_into<const ZEROED: bool>(out: &mut Self, rounded: Rounded<u128>, signed: bool);
  fn place_u64_into<const ZEROED: bool>(out: &mut Self, rounded: Rounded, signed: bool);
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
  ) -> bool;
  fn montgomery_ready(modulus: &Self, inv: u64, bits: u32) -> bool;
  fn mul_redc_row_into<const ZEROED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, modulus: &Self, inv: u64, bits: u32, place: Work
  ) -> bool;
  fn square_redc_row_into<const ZEROED: bool>(
    out: &mut Self, value: &Self, modulus: &Self, inv: u64, bits: u32, place: Work
  ) -> bool;
  fn add_mod_row_into<const ZEROED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, modulus: &Self, place: Work
  ) -> bool;
  fn sub_mod_row_into<const ZEROED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, modulus: &Self, place: Work
  ) -> bool;
  fn neg_mod_row_into<const ZEROED: bool>(
    out: &mut Self, value: &Self, modulus: &Self, place: Work
  ) -> bool;
  fn mul_mod_row_into<const ZEROED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, modulus: &Self, place: Work
  ) -> bool;
  fn pow_mod_row_into<const ZEROED: bool>(
    out: &mut Self, base: &Self, exp: &Self, modulus: &Self, place: Work
  ) -> bool;
  [signed] fn signed_add_mod_row_into<const ZEROED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, modulus: &Self, place: Work
  ) -> bool;
  [signed] fn signed_sub_mod_row_into<const ZEROED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, modulus: &Self, place: Work
  ) -> bool;
  [signed] fn signed_neg_mod_row_into<const ZEROED: bool>(
    out: &mut Self, value: &Self, modulus: &Self, place: Work
  ) -> bool;
  [signed] fn signed_mul_mod_row_into<const ZEROED: bool>(
    out: &mut Self, lhs: &Self, rhs: &Self, modulus: &Self, place: Work
  ) -> bool;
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

      #[cfg(feature = "async-graphql")]
      #[inline]
      fn reads_str_radix_at<const N: usize>(
        bytes: &[u8],
        radix: u32,
        bits: u32,
        signed: bool,
        nonzero: bool,
        place: Work,
      ) -> bool {
        crate::int::unsigned::$layer::reads_str_radix_at::<N>(
          bytes, radix, bits, signed, nonzero, place,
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
      fn reads_negative_hex_at(digits: &[u8], bits: u32, nonzero: bool) -> bool {
        crate::int::unsigned::$layer::reads_negative_hex_at(digits, bits, nonzero)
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
    <[L; N] as super::MutableRepr<[L; N], [L; N]>>::zeroize_repr(self.array_mut(), Token::new());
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
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
shared_build!(triomphe_build, triomphe_zero, triomphe_repeat, TriompheArc);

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
  P::from_inline(&value, Token::new())
}

/// The signed storage of `value`, the array that a row returns, in an allocation of its own: the
/// `from_inline` of [`IntCore`].
#[inline(always)]
fn int<P: IntCore>(value: P::Inline) -> P {
  P::from_inline(&value, Token::new())
}

/// Shared rows of the two cores. `$build` initializes the destination with a repeated
/// limb and lends it to the writer. `$new` adapts rows that return an inline value.
macro_rules! heap_rows {
  ($core:ident, $new:ident, $zero:ident, $build:ident, $kind:ident, $signed:literal) => {
    #[inline(always)]
    fn inline(&self, _: Token) -> &[L; N] {
      self.borrow()
    }

    #[inline]
    fn from_inline(value: &[L; N], _: Token) -> Self {
      heap_storage!(@from_inline $kind, $build, value)
    }

    #[inline]
    fn build<T>(fill: impl FnOnce(&mut [L; N]) -> T, _: Token) -> (Self, T) {
      $build(L::ZERO, fill)
    }

    #[inline]
    fn zero(_: Token) -> Self {
      $zero()
    }

    #[inline]
    fn one_value(_: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::set_bit_assign(out, 0, true, 1, false)
      })
      .0
    }

    heap_storage!(@folds $kind, $core, $zero, $build, $signed);

    #[inline]
    fn bound_bits(bits: u32, max: bool, _: Token) -> Self {
      $build(if max { L::ONES } else { L::ZERO }, |out| {
        if max {
          <[L; N]>::extend_assign(out, bits.saturating_sub($signed as u32), false);
        } else if $signed && bits != 0 {
          <[L; N]>::set_bit_assign(out, bits - 1, true, bits, true);
        }
      })
      .0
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
      heap_storage!(@short_late {
        return <[L; N] as $core>::from_str_radix_bits(src, radix, bits, token).map(Self::new);
      });
      L::from_str_radix_at_with::<N, $signed, Self>(
        src,
        radix,
        bits,
        false,
        token.place(),
        $zero,
        heap_storage!(@payload_mut $kind),
      )
    }

    #[inline]
    fn from_str_radix_nonzero_bits(
      src: &[u8],
      radix: u32,
      bits: u32,
      token: Token,
    ) -> Result<Self, ParseIntError> {
      heap_storage!(@short_late {
        let value = <[L; N] as $core>::from_str_radix_bits(src, radix, bits, token)?;
        if <[L; N] as $core>::is_zero(&value, Token::new()) {
          return Err(crate::int::parse_errors::ZERO);
        }
        return Ok(Self::new(value));
      });
      L::from_str_radix_at_with::<N, $signed, Self>(
        src,
        radix,
        bits,
        true,
        token.place(),
        $zero,
        heap_storage!(@payload_mut $kind),
      )
    }

    #[cfg(feature = "async-graphql")]
    #[inline]
    fn reads_digits(src: &[u8], radix: u32, bits: u32, nonzero: bool, token: Token) -> bool {
      heap_storage!(@short_late {
        return <[L; N] as $core>::reads_digits(src, radix, bits, nonzero, token);
      });
      L::reads_str_radix_at::<N>(src, radix, bits, $signed, nonzero, token.place())
    }

    #[inline]
    fn write_bytes(&self, out: &mut [u8], big_endian: bool, token: Token) {
      <[L; N] as $core>::write_bytes(self.borrow(), out, big_endian, token);
    }

    #[inline]
    fn checked_read_bytes(bytes: &[u8], big_endian: bool, bits: u32, _: Token) -> Option<Self> {
      if !crate::int::slice::fits_bits(bytes, big_endian, bits, $signed) {
        return None;
      }
      let fill = crate::int::slice::fill(bytes, big_endian, $signed);
      Some(
        $build(L::ZERO, |out| {
          <[L; N]>::read_bytes_into(out, bytes, big_endian, fill)
        })
        .0,
      )
    }

    #[inline]
    fn wrapping_read_bytes(bytes: &[u8], big_endian: bool, bits: u32, _: Token) -> Self {
      let fill = crate::int::slice::fill(bytes, big_endian, $signed);
      $build(L::ZERO, |out| {
        <[L; N]>::read_bytes_into(out, bytes, big_endian, fill);
        <[L; N]>::extend_assign(out, bits, $signed);
      })
      .0
    }

    #[inline]
    fn saturating_read_bytes(bytes: &[u8], big_endian: bool, bits: u32, token: Token) -> Self {
      let fill = crate::int::slice::fill(bytes, big_endian, $signed);
      if crate::int::slice::fits_bits(bytes, big_endian, bits, $signed) {
        $build(L::ZERO, |out| {
          <[L; N]>::read_bytes_into(out, bytes, big_endian, fill)
        })
        .0
      } else {
        <Self as $core>::bound_bits(bits, fill == 0, token)
      }
    }

    #[inline]
    fn from_field_bits(source: u128, start: u32, bits: u32, _: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::extract_into(out, source, start, bits, $signed)
      })
      .0
    }

    #[inline]
    fn byte_at(&self, index: usize, token: Token) -> u8 {
      <[L; N] as $core>::byte_at(self.borrow(), index, token)
    }

    #[inline]
    fn swap_bytes_bits(&self, bits: u32, _: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::reverse_into::<true>(out, self.borrow(), bits, $signed)
      })
      .0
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
    fn overflowing_add_bits(&self, rhs: &Self, bits: u32, _: Token) -> (Self, bool) {
      $build(L::ZERO, |out| {
        <[L; N]>::add_sub_bits_into::<false, $signed>(
          out,
          Some(self.borrow()),
          rhs.borrow(),
          false,
          bits,
        )
      })
    }

    #[inline]
    fn checked_add_bits(&self, rhs: &Self, bits: u32, token: Token) -> Option<Self> {
      heap_storage!(@short_late {
        return match <[L; N] as $core>::overflowing_add_bits(
          self.borrow(), rhs.borrow(), bits, token,
        ) {
          (value, false) => Some(Self::new(value)),
          (_, true) => None,
        };
      });
      let (a, b): (&[L; N], &[L; N]) = (self.borrow(), rhs.borrow());
      if !<[L; N]>::add_sub_fits::<false, $signed>(a, b, bits) {
        return None;
      }
      Some(heap_storage!(@add_sub_fit $kind, $build, false, a, b))
    }

    #[inline]
    fn saturating_add_bits(&self, rhs: &Self, bits: u32, _: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::saturating_into::<false, $signed>(out, self.borrow(), rhs.borrow(), bits)
      })
      .0
    }

    #[inline]
    fn overflowing_sub_bits(&self, rhs: &Self, bits: u32, _: Token) -> (Self, bool) {
      $build(L::ZERO, |out| {
        <[L; N]>::add_sub_bits_into::<true, $signed>(
          out,
          Some(self.borrow()),
          rhs.borrow(),
          false,
          bits,
        )
      })
    }

    #[inline]
    fn checked_sub_bits(&self, rhs: &Self, bits: u32, token: Token) -> Option<Self> {
      heap_storage!(@short_late {
        return match <[L; N] as $core>::overflowing_sub_bits(
          self.borrow(), rhs.borrow(), bits, token,
        ) {
          (value, false) => Some(Self::new(value)),
          (_, true) => None,
        };
      });
      let (a, b): (&[L; N], &[L; N]) = (self.borrow(), rhs.borrow());
      if !<[L; N]>::add_sub_fits::<true, $signed>(a, b, bits) {
        return None;
      }
      Some(heap_storage!(@add_sub_fit $kind, $build, true, a, b))
    }

    #[inline]
    fn saturating_sub_bits(&self, rhs: &Self, bits: u32, _: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::saturating_into::<true, $signed>(out, self.borrow(), rhs.borrow(), bits)
      })
      .0
    }

    #[inline]
    fn overflowing_mul_bits(&self, rhs: &Self, bits: u32, token: Token) -> (Self, bool) {
      heap_storage!(@short $kind, !$signed, {
        let (value, flag) = <[L; N] as $core>::overflowing_mul_bits(
          self.borrow(), rhs.borrow(), bits, token,
        );
        return (Box::new(value), flag);
      });
      $build(L::ZERO, |out| {
        <[L; N]>::product_into_at::<$signed>(
          out,
          self.borrow(),
          rhs.borrow(),
          bits,
          false,
          token.place(),
        )
      })
    }

    #[inline]
    fn saturating_mul_bits(&self, rhs: &Self, bits: u32, token: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::product_into_at::<$signed>(
          out,
          self.borrow(),
          rhs.borrow(),
          bits,
          true,
          token.place(),
        )
      })
      .0
    }

    #[inline]
    fn checked_mul_bits(&self, rhs: &Self, bits: u32, token: Token) -> Option<Self> {
      heap_storage!(@short_late {
        return <[L; N] as $core>::checked_mul_bits(self.borrow(), rhs.borrow(), bits, token)
          .map(Self::new);
      });
      heap_rows!(@mul_decided $core, $zero, $build, $signed, true, self, rhs, bits, token)
    }

    #[inline]
    #[track_caller]
    fn forward_mul_bits(&self, rhs: &Self, bits: u32, token: Token) -> Self {
      heap_storage!(@short_late {
        let (value, overflow) =
          <[L; N] as $core>::overflowing_mul_bits(self.borrow(), rhs.borrow(), bits, token);
        if overflow {
          crate::integer::arithmetic::overflow::forward_mul();
        }
        return Self::new(value);
      });
      heap_rows!(@mul_decided $core, $zero, $build, $signed, false, self, rhs, bits, token)
        .expect("forwarded product always produces a value")
    }

    #[inline]
    fn overflowing_neg_bits(&self, bits: u32, _: Token) -> (Self, bool) {
      $build(L::ZERO, |out| {
        <[L; N]>::add_sub_bits_into::<true, $signed>(out, None, self.borrow(), false, bits)
      })
    }

    #[inline]
    fn checked_neg_bits(&self, bits: u32, token: Token) -> Option<Self> {
      heap_storage!(@short_late {
        return match <[L; N] as $core>::overflowing_neg_bits(self.borrow(), bits, token) {
          (value, false) => Some(Self::new(value)),
          (_, true) => None,
        };
      });
      let a: &[L; N] = self.borrow();
      if !<[L; N]>::neg_fits::<$signed>(a, bits) {
        return None;
      }
      if !$signed {
        return Some($zero());
      }
      Some(heap_storage!(@neg_fit $kind, $build, a))
    }

    #[inline]
    fn carrying_add_bits(&self, rhs: &Self, carry: bool, bits: u32, _: Token) -> (Self, bool) {
      $build(L::ZERO, |out| {
        <[L; N]>::add_sub_bits_into::<false, $signed>(
          out,
          Some(self.borrow()),
          rhs.borrow(),
          carry,
          bits,
        )
      })
    }

    #[inline]
    fn borrowing_sub_bits(&self, rhs: &Self, borrow: bool, bits: u32, _: Token) -> (Self, bool) {
      $build(L::ZERO, |out| {
        <[L; N]>::add_sub_bits_into::<true, $signed>(
          out,
          Some(self.borrow()),
          rhs.borrow(),
          borrow,
          bits,
        )
      })
    }

    #[inline]
    fn is_one(&self, token: Token) -> bool {
      <[L; N] as $core>::is_one(self.borrow(), token)
    }

    #[inline]
    fn quotient_bits(
      &self, rhs: &Self, bits: u32, mode: DivMode, token: Token,
    ) -> Result<Self, DivError> {
      heap_storage!(@short_div $kind, {
        return <[L; N] as $core>::quotient_bits(self.borrow(), rhs.borrow(), bits, mode, token)
          .map(|value| heap_storage!(@div_wrap $kind, $new, value));
      });
      let (a, b): (&[L; N], &[L; N]) = (self.borrow(), rhs.borrow());
      let plan = <[L; N]>::division_plan::<$signed>(a, b, bits)?;
      Ok($build(L::ZERO, |out| {
        <[L; N]>::division_into_at::<$signed, true>(
          Some(out), None, a, b, plan, mode, token.place(),
        );
      }).0)
    }

    #[inline]
    fn remainder_bits(
      &self, rhs: &Self, bits: u32, mode: DivMode, token: Token,
    ) -> Result<Self, DivError> {
      heap_storage!(@short_div $kind, {
        return <[L; N] as $core>::remainder_bits(self.borrow(), rhs.borrow(), bits, mode, token)
          .map(|value| heap_storage!(@div_wrap $kind, $new, value));
      });
      let (a, b): (&[L; N], &[L; N]) = (self.borrow(), rhs.borrow());
      let plan = <[L; N]>::division_plan::<$signed>(a, b, bits)?;
      Ok($build(L::ZERO, |out| {
        <[L; N]>::division_into_at::<$signed, true>(
          None, Some(out), a, b, plan, mode, token.place(),
        );
      }).0)
    }

    #[cfg(any(test, feature = "num-traits"))]
    #[inline]
    fn quotient_remainder_bits(
      &self, rhs: &Self, bits: u32, mode: DivMode, token: Token,
    ) -> Result<(Self, Self), DivError> {
      heap_storage!(@short_div_pair $kind, {
        return <[L; N] as $core>::quotient_remainder_bits(
          self.borrow(), rhs.borrow(), bits, mode, token,
        )
        .map(|(q, r)| (
          heap_storage!(@div_wrap $kind, $new, q),
          heap_storage!(@div_wrap $kind, $new, r),
        ));
      });
      let (a, b): (&[L; N], &[L; N]) = (self.borrow(), rhs.borrow());
      let plan = <[L; N]>::division_plan::<$signed>(a, b, bits)?;
      Ok(heap_storage!(@pair $kind, $build, |q, r| {
        <[L; N]>::division_into_at::<$signed, true>(
          Some(q), Some(r), a, b, plan, mode, token.place(),
        );
      }))
    }

    #[inline]
    fn exact_division_bits(
      &self, rhs: &Self, bits: u32, token: Token,
    ) -> Result<Option<Self>, DivError> {
      heap_storage!(@short_div_small {
        return match <[L; N] as $core>::exact_division_bits(
          self.borrow(), rhs.borrow(), bits, token,
        ) {
          Ok(Some(value)) => Ok(Some(Self::new(value))),
          Ok(None) => Ok(None),
          Err(err) => Err(err),
        };
      });
      let (a, b): (&[L; N], &[L; N]) = (self.borrow(), rhs.borrow());
      let plan = <[L; N]>::division_plan::<$signed>(a, b, bits)?;
      match plan.kind {
        DivKind::Below if plan.lhs.len != 0 => Ok(None),
        DivKind::Unit | DivKind::Equal | DivKind::Below => Ok(Some($build(L::ZERO, |out| {
          <[L; N]>::division_into_at::<$signed, true>(
            Some(out), None, a, b, plan, DivMode::Truncate, token.place(),
          );
        }).0)),
        _ => Ok(L::exact_division_at_with::<N, $signed, _>(
          a,
          b,
          plan,
          token.place(),
          |limbs, high, negative| {
            $build(L::ZERO, |out| {
              out[..limbs.len()].copy_from_slice(limbs);
              if limbs.len() < N {
                out[limbs.len()] = high;
              }
              if negative {
                L::negate_in_place(out);
              }
            })
            .0
          },
        )),
      }
    }

    #[inline]
    #[track_caller]
    fn multiple_bits(&self, rhs: &Self, bits: u32, checked: bool, token: Token) -> Option<Self> {
      heap_storage!(@short_late {
        return <[L; N] as $core>::multiple_bits(self.borrow(), rhs.borrow(), bits, checked, token)
          .map(Self::new);
      });
      let (a, b): (&[L; N], &[L; N]) = (self.borrow(), rhs.borrow());
      let plan = match <[L; N]>::division_plan::<$signed>(a, b, bits) {
        Ok(plan) => plan,
        Err(DivError::Zero) => return None,
        Err(DivError::Overflow) => return Some(<Self as $core>::from_inline(a, Token::new())),
      };
      let same = plan.lhs.negative == plan.rhs.negative;
      let full_limbs = bits / (size_of::<L>() as u32 * 8);
      match plan.kind {
        DivKind::Equal | DivKind::Unit => Some(<Self as $core>::from_inline(a, Token::new())),
        DivKind::Below => {
          if plan.lhs.len == 0 || !same {
            Some($zero())
          } else {
            Some(<Self as $core>::from_inline(b, Token::new()))
          }
        }
        // With opposite signs the multiple lies between the dividend and zero.
        // Otherwise |rhs| <= |lhs| here. A spare whole limb within the logical
        // width leaves room for both the sum of magnitudes and a sign bit.
        _ if !same || plan.lhs.len < full_limbs as usize => Some($build(L::ZERO, |out| {
          let flags = <[L; N]>::division_into_at::<$signed, true>(
            None, Some(out), a, b, plan, DivMode::Multiple, token.place(),
          );
          let overflow = <[L; N]>::finish_multiple::<$signed>(out, a, b, bits, plan, flags.exact);
          debug_assert!(!overflow);
        }).0),
        _ => L::multiple_at_with::<N, $signed, _>(
          a,
          b,
          plan,
          bits,
          checked,
          token.place(),
          || <Self as $core>::from_inline(a, Token::new()),
          |delta| {
            $build(L::ZERO, |out| {
              L::write_mag_add_limb::<N, $signed>(out, a, plan, delta, bits);
            })
            .0
          },
          |limbs, needs_finish, negative| {
            $build(L::ZERO, |out| {
              if needs_finish {
                L::finish_region_into::<N, $signed>(out, limbs, negative, bits);
              } else {
                out[..limbs.len()].copy_from_slice(limbs);
              }
            })
            .0
          },
        ),
      }
    }

    #[inline]
    fn overflowing_pow_bits(&self, exp: u32, bits: u32, token: Token) -> (Self, bool) {
      heap_storage!(@short $kind, true, {
        let (value, flag) = <[L; N] as $core>::overflowing_pow_bits(
          self.borrow(), exp, bits, token,
        );
        return (Box::new(value), flag);
      });
      $build(L::ZERO, |out| {
        <[L; N]>::power_into_at::<$signed>(out, self.borrow(), exp, bits, false, token.place())
      })
    }

    #[inline]
    fn saturating_pow_bits(&self, exp: u32, bits: u32, token: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::power_into_at::<$signed>(out, self.borrow(), exp, bits, true, token.place())
      })
      .0
    }

    #[inline]
    fn checked_pow_bits(&self, exp: u32, bits: u32, token: Token) -> Option<Self> {
      heap_storage!(@short_late {
        return <[L; N] as $core>::checked_pow_bits(self.borrow(), exp, bits, token).map(Self::new);
      });
      heap_rows!(@pow_decided $core, $zero, $build, $signed, true, self, exp, bits, token)
    }

    #[inline]
    #[track_caller]
    fn forward_pow_bits(&self, exp: u32, bits: u32, token: Token) -> Self {
      heap_storage!(@short_late {
        let (value, overflow) =
          <[L; N] as $core>::overflowing_pow_bits(self.borrow(), exp, bits, token);
        if overflow {
          crate::integer::arithmetic::overflow::forward_pow();
        }
        return Self::new(value);
      });
      heap_rows!(@pow_decided $core, $zero, $build, $signed, false, self, exp, bits, token)
        .expect("forwarded power always produces a value")
    }

    #[inline]
    fn checked_isqrt(&self, token: Token) -> Option<Self> {
      heap_storage!(@short $kind, true, {
        return <[L; N] as $core>::checked_isqrt(self.borrow(), token).map(Box::new);
      });
      <Self as $core>::checked_nth_root(self, 2, token)
    }

    #[inline]
    fn checked_nth_root(&self, n: u32, token: Token) -> Option<Self> {
      heap_storage!(@short $kind, true, {
        return <[L; N] as $core>::checked_nth_root(self.borrow(), n, token).map(Box::new);
      });
      if n == 0
        || ($signed
          && n.is_multiple_of(2)
          && <[L; N] as IntCore>::is_negative(self.borrow(), Token::new()))
      {
        return None;
      }
      Some(
        $build(L::ZERO, |out| {
          <[L; N]>::root_result_at::<$signed>(out, self.borrow(), n, token.place());
        })
        .0,
      )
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
    fn midpoint(&self, rhs: &Self, _: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::midpoint_into(out, self.borrow(), rhs.borrow(), $signed)
      })
      .0
    }

    #[inline]
    fn and(&self, rhs: &Self, _: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::and_into(out, self.borrow(), rhs.borrow())
      })
      .0
    }

    #[inline]
    fn or(&self, rhs: &Self, _: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::or_into(out, self.borrow(), rhs.borrow())
      })
      .0
    }

    #[inline]
    fn xor(&self, rhs: &Self, _: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::xor_into(out, self.borrow(), rhs.borrow())
      })
      .0
    }

    #[inline]
    fn not_bits(&self, bits: u32, _: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::not_into(out, self.borrow(), bits, $signed)
      })
      .0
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
    fn isolate_highest_one_bits(&self, bits: u32, _: Token) -> Self {
      let index = <[L; N] as $core>::highest_one_bits(self.borrow(), bits, Token::new());
      $build(L::ZERO, |out| {
        if let Some(index) = index {
          <[L; N]>::set_bit_assign(out, index, true, bits, $signed);
        }
      })
      .0
    }

    #[inline]
    fn isolate_lowest_one_bits(&self, bits: u32, _: Token) -> Self {
      let index = <[L; N] as $core>::lowest_one(self.borrow(), Token::new());
      $build(L::ZERO, |out| {
        if let Some(index) = index {
          <[L; N]>::set_bit_assign(out, index, true, bits, $signed);
        }
      })
      .0
    }

    #[inline]
    fn reverse_bits_bits(&self, bits: u32, _: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::reverse_into::<false>(out, self.borrow(), bits, $signed)
      })
      .0
    }

    #[inline]
    fn rotate_left_bits(&self, n: u32, bits: u32, _: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::rotate_into::<true>(out, self.borrow(), n, bits, $signed)
      })
      .0
    }

    #[inline]
    fn rotate_right_bits(&self, n: u32, bits: u32, _: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::rotate_into::<false>(out, self.borrow(), n, bits, $signed)
      })
      .0
    }

    #[inline]
    fn overflowing_shl_bits(&self, rhs: u32, bits: u32, _: Token) -> (Self, bool) {
      $build(L::ZERO, |out| {
        <[L; N]>::wrapping_shift_into::<true>(out, self.borrow(), rhs, bits, $signed)
      })
    }

    #[inline]
    fn overflowing_shr_bits(&self, rhs: u32, bits: u32, _: Token) -> (Self, bool) {
      $build(L::ZERO, |out| {
        <[L; N]>::wrapping_shift_into::<false>(out, self.borrow(), rhs, bits, $signed)
      })
    }

    #[inline]
    fn unbounded_shl_bits(&self, rhs: u32, bits: u32, _: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::shift_into::<true>(out, self.borrow(), rhs, bits, $signed)
      })
      .0
    }

    #[inline]
    fn unbounded_shr_bits(&self, rhs: u32, bits: u32, _: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::shift_into::<false>(out, self.borrow(), rhs, bits, $signed)
      })
      .0
    }

    #[inline]
    fn shl_exact_bits(&self, rhs: u32, bits: u32, token: Token) -> Option<Self> {
      if <[L; N]>::shift_is_exact::<true>(self.borrow(), rhs, bits, $signed) {
        Some(<Self as $core>::unbounded_shl_bits(self, rhs, bits, token))
      } else {
        None
      }
    }

    #[inline]
    fn shr_exact_bits(&self, rhs: u32, bits: u32, token: Token) -> Option<Self> {
      if <[L; N]>::shift_is_exact::<false>(self.borrow(), rhs, bits, $signed) {
        Some(<Self as $core>::unbounded_shr_bits(self, rhs, bits, token))
      } else {
        None
      }
    }

    #[inline]
    fn bit(&self, index: u32, bits: u32, token: Token) -> bool {
      <[L; N] as $core>::bit(self.borrow(), index, bits, token)
    }

    #[inline]
    fn with_bit(&self, index: u32, set: bool, bits: u32, _: Token) -> Option<Self> {
      if index >= bits {
        return None;
      }
      Some(
        $build(L::ZERO, |out| {
          out.copy_from_slice(&self[..]);
          <[L; N]>::set_bit_assign(out, index, set, bits, $signed);
        })
        .0,
      )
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
    fn from_words(word: impl Fn(usize) -> u64, bits: u32, _: Token) -> Self {
      $build(L::ZERO, |out| L::from_words_into(out, word, bits, $signed)).0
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
      _: Token,
    ) -> Result<Self, FromFloatError> {
      let rounded = crate::int::float::round_magnitude(parts, mode);
      crate::int::float::check_range(rounded, bits, $signed)?;
      Ok(
        $build(L::ZERO, |out| {
          <[L; N]>::place_u64_into::<true>(out, rounded, $signed)
        })
        .0,
      )
    }

    #[inline]
    fn leading(&self, token: Token) -> Leading {
      <[L; N] as $core>::leading(self.borrow(), token)
    }

    #[inline]
    fn place_wide(rounded: Rounded<u128>, _: Token) -> Self {
      $build(L::ZERO, |out| {
        <[L; N]>::place_wide_into::<true>(out, rounded, $signed)
      })
      .0
    }

    // The readers of limbs leave out the clause `where Self: ReprLimb` of the trait, as those of
    // the arrays do: under it, `<Self as ReprLimb>::Limb` would not normalize to `L`.
    #[inline]
    fn checked_read_limbs(limbs: &[<Self as ReprLimb>::Limb], bits: u32, _: Token) -> Option<Self> {
      if !L::limbs_fit_bits(limbs, bits, $signed) {
        return None;
      }
      if let Some(head) = limbs.first_chunk::<N>() {
        return Some($build(L::ZERO, |out| out.copy_from_slice(head)).0);
      }
      let fill = if L::limbs_is_negative(limbs, $signed) {
        L::ONES
      } else {
        L::ZERO
      };
      Some($build(fill, |out| L::read_limbs_into(out, limbs, fill)).0)
    }

    #[inline]
    fn wrapping_read_limbs(limbs: &[<Self as ReprLimb>::Limb], bits: u32, _: Token) -> Self {
      let limb_bits = size_of::<L>() as u32 * 8;
      let full = bits.is_multiple_of(limb_bits) && (bits / limb_bits) as u64 == N as u64;
      if let Some(head) = limbs.first_chunk::<N>() {
        if full {
          return $build(L::ZERO, |out| out.copy_from_slice(head)).0;
        }
        return $build(L::ZERO, |out| {
          out.copy_from_slice(head);
          <[L; N]>::extend_assign(out, bits, $signed);
        })
        .0;
      }
      let fill = if L::limbs_is_negative(limbs, $signed) {
        L::ONES
      } else {
        L::ZERO
      };
      $build(fill, |out| {
        L::read_limbs_into(out, limbs, fill);
        if !full {
          <[L; N]>::extend_assign(out, bits, $signed);
        }
      })
      .0
    }

    #[inline]
    fn saturating_read_limbs(limbs: &[<Self as ReprLimb>::Limb], bits: u32, token: Token) -> Self {
      let neg = L::limbs_is_negative(limbs, $signed);
      if !L::limbs_fit_bits(limbs, bits, $signed) {
        return <Self as $core>::bound_bits(bits, !neg, token);
      }
      if let Some(head) = limbs.first_chunk::<N>() {
        return $build(L::ZERO, |out| out.copy_from_slice(head)).0;
      }
      let fill = if neg { L::ONES } else { L::ZERO };
      $build(fill, |out| L::read_limbs_into(out, limbs, fill)).0
    }

    #[inline]
    fn from_words_filled(
      word: impl Fn(usize) -> u64,
      count: usize,
      fill_ones: bool,
      bits: u32,
      _: Token,
    ) -> Self {
      let fill = if fill_ones { L::ONES } else { L::ZERO };
      $build(fill, |out| {
        L::from_words_filled_into(out, word, count, fill_ones, bits, $signed)
      })
      .0
    }
  };
  (
    @mul_decided $core:ident, $zero:ident, $build:ident, $signed:literal, $checked:literal,
    $this:expr, $rhs:expr, $bits:expr, $token:expr
  ) => {
    match L::decide_product::<N, $signed>($this.borrow(), $rhs.borrow(), $bits) {
      ProductDecision::Zero => Some($zero()),
      ProductDecision::Min => Some(<Self as $core>::bound_bits($bits, false, Token::new())),
      ProductDecision::Fits => Some(
        $build(L::ZERO, |out| {
          let overflow = <[L; N]>::product_into_at::<$signed>(
            out,
            $this.borrow(),
            $rhs.borrow(),
            $bits,
            false,
            $token.place(),
          );
          debug_assert!(!overflow);
        })
        .0,
      ),
      ProductDecision::Overflows => {
        if const { $checked } {
          None
        } else {
          crate::integer::arithmetic::overflow::forward_mul();
          Some(
            $build(L::ZERO, |out| {
              <[L; N]>::product_into_at::<$signed>(
                out,
                $this.borrow(),
                $rhs.borrow(),
                $bits,
                false,
                $token.place(),
              );
            })
            .0,
          )
        }
      }
      ProductDecision::Open => L::open_product_at_with::<N, $signed, _>(
        $this.borrow(),
        $rhs.borrow(),
        $bits,
        $checked,
        $token.place(),
        |limbs, needs_finish, negative| {
          $build(L::ZERO, |out| {
            if needs_finish {
              L::finish_region_into::<N, $signed>(out, limbs, negative, $bits);
            } else {
              out[..limbs.len()].copy_from_slice(limbs);
            }
          })
          .0
        },
      ),
    }
  };
  (
    @pow_decided $core:ident, $zero:ident, $build:ident, $signed:literal, $checked:literal,
    $this:expr, $exp:expr, $bits:expr, $token:expr
  ) => {
    match L::decide_power::<N, $signed>($this.borrow(), $exp, $bits) {
      PowerDecision::Zero => Some($zero()),
      PowerDecision::One => Some(<Self as $core>::one_value(Token::new())),
      PowerDecision::CopyBase => Some(<Self as $core>::from_inline($this.borrow(), Token::new())),
      PowerDecision::Min => Some(<Self as $core>::bound_bits($bits, false, Token::new())),
      PowerDecision::PowerOfTwo(bit) => Some(
        $build(L::ZERO, |out| {
          <[L; N]>::set_bit_assign(out, bit, true, $bits, $signed);
        })
        .0,
      ),
      PowerDecision::NegPowerOfTwo(bit) => Some(
        $build(L::ZERO, |out| {
          <[L; N]>::set_bit_assign(out, bit, true, $bits, true);
          L::negate_in_place(out);
        })
        .0,
      ),
      PowerDecision::Fits => Some(
        $build(L::ZERO, |out| {
          let overflow = <[L; N]>::power_into_at::<$signed>(
            out,
            $this.borrow(),
            $exp,
            $bits,
            false,
            $token.place(),
          );
          debug_assert!(!overflow);
        })
        .0,
      ),
      PowerDecision::Overflows => {
        if const { $checked } {
          None
        } else {
          crate::integer::arithmetic::overflow::forward_pow();
          Some(
            $build(L::ZERO, |out| {
              <[L; N]>::power_into_at::<$signed>(
                out,
                $this.borrow(),
                $exp,
                $bits,
                false,
                $token.place(),
              );
            })
            .0,
          )
        }
      }
      PowerDecision::Open => L::open_power_at_with::<N, $signed, _>(
        $this.borrow(),
        $exp,
        $bits,
        $checked,
        $token.place(),
        |limbs| $build(L::ZERO, |out| out.copy_from_slice(limbs)).0,
      ),
    }
  };
}

/// Implements the storage traits of [`Uint`], [`Int`] and their non-zero integers, the storage
/// cores and the width relations, for the arrays of limbs in the heap pointer `$pointer`, written
/// `pointer, zero, build, kind, [cfg]`. The `build` helper lends a fresh allocation. `kind` is
/// `in_place` for a pointer that writes through `BorrowMut` and `shared` for one that never writes
/// it, and `cfg` is the predicate of the features and the target that give the pointer, which the
/// docs show. Each storage core delegates to the array through `heap_rows!`, and the rows that
/// differ between the cores are written for each.
macro_rules! heap_storage {
  ($pointer:ident, $zero:ident, $build:ident, $kind:ident, [$cfg:meta]) => {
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
      type DigitState = DigitOwner<L, N>;

      #[inline]
      fn read_ruint(
        digits: &[u8], radix: u32, bits: u32, nonzero: bool, token: Token,
      ) -> Result<Self, ParseIntError> {
        heap_storage!(@short_late {
          return <[L; N] as UintCore>::read_ruint(digits, radix, bits, nonzero, token)
            .map(Self::new);
        });
        L::read_ruint_at_with::<N, Self>(
          digits,
          radix,
          bits,
          nonzero,
          token.place(),
          $zero,
          heap_storage!(@payload_mut $kind),
        )
      }

      #[inline]
      fn read_hex_digits(digits: &[u8], bits: u32, token: Token) -> Result<Self, ParseIntError> {
        heap_storage!(@short_late {
          return <[L; N] as UintCore>::read_hex_digits(digits, bits, token).map(Self::new);
        });
        L::read_hex_digits_at_with::<N, Self>(
          digits,
          bits,
          $zero,
          heap_storage!(@payload_mut $kind),
        )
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

      heap_rows!(UintCore, uint, $zero, $build, $kind, false);
      heap_storage!(@writes $kind, UintCore, false);
      heap_storage!(@casts $kind, $zero, $build, unsigned);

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
        _: Token,
      ) -> (Self, Ordering) {
        $build(L::ZERO, |out| {
          <[L; N]>::mixed_into::<false, false>(Some(out), self.borrow(), rhs.borrow(), bits)
        })
      }

      #[inline]
      fn checked_add_signed_bits(
        &self, rhs: &Self::Complement, bits: u32, token: Token,
      ) -> Option<Self> {
        if <[L; N]>::mixed_into::<false, false>(None, self.borrow(), rhs.borrow(), bits).is_eq() {
          Some(self.add_signed_bits(rhs, bits, token).0)
        } else {
          None
        }
      }

      #[inline]
      fn saturating_add_signed_bits(&self, rhs: &Self::Complement, bits: u32, _: Token) -> Self {
        $build(L::ZERO, |out| {
          let order =
            <[L; N]>::mixed_into::<false, false>(Some(out), self.borrow(), rhs.borrow(), bits);
          if !order.is_eq() {
            <[L; N]>::bound_into(out, bits, false, order.is_gt());
          }
        }).0
      }

      #[inline]
      fn sub_signed_bits(
        &self,
        rhs: &Self::Complement,
        bits: u32,
        _: Token,
      ) -> (Self, Ordering) {
        $build(L::ZERO, |out| {
          <[L; N]>::mixed_into::<true, false>(Some(out), self.borrow(), rhs.borrow(), bits)
        })
      }

      #[inline]
      fn checked_sub_signed_bits(
        &self, rhs: &Self::Complement, bits: u32, token: Token,
      ) -> Option<Self> {
        if <[L; N]>::mixed_into::<true, false>(None, self.borrow(), rhs.borrow(), bits).is_eq() {
          Some(self.sub_signed_bits(rhs, bits, token).0)
        } else {
          None
        }
      }

      #[inline]
      fn saturating_sub_signed_bits(&self, rhs: &Self::Complement, bits: u32, _: Token) -> Self {
        $build(L::ZERO, |out| {
          let order =
            <[L; N]>::mixed_into::<true, false>(Some(out), self.borrow(), rhs.borrow(), bits);
          if !order.is_eq() {
            <[L; N]>::bound_into(out, bits, false, order.is_gt());
          }
        }).0
      }

      #[inline]
      fn checked_signed_diff_bits(
        &self,
        rhs: &Self,
        bits: u32,
        _: Token,
      ) -> Option<Self::Complement> {
        if !<[L; N]>::signed_diff_into(None, self.borrow(), rhs.borrow(), bits) {
          return None;
        }
        Some($build(L::ZERO, |out| {
          let fits = <[L; N]>::signed_diff_into(Some(out), self.borrow(), rhs.borrow(), bits);
          debug_assert!(fits);
        }).0)
      }

      #[inline]
      fn carrying_mul_bits(
        &self,
        rhs: &Self,
        carry: &Self,
        bits: u32,
        token: Token,
      ) -> (Self, Self) {
        heap_storage!(@pair $kind, $build, |low, high| {
          <[L; N]>::carry_into_at::<false>(
            low, high, self.borrow(), rhs.borrow(),
            (carry.borrow(), None), bits, token.place(),
          );
        })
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
        heap_storage!(@pair $kind, $build, |low, high| {
          <[L; N]>::carry_into_at::<false>(
            low, high, self.borrow(), rhs.borrow(),
            (carry.borrow(), Some(add.borrow())), bits, token.place(),
          );
        })
      }

      #[inline]
      fn inv_ring_bits(&self, bits: u32, token: Token) -> Option<Self> {
        heap_storage!(@short_mod $kind, {
          return <[L; N] as UintCore>::inv_ring_bits(self.borrow(), bits, token).map(Box::new);
        });
        if !<[L; N]>::inv_ring_ready(self.borrow(), bits) {
          return None;
        }
        Some($build(L::ZERO, |out| {
          let done = <[L; N]>::inv_ring_row_into::<true>(out, self.borrow(), bits, token.place());
          debug_assert!(done);
        })
        .0)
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
        heap_storage!(@short_mod $kind, {
          return <[L; N] as UintCore>::mul_redc_bits(
            self.borrow(),
            rhs.borrow(),
            modulus.borrow(),
            inv,
            bits,
            token,
          )
          .map(Box::new);
        });
        if !<[L; N]>::montgomery_ready(modulus.borrow(), inv, bits) {
          return None;
        }
        Some($build(L::ZERO, |out| {
          let done = <[L; N]>::mul_redc_row_into::<true>(
            out,
            self.borrow(),
            rhs.borrow(),
            modulus.borrow(),
            inv,
            bits,
            token.place(),
          );
          debug_assert!(done);
        })
        .0)
      }

      #[inline]
      fn square_redc_bits(
        &self,
        modulus: &Self,
        inv: u64,
        bits: u32,
        token: Token,
      ) -> Option<Self> {
        heap_storage!(@short_mod $kind, {
          return <[L; N] as UintCore>::square_redc_bits(
            self.borrow(),
            modulus.borrow(),
            inv,
            bits,
            token,
          )
          .map(Box::new);
        });
        if !<[L; N]>::montgomery_ready(modulus.borrow(), inv, bits) {
          return None;
        }
        Some($build(L::ZERO, |out| {
          let done = <[L; N]>::square_redc_row_into::<true>(
            out,
            self.borrow(),
            modulus.borrow(),
            inv,
            bits,
            token.place(),
          );
          debug_assert!(done);
        })
        .0)
      }

      #[inline]
      fn add_mod(&self, rhs: &Self, modulus: &Self, token: Token) -> Option<Self> {
        heap_storage!(@short_mod $kind, {
          return <[L; N] as UintCore>::add_mod(
            self.borrow(),
            rhs.borrow(),
            modulus.borrow(),
            token,
          )
          .map(Box::new);
        });
        if <[L; N] as UintCore>::is_zero(modulus.borrow(), Token::new()) {
          return None;
        }
        Some($build(L::ZERO, |out| {
          let done = <[L; N]>::add_mod_row_into::<true>(
            out,
            self.borrow(),
            rhs.borrow(),
            modulus.borrow(),
            token.place(),
          );
          debug_assert!(done);
        })
        .0)
      }

      #[inline]
      fn sub_mod(&self, rhs: &Self, modulus: &Self, token: Token) -> Option<Self> {
        heap_storage!(@short_mod $kind, {
          return <[L; N] as UintCore>::sub_mod(
            self.borrow(),
            rhs.borrow(),
            modulus.borrow(),
            token,
          )
          .map(Box::new);
        });
        if <[L; N] as UintCore>::is_zero(modulus.borrow(), Token::new()) {
          return None;
        }
        Some($build(L::ZERO, |out| {
          let done = <[L; N]>::sub_mod_row_into::<true>(
            out,
            self.borrow(),
            rhs.borrow(),
            modulus.borrow(),
            token.place(),
          );
          debug_assert!(done);
        })
        .0)
      }

      #[inline]
      fn mul_mod(&self, rhs: &Self, modulus: &Self, token: Token) -> Option<Self> {
        heap_storage!(@short_mod $kind, {
          return <[L; N] as UintCore>::mul_mod(
            self.borrow(),
            rhs.borrow(),
            modulus.borrow(),
            token,
          )
          .map(Box::new);
        });
        if <[L; N] as UintCore>::is_zero(modulus.borrow(), Token::new()) {
          return None;
        }
        Some($build(L::ZERO, |out| {
          let done = <[L; N]>::mul_mod_row_into::<true>(
            out,
            self.borrow(),
            rhs.borrow(),
            modulus.borrow(),
            token.place(),
          );
          debug_assert!(done);
        })
        .0)
      }

      #[inline]
      fn neg_mod(&self, modulus: &Self, token: Token) -> Option<Self> {
        heap_storage!(@short_mod $kind, {
          return <[L; N] as UintCore>::neg_mod(self.borrow(), modulus.borrow(), token)
            .map(Box::new);
        });
        if <[L; N] as UintCore>::is_zero(modulus.borrow(), Token::new()) {
          return None;
        }
        Some($build(L::ZERO, |out| {
          let done =
            <[L; N]>::neg_mod_row_into::<true>(out, self.borrow(), modulus.borrow(), token.place());
          debug_assert!(done);
        })
        .0)
      }

      #[inline]
      fn pow_mod(&self, exp: &Self, modulus: &Self, token: Token) -> Option<Self> {
        heap_storage!(@short_mod $kind, {
          return <[L; N] as UintCore>::pow_mod(
            self.borrow(),
            exp.borrow(),
            modulus.borrow(),
            token,
          )
          .map(Box::new);
        });
        if <[L; N] as UintCore>::is_zero(modulus.borrow(), Token::new()) {
          return None;
        }
        Some($build(L::ZERO, |out| {
          let done = <[L; N]>::pow_mod_row_into::<true>(
            out,
            self.borrow(),
            exp.borrow(),
            modulus.borrow(),
            token.place(),
          );
          debug_assert!(done);
        })
        .0)
      }

      #[inline]
      fn inv_mod(&self, modulus: &Self, token: Token) -> Option<Option<Self>> {
        heap_storage!(@short_late {
          return <[L; N] as UintCore>::inv_mod(self.borrow(), modulus.borrow(), token)
            .map(|inverse| inverse.map(Self::new));
        });
        L::inv_mod_at_with::<N, false, _>(
          self.borrow(),
          modulus.borrow(),
          token.place(),
          || $zero(),
          |value| $build(L::ZERO, |out| L::write_u128_into(out, value)).0,
          |limbs| $build(L::ZERO, |out| out[..limbs.len()].copy_from_slice(limbs)).0,
        )
      }

      #[inline]
      fn abs_diff(&self, rhs: &Self, _: Token) -> Self {
        $build(L::ZERO, |out| <[L; N]>::abs_diff_into(out, self.borrow(), rhs.borrow(), false)).0
      }

      #[inline]
      fn gcd(&self, rhs: &Self, token: Token) -> Self {
        if <[L; N] as UintCore>::is_zero(rhs.borrow(), Token::new()) {
          return heap_storage!(@copy $kind, self.borrow());
        }
        if <[L; N] as UintCore>::is_zero(self.borrow(), Token::new()) {
          return heap_storage!(@copy $kind, rhs.borrow());
        }
        heap_storage!(@short_gcd $kind, {
          return Box::new(<[L; N] as UintCore>::gcd(self.borrow(), rhs.borrow(), token));
        });
        $build(L::ZERO, |out| {
          <[L; N]>::gcd_into_at::<false, true>(out, self.borrow(), rhs.borrow(), token.place());
        })
        .0
      }

      #[inline]
      fn checked_lcm_bits(&self, rhs: &Self, bits: u32, token: Token) -> Option<Self> {
        heap_storage!(@short_late {
          return <[L; N] as UintCore>::checked_lcm_bits(
            self.borrow(), rhs.borrow(), bits, token,
          )
          .map(Self::new);
        });
        L::checked_lcm_at_with::<N, false, _>(
          self.borrow(),
          rhs.borrow(),
          bits,
          token.place(),
          || $zero(),
          |words| $build(L::ZERO, |out| L::write_words4_into(out, words)).0,
          |limbs, at| {
            $build(L::ZERO, |out| {
              out[at..at + limbs.len()].copy_from_slice(limbs);
            })
            .0
          },
        )
      }

      #[inline]
      fn extended_gcd(
        &self,
        rhs: &Self,
        token: Token,
      ) -> (Self, Self::Complement, Self::Complement) {
        heap_storage!(@short_gcd_triple $kind, {
          let (gcd, x, y) = <[L; N] as UintCore>::extended_gcd(self.borrow(), rhs.borrow(), token);
          return (Box::new(gcd), Box::new(x), Box::new(y));
        });
        heap_storage!(@triple $kind, $zero, $pointer, |gcd, x, y| {
          <[L; N]>::extended_gcd_into_at::<false, true>(
            (gcd, x, y),
            self.borrow(),
            rhs.borrow(),
            token.place(),
          );
        })
      }

      #[inline]
      fn is_multiple_of(&self, rhs: &Self, token: Token) -> bool {
        <[L; N] as UintCore>::is_multiple_of(self.borrow(), rhs.borrow(), token)
      }

      #[inline]
      fn next_power_of_two_bits(&self, bits: u32, _: Token) -> (Self, bool) {
        let exp = <[L; N]>::next_exponent(self.borrow());
        $build(L::ZERO, |out| {
          if exp < bits {
            <[L; N]>::set_bit_assign(out, exp, true, bits, false);
          }
          exp >= bits
        })
      }

      #[inline]
      fn checked_next_power_bits(&self, bits: u32, _: Token) -> Option<Self> {
        let exp = <[L; N]>::next_exponent(self.borrow());
        if exp >= bits {
          return None;
        }
        Some($build(L::ZERO, |out| {
          <[L; N]>::set_bit_assign(out, exp, true, bits, false);
        }).0)
      }

      #[inline]
      fn checked_read_digits(
        digits: &[u8],
        big_endian: bool,
        radix: u32,
        bits: u32,
        token: Token,
      ) -> Option<Self> {
        heap_storage!(@short_late {
          return <[L; N] as UintCore>::checked_read_digits(
            digits, big_endian, radix, bits, token,
          )
          .map(Self::new);
        });
        L::checked_read_digits_at_with::<N, Self>(
          digits,
          big_endian,
          radix,
          bits,
          token.place(),
          $zero,
          heap_storage!(@payload_mut $kind),
        )
      }

      #[inline]
      fn read_base<I: Iterator<Item = u64>>(
        digits: I,
        base: u64,
        be: bool,
        bits: u32,
        token: Token,
      ) -> Option<Self> {
        heap_storage!(@short_late {
          return <[L; N] as UintCore>::read_base(digits, base, be, bits, token).map(Self::new);
        });
        L::read_base_at_with::<N, I, Self>(
          digits,
          base,
          be,
          bits,
          token.place(),
          $zero,
          heap_storage!(@payload_mut $kind),
        )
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
        heap_storage!(@short_late {
          return <[L; N] as UintCore>::try_from_be_bytes_with(bits, fill, token).map(Self::new);
        });
        #[cfg(any(feature = "std", feature = "alloc"))]
        {
          let mut buf = crate::int::work::WorkBuf::new(vec![0u8; crate::integer::byte_count(bits)]);
          fill(&mut buf)?;
          Ok($build(L::ZERO, |out| <[L; N]>::read_bytes_into(out, &buf, true, 0)).0)
        }
        #[cfg(not(any(feature = "std", feature = "alloc")))]
        {
          <[L; N] as UintCore>::try_from_be_bytes_with(bits, fill, token).map(Self::new)
        }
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
        assert!(divisor != 0, "attempt to divide by zero");
        let value: &[L; N] = self.borrow();
        let words = <[L; N] as UintCore>::checked_ilog2(value, token)
          .map_or(0, |top| (top / 64) as usize + 1);
        $build(L::ZERO, |out| {
          out.copy_from_slice(value);
          <[L; N] as UintCore>::take_chunk(out, words, divisor, Token::new()).1
        })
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

      const HEAP: bool = true;

      #[cfg(feature = "parity-scale-codec")]
      const HEAP_BYTES: Option<usize> = <Self as UintCore>::HEAP_BYTES;

      heap_rows!(IntCore, int, $zero, $build, $kind, true);

      #[cfg(feature = "async-graphql")]
      #[inline]
      fn negative_hex(digits: &[u8], bits: u32, token: Token) -> Result<Self, ParseIntError> {
        heap_storage!(@short_late {
          return <[L; N] as IntCore>::negative_hex(digits, bits, token).map(Self::new);
        });
        L::negative_hex_at_with::<N, Self>(
          digits,
          bits,
          false,
          $zero,
          heap_storage!(@payload_mut $kind),
        )
      }

      #[cfg(feature = "async-graphql")]
      #[inline]
      fn negative_hex_nonzero(
        digits: &[u8],
        bits: u32,
        token: Token,
      ) -> Result<Self, ParseIntError> {
        heap_storage!(@short_late {
          let value = <[L; N] as IntCore>::negative_hex(digits, bits, token)?;
          if <[L; N] as IntCore>::is_zero(&value, Token::new()) {
            return Err(crate::int::parse_errors::ZERO);
          }
          return Ok(Self::new(value));
        });
        L::negative_hex_at_with::<N, Self>(
          digits,
          bits,
          true,
          $zero,
          heap_storage!(@payload_mut $kind),
        )
      }

      #[cfg(feature = "async-graphql")]
      #[inline]
      fn reads_negative_hex(digits: &[u8], bits: u32, nonzero: bool, token: Token) -> bool {
        heap_storage!(@short_late {
          return <[L; N] as IntCore>::reads_negative_hex(digits, bits, nonzero, token);
        });
        L::reads_negative_hex_at(digits, bits, nonzero)
      }

      heap_storage!(@writes $kind, IntCore, true);
      heap_storage!(@casts $kind, $zero, $build, signed);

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
        if self.is_negative(token) {
          $build(L::ONES, |_| ()).0
        } else if <Self as IntCore>::is_zero(self, Token::new()) {
          $zero()
        } else {
          <Self as IntCore>::one_value(Token::new())
        }
      }

      #[inline]
      fn saturating_neg_bits(&self, bits: u32, _: Token) -> Self {
        $build(L::ZERO, |out| {
          if <[L; N]>::add_sub_bits_into::<true, true>(out, None, self.borrow(), false, bits) {
            <[L; N]>::bound_into(out, bits, true, true);
          }
        }).0
      }

      // The magnitudes are unsigned storages, which are the pointer too.
      #[inline]
      fn unsigned_abs(&self, _: Token) -> Self {
        $build(L::ZERO, |out| <[L; N]>::magnitude_into(out, self.borrow())).0
      }

      #[inline]
      fn add_unsigned_bits(
        &self,
        rhs: &Self::Magnitude,
        bits: u32,
        _: Token,
      ) -> (Self, bool) {
        let (value, order) = $build(L::ZERO, |out| {
          <[L; N]>::mixed_into::<false, true>(Some(out), self.borrow(), rhs.borrow(), bits)
        });
        (value, !order.is_eq())
      }

      #[inline]
      fn checked_add_unsigned_bits(
        &self, rhs: &Self::Magnitude, bits: u32, token: Token,
      ) -> Option<Self> {
        if <[L; N]>::mixed_into::<false, true>(None, self.borrow(), rhs.borrow(), bits).is_eq() {
          Some(self.add_unsigned_bits(rhs, bits, token).0)
        } else {
          None
        }
      }

      #[inline]
      fn saturating_add_unsigned_bits(&self, rhs: &Self::Magnitude, bits: u32, _: Token) -> Self {
        $build(L::ZERO, |out| {
          let order =
            <[L; N]>::mixed_into::<false, true>(Some(out), self.borrow(), rhs.borrow(), bits);
          if !order.is_eq() {
            <[L; N]>::bound_into(out, bits, true, order.is_gt());
          }
        }).0
      }

      #[inline]
      fn sub_unsigned_bits(
        &self,
        rhs: &Self::Magnitude,
        bits: u32,
        _: Token,
      ) -> (Self, bool) {
        let (value, order) = $build(L::ZERO, |out| {
          <[L; N]>::mixed_into::<true, true>(Some(out), self.borrow(), rhs.borrow(), bits)
        });
        (value, !order.is_eq())
      }

      #[inline]
      fn checked_sub_unsigned_bits(
        &self, rhs: &Self::Magnitude, bits: u32, token: Token,
      ) -> Option<Self> {
        if <[L; N]>::mixed_into::<true, true>(None, self.borrow(), rhs.borrow(), bits).is_eq() {
          Some(self.sub_unsigned_bits(rhs, bits, token).0)
        } else {
          None
        }
      }

      #[inline]
      fn saturating_sub_unsigned_bits(&self, rhs: &Self::Magnitude, bits: u32, _: Token) -> Self {
        $build(L::ZERO, |out| {
          let order =
            <[L; N]>::mixed_into::<true, true>(Some(out), self.borrow(), rhs.borrow(), bits);
          if !order.is_eq() {
            <[L; N]>::bound_into(out, bits, true, order.is_gt());
          }
        }).0
      }

      #[inline]
      fn carrying_mul_bits(
        &self,
        rhs: &Self,
        carry: &Self,
        bits: u32,
        token: Token,
      ) -> (Self::Magnitude, Self) {
        heap_storage!(@pair $kind, $build, |low, high| {
          <[L; N]>::carry_into_at::<true>(
            low, high, self.borrow(), rhs.borrow(),
            (carry.borrow(), None), bits, token.place(),
          );
        })
      }

      #[inline]
      fn carrying_mul_add_bits(
        &self,
        rhs: &Self,
        carry: &Self,
        add: &Self,
        bits: u32,
        token: Token,
      ) -> (Self::Magnitude, Self) {
        heap_storage!(@pair $kind, $build, |low, high| {
          <[L; N]>::carry_into_at::<true>(
            low, high, self.borrow(), rhs.borrow(),
            (carry.borrow(), Some(add.borrow())), bits, token.place(),
          );
        })
      }

      #[inline]
      fn abs_diff(&self, rhs: &Self, _: Token) -> Self {
        $build(L::ZERO, |out| <[L; N]>::abs_diff_into(out, self.borrow(), rhs.borrow(), true)).0
      }

      #[inline]
      fn gcd(&self, rhs: &Self, token: Token) -> Self {
        heap_storage!(@short_gcd $kind, {
          return Box::new(<[L; N] as IntCore>::gcd(self.borrow(), rhs.borrow(), token));
        });
        if <[L; N] as IntCore>::is_zero(rhs.borrow(), Token::new()) {
          return <Self as IntCore>::unsigned_abs(self, Token::new());
        }
        if <[L; N] as IntCore>::is_zero(self.borrow(), Token::new()) {
          return <Self as IntCore>::unsigned_abs(rhs, Token::new());
        }
        $build(L::ZERO, |out| {
          <[L; N]>::gcd_into_at::<true, true>(out, self.borrow(), rhs.borrow(), token.place());
        })
        .0
      }

      #[inline]
      fn checked_lcm_bits(&self, rhs: &Self, bits: u32, token: Token) -> Option<Self> {
        heap_storage!(@short_late {
          return <[L; N] as IntCore>::checked_lcm_bits(
            self.borrow(), rhs.borrow(), bits, token,
          )
          .map(Self::new);
        });
        L::checked_lcm_at_with::<N, true, _>(
          self.borrow(),
          rhs.borrow(),
          bits,
          token.place(),
          || $zero(),
          |words| $build(L::ZERO, |out| L::write_words4_into(out, words)).0,
          |limbs, at| {
            $build(L::ZERO, |out| {
              out[at..at + limbs.len()].copy_from_slice(limbs);
            })
            .0
          },
        )
      }

      #[inline]
      fn extended_gcd(&self, rhs: &Self, token: Token) -> (Self::Magnitude, Self, Self) {
        heap_storage!(@short_gcd_triple $kind, {
          let (gcd, x, y) = <[L; N] as IntCore>::extended_gcd(self.borrow(), rhs.borrow(), token);
          return (Box::new(gcd), Box::new(x), Box::new(y));
        });
        heap_storage!(@triple $kind, $zero, $pointer, |gcd, x, y| {
          <[L; N]>::extended_gcd_into_at::<true, true>(
            (gcd, x, y),
            self.borrow(),
            rhs.borrow(),
            token.place(),
          );
        })
      }

      #[inline]
      fn add_mod(&self, rhs: &Self, modulus: &Self, token: Token) -> Option<Self> {
        heap_storage!(@short_mod $kind, {
          return <[L; N] as IntCore>::add_mod(
            self.borrow(),
            rhs.borrow(),
            modulus.borrow(),
            token,
          )
          .map(Box::new);
        });
        if <[L; N] as IntCore>::is_zero(modulus.borrow(), Token::new()) {
          return None;
        }
        Some($build(L::ZERO, |out| {
          let done = <[L; N]>::signed_add_mod_row_into::<true>(
            out,
            self.borrow(),
            rhs.borrow(),
            modulus.borrow(),
            token.place(),
          );
          debug_assert!(done);
        })
        .0)
      }

      #[inline]
      fn sub_mod(&self, rhs: &Self, modulus: &Self, token: Token) -> Option<Self> {
        heap_storage!(@short_mod $kind, {
          return <[L; N] as IntCore>::sub_mod(
            self.borrow(),
            rhs.borrow(),
            modulus.borrow(),
            token,
          )
          .map(Box::new);
        });
        if <[L; N] as IntCore>::is_zero(modulus.borrow(), Token::new()) {
          return None;
        }
        Some($build(L::ZERO, |out| {
          let done = <[L; N]>::signed_sub_mod_row_into::<true>(
            out,
            self.borrow(),
            rhs.borrow(),
            modulus.borrow(),
            token.place(),
          );
          debug_assert!(done);
        })
        .0)
      }

      #[inline]
      fn mul_mod(&self, rhs: &Self, modulus: &Self, token: Token) -> Option<Self> {
        heap_storage!(@short_mod $kind, {
          return <[L; N] as IntCore>::mul_mod(
            self.borrow(),
            rhs.borrow(),
            modulus.borrow(),
            token,
          )
          .map(Box::new);
        });
        if <[L; N] as IntCore>::is_zero(modulus.borrow(), Token::new()) {
          return None;
        }
        Some($build(L::ZERO, |out| {
          let done = <[L; N]>::signed_mul_mod_row_into::<true>(
            out,
            self.borrow(),
            rhs.borrow(),
            modulus.borrow(),
            token.place(),
          );
          debug_assert!(done);
        })
        .0)
      }

      #[inline]
      fn neg_mod(&self, modulus: &Self, token: Token) -> Option<Self> {
        heap_storage!(@short_mod $kind, {
          return <[L; N] as IntCore>::neg_mod(self.borrow(), modulus.borrow(), token)
            .map(Box::new);
        });
        if <[L; N] as IntCore>::is_zero(modulus.borrow(), Token::new()) {
          return None;
        }
        Some($build(L::ZERO, |out| {
          let done = <[L; N]>::signed_neg_mod_row_into::<true>(
            out,
            self.borrow(),
            modulus.borrow(),
            token.place(),
          );
          debug_assert!(done);
        })
        .0)
      }

      #[inline]
      fn pow_mod(&self, exp: &Self, modulus: &Self, token: Token) -> Option<Option<Self>> {
        if <[L; N] as IntCore>::is_zero(modulus.borrow(), Token::new()) {
          return None;
        }
        if <[L; N] as IntCore>::is_negative(exp.borrow(), Token::new()) {
          heap_storage!(@short_late {
            return <[L; N] as IntCore>::pow_mod(
              self.borrow(),
              exp.borrow(),
              modulus.borrow(),
              token,
            )
            .map(|power| power.map(Self::new));
          });
          return L::signed_pow_mod_neg_at_with::<N, _>(
            self.borrow(),
            exp.borrow(),
            modulus.borrow(),
            token.place(),
            || $zero(),
            || <Self as IntCore>::one_value(Token::new()),
            || $build(L::ZERO, |out| L::signed_mag_minus_one_into(out, modulus.borrow())).0,
            |value| $build(L::ZERO, |out| L::write_u128_into(out, value)).0,
            |limbs| $build(L::ZERO, |out| out[..limbs.len()].copy_from_slice(limbs)).0,
          );
        }
        heap_storage!(@short_mod $kind, {
          return <[L; N] as IntCore>::pow_mod(
            self.borrow(),
            exp.borrow(),
            modulus.borrow(),
            token,
          )
          .map(|power| power.map(Box::new));
        });
        Some(Some($build(L::ZERO, |out| {
          <[L; N]>::signed_pow_mod_nonneg_row_into::<true>(
            out,
            self.borrow(),
            exp.borrow(),
            modulus.borrow(),
            token.place(),
          );
        })
        .0))
      }

      #[inline]
      fn inv_mod(&self, modulus: &Self, token: Token) -> Option<Option<Self>> {
        heap_storage!(@short_late {
          return <[L; N] as IntCore>::inv_mod(self.borrow(), modulus.borrow(), token)
            .map(|inverse| inverse.map(Self::new));
        });
        L::inv_mod_at_with::<N, true, _>(
          self.borrow(),
          modulus.borrow(),
          token.place(),
          || $zero(),
          |value| $build(L::ZERO, |out| L::write_u128_into(out, value)).0,
          |limbs| $build(L::ZERO, |out| out[..limbs.len()].copy_from_slice(limbs)).0,
        )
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
  // A fixed array kernel can provide the staged box itself. Its returned
  // array replaces the builder's initialized local. Only the result moves,
  // and the input storage still selects the working-space policy.
  (@short in_place, $enabled:expr, $body:block) => {
    if const { $enabled && size_of::<[L; N]>() <= 128 && stages_box::<[L; N]>() } $body
  };
  (@short shared, $enabled:expr, $body:block) => {};
  (@short_late $body:block) => {
    if const { stages_box::<[L; N]>() } $body
  };
  (@short_div_small $body:block) => {
    if const { size_of::<[L; N]>() <= 64 && stages_box::<[L; N]>() } $body
  };
  (@add_sub_fit in_place, $build:ident, $sub:literal, $a:ident, $b:ident) => {
    L::boxed_add_sub_fit::<N, $sub>($a, $b)
  };
  (@add_sub_fit shared, $build:ident, $sub:literal, $a:ident, $b:ident) => {
    $build(L::ZERO, |out| <[L; N]>::add_sub_fit_into::<$sub>(out, $a, $b)).0
  };
  (@neg_fit in_place, $build:ident, $a:ident) => {
    L::boxed_neg_fit::<N>($a)
  };
  (@neg_fit shared, $build:ident, $a:ident) => {
    $build(L::ZERO, |out| <[L; N]>::neg_fit_into(out, $a)).0
  };
  (@payload_mut in_place) => {
    |ptr: &mut Self| &mut **ptr
  };
  (@payload_mut shared) => {
    |ptr: &mut Self| Self::get_mut(ptr).expect("fresh result is unique")
  };
  (@short_div in_place, $body:block) => {
    if const { stages_box::<[L; N]>() } $body
  };
  (@short_div shared, $body:block) => {
    if const { size_of::<[L; N]>() <= 64 } $body
  };
  (@short_div_pair in_place, $body:block) => {
    if const {
      size_of::<[L; N]>() <= 128 && size_of::<[L; N]>().saturating_mul(2) <= BOX_INLINE_BYTES
    } $body
  };
  (@short_div_pair shared, $body:block) => {
    if const { size_of::<[L; N]>() <= 64 } $body
  };
  (@div_wrap in_place, $new:ident, $value:expr) => {
    Box::new($value)
  };
  (@div_wrap shared, $new:ident, $value:expr) => {
    $new($value)
  };
  (@from_inline in_place, $build:ident, $value:expr) => {
    boxed_copy($value)
  };
  (@from_inline shared, $build:ident, $value:expr) => {
    $build(L::ZERO, |out| out.copy_from_slice($value)).0
  };
  (@copy in_place, $value:expr) => {
    boxed_copy($value)
  };
  (@copy shared, $value:expr) => {
    <Self as UintCore>::from_inline($value, Token::new())
  };
  (@short_gcd in_place, $body:block) => {
    if const { size_of::<[L; N]>() <= 64 && stages_box::<[L; N]>() } $body
  };
  (@short_gcd shared, $body:block) => {};
  (@short_mod in_place, $body:block) => {
    if const { size_of::<[L; N]>() <= 64 && stages_box::<[L; N]>() } $body
  };
  (@short_mod shared, $body:block) => {};
  (@short_gcd_triple in_place, $body:block) => {
    if const {
      size_of::<[L; N]>() <= 16 && size_of::<[L; N]>().saturating_mul(3) <= BOX_INLINE_BYTES
    } $body
  };
  (@short_gcd_triple shared, $body:block) => {};
  (@pair in_place, $build:ident, $($args:tt)*) => {
    heap_storage!(@both boxed_in_place, $build, $($args)*)
  };
  (@pair shared, $build:ident, $($args:tt)*) => {
    heap_storage!(@both $build, $build, $($args)*)
  };
  (@both $outer:ident, $inner:ident, |$lo:ident, $hi:ident| $body:block) => {
    $outer(L::ZERO, |$lo| $inner(L::ZERO, |$hi| $body).0)
  };
  (@triple in_place, $zero:ident, $pointer:ident, |$a:ident, $b:ident, $c:ident| $body:block) => {
    boxed_triple(|$a, $b, $c| $body)
  };
  (@triple shared, $zero:ident, $pointer:ident, |$a:ident, $b:ident, $c:ident| $body:block) => {{
    let mut a = $zero();
    let mut b = $zero();
    let mut c = $zero();
    {
      let $a = $pointer::get_mut(&mut a).expect("fresh result is unique");
      let $b = $pointer::get_mut(&mut b).expect("fresh result is unique");
      let $c = $pointer::get_mut(&mut c).expect("fresh result is unique");
      $body
    }
    (a, b, c)
  }};

  // A pointer that holds its value in place stores a value in its allocation, lends it for
  // in-place updates, and mutates it directly on casts between the signs.
  (@writes in_place, $core:ident, $signed:literal) => {
    #[inline]
    fn put_bit(&mut self, index: u32, set: bool, bits: u32, _: Token) {
      <[L; N]>::set_bit_assign(self.borrow_mut(), index, set, bits, $signed);
    }

    #[cfg(feature = "num-traits")]
    #[inline]
    fn set_small(&mut self, one: bool, _: Token) {
      let out: &mut [L; N] = self.borrow_mut();
      out.fill(L::ZERO);
      if one {
        <[L; N]>::set_bit_assign(out, 0, true, 1, false);
      }
    }

    #[inline]
    fn set_inline(&mut self, value: &[L; N], _: Token) {
      BorrowMut::<[L; N]>::borrow_mut(self).copy_from_slice(value);
    }

    #[inline(always)]
    fn inline_mut(&mut self, _: Token) -> Option<&mut [L; N]> {
      Some(BorrowMut::<[L; N]>::borrow_mut(self))
    }
  };
  // A shared pointer never writes the array that it holds, which other owners may read: a value
  // replaces the pointer with a new allocation, and `inline_mut` refuses in-place mutation.
  (@writes shared, $core:ident, $signed:literal) => {
    #[inline]
    fn set_inline(&mut self, value: &[L; N], token: Token) {
      *self = <Self as $core>::from_inline(value, token);
    }

    #[inline(always)]
    fn inline_mut(&mut self, _: Token) -> Option<&mut [L; N]> {
      None
    }
  };
  (@casts in_place, $_zero:ident, $_build:ident, unsigned) => {
    #[inline]
    fn cast_signed_bits(mut self, bits: u32, _: Token) -> Self {
      <[L; N]>::extend_assign(self.borrow_mut(), bits, true);
      self
    }

    #[inline]
    fn saturating_cast_signed_bits(mut self, bits: u32, token: Token) -> Self {
      if bits > 0 && <[L; N] as UintCore>::bit(self.borrow(), bits - 1, bits, token) {
        <[L; N]>::bound_into(self.borrow_mut(), bits, true, true);
      }
      self
    }
  };
  (@casts shared, $_zero:ident, $build:ident, unsigned) => {
    #[inline]
    fn cast_signed_bits(self, bits: u32, _: Token) -> Self {
      let array: &[L; N] = self.borrow();
      $build(L::ZERO, |out| {
        out.copy_from_slice(array);
        <[L; N]>::extend_assign(out, bits, true);
      })
      .0
    }

    #[inline]
    fn saturating_cast_signed_bits(self, bits: u32, token: Token) -> Self {
      let array: &[L; N] = self.borrow();
      if bits > 0 && <[L; N] as UintCore>::bit(array, bits - 1, bits, token) {
        $build(L::ZERO, |out| <[L; N]>::bound_into(out, bits, true, true)).0
      } else {
        $build(L::ZERO, |out| out.copy_from_slice(array)).0
      }
    }
  };
  (@casts in_place, $_zero:ident, $_build:ident, signed) => {
    #[inline]
    fn cast_unsigned_bits(mut self, bits: u32, _: Token) -> Self {
      <[L; N]>::extend_assign(self.borrow_mut(), bits, false);
      self
    }

    #[inline]
    fn saturating_cast_unsigned_bits(mut self, _: u32, token: Token) -> Self {
      if <[L; N] as IntCore>::is_negative(self.borrow(), token) {
        BorrowMut::<[L; N]>::borrow_mut(&mut self).fill(L::ZERO);
      }
      self
    }
  };
  (@casts shared, $zero:ident, $build:ident, signed) => {
    #[inline]
    fn cast_unsigned_bits(self, bits: u32, _: Token) -> Self {
      let array: &[L; N] = self.borrow();
      $build(L::ZERO, |out| {
        out.copy_from_slice(array);
        <[L; N]>::extend_assign(out, bits, false);
      })
      .0
    }

    #[inline]
    fn saturating_cast_unsigned_bits(self, _: u32, token: Token) -> Self {
      let array: &[L; N] = self.borrow();
      if <[L; N] as IntCore>::is_negative(array, token) {
        $zero()
      } else {
        $build(L::ZERO, |out| out.copy_from_slice(array)).0
      }
    }
  };
  (@mutable in_place, $pointer:ident, [$cfg:meta]) => {
    impl<L: ArrayLimb, const N: usize> MutableRepr<[L; N], Self> for $pointer<[L; N]>
    where
      [L; N]: ArrayRepr,
    {
      #[inline(always)]
      fn array_mut(&mut self, _: Token) -> &mut [L; N] {
        BorrowMut::<[L; N]>::borrow_mut(self)
      }

      #[inline(always)]
      fn update_nonzero<T>(
        nonzero: &mut Self,
        body: impl FnOnce(&mut [L; N]) -> T,
        _: Token,
      ) -> T {
        body(BorrowMut::<[L; N]>::borrow_mut(nonzero))
      }

      #[cfg(feature = "zeroize")]
      #[inline]
      fn zeroize_repr(&mut self, token: Token) {
        <[L; N] as MutableRepr<[L; N], [L; N]>>::zeroize_repr(
          BorrowMut::<[L; N]>::borrow_mut(self),
          token,
        );
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<L: ArrayLimb, const N: usize> UintReprMut for $pointer<[L; N]> where [L; N]: ArrayRepr {}

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<L: ArrayLimb, const N: usize> IntReprMut for $pointer<[L; N]> where [L; N]: ArrayRepr {}
  };
  (@mutable shared, $pointer:ident, [$cfg:meta]) => {};
  (@folds in_place, $core:ident, $zero:ident, $build:ident, $signed:literal) => {
    #[inline]
    #[track_caller]
    fn sum_owned_bits<I: Iterator<Item = Self>>(
      mut iter: I,
      bits: u32,
      mode: AssignMode,
      _: Token,
    ) -> Self {
      let Some(mut first) = iter.next() else {
        return $zero();
      };
      let acc: &mut [L; N] = BorrowMut::<[L; N]>::borrow_mut(&mut first);
      for value in iter {
        L::sum_assign_step::<N, $signed>(
          acc,
          <Self as Borrow<[L; N]>>::borrow(&value),
          bits,
          mode,
        );
        drop(value);
      }
      first
    }

    #[inline]
    #[track_caller]
    fn sum_ref_bits<'a, I: Iterator<Item = &'a Self>>(
      mut iter: I,
      bits: u32,
      mode: AssignMode,
      _: Token,
    ) -> Self
    where
      Self: 'a,
    {
      let Some(first) = iter.next() else {
        return $zero();
      };
      if const { stages_box::<[L; N]>() } {
        let mut acc: [L; N] = *<Self as Borrow<[L; N]>>::borrow(first);
        for value in iter {
          L::sum_assign_step::<N, $signed>(
            &mut acc,
            <Self as Borrow<[L; N]>>::borrow(value),
            bits,
            mode,
          );
        }
        return Box::new(acc);
      }
      let mut pending = PendingLimbs::new(
        boxed_copy(<Self as Borrow<[L; N]>>::borrow(first)),
        heap_storage!(@payload_mut in_place),
      );
      for value in iter {
        L::sum_assign_step::<N, $signed>(
          pending.limbs_mut(),
          <Self as Borrow<[L; N]>>::borrow(value),
          bits,
          mode,
        );
      }
      pending.commit()
    }

    #[inline]
    #[track_caller]
    fn product_owned_bits<I: Iterator<Item = Self>>(
      mut iter: I,
      bits: u32,
      mode: AssignMode,
      token: Token,
    ) -> Self {
      let Some(mut first) = iter.next() else {
        return <Self as $core>::one_value(token);
      };
      L::product_fold_owned_at::<N, $signed, _, _>(
        BorrowMut::<[L; N]>::borrow_mut(&mut first),
        iter,
        bits,
        mode,
        token.place(),
      );
      first
    }

    #[inline]
    #[track_caller]
    fn product_ref_bits<'a, I: Iterator<Item = &'a Self>>(
      mut iter: I,
      bits: u32,
      mode: AssignMode,
      token: Token,
    ) -> Self
    where
      Self: 'a,
    {
      if const { size_of::<[L; N]>() <= LINEAR_INLINE_BYTES } {
        let Some(first) = iter.next() else {
          return <Self as $core>::one_value(Token::new());
        };
        let mut acc: [L; N] = *<Self as Borrow<[L; N]>>::borrow(first);
        let heap = token.place().is_heap();
        for value in iter {
          <[L; N] as $core>::mul_assign_bits(
            &mut acc,
            <Self as Borrow<[L; N]>>::borrow(value),
            bits,
            mode,
            Token::with_heap(heap),
          );
        }
        return Box::new(acc);
      }
      L::product_fold_at_with::<N, $signed, _, _, Self>(
        iter.map(|v: &'a Self| <Self as Borrow<[L; N]>>::borrow(v)),
        bits,
        mode,
        token.place(),
        || <Self as $core>::one_value(Token::new()),
        $zero,
        heap_storage!(@payload_mut in_place),
      )
    }
  };
  (@folds shared, $core:ident, $zero:ident, $build:ident, $signed:literal) => {
    #[inline]
    #[track_caller]
    fn sum_owned_bits<I: Iterator<Item = Self>>(
      mut iter: I,
      bits: u32,
      mode: AssignMode,
      _: Token,
    ) -> Self {
      let Some(first) = iter.next() else {
        return $zero();
      };
      if const { stages_box::<[L; N]>() } {
        let mut acc: [L; N] = *<Self as Borrow<[L; N]>>::borrow(&first);
        drop(first);
        for value in iter {
          L::sum_assign_step::<N, $signed>(
            &mut acc,
            <Self as Borrow<[L; N]>>::borrow(&value),
            bits,
            mode,
          );
          drop(value);
        }
        return $build(L::ZERO, |out| out.copy_from_slice(&acc)).0;
      }
      let first_limbs: &[L; N] = <Self as Borrow<[L; N]>>::borrow(&first);
      let mut pending = PendingLimbs::new(
        $build(L::ZERO, |out| out.copy_from_slice(first_limbs)).0,
        heap_storage!(@payload_mut shared),
      );
      drop(first);
      for value in iter {
        L::sum_assign_step::<N, $signed>(
          pending.limbs_mut(),
          <Self as Borrow<[L; N]>>::borrow(&value),
          bits,
          mode,
        );
        drop(value);
      }
      pending.commit()
    }

    #[inline]
    #[track_caller]
    fn sum_ref_bits<'a, I: Iterator<Item = &'a Self>>(
      mut iter: I,
      bits: u32,
      mode: AssignMode,
      _: Token,
    ) -> Self
    where
      Self: 'a,
    {
      let Some(first) = iter.next() else {
        return $zero();
      };
      if const { stages_box::<[L; N]>() } {
        let mut acc: [L; N] = *<Self as Borrow<[L; N]>>::borrow(first);
        for value in iter {
          L::sum_assign_step::<N, $signed>(
            &mut acc,
            <Self as Borrow<[L; N]>>::borrow(value),
            bits,
            mode,
          );
        }
        return $build(L::ZERO, |out| out.copy_from_slice(&acc)).0;
      }
      let first_limbs: &[L; N] = <Self as Borrow<[L; N]>>::borrow(first);
      let mut pending = PendingLimbs::new(
        $build(L::ZERO, |out| out.copy_from_slice(first_limbs)).0,
        heap_storage!(@payload_mut shared),
      );
      for value in iter {
        L::sum_assign_step::<N, $signed>(
          pending.limbs_mut(),
          <Self as Borrow<[L; N]>>::borrow(value),
          bits,
          mode,
        );
      }
      pending.commit()
    }

    #[inline]
    #[track_caller]
    fn product_owned_bits<I: Iterator<Item = Self>>(
      iter: I,
      bits: u32,
      mode: AssignMode,
      token: Token,
    ) -> Self {
      L::product_fold_at_with::<N, $signed, _, _, Self>(
        iter,
        bits,
        mode,
        token.place(),
        || <Self as $core>::one_value(Token::new()),
        $zero,
        heap_storage!(@payload_mut shared),
      )
    }

    #[inline]
    #[track_caller]
    fn product_ref_bits<'a, I: Iterator<Item = &'a Self>>(
      iter: I,
      bits: u32,
      mode: AssignMode,
      token: Token,
    ) -> Self
    where
      Self: 'a,
    {
      L::product_fold_at_with::<N, $signed, _, _, Self>(
        iter.map(|v: &'a Self| <Self as Borrow<[L; N]>>::borrow(v)),
        bits,
        mode,
        token.place(),
        || <Self as $core>::one_value(Token::new()),
        $zero,
        heap_storage!(@payload_mut shared),
      )
    }
  };
}

#[cfg(any(feature = "std", feature = "alloc"))]
heap_storage!(
  Box,
  boxed_zero,
  boxed_build,
  in_place,
  [any(feature = "std", feature = "alloc")]
);
#[cfg(any(feature = "std", feature = "alloc"))]
heap_storage!(
  Rc,
  rc_zero,
  rc_build,
  shared,
  [any(feature = "std", feature = "alloc")]
);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
heap_storage!(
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
heap_storage!(
  TriompheArc,
  triomphe_zero,
  triomphe_build,
  shared,
  [all(feature = "triomphe", target_has_atomic = "ptr")]
);
