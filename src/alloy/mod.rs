//! `alloy-primitives` (`1`, `no_std` + `alloc`, `target_has_atomic = "ptr"`) lossless bidirectional
//! `From` conversions across all inline and heap storages.
//!
//! - [`Uint<B, R>`](Uint) <-> `alloy_primitives::Uint<BITS, LIMBS>`
//! - [`Int<B, R>`](Int) <-> `alloy_primitives::Signed<BITS, LIMBS>`
//! - [`FixedBits<B, R>`](FixedBits) <-> `alloy_primitives::ruint::Bits<BITS, LIMBS>`
//! - [`FixedBytes<B, R>`](FixedBytes) <-> `alloy_primitives::FixedBytes<N>` (including
//!   `karat::web3::Selector` <-> `alloy_primitives::Selector` and `karat::web3::BlockNonce` <->
//!   `alloy_primitives::B64`)
//! - [`FixedHash<B, R>`](FixedHash) <-> `alloy_primitives::FixedBytes<N>`
//! - `FixedHash<U160, R>` (`H160` / `karat::web3::Address`) <-> `alloy_primitives::Address`
//! - `FixedBytes<U2048, R>` (`B2048` / `karat::web3::Bloom` / `karat::web3::BoxedBloom`) <->
//!   `alloy_primitives::Bloom`

use core::ops::{Add, Shr};

use ::alloy_primitives::{self as alloy, ruint::Bits as AlloyBits};
use typenum::{B1, Const, IsEqual, Shright, Sum, ToUInt, U, U6, U63, U160, U2048};

use crate::{
  BytesRepr, FillsBytes, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedHash, Int, IntRepr, Uint,
  UintRepr, layout::Token,
};

// ============================================================================
// `Uint`, `Int`, and `FixedBits`
// ============================================================================

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr")))
)]
impl<B, R, const BITS: usize, const LIMBS: usize> From<alloy::Uint<BITS, LIMBS>> for Uint<B, R>
where
  B: FitsBits<R> + IsEqual<U<BITS>, Output = B1> + Add<U63>,
  R: UintRepr,
  Const<BITS>: ToUInt,
  Const<LIMBS>: ToUInt,
  Sum<B, U63>: Shr<U6>,
  Shright<Sum<B, U63>, U6>: IsEqual<U<LIMBS>, Output = B1>,
{
  #[inline]
  fn from(value: alloy::Uint<BITS, LIMBS>) -> Self {
    let limbs = value.as_limbs();
    Self::wrap(R::from_words(
      |i| limbs.get(i).copied().unwrap_or(0),
      B::U32,
      Token::new(),
    ))
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr")))
)]
impl<B, R, const BITS: usize, const LIMBS: usize> From<Uint<B, R>> for alloy::Uint<BITS, LIMBS>
where
  B: FitsBits<R> + IsEqual<U<BITS>, Output = B1> + Add<U63>,
  R: UintRepr,
  Const<BITS>: ToUInt,
  Const<LIMBS>: ToUInt,
  Sum<B, U63>: Shr<U6>,
  Shright<Sum<B, U63>, U6>: IsEqual<U<LIMBS>, Output = B1>,
{
  #[inline]
  fn from(value: Uint<B, R>) -> Self {
    let limbs = core::array::from_fn::<u64, LIMBS, _>(|i| value.repr.word(i, Token::new()));
    Self::from_limbs(limbs)
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr")))
)]
impl<B, R, const BITS: usize, const LIMBS: usize> From<alloy::Signed<BITS, LIMBS>> for Int<B, R>
where
  B: FitsBits<R> + IsEqual<U<BITS>, Output = B1> + Add<U63>,
  R: IntRepr,
  Const<BITS>: ToUInt,
  Const<LIMBS>: ToUInt,
  Sum<B, U63>: Shr<U6>,
  Shright<Sum<B, U63>, U6>: IsEqual<U<LIMBS>, Output = B1>,
{
  #[inline]
  fn from(value: alloy::Signed<BITS, LIMBS>) -> Self {
    // `alloy_primitives::Signed` stores the low `BITS` two's-complement bits with zero-padded high
    // bits above `BITS`; `IntCore::from_words` sign-extends from bit `BITS - 1` into `R`.
    let limbs = value.as_limbs();
    Self::wrap(R::from_words(
      |i| limbs.get(i).copied().unwrap_or(0),
      B::U32,
      Token::new(),
    ))
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr")))
)]
impl<B, R, const BITS: usize, const LIMBS: usize> From<Int<B, R>> for alloy::Signed<BITS, LIMBS>
where
  B: FitsBits<R> + IsEqual<U<BITS>, Output = B1> + Add<U63>,
  R: IntRepr,
  Const<BITS>: ToUInt,
  Const<LIMBS>: ToUInt,
  Sum<B, U63>: Shr<U6>,
  Shright<Sum<B, U63>, U6>: IsEqual<U<LIMBS>, Output = B1>,
{
  #[inline]
  fn from(value: Int<B, R>) -> Self {
    // `IntCore::word` sign-extends negative values above `BITS`, whereas `Signed::from_limbs`
    // requires bits above `BITS` in the top limb to be zero.
    let mut limbs = core::array::from_fn::<u64, LIMBS, _>(|i| value.repr.word(i, Token::new()));
    if let Some(last) = limbs.last_mut() {
      *last &= alloy::Uint::<BITS, LIMBS>::MASK;
    }
    Self::from_limbs(limbs)
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr")))
)]
impl<B, R, const BITS: usize, const LIMBS: usize> From<AlloyBits<BITS, LIMBS>> for FixedBits<B, R>
where
  B: FitsBits<R> + IsEqual<U<BITS>, Output = B1> + Add<U63>,
  R: UintRepr,
  Const<BITS>: ToUInt,
  Const<LIMBS>: ToUInt,
  Sum<B, U63>: Shr<U6>,
  Shright<Sum<B, U63>, U6>: IsEqual<U<LIMBS>, Output = B1>,
{
  #[inline]
  fn from(value: AlloyBits<BITS, LIMBS>) -> Self {
    Self::from_uint(Uint::from(value.into_inner()))
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr")))
)]
impl<B, R, const BITS: usize, const LIMBS: usize> From<FixedBits<B, R>> for AlloyBits<BITS, LIMBS>
where
  B: FitsBits<R> + IsEqual<U<BITS>, Output = B1> + Add<U63>,
  R: UintRepr,
  Const<BITS>: ToUInt,
  Const<LIMBS>: ToUInt,
  Sum<B, U63>: Shr<U6>,
  Shright<Sum<B, U63>, U6>: IsEqual<U<LIMBS>, Output = B1>,
{
  #[inline]
  fn from(value: FixedBits<B, R>) -> Self {
    // The path names the trait: `Uint` has a function `from` of its own, for other types.
    Self::from(<alloy::Uint<BITS, LIMBS> as From<_>>::from(
      value.into_uint(),
    ))
  }
}

