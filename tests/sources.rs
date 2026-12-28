//! Public byte, limb, float, cast, hex and ordered-bytes heap rows against exact arithmetic,
//! checking every physical limb including padding bits and spare limbs.

#![cfg(any(feature = "std", feature = "alloc"))]

#[cfg(target_has_atomic = "ptr")]
use std::sync::Arc;
use std::{
  panic::{AssertUnwindSafe, catch_unwind},
  rc::Rc,
};

use karat::{
  FromFloatError, Int, NonZeroInt, NonZeroUint, RoundingMode, Uint,
  aliases::{f16, f128},
  db::{DbError, OrderedBytes},
  traits::{
    ArrayInteger, BoundedCastFrom, ByteArray, CheckedCastFrom, FixedHexText, FixedInteger,
    FixedNonZero, FromByteArray, IntegerBytes, IntegerFloat, SignedFixedInteger, TruncateFrom,
    UnsignedFixedInteger, WidenFrom,
  },
  typenum::{
    Diff, U0, U1, U7, U8, U12, U63, U64, U65, U127, U128, U130, U160, U200, U256, U512, U2048,
    U4096,
  },
};
use num_bigint::{BigInt, Sign};
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;

fn words<T: ArrayInteger>(value: &T) -> Vec<u8>
where
  T::Array: AsRef<[T::Limb]>,
  T::Limb: Copy + Into<u128>,
{
  let limbs: &[T::Limb] = value.as_limbs().as_ref();
  let mut bytes = Vec::with_capacity(core::mem::size_of_val(limbs));
  for &word in limbs {
    let word: u128 = word.into();
    bytes.extend_from_slice(&word.to_le_bytes()[..size_of::<T::Limb>()]);
  }
  bytes
}

fn unsigned_value<U: ArrayInteger>(value: U) -> BigInt
where
  U::Array: AsRef<[U::Limb]>,
  U::Limb: Copy + Into<u128>,
{
  BigInt::from_bytes_le(Sign::Plus, &words(&value))
}

fn signed_value<I: ArrayInteger>(value: I) -> BigInt
where
  I::Array: AsRef<[I::Limb]>,
  I::Limb: Copy + Into<u128>,
{
  BigInt::from_signed_bytes_le(&words(&value))
}

fn unsigned_from_bytes(bytes: &[u8], be: bool) -> BigInt {
  if be {
    BigInt::from_bytes_be(Sign::Plus, bytes)
  } else {
    BigInt::from_bytes_le(Sign::Plus, bytes)
  }
}

fn signed_from_bytes(bytes: &[u8], be: bool) -> BigInt {
  if be {
    BigInt::from_signed_bytes_be(bytes)
  } else {
    BigInt::from_signed_bytes_le(bytes)
  }
}

fn limbs_to_le_bytes<L: Copy + Into<u128>>(limbs: &[L]) -> Vec<u8> {
  let mut out = Vec::with_capacity(core::mem::size_of_val(limbs));
  for &limb in limbs {
    let v: u128 = limb.into();
    out.extend_from_slice(&v.to_le_bytes()[..size_of::<L>()]);
  }
  out
}

fn bytes_to_limbs<L: Copy>(bytes: &[u8], from_le: impl Fn(&[u8]) -> L) -> Vec<L> {
  let step = size_of::<L>();
  let count = bytes.len().div_ceil(step);
  let mut limbs = Vec::with_capacity(count);
  for i in 0..count {
    let mut chunk = [0u8; 16];
    let start = i * step;
    let end = (start + step).min(bytes.len());
    chunk[..end - start].copy_from_slice(&bytes[start..end]);
    limbs.push(from_le(&chunk[..step]));
  }
  limbs
}

fn next_u64(seed: &mut u64) -> u64 {
  *seed ^= *seed << 13;
  *seed ^= *seed >> 7;
  *seed ^= *seed << 17;
  *seed
}

fn fill_random_bytes(seed: &mut u64, len: usize) -> Vec<u8> {
  let mut out = vec![0u8; len];
  for b in &mut out {
    *b = next_u64(seed) as u8;
  }
  out
}

fn encode_unsigned_le(v: &BigInt, min_len: usize) -> Vec<u8> {
  let mut raw = if v.sign() == Sign::NoSign {
    Vec::new()
  } else {
    v.to_bytes_le().1
  };
  if raw.len() < min_len {
    raw.resize(min_len, 0);
  }
  raw
}

fn encode_signed_le(v: &BigInt, min_len: usize) -> Vec<u8> {
  let mut raw = v.to_signed_bytes_le();
  let fill = if v.sign() == Sign::Minus { 0xff } else { 0x00 };
  if raw.len() < min_len {
    raw.resize(min_len, fill);
  }
  raw
}

