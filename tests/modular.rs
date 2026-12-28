//! Modular and Montgomery arithmetic on inline and heap storages, verified against `num-bigint`.

use core::fmt::Debug;

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;

use karat::{
  ConstMonty, Int, MontyParams, Uint, monty_modulus,
  traits::{FixedInteger, IntegerBytes, ModularOps, MontyModulus, UnsignedMath},
  typenum::{
    U0, U7, U8, U63, U64, U65, U128, U129, U200, U255, U256, U511, U512, U1023, U1024, U2048, U4096,
  },
};
use num_bigint::{BigInt, BigUint, Sign};

fn big_to_unsigned_le(value: &BigUint, byte_len: usize) -> Vec<u8> {
  let mut bytes = value.to_bytes_le();
  bytes.resize(byte_len, 0);
  bytes
}

fn big_to_signed_le(value: &BigInt, byte_len: usize) -> Vec<u8> {
  let mut bytes = value.to_signed_bytes_le();
  let fill = if value.sign() == Sign::Minus {
    0xff
  } else {
    0x00
  };
  bytes.resize(byte_len, fill);
  bytes
}

fn u_from_big<T: FixedInteger + IntegerBytes>(value: &BigUint) -> T {
  let byte_len = (T::BITS as usize).div_ceil(8);
  let bytes = big_to_unsigned_le(value, byte_len);
  T::checked_from_le_slice(&bytes).expect("unsigned value fits width")
}

fn i_from_big<T: FixedInteger + IntegerBytes>(value: &BigInt) -> T {
  let byte_len = (T::BITS as usize).div_ceil(8);
  let bytes = big_to_signed_le(value, byte_len);
  T::checked_from_le_slice(&bytes).expect("signed value fits width")
}

fn u_to_big<T: FixedInteger + IntegerBytes>(value: &T) -> BigUint {
  let mut buf = vec![0u8; (T::BITS as usize).div_ceil(8)];
  value.copy_le_bytes_to(&mut buf);
  BigUint::from_bytes_le(&buf)
}

fn i_to_big<T: FixedInteger + IntegerBytes>(value: &T) -> BigInt {
  let mut buf = vec![0u8; (T::BITS as usize).div_ceil(8)];
  value.copy_le_bytes_to(&mut buf);
  BigInt::from_signed_bytes_le(&buf)
}

fn euclid_mod(a: &BigInt, m: &BigUint) -> BigUint {
  let m_int = BigInt::from(m.clone());
  let rem = a % &m_int;
  let adjusted = if rem.sign() == Sign::Minus {
    rem + &m_int
  } else {
    rem
  };
  adjusted.to_biguint().expect("non-negative residue")
}

fn next_u64(state: &mut u64) -> u64 {
  *state ^= *state << 13;
  *state ^= *state >> 7;
  *state ^= *state << 17;
  *state
}

fn random_biguint(bits: u32, seed: &mut u64) -> BigUint {
  if bits == 0 {
    return BigUint::ZERO;
  }
  let byte_len = (bits as usize).div_ceil(8);
  let mut bytes = vec![0u8; byte_len];
  for chunk in bytes.chunks_mut(8) {
    let w = next_u64(seed).to_le_bytes();
    chunk.copy_from_slice(&w[..chunk.len()]);
  }
  let rem = bits % 8;
  if rem != 0 {
    bytes[byte_len - 1] &= (1u8 << rem) - 1;
  }
  BigUint::from_bytes_le(&bytes)
}

fn uint_samples(bits: u32, seed: &mut u64) -> Vec<BigUint> {
  if bits == 0 {
    return vec![BigUint::ZERO];
  }
  let max = (BigUint::from(1u8) << (bits as usize)) - 1u8;
  let mut out = Vec::new();
  let mut push = |v: BigUint| {
    if v <= max && !out.contains(&v) {
      out.push(v);
    }
  };
  for small in [0u32, 1, 2, 3, 7, 8, 16, 17, 64, 65_537] {
    push(BigUint::from(small));
  }
  push(max.clone());
  if max > BigUint::ZERO {
    push(&max - 1u8);
  }
  if bits >= 2 {
    let top = BigUint::from(1u8) << ((bits - 1) as usize);
    push(&top - 1u8);
    push(top.clone());
    push(&top + 1u8);
  }
  if bits >= 4 {
    let half = BigUint::from(1u8) << ((bits / 2) as usize);
    push(&half - 1u8);
    push(half.clone());
    push(&half + 1u8);
  }
  push(random_biguint(bits, seed));
  out
}

