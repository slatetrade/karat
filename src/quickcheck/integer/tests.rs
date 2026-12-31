//! Tests of `quickcheck::Arbitrary` generation and shrinking for [`Uint`], [`Int`],
//! [`NonZeroUint`], [`NonZeroInt`], [`FixedBits`], [`Wrapping`], and [`Saturating`].

use std::{vec, vec::Vec};

use ::quickcheck::{Arbitrary, Gen};
use typenum::{U0, U1, U7, U8, U16, U32, U63, U64, U65, U100, U128, U256, U4096};

#[cfg(any(feature = "std", feature = "alloc"))]
use crate::ArrayInteger;
use crate::{
  FixedBits, FixedByteSeq, FixedBytes, FixedInteger, FixedNonZero, Int, IntegerBytes, NonZeroInt,
  NonZeroUint, Saturating, Uint, Wrapping,
  sample::integer::tests::{
    INT_SAMPLES, assert_canonical_int, assert_canonical_uint, check_int_values, check_uint_values,
    int_to_big, uint_to_big,
  },
};

fn seeded() -> Gen {
  Gen::from_size_and_seed(100, 0x9c4e_1001)
}

#[test]
fn uint_and_int_quickcheck_cover_widths_edges_and_shrinking_bounds() {
  macro_rules! check_u {
    ($b:ty, $r:ty) => {{
      let mut g = seeded();
      let vals: Vec<Uint<$b, $r>> = (0..INT_SAMPLES)
        .map(|_| <Uint<$b, $r> as Arbitrary>::arbitrary(&mut g))
        .collect();
      check_uint_values(stringify!(Uint<$b, $r>), &vals);
      let max_len = (<$b as typenum::Unsigned>::U32 as usize) + 2;
      for v in vals.iter().take(64) {
        let orig = uint_to_big(v);
        let shrunk: Vec<Uint<$b, $r>> = v.shrink().take(max_len + 1).collect();
        assert!(shrunk.len() <= max_len, "non-terminating shrink");
        for cand in &shrunk {
          assert_canonical_uint(cand);
          assert_ne!(cand, v, "shrink yielded self");
          assert!(uint_to_big(cand) < orig, "candidate not strictly simpler");
        }
      }
    }};
  }
  macro_rules! check_i {
    ($b:ty, $r:ty) => {{
      let mut g = seeded();
      let vals: Vec<Int<$b, $r>> = (0..INT_SAMPLES)
        .map(|_| <Int<$b, $r> as Arbitrary>::arbitrary(&mut g))
        .collect();
      check_int_values(stringify!(Int<$b, $r>), &vals);
      let max_len = (<$b as typenum::Unsigned>::U32 as usize) + 3;
      for v in vals.iter().take(64) {
        let orig = int_to_big(v);
        let orig_neg = orig < num_bigint::BigInt::ZERO;
        let orig_mag = orig.magnitude().clone();
        let shrunk: Vec<Int<$b, $r>> = v.shrink().take(max_len + 1).collect();
        assert!(shrunk.len() <= max_len, "non-terminating shrink");
        for cand in &shrunk {
          assert_canonical_int(cand);
          assert_ne!(cand, v, "shrink yielded self");
          let cb = int_to_big(cand);
          let c_mag = cb.magnitude();
          let c_neg = cb < num_bigint::BigInt::ZERO;
          assert!(
            (*c_mag < orig_mag) || (*c_mag == orig_mag && orig_neg && !c_neg),
            "candidate {cb} not strictly simpler than {orig}"
          );
        }
      }
    }};
  }

  check_u!(U0, [u64; 0]);
  check_u!(U1, u8);
  check_u!(U7, u8);
  check_u!(U8, u8);
  check_u!(U63, u64);
  check_u!(U64, u64);
  check_u!(U65, u128);
  check_u!(U100, [u8; 13]);
  check_u!(U128, u128);
  check_u!(U256, [u64; 4]);
  check_u!(U4096, [u64; 64]);

  check_i!(U0, [u64; 0]);
  check_i!(U1, i8);
  check_i!(U7, i8);
  check_i!(U8, i8);
  check_i!(U63, i64);
  check_i!(U64, i64);
  check_i!(U65, i128);
  check_i!(U100, [u8; 13]);
  check_i!(U128, i128);
  check_i!(U256, [u64; 4]);
  check_i!(U4096, [u64; 64]);
}