fn check_slices<U, I>(limb_from_le: impl Fn(&[u8]) -> U::Limb)
where
  U:
    FixedInteger + ArrayInteger + IntegerBytes + UnsignedFixedInteger<Signed = I> + std::fmt::Debug,
  I: FixedInteger
    + ArrayInteger<Limb = U::Limb>
    + IntegerBytes
    + SignedFixedInteger<Unsigned = U>
    + std::fmt::Debug,
  U::Array: AsRef<[U::Limb]>,
  I::Array: AsRef<[I::Limb]>,
  U::Limb: Copy + Into<u128>,
{
  let bits = I::BITS;
  let byte_len = I::BYTES;
  let modulus = BigInt::from(1u8) << bits;
  let sign = &modulus >> 1u32;
  let mask = &modulus - 1u8;
  let smin = -&sign;
  let smax = &mask - &sign;
  let wrap_signed = |v: &BigInt| ((v & &mask) ^ &sign) - &sign;
  let wrap_unsigned = |v: &BigInt| v & &mask;
  let zero = BigInt::from(0u8);

  let mut inputs: Vec<Vec<u8>> = vec![
    vec![],
    vec![0],
    vec![1],
    vec![0x7f],
    vec![0x80],
    vec![0xff],
    vec![0x55; byte_len.max(1)],
    vec![0xaa; byte_len.max(1)],
    vec![0x00; byte_len + 2],
    vec![0xff; byte_len + 2],
    encode_unsigned_le(&mask, byte_len),
    encode_unsigned_le(&mask, byte_len + 2),
    encode_unsigned_le(&(&mask + 1u8), byte_len + 1),
    encode_signed_le(&smin, byte_len.max(1)),
    encode_signed_le(&smin, byte_len + 2),
    encode_signed_le(&(&smin - 1u8), byte_len + 1),
    encode_signed_le(&smax, byte_len.max(1)),
    encode_signed_le(&smax, byte_len + 2),
    encode_signed_le(&(&smax + 1u8), byte_len + 1),
    encode_signed_le(&BigInt::from(-1i8), byte_len + 2),
  ];

  let mut seed = 0x91e4_b2d5_7c31_048bu64 ^ u64::from(bits);
  let extra = if cfg!(miri) { 1 } else { 4 };
  for _ in 0..extra {
    if byte_len > 1 {
      inputs.push(fill_random_bytes(&mut seed, byte_len / 2));
    }
    inputs.push(fill_random_bytes(&mut seed, byte_len.max(1)));
    inputs.push(fill_random_bytes(&mut seed, byte_len + 3));
  }

  let mut checked_u_panic = false;
  let mut checked_i_panic = false;
  let mut checked_ulimb_panic = false;
  let mut checked_ilimb_panic = false;

  for raw_le in &inputs {
    let mut raw_be = raw_le.clone();
    raw_be.reverse();

    for (be, slice) in [(false, raw_le.as_slice()), (true, raw_be.as_slice())] {
      let u_exact = unsigned_from_bytes(slice, be);
      let u_fits = u_exact <= mask;
      let u_wrapped = wrap_unsigned(&u_exact);
      let u_sat = u_exact.clone().min(mask.clone());

      let u_checked = if be {
        U::checked_from_be_slice(slice)
      } else {
        U::checked_from_le_slice(slice)
      };
      assert_eq!(
        u_checked.map(unsigned_value),
        u_fits.then_some(u_exact.clone())
      );

      let u_wrap = if be {
        U::wrapping_from_be_slice(slice)
      } else {
        U::wrapping_from_le_slice(slice)
      };
      assert_eq!(unsigned_value(u_wrap), u_wrapped);

      let (u_ov_val, u_ov) = if be {
        U::overflowing_from_be_slice(slice)
      } else {
        U::overflowing_from_le_slice(slice)
      };
      assert_eq!((unsigned_value(u_ov_val), u_ov), (u_wrapped, !u_fits));

      let u_s = if be {
        U::saturating_from_be_slice(slice)
      } else {
        U::saturating_from_le_slice(slice)
      };
      assert_eq!(unsigned_value(u_s), u_sat);

      if u_fits {
        let u_st = if be {
          U::strict_from_be_slice(slice)
        } else {
          U::strict_from_le_slice(slice)
        };
        assert_eq!(unsigned_value(u_st), u_exact);
      } else if !checked_u_panic {
        checked_u_panic = true;
        let res = catch_unwind(AssertUnwindSafe(|| {
          if be {
            U::strict_from_be_slice(slice)
          } else {
            U::strict_from_le_slice(slice)
          }
        }));
        assert!(res.is_err());
      }

      let i_exact = signed_from_bytes(slice, be);
      let i_fits = i_exact >= smin && i_exact <= smax;
      let i_wrapped = wrap_signed(&i_exact);
      let i_sat = i_exact.clone().clamp(smin.clone(), smax.clone());

      let i_checked = if be {
        I::checked_from_be_slice(slice)
      } else {
        I::checked_from_le_slice(slice)
      };
      assert_eq!(
        i_checked.map(signed_value),
        i_fits.then_some(i_exact.clone())
      );

      let i_wrap = if be {
        I::wrapping_from_be_slice(slice)
      } else {
        I::wrapping_from_le_slice(slice)
      };
      assert_eq!(signed_value(i_wrap), i_wrapped);

      let (i_ov_val, i_ov) = if be {
        I::overflowing_from_be_slice(slice)
      } else {
        I::overflowing_from_le_slice(slice)
      };
      assert_eq!((signed_value(i_ov_val), i_ov), (i_wrapped, !i_fits));

      let i_s = if be {
        I::saturating_from_be_slice(slice)
      } else {
        I::saturating_from_le_slice(slice)
      };
      assert_eq!(signed_value(i_s), i_sat);

      if i_fits {
        let i_st = if be {
          I::strict_from_be_slice(slice)
        } else {
          I::strict_from_le_slice(slice)
        };
        assert_eq!(signed_value(i_st), i_exact);
      } else if !checked_i_panic {
        checked_i_panic = true;
        let res = catch_unwind(AssertUnwindSafe(|| {
          if be {
            I::strict_from_be_slice(slice)
          } else {
            I::strict_from_le_slice(slice)
          }
        }));
        assert!(res.is_err());
      }
    }

    // Limb slice tests using the exact limb type of this storage.
    let limbs = bytes_to_limbs(raw_le, &limb_from_le);
    let limb_bytes = limbs_to_le_bytes(&limbs);

    let lu_exact = BigInt::from_bytes_le(Sign::Plus, &limb_bytes);
    let lu_fits = lu_exact <= mask;
    let lu_wrapped = wrap_unsigned(&lu_exact);
    let lu_sat = lu_exact.clone().min(mask.clone());

    assert_eq!(
      U::checked_from_limbs_slice(&limbs).map(unsigned_value),
      lu_fits.then_some(lu_exact.clone())
    );
    assert_eq!(
      unsigned_value(U::wrapping_from_limbs_slice(&limbs)),
      lu_wrapped
    );
    let (v, ov) = U::overflowing_from_limbs_slice(&limbs);
    assert_eq!((unsigned_value(v), ov), (lu_wrapped, !lu_fits));
    assert_eq!(
      unsigned_value(U::saturating_from_limbs_slice(&limbs)),
      lu_sat
    );
    if lu_fits {
      assert_eq!(unsigned_value(U::strict_from_limbs_slice(&limbs)), lu_exact);
    } else if !checked_ulimb_panic {
      checked_ulimb_panic = true;
      assert!(catch_unwind(AssertUnwindSafe(|| U::strict_from_limbs_slice(&limbs))).is_err());
    }

    let li_exact = BigInt::from_signed_bytes_le(&limb_bytes);
    let li_fits = li_exact >= smin && li_exact <= smax;
    let li_wrapped = wrap_signed(&li_exact);
    let li_sat = li_exact.clone().clamp(smin.clone(), smax.clone());

    assert_eq!(
      I::checked_from_limbs_slice(&limbs).map(signed_value),
      li_fits.then_some(li_exact.clone())
    );
    assert_eq!(
      signed_value(I::wrapping_from_limbs_slice(&limbs)),
      li_wrapped
    );
    let (v, ov) = I::overflowing_from_limbs_slice(&limbs);
    assert_eq!((signed_value(v), ov), (li_wrapped, !li_fits));
    assert_eq!(signed_value(I::saturating_from_limbs_slice(&limbs)), li_sat);
    if li_fits {
      assert_eq!(signed_value(I::strict_from_limbs_slice(&limbs)), li_exact);
    } else if !checked_ilimb_panic {
      checked_ilimb_panic = true;
      assert!(catch_unwind(AssertUnwindSafe(|| I::strict_from_limbs_slice(&limbs))).is_err());
    }
  }

  // Empty limb slice is always zero.
  assert_eq!(
    unsigned_value(U::checked_from_limbs_slice(&[]).unwrap()),
    zero
  );
  assert_eq!(
    signed_value(I::checked_from_limbs_slice(&[]).unwrap()),
    zero
  );
}

fn u8_from_le(b: &[u8]) -> u8 {
  b[0]
}

fn u16_from_le(b: &[u8]) -> u16 {
  u16::from_le_bytes([b[0], b[1]])
}

fn u32_from_le(b: &[u8]) -> u32 {
  u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

fn u64_from_le(b: &[u8]) -> u64 {
  u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}

fn u128_from_le(b: &[u8]) -> u128 {
  u128::from_le_bytes([
    b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14],
    b[15],
  ])
}

