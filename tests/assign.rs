//! In-place compound assignments and owned-operand operators on inline and heap storages,
//! verified against `num-bigint`, including exact panic preservation of target limbs and box
//! addresses.

use core::{
  fmt::Debug,
  ops::{
    Add, AddAssign, BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign, Div, DivAssign,
    Mul, MulAssign, Neg, Not, Rem, RemAssign, Shl, ShlAssign, Shr, ShrAssign, Sub, SubAssign,
  },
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
  FixedBits, FixedBytes, FixedHash, Int, NonZeroInt, NonZeroUint, Saturating, Uint, Wrapping,
  traits::{
    ArrayInteger, FixedByteSeq, FixedInteger, FixedNonZero, IntegerBits, IntegerByteOrder,
    IntegerBytes, IntegerMath, IntegerOne, OverflowingOps, SaturatingOps, WrappingOps,
  },
  typenum::{Diff, Sum, U1, U3, U8, U61, U63, U64, U130, U253, U256, U320, U4096, U8192, U65536},
};
use num_bigint::{BigInt, BigUint, Sign};
#[cfg(feature = "num-traits")]
use num_traits::Pow;

type U4095 = Diff<U4096, U1>;
type U4159 = Diff<U4160, U1>;
type U4160 = Sum<U4096, U64>;
type U4157 = Sum<U4096, U61>;
type U8189 = Diff<U8192, U3>;
type U8256 = Sum<U8192, U64>;
type U8255 = Diff<U8256, U1>;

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

fn limb_addr<T: ArrayInteger>(value: &T) -> usize {
  core::ptr::from_ref(value.as_limbs()) as usize
}

fn pattern_biguint(bits: u32, mut state: u64) -> BigUint {
  let n_bytes = (bits as usize).div_ceil(8);
  let mut bytes = vec![0u8; n_bytes];
  for byte in &mut bytes {
    state = state
      .wrapping_mul(6_364_136_223_846_793_005)
      .wrapping_add(1);
    *byte = (state >> 56) as u8;
  }
  let rem = (bits % 8) as u8;
  if rem != 0 {
    bytes[n_bytes - 1] &= (1u8 << rem) - 1;
  }
  BigUint::from_bytes_le(&bytes)
}

fn wrap_signed(exact: &BigInt, bits: u32) -> BigInt {
  let modulus = BigInt::from(1u8) << (bits as usize);
  let half = BigInt::from(1u8) << ((bits - 1) as usize);
  let mut r = exact % &modulus;
  if r.sign() == Sign::Minus {
    r += &modulus;
  }
  if r >= half {
    r -= &modulus;
  }
  r
}

fn clamp_signed(exact: &BigInt, min: &BigInt, max: &BigInt) -> BigInt {
  if exact < min {
    min.clone()
  } else if exact > max {
    max.clone()
  } else {
    exact.clone()
  }
}

fn shift_amounts(bits: u32) -> Vec<u32> {
  let mut out = vec![0, 1, bits - 1];
  for candidate in [63, 64, 65, 127, 128, 129, bits / 2, bits / 3] {
    if candidate > 0 && candidate < bits && !out.contains(&candidate) {
      out.push(candidate);
    }
  }
  out
}

