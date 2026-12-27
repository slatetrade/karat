//! The list of the mathematical functions with their documentation, and the methods that each
//! storage of [`Float`](crate::Float) makes of it. The trait `FloatMaths` reads the same list.

/// Passes the mathematical functions to the macro `$callback`, after the tokens `$args`. An entry
/// has the rules on special operands as its docs, the function by its module, the names of its form
/// with a mode and of the one with the exceptions too, what it computes, and its second operand if
/// it has one: a float of the same type, or an integer with its type.
macro_rules! float_functions {
  ($callback:ident! $args:tt) => {
    $callback! { $args
      /// It is 1 for a zero, `+∞` for positive infinity and `+0` for negative infinity. A NaN
      /// comes back quieted, and an unsupported [`X87`](crate::X87) operand gives the default NaN.
      exponential::exp => exp_round, exp_status, "e^self";

      /// It is 1 for a zero, `+∞` for positive infinity and `+0` for negative infinity. A NaN
      /// comes back quieted, and an unsupported [`X87`](crate::X87) operand gives the default NaN.
      exponential::exp2 => exp2_round, exp2_status, "2^self";

      /// It is 1 for a zero, `+∞` for positive infinity and `+0` for negative infinity. A NaN
      /// comes back quieted, and an unsupported [`X87`](crate::X87) operand gives the default NaN.
      exponential::exp10 => exp10_round, exp10_status, "10^self";

      /// It keeps the digits that the power and a subtraction lose next to zero. A zero comes back
      /// as it is, positive infinity gives `+∞`, and negative infinity gives -1. A NaN comes back
      /// quieted, and an unsupported [`X87`](crate::X87) operand gives the default NaN.
      exponential::exp_m1 => exp_m1_round, exp_m1_status, "e^self - 1";

      /// It keeps the digits that the power and a subtraction lose next to zero. A zero comes back
      /// as it is, positive infinity gives `+∞`, and negative infinity gives -1. A NaN comes back
      /// quieted, and an unsupported [`X87`](crate::X87) operand gives the default NaN.
      exponential::exp2_m1 => exp2_m1_round, exp2_m1_status, "2^self - 1";

      /// It keeps the digits that the power and a subtraction lose next to zero. A zero comes back
      /// as it is, positive infinity gives `+∞`, and negative infinity gives -1. A NaN comes back
      /// quieted, and an unsupported [`X87`](crate::X87) operand gives the default NaN.
      exponential::exp10_m1 => exp10_m1_round, exp10_m1_status, "10^self - 1";

      /// A zero gives `-∞`, whatever the mode, or the NaN with a sign in a format without
      /// infinities, one gives `+0`, and positive infinity `+∞`. A negative value, negative infinity
      /// included, gives the default NaN. A NaN comes back quieted, and an unsupported
      /// [`X87`](crate::X87) operand gives the default NaN.
      logarithm::ln => ln_round, ln_status, "ln(self)";

      /// A zero gives `-∞`, whatever the mode, or the NaN with a sign in a format without
      /// infinities, one gives `+0`, and positive infinity `+∞`. A negative value, negative infinity
      /// included, gives the default NaN. A NaN comes back quieted, and an unsupported
      /// [`X87`](crate::X87) operand gives the default NaN.
      logarithm::log2 => log2_round, log2_status, "log2(self)";

      /// A zero gives `-∞`, whatever the mode, or the NaN with a sign in a format without
      /// infinities, one gives `+0`, and positive infinity `+∞`. A negative value, negative infinity
      /// included, gives the default NaN. A NaN comes back quieted, and an unsupported
      /// [`X87`](crate::X87) operand gives the default NaN.
      logarithm::log10 => log10_round, log10_status, "log10(self)";

      /// It keeps the digits that a sum with 1 loses next to zero. A zero comes back as it is, -1
      /// gives `-∞`, whatever the mode, or the NaN with a sign in a format without infinities, and
      /// positive infinity gives `+∞`. A value below -1 gives the default NaN. A NaN comes back
      /// quieted, and an unsupported [`X87`](crate::X87) operand gives the default NaN.
      logarithm::ln_1p => ln_1p_round, ln_1p_status, "ln(1 + self)";

      /// It keeps the digits that a sum with 1 loses next to zero. A zero comes back as it is, -1
      /// gives `-∞`, whatever the mode, or the NaN with a sign in a format without infinities, and
      /// positive infinity gives `+∞`. A value below -1 gives the default NaN. A NaN comes back
      /// quieted, and an unsupported [`X87`](crate::X87) operand gives the default NaN.
      logarithm::log2_1p => log2_1p_round, log2_1p_status, "log2(1 + self)";

      /// It keeps the digits that a sum with 1 loses next to zero. A zero comes back as it is, -1
      /// gives `-∞`, whatever the mode, or the NaN with a sign in a format without infinities, and
      /// positive infinity gives `+∞`. A value below -1 gives the default NaN. A NaN comes back
      /// quieted, and an unsupported [`X87`](crate::X87) operand gives the default NaN.
      logarithm::log10_1p => log10_1p_round, log10_1p_status, "log10(1 + self)";

      /// Where one of the two logarithms is infinite or zero, it is what their division gives, with
      /// `-∞` for the logarithm of a zero and `+0` for that of one: an infinity for a base of one, a
      /// zero for an infinite base, and the default NaN for two zeros or two infinities. A NaN
      /// operand comes first: the first of them comes back quieted, and an unsupported
      /// [`X87`](crate::X87) operand gives the default NaN. Of other operands, a negative one gives
      /// the default NaN too.
      logarithm::log => log_round, log_status, "ln(self) / ln(base)", base;

      /// It is 1 for an `exponent` of zero and for a `self` of 1, whatever the other operand is, a
      /// quiet NaN included. Otherwise the first NaN operand comes back quieted. A negative number
      /// to a power that is no integer gives the default NaN, and a negative zero or infinity to
      /// such a power what the positive one gives. A negative `self`, a zero and an infinity
      /// included, gives a negative result for an odd integer. A zero to a negative power gives an
      /// infinity, whatever the mode, or the NaN in a format without infinities. An infinite
      /// `exponent` gives 1 for a `self` of -1, and otherwise `+0` or `+∞`, as the magnitude of
      /// `self` is below or above 1. An unsupported [`X87`](crate::X87) operand gives the default
      /// NaN.
      power::powf => powf_round, powf_status, "self^exponent", exponent;

      /// It is 1 for an `exponent` of zero, for a quiet NaN too. A negative `self`, a zero and an
      /// infinity included, gives a negative result for an odd `exponent`. A zero to a negative
      /// power gives an infinity, whatever the mode, or the NaN in a format without infinities. A
      /// NaN comes back quieted otherwise, and an unsupported [`X87`](crate::X87) operand gives the
      /// default NaN.
      power::powi => powi_round, powi_status, "self^exponent", exponent: i32;

      /// A negative `self`, negative infinity included, has a negative root for an odd `degree`,
      /// and gives the default NaN for an even one. A `degree` of zero gives the default NaN for
      /// every `self`. A zero gives a zero, and for a negative `degree` an infinity, whatever the
      /// mode, or the NaN in a format without infinities: with the sign of `self` for an odd
      /// `degree`, and positive for an even one. Positive infinity gives itself, and for a negative
      /// `degree` `+0`. A NaN comes back quieted, and an unsupported [`X87`](crate::X87) operand
      /// gives the default NaN.
      power::nth_root => nth_root_round, nth_root_status, "self^(1 / degree)", degree: i32;

      /// A negative value has a negative root. A zero and an infinity come back as they are, and a
      /// NaN quieted. An unsupported [`X87`](crate::X87) operand gives the default NaN.
      power::cbrt => cbrt_round, cbrt_status, "self^(1 / 3)";

      /// It is what one becomes at an interest of `self` in each of so many `periods`, and it keeps
      /// the digits of a small `self` that a sum with 1 loses. A `self` below -1 gives the default
      /// NaN. Otherwise the result is 1 for no `periods`, for a quiet NaN too. A `self` of -1 gives
      /// `+0`, and for negative `periods` `+∞`, whatever the mode, or the NaN in a format without
      /// infinities. Positive infinity gives `+∞`, and for negative `periods` `+0`. A NaN comes
      /// back quieted otherwise, and an unsupported [`X87`](crate::X87) operand gives the default
      /// NaN.
      power::compound => compound_round, compound_status, "(1 + self)^periods", periods: i32;

      /// The angle is in radians, however large. A zero comes back as it is, and an infinity gives
      /// the default NaN. A NaN comes back quieted, and an unsupported [`X87`](crate::X87) operand
      /// gives the default NaN.
      circular::sin => sin_round, sin_status, "sin(self)";

      /// The angle is in radians, however large. It is 1 for a zero, and an infinity gives the
      /// default NaN. A NaN comes back quieted, and an unsupported [`X87`](crate::X87) operand
      /// gives the default NaN.
      circular::cos => cos_round, cos_status, "cos(self)";

      /// The angle is in radians, however large. A zero comes back as it is, and an infinity gives
      /// the default NaN. Only `f16` has operands whose tangent is beyond its largest number,
      /// `±177.5`. A NaN comes back quieted, and an unsupported [`X87`](crate::X87) operand gives
      /// the default NaN.
      circular::tan => tan_round, tan_status, "tan(self)";

      /// The angle is in half turns. It is exact for a multiple of 1/2: 1 or -1, and for an integer
      /// a zero with the sign of `self`. An infinity gives the default NaN. A NaN comes back
      /// quieted, and an unsupported [`X87`](crate::X87) operand gives the default NaN.
      circular::sin_pi => sin_pi_round, sin_pi_status, "sin(π * self)";

      /// The angle is in half turns. It is exact for a multiple of 1/2: 1 for an even integer, -1
      /// for an odd one, and `+0` between them. An infinity gives the default NaN. A NaN comes back
      /// quieted, and an unsupported [`X87`](crate::X87) operand gives the default NaN.
      circular::cos_pi => cos_pi_round, cos_pi_status, "cos(π * self)";

      /// The angle is in half turns. An integer `n` gives a zero with the sign of `self` if it is
      /// even, and with the other one if it is odd. `n + 1/2` gives `+∞` for an even `n` and `-∞`
      /// for an odd one, whatever the mode, or the NaN with that sign in a format without
      /// infinities. An infinity gives the default NaN. A NaN comes back quieted, and an
      /// unsupported [`X87`](crate::X87) operand gives the default NaN.
      circular::tan_pi => tan_pi_round, tan_pi_status, "tan(π * self)";

      /// The angle is in radians, from `-π/2` to `π/2`. A zero comes back as it is. A magnitude
      /// above 1, an infinity included, gives the default NaN. A NaN comes back quieted, and an
      /// unsupported [`X87`](crate::X87) operand gives the default NaN.
      inverse::asin => asin_round, asin_status, "asin(self)";

      /// The angle is in radians, from `+0`, for 1, to `π`. A magnitude above 1, an infinity
      /// included, gives the default NaN. A NaN comes back quieted, and an unsupported
      /// [`X87`](crate::X87) operand gives the default NaN.
      inverse::acos => acos_round, acos_status, "acos(self)";

      /// The angle is in radians, from `-π/2` to `π/2`, which the infinities give, rounded as any
      /// other. A zero comes back as it is. A NaN comes back quieted, and an unsupported
      /// [`X87`](crate::X87) operand gives the default NaN.
      inverse::atan => atan_round, atan_status, "atan(self)";

      /// The angle is in half turns, from -1/2 to 1/2. A zero comes back as it is. A magnitude
      /// above 1, an infinity included, gives the default NaN. A NaN comes back quieted, and an
      /// unsupported [`X87`](crate::X87) operand gives the default NaN.
      inverse::asin_pi => asin_pi_round, asin_pi_status, "asin(self) / π";

      /// The angle is in half turns, from `+0`, for 1, to 1. A magnitude above 1, an infinity
      /// included, gives the default NaN. A NaN comes back quieted, and an unsupported
      /// [`X87`](crate::X87) operand gives the default NaN.
      inverse::acos_pi => acos_pi_round, acos_pi_status, "acos(self) / π";

      /// The angle is in half turns, from -1/2 to 1/2, which the infinities give. A zero comes back
      /// as it is. A NaN comes back quieted, and an unsupported [`X87`](crate::X87) operand gives
      /// the default NaN.
      inverse::atan_pi => atan_pi_round, atan_pi_status, "atan(self) / π";

      /// It is the angle of the point `(x, self)` in radians, from `-π` to `π`. A NaN operand comes
      /// first: the first of them comes back quieted, and an unsupported [`X87`](crate::X87)
      /// operand gives the default NaN. The result has the sign of `self`. A zero `self` gives a
      /// zero for a positive `x` and for `+0`, and `π` for a negative `x` and for `-0`. Any other
      /// `self` gives `π/2` for a zero `x`. An infinite `x` gives a zero or `π` in the same way, an
      /// infinite `self` `π/2`, and two infinities `π/4` or `3π/4`.
      inverse::atan2 => atan2_round, atan2_status, "atan2(self, x)", x;

      /// It is the angle of the point `(x, self)` in half turns, from -1 to 1. A NaN operand comes
      /// first: the first of them comes back quieted, and an unsupported [`X87`](crate::X87)
      /// operand gives the default NaN. The result has the sign of `self`. A zero `self` gives a
      /// zero for a positive `x` and for `+0`, and 1 for a negative `x` and for `-0`. Any other
      /// `self` gives 1/2 for a zero `x`. An infinite `x` gives a zero or 1 in the same way, an
      /// infinite `self` 1/2, and two infinities 1/4 or 3/4.
      inverse::atan2_pi => atan2_pi_round, atan2_pi_status, "atan2(self, x) / π", x;

      /// A zero and an infinity come back as they are. A NaN comes back quieted, and an unsupported
      /// [`X87`](crate::X87) operand gives the default NaN.
      hyperbolic::sinh => sinh_round, sinh_status, "sinh(self)";

      /// It is 1 for a zero, and `+∞` for an infinity. A NaN comes back quieted, and an unsupported
      /// [`X87`](crate::X87) operand gives the default NaN.
      hyperbolic::cosh => cosh_round, cosh_status, "cosh(self)";

      /// A zero comes back as it is, and an infinity gives 1 with its sign. A NaN comes back
      /// quieted, and an unsupported [`X87`](crate::X87) operand gives the default NaN.
      hyperbolic::tanh => tanh_round, tanh_status, "tanh(self)";

      /// A zero and an infinity come back as they are. A NaN comes back quieted, and an unsupported
      /// [`X87`](crate::X87) operand gives the default NaN.
      hyperbolic::asinh => asinh_round, asinh_status, "asinh(self)";

      /// It is `+0` for 1, and positive infinity comes back as it is. Anything below 1, negative
      /// infinity included, gives the default NaN. A NaN comes back quieted, and an unsupported
      /// [`X87`](crate::X87) operand gives the default NaN.
      hyperbolic::acosh => acosh_round, acosh_status, "acosh(self)";

      /// A zero comes back as it is. 1 and -1 give an infinity with their sign, whatever the mode,
      /// or the NaN with that sign in a format without infinities. A magnitude above 1, an infinity
      /// included, gives the default NaN. A NaN comes back quieted, and an unsupported
      /// [`X87`](crate::X87) operand gives the default NaN.
      hyperbolic::atanh => atanh_round, atanh_status, "atanh(self)";

      /// It overflows only where the exact value does. An infinity and anything but a signaling NaN
      /// give `+∞`, and otherwise the first NaN operand comes back quieted. A zero gives the
      /// magnitude of the other operand, `+0` for two. An unsupported [`X87`](crate::X87) operand
      /// gives the default NaN.
      algebraic::hypot => hypot_round, hypot_status, "sqrt(self^2 + other^2)", other;

      /// A zero gives the infinity of its sign, whatever the mode, or the NaN with that sign in a
      /// format without infinities, and positive infinity gives `+0`. Any other negative value,
      /// negative infinity included, gives the default NaN. A NaN comes back quieted, and an
      /// unsupported [`X87`](crate::X87) operand gives the default NaN.
      algebraic::recip_sqrt => recip_sqrt_round, recip_sqrt_status, "1 / sqrt(self)";
    }
  };
}

