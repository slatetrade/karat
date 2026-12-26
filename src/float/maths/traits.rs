//! The sealed generic trait [`FloatMaths`].

use super::{
  super::{
    Float, FloatNan,
    format::{FloatLayout, FloatRepr, NanEncoding},
  },
  finish,
  methods::{float_functions, float_pairs, operand_type},
};
use crate::{RoundingMode, layout::Token};

/// Declares the functions of the list, the forms with a mode required and the others provided.
macro_rules! declare_functions {
  ([] $(
    $(#[$rules:meta])+
    $module:ident::$function:ident => $round:ident, $value:literal
      $(, $operand:ident $(: $integer:ty)?)?;
  )+) => {$(
    #[doc = concat!("Returns `", $value, "`, the exact value rounded once with `mode`.")]
    #[doc = ""]
    $(#[$rules])+
    #[must_use]
    fn $round(
      &self
      $(, $operand: operand_type!($($integer)?))?,
      mode: RoundingMode,
    ) -> Self;

    #[doc = concat!(
      "Returns `", $value, "`, the exact value rounded once to nearest, ties to even.\n\n",
      "See [`", stringify!($round), "`](Self::", stringify!($round),
      ") for the rules on special operands."
    )]
    #[must_use]
    #[inline]
    fn $function(&self $(, $operand: operand_type!($($integer)?))?) -> Self {
      self.$round($($operand,)? RoundingMode::HalfEven)
    }
  )+};
}

/// The second operand of a function of the trait as a function takes it: the bits of a float, or an
/// integer.
macro_rules! operand_word {
  ($operand:ident) => {
    $operand.repr.word(Token::new())
  };
  ($operand:ident, $integer:ty) => {
    $operand
  };
}

/// Implements the functions of the list for [`Float`].
macro_rules! implement_functions {
  ([] $(
    $(#[$rules:meta])+
    $module:ident::$function:ident => $round:ident, $value:literal
      $(, $operand:ident $(: $integer:ty)?)?;
  )+) => {$(
    #[inline]
    fn $round(
      &self
      $(, $operand: operand_type!($($integer)?))?,
      mode: RoundingMode,
    ) -> Self {
      let value = super::$module::$function::<(E, M, C)>(
        self.repr.word(Token::new()) $(, operand_word!($operand $(, $integer)?))?
      );
      Self::wrap(R::from_word(finish::<(E, M, C)>(value, mode), Token::new()))
    }
  )+};
}

/// Declares the functions that give two numbers, as `declare_functions` does the others.
macro_rules! declare_pairs {
  ([] $(
    $(#[$rules:meta])+
    $module:ident::$function:ident => $round:ident, $value:literal;
  )+) => {$(
    #[doc = concat!("Returns `", $value, "`, each the exact value rounded once with `mode`.")]
    #[doc = ""]
    $(#[$rules])+
    #[must_use]
    fn $round(&self, mode: RoundingMode) -> (Self, Self);

    #[doc = concat!(
      "Returns `", $value, "`, each the exact value rounded once to nearest, ties to even.\n\n",
      "See [`", stringify!($round), "`](Self::", stringify!($round),
      ") for the rules on special operands."
    )]
    #[must_use]
    #[inline]
    fn $function(&self) -> (Self, Self) {
      self.$round(RoundingMode::HalfEven)
    }
  )+};
}

/// Implements the functions that give two numbers for [`Float`].
macro_rules! implement_pairs {
  ([] $(
    $(#[$rules:meta])+
    $module:ident::$function:ident => $round:ident, $value:literal;
  )+) => {$(
    #[inline]
    fn $round(&self, mode: RoundingMode) -> (Self, Self) {
      let (first, second) = super::$module::$function::<(E, M, C)>(self.repr.word(Token::new()));
      let number = |value| {
        Self::wrap(R::from_word(finish::<(E, M, C)>(value, mode), Token::new()))
      };
      (number(first), number(second))
    }
  )+};
}

/// Mathematical functions of the binary floating-point types whose encoding has NaNs: every
/// [`Float`] with a [`NanEncoding`] ([`Ieee`](crate::Ieee), [`X87`](crate::X87) and
/// [`NanOnly`](crate::NanOnly)).
///
/// Every function returns the exact mathematical value rounded once: with the given mode in the
/// `_round` form, and to nearest, ties to even, in the short one. [`Float`] has the same functions
/// as `const fn`s of every storage, and [says](Float#mathematical-functions) how they compute.
///
/// ```
/// use karat::{aliases::f16, bf16, traits::FloatMaths};
///
/// /// The distance of two points of a plane.
/// fn distance<T: FloatMaths>([ax, ay]: [T; 2], [bx, by]: [T; 2]) -> T {
///   (ax - bx).hypot(&(ay - by))
/// }
///
/// let points = [[1.0, 2.0], [4.0, 6.0]];
/// let [a, b] = points.map(|point| point.map(f16::from_f64));
/// assert!(distance(a, b) == f16::from_f64(5.0));
/// let [a, b] = points.map(|point| point.map(bf16::from_f64));
/// assert!(distance(a, b) == bf16::from_f64(5.0));
/// ```
///
/// This trait is sealed and cannot be implemented outside this crate.
#[cfg_attr(docsrs, doc(cfg(feature = "maths")))]
pub trait FloatMaths: FloatNan {
  float_functions!(declare_functions![]);
  float_pairs!(declare_pairs![]);
}

impl<E, M, C, R> FloatMaths for Float<E, M, C, R>
where
  C: NanEncoding,
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  float_functions!(implement_functions![]);
  float_pairs!(implement_pairs![]);
}
