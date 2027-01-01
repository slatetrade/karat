//! Native integer formats allow host-side display hints. Text uses the same formatter as
//! `Display` and streams to the logger on the device.

use core::fmt::Display;

use ::defmt::{Display2Format, Format, Formatter};

use crate::{
  BoundedCastFrom, BytesRepr, ConvertError, Decimal, DivideError, DynamicDecimal,
  DynamicDecimalError, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedDecimal, FixedHash, Float,
  FloatLayout, FloatRepr, FromFloatError, Int, IntRepr, Layout, NonZeroInt, NonZeroIntRepr,
  NonZeroUint, NonZeroUintRepr, ParseBitsError, ParseBytesError, ParseError, ParseFloatError,
  ParseNumberError, QuantizeError, Rounded, RoundingMode, Saturating, Scaled, Storage,
  TryFromSliceError, TryNewError, Uint, UintRepr, VariableScale, Wrapping, db::DbError,
  integer::Parts,
};

// Each arm holds the entire range of the source type, so the borrowed casts are exact even
// for padded storage. Signed casts copy the sign above the declared width.
#[cfg_attr(docsrs, doc(cfg(all(feature = "defmt", target_os = "none"))))]
impl<B: FitsBits<R>, R: UintRepr> Format for Uint<B, R> {
  fn format(&self, fmt: Formatter<'_>) {
    match B::U32 {
      0..=8 => u8::wrapping_cast_from(self).format(fmt),
      9..=16 => u16::wrapping_cast_from(self).format(fmt),
      17..=32 => u32::wrapping_cast_from(self).format(fmt),
      33..=64 => u64::wrapping_cast_from(self).format(fmt),
      65..=128 => u128::wrapping_cast_from(self).format(fmt),
      _ => Display2Format(self).format(fmt),
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "defmt", target_os = "none"))))]
impl<B: FitsBits<R>, R: IntRepr> Format for Int<B, R> {
  fn format(&self, fmt: Formatter<'_>) {
    match B::U32 {
      0..=8 => i8::wrapping_cast_from(self).format(fmt),
      9..=16 => i16::wrapping_cast_from(self).format(fmt),
      17..=32 => i32::wrapping_cast_from(self).format(fmt),
      33..=64 => i64::wrapping_cast_from(self).format(fmt),
      65..=128 => i128::wrapping_cast_from(self).format(fmt),
      _ => Display2Format(self).format(fmt),
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "defmt", target_os = "none"))))]
impl<B: FitsBits<R::Integer>, R: NonZeroUintRepr> Format for NonZeroUint<B, R> {
  fn format(&self, fmt: Formatter<'_>) {
    self.integer().format(fmt);
  }
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "defmt", target_os = "none"))))]
impl<B: FitsBits<R::Integer>, R: NonZeroIntRepr> Format for NonZeroInt<B, R> {
  fn format(&self, fmt: Formatter<'_>) {
    self.integer().format(fmt);
  }
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "defmt", target_os = "none"))))]
impl<T: Format> Format for Wrapping<T> {
  fn format(&self, fmt: Formatter<'_>) {
    self.0.format(fmt);
  }
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "defmt", target_os = "none"))))]
impl<T: Format> Format for Saturating<T> {
  fn format(&self, fmt: Formatter<'_>) {
    self.0.format(fmt);
  }
}

macro_rules! display {
  ($([$($param:ident),*] $ty:ty $(where [$($bounds:tt)+])?),+ $(,)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(all(feature = "defmt", target_os = "none"))))]
    impl<$($param),*> Format for $ty $(where $($bounds)+)? {
      fn format(&self, fmt: Formatter<'_>) {
        Display2Format(self).format(fmt);
      }
    }
  )+};
}

display!(
  [I, F, R] Decimal<I, F, R> where [R: Storage, (I, F): Layout<R>],
  [D] Scaled<D> where [D: FixedDecimal],
  [D, R] DynamicDecimal<D, R> where [Self: VariableScale],
  [D, P] Rounded<D, P> where [D: Display],
  [B, R] FixedBytes<B, R> where [B: FitsBytes<R>, R: BytesRepr],
  [B, R] FixedHash<B, R> where [B: FitsBytes<R>, R: BytesRepr],
  [B, R] FixedBits<B, R> where [B: FitsBits<R>, R: UintRepr],
  [E, M, C, R] Float<E, M, C, R> where [(E, M, C): FloatLayout<R>, R: FloatRepr],
  [] RoundingMode,
  [] ParseError,
  [] ConvertError,
  [] DivideError,
  [] QuantizeError,
  [] ParseFloatError,
  [] FromFloatError,
  [] TryNewError,
  [] ParseBitsError,
  [] ParseNumberError,
  [] ParseBytesError,
  [] TryFromSliceError,
  [] DynamicDecimalError,
  [] DbError,
);
