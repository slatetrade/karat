//! What the floats convert from and into among the integers of this crate: [`Uint`] and [`Int`] as
//! sources and as targets, the non-zero integers as sources, and `From` into the floats that hold
//! every value of the width.

use core::num::NonZero;

use typenum::{
  IsLessOrEqual, LeEq, U1, U2, U3, U4, U5, U7, U8, U9, U10, U11, U12, U15, U64, U65, U112, U113,
  U114, Unsigned,
};

use sealed::{ExactWidths, HoldsWidth};

use super::super::{Int, NonZeroInt, NonZeroUint, Uint, cast};
use crate::{
  FiniteOnly, Float, FloatLayout, FloatRepr, FloatSource, Ieee, IntFromFloat, NanOnly,
  RoundingMode, X87,
  float::convert::{self, Source, Target, Unpacked},
  int::float::{IntegerRange, Rounded},
  layout::Token,
  width::{FitsBits, IntCore, IntRepr, NonZeroIntRepr, NonZeroUintRepr, UintCore, UintRepr},
};

macro_rules! integers {
  ($($integer:ident: $repr:ident, $signed:literal;)+) => {$(
    impl<B: FitsBits<R>, R: $repr> Source for $integer<B, R> {
      #[inline]
      fn unpacked(&self, _: Token) -> Unpacked {
        convert::of_leading(self.repr.leading(Token::new()))
      }
    }

    impl<B: FitsBits<R>, R: $repr> FloatSource for $integer<B, R> {}

    impl<B: FitsBits<R>, R: $repr> Target for $integer<B, R> {
      const RANGE: IntegerRange = IntegerRange {
        bits: B::U32,
        signed: $signed,
      };

      #[inline]
      fn of_rounded(rounded: Rounded<u128>, _: Token) -> Self {
        Self::wrap(R::place_wide(rounded, Token::new()))
      }

      #[inline]
      fn limit(max: bool, _: Token) -> Self {
        cast::limit(max)
      }
    }

    impl<B: FitsBits<R>, R: $repr> IntFromFloat for $integer<B, R> {}
  )+};
}

integers! {
  Uint: UintRepr, false;
  Int: IntRepr, true;
}

macro_rules! nonzero_integers {
  ($($name:ident: $repr:ident, $core:ident;)+) => {$(
    impl<B: FitsBits<R::Integer>, R: $repr> Source for $name<B, R> {
      #[inline]
      fn unpacked(&self, _: Token) -> Unpacked {
        <R::Integer as $core>::with_nonzero(
          &self.value.repr,
          |integer| {
            convert::of_leading(<R::Integer as $core>::leading(
              integer,
              Token::new(),
            ))
          },
          Token::new(),
        )
      }
    }

    impl<B: FitsBits<R::Integer>, R: $repr> FloatSource for $name<B, R> {}
  )+};
}

nonzero_integers! {
  NonZeroUint: NonZeroUintRepr, UintCore;
  NonZeroInt: NonZeroIntRepr, IntCore;
}

/// Makes `core::num::NonZero` of each of the twelve native integers a float source, through its
/// integer.
macro_rules! native_nonzero_sources {
  ($($native:ident)+) => {$(
    impl Source for NonZero<$native> {
      #[inline]
      fn unpacked(&self, _: Token) -> Unpacked {
        <$native as Source>::unpacked(&self.get(), Token::new())
      }
    }

    impl FloatSource for NonZero<$native> {}
  )+};
}

native_nonzero_sources!(u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize);

mod sealed {
  use typenum::Unsigned;

  /// The widest integers whose every value a float format holds.
  pub trait ExactWidths {
    /// The most bits of an unsigned integer.
    type Unsigned: Unsigned;
    /// The most bits of an integer in two's complement.
    type Signed: Unsigned;
  }

  /// Implemented only for `B1`, the result of the comparison of `Bits` with the widest integer of
  /// the sign whose every value the format holds.
  #[diagnostic::on_unimplemented(
    message = "the width has more bits than the float holds exactly",
    label = "some integer of `Bits` bits is not a value of this float",
    note = "`round_from`, `saturating_from`, `checked_from` and `exact_from` of the float convert any width"
  )]
  pub trait HoldsWidth {}

  impl HoldsWidth for typenum::B1 {}
}

/// Gives each format the widest integers that it holds. A row that is not the widest fails to
/// compile.
macro_rules! exact_widths {
  ($(($e:ty, $m:ty, $c:ty): $unsigned:ty, $signed:ty;)+) => {$(
    impl ExactWidths for ($e, $m, $c) {
      type Unsigned = $unsigned;
      type Signed = $signed;
    }

    const _: () = {
      let unsigned = <$unsigned as Unsigned>::U32;
      let signed = <$signed as Unsigned>::U32;
      assert!(
        convert::holds_integers::<($e, $m, $c)>(unsigned, false)
          && !convert::holds_integers::<($e, $m, $c)>(unsigned + 1, false),
        "not the widest unsigned integer that the format holds"
      );
      assert!(
        convert::holds_integers::<($e, $m, $c)>(signed, true)
          && !convert::holds_integers::<($e, $m, $c)>(signed + 1, true),
        "not the widest signed integer that the format holds"
      );
    };
  )+};
}

exact_widths! {
  (U5, U10, Ieee): U11, U12;
  (U8, U7, Ieee): U8, U9;
  (U15, U112, Ieee): U113, U114;
  (U15, U64, X87): U64, U65;
  (U4, U3, NanOnly): U4, U5;
  (U5, U2, Ieee): U3, U4;
  (U2, U3, FiniteOnly): U3, U3;
  (U3, U2, FiniteOnly): U3, U4;
  (U2, U1, FiniteOnly): U2, U3;
}

macro_rules! into_floats {
  ($($integer:ident: $repr:ident, $sign:ident;)+) => {$(
    impl<B, R, E, M, C, Q> From<$integer<B, R>> for Float<E, M, C, Q>
    where
      R: $repr,
      B: FitsBits<R> + IsLessOrEqual<<(E, M, C) as ExactWidths>::$sign>,
      LeEq<B, <(E, M, C) as ExactWidths>::$sign>: HoldsWidth,
      (E, M, C): FloatLayout<Q> + ExactWidths,
      Q: FloatRepr,
    {
      /// Converts `value`, which the format holds, as it holds every integer of `Bits` bits.
      #[inline]
      fn from(value: $integer<B, R>) -> Self {
        Self::round_from(value, RoundingMode::HalfEven)
      }
    }
  )+};
}

into_floats! {
  Uint: UintRepr, Unsigned;
  Int: IntRepr, Signed;
}