fn mod_samples_uint(bits: u32, limb_bits: u32, seed: &mut u64) -> Vec<BigUint> {
  if bits == 0 {
    return vec![BigUint::ZERO];
  }
  let max = (BigUint::from(1u8) << (bits as usize)) - 1u8;
  let mut out = Vec::new();
  let mut push = |v: BigUint| {
    if v <= max && !out.contains(&v) {
      out.push(v);
    }
  };
  for small in [0u32, 1, 2, 3, 6, 15] {
    push(BigUint::from(small));
  }
  // Power of two, one limb, half width, one limb short, one bit short, full width odd & even.
  if bits >= 2 {
    push(BigUint::from(1u8) << ((bits - 1) as usize));
    let one_bit_short = ((BigUint::from(1u8) << ((bits - 1) as usize)) - 1u8) | BigUint::from(1u8);
    push(one_bit_short);
  }
  if bits > limb_bits {
    let one_limb_short =
      ((BigUint::from(1u8) << ((bits - limb_bits) as usize)) - 1u8) | BigUint::from(1u8);
    push(one_limb_short);
  }
  if bits >= 4 {
    let half = (BigUint::from(1u8) << ((bits / 2) as usize)) | BigUint::from(1u8);
    push(half);
  }
  push(max.clone());
  let mut full_odd = random_biguint(bits, seed) | BigUint::from(1u8);
  if bits >= 1 {
    full_odd |= BigUint::from(1u8) << ((bits - 1) as usize);
  }
  push(full_odd.clone());
  let full_even = (&full_odd >> 2usize) << 2usize;
  push(full_even);
  out
}

