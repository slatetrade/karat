//! Tests for 128-bit [`Atomic`] integers backed by `portable-atomic`.

use core::{any::TypeId, sync::atomic::Ordering};

use std::{
  format,
  panic::{AssertUnwindSafe, catch_unwind},
  thread, vec,
  vec::Vec,
};
use typenum::{U65, U100, U127, U128};

use crate::{
  Atomic, AtomicI127, AtomicU65, AtomicU100, Int, Uint,
  bigint::{Tier, floats::Words, structured_patterns, tier},
  i127, u65, u100,
};

const ALL_ORDERS: [Ordering; 5] = [
  Ordering::Relaxed,
  Ordering::Acquire,
  Ordering::Release,
  Ordering::AcqRel,
  Ordering::SeqCst,
];
const LOAD_ORDERS: [Ordering; 3] = [Ordering::Relaxed, Ordering::Acquire, Ordering::SeqCst];
const STORE_ORDERS: [Ordering; 3] = [Ordering::Relaxed, Ordering::Release, Ordering::SeqCst];

const fn u_mask(bits: u32) -> u128 {
  u128::MAX >> (128 - bits)
}

const fn s_ext(raw: u128, bits: u32) -> i128 {
  if bits == 128 {
    raw as i128
  } else {
    let masked = raw & u_mask(bits);
    let sign = 1u128 << (bits - 1);
    if (masked & sign) != 0 {
      (masked | !u_mask(bits)) as i128
    } else {
      masked as i128
    }
  }
}

const fn s_bounds(bits: u32) -> (i128, i128) {
  if bits == 128 {
    (i128::MIN, i128::MAX)
  } else {
    let min = -(1i128 << (bits - 1));
    let max = (1i128 << (bits - 1)) - 1;
    (min, max)
  }
}

