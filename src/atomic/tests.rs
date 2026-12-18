//! Tests for [`Atomic`](super::Atomic) over fixed-width integers of 8 to 64 bits.

mod basics;
mod decimals;
mod integers;
#[cfg(feature = "serde")]
mod serde;
mod threads;
#[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
mod wide;