fn check_uint_type<T>(limb_bits: u32, seed: u64)
where
  T: FixedInteger + IntegerBytes + ModularOps + UnsignedMath + PartialEq + Debug,
{
  let bits = T::BITS;
  let mut state = seed ^ (bits as u64);
  let mods = mod_samples_uint(bits, limb_bits, &mut state);
  let mut vals = uint_samples(bits, &mut state);
  let thin = cfg!(miri) || bits > 256;
  if thin && vals.len() > 6 {
    vals = vec![
      vals[0].clone(),
      vals[1].clone(),
      vals[2].clone(),
      vals[vals.len() / 2].clone(),
      vals[vals.len() - 2].clone(),
      vals[vals.len() - 1].clone(),
    ];
  }
  let mods = if thin && mods.len() > 6 {
    vec![
      mods[0].clone(),
      mods[1].clone(),
      mods[2].clone(),
      mods[mods.len() - 3].clone(),
      mods[mods.len() - 2].clone(),
      mods[mods.len() - 1].clone(),
    ]
  } else {
    mods
  };
  let radix = BigUint::from(1u8) << (bits as usize);

  for m_big in &mods {
    let m = u_from_big::<T>(m_big);

    // inv_ring
    let inv = m.inv_ring();
    if bits == 0 {
      assert_eq!(inv.as_ref().map(u_to_big), Some(BigUint::ZERO));
    } else if m_big.bit(0) {
      let inv_big = u_to_big(inv.as_ref().expect("odd value has ring inverse"));
      assert_eq!((&inv_big * m_big) % &radix, BigUint::from(1u8));
    } else {
      assert_eq!(inv, None);
    }

    if *m_big == BigUint::ZERO {
      let a = u_from_big::<T>(&vals[0]);
      assert_eq!(a.checked_add_mod(&a, &m), None);
      assert_eq!(a.checked_sub_mod(&a, &m), None);
      assert_eq!(a.checked_neg_mod(&m), None);
      assert_eq!(a.checked_mul_mod(&a, &m), None);
      assert_eq!(a.checked_pow_mod(&a, &m), None);
      assert_eq!(a.checked_mul_redc(&a, &m, 1), None);
      assert_eq!(a.checked_square_redc(&m, 1), None);
      continue;
    }

    // Operand list including modulus neighbours when they fit.
    let mut local_vals = vals.clone();
    let max = &radix - 1u8;
    for candidate in [
      (*m_big > BigUint::ZERO).then(|| m_big - 1u8),
      Some(m_big.clone()),
      Some(m_big + 1u8),
    ]
    .into_iter()
    .flatten()
    {
      if candidate <= max && !local_vals.contains(&candidate) && !thin {
        local_vals.push(candidate);
      }
    }

    // Montgomery inv for odd modulus.
    let mont_inv = if bits > 0 && m_big.bit(0) {
      let low64 = m_big.to_u64_digits().first().copied().unwrap_or(0);
      let inv64 = Uint::<U64>::new(low64)
        .inv_ring()
        .unwrap()
        .wrapping_neg()
        .wrapping_cast::<u64>();
      Some(inv64)
    } else {
      None
    };

    for a_big in &local_vals {
      let a = u_from_big::<T>(a_big);
      let neg_expected = if a_big % m_big == BigUint::ZERO {
        BigUint::ZERO
      } else {
        m_big - (a_big % m_big)
      };
      let neg = a.neg_mod(&m);
      assert_eq!(u_to_big(&neg), neg_expected);
      assert_eq!(a.checked_neg_mod(&m), Some(neg));

      if let Some(inv64) = mont_inv {
        let sq = a.square_redc(&m, inv64);
        let sq_big = u_to_big(&sq);
        assert_eq!((&sq_big * &radix) % m_big, (a_big * a_big) % m_big);
        if a_big < m_big {
          assert!(sq_big < *m_big);
        } else {
          assert!(sq_big < *a_big);
        }
        assert_eq!(a.checked_square_redc(&m, inv64), Some(sq));
        assert_eq!(a.checked_square_redc(&m, inv64 ^ 2), None);
      } else {
        assert_eq!(a.checked_square_redc(&m, 1), None);
      }

      for b_big in &local_vals {
        let b = u_from_big::<T>(b_big);
        let add_expected = (a_big + b_big) % m_big;
        let sub_expected = euclid_mod(
          &(BigInt::from(a_big.clone()) - BigInt::from(b_big.clone())),
          m_big,
        );
        let mul_expected = (a_big * b_big) % m_big;

        let add = a.add_mod(&b, &m);
        assert_eq!(u_to_big(&add), add_expected);
        assert_eq!(a.checked_add_mod(&b, &m), Some(add));

        let sub = a.sub_mod(&b, &m);
        assert_eq!(u_to_big(&sub), sub_expected);
        assert_eq!(a.checked_sub_mod(&b, &m), Some(sub));

        let mul = a.mul_mod(&b, &m);
        assert_eq!(u_to_big(&mul), mul_expected);
        assert_eq!(a.checked_mul_mod(&b, &m), Some(mul));

        if let Some(inv64) = mont_inv {
          let pr = a.mul_redc(&b, &m, inv64);
          let pr_big = u_to_big(&pr);
          assert_eq!((&pr_big * &radix) % m_big, (a_big * b_big) % m_big);
          if a_big < m_big {
            assert!(pr_big < *m_big);
          } else {
            assert!(pr_big < *a_big);
          }
          assert_eq!(a.checked_mul_redc(&b, &m, inv64), Some(pr));
          assert_eq!(a.checked_mul_redc(&b, &m, inv64 ^ 2), None);
        } else {
          assert_eq!(a.checked_mul_redc(&b, &m, 1), None);
        }
      }
    }

    // Power tests across exponent sizes including window cutoffs.
    let mut exps: Vec<BigUint> = Vec::new();
    let mut push_exp = |e: BigUint| {
      if e <= max && !exps.contains(&e) {
        exps.push(e);
      }
    };
    for small in [0u32, 1, 2, 3, 7, 8, 16, 17, 24, 25, 64, 65_537] {
      push_exp(BigUint::from(small));
    }
    for exp_bits in [7u32, 8, 16, 17, 24, 25, 64, 65, 96, 97, 256, 384, 385, 512] {
      if exp_bits <= bits {
        let mut e = random_biguint(exp_bits, &mut state);
        e |= BigUint::from(1u8) << ((exp_bits - 1) as usize);
        push_exp(e);
      }
    }
    push_exp(max.clone());
    if bits >= 1 {
      push_exp(BigUint::from(1u8) << ((bits - 1) as usize));
    }
    let exps = if thin && exps.len() > 7 {
      vec![
        exps[0].clone(),
        exps[1].clone(),
        exps[2].clone(),
        exps[exps.len() / 3].clone(),
        exps[exps.len() / 2].clone(),
        exps[exps.len() - 2].clone(),
        exps[exps.len() - 1].clone(),
      ]
    } else {
      exps
    };
    let bases = if thin && local_vals.len() > 2 {
      vec![
        local_vals[1].clone(),
        local_vals[local_vals.len() - 1].clone(),
      ]
    } else if local_vals.len() > 4 {
      vec![
        local_vals[0].clone(),
        local_vals[1].clone(),
        local_vals[local_vals.len() / 2].clone(),
        local_vals[local_vals.len() - 1].clone(),
      ]
    } else {
      local_vals
    };
    for a_big in &bases {
      let a = u_from_big::<T>(a_big);
      for e_big in &exps {
        let e = u_from_big::<T>(e_big);
        let expected = a_big.modpow(e_big, m_big);
        let got = a.pow_mod(&e, &m);
        assert_eq!(
          u_to_big(&got),
          expected,
          "uint pow_mod failed at bits={bits} a={a_big} e={e_big} m={m_big}"
        );
        assert_eq!(a.checked_pow_mod(&e, &m), Some(got));
      }
    }
  }
}