#[test]
fn quickcheck_candidates_match_native_integers_from_8_to_128_bits() {
  macro_rules! check_native_u {
    ($b:ty, $prim:ty, $samples:expr) => {{
      for x in $samples {
        let expected: Vec<$prim> = x.shrink().collect();
        let actual: Vec<$prim> = Uint::<$b, $prim>::new(x)
          .shrink()
          .map(|v| v.value())
          .collect();
        assert_eq!(actual, expected, "Uint<{}>({x})", stringify!($prim));
      }
    }};
  }

  macro_rules! check_native_i {
    ($b:ty, $prim:ty, $samples:expr) => {{
      for x in $samples {
        let expected: Vec<$prim> = x.shrink().collect();
        let actual: Vec<$prim> = Int::<$b, $prim>::new(x)
          .shrink()
          .map(|v| v.value())
          .collect();
        assert_eq!(actual, expected, "Int<{}>({x})", stringify!($prim));
      }
      // Compare `MIN` apart: finite, no `-MIN` overflow, matches native `quickcheck`.
      let min_expected: Vec<$prim> = <$prim>::MIN.shrink().collect();
      let min_actual: Vec<$prim> = Int::<$b, $prim>::MIN.shrink().map(|v| v.value()).collect();
      assert_eq!(min_actual, min_expected, "Int<{}>::MIN", stringify!($prim));
      assert!(!min_actual.contains(&<$prim>::MIN));
    }};
  }

  check_native_u!(U8, u8, 0u8..=u8::MAX);
  check_native_u!(
    U16,
    u16,
    [
      0,
      1,
      2,
      3,
      4,
      7,
      8,
      15,
      255,
      256,
      1000,
      u16::MAX - 1,
      u16::MAX
    ]
  );
  check_native_u!(
    U32,
    u32,
    [
      0,
      1,
      2,
      3,
      42,
      1 << 16,
      u32::MAX / 2,
      u32::MAX - 1,
      u32::MAX
    ]
  );
  check_native_u!(
    U64,
    u64,
    [
      0,
      1,
      2,
      3,
      99,
      1 << 32,
      u64::MAX / 2,
      u64::MAX - 1,
      u64::MAX
    ]
  );
  check_native_u!(
    U128,
    u128,
    [0, 1, 2, 3, 1 << 64, u128::MAX / 2, u128::MAX - 1, u128::MAX]
  );

  check_native_i!(U8, i8, (i8::MIN + 1)..=i8::MAX);
  check_native_i!(
    U16,
    i16,
    [
      i16::MIN + 1,
      -1000,
      -256,
      -15,
      -3,
      -2,
      -1,
      0,
      1,
      2,
      3,
      15,
      256,
      1000,
      i16::MAX
    ]
  );
  check_native_i!(
    U32,
    i32,
    [
      i32::MIN + 1,
      -(1 << 16),
      -42,
      -2,
      -1,
      0,
      1,
      2,
      42,
      1 << 16,
      i32::MAX
    ]
  );
  check_native_i!(
    U64,
    i64,
    [
      i64::MIN + 1,
      -(1 << 32),
      -99,
      -2,
      -1,
      0,
      1,
      2,
      99,
      1 << 32,
      i64::MAX
    ]
  );
  check_native_i!(
    U128,
    i128,
    [
      i128::MIN + 1,
      -(1 << 64),
      -2,
      -1,
      0,
      1,
      2,
      1 << 64,
      i128::MAX
    ]
  );

  // Also verify wide `Int<U256>::MIN` and 1-bit `Int<U1>::MIN` shrink cleanly and terminate.
  let min256: Vec<Int<U256>> = Int::<U256>::MIN.shrink().take(260).collect();
  assert_eq!(min256.len(), 256);
  assert_eq!(min256[0], Int::<U256>::ZERO);
  assert!(!min256.contains(&Int::<U256>::MIN));

  let min1: Vec<Int<U1>> = Int::<U1>::MIN.shrink().collect();
  assert_eq!(min1, vec![Int::<U1>::ZERO]);
}