fn check_uint<U, NzU, const IS_BOX: bool>()
where
  U: FixedInteger
    + IntegerOne
    + IntegerBytes
    + IntegerBits
    + ArrayInteger
    + OverflowingOps
    + WrappingOps
    + SaturatingOps
    + Clone
    + PartialEq
    + Debug
    + Add<U, Output = U>
    + for<'a> Add<&'a U, Output = U>
    + AddAssign<U>
    + for<'a> AddAssign<&'a U>
    + Sub<U, Output = U>
    + for<'a> Sub<&'a U, Output = U>
    + SubAssign<U>
    + for<'a> SubAssign<&'a U>
    + Mul<U, Output = U>
    + for<'a> Mul<&'a U, Output = U>
    + MulAssign<U>
    + for<'a> MulAssign<&'a U>
    + Div<U, Output = U>
    + for<'a> Div<&'a U, Output = U>
    + DivAssign<U>
    + for<'a> DivAssign<&'a U>
    + Rem<U, Output = U>
    + for<'a> Rem<&'a U, Output = U>
    + RemAssign<U>
    + for<'a> RemAssign<&'a U>
    + BitAnd<U, Output = U>
    + for<'a> BitAnd<&'a U, Output = U>
    + BitAndAssign<U>
    + for<'a> BitAndAssign<&'a U>
    + BitOr<U, Output = U>
    + for<'a> BitOr<&'a U, Output = U>
    + BitOrAssign<U>
    + for<'a> BitOrAssign<&'a U>
    + BitXor<U, Output = U>
    + for<'a> BitXor<&'a U, Output = U>
    + BitXorAssign<U>
    + for<'a> BitXorAssign<&'a U>
    + Not<Output = U>
    + Shl<u32, Output = U>
    + for<'a> Shl<&'a u32, Output = U>
    + ShlAssign<u32>
    + for<'a> ShlAssign<&'a u32>
    + Shr<u32, Output = U>
    + for<'a> Shr<&'a u32, Output = U>
    + ShrAssign<u32>
    + for<'a> ShrAssign<&'a u32>
    + Shl<i32, Output = U>
    + ShlAssign<i32>
    + Shr<i32, Output = U>
    + ShrAssign<i32>
    + Div<NzU, Output = U>
    + for<'a> Div<&'a NzU, Output = U>
    + DivAssign<NzU>
    + for<'a> DivAssign<&'a NzU>
    + Rem<NzU, Output = U>
    + for<'a> Rem<&'a NzU, Output = U>
    + RemAssign<NzU>
    + for<'a> RemAssign<&'a NzU>,
  for<'a> &'a U: Add<U, Output = U>
    + Add<&'a U, Output = U>
    + Sub<U, Output = U>
    + Sub<&'a U, Output = U>
    + Mul<U, Output = U>
    + Mul<&'a U, Output = U>
    + Div<U, Output = U>
    + Div<&'a U, Output = U>
    + Rem<U, Output = U>
    + Rem<&'a U, Output = U>
    + BitAnd<U, Output = U>
    + BitAnd<&'a U, Output = U>
    + BitOr<U, Output = U>
    + BitOr<&'a U, Output = U>
    + BitXor<U, Output = U>
    + BitXor<&'a U, Output = U>
    + Not<Output = U>
    + Shl<u32, Output = U>
    + Shr<u32, Output = U>
    + Div<NzU, Output = U>
    + Div<&'a NzU, Output = U>
    + Rem<NzU, Output = U>
    + Rem<&'a NzU, Output = U>,
  NzU: FixedNonZero<Integer = U>
    + Clone
    + PartialEq
    + Debug
    + BitOr<NzU, Output = NzU>
    + for<'a> BitOr<&'a NzU, Output = NzU>
    + BitOrAssign<NzU>
    + for<'a> BitOrAssign<&'a NzU>
    + BitOr<U, Output = NzU>
    + for<'a> BitOr<&'a U, Output = NzU>
    + BitOrAssign<U>
    + for<'a> BitOrAssign<&'a U>,
  for<'a> &'a NzU: BitOr<NzU, Output = NzU> + BitOr<&'a NzU, Output = NzU>,
{
  let bits = U::BITS;
  let checked = overflow_checks_enabled();
  let modulus = BigUint::from(1u8) << (bits as usize);
  let max_big = &modulus - 1u8;
  let half_pow = BigUint::from(1u8) << ((bits - 1) as usize);
  let mid_pow = BigUint::from(1u8) << ((bits / 2) as usize);
  let p1 = pattern_biguint(bits, 11);
  let p2 = pattern_biguint(bits, 29);
  let low_a = pattern_biguint(bits / 2, 43) | BigUint::from(1u8);
  let low_b = pattern_biguint(bits / 2, 59) | BigUint::from(1u8);

  let pairs: Vec<(BigUint, BigUint)> = vec![
    (BigUint::ZERO, BigUint::ZERO),
    (BigUint::ZERO, BigUint::from(1u8)),
    (max_big.clone(), BigUint::ZERO),
    // Carry through every limb without overflow, and with overflow.
    (&max_big - 1u8, BigUint::from(1u8)),
    (max_big.clone(), BigUint::from(1u8)),
    // Borrow through every limb without underflow, and with underflow.
    (half_pow.clone(), BigUint::from(1u8)),
    (&half_pow - 1u8, half_pow.clone()),
    (BigUint::ZERO, max_big.clone()),
    (p1.clone(), p2.clone()),
    (p2.clone(), p1.clone()),
    (low_a.clone(), low_b.clone()),
    (p1.clone(), &mid_pow + 3u8),
    (max_big.clone(), max_big.clone()),
  ];

  // Add, sub, mul, div, rem, bitwise, nonzero div/rem/bitor.
  for (a_b, b_b) in &pairs {
    let a = u_from_big::<U>(a_b);
    let b = u_from_big::<U>(b_b);

    // Addition
    let sum_exact = a_b + b_b;
    let sum_over = sum_exact >= modulus;
    let sum_wrap = &sum_exact % &modulus;
    if !sum_over || !checked {
      let a1 = a.clone();
      let addr = limb_addr(&a1);
      let res = a1 + b.clone();
      assert_eq!(u_to_big(&res), sum_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&res), addr);
      }

      let a2 = a.clone();
      let addr = limb_addr(&a2);
      let res = a2 + &b;
      assert_eq!(u_to_big(&res), sum_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&res), addr);
      }

      let b3 = b.clone();
      let addr = limb_addr(&b3);
      let res = &a + b3;
      assert_eq!(u_to_big(&res), sum_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&res), addr);
      }

      let mut t1 = a.clone();
      let addr = limb_addr(&t1);
      t1 += b.clone();
      assert_eq!(u_to_big(&t1), sum_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&t1), addr);
      }

      let mut t2 = a.clone();
      let addr = limb_addr(&t2);
      t2 += &b;
      assert_eq!(u_to_big(&t2), sum_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&t2), addr);
      }
    } else {
      let mut t = a.clone();
      let addr = limb_addr(&t);
      assert!(catch_unwind(AssertUnwindSafe(|| { t += &b })).is_err());
      assert_eq!(t, a);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
    }

    // Subtraction (including `&a - b` keeping `b`'s box)
    let sub_over = a_b < b_b;
    let sub_wrap = if sub_over {
      &modulus + a_b - b_b
    } else {
      a_b - b_b
    };
    if !sub_over || !checked {
      let a1 = a.clone();
      let addr = limb_addr(&a1);
      let res = a1 - b.clone();
      assert_eq!(u_to_big(&res), sub_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&res), addr);
      }

      let a2 = a.clone();
      let addr = limb_addr(&a2);
      let res = a2 - &b;
      assert_eq!(u_to_big(&res), sub_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&res), addr);
      }

      let b3 = b.clone();
      let addr = limb_addr(&b3);
      let res = &a - b3;
      assert_eq!(u_to_big(&res), sub_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&res), addr);
      }

      let mut t1 = a.clone();
      let addr = limb_addr(&t1);
      t1 -= b.clone();
      assert_eq!(u_to_big(&t1), sub_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&t1), addr);
      }

      let mut t2 = a.clone();
      let addr = limb_addr(&t2);
      t2 -= &b;
      assert_eq!(u_to_big(&t2), sub_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&t2), addr);
      }
    } else {
      let mut t = a.clone();
      let addr = limb_addr(&t);
      assert!(catch_unwind(AssertUnwindSafe(|| { t -= &b })).is_err());
      assert_eq!(t, a);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
    }

    // Multiplication
    let mul_exact = a_b * b_b;
    let mul_over = mul_exact >= modulus;
    let mul_wrap = &mul_exact % &modulus;
    if !mul_over || !checked {
      let a1 = a.clone();
      let addr = limb_addr(&a1);
      let res = a1 * b.clone();
      assert_eq!(u_to_big(&res), mul_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&res), addr);
      }

      let a2 = a.clone();
      let addr = limb_addr(&a2);
      let res = a2 * &b;
      assert_eq!(u_to_big(&res), mul_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&res), addr);
      }

      let b3 = b.clone();
      let addr = limb_addr(&b3);
      let res = &a * b3;
      assert_eq!(u_to_big(&res), mul_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&res), addr);
      }

      let mut t1 = a.clone();
      let addr = limb_addr(&t1);
      t1 *= b.clone();
      assert_eq!(u_to_big(&t1), mul_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&t1), addr);
      }

      let mut t2 = a.clone();
      let addr = limb_addr(&t2);
      t2 *= &b;
      assert_eq!(u_to_big(&t2), mul_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&t2), addr);
      }
    } else {
      let mut t = a.clone();
      let addr = limb_addr(&t);
      assert!(catch_unwind(AssertUnwindSafe(|| { t *= &b })).is_err());
      assert_eq!(t, a);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
    }

    // Division & remainder (including `&a / b`, `&a % b`, and `NonZeroUint` forms)
    if *b_b == BigUint::ZERO {
      let mut t = a.clone();
      let addr = limb_addr(&t);
      assert!(catch_unwind(AssertUnwindSafe(|| { t /= &b })).is_err());
      assert_eq!(t, a);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
      assert!(catch_unwind(AssertUnwindSafe(|| { t %= &b })).is_err());
      assert_eq!(t, a);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
    } else {
      let q_exp = a_b / b_b;
      let r_exp = a_b % b_b;

      let a1 = a.clone();
      let addr = limb_addr(&a1);
      let q1 = a1 / b.clone();
      assert_eq!(u_to_big(&q1), q_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&q1), addr);
      }

      let a2 = a.clone();
      let addr = limb_addr(&a2);
      let q2 = a2 / &b;
      assert_eq!(u_to_big(&q2), q_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&q2), addr);
      }

      let b3 = b.clone();
      let addr = limb_addr(&b3);
      let q3 = &a / b3;
      assert_eq!(u_to_big(&q3), q_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&q3), addr);
      }

      let mut tq = a.clone();
      let addr = limb_addr(&tq);
      tq /= &b;
      assert_eq!(u_to_big(&tq), q_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&tq), addr);
      }

      let a4 = a.clone();
      let addr = limb_addr(&a4);
      let r1 = a4 % b.clone();
      assert_eq!(u_to_big(&r1), r_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&r1), addr);
      }

      let a5 = a.clone();
      let addr = limb_addr(&a5);
      let r2 = a5 % &b;
      assert_eq!(u_to_big(&r2), r_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&r2), addr);
      }

      let b6 = b.clone();
      let addr = limb_addr(&b6);
      let r3 = &a % b6;
      assert_eq!(u_to_big(&r3), r_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&r3), addr);
      }

      let mut tr = a.clone();
      let addr = limb_addr(&tr);
      tr %= &b;
      assert_eq!(u_to_big(&tr), r_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&tr), addr);
      }

      // NonZeroUint div/rem/bitor
      let nz_b = NzU::new(b.clone()).expect("nonzero divisor");
      let mut tnz = a.clone();
      let addr = limb_addr(&tnz);
      tnz /= &nz_b;
      assert_eq!(u_to_big(&tnz), q_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&tnz), addr);
      }
      let mut tnz = a.clone();
      let addr = limb_addr(&tnz);
      tnz %= &nz_b;
      assert_eq!(u_to_big(&tnz), r_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&tnz), addr);
      }
      let a_nz = a.clone();
      let addr = limb_addr(&a_nz);
      let q_nz = a_nz / &nz_b;
      assert_eq!(u_to_big(&q_nz), q_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&q_nz), addr);
      }
      let a_nz = a.clone();
      let addr = limb_addr(&a_nz);
      let r_nz = a_nz % &nz_b;
      assert_eq!(u_to_big(&r_nz), r_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&r_nz), addr);
      }

      let or_exp = a_b | b_b;
      let mut nz_t = nz_b.clone();
      let addr = limb_addr(&*nz_t.as_integer());
      nz_t |= &a;
      assert_eq!(u_to_big(&*nz_t.as_integer()), or_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&*nz_t.as_integer()), addr);
      }
      if *a_b != BigUint::ZERO {
        let nz_a = NzU::new(a.clone()).expect("nonzero");
        let mut nz_t = nz_a.clone();
        let addr = limb_addr(&*nz_t.as_integer());
        nz_t |= &nz_b;
        assert_eq!(u_to_big(&*nz_t.as_integer()), or_exp);
        if IS_BOX {
          assert_eq!(limb_addr(&*nz_t.as_integer()), addr);
        }
        let nz_a2 = nz_a.clone();
        let addr = limb_addr(&*nz_a2.as_integer());
        let nz_or = nz_a2 | &nz_b;
        assert_eq!(u_to_big(&*nz_or.as_integer()), or_exp);
        if IS_BOX {
          assert_eq!(limb_addr(&*nz_or.as_integer()), addr);
        }
      }
    }

    // Bitwise &, |, ^
    let and_exp = a_b & b_b;
    let or_exp = a_b | b_b;
    let xor_exp = a_b ^ b_b;
    {
      let a1 = a.clone();
      let addr = limb_addr(&a1);
      let res = a1 & &b;
      assert_eq!(u_to_big(&res), and_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&res), addr);
      }
      let b1 = b.clone();
      let addr = limb_addr(&b1);
      let res = &a & b1;
      assert_eq!(u_to_big(&res), and_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&res), addr);
      }
      let mut t = a.clone();
      let addr = limb_addr(&t);
      t &= &b;
      assert_eq!(u_to_big(&t), and_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }

      let a1 = a.clone();
      let addr = limb_addr(&a1);
      let res = a1 | &b;
      assert_eq!(u_to_big(&res), or_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&res), addr);
      }
      let mut t = a.clone();
      let addr = limb_addr(&t);
      t |= &b;
      assert_eq!(u_to_big(&t), or_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }

      let a1 = a.clone();
      let addr = limb_addr(&a1);
      let res = a1 ^ b.clone();
      assert_eq!(u_to_big(&res), xor_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&res), addr);
      }
      let mut t = a.clone();
      let addr = limb_addr(&t);
      t ^= &b;
      assert_eq!(u_to_big(&t), xor_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
    }
  }

  // Unary `!`, shifts, and overflow/negative shift panic checks.
  let sample = u_from_big::<U>(&p1);
  let not_exp = &max_big ^ &p1;
  {
    let s = sample.clone();
    let addr = limb_addr(&s);
    let res = !s;
    assert_eq!(u_to_big(&res), not_exp);
    if IS_BOX {
      assert_eq!(limb_addr(&res), addr);
    }
  }

  for n in shift_amounts(bits) {
    let shl_exp = (&p1 << (n as usize)) % &modulus;
    let shr_exp = &p1 >> (n as usize);

    let s1 = sample.clone();
    let addr = limb_addr(&s1);
    let r1 = s1 << n;
    assert_eq!(u_to_big(&r1), shl_exp);
    if IS_BOX {
      assert_eq!(limb_addr(&r1), addr);
    }
    let mut t1 = sample.clone();
    let addr = limb_addr(&t1);
    t1 <<= n;
    assert_eq!(u_to_big(&t1), shl_exp);
    if IS_BOX {
      assert_eq!(limb_addr(&t1), addr);
    }

    let s2 = sample.clone();
    let addr = limb_addr(&s2);
    let r2 = s2 >> n;
    assert_eq!(u_to_big(&r2), shr_exp);
    if IS_BOX {
      assert_eq!(limb_addr(&r2), addr);
    }
    let mut t2 = sample.clone();
    let addr = limb_addr(&t2);
    t2 >>= &n;
    assert_eq!(u_to_big(&t2), shr_exp);
    if IS_BOX {
      assert_eq!(limb_addr(&t2), addr);
    }
  }

  // Shift overflow & negative shift panic leave target limbs and address unchanged.
  if checked {
    for bad in [bits, bits + 17] {
      let mut t = sample.clone();
      let addr = limb_addr(&t);
      assert!(catch_unwind(AssertUnwindSafe(|| { t <<= bad })).is_err());
      assert_eq!(t, sample);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
      assert!(catch_unwind(AssertUnwindSafe(|| { t >>= bad })).is_err());
      assert_eq!(t, sample);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
    }
    let mut t = sample.clone();
    let addr = limb_addr(&t);
    assert!(catch_unwind(AssertUnwindSafe(|| { t <<= -1i32 })).is_err());
    assert_eq!(t, sample);
    if IS_BOX {
      assert_eq!(limb_addr(&t), addr);
    }
    assert!(catch_unwind(AssertUnwindSafe(|| { t >>= -1i32 })).is_err());
    assert_eq!(t, sample);
    if IS_BOX {
      assert_eq!(limb_addr(&t), addr);
    }
  }

  // Parity with `WrappingOps`/`SaturatingOps`/`OverflowingOps`
  let (ov, _) = sample.overflowing_add(&u_from_big::<U>(&p2));
  assert_eq!(ov, sample.wrapping_add(&u_from_big::<U>(&p2)));
  assert_eq!(U::max_value().saturating_add(&U::one()), U::max_value());
}