#[test]
fn byte_and_limb_slices_match_exact_integers() {
  check_slices::<Uint<U0, Box<[u8; 0]>>, Int<U0, Box<[u8; 0]>>>(u8_from_le);
  check_slices::<Uint<U0, Box<[u64; 0]>>, Int<U0, Box<[u64; 0]>>>(u64_from_le);
  check_slices::<Uint<U0, Box<[u64; 1]>>, Int<U0, Box<[u64; 1]>>>(u64_from_le);
  check_slices::<Uint<U1, Box<[u8; 2]>>, Int<U1, Box<[u8; 2]>>>(u8_from_le);
  check_slices::<Uint<U1, Rc<[u8; 1]>>, Int<U1, Rc<[u8; 1]>>>(u8_from_le);
  check_slices::<Uint<U7, Box<[u8; 2]>>, Int<U7, Box<[u8; 2]>>>(u8_from_le);
  check_slices::<Uint<U8, Box<[u8; 1]>>, Int<U8, Box<[u8; 1]>>>(u8_from_le);
  check_slices::<Uint<U8, Box<[u16; 2]>>, Int<U8, Box<[u16; 2]>>>(u16_from_le);
  check_slices::<Uint<U12, Box<[u16; 2]>>, Int<U12, Box<[u16; 2]>>>(u16_from_le);
  check_slices::<Uint<U12, Box<[u8; 3]>>, Int<U12, Box<[u8; 3]>>>(u8_from_le);
  check_slices::<Uint<U63, Box<[u64; 2]>>, Int<U63, Box<[u64; 2]>>>(u64_from_le);
  check_slices::<Uint<U64, Box<[u64; 1]>>, Int<U64, Box<[u64; 1]>>>(u64_from_le);
  check_slices::<Uint<U64, Box<[u32; 3]>>, Int<U64, Box<[u32; 3]>>>(u32_from_le);
  check_slices::<Uint<U65, Box<[u32; 4]>>, Int<U65, Box<[u32; 4]>>>(u32_from_le);
  check_slices::<Uint<U65, Box<[u128; 2]>>, Int<U65, Box<[u128; 2]>>>(u128_from_le);
  check_slices::<Uint<U127, Box<[u128; 2]>>, Int<U127, Box<[u128; 2]>>>(u128_from_le);
  check_slices::<Uint<U128, Box<[u128; 1]>>, Int<U128, Box<[u128; 1]>>>(u128_from_le);
  check_slices::<Uint<U128, Box<[u64; 3]>>, Int<U128, Box<[u64; 3]>>>(u64_from_le);
  check_slices::<Uint<U160, Box<[u32; 6]>>, Int<U160, Box<[u32; 6]>>>(u32_from_le);
  check_slices::<Uint<U200, Box<[u64; 4]>>, Int<U200, Box<[u64; 4]>>>(u64_from_le);
  check_slices::<Uint<U200, Box<[u16; 14]>>, Int<U200, Box<[u16; 14]>>>(u16_from_le);
  check_slices::<Uint<U256, Box<[u64; 4]>>, Int<U256, Box<[u64; 4]>>>(u64_from_le);
  check_slices::<Uint<U256, Rc<[u64; 4]>>, Int<U256, Rc<[u64; 4]>>>(u64_from_le);
  #[cfg(target_has_atomic = "ptr")]
  check_slices::<Uint<U256, Arc<[u64; 4]>>, Int<U256, Arc<[u64; 4]>>>(u64_from_le);
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  check_slices::<Uint<U256, TriompheArc<[u64; 4]>>, Int<U256, TriompheArc<[u64; 4]>>>(u64_from_le);

  if !cfg!(miri) {
    type U2040 = Diff<U2048, U8>;
    type U4088 = Diff<U4096, U8>;
    check_slices::<Uint<U512, Box<[u64; 8]>>, Int<U512, Box<[u64; 8]>>>(u64_from_le);
    check_slices::<Uint<U512, Box<[u128; 5]>>, Int<U512, Box<[u128; 5]>>>(u128_from_le);
    // Staging threshold physical array boundaries: 255, 256, 257 and 511, 512, 513 bytes.
    check_slices::<Uint<U2040, Box<[u8; 255]>>, Int<U2040, Box<[u8; 255]>>>(u8_from_le);
    check_slices::<Uint<U2048, Box<[u8; 256]>>, Int<U2048, Box<[u8; 256]>>>(u8_from_le);
    check_slices::<Uint<U2048, Box<[u8; 257]>>, Int<U2048, Box<[u8; 257]>>>(u8_from_le);
    check_slices::<Uint<U2048, Box<[u64; 32]>>, Int<U2048, Box<[u64; 32]>>>(u64_from_le);
    check_slices::<Uint<U4088, Box<[u8; 511]>>, Int<U4088, Box<[u8; 511]>>>(u8_from_le);
    check_slices::<Uint<U4096, Box<[u8; 512]>>, Int<U4096, Box<[u8; 512]>>>(u8_from_le);
    check_slices::<Uint<U4096, Box<[u8; 513]>>, Int<U4096, Box<[u8; 513]>>>(u8_from_le);
    check_slices::<Uint<U4096, Box<[u64; 64]>>, Int<U4096, Box<[u64; 64]>>>(u64_from_le);
  }
}

#[test]
fn byte_arrays_match_exact_integers() {
  type U7Box = Uint<U7, Box<[u8; 2]>>;
  type I7Box = Int<U7, Box<[u8; 2]>>;
  assert_eq!(
    U7Box::checked_from_le_bytes([0x7f]).map(unsigned_value),
    Some(BigInt::from(127))
  );
  assert_eq!(U7Box::checked_from_le_bytes([0x80]), None);
  assert_eq!(
    U7Box::checked_from_be_bytes([0x7f]).map(unsigned_value),
    Some(BigInt::from(127))
  );
  assert_eq!(
    U7Box::checked_from_ne_bytes([0x55]).map(unsigned_value),
    Some(BigInt::from(0x55))
  );
  assert_eq!(
    I7Box::checked_from_le_bytes([0xc0]).map(signed_value),
    Some(BigInt::from(-64))
  );
  assert_eq!(I7Box::checked_from_le_bytes([0x80]), None);
  assert_eq!(
    I7Box::checked_from_be_bytes([0x3f]).map(signed_value),
    Some(BigInt::from(63))
  );
  assert_eq!(
    I7Box::checked_from_ne_bytes([0xff]).map(signed_value),
    Some(BigInt::from(-1))
  );

  type U130Rc = Uint<U130, Rc<[u64; 4]>>;
  type I130Rc = Int<U130, Rc<[u64; 4]>>;
  let mut ok_u = [0x55u8; 17];
  ok_u[16] = 0x03;
  let mut bad_u = ok_u;
  bad_u[16] = 0x04;
  assert_eq!(
    U130Rc::checked_from_le_bytes(ok_u).map(unsigned_value),
    Some(BigInt::from_bytes_le(Sign::Plus, &ok_u))
  );
  assert_eq!(U130Rc::checked_from_le_bytes(bad_u), None);

  let mut ok_i = [0xaau8; 17];
  ok_i[16] = 0xfe;
  let mut bad_i = ok_i;
  bad_i[16] = 0x02;
  assert_eq!(
    I130Rc::checked_from_le_bytes(ok_i).map(signed_value),
    Some(BigInt::from_signed_bytes_le(&ok_i))
  );
  assert_eq!(I130Rc::checked_from_le_bytes(bad_i), None);

  type U256Box = Uint<U256, Box<[u64; 5]>>;
  type I256Box = Int<U256, Box<[u64; 5]>>;
  let bytes: [u8; 32] = core::array::from_fn(|i| (i as u8).wrapping_mul(37).wrapping_add(0x81));
  assert_eq!(
    unsigned_value(U256Box::from_le_bytes(bytes)),
    BigInt::from_bytes_le(Sign::Plus, &bytes)
  );
  assert_eq!(
    unsigned_value(U256Box::from_be_bytes(bytes)),
    BigInt::from_bytes_be(Sign::Plus, &bytes)
  );
  assert_eq!(
    signed_value(I256Box::from_le_bytes(bytes)),
    BigInt::from_signed_bytes_le(&bytes)
  );
  assert_eq!(
    signed_value(I256Box::from_be_bytes(bytes)),
    BigInt::from_signed_bytes_be(&bytes)
  );
  let ne_expected = if cfg!(target_endian = "big") {
    BigInt::from_signed_bytes_be(&bytes)
  } else {
    BigInt::from_signed_bytes_le(&bytes)
  };
  assert_eq!(signed_value(I256Box::from_ne_bytes(bytes)), ne_expected);

  type U0Box = Uint<U0, Box<[u64; 1]>>;
  type I0Box = Int<U0, Box<[u64; 1]>>;
  assert_eq!(unsigned_value(U0Box::from_le_bytes([])), BigInt::from(0));
  assert_eq!(signed_value(I0Box::from_be_bytes([])), BigInt::from(0));
}

