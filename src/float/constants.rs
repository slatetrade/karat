//! The mathematical constants of the floats: one table of their digits, which every use reads.

use super::{format::Spec, parse};
use crate::RoundingMode;

/// Passes the mathematical constants to the macro `$callback`, after the tokens `$args`: for each
/// its docs, its name and its 60 first significant digits, rounded, 24 more than tell the values
/// of `f128` apart.
macro_rules! float_constants {
  ($callback:ident! $args:tt) => {
    $callback! { $args
      /// Archimedes' constant, `π`.
      PI = "3.14159265358979323846264338327950288419716939937510582097494";
      /// The circle constant `τ`, `2π`.
      TAU = "6.28318530717958647692528676655900576839433879875021164194989";
      /// Euler's number, `e`.
      E = "2.71828182845904523536028747135266249775724709369995957496697";
      /// The golden ratio, `φ`.
      GOLDEN_RATIO = "1.61803398874989484820458683436563811772030917980576286213545";
      /// The Euler-Mascheroni constant, `γ`.
      EULER_GAMMA = "0.577215664901532860606512090082402431042159335939923598805767";
      /// `sqrt(2)`.
      SQRT_2 = "1.41421356237309504880168872420969807856967187537694807317668";
      /// `1 / sqrt(2)`.
      FRAC_1_SQRT_2 = "0.707106781186547524400844362104849039284835937688474036588340";
      /// `ln(2)`.
      LN_2 = "0.693147180559945309417232121458176568075500134360255254120680";
      /// `ln(10)`.
      LN_10 = "2.30258509299404568401799145468436420760110148862877297603333";
      /// `log2(e)`.
      LOG2_E = "1.44269504088896340735992468100189213742664595415298593413545";
      /// `log2(10)`.
      LOG2_10 = "3.32192809488736234787031942948939017586483139302458061205476";
      /// `log10(e)`.
      LOG10_E = "0.434294481903251827651128918916605082294397005803666566114454";
      /// `log10(2)`.
      LOG10_2 = "0.301029995663981195213738894724493026768189881462108541310427";
      /// `π / 2`.
      FRAC_PI_2 = "1.57079632679489661923132169163975144209858469968755291048747";
      /// `π / 3`.
      FRAC_PI_3 = "1.04719755119659774615421446109316762806572313312503527365831";
      /// `π / 4`.
      FRAC_PI_4 = "0.785398163397448309615660845819875721049292349843776455243736";
      /// `π / 6`.
      FRAC_PI_6 = "0.523598775598298873077107230546583814032861566562517636829157";
      /// `π / 8`.
      FRAC_PI_8 = "0.392699081698724154807830422909937860524646174921888227621868";
      /// `1 / π`.
      FRAC_1_PI = "0.318309886183790671537767526745028724068919291480912897495335";
      /// `2 / π`.
      FRAC_2_PI = "0.636619772367581343075535053490057448137838582961825794990669";
      /// `2 / sqrt(π)`.
      FRAC_2_SQRT_PI = "1.12837916709551257389615890312154517168810125865799771368817";
    }
  };
}

/// Declares the mathematical constants in a trait, of the type `$type`.
macro_rules! declare_constants {
  ([$type:ty] $($(#[$doc:meta])+ $name:ident = $digits:literal;)+) => {$(
    $(#[$doc])+
    const $name: $type;
  )+};
}

pub(super) use declare_constants;
pub(super) use float_constants;

/// The bits in `F` of the constant that `digits` write, rounded to nearest, ties to even.
pub(super) const fn bits<F: Spec>(digits: &str) -> u128 {
  match parse::rounded::<F>(digits, RoundingMode::HalfEven) {
    Ok(bits) => bits,
    Err(_) => panic!("the digits of a constant are a number"),
  }
}

/// `180 / π` and `π / 180`, by which `to_degrees` and `to_radians` multiply, to 60 significant
/// digits.
pub(super) const DEGREES: &str = "57.2957795130823208767981548141051703324054724665643215491602";
pub(super) const RADIANS: &str = "0.0174532925199432957692369076848861271344287188854172545609719";
