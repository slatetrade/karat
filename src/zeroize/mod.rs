//! `zeroize` (`1`, `no_std`) across karat's mutable inline and `Box` storages.
//!
//! Because `zeroize` provides a blanket `impl<Z: DefaultIsZeroes> Zeroize for Z`, generic storage
//! types in karat implement [`Zeroize`] directly (rather than `DefaultIsZeroes`) so a single
//! coherent implementation covers every mutable inline storage (`u8`..`u128`, `i8`..`i128`,
//! `[L; N]`) and every mutable heap storage (`Box<[L; N]>`, wiped in place without reallocating or
//! dropping the `Box`). Any type implementing [`Zeroize`] automatically works with
//! `zeroize::Zeroizing<T>` for automatic zeroization on drop (`ZeroizeOnDrop`).
//!
//! [`Float`] is `Copy` in every storage, and its default, `+0`, is all zeros. So it implements
//! [`DefaultIsZeroes`], and `zeroize` wipes a slice of floats too.
//!
//! # Excluded types
//!
//! - [`NonZeroUint`](crate::NonZeroUint) and [`NonZeroInt`](crate::NonZeroInt) intentionally do
//!   **not** implement [`Zeroize`] because all-zero bits violate their non-zero invariant.
//! - Shared immutable heap storages (`Rc`, `Arc`, and `triomphe::Arc`) intentionally do **not**
//!   implement [`Zeroize`] because other handles may read the shared allocation concurrently.
//!
//! # Working space
//!
//! A heap block that karat allocates for itself is an `int::work::WorkBuf`, which zeroes it before
//! it is freed. Nothing on the stack is zeroed: neither the working space that stays there, nor the
//! copies of operands, nor the results on their way to the caller.

#[cfg(any(feature = "std", feature = "alloc"))]
use std::boxed::Box;

use ::zeroize::{DefaultIsZeroes, Zeroize};
#[cfg(any(feature = "std", feature = "alloc"))]
use typenum::U1048576;
use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

#[cfg(any(feature = "std", feature = "alloc"))]
use crate::Growing;
use crate::{
  BytesReprMut, Decimal, DynamicDecimal, FixedBits, FixedBytes, FixedHash, Float, FloatLayout,
  FloatRepr, Int, IntReprMut, MutableStorage, Rounded, Saturating, Scaled, Uint, UintReprMut,
  Wrapping,
  decimal::dynamic_rows,
  layout::{Layout, Token},
  width::{Canonical, FillsRepr},
};

