//! Tests for [`Float`](super::Float), its nine formats, its bits and bytes, its classification,
//! sign and order, rounding, conversions, arithmetic, fused multiplication and addition, division,
//! remainders, square root, powers of two, integral values, neighbors, the exceptions of IEEE 754,
//! the powers of five, the shortest and exact decimal digits and text, parsing, mathematical
//! constants and functions, and the float traits.

use core::fmt::Debug;

use std::{vec, vec::Vec};
use typenum::{U3, U4};

use super::{FloatRepr, X87};
use crate::bigint::{Limb, Tier, floats::Words, structured_patterns, tier};

mod arithmetic;
mod bits;
mod bridge;
mod classes;
mod constants;
mod convert;
mod digits;
mod division;
pub(crate) mod exact;
pub(crate) mod exceptions;
mod formats;
mod fused;
mod generic;
mod integers;
mod integral;
#[cfg(feature = "maths")]
mod maths;
mod order;
mod parse;
mod power;
mod precision;
mod rounding;
#[cfg(any(feature = "arbitrary", feature = "proptest", feature = "quickcheck"))]
mod sample;
#[cfg(feature = "serde")]
mod serde;
mod shortest;
mod sign;
mod slice;
mod text;
mod traits;
mod views;
mod widen;

type Unary<F> = fn(&F) -> F;
type Binary<F, Output = F> = fn(&F, &F) -> Output;
type Ternary<F> = fn(&F, &F, &F) -> F;
type RoundedUnary<F> = fn(&F, crate::RoundingMode) -> F;
type RoundedBinary<F> = fn(&F, &F, crate::RoundingMode) -> F;
type TryFromBits<R, F> = fn(R) -> Result<F, crate::TryNewError>;

/// The encoding kind in the independent test model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
  /// IEEE 754 binary interchange.
  Ieee,
  /// x87 double extended, with explicit integer bit.
  X87,
  /// Implicit leading bit, no infinity, all-ones NaN.
  NanOnly,
  /// Implicit leading bit, finite values only.
  FiniteOnly,
}

/// The class of a bit pattern decoded by the independent test model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Class {
  /// Zero (`+0` or `-0`).
  Zero,
  /// Subnormal (denormal).
  Subnormal,
  /// Canonical normal.
  Normal,
  /// x87 pseudo-denormal (`exponent = 0, J = 1`): normal value, not canonical.
  PseudoDenormal,
  /// Infinity (`+inf` or `-inf`).
  Infinity,
  /// Quiet NaN.
  QuietNan,
  /// Canonical signaling NaN.
  SignalingNan,
  /// x87 unsupported encoding (`exponent != 0, J = 0`): behaves as signaling NaN, not canonical.
  Unsupported,
}

impl Class {
  /// Returns `true` if this value is of type `Zero`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_zero(&self) -> bool {
    matches!(self, Self::Zero)
  }

  /// Returns `true` if this value is of type `Subnormal`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_subnormal(&self) -> bool {
    matches!(self, Self::Subnormal)
  }

  /// Returns `true` if this value is of type `Normal`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_normal(&self) -> bool {
    matches!(self, Self::Normal)
  }

  /// Returns `true` if this value is of type `PseudoDenormal`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_pseudo_denormal(&self) -> bool {
    matches!(self, Self::PseudoDenormal)
  }

  /// Returns `true` if this value is of type `SignalingNan`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_signaling_nan(&self) -> bool {
    matches!(self, Self::SignalingNan)
  }

  /// Returns `true` if this value is of type `Unsupported`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_unsupported(&self) -> bool {
    matches!(self, Self::Unsupported)
  }
}

/// An independent description of a binary floating-point format, derived from the specifications.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Model {
  /// Number of exponent bits.
  pub(crate) exp_bits: u32,
  /// Number of stored significand bits.
  pub(crate) sig_bits: u32,
  /// Encoding kind.
  pub(crate) kind: Kind,
}

impl Model {
  /// Constructs a format model.
  pub(super) const fn new(exp_bits: u32, sig_bits: u32, kind: Kind) -> Self {
    Self {
      exp_bits,
      sig_bits,
      kind,
    }
  }

  /// Total number of bits in the encoding.
  pub(crate) const fn bits(&self) -> u32 {
    1 + self.exp_bits + self.sig_bits
  }

