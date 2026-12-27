//! `num-traits` implementations for [`Uint`] and [`Int`].

use core::num::ParseIntError;

use ::num_traits::{
  AsPrimitive, Bounded, CheckedAdd, CheckedDiv, CheckedEuclid, CheckedMul, CheckedNeg, CheckedRem,
  CheckedShl, CheckedShr, CheckedSub, ConstOne, ConstZero, Euclid, FromPrimitive, Num, One, Pow,
  Saturating as NumSaturating, SaturatingAdd, SaturatingMul, SaturatingSub, Signed, ToPrimitive,
  Unsigned, WrappingAdd, WrappingMul, WrappingNeg, WrappingShl, WrappingShr, WrappingSub, Zero,
};
use typenum::{IsGreater, NonZero, True, U1};

use crate::{
  BoundedCastFrom, CheckedCastFrom, CheckedOps, Int, IntegerFloat, IntegerMath, Saturating,
  SaturatingOps, SignedFixedInteger, Uint, WrappingOps,
  integer::{
    check_radix, domain, overflow, signed_inline_one, signed_one, unsigned_inline_one, unsigned_one,
  },
  layout::Token,
  width::{FitsBits, InlineIntRepr, InlineUintRepr, IntCore, IntRepr, UintCore, UintRepr},
};

