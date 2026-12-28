//! Upper layer for `[u32; N]`: two's complement integers of `N` limbs of `B = 32` bits, least
//! significant first.
//!
//! `limb_layer!` generates the layer, over `unsigned::b32`.

use super::limb_layer::limb_layer;

limb_layer!(signed limb: u32, signed: i32, unsigned: b32);

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests;
