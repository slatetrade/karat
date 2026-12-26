//! Basic operations, orderings, panics, layout, `const` evaluation and aliases of
//! [`Atomic`](crate::Atomic).

use core::{
  any::TypeId,
  fmt::Debug,
  sync::atomic::{AtomicI16, AtomicU8, AtomicU32, AtomicU64, Ordering},
};

use std::{
  format,
  panic::{AssertUnwindSafe, catch_unwind},
};
use typenum::{U7, U8, U12, U24, U48, U64};

use crate::{
  Atomic, AtomicI7, AtomicI12, AtomicI63, AtomicInt, AtomicU7, AtomicU24, AtomicU48, AtomicUint,
  AtomicValue, Int, Uint, i7, i12, i24, i48, i63, u7, u12, u24, u48,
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

#[inline(never)]
pub(super) fn check_basic_ops<T>(
  new: fn(T) -> Atomic<T>,
  into_inner: fn(Atomic<T>) -> T,
  as_ptr: fn(&Atomic<T>) -> *mut T,
  always_lock_free: fn() -> bool,
  a: T,
  b: T,
  c: T,
) where
  T: AtomicValue + Copy + Debug + Default + PartialEq,
{
  assert!(Atomic::<T>::is_lock_free());
  assert!(always_lock_free());

  let atom = new(a);
  assert_eq!(
    atom.as_ptr_addr(as_ptr),
    core::ptr::from_ref(&atom) as usize
  );
  assert_eq!(atom.load(Ordering::SeqCst), a);
  assert_eq!(format!("{atom:?}"), format!("{a:?}"));

  atom.store(b, Ordering::SeqCst);
  assert_eq!(atom.load(Ordering::Acquire), b);

  assert_eq!(atom.swap(c, Ordering::AcqRel), b);
  assert_eq!(atom.load(Ordering::Relaxed), c);

  // compare_exchange mismatch then match.
  assert_eq!(
    atom.compare_exchange(a, b, Ordering::SeqCst, Ordering::Acquire),
    Err(c)
  );
  assert_eq!(
    atom.compare_exchange(c, a, Ordering::AcqRel, Ordering::Relaxed),
    Ok(c)
  );
  assert_eq!(atom.load(Ordering::Relaxed), a);

  // compare_exchange_weak mismatch then retried match.
  assert_eq!(
    atom.compare_exchange_weak(b, c, Ordering::SeqCst, Ordering::Relaxed),
    Err(a)
  );
  loop {
    match atom.compare_exchange_weak(a, b, Ordering::AcqRel, Ordering::Acquire) {
      Ok(prev) => {
        assert_eq!(prev, a);
        break;
      }
      Err(actual) => assert_eq!(actual, a),
    }
  }
  assert_eq!(atom.load(Ordering::Relaxed), b);

  // try_update returning None once, then Some.
  assert_eq!(
    atom.try_update(Ordering::SeqCst, Ordering::Acquire, |_| None),
    Err(b)
  );
  assert_eq!(atom.load(Ordering::Relaxed), b);
  let mut calls = 0;
  assert_eq!(
    atom.try_update(Ordering::AcqRel, Ordering::Acquire, |cur| {
      calls += 1;
      assert_eq!(cur, b);
      Some(c)
    }),
    Ok(b)
  );
  assert!(calls >= 1);
  assert_eq!(atom.load(Ordering::Relaxed), c);

  // update.
  assert_eq!(atom.update(Ordering::SeqCst, Ordering::Relaxed, |_| a), c);
  assert_eq!(into_inner(atom), a);

  // From and Default.
  let from_val = Atomic::from(b);
  assert_eq!(from_val.load(Ordering::Relaxed), b);
  let default_val = Atomic::<T>::default();
  assert_eq!(default_val.load(Ordering::Relaxed), T::default());

  // Every valid ordering accepted by core.
  for order in LOAD_ORDERS {
    let _ = from_val.load(order);
  }
  for order in STORE_ORDERS {
    from_val.store(a, order);
  }
  for order in ALL_ORDERS {
    let _ = from_val.swap(b, order);
  }
  for success in ALL_ORDERS {
    for failure in LOAD_ORDERS {
      from_val.store(a, Ordering::Relaxed);
      assert_eq!(from_val.compare_exchange(a, b, success, failure), Ok(a));
      assert_eq!(from_val.compare_exchange(a, c, success, failure), Err(b));
      from_val.store(a, Ordering::Relaxed);
      loop {
        if let Ok(prev) = from_val.compare_exchange_weak(a, b, success, failure) {
          assert_eq!(prev, a);
          break;
        }
      }
    }
  }
}

trait PtrAddr<T: AtomicValue> {
  fn as_ptr_addr(&self, as_ptr: fn(&Self) -> *mut T) -> usize;
}

impl<T: AtomicValue> PtrAddr<T> for Atomic<T> {
  fn as_ptr_addr(&self, as_ptr: fn(&Self) -> *mut T) -> usize {
    as_ptr(self) as usize
  }
}

#[test]
fn basics_all_rows() {
  #[inline(never)]
  fn check_u7() {
    check_basic_ops(
      Atomic::<Uint<U7, u8>>::new,
      Atomic::<Uint<U7, u8>>::into_inner,
      Atomic::<Uint<U7, u8>>::as_ptr,
      Atomic::<Uint<U7, u8>>::is_always_lock_free,
      u7::new(0),
      u7::new(42),
      u7::MAX,
    );
  }
  #[inline(never)]
  fn check_i7() {
    check_basic_ops(
      Atomic::<Int<U7, i8>>::new,
      Atomic::<Int<U7, i8>>::into_inner,
      Atomic::<Int<U7, i8>>::as_ptr,
      Atomic::<Int<U7, i8>>::is_always_lock_free,
      i7::MIN,
      i7::new(-5),
      i7::MAX,
    );
    assert_eq!(format!("{:?}", AtomicI7::new(i7::new(-5))), "-5");
  }
  #[inline(never)]
  fn check_u8() {
    check_basic_ops(
      Atomic::<Uint<U8, u8>>::new,
      Atomic::<Uint<U8, u8>>::into_inner,
      Atomic::<Uint<U8, u8>>::as_ptr,
      Atomic::<Uint<U8, u8>>::is_always_lock_free,
      Uint::<U8, u8>::new(0),
      Uint::<U8, u8>::new(128),
      Uint::<U8, u8>::MAX,
    );
  }
  #[inline(never)]
  fn check_i8() {
    check_basic_ops(
      Atomic::<Int<U8, i8>>::new,
      Atomic::<Int<U8, i8>>::into_inner,
      Atomic::<Int<U8, i8>>::as_ptr,
      Atomic::<Int<U8, i8>>::is_always_lock_free,
      Int::<U8, i8>::MIN,
      Int::<U8, i8>::new(-1),
      Int::<U8, i8>::MAX,
    );
  }
  #[inline(never)]
  fn check_u12() {
    check_basic_ops(
      Atomic::<Uint<U12, u16>>::new,
      Atomic::<Uint<U12, u16>>::into_inner,
      Atomic::<Uint<U12, u16>>::as_ptr,
      Atomic::<Uint<U12, u16>>::is_always_lock_free,
      u12::new(1),
      u12::new(2047),
      u12::MAX,
    );
  }
  #[inline(never)]
  fn check_i12() {
    check_basic_ops(
      Atomic::<Int<U12, i16>>::new,
      Atomic::<Int<U12, i16>>::into_inner,
      Atomic::<Int<U12, i16>>::as_ptr,
      Atomic::<Int<U12, i16>>::is_always_lock_free,
      i12::MIN,
      i12::new(-1000),
      i12::MAX,
    );
  }
  #[inline(never)]
  fn check_u24() {
    check_basic_ops(
      Atomic::<Uint<U24, u32>>::new,
      Atomic::<Uint<U24, u32>>::into_inner,
      Atomic::<Uint<U24, u32>>::as_ptr,
      Atomic::<Uint<U24, u32>>::is_always_lock_free,
      u24::new(0),
      u24::new(0x12_3456),
      u24::MAX,
    );
  }
  #[inline(never)]
  fn check_i24() {
    check_basic_ops(
      Atomic::<Int<U24, i32>>::new,
      Atomic::<Int<U24, i32>>::into_inner,
      Atomic::<Int<U24, i32>>::as_ptr,
      Atomic::<Int<U24, i32>>::is_always_lock_free,
      i24::MIN,
      i24::new(-123_456),
      i24::MAX,
    );
  }
  #[inline(never)]
  fn check_u48() {
    check_basic_ops(
      Atomic::<Uint<U48, u64>>::new,
      Atomic::<Uint<U48, u64>>::into_inner,
      Atomic::<Uint<U48, u64>>::as_ptr,
      Atomic::<Uint<U48, u64>>::is_always_lock_free,
      u48::new(0),
      u48::new(0x1234_5678_9abc),
      u48::MAX,
    );
  }
  #[inline(never)]
  fn check_i48() {
    check_basic_ops(
      Atomic::<Int<U48, i64>>::new,
      Atomic::<Int<U48, i64>>::into_inner,
      Atomic::<Int<U48, i64>>::as_ptr,
      Atomic::<Int<U48, i64>>::is_always_lock_free,
      i48::MIN,
      i48::new(-987_654_321),
      i48::MAX,
    );
  }
  #[inline(never)]
  fn check_u64() {
    check_basic_ops(
      Atomic::<Uint<U64, u64>>::new,
      Atomic::<Uint<U64, u64>>::into_inner,
      Atomic::<Uint<U64, u64>>::as_ptr,
      Atomic::<Uint<U64, u64>>::is_always_lock_free,
      Uint::<U64, u64>::new(0),
      Uint::<U64, u64>::new(1 << 63),
      Uint::<U64, u64>::MAX,
    );
  }
  #[inline(never)]
  fn check_i64() {
    check_basic_ops(
      Atomic::<Int<U64, i64>>::new,
      Atomic::<Int<U64, i64>>::into_inner,
      Atomic::<Int<U64, i64>>::as_ptr,
      Atomic::<Int<U64, i64>>::is_always_lock_free,
      Int::<U64, i64>::MIN,
      Int::<U64, i64>::new(-1),
      Int::<U64, i64>::MAX,
    );
  }

  check_u7();
  check_i7();
  check_u8();
  check_i8();
  check_u12();
  check_i12();
  check_u24();
  check_i24();
  check_u48();
  check_i48();
  check_u64();
  check_i64();
}

#[test]
fn invalid_orderings_panic() {
  let atom = AtomicU7::new(u7::new(5));
  for order in [Ordering::Release, Ordering::AcqRel] {
    assert!(catch_unwind(AssertUnwindSafe(|| atom.load(order))).is_err());
    assert!(
      catch_unwind(AssertUnwindSafe(|| atom.compare_exchange(
        u7::new(5),
        u7::new(6),
        Ordering::SeqCst,
        order
      )))
      .is_err()
    );
    assert!(
      catch_unwind(AssertUnwindSafe(|| atom.try_update(
        Ordering::SeqCst,
        order,
        |v| Some(v)
      )))
      .is_err()
    );
  }
  for order in [Ordering::Acquire, Ordering::AcqRel] {
    assert!(catch_unwind(AssertUnwindSafe(|| atom.store(u7::new(1), order))).is_err());
  }
}

#[test]
fn layout_const_and_aliases() {
  assert_eq!(size_of::<AtomicU7>(), size_of::<AtomicU8>());
  assert_eq!(align_of::<AtomicU7>(), align_of::<AtomicU8>());
  assert_eq!(size_of::<AtomicI12>(), size_of::<AtomicI16>());
  assert_eq!(align_of::<AtomicI12>(), align_of::<AtomicI16>());
  assert_eq!(size_of::<AtomicU24>(), size_of::<AtomicU32>());
  assert_eq!(align_of::<AtomicU24>(), align_of::<AtomicU32>());
  assert_eq!(size_of::<AtomicU48>(), size_of::<AtomicU64>());
  assert_eq!(align_of::<AtomicU48>(), align_of::<AtomicU64>());

  // Generic and width aliases across all four rows.
  assert_eq!(
    TypeId::of::<AtomicUint<U7>>(),
    TypeId::of::<Atomic<Uint<U7, u8>>>()
  );
  assert_eq!(
    TypeId::of::<AtomicInt<U7>>(),
    TypeId::of::<Atomic<Int<U7, i8>>>()
  );
  assert_eq!(TypeId::of::<AtomicU7>(), TypeId::of::<Atomic<u7>>());
  assert_eq!(TypeId::of::<AtomicI12>(), TypeId::of::<Atomic<i12>>());
  assert_eq!(TypeId::of::<AtomicU24>(), TypeId::of::<Atomic<u24>>());
  assert_eq!(TypeId::of::<AtomicI63>(), TypeId::of::<Atomic<i63>>());

  // `static` and `const` usage.
  static COUNTER: AtomicU7 = AtomicU7::new(u7::new(0));
  COUNTER.store(u7::new(9), Ordering::SeqCst);
  assert_eq!(COUNTER.load(Ordering::SeqCst), u7::new(9));

  const _: () = {
    let a = AtomicU7::new(u7::new(7));
    let inner = a.into_inner();
    assert!(inner.value() == 7);
    assert!(AtomicU7::is_always_lock_free());
    assert!(AtomicI12::is_always_lock_free());
    assert!(AtomicU24::is_always_lock_free());
    assert!(AtomicU48::is_always_lock_free());
  };
}

#[test]
fn rmw_all_orderings() {
  macro_rules! check_rmw_orders {
    ($fn_name:ident, $atom:ty, $val:expr, $step:expr) => {
      #[inline(never)]
      fn $fn_name() {
        let atom = <$atom>::new($val);
        for order in ALL_ORDERS {
          let _ = atom.fetch_add($step, order);
          let _ = atom.fetch_sub($step, order);
          let _ = atom.fetch_and($step, order);
          let _ = atom.fetch_or($step, order);
          let _ = atom.fetch_xor($step, order);
          let _ = atom.fetch_nand($step, order);
          let _ = atom.fetch_max($step, order);
          let _ = atom.fetch_min($step, order);
          let _ = atom.fetch_checked_add($step, order);
          let _ = atom.fetch_checked_sub($step, order);
          let _ = atom.fetch_saturating_add($step, order);
          let _ = atom.fetch_saturating_sub($step, order);
        }
      }
      $fn_name();
    };
  }

  check_rmw_orders!(o_u7, AtomicU7, u7::new(10), u7::new(3));
  check_rmw_orders!(o_i7, AtomicI7, i7::new(-5), i7::new(2));
  check_rmw_orders!(
    o_u8,
    Atomic<Uint<U8, u8>>,
    Uint::<U8, u8>::new(10),
    Uint::<U8, u8>::new(3)
  );
  check_rmw_orders!(o_i12, AtomicI12, i12::new(-10), i12::new(5));
  check_rmw_orders!(o_u24, AtomicU24, u24::new(100), u24::new(7));
  check_rmw_orders!(o_u48, AtomicU48, u48::new(1000), u48::new(9));
  check_rmw_orders!(
    o_u64,
    Atomic<Uint<U64, u64>>,
    Uint::<U64, u64>::new(1000),
    Uint::<U64, u64>::new(9)
  );
  check_rmw_orders!(
    o_i64,
    Atomic<Int<U64, i64>>,
    Int::<U64, i64>::new(-1000),
    Int::<U64, i64>::new(9)
  );
}
