//! The formats of `Float` that a column of floats holds.

use typenum::{U1, U2, U3, U4, U5, U7, U8, U10};

use crate::{FiniteOnly, Float, Ieee, NanOnly};

/// Implemented only for the formats of which an `f32` holds every value, so that a column of floats
/// holds them too.
#[diagnostic::on_unimplemented(
  message = "no column of floats holds every value of this format: store its `CanonicalText`",
  label = "`f80` and `f128` have values that an `f32` does not hold",
  note = "to compute with it in SQL, round it to an `f64` by `to_f64`"
)]
pub trait FitsReal {}

/// Implements [`FitsReal`] for formats.
macro_rules! fits_real {
  ($(($exponent:ty, $significand:ty, $encoding:ty)),+ $(,)?) => {$(
    impl FitsReal for ($exponent, $significand, $encoding) {}

    // An `f32` has this `From` for a format whose every value it holds, and for no other.
    const _: fn(Float<$exponent, $significand, $encoding>) -> f32 = <f32 as From<_>>::from;
  )+};
}

fits_real! {
  (U5, U10, Ieee),
  (U8, U7, Ieee),
  (U4, U3, NanOnly),
  (U5, U2, Ieee),
  (U2, U3, FiniteOnly),
  (U3, U2, FiniteOnly),
  (U2, U1, FiniteOnly),
}
