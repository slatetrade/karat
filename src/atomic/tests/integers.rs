//! Exhaustive and boundary-plus-random tests of all read-modify-writes of [`Atomic`] over `Uint`
//! and `Int` of 1 to 64 bits against an independent native arithmetic model and against the
//! integer types' own methods.

use core::sync::atomic::Ordering;

use std::{vec, vec::Vec};
use typenum::{
  U1, U2, U3, U4, U5, U6, U7, U8, U9, U10, U11, U12, U13, U14, U15, U16, U17, U24, U31, U32, U33,
  U48, U63, U64,
};

use crate::{
  Atomic, Int, Uint,
  bigint::{Tier, floats::Words, structured_patterns, tier},
};

/// Mask of `bits` low bits (1 <= bits <= 64).
const fn u_mask(bits: u32) -> u128 {
  u128::MAX >> (128 - bits)
}

/// Sign-extends the low `bits` bits of `raw` to `i128` (1 <= bits <= 64).
const fn s_ext(raw: u128, bits: u32) -> i128 {
  let masked = raw & u_mask(bits);
  let sign = 1u128 << (bits - 1);
  if (masked & sign) != 0 {
    (masked | !u_mask(bits)) as i128
  } else {
    masked as i128
  }
}

/// Limits `(min, max)` of a signed `bits`-bit two's complement integer in `i128`.
const fn s_bounds(bits: u32) -> (i128, i128) {
  let min = -(1i128 << (bits - 1));
  let max = (1i128 << (bits - 1)) - 1;
  (min, max)
}

fn small_sample_patterns(bits: u32) -> Vec<u128> {
  if tier().is_miri() {
    let mut pats = structured_patterns(bits);
    if pats.len() > 8 {
      let last = pats.len() - 1;
      pats = vec![
        pats[0],
        pats[1],
        pats[2],
        pats[last / 2],
        pats[last - 1],
        pats[last],
      ];
    }
    pats
  } else {
    (0..(1u128 << bits)).collect()
  }
}

fn wide_sample_patterns(bits: u32) -> Vec<u128> {
  let pats = structured_patterns(bits);
  if tier().is_miri() {
    let last = pats.len() - 1;
    let mut out = vec![
      pats[0],
      pats[1],
      pats[2],
      pats[last / 2],
      pats[last - 1],
      pats[last],
    ];
    out.sort_unstable();
    out.dedup();
    out
  } else {
    pats
  }
}

