//! Tests for [`Atomic`](super::Atomic) over the integers and decimals of 8 to 64 bits, and of 128
//! with `portable-atomic`.

mod basics;
mod decimals;
mod integers;
#[cfg(feature = "serde")]
mod serde;
mod threads;
#[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
mod wide;
