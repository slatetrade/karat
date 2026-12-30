//! Checked, strict, forwarded, exact-division, next-multiple, lcm, inverse, negative-exponent
//! modular power, parsing, and fallible-byte results on wide inline and heap storages, verified
//! against `num-bigint`.

use core::{
  fmt::Debug,
  ops::{Add, Mul, Neg, Sub},
  str::FromStr,
};
#[cfg(any(feature = "std", feature = "alloc"))]
use std::rc::Rc;
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
use std::{
  hint::black_box,
  panic::{AssertUnwindSafe, catch_unwind},
};

use karat::{
  Int, NonZeroInt, NonZeroUint, Uint,
  traits::{
    CheckedOps, FixedInteger, FixedNonZero, IntegerBytes, IntegerMath, IntegerOne, ModularOps,
    OverflowingOps, StrictOps, UnsignedDigits,
  },
  typenum::{Diff, Sum, U3, U61, U64, U130, U4096, U8192, U65536},
};
use num_bigint::{BigInt, BigUint, Sign};
use num_integer::Integer;

type U4160 = Sum<U4096, U64>;
type U4157 = Sum<U4096, U61>;
type U8189 = Diff<U8192, U3>;

fn overflow_checks_enabled() -> bool {
  catch_unwind(|| black_box(u8::MAX) + black_box(1u8)).is_err()
}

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

fn u_from_big<U: FixedInteger + IntegerBytes>(value: &BigUint) -> U {
  let bytes = big_to_unsigned_le(value, (U::BITS as usize).div_ceil(8));
  U::checked_from_le_slice(&bytes).expect("unsigned value fits width")
}

fn i_from_big<I: FixedInteger + IntegerBytes>(value: &BigInt) -> I {
  let bytes = big_to_signed_le(value, (I::BITS as usize).div_ceil(8));
  I::checked_from_le_slice(&bytes).expect("signed value fits width")
}

fn u_to_big<U: FixedInteger + IntegerBytes>(value: &U) -> BigUint {
  let mut buf = vec![0u8; (U::BITS as usize).div_ceil(8)];
  value.copy_le_bytes_to(&mut buf);
  BigUint::from_bytes_le(&buf)
}

fn i_to_big<I: FixedInteger + IntegerBytes>(value: &I) -> BigInt {
  let mut buf = vec![0u8; (I::BITS as usize).div_ceil(8)];
  value.copy_le_bytes_to(&mut buf);
  BigInt::from_signed_bytes_le(&buf)
}

fn big_mod_inv(a: &BigInt, m: &BigUint) -> Option<BigUint> {
  if *m == BigUint::from(1u8) {
    return Some(BigUint::ZERO);
  }
  let m_int = BigInt::from(m.clone());
  let mut r = a % &m_int;
  if r.sign() == Sign::Minus {
    r += &m_int;
  }
  let ext = Integer::extended_gcd(&r, &m_int);
  if ext.gcd != BigInt::from(1u8) {
    return None;
  }
  let mut x = ext.x % &m_int;
  if x.sign() == Sign::Minus {
    x += &m_int;
  }
  Some(x.to_biguint().expect("nonnegative inverse"))
}

fn big_next_multiple_signed(a: &BigInt, b: &BigInt) -> BigInt {
  let r = a % b;
  if r == BigInt::ZERO {
    a.clone()
  } else if (a.sign() == Sign::Minus) == (b.sign() == Sign::Minus) {
    a + (b - r)
  } else {
    a - r
  }
}

