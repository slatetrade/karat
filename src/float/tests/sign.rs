//! Tests for the sign operations of [`Float`](crate::Float) across all nine formats and storages.

use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F80, F80_SPECIAL_PATTERNS, F128, Kind,
  Model, StoragePattern, small_encodings, wide_patterns,
};
use crate::{
  FiniteOnly, Float, FloatLayout, Ieee, NanOnly, X87,
  aliases::{self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80},
};

struct SignOps<E, M, C, R> {
  from_bits: fn(R) -> Float<E, M, C, R>,
  to_bits: fn(&Float<E, M, C, R>) -> R,
  abs: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  neg: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  copysign: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
  signum: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
}

/// Independent model of `signum` for a format and bit pattern.
pub(super) fn model_signum(
  model: Model,
  pattern: u128,
  one_bits: u128,
  default_nan: Option<u128>,
) -> u128 {
  let sign_bit = 1u128 << (model.bits() - 1);
  let (class, neg) = model.decode(pattern);
  match class {
    Class::Unsupported => default_nan.expect("unsupported only exists for X87"),
    Class::QuietNan => pattern,
    Class::SignalingNan => match model.kind {
      Kind::Ieee => pattern | (1u128 << (model.sig_bits - 1)),
      Kind::X87 => pattern | (1u128 << (model.sig_bits - 2)),
      Kind::NanOnly | Kind::FiniteOnly => unreachable!(),
    },
    Class::Zero | Class::Subnormal | Class::Normal | Class::PseudoDenormal | Class::Infinity => {
      if neg {
        one_bits | sign_bit
      } else {
        one_bits
      }
    }
  }
}

#[inline(never)]
fn check_sign<E, M, C, R>(
  ops: &SignOps<E, M, C, R>,
  model: Model,
  patterns: &[u128],
  default_nan: Option<u128>,
) where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  let sign_bit = 1u128 << (model.bits() - 1);
  let one_bits = (ops.to_bits)(&Float::<E, M, C, R>::ONE).to_u128();
  let pos_sign = (ops.from_bits)(R::from_u128(0));
  let neg_sign = (ops.from_bits)(R::from_u128(sign_bit));

  for &pattern in patterns {
    let f = (ops.from_bits)(R::from_u128(pattern));

    let abs_bits = (ops.to_bits)(&(ops.abs)(&f)).to_u128();
    assert_eq!(abs_bits, pattern & !sign_bit, "abs({pattern:#x})");

    let neg_bits = (ops.to_bits)(&(ops.neg)(&f)).to_u128();
    assert_eq!(neg_bits, pattern ^ sign_bit, "neg({pattern:#x})");

    let op_val_bits = (ops.to_bits)(&-f).to_u128();
    assert_eq!(op_val_bits, neg_bits, "-x for {pattern:#x}");

    let op_ref_bits = (ops.to_bits)(&-&f).to_u128();
    assert_eq!(op_ref_bits, neg_bits, "-&x for {pattern:#x}");

    let copy_pos = (ops.to_bits)(&(ops.copysign)(&f, &pos_sign)).to_u128();
    assert_eq!(copy_pos, pattern & !sign_bit, "copysign({pattern:#x}, +0)");

    let copy_neg = (ops.to_bits)(&(ops.copysign)(&f, &neg_sign)).to_u128();
    assert_eq!(copy_neg, pattern | sign_bit, "copysign({pattern:#x}, -0)");

    let signum_bits = (ops.to_bits)(&(ops.signum)(&f)).to_u128();
    let expected = model_signum(model, pattern, one_bits, default_nan);
    assert_eq!(signum_bits, expected, "signum({pattern:#x})");
  }
}

macro_rules! ops_for {
  ($ty:ty) => {
    SignOps {
      from_bits: <$ty>::from_bits,
      to_bits: <$ty>::to_bits,
      abs: <$ty>::abs,
      neg: <$ty>::neg,
      copysign: <$ty>::copysign,
      signum: <$ty>::signum,
    }
  };
}

macro_rules! small_sign_tests {
  ($($name:ident: $ty:ty, $arr:ty, $model:ident, $nan:expr;)+) => {$(
    #[test]
    fn $name() {
      let patterns = small_encodings($model.bits());
      check_sign(&ops_for!($ty), $model, &patterns, $nan);
      check_sign(&ops_for!($arr), $model, &patterns, $nan);
    }
  )+};
}

