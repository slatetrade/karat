//! Tests for atomic [`Decimal`] cells across all native storages.

use core::{
  any::TypeId,
  sync::atomic::{AtomicI64, Ordering},
};

use std::{format, thread, vec, vec::Vec};
use typenum::{U0, U1, U2, U4, U5, U8, U9, U10, U11};
#[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
use typenum::{U18, U20, U38};

use crate::{
  Atomic, AtomicDecimal, Decimal,
  bigint::{Tier, floats::Words, tier},
};

/// Range `(min, max)` of a decimal of `digits` total digits (`signed` or unsigned) in `i128`.
fn range_of(digits: u32, signed: bool) -> (i128, i128) {
  let max = 10i128.pow(digits) - 1;
  if signed { (-max, max) } else { (0, max) }
}

macro_rules! check_decimal_pair_fn {
  ($fn_name:ident, $i:ty, $f:ty, $raw:ident, $signed:expr) => {
    #[inline(never)]
    fn $fn_name(a_c: i128, v_c: i128) {
      type D = Decimal<$i, $f, $raw>;
      type A = Atomic<D>;
      let (dmin, dmax) = range_of(D::DIGITS, $signed);
      let a = D::from_repr(a_c as $raw).expect("valid a");
      let v = D::from_repr(v_c as $raw).expect("valid v");

      let assert_valid = |atom: &A, expected: i128| {
        let got = atom.load(Ordering::Relaxed);
        assert!(D::from_repr(got.into_repr()).is_some());
        assert_eq!(got.into_repr() as i128, expected);
      };

      // swap & compare_exchange
      let atom = A::new(a);
      assert_eq!(atom.swap(v, Ordering::SeqCst), a);
      assert_valid(&atom, v_c);
      assert_eq!(
        atom.compare_exchange(v, a, Ordering::AcqRel, Ordering::Acquire),
        Ok(v)
      );
      assert_valid(&atom, a_c);
      if a_c != v_c {
        assert_eq!(
          atom.compare_exchange(v, v, Ordering::SeqCst, Ordering::Relaxed),
          Err(a)
        );
        assert_valid(&atom, a_c);
      }

      // fetch_max
      let exp_max = a_c.max(v_c);
      let atom = A::new(a);
      assert_eq!(atom.fetch_max(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_max);

      // fetch_min
      let exp_min = a_c.min(v_c);
      let atom = A::new(a);
      assert_eq!(atom.fetch_min(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_min);

      // fetch_checked_add
      let exp_cadd = a_c.checked_add(v_c).filter(|&s| dmin <= s && s <= dmax);
      let atom = A::new(a);
      match exp_cadd {
        Some(res) => {
          assert_eq!(atom.fetch_checked_add(v, Ordering::SeqCst), Ok(a));
          assert_valid(&atom, res);
        }
        None => {
          assert_eq!(atom.fetch_checked_add(v, Ordering::SeqCst), Err(a));
          assert_valid(&atom, a_c);
        }
      }

      // fetch_checked_sub
      let exp_csub = a_c.checked_sub(v_c).filter(|&s| dmin <= s && s <= dmax);
      let atom = A::new(a);
      match exp_csub {
        Some(res) => {
          assert_eq!(atom.fetch_checked_sub(v, Ordering::SeqCst), Ok(a));
          assert_valid(&atom, res);
        }
        None => {
          assert_eq!(atom.fetch_checked_sub(v, Ordering::SeqCst), Err(a));
          assert_valid(&atom, a_c);
        }
      }

      // fetch_saturating_add
      let exp_sadd = a_c.saturating_add(v_c).clamp(dmin, dmax);
      let atom = A::new(a);
      assert_eq!(atom.fetch_saturating_add(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_sadd);

      // fetch_saturating_sub
      let exp_ssub = a_c.saturating_sub(v_c).clamp(dmin, dmax);
      let atom = A::new(a);
      assert_eq!(atom.fetch_saturating_sub(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_ssub);
    }
  };
}

#[test]
fn exhaustive_i8_u8() {
  check_decimal_pair_fn!(pair_i8, U1, U1, i8, true);
  check_decimal_pair_fn!(pair_u8, U2, U0, u8, false);

  let i8_vals: Vec<i128> = if tier().is_miri() {
    vec![-99, -98, -50, -1, 0, 1, 50, 98, 99]
  } else {
    (-99..=99).collect()
  };
  for &a in &i8_vals {
    for &v in &i8_vals {
      pair_i8(a, v);
    }
  }

  let u8_vals: Vec<i128> = if tier().is_miri() {
    vec![0, 1, 2, 49, 50, 98, 99]
  } else {
    (0..=99).collect()
  };
  for &a in &u8_vals {
    for &v in &u8_vals {
      pair_u8(a, v);
    }
  }
}

macro_rules! check_limits_storage {
  ($fn_name:ident, $i:ty, $f:ty, $raw:ident, $signed:expr) => {
    #[inline(never)]
    fn $fn_name() {
      check_decimal_pair_fn!(pair, $i, $f, $raw, $signed);
      type D = Decimal<$i, $f, $raw>;
      let (dmin, dmax) = range_of(D::DIGITS, $signed);
      let mut vals = vec![dmin, dmin + 1, 0, 1, dmax / 2, dmax - 1, dmax];
      if $signed {
        vals.push(-1);
        vals.push(-(dmax / 2));
      }
      vals.sort_unstable();
      vals.dedup();
      for &a in &vals {
        for &v in &vals {
          pair(a, v);
        }
      }
    }
  };
}

#[test]
fn limits_all_storages() {
  check_limits_storage!(lim_i16, U2, U2, i16, true);
  check_limits_storage!(lim_u16, U4, U0, u16, false);
  check_limits_storage!(lim_i32, U5, U4, i32, true);
  check_limits_storage!(lim_u32, U9, U0, u32, false);
  check_limits_storage!(lim_i64, U10, U8, i64, true);
  check_limits_storage!(lim_u64, U11, U8, u64, false);

  lim_i16();
  lim_u16();
  lim_i32();
  lim_u32();
  lim_i64();
  lim_u64();

  #[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
  {
    check_limits_storage!(lim_i128, U20, U18, i128, true);
    check_limits_storage!(lim_u128, U38, U0, u128, false);
    lim_i128();
    lim_u128();
  }
}

macro_rules! check_random_sequence {
  ($fn_name:ident, $i:ty, $f:ty, $raw:ident) => {
    #[inline(never)]
    fn $fn_name(seed: u64) {
      type D = Decimal<$i, $f, $raw>;
      type A = Atomic<D>;
      let (dmin, dmax) = range_of(D::DIGITS, true);
      let span = (dmax - dmin + 1) as u128;
      let ops = match tier() {
        Tier::Miri => 32,
        Tier::Debug => 4_096,
        Tier::Full => 1 << 20,
      };
      let mut words = Words::new(seed);
      let mut model: i128 = 0;
      let atom = A::new(D::ZERO);
      for _ in 0..ops {
        let op = words.next() & 3;
        let sample = ((u128::from(words.next()) % span) as i128) + dmin;
        let operand = D::from_repr(sample as $raw).expect("in range");
        match op {
          0 => {
            let expected = model
              .checked_add(sample)
              .filter(|&s| dmin <= s && s <= dmax);
            let res = atom.fetch_checked_add(operand, Ordering::AcqRel);
            match expected {
              Some(next) => {
                assert_eq!(res.unwrap().into_repr() as i128, model);
                model = next;
              }
              None => assert_eq!(res.unwrap_err().into_repr() as i128, model),
            }
          }
          1 => {
            let expected = model
              .checked_sub(sample)
              .filter(|&s| dmin <= s && s <= dmax);
            let res = atom.fetch_checked_sub(operand, Ordering::AcqRel);
            match expected {
              Some(next) => {
                assert_eq!(res.unwrap().into_repr() as i128, model);
                model = next;
              }
              None => assert_eq!(res.unwrap_err().into_repr() as i128, model),
            }
          }
          2 => {
            let prev = atom.fetch_saturating_add(operand, Ordering::AcqRel);
            assert_eq!(prev.into_repr() as i128, model);
            model = model.saturating_add(sample).clamp(dmin, dmax);
          }
          _ => {
            let prev = atom.fetch_saturating_sub(operand, Ordering::AcqRel);
            assert_eq!(prev.into_repr() as i128, model);
            model = model.saturating_sub(sample).clamp(dmin, dmax);
          }
        }
        let stored = atom.load(Ordering::Relaxed);
        assert!(D::from_repr(stored.into_repr()).is_some());
        assert_eq!(stored.into_repr() as i128, model);
      }
    }
  };
}

#[test]
fn random_sequences() {
  check_random_sequence!(seq_i16, U2, U2, i16);
  check_random_sequence!(seq_i64, U10, U8, i64);
  seq_i16(0xdec1);
  seq_i64(0xdec2);
}

#[test]
fn threads_decimals() {
  let (threads, iters) = match tier() {
    Tier::Miri => (2usize, 8usize),
    Tier::Debug => (4, 2_000),
    Tier::Full => (8, 100_000),
  };

  type D16 = Decimal<U2, U2, i16>;
  let start = D16::from_repr(D16::MAX.into_repr() - 100).unwrap();
  let unit = D16::from_repr(1).unwrap();
  let capped = AtomicDecimal::<U2, U2, i16>::new(start);
  let oks: usize = thread::scope(|scope| {
    let handles: Vec<_> = (0..threads)
      .map(|_| {
        scope.spawn(|| {
          let mut n = 0usize;
          while capped.fetch_checked_add(unit, Ordering::AcqRel).is_ok() {
            n += 1;
          }
          n
        })
      })
      .collect();
    handles.into_iter().map(|h| h.join().unwrap()).sum()
  });
  assert_eq!(oks, 100);
  assert_eq!(capped.load(Ordering::SeqCst), D16::MAX);

  type DU64 = Decimal<U11, U8, u64>;
  let u_start = DU64::from_repr(10).unwrap();
  let u_unit = DU64::from_repr(1).unwrap();
  let floor = Atomic::<DU64>::new(u_start);
  thread::scope(|scope| {
    for _ in 0..threads {
      scope.spawn(|| {
        for _ in 0..iters {
          floor.fetch_saturating_sub(u_unit, Ordering::Relaxed);
        }
      });
    }
  });
  assert_eq!(floor.load(Ordering::SeqCst), DU64::ZERO);
}

#[test]
fn layout_const_debug_and_alias_decimals() {
  type Price = Decimal<U10, U8>;
  assert_eq!(
    TypeId::of::<AtomicDecimal<U10, U8>>(),
    TypeId::of::<Atomic<Decimal<U10, U8, i64>>>()
  );
  assert_eq!(size_of::<AtomicDecimal<U10, U8>>(), size_of::<AtomicI64>());
  assert_eq!(
    align_of::<AtomicDecimal<U10, U8>>(),
    align_of::<AtomicI64>()
  );

  let price: Price = "64250.5".parse().unwrap();
  let atom = AtomicDecimal::<U10, U8>::new(price);
  assert_eq!(atom.as_ptr() as usize, core::ptr::from_ref(&atom) as usize);
  assert_eq!(format!("{atom:?}"), "64250.5");
  assert_eq!(atom.into_inner(), price);

  let from_val = Atomic::from(price);
  assert_eq!(from_val.load(Ordering::Relaxed), price);
  let default_val = AtomicDecimal::<U10, U8>::default();
  assert_eq!(default_val.load(Ordering::Relaxed), Price::ZERO);

  static LAST_PRICE: AtomicDecimal<U10, U8> = AtomicDecimal::<U10, U8>::new(Price::ZERO);
  LAST_PRICE.store(price, Ordering::Release);
  assert_eq!(LAST_PRICE.load(Ordering::Acquire), price);

  const _: () = {
    let a = AtomicDecimal::<U10, U8>::new(Price::ONE);
    assert!(a.into_inner().into_repr() == Price::ONE.into_repr());
    assert!(AtomicDecimal::<U10, U8>::is_always_lock_free());
  };
}

#[cfg(feature = "serde")]
#[test]
fn serde_round_trip_decimals() {
  type Price = Decimal<U10, U8>;
  let price: Price = "64250.5".parse().unwrap();
  let atom = AtomicDecimal::<U10, U8>::new(price);

  let json = serde_json::to_string(&atom).unwrap();
  assert_eq!(json, "\"64250.5\"");
  let back: AtomicDecimal<U10, U8> = serde_json::from_str(&json).unwrap();
  assert_eq!(back.load(Ordering::Relaxed), price);

  let bin = postcard::to_stdvec(&atom).unwrap();
  assert_eq!(bin, postcard::to_stdvec(&price).unwrap());
  let back: AtomicDecimal<U10, U8> = postcard::from_bytes(&bin).unwrap();
  assert_eq!(back.load(Ordering::Relaxed), price);
}