fn check_byte_order<U, const IS_BOX: bool>()
where
  U: FixedInteger + IntegerBytes + IntegerByteOrder + ArrayInteger + Clone + PartialEq + Debug,
{
  let sample = u_from_big::<U>(&pattern_biguint(U::BITS, 313));
  let s = sample.clone();
  let addr = limb_addr(&s);
  let be = <U as IntegerByteOrder>::from_be(s);
  if IS_BOX {
    assert_eq!(limb_addr(&be), addr);
  }
  let expected_be = if cfg!(target_endian = "big") {
    sample.clone()
  } else {
    sample.swap_bytes()
  };
  assert_eq!(be, expected_be);

  let le = <U as IntegerByteOrder>::from_le(be);
  if IS_BOX {
    assert_eq!(limb_addr(&le), addr);
  }
  assert_eq!(le, sample.swap_bytes());
}

fn check_int<I, NzI, const IS_BOX: bool>()
where
  I: FixedInteger
    + IntegerOne
    + IntegerBytes
    + IntegerBits
    + ArrayInteger
    + OverflowingOps
    + WrappingOps
    + SaturatingOps
    + Clone
    + PartialEq
    + Debug
    + Add<I, Output = I>
    + for<'a> Add<&'a I, Output = I>
    + AddAssign<I>
    + for<'a> AddAssign<&'a I>
    + Sub<I, Output = I>
    + for<'a> Sub<&'a I, Output = I>
    + SubAssign<I>
    + for<'a> SubAssign<&'a I>
    + Mul<I, Output = I>
    + for<'a> Mul<&'a I, Output = I>
    + MulAssign<I>
    + for<'a> MulAssign<&'a I>
    + Div<I, Output = I>
    + for<'a> Div<&'a I, Output = I>
    + DivAssign<I>
    + for<'a> DivAssign<&'a I>
    + Rem<I, Output = I>
    + for<'a> Rem<&'a I, Output = I>
    + RemAssign<I>
    + for<'a> RemAssign<&'a I>
    + BitAnd<I, Output = I>
    + for<'a> BitAnd<&'a I, Output = I>
    + BitAndAssign<I>
    + for<'a> BitAndAssign<&'a I>
    + BitOr<I, Output = I>
    + for<'a> BitOr<&'a I, Output = I>
    + BitOrAssign<I>
    + for<'a> BitOrAssign<&'a I>
    + BitXor<I, Output = I>
    + for<'a> BitXor<&'a I, Output = I>
    + BitXorAssign<I>
    + for<'a> BitXorAssign<&'a I>
    + Neg<Output = I>
    + Not<Output = I>
    + Shl<u32, Output = I>
    + ShlAssign<u32>
    + Shr<u32, Output = I>
    + ShrAssign<u32>,
  for<'a> &'a I: Add<I, Output = I>
    + Add<&'a I, Output = I>
    + Sub<I, Output = I>
    + Sub<&'a I, Output = I>
    + Mul<I, Output = I>
    + Mul<&'a I, Output = I>
    + Div<I, Output = I>
    + Div<&'a I, Output = I>
    + Rem<I, Output = I>
    + Rem<&'a I, Output = I>
    + BitAnd<I, Output = I>
    + BitAnd<&'a I, Output = I>
    + BitOr<I, Output = I>
    + BitOr<&'a I, Output = I>
    + BitXor<I, Output = I>
    + BitXor<&'a I, Output = I>
    + Neg<Output = I>
    + Not<Output = I>
    + Shl<u32, Output = I>
    + Shr<u32, Output = I>,
  NzI: FixedNonZero<Integer = I>
    + Clone
    + PartialEq
    + Debug
    + Neg<Output = NzI>
    + BitOr<NzI, Output = NzI>
    + for<'a> BitOr<&'a NzI, Output = NzI>
    + BitOrAssign<NzI>
    + for<'a> BitOrAssign<&'a NzI>,
  for<'a> &'a NzI: Neg<Output = NzI> + BitOr<NzI, Output = NzI> + BitOr<&'a NzI, Output = NzI>,
{
  let bits = I::BITS;
  let checked = overflow_checks_enabled();
  let half = BigInt::from(1u8) << ((bits - 1) as usize);
  let min_big = -&half;
  let max_big = &half - 1u8;
  let pos = BigInt::from(pattern_biguint(bits - 1, 71));
  let neg = -BigInt::from(pattern_biguint(bits - 1, 83) | BigUint::from(1u8));
  let small_pos = BigInt::from(pattern_biguint(bits / 2 - 1, 97) | BigUint::from(1u8));
  let small_neg = -BigInt::from(pattern_biguint(bits / 2 - 1, 101) | BigUint::from(1u8));

  let pairs: Vec<(BigInt, BigInt)> = vec![
    (BigInt::ZERO, BigInt::ZERO),
    (BigInt::from(-1i8), BigInt::from(1i8)),
    (BigInt::ZERO, BigInt::from(1i8)),
    (max_big.clone(), BigInt::from(1i8)),
    (min_big.clone(), BigInt::from(-1i8)),
    (min_big.clone(), BigInt::from(1i8)),
    (max_big.clone(), BigInt::from(-1i8)),
    (pos.clone(), neg.clone()),
    (neg.clone(), pos.clone()),
    (small_pos.clone(), small_neg.clone()),
    (neg.clone(), small_pos.clone()),
    (pos.clone(), small_neg.clone()),
  ];

  for (a_b, b_b) in &pairs {
    let a = i_from_big::<I>(a_b);
    let b = i_from_big::<I>(b_b);

    // Add
    let sum_exact = a_b + b_b;
    let sum_over = sum_exact < min_big || sum_exact > max_big;
    let sum_wrap = wrap_signed(&sum_exact, bits);
    if !sum_over || !checked {
      let a1 = a.clone();
      let addr = limb_addr(&a1);
      let res = a1 + &b;
      assert_eq!(i_to_big(&res), sum_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&res), addr);
      }
      let mut t = a.clone();
      let addr = limb_addr(&t);
      t += &b;
      assert_eq!(i_to_big(&t), sum_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
    } else {
      let mut t = a.clone();
      let addr = limb_addr(&t);
      assert!(catch_unwind(AssertUnwindSafe(|| { t += &b })).is_err());
      assert_eq!(t, a);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
    }

    // Sub (including `&a - b`)
    let sub_exact = a_b - b_b;
    let sub_over = sub_exact < min_big || sub_exact > max_big;
    let sub_wrap = wrap_signed(&sub_exact, bits);
    if !sub_over || !checked {
      let b1 = b.clone();
      let addr = limb_addr(&b1);
      let res = &a - b1;
      assert_eq!(i_to_big(&res), sub_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&res), addr);
      }
      let mut t = a.clone();
      let addr = limb_addr(&t);
      t -= &b;
      assert_eq!(i_to_big(&t), sub_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
    } else {
      let mut t = a.clone();
      let addr = limb_addr(&t);
      assert!(catch_unwind(AssertUnwindSafe(|| { t -= &b })).is_err());
      assert_eq!(t, a);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
    }

    // Mul
    let mul_exact = a_b * b_b;
    let mul_over = mul_exact < min_big || mul_exact > max_big;
    let mul_wrap = wrap_signed(&mul_exact, bits);
    if !mul_over || !checked {
      let a1 = a.clone();
      let addr = limb_addr(&a1);
      let res = a1 * &b;
      assert_eq!(i_to_big(&res), mul_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&res), addr);
      }
      let mut t = a.clone();
      let addr = limb_addr(&t);
      t *= &b;
      assert_eq!(i_to_big(&t), mul_wrap);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
    } else {
      let mut t = a.clone();
      let addr = limb_addr(&t);
      assert!(catch_unwind(AssertUnwindSafe(|| { t *= &b })).is_err());
      assert_eq!(t, a);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
    }

    // Div & Rem (zero divisor and MIN / -1 ALWAYS panic!)
    let div_panics = *b_b == BigInt::ZERO || (*a_b == min_big && *b_b == BigInt::from(-1i8));
    if div_panics {
      let mut t = a.clone();
      let addr = limb_addr(&t);
      assert!(catch_unwind(AssertUnwindSafe(|| { t /= &b })).is_err());
      assert_eq!(t, a);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
      assert!(catch_unwind(AssertUnwindSafe(|| { t %= &b })).is_err());
      assert_eq!(t, a);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
    } else {
      let q_exp = a_b / b_b;
      let r_exp = a_b % b_b;
      let b1 = b.clone();
      let addr = limb_addr(&b1);
      let q = &a / b1;
      assert_eq!(i_to_big(&q), q_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&q), addr);
      }
      let mut tq = a.clone();
      let addr = limb_addr(&tq);
      tq /= &b;
      assert_eq!(i_to_big(&tq), q_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&tq), addr);
      }
      let b2 = b.clone();
      let addr = limb_addr(&b2);
      let r = &a % b2;
      assert_eq!(i_to_big(&r), r_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&r), addr);
      }
      let mut tr = a.clone();
      let addr = limb_addr(&tr);
      tr %= &b;
      assert_eq!(i_to_big(&tr), r_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&tr), addr);
      }
    }

    // Bitwise &, |, ^
    {
      let mut t = a.clone();
      let addr = limb_addr(&t);
      t &= &b;
      assert_eq!(i_to_big(&t), a_b & b_b);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }

      let mut t = a.clone();
      let addr = limb_addr(&t);
      t |= &b;
      assert_eq!(i_to_big(&t), a_b | b_b);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }

      let mut t = a.clone();
      let addr = limb_addr(&t);
      t ^= &b;
      assert_eq!(i_to_big(&t), a_b ^ b_b);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
    }
  }

  // Unary `-`, `!`, `NonZeroInt` `-` and `|=`, and arithmetic shifts (negative + positive).
  for v_b in [&pos, &neg] {
    let v = i_from_big::<I>(v_b);
    let v1 = v.clone();
    let addr = limb_addr(&v1);
    let negated = -v1;
    assert_eq!(i_to_big(&negated), -v_b);
    if IS_BOX {
      assert_eq!(limb_addr(&negated), addr);
    }

    let v2 = v.clone();
    let addr = limb_addr(&v2);
    let flipped = !v2;
    assert_eq!(i_to_big(&flipped), !v_b);
    if IS_BOX {
      assert_eq!(limb_addr(&flipped), addr);
    }

    for n in shift_amounts(bits) {
      let shl_exp = wrap_signed(&(v_b << (n as usize)), bits);
      let shr_exp = v_b >> (n as usize);
      let mut t = v.clone();
      let addr = limb_addr(&t);
      t <<= n;
      assert_eq!(i_to_big(&t), shl_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
      let mut t = v.clone();
      let addr = limb_addr(&t);
      t >>= n;
      assert_eq!(i_to_big(&t), shr_exp);
      if IS_BOX {
        assert_eq!(limb_addr(&t), addr);
      }
    }
  }

  // -MIN panics with overflow checks on, wraps to MIN with overflow checks off.
  let min_i = I::min_value();
  let neg_min = catch_unwind(AssertUnwindSafe(|| -min_i.clone()));
  assert_eq!(neg_min.is_err(), checked);
  if let Ok(v) = neg_min {
    assert_eq!(v, min_i);
  }

  // NonZeroInt `-` and `|=`
  let nz_pos = NzI::new(i_from_big::<I>(&pos)).expect("nonzero");
  let nz_neg = NzI::new(i_from_big::<I>(&neg)).expect("nonzero");
  let nz1 = nz_pos.clone();
  let addr = limb_addr(&*nz1.as_integer());
  let nz_negated = -nz1;
  assert_eq!(i_to_big(&*nz_negated.as_integer()), -&pos);
  if IS_BOX {
    assert_eq!(limb_addr(&*nz_negated.as_integer()), addr);
  }
  let mut nz_t = nz_pos.clone();
  let addr = limb_addr(&*nz_t.as_integer());
  nz_t |= &nz_neg;
  assert_eq!(i_to_big(&*nz_t.as_integer()), &pos | &neg);
  if IS_BOX {
    assert_eq!(limb_addr(&*nz_t.as_integer()), addr);
  }

  // Clamp check sanity
  assert_eq!(
    i_to_big(&I::max_value().saturating_add(&I::one())),
    clamp_signed(&(&max_big + 1u8), &min_big, &max_big)
  );
}

