//! The probes of `Float`: its text (shortest and at a precision, which the formatter chooses when
//! it runs), its parsing and its mathematical functions, for a format of each buffer and of each
//! number of limbs.

use core::fmt;

use karat::{
  aliases::{f16, f128},
  f80,
};

/// The probes of one format.
macro_rules! formats {
  ($($bits:literal: $float:ty;)+) => {$(
    probe!("float", "operators", "display", $bits, l 0, p 0;
      fn(x: &$float, f: &mut fmt::Formatter<'_>) fmt::Display::fmt(x, f));
    probe!("float", "inherent", "parse", $bits, l 0, p 1;
      fn(text: &str) <$float>::parse(text));
    probe!("float", "inherent", "exp", $bits, l 0, p 1;
      fn(x: &$float) x.exp());
    probe!("float", "inherent", "exp10_m1", $bits, l 0, p 1;
      fn(x: &$float) x.exp10_m1());
    probe!("float", "inherent", "log2", $bits, l 0, p 1;
      fn(x: &$float) x.log2());
    probe!("float", "inherent", "log", $bits, l 0, p 1;
      fn(x: &$float, y: &$float) x.log(y));
    probe!("float", "inherent", "powf", $bits, l 0, p 1;
      fn(x: &$float, y: &$float) x.powf(y));
    probe!("float", "inherent", "compound", $bits, l 0, p 1;
      fn(x: &$float, n: i32) x.compound(n));
    probe!("float", "inherent", "tan", $bits, l 0, p 1;
      fn(x: &$float) x.tan());
    probe!("float", "inherent", "sin_cos", $bits, l 0, p 1;
      fn(x: &$float) x.sin_cos());
    probe!("float", "inherent", "acos", $bits, l 0, p 1;
      fn(x: &$float) x.acos());
    probe!("float", "inherent", "atan2", $bits, l 0, p 1;
      fn(x: &$float, y: &$float) x.atan2(y));
    probe!("float", "inherent", "asinh", $bits, l 0, p 1;
      fn(x: &$float) x.asinh());
    probe!("float", "inherent", "hypot", $bits, l 0, p 1;
      fn(x: &$float, y: &$float) x.hypot(y));
    probe!("float", "inherent", "recip_sqrt", $bits, l 0, p 1;
      fn(x: &$float) x.recip_sqrt());
  )+};
}

formats! {
  16: f16;
  80: f80;
  128: f128;
}