fn check_uint<U, NzU>(wide_heavy: bool)
where
  U: FixedInteger
    + IntegerOne
    + IntegerBytes
    + CheckedOps
    + OverflowingOps
    + StrictOps
    + IntegerMath<Magnitude = U>
    + ModularOps
    + UnsignedDigits
    + FromStr<Err = core::num::ParseIntError>
    + PartialEq
    + Debug,
  for<'a> &'a U: Add<&'a U, Output = U> + Sub<&'a U, Output = U> + Mul<&'a U, Output = U>,
  NzU: FixedNonZero<Integer = U> + FromStr<Err = core::num::ParseIntError> + PartialEq + Debug,
{
  let bits = U::BITS;
  let checked_ops = overflow_checks_enabled();
  let modulus = BigUint::from(1u8) << (bits as usize);
  let max_big = &modulus - 1u8;
  let zero = U::zero();
  let one = U::one();
  let max = U::max_value();

  // 1. Checked/strict/borrowed add, sub, neg: exact boundaries and overflowing parity.
  let add_pairs: Vec<(BigUint, BigUint)> = vec![
    (BigUint::ZERO, BigUint::ZERO),
    (max_big.clone(), BigUint::ZERO),
    (&max_big - 1u8, BigUint::from(1u8)),
    (max_big.clone(), BigUint::from(1u8)),
    (&max_big - 1u8, BigUint::from(2u8)),
    (max_big.clone(), max_big.clone()),
    (
      BigUint::from(1u8) << ((bits - 1) as usize),
      (BigUint::from(1u8) << ((bits - 1) as usize)) - 1u8,
    ),
    (
      BigUint::from(1u8) << ((bits - 1) as usize),
      BigUint::from(1u8) << ((bits - 1) as usize),
    ),
  ];

  for (a_b, b_b) in &add_pairs {
    let a = u_from_big::<U>(a_b);
    let b = u_from_big::<U>(b_b);
    let sum_b = a_b + b_b;
    let sum_over = sum_b >= modulus;
    let (ov_v, ov_f) = a.overflowing_add(&b);
    let ch = a.checked_add(&b);
    assert_eq!(ov_f, sum_over, "U{bits} overflowing_add flag");
    assert_eq!(ch.is_none(), ov_f, "U{bits} checked_add parity");
    assert_eq!(u_to_big(&ov_v), &sum_b % &modulus);
    if !sum_over {
      assert_eq!(ch.as_ref().unwrap(), &ov_v);
      assert_eq!(a.strict_add(&b), ov_v);
      assert_eq!(&a + &b, ov_v);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| a.strict_add(&b))).is_err());
      let op = catch_unwind(AssertUnwindSafe(|| &a + &b));
      assert_eq!(op.is_err(), checked_ops);
      if let Ok(v) = op {
        assert_eq!(v, ov_v);
      }
    }

    let sub_over = a_b < b_b;
    let (ov_v, ov_f) = a.overflowing_sub(&b);
    let ch = a.checked_sub(&b);
    assert_eq!(ov_f, sub_over, "U{bits} overflowing_sub flag");
    assert_eq!(ch.is_none(), ov_f, "U{bits} checked_sub parity");
    let expected_sub = if sub_over {
      &modulus + a_b - b_b
    } else {
      a_b - b_b
    };
    assert_eq!(u_to_big(&ov_v), expected_sub);
    if !sub_over {
      assert_eq!(ch.as_ref().unwrap(), &ov_v);
      assert_eq!(a.strict_sub(&b), ov_v);
      assert_eq!(&a - &b, ov_v);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| a.strict_sub(&b))).is_err());
      let op = catch_unwind(AssertUnwindSafe(|| &a - &b));
      assert_eq!(op.is_err(), checked_ops);
      if let Ok(v) = op {
        assert_eq!(v, ov_v);
      }
    }
  }

  for a_b in [BigUint::ZERO, BigUint::from(1u8), max_big.clone()] {
    let a = u_from_big::<U>(&a_b);
    let (ov_v, ov_f) = a.overflowing_neg();
    let ch = a.checked_neg();
    assert_eq!(ov_f, a_b != BigUint::ZERO);
    assert_eq!(ch.is_none(), ov_f);
    if !ov_f {
      assert_eq!(ch.unwrap(), ov_v);
      assert_eq!(a.strict_neg(), ov_v);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| a.strict_neg())).is_err());
    }
  }

  // 2. Checked/strict/borrowed mul: s <= bits, s >= bits + 2, and s == bits + 1 on BOTH sides!
  let k_hi = (bits / 2 + 1) as usize;
  let k_lo = (bits / 2 - 1) as usize;
  let mut mul_pairs: Vec<(BigUint, BigUint)> = vec![
    (BigUint::ZERO, max_big.clone()),
    (BigUint::from(1u8), max_big.clone()),
    (max_big.clone(), BigUint::from(2u8)),
    // s <= bits (fits directly)
    (
      (BigUint::from(1u8) << ((bits / 2) as usize)) - 1u8,
      (BigUint::from(1u8) << ((bits - bits / 2) as usize)) - 1u8,
    ),
    // s == bits + 1, FITS: (2^k_hi + 1) * (2^(bits - k_hi) - 1) < 2^bits since k_hi > bits / 2
    (
      (BigUint::from(1u8) << k_hi) + 1u8,
      (BigUint::from(1u8) << (bits as usize - k_hi)) - 1u8,
    ),
    // s == bits + 1, FITS: 2^k_hi * (2^(bits - k_hi) - 1) = 2^bits - 2^k_hi
    (
      BigUint::from(1u8) << k_hi,
      (BigUint::from(1u8) << (bits as usize - k_hi)) - 1u8,
    ),
    // s == bits + 1, OVERFLOWS: (2^k_lo + 1) * (2^(bits - k_lo) - 1) >= 2^bits since k_lo < bits/2
    (
      (BigUint::from(1u8) << k_lo) + 1u8,
      (BigUint::from(1u8) << (bits as usize - k_lo)) - 1u8,
    ),
    // s == bits + 1, OVERFLOWS: (3 * 2^(k_hi - 1)) * (2^(bits - k_hi) - 1) ~ 1.5 * 2^bits
    (
      BigUint::from(3u8) << (k_hi - 1),
      (BigUint::from(1u8) << (bits as usize - k_hi)) - 1u8,
    ),
    // s == bits + 2, OVERFLOWS by length
    (
      BigUint::from(1u8) << k_hi,
      BigUint::from(1u8) << (bits as usize - k_hi),
    ),
  ];
  if bits >= 64 {
    // s == bits + 1 exact boundary: (2^(bits-1) + 1) * 2 overflows, (2^(bits-1) - 1) * 2 fits
    mul_pairs.push((
      (BigUint::from(1u8) << ((bits - 1) as usize)) - 1u8,
      BigUint::from(2u8),
    ));
    mul_pairs.push((
      (BigUint::from(1u8) << ((bits - 1) as usize)) + 1u8,
      BigUint::from(2u8),
    ));
  }

  for (a_b, b_b) in &mul_pairs {
    let a = u_from_big::<U>(a_b);
    let b = u_from_big::<U>(b_b);
    let prod_b = a_b * b_b;
    let over = prod_b >= modulus;
    let (ov_v, ov_f) = a.overflowing_mul(&b);
    let ch = a.checked_mul(&b);
    assert_eq!(ov_f, over, "U{bits} overflowing_mul flag");
    assert_eq!(ch.is_none(), ov_f, "U{bits} checked_mul parity");
    assert_eq!(u_to_big(&ov_v), &prod_b % &modulus);
    if !over {
      assert_eq!(ch.as_ref().unwrap(), &ov_v);
      assert_eq!(a.strict_mul(&b), ov_v);
      assert_eq!(&a * &b, ov_v);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| a.strict_mul(&b))).is_err());
      let op = catch_unwind(AssertUnwindSafe(|| &a * &b));
      assert_eq!(op.is_err(), checked_ops);
      if let Ok(v) = op {
        assert_eq!(v, ov_v);
      }
    }
  }

  // 3. Checked/strict/forwarded pow: fits, overflows, exact boundary sqrt(2^bits) and cube root.
  let sq_fit = (BigUint::from(1u8) << ((bits / 2) as usize)) - 1u8;
  let sq_over = BigUint::from(1u8) << ((bits / 2 + (bits & 1)) as usize);
  let cube_fit = (BigUint::from(1u8) << ((bits / 3) as usize)) - 1u8;
  let cube_over = BigUint::from(1u8) << ((bits / 3 + 1) as usize);
  let pow_cases: Vec<(BigUint, u32)> = vec![
    (BigUint::ZERO, 0),
    (BigUint::ZERO, 5),
    (BigUint::from(1u8), 99),
    (BigUint::from(2u8), bits - 1),
    (BigUint::from(2u8), bits),
    (BigUint::from(3u8), 5),
    (sq_fit, 2),
    (sq_over, 2),
    (cube_fit, 3),
    (cube_over, 3),
    (max_big.clone(), 1),
    (max_big.clone(), 2),
  ];

  for (base_b, exp) in &pow_cases {
    let base = u_from_big::<U>(base_b);
    let (ov_v, ov_f) = base.overflowing_pow(*exp);
    let ch = base.checked_pow(*exp);
    assert_eq!(ch.is_none(), ov_f, "U{bits} checked_pow parity exp={exp}");
    if *exp <= 5 {
      let exact = base_b.pow(*exp);
      assert_eq!(ov_f, exact >= modulus, "U{bits} pow overflow exp={exp}");
      assert_eq!(u_to_big(&ov_v), &exact % &modulus);
    }
    if !ov_f {
      assert_eq!(ch.as_ref().unwrap(), &ov_v);
      assert_eq!(base.strict_pow(*exp), ov_v);
      assert_eq!(base.pow(*exp), ov_v);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| base.strict_pow(*exp))).is_err());
      let op = catch_unwind(AssertUnwindSafe(|| base.pow(*exp)));
      assert_eq!(op.is_err(), checked_ops);
      if let Ok(v) = op {
        assert_eq!(v, ov_v);
      }
    }
  }

  // 4. Exact division and next multiple: Word, Estimate, Long; exact and remainder == 1.
  let d_word = BigUint::from(7u8);
  let d_long = (BigUint::from(1u8) << ((bits / 2) as usize)) + 13u8;
  let d_est = (BigUint::from(1u8) << ((bits - 3) as usize)) + 29u8;
  let q_long = (BigUint::from(1u8) << ((bits / 2 - 2) as usize)) + 5u8;

  for (num_b, den_b) in [
    (BigUint::ZERO, d_long.clone()),
    (BigUint::from(1u8), d_long.clone()),
    (&q_long * &d_word, d_word.clone()),
    (&q_long * &d_word + 1u8, d_word.clone()),
    (&d_est * 5u8, d_est.clone()),
    (&d_est * 5u8 + 1u8, d_est.clone()),
    (&q_long * &d_long, d_long.clone()),
    (&q_long * &d_long + 1u8, d_long.clone()),
    (max_big.clone(), d_word.clone()),
    (max_big.clone(), d_long.clone()),
    (max_big.clone(), d_est.clone()),
  ] {
    if num_b > max_big || den_b > max_big {
      continue;
    }
    let num = u_from_big::<U>(&num_b);
    let den = u_from_big::<U>(&den_b);
    let exact = if (&num_b % &den_b) == BigUint::ZERO {
      Some(&num_b / &den_b)
    } else {
      None
    };
    let got_ch = num.checked_div_exact(&den);
    let got_de = num.div_exact(&den);
    assert_eq!(got_ch, got_de);
    assert_eq!(got_ch.as_ref().map(u_to_big), exact, "U{bits} div_exact");

    let rem = &num_b % &den_b;
    let next_b = if rem == BigUint::ZERO {
      num_b.clone()
    } else {
      &num_b + (&den_b - rem)
    };
    let got_nm = num.checked_next_multiple_of(&den);
    if next_b < modulus {
      assert_eq!(u_to_big(got_nm.as_ref().unwrap()), next_b);
      assert_eq!(u_to_big(&num.next_multiple_of(&den)), next_b);
    } else {
      assert!(got_nm.is_none(), "U{bits} next_multiple_of overflow");
      let op = catch_unwind(AssertUnwindSafe(|| num.next_multiple_of(&den)));
      assert_eq!(op.is_err(), checked_ops);
    }
  }
  assert!(max.checked_div_exact(&zero).is_none());
  assert!(catch_unwind(AssertUnwindSafe(|| max.div_exact(&zero))).is_err());
  assert!(max.checked_next_multiple_of(&zero).is_none());
  assert!(catch_unwind(AssertUnwindSafe(|| max.next_multiple_of(&zero))).is_err());

  // 5. checked_lcm and inv_mod / checked_inv_mod.
  if wide_heavy {
    let lcm_g = BigUint::from(15u8);
    let lcm_a = &lcm_g * ((BigUint::from(1u8) << ((bits / 2 - 4) as usize)) + 1u8);
    let lcm_b = &lcm_g * ((BigUint::from(1u8) << ((bits / 2 - 4) as usize)) + 2u8);
    for (a_b, b_b) in [
      (BigUint::ZERO, lcm_a.clone()),
      (lcm_a.clone(), BigUint::from(1u8)),
      (lcm_a.clone(), lcm_b.clone()),
      (max_big.clone(), BigUint::from(2u8)),
      (&max_big - 1u8, BigUint::from(3u8)),
    ] {
      let a = u_from_big::<U>(&a_b);
      let b = u_from_big::<U>(&b_b);
      let exact = Integer::lcm(&a_b, &b_b);
      let got = a.checked_lcm(&b);
      if exact < modulus {
        assert_eq!(
          u_to_big(got.as_ref().unwrap()),
          exact,
          "U{bits} checked_lcm"
        );
        assert_eq!(u_to_big(&a.lcm(&b)), exact);
      } else {
        assert!(got.is_none(), "U{bits} checked_lcm overflow");
      }
    }

    let m_cop = (BigUint::from(1u8) << ((bits - 2) as usize)) + 9u8;
    let a_cop = (BigUint::from(1u8) << ((bits - 3) as usize)) + 5u8;
    let m_fac = BigUint::from(3u8) * ((BigUint::from(1u8) << ((bits - 4) as usize)) + 1u8);
    let a_fac = BigUint::from(3u8) * ((BigUint::from(1u8) << ((bits - 5) as usize)) + 5u8);
    for (a_b, m_b) in [
      (BigUint::from(5u8), BigUint::from(1u8)),
      (a_cop, m_cop),
      (a_fac, m_fac),
    ] {
      let a = u_from_big::<U>(&a_b);
      let m = u_from_big::<U>(&m_b);
      let expected = big_mod_inv(&BigInt::from(a_b), &m_b);
      assert_eq!(a.inv_mod(&m).as_ref().map(u_to_big), expected);
      assert_eq!(a.checked_inv_mod(&m).as_ref().map(u_to_big), expected);
    }
    assert!(one.checked_inv_mod(&zero).is_none());
    assert!(catch_unwind(AssertUnwindSafe(|| one.inv_mod(&zero))).is_err());
  }

  // 6. Parsers: from_str_radix (2, 10, 16, 36), FromStr, NonZero, radix slices, base iterators.
  let max_plus_one = &max_big + 1u8;
  for radix in [2u32, 10, 16, 36] {
    let s_max = max_big.to_str_radix(radix);
    let s_over = max_plus_one.to_str_radix(radix);
    let parsed = U::from_str_radix(&s_max, radix).expect("MAX parses");
    assert_eq!(parsed, max);
    assert_eq!(
      NzU::from_str_radix(&s_max, radix)
        .expect("NonZero MAX")
        .get(),
      max
    );
    assert_eq!(U::from_str_radix("0", radix).expect("zero parses"), zero);
    assert_eq!(
      NzU::from_str_radix("0", radix).unwrap_err().kind(),
      &core::num::IntErrorKind::Zero
    );
    assert_eq!(
      U::from_str_radix(&s_over, radix).unwrap_err().kind(),
      &core::num::IntErrorKind::PosOverflow
    );
    // Bad digit at the first and at the last position.
    let bad_first = format!("!{s_max}");
    let bad_last = format!("{s_max}!");
    assert_eq!(
      U::from_str_radix(&bad_first, radix).unwrap_err().kind(),
      &core::num::IntErrorKind::InvalidDigit
    );
    assert_eq!(
      U::from_str_radix(&bad_last, radix).unwrap_err().kind(),
      &core::num::IntErrorKind::InvalidDigit
    );
    assert_eq!(
      NzU::from_str_radix(&bad_last, radix).unwrap_err().kind(),
      &core::num::IntErrorKind::InvalidDigit
    );
  }
  assert_eq!(max_big.to_string().parse::<U>().unwrap(), max);
  assert_eq!(max_big.to_string().parse::<NzU>().unwrap().get(), max);
  assert_eq!(
    "0".parse::<NzU>().unwrap_err().kind(),
    &core::num::IntErrorKind::Zero
  );

  for radix in [2u32, 10, 16, 256] {
    let be_max = max_big.to_radix_be(radix);
    let le_max = max_big.to_radix_le(radix);
    let be_over = max_plus_one.to_radix_be(radix);
    let le_over = max_plus_one.to_radix_le(radix);
    assert_eq!(U::checked_from_radix_be(&be_max, radix), Some(max.clone()));
    assert_eq!(U::checked_from_radix_le(&le_max, radix), Some(max.clone()));
    assert!(U::checked_from_radix_be(&be_over, radix).is_none());
    assert!(U::checked_from_radix_le(&le_over, radix).is_none());
    if radix < 256 {
      let mut bad_first = be_max.clone();
      bad_first[0] = radix as u8;
      assert!(U::checked_from_radix_be(&bad_first, radix).is_none());
      let mut bad_last = be_max.clone();
      *bad_last.last_mut().unwrap() = radix as u8;
      assert!(U::checked_from_radix_be(&bad_last, radix).is_none());
    }
  }

  for base in [2u64, 10, 256] {
    let be_max: Vec<u64> = max_big
      .to_radix_be(base as u32)
      .into_iter()
      .map(u64::from)
      .collect();
    let le_max: Vec<u64> = max_big
      .to_radix_le(base as u32)
      .into_iter()
      .map(u64::from)
      .collect();
    let be_over: Vec<u64> = max_plus_one
      .to_radix_be(base as u32)
      .into_iter()
      .map(u64::from)
      .collect();
    let le_over: Vec<u64> = max_plus_one
      .to_radix_le(base as u32)
      .into_iter()
      .map(u64::from)
      .collect();
    assert_eq!(
      U::checked_from_base_be(be_max.clone(), base),
      Some(max.clone())
    );
    assert_eq!(
      U::checked_from_base_le(le_max.clone(), base),
      Some(max.clone())
    );
    assert!(U::checked_from_base_be(be_over, base).is_none());
    assert!(U::checked_from_base_le(le_over, base).is_none());
    let mut bad = be_max;
    *bad.last_mut().unwrap() = base;
    assert!(U::checked_from_base_be(bad, base).is_none());
  }
}