macro_rules! check_wrappers_and_pow {
  ($bits:ty, $n:literal, $repr:ty, $is_box:expr) => {{
    type U = Uint<$bits, $repr>;
    type I = Int<$bits, $repr>;
    let bits = U::BITS;
    let modulus = BigUint::from(1u8) << (bits as usize);
    let max_u = &modulus - 1u8;
    let half_i = BigInt::from(1u8) << ((bits - 1) as usize);
    let min_i_big = -&half_i;
    let max_i_big = &half_i - 1u8;

    let ua_b = pattern_biguint(bits, 131) | BigUint::from(1u8);
    let ub_b = pattern_biguint(bits / 2, 137) | BigUint::from(1u8);
    let ua = u_from_big::<U>(&ua_b);
    let ub = u_from_big::<U>(&ub_b);

    // Wrapping<Uint>: +=, -=, &a - b, *=, /=, %=, -a, <<=, >>= (mod BITS)
    let mut wu = Wrapping(ua.clone());
    let addr = limb_addr(&wu.0);
    wu += &Wrapping(ub.clone());
    assert_eq!(u_to_big(&wu.0), (&ua_b + &ub_b) % &modulus);
    if $is_box {
      assert_eq!(limb_addr(&wu.0), addr);
    }

    let mut wu = Wrapping(ua.clone());
    let addr = limb_addr(&wu.0);
    wu -= &Wrapping(ub.clone());
    let sub_u = if ua_b >= ub_b {
      &ua_b - &ub_b
    } else {
      &modulus + &ua_b - &ub_b
    };
    assert_eq!(u_to_big(&wu.0), sub_u);
    if $is_box {
      assert_eq!(limb_addr(&wu.0), addr);
    }

    let wb = Wrapping(ub.clone());
    let addr = limb_addr(&wb.0);
    let rsub = &Wrapping(ua.clone()) - wb;
    assert_eq!(u_to_big(&rsub.0), sub_u);
    if $is_box {
      assert_eq!(limb_addr(&rsub.0), addr);
    }

    let mut wu = Wrapping(ua.clone());
    let addr = limb_addr(&wu.0);
    wu *= &Wrapping(ub.clone());
    assert_eq!(u_to_big(&wu.0), (&ua_b * &ub_b) % &modulus);
    if $is_box {
      assert_eq!(limb_addr(&wu.0), addr);
    }

    let mut wu = Wrapping(ua.clone());
    let addr = limb_addr(&wu.0);
    wu /= &Wrapping(ub.clone());
    assert_eq!(u_to_big(&wu.0), &ua_b / &ub_b);
    if $is_box {
      assert_eq!(limb_addr(&wu.0), addr);
    }

    let mut wu = Wrapping(ua.clone());
    let addr = limb_addr(&wu.0);
    wu %= &Wrapping(ub.clone());
    assert_eq!(u_to_big(&wu.0), &ua_b % &ub_b);
    if $is_box {
      assert_eq!(limb_addr(&wu.0), addr);
    }

    // Wrapping shift wraps mod bits
    let mut wu = Wrapping(ua.clone());
    let addr = limb_addr(&wu.0);
    wu <<= bits + 17;
    assert_eq!(u_to_big(&wu.0), (&ua_b << 17usize) % &modulus);
    if $is_box {
      assert_eq!(limb_addr(&wu.0), addr);
    }
    let mut wu = Wrapping(ua.clone());
    let addr = limb_addr(&wu.0);
    wu >>= bits + 17;
    assert_eq!(u_to_big(&wu.0), &ua_b >> 17usize);
    if $is_box {
      assert_eq!(limb_addr(&wu.0), addr);
    }

    // Wrapping division by zero leaves target unchanged
    let mut wu = Wrapping(ua.clone());
    let addr = limb_addr(&wu.0);
    let wz = Wrapping(U::zero());
    assert!(catch_unwind(AssertUnwindSafe(|| { wu /= &wz })).is_err());
    assert_eq!(wu.0, ua);
    if $is_box {
      assert_eq!(limb_addr(&wu.0), addr);
    }

    // Saturating<Uint> and Saturating<Int>
    let mut su = Saturating(U::max_value());
    let addr = limb_addr(&su.0);
    su += &Saturating(ub.clone());
    assert_eq!(u_to_big(&su.0), max_u);
    if $is_box {
      assert_eq!(limb_addr(&su.0), addr);
    }

    let mut su = Saturating(ub.clone());
    let addr = limb_addr(&su.0);
    su -= &Saturating(U::max_value());
    assert_eq!(u_to_big(&su.0), BigUint::ZERO);
    if $is_box {
      assert_eq!(limb_addr(&su.0), addr);
    }

    let mut su = Saturating(U::max_value());
    let addr = limb_addr(&su.0);
    su *= &Saturating(U::from(2u8));
    assert_eq!(u_to_big(&su.0), max_u);
    if $is_box {
      assert_eq!(limb_addr(&su.0), addr);
    }

    // Saturating<Int>: MIN /= -1 saturates to MAX, MIN %= -1 panics leaving target unchanged,
    // -Saturating(MIN) saturates to MAX keeping box!
    let mut si = Saturating(I::min_value());
    let addr = limb_addr(&si.0);
    let sm1 = Saturating(I::from(-1i8));
    assert!(catch_unwind(AssertUnwindSafe(|| { si %= &sm1 })).is_err());
    assert_eq!(si.0, I::min_value());
    if $is_box {
      assert_eq!(limb_addr(&si.0), addr);
    }
    si /= &sm1;
    assert_eq!(i_to_big(&si.0), max_i_big);
    if $is_box {
      assert_eq!(limb_addr(&si.0), addr);
    }

    let smin = Saturating(I::min_value());
    let addr = limb_addr(&smin.0);
    let sneg = -smin;
    assert_eq!(i_to_big(&sneg.0), max_i_big);
    if $is_box {
      assert_eq!(limb_addr(&sneg.0), addr);
    }

    let mut si = Saturating(I::min_value());
    let addr = limb_addr(&si.0);
    si += &Saturating(I::from(-1i8));
    assert_eq!(i_to_big(&si.0), min_i_big);
    if $is_box {
      assert_eq!(limb_addr(&si.0), addr);
    }

    // FixedBits operators and shifts (including >= bits)
    type FB = FixedBits<$bits, $repr>;
    let fa = FB::from_uint(ua.clone());
    let fb = FB::from_uint(ub.clone());
    let mut ft = fa.clone();
    let addr = limb_addr(ft.as_uint());
    ft ^= &fb;
    assert_eq!(u_to_big(ft.as_uint()), &ua_b ^ &ub_b);
    if $is_box {
      assert_eq!(limb_addr(ft.as_uint()), addr);
    }
    ft <<= 65u32;
    assert_eq!(
      u_to_big(ft.as_uint()),
      ((&ua_b ^ &ub_b) << 65usize) % &modulus
    );
    if $is_box {
      assert_eq!(limb_addr(ft.as_uint()), addr);
    }
    ft >>= bits;
    assert_eq!(u_to_big(ft.as_uint()), BigUint::ZERO);
    if $is_box {
      assert_eq!(limb_addr(ft.as_uint()), addr);
    }

    // Pow<u32> under num-traits
    #[cfg(feature = "num-traits")]
    {
      let base_b = pattern_biguint(bits / 4, 151) | BigUint::from(1u8);
      let base = u_from_big::<U>(&base_b);
      let p1 = base.clone();
      let addr = limb_addr(&p1);
      let res = Pow::pow(p1, 3u32);
      assert_eq!(u_to_big(&res), BigUint::pow(&base_b, 3u32));
      if $is_box {
        assert_eq!(limb_addr(&res), addr);
      }

      let wbase = Wrapping(ua.clone());
      let addr = limb_addr(&wbase.0);
      let wres = Pow::pow(wbase, 3u32);
      assert_eq!(u_to_big(&wres.0), BigUint::pow(&ua_b, 3u32) % &modulus);
      if $is_box {
        assert_eq!(limb_addr(&wres.0), addr);
      }

      let sbase = Saturating(ua.clone());
      let addr = limb_addr(&sbase.0);
      let sres = Pow::pow(sbase, 3u32);
      let exact_pow = BigUint::pow(&ua_b, 3u32);
      let sat_exp = if exact_pow > max_u {
        &max_u
      } else {
        &exact_pow
      };
      assert_eq!(u_to_big(&sres.0), *sat_exp);
      if $is_box {
        assert_eq!(limb_addr(&sres.0), addr);
      }
    }
  }};
}