#[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
impl<B, R> Zeroize for Uint<B, R>
where
  R: UintReprMut,
{
  /// Zeroes all bits of `self` in place, without another allocation.
  #[inline]
  fn zeroize(&mut self) {
    self.repr.zeroize_repr(Token::new());
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
impl<B, R> Zeroize for Int<B, R>
where
  R: IntReprMut,
{
  /// Zeroes all bits of `self` in place, without another allocation.
  #[inline]
  fn zeroize(&mut self) {
    self.repr.zeroize_repr(Token::new());
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
impl<B, R> Zeroize for FixedBits<B, R>
where
  R: UintReprMut,
{
  /// Zeroes all bits of `self` in place, without another allocation.
  #[inline]
  fn zeroize(&mut self) {
    self.as_uint_mut().zeroize();
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
impl<B, R> Zeroize for FixedBytes<B, R>
where
  R: BytesReprMut,
{
  /// Zeroes all bytes of `self` in place, without another allocation.
  #[inline]
  fn zeroize(&mut self) {
    self.repr.zeroize_repr(Token::new());
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
impl<B, R> Zeroize for FixedHash<B, R>
where
  R: BytesReprMut,
{
  /// Zeroes all bytes of `self` in place, without another allocation.
  #[inline]
  fn zeroize(&mut self) {
    self.bytes.zeroize();
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
impl<I, F, R> Zeroize for Decimal<I, F, R>
where
  R: MutableStorage,
{
  /// Zeroes the stored coefficient in place, without another allocation.
  #[inline]
  fn zeroize(&mut self) {
    self.repr.zeroize_storage(Token::new());
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
impl<D> Zeroize for Scaled<D>
where
  D: Zeroize,
{
  /// Zeroes both the wrapped decimal value and its presentation scale.
  #[inline]
  fn zeroize(&mut self) {
    self.value_mut().zeroize();
    self.scale_mut().zeroize();
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
impl<D, P> Zeroize for Rounded<D, P>
where
  D: Zeroize,
{
  /// Zeroes the wrapped value in place.
  #[inline]
  fn zeroize(&mut self) {
    self.as_inner_mut().zeroize();
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
impl<T> Zeroize for Wrapping<T>
where
  T: Zeroize,
{
  /// Zeroes the wrapped value in place.
  #[inline]
  fn zeroize(&mut self) {
    self.0.zeroize();
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
impl<T> Zeroize for Saturating<T>
where
  T: Zeroize,
{
  /// Zeroes the wrapped value in place.
  #[inline]
  fn zeroize(&mut self) {
    self.0.zeroize();
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
impl<E, M, C, R> DefaultIsZeroes for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
}

macro_rules! zeroize_dynamic_natives {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
    impl<D> Zeroize for DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Zeroes the coefficient and scale in place.
      #[inline]
      fn zeroize(&mut self) {
        self.zeroize_parts();
      }
    }
  )+};
}

macro_rules! zeroize_dynamic_arrays {
  ($(
    $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
    $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
  )+) => {$(
    zeroize_dynamic_arrays!(@row $bound, $int, $limb, $n, $cap);
  )+};
  (@row layout, $int:ident, $limb:ident, $n:literal, $cap:ident) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
    impl<D, B> Zeroize for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
      /// Zeroes the coefficient and scale in place.
      #[inline]
      fn zeroize(&mut self) {
        self.zeroize_parts();
      }
    }
  };
  (@row cap, $int:ident, $limb:ident, $n:literal, $cap:ident) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
    impl<D, B> Zeroize for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      /// Zeroes the coefficient and scale in place.
      #[inline]
      fn zeroize(&mut self) {
        self.zeroize_parts();
      }
    }
  };
}

#[cfg(any(feature = "std", feature = "alloc"))]
macro_rules! zeroize_dynamic_boxes {
  ($(
    $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
    $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
  )+) => {$(
    zeroize_dynamic_boxes!(@row $bound, $int, $limb, $n, $cap);
  )+};
  (@row layout, $int:ident, $limb:ident, $n:literal, $cap:ident) => {
    #[cfg_attr(
      docsrs,
      doc(cfg(all(feature = "zeroize", any(feature = "std", feature = "alloc"))))
    )]
    impl<D, B> Zeroize for DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, Box<[$limb; $n]>>>,
    {
      /// Zeroes the boxed coefficient and scale in place without reallocating.
      #[inline]
      fn zeroize(&mut self) {
        self.zeroize_parts();
      }
    }
  };
  (@row cap, $int:ident, $limb:ident, $n:literal, $cap:ident) => {
    #[cfg_attr(
      docsrs,
      doc(cfg(all(feature = "zeroize", any(feature = "std", feature = "alloc"))))
    )]
    impl<D, B> Zeroize for DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      /// Zeroes the boxed coefficient and scale in place without reallocating.
      #[inline]
      fn zeroize(&mut self) {
        self.zeroize_parts();
      }
    }
  };
}

dynamic_rows!(@natives zeroize_dynamic_natives);
dynamic_rows!(@arrays zeroize_dynamic_arrays);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays zeroize_dynamic_boxes);

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "zeroize", any(feature = "std", feature = "alloc"))))
)]
impl Zeroize for Growing {
  /// Wipes all initialized coefficient words (including reserve capacity) and metadata in place.
  #[inline]
  fn zeroize(&mut self) {
    self.zeroize_all();
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "zeroize", any(feature = "std", feature = "alloc"))))
)]
impl<D> Zeroize for DynamicDecimal<D, Growing>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Wipes the growing coefficient words, metadata, and scale in place.
  #[inline]
  fn zeroize(&mut self) {
    self.zeroize_parts();
  }
}
