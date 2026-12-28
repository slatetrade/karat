//! Upper layer for `[u128; N]`: two's complement integers of `N` limbs of `B = 128` bits, least
//! significant first.
//!
//! `limb_layer!` generates the layer, over `unsigned::b128`.

use super::limb_layer::limb_layer;

limb_layer!(signed limb: u128, signed: i128, unsigned: b128);

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests;
