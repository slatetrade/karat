//! Heap-backed [`DynamicDecimal`] storages (`Box`, `Rc`, `Arc`, and `triomphe::Arc`) over full
//! `u32` and `u64` limb arrays through 1024 bits.
//!
//! Validation runs on borrowed limbs via [`ArrayInteger::as_limbs`] before any allocation is
//! constructed, and [`VariableScale::from_parts`] retains the caller's allocation on success.

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;

#[cfg(any(
  feature = "borsh",
  feature = "parity-scale-codec",
  feature = "rkyv",
  feature = "rand"
))]
use super::storage::{read_limbs_u32, read_limbs_u64, write_limbs_u32, write_limbs_u64};
use super::{
  DynamicDecimal, DynamicDecimalError, VariableScale,
  rows::{RowDigits, dynamic_array_shapes, row_op},
  storage::{
    finish_u128, load_small_u32, load_small_u64, unit_u32, unit_u64, validate_b32, validate_b64,
    variable_scale_body,
  },
  traits::sealed,
};
#[cfg(feature = "rkyv")]
use super::{
  format::{write_b32, write_b64, write_u128},
  order::{cmp_b32, cmp_b64, cmp_u128, hash_key_b32, hash_key_b64, hash_key_u128},
  storage::read_archive_scale,
};
#[cfg(feature = "parity-scale-codec")]
use crate::width::UintCore;
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::width::{ArrayLimb, ArrayRepr};
use crate::{
  Int, Uint, int,
  integer::{ArrayInteger, FromLimbs},
  width::FillsRepr,
};

