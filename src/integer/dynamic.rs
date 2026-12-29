//! Crate-private helpers and exact integer endpoints supporting
//! [`DynamicDecimal`](crate::DynamicDecimal).

#[cfg(any(feature = "std", feature = "alloc"))]
use std::boxed::Box;

#[cfg(any(feature = "std", feature = "alloc"))]
use super::{Int, Uint};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::{
  layout::Token,
  width::{ArrayLimb, ArrayRepr, FillsRepr, IntCore, UintCore},
};

#[cfg(any(feature = "std", feature = "alloc"))]
impl<B, L, const N: usize> Int<B, Box<[L; N]>>
where
  B: FillsRepr<[L; N]>,
  L: ArrayLimb,
  [L; N]: ArrayRepr,
{
  /// Copies already validated limbs into this boxed integer's existing allocation in place.
  #[inline]
  pub(crate) fn store_checked(&mut self, limbs: &[L; N]) {
    self.repr.set_inline(limbs, Token::new());
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<B, L, const N: usize> Uint<B, Box<[L; N]>>
where
  B: FillsRepr<[L; N]>,
  L: ArrayLimb,
  [L; N]: ArrayRepr,
{
  /// Copies already validated limbs into this boxed integer's existing allocation in place.
  #[inline]
  pub(crate) fn store_checked(&mut self, limbs: &[L; N]) {
    self.repr.set_inline(limbs, Token::new());
  }
}