/// Exact IEEE-754 float oracle: returns `Err(Nan | Infinite)` or `Ok((rounded_mag_signed, is_int))`.
fn oracle_round_ieee(
  neg: bool,
  biased: u32,
  frac: u64,
  exp_bits: u32,
  frac_bits: u32,
  mode: RoundingMode,
) -> Result<(BigInt, bool), FromFloatError> {
  let max_exp = (1u32 << exp_bits) - 1;
  let bias = (1i32 << (exp_bits - 1)) - 1;
  if biased == max_exp {
    return Err(if frac != 0 {
      FromFloatError::Nan
    } else {
      FromFloatError::Infinite
    });
  }
  if biased == 0 && frac == 0 {
    return Ok((BigInt::from(0u8), true));
  }
  let (sig, exp) = if biased == 0 {
    (frac, 1 - bias - frac_bits as i32)
  } else {
    (
      (1u64 << frac_bits) | frac,
      biased as i32 - bias - frac_bits as i32,
    )
  };
  let (r_mag, is_int) = if exp >= 0 {
    (BigInt::from(sig) << (exp as u32), true)
  } else {
    let shift = (-exp) as u32;
    let mag = BigInt::from(sig);
    let q = &mag >> shift;
    let denom = BigInt::from(1u8) << shift;
    let rem = &mag & (&denom - 1u8);
    let is_int = rem.sign() == Sign::NoSign;
    let half = BigInt::from(1u8) << (shift - 1);
    let inc = match mode {
      RoundingMode::Down => false,
      RoundingMode::Up => !is_int,
      RoundingMode::Ceiling => !neg && !is_int,
      RoundingMode::Floor => neg && !is_int,
      RoundingMode::HalfUp => rem >= half,
      RoundingMode::HalfDown => rem > half,
      RoundingMode::HalfEven => {
        rem > half || (rem == half && (&q & BigInt::from(1u8)) == BigInt::from(1u8))
      }
      RoundingMode::Up05 => !is_int && (&q % 5u8).sign() == Sign::NoSign,
    };
    (if inc { q + 1u8 } else { q }, is_int)
  };
  let val = if neg && r_mag.sign() != Sign::NoSign {
    -r_mag
  } else {
    r_mag
  };
  Ok((val, is_int))
}

fn oracle_f64(value: f64, mode: RoundingMode) -> Result<(BigInt, bool), FromFloatError> {
  let bits = value.to_bits();
  let neg = (bits >> 63) != 0;
  let biased = ((bits >> 52) & 0x7ff) as u32;
  let frac = bits & ((1u64 << 52) - 1);
  oracle_round_ieee(neg, biased, frac, 11, 52, mode)
}

fn oracle_f32(value: f32, mode: RoundingMode) -> Result<(BigInt, bool), FromFloatError> {
  let bits = value.to_bits();
  let neg = (bits >> 31) != 0;
  let biased = (bits >> 23) & 0xff;
  let frac = u64::from(bits & ((1u32 << 23) - 1));
  oracle_round_ieee(neg, biased, frac, 8, 23, mode)
}

fn check_range_oracle(val: &BigInt, min: &BigInt, max: &BigInt) -> Result<BigInt, FromFloatError> {
  if val < min {
    Err(FromFloatError::NegOverflow)
  } else if val > max {
    Err(FromFloatError::PosOverflow)
  } else {
    Ok(val.clone())
  }
}

fn check_floats<U, I>()
where
  U: FixedInteger + ArrayInteger + IntegerFloat + std::fmt::Debug,
  I: FixedInteger + ArrayInteger + IntegerFloat + std::fmt::Debug,
  U::Array: AsRef<[U::Limb]>,
  I::Array: AsRef<[I::Limb]>,
  U::Limb: Copy + Into<u128>,
  I::Limb: Copy + Into<u128>,
{
  let bits = I::BITS;
  let modulus = BigInt::from(1u8) << bits;
  let sign = &modulus >> 1u32;
  let umax = &modulus - 1u8;
  let umin = BigInt::from(0u8);
  let smin = -&sign;
  let smax = &umax - &sign;

  let modes = [
    RoundingMode::Up,
    RoundingMode::Down,
    RoundingMode::Ceiling,
    RoundingMode::Floor,
    RoundingMode::HalfUp,
    RoundingMode::HalfDown,
    RoundingMode::HalfEven,
    RoundingMode::Up05,
  ];

  let f64_samples = [
    0.0,
    -0.0,
    f64::from_bits(1),
    f64::from_bits(1 | (1u64 << 63)),
    f64::MIN_POSITIVE,
    -f64::MIN_POSITIVE,
    0.1,
    -0.1,
    0.5,
    -0.5,
    1.0,
    -1.0,
    1.5,
    -1.5,
    2.5,
    -2.5,
    5.5,
    -5.5,
    63.0,
    64.0,
    -64.0,
    -64.5,
    127.0,
    127.5,
    128.0,
    -128.0,
    -128.5,
    255.0,
    255.5,
    256.0,
    2.0f64.powi(63),
    -2.0f64.powi(63),
    2.0f64.powi(64),
    2.0f64.powi(127),
    -2.0f64.powi(127),
    2.0f64.powi(128),
    2.0f64.powi(200),
    -2.0f64.powi(200),
    2.0f64.powi(511),
    -2.0f64.powi(511),
    2.0f64.powi(1023),
    -2.0f64.powi(1023),
    f64::MAX,
    f64::MIN,
    f64::NAN,
    f64::INFINITY,
    f64::NEG_INFINITY,
  ];

  for &x in &f64_samples {
    // Down (checked, saturating, strict)
    let u_down =
      oracle_f64(x, RoundingMode::Down).and_then(|(v, _)| check_range_oracle(&v, &umin, &umax));
    let i_down =
      oracle_f64(x, RoundingMode::Down).and_then(|(v, _)| check_range_oracle(&v, &smin, &smax));

    assert_eq!(
      U::checked_from_f64(x).map(unsigned_value),
      u_down.clone().ok()
    );
    assert_eq!(
      I::checked_from_f64(x).map(signed_value),
      i_down.clone().ok()
    );

    let u_sat_exp = match &u_down {
      Ok(v) => v.clone(),
      Err(FromFloatError::Nan) => BigInt::from(0u8),
      Err(_) => {
        if x.is_sign_negative() {
          umin.clone()
        } else {
          umax.clone()
        }
      }
    };
    let i_sat_exp = match &i_down {
      Ok(v) => v.clone(),
      Err(FromFloatError::Nan) => BigInt::from(0u8),
      Err(_) => {
        if x.is_sign_negative() {
          smin.clone()
        } else {
          smax.clone()
        }
      }
    };
    assert_eq!(unsigned_value(U::saturating_from_f64(x)), u_sat_exp);
    assert_eq!(signed_value(I::saturating_from_f64(x)), i_sat_exp);

    if let Ok(want) = &u_down {
      assert_eq!(unsigned_value(U::strict_from_f64(x)), *want);
    }
    if let Ok(want) = &i_down {
      assert_eq!(signed_value(I::strict_from_f64(x)), *want);
    }

    // Exact (error order: Nan, Infinite, range judged via Up, Inexact)
    let u_exact_exp = oracle_f64(x, RoundingMode::Up).and_then(|(v, is_int)| {
      let checked = check_range_oracle(&v, &umin, &umax)?;
      if is_int {
        Ok(checked)
      } else {
        Err(FromFloatError::Inexact)
      }
    });
    let i_exact_exp = oracle_f64(x, RoundingMode::Up).and_then(|(v, is_int)| {
      let checked = check_range_oracle(&v, &smin, &smax)?;
      if is_int {
        Ok(checked)
      } else {
        Err(FromFloatError::Inexact)
      }
    });
    assert_eq!(U::exact_from_f64(x).map(unsigned_value), u_exact_exp);
    assert_eq!(I::exact_from_f64(x).map(signed_value), i_exact_exp);

    // Every rounding mode
    for mode in modes {
      let u_exp = oracle_f64(x, mode).and_then(|(v, _)| check_range_oracle(&v, &umin, &umax));
      let i_exp = oracle_f64(x, mode).and_then(|(v, _)| check_range_oracle(&v, &smin, &smax));
      assert_eq!(U::round_from_f64(x, mode).map(unsigned_value), u_exp);
      assert_eq!(I::round_from_f64(x, mode).map(signed_value), i_exp);
    }
  }

  // Strict panics on NaN / Inf
  assert!(catch_unwind(AssertUnwindSafe(|| U::strict_from_f64(f64::NAN))).is_err());
  assert!(catch_unwind(AssertUnwindSafe(|| I::strict_from_f64(f64::NEG_INFINITY))).is_err());

  let f32_samples = [
    0.0f32,
    -0.0,
    f32::from_bits(1),
    -0.5,
    0.5,
    1.5,
    -1.5,
    2.5,
    -2.5,
    5.5,
    -5.5,
    127.0,
    -128.0,
    255.0,
    2.0f32.powi(63),
    -2.0f32.powi(63),
    2.0f32.powi(127),
    -2.0f32.powi(127),
    f32::MAX,
    f32::MIN,
    f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
  ];
  for &x in &f32_samples {
    let u_down =
      oracle_f32(x, RoundingMode::Down).and_then(|(v, _)| check_range_oracle(&v, &umin, &umax));
    let i_down =
      oracle_f32(x, RoundingMode::Down).and_then(|(v, _)| check_range_oracle(&v, &smin, &smax));
    assert_eq!(
      U::checked_from_f32(x).map(unsigned_value),
      u_down.clone().ok()
    );
    assert_eq!(
      I::checked_from_f32(x).map(signed_value),
      i_down.clone().ok()
    );

    let u_exact_exp = oracle_f32(x, RoundingMode::Up).and_then(|(v, is_int)| {
      let checked = check_range_oracle(&v, &umin, &umax)?;
      if is_int {
        Ok(checked)
      } else {
        Err(FromFloatError::Inexact)
      }
    });
    let i_exact_exp = oracle_f32(x, RoundingMode::Up).and_then(|(v, is_int)| {
      let checked = check_range_oracle(&v, &smin, &smax)?;
      if is_int {
        Ok(checked)
      } else {
        Err(FromFloatError::Inexact)
      }
    });
    assert_eq!(U::exact_from_f32(x).map(unsigned_value), u_exact_exp);
    assert_eq!(I::exact_from_f32(x).map(signed_value), i_exact_exp);

    for mode in [
      RoundingMode::Down,
      RoundingMode::Up,
      RoundingMode::HalfEven,
      RoundingMode::Up05,
    ] {
      let u_exp = oracle_f32(x, mode).and_then(|(v, _)| check_range_oracle(&v, &umin, &umax));
      let i_exp = oracle_f32(x, mode).and_then(|(v, _)| check_range_oracle(&v, &smin, &smax));
      assert_eq!(U::round_from_f32(x, mode).map(unsigned_value), u_exp);
      assert_eq!(I::round_from_f32(x, mode).map(signed_value), i_exp);
    }
  }
  assert!(catch_unwind(AssertUnwindSafe(|| U::strict_from_f32(f32::INFINITY))).is_err());
  assert!(catch_unwind(AssertUnwindSafe(|| I::strict_from_f32(f32::NAN))).is_err());

  // Generic BinaryFloat conversions (`f16` and `f128`) through `place_wide`.
  assert_eq!(
    U::checked_from_float(f16::ZERO).map(unsigned_value),
    Some(BigInt::from(0))
  );
  assert_eq!(
    I::checked_from_float(f16::NEG_ZERO).map(signed_value),
    Some(BigInt::from(0))
  );
  assert_eq!(U::checked_from_float(f16::NAN), None);
  assert_eq!(I::checked_from_float(f16::INFINITY), None);
  assert_eq!(
    unsigned_value(U::saturating_from_float(f16::INFINITY)),
    umax
  );
  assert_eq!(
    unsigned_value(U::saturating_from_float(f16::NEG_INFINITY)),
    umin
  );
  assert_eq!(
    unsigned_value(U::saturating_from_float(f16::NAN)),
    BigInt::from(0)
  );
  assert_eq!(signed_value(I::saturating_from_float(f16::INFINITY)), smax);
  assert_eq!(
    signed_value(I::saturating_from_float(f16::NEG_INFINITY)),
    smin
  );
  assert_eq!(
    signed_value(I::saturating_from_float(f16::NAN)),
    BigInt::from(0)
  );
  assert_eq!(
    U::exact_from_float(f16::from_f64(-0.5)),
    Err(FromFloatError::NegOverflow)
  );
  assert_eq!(
    I::exact_from_float(f16::from_f64(-0.5)),
    Err(if bits == 0 {
      FromFloatError::NegOverflow
    } else {
      FromFloatError::Inexact
    })
  );
  assert!(catch_unwind(AssertUnwindSafe(|| U::strict_from_float(f16::NAN))).is_err());
  assert_eq!(
    unsigned_value(U::strict_from_float(f128::ZERO)),
    BigInt::from(0)
  );
  assert_eq!(
    signed_value(I::strict_from_float(f128::NEG_ZERO)),
    BigInt::from(0)
  );
  assert_eq!(
    U::round_from_float(f128::from_f64(0.5), RoundingMode::Up).map(unsigned_value),
    check_range_oracle(&BigInt::from(1), &umin, &umax)
  );
  assert_eq!(
    I::round_from_float(f128::from_f64(-0.5), RoundingMode::Floor).map(signed_value),
    check_range_oracle(&BigInt::from(-1), &smin, &smax)
  );
}