fn check_int_type<T>(limb_bits: u32, seed: u64)
where
  T: FixedInteger + IntegerBytes + ModularOps + PartialEq + Debug,
{
  let bits = T::BITS;
  let mut state = seed ^ ((bits as u64) << 16);
  if bits == 0 {
    let z = i_from_big::<T>(&BigInt::ZERO);
    assert_eq!(z.checked_add_mod(&z, &z), None);
    assert_eq!(z.checked_sub_mod(&z, &z), None);
    assert_eq!(z.checked_neg_mod(&z), None);
    assert_eq!(z.checked_mul_mod(&z, &z), None);
    assert_eq!(z.checked_pow_mod(&z, &z), None);
    return;
  }
  let half = BigInt::from(1u8) << ((bits - 1) as usize);
  let min = -&half;
  let max = &half - 1u8;

  let mut vals = Vec::new();
  let mut push_val = |v: BigInt| {
    if v >= min && v <= max && !vals.contains(&v) {
      vals.push(v);
    }
  };
  for small in [0i32, 1, -1, 2, -2, 3, -3, 17, -17] {
    push_val(BigInt::from(small));
  }
  push_val(min.clone());
  push_val(&min + 1u8);
  push_val(max.clone());
  push_val(&max - 1u8);
  let r = BigInt::from(random_biguint(bits - 1, &mut state));
  push_val(r.clone());
  push_val(-&r);

  let mut mods = Vec::new();
  let mut push_mod = |m: BigInt| {
    if m >= min && m <= max && !mods.contains(&m) {
      mods.push(m);
    }
  };
  for small in [0i32, 1, -1, 2, -2, 3, -3, 6, -6] {
    push_mod(BigInt::from(small));
  }
  push_mod(min.clone());
  push_mod(&min + 1u8);
  push_mod(max.clone());
  if bits > limb_bits {
    let shorter = BigInt::from(
      ((BigUint::from(1u8) << ((bits - limb_bits) as usize)) - 1u8) | BigUint::from(1u8),
    );
    push_mod(shorter.clone());
    push_mod(-shorter);
  }
  let mut full_odd = random_biguint(bits - 1, &mut state) | BigUint::from(1u8);
  if bits >= 2 {
    full_odd |= BigUint::from(1u8) << ((bits - 2) as usize);
  }
  push_mod(BigInt::from(full_odd.clone()));
  push_mod(-BigInt::from(full_odd));

  let thin = cfg!(miri) || bits > 256;
  let vals = if thin && vals.len() > 6 {
    vec![
      vals[0].clone(),
      vals[1].clone(),
      vals[2].clone(),
      min.clone(),
      max.clone(),
      -&r,
    ]
  } else {
    vals
  };
  let mods = if thin && mods.len() > 6 {
    vec![
      mods[0].clone(),
      mods[1].clone(),
      mods[2].clone(),
      min.clone(),
      max.clone(),
      mods[mods.len() - 1].clone(),
    ]
  } else {
    mods
  };

  let mut pos_exps = Vec::new();
  let mut push_exp = |e: BigInt| {
    if e >= BigInt::ZERO && e <= max && !pos_exps.contains(&e) {
      pos_exps.push(e);
    }
  };
  for small in [0u32, 1, 2, 3, 7, 8, 16, 17, 25, 64, 65_537] {
    push_exp(BigInt::from(small));
  }
  for exp_bits in [8u32, 17, 25, 65, 97, 255, 385, 511] {
    if exp_bits < bits {
      let mut e = random_biguint(exp_bits, &mut state);
      e |= BigUint::from(1u8) << ((exp_bits - 1) as usize);
      push_exp(BigInt::from(e));
    }
  }
  push_exp(max.clone());
  let pos_exps = if thin && pos_exps.len() > 5 {
    vec![
      pos_exps[0].clone(),
      pos_exps[1].clone(),
      pos_exps[pos_exps.len() / 2].clone(),
      pos_exps[pos_exps.len() - 2].clone(),
      pos_exps[pos_exps.len() - 1].clone(),
    ]
  } else {
    pos_exps
  };

  for m_big in &mods {
    let m = i_from_big::<T>(m_big);
    if *m_big == BigInt::ZERO {
      let a = i_from_big::<T>(&vals[0]);
      assert_eq!(a.checked_add_mod(&a, &m), None);
      assert_eq!(a.checked_sub_mod(&a, &m), None);
      assert_eq!(a.checked_neg_mod(&m), None);
      assert_eq!(a.checked_mul_mod(&a, &m), None);
      assert_eq!(a.checked_pow_mod(&a, &m), None);
      continue;
    }
    let m_abs = m_big.magnitude().clone();

    for a_big in &vals {
      let a = i_from_big::<T>(a_big);
      let neg_expected = BigInt::from(euclid_mod(&(-a_big), &m_abs));
      let neg = a.neg_mod(&m);
      assert_eq!(i_to_big(&neg), neg_expected);
      assert_eq!(a.checked_neg_mod(&m), Some(neg));

      for b_big in &vals {
        let b = i_from_big::<T>(b_big);
        let add_expected = BigInt::from(euclid_mod(&(a_big + b_big), &m_abs));
        let sub_expected = BigInt::from(euclid_mod(&(a_big - b_big), &m_abs));
        let mul_expected = BigInt::from(euclid_mod(&(a_big * b_big), &m_abs));

        let add = a.add_mod(&b, &m);
        assert_eq!(i_to_big(&add), add_expected);
        assert_eq!(a.checked_add_mod(&b, &m), Some(add));

        let sub = a.sub_mod(&b, &m);
        assert_eq!(i_to_big(&sub), sub_expected);
        assert_eq!(a.checked_sub_mod(&b, &m), Some(sub));

        let mul = a.mul_mod(&b, &m);
        assert_eq!(i_to_big(&mul), mul_expected);
        assert_eq!(a.checked_mul_mod(&b, &m), Some(mul));
      }

      let a_res = euclid_mod(a_big, &m_abs);
      for e_big in &pos_exps {
        let e = i_from_big::<T>(e_big);
        let e_u = e_big.to_biguint().unwrap();
        let expected = BigInt::from(a_res.modpow(&e_u, &m_abs));
        let got = a.pow_mod(&e, &m);
        assert_eq!(
          i_to_big(&got),
          expected,
          "int pow_mod failed at bits={bits} a={a_big} e={e_big} m={m_big}"
        );
        assert_eq!(a.checked_pow_mod(&e, &m), Some(got));
      }
    }
  }
}