fn check_int<U, I, NzI>(wide_heavy: bool)
where
  U: FixedInteger + IntegerBytes + PartialEq + Debug,
  I: FixedInteger
    + IntegerOne
    + IntegerBytes
    + CheckedOps
    + OverflowingOps
    + StrictOps
    + IntegerMath<Magnitude = U>
    + ModularOps
    + FromStr<Err = core::num::ParseIntError>
    + PartialEq
    + Debug,
  for<'a> &'a I:
    Add<&'a I, Output = I> + Sub<&'a I, Output = I> + Mul<&'a I, Output = I> + Neg<Output = I>,
  NzI: FixedNonZero<Integer = I> + FromStr<Err = core::num::ParseIntError> + PartialEq + Debug,
  for<'a> &'a NzI: Neg<Output = NzI>,
{
  let bits = I::BITS;
  let checked_ops = overflow_checks_enabled();
  let half = BigInt::from(1u8) << ((bits - 1) as usize);
  let min_b = -&half;
  let max_b = &half - 1u8;
  let modulus = &half << 1usize;
  let zero = I::zero();
  let one = I::one();
  let min = I::min_value();
  let max = I::max_value();
  let minus_one = i_from_big::<I>(&BigInt::from(-1i8));

  let wrap_signed = |v: &BigInt| -> BigInt {
    let mut r = v % &modulus;
    if r.sign() == Sign::Minus {
      r += &modulus;
    }
    if r >= half { r - &modulus } else { r }
  };

  // 1. Checked/strict/borrowed add, sub, neg.
  let pairs: Vec<(BigInt, BigInt)> = vec![
    (BigInt::ZERO, BigInt::ZERO),
    (max_b.clone(), BigInt::ZERO),
    (&max_b - 1u8, BigInt::from(1u8)),
    (max_b.clone(), BigInt::from(1u8)),
    (min_b.clone(), BigInt::ZERO),
    (&min_b + 1u8, BigInt::from(-1i8)),
    (min_b.clone(), BigInt::from(-1i8)),
    (min_b.clone(), max_b.clone()),
    (max_b.clone(), min_b.clone()),
    (min_b.clone(), min_b.clone()),
    (max_b.clone(), max_b.clone()),
  ];

  for (a_b, b_b) in &pairs {
    let a = i_from_big::<I>(a_b);
    let b = i_from_big::<I>(b_b);

    let sum_b = a_b + b_b;
    let sum_over = sum_b < min_b || sum_b > max_b;
    let (ov_v, ov_f) = a.overflowing_add(&b);
    let ch = a.checked_add(&b);
    assert_eq!(ov_f, sum_over, "I{bits} overflowing_add flag");
    assert_eq!(ch.is_none(), ov_f, "I{bits} checked_add parity");
    assert_eq!(i_to_big(&ov_v), wrap_signed(&sum_b));
    if !sum_over {
      assert_eq!(ch.as_ref().unwrap(), &ov_v);
      assert_eq!(a.strict_add(&b), ov_v);
      assert_eq!(&a + &b, ov_v);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| a.strict_add(&b))).is_err());
      let op = catch_unwind(AssertUnwindSafe(|| &a + &b));
      assert_eq!(op.is_err(), checked_ops);
      if let Ok(v) = op {
        assert_eq!(v, ov_v);
      }
    }

    let sub_b = a_b - b_b;
    let sub_over = sub_b < min_b || sub_b > max_b;
    let (ov_v, ov_f) = a.overflowing_sub(&b);
    let ch = a.checked_sub(&b);
    assert_eq!(ov_f, sub_over, "I{bits} overflowing_sub flag");
    assert_eq!(ch.is_none(), ov_f, "I{bits} checked_sub parity");
    assert_eq!(i_to_big(&ov_v), wrap_signed(&sub_b));
    if !sub_over {
      assert_eq!(ch.as_ref().unwrap(), &ov_v);
      assert_eq!(a.strict_sub(&b), ov_v);
      assert_eq!(&a - &b, ov_v);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| a.strict_sub(&b))).is_err());
      let op = catch_unwind(AssertUnwindSafe(|| &a - &b));
      assert_eq!(op.is_err(), checked_ops);
      if let Ok(v) = op {
        assert_eq!(v, ov_v);
      }
    }
  }

  for a_b in [
    BigInt::ZERO,
    BigInt::from(1u8),
    BigInt::from(-1i8),
    &min_b + 1u8,
    max_b.clone(),
    min_b.clone(),
  ] {
    let a = i_from_big::<I>(&a_b);
    let neg_b = -&a_b;
    let over = neg_b < min_b || neg_b > max_b;
    let (ov_v, ov_f) = a.overflowing_neg();
    let ch = a.checked_neg();
    assert_eq!(ov_f, over);
    assert_eq!(ch.is_none(), ov_f);
    assert_eq!(i_to_big(&ov_v), wrap_signed(&neg_b));
    if !over {
      assert_eq!(ch.as_ref().unwrap(), &ov_v);
      assert_eq!(a.strict_neg(), ov_v);
      assert_eq!(-&a, ov_v);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| a.strict_neg())).is_err());
      let op = catch_unwind(AssertUnwindSafe(|| -&a));
      assert_eq!(op.is_err(), checked_ops);
      if let Ok(v) = op {
        assert_eq!(v, ov_v);
      }
    }
  }

  // NonZeroInt -&x on MIN and on non-MIN.
  let nz_min = NzI::from_str_radix(&min_b.to_string(), 10).unwrap();
  let nz_neg_one = NzI::from_str_radix("-1", 10).unwrap();
  assert_eq!((-&nz_neg_one).get(), one);
  let op = catch_unwind(AssertUnwindSafe(|| -&nz_min));
  assert_eq!(op.is_err(), checked_ops);

  // 2. Checked/strict/borrowed mul: MIN as product of two powers of two, -2^(bits-1) * 1,
  //    and s == bits and s == bits + 1 on BOTH sides!
  let k_hi = (bits / 2 + 1) as usize;
  let k_lo = (bits / 2 - 1) as usize;
  let p_hi = BigInt::from(1u8) << k_hi;
  let p_comp = BigInt::from(1u8) << ((bits - 1) as usize - k_hi);
  let mul_pairs: Vec<(BigInt, BigInt)> = vec![
    (BigInt::ZERO, min_b.clone()),
    // MIN * 1 == MIN (fits), MIN * -1 == +2^(bits-1) (overflows)
    (min_b.clone(), BigInt::from(1u8)),
    (BigInt::from(1u8), min_b.clone()),
    (min_b.clone(), BigInt::from(-1i8)),
    (BigInt::from(-1i8), min_b.clone()),
    // MIN as product of two powers of two (s == bits + 1, FITS!)
    (-&p_hi, p_comp.clone()),
    (p_hi.clone(), -&p_comp),
    // Same magnitudes with same sign -> +2^(bits-1) (s == bits + 1, OVERFLOWS!)
    (p_hi.clone(), p_comp.clone()),
    (-&p_hi, -&p_comp),
    // s == bits, FITS: (2^k_hi + 1) * (2^(bits - 1 - k_hi) - 1) < 2^(bits - 1)
    (&p_hi + 1u8, &p_comp - 1u8),
    (-(&p_hi + 1u8), &p_comp - 1u8),
    // s == bits, OVERFLOWS: (2^k_lo + 1) * (2^(bits - 1 - k_lo) - 1) > 2^(bits - 1)
    (
      (BigInt::from(1u8) << k_lo) + 1u8,
      (BigInt::from(1u8) << ((bits - 1) as usize - k_lo)) - 1u8,
    ),
    // s == bits + 1, non-MIN, OVERFLOWS
    (-(&p_hi + 1u8), p_comp.clone()),
    // s >= bits + 2, OVERFLOWS by length
    (min_b.clone(), BigInt::from(2u8)),
    (max_b.clone(), max_b.clone()),
  ];

  for (a_b, b_b) in &mul_pairs {
    let a = i_from_big::<I>(a_b);
    let b = i_from_big::<I>(b_b);
    let prod_b = a_b * b_b;
    let over = prod_b < min_b || prod_b > max_b;
    let (ov_v, ov_f) = a.overflowing_mul(&b);
    let ch = a.checked_mul(&b);
    assert_eq!(ov_f, over, "I{bits} overflowing_mul flag");
    assert_eq!(ch.is_none(), ov_f, "I{bits} checked_mul parity");
    assert_eq!(i_to_big(&ov_v), wrap_signed(&prod_b));
    if !over {
      assert_eq!(ch.as_ref().unwrap(), &ov_v);
      assert_eq!(a.strict_mul(&b), ov_v);
      assert_eq!(&a * &b, ov_v);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| a.strict_mul(&b))).is_err());
      let op = catch_unwind(AssertUnwindSafe(|| &a * &b));
      assert_eq!(op.is_err(), checked_ops);
      if let Ok(v) = op {
        assert_eq!(v, ov_v);
      }
    }
  }

  // 3. Checked/strict/forwarded pow for signed integers, including (-2)^(bits - 1) -> MIN if odd.
  let sq_fit = (BigInt::from(1u8) << (((bits - 1) / 2) as usize)) - 1u8;
  let sq_over = BigInt::from(1u8) << (((bits - 1) / 2 + 1) as usize);
  let pow_cases: Vec<(BigInt, u32)> = vec![
    (BigInt::ZERO, 0),
    (BigInt::ZERO, 3),
    (BigInt::from(-1i8), 0),
    (BigInt::from(-1i8), 2),
    (BigInt::from(-1i8), 3),
    (BigInt::from(-2i8), bits - 1),
    (BigInt::from(2i8), bits - 1),
    (BigInt::from(-2i8), bits - 2),
    (-&sq_fit, 2),
    (-&sq_over, 2),
    (min_b.clone(), 1),
    (min_b.clone(), 2),
    (max_b.clone(), 2),
  ];

  for (base_b, exp) in &pow_cases {
    let base = i_from_big::<I>(base_b);
    let (ov_v, ov_f) = base.overflowing_pow(*exp);
    let ch = base.checked_pow(*exp);
    assert_eq!(ch.is_none(), ov_f, "I{bits} checked_pow parity exp={exp}");
    if *exp <= 3 {
      let exact = base_b.pow(*exp);
      assert_eq!(ov_f, exact < min_b || exact > max_b);
      assert_eq!(i_to_big(&ov_v), wrap_signed(&exact));
    }
    if !ov_f {
      assert_eq!(ch.as_ref().unwrap(), &ov_v);
      assert_eq!(base.strict_pow(*exp), ov_v);
      assert_eq!(base.pow(*exp), ov_v);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| base.strict_pow(*exp))).is_err());
      let op = catch_unwind(AssertUnwindSafe(|| base.pow(*exp)));
      assert_eq!(op.is_err(), checked_ops);
      if let Ok(v) = op {
        assert_eq!(v, ov_v);
      }
    }
  }

  // 4. Exact division and next multiple (positive and negative signs, remainder +/- 1, MIN / -1).
  let d_word = BigInt::from(-7i8);
  let d_long = (BigInt::from(1u8) << ((bits / 2) as usize)) + 13u8;
  let q_long = -((BigInt::from(1u8) << ((bits / 2 - 3) as usize)) + 5u8);
  let d_est = -((BigInt::from(1u8) << ((bits - 4) as usize)) + 29u8);

  for (num_b, den_b) in [
    (BigInt::ZERO, d_long.clone()),
    (&q_long * &d_word, d_word.clone()),
    (&q_long * &d_word + 1u8, d_word.clone()),
    (&q_long * &d_word - 1u8, d_word.clone()),
    (&d_est * 3u8, d_est.clone()),
    (&d_est * 3u8 - 1u8, d_est.clone()),
    (&q_long * &d_long, d_long.clone()),
    (&q_long * &d_long + 1u8, d_long.clone()),
    (&min_b + 1u8, BigInt::from(-7i8)),
    (min_b.clone(), BigInt::from(-7i8)),
    (min_b.clone(), BigInt::from(7i8)),
    (max_b.clone(), BigInt::from(7i8)),
    (max_b.clone(), d_long.clone()),
    (min_b.clone(), -&d_long),
  ] {
    let num = i_from_big::<I>(&num_b);
    let den = i_from_big::<I>(&den_b);
    let exact = if (&num_b % &den_b) == BigInt::ZERO {
      let q = &num_b / &den_b;
      if q >= min_b && q <= max_b {
        Some(q)
      } else {
        None
      }
    } else {
      None
    };
    assert_eq!(num.checked_div_exact(&den).as_ref().map(i_to_big), exact);
    assert_eq!(num.div_exact(&den).as_ref().map(i_to_big), exact);

    let next_b = big_next_multiple_signed(&num_b, &den_b);
    let got_nm = num.checked_next_multiple_of(&den);
    if next_b >= min_b && next_b <= max_b {
      assert_eq!(i_to_big(got_nm.as_ref().unwrap()), next_b);
      assert_eq!(i_to_big(&num.next_multiple_of(&den)), next_b);
    } else {
      assert!(got_nm.is_none());
      let op = catch_unwind(AssertUnwindSafe(|| num.next_multiple_of(&den)));
      assert_eq!(op.is_err(), checked_ops);
    }
  }
  assert!(min.checked_div_exact(&minus_one).is_none());
  assert!(catch_unwind(AssertUnwindSafe(|| min.div_exact(&minus_one))).is_err());
  assert_eq!(min.checked_next_multiple_of(&minus_one), Some(min.clone()));
  assert!(max.checked_div_exact(&zero).is_none());
  assert!(max.checked_next_multiple_of(&zero).is_none());

  // 5. checked_lcm, inv_mod, and signed negative-exponent pow_mod.
  if wide_heavy {
    let u_mod = BigUint::from(1u8) << (bits as usize);
    let lcm_a = -((BigInt::from(1u8) << ((bits / 2 - 4) as usize)) + 3u8);
    let lcm_b = (BigInt::from(1u8) << ((bits / 2 - 4) as usize)) + 5u8;
    for (a_b, b_b) in [
      (BigInt::ZERO, lcm_a.clone()),
      (min_b.clone(), BigInt::from(2u8)),
      (min_b.clone(), BigInt::from(3u8)),
      (lcm_a, lcm_b),
    ] {
      let a = i_from_big::<I>(&a_b);
      let b = i_from_big::<I>(&b_b);
      let exact = Integer::lcm(a_b.magnitude(), b_b.magnitude());
      let got = a.checked_lcm(&b);
      if exact < u_mod {
        assert_eq!(u_to_big(got.as_ref().unwrap()), exact);
      } else {
        assert!(got.is_none());
      }
    }

    let m_cop = -((BigInt::from(1u8) << ((bits - 3) as usize)) + 9u8);
    let a_cop = -((BigInt::from(1u8) << ((bits - 4) as usize)) + 5u8);
    let m_fac = BigInt::from(3u8) * ((BigInt::from(1u8) << ((bits - 5) as usize)) + 1u8);
    let a_fac = -BigInt::from(3u8) * ((BigInt::from(1u8) << ((bits - 6) as usize)) + 5u8);

    for (a_b, m_b) in [
      (BigInt::from(-5i8), BigInt::from(-1i8)),
      (a_cop.clone(), m_cop.clone()),
      (a_fac.clone(), m_fac.clone()),
    ] {
      let a = i_from_big::<I>(&a_b);
      let m = i_from_big::<I>(&m_b);
      let inv_expected = big_mod_inv(&a_b, m_b.magnitude());
      assert_eq!(
        a.inv_mod(&m).as_ref().map(i_to_big),
        inv_expected.as_ref().map(|v| BigInt::from(v.clone()))
      );
      assert_eq!(
        a.checked_inv_mod(&m).as_ref().map(i_to_big),
        inv_expected.as_ref().map(|v| BigInt::from(v.clone()))
      );

      for exp_i in [-1i8, -2, -5] {
        let exp = i_from_big::<I>(&BigInt::from(exp_i));
        let got_ch = a.checked_pow_mod(&exp, &m);
        match &inv_expected {
          Some(inv_u) => {
            let expected = inv_u.modpow(&BigUint::from(exp_i.unsigned_abs()), m_b.magnitude());
            assert_eq!(
              i_to_big(got_ch.as_ref().unwrap()),
              BigInt::from(expected.clone())
            );
            assert_eq!(i_to_big(&a.pow_mod(&exp, &m)), BigInt::from(expected));
          }
          None => {
            assert!(got_ch.is_none());
            assert!(catch_unwind(AssertUnwindSafe(|| a.pow_mod(&exp, &m))).is_err());
          }
        }
      }
    }
    assert!(one.checked_inv_mod(&zero).is_none());
    assert!(one.checked_pow_mod(&minus_one, &zero).is_none());
  }

  // 6. Signed parsers: MIN, MIN - 1, MAX, MAX + 1, -0, bad first and last digit.
  let min_m1 = &min_b - 1u8;
  let max_p1 = &max_b + 1u8;
  for radix in [2u32, 10, 16, 36] {
    let s_min = min_b.to_str_radix(radix);
    let s_min_over = min_m1.to_str_radix(radix);
    let s_max = max_b.to_str_radix(radix);
    let s_max_over = max_p1.to_str_radix(radix);
    assert_eq!(I::from_str_radix(&s_min, radix).unwrap(), min);
    assert_eq!(I::from_str_radix(&s_max, radix).unwrap(), max);
    assert_eq!(NzI::from_str_radix(&s_min, radix).unwrap().get(), min);
    assert_eq!(NzI::from_str_radix(&s_max, radix).unwrap().get(), max);
    assert_eq!(
      I::from_str_radix(&s_min_over, radix).unwrap_err().kind(),
      &core::num::IntErrorKind::NegOverflow
    );
    assert_eq!(
      I::from_str_radix(&s_max_over, radix).unwrap_err().kind(),
      &core::num::IntErrorKind::PosOverflow
    );
    assert_eq!(I::from_str_radix("-0", radix).unwrap(), zero);
    assert_eq!(
      NzI::from_str_radix("-0", radix).unwrap_err().kind(),
      &core::num::IntErrorKind::Zero
    );
    let bad_first = format!("-!{s_max}");
    let bad_last = format!("{s_min}!");
    assert_eq!(
      I::from_str_radix(&bad_first, radix).unwrap_err().kind(),
      &core::num::IntErrorKind::InvalidDigit
    );
    assert_eq!(
      I::from_str_radix(&bad_last, radix).unwrap_err().kind(),
      &core::num::IntErrorKind::InvalidDigit
    );
    assert_eq!(
      NzI::from_str_radix(&bad_last, radix).unwrap_err().kind(),
      &core::num::IntErrorKind::InvalidDigit
    );
  }
}