macro_rules! impl_heap_dynamic {
  (
    $pointer:ident, [$cfg:meta];
    $($sign:ident, $int:ident, $limb:ident, $mod:ident;)+
  ) => {$(
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      /// Maximum number of decimal coefficient digits, including trailing zeros.
      pub const DIGITS: u32 =
        <D as RowDigits<$int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>>>::DIGITS;

      /// Whether negative numbers are representable in this storage.
      pub const SIGNED: bool = row_op!(@is_signed $sign);

      /// Largest representable coefficient magnitude for 128-bit and narrower storages.
      pub(super) const MAX_SMALL: u128 = if core::mem::size_of::<[$limb; N]>() <= 16 {
        int::u128::max_magnitude(Self::DIGITS)
      } else {
        0
      };

      /// Largest representable coefficient magnitude for storages wider than 128 bits.
      pub(super) const MAX_WIDE: [$limb; N] = if core::mem::size_of::<[$limb; N]>() > 16 {
        int::unsigned::$mod::max_magnitude(Self::DIGITS)
      } else {
        [0; N]
      };

      /// Returns `0` at scale `0`, allocating the heap coefficient once.
      #[must_use]
      #[inline]
      pub fn zero() -> Self {
        Self::from_valid_parts(
          <$int<B, $pointer<[$limb; N]>> as FromLimbs>::from_limbs([0; N]),
          0,
        )
      }

      /// Returns `1` at scale `0`, allocating the heap coefficient once.
      #[must_use]
      #[inline]
      pub fn one() -> Self {
        Self::from_valid_parts(
          <$int<B, $pointer<[$limb; N]>> as FromLimbs>::from_limbs(impl_heap_dynamic!(@unit $limb)),
          0,
        )
      }

      /// Checks that `|coefficient| <= 10^DIGITS - 1` and retains `coefficient` (including its heap
      /// allocation) paired with `scale`.
      ///
      /// Zero retains `scale` and has no sign.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] if `|coefficient|` exceeds `10^DIGITS - 1`,
      /// without allocating.
      #[inline]
      pub fn from_parts(
        coefficient: $int<B, $pointer<[$limb; N]>>,
        scale: i32,
      ) -> Result<Self, DynamicDecimalError> {
        let limbs = <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&coefficient);
        let checked_scale = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (negative, magnitude) =
            impl_heap_dynamic!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          finish_u128(negative, magnitude, scale as i64, Self::SIGNED, Self::MAX_SMALL)
            .map(|(_, _, checked_scale)| checked_scale)?
        } else {
          impl_heap_dynamic!(@validate_wide $mod, Self::SIGNED, limbs, scale, &Self::MAX_WIDE)?
        };
        Ok(Self::from_valid_parts(coefficient, checked_scale))
      }

      /// Consumes `self` and moves `(coefficient, scale)` out without cloning or reallocating.
      #[must_use]
      #[inline]
      pub fn into_parts(self) -> ($int<B, $pointer<[$limb; N]>>, i32) {
        (self.coefficient, self.scale)
      }

      /// Returns `true` if the value is zero at any scale.
      #[must_use]
      #[inline]
      pub fn is_zero(&self) -> bool {
        let limbs = <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&self.coefficient);
        int::unsigned::$mod::is_zero(limbs)
      }

      /// Returns `true` if the value is strictly less than zero.
      #[must_use]
      #[inline]
      pub fn is_negative(&self) -> bool {
        impl_heap_dynamic!(@is_negative $sign, $int, $pointer, $limb, $mod, &self.coefficient)
      }

      /// Returns `true` if the value is strictly greater than zero.
      #[must_use]
      #[inline]
      pub fn is_positive(&self) -> bool {
        let limbs = <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&self.coefficient);
        impl_heap_dynamic!(@is_positive $sign, $mod, limbs)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> Default for DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      /// Returns `0` at scale `0`.
      #[inline]
      fn default() -> Self {
        Self::zero()
      }
    }

    impl<D, B, const N: usize> sealed::Sealed for DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      #[cfg(feature = "borsh")]
      #[inline]
      fn borsh_serialize_row<W: ::borsh::io::Write>(&self, writer: &mut W) -> ::borsh::io::Result<()> {
        crate::borsh::dynamic::serialize_fixed(self, writer)
      }

      #[cfg(feature = "borsh")]
      #[inline]
      fn borsh_deserialize_row<Rd: ::borsh::io::Read>(reader: &mut Rd) -> ::borsh::io::Result<Self> {
        crate::borsh::dynamic::deserialize_fixed(reader)
      }

      #[cfg(feature = "parity-scale-codec")]
      #[inline]
      fn scale_fixed_size() -> Option<usize> {
        Some(<Self as sealed::FixedRow>::COEFF_BYTES + 4)
      }

      #[cfg(feature = "parity-scale-codec")]
      #[inline]
      fn scale_encoded_size(&self) -> usize {
        <Self as sealed::FixedRow>::COEFF_BYTES + 4
      }

      #[cfg(feature = "parity-scale-codec")]
      #[inline]
      fn scale_encode_to<O: ::parity_scale_codec::Output + ?Sized>(&self, out: &mut O) {
        crate::scale::dynamic::encode_to_fixed(self, out);
      }

      #[cfg(feature = "parity-scale-codec")]
      #[inline]
      fn scale_using_encoded<T, F: FnOnce(&[u8]) -> T>(&self, f: F) -> T {
        crate::scale::dynamic::using_encoded_fixed(self, f)
      }

      #[cfg(feature = "parity-scale-codec")]
      #[inline]
      fn scale_decode_row<I: ::parity_scale_codec::Input>(
        input: &mut I,
      ) -> Result<Self, ::parity_scale_codec::Error> {
        crate::scale::dynamic::decode_fixed(input)
      }

      #[cfg(feature = "rand")]
      #[inline]
      fn rand_span(
        low: &Self,
        high: &Self,
        inclusive: bool,
      ) -> Result<(Self, $int<B, $pointer<[$limb; N]>>, u32), ::rand::distr::uniform::Error> {
        crate::rand::dynamic::span_fixed(low, high, inclusive)
      }

      #[cfg(feature = "rand")]
      #[inline]
      fn rand_sample<RngT: ::rand::Rng + ?Sized>(
        low: &Self,
        span: &$int<B, $pointer<[$limb; N]>>,
        span_bits: u32,
        rng: &mut RngT,
      ) -> Self {
        crate::rand::dynamic::sample_fixed(low, span, span_bits, rng)
      }

      #[cfg(feature = "rand")]
      #[inline]
      fn rand_sample_single<RngT: ::rand::Rng + ?Sized>(
        low: &Self,
        high: &Self,
        inclusive: bool,
        rng: &mut RngT,
      ) -> Result<Self, ::rand::distr::uniform::Error> {
        crate::rand::dynamic::sample_single_fixed(low, high, inclusive, rng)
      }
    }

    #[cfg(any(
      feature = "postgres-types",
      feature = "borsh",
      feature = "parity-scale-codec",
      feature = "rkyv",
      feature = "rand"
    ))]
    impl<D, B, const N: usize> sealed::FixedRow for DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      #[cfg(any(
        feature = "borsh",
        feature = "parity-scale-codec",
        feature = "rkyv",
        feature = "rand"
      ))]
      const COEFF_BYTES: usize = core::mem::size_of::<[$limb; N]>();

      #[cfg(feature = "parity-scale-codec")]
      const HEAP_BYTES: Option<usize> = <$pointer<[$limb; N]> as UintCore>::HEAP_BYTES;

      #[cfg(feature = "rkyv")]
      type ArchiveLen = <D as RowDigits<$int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>>>::WireLen;

      #[cfg(any(
        feature = "borsh",
        feature = "parity-scale-codec",
        feature = "rkyv",
        feature = "rand"
      ))]
      #[inline]
      fn write_coeff_le(&self, dst: &mut [u8]) {
        let limbs = <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&self.coefficient);
        impl_heap_dynamic!(@write_limbs $limb, limbs, dst);
      }

      #[cfg(any(feature = "borsh", feature = "parity-scale-codec", feature = "rkyv"))]
      #[inline]
      fn validate_coeff_le(bytes: &[u8]) -> Result<(), DynamicDecimalError> {
        if bytes.len() != Self::COEFF_BYTES {
          return Err(DynamicDecimalError::OutOfRange);
        }
        let limbs = impl_heap_dynamic!(@read_limbs $limb, bytes);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (negative, magnitude) =
            impl_heap_dynamic!(@load_small $limb, Self::SIGNED, &limbs, B::U32);
          finish_u128(negative, magnitude, 0, Self::SIGNED, Self::MAX_SMALL).map(|_| ())
        } else {
          impl_heap_dynamic!(@validate_wide $mod, Self::SIGNED, &limbs, 0, &Self::MAX_WIDE)
            .map(|_| ())
        }
      }

      #[cfg(any(
        feature = "borsh",
        feature = "parity-scale-codec",
        feature = "rkyv",
        feature = "rand"
      ))]
      #[inline]
      fn from_validated_coeff_le(bytes: &[u8], scale: i32) -> Self {
        let limbs = impl_heap_dynamic!(@read_limbs $limb, bytes);
        Self::from_valid_parts(
          <$int<B, $pointer<[$limb; N]>> as FromLimbs>::from_limbs(limbs),
          scale,
        )
      }

      #[cfg(feature = "rand")]
      #[inline]
      fn raw_repr_from_le(bytes: &[u8]) -> $int<B, $pointer<[$limb; N]>> {
        let limbs = impl_heap_dynamic!(@read_limbs $limb, bytes);
        <$int<B, $pointer<[$limb; N]>> as FromLimbs>::from_limbs(limbs)
      }

      #[cfg(feature = "rand")]
      #[inline]
      fn raw_repr_to_le(repr: &$int<B, $pointer<[$limb; N]>>, dst: &mut [u8]) {
        let limbs = <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(repr);
        impl_heap_dynamic!(@write_limbs $limb, limbs, dst);
      }

      #[cfg(feature = "rkyv")]
      #[inline]
      fn cmp_archive_fields(a: &[u8], b: &[u8]) -> core::cmp::Ordering {
        let la = impl_heap_dynamic!(@read_limbs $limb, a);
        let sa = read_archive_scale(a);
        let lb = impl_heap_dynamic!(@read_limbs $limb, b);
        let sb = read_archive_scale(b);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (an, am) = impl_heap_dynamic!(@load_small $limb, Self::SIGNED, &la, B::U32);
          let (bn, bm) = impl_heap_dynamic!(@load_small $limb, Self::SIGNED, &lb, B::U32);
          cmp_u128(an, am, sa, bn, bm, sb, Self::DIGITS)
        } else {
          impl_heap_dynamic!(@cmp_wide $mod, Self::SIGNED, &la, sa, &lb, sb, Self::DIGITS)
        }
      }

      #[cfg(feature = "rkyv")]
      #[inline]
      fn cmp_archive_value(a: &[u8], b: &Self) -> core::cmp::Ordering {
        let la = impl_heap_dynamic!(@read_limbs $limb, a);
        let sa = read_archive_scale(a);
        let lb = <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&b.coefficient);
        let sb = b.scale;
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (an, am) = impl_heap_dynamic!(@load_small $limb, Self::SIGNED, &la, B::U32);
          let (bn, bm) = impl_heap_dynamic!(@load_small $limb, Self::SIGNED, lb, B::U32);
          cmp_u128(an, am, sa, bn, bm, sb, Self::DIGITS)
        } else {
          impl_heap_dynamic!(@cmp_wide $mod, Self::SIGNED, &la, sa, lb, sb, Self::DIGITS)
        }
      }

      #[cfg(feature = "rkyv")]
      #[inline]
      fn hash_archive_field<H: core::hash::Hasher>(bytes: &[u8], state: &mut H) {
        let limbs = impl_heap_dynamic!(@read_limbs $limb, bytes);
        let scale = read_archive_scale(bytes);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag) = impl_heap_dynamic!(@load_small $limb, Self::SIGNED, &limbs, B::U32);
          hash_key_u128(neg, mag, scale, state);
        } else {
          impl_heap_dynamic!(@hash_wide $mod, Self::SIGNED, &limbs, scale, state);
        }
      }

      #[cfg(feature = "rkyv")]
      #[inline]
      fn fmt_archive_field(
        bytes: &[u8],
        debug: bool,
        f: &mut core::fmt::Formatter<'_>,
      ) -> core::fmt::Result {
        let limbs = impl_heap_dynamic!(@read_limbs $limb, bytes);
        let scale = read_archive_scale(bytes);
        if debug {
          let coeff = $int::<B, [$limb; N]>::from_limbs(limbs);
          f.debug_struct("DynamicDecimal")
            .field("coefficient", &coeff)
            .field("scale", &scale)
            .finish()
        } else if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag) = impl_heap_dynamic!(@load_small $limb, Self::SIGNED, &limbs, B::U32);
          write_u128(f, neg, mag, scale, None)
        } else {
          impl_heap_dynamic!(@write_wide $mod, f, Self::SIGNED, &limbs, scale, None)
        }
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> VariableScale for DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      variable_scale_body!($int<B, $pointer<[$limb; N]>>);
    }
  )+};
  (@unit u32) => {
    unit_u32::<N>()
  };
  (@unit u64) => {
    unit_u64::<N>()
  };
  (@write_limbs u32, $limbs:expr, $dst:expr) => {
    write_limbs_u32($limbs, $dst)
  };
  (@write_limbs u64, $limbs:expr, $dst:expr) => {
    write_limbs_u64($limbs, $dst)
  };
  (@read_limbs u32, $bytes:expr) => {
    read_limbs_u32::<N>($bytes)
  };
  (@read_limbs u64, $bytes:expr) => {
    read_limbs_u64::<N>($bytes)
  };
  (@load_small u32, $signed:expr, $limbs:expr, $bits:expr) => {
    load_small_u32($signed, $limbs, $bits)
  };
  (@load_small u64, $signed:expr, $limbs:expr, $bits:expr) => {
    load_small_u64($signed, $limbs, $bits)
  };
  (@validate_wide b32, $signed:expr, $limbs:expr, $scale:expr, $max:expr) => {
    validate_b32($signed, $limbs, $scale, $max)
  };
  (@validate_wide b64, $signed:expr, $limbs:expr, $scale:expr, $max:expr) => {
    validate_b64($signed, $limbs, $scale, $max)
  };
  (@cmp_wide b32, $signed:expr, $lhs:expr, $ls:expr, $rhs:expr, $rs:expr, $digits:expr) => {
    cmp_b32::<N>($signed, $lhs, $ls, $rhs, $rs, $digits)
  };
  (@cmp_wide b64, $signed:expr, $lhs:expr, $ls:expr, $rhs:expr, $rs:expr, $digits:expr) => {
    cmp_b64::<N>($signed, $lhs, $ls, $rhs, $rs, $digits)
  };
  (@hash_wide b32, $signed:expr, $limbs:expr, $scale:expr, $state:expr) => {
    hash_key_b32::<N, _>($signed, $limbs, $scale, $state)
  };
  (@hash_wide b64, $signed:expr, $limbs:expr, $scale:expr, $state:expr) => {
    hash_key_b64::<N, _>($signed, $limbs, $scale, $state)
  };
  (@write_wide b32, $f:expr, $signed:expr, $limbs:expr, $scale:expr, $marker:expr) => {
    write_b32::<N>($f, $signed, $limbs, $scale, $marker)
  };
  (@write_wide b64, $f:expr, $signed:expr, $limbs:expr, $scale:expr, $marker:expr) => {
    write_b64::<N>($f, $signed, $limbs, $scale, $marker)
  };
  (@is_negative signed, $int:ident, $pointer:ident, $limb:ident, $mod:ident, $coeff:expr) => {
    int::signed::$mod::is_negative(
      <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs($coeff),
    )
  };
  (@is_negative unsigned, $_int:ident, $_pointer:ident, $_limb:ident, $_mod:ident, $_coeff:expr) => {
    false
  };
  (@is_positive signed, $mod:ident, $limbs:expr) => {
    int::signed::$mod::is_positive($limbs)
  };
  (@is_positive unsigned, $mod:ident, $limbs:expr) => {
    !int::unsigned::$mod::is_zero($limbs)
  };
}

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_dynamic, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_dynamic, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_dynamic,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_dynamic,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);