macro_rules! check_storages {
  ($bits:ty, $limb:ty, $n:literal, $seed:expr) => {{
    let limb_bits = <$limb>::BITS;
    check_uint_type::<Uint<$bits, [$limb; $n]>>(limb_bits, $seed);
    check_int_type::<Int<$bits, [$limb; $n]>>(limb_bits, $seed);
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      check_uint_type::<Uint<$bits, Box<[$limb; $n]>>>(limb_bits, $seed + 1);
      check_int_type::<Int<$bits, Box<[$limb; $n]>>>(limb_bits, $seed + 1);
      #[cfg(target_has_atomic = "ptr")]
      {
        check_uint_type::<Uint<$bits, Arc<[$limb; $n]>>>(limb_bits, $seed + 2);
        check_int_type::<Int<$bits, Arc<[$limb; $n]>>>(limb_bits, $seed + 2);
      }
    }
  }};
}

#[test]
fn modular_matches_bigint_across_widths_and_storages() {
  check_storages!(U0, u64, 0, 1);
  check_storages!(U7, u8, 1, 2);
  check_storages!(U8, u8, 1, 3);
  check_storages!(U8, u16, 1, 4);
  check_storages!(U63, u64, 1, 5);
  check_storages!(U64, u32, 2, 6);
  check_storages!(U64, u64, 1, 7);
  check_storages!(U65, u64, 2, 8);
  check_storages!(U65, u16, 6, 9);
  check_storages!(U128, u128, 1, 10);
  check_storages!(U129, u64, 3, 11);
  check_storages!(U200, u64, 4, 12);
  check_storages!(U255, u64, 4, 13);
  check_storages!(U256, u64, 4, 14);
  check_storages!(U256, u32, 8, 15);
  check_storages!(U256, u128, 2, 16);
  check_storages!(U256, u64, 6, 17);
  if !cfg!(miri) {
    check_storages!(U511, u64, 8, 18);
    check_storages!(U512, u64, 8, 19);
    check_storages!(U512, u8, 64, 20);
    check_storages!(U1023, u64, 16, 21);
    check_storages!(U1024, u64, 16, 22);
    check_storages!(U1024, u128, 8, 23);
  }
}

