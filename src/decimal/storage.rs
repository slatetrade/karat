use core::{ops::Neg, str::FromStr};

use typenum::NonZero;

use super::{
  ConstDecimalOne, ConstFixedDecimal, ConvertError, Decimal, DecimalFloat, DecimalLiteral,
  DecimalOne, FixedDecimal, LiteralText, ParseError, ParseErrorKind, QuantizeError, Scaled,
  SignedFixedDecimal, UnsignedFixedDecimal, float, literal, parse,
};
use crate::{
  BinaryFloat, FloatSource, FromFloatError,
  aliases::f128,
  float::convert::{self, Source, Unpacked},
  i192, i256, i320, i384, i448, i512, i576, i640, i704, i768, i832, i896, i960, i1024, int,
  int::float::Leading,
  layout::{FloatScratch, InlineCore, Layout, Token, WideFloatScratch},
  rounding::RoundingMode,
  u192, u256, u320, u384, u448, u512, u576, u640, u704, u768, u832, u896, u960, u1024,
};

/// Implements the constants, `const fn` methods and traits that depend only on the storage, for
/// each listed storage with its sign, `signed` or `unsigned`, and its kind, `native` or `wide`,
/// and the parsing and the literal of a [`Scaled`] over a decimal of the storage. The kind selects
/// how a coefficient goes to the storage's module in `int`, how the conversions with the floats
/// take its limbs, and how the examples import the storage and spell its coefficients.
macro_rules! storage_decimal {
  ($($repr:ident: $sign:ident $kind:ident),+ $(,)?) => {$(
    storage_decimal!(@by $sign $repr $kind);

    impl<I, F> Decimal<I, F, $repr>
    where
      I: NonZero,
      (I, F): Layout<$repr>,
    {
      /// One. Defined only when `Integral` is nonzero, because one is out of range otherwise.
      pub const ONE: Self = Self::from_coeff(Self::SCALE);
    }

    impl<I, F> Default for Decimal<I, F, $repr>
    where
      (I, F): Layout<$repr>,
    {
      /// Returns zero.
      #[inline]
      fn default() -> Self {
        Self::ZERO
      }
    }

    impl<I, F> FromStr for Decimal<I, F, $repr>
    where
      (I, F): Layout<$repr>,
    {
      type Err = ParseError;

      /// Parses a decimal from text; see [`parse`](Self::parse).
      #[inline]
      fn from_str(s: &str) -> Result<Self, ParseError> {
        Self::parse(s)
      }
    }

    impl<I, F> Scaled<Decimal<I, F, $repr>>
    where
      (I, F): Layout<$repr>,
    {
      /// Parses a decimal and the scale of its text, exactly.
      ///
      /// The text is read as [`Decimal::parse`] reads it, with the same grammar, value and
      /// errors. The scale is the number of fraction digits written, not counting `_`, minus the
      /// exponent, and at least 0: `2.50` and `250e-2` have scale 2, and `1E+2` has scale 0. It
      /// may exceed `Fraction`, so a type with one fraction digit keeps `2.5000` with scale 4.
      ///
      /// Runs in linear time and constant space.
      ///
      /// # Errors
      ///
      /// The kinds that `Decimal::parse` reports, in its order, and then
      /// [`ScaleTooLarge`](crate::ParseErrorKind::ScaleTooLarge) if the scale is above 65535. The
      /// value is decided first, so a text with more than 65535 fraction digits that the type
      /// cannot hold reports why it cannot.
      ///
      /// # Examples
      ///
      /// ```
      #[doc = storage_decimal!(@use "Decimal, ParseErrorKind, Scaled", $sign $kind $repr)]
      ///
      #[doc = concat!("type S = Scaled<Decimal<U1, U1, ", stringify!($repr), ">>;")]
      ///
      /// let price = S::parse("2.50")?;
      /// assert_eq!(price.to_string(), "2.50");
      /// assert_eq!(price.scale(), 2);
      /// assert_eq!(S::parse("250e-2")?.to_string(), "2.50");
      /// assert_eq!(S::parse("2.5000")?.to_string(), "2.5000");
      ///
      /// let kind = |text: &str| S::parse(text).map_err(|err| err.kind());
      /// assert_eq!(kind("1e1"), Err(ParseErrorKind::OutOfRange));
      /// assert_eq!(kind(&format!("0.{}", "0".repeat(65535))).map(|zero| zero.scale()), Ok(65535));
      /// assert_eq!(kind(&format!("0.{}", "0".repeat(65536))), Err(ParseErrorKind::ScaleTooLarge));
      /// # Ok::<(), karat::ParseError>(())
      /// ```
      pub const fn parse(s: &str) -> Result<Self, ParseError> {
        let input = s.as_bytes();
        let digits = match parse::scan(
          input,
          Decimal::<I, F, $repr>::INTEGRAL,
          Decimal::<I, F, $repr>::FRACTION,
          Decimal::<I, F, $repr>::SIGNED,
        ) {
          Ok(digits) => digits,
          Err(err) => return Err(err),
        };
        match digits.text_scale {
          // The path names the storage: each storage has its own `from_digits`.
          Some(scale) => Ok(Self::new(
            Decimal::<I, F, $repr>::from_digits(input, &digits),
            scale,
          )),
          None => Err(ParseError::new(ParseErrorKind::ScaleTooLarge)),
        }
      }
    }

    impl<I, F> FromStr for Scaled<Decimal<I, F, $repr>>
    where
      (I, F): Layout<$repr>,
    {
      type Err = ParseError;

      /// Parses a decimal and the scale of its text; see [`parse`](Self::parse).
      #[inline]
      fn from_str(s: &str) -> Result<Self, ParseError> {
        Self::parse(s)
      }
    }

    // The constants and methods are the inherent ones, which `Self::` names first, and the
    // functions without an inherent counterpart return the inherent constants. The storage is
    // inline, so the decimal is its own twin.
    impl<I, F> FixedDecimal for Decimal<I, F, $repr>
    where
      (I, F): Layout<$repr>,
    {
      const INTEGRAL: u32 = Self::INTEGRAL;
      const FRACTION: u32 = Self::FRACTION;
      const DIGITS: u32 = Self::DIGITS;
      const SIGNED: bool = Self::SIGNED;

      type Repr = $repr;

      type Inline = Self;

      #[inline]
      fn to_inline(&self) -> Self {
        *self
      }

      #[inline]
      fn from_inline(value: Self) -> Self {
        value
      }

      #[inline]
      fn repr(self) -> $repr {
        Self::repr(self)
      }

      #[inline]
      fn as_repr(&self) -> &$repr {
        Self::as_repr(self)
      }

      #[inline]
      fn from_repr(repr: $repr) -> Option<Self> {
        Self::from_repr(repr)
      }

      #[inline]
      fn checked_copy_coefficient_le(&self, buf: &mut [u8]) -> Option<()> {
        super::traits::checked_copy_coefficient_le(self, buf)
      }

      #[inline]
      fn checked_from_coefficient_le(bytes: &[u8]) -> Option<Self> {
        super::traits::checked_from_coefficient_le(bytes)
      }

      #[inline]
      fn zero() -> Self {
        Self::ZERO
      }

      #[inline]
      fn max_value() -> Self {
        Self::MAX
      }

      #[inline]
      fn min_value() -> Self {
        Self::MIN
      }

      #[inline]
      fn is_zero(&self) -> bool {
        Self::is_zero(self)
      }

      #[inline]
      fn is_positive(&self) -> bool {
        Self::is_positive(self)
      }

      #[inline]
      fn checked_add(&self, rhs: &Self) -> Option<Self> {
        Self::checked_add(self, rhs)
      }

      #[inline]
      fn checked_sub(&self, rhs: &Self) -> Option<Self> {
        Self::checked_sub(self, rhs)
      }

      #[inline]
      fn checked_rem(&self, rhs: &Self) -> Option<Self> {
        Self::checked_rem(self, rhs)
      }

      #[inline]
      fn saturating_add(&self, rhs: &Self) -> Self {
        Self::saturating_add(self, rhs)
      }

      #[inline]
      fn saturating_sub(&self, rhs: &Self) -> Self {
        Self::saturating_sub(self, rhs)
      }

      #[inline]
      fn quantize(&self, step: &Self, mode: RoundingMode) -> Result<Self, QuantizeError> {
        Self::quantize(self, step, mode)
      }

      #[inline]
      fn is_multiple_of(&self, step: &Self) -> bool {
        Self::is_multiple_of(self, step)
      }

      #[inline]
      fn trunc(&self) -> Self {
        Self::trunc(self)
      }

      #[inline]
      fn fract(&self) -> Self {
        Self::fract(self)
      }

      #[inline]
      fn floor(&self) -> Result<Self, ConvertError> {
        Self::floor(self)
      }

      #[inline]
      fn ceil(&self) -> Result<Self, ConvertError> {
        Self::ceil(self)
      }

      #[inline]
      fn is_integer(&self) -> bool {
        Self::is_integer(self)
      }

      #[inline]
      fn order_of_magnitude(&self) -> i32 {
        Self::order_of_magnitude(self)
      }

      #[inline]
      fn significant_digits(&self) -> u32 {
        Self::significant_digits(self)
      }

      #[inline]
      fn fraction_digits(&self) -> u32 {
        Self::fraction_digits(self)
      }

      #[inline]
      fn round_significant(
        &self,
        digits: core::num::NonZero<u32>,
        mode: RoundingMode,
      ) -> Result<Self, ConvertError> {
        Self::round_significant(self, digits, mode)
      }
    }

    impl<I, F> ConstFixedDecimal for Decimal<I, F, $repr>
    where
      (I, F): Layout<$repr>,
    {
      const ZERO: Self = Self::ZERO;
      const MAX: Self = Self::MAX;
      const MIN: Self = Self::MIN;
    }

    impl<I, F> DecimalOne for Decimal<I, F, $repr>
    where
      I: NonZero,
      (I, F): Layout<$repr>,
    {
      #[inline]
      fn one() -> Self {
        Self::ONE
      }
    }

    impl<I, F> ConstDecimalOne for Decimal<I, F, $repr>
    where
      I: NonZero,
      (I, F): Layout<$repr>,
    {
      const ONE: Self = Self::ONE;
    }

    impl<I, F> Source for Decimal<I, F, $repr>
    where
      (I, F): Layout<$repr>,
    {
      #[inline]
      fn unpacked(&self, _: Token) -> Unpacked {
        self.apart()
      }
    }

    impl<I, F> FloatSource for Decimal<I, F, $repr> where (I, F): Layout<$repr> {}

    // The methods are the inherent ones, which `Self::` names first: those to a float and of the
    // binary value of this impl's storage, and those of the shortest text of every storage.
    impl<I, F> DecimalFloat for Decimal<I, F, $repr>
    where
      (I, F): Layout<$repr>,
    {
      #[inline]
      fn to_f64(&self) -> f64 {
        Self::to_f64(self)
      }

      #[inline]
      fn to_f32(&self) -> f32 {
        Self::to_f32(self)
      }

      #[inline]
      fn round_from_f64(value: f64, mode: RoundingMode) -> Result<Self, FromFloatError> {
        Self::round_from_f64(value, mode)
      }

      #[inline]
      fn round_from_f32(value: f32, mode: RoundingMode) -> Result<Self, FromFloatError> {
        Self::round_from_f32(value, mode)
      }

      #[inline]
      fn round_from_float<S: BinaryFloat>(
        value: S,
        mode: RoundingMode,
      ) -> Result<Self, FromFloatError> {
        Self::round_from_float(value, mode)
      }

      #[inline]
      fn from_f64_shortest(value: f64, mode: RoundingMode) -> Result<Self, FromFloatError> {
        Self::from_f64_shortest(value, mode)
      }

      #[inline]
      fn from_f32_shortest(value: f32, mode: RoundingMode) -> Result<Self, FromFloatError> {
        Self::from_f32_shortest(value, mode)
      }

      #[inline]
      fn from_float_shortest<S: BinaryFloat>(
        value: S,
        mode: RoundingMode,
      ) -> Result<Self, FromFloatError> {
        Self::from_float_shortest(value, mode)
      }
    }

    impl<I, F, T> DecimalLiteral<T> for Decimal<I, F, $repr>
    where
      (I, F): Layout<$repr>,
      T: LiteralText,
    {
      const VALUE: Self = match Self::parse(T::TEXT) {
        Ok(value) => value,
        Err(error) => literal::reject(error.kind()),
      };
    }

    // The `parse` of the `Scaled`, which keeps the scale of the text.
    impl<I, F, T> DecimalLiteral<T> for Scaled<Decimal<I, F, $repr>>
    where
      (I, F): Layout<$repr>,
      T: LiteralText,
    {
      const VALUE: Self = match Self::parse(T::TEXT) {
        Ok(value) => value,
        Err(error) => literal::reject(error.kind()),
      };
    }

    #[cfg(feature = "serde")]
    #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
    impl<'de, I, F> serde_core::Deserialize<'de> for Decimal<I, F, $repr>
    where
      (I, F): Layout<$repr>,
    {
      /// Reads a decimal from a string in the syntax of [`parse`](Self::parse), in every format.
      /// Any other input, such as a number, is rejected, so a decimal never passes through a
      /// binary floating-point value, with a fixed message that names nothing of the input; a
      /// string that does not parse reports its [`ParseError`](crate::ParseError).
      fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
      where
        D: serde_core::Deserializer<'de>,
      {
        crate::serde::deserialize_text(deserializer)
      }
    }
  )+};

  // The module of a native storage takes a coefficient by value, and that of a wide storage by
  // reference: the arms put `$($by)*` before each coefficient that they pass to it.
  (@by $sign:ident $repr:ident native) => {
    storage_decimal!(@$sign $repr native []);
  };
  (@by $sign:ident $repr:ident wide) => {
    storage_decimal!(@$sign $repr wide [&]);
  };

  (@signed $repr:ident $kind:ident [$($by:tt)*]) => {
    impl<I, F> Decimal<I, F, $repr>
    where
      (I, F): Layout<$repr>,
    {
      /// The largest coefficient, `10^(Integral + Fraction) - 1`.
      const MAX_COEFF: $repr = int::$repr::max_magnitude(Self::DIGITS);

      /// The largest coefficient, `10^(Integral + Fraction) - 1`, in the float scratch of the
      /// storage.
      const SCRATCH_MAX_COEFF: FloatScratch<$repr> =
        int::unsigned::b64::max_magnitude(Self::DIGITS);

      /// The smallest coefficient, `-MAX_COEFF`.
      const MIN_COEFF: $repr = int::$repr::neg($($by)* Self::MAX_COEFF);

      /// The coefficient of one, `10^Fraction`.
      const SCALE: $repr = int::$repr::pow10(Self::FRACTION);

      /// Zero.
      pub const ZERO: Self = Self::from_coeff(int::$repr::ZERO);

      /// The largest value, `10^Integral - 10^-Fraction`: every digit is `9`.
      pub const MAX: Self = Self::from_coeff(Self::MAX_COEFF);

      /// The smallest value, `-MAX`.
      pub const MIN: Self = Self::from_coeff(Self::MIN_COEFF);

      /// Whether the storage is signed: `true`, so values can be negative.
      pub const SIGNED: bool = true;

      const fn in_range(coeff: $($by)* $repr) -> bool {
        int::$repr::le($($by)* Self::MIN_COEFF, coeff)
          && int::$repr::le(coeff, $($by)* Self::MAX_COEFF)
      }

      /// Returns `true` if the value is zero.
      #[must_use]
      #[inline]
      pub const fn is_zero(&self) -> bool {
        int::$repr::is_zero($($by)* self.repr)
      }

      /// Returns `true` if the value is less than zero.
      #[must_use]
      #[inline]
      pub const fn is_negative(&self) -> bool {
        int::$repr::is_negative($($by)* self.repr)
      }

      /// Returns `true` if the value is greater than zero.
      #[must_use]
      #[inline]
      pub const fn is_positive(&self) -> bool {
        int::$repr::is_positive($($by)* self.repr)
      }

      /// Returns the coefficient: the stored integer `c` such that the value is
      /// `c / 10^Fraction`.
      #[must_use]
      #[inline]
      pub const fn repr(self) -> $repr {
        self.repr
      }

      /// Creates a value from its coefficient `repr`, meaning `repr / 10^Fraction`.
      ///
      /// Returns `None` if `|repr| > 10^(Integral + Fraction) - 1`.
      #[must_use]
      #[inline]
      pub const fn from_repr(repr: $repr) -> Option<Self> {
        if Self::in_range($($by)* repr) {
          Some(Self::from_coeff(repr))
        } else {
          None
        }
      }

      /// Parses a decimal from text, exactly.
      ///
      /// The input is ASCII text in the following grammar, in which letters match in either case.
      /// It accepts the numeric strings of the General Decimal Arithmetic specification, every
      /// form that [`f64`] parses with [`FromStr`], and `_` separators as in Rust literals.
      ///
      /// ```text
      /// number     = [sign] (finite / nonfinite)
      /// sign       = "+" / "-"
      /// finite     = (digits ["." [digits]] / "." digits) [exponent]
      /// exponent   = ("e" / "E") [sign] exp-digits
      /// digits     = DIGIT *(DIGIT / "_")
      /// exp-digits = *"_" DIGIT *(DIGIT / "_")
      /// nonfinite  = "inf" / "infinity" / ["s"] "nan" *DIGIT
      /// ```
      ///
      /// The integral and fraction digits each start with a digit, after which `_` may appear
      /// anywhere, also repeated or at the end. The exponent's digits may have `_` anywhere after
      /// its sign, also first, but need at least one digit. So `1_000.000_1`, `1__0`, `5_.5`,
      /// `1e_1_0`, `1e+_5`, `+.5`, `5.` and `.5e3` are valid, while `_1`, `._5`, `1._5`, `1e_`,
      /// `1e_+5`, `.`, `+` and `e5` are not. Whitespace, `,`, hexadecimal and non-ASCII digits are
      /// never accepted.
      ///
      /// The value is the mantissa times ten to the power of the exponent, and it must fit the
      /// type exactly: once the exponent has moved the point, the integral part may have at most
      /// `Integral` digits after its leading zeros, and the fraction digits beyond the first
      /// `Fraction` must all be `0`. Nothing is rounded. The exponent may have any number of
      /// digits and is applied exactly, so `1000e-3` and `0.0001e4` are both one, and zero parses
      /// with any exponent, as in `0e999999999`. `-0` parses as zero. A decimal is always finite,
      /// so an infinity or a NaN, including a signaling `sNaN` and a NaN with diagnostic digits
      /// such as `NaN123`, is recognized but reported as an error.
      ///
      /// Runs in linear time and constant space.
      ///
      /// # Errors
      ///
      /// The first condition that applies, in this order, determines the error kind:
      ///
      /// 1. [`Empty`](crate::ParseErrorKind::Empty): the input is empty. Whitespace alone is
      ///    invalid syntax.
      /// 2. [`InvalidSyntax`](crate::ParseErrorKind::InvalidSyntax): the input does not match
      ///    the grammar. The whole input is checked before its value, so `1e999_x` is invalid
      ///    syntax rather than out of range.
      /// 3. [`NotFinite`](crate::ParseErrorKind::NotFinite): the input is an infinity or a NaN.
      /// 4. [`OutOfRange`](crate::ParseErrorKind::OutOfRange): once the exponent has moved the
      ///    point, the integral part has more than `Integral` digits after its leading zeros.
      /// 5. [`Inexact`](crate::ParseErrorKind::Inexact): once the exponent has moved the point,
      ///    a fraction digit beyond the first `Fraction` is not `0`.
      ///
      /// # Examples
      ///
      /// ```
      #[doc = storage_decimal!(@use "Decimal, ParseErrorKind", signed $kind $repr)]
      ///
      #[doc = concat!("type D = Decimal<U1, U1, ", stringify!($repr), ">;")]
      ///
      /// for text in [
      ///   "2.5", "+2.5", "02.50", "25e-1", "0.25E+1", ".25e1", "2_5e-1", "250_000e-5"
      /// ] {
      #[doc = concat!("  assert_eq!(D::parse(text)?", storage_decimal!(@coeff $kind "25"), ");")]
      /// }
      #[doc = concat!("assert_eq!(D::parse(\"-5.\")?", storage_decimal!(@coeff $kind "-50"), ");")]
      /// assert_eq!(D::parse("-0e5")?, D::ZERO);
      ///
      /// let kind = |text| D::parse(text).map_err(|err| err.kind());
      /// assert_eq!(kind(""), Err(ParseErrorKind::Empty));
      /// assert_eq!(kind(" 1"), Err(ParseErrorKind::InvalidSyntax));
      /// assert_eq!(kind("1e9_x"), Err(ParseErrorKind::InvalidSyntax));
      /// assert_eq!(kind("-Infinity"), Err(ParseErrorKind::NotFinite));
      /// assert_eq!(kind("NaN"), Err(ParseErrorKind::NotFinite));
      /// assert_eq!(kind("1e1"), Err(ParseErrorKind::OutOfRange));
      /// assert_eq!(kind("0.05"), Err(ParseErrorKind::Inexact));
      /// // Out of range and inexact at once.
      /// assert_eq!(kind("10.05"), Err(ParseErrorKind::OutOfRange));
      /// # Ok::<(), karat::ParseError>(())
      /// ```
      pub const fn parse(s: &str) -> Result<Self, ParseError> {
        let input = s.as_bytes();
        match parse::scan(input, Self::INTEGRAL, Self::FRACTION, true) {
          Ok(digits) => Ok(Self::from_digits(input, &digits)),
          Err(err) => Err(err),
        }
      }

      /// Builds the value whose coefficient `scan` located in `input`.
      const fn from_digits(input: &[u8], digits: &parse::Digits) -> Self {
        let mut coeff =
          int::$repr::push_digits($($by)* int::$repr::ZERO, input, digits.start, digits.end);
        coeff = int::$repr::mul_pow10($($by)* coeff, digits.scale);
        if digits.negative {
          coeff = int::$repr::neg($($by)* coeff);
        }
        Self::from_coeff(coeff)
      }

      /// Adds two values, returning `None` if the sum is outside the range of the type.
      #[must_use]
      #[inline]
      pub const fn checked_add(&self, rhs: &Self) -> Option<Self> {
        match int::$repr::checked_add($($by)* self.repr, $($by)* rhs.repr) {
          Some(sum) if Self::in_range($($by)* sum) => Some(Self::from_coeff(sum)),
          _ => None,
        }
      }

      /// Subtracts `rhs` from `self`, returning `None` if the difference is outside the range of
      /// the type.
      #[must_use]
      #[inline]
      pub const fn checked_sub(&self, rhs: &Self) -> Option<Self> {
        match int::$repr::checked_sub($($by)* self.repr, $($by)* rhs.repr) {
          Some(difference) if Self::in_range($($by)* difference) => {
            Some(Self::from_coeff(difference))
          }
          _ => None,
        }
      }

      /// Rounds to a multiple of `step` with `mode`: returns the multiple of `step` that `mode`
      /// selects among the two multiples bracketing `self`, as [`RoundingMode`] describes. A
      /// multiple of `step` is returned unchanged, and a negative value that rounds to zero gives
      /// zero, which has no sign. With [`HalfEven`](RoundingMode::HalfEven), a tie goes to the
      /// multiple with the even quotient. With [`Up05`](RoundingMode::Up05), the digit that decides
      /// is the last decimal digit of the quotient toward zero, the number of steps.
      ///
      /// `step` has the type of `self`; [`try_convert`](Self::try_convert) a step of another type
      /// first. To round a quantity that may be negative down to a step, use
      /// [`Down`](RoundingMode::Down), which rounds toward zero, not
      /// [`Floor`](RoundingMode::Floor), which rounds a negative value away from zero.
      ///
      /// # Errors
      ///
      /// Returns [`QuantizeError::InvalidStep`] if `step` is zero or negative. Zero is a step
      /// like any other, of which only zero is a multiple, so no other value has a multiple to
      /// round to. A negative step is rejected rather than taken as its magnitude, unlike in
      /// [`is_multiple_of`](Self::is_multiple_of), which has no error to report. Returns
      /// [`QuantizeError::OutOfRange`] if the selected multiple is outside the range of the type,
      /// which only rounding away from zero can cause.
      ///
      /// # Examples
      ///
      /// ```
      #[doc = storage_decimal!(@use "Decimal, QuantizeError, RoundingMode", signed $kind $repr)]
      ///
      #[doc = concat!("type D = Decimal<U1, U1, ", stringify!($repr), ">;")]
      ///
      /// let step = D::parse("0.5")?;
      /// let value = D::parse("2.3")?;
      /// assert_eq!(value.quantize(&step, RoundingMode::Up)?, D::parse("2.5")?);
      /// assert_eq!(value.quantize(&step, RoundingMode::Down)?, D::parse("2")?);
      /// assert_eq!(value.quantize(&step, RoundingMode::HalfEven)?, D::parse("2.5")?);
      /// assert!(!value.is_multiple_of(&step));
      ///
      /// // 2.1 lies halfway between 2 and 2.2, which are 10 and 11 steps of 0.2.
      /// let tick = D::parse("0.2")?;
      /// let tie = D::parse("2.1")?;
      /// assert_eq!(tie.quantize(&tick, RoundingMode::HalfEven)?, D::parse("2")?);
      /// assert_eq!(tie.quantize(&tick, RoundingMode::HalfUp)?, D::parse("2.2")?);
      ///
      /// // A negative quantity rounds down to a step with `Down`.
      /// let short = D::parse("-2.3")?;
      /// assert_eq!(short.quantize(&step, RoundingMode::Down)?, D::parse("-2")?);
      /// assert_eq!(short.quantize(&step, RoundingMode::Floor)?, D::parse("-2.5")?);
      ///
      /// assert_eq!(value.quantize(&D::ZERO, RoundingMode::Up), Err(QuantizeError::InvalidStep));
      /// assert_eq!(value.quantize(&-step, RoundingMode::Up), Err(QuantizeError::InvalidStep));
      /// // 9.9 rounds up to 10, which has two integral digits.
      /// assert_eq!(D::MAX.quantize(&step, RoundingMode::Up), Err(QuantizeError::OutOfRange));
      /// # Ok::<(), Box<dyn core::error::Error>>(())
      /// ```
      #[must_use = "this returns the rounded value, without modifying the original"]
      pub const fn quantize(&self, step: &Self, mode: RoundingMode) -> Result<Self, QuantizeError> {
        if !int::$repr::is_positive($($by)* step.repr) {
          return Err(QuantizeError::InvalidStep);
        }
        let (_, remainder, away) =
          int::$repr::round_div($($by)* self.repr, $($by)* step.repr, mode);
        // The remainder has the sign of `self` and a smaller magnitude, so the multiple toward
        // zero, `self - remainder`, exists and is in range. Only the step away from zero can leave
        // the storage or the decimal range.
        let rounded = match int::$repr::checked_sub($($by)* self.repr, $($by)* remainder) {
          Some(toward_zero) if away => {
            if int::$repr::is_negative($($by)* self.repr) {
              int::$repr::checked_sub($($by)* toward_zero, $($by)* step.repr)
            } else {
              int::$repr::checked_add($($by)* toward_zero, $($by)* step.repr)
            }
          }
          toward_zero => toward_zero,
        };
        match rounded {
          Some(coeff) if Self::in_range($($by)* coeff) => Ok(Self::from_coeff(coeff)),
          _ => Err(QuantizeError::OutOfRange),
        }
      }

      /// Returns `true` if `self` is a multiple of `step`, an integer number of steps, without
      /// rounding anything: for example, whether a price is on a tick.
      ///
      /// Zero is a step like any other, of which only zero is a multiple. A negative step counts
      /// as its magnitude, because this method has no error to report, while
      /// [`quantize`](Self::quantize) rejects a step that is zero or negative.
      #[must_use]
      #[inline]
      pub const fn is_multiple_of(&self, step: &Self) -> bool {
        if int::$repr::is_zero($($by)* step.repr) {
          return int::$repr::is_zero($($by)* self.repr);
        }
        // A coefficient is never `MIN`, so the division does not overflow, even for a step of
        // `-1`.
        let (_, remainder) = int::$repr::div_rem($($by)* self.repr, $($by)* step.repr);
        int::$repr::is_zero($($by)* remainder)
      }

      /// Returns `-self`. Never fails, because the range is symmetric.
      #[must_use]
      #[inline]
      pub const fn neg(&self) -> Self {
        Self::from_coeff(int::$repr::neg($($by)* self.repr))
      }

      /// Returns the absolute value. Never fails, because the range is symmetric.
      #[must_use]
      #[inline]
      pub const fn abs(&self) -> Self {
        Self::from_coeff(int::$repr::abs($($by)* self.repr))
      }

      /// The magnitude of the coefficient in the scratch of the conversions with a float of any
      /// format, and whether the value is negative.
      const fn wide_magnitude(&self) -> (WideFloatScratch<$repr>, bool) {
        let limbs = storage_decimal!(@limbs $kind $repr self.repr);
        (
          int::unsigned::b64::resize(&int::signed::b64::unsigned_abs(limbs)),
          int::signed::b64::is_negative(limbs),
        )
      }

      /// The bits of the float of `format` nearest to the value, which the float module computes
      /// from the magnitude and the sign of the coefficient, in the float scratch of the storage.
      const fn float_bits(&self, format: int::float::FloatFormat) -> u64 {
        // The limbs are in two's complement: a native coefficient is extended by its sign.
        let limbs = storage_decimal!(@limbs $kind $repr self.repr);
        // The magnitude is widened to the scratch, which also holds the power of five and the
        // shifted magnitude of every fraction count of a type over the storage.
        let magnitude: FloatScratch<$repr> =
          int::unsigned::b64::resize(&int::signed::b64::unsigned_abs(limbs));
        float::float_bits(
          &magnitude,
          &Self::POWER_OF_FIVE,
          int::signed::b64::is_negative(limbs),
          format,
        )
      }

      /// The value whose coefficient has the magnitude `magnitude`, negated for a negative float,
      /// or the error of a magnitude outside the range of the type, on the side of the sign:
      /// `None` is a magnitude beyond the float scratch of the storage.
      const fn place_magnitude(
        magnitude: Option<FloatScratch<$repr>>,
        negative: bool,
      ) -> Result<Self, FromFloatError> {
        let overflow = if negative {
          FromFloatError::NegOverflow
        } else {
          FromFloatError::PosOverflow
        };
        let magnitude = match magnitude {
          Some(magnitude) => magnitude,
          None => return Err(overflow),
        };
        // A negative float that rounds to zero converts to the one zero of a decimal.
        if int::unsigned::b64::is_zero(&magnitude) {
          return Ok(Self::ZERO);
        }
        // Compared in the scratch, before the narrowing to the storage, which truncates.
        if !int::unsigned::b64::le(&magnitude, &Self::SCRATCH_MAX_COEFF) {
          return Err(overflow);
        }
        // The magnitude is unsigned in the scratch, so the unsigned layer narrows it, and only
        // its negation is in two's complement, in the limbs of the storage.
        let limbs = int::unsigned::b64::resize(&magnitude);
        let limbs = if negative {
          int::signed::b64::neg(&limbs)
        } else {
          limbs
        };
        Ok(Self::from_coeff(int::$repr::from_limbs(limbs)))
      }
    }

    storage_decimal!(@shared $repr [$($by)*]);

    impl<I, F> Neg for Decimal<I, F, $repr>
    where
      (I, F): Layout<$repr>,
    {
      type Output = Self;

      /// Returns `-self`. Never fails, because the range is symmetric.
      #[inline]
      fn neg(self) -> Self {
        Self::neg(&self)
      }
    }

    impl<I, F> SignedFixedDecimal for Decimal<I, F, $repr>
    where
      (I, F): Layout<$repr>,
    {
      #[inline]
      fn is_negative(&self) -> bool {
        Self::is_negative(self)
      }

      #[inline]
      fn neg(&self) -> Self {
        Self::neg(self)
      }

      #[inline]
      fn abs(&self) -> Self {
        Self::abs(self)
      }
    }
  };

  (@unsigned $repr:ident $kind:ident [$($by:tt)*]) => {
    impl<I, F> Decimal<I, F, $repr>
    where
      (I, F): Layout<$repr>,
    {
      /// The largest coefficient, `10^(Integral + Fraction) - 1`.
      const MAX_COEFF: $repr = int::$repr::max_magnitude(Self::DIGITS);

      /// The largest coefficient, `10^(Integral + Fraction) - 1`, in the float scratch of the
      /// storage.
      const SCRATCH_MAX_COEFF: FloatScratch<$repr> =
        int::unsigned::b64::max_magnitude(Self::DIGITS);

      /// The coefficient of one, `10^Fraction`.
      const SCALE: $repr = int::$repr::pow10(Self::FRACTION);

      /// Zero.
      pub const ZERO: Self = Self::from_coeff(int::$repr::ZERO);

      /// The largest value, `10^Integral - 10^-Fraction`: every digit is `9`.
      pub const MAX: Self = Self::from_coeff(Self::MAX_COEFF);

      /// The smallest value, zero.
      pub const MIN: Self = Self::ZERO;

      /// Whether the storage is signed: `false`, so values are never negative.
      pub const SIGNED: bool = false;

      const fn in_range(coeff: $($by)* $repr) -> bool {
        int::$repr::le(coeff, $($by)* Self::MAX_COEFF)
      }

      /// Returns `true` if the value is zero.
      #[must_use]
      #[inline]
      pub const fn is_zero(&self) -> bool {
        int::$repr::is_zero($($by)* self.repr)
      }

      /// Returns `true` if the value is greater than zero, that is, not zero.
      #[must_use]
      #[inline]
      pub const fn is_positive(&self) -> bool {
        int::$repr::is_positive($($by)* self.repr)
      }

      /// Returns the coefficient: the stored integer `c` such that the value is
      /// `c / 10^Fraction`.
      #[must_use]
      #[inline]
      pub const fn repr(self) -> $repr {
        self.repr
      }

      /// Creates a value from its coefficient `repr`, meaning `repr / 10^Fraction`.
      ///
      /// Returns `None` if `repr > 10^(Integral + Fraction) - 1`.
      #[must_use]
      #[inline]
      pub const fn from_repr(repr: $repr) -> Option<Self> {
        if Self::in_range($($by)* repr) {
          Some(Self::from_coeff(repr))
        } else {
          None
        }
      }

      /// Parses a decimal from text, exactly.
      ///
      /// The input is ASCII text in the following grammar, in which letters match in either case.
      /// It accepts the numeric strings of the General Decimal Arithmetic specification, every
      /// form that [`f64`] parses with [`FromStr`], and `_` separators as in Rust literals. The
      /// storage holds no negative value, so a number with a leading `-` is rejected as
      /// [`Negative`](crate::ParseErrorKind::Negative), even `-0`, while the sign of the exponent
      /// may be `-`.
      ///
      /// ```text
      /// number     = [sign] (finite / nonfinite)
      /// sign       = "+" / "-"
      /// finite     = (digits ["." [digits]] / "." digits) [exponent]
      /// exponent   = ("e" / "E") [sign] exp-digits
      /// digits     = DIGIT *(DIGIT / "_")
      /// exp-digits = *"_" DIGIT *(DIGIT / "_")
      /// nonfinite  = "inf" / "infinity" / ["s"] "nan" *DIGIT
      /// ```
      ///
      /// The integral and fraction digits each start with a digit, after which `_` may appear
      /// anywhere, also repeated or at the end. The exponent's digits may have `_` anywhere after
      /// its sign, also first, but need at least one digit. So `1_000.000_1`, `1__0`, `5_.5`,
      /// `1e_1_0`, `1e+_5`, `+.5`, `5.` and `.5e3` are valid, while `_1`, `._5`, `1._5`, `1e_`,
      /// `1e_+5`, `.`, `+` and `e5` are not. Whitespace, `,`, hexadecimal and non-ASCII digits are
      /// never accepted.
      ///
      /// The value is the mantissa times ten to the power of the exponent, and it must fit the
      /// type exactly: once the exponent has moved the point, the integral part may have at most
      /// `Integral` digits after its leading zeros, and the fraction digits beyond the first
      /// `Fraction` must all be `0`. Nothing is rounded. The exponent may have any number of
      /// digits and is applied exactly, so `1000e-3` and `0.0001e4` are both one, and zero parses
      /// with any exponent, as in `0e999999999`. A decimal is always finite, so an infinity or a
      /// NaN, including a signaling `sNaN` and a NaN with diagnostic digits such as `NaN123`, is
      /// recognized but reported as an error.
      ///
      /// Runs in linear time and constant space.
      ///
      /// # Errors
      ///
      /// The first condition that applies, in this order, determines the error kind:
      ///
      /// 1. [`Empty`](crate::ParseErrorKind::Empty): the input is empty. Whitespace alone is
      ///    invalid syntax.
      /// 2. [`InvalidSyntax`](crate::ParseErrorKind::InvalidSyntax): the input does not match
      ///    the grammar. The whole input is checked before its value, so `1e999_x` is invalid
      ///    syntax rather than out of range, and `-1e999_x` rather than negative.
      /// 3. [`NotFinite`](crate::ParseErrorKind::NotFinite): the input is an infinity or a NaN,
      ///    with either sign.
      /// 4. [`Negative`](crate::ParseErrorKind::Negative): the input starts with `-`, whatever
      ///    the magnitude, so `-0` and `-1e999` are both negative.
      /// 5. [`OutOfRange`](crate::ParseErrorKind::OutOfRange): once the exponent has moved the
      ///    point, the integral part has more than `Integral` digits after its leading zeros.
      /// 6. [`Inexact`](crate::ParseErrorKind::Inexact): once the exponent has moved the point,
      ///    a fraction digit beyond the first `Fraction` is not `0`.
      ///
      /// # Examples
      ///
      /// ```
      #[doc = storage_decimal!(@use "Decimal, ParseErrorKind", unsigned $kind $repr)]
      ///
      #[doc = concat!("type D = Decimal<U1, U1, ", stringify!($repr), ">;")]
      ///
      /// for text in [
      ///   "2.5", "+2.5", "02.50", "25e-1", "0.25E+1", ".25e1", "2_5e-1", "250_000e-5"
      /// ] {
      #[doc = concat!("  assert_eq!(D::parse(text)?", storage_decimal!(@coeff $kind "25"), ");")]
      /// }
      /// assert_eq!(D::parse("+0e5")?, D::ZERO);
      ///
      /// let kind = |text| D::parse(text).map_err(|err| err.kind());
      /// assert_eq!(kind(""), Err(ParseErrorKind::Empty));
      /// assert_eq!(kind("1e9_x"), Err(ParseErrorKind::InvalidSyntax));
      /// assert_eq!(kind("--1"), Err(ParseErrorKind::InvalidSyntax));
      /// assert_eq!(kind("inf"), Err(ParseErrorKind::NotFinite));
      /// assert_eq!(kind("-inf"), Err(ParseErrorKind::NotFinite));
      /// assert_eq!(kind("-0"), Err(ParseErrorKind::Negative));
      /// assert_eq!(kind("-1e9"), Err(ParseErrorKind::Negative));
      /// assert_eq!(kind("1e1"), Err(ParseErrorKind::OutOfRange));
      /// assert_eq!(kind("0.05"), Err(ParseErrorKind::Inexact));
      /// // Out of range and inexact at once.
      /// assert_eq!(kind("10.05"), Err(ParseErrorKind::OutOfRange));
      /// # Ok::<(), karat::ParseError>(())
      /// ```
      pub const fn parse(s: &str) -> Result<Self, ParseError> {
        let input = s.as_bytes();
        match parse::scan(input, Self::INTEGRAL, Self::FRACTION, false) {
          Ok(digits) => Ok(Self::from_digits(input, &digits)),
          Err(err) => Err(err),
        }
      }

      /// Builds the value whose coefficient `scan` located in `input`, which is not negative:
      /// `scan` rejects a negative number for an unsigned storage.
      const fn from_digits(input: &[u8], digits: &parse::Digits) -> Self {
        let coeff =
          int::$repr::push_digits($($by)* int::$repr::ZERO, input, digits.start, digits.end);
        Self::from_coeff(int::$repr::mul_pow10($($by)* coeff, digits.scale))
      }

      /// Adds two values, returning `None` if the sum is outside the range of the type.
      #[must_use]
      #[inline]
      pub const fn checked_add(&self, rhs: &Self) -> Option<Self> {
        match int::$repr::checked_add($($by)* self.repr, $($by)* rhs.repr) {
          Some(sum) if Self::in_range($($by)* sum) => Some(Self::from_coeff(sum)),
          _ => None,
        }
      }

      /// Subtracts `rhs` from `self`, returning `None` if the difference is negative.
      #[must_use]
      #[inline]
      pub const fn checked_sub(&self, rhs: &Self) -> Option<Self> {
        // A difference that is not negative is at most `self`, so it is in range.
        match int::$repr::checked_sub($($by)* self.repr, $($by)* rhs.repr) {
          Some(difference) => Some(Self::from_coeff(difference)),
          None => None,
        }
      }

      /// Rounds to a multiple of `step` with `mode`: returns the multiple of `step` that `mode`
      /// selects among the two multiples bracketing `self`, as [`RoundingMode`] describes. A
      /// multiple of `step` is returned unchanged. With [`HalfEven`](RoundingMode::HalfEven), a tie
      /// goes to the multiple with the even quotient. With [`Up05`](RoundingMode::Up05), the digit
      /// that decides is the last decimal digit of the quotient toward zero, the number of steps.
      /// The value is never negative, so [`Ceiling`](RoundingMode::Ceiling) rounds as
      /// [`Up`](RoundingMode::Up) does and [`Floor`](RoundingMode::Floor) as
      /// [`Down`](RoundingMode::Down) does.
      ///
      /// `step` has the type of `self`; [`try_convert`](Self::try_convert) a step of another type
      /// first.
      ///
      /// # Errors
      ///
      /// Returns [`QuantizeError::InvalidStep`] if `step` is zero. Zero is a step like any other,
      /// of which only zero is a multiple, so no other value has a multiple to round to; unlike
      /// [`is_multiple_of`](Self::is_multiple_of), which has no error to report, this rejects it.
      /// Returns [`QuantizeError::OutOfRange`] if the selected multiple is outside the range of
      /// the type, which only rounding up can cause.
      ///
      /// # Examples
      ///
      /// ```
      #[doc = storage_decimal!(@use "Decimal, QuantizeError, RoundingMode", unsigned $kind $repr)]
      ///
      #[doc = concat!("type D = Decimal<U1, U1, ", stringify!($repr), ">;")]
      ///
      /// let step = D::parse("0.5")?;
      /// let value = D::parse("2.3")?;
      /// assert_eq!(value.quantize(&step, RoundingMode::Up)?, D::parse("2.5")?);
      /// assert_eq!(value.quantize(&step, RoundingMode::Down)?, D::parse("2")?);
      /// assert_eq!(value.quantize(&step, RoundingMode::HalfEven)?, D::parse("2.5")?);
      /// assert!(!value.is_multiple_of(&step));
      ///
      /// // 2.1 lies halfway between 2 and 2.2, which are 10 and 11 steps of 0.2.
      /// let tick = D::parse("0.2")?;
      /// let tie = D::parse("2.1")?;
      /// assert_eq!(tie.quantize(&tick, RoundingMode::HalfEven)?, D::parse("2")?);
      /// assert_eq!(tie.quantize(&tick, RoundingMode::HalfUp)?, D::parse("2.2")?);
      ///
      /// assert_eq!(value.quantize(&D::ZERO, RoundingMode::Up), Err(QuantizeError::InvalidStep));
      /// // 9.9 rounds up to 10, which has two integral digits.
      /// assert_eq!(D::MAX.quantize(&step, RoundingMode::Up), Err(QuantizeError::OutOfRange));
      /// # Ok::<(), Box<dyn core::error::Error>>(())
      /// ```
      #[must_use = "this returns the rounded value, without modifying the original"]
      pub const fn quantize(&self, step: &Self, mode: RoundingMode) -> Result<Self, QuantizeError> {
        if !int::$repr::is_positive($($by)* step.repr) {
          return Err(QuantizeError::InvalidStep);
        }
        let (_, remainder, away) =
          int::$repr::round_div($($by)* self.repr, $($by)* step.repr, mode);
        // The remainder is at most `self`, so the multiple below, `self - remainder`, exists and is
        // in range. Only the step up can leave the storage or the decimal range.
        let rounded = match int::$repr::checked_sub($($by)* self.repr, $($by)* remainder) {
          Some(below) if away => int::$repr::checked_add($($by)* below, $($by)* step.repr),
          below => below,
        };
        match rounded {
          Some(coeff) if Self::in_range($($by)* coeff) => Ok(Self::from_coeff(coeff)),
          _ => Err(QuantizeError::OutOfRange),
        }
      }

      /// Returns `true` if `self` is a multiple of `step`, an integer number of steps, without
      /// rounding anything: for example, whether a quantity is a whole number of lots.
      ///
      /// Zero is a step like any other, of which only zero is a multiple, while
      /// [`quantize`](Self::quantize) rejects a zero step.
      #[must_use]
      #[inline]
      pub const fn is_multiple_of(&self, step: &Self) -> bool {
        if int::$repr::is_zero($($by)* step.repr) {
          return int::$repr::is_zero($($by)* self.repr);
        }
        let (_, remainder) = int::$repr::div_rem($($by)* self.repr, $($by)* step.repr);
        int::$repr::is_zero($($by)* remainder)
      }

      /// The magnitude of the coefficient in the scratch of the conversions with a float of any
      /// format, and whether the value is negative.
      const fn wide_magnitude(&self) -> (WideFloatScratch<$repr>, bool) {
        (
          int::unsigned::b64::resize(storage_decimal!(@limbs $kind $repr self.repr)),
          false,
        )
      }

      /// The bits of the float of `format` nearest to the value, which the float module computes
      /// from the coefficient, in the float scratch of the storage.
      const fn float_bits(&self, format: int::float::FloatFormat) -> u64 {
        // The coefficient is its own magnitude. Read in two's complement, the 154 digits of a
        // `u512` or the 308 of a `u1024` could set the top bit. It is widened to the scratch, which
        // also holds the power of five and the shifted magnitude of every fraction count of a type
        // over the storage.
        let magnitude: FloatScratch<$repr> =
          int::unsigned::b64::resize(storage_decimal!(@limbs $kind $repr self.repr));
        float::float_bits(&magnitude, &Self::POWER_OF_FIVE, false, format)
      }

      /// The value whose coefficient is `magnitude`, or the error of a magnitude outside the
      /// range of the type: the overflow of the sign of the float for `None`, a magnitude beyond
      /// the float scratch of the storage, `NegOverflow` for a negative float that does not round
      /// to zero, and `PosOverflow` above `MAX`.
      const fn place_magnitude(
        magnitude: Option<FloatScratch<$repr>>,
        negative: bool,
      ) -> Result<Self, FromFloatError> {
        let magnitude = match magnitude {
          Some(magnitude) => magnitude,
          None if negative => return Err(FromFloatError::NegOverflow),
          None => return Err(FromFloatError::PosOverflow),
        };
        // A negative float that rounds to zero converts to zero.
        if int::unsigned::b64::is_zero(&magnitude) {
          return Ok(Self::ZERO);
        }
        if negative {
          return Err(FromFloatError::NegOverflow);
        }
        // Compared in the scratch, before the narrowing to the storage, which truncates.
        if !int::unsigned::b64::le(&magnitude, &Self::SCRATCH_MAX_COEFF) {
          return Err(FromFloatError::PosOverflow);
        }
        Ok(Self::from_coeff(int::$repr::from_limbs(
          int::unsigned::b64::resize(&magnitude),
        )))
      }
    }

    storage_decimal!(@shared $repr [$($by)*]);

    impl<I, F> UnsignedFixedDecimal for Decimal<I, F, $repr> where (I, F): Layout<$repr> {}
  };

  // `POWER_OF_FIVE` and the methods whose body is the same for both signs: the arm of each sign
  // emits them with its `$($by)*`.
  (@shared $repr:ident [$($by:tt)*]) => {
    impl<I, F> Decimal<I, F, $repr>
    where
      (I, F): Layout<$repr>,
    {
      /// Returns the remainder of `self` divided by `rhs`, or `None` if `rhs` is zero.
      ///
      /// The quotient is truncated toward zero, so the remainder has the sign of `self` and a
      /// magnitude below that of `rhs`: it is exact and always in range.
      /// [`is_multiple_of`](Self::is_multiple_of) tells whether the remainder is zero, and takes a
      /// step of zero too, of which only zero is a multiple.
      #[must_use]
      #[inline]
      pub const fn checked_rem(&self, rhs: &Self) -> Option<Self> {
        if int::$repr::is_zero($($by)* rhs.repr) {
          return None;
        }
        // Both values have `Fraction` digits, so the remainder of the coefficients is that of the
        // values. A coefficient is never the `MIN` of a signed storage, so the division does not
        // overflow, even for a divisor of `-1`.
        let (_, remainder) = int::$repr::div_rem($($by)* self.repr, $($by)* rhs.repr);
        Some(Self::from_coeff(remainder))
      }

      /// Adds two values, returning the limit that the sum passes if it is outside the range of
      /// the type: [`MAX`](Self::MAX) above the range and [`MIN`](Self::MIN) below it.
      #[must_use]
      #[inline]
      pub const fn saturating_add(&self, rhs: &Self) -> Self {
        match self.checked_add(rhs) {
          Some(sum) => sum,
          // A sum leaves the range on the side that `rhs` moves it to.
          None if int::$repr::is_positive($($by)* rhs.repr) => Self::MAX,
          None => Self::MIN,
        }
      }

      /// Subtracts `rhs` from `self`, returning the limit that the difference passes if it is
      /// outside the range of the type: [`MIN`](Self::MIN) below the range, which is zero for an
      /// unsigned storage, and [`MAX`](Self::MAX) above it.
      #[must_use]
      #[inline]
      pub const fn saturating_sub(&self, rhs: &Self) -> Self {
        match self.checked_sub(rhs) {
          Some(difference) => difference,
          // A difference leaves the range on the side that `rhs` moves it to, which the sign of
          // `self` does not tell: both operands of an unsigned difference below zero are positive
          // or zero.
          None if int::$repr::is_positive($($by)* rhs.repr) => Self::MIN,
          None => Self::MAX,
        }
      }

      /// The coefficient of the integral part, toward zero, and the remainder, the coefficient of
      /// the fraction, which has the sign of the value.
      const fn split_integral(&self) -> ($repr, $repr) {
        let (quotient, remainder) = int::$repr::div_rem($($by)* self.repr, $($by)* Self::SCALE);
        // The integral part is at most the value in magnitude, so the product is in range.
        (int::$repr::mul_pow10($($by)* quotient, Self::FRACTION), remainder)
      }

      /// Returns the integral part, rounded toward zero: `-1.9` gives `-1`. Never fails, because
      /// the integral part is at most the value in magnitude.
      #[must_use]
      #[inline]
      pub const fn trunc(&self) -> Self {
        Self::from_coeff(self.split_integral().0)
      }

      /// Returns the fraction, `self` less [`trunc`](Self::trunc), with the sign of `self`: `-1.9`
      /// gives `-0.9`. Never fails.
      #[must_use]
      #[inline]
      pub const fn fract(&self) -> Self {
        Self::from_coeff(self.split_integral().1)
      }

      /// Returns the largest integer at most `self`: `1.9` gives `1` and `-1.9` gives `-2`.
      ///
      /// # Errors
      ///
      /// Returns [`ConvertError::OutOfRange`] if that integer is outside the range of the type:
      /// for a negative value with a fraction whose integral digits are all `9`, whose floor is
      /// `-10^Integral`, and in a type without integral digits for every negative value. An
      /// unsigned storage has no negative value, so its `floor` never fails.
      #[must_use = "this returns the rounded value, without modifying the original"]
      pub const fn floor(&self) -> Result<Self, ConvertError> {
        let (integral, remainder) = self.split_integral();
        // The remainder has the sign of the value: only a negative value with a fraction steps
        // down from its integral part.
        if int::$repr::is_zero($($by)* remainder) || int::$repr::is_positive($($by)* remainder) {
          return Ok(Self::from_coeff(integral));
        }
        // The result is at most `10^(Integral + Fraction)` in magnitude, which the storage holds:
        // only the range of the type rejects it.
        match int::$repr::checked_sub($($by)* integral, $($by)* Self::SCALE) {
          Some(coeff) if Self::in_range($($by)* coeff) => Ok(Self::from_coeff(coeff)),
          _ => Err(ConvertError::OutOfRange),
        }
      }

      /// Returns the smallest integer at least `self`: `1.9` gives `2` and `-1.9` gives `-1`.
      ///
      /// # Errors
      ///
      /// Returns [`ConvertError::OutOfRange`] if that integer is outside the range of the type:
      /// for a positive value with a fraction whose integral digits are all `9`, whose ceiling is
      /// `10^Integral`, and in a type without integral digits for every positive value.
      #[must_use = "this returns the rounded value, without modifying the original"]
      pub const fn ceil(&self) -> Result<Self, ConvertError> {
        let (integral, remainder) = self.split_integral();
        // The remainder has the sign of the value: only a positive value with a fraction steps up
        // from its integral part.
        if !int::$repr::is_positive($($by)* remainder) {
          return Ok(Self::from_coeff(integral));
        }
        // The result is at most `10^(Integral + Fraction)` in magnitude, which the storage holds:
        // only the range of the type rejects it.
        match int::$repr::checked_add($($by)* integral, $($by)* Self::SCALE) {
          Some(coeff) if Self::in_range($($by)* coeff) => Ok(Self::from_coeff(coeff)),
          _ => Err(ConvertError::OutOfRange),
        }
      }

      /// Returns `true` if every fraction digit is zero: `2` and `-2` are integers, `1.9` is not.
      #[must_use]
      #[inline]
      pub const fn is_integer(&self) -> bool {
        int::$repr::is_zero($($by)* self.split_integral().1)
      }

      /// The number of digits of the magnitude of the coefficient, and the number of zeros that
      /// end them. Zero is the one digit `0`, which no zero ends.
      const fn coefficient_digits(&self) -> (u32, u32) {
        // The digit length of the storage, as a constant of its own: a nested item takes no
        // parameter of the impl around it.
        const LEN: usize = <<$repr as InlineCore>::DigitLen as typenum::Unsigned>::USIZE;
        let mut buf = [0; LEN];
        let start = int::$repr::write_digits($($by)* self.repr, &mut buf);
        let mut end = buf.len();
        while end - start > 1 && buf[end - 1] == b'0' {
          end -= 1;
        }
        // Both counts are at most the length of the buffer, so both fit.
        ((buf.len() - start) as u32, (buf.len() - end) as u32)
      }

      /// Returns the exponent of the first significant digit, the exponent that `{:e}` writes:
      /// `4` for `64250.5` and `-4` for `0.00012`. Zero gives 0.
      ///
      /// A value below one has a negative order of magnitude, down to `-Fraction` for one unit of
      /// the last digit.
      #[must_use]
      #[inline]
      pub const fn order_of_magnitude(&self) -> i32 {
        if int::$repr::is_zero($($by)* self.repr) {
          return 0;
        }
        // A coefficient has at most 309 digits and a type at most 308 fraction digits.
        self.coefficient_digits().0 as i32 - 1 - Self::FRACTION as i32
      }

      /// Returns the number of significant digits, from the first digit that is not zero to the
      /// last: the digits of the mantissa that `{:e}` writes. `64250.5` has 6 and `1500` has 2, in
      /// every type. Zero gives 1, the digit that `{:e}` writes for it.
      #[doc(alias = "digits")]
      #[must_use]
      #[inline]
      pub const fn significant_digits(&self) -> u32 {
        // Zero has one digit and no zero that ends it.
        let (digits, zeros) = self.coefficient_digits();
        digits - zeros
      }

      /// Returns the number of fraction digits that [`Display`](core::fmt::Display) writes for
      /// the value, without trailing zeros: 1 for `64250.5`, and 0 for an integer and for zero.
      ///
      /// It is at most the constant [`FRACTION`](Self::FRACTION), the fraction digits of the
      /// type. A [`Scaled`] has a third number beside these two, its
      /// [`scale`](crate::Scaled::scale), the fraction digits of its text: a `Scaled` `2.50` has
      /// one fraction digit and scale 2.
      #[doc(alias = "fractional_digit_count")]
      #[must_use]
      #[inline]
      pub const fn fraction_digits(&self) -> u32 {
        if int::$repr::is_zero($($by)* self.repr) {
          return 0;
        }
        Self::FRACTION.saturating_sub(self.coefficient_digits().1)
      }

      /// Rounds to `digits` significant digits with `mode`: to the multiple of
      /// `10^(order_of_magnitude + 1 - digits)` that `mode` selects, as [`RoundingMode`]
      /// describes, in the type of `self`. A value with at most `digits` significant digits, zero
      /// among them, is returned unchanged, whatever the count. A carry into the next power of
      /// ten keeps at most `digits` significant digits: `999.96` to four digits is `1000`.
      ///
      /// The count is a [`NonZero<u32>`](core::num::NonZero). A count that the code knows is a
      /// constant, `const FIVE: NonZero<u32> = NonZero::new(5).unwrap();`, which the compiler
      /// evaluates, so a zero there does not build. A count that comes from data is checked where
      /// it is read, with `NonZero::new(count)`, which is `None` for zero, or by reading it as a
      /// `NonZero<u32>`, and the code that reads it decides what a zero means.
      ///
      /// # Errors
      ///
      /// Returns [`ConvertError::OutOfRange`] if the rounded value is outside the range of the
      /// type, which only a carry into `10^Integral` can cause: `MAX` to one digit, with a mode
      /// that rounds it up.
      #[doc(alias("round_sf", "with_precision_round"))]
      #[must_use = "this returns the rounded value, without modifying the original"]
      pub const fn round_significant(
        &self,
        digits: core::num::NonZero<u32>,
        mode: RoundingMode,
      ) -> Result<Self, ConvertError> {
        // The count reaches `u32::MAX`, so it is compared before anything is subtracted from it.
        // Zero has one digit, so it is returned here too.
        let (len, _) = self.coefficient_digits();
        if digits.get() >= len {
          return Ok(*self);
        }
        let place = len - digits.get();
        let (rounded, _, _) =
          int::$repr::round_div($($by)* self.repr, $($by)* int::$repr::pow10(place), mode);
        // The product is at most `10^(Integral + Fraction)` in magnitude, which the storage holds:
        // only the range of the type rejects a carry.
        let coeff = int::$repr::mul_pow10($($by)* rounded, place);
        if Self::in_range($($by)* coeff) {
          Ok(Self::from_coeff(coeff))
        } else {
          Err(ConvertError::OutOfRange)
        }
      }

      /// `5^Fraction` in the float scratch of the storage, with its bit length: what the
      /// conversions with the floats divide or multiply by.
      const POWER_OF_FIVE: float::PowerOfFive<FloatScratch<$repr>> =
        float::PowerOfFive::new(Self::FRACTION);

      /// `5^Fraction` in the scratch of the conversions with a float of any format.
      const WIDE_POWER_OF_FIVE: float::PowerOfFive<WideFloatScratch<$repr>> =
        float::PowerOfFive::wide(Self::FRACTION);

      /// The value taken apart, for its rounding into a float of any format.
      const fn apart(&self) -> Unpacked {
        let (magnitude, negative) = self.wide_magnitude();
        let (leading, scale) = float::leading_quotient(&magnitude, &Self::WIDE_POWER_OF_FIVE);
        convert::of_scaled(
          Leading {
            negative,
            ..leading
          },
          scale,
        )
      }

      /// Converts the value to the nearest [`f128`](crate::aliases::f128), ties to even, rounded
      /// once, as [`to_f64`](Self::to_f64) converts it to an `f64`. Zero gives `+0`. A decimal
      /// other than zero is between `10^-308` and `10^308` in magnitude, so the result is never an
      /// infinity or a subnormal number.
      ///
      /// For interchange and display, not for arithmetic that must be exact.
      #[must_use]
      #[inline]
      pub const fn to_f128(&self) -> f128 {
        convert::nearest_f128(self.apart())
      }

      /// `value`, a float taken apart, rounded once to the fraction digits of the type.
      const fn round_apart(value: Unpacked, mode: RoundingMode) -> Result<Self, FromFloatError> {
        let parts = match convert::finite(value) {
          Ok(parts) => parts,
          Err(error) => return Err(error),
        };
        let magnitude: Option<FloatScratch<$repr>> =
          match float::round_wide_coefficient(parts, &Self::WIDE_POWER_OF_FIVE, mode) {
            // A magnitude beyond the narrower scratch is beyond the range.
            Some(magnitude) => int::unsigned::b64::checked_resize(&magnitude),
            None => None,
          };
        Self::place_magnitude(magnitude, parts.negative)
      }

      /// Converts the exact binary value of `value`, rounded once with `mode` to the fraction
      /// digits of the type, as [`round_from_f64`](Self::round_from_f64) converts an `f64`.
      ///
      /// For interchange and display, not for arithmetic that must be exact.
      ///
      /// # Errors
      ///
      /// Returns [`FromFloatError::Nan`](crate::FromFloatError::Nan) for NaN,
      /// [`Infinite`](crate::FromFloatError::Infinite) for an infinity, and for a rounded value
      /// outside the range of the type, [`PosOverflow`](crate::FromFloatError::PosOverflow) above
      /// [`MAX`](Self::MAX) and [`NegOverflow`](crate::FromFloatError::NegOverflow) below
      /// [`MIN`](Self::MIN), as every negative rounded value is for an unsigned storage.
      #[inline]
      pub const fn round_from_f128(value: f128, mode: RoundingMode) -> Result<Self, FromFloatError> {
        Self::round_apart(convert::of_f128(value), mode)
      }

      /// Converts the exact binary value of `value`, a float of any format, rounded once with
      /// `mode` to the fraction digits of the type. It is generic, so it is not `const`:
      /// [`round_from_f128`](Self::round_from_f128) converts any [`Float`](crate::Float) in a
      /// constant, through its `to_f128`, which is exact.
      ///
      /// For interchange and display, not for arithmetic that must be exact.
      ///
      /// # Errors
      ///
      /// Returns [`FromFloatError::Nan`](crate::FromFloatError::Nan) for NaN,
      /// [`Infinite`](crate::FromFloatError::Infinite) for an infinity, and for a rounded value
      /// outside the range of the type, [`PosOverflow`](crate::FromFloatError::PosOverflow) above
      /// [`MAX`](Self::MAX) and [`NegOverflow`](crate::FromFloatError::NegOverflow) below
      /// [`MIN`](Self::MIN), as every negative rounded value is for an unsigned storage.
      #[inline]
      pub fn round_from_float<S: BinaryFloat>(
        value: S,
        mode: RoundingMode,
      ) -> Result<Self, FromFloatError> {
        Self::round_apart(value.unpacked(Token::new()), mode)
      }

      /// Converts the value to the nearest `f64`, ties to even, rounded once: the float that
      /// parsing the text of the decimal gives. Zero gives `+0.0`. A decimal other than zero is
      /// between `10^-308` and `10^308` in magnitude, so the result is never an infinity. It is a
      /// subnormal float only for a value below `2^-1022`, which only a type with 308 fraction
      /// digits holds.
      ///
      /// For interchange and display, not for arithmetic that must be exact.
      #[must_use]
      #[inline]
      pub const fn to_f64(&self) -> f64 {
        f64::from_bits(Self::float_bits(self, int::float::FloatFormat::F64))
      }

      /// Converts the value to the nearest `f32`, ties to even, rounded once, as
      /// [`to_f64`](Self::to_f64) converts it to an `f64`; `x.to_f64() as f32` rounds twice and
      /// can differ. A magnitude that rounds to `2^128` or more, which only a type with at least 39
      /// integral digits holds, gives the infinity of the sign of the value. A magnitude that
      /// rounds below `2^-126`, which only a type with at least 38 fraction digits holds, gives a
      /// subnormal float, and one of at most `2^-150` a zero with the sign of the value, `-0.0`
      /// for a negative value. Zero gives `+0.0`.
      ///
      /// For interchange and display, not for arithmetic that must be exact.
      #[must_use]
      #[inline]
      pub const fn to_f32(&self) -> f32 {
        // The bits of an `f32` are the low 32, its sign bit among them.
        f32::from_bits(Self::float_bits(self, int::float::FloatFormat::F32) as u32)
      }

      /// Converts the exact binary value of `value`, rounded once with `mode` to the fraction
      /// digits of the type. `-0.0` converts to zero, and a negative value that rounds to zero
      /// converts to zero. [`from_f64_shortest`](Self::from_f64_shortest) reads the shortest text
      /// of the float instead.
      ///
      /// For interchange and display, not for arithmetic that must be exact.
      ///
      /// # Errors
      ///
      /// Returns [`FromFloatError::Nan`](crate::FromFloatError::Nan) for NaN,
      /// [`Infinite`](crate::FromFloatError::Infinite) for an infinity, and for a rounded value
      /// outside the range of the type, [`PosOverflow`](crate::FromFloatError::PosOverflow) above
      /// [`MAX`](Self::MAX) and [`NegOverflow`](crate::FromFloatError::NegOverflow) below
      /// [`MIN`](Self::MIN), as every negative rounded value is for an unsigned storage.
      #[inline]
      pub const fn round_from_f64(value: f64, mode: RoundingMode) -> Result<Self, FromFloatError> {
        match int::float::float_parts_f64(value) {
          Ok(parts) => Self::place_magnitude(
            float::round_coefficient(parts, &Self::POWER_OF_FIVE, mode),
            parts.negative,
          ),
          Err(error) => Err(error),
        }
      }

      /// Converts the exact binary value of `value`, as [`round_from_f64`](Self::round_from_f64)
      /// converts the `f64` of the same value, which every `f32` has.
      ///
      /// For interchange and display, not for arithmetic that must be exact.
      ///
      /// # Errors
      ///
      /// Returns the errors of `round_from_f64`.
      #[inline]
      pub const fn round_from_f32(value: f32, mode: RoundingMode) -> Result<Self, FromFloatError> {
        // The parts of the `f32` itself, which name the value of its `f64` with a shorter
        // significand.
        match int::float::float_parts_f32(value) {
          Ok(parts) => Self::place_magnitude(
            float::round_coefficient(parts, &Self::POWER_OF_FIVE, mode),
            parts.negative,
          ),
          Err(error) => Err(error),
        }
      }
    }
  };

  // The imports of an example, the listed items of the crate and the storage, in `rustfmt` order.
  (@use $items:literal, $sign:ident native $repr:ident) => {
    concat!("use karat::{", $items, ", typenum::U1};")
  };
  (@use $items:literal, signed wide $repr:ident) => {
    concat!("use karat::{", $items, ", ", stringify!($repr), ", typenum::U1};")
  };
  (@use $items:literal, unsigned wide $repr:ident) => {
    concat!("use karat::{", $items, ", typenum::U1, ", stringify!($repr), "};")
  };

  // A native coefficient compares with an integer literal, a wide one through its text.
  (@coeff native $coeff:literal) => {
    concat!(".repr(), ", $coeff)
  };
  (@coeff wide $coeff:literal) => {
    concat!(".repr().to_string(), \"", $coeff, "\"")
  };

  // The limbs of a coefficient, which the float module reads: a native coefficient converts to
  // two limbs, in two's complement for a signed storage, and a wide one lends its own.
  (@limbs native $repr:ident $coeff:expr) => {
    &int::$repr::to_limbs($coeff)
  };
  (@limbs wide $repr:ident $coeff:expr) => {
    $coeff.as_limbs()
  };
}

storage_decimal!(
  i8: signed native,
  i16: signed native,
  i32: signed native,
  i64: signed native,
  i128: signed native,
  i192: signed wide,
  i256: signed wide,
  i320: signed wide,
  i384: signed wide,
  i448: signed wide,
  i512: signed wide,
  i576: signed wide,
  i640: signed wide,
  i704: signed wide,
  i768: signed wide,
  i832: signed wide,
  i896: signed wide,
  i960: signed wide,
  i1024: signed wide,
  u8: unsigned native,
  u16: unsigned native,
  u32: unsigned native,
  u64: unsigned native,
  u128: unsigned native,
  u192: unsigned wide,
  u256: unsigned wide,
  u320: unsigned wide,
  u384: unsigned wide,
  u448: unsigned wide,
  u512: unsigned wide,
  u576: unsigned wide,
  u640: unsigned wide,
  u704: unsigned wide,
  u768: unsigned wide,
  u832: unsigned wide,
  u896: unsigned wide,
  u960: unsigned wide,
  u1024: unsigned wide,
);