#[cfg(any(feature = "std", feature = "alloc"))]
macro_rules! check_shared_storages {
  ($bits:ty, $n:literal, $pointer:ident) => {{
    type U = Uint<$bits, $pointer<[u64; $n]>>;
    type I = Int<$bits, $pointer<[u64; $n]>>;
    let a = u_from_big::<U>(&pattern_biguint(U::BITS, 211));
    let b = u_from_big::<U>(&(pattern_biguint(U::BITS / 2, 223) | BigUint::from(1u8)));
    let keep_a = a.clone();
    let keep_b = b.clone();
    let addr_a = limb_addr(&keep_a);
    let addr_b = limb_addr(&keep_b);

    let sum = a.clone() + &b;
    assert_ne!(limb_addr(&sum), addr_a);
    assert_eq!(u_to_big(&keep_a), u_to_big(&a));

    let diff = &a - b.clone();
    assert_ne!(limb_addr(&diff), addr_b);
    assert_eq!(u_to_big(&keep_b), u_to_big(&b));

    let quot = &a / b.clone();
    assert_ne!(limb_addr(&quot), addr_b);
    assert_eq!(u_to_big(&quot), u_to_big(&a) / u_to_big(&b));

    let ia = i_from_big::<I>(&BigInt::from(pattern_biguint(I::BITS - 1, 227)));
    let keep_ia = ia.clone();
    let addr_ia = limb_addr(&keep_ia);
    let neg_ia = -ia;
    assert_ne!(limb_addr(&neg_ia), addr_ia);
    assert_eq!(i_to_big(&neg_ia), -i_to_big(&keep_ia));
  }};
}

macro_rules! check_width {
  ($bits:ty, $n:literal) => {{
    check_uint::<Uint<$bits, [u64; $n]>, NonZeroUint<$bits, [u64; $n]>, false>();
    check_int::<Int<$bits, [u64; $n]>, NonZeroInt<$bits, [u64; $n]>, false>();
    check_wrappers_and_pow!($bits, $n, [u64; $n], false);

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      check_uint::<Uint<$bits, Box<[u64; $n]>>, NonZeroUint<$bits, Box<[u64; $n]>>, true>();
      check_int::<Int<$bits, Box<[u64; $n]>>, NonZeroInt<$bits, Box<[u64; $n]>>, true>();
      check_wrappers_and_pow!($bits, $n, Box<[u64; $n]>, true);
      check_shared_storages!($bits, $n, Rc);
    }
    #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
    {
      check_shared_storages!($bits, $n, Arc);
    }
  }};
}

#[test]
fn assign_256_4096_4160_partial_and_spare() {
  check_width!(U256, 4);
  check_byte_order::<Uint<U256, [u64; 4]>, false>();
  check_width!(U4160, 65);
  check_byte_order::<Uint<U4160, [u64; 65]>, false>();
  check_width!(U4157, 65);
  // Spare limbs above the 512-byte staging limit: 130 logical bits in 65 u64 limbs (520 bytes).
  check_width!(U130, 65);
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    check_byte_order::<Uint<U256, Box<[u64; 4]>>, true>();
    check_byte_order::<Uint<U4160, Box<[u64; 65]>>, true>();
  }
  if !cfg!(miri) {
    check_width!(U4096, 64);
    check_width!(U4096, 65);
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      check_byte_order::<Uint<U4096, Box<[u64; 64]>>, true>();
      check_byte_order::<Uint<U4096, Box<[u64; 65]>>, true>();
    }
  }
}