  /// Precision `p`, the leading bit included.
  pub(crate) const fn precision(&self) -> u32 {
    match self.kind {
      Kind::X87 => self.sig_bits,
      Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => self.sig_bits + 1,
    }
  }

  /// Exponent bias, `2^(E - 1) - 1`.
  pub(crate) const fn bias(&self) -> i32 {
    (1i32 << (self.exp_bits - 1)) - 1
  }

  /// Exponent of the smallest normal value, `1 - bias`.
  pub(crate) const fn emin(&self) -> i32 {
    1 - self.bias()
  }

  /// Exponent of the largest finite value.
  pub(crate) const fn emax(&self) -> i32 {
    match self.kind {
      Kind::Ieee | Kind::X87 => self.bias(),
      Kind::NanOnly | Kind::FiniteOnly => self.bias() + 1,
    }
  }

  /// Exponent of the smallest positive subnormal value, `emin - precision + 1`.
  pub(crate) const fn quantum(&self) -> i32 {
    self.emin() - self.precision() as i32 + 1
  }

  /// Bit pattern of the largest finite value (`MAX`).
  pub(crate) const fn max_bits(&self) -> u128 {
    let sig_mask = u128::MAX >> (128 - self.sig_bits);
    let exp_mask = (1u128 << self.exp_bits) - 1;
    match self.kind {
      Kind::Ieee | Kind::X87 => ((exp_mask - 1) << self.sig_bits) | sig_mask,
      Kind::NanOnly => (exp_mask << self.sig_bits) | (sig_mask - 1),
      Kind::FiniteOnly => (exp_mask << self.sig_bits) | sig_mask,
    }
  }

  /// Bit pattern of `+∞`, or `None` if the encoding has no infinity.
  pub(crate) const fn infinity_bits(&self) -> Option<u128> {
    let exp_mask = (1u128 << self.exp_bits) - 1;
    match self.kind {
      Kind::Ieee => Some(exp_mask << self.sig_bits),
      Kind::X87 => Some((exp_mask << self.sig_bits) | (1u128 << (self.sig_bits - 1))),
      Kind::NanOnly | Kind::FiniteOnly => None,
    }
  }

  /// Bit pattern of the default quiet NaN, or `None` if the encoding has no NaN.
  pub(crate) const fn nan_bits(&self) -> Option<u128> {
    let sig_mask = u128::MAX >> (128 - self.sig_bits);
    let exp_mask = (1u128 << self.exp_bits) - 1;
    match self.kind {
      Kind::Ieee => Some((exp_mask << self.sig_bits) | (1u128 << (self.sig_bits - 1))),
      Kind::X87 => Some(
        (exp_mask << self.sig_bits)
          | (1u128 << (self.sig_bits - 1))
          | (1u128 << (self.sig_bits - 2)),
      ),
      Kind::NanOnly => Some((exp_mask << self.sig_bits) | sig_mask),
      Kind::FiniteOnly => None,
    }
  }

  /// Decodes a finite bit pattern into `(significand, exponent)` such that its magnitude is
  /// `significand * 2^exponent`, with the leading bit included. Zero has significand `0`.
  pub(crate) const fn finite(&self, bits: u128) -> (u128, i32) {
    let sig_mask = u128::MAX >> (128 - self.sig_bits);
    let exp_mask = (1u128 << self.exp_bits) - 1;
    let exp = ((bits >> self.sig_bits) & exp_mask) as i32;
    let sig = bits & sig_mask;
    match self.kind {
      Kind::X87 => {
        let e = if exp == 0 {
          self.emin()
        } else {
          exp - self.bias()
        };
        (sig, e - (self.precision() as i32 - 1))
      }
      Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => {
        if exp == 0 {
          (sig, self.quantum())
        } else {
          (
            sig | (1u128 << self.sig_bits),
            exp - self.bias() - self.sig_bits as i32,
          )
        }
      }
    }
  }

