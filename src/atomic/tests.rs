//! Tests for [`Atomic`](super::Atomic) over fixed-width integers of 8 to 64 bits.

mod basics;
mod integers;
#[cfg(feature = "serde")]
mod serde;
mod threads;