/// The type of a second operand: a float, or the integer that the list names.
macro_rules! operand_type {
  () => {
    &Self
  };
  ($integer:ty) => {
    $integer
  };
}

/// Passes the functions that give two numbers, as [`float_functions`] passes the others.
macro_rules! float_pairs {
  ($callback:ident! $args:tt) => {
    $callback! { $args
      /// The two share their evaluations, and together cost little more than one of them. The angle
      /// is in radians, however large. A zero gives itself and 1, and an infinity the default NaN
      /// twice. A NaN comes back quieted, twice, and an unsupported [`X87`](crate::X87) operand
      /// gives the default NaN twice.
      circular::sin_cos => sin_cos_round, sin_cos_status, "(sin(self), cos(self))";

      /// The two share their evaluations, and together cost little more than one of them. The angle
      /// is in half turns. Special operands give what `sin_pi` and `cos_pi` give.
      circular::sin_cos_pi => sin_cos_pi_round, sin_cos_pi_status, "(sin(π * self), cos(π * self))";
    }
  };
}

/// Emits the functions of the list for a storage impl: each in a given mode, to nearest, ties to
/// even, and with the exceptions that it raised.
macro_rules! float_methods {
  ([] $(
    $(#[$rules:meta])+
    $module:ident::$function:ident => $round:ident, $status:ident, $value:literal
      $(, $operand:ident $(: $integer:ty)?)?;
  )+) => {$(
    #[doc = concat!("Returns `", $value, "`, the exact value rounded once with `mode`.")]
    #[doc = ""]
    $(#[$rules])+
    #[must_use]
    #[inline]
    pub const fn $round(
      &self
      $(, $operand: $crate::float::maths::methods::operand_type!($($integer)?))?,
      mode: RoundingMode,
    ) -> Self {
      let value = $crate::float::maths::$module::$function::<(E, M, C)>(
        self.word()
        $(, $crate::float::maths::methods::operand_word!($operand $(, $integer)?))?
      );
      Self::of_word($crate::float::maths::finish::<(E, M, C)>(value, mode))
    }

    #[doc = concat!(
      "Returns `", $value, "`, the exact value rounded once to nearest, ties to even.\n\n",
      "See [`", stringify!($round), "`](Self::", stringify!($round),
      ") for the rules on special operands."
    )]
    #[must_use]
    #[inline]
    pub const fn $function(
      &self
      $(, $operand: $crate::float::maths::methods::operand_type!($($integer)?))?
    ) -> Self {
      self.$round($($operand,)? RoundingMode::HalfEven)
    }

    #[doc = concat!(
      "Returns [`", stringify!($round), "`](Self::", stringify!($round),
      ") and the exceptions that it raised."
    )]
    ///
    /// It is invalid where the function has no value and for a signaling NaN (including an
    /// unsupported [`X87`](crate::X87) encoding). An infinity that finite operands give exactly, as
    /// zero gives as its logarithm, raises the division by zero.
    #[must_use]
    #[inline]
    pub const fn $status(
      &self
      $(, $operand: $crate::float::maths::methods::operand_type!($($integer)?))?,
      mode: RoundingMode,
    ) -> (Self, FloatExceptions) {
      let value = $crate::float::maths::$module::$function::<(E, M, C)>(
        self.word()
        $(, $crate::float::maths::methods::operand_word!($operand $(, $integer)?))?
      );
      let (word, raised) = $crate::float::maths::finish_status::<(E, M, C)>(value, mode);
      (Self::of_word(word), raised)
    }
  )+};
}

