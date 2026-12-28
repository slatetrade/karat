//! Tests for the bit and byte conversions of [`Float`](crate::Float) across all nine formats and
//! storages.

use std::panic::{AssertUnwindSafe, catch_unwind};
use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{StoragePattern, TryFromBits, small_encodings, wide_patterns};
use crate::{
  BinaryFormat, FiniteOnly, Float, FloatLayout, Ieee, LimbArray, NanOnly, WholeBytes, X87,
  aliases::{self, bf16, f6e2m3, f80},
};

const PANIC_MESSAGE: &str = "the bits do not fit in `BITS` bits";

type CheckedFromBytes<F, const L: usize> = fn([u8; L]) -> Option<F>;
type FromBytes<F, const L: usize> = fn([u8; L]) -> F;

struct BitOps<E, M, C, R, const L: usize> {
  to_bits: fn(&Float<E, M, C, R>) -> R,
  from_bits: fn(R) -> Float<E, M, C, R>,
  try_from_bits: TryFromBits<R, Float<E, M, C, R>>,
  wrapping_from_bits: fn(R) -> Float<E, M, C, R>,
  to_le_bytes: fn(&Float<E, M, C, R>) -> [u8; L],
  to_be_bytes: fn(&Float<E, M, C, R>) -> [u8; L],
  to_ne_bytes: fn(&Float<E, M, C, R>) -> [u8; L],
  checked_from_le_bytes: CheckedFromBytes<Float<E, M, C, R>, L>,
  checked_from_be_bytes: CheckedFromBytes<Float<E, M, C, R>, L>,
  checked_from_ne_bytes: CheckedFromBytes<Float<E, M, C, R>, L>,
  from_le_bytes: Option<FromBytes<Float<E, M, C, R>, L>>,
  from_be_bytes: Option<FromBytes<Float<E, M, C, R>, L>>,
  from_ne_bytes: Option<FromBytes<Float<E, M, C, R>, L>>,
}

#[inline(never)]
fn check_bits_and_bytes<E, M, C, R, const L: usize>(ops: &BitOps<E, M, C, R, L>, patterns: &[u128])
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
  u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
{
  let bits = Float::<E, M, C, R>::BITS;
  assert_eq!(L, bits.div_ceil(8) as usize);
  let last_idx = patterns.len().saturating_sub(1);

  for (idx, &pattern) in patterns.iter().enumerate() {
    let raw = R::from_u128(pattern);
    let value = (ops.from_bits)(raw);
    assert_eq!((ops.to_bits)(&value), raw);
    assert_eq!((ops.to_bits)(&value).to_u128(), pattern);

    let tried = (ops.try_from_bits)(raw).expect("valid bits must succeed");
    assert_eq!((ops.to_bits)(&tried), raw);

    let wrapped = (ops.wrapping_from_bits)(raw);
    assert_eq!((ops.to_bits)(&wrapped), raw);

    if let Some(junk) = R::with_high_junk(pattern, bits) {
      let wrapped_junk = (ops.wrapping_from_bits)(junk);
      assert_eq!((ops.to_bits)(&wrapped_junk), raw);

      let err = (ops.try_from_bits)(junk).expect_err("high junk must fail");
      assert_eq!(err.bits(), bits);

      // Check `from_bits` panic on first and last encoding only (no panic hook installed).
      if idx == 0 || idx == last_idx {
        let res = catch_unwind(AssertUnwindSafe(|| (ops.from_bits)(junk)));
        let payload = res.expect_err("from_bits with high junk must panic");
        assert_eq!(payload.downcast_ref::<&str>(), Some(&PANIC_MESSAGE));
      }
    }

    // Bytes checks.
    let full_le = pattern.to_le_bytes();
    let expected_le: [u8; L] = core::array::from_fn(|i| full_le[i]);
    let expected_be: [u8; L] = core::array::from_fn(|i| full_le[L - 1 - i]);
    let expected_ne = if cfg!(target_endian = "big") {
      expected_be
    } else {
      expected_le
    };

    assert_eq!((ops.to_le_bytes)(&value), expected_le);
    assert_eq!((ops.to_be_bytes)(&value), expected_be);
    assert_eq!((ops.to_ne_bytes)(&value), expected_ne);

    assert_eq!(
      (ops.to_bits)(
        &(ops.checked_from_le_bytes)(expected_le).expect("valid LE bytes must succeed")
      ),
      raw
    );
    assert_eq!(
      (ops.to_bits)(
        &(ops.checked_from_be_bytes)(expected_be).expect("valid BE bytes must succeed")
      ),
      raw
    );
    assert_eq!(
      (ops.to_bits)(
        &(ops.checked_from_ne_bytes)(expected_ne).expect("valid NE bytes must succeed")
      ),
      raw
    );

    if let Some(f) = ops.from_le_bytes {
      assert_eq!((ops.to_bits)(&f(expected_le)), raw);
    }
    if let Some(f) = ops.from_be_bytes {
      assert_eq!((ops.to_bits)(&f(expected_be)), raw);
    }
    if let Some(f) = ops.from_ne_bytes {
      assert_eq!((ops.to_bits)(&f(expected_ne)), raw);
    }
  }

  // For partial-byte widths (FP6, FP4), every invalid byte value with a bit set above `BITS`
  // must return `None` from all three `checked_from_*_bytes` forms.
  if !bits.is_multiple_of(8) && L == 1 {
    for bad in (1u16 << bits)..=u16::from(u8::MAX) {
      let bytes: [u8; L] = core::array::from_fn(|_| bad as u8);
      assert!((ops.checked_from_le_bytes)(bytes).is_none());
      assert!((ops.checked_from_be_bytes)(bytes).is_none());
      assert!((ops.checked_from_ne_bytes)(bytes).is_none());
    }
  }
}