  /// Decodes a bit pattern in the low `self.bits()` bits of `bits` into `(class, negative)`.
  pub(crate) fn decode(&self, bits: u128) -> (Class, bool) {
    let total = self.bits();
    let sign = ((bits >> (total - 1)) & 1) != 0;
    let sig_mask = u128::MAX >> (128 - self.sig_bits);
    let exp_mask = (1u128 << self.exp_bits) - 1;
    let exp = (bits >> self.sig_bits) & exp_mask;
    let sig = bits & sig_mask;
    let class = match self.kind {
      Kind::Ieee => {
        if exp == 0 {
          if sig == 0 {
            Class::Zero
          } else {
            Class::Subnormal
          }
        } else if exp < exp_mask {
          Class::Normal
        } else if sig == 0 {
          Class::Infinity
        } else if ((sig >> (self.sig_bits - 1)) & 1) != 0 {
          Class::QuietNan
        } else {
          Class::SignalingNan
        }
      }
      Kind::NanOnly => {
        if exp == 0 {
          if sig == 0 {
            Class::Zero
          } else {
            Class::Subnormal
          }
        } else if exp == exp_mask && sig == sig_mask {
          Class::QuietNan
        } else {
          Class::Normal
        }
      }
      Kind::FiniteOnly => {
        if exp == 0 {
          if sig == 0 {
            Class::Zero
          } else {
            Class::Subnormal
          }
        } else {
          Class::Normal
        }
      }
      Kind::X87 => {
        let j = ((sig >> (self.sig_bits - 1)) & 1) != 0;
        let frac_mask = u128::MAX >> (128 - (self.sig_bits - 1));
        let frac = sig & frac_mask;
        let quiet = ((sig >> (self.sig_bits - 2)) & 1) != 0;
        if exp == 0 {
          if j {
            Class::PseudoDenormal
          } else if frac == 0 {
            Class::Zero
          } else {
            Class::Subnormal
          }
        } else if !j {
          Class::Unsupported
        } else if exp < exp_mask {
          Class::Normal
        } else if frac == 0 {
          Class::Infinity
        } else if quiet {
          Class::QuietNan
        } else {
          Class::SignalingNan
        }
      }
    };
    (class, sign)
  }
}

pub(crate) const F16: Model = Model::new(5, 10, Kind::Ieee);
pub(crate) const BF16: Model = Model::new(8, 7, Kind::Ieee);
pub(crate) const F128: Model = Model::new(15, 112, Kind::Ieee);
pub(crate) const F80: Model = Model::new(15, 64, Kind::X87);
pub(crate) const F8E4M3: Model = Model::new(4, 3, Kind::NanOnly);
pub(crate) const F8E5M2: Model = Model::new(5, 2, Kind::Ieee);
pub(crate) const F6E2M3: Model = Model::new(2, 3, Kind::FiniteOnly);
pub(crate) const F6E3M2: Model = Model::new(3, 2, Kind::FiniteOnly);
pub(crate) const F4E2M1: Model = Model::new(2, 1, Kind::FiniteOnly);
pub(crate) const F32: Model = Model::new(8, 23, Kind::Ieee);
pub(crate) const F64: Model = Model::new(11, 52, Kind::Ieee);

/// An 8-bit `X87` test format so every x87 case is swept exhaustively in both word families.
pub(super) type Mini = (U3, U4, X87);
pub(super) const MINI: Model = Model::new(3, 4, Kind::X87);

/// The twenty characteristic bit patterns of `f80` covering zero, subnormals, pseudo-denormals,
/// normals, unnormals, pseudo-infinities, pseudo-NaNs, infinities and NaNs.
pub(super) const F80_SPECIAL_PATTERNS: [u128; 20] = [
  0x0000_0000_0000_0000_0000,
  0x0000_0000_0000_0000_0001,
  0x0000_7fff_ffff_ffff_ffff,
  0x0000_8000_0000_0000_0000,
  0x0000_ffff_ffff_ffff_ffff,
  0x8000_8000_0000_0000_0000,
  0x0001_8000_0000_0000_0000,
  0x3fff_8000_0000_0000_0000,
  0x7ffe_ffff_ffff_ffff_ffff,
  0x0001_0000_0000_0000_0000,
  0x3fff_0000_0000_0000_0000,
  0xbfff_0000_0000_0000_0000,
  0x7ffe_7fff_ffff_ffff_ffff,
  0x7fff_0000_0000_0000_0000,
  0x7fff_4000_0000_0000_0000,
  0xffff_0000_0000_0000_0001,
  0x7fff_8000_0000_0000_0000,
  0x7fff_8000_0000_0000_0001,
  0x7fff_c000_0000_0000_0000,
  0x7fff_ffff_ffff_ffff_ffff,
];