#[test]
fn assign_8192_and_partial() {
  if cfg!(miri) {
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      check_uint::<Uint<U8192, Box<[u64; 128]>>, NonZeroUint<U8192, Box<[u64; 128]>>, true>();
    }
    return;
  }
  check_width!(U8192, 128);
  check_width!(U8189, 128);
}

#[test]
fn assign_65536() {
  if cfg!(miri) {
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      type U = Uint<U65536, Box<[u64; 1024]>>;
      let mut a = U::max_value();
      let one = U::one();
      let addr = limb_addr(&a);
      a -= &one;
      assert_eq!(limb_addr(&a), addr);
      a += &one;
      assert_eq!(a, U::max_value());
      assert_eq!(limb_addr(&a), addr);
      let z = U::zero();
      assert!(catch_unwind(AssertUnwindSafe(|| { a /= &z })).is_err());
      assert_eq!(a, U::max_value());
      assert_eq!(limb_addr(&a), addr);
    }
    return;
  }
  check_width!(U65536, 1024);
}

#[test]
fn rotations_every_limb_count_small_width() {
  macro_rules! check_rotations {
    ($bits:ty, $n:literal, $repr:ty) => {{
      type U = Uint<$bits, $repr>;
      type I = Int<$bits, $repr>;
      let bits = U::BITS;
      let modulus = BigUint::from(1u8) << (bits as usize);
      let a_b = pattern_biguint(bits, 307);
      let u = u_from_big::<U>(&a_b);
      let i = i_from_big::<I>(&wrap_signed(&BigInt::from(a_b.clone()), bits));

      for k in 0..=($n as u32) {
        for off in [0u32, 1, 17, 63] {
          let n = (k * 64 + off) % bits;
          let rot_l = ((&a_b << (n as usize)) % &modulus) | (&a_b >> ((bits - n) as usize));
          let rot_r = (&a_b >> (n as usize)) | ((&a_b << ((bits - n) as usize)) % &modulus);
          assert_eq!(u_to_big(&u.rotate_left(n)), rot_l);
          assert_eq!(u_to_big(&u.rotate_right(n)), rot_r);
          assert_eq!(
            i_to_big(&i.rotate_left(n)),
            wrap_signed(&BigInt::from(rot_l.clone()), bits)
          );
          assert_eq!(
            i_to_big(&i.rotate_right(n)),
            wrap_signed(&BigInt::from(rot_r.clone()), bits)
          );
        }
      }
      assert_eq!(u.reverse_bits().reverse_bits(), u);
      assert_eq!(i.reverse_bits().reverse_bits(), i);
    }};
  }

  check_rotations!(U256, 4, [u64; 4]);
  check_rotations!(U320, 5, [u64; 5]);
  check_rotations!(U253, 4, [u64; 4]);
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    check_rotations!(U256, 4, Box<[u64; 4]>);
    check_rotations!(U320, 5, Box<[u64; 5]>);
    check_rotations!(U253, 4, Box<[u64; 4]>);
  }
}

#[test]
fn fixed_bytes_and_hash_in_place() {
  macro_rules! check_bytes {
    ($bits:ty, $repr:ty, $is_box:expr) => {{
      type B = FixedBytes<$bits, $repr>;
      type H = FixedHash<$bits, $repr>;
      let bits = B::BITS;
      let bytes_len = B::BYTES;
      let modulus = BigUint::from(1u8) << (bits as usize);
      let max_b = &modulus - 1u8;

      let a_b = pattern_biguint(bits, 401);
      let b_b = pattern_biguint(bits, 409);
      let mut a_be = a_b.to_bytes_be();
      if a_be.len() < bytes_len {
        let mut pad = vec![0u8; bytes_len - a_be.len()];
        pad.extend_from_slice(&a_be);
        a_be = pad;
      }
      let mut b_be = b_b.to_bytes_be();
      if b_be.len() < bytes_len {
        let mut pad = vec![0u8; bytes_len - b_be.len()];
        pad.extend_from_slice(&b_be);
        b_be = pad;
      }

      let a = <B as FixedByteSeq>::try_from_slice(&a_be).expect("valid a");
      let b = <B as FixedByteSeq>::try_from_slice(&b_be).expect("valid b");

      let to_big = |v: &B| -> BigUint {
        let mut out = vec![0u8; bytes_len];
        v.copy_be_bytes_to(&mut out);
        BigUint::from_bytes_be(&out)
      };

      // Bitwise &, |, ^, !
      let mut t = a.clone();
      let addr = core::ptr::from_ref(t.as_words()) as usize;
      t &= &b;
      assert_eq!(to_big(&t), &a_b & &b_b);
      if $is_box {
        assert_eq!(core::ptr::from_ref(t.as_words()) as usize, addr);
      }

      let mut t = a.clone();
      let addr = core::ptr::from_ref(t.as_words()) as usize;
      t |= &b;
      assert_eq!(to_big(&t), &a_b | &b_b);
      if $is_box {
        assert_eq!(core::ptr::from_ref(t.as_words()) as usize, addr);
      }

      let mut t = a.clone();
      let addr = core::ptr::from_ref(t.as_words()) as usize;
      t ^= &b;
      assert_eq!(to_big(&t), &a_b ^ &b_b);
      if $is_box {
        assert_eq!(core::ptr::from_ref(t.as_words()) as usize, addr);
      }

      let a1 = a.clone();
      let addr = core::ptr::from_ref(a1.as_words()) as usize;
      let flipped = !a1;
      assert_eq!(to_big(&flipped), &max_b ^ &a_b);
      if $is_box {
        assert_eq!(core::ptr::from_ref(flipped.as_words()) as usize, addr);
      }

      let b1 = b.clone();
      let addr = core::ptr::from_ref(b1.as_words()) as usize;
      let xored = &a ^ b1;
      assert_eq!(to_big(&xored), &a_b ^ &b_b);
      if $is_box {
        assert_eq!(core::ptr::from_ref(xored.as_words()) as usize, addr);
      }

      // Shifts: 0, 1, byte, limb, limb+1, bits-1, bits, bits+17
      for n in [0u32, 1, 8, 9, 64, 65, bits - 1, bits, bits + 17] {
        let shl_exp = if n >= bits {
          BigUint::ZERO
        } else {
          (&a_b << (n as usize)) % &modulus
        };
        let shr_exp = if n >= bits {
          BigUint::ZERO
        } else {
          &a_b >> (n as usize)
        };

        let mut t = a.clone();
        let addr = core::ptr::from_ref(t.as_words()) as usize;
        t <<= n;
        assert_eq!(to_big(&t), shl_exp);
        if $is_box {
          assert_eq!(core::ptr::from_ref(t.as_words()) as usize, addr);
        }

        let mut t = a.clone();
        let addr = core::ptr::from_ref(t.as_words()) as usize;
        t >>= n;
        assert_eq!(to_big(&t), shr_exp);
        if $is_box {
          assert_eq!(core::ptr::from_ref(t.as_words()) as usize, addr);
        }
      }

      // FixedHash delegates to FixedBytes and preserves box address.
      let mut h = H::from_fixed_bytes(a.clone());
      let hb = H::from_fixed_bytes(b.clone());
      let addr = core::ptr::from_ref(h.as_fixed_bytes().as_words()) as usize;
      h ^= &hb;
      assert_eq!(to_big(h.as_fixed_bytes()), &a_b ^ &b_b);
      if $is_box {
        assert_eq!(
          core::ptr::from_ref(h.as_fixed_bytes().as_words()) as usize,
          addr
        );
      }
      h <<= 65u32;
      assert_eq!(
        to_big(h.as_fixed_bytes()),
        ((&a_b ^ &b_b) << 65usize) % &modulus
      );
      if $is_box {
        assert_eq!(
          core::ptr::from_ref(h.as_fixed_bytes().as_words()) as usize,
          addr
        );
      }
    }};
  }

  check_bytes!(U256, [u64; 4], false);
  check_bytes!(U4160, [u64; 65], false);
  check_bytes!(U4157, [u64; 65], false);
  check_bytes!(U4160, [u8; 520], false);
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    check_bytes!(U256, Box<[u64; 4]>, true);
    check_bytes!(U4160, Box<[u64; 65]>, true);
    check_bytes!(U4157, Box<[u64; 65]>, true);
    check_bytes!(U4160, Box<[u8; 520]>, true);
    if !cfg!(miri) {
      check_bytes!(U8192, Box<[u64; 128]>, true);
      check_bytes!(U65536, Box<[u64; 1024]>, true);
    }
  }
}