#[test]
fn nonzero_fixed_bits_and_wrappers_quickcheck() {
  // 1-bit `NonZeroInt` always yields -1 and has no shrink candidates.
  let mut g = seeded();
  for _ in 0..64 {
    let v = NonZeroInt::<U1>::arbitrary(&mut g);
    assert_eq!(v.get(), Int::<U1>::MIN);
    assert!(v.shrink().next().is_none());
  }

  // `NonZeroUint` and `NonZeroInt` shrink without zero and never yield self.
  for _ in 0..64 {
    let u = NonZeroUint::<U64>::arbitrary(&mut g);
    let shrunk: Vec<_> = u.shrink().collect();
    assert!(!shrunk.contains(&u));
    assert!(shrunk.iter().all(|c| !c.get().is_zero()));
    if u.get().is_one() {
      assert!(shrunk.is_empty());
    }

    let i = NonZeroInt::<U64>::arbitrary(&mut g);
    let shrunk: Vec<_> = i.shrink().collect();
    assert!(!shrunk.contains(&i));
    assert!(shrunk.iter().all(|c| !c.get().is_zero()));
  }

  // `FixedBits` at whole bytes agrees with `FixedBytes` on identical seeded `Gen`.
  let mut g_a = seeded();
  let mut g_b = seeded();
  let mut b1 = [0u8; 32];
  let mut b2 = [0u8; 32];
  for _ in 0..128 {
    let fb = FixedBytes::<U256, [u8; 32]>::arbitrary(&mut g_a);
    let bits = FixedBits::<U256>::arbitrary(&mut g_b);
    fb.copy_be_bytes_to(&mut b1);
    bits.as_uint().copy_be_bytes_to(&mut b2);
    assert_eq!(b2, b1);

    let fb_s: Vec<[u8; 32]> = fb
      .shrink()
      .map(|c| {
        let mut out = [0u8; 32];
        c.copy_be_bytes_to(&mut out);
        out
      })
      .collect();
    let bits_s: Vec<[u8; 32]> = bits
      .shrink()
      .map(|c| {
        let mut out = [0u8; 32];
        c.as_uint().copy_be_bytes_to(&mut out);
        out
      })
      .collect();
    assert_eq!(bits_s, fb_s);
  }

  // `Wrapping<T>` and `Saturating<T>` delegate draw and shrink to `T`.
  let w = Wrapping(Uint::<U64>::new(1234));
  let expected: Vec<_> = Uint::<U64>::new(1234).shrink().collect();
  let w_shrunk: Vec<_> = w.shrink().map(|x| x.0).collect();
  assert_eq!(w_shrunk, expected);

  let s = Saturating(Int::<U64>::new(-1234));
  let expected_i: Vec<_> = Int::<U64>::new(-1234).shrink().collect();
  let s_shrunk: Vec<_> = s.shrink().map(|x| x.0).collect();
  assert_eq!(s_shrunk, expected_i);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn integer_heap_quickcheck() {
  use std::{boxed::Box, rc::Rc};

  let mut g = seeded();
  for _ in 0..16 {
    let ub = Uint::<U256, Box<[u64; 4]>>::arbitrary(&mut g);
    assert_eq!(
      Uint::<U256, Box<[u64; 4]>>::checked_from_limbs(ub.to_limbs()),
      Some(ub.clone())
    );
    for c in ub.shrink().take(16) {
      assert_ne!(c, ub);
      assert_canonical_uint(&c);
    }

    let ir = Int::<U256, Rc<[u64; 4]>>::arbitrary(&mut g);
    assert_eq!(
      Int::<U256, Rc<[u64; 4]>>::checked_from_limbs(ir.to_limbs()),
      Some(ir.clone())
    );
    for c in ir.shrink().take(16) {
      assert_ne!(c, ir);
      assert_canonical_int(&c);
    }
  }

  let nz_box = NonZeroUint::<U256, Box<[u64; 4]>>::arbitrary(&mut g);
  assert!(!nz_box.clone().get().is_zero());
  let bits_rc = FixedBits::<U256, Rc<[u64; 4]>>::arbitrary(&mut g);
  assert_canonical_uint(bits_rc.as_uint());
}
