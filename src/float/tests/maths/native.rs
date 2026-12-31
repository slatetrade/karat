//! Tests for the functions of `f32` against those of `std` for `f64`, whose error is far below the
//! distance of two `f32`.

use core::f64::consts::{LN_2, LN_10, PI};

use super::{super::F32, Draws};
use crate::{
  FloatMaths,
  bigint::{Tier, tier},
};

/// The sine and the cosine of `π * x`. What `x` has beyond a multiple of a half is exact.
fn sin_cos_pi(x: f64) -> (f64, f64) {
  let quarters = (2.0 * x).round();
  let (sin, cos) = ((x - quarters / 2.0) * PI).sin_cos();
  // The cosine is `+0` for each of its zeros.
  match quarters.rem_euclid(4.0) as u8 {
    0 => (sin, cos),
    1 => (cos, 0.0 - sin),
    2 => (-sin, -cos),
    _ => (-cos, sin),
  }
}

/// A function of `f32` by its name, and the same for `f64`.
pub(super) type One = (&'static str, fn(&f32) -> f32, fn(f64) -> f64);
pub(super) type Two = (&'static str, fn(&f32, &f32) -> f32, fn(f64, f64) -> f64);
pub(super) type Integer = (&'static str, fn(&f32, i32) -> f32, fn(f64, i32) -> f64);

pub(super) const ONE: [One; 32] = [
  ("exp", FloatMaths::exp, f64::exp),
  ("exp2", FloatMaths::exp2, f64::exp2),
  ("exp10", FloatMaths::exp10, |x| 10.0f64.powf(x)),
  ("exp_m1", FloatMaths::exp_m1, f64::exp_m1),
  ("exp2_m1", FloatMaths::exp2_m1, |x| (x * LN_2).exp_m1()),
  ("exp10_m1", FloatMaths::exp10_m1, |x| (x * LN_10).exp_m1()),
  ("ln", FloatMaths::ln, f64::ln),
  ("log2", FloatMaths::log2, f64::log2),
  ("log10", FloatMaths::log10, f64::log10),
  ("ln_1p", FloatMaths::ln_1p, f64::ln_1p),
  ("log2_1p", FloatMaths::log2_1p, |x| x.ln_1p() / LN_2),
  ("log10_1p", FloatMaths::log10_1p, |x| x.ln_1p() / LN_10),
  ("cbrt", FloatMaths::cbrt, f64::cbrt),
  ("recip_sqrt", FloatMaths::recip_sqrt, |x| 1.0 / x.sqrt()),
  ("sin", FloatMaths::sin, f64::sin),
  ("cos", FloatMaths::cos, f64::cos),
  ("tan", FloatMaths::tan, f64::tan),
  ("sin_pi", FloatMaths::sin_pi, |x| sin_cos_pi(x).0),
  ("cos_pi", FloatMaths::cos_pi, |x| sin_cos_pi(x).1),
  ("tan_pi", FloatMaths::tan_pi, |x| {
    let (sin, cos) = sin_cos_pi(x);
    sin / cos
  }),
  ("asin", FloatMaths::asin, f64::asin),
  ("acos", FloatMaths::acos, f64::acos),
  ("atan", FloatMaths::atan, f64::atan),
  ("asin_pi", FloatMaths::asin_pi, |x| x.asin() / PI),
  ("acos_pi", FloatMaths::acos_pi, |x| x.acos() / PI),
  ("atan_pi", FloatMaths::atan_pi, |x| x.atan() / PI),
  ("sinh", FloatMaths::sinh, f64::sinh),
  ("cosh", FloatMaths::cosh, f64::cosh),
  ("tanh", FloatMaths::tanh, f64::tanh),
  ("asinh", FloatMaths::asinh, f64::asinh),
  ("acosh", FloatMaths::acosh, f64::acosh),
  // That of `f64` loses the digits of a negative number next to -1.
  ("atanh", FloatMaths::atanh, |x| x.abs().atanh().copysign(x)),
];

pub(super) const TWO: [Two; 5] = [
  ("log", FloatMaths::log, |x, base| x.ln() / base.ln()),
  ("powf", FloatMaths::powf, f64::powf),
  ("atan2", FloatMaths::atan2, f64::atan2),
  ("atan2_pi", FloatMaths::atan2_pi, |y, x| y.atan2(x) / PI),
  ("hypot", FloatMaths::hypot, f64::hypot),
];

pub(super) const INTEGER: [Integer; 3] = [
  ("powi", FloatMaths::powi, |x, n| x.powf(f64::from(n))),
  ("nth_root", FloatMaths::nth_root, |x, n| {
    let root = x.abs().powf(1.0 / f64::from(n));
    if n % 2 != 0 {
      root.copysign(x)
    } else if x < 0.0 {
      f64::NAN
    } else {
      root
    }
  }),
  ("compound", FloatMaths::compound, |x, n| {
    if x < -1.0 {
      f64::NAN
    } else {
      (f64::from(n) * x.ln_1p()).exp()
    }
  }),
];

/// Whether `result` is `value` rounded to nearest, or can be for the error of `value`.
fn is_rounded(result: f32, value: f64) -> bool {
  let edges = [1.0 - 1e-11, 1.0 + 1e-11].map(|factor| (value * factor) as f32);
  edges.contains(&result) || value.is_nan() && result.is_nan()
}

/// Whether the function `name` of `f64` is a reference at `x`. On 32-bit x86 Windows the sine, the
/// cosine and the tangent are those of x87, whose π has 66 bits: they reduce a large argument
/// wrongly, with an error of about `|x| * 2^-66`.
fn has_reference(name: &str, x: f64) -> bool {
  let is_of_x87 = cfg!(all(windows, target_arch = "x86")) && matches!(name, "sin" | "cos" | "tan");
  !is_of_x87 || x.abs() < 1024.0
}

/// Every function for random encodings, and for numbers of the exponents where most functions have
/// ordinary results.
#[test]
fn functions_of_f32_against_those_of_f64() {
  let count = match tier() {
    Tier::Full => 1u32 << 20,
    Tier::Debug => 1 << 9,
    Tier::Miri => 1,
  };
  let mut draws = Draws(151);
  for index in 0..count {
    let [x, y] = [(); 2].map(|()| {
      f32::from_bits(if index % 2 == 0 {
        draws.next() as u32
      } else {
        draws.float(F32, -26, 8) as u32
      })
    });
    let size = draws.integer(1, 100);
    let n = if draws.next() & 1 == 0 { size } else { -size };
    let (a, b) = (f64::from(x), f64::from(y));
    for (name, function, reference) in ONE {
      let (result, value) = (function(&x), reference(a));
      assert!(
        !has_reference(name, a) || is_rounded(result, value),
        "{name}({x:e}): {result:e}, {value:e}"
      );
    }
    for (name, function, reference) in TWO {
      let (result, value) = (function(&x, &y), reference(a, b));
      assert!(
        is_rounded(result, value),
        "{name}({x:e}, {y:e}): {result:e}, {value:e}"
      );
    }
    for (name, function, reference) in INTEGER {
      let (result, value) = (function(&x, n), reference(a, n));
      assert!(
        is_rounded(result, value),
        "{name}({x:e}, {n}): {result:e}, {value:e}"
      );
    }
    let (sin, cos) = FloatMaths::sin_cos(&x);
    assert!(
      !has_reference("sin", a) || is_rounded(sin, a.sin()) && is_rounded(cos, a.cos()),
      "sin_cos({x:e}): {sin:e}, {cos:e}"
    );
    let ((sin, cos), of_f64) = (FloatMaths::sin_cos_pi(&x), sin_cos_pi(a));
    assert!(
      is_rounded(sin, of_f64.0) && is_rounded(cos, of_f64.1),
      "sin_cos_pi({x:e}): {sin:e}, {cos:e}"
    );
  }
}
