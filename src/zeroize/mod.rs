//! Volatile memory zeroization (`zeroize` `1`, `no_std`) across karat's mutable inline and `Box`
//! storages.
//!
//! Because `zeroize` provides a blanket `impl<Z: DefaultIsZeroes> Zeroize for Z`, generic storage
//! types in karat implement [`Zeroize`] directly (rather than `DefaultIsZeroes`) so a single
//! coherent implementation covers every mutable inline storage (`u8`..`u128`, `i8`..`i128`,
//! `[L; N]`) and every mutable heap storage (`Box<[L; N]>`, wiped in place without reallocating or
//! dropping the `Box`). Any type implementing [`Zeroize`] automatically works with
//! `zeroize::Zeroizing<T>` for automatic zeroization on drop (`ZeroizeOnDrop`).
//!
//! # Excluded types
//!
//! - [`NonZeroUint`](crate::NonZeroUint) and [`NonZeroInt`](crate::NonZeroInt) intentionally do
//!   **not** implement [`Zeroize`] because all-zero bits violate their non-zero invariant.
//! - Shared immutable heap storages (`Rc`, `Arc`, and `triomphe::Arc`) intentionally do **not**
//!   implement [`Zeroize`] because other handles may read the shared allocation concurrently.
//!
//! # Working space and compiler stack-spill caveat
//!
//! When `std` or `alloc` is enabled alongside `zeroize`, temporary multi-limb working-space
//! buffers allocated by wide-integer operations (`*`, `/`, `%`, `pow`, `gcd`, `extended_gcd`,
//! `inv_ring`, `mul_redc`, `square_redc`, and [`ModularOps`](crate::ModularOps) such as
//! `pow_mod`, `inv_mod`, and `mul_mod`) are held in an RAII guard whose [`Drop`] volatile-zeroes
//! the buffer before deallocation on both normal return and panic unwind, with zero extra
//! allocations.
//!
//! Rust compilers may still spill intermediate values onto stack frames or retain copies in CPU
//! registers across moves or stack-only computations. For secret key material, prefer heap-backed
//! `Box<[u64; N]>` storages wrapped in `zeroize::Zeroizing<...>` and build with
//! `--cfg karat_work_stack="0"` so multi-limb arithmetic spills working space onto the
//! drop-zeroized heap buffer instead of stack scratch arrays.

use ::zeroize::Zeroize;

use crate::{
  BytesReprMut, Decimal, FixedBits, FixedBytes, FixedHash, Int, IntReprMut, MutableStorage,
  Rounded, Saturating, Scaled, Uint, UintReprMut, Wrapping,
  bytes::repr::BytesCoreMut,
  layout::{InPlace, Token},
  width::MutableRepr,
};

#[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
impl<B, R> Zeroize for Uint<B, R>
where
  R: UintReprMut,
{
  /// Securely zeroes all bits of `self` in place without reallocating.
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
  /// Securely zeroes all bits of `self` in place without reallocating.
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
  /// Securely zeroes all bits of `self` in place without reallocating.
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
  /// Securely zeroes all bytes and words of `self` in place without reallocating.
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
  /// Securely zeroes all bytes and words of `self` in place without reallocating.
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
  /// Securely zeroes the stored decimal coefficient in place without reallocating.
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
  /// Securely zeroes both the wrapped decimal value and its presentation scale.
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
  /// Securely zeroes the wrapped value in place.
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
  /// Securely zeroes the wrapped value in place.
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
  /// Securely zeroes the wrapped value in place.
  #[inline]
  fn zeroize(&mut self) {
    self.0.zeroize();
  }
}