/// As [`float_methods`], for the functions that give two numbers.
macro_rules! pair_methods {
  ([] $(
    $(#[$rules:meta])+
    $module:ident::$function:ident => $round:ident, $status:ident, $value:literal;
  )+) => {$(
    #[doc = concat!("Returns `", $value, "`, each the exact value rounded once with `mode`.")]
    #[doc = ""]
    $(#[$rules])+
    #[must_use]
    #[inline]
    pub const fn $round(&self, mode: RoundingMode) -> (Self, Self) {
      let (first, second) = $crate::float::maths::$module::$function::<(E, M, C)>(self.word());
      (
        Self::of_word($crate::float::maths::finish::<(E, M, C)>(first, mode)),
        Self::of_word($crate::float::maths::finish::<(E, M, C)>(second, mode)),
      )
    }

    #[doc = concat!(
      "Returns `", $value, "`, each the exact value rounded once to nearest, ties to even.\n\n",
      "See [`", stringify!($round), "`](Self::", stringify!($round),
      ") for the rules on special operands."
    )]
    #[must_use]
    #[inline]
    pub const fn $function(&self) -> (Self, Self) {
      self.$round(RoundingMode::HalfEven)
    }

    #[doc = concat!(
      "Returns [`", stringify!($round), "`](Self::", stringify!($round),
      ") and the exceptions that the two raised."
    )]
    ///
    /// It is invalid for an infinity and for a signaling NaN (including an unsupported
    /// [`X87`](crate::X87) encoding).
    #[must_use]
    #[inline]
    pub const fn $status(&self, mode: RoundingMode) -> ((Self, Self), FloatExceptions) {
      let (first, second) = $crate::float::maths::$module::$function::<(E, M, C)>(self.word());
      let (first, raised) = $crate::float::maths::finish_status::<(E, M, C)>(first, mode);
      let (second, others) = $crate::float::maths::finish_status::<(E, M, C)>(second, mode);
      (
        (Self::of_word(first), Self::of_word(second)),
        raised.union(&others),
      )
    }
  )+};
}

/// The second operand as a function takes it: the bits of a float, or an integer.
macro_rules! operand_word {
  ($operand:ident) => {
    $operand.word()
  };
  ($operand:ident, $integer:ty) => {
    $operand
  };
}

pub(in crate::float) use float_functions;
pub(in crate::float) use float_methods;
pub(in crate::float) use float_pairs;
pub(in crate::float) use operand_type;
pub(in crate::float) use operand_word;
pub(in crate::float) use pair_methods;