#[cfg(any(feature = "std", feature = "alloc"))]
impl<D, B, L, const N: usize> DynamicDecimal<D, Int<B, Box<[L; N]>>>
where
  B: FillsRepr<[L; N]>,
  L: ArrayLimb,
  [L; N]: ArrayRepr,
{
  /// Overwrites this boxed decimal's limbs and scale in place with already validated parts.
  #[inline]
  pub(super) fn store_valid_parts(&mut self, limbs: &[L; N], scale: i32) {
    self.coefficient.store_checked(limbs);
    self.scale = scale;
  }

  /// Reuses `self`'s boxed allocation to publish already validated limbs and scale.
  #[inline]
  pub(super) fn reuse_valid_parts(self, limbs: [L; N], scale: i32) -> Self {
    let mut boxed: Box<[L; N]> = self.coefficient.into();
    *boxed = limbs;
    Self::from_valid_parts(Int::from(boxed), scale)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<D, B, L, const N: usize> DynamicDecimal<D, Uint<B, Box<[L; N]>>>
where
  B: FillsRepr<[L; N]>,
  L: ArrayLimb,
  [L; N]: ArrayRepr,
{
  /// Overwrites this boxed decimal's limbs and scale in place with already validated parts.
  #[inline]
  pub(super) fn store_valid_parts(&mut self, limbs: &[L; N], scale: i32) {
    self.coefficient.store_checked(limbs);
    self.scale = scale;
  }

  /// Reuses `self`'s boxed allocation to publish already validated limbs and scale.
  #[inline]
  pub(super) fn reuse_valid_parts(self, limbs: [L; N], scale: i32) -> Self {
    let mut boxed: Box<[L; N]> = self.coefficient.into();
    *boxed = limbs;
    Self::from_valid_parts(Uint::from(boxed), scale)
  }
}

/// Boxed dynamic decimals own heap storage and therefore do not implement `Copy`.
///
/// ```
/// use karat::{
///   DynamicDecimal, Int,
///   typenum::{U76, U256},
/// };
///
/// let value = DynamicDecimal::<U76, Int<U256, Box<[u64; 4]>>>::zero();
/// assert!(value.is_zero());
/// ```
///
/// ```compile_fail,E0277
/// use karat::{
///   DynamicDecimal, Int,
///   typenum::{U76, U256},
/// };
///
/// fn assert_copy<T: Copy>(_: T) {}
///
/// let value = DynamicDecimal::<U76, Int<U256, Box<[u64; 4]>>>::zero();
/// assert_copy(value);
/// ```
#[cfg(all(doctest, any(feature = "std", feature = "alloc")))]
mod boxed_not_copy {}