#[test]
fn floats_match_exact_rounding_and_error_order() {
  check_floats::<Uint<U0, Box<[u64; 0]>>, Int<U0, Box<[u64; 0]>>>();
  check_floats::<Uint<U0, Box<[u64; 1]>>, Int<U0, Box<[u64; 1]>>>();
  check_floats::<Uint<U1, Box<[u8; 2]>>, Int<U1, Box<[u8; 2]>>>();
  check_floats::<Uint<U7, Box<[u8; 2]>>, Int<U7, Box<[u8; 2]>>>();
  check_floats::<Uint<U8, Box<[u16; 2]>>, Int<U8, Box<[u16; 2]>>>();
  check_floats::<Uint<U12, Box<[u16; 2]>>, Int<U12, Box<[u16; 2]>>>();
  check_floats::<Uint<U63, Box<[u64; 2]>>, Int<U63, Box<[u64; 2]>>>();
  check_floats::<Uint<U64, Box<[u32; 3]>>, Int<U64, Box<[u32; 3]>>>();
  check_floats::<Uint<U65, Box<[u128; 2]>>, Int<U65, Box<[u128; 2]>>>();
  check_floats::<Uint<U127, Box<[u128; 2]>>, Int<U127, Box<[u128; 2]>>>();
  check_floats::<Uint<U128, Box<[u64; 3]>>, Int<U128, Box<[u64; 3]>>>();
  check_floats::<Uint<U200, Box<[u64; 4]>>, Int<U200, Box<[u64; 4]>>>();
  check_floats::<Uint<U256, Rc<[u64; 4]>>, Int<U256, Rc<[u64; 4]>>>();
  #[cfg(target_has_atomic = "ptr")]
  check_floats::<Uint<U256, Arc<[u64; 4]>>, Int<U256, Arc<[u64; 4]>>>();

  if !cfg!(miri) {
    check_floats::<Uint<U512, Box<[u64; 8]>>, Int<U512, Box<[u64; 8]>>>();
    check_floats::<Uint<U2048, Box<[u64; 32]>>, Int<U2048, Box<[u64; 32]>>>();
    check_floats::<Uint<U4096, Box<[u64; 64]>>, Int<U4096, Box<[u64; 64]>>>();

    // `f128` powers of two well beyond `f64` range (IEEE-754 quad bias = 16383).
    let pow_2047 = f128::from_bits(u128::from(16383u16 + 2047) << 112);
    let neg_pow_2047 = f128::from_bits((1u128 << 127) | (u128::from(16383u16 + 2047) << 112));
    let expected_2047 = BigInt::from(1u8) << 2047u32;
    assert_eq!(
      unsigned_value(Uint::<U2048, Box<[u64; 33]>>::exact_from_float(pow_2047).unwrap()),
      expected_2047
    );
    assert_eq!(
      signed_value(Int::<U2048, Box<[u64; 33]>>::exact_from_float(neg_pow_2047).unwrap()),
      -&expected_2047
    );
    assert_eq!(
      Int::<U2048, Box<[u64; 33]>>::exact_from_float(pow_2047),
      Err(FromFloatError::PosOverflow)
    );

    let pow_4095 = f128::from_bits(u128::from(16383u16 + 4095) << 112);
    let neg_pow_4095 = f128::from_bits((1u128 << 127) | (u128::from(16383u16 + 4095) << 112));
    let expected_4095 = BigInt::from(1u8) << 4095u32;
    assert_eq!(
      unsigned_value(Uint::<U4096, Box<[u8; 513]>>::exact_from_float(pow_4095).unwrap()),
      expected_4095
    );
    assert_eq!(
      signed_value(Int::<U4096, Box<[u8; 513]>>::exact_from_float(neg_pow_4095).unwrap()),
      -&expected_4095
    );
  }
}