macro_rules! check_storages {
  ($bits:ty, $n:literal, $heavy:expr) => {{
    check_uint::<Uint<$bits, [u64; $n]>, NonZeroUint<$bits, [u64; $n]>>($heavy);
    check_int::<Uint<$bits, [u64; $n]>, Int<$bits, [u64; $n]>, NonZeroInt<$bits, [u64; $n]>>(
      $heavy,
    );
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      check_uint::<Uint<$bits, Box<[u64; $n]>>, NonZeroUint<$bits, Box<[u64; $n]>>>($heavy);
      check_int::<
        Uint<$bits, Box<[u64; $n]>>,
        Int<$bits, Box<[u64; $n]>>,
        NonZeroInt<$bits, Box<[u64; $n]>>,
      >($heavy);
      check_uint::<Uint<$bits, Rc<[u64; $n]>>, NonZeroUint<$bits, Rc<[u64; $n]>>>($heavy);
      check_int::<
        Uint<$bits, Rc<[u64; $n]>>,
        Int<$bits, Rc<[u64; $n]>>,
        NonZeroInt<$bits, Rc<[u64; $n]>>,
      >($heavy);
    }
    #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
    {
      check_uint::<Uint<$bits, Arc<[u64; $n]>>, NonZeroUint<$bits, Arc<[u64; $n]>>>($heavy);
      check_int::<
        Uint<$bits, Arc<[u64; $n]>>,
        Int<$bits, Arc<[u64; $n]>>,
        NonZeroInt<$bits, Arc<[u64; $n]>>,
      >($heavy);
    }
  }};
}

