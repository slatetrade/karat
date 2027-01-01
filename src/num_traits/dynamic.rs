//! `num-traits` implementations for [`DynamicDecimal`].
//!
//! Exposes only the traits whose algebraic contracts hold for bounded variable-scale decimals:
//! multiplicative identity ([`One`], and [`ConstOne`] for inline storages) and exact checked
//! operations ([`CheckedAdd`], [`CheckedSub`], [`CheckedMul`], [`CheckedRem`], plus [`CheckedNeg`]
//! on signed rows).
//!
//! [`Zero`](::num_traits::Zero) and [`ConstZero`](::num_traits::ConstZero) are intentionally
//! omitted: adding `0 @ 0` to `1 @ -3` in a 2-digit type requires coefficient `1000`, so zero does
//! not satisfy the additive identity law across scales. Checked division, `Num`, `Signed`,
//! saturating arithmetic, implicit rounding, and primitive casts are likewise omitted.

use core::ops::{Add, Mul, Neg, Rem, Sub};

use ::num_traits::{CheckedAdd, CheckedMul, CheckedNeg, CheckedRem, CheckedSub, ConstOne, One};

use crate::{ConstVariableScale, DynamicDecimal, VariableScale, decimal::DynamicSealed};

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D, R> One for DynamicDecimal<D, R>
where
  Self: VariableScale + Mul<Output = Self>,
{
  /// Returns `1` at scale `0`, the multiplicative identity across all scales.
  #[inline]
  fn one() -> Self {
    <Self as VariableScale>::one()
  }

  /// Tells whether the value is `1` at any scale.
  #[inline]
  fn is_one(&self) -> bool
  where
    Self: PartialEq,
  {
    <Self as DynamicSealed>::is_one_row(self)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D, R> ConstOne for DynamicDecimal<D, R>
where
  Self: ConstVariableScale + Mul<Output = Self>,
{
  const ONE: Self = <Self as ConstVariableScale>::ONE;
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D, R> CheckedAdd for DynamicDecimal<D, R>
where
  Self: VariableScale + Add<Output = Self>,
{
  /// Computes the exact sum `self + v` at `max(self.scale(), v.scale())`, or `None` on overflow.
  #[inline]
  fn checked_add(&self, v: &Self) -> Option<Self> {
    <Self as VariableScale>::checked_add(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D, R> CheckedSub for DynamicDecimal<D, R>
where
  Self: VariableScale + Sub<Output = Self>,
{
  /// Computes the exact difference `self - v` at `max(self.scale(), v.scale())`, or `None` on
  /// sign or capacity failure.
  #[inline]
  fn checked_sub(&self, v: &Self) -> Option<Self> {
    <Self as VariableScale>::checked_sub(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D, R> CheckedMul for DynamicDecimal<D, R>
where
  Self: VariableScale + Mul<Output = Self>,
{
  /// Computes the exact product `self * v` at `self.scale() + v.scale()`, or `None` on scale or
  /// capacity failure.
  #[inline]
  fn checked_mul(&self, v: &Self) -> Option<Self> {
    <Self as VariableScale>::checked_mul(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D, R> CheckedRem for DynamicDecimal<D, R>
where
  Self: VariableScale + Rem<Output = Self>,
{
  /// Computes the exact truncating remainder `self % v` at `max(self.scale(), v.scale())`, or
  /// `None` when `v` is zero.
  #[inline]
  fn checked_rem(&self, v: &Self) -> Option<Self> {
    <Self as VariableScale>::checked_rem(self, v)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<D, R> CheckedNeg for DynamicDecimal<D, R>
where
  Self: VariableScale + Neg<Output = Self>,
{
  /// Negates a signed dynamic decimal while preserving its scale.
  #[inline]
  fn checked_neg(&self) -> Option<Self> {
    <Self as VariableScale>::checked_neg(self)
  }
}

/// Compile-fail checks for intentionally omitted `num-traits` traits on [`DynamicDecimal`].
///
/// ```compile_fail,E0277
/// use karat::aliases::D18;
/// use num_traits::Zero;
///
/// fn need_zero<T: Zero>() {}
/// need_zero::<D18>();
/// ```
///
/// ```compile_fail,E0277
/// use karat::aliases::D18;
/// use num_traits::ConstZero;
///
/// fn need_const_zero<T: ConstZero>() {}
/// need_const_zero::<D18>();
/// ```
///
/// ```compile_fail,E0277
/// use karat::aliases::D18;
/// use num_traits::CheckedDiv;
///
/// fn need_checked_div<T: CheckedDiv>() {}
/// need_checked_div::<D18>();
/// ```
///
/// ```compile_fail,E0277
/// use karat::aliases::D18;
/// use num_traits::Num;
///
/// fn need_num<T: Num>() {}
/// need_num::<D18>();
/// ```
///
/// ```compile_fail,E0277
/// use karat::aliases::D18;
/// use num_traits::Signed;
///
/// fn need_signed<T: Signed>() {}
/// need_signed::<D18>();
/// ```
///
/// ```compile_fail,E0277
/// use karat::{DynamicDecimal, typenum::U18};
/// use num_traits::CheckedNeg;
///
/// fn need_checked_neg<T: CheckedNeg>() {}
/// need_checked_neg::<DynamicDecimal<U18, u64>>();
/// ```
///
/// ```compile_fail,E0277
/// use karat::aliases::D18;
/// use num_traits::SaturatingAdd;
///
/// fn need_sat_add<T: SaturatingAdd>() {}
/// need_sat_add::<D18>();
/// ```
///
/// ```compile_fail,E0277
/// use karat::aliases::D18;
/// use num_traits::ToPrimitive;
///
/// fn need_to_prim<T: ToPrimitive>() {}
/// need_to_prim::<D18>();
/// ```
///
/// ```compile_fail,E0277
/// use karat::aliases::D18;
/// use num_traits::FromPrimitive;
///
/// fn need_from_prim<T: FromPrimitive>() {}
/// need_from_prim::<D18>();
/// ```
#[cfg(doctest)]
mod unsupported_num_traits {}

/// Heap-backed [`DynamicDecimal`] intentionally omits [`ConstOne`].
///
/// ```compile_fail,E0277
/// use karat::{
///   DynamicDecimal, Int,
///   typenum::{U76, U256},
/// };
/// use num_traits::ConstOne;
///
/// fn need_const_one<T: ConstOne>() {}
/// need_const_one::<DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>>();
/// ```
#[cfg(all(doctest, any(feature = "std", feature = "alloc")))]
mod heap_const_one_refusal {}