fn check_cast_pair<S, T>(sources: &[(S, BigInt)])
where
  S: Clone,
  T: FixedInteger
    + ArrayInteger
    + for<'a> CheckedCastFrom<&'a S>
    + for<'a> BoundedCastFrom<&'a S>
    + CheckedCastFrom<S>
    + BoundedCastFrom<S>
    + std::fmt::Debug,
  T::Array: AsRef<[T::Limb]>,
  T::Limb: Copy + Into<u128>,
{
  let bits = T::BITS;
  let modulus = BigInt::from(1u8) << bits;
  let mask = &modulus - 1u8;
  let (min, max) = if T::SIGNED {
    let sign = &modulus >> 1u32;
    (-&sign, &mask - &sign)
  } else {
    (BigInt::from(0u8), mask.clone())
  };
  let decode = |v: T| {
    if T::SIGNED {
      signed_value(v)
    } else {
      unsigned_value(v)
    }
  };
  let wrap = |v: &BigInt| {
    if T::SIGNED {
      let sign = &modulus >> 1u32;
      ((v & &mask) ^ &sign) - &sign
    } else {
      v & &mask
    }
  };

  let mut tested_panic = false;
  for (src, exact) in sources {
    let fits = exact >= &min && exact <= &max;
    let wrapped = wrap(exact);
    let sat = exact.clone().clamp(min.clone(), max.clone());

    assert_eq!(
      T::checked_cast_from(src).map(&decode),
      fits.then_some(exact.clone())
    );
    assert_eq!(
      T::checked_cast_from(src.clone()).map(&decode),
      fits.then_some(exact.clone())
    );
    assert_eq!(decode(T::wrapping_cast_from(src)), wrapped);
    assert_eq!(decode(T::wrapping_cast_from(src.clone())), wrapped);
    assert_eq!(decode(T::saturating_cast_from(src)), sat);
    assert_eq!(decode(T::saturating_cast_from(src.clone())), sat);

    if fits {
      assert_eq!(decode(T::strict_cast_from(src)), *exact);
    } else if !tested_panic {
      tested_panic = true;
      assert!(catch_unwind(AssertUnwindSafe(|| T::strict_cast_from(src))).is_err());
    }
  }
}

fn sample_uints<U>() -> Vec<(U, BigInt)>
where
  U: FixedInteger + ArrayInteger + IntegerBytes,
  U::Array: AsRef<[U::Limb]>,
  U::Limb: Copy + Into<u128>,
{
  let bits = U::BITS;
  let max = (BigInt::from(1u8) << bits) - 1u8;
  let mut vals = vec![BigInt::from(0u8), max.clone()];
  if bits >= 1 {
    vals.push(BigInt::from(1u8));
    vals.push(BigInt::from(1u8) << (bits - 1));
  }
  if bits >= 8 {
    vals.push(BigInt::from(0x55u8));
    vals.push(BigInt::from(0xaau8));
  }
  if bits >= 65 {
    vals.push(BigInt::from(1u8) << 64u32);
  }
  let mut seed = 0x51a7_239f_8c41_029du64 ^ u64::from(bits);
  let raw = fill_random_bytes(&mut seed, U::BYTES.max(1));
  vals.push(BigInt::from_bytes_le(Sign::Plus, &raw) & &max);

  vals
    .into_iter()
    .map(|v| {
      let bytes = encode_unsigned_le(&v, U::BYTES);
      let built = U::checked_from_le_slice(&bytes).unwrap();
      assert_eq!(unsigned_value(built.clone()), v);
      (built, v)
    })
    .collect()
}

fn sample_ints<I>() -> Vec<(I, BigInt)>
where
  I: FixedInteger + ArrayInteger + IntegerBytes,
  I::Array: AsRef<[I::Limb]>,
  I::Limb: Copy + Into<u128>,
{
  let bits = I::BITS;
  let modulus = BigInt::from(1u8) << bits;
  let sign = &modulus >> 1u32;
  let mask = &modulus - 1u8;
  let min = -&sign;
  let max = &mask - &sign;
  let wrap = |v: &BigInt| ((v & &mask) ^ &sign) - &sign;

  let mut vals = vec![BigInt::from(0u8), min.clone(), max.clone()];
  if bits >= 1 {
    vals.push(BigInt::from(-1i8));
  }
  if bits >= 2 {
    vals.push(BigInt::from(1u8));
  }
  if bits >= 65 {
    vals.push(BigInt::from(1u8) << 64u32);
    vals.push(-(BigInt::from(1u8) << 64u32));
  }
  let mut seed = 0xa739_441c_290b_77e1u64 ^ u64::from(bits);
  let raw = fill_random_bytes(&mut seed, I::BYTES.max(1));
  vals.push(wrap(&BigInt::from_signed_bytes_le(&raw)));

  vals
    .into_iter()
    .map(|v| {
      let bytes = encode_signed_le(&v, I::BYTES.max(1));
      let slice = if bits == 0 { &[][..] } else { &bytes[..] };
      let built = I::checked_from_le_slice(slice).unwrap();
      assert_eq!(signed_value(built.clone()), v);
      (built, v)
    })
    .collect()
}

