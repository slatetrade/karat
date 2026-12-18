//! Tests for [`Float`](super::Float), its nine formats, its bits and bytes, and its
//! classification.

use core::fmt::Debug;

use std::vec::Vec;

use super::FloatRepr;
use crate::bigint::Limb;

mod formats;

/// The encoding kind in the independent test model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, derive_more::IsVariant)]
pub(super) enum Kind {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, derive_more::IsVariant)]
pub(super) enum Class {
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

/// An independent description of a binary floating-point format, derived from the specifications.
#[derive(Clone, Copy, Debug)]
pub(super) struct Model {
  /// Number of exponent bits.
  pub(super) exp_bits: u32,
  /// Number of stored significand bits.
  pub(super) sig_bits: u32,
  /// Encoding kind.
  pub(super) kind: Kind,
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
  pub(super) const fn bits(&self) -> u32 {
    1 + self.exp_bits + self.sig_bits
  }

  /// Decodes a bit pattern in the low `self.bits()` bits of `bits` into `(class, negative)`.
  pub(super) fn decode(&self, bits: u128) -> (Class, bool) {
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

pub(super) const F16: Model = Model::new(5, 10, Kind::Ieee);
pub(super) const BF16: Model = Model::new(8, 7, Kind::Ieee);
pub(super) const F128: Model = Model::new(15, 112, Kind::Ieee);
pub(super) const F80: Model = Model::new(15, 64, Kind::X87);
pub(super) const F8E4M3: Model = Model::new(4, 3, Kind::NanOnly);
pub(super) const F8E5M2: Model = Model::new(5, 2, Kind::Ieee);
pub(super) const F6E2M3: Model = Model::new(2, 3, Kind::FiniteOnly);
pub(super) const F6E3M2: Model = Model::new(3, 2, Kind::FiniteOnly);
pub(super) const F4E2M1: Model = Model::new(2, 1, Kind::FiniteOnly);

/// Test-local conversion between a `u128` bit pattern and any float storage, independent of the
/// crate's storage layer.
pub(super) trait StoragePattern: FloatRepr + Debug + PartialEq {
  /// Encodes `pattern` into the storage, least significant byte first.
  fn from_u128(pattern: u128) -> Self;

  /// Decodes the storage into its low 128 bits, asserting every bit above bit 127 is zero.
  fn to_u128(self) -> u128;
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
}