macro_rules! check_storage_bits {
  (whole, $fn_name:ident, $e:ty, $m:ty, $c:ty, $r:ty, $l:expr, $patterns:expr) => {
    #[inline(never)]
    fn $fn_name(patterns: &[u128]) {
      type F = Float<$e, $m, $c, $r>;
      // Enforce `WholeBytes` at compile time for whole-byte formats.
      const fn assert_whole<W: WholeBytes>() {}
      assert_whole::<<($e, $m, $c) as BinaryFormat>::Bits>();
      let ops = BitOps::<$e, $m, $c, $r, $l> {
        to_bits: F::to_bits,
        from_bits: F::from_bits,
        try_from_bits: F::try_from_bits,
        wrapping_from_bits: F::wrapping_from_bits,
        to_le_bytes: F::to_le_bytes,
        to_be_bytes: F::to_be_bytes,
        to_ne_bytes: F::to_ne_bytes,
        checked_from_le_bytes: F::checked_from_le_bytes,
        checked_from_be_bytes: F::checked_from_be_bytes,
        checked_from_ne_bytes: F::checked_from_ne_bytes,
        from_le_bytes: Some(F::from_le_bytes),
        from_be_bytes: Some(F::from_be_bytes),
        from_ne_bytes: Some(F::from_ne_bytes),
      };
      check_bits_and_bytes(&ops, patterns);
    }
    $fn_name($patterns);
  };
  (partial, $fn_name:ident, $e:ty, $m:ty, $c:ty, $r:ty, $l:expr, $patterns:expr) => {
    #[inline(never)]
    fn $fn_name(patterns: &[u128]) {
      type F = Float<$e, $m, $c, $r>;
      let ops = BitOps::<$e, $m, $c, $r, $l> {
        to_bits: F::to_bits,
        from_bits: F::from_bits,
        try_from_bits: F::try_from_bits,
        wrapping_from_bits: F::wrapping_from_bits,
        to_le_bytes: F::to_le_bytes,
        to_be_bytes: F::to_be_bytes,
        to_ne_bytes: F::to_ne_bytes,
        checked_from_le_bytes: F::checked_from_le_bytes,
        checked_from_be_bytes: F::checked_from_be_bytes,
        checked_from_ne_bytes: F::checked_from_ne_bytes,
        from_le_bytes: None,
        from_be_bytes: None,
        from_ne_bytes: None,
      };
      check_bits_and_bytes(&ops, patterns);
    }
    $fn_name($patterns);
  };
}

#[test]
fn bits_and_bytes_f16() {
  let patterns = small_encodings(16);
  check_storage_bits!(whole, s_u16, U5, U10, Ieee, u16, 2, &patterns);
  check_storage_bits!(whole, s_u32, U5, U10, Ieee, u32, 2, &patterns);
  check_storage_bits!(whole, s_u128, U5, U10, Ieee, u128, 2, &patterns);
  check_storage_bits!(whole, s_u8_2, U5, U10, Ieee, [u8; 2], 2, &patterns);
  check_storage_bits!(whole, s_u8_3, U5, U10, Ieee, [u8; 3], 2, &patterns);
  check_storage_bits!(whole, s_u16_1, U5, U10, Ieee, [u16; 1], 2, &patterns);
  check_storage_bits!(whole, s_u64_1, U5, U10, Ieee, [u64; 1], 2, &patterns);
  check_storage_bits!(whole, s_u128_1, U5, U10, Ieee, [u128; 1], 2, &patterns);
}