#[test]
fn late_results_4096_and_4160_and_partial_and_spare() {
  let heavy = !cfg!(miri);
  check_storages!(U4096, 64, heavy);
  check_storages!(U4160, 65, true);
  check_storages!(U4157, 65, heavy);
  // Spare limbs above the 512-byte staging limit: 130 logical bits in 65 u64 limbs (520 bytes).
  check_storages!(U130, 65, true);
  // Spare limb for 4096 logical bits in 65 u64 limbs.
  check_storages!(U4096, 65, heavy);
}

#[test]
fn late_results_8192_and_partial() {
  let heavy = !cfg!(miri);
  check_storages!(U8192, 128, heavy);
  if !cfg!(miri) {
    check_storages!(U8189, 128, true);
  }
}

#[test]
fn late_results_65536() {
  // Keep 65536-bit checks fast under Miri while covering all boundary predicates and wide parsers.
  let heavy = !cfg!(miri);
  if cfg!(miri) {
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      type U = Uint<U65536, Box<[u64; 1024]>>;
      type I = Int<U65536, Box<[u64; 1024]>>;
      let max_u = U::max_value();
      let one_u = U::one();
      assert!(max_u.checked_add(&one_u).is_none());
      assert_eq!(
        max_u.checked_sub(&one_u),
        Some(max_u.overflowing_sub(&one_u).0)
      );
      assert!(max_u.checked_mul(&max_u).is_none());
      assert!(max_u.checked_pow(2).is_none());
      assert_eq!(U::from_str_radix("0", 16).unwrap(), U::zero());
      assert!(NonZeroUint::<U65536, Box<[u64; 1024]>>::from_str_radix("0", 16).is_err());
      let min_i = I::min_value();
      let neg_one = I::from(-1i8);
      assert!(min_i.checked_neg().is_none());
      assert!(min_i.checked_mul(&neg_one).is_none());
      assert_eq!(min_i.checked_mul(&I::one()), Some(min_i));
    }
    return;
  }
  check_storages!(U65536, 1024, heavy);
}