fn boundary_patterns(bits: u32) -> Vec<u128> {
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

macro_rules! check_u128_pair_fn {
  ($fn_name:ident, $bits:ty) => {
    #[inline(never)]
    fn $fn_name(a_raw: u128, v_raw: u128) {
      type U = Uint<$bits, u128>;
      type A = Atomic<U>;
      let bits = U::BITS;
      let mask = u_mask(bits);
      let a_m = a_raw & mask;
      let v_m = v_raw & mask;
      let a = U::new(a_m);
      let v = U::new(v_m);

      let assert_valid = |atom: &A, expected: u128| {
        let got = atom.load(Ordering::Relaxed);
        assert!(got.value() <= mask);
        assert_eq!(got.value(), expected);
      };

      // fetch_add
      let exp_add = a_m.wrapping_add(v_m) & mask;
      assert_eq!(exp_add, a.wrapping_add(&v).value());
      let atom = A::new(a);
      assert_eq!(atom.fetch_add(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_add);

      // fetch_sub
      let exp_sub = a_m.wrapping_sub(v_m) & mask;
      assert_eq!(exp_sub, a.wrapping_sub(&v).value());
      let atom = A::new(a);
      assert_eq!(atom.fetch_sub(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_sub);

      // fetch_and
      let exp_and = a_m & v_m;
      assert_eq!(exp_and, a.bitand(v).value());
      let atom = A::new(a);
      assert_eq!(atom.fetch_and(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_and);

      // fetch_or
      let exp_or = a_m | v_m;
      assert_eq!(exp_or, a.bitor(v).value());
      let atom = A::new(a);
      assert_eq!(atom.fetch_or(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_or);

      // fetch_xor
      let exp_xor = a_m ^ v_m;
      assert_eq!(exp_xor, a.bitxor(v).value());
      let atom = A::new(a);
      assert_eq!(atom.fetch_xor(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_xor);

      // fetch_nand
      let exp_nand = (!(a_m & v_m)) & mask;
      assert_eq!(exp_nand, a.bitand(v).not().value());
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
      let exp_cadd = a_m.checked_add(v_m).filter(|&s| s <= mask);
      assert_eq!(exp_cadd, a.checked_add(&v).map(|x| x.value()));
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
      assert_eq!(exp_csub, a.checked_sub(&v).map(|x| x.value()));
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
      let exp_sadd = a_m.saturating_add(v_m).min(mask);
      assert_eq!(exp_sadd, a.saturating_add(&v).value());
      let atom = A::new(a);
      assert_eq!(atom.fetch_saturating_add(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_sadd);

      // fetch_saturating_sub
      let exp_ssub = a_m.saturating_sub(v_m);
      assert_eq!(exp_ssub, a.saturating_sub(&v).value());
      let atom = A::new(a);
      assert_eq!(atom.fetch_saturating_sub(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_ssub);
    }
  };
}

macro_rules! check_i128_pair_fn {
  ($fn_name:ident, $bits:ty) => {
    #[inline(never)]
    fn $fn_name(a_raw: u128, v_raw: u128) {
      type I = Int<$bits, i128>;
      type A = Atomic<I>;
      let bits = I::BITS;
      let mask = u_mask(bits);
      let (smin, smax) = s_bounds(bits);
      let a_s = s_ext(a_raw, bits);
      let v_s = s_ext(v_raw, bits);
      let a = I::new(a_s);
      let v = I::new(v_s);

      let assert_valid = |atom: &A, expected: i128| {
        let got = atom.load(Ordering::Relaxed);
        assert!(smin <= got.value() && got.value() <= smax);
        assert_eq!(got.value(), expected);
      };

      // fetch_add
      let exp_add = s_ext((a_raw & mask).wrapping_add(v_raw & mask), bits);
      assert_eq!(exp_add, a.wrapping_add(&v).value());
      let atom = A::new(a);
      assert_eq!(atom.fetch_add(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_add);

      // fetch_sub
      let exp_sub = s_ext((a_raw & mask).wrapping_sub(v_raw & mask), bits);
      assert_eq!(exp_sub, a.wrapping_sub(&v).value());
      let atom = A::new(a);
      assert_eq!(atom.fetch_sub(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_sub);

      // fetch_and
      let exp_and = s_ext((a_raw & mask) & (v_raw & mask), bits);
      assert_eq!(exp_and, a.bitand(v).value());
      let atom = A::new(a);
      assert_eq!(atom.fetch_and(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_and);

      // fetch_or
      let exp_or = s_ext((a_raw & mask) | (v_raw & mask), bits);
      assert_eq!(exp_or, a.bitor(v).value());
      let atom = A::new(a);
      assert_eq!(atom.fetch_or(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_or);

      // fetch_xor
      let exp_xor = s_ext((a_raw & mask) ^ (v_raw & mask), bits);
      assert_eq!(exp_xor, a.bitxor(v).value());
      let atom = A::new(a);
      assert_eq!(atom.fetch_xor(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_xor);

      // fetch_nand
      let exp_nand = s_ext(!((a_raw & mask) & (v_raw & mask)), bits);
      assert_eq!(exp_nand, a.bitand(v).not().value());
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
      let exp_cadd = a_s.checked_add(v_s).filter(|&s| smin <= s && s <= smax);
      assert_eq!(exp_cadd, a.checked_add(&v).map(|x| x.value()));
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
      let exp_csub = a_s.checked_sub(v_s).filter(|&s| smin <= s && s <= smax);
      assert_eq!(exp_csub, a.checked_sub(&v).map(|x| x.value()));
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
      let exp_sadd = a_s.saturating_add(v_s).clamp(smin, smax);
      assert_eq!(exp_sadd, a.saturating_add(&v).value());
      let atom = A::new(a);
      assert_eq!(atom.fetch_saturating_add(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_sadd);

      // fetch_saturating_sub
      let exp_ssub = a_s.saturating_sub(v_s).clamp(smin, smax);
      assert_eq!(exp_ssub, a.saturating_sub(&v).value());
      let atom = A::new(a);
      assert_eq!(atom.fetch_saturating_sub(v, Ordering::SeqCst), a);
      assert_valid(&atom, exp_ssub);
    }
  };
}

macro_rules! sweep_wide {
  ($($u_fn:ident $i_fn:ident: $bits:ty;)+) => {$(
    #[inline(never)]
    fn $u_fn() {
      check_u128_pair_fn!(pair, $bits);
      let bits = <$bits as typenum::Unsigned>::U32;
      let mask = u_mask(bits);
      let pats = boundary_patterns(bits);
      for &a in &pats {
        for &v in &pats {
          pair(a, v);
        }
      }
      let random_pairs = match tier() {
        Tier::Miri => 16,
        Tier::Debug => 4096,
        Tier::Full => 1 << 18,
      };
      let mut words = Words::new(u64::from(bits) | 0x300);
      for _ in 0..random_pairs {
        let a = (u128::from(words.next()) << 64 | u128::from(words.next())) & mask;
        let v = (u128::from(words.next()) << 64 | u128::from(words.next())) & mask;
        pair(a, v);
      }

      // Basic ops and orderings.
      type U = Uint<$bits, u128>;
      type A = Atomic<U>;
      let x = U::new(0);
      let y = U::new(1);
      let z = U::MAX;
      let atom = A::new(x);
      assert_eq!(atom.load(Ordering::SeqCst), x);
      for order in LOAD_ORDERS {
        let _ = atom.load(order);
      }
      for order in STORE_ORDERS {
        atom.store(y, order);
      }
      for order in ALL_ORDERS {
        let _ = atom.swap(z, order);
        let _ = atom.fetch_add(y, order);
      }
      for success in ALL_ORDERS {
        for failure in LOAD_ORDERS {
          atom.store(x, Ordering::Relaxed);
          assert_eq!(atom.compare_exchange(x, y, success, failure), Ok(x));
          atom.store(x, Ordering::Relaxed);
          loop {
            if atom.compare_exchange_weak(x, y, success, failure).is_ok() {
              break;
            }
          }
        }
      }
      assert_eq!(atom.try_update(Ordering::SeqCst, Ordering::Acquire, |_| None), Err(y));
      assert_eq!(atom.update(Ordering::SeqCst, Ordering::Relaxed, |_| z), y);
      assert_eq!(atom.into_inner(), z);
    }

    #[inline(never)]
    fn $i_fn() {
      check_i128_pair_fn!(pair, $bits);
      let bits = <$bits as typenum::Unsigned>::U32;
      let mask = u_mask(bits);
      let pats = boundary_patterns(bits);
      for &a in &pats {
        for &v in &pats {
          pair(a, v);
        }
      }
      let random_pairs = match tier() {
        Tier::Miri => 16,
        Tier::Debug => 4096,
        Tier::Full => 1 << 18,
      };
      let mut words = Words::new(u64::from(bits) | 0x400);
      for _ in 0..random_pairs {
        let a = (u128::from(words.next()) << 64 | u128::from(words.next())) & mask;
        let v = (u128::from(words.next()) << 64 | u128::from(words.next())) & mask;
        pair(a, v);
      }

      // Basic ops and orderings.
      type I = Int<$bits, i128>;
      type A = Atomic<I>;
      let x = I::MIN;
      let y = I::new(-1);
      let z = I::MAX;
      let atom = A::new(x);
      assert_eq!(format!("{atom:?}"), format!("{x:?}"));
      for order in LOAD_ORDERS {
        let _ = atom.load(order);
      }
      for order in STORE_ORDERS {
        atom.store(y, order);
      }
      for order in ALL_ORDERS {
        let _ = atom.swap(z, order);
        let _ = atom.fetch_sub(y, order);
      }

      // Both exchanges, with the negative `y` as the current value and `z` as an unequal one.
      for success in ALL_ORDERS {
        for failure in LOAD_ORDERS {
          atom.store(y, Ordering::Relaxed);
          assert_eq!(atom.compare_exchange(z, x, success, failure), Err(y));
          assert_eq!(atom.compare_exchange_weak(z, x, success, failure), Err(y));
          assert_eq!(atom.compare_exchange(y, x, success, failure), Ok(y));
          assert_eq!(atom.load(Ordering::Relaxed), x);
          loop {
            match atom.compare_exchange_weak(x, y, success, failure) {
              Ok(previous) => {
                assert_eq!(previous, x);
                break;
              }
              Err(actual) => assert_eq!(actual, x),
            }
          }
          assert_eq!(atom.load(Ordering::Relaxed), y);
        }
      }

      atom.store(y, Ordering::Relaxed);
      assert_eq!(atom.try_update(Ordering::SeqCst, Ordering::Acquire, |_| None), Err(y));
      assert_eq!(atom.update(Ordering::SeqCst, Ordering::Relaxed, |_| x), y);
      assert_eq!(atom.into_inner(), x);
    }
  )+};
}

sweep_wide! {
  sweep_u65 sweep_i65: U65;
  sweep_u100 sweep_i100: U100;
  sweep_u127 sweep_i127: U127;
  sweep_u128 sweep_i128: U128;
}

#[test]
fn rmw_u128_i128() {
  sweep_u65();
  sweep_i65();
  sweep_u100();
  sweep_i100();
  sweep_u127();
  sweep_i127();
  sweep_u128();
  sweep_i128();
}

#[test]
fn invalid_orderings_panic_128() {
  let (five, six) = (u100::new(5), u100::new(6));
  let atom = AtomicU100::new(five);
  for order in [Ordering::Release, Ordering::AcqRel] {
    assert!(catch_unwind(AssertUnwindSafe(|| atom.load(order))).is_err());
    assert!(
      catch_unwind(AssertUnwindSafe(|| atom.compare_exchange(
        five,
        six,
        Ordering::SeqCst,
        order
      )))
      .is_err()
    );
    assert!(
      catch_unwind(AssertUnwindSafe(|| atom.compare_exchange_weak(
        five,
        six,
        Ordering::SeqCst,
        order
      )))
      .is_err()
    );
    assert!(
      catch_unwind(AssertUnwindSafe(|| atom.try_update(
        Ordering::SeqCst,
        order,
        Some
      )))
      .is_err()
    );
  }
  for order in [Ordering::Acquire, Ordering::AcqRel] {
    assert!(catch_unwind(AssertUnwindSafe(|| atom.store(six, order))).is_err());
  }
  // A refused call writes nothing.
  assert_eq!(atom.load(Ordering::SeqCst), five);
}

#[test]
fn rmw_all_orderings_128() {
  // Each read-modify-write under each ordering: what it returns, and what it stores.
  macro_rules! check_rmw_orders {
    ($fn_name:ident, $atom:ty, $a:expr, $v:expr) => {
      #[inline(never)]
      fn $fn_name() {
        let (a, v) = ($a, $v);
        let atom = <$atom>::new(a);
        let reset = || atom.store(a, Ordering::Relaxed);
        let stored = || atom.load(Ordering::Relaxed);
        for order in ALL_ORDERS {
          reset();
          assert_eq!((atom.swap(v, order), stored()), (a, v));
          reset();
          assert_eq!(
            (atom.fetch_add(v, order), stored()),
            (a, a.wrapping_add(&v))
          );
          reset();
          assert_eq!(
            (atom.fetch_sub(v, order), stored()),
            (a, a.wrapping_sub(&v))
          );
          reset();
          assert_eq!((atom.fetch_and(v, order), stored()), (a, a.bitand(v)));
          reset();
          assert_eq!((atom.fetch_or(v, order), stored()), (a, a.bitor(v)));
          reset();
          assert_eq!((atom.fetch_xor(v, order), stored()), (a, a.bitxor(v)));
          reset();
          assert_eq!(
            (atom.fetch_nand(v, order), stored()),
            (a, a.bitand(v).not())
          );
          reset();
          assert_eq!((atom.fetch_max(v, order), stored()), (a, a.max(v)));
          reset();
          assert_eq!((atom.fetch_min(v, order), stored()), (a, a.min(v)));
          reset();
          let sum = a.wrapping_add(&v);
          assert_eq!((atom.fetch_checked_add(v, order), stored()), (Ok(a), sum));
          reset();
          let difference = a.wrapping_sub(&v);
          assert_eq!(
            (atom.fetch_checked_sub(v, order), stored()),
            (Ok(a), difference)
          );
          reset();
          assert_eq!(
            (atom.fetch_saturating_add(v, order), stored()),
            (a, a.saturating_add(&v))
          );
          reset();
          assert_eq!(
            (atom.fetch_saturating_sub(v, order), stored()),
            (a, a.saturating_sub(&v))
          );
        }
      }
      $fn_name();
    };
  }

  check_rmw_orders!(orders_u100, AtomicU100, u100::new(10), u100::new(3));
  // Operands of two signs, which an unsigned comparison would order the other way round.
  check_rmw_orders!(orders_i127, AtomicI127, i127::new(-5), i127::new(2));
}

#[test]
fn threads_128() {
  let (threads, iters) = match tier() {
    Tier::Miri => (2usize, 8usize),
    Tier::Debug => (4, 2_000),
    Tier::Full => (8, 100_000),
  };

  let counter = AtomicU100::new(u100::ZERO);
  thread::scope(|scope| {
    for _ in 0..threads {
      scope.spawn(|| {
        for _ in 0..iters {
          counter.fetch_add(u100::ONE, Ordering::Relaxed);
        }
      });
    }
  });
  assert_eq!(
    counter.load(Ordering::SeqCst).value(),
    (threads * iters) as u128
  );

  let capped = AtomicI127::new(i127::new(i127::MAX.value() - 10));
  let oks: usize = thread::scope(|scope| {
    let handles: Vec<_> = (0..threads)
      .map(|_| {
        scope.spawn(|| {
          let mut n = 0usize;
          while capped
            .fetch_checked_add(i127::ONE, Ordering::AcqRel)
            .is_ok()
          {
            n += 1;
          }
          n
        })
      })
      .collect();
    handles.into_iter().map(|h| h.join().unwrap()).sum()
  });
  assert_eq!(oks, 10);
  assert_eq!(capped.load(Ordering::SeqCst), i127::MAX);
}

#[test]
fn layout_lock_free_const_and_aliases_128() {
  assert_eq!(size_of::<AtomicU100>(), 16);
  assert_eq!(align_of::<AtomicU100>(), 16);
  assert_eq!(
    size_of::<AtomicU100>(),
    size_of::<portable_atomic::AtomicU128>()
  );
  assert_eq!(
    align_of::<AtomicU100>(),
    align_of::<portable_atomic::AtomicU128>()
  );

  let atom = AtomicU100::new(u100::new(42));
  assert_eq!(atom.as_ptr() as usize, core::ptr::from_ref(&atom) as usize);

  assert_eq!(
    AtomicU100::is_lock_free(),
    portable_atomic::AtomicU128::is_lock_free()
  );
  assert_eq!(
    AtomicU100::is_always_lock_free(),
    portable_atomic::AtomicU128::is_always_lock_free()
  );

  assert_eq!(TypeId::of::<AtomicU65>(), TypeId::of::<Atomic<u65>>());
  assert_eq!(TypeId::of::<AtomicI127>(), TypeId::of::<Atomic<i127>>());

  static WIDE_COUNTER: AtomicU100 = AtomicU100::new(u100::new(7));
  WIDE_COUNTER.store(u100::new(99), Ordering::SeqCst);
  assert_eq!(WIDE_COUNTER.load(Ordering::SeqCst), u100::new(99));

  const ALWAYS: bool = AtomicU100::is_always_lock_free();
  assert_eq!(ALWAYS, portable_atomic::AtomicU128::is_always_lock_free());

  const _: () = {
    let a = AtomicU100::new(u100::new(123));
    assert!(a.into_inner().value() == 123);
    assert!(
      AtomicU100::is_always_lock_free() == portable_atomic::AtomicU128::is_always_lock_free()
    );
  };
}

#[cfg(feature = "serde")]
#[test]
fn serde_round_trip_128() {
  for raw in [0u128, 1, (1u128 << 99) + 7, u100::MAX.value()] {
    let val = u100::new(raw);
    let atom = AtomicU100::new(val);
    let json = serde_json::to_string(&atom).unwrap();
    assert_eq!(json, serde_json::to_string(&val).unwrap());
    let back: AtomicU100 = serde_json::from_str(&json).unwrap();
    assert_eq!(back.load(Ordering::Relaxed), val);

    let bin = postcard::to_stdvec(&atom).unwrap();
    assert_eq!(bin, postcard::to_stdvec(&val).unwrap());
    let back: AtomicU100 = postcard::from_bytes(&bin).unwrap();
    assert_eq!(back.load(Ordering::Relaxed), val);
  }

  for raw in [i127::MIN.value(), -1, 0, 1, i127::MAX.value()] {
    let val = i127::new(raw);
    let atom = AtomicI127::new(val);
    let json = serde_json::to_string(&atom).unwrap();
    assert_eq!(json, serde_json::to_string(&val).unwrap());
    let back: AtomicI127 = serde_json::from_str(&json).unwrap();
    assert_eq!(back.load(Ordering::Relaxed), val);

    let bin = postcard::to_stdvec(&atom).unwrap();
    assert_eq!(bin, postcard::to_stdvec(&val).unwrap());
    let back: AtomicI127 = postcard::from_bytes(&bin).unwrap();
    assert_eq!(back.load(Ordering::Relaxed), val);
  }
}