#[test]
fn modular_wide_widths_and_staging_boundaries() {
  if cfg!(miri) {
    return;
  }

  macro_rules! check_wide {
    ($bits:ty, $n:literal, $repr:ty, $seed:expr) => {{
      type U = Uint<$bits, $repr>;
      type I = Int<$bits, $repr>;
      let mut state = $seed;
      let mut m_odd = random_biguint(U::BITS, &mut state) | BigUint::from(1u8);
      m_odd |= BigUint::from(1u8) << ((U::BITS - 1) as usize);
      let m_even = (&m_odd >> 3usize) << 3usize;
      let a_big = random_biguint(U::BITS, &mut state);
      let b_big = random_biguint(U::BITS, &mut state);
      let e_big = BigUint::from(65_537u32);
      let a = u_from_big::<U>(&a_big);
      let b = u_from_big::<U>(&b_big);
      let e = u_from_big::<U>(&e_big);
      let radix = BigUint::from(1u8) << (U::BITS as usize);
      for m_big in [&m_odd, &m_even] {
        let m = u_from_big::<U>(m_big);
        assert_eq!(u_to_big(&a.add_mod(&b, &m)), (&a_big + &b_big) % m_big);
        assert_eq!(
          u_to_big(&a.sub_mod(&b, &m)),
          euclid_mod(
            &(BigInt::from(a_big.clone()) - BigInt::from(b_big.clone())),
            m_big
          )
        );
        assert_eq!(u_to_big(&a.mul_mod(&b, &m)), (&a_big * &b_big) % m_big);
        assert_eq!(u_to_big(&a.pow_mod(&e, &m)), a_big.modpow(&e_big, m_big));
        let neg_expected = if &a_big % m_big == BigUint::ZERO {
          BigUint::ZERO
        } else {
          m_big - (&a_big % m_big)
        };
        assert_eq!(u_to_big(&a.neg_mod(&m)), neg_expected);
      }
      let m = u_from_big::<U>(&m_odd);
      let inv_ring = m.inv_ring().unwrap();
      assert_eq!((u_to_big(&inv_ring) * &m_odd) % &radix, BigUint::from(1u8));
      let low64 = m_odd.to_u64_digits()[0];
      let inv64 = Uint::<U64>::new(low64)
        .inv_ring()
        .unwrap()
        .wrapping_neg()
        .wrapping_cast::<u64>();
      let pr = a.mul_redc(&b, &m, inv64);
      assert_eq!(
        (u_to_big(&pr) * &radix) % &m_odd,
        (&a_big * &b_big) % &m_odd
      );
      let sq = a.square_redc(&m, inv64);
      assert_eq!(
        (u_to_big(&sq) * &radix) % &m_odd,
        (&a_big * &a_big) % &m_odd
      );

      let sa_big = -BigInt::from(random_biguint(I::BITS - 1, &mut state));
      let sb_big = BigInt::from(random_biguint(I::BITS - 1, &mut state));
      let sm_big = -BigInt::from(random_biguint(I::BITS - 1, &mut state) | BigUint::from(1u8));
      let se_big = BigInt::from(65_537u32);
      let sa = i_from_big::<I>(&sa_big);
      let sb = i_from_big::<I>(&sb_big);
      let sm = i_from_big::<I>(&sm_big);
      let se = i_from_big::<I>(&se_big);
      let sm_abs = sm_big.magnitude().clone();
      assert_eq!(
        i_to_big(&sa.add_mod(&sb, &sm)),
        BigInt::from(euclid_mod(&(&sa_big + &sb_big), &sm_abs))
      );
      assert_eq!(
        i_to_big(&sa.sub_mod(&sb, &sm)),
        BigInt::from(euclid_mod(&(&sa_big - &sb_big), &sm_abs))
      );
      assert_eq!(
        i_to_big(&sa.neg_mod(&sm)),
        BigInt::from(euclid_mod(&(-&sa_big), &sm_abs))
      );
      assert_eq!(
        i_to_big(&sa.mul_mod(&sb, &sm)),
        BigInt::from(euclid_mod(&(&sa_big * &sb_big), &sm_abs))
      );
      let sa_res = euclid_mod(&sa_big, &sm_abs);
      assert_eq!(
        i_to_big(&sa.pow_mod(&se, &sm)),
        BigInt::from(sa_res.modpow(&e_big, &sm_abs))
      );
    }};
  }

  check_wide!(U2048, 32, [u64; 32], 30u64);
  check_wide!(U4096, 64, [u64; 64], 31u64);
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    check_wide!(U2048, 32, Box<[u64; 32]>, 32u64);
    check_wide!(U4096, 64, Box<[u64; 64]>, 33u64);
    #[cfg(target_has_atomic = "ptr")]
    {
      check_wide!(U2048, 32, Arc<[u64; 32]>, 34u64);
      check_wide!(U4096, 64, Arc<[u64; 64]>, 35u64);
    }
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    // Physical sizes around the 256-byte and 512-byte staging caps.
    macro_rules! check_bytes {
      ($n:literal) => {{
        type B = Uint<U2048, Box<[u8; $n]>>;
        let m = B::checked_from_le_slice(&[0x73u8; 256]).unwrap();
        let a = B::checked_from_le_slice(&[0x41u8; 256]).unwrap();
        let b = B::checked_from_le_slice(&[0x29u8; 256]).unwrap();
        let e = B::checked_from_le_slice(&[0x01, 0x00, 0x01]).unwrap();
        let mb = u_to_big(&m);
        let ab = u_to_big(&a);
        let bb = u_to_big(&b);
        let eb = u_to_big(&e);
        assert_eq!(u_to_big(&a.add_mod(&b, &m)), (&ab + &bb) % &mb);
        assert_eq!(u_to_big(&a.mul_mod(&b, &m)), (&ab * &bb) % &mb);
        assert_eq!(u_to_big(&a.pow_mod(&e, &m)), ab.modpow(&eb, &mb));
        let inv = m.inv_ring().unwrap();
        let radix = BigUint::from(1u8) << 2048usize;
        assert_eq!((u_to_big(&inv) * &mb) % &radix, BigUint::from(1u8));
      }};
    }
    check_bytes!(256);
    check_bytes!(257);
    check_bytes!(511);
    check_bytes!(512);
    check_bytes!(513);

    type B255 = Uint<U256, Box<[u8; 255]>>;
    let mut m_bytes = [0x55u8; 32];
    m_bytes[0] |= 1;
    let m = B255::checked_from_le_slice(&m_bytes).unwrap();
    let a = B255::checked_from_le_slice(&[0x33u8; 32]).unwrap();
    let b = B255::checked_from_le_slice(&[0x19u8; 32]).unwrap();
    assert_eq!(
      u_to_big(&a.mul_mod(&b, &m)),
      (u_to_big(&a) * u_to_big(&b)) % u_to_big(&m)
    );
  }
}

