//! The implementations of the `num-traits` traits. The crate documentation says which type has
//! which, why some are left out, which conversions change a value, and which methods panic.

mod decimal;
mod dynamic;
mod float;
#[cfg(feature = "maths")]
mod functions;
mod integer;
#[cfg(feature = "maths")]
mod powers;
mod wrappers;