// ============================================================================
// `FixedBytes`, `FixedHash`, `Address`, and `Bloom`
// ============================================================================

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr")))
)]
impl<B, R, const N: usize> From<alloy::FixedBytes<N>> for FixedBytes<B, R>
where
  B: FitsBytes<R> + FillsBytes<[u8; N]>,
  R: BytesRepr,
{
  #[inline]
  fn from(value: alloy::FixedBytes<N>) -> Self {
    Self::wrap(R::from_be_slice(&value.0, 0, Token::new()))
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr")))
)]
impl<B, R, const N: usize> From<FixedBytes<B, R>> for alloy::FixedBytes<N>
where
  B: FitsBytes<R> + FillsBytes<[u8; N]>,
  R: BytesRepr,
{
  #[inline]
  fn from(value: FixedBytes<B, R>) -> Self {
    let mut out = [0u8; N];
    value.repr.write_be_bytes(&mut out, Token::new());
    Self(out)
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr")))
)]
impl<B, R, const N: usize> From<alloy::FixedBytes<N>> for FixedHash<B, R>
where
  B: FitsBytes<R> + FillsBytes<[u8; N]>,
  R: BytesRepr,
{
  #[inline]
  fn from(value: alloy::FixedBytes<N>) -> Self {
    Self::from_fixed_bytes(FixedBytes::from(value))
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr")))
)]
impl<B, R, const N: usize> From<FixedHash<B, R>> for alloy::FixedBytes<N>
where
  B: FitsBytes<R> + FillsBytes<[u8; N]>,
  R: BytesRepr,
{
  #[inline]
  fn from(value: FixedHash<B, R>) -> Self {
    Self::from(value.into_fixed_bytes())
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr")))
)]
impl<R> From<alloy::Address> for FixedHash<U160, R>
where
  U160: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn from(value: alloy::Address) -> Self {
    Self::from_fixed_bytes(FixedBytes::from(value.0))
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr")))
)]
impl<R> From<FixedHash<U160, R>> for alloy::Address
where
  U160: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn from(value: FixedHash<U160, R>) -> Self {
    Self(alloy::FixedBytes::from(value.into_fixed_bytes()))
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr")))
)]
impl<R> From<alloy::Bloom> for FixedBytes<U2048, R>
where
  U2048: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn from(value: alloy::Bloom) -> Self {
    Self::from(value.0)
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr")))
)]
impl<R> From<FixedBytes<U2048, R>> for alloy::Bloom
where
  U2048: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn from(value: FixedBytes<U2048, R>) -> Self {
    Self(alloy::FixedBytes::from(value))
  }
}