#[cfg(all(feature = "borsh", any(feature = "std", feature = "alloc")))]
#[test]
fn fixed_bytes_fallible_fill_above_staging_limit() {
  use borsh::{BorshDeserialize, io};
  use karat::FixedBytes;

  struct Scripted {
    data: Vec<u8>,
    pos: usize,
    /// The reader gives the bytes before this position and panics at the next call.
    panic_at: Option<usize>,
  }

  impl io::Read for Scripted {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
      if let Some(at) = self.panic_at
        && self.pos >= at
      {
        panic!("scripted reader panic");
      }
      let end = self
        .panic_at
        .unwrap_or(self.data.len())
        .min(self.data.len());
      let avail = end - self.pos;
      if avail == 0 {
        return Ok(0);
      }
      let take = buf.len().min(avail);
      buf[..take].copy_from_slice(&self.data[self.pos..self.pos + take]);
      self.pos += take;
      Ok(take)
    }
  }

  macro_rules! check_bytes {
    ($repr:ty) => {{
      type B = FixedBytes<U4160, $repr>;
      let ok_data = vec![0x5au8; 520];
      let mut r = Scripted {
        data: ok_data.clone(),
        pos: 0,
        panic_at: None,
      };
      let parsed = B::deserialize_reader(&mut r).expect("valid 520 bytes");
      assert_eq!(parsed, B::repeat_byte(0x5a));

      // Failing reader after writing partial nonzero bytes.
      let mut short = Scripted {
        data: vec![0xa5u8; 300],
        pos: 0,
        panic_at: None,
      };
      assert!(B::deserialize_reader(&mut short).is_err());

      // Panicking reader after writing partial nonzero bytes.
      let mut panicking = Scripted {
        data: vec![0xa5u8; 520],
        pos: 0,
        panic_at: Some(128),
      };
      assert!(catch_unwind(AssertUnwindSafe(|| B::deserialize_reader(&mut panicking))).is_err());
    }};
  }

  check_bytes!(Box<[u8; 520]>);
  check_bytes!(Rc<[u8; 520]>);
  #[cfg(target_has_atomic = "ptr")]
  check_bytes!(Arc<[u8; 520]>);
  check_bytes!(Box<[u64; 65]>);
  check_bytes!(Rc<[u64; 65]>);
  #[cfg(target_has_atomic = "ptr")]
  check_bytes!(Arc<[u64; 65]>);
}