macro_rules! check_uint_pair_fn {
  ($fn_name:ident, $bits:ty, $raw:ident) => {
    #[inline(never)]
    fn $fn_name(a_raw: u128, v_raw: u128) {
      type U = Uint<$bits, $raw>;
      type A = Atomic<U>;
      let bits = U::BITS;
      let mask = u_mask(bits);
      let a_m = a_raw & mask;
      let v_m = v_raw & mask;
      let a = U::new(a_m as $raw);
      let v = U::new(v_m as $raw);

      let assert_valid = |atom: &A, expected: u128| {
        let got = atom.load(Ordering::Relaxed);
        let raw_val = u128::from(got.value());
        assert!(
          raw_val <= mask,
          "stored value {raw_val:#x} exceeds {bits} bits"
        );
        assert_eq!(raw_val, expected);
      };

      // fetch_add
      let exp_add = (a_m + v_m) & mask;
      assert_eq!(exp_add, u128::from(a.wrapping_add(&v).value()));
      let atom = A::new(a);
      assert_eq!(atom.fetch_add(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_add);

      // fetch_sub
      let exp_sub = a_m.wrapping_sub(v_m) & mask;
      assert_eq!(exp_sub, u128::from(a.wrapping_sub(&v).value()));
      let atom = A::new(a);
      assert_eq!(atom.fetch_sub(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_sub);

      // fetch_and
      let exp_and = a_m & v_m;
      assert_eq!(exp_and, u128::from(a.bitand(v).value()));
      let atom = A::new(a);
      assert_eq!(atom.fetch_and(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_and);

      // fetch_or
      let exp_or = a_m | v_m;
      assert_eq!(exp_or, u128::from(a.bitor(v).value()));
      let atom = A::new(a);
      assert_eq!(atom.fetch_or(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_or);

      // fetch_xor
      let exp_xor = a_m ^ v_m;
      assert_eq!(exp_xor, u128::from(a.bitxor(v).value()));
      let atom = A::new(a);
      assert_eq!(atom.fetch_xor(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_xor);

      // fetch_nand
      let exp_nand = (!(a_m & v_m)) & mask;
      assert_eq!(exp_nand, u128::from(a.bitand(v).not().value()));
      let atom = A::new(a);
      assert_eq!(atom.fetch_nand(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_nand);

      // fetch_max
      let exp_max = a_m.max(v_m);
      let atom = A::new(a);
      assert_eq!(atom.fetch_max(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_max);

      // fetch_min
      let exp_min = a_m.min(v_m);
      let atom = A::new(a);
      assert_eq!(atom.fetch_min(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_min);

      // fetch_checked_add
      let exp_cadd = if a_m + v_m <= mask {
        Some(a_m + v_m)
      } else {
        None
      };
      assert_eq!(exp_cadd, a.checked_add(&v).map(|x| u128::from(x.value())));
      let atom = A::new(a);
      match exp_cadd {
        Some(res) => {
          assert_eq!(atom.fetch_checked_add(v, Ordering::SeqCst), Ok(a));
          assert_valid(&atom, res);
        }
        None => {
          assert_eq!(atom.fetch_checked_add(v, Ordering::SeqCst), Err(a));
          assert_valid(&atom, a_m);
        }
      }

      // fetch_checked_sub
      let exp_csub = a_m.checked_sub(v_m);
      assert_eq!(exp_csub, a.checked_sub(&v).map(|x| u128::from(x.value())));
      let atom = A::new(a);
      match exp_csub {
        Some(res) => {
          assert_eq!(atom.fetch_checked_sub(v, Ordering::SeqCst), Ok(a));
          assert_valid(&atom, res);
        }
        None => {
          assert_eq!(atom.fetch_checked_sub(v, Ordering::SeqCst), Err(a));
          assert_valid(&atom, a_m);
        }
      }

      // fetch_saturating_add
      let exp_sadd = (a_m + v_m).min(mask);
      assert_eq!(exp_sadd, u128::from(a.saturating_add(&v).value()));
      let atom = A::new(a);
      assert_eq!(atom.fetch_saturating_add(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_sadd);

      // fetch_saturating_sub
      let exp_ssub = a_m.saturating_sub(v_m);
      assert_eq!(exp_ssub, u128::from(a.saturating_sub(&v).value()));
      let atom = A::new(a);
      assert_eq!(atom.fetch_saturating_sub(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_ssub);
    }
  };
}

macro_rules! check_int_pair_fn {
  ($fn_name:ident, $bits:ty, $raw:ident) => {
    #[inline(never)]
    fn $fn_name(a_raw: u128, v_raw: u128) {
      type I = Int<$bits, $raw>;
      type A = Atomic<I>;
      let bits = I::BITS;
      let mask = u_mask(bits);
      let (smin, smax) = s_bounds(bits);
      let a_s = s_ext(a_raw, bits);
      let v_s = s_ext(v_raw, bits);
      let a = I::new(a_s as $raw);
      let v = I::new(v_s as $raw);

      let assert_valid = |atom: &A, expected: i128| {
        let got = atom.load(Ordering::Relaxed);
        let val = i128::from(got.value());
        assert!(
          smin <= val && val <= smax,
          "stored value {val} outside [{smin}, {smax}] for {bits} bits"
        );
        assert_eq!(val, expected);
      };

      // fetch_add
      let exp_add = s_ext((a_raw & mask).wrapping_add(v_raw & mask), bits);
      assert_eq!(exp_add, i128::from(a.wrapping_add(&v).value()));
      let atom = A::new(a);
      assert_eq!(atom.fetch_add(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_add);

      // fetch_sub
      let exp_sub = s_ext((a_raw & mask).wrapping_sub(v_raw & mask), bits);
      assert_eq!(exp_sub, i128::from(a.wrapping_sub(&v).value()));
      let atom = A::new(a);
      assert_eq!(atom.fetch_sub(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_sub);

      // fetch_and
      let exp_and = s_ext((a_raw & mask) & (v_raw & mask), bits);
      assert_eq!(exp_and, i128::from(a.bitand(v).value()));
      let atom = A::new(a);
      assert_eq!(atom.fetch_and(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_and);

      // fetch_or
      let exp_or = s_ext((a_raw & mask) | (v_raw & mask), bits);
      assert_eq!(exp_or, i128::from(a.bitor(v).value()));
      let atom = A::new(a);
      assert_eq!(atom.fetch_or(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_or);

      // fetch_xor
      let exp_xor = s_ext((a_raw & mask) ^ (v_raw & mask), bits);
      assert_eq!(exp_xor, i128::from(a.bitxor(v).value()));
      let atom = A::new(a);
      assert_eq!(atom.fetch_xor(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_xor);

      // fetch_nand
      let exp_nand = s_ext(!((a_raw & mask) & (v_raw & mask)), bits);
      assert_eq!(exp_nand, i128::from(a.bitand(v).not().value()));
      let atom = A::new(a);
      assert_eq!(atom.fetch_nand(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_nand);

      // fetch_max
      let exp_max = a_s.max(v_s);
      let atom = A::new(a);
      assert_eq!(atom.fetch_max(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_max);

      // fetch_min
      let exp_min = a_s.min(v_s);
      let atom = A::new(a);
      assert_eq!(atom.fetch_min(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_min);

      // fetch_checked_add
      let sum = a_s + v_s;
      let exp_cadd = if smin <= sum && sum <= smax {
        Some(sum)
      } else {
        None
      };
      assert_eq!(exp_cadd, a.checked_add(&v).map(|x| i128::from(x.value())));
      let atom = A::new(a);
      match exp_cadd {
        Some(res) => {
          assert_eq!(atom.fetch_checked_add(v, Ordering::SeqCst), Ok(a));
          assert_valid(&atom, res);
        }
        None => {
          assert_eq!(atom.fetch_checked_add(v, Ordering::SeqCst), Err(a));
          assert_valid(&atom, a_s);
        }
      }

      // fetch_checked_sub
      let diff = a_s - v_s;
      let exp_csub = if smin <= diff && diff <= smax {
        Some(diff)
      } else {
        None
      };
      assert_eq!(exp_csub, a.checked_sub(&v).map(|x| i128::from(x.value())));
      let atom = A::new(a);
      match exp_csub {
        Some(res) => {
          assert_eq!(atom.fetch_checked_sub(v, Ordering::SeqCst), Ok(a));
          assert_valid(&atom, res);
        }
        None => {
          assert_eq!(atom.fetch_checked_sub(v, Ordering::SeqCst), Err(a));
          assert_valid(&atom, a_s);
        }
      }

      // fetch_saturating_add
      let exp_sadd = sum.clamp(smin, smax);
      assert_eq!(exp_sadd, i128::from(a.saturating_add(&v).value()));
      let atom = A::new(a);
      assert_eq!(atom.fetch_saturating_add(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_sadd);

      // fetch_saturating_sub
      let exp_ssub = diff.clamp(smin, smax);
      assert_eq!(exp_ssub, i128::from(a.saturating_sub(&v).value()));
      let atom = A::new(a);
      assert_eq!(atom.fetch_saturating_sub(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_ssub);
    }
  };
}

macro_rules! exhaustive_u8_i8 {
  ($($u_test:ident $i_test:ident: $bits:ty;)+) => {$(
    #[test]
    fn $u_test() {
      check_uint_pair_fn!(pair, $bits, u8);
      let vals = small_sample_patterns(<$bits as typenum::Unsigned>::U32);
      for &a in &vals {
        for &v in &vals {
          pair(a, v);
        }
      }
    }

    #[test]
    fn $i_test() {
      check_int_pair_fn!(pair, $bits, i8);
      let vals = small_sample_patterns(<$bits as typenum::Unsigned>::U32);
      for &a in &vals {
        for &v in &vals {
          pair(a, v);
        }
      }
    }
  )+};
}

exhaustive_u8_i8! {
  rmw_u1 rmw_i1: U1;
  rmw_u2 rmw_i2: U2;
  rmw_u3 rmw_i3: U3;
  rmw_u4 rmw_i4: U4;
  rmw_u5 rmw_i5: U5;
  rmw_u6 rmw_i6: U6;
  rmw_u7 rmw_i7: U7;
  rmw_u8 rmw_i8: U8;
}

macro_rules! full_u16_i16_exhaustive {
  ($($u_fn:ident $i_fn:ident: $bits:ty;)+) => {$(
    #[inline(never)]
    fn $u_fn() {
      check_uint_pair_fn!(pair, $bits, u16);
      let bits = <$bits as typenum::Unsigned>::U32;
      if tier().is_full() {
        for a in 0..(1u128 << bits) {
          for v in 0..(1u128 << bits) {
            pair(a, v);
          }
        }
      } else {
        let pats = wide_sample_patterns(bits);
        for &a in &pats {
          for &v in &pats {
            pair(a, v);
          }
        }
      }
    }

    #[inline(never)]
    fn $i_fn() {
      check_int_pair_fn!(pair, $bits, i16);
      let bits = <$bits as typenum::Unsigned>::U32;
      if tier().is_full() {
        for a in 0..(1u128 << bits) {
          for v in 0..(1u128 << bits) {
            pair(a, v);
          }
        }
      } else {
        let pats = wide_sample_patterns(bits);
        for &a in &pats {
          for &v in &pats {
            pair(a, v);
          }
        }
      }
    }
  )+};
}

full_u16_i16_exhaustive! {
  sweep_u9 sweep_i9: U9;
  sweep_u10 sweep_i10: U10;
  sweep_u11 sweep_i11: U11;
  sweep_u12 sweep_i12: U12;
}

macro_rules! sampled_row {
  ($($u_fn:ident $i_fn:ident: $bits:ty, $uraw:ident, $iraw:ident;)+) => {$(
    #[inline(never)]
    fn $u_fn() {
      check_uint_pair_fn!(pair, $bits, $uraw);
      let bits = <$bits as typenum::Unsigned>::U32;
      let mask = u_mask(bits);
      let pats = wide_sample_patterns(bits);
      for &a in &pats {
        for &v in &pats {
          pair(a, v);
        }
      }
      let random_pairs = match tier() {
        Tier::Miri => 16,
        Tier::Debug => 4096,
        Tier::Full => 1 << 20,
      };
      let mut words = Words::new(u64::from(bits) | 0x100);
      for _ in 0..random_pairs {
        let a = u128::from(words.next()) & mask;
        let v = u128::from(words.next()) & mask;
        pair(a, v);
      }
    }

    #[inline(never)]
    fn $i_fn() {
      check_int_pair_fn!(pair, $bits, $iraw);
      let bits = <$bits as typenum::Unsigned>::U32;
      let mask = u_mask(bits);
      let pats = wide_sample_patterns(bits);
      for &a in &pats {
        for &v in &pats {
          pair(a, v);
        }
      }
      let random_pairs = match tier() {
        Tier::Miri => 16,
        Tier::Debug => 4096,
        Tier::Full => 1 << 20,
      };
      let mut words = Words::new(u64::from(bits) | 0x200);
      for _ in 0..random_pairs {
        let a = u128::from(words.next()) & mask;
        let v = u128::from(words.next()) & mask;
        pair(a, v);
      }
    }
  )+};
}

sampled_row! {
  sweep_u13 sweep_i13: U13, u16, i16;
  sweep_u14 sweep_i14: U14, u16, i16;
  sweep_u15 sweep_i15: U15, u16, i16;
  sweep_u16 sweep_i16: U16, u16, i16;
  sweep_u17 sweep_i17: U17, u32, i32;
  sweep_u24 sweep_i24: U24, u32, i32;
  sweep_u31 sweep_i31: U31, u32, i32;
  sweep_u32 sweep_i32: U32, u32, i32;
  sweep_u33 sweep_i33: U33, u64, i64;
  sweep_u48 sweep_i48: U48, u64, i64;
  sweep_u63 sweep_i63: U63, u64, i64;
  sweep_u64 sweep_i64: U64, u64, i64;
}

#[test]
fn rmw_u16_i16() {
  sweep_u9();
  sweep_i9();
  sweep_u10();
  sweep_i10();
  sweep_u11();
  sweep_i11();
  sweep_u12();
  sweep_i12();
  sweep_u13();
  sweep_i13();
  sweep_u14();
  sweep_i14();
  sweep_u15();
  sweep_i15();
  sweep_u16();
  sweep_i16();
}

#[test]
fn rmw_u32_i32() {
  sweep_u17();
  sweep_i17();
  sweep_u24();
  sweep_i24();
  sweep_u31();
  sweep_i31();
  sweep_u32();
  sweep_i32();
}

#[test]
fn rmw_u64_i64() {
  sweep_u33();
  sweep_i33();
  sweep_u48();
  sweep_i48();
  sweep_u63();
  sweep_i63();
  sweep_u64();
  sweep_i64();
}