fn check_overflow_owned_uint<U>()
where
  U: FixedInteger
    + IntegerOne
    + IntegerBytes
    + IntegerMath
    + OverflowingOps
    + WrappingOps
    + Clone
    + PartialEq
    + Debug
    + for<'a> Add<&'a U, Output = U>
    + for<'a> Sub<&'a U, Output = U>
    + for<'a> Mul<&'a U, Output = U>,
  for<'a> &'a U: Add<&'a U, Output = U> + Sub<&'a U, Output = U> + Mul<&'a U, Output = U>,
{
  let bits = U::BITS;
  let checked = overflow_checks_enabled();
  let max_u = U::max_value();
  let min_u = U::min_value();
  let one = U::one();
  let two = u_from_big::<U>(&BigUint::from(2u8));
  let three = u_from_big::<U>(&BigUint::from(3u8));
  // Lengths adding up to width + 1 and width + 2 (both non-zero).
  let half_hi = bits.div_ceil(2);
  let half_lo = bits + 1 - half_hi;
  let len_plus_1_a = u_from_big::<U>(&(BigUint::from(1u8) << (half_hi as usize - 1)));
  let len_plus_1_b = u_from_big::<U>(&(BigUint::from(1u8) << (half_lo as usize - 1)));
  let len_plus_2_a =
    u_from_big::<U>(&((BigUint::from(1u8) << (half_hi as usize - 1)) | BigUint::from(1u8)));
  let len_plus_2_b = if half_lo < bits {
    u_from_big::<U>(&(BigUint::from(1u8) << (half_lo as usize)))
  } else {
    max_u.clone()
  };

  let pairs = [
    (max_u.clone(), two.clone()),
    (min_u.clone(), two.clone()),
    (len_plus_1_a, len_plus_1_b),
    (len_plus_2_a, len_plus_2_b),
    (two.clone(), three.clone()),
  ];

  for (a, b) in &pairs {
    // Owned addition: x + &y
    let (w_add, add_over) = a.overflowing_add(b);
    assert_eq!(w_add, a.wrapping_add(b));
    if !add_over || !checked {
      assert_eq!(a.clone() + b, a + b);
      assert_eq!(a.clone() + b, w_add);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| a.clone() + b)).is_err());
    }

    // Owned subtraction: x - &y
    let (w_sub, sub_over) = a.overflowing_sub(b);
    assert_eq!(w_sub, a.wrapping_sub(b));
    if !sub_over || !checked {
      assert_eq!(a.clone() - b, a - b);
      assert_eq!(a.clone() - b, w_sub);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| a.clone() - b)).is_err());
    }

    // Owned multiplication: x * &y
    let (w_mul, mul_over) = a.overflowing_mul(b);
    assert_eq!(w_mul, a.wrapping_mul(b));
    if !mul_over || !checked {
      assert_eq!(a.clone() * b, a * b);
      assert_eq!(a.clone() * b, w_mul);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| a.clone() * b)).is_err());
    }
  }

  // Power: x.pow(n)
  for (base, exp) in [(max_u, 2u32), (two, bits), (one, 3u32), (three, 2u32)] {
    let (w_pow, pow_over) = base.overflowing_pow(exp);
    assert_eq!(w_pow, base.wrapping_pow(exp));
    if !pow_over || !checked {
      assert_eq!(IntegerMath::pow(&base, exp), w_pow);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| IntegerMath::pow(&base, exp))).is_err());
    }
  }
}

fn check_overflow_assign_uint<U>()
where
  U: FixedInteger
    + IntegerOne
    + IntegerBytes
    + IntegerMath
    + OverflowingOps
    + WrappingOps
    + Clone
    + PartialEq
    + Debug
    + for<'a> Add<&'a U, Output = U>
    + for<'a> AddAssign<&'a U>
    + for<'a> Sub<&'a U, Output = U>
    + for<'a> SubAssign<&'a U>
    + for<'a> Mul<&'a U, Output = U>
    + for<'a> MulAssign<&'a U>
    + ShlAssign<u32>,
  for<'a> &'a U:
    Add<&'a U, Output = U> + Sub<&'a U, Output = U> + Mul<&'a U, Output = U> + Shl<u32, Output = U>,
{
  check_overflow_owned_uint::<U>();

  let bits = U::BITS;
  let checked = overflow_checks_enabled();
  let max_u = U::max_value();
  let min_u = U::min_value();
  let two = u_from_big::<U>(&BigUint::from(2u8));
  let three = u_from_big::<U>(&BigUint::from(3u8));
  let half_hi = bits.div_ceil(2);
  let half_lo = bits + 1 - half_hi;
  let len_plus_1_a = u_from_big::<U>(&(BigUint::from(1u8) << (half_hi as usize - 1)));
  let len_plus_1_b = u_from_big::<U>(&(BigUint::from(1u8) << (half_lo as usize - 1)));
  let len_plus_2_a =
    u_from_big::<U>(&((BigUint::from(1u8) << (half_hi as usize - 1)) | BigUint::from(1u8)));
  let len_plus_2_b = if half_lo < bits {
    u_from_big::<U>(&(BigUint::from(1u8) << (half_lo as usize)))
  } else {
    max_u.clone()
  };

  let pairs = [
    (max_u.clone(), two.clone()),
    (min_u, two.clone()),
    (len_plus_1_a, len_plus_1_b),
    (len_plus_2_a, len_plus_2_b),
    (two.clone(), three),
  ];

  for (a, b) in &pairs {
    // +=
    let (w_add, add_over) = a.overflowing_add(b);
    let mut t = a.clone();
    if !add_over || !checked {
      t += b;
      assert_eq!(t, a + b);
      assert_eq!(t, w_add);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| t += b)).is_err());
      assert_eq!(t, *a);
    }

    // -=
    let (w_sub, sub_over) = a.overflowing_sub(b);
    let mut t = a.clone();
    if !sub_over || !checked {
      t -= b;
      assert_eq!(t, a - b);
      assert_eq!(t, w_sub);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| t -= b)).is_err());
      assert_eq!(t, *a);
    }

    // *=
    let (w_mul, mul_over) = a.overflowing_mul(b);
    let mut t = a.clone();
    if !mul_over || !checked {
      t *= b;
      assert_eq!(t, a * b);
      assert_eq!(t, w_mul);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| t *= b)).is_err());
      assert_eq!(t, *a);
    }
  }

  // <<=
  for (val, shift) in [(&max_u, 1u32), (&max_u, bits), (&two, 1u32), (&two, bits)] {
    let (w_shl, shl_over) = val.overflowing_shl(shift);
    assert_eq!(w_shl, val.wrapping_shl(shift));
    let mut t = val.clone();
    if !shl_over || !checked {
      t <<= shift;
      assert_eq!(t, val << shift);
      assert_eq!(t, w_shl);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| t <<= shift)).is_err());
      assert_eq!(t, *val);
    }
  }
}

fn check_overflow_owned_int<I>()
where
  I: FixedInteger
    + IntegerOne
    + IntegerBytes
    + IntegerMath
    + OverflowingOps
    + WrappingOps
    + Clone
    + PartialEq
    + Debug
    + Neg<Output = I>
    + for<'a> Add<&'a I, Output = I>
    + for<'a> Sub<&'a I, Output = I>
    + for<'a> Mul<&'a I, Output = I>,
  for<'a> &'a I:
    Neg<Output = I> + Add<&'a I, Output = I> + Sub<&'a I, Output = I> + Mul<&'a I, Output = I>,
{
  let bits = I::BITS;
  let checked = overflow_checks_enabled();
  let max_i = I::max_value();
  let min_i = I::min_value();
  let neg_one = i_from_big::<I>(&BigInt::from(-1i8));
  let two = i_from_big::<I>(&BigInt::from(2i8));
  let three = i_from_big::<I>(&BigInt::from(3i8));
  // Signed lengths: Limit for negative product (a_bits + b_bits == bits + 1) and Overflows (bits + 2).
  let half_hi = bits.div_ceil(2);
  let half_lo = bits + 1 - half_hi;
  let limit_a = i_from_big::<I>(&-(BigInt::from(1u8) << (half_hi as usize - 1)));
  let limit_b = i_from_big::<I>(&(BigInt::from(1u8) << (half_lo as usize - 1)));
  let over_a =
    i_from_big::<I>(&-((BigInt::from(1u8) << (half_hi as usize - 1)) | BigInt::from(1u8)));
  let over_b = if half_lo < bits - 1 {
    i_from_big::<I>(&(BigInt::from(1u8) << (half_lo as usize)))
  } else {
    max_i.clone()
  };

  let pairs = [
    (max_i.clone(), two.clone()),
    (min_i.clone(), neg_one.clone()),
    (min_i.clone(), two.clone()),
    (limit_a, limit_b),
    (over_a, over_b),
    (two.clone(), three.clone()),
  ];

  for (a, b) in &pairs {
    // Owned addition: x + &y
    let (w_add, add_over) = a.overflowing_add(b);
    assert_eq!(w_add, a.wrapping_add(b));
    if !add_over || !checked {
      assert_eq!(a.clone() + b, a + b);
      assert_eq!(a.clone() + b, w_add);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| a.clone() + b)).is_err());
    }

    // Owned subtraction: x - &y
    let (w_sub, sub_over) = a.overflowing_sub(b);
    assert_eq!(w_sub, a.wrapping_sub(b));
    if !sub_over || !checked {
      assert_eq!(a.clone() - b, a - b);
      assert_eq!(a.clone() - b, w_sub);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| a.clone() - b)).is_err());
    }

    // Owned multiplication: x * &y
    let (w_mul, mul_over) = a.overflowing_mul(b);
    assert_eq!(w_mul, a.wrapping_mul(b));
    if !mul_over || !checked {
      assert_eq!(a.clone() * b, a * b);
      assert_eq!(a.clone() * b, w_mul);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| a.clone() * b)).is_err());
    }
  }

  // Unary negation: -x
  for val in [&min_i, &max_i, &neg_one, &two] {
    let (w_neg, neg_over) = val.overflowing_neg();
    assert_eq!(w_neg, val.wrapping_neg());
    if !neg_over || !checked {
      assert_eq!(-val.clone(), -val);
      assert_eq!(-val.clone(), w_neg);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| -val.clone())).is_err());
    }
  }

  // Power: x.pow(n)
  for (base, exp) in [(max_i, 2u32), (min_i, 2u32), (two, bits), (three, 2u32)] {
    let (w_pow, pow_over) = base.overflowing_pow(exp);
    assert_eq!(w_pow, base.wrapping_pow(exp));
    if !pow_over || !checked {
      assert_eq!(IntegerMath::pow(&base, exp), w_pow);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| IntegerMath::pow(&base, exp))).is_err());
    }
  }
}