#[test]
fn casts_between_storages_widths_signs_and_nonzero() {
  type U0Box = Uint<U0, Box<[u64; 1]>>;
  type I0Box = Int<U0, Box<[u64; 1]>>;
  type U7Box = Uint<U7, Box<[u8; 2]>>;
  type I7Box = Int<U7, Box<[u8; 2]>>;
  type U64Box = Uint<U64, Box<[u64; 1]>>;
  type I64Box = Int<U64, Box<[u64; 1]>>;
  type U128Inl = Uint<U128, [u64; 2]>;
  type I128Inl = Int<U128, [u64; 2]>;
  type U130Rc = Uint<U130, Rc<[u64; 4]>>;
  type I130Rc = Int<U130, Rc<[u64; 4]>>;
  type U256Box = Uint<U256, Box<[u64; 4]>>;
  type I256Box = Int<U256, Box<[u64; 4]>>;

  let u0s = sample_uints::<U0Box>();
  let i0s = sample_ints::<I0Box>();
  let u7s = sample_uints::<U7Box>();
  let i7s = sample_ints::<I7Box>();
  let u64s = sample_uints::<U64Box>();
  let i64s = sample_ints::<I64Box>();
  let u128s = sample_uints::<U128Inl>();
  let i128s = sample_ints::<I128Inl>();
  let u130s = sample_uints::<U130Rc>();
  let i130s = sample_ints::<I130Rc>();
  let u256s = sample_uints::<U256Box>();
  let i256s = sample_ints::<I256Box>();

  // Cross-width, cross-sign, cross-storage casts.
  check_cast_pair::<U0Box, U130Rc>(&u0s);
  check_cast_pair::<I0Box, I130Rc>(&i0s);
  check_cast_pair::<U130Rc, U0Box>(&u130s);
  check_cast_pair::<I130Rc, I0Box>(&i130s);
  check_cast_pair::<U7Box, U256Box>(&u7s);
  check_cast_pair::<I7Box, U256Box>(&i7s);
  check_cast_pair::<U7Box, I256Box>(&u7s);
  check_cast_pair::<I7Box, I256Box>(&i7s);
  check_cast_pair::<U128Inl, U256Box>(&u128s);
  check_cast_pair::<I128Inl, I256Box>(&i128s);
  check_cast_pair::<U128Inl, I7Box>(&u128s);
  check_cast_pair::<I128Inl, U7Box>(&i128s);
  check_cast_pair::<U130Rc, U64Box>(&u130s);
  check_cast_pair::<I130Rc, I64Box>(&i130s);
  check_cast_pair::<U256Box, U130Rc>(&u256s);
  check_cast_pair::<I256Box, I130Rc>(&i256s);
  check_cast_pair::<U256Box, I256Box>(&u256s);
  check_cast_pair::<I256Box, U256Box>(&i256s);
  check_cast_pair::<U64Box, U64Box>(&u64s);
  check_cast_pair::<I64Box, I64Box>(&i64s);

  // Widen & truncate traits across storages, including shared pointers.
  for (src, exact) in &u7s {
    assert_eq!(unsigned_value(U256Box::widen_from(src)), *exact);
    assert_eq!(unsigned_value(U130Rc::widen_from(src)), *exact);
  }
  for (src, exact) in &i7s {
    assert_eq!(signed_value(I256Box::widen_from(src)), *exact);
    assert_eq!(signed_value(I130Rc::widen_from(src)), *exact);
  }
  let mask64 = (BigInt::from(1u8) << 64u32) - 1u8;
  for (src, exact) in &u256s {
    assert_eq!(unsigned_value(U64Box::truncate_from(src)), exact & &mask64);
    assert_eq!(
      U64Box::checked_truncate_from(src).map(unsigned_value),
      (exact <= &mask64).then_some(exact.clone())
    );
    assert_eq!(
      unsigned_value(U64Box::saturating_truncate_from(src)),
      exact.clone().min(mask64.clone())
    );
  }

  // Native <-> Box casts.
  let natives_u: Vec<(u128, BigInt)> = [0u128, 1, 127, 128, u64::MAX as u128, u128::MAX]
    .into_iter()
    .map(|v| (v, BigInt::from(v)))
    .collect();
  let natives_i: Vec<(i128, BigInt)> = [
    i128::MIN,
    i64::MIN as i128,
    -64,
    -1,
    0,
    1,
    63,
    i64::MAX as i128,
    i128::MAX,
  ]
  .into_iter()
  .map(|v| (v, BigInt::from(v)))
  .collect();
  check_cast_pair::<u128, U7Box>(&natives_u);
  check_cast_pair::<u128, I7Box>(&natives_u);
  check_cast_pair::<i128, U7Box>(&natives_i);
  check_cast_pair::<i128, I7Box>(&natives_i);
  check_cast_pair::<u128, U256Box>(&natives_u);
  check_cast_pair::<i128, I256Box>(&natives_i);
  check_cast_pair::<i128, U256Box>(&natives_i);
  assert_eq!(unsigned_value(U256Box::from(true)), BigInt::from(1));
  assert_eq!(unsigned_value(U256Box::from(false)), BigInt::from(0));
  assert_eq!(signed_value(I256Box::from(-42i64)), BigInt::from(-42));

  // Non-zero targets: zero detection before building, exact non-zero values, spare limbs clean.
  type NzU64Box = NonZeroUint<U64, Box<[u64; 2]>>;
  type NzI64Box = NonZeroInt<U64, Box<[u64; 2]>>;
  type NzU130Rc = NonZeroUint<U130, Rc<[u64; 4]>>;
  type NzI130Rc = NonZeroInt<U130, Rc<[u64; 4]>>;

  assert_eq!(NzU64Box::checked_cast_from(0u128), None);
  assert_eq!(NzI64Box::checked_cast_from(0i128), None);
  // Source is non-zero (2^64) but low 64 bits are zero and out of range: must return None.
  assert_eq!(NzU64Box::checked_cast_from(1u128 << 64), None);
  assert_eq!(NzI64Box::checked_cast_from(-(1i128 << 64)), None);
  assert!(catch_unwind(AssertUnwindSafe(|| NzU64Box::strict_cast_from(0u64))).is_err());
  assert!(catch_unwind(AssertUnwindSafe(|| NzI64Box::strict_cast_from(0i64))).is_err());

  let nz_u = NzU64Box::checked_cast_from(0x1234_5678_9abc_def0u64).unwrap();
  assert_eq!(nz_u.as_integer().to_limbs(), [0x1234_5678_9abc_def0, 0]);
  let nz_i = NzI64Box::checked_cast_from(i64::MIN).unwrap();
  assert_eq!(nz_i.as_integer().to_limbs(), [1u64 << 63, u64::MAX]);

  // Widen NonZero -> NonZero across storages.
  let wide_nz_u = NzU130Rc::widen_from(&nz_u);
  assert_eq!(
    unsigned_value(wide_nz_u.get()),
    BigInt::from(0x1234_5678_9abc_def0u64)
  );
  let wide_nz_i = NzI130Rc::widen_from(&nz_i);
  assert_eq!(
    wide_nz_i.as_integer().to_limbs(),
    [1u64 << 63, u64::MAX, u64::MAX, u64::MAX]
  );
  assert_eq!(signed_value(wide_nz_i.get()), BigInt::from(i64::MIN));
  assert_eq!(
    unsigned_value(nz_u.get()),
    BigInt::from(0x1234_5678_9abc_def0u64)
  );
  assert_eq!(signed_value(nz_i.get()), BigInt::from(i64::MIN));

  // Shared pointer witness remains intact across borrowed casts.
  let shared = I130Rc::checked_cast_from(-987_654_321i64).unwrap();
  let witness = shared.clone();
  let widened = I256Box::widen_from(&shared);
  assert_eq!(signed_value(widened), BigInt::from(-987_654_321i64));
  assert_eq!(signed_value(witness), BigInt::from(-987_654_321i64));

  #[cfg(target_has_atomic = "ptr")]
  {
    type U130Arc = Uint<U130, Arc<[u64; 4]>>;
    type I130Arc = Int<U130, Arc<[u64; 4]>>;
    let a = U130Arc::checked_cast_from(&u256s[1].0);
    assert_eq!(a, None);
    let b = U130Arc::saturating_cast_from(&u256s[1].0);
    assert_eq!(unsigned_value(b), (BigInt::from(1u8) << 130u32) - 1u8);
    let c = I130Arc::saturating_cast_from(&i256s[1].0);
    assert_eq!(signed_value(c), -(BigInt::from(1u8) << 129u32));
  }

  if !cfg!(miri) {
    type U512Box = Uint<U512, Box<[u64; 8]>>;
    type I512Box = Int<U512, Box<[u64; 8]>>;
    type U2048Box = Uint<U2048, Box<[u64; 32]>>;
    type I2048Box = Int<U2048, Box<[u64; 32]>>;
    type U4096Box = Uint<U4096, Box<[u8; 513]>>;
    type I4096Box = Int<U4096, Box<[u8; 513]>>;

    let u512s = sample_uints::<U512Box>();
    let i512s = sample_ints::<I512Box>();
    let u2048s = sample_uints::<U2048Box>();
    let i2048s = sample_ints::<I2048Box>();
    let u4096s = sample_uints::<U4096Box>();
    let i4096s = sample_ints::<I4096Box>();

    check_cast_pair::<U512Box, U2048Box>(&u512s);
    check_cast_pair::<I512Box, I2048Box>(&i512s);
    check_cast_pair::<U2048Box, U512Box>(&u2048s);
    check_cast_pair::<I2048Box, I512Box>(&i2048s);
    check_cast_pair::<U2048Box, U4096Box>(&u2048s);
    check_cast_pair::<I2048Box, I4096Box>(&i2048s);
    check_cast_pair::<U4096Box, U2048Box>(&u4096s);
    check_cast_pair::<I4096Box, I2048Box>(&i4096s);
  }
}

