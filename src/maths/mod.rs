//! The numbers and the series that the mathematical functions compute with: floating point of a few
//! limbs, whose operations carry a bound of the error, for every type that rounds its results from
//! it.
//!
//! A series returns its value alone. How far that value can be from the exact one depends on the
//! arguments that the series gets, so each family of functions states the bound where it calls one.

pub(crate) use approx::{Approx, larger};
pub(crate) use bigfloat::BigFloat;

mod approx;
mod bigfloat;
pub(crate) mod consts;
pub(crate) mod series;
#[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
mod tests;
