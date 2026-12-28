//! `num-traits` implementations for [`Wrapping`] and [`Saturating`].

use core::ops::{Add, Mul, Sub};

use ::num_traits::{
  Bounded, ConstOne, ConstZero, FromPrimitive, Num, NumOps, One, Pow, Saturating as NumSaturating,
  SaturatingAdd, SaturatingMul, SaturatingSub, Signed, ToPrimitive, Unsigned, WrappingAdd,
  WrappingMul, WrappingNeg, WrappingSub, Zero,
};
use typenum::{IsGreater, True, U1};

use crate::{
  Int, Saturating, SignedFixedInteger, Uint, Wrapping,
  integer::{saturating_int_pow, saturating_uint_pow, wrapping_int_pow, wrapping_uint_pow},
  layout::Token,
  width::{FitsBits, IntRepr, UintRepr},
};

/// Implements the traits shared by [`Wrapping`] and [`Saturating`] via delegation to `T`.
macro_rules! impl_wrapper_common {
  ($wrapper:ident) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<T: Zero> Zero for $wrapper<T>
    where
      Self: Add<Output = Self>,
    {
      #[inline]
      fn zero() -> Self {
        Self(T::zero())
      }

      #[inline]
      fn set_zero(&mut self) {
        self.0.set_zero();
      }

      #[inline]
      fn is_zero(&self) -> bool {
        self.0.is_zero()
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<T: ConstZero> ConstZero for $wrapper<T>
    where
      Self: Add<Output = Self>,
    {
      const ZERO: Self = Self(T::ZERO);
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<T: One + PartialEq> One for $wrapper<T>
    where
      Self: Mul<Output = Self>,
    {
      #[inline]
      fn one() -> Self {
        Self(T::one())
      }

      #[inline]
      fn set_one(&mut self) {
        self.0.set_one();
      }

      // The method that the trait provides builds a one to compare with.
      #[inline]
      fn is_one(&self) -> bool
      where
        Self: PartialEq,
      {
        self.0.is_one()
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<T: ConstOne + PartialEq> ConstOne for $wrapper<T>
    where
      Self: Mul<Output = Self>,
    {
      const ONE: Self = Self(T::ONE);
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<T: Bounded> Bounded for $wrapper<T> {
      #[inline]
      fn min_value() -> Self {
        Self(T::min_value())
      }

      #[inline]
      fn max_value() -> Self {
        Self(T::max_value())
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<T: Num> Num for $wrapper<T>
    where
      Self: NumOps,
    {
      type FromStrRadixErr = T::FromStrRadixErr;

      /// Parses the integer from the digits of `radix`.
      ///
      /// # Panics
      ///
      /// Panics where that of the integer does: if `radix` is not from 2 to 36.
      #[inline]
      #[track_caller]
      fn from_str_radix(str: &str, radix: u32) -> Result<Self, Self::FromStrRadixErr> {
        T::from_str_radix(str, radix).map(Self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<T: Unsigned> Unsigned for $wrapper<T> where Self: Num {}

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<T: ToPrimitive> ToPrimitive for $wrapper<T> {
      #[inline]
      fn to_isize(&self) -> Option<isize> {
        self.0.to_isize()
      }

      #[inline]
      fn to_i8(&self) -> Option<i8> {
        self.0.to_i8()
      }

      #[inline]
      fn to_i16(&self) -> Option<i16> {
        self.0.to_i16()
      }

      #[inline]
      fn to_i32(&self) -> Option<i32> {
        self.0.to_i32()
      }

      #[inline]
      fn to_i64(&self) -> Option<i64> {
        self.0.to_i64()
      }

      #[inline]
      fn to_i128(&self) -> Option<i128> {
        self.0.to_i128()
      }

      #[inline]
      fn to_usize(&self) -> Option<usize> {
        self.0.to_usize()
      }

      #[inline]
      fn to_u8(&self) -> Option<u8> {
        self.0.to_u8()
      }

      #[inline]
      fn to_u16(&self) -> Option<u16> {
        self.0.to_u16()
      }

      #[inline]
      fn to_u32(&self) -> Option<u32> {
        self.0.to_u32()
      }

      #[inline]
      fn to_u64(&self) -> Option<u64> {
        self.0.to_u64()
      }

      #[inline]
      fn to_u128(&self) -> Option<u128> {
        self.0.to_u128()
      }

      #[inline]
      fn to_f32(&self) -> Option<f32> {
        self.0.to_f32()
      }

      #[inline]
      fn to_f64(&self) -> Option<f64> {
        self.0.to_f64()
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<T: FromPrimitive> FromPrimitive for $wrapper<T> {
      #[inline]
      fn from_isize(n: isize) -> Option<Self> {
        T::from_isize(n).map(Self)
      }

      #[inline]
      fn from_i8(n: i8) -> Option<Self> {
        T::from_i8(n).map(Self)
      }

      #[inline]
      fn from_i16(n: i16) -> Option<Self> {
        T::from_i16(n).map(Self)
      }

      #[inline]
      fn from_i32(n: i32) -> Option<Self> {
        T::from_i32(n).map(Self)
      }

      #[inline]
      fn from_i64(n: i64) -> Option<Self> {
        T::from_i64(n).map(Self)
      }

      #[inline]
      fn from_i128(n: i128) -> Option<Self> {
        T::from_i128(n).map(Self)
      }

      #[inline]
      fn from_usize(n: usize) -> Option<Self> {
        T::from_usize(n).map(Self)
      }

      #[inline]
      fn from_u8(n: u8) -> Option<Self> {
        T::from_u8(n).map(Self)
      }

      #[inline]
      fn from_u16(n: u16) -> Option<Self> {
        T::from_u16(n).map(Self)
      }

      #[inline]
      fn from_u32(n: u32) -> Option<Self> {
        T::from_u32(n).map(Self)
      }

      #[inline]
      fn from_u64(n: u64) -> Option<Self> {
        T::from_u64(n).map(Self)
      }

      #[inline]
      fn from_u128(n: u128) -> Option<Self> {
        T::from_u128(n).map(Self)
      }

      #[inline]
      fn from_f32(n: f32) -> Option<Self> {
        T::from_f32(n).map(Self)
      }

      #[inline]
      fn from_f64(n: f64) -> Option<Self> {
        T::from_f64(n).map(Self)
      }
    }
  };
}

impl_wrapper_common!(Wrapping);
impl_wrapper_common!(Saturating);

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<B: FitsBits<R> + IsGreater<U1, Output = True>, R: IntRepr + Clone> Signed
  for Wrapping<Int<B, R>>
{
  #[inline]
  fn abs(&self) -> Self {
    Self(<Int<B, R> as SignedFixedInteger>::wrapping_abs(&self.0))
  }

  #[inline]
  fn abs_sub(&self, other: &Self) -> Self {
    if self <= other {
      <Self as Zero>::zero()
    } else {
      self - other
    }
  }

  #[inline]
  fn signum(&self) -> Self {
    Self(<Int<B, R> as SignedFixedInteger>::signum(&self.0))
  }

  #[inline]
  fn is_positive(&self) -> bool {
    <Int<B, R> as SignedFixedInteger>::is_positive(&self.0)
  }

  #[inline]
  fn is_negative(&self) -> bool {
    <Int<B, R> as SignedFixedInteger>::is_negative(&self.0)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<B: FitsBits<R> + IsGreater<U1, Output = True>, R: IntRepr + Clone> Signed
  for Saturating<Int<B, R>>
{
  #[inline]
  fn abs(&self) -> Self {
    Self(<Int<B, R> as SignedFixedInteger>::saturating_abs(&self.0))
  }

  #[inline]
  fn abs_sub(&self, other: &Self) -> Self {
    if self <= other {
      <Self as Zero>::zero()
    } else {
      self - other
    }
  }

  #[inline]
  fn signum(&self) -> Self {
    Self(<Int<B, R> as SignedFixedInteger>::signum(&self.0))
  }

  #[inline]
  fn is_positive(&self) -> bool {
    <Int<B, R> as SignedFixedInteger>::is_positive(&self.0)
  }

  #[inline]
  fn is_negative(&self) -> bool {
    <Int<B, R> as SignedFixedInteger>::is_negative(&self.0)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<T: WrappingAdd> WrappingAdd for Wrapping<T>
where
  Self: Add<Output = Self>,
{
  #[inline]
  fn wrapping_add(&self, v: &Self) -> Self {
    Self(self.0.wrapping_add(&v.0))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<T: WrappingSub> WrappingSub for Wrapping<T>
where
  Self: Sub<Output = Self>,
{
  #[inline]
  fn wrapping_sub(&self, v: &Self) -> Self {
    Self(self.0.wrapping_sub(&v.0))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<T: WrappingMul> WrappingMul for Wrapping<T>
where
  Self: Mul<Output = Self>,
{
  #[inline]
  fn wrapping_mul(&self, v: &Self) -> Self {
    Self(self.0.wrapping_mul(&v.0))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<T: WrappingNeg> WrappingNeg for Wrapping<T> {
  #[inline]
  fn wrapping_neg(&self) -> Self {
    Self(self.0.wrapping_neg())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<T: NumSaturating> NumSaturating for Saturating<T> {
  #[inline]
  fn saturating_add(self, v: Self) -> Self {
    Self(self.0.saturating_add(v.0))
  }

  #[inline]
  fn saturating_sub(self, v: Self) -> Self {
    Self(self.0.saturating_sub(v.0))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<T: SaturatingAdd> SaturatingAdd for Saturating<T>
where
  Self: Add<Output = Self>,
{
  #[inline]
  fn saturating_add(&self, v: &Self) -> Self {
    Self(self.0.saturating_add(&v.0))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<T: SaturatingSub> SaturatingSub for Saturating<T>
where
  Self: Sub<Output = Self>,
{
  #[inline]
  fn saturating_sub(&self, v: &Self) -> Self {
    Self(self.0.saturating_sub(&v.0))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<T: SaturatingMul> SaturatingMul for Saturating<T>
where
  Self: Mul<Output = Self>,
{
  #[inline]
  fn saturating_mul(&self, v: &Self) -> Self {
    Self(self.0.saturating_mul(&v.0))
  }
}

/// Implements the four `Pow<u32>` value/reference combinations for a wrapper over [`Uint`] or
/// [`Int`], as its operators are: a wrapper taken by value stores the power in its allocation.
macro_rules! impl_wrapper_pow {
  ($wrapper:ident<$type:ident: $repr:ident>, $compute:ident) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> Pow<u32> for $wrapper<$type<B, R>> {
      type Output = Self;

      #[inline]
      fn pow(mut self, rhs: u32) -> Self {
        let power = $compute::<R>(self.0.repr.inline(Token::new()), rhs, B::U32);
        self.0.repr.set_inline(&power, Token::new());
        self
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> Pow<&u32> for $wrapper<$type<B, R>> {
      type Output = Self;

      #[inline]
      fn pow(self, rhs: &u32) -> Self {
        <Self as Pow<u32>>::pow(self, *rhs)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> Pow<u32> for &$wrapper<$type<B, R>> {
      type Output = $wrapper<$type<B, R>>;

      #[inline]
      fn pow(self, rhs: u32) -> $wrapper<$type<B, R>> {
        let power = $compute::<R>(self.0.repr.inline(Token::new()), rhs, B::U32);
        $wrapper($type::wrap(R::from_inline(&power, Token::new())))
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> Pow<&u32> for &$wrapper<$type<B, R>> {
      type Output = $wrapper<$type<B, R>>;

      #[inline]
      fn pow(self, rhs: &u32) -> $wrapper<$type<B, R>> {
        <Self as Pow<u32>>::pow(self, *rhs)
      }
    }
  };
}

impl_wrapper_pow!(Wrapping<Uint: UintRepr>, wrapping_uint_pow);
impl_wrapper_pow!(Wrapping<Int: IntRepr>, wrapping_int_pow);
impl_wrapper_pow!(Saturating<Uint: UintRepr>, saturating_uint_pow);
impl_wrapper_pow!(Saturating<Int: IntRepr>, saturating_int_pow);