#[test]
fn bits_and_bytes_bf16() {
  let patterns = small_encodings(16);
  check_storage_bits!(whole, s_u16, U8, U7, Ieee, u16, 2, &patterns);
  check_storage_bits!(whole, s_u32, U8, U7, Ieee, u32, 2, &patterns);
  check_storage_bits!(whole, s_u8_2, U8, U7, Ieee, [u8; 2], 2, &patterns);
  check_storage_bits!(whole, s_u8_3, U8, U7, Ieee, [u8; 3], 2, &patterns);
  check_storage_bits!(whole, s_u16_1, U8, U7, Ieee, [u16; 1], 2, &patterns);
  check_storage_bits!(whole, s_u64_1, U8, U7, Ieee, [u64; 1], 2, &patterns);
  check_storage_bits!(whole, s_u128_1, U8, U7, Ieee, [u128; 1], 2, &patterns);
}

#[test]
fn bits_and_bytes_f8e4m3() {
  let patterns = small_encodings(8);
  check_storage_bits!(whole, s_u8, U4, U3, NanOnly, u8, 1, &patterns);
  check_storage_bits!(whole, s_u32, U4, U3, NanOnly, u32, 1, &patterns);
  check_storage_bits!(whole, s_u8_1, U4, U3, NanOnly, [u8; 1], 1, &patterns);
  check_storage_bits!(whole, s_u8_2, U4, U3, NanOnly, [u8; 2], 1, &patterns);
  check_storage_bits!(whole, s_u16_1, U4, U3, NanOnly, [u16; 1], 1, &patterns);
  check_storage_bits!(whole, s_u64_1, U4, U3, NanOnly, [u64; 1], 1, &patterns);
  check_storage_bits!(whole, s_u128_1, U4, U3, NanOnly, [u128; 1], 1, &patterns);
}

#[test]
fn bits_and_bytes_f8e5m2() {
  let patterns = small_encodings(8);
  check_storage_bits!(whole, s_u8, U5, U2, Ieee, u8, 1, &patterns);
  check_storage_bits!(whole, s_u32, U5, U2, Ieee, u32, 1, &patterns);
  check_storage_bits!(whole, s_u8_1, U5, U2, Ieee, [u8; 1], 1, &patterns);
  check_storage_bits!(whole, s_u8_2, U5, U2, Ieee, [u8; 2], 1, &patterns);
  check_storage_bits!(whole, s_u16_1, U5, U2, Ieee, [u16; 1], 1, &patterns);
  check_storage_bits!(whole, s_u64_1, U5, U2, Ieee, [u64; 1], 1, &patterns);
  check_storage_bits!(whole, s_u128_1, U5, U2, Ieee, [u128; 1], 1, &patterns);
}

#[test]
fn bits_and_bytes_f6e2m3() {
  let patterns = small_encodings(6);
  check_storage_bits!(partial, s_u8, U2, U3, FiniteOnly, u8, 1, &patterns);
  check_storage_bits!(partial, s_u32, U2, U3, FiniteOnly, u32, 1, &patterns);
  check_storage_bits!(partial, s_u8_1, U2, U3, FiniteOnly, [u8; 1], 1, &patterns);
  check_storage_bits!(partial, s_u8_2, U2, U3, FiniteOnly, [u8; 2], 1, &patterns);
  check_storage_bits!(partial, s_u16_1, U2, U3, FiniteOnly, [u16; 1], 1, &patterns);
  check_storage_bits!(partial, s_u64_1, U2, U3, FiniteOnly, [u64; 1], 1, &patterns);
  check_storage_bits!(
    partial, s_u128_1, U2, U3, FiniteOnly, [u128; 1], 1, &patterns
  );
}

#[test]
fn bits_and_bytes_f6e3m2() {
  let patterns = small_encodings(6);
  check_storage_bits!(partial, s_u8, U3, U2, FiniteOnly, u8, 1, &patterns);
  check_storage_bits!(partial, s_u32, U3, U2, FiniteOnly, u32, 1, &patterns);
  check_storage_bits!(partial, s_u8_1, U3, U2, FiniteOnly, [u8; 1], 1, &patterns);
  check_storage_bits!(partial, s_u8_2, U3, U2, FiniteOnly, [u8; 2], 1, &patterns);
  check_storage_bits!(partial, s_u16_1, U3, U2, FiniteOnly, [u16; 1], 1, &patterns);
  check_storage_bits!(partial, s_u64_1, U3, U2, FiniteOnly, [u64; 1], 1, &patterns);
  check_storage_bits!(
    partial, s_u128_1, U3, U2, FiniteOnly, [u128; 1], 1, &patterns
  );
}

