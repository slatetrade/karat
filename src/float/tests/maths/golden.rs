//! Expected results of the mathematical functions, from MPFR 4.2.2, one file for each group of
//! functions. The files are generated: never edit a value.
//!
//! A digest is FNV-1a, 64 bits, over the encodings of the results, `ceil(BITS / 8)` bytes each and
//! little-endian, in the eight modes in the order of `RoundingMode`, one call after another. It
//! starts from `0xcbf2_9ce4_8422_2325`; each byte is xored in, then the state is multiplied by
//! `0x0100_0000_01b3` modulo `2^64`.
//!
//! A stream draws from SplitMix64 with the seed of its entry. A float takes one draw `r` and one
//! or, for a precision above 64 bits, two more: its sign is `r & 1`, its exponent
//! `E = low + (r >> 1) % (high - low + 1)`, and its significand `m` the other draws, the low 64
//! bits first, cut to the `p` low bits with bit `p - 1` set: the value is `m * 2^(E - p)`. The
//! ranges of an entry are `low` and `high` of the first operand, then of the second. An integer
//! takes one draw `r` and is `low + (r >> 1) % (high - low + 1)`. Each call draws its operands in
//! order.

pub(super) mod algebraic;
pub(super) mod circular;
pub(super) mod exponential;
pub(super) mod hyperbolic;
pub(super) mod inverse;
pub(super) mod logarithm;
pub(super) mod logarithm_edges;
pub(super) mod power;

/// The second operand of a call.
#[derive(Clone, Copy, Debug)]
pub(super) enum Second {
  /// None: a function of one operand.
  None,
  /// The bits of a float.
  Float(u128),
  /// An integer.
  Integer(i32),
}

/// A function, and the digest of each block of its operands.
pub(super) type Digests = (&'static str, &'static [u64]);
/// A function, the seed, the ranges of its operands, and the digest of 1024 calls.
pub(super) type Stream = (&'static str, u64, &'static [i32], u64);
/// A function, its operands, the result toward zero, and the modes, bit `i` for the `i`-th of
/// `RoundingMode`, whose result is the next magnitude.
pub(super) type Row = (&'static str, u128, Second, u128, u8);
