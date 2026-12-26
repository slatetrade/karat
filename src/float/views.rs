//! Views of slices and `Vec`s of bits as floats and back, without a copy.
//!
//! What must not compile stands here, each case below a twin that does. `f8e4m3` has the 8 bits of
//! its `u8`, and `f6e2m3` has 6:
//!
//! ```
//! let weights = karat::f8e4m3::from_bits_slice(&[0x1f_u8]);
//! ```
//!
//! ```compile_fail,E0599
//! let weights = karat::f6e2m3::from_bits_slice(&[0x1f_u8]);
//! ```
//!
//! `f80` has 80 bits, which fill ten bytes and do not fill its default storage, a `u128`:
//!
//! ```
//! use karat::{
//!   Float, X87,
//!   typenum::{U15, U64},
//! };
//!
//! let samples = Float::<U15, U64, X87, [u8; 10]>::from_bits_slice(&[[0_u8; 10]]);
//! ```
//!
//! ```compile_fail,E0599
//! use karat::{
//!   Float, X87,
//!   typenum::{U15, U64},
//! };
//!
//! let samples = Float::<U15, U64, X87, u128>::from_bits_slice(&[0_u128]);
//! ```

#[cfg(any(feature = "std", feature = "alloc"))]
use std::vec::Vec;

use super::{BinaryFormat, Float, FloatLayout, FloatRepr};
use crate::{FillsRepr, view};

impl<E, M, C, R> Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  <(E, M, C) as BinaryFormat>::Bits: FillsRepr<R>,
  R: FloatRepr,
{
  /// Views a slice of bits as a slice of floats, without a copy.
  ///
  /// Each element is the float that `from_bits` makes of it. It exists where the format fills its
  /// storage (see [Views](crate::Float#views)).
  ///
  /// ```
  /// use karat::bf16;
  ///
  /// const BITS: [u16; 3] = [0x3f80, 0xbf80, 0x7f80];
  /// const WEIGHTS: &[bf16] = bf16::from_bits_slice(&BITS);
  /// assert!(WEIGHTS[0] == bf16::ONE && WEIGHTS[1] == bf16::NEG_ONE);
  /// assert!(WEIGHTS[2].is_infinite());
  /// ```
  #[must_use]
  #[inline(always)]
  pub const fn from_bits_slice(bits: &[R]) -> &[Self] {
    view::from_slice(bits)
  }

  /// Views a mutable slice of bits as a mutable slice of floats, without a copy.
  ///
  /// It exists where the format fills its storage (see [Views](crate::Float#views)).
  ///
  /// ```
  /// use karat::bf16;
  ///
  /// let mut bits: [u16; 2] = [0x3f80, 0x0000];
  /// bf16::from_bits_slice_mut(&mut bits)[1] = bf16::NEG_ONE;
  /// assert_eq!(bits, [0x3f80, 0xbf80]);
  /// ```
  #[must_use]
  #[inline(always)]
  pub const fn from_bits_slice_mut(bits: &mut [R]) -> &mut [Self] {
    view::from_slice_mut(bits)
  }

  /// Views a slice of floats as the slice of their bits, without a copy.
  ///
  /// It exists where the format fills its storage (see [Views](crate::Float#views)).
  ///
  /// ```
  /// use karat::bf16;
  ///
  /// const WEIGHTS: [bf16; 2] = [bf16::ONE, bf16::MAX];
  /// const BITS: &[u16] = bf16::as_bits_slice(&WEIGHTS);
  /// assert_eq!(BITS, [0x3f80, 0x7f7f]);
  /// ```
  #[must_use]
  #[inline(always)]
  pub const fn as_bits_slice(floats: &[Self]) -> &[R] {
    view::as_inner_slice(floats)
  }

  /// Views a mutable slice of floats as the mutable slice of their bits, without a copy.
  ///
  /// It exists where the format fills its storage (see [Views](crate::Float#views)).
  ///
  /// ```
  /// use karat::bf16;
  ///
  /// let mut weights = [bf16::ONE, bf16::ZERO];
  /// bf16::as_bits_slice_mut(&mut weights)[1] = 0xbf80;
  /// assert!(weights[1] == bf16::NEG_ONE);
  /// ```
  #[must_use]
  #[inline(always)]
  pub const fn as_bits_slice_mut(floats: &mut [Self]) -> &mut [R] {
    view::as_inner_slice_mut(floats)
  }

  /// Converts a `Vec` of bits into a `Vec` of floats in place, without copying or allocating.
  ///
  /// It exists where the format fills its storage (see [Views](crate::Float#views)).
  ///
  /// ```
  /// use karat::bf16;
  ///
  /// let weights = bf16::from_bits_vec(vec![0x3f80, 0xbf80]);
  /// assert!(weights == [bf16::ONE, bf16::NEG_ONE]);
  /// ```
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[must_use]
  #[inline]
  pub fn from_bits_vec(bits: Vec<R>) -> Vec<Self> {
    view::from_vec(bits)
  }

  /// Converts a `Vec` of floats into the `Vec` of their bits in place, without copying or
  /// allocating.
  ///
  /// It exists where the format fills its storage (see [Views](crate::Float#views)).
  ///
  /// ```
  /// use karat::bf16;
  ///
  /// let bits = bf16::into_bits_vec(vec![bf16::ONE, bf16::NEG_ONE]);
  /// assert_eq!(bits, [0x3f80, 0xbf80]);
  /// ```
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[must_use]
  #[inline]
  pub fn into_bits_vec(floats: Vec<Self>) -> Vec<R> {
    view::into_inner_vec(floats)
  }
}
