//! The probes of `Float`: its text (shortest and at a precision, which the formatter chooses when
//! it runs) and its parsing, for a format of each buffer.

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
  )+};
}

formats! {
  16: f16;
  80: f80;
  128: f128;
}