/// Returns all encodings to sweep for a small format of `bits` bits (<= 16), thinned under Miri.
pub(super) fn small_encodings(bits: u32) -> Vec<u128> {
  let count = 1u128 << bits;
  if tier().is_miri() {
    let mut out = vec![
      0,
      1,
      count / 2 - 1,
      count / 2,
      count / 2 + 1,
      count - 2,
      count - 1,
    ];
    out.retain(|&p| p < count);
    out.sort_unstable();
    out.dedup();
    out
  } else {
    (0..count).collect()
  }
}

/// Returns structured and tier-sized random patterns of `bits` bits (80 or 128).
pub(super) fn wide_patterns(bits: u32) -> Vec<u128> {
  let mask = u128::MAX >> (128 - bits);
  let mut patterns = structured_patterns(bits);
  if bits == 80 {
    patterns.extend_from_slice(&F80_SPECIAL_PATTERNS);
  }
  let random_count = match tier() {
    Tier::Miri => 16,
    Tier::Debug => 4096,
    Tier::Full => 65536,
  };
  let mut words = Words::new(u64::from(bits));
  for _ in 0..random_count {
    let pattern = (u128::from(words.next()) << 64 | u128::from(words.next())) & mask;
    patterns.push(pattern);
  }
  patterns
}

/// Test-local conversion between a `u128` bit pattern and any float storage, independent of the
/// crate's storage layer.
pub(crate) trait StoragePattern: FloatRepr + Debug + PartialEq {
  /// Encodes `pattern` into the storage, least significant byte first.
  fn from_u128(pattern: u128) -> Self;

  /// Decodes the storage into its low 128 bits, asserting every bit above bit 127 is zero.
  fn to_u128(self) -> u128;

  /// Encodes `pattern` with every bit from `bits` to the top of the storage set, or `None` if
  /// `bits` fills the storage.
  fn with_high_junk(pattern: u128, bits: u32) -> Option<Self>;
}

macro_rules! native_storage_pattern {
  ($($ty:ident),+) => {$(
    impl StoragePattern for $ty {
      fn from_u128(pattern: u128) -> Self {
        pattern as $ty
      }

      fn to_u128(self) -> u128 {
        u128::from(self)
      }

      fn with_high_junk(pattern: u128, bits: u32) -> Option<Self> {
        if bits >= $ty::BITS {
          None
        } else {
          let keep = $ty::MAX >> ($ty::BITS - bits);
          Some((pattern as $ty) | !keep)
        }
      }
    }
  )+};
}

native_storage_pattern!(u8, u16, u32, u64, u128);

impl<L, const N: usize> StoragePattern for [L; N]
where
  L: Limb + Debug + PartialEq,
  [L; N]: FloatRepr,
{
  fn from_u128(pattern: u128) -> Self {
    let bytes = pattern.to_le_bytes();
    let size = (L::BITS / 8) as usize;
    core::array::from_fn(|i| {
      let mut buf = [0u8; 16];
      let start = i * size;
      if start < 16 {
        let end = (start + size).min(16);
        buf[..end - start].copy_from_slice(&bytes[start..end]);
      }
      L::from_le_slice(&buf[..size])
    })
  }

  fn to_u128(self) -> u128 {
    let mut out = Vec::new();
    for limb in self {
      limb.push_le_bytes(&mut out);
    }
    let len = out.len().min(16);
    let mut bytes = [0u8; 16];
    bytes[..len].copy_from_slice(&out[..len]);
    assert!(
      out[len..].iter().all(|&b| b == 0),
      "high bytes above 128 bits must be zero"
    );
    u128::from_le_bytes(bytes)
  }

  fn with_high_junk(pattern: u128, bits: u32) -> Option<Self> {
    let total = L::BITS * N as u32;
    if bits >= total {
      return None;
    }
    let mut limbs = Self::from_u128(pattern);
    let limb_mask = u128::MAX >> (128 - L::BITS);
    for (i, limb) in limbs.iter_mut().enumerate() {
      let start = i as u32 * L::BITS;
      let end = start + L::BITS;
      if start >= bits {
        *limb = L::MAX;
      } else if end > bits {
        let low = bits - start;
        let keep = u128::MAX >> (128 - low);
        let junk = limb_mask & !keep;
        *limb = L::from_u128(limb.to_u128() | junk);
      }
    }
    Some(limbs)
  }
}