#[test]
fn fixed_hex_and_ordered_bytes_on_heap_storages() {
  type U0Box = Uint<U0, Box<[u64; 1]>>;
  type I0Box = Int<U0, Box<[u64; 1]>>;
  type NzU0Box = NonZeroUint<U0, Box<[u64; 1]>>;
  type NzI0Box = NonZeroInt<U0, Box<[u64; 1]>>;
  type U7Box = Uint<U7, Box<[u8; 2]>>;
  type I7Box = Int<U7, Box<[u8; 2]>>;
  type NzU7Box = NonZeroUint<U7, Box<[u8; 2]>>;
  type NzI7Box = NonZeroInt<U7, Box<[u8; 2]>>;
  type U130Rc = Uint<U130, Rc<[u64; 4]>>;
  type I130Rc = Int<U130, Rc<[u64; 4]>>;
  type NzU130Rc = NonZeroUint<U130, Rc<[u64; 4]>>;
  type NzI130Rc = NonZeroInt<U130, Rc<[u64; 4]>>;

  // FixedHexText
  assert_eq!(
    unsigned_value(U0Box::from_fixed_hex(b"0x").unwrap()),
    BigInt::from(0)
  );
  assert_eq!(
    signed_value(I0Box::from_fixed_hex(b"0x").unwrap()),
    BigInt::from(0)
  );
  assert!(NzU0Box::from_fixed_hex(b"0x").is_err());
  assert!(NzI0Box::from_fixed_hex(b"0x").is_err());

  assert_eq!(
    unsigned_value(U7Box::from_fixed_hex(b"0x7f").unwrap()),
    BigInt::from(127)
  );
  assert!(U7Box::from_fixed_hex(b"0x80").is_err());
  assert_eq!(
    signed_value(I7Box::from_fixed_hex(b"0x40").unwrap()),
    BigInt::from(-64)
  );
  assert_eq!(
    unsigned_value(NzU7Box::from_fixed_hex(b"0x55").unwrap().get()),
    BigInt::from(0x55)
  );
  assert!(NzU7Box::from_fixed_hex(b"0x00").is_err());
  assert_eq!(
    signed_value(NzI7Box::from_fixed_hex(b"0x7f").unwrap().get()),
    BigInt::from(-1)
  );
  assert!(NzI7Box::from_fixed_hex(b"0x00").is_err());

  let hex_u130 = b"0x03ffffffffffffffffffffffffffffffff";
  assert_eq!(
    unsigned_value(U130Rc::from_fixed_hex(hex_u130).unwrap()),
    (BigInt::from(1u8) << 130u32) - 1u8
  );
  assert_eq!(
    unsigned_value(NzU130Rc::from_fixed_hex(hex_u130).unwrap().get()),
    (BigInt::from(1u8) << 130u32) - 1u8
  );
  assert!(NzU130Rc::from_fixed_hex(b"0x0000000000000000000000000000000000").is_err());
  assert_eq!(
    signed_value(NzI130Rc::from_fixed_hex(hex_u130).unwrap().get()),
    BigInt::from(-1)
  );
  assert!(NzI130Rc::from_fixed_hex(b"0x0000000000000000000000000000000000").is_err());

  // OrderedBytes
  assert_eq!(
    unsigned_value(
      OrderedBytes::<U0Box>::try_from_slice(&[])
        .unwrap()
        .into_inner()
    ),
    BigInt::from(0)
  );
  assert_eq!(
    signed_value(
      OrderedBytes::<I0Box>::try_from_slice(&[])
        .unwrap()
        .into_inner()
    ),
    BigInt::from(0)
  );
  assert_eq!(
    OrderedBytes::<NzU0Box>::try_from_slice(&[]),
    Err(DbError::Zero)
  );
  assert_eq!(
    OrderedBytes::<NzI0Box>::try_from_slice(&[]),
    Err(DbError::Zero)
  );

  assert_eq!(
    OrderedBytes::<NzU7Box>::try_from_slice(&[0x00]),
    Err(DbError::Zero)
  );
  assert_eq!(
    OrderedBytes::<NzU7Box>::try_from_slice(&[0x80]),
    Err(DbError::OutOfRange)
  );
  assert_eq!(
    unsigned_value(
      OrderedBytes::<NzU7Box>::try_from_slice(&[0x7f])
        .unwrap()
        .into_inner()
        .get()
    ),
    BigInt::from(127)
  );

  // Ordered signed 7-bit: top bit flipped, so 0 -> 0x80, -64 -> 0x40, -1 -> 0x7f, 63 -> 0xbf.
  assert_eq!(
    OrderedBytes::<NzI7Box>::try_from_slice(&[0x80]),
    Err(DbError::Zero)
  );
  assert_eq!(
    OrderedBytes::<NzI7Box>::try_from_slice(&[0x00]),
    Err(DbError::OutOfRange)
  );
  assert_eq!(
    OrderedBytes::<NzI7Box>::try_from_slice(&[0xc0]),
    Err(DbError::OutOfRange)
  );
  assert_eq!(
    signed_value(
      OrderedBytes::<NzI7Box>::try_from_slice(&[0x40])
        .unwrap()
        .into_inner()
        .get()
    ),
    BigInt::from(-64)
  );
  assert_eq!(
    signed_value(
      OrderedBytes::<NzI7Box>::try_from_slice(&[0xbf])
        .unwrap()
        .into_inner()
        .get()
    ),
    BigInt::from(63)
  );

  // Round-trip wide Rc signed and unsigned non-zero values via OrderedBytes.
  let min_i130 = I130Rc::min_value();
  let mut buf = [0u8; OrderedBytes::<I130Rc>::BYTES];
  OrderedBytes(min_i130.clone()).copy_bytes_to(&mut buf);
  assert_eq!(
    signed_value(
      OrderedBytes::<I130Rc>::try_from_slice(&buf)
        .unwrap()
        .into_inner()
    ),
    -(BigInt::from(1u8) << 129u32)
  );
  assert_eq!(
    signed_value(
      OrderedBytes::<NzI130Rc>::try_from_slice(&buf)
        .unwrap()
        .into_inner()
        .get()
    ),
    -(BigInt::from(1u8) << 129u32)
  );
  let mut zero_ord = [0u8; OrderedBytes::<I130Rc>::BYTES];
  zero_ord[0] = 0x80;
  assert_eq!(
    OrderedBytes::<NzI130Rc>::try_from_slice(&zero_ord),
    Err(DbError::Zero)
  );
  assert_eq!(
    OrderedBytes::<NzI130Rc>::try_from_slice(&[0x80]),
    Err(DbError::Length)
  );
}

#[test]
fn inline_source_rows_are_constant_expressions() {
  type U = Uint<U256, [u64; 4]>;
  type I = Int<U256, [u64; 4]>;

  const BYTES_U: Option<U> = U::checked_from_le_slice(&[0x34, 0x12]);
  const WRAP_I: I = I::wrapping_from_be_slice(&[0xff]);
  const SAT_U: U = U::saturating_from_le_slice(&[0xff; 33]);
  const LIMBS_U: Option<U> = U::checked_from_limbs_slice(&[7, 0, 0, 0]);
  const LIMBS_I: I = I::saturating_from_limbs_slice(&[0, 0, 0, 0, u64::MAX]);
  const FLOAT_U: Result<U, FromFloatError> = U::exact_from_f64(1024.0);
  const FLOAT_I: Result<I, FromFloatError> = I::round_from_f64(-2.5, RoundingMode::HalfEven);

  assert_eq!(BYTES_U.unwrap().to_limbs(), [0x1234, 0, 0, 0]);
  assert_eq!(WRAP_I.to_limbs(), [u64::MAX; 4]);
  assert_eq!(SAT_U, U::MAX);
  assert_eq!(LIMBS_U.unwrap().to_limbs(), [7, 0, 0, 0]);
  assert_eq!(LIMBS_I, I::MIN);
  assert_eq!(FLOAT_U.unwrap().to_limbs(), [1024, 0, 0, 0]);
  assert_eq!(
    FLOAT_I.unwrap().to_limbs(),
    [(-2i64) as u64, u64::MAX, u64::MAX, u64::MAX]
  );
}