#[test]
fn bits_and_bytes_f4e2m1() {
  let patterns = small_encodings(4);
  check_storage_bits!(partial, s_u8, U2, U1, FiniteOnly, u8, 1, &patterns);
  check_storage_bits!(partial, s_u32, U2, U1, FiniteOnly, u32, 1, &patterns);
  check_storage_bits!(partial, s_u8_1, U2, U1, FiniteOnly, [u8; 1], 1, &patterns);
  check_storage_bits!(partial, s_u8_2, U2, U1, FiniteOnly, [u8; 2], 1, &patterns);
  check_storage_bits!(partial, s_u16_1, U2, U1, FiniteOnly, [u16; 1], 1, &patterns);
  check_storage_bits!(partial, s_u64_1, U2, U1, FiniteOnly, [u64; 1], 1, &patterns);
  check_storage_bits!(
    partial, s_u128_1, U2, U1, FiniteOnly, [u128; 1], 1, &patterns
  );
}

#[test]
fn bits_and_bytes_f80() {
  let patterns = wide_patterns(80);
  check_storage_bits!(whole, s_u128, U15, U64, X87, u128, 10, &patterns);
  check_storage_bits!(whole, s_u8_10, U15, U64, X87, [u8; 10], 10, &patterns);
  check_storage_bits!(whole, s_u16_5, U15, U64, X87, [u16; 5], 10, &patterns);
  check_storage_bits!(whole, s_u32_3, U15, U64, X87, [u32; 3], 10, &patterns);
  check_storage_bits!(whole, s_u64_2, U15, U64, X87, [u64; 2], 10, &patterns);
  check_storage_bits!(whole, s_u128_1, U15, U64, X87, [u128; 1], 10, &patterns);
  check_storage_bits!(whole, s_u64_3, U15, U64, X87, [u64; 3], 10, &patterns);
}

#[test]
fn bits_and_bytes_f128() {
  let patterns = wide_patterns(128);
  check_storage_bits!(whole, s_u128, U15, U112, Ieee, u128, 16, &patterns);
  check_storage_bits!(whole, s_u8_16, U15, U112, Ieee, [u8; 16], 16, &patterns);
  check_storage_bits!(whole, s_u16_8, U15, U112, Ieee, [u16; 8], 16, &patterns);
  check_storage_bits!(whole, s_u32_4, U15, U112, Ieee, [u32; 4], 16, &patterns);
  check_storage_bits!(whole, s_u64_2, U15, U112, Ieee, [u64; 2], 16, &patterns);
  check_storage_bits!(whole, s_u128_1, U15, U112, Ieee, [u128; 1], 16, &patterns);
  check_storage_bits!(whole, s_u64_3, U15, U112, Ieee, [u64; 3], 16, &patterns);
}

#[test]
fn byte_array_lengths_and_const_eval() {
  // Inference of byte array length across storages.
  let b_f80_u128 = f80::ONE.to_le_bytes();
  let b_f80_packed = Float::<U15, U64, X87, [u8; 10]>::ONE.to_le_bytes();
  let b_f80_wide = Float::<U15, U64, X87, [u64; 3]>::ONE.to_le_bytes();
  assert_eq!(b_f80_u128.len(), 10);
  assert_eq!(b_f80_packed.len(), 10);
  assert_eq!(b_f80_wide.len(), 10);
  assert_eq!(b_f80_u128, b_f80_packed);
  assert_eq!(b_f80_u128, b_f80_wide);

  let b_fp6 = f6e2m3::MAX.to_le_bytes();
  assert_eq!(b_fp6.len(), 1);
  assert_eq!(b_fp6, [0x1f]);

  // `const` evaluation of bit and byte methods.
  const FROM_BITS: aliases::f16 = aliases::f16::from_bits(0x3c00);
  const WRAPPED: f6e2m3 = f6e2m3::wrapping_from_bits(0xff);
  const TRIED_ERR: bool = f6e2m3::try_from_bits(0x40).is_err();
  const BYTES: [u8; 2] = bf16::ONE.to_be_bytes();
  const CHECKED: Option<f6e2m3> = f6e2m3::checked_from_le_bytes([0x1f]);
  const FROM_LE: f80 = f80::from_le_bytes([0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f]);

  assert_eq!(FROM_BITS.to_bits(), aliases::f16::ONE.to_bits());
  assert_eq!(WRAPPED.to_bits(), 0x3f);
  const { assert!(TRIED_ERR) };
  assert_eq!(BYTES, [0x3f, 0x80]);
  assert_eq!(CHECKED.unwrap().to_bits(), 0x1f);
  assert_eq!(FROM_LE.to_bits(), f80::ONE.to_bits());
}