monty_modulus!(
  TestMod256,
  Uint<U256>,
  Uint::<U256>::from_limbs([
    0xef01_2345_6789_abcf,
    0x0123_4567_89ab_cdef,
    0x0123_4567_89ab_cdef,
    0xc701_2345_6789_abcd,
  ])
);

monty_modulus!(
  TestMod512,
  Uint<U512>,
  Uint::<U512>::from_limbs([
    0xef01_2345_6789_abcf,
    0x0123_4567_89ab_cdef,
    0x0123_4567_89ab_cdef,
    0x0123_4567_89ab_cdef,
    0x0123_4567_89ab_cdef,
    0x0123_4567_89ab_cdef,
    0x0123_4567_89ab_cdef,
    0xc701_2345_6789_abcd,
  ])
);

const CONST_MONTY_256_POW: Uint<U256> =
  ConstMonty::<TestMod256, Uint<U256>>::from_uint(&Uint::<U256>::from_limbs([3, 5, 7, 9]))
    .pow_le_words(&[
      0x1111_2222_3333_4445,
      0x5555_6666_7777_8889,
      0x9999_aaaa_bbbb_cccd,
    ])
    .to_uint();

#[test]
fn monty_windowed_pow_matches_pow_mod_and_bigint() {
  let mut state = 0x51a7_e000_0000_0001u64;

  macro_rules! check_monty_width {
    ($bits:ty, $n:literal) => {{
      type U = Uint<$bits, [u64; $n]>;
      let mut m_big = random_biguint(U::BITS, &mut state) | BigUint::from(1u8);
      m_big |= BigUint::from(1u8) << ((U::BITS - 1) as usize);
      let m = u_from_big::<U>(&m_big);
      let a_big = random_biguint(U::BITS, &mut state) % &m_big;
      let a = u_from_big::<U>(&a_big);
      let params = MontyParams::<U>::new(m);
      let encoded = params.encode(&a);

      for exp_bits in [0u32, 1, 17, 64, 65, 80, 96, 97, 256, 384, 385, 512, 1024] {
        if exp_bits > U::BITS {
          continue;
        }
        let e_big = if exp_bits == 0 {
          BigUint::ZERO
        } else {
          random_biguint(exp_bits, &mut state) | (BigUint::from(1u8) << ((exp_bits - 1) as usize))
        };
        let e = u_from_big::<U>(&e_big);
        let expected = a_big.modpow(&e_big, &m_big);

        let via_pow = encoded.pow(&e).to_uint();
        assert_eq!(u_to_big(&via_pow), expected);

        let words = e_big.to_u64_digits();
        let via_words = encoded.pow_le_words(&words).to_uint();
        assert_eq!(u_to_big(&via_words), expected);

        let via_pow_mod = a.pow_mod(&e, &m);
        assert_eq!(u_to_big(&via_pow_mod), expected);
      }
    }};
  }

  check_monty_width!(U64, 1);
  check_monty_width!(U128, 2);
  check_monty_width!(U256, 4);
  if !cfg!(miri) {
    check_monty_width!(U512, 8);
    check_monty_width!(U1024, 16);
  }

  // ConstMonty pow & pow_le_words at 256 and 512 bits (including const evaluation).
  type Cm256 = ConstMonty<TestMod256, Uint<U256>>;
  let mod256 = <TestMod256 as MontyModulus<Uint<U256>>>::PARAMS.modulus();
  let const_base = Uint::<U256>::from_limbs([3, 5, 7, 9]);
  let const_exp = Uint::<U256>::from_limbs([
    0x1111_2222_3333_4445,
    0x5555_6666_7777_8889,
    0x9999_aaaa_bbbb_cccd,
    0,
  ]);
  assert_eq!(CONST_MONTY_256_POW, const_base.pow_mod(&const_exp, mod256));

  let base256 = u_from_big::<Uint<U256>>(&random_biguint(255, &mut state));
  let exp256_big = random_biguint(256, &mut state) | (BigUint::from(1u8) << 255usize);
  let exp256 = u_from_big::<Uint<U256>>(&exp256_big);
  let cm256 = Cm256::from_uint(&base256);
  assert_eq!(
    cm256.pow(&exp256).to_uint(),
    base256.pow_mod(&exp256, mod256)
  );
  assert_eq!(
    cm256.pow_le_words(&exp256_big.to_u64_digits()).to_uint(),
    base256.pow_mod(&exp256, mod256)
  );

  if !cfg!(miri) {
    type Cm512 = ConstMonty<TestMod512, Uint<U512>>;
    let mod512 = <TestMod512 as MontyModulus<Uint<U512>>>::PARAMS.modulus();
    let base512 = u_from_big::<Uint<U512>>(&random_biguint(511, &mut state));
    let exp512_big = random_biguint(512, &mut state) | (BigUint::from(1u8) << 511usize);
    let exp512 = u_from_big::<Uint<U512>>(&exp512_big);
    let cm512 = Cm512::from_uint(&base512);
    assert_eq!(
      cm512.pow(&exp512).to_uint(),
      base512.pow_mod(&exp512, mod512)
    );
    assert_eq!(
      cm512.pow_le_words(&exp512_big.to_u64_digits()).to_uint(),
      base512.pow_mod(&exp512, mod512)
    );
  }
}
