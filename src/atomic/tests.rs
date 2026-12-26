//! Tests for [`Atomic`](super::Atomic) over the integers, sets of flags, decimals and floats of 8
//! to 64 bits, and of 128 with `portable-atomic`. In a build with `--cfg loom` the cells are
//! loom's, which work only inside a model, so it has the tests of `interleavings` alone.

#[cfg(not(loom))]
mod basics;
#[cfg(not(loom))]
mod bits;
#[cfg(not(loom))]
mod casts;
#[cfg(not(loom))]
mod decimals;
#[cfg(not(loom))]
mod floats;
#[cfg(not(loom))]
mod integers;
#[cfg(loom)]
mod interleavings;
#[cfg(all(feature = "serde", not(loom)))]
mod serde;
#[cfg(not(loom))]
mod threads;
#[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr", not(loom)))]
mod wide;