small_sign_tests! {
  sign_f16: aliases::f16, Float<U5, U10, Ieee, [u8; 2]>, F16, Some(0x7e00);
  sign_bf16: bf16, Float<U8, U7, Ieee, [u8; 2]>, BF16, Some(0x7fc0);
  sign_f8e4m3: f8e4m3, Float<U4, U3, NanOnly, [u8; 1]>, F8E4M3, Some(0x7f);
  sign_f8e5m2: f8e5m2, Float<U5, U2, Ieee, [u8; 1]>, F8E5M2, Some(0x7e);
  sign_f6e2m3: f6e2m3, Float<U2, U3, FiniteOnly, [u8; 1]>, F6E2M3, None;
  sign_f6e3m2: f6e3m2, Float<U3, U2, FiniteOnly, [u8; 1]>, F6E3M2, None;
  sign_f4e2m1: f4e2m1, Float<U2, U1, FiniteOnly, [u8; 1]>, F4E2M1, None;
}

#[test]
fn sign_f80_special_table() {
  const DEFAULT_NAN: u128 = 0x7fff_c000_0000_0000_0000;
  type F80Packed = Float<U15, U64, X87, [u8; 10]>;

  check_sign(
    &ops_for!(f80),
    F80,
    &F80_SPECIAL_PATTERNS,
    Some(DEFAULT_NAN),
  );
  check_sign(
    &ops_for!(F80Packed),
    F80,
    &F80_SPECIAL_PATTERNS,
    Some(DEFAULT_NAN),
  );

  // Canonical sNaN preserves sign and payload while setting the quiet bit (bit 62).
  let snan = f80::from_bits(0x7fff_8000_0000_0000_0001);
  assert_eq!(snan.signum().to_bits(), 0x7fff_c000_0000_0000_0001);

  // Unsupported encodings keep their bits in abs/neg/copysign and yield default NaN in signum.
  let neg_unnormal = f80::from_bits(0xbfff_0000_0000_0000_0000);
  assert_eq!(neg_unnormal.abs().to_bits(), 0x3fff_0000_0000_0000_0000);
  assert_eq!(neg_unnormal.neg().to_bits(), 0x3fff_0000_0000_0000_0000);
  assert_eq!(
    neg_unnormal.copysign(&f80::ONE).to_bits(),
    0x3fff_0000_0000_0000_0000
  );
  assert_eq!(neg_unnormal.signum().to_bits(), DEFAULT_NAN);

  // Pseudo-denormals yield ±ONE.
  let pos_pseudo = f80::from_bits(0x0000_8000_0000_0000_0000);
  let neg_pseudo = f80::from_bits(0x8000_8000_0000_0000_0000);
  assert_eq!(pos_pseudo.signum().to_bits(), f80::ONE.to_bits());
  assert_eq!(neg_pseudo.signum().to_bits(), f80::NEG_ONE.to_bits());
}

#[test]
fn sign_f80_random() {
  const DEFAULT_NAN: u128 = 0x7fff_c000_0000_0000_0000;
  let patterns = wide_patterns(80);
  check_sign(&ops_for!(f80), F80, &patterns, Some(DEFAULT_NAN));
  check_sign(
    &ops_for!(Float<U15, U64, X87, [u8; 10]>),
    F80,
    &patterns,
    Some(DEFAULT_NAN),
  );
}

#[test]
fn sign_f128_random() {
  const DEFAULT_NAN: u128 = 0x7fff_8000_0000_0000_0000_0000_0000_0000;
  let patterns = wide_patterns(128);
  check_sign(&ops_for!(aliases::f128), F128, &patterns, Some(DEFAULT_NAN));
  check_sign(
    &ops_for!(Float<U15, U112, Ieee, [u64; 2]>),
    F128,
    &patterns,
    Some(DEFAULT_NAN),
  );
}

const _: () = {
  let a = aliases::f16::NEG_ONE.abs();
  assert!(a.to_bits() == aliases::f16::ONE.to_bits());
  let n = aliases::f16::ONE.neg();
  assert!(n.to_bits() == aliases::f16::NEG_ONE.to_bits());
  let c = aliases::f16::ONE.copysign(&aliases::f16::NEG_ZERO);
  assert!(c.to_bits() == aliases::f16::NEG_ONE.to_bits());
  let s = aliases::f16::NEG_ZERO.signum();
  assert!(s.to_bits() == aliases::f16::NEG_ONE.to_bits());

  let p = Float::<U15, U64, X87, [u8; 10]>::NEG_ONE;
  assert!(p.abs().to_bits()[9] == 0x3f);
  assert!(p.neg().to_bits()[9] == 0x3f);
  assert!(p.copysign(&Float::<U15, U64, X87, [u8; 10]>::ONE).to_bits()[9] == 0x3f);
  assert!(p.signum().to_bits()[9] == 0xbf);
};