/// Implements the shared `num-traits` traits for [`Uint`] and [`Int`] over every storage.
macro_rules! impl_integer_common {
  (
    $type:ident,
    $repr:ident,
    $core:ident,
    $inline_repr:ident,
    [$($one_bound:tt)+],
    $one_fn:ident,
    $inline_one_fn:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> Zero for $type<B, R> {
      #[inline]
      fn zero() -> Self {
        Self::wrap(R::zero(Token::new()))
      }

      #[inline]
      fn set_zero(&mut self) {
        self
          .repr
          .set_inline(<R::Inline as $core>::zero(Token::new()), Token::new());
      }

      #[inline]
      fn is_zero(&self) -> bool {
        self.repr.is_zero(Token::new())
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $inline_repr> ConstZero for $type<B, R> {
      const ZERO: Self = Self::ZERO;
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R> + $($one_bound)+, R: $repr> One for $type<B, R> {
      #[inline]
      fn one() -> Self {
        $one_fn()
      }

      #[inline]
      fn set_one(&mut self) {
        self
          .repr
          .set_inline($inline_one_fn::<B, R>(), Token::new());
      }

      #[inline]
      fn is_one(&self) -> bool
      where
        Self: PartialEq,
      {
        self.repr.is_one(Token::new())
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R> + $($one_bound)+, R: $inline_repr> ConstOne for $type<B, R> {
      const ONE: Self = Self::ONE;
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R> + $($one_bound)+, R: $repr> Num for $type<B, R> {
      type FromStrRadixErr = ParseIntError;

      /// Parses an integer from the digits of `radix`, as the inherent `from_str_radix` does.
      ///
      /// # Panics
      ///
      /// Panics if `radix` is not from 2 to 36.
      #[inline]
      #[track_caller]
      fn from_str_radix(str: &str, radix: u32) -> Result<Self, Self::FromStrRadixErr> {
        check_radix(radix);
        R::from_str_radix_bits(str.as_bytes(), radix, B::U32, Token::with_heap(R::HEAP)).map(Self::wrap)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> CheckedAdd for $type<B, R> {
      #[inline]
      fn checked_add(&self, v: &Self) -> Option<Self> {
        <Self as CheckedOps>::checked_add(self, v)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> CheckedSub for $type<B, R> {
      #[inline]
      fn checked_sub(&self, v: &Self) -> Option<Self> {
        <Self as CheckedOps>::checked_sub(self, v)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> CheckedMul for $type<B, R> {
      #[inline]
      fn checked_mul(&self, v: &Self) -> Option<Self> {
        <Self as CheckedOps>::checked_mul(self, v)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> CheckedDiv for $type<B, R> {
      #[inline]
      fn checked_div(&self, v: &Self) -> Option<Self> {
        <Self as CheckedOps>::checked_div(self, v)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> CheckedRem for $type<B, R> {
      #[inline]
      fn checked_rem(&self, v: &Self) -> Option<Self> {
        <Self as CheckedOps>::checked_rem(self, v)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> CheckedNeg for $type<B, R> {
      #[inline]
      fn checked_neg(&self) -> Option<Self> {
        <Self as CheckedOps>::checked_neg(self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> CheckedShl for $type<B, R> {
      #[inline]
      fn checked_shl(&self, rhs: u32) -> Option<Self> {
        <Self as CheckedOps>::checked_shl(self, rhs)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> CheckedShr for $type<B, R> {
      #[inline]
      fn checked_shr(&self, rhs: u32) -> Option<Self> {
        <Self as CheckedOps>::checked_shr(self, rhs)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> Euclid for $type<B, R> {
      /// The quotient of the Euclidean division, whose remainder is not negative.
      ///
      /// # Panics
      ///
      /// Panics if `v` is zero, or if the quotient is outside the range of the type, as it is only
      /// for `Int` when `self` is `MIN` and `v` is -1, in every build.
      #[inline]
      #[track_caller]
      fn div_euclid(&self, v: &Self) -> Self {
        <Self as IntegerMath>::div_euclid(self, v)
      }

      /// The remainder of the Euclidean division, which is not negative.
      ///
      /// # Panics
      ///
      /// Panics if `v` is zero, or if the quotient is outside the range of the type, as for
      /// `div_euclid`.
      #[inline]
      #[track_caller]
      fn rem_euclid(&self, v: &Self) -> Self {
        <Self as IntegerMath>::rem_euclid(self, v)
      }

      /// The quotient and the remainder of the Euclidean division, by one division.
      ///
      /// # Panics
      ///
      /// Panics if `v` is zero, or if the quotient is outside the range of the type, as for
      /// `div_euclid`.
      #[inline]
      #[track_caller]
      fn div_rem_euclid(&self, v: &Self) -> (Self, Self) {
        // Divided in the inline storages: a panic builds no integer.
        let division = self.repr.inline(Token::new()).div_rem_euclid_bits(
          v.repr.inline(Token::new()),
          B::U32,
          Token::with_heap(R::HEAP),
        );
        match division {
          Some((quotient, remainder, false)) => (
            Self::wrap(R::from_inline(quotient, Token::new())),
            Self::wrap(R::from_inline(remainder, Token::new())),
          ),
          Some((_, _, true)) => overflow::div(),
          None => domain::div_by_zero(),
        }
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> CheckedEuclid for $type<B, R> {
      #[inline]
      fn checked_div_euclid(&self, v: &Self) -> Option<Self> {
        <Self as CheckedOps>::checked_div_euclid(self, v)
      }

      #[inline]
      fn checked_rem_euclid(&self, v: &Self) -> Option<Self> {
        <Self as CheckedOps>::checked_rem_euclid(self, v)
      }

      #[inline]
      fn checked_div_rem_euclid(&self, v: &Self) -> Option<(Self, Self)> {
        // Divided in the inline storages: `None` builds no integer.
        let division = self.repr.inline(Token::new()).div_rem_euclid_bits(
          v.repr.inline(Token::new()),
          B::U32,
          Token::with_heap(R::HEAP),
        );
        match division {
          Some((quotient, remainder, false)) => Some((
            Self::wrap(R::from_inline(quotient, Token::new())),
            Self::wrap(R::from_inline(remainder, Token::new())),
          )),
          _ => None,
        }
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> NumSaturating for $type<B, R> {
      // By value, the operators of the wrapper store the result in the allocation of `self`.
      #[inline]
      fn saturating_add(self, v: Self) -> Self {
        (Saturating(self) + Saturating(v)).0
      }

      #[inline]
      fn saturating_sub(self, v: Self) -> Self {
        (Saturating(self) - Saturating(v)).0
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> SaturatingAdd for $type<B, R> {
      #[inline]
      fn saturating_add(&self, v: &Self) -> Self {
        <Self as SaturatingOps>::saturating_add(self, v)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> SaturatingSub for $type<B, R> {
      #[inline]
      fn saturating_sub(&self, v: &Self) -> Self {
        <Self as SaturatingOps>::saturating_sub(self, v)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> SaturatingMul for $type<B, R> {
      #[inline]
      fn saturating_mul(&self, v: &Self) -> Self {
        <Self as SaturatingOps>::saturating_mul(self, v)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> WrappingAdd for $type<B, R> {
      #[inline]
      fn wrapping_add(&self, v: &Self) -> Self {
        <Self as WrappingOps>::wrapping_add(self, v)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> WrappingSub for $type<B, R> {
      #[inline]
      fn wrapping_sub(&self, v: &Self) -> Self {
        <Self as WrappingOps>::wrapping_sub(self, v)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> WrappingMul for $type<B, R> {
      #[inline]
      fn wrapping_mul(&self, v: &Self) -> Self {
        <Self as WrappingOps>::wrapping_mul(self, v)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> WrappingNeg for $type<B, R> {
      #[inline]
      fn wrapping_neg(&self) -> Self {
        <Self as WrappingOps>::wrapping_neg(self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> WrappingShl for $type<B, R> {
      #[inline]
      fn wrapping_shl(&self, rhs: u32) -> Self {
        <Self as WrappingOps>::wrapping_shl(self, rhs)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> WrappingShr for $type<B, R> {
      #[inline]
      fn wrapping_shr(&self, rhs: u32) -> Self {
        <Self as WrappingOps>::wrapping_shr(self, rhs)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> Pow<u32> for $type<B, R> {
      type Output = Self;

      /// Raises `self` to the power `rhs`.
      ///
      /// # Panics
      ///
      /// Panics if the power is outside the range of the type and `overflow-checks` is on, and
      /// wraps otherwise, as [`IntegerMath::pow`] does.
      #[inline]
      fn pow(mut self, rhs: u32) -> Self {
        let (power, overflows) = self.repr.inline(Token::new()).overflowing_pow_bits(
          rhs,
          B::U32,
          Token::with_heap(R::HEAP),
        );
        if overflows {
          overflow::forward_pow();
        }
        self.repr.set_inline(power, Token::new());
        self
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> Pow<&u32> for $type<B, R> {
      type Output = Self;

      /// Raises `self` to the power `rhs`.
      ///
      /// # Panics
      ///
      /// Panics if the power is outside the range of the type and `overflow-checks` is on, and
      /// wraps otherwise, as [`IntegerMath::pow`] does.
      #[inline]
      fn pow(self, rhs: &u32) -> Self {
        <Self as Pow<u32>>::pow(self, *rhs)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> Pow<u32> for &$type<B, R> {
      type Output = $type<B, R>;

      /// Raises `self` to the power `rhs`.
      ///
      /// # Panics
      ///
      /// Panics if the power is outside the range of the type and `overflow-checks` is on, and
      /// wraps otherwise, as [`IntegerMath::pow`] does.
      #[inline]
      fn pow(self, rhs: u32) -> $type<B, R> {
        <$type<B, R> as IntegerMath>::pow(self, rhs)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> Pow<&u32> for &$type<B, R> {
      type Output = $type<B, R>;

      /// Raises `self` to the power `rhs`.
      ///
      /// # Panics
      ///
      /// Panics if the power is outside the range of the type and `overflow-checks` is on, and
      /// wraps otherwise, as [`IntegerMath::pow`] does.
      #[inline]
      fn pow(self, rhs: &u32) -> $type<B, R> {
        <$type<B, R> as IntegerMath>::pow(self, *rhs)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> ToPrimitive for $type<B, R> {
      #[inline]
      fn to_isize(&self) -> Option<isize> {
        <isize as CheckedCastFrom<&Self>>::checked_cast_from(self)
      }

      #[inline]
      fn to_i8(&self) -> Option<i8> {
        <i8 as CheckedCastFrom<&Self>>::checked_cast_from(self)
      }

      #[inline]
      fn to_i16(&self) -> Option<i16> {
        <i16 as CheckedCastFrom<&Self>>::checked_cast_from(self)
      }

      #[inline]
      fn to_i32(&self) -> Option<i32> {
        <i32 as CheckedCastFrom<&Self>>::checked_cast_from(self)
      }

      #[inline]
      fn to_i64(&self) -> Option<i64> {
        <i64 as CheckedCastFrom<&Self>>::checked_cast_from(self)
      }

      #[inline]
      fn to_i128(&self) -> Option<i128> {
        <i128 as CheckedCastFrom<&Self>>::checked_cast_from(self)
      }

      #[inline]
      fn to_usize(&self) -> Option<usize> {
        <usize as CheckedCastFrom<&Self>>::checked_cast_from(self)
      }

      #[inline]
      fn to_u8(&self) -> Option<u8> {
        <u8 as CheckedCastFrom<&Self>>::checked_cast_from(self)
      }

      #[inline]
      fn to_u16(&self) -> Option<u16> {
        <u16 as CheckedCastFrom<&Self>>::checked_cast_from(self)
      }

      #[inline]
      fn to_u32(&self) -> Option<u32> {
        <u32 as CheckedCastFrom<&Self>>::checked_cast_from(self)
      }

      #[inline]
      fn to_u64(&self) -> Option<u64> {
        <u64 as CheckedCastFrom<&Self>>::checked_cast_from(self)
      }

      #[inline]
      fn to_u128(&self) -> Option<u128> {
        <u128 as CheckedCastFrom<&Self>>::checked_cast_from(self)
      }

      #[inline]
      fn to_f32(&self) -> Option<f32> {
        let value = <Self as IntegerFloat>::to_f32(self);
        value.is_finite().then_some(value)
      }

      #[inline]
      fn to_f64(&self) -> Option<f64> {
        let value = <Self as IntegerFloat>::to_f64(self);
        value.is_finite().then_some(value)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B: FitsBits<R>, R: $repr> FromPrimitive for $type<B, R> {
      #[inline]
      fn from_isize(n: isize) -> Option<Self> {
        <Self as CheckedCastFrom<isize>>::checked_cast_from(n)
      }

      #[inline]
      fn from_i8(n: i8) -> Option<Self> {
        <Self as CheckedCastFrom<i8>>::checked_cast_from(n)
      }

      #[inline]
      fn from_i16(n: i16) -> Option<Self> {
        <Self as CheckedCastFrom<i16>>::checked_cast_from(n)
      }

      #[inline]
      fn from_i32(n: i32) -> Option<Self> {
        <Self as CheckedCastFrom<i32>>::checked_cast_from(n)
      }

      #[inline]
      fn from_i64(n: i64) -> Option<Self> {
        <Self as CheckedCastFrom<i64>>::checked_cast_from(n)
      }

      #[inline]
      fn from_i128(n: i128) -> Option<Self> {
        <Self as CheckedCastFrom<i128>>::checked_cast_from(n)
      }

      #[inline]
      fn from_usize(n: usize) -> Option<Self> {
        <Self as CheckedCastFrom<usize>>::checked_cast_from(n)
      }

      #[inline]
      fn from_u8(n: u8) -> Option<Self> {
        <Self as CheckedCastFrom<u8>>::checked_cast_from(n)
      }

      #[inline]
      fn from_u16(n: u16) -> Option<Self> {
        <Self as CheckedCastFrom<u16>>::checked_cast_from(n)
      }

      #[inline]
      fn from_u32(n: u32) -> Option<Self> {
        <Self as CheckedCastFrom<u32>>::checked_cast_from(n)
      }

      #[inline]
      fn from_u64(n: u64) -> Option<Self> {
        <Self as CheckedCastFrom<u64>>::checked_cast_from(n)
      }

      #[inline]
      fn from_u128(n: u128) -> Option<Self> {
        <Self as CheckedCastFrom<u128>>::checked_cast_from(n)
      }

      #[inline]
      fn from_f32(n: f32) -> Option<Self> {
        <Self as IntegerFloat>::checked_from_f32(n)
      }

      #[inline]
      fn from_f64(n: f64) -> Option<Self> {
        <Self as IntegerFloat>::checked_from_f64(n)
      }
    }
  };
}

impl_integer_common!(
  Uint,
  UintRepr,
  UintCore,
  InlineUintRepr,
  [NonZero],
  unsigned_one,
  unsigned_inline_one
);
impl_integer_common!(
  Int,
  IntRepr,
  IntCore,
  InlineIntRepr,
  [IsGreater<U1, Output = True>],
  signed_one,
  signed_inline_one
);

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<B: FitsBits<R>, R: UintRepr> Bounded for Uint<B, R> {
  #[inline]
  fn min_value() -> Self {
    Self::wrap(R::zero(Token::new()))
  }

  #[inline]
  fn max_value() -> Self {
    Self::wrap(R::from_words(|_| u64::MAX, B::U32, Token::new()))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<B: FitsBits<R>, R: IntRepr> Bounded for Int<B, R> {
  #[inline]
  fn min_value() -> Self {
    if B::U32 == 0 {
      return Self::wrap(R::zero(Token::new()));
    }
    let sign_bit = B::U32 - 1;
    let sign_word = (sign_bit / 64) as usize;
    let sign_mask = 1u64 << (sign_bit % 64);
    Self::wrap(R::from_words(
      |index| if index == sign_word { sign_mask } else { 0 },
      B::U32,
      Token::new(),
    ))
  }

  #[inline]
  fn max_value() -> Self {
    if B::U32 <= 1 {
      return Self::wrap(R::zero(Token::new()));
    }
    let top_bit = B::U32 - 1;
    let top_word = (top_bit / 64) as usize;
    let top_mask = (1u64 << (top_bit % 64)) - 1;
    Self::wrap(R::from_words(
      |index| {
        if index < top_word {
          u64::MAX
        } else if index == top_word {
          top_mask
        } else {
          0
        }
      },
      B::U32,
      Token::new(),
    ))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<B: FitsBits<R> + NonZero, R: UintRepr> Unsigned for Uint<B, R> {}

#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
impl<B: FitsBits<R> + IsGreater<U1, Output = True>, R: IntRepr + Clone> Signed for Int<B, R> {
  /// The absolute value.
  ///
  /// # Panics
  ///
  /// Panics if `self` is `MIN`, whose absolute value is outside the range of the type, and
  /// `overflow-checks` is on, and returns `MIN` otherwise, as [`SignedFixedInteger::abs`] does.
  #[inline]
  #[track_caller]
  fn abs(&self) -> Self {
    <Self as SignedFixedInteger>::abs(self)
  }

  /// The difference `self - other`, or zero where it is negative.
  ///
  /// # Panics
  ///
  /// Panics if the difference is outside the range of the type and `overflow-checks` is on, and
  /// wraps otherwise, as `-` does: the wrapped difference of `MAX` and `MIN` is -1.
  #[inline]
  #[track_caller]
  fn abs_sub(&self, other: &Self) -> Self {
    if self <= other {
      <Self as Zero>::zero()
    } else {
      self - other
    }
  }

  #[inline]
  fn signum(&self) -> Self {
    <Self as SignedFixedInteger>::signum(self)
  }

  #[inline]
  fn is_positive(&self) -> bool {
    <Self as SignedFixedInteger>::is_positive(self)
  }

  #[inline]
  fn is_negative(&self) -> bool {
    <Self as SignedFixedInteger>::is_negative(self)
  }
}

/// Implements bidirectional `AsPrimitive` between an inline integer type and every native integer
/// and float type.
macro_rules! impl_as_primitive_native {
  ($type:ident, $inline_repr:ident; $($int:ident),+ $(,)?) => {
    $(
      #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
      impl<B, R> AsPrimitive<$int> for $type<B, R>
      where
        B: FitsBits<R> + 'static,
        R: $inline_repr + 'static,
      {
        #[inline]
        fn as_(self) -> $int {
          <$int as BoundedCastFrom<Self>>::wrapping_cast_from(self)
        }
      }

      #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
      impl<B, R> AsPrimitive<$type<B, R>> for $int
      where
        B: FitsBits<R> + 'static,
        R: $inline_repr + 'static,
      {
        #[inline]
        fn as_(self) -> $type<B, R> {
          <$type<B, R> as BoundedCastFrom<Self>>::wrapping_cast_from(self)
        }
      }
    )+

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B, R> AsPrimitive<f32> for $type<B, R>
    where
      B: FitsBits<R> + 'static,
      R: $inline_repr + 'static,
    {
      #[inline]
      fn as_(self) -> f32 {
        <Self as IntegerFloat>::to_f32(&self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B, R> AsPrimitive<f64> for $type<B, R>
    where
      B: FitsBits<R> + 'static,
      R: $inline_repr + 'static,
    {
      #[inline]
      fn as_(self) -> f64 {
        <Self as IntegerFloat>::to_f64(&self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B, R> AsPrimitive<$type<B, R>> for f32
    where
      B: FitsBits<R> + 'static,
      R: $inline_repr + 'static,
    {
      #[inline]
      fn as_(self) -> $type<B, R> {
        <$type<B, R> as IntegerFloat>::saturating_from_f32(self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B, R> AsPrimitive<$type<B, R>> for f64
    where
      B: FitsBits<R> + 'static,
      R: $inline_repr + 'static,
    {
      #[inline]
      fn as_(self) -> $type<B, R> {
        <$type<B, R> as IntegerFloat>::saturating_from_f64(self)
      }
    }
  };
}

impl_as_primitive_native!(
  Uint, InlineUintRepr;
  u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize
);
impl_as_primitive_native!(
  Int, InlineIntRepr;
  u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize
);

/// Implements cross-width and cross-sign `AsPrimitive` between inline [`Uint`] and [`Int`].
macro_rules! impl_as_primitive_cross {
  ($src:ident, $src_repr:ident => $dst:ident, $dst_repr:ident) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
    impl<B1, R1, B2, R2> AsPrimitive<$dst<B2, R2>> for $src<B1, R1>
    where
      B1: FitsBits<R1> + 'static,
      R1: $src_repr + 'static,
      B2: FitsBits<R2> + 'static,
      R2: $dst_repr + 'static,
    {
      #[inline]
      fn as_(self) -> $dst<B2, R2> {
        <$dst<B2, R2> as BoundedCastFrom<Self>>::wrapping_cast_from(self)
      }
    }
  };
}

impl_as_primitive_cross!(Uint, InlineUintRepr => Uint, InlineUintRepr);
impl_as_primitive_cross!(Uint, InlineUintRepr => Int, InlineIntRepr);
impl_as_primitive_cross!(Int, InlineIntRepr => Uint, InlineUintRepr);
impl_as_primitive_cross!(Int, InlineIntRepr => Int, InlineIntRepr);