fn check_overflow_assign_int<I>()
where
  I: FixedInteger
    + IntegerOne
    + IntegerBytes
    + IntegerMath
    + OverflowingOps
    + WrappingOps
    + Clone
    + PartialEq
    + Debug
    + Neg<Output = I>
    + for<'a> Add<&'a I, Output = I>
    + for<'a> AddAssign<&'a I>
    + for<'a> Sub<&'a I, Output = I>
    + for<'a> SubAssign<&'a I>
    + for<'a> Mul<&'a I, Output = I>
    + for<'a> MulAssign<&'a I>
    + ShlAssign<u32>,
  for<'a> &'a I: Neg<Output = I>
    + Add<&'a I, Output = I>
    + Sub<&'a I, Output = I>
    + Mul<&'a I, Output = I>
    + Shl<u32, Output = I>,
{
  check_overflow_owned_int::<I>();

  let bits = I::BITS;
  let checked = overflow_checks_enabled();
  let max_i = I::max_value();
  let min_i = I::min_value();
  let neg_one = i_from_big::<I>(&BigInt::from(-1i8));
  let two = i_from_big::<I>(&BigInt::from(2i8));
  let three = i_from_big::<I>(&BigInt::from(3i8));
  let half_hi = bits.div_ceil(2);
  let half_lo = bits + 1 - half_hi;
  let limit_a = i_from_big::<I>(&-(BigInt::from(1u8) << (half_hi as usize - 1)));
  let limit_b = i_from_big::<I>(&(BigInt::from(1u8) << (half_lo as usize - 1)));
  let over_a =
    i_from_big::<I>(&-((BigInt::from(1u8) << (half_hi as usize - 1)) | BigInt::from(1u8)));
  let over_b = if half_lo < bits - 1 {
    i_from_big::<I>(&(BigInt::from(1u8) << (half_lo as usize)))
  } else {
    max_i.clone()
  };

  let pairs = [
    (max_i.clone(), two.clone()),
    (min_i.clone(), neg_one),
    (min_i.clone(), two.clone()),
    (limit_a, limit_b),
    (over_a, over_b),
    (two.clone(), three),
  ];

  for (a, b) in &pairs {
    // +=
    let (w_add, add_over) = a.overflowing_add(b);
    let mut t = a.clone();
    if !add_over || !checked {
      t += b;
      assert_eq!(t, a + b);
      assert_eq!(t, w_add);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| t += b)).is_err());
      assert_eq!(t, *a);
    }

    // -=
    let (w_sub, sub_over) = a.overflowing_sub(b);
    let mut t = a.clone();
    if !sub_over || !checked {
      t -= b;
      assert_eq!(t, a - b);
      assert_eq!(t, w_sub);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| t -= b)).is_err());
      assert_eq!(t, *a);
    }

    // *=
    let (w_mul, mul_over) = a.overflowing_mul(b);
    let mut t = a.clone();
    if !mul_over || !checked {
      t *= b;
      assert_eq!(t, a * b);
      assert_eq!(t, w_mul);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| t *= b)).is_err());
      assert_eq!(t, *a);
    }
  }

  // <<=
  for (val, shift) in [(&min_i, 1u32), (&min_i, bits), (&two, 1u32), (&two, bits)] {
    let (w_shl, shl_over) = val.overflowing_shl(shift);
    assert_eq!(w_shl, val.wrapping_shl(shift));
    let mut t = val.clone();
    if !shl_over || !checked {
      t <<= shift;
      assert_eq!(t, val << shift);
      assert_eq!(t, w_shl);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| t <<= shift)).is_err());
      assert_eq!(t, *val);
    }
  }
}

#[cfg(feature = "num-traits")]
fn check_overflow_owned_pow<T>(cases: &[(T, u32)])
where
  T: IntegerMath + OverflowingOps + WrappingOps + Pow<u32, Output = T> + Clone + PartialEq + Debug,
{
  let checked = overflow_checks_enabled();
  for (base, exp) in cases {
    let (w_pow, pow_over) = base.overflowing_pow(*exp);
    assert_eq!(w_pow, base.wrapping_pow(*exp));
    if !pow_over || !checked {
      assert_eq!(Pow::pow(base.clone(), *exp), IntegerMath::pow(base, *exp));
      assert_eq!(Pow::pow(base.clone(), *exp), w_pow);
    } else {
      assert!(catch_unwind(AssertUnwindSafe(|| Pow::pow(base.clone(), *exp))).is_err());
    }
  }
}

#[cfg(feature = "num-traits")]
fn check_overflow_owned_pow_uint<U>()
where
  U: FixedInteger
    + IntegerOne
    + IntegerBytes
    + IntegerMath
    + OverflowingOps
    + WrappingOps
    + Pow<u32, Output = U>
    + Clone
    + PartialEq
    + Debug,
{
  let bits = U::BITS;
  let max_u = U::max_value();
  let one = U::one();
  let two = u_from_big::<U>(&BigUint::from(2u8));
  let three = u_from_big::<U>(&BigUint::from(3u8));
  check_overflow_owned_pow(&[
    (max_u.clone(), 2u32),
    (max_u, 3u32),
    (two, bits),
    (one, 3u32),
    (three, 2u32),
  ]);
}

#[cfg(feature = "num-traits")]
fn check_overflow_owned_pow_int<I>()
where
  I: FixedInteger
    + IntegerBytes
    + IntegerMath
    + OverflowingOps
    + WrappingOps
    + Pow<u32, Output = I>
    + Clone
    + PartialEq
    + Debug,
{
  let bits = I::BITS;
  let max_i = I::max_value();
  let min_i = I::min_value();
  let two = i_from_big::<I>(&BigInt::from(2i8));
  let three = i_from_big::<I>(&BigInt::from(3i8));
  check_overflow_owned_pow(&[
    (max_i.clone(), 2u32),
    (max_i, 3u32),
    (min_i, 2u32),
    (two, bits),
    (three, 2u32),
  ]);
}

#[test]
fn overflowing_assignments_agree_with_borrowed_operands_in_both_modes() {
  macro_rules! check_storage_width {
    ($bits:ty, $n:literal) => {{
      check_overflow_assign_uint::<Uint<$bits, [u64; $n]>>();
      check_overflow_assign_int::<Int<$bits, [u64; $n]>>();
      #[cfg(feature = "num-traits")]
      {
        check_overflow_owned_pow_uint::<Uint<$bits, [u64; $n]>>();
        check_overflow_owned_pow_int::<Int<$bits, [u64; $n]>>();
      }
      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        check_overflow_assign_uint::<Uint<$bits, Box<[u64; $n]>>>();
        check_overflow_assign_int::<Int<$bits, Box<[u64; $n]>>>();
        check_overflow_owned_uint::<Uint<$bits, Rc<[u64; $n]>>>();
        check_overflow_owned_int::<Int<$bits, Rc<[u64; $n]>>>();
        #[cfg(feature = "num-traits")]
        {
          check_overflow_owned_pow_uint::<Uint<$bits, Box<[u64; $n]>>>();
          check_overflow_owned_pow_int::<Int<$bits, Box<[u64; $n]>>>();
          check_overflow_owned_pow_uint::<Uint<$bits, Rc<[u64; $n]>>>();
          check_overflow_owned_pow_int::<Int<$bits, Rc<[u64; $n]>>>();
        }
      }
    }};
  }

  // N = 1: 8, 63, 64 bits
  check_storage_width!(U8, 1);
  check_storage_width!(U63, 1);
  check_storage_width!(U64, 1);

  // N = 64: 8, 4095, 4096 bits (at BOX_INLINE_BYTES = 512)
  check_storage_width!(U8, 64);
  if !cfg!(miri) {
    check_storage_width!(U4095, 64);
    check_storage_width!(U4096, 64);
  }

  // N = 65: 8, 4159, 4160 bits (above BOX_INLINE_BYTES = 512)
  check_storage_width!(U8, 65);
  if !cfg!(miri) {
    check_storage_width!(U4159, 65);
    check_storage_width!(U4160, 65);
  }

  // N = 129: 8, 8255, 8256 bits
  check_storage_width!(U8, 129);
  if !cfg!(miri) {
    check_storage_width!(U8255, 129);
    check_storage_width!(U8256, 129);
  }
}
