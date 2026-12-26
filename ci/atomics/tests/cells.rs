//! karat's atomics of 48, 64 and 100 bits against native arithmetic. On a target whose core stops at
//! 32 bits, such as 32-bit PowerPC, all of them are in `portable-atomic`'s cells; elsewhere those of
//! 48 and 64 bits are in core's, and the same tests check themselves.

use std::{
  collections::HashSet,
  fmt::Debug,
  ptr,
  sync::atomic::Ordering::{AcqRel, Acquire, Relaxed, SeqCst},
  thread,
};

use karat::{
  Atomic, AtomicBits, AtomicDecimal, AtomicI48, AtomicU48, AtomicU100, AtomicValue, Decimal,
  FixedBits, Int, Uint, i48,
  typenum::{U8, U10, U48, U64},
  u48, u100,
};

/// One read-modify-write of an atomic of `T`, and what it does to the number in the cell.
struct Step<T: AtomicValue> {
  name: &'static str,
  /// Runs it: `Ok` with the value before it, or `Err` with the value that it refuses to change.
  run: fn(&Atomic<T>, T) -> Result<T, T>,
  /// The number that it leaves over the first one with the second as the operand, or `None` where
  /// it refuses.
  model: fn(i128, i128) -> Option<i128>,
}

/// Runs each step over every pair of the limits, their neighbors, -1, 0, 1 and half the maximum,
/// as far as the type has them.
#[inline(never)]
fn check<T: AtomicValue + Copy + PartialEq + Debug>(
  low: i128,
  high: i128,
  of: fn(i128) -> T,
  steps: &[Step<T>],
) {
  let mut values = vec![low, low + 1, -1, 0, 1, high / 2, high - 1, high];
  values.retain(|x| (low..=high).contains(x));
  for step in steps {
    for &x in &values {
      for &v in &values {
        let atomic = Atomic::from(of(x));
        let returned = (step.run)(&atomic, of(v));
        let (expected, left) = match (step.model)(x, v) {
          Some(next) => (Ok(of(x)), next),
          None => (Err(of(x)), x),
        };
        assert_eq!(returned, expected, "{} of {v} on {x}", step.name);
        assert_eq!(
          atomic.load(Relaxed),
          of(left),
          "{} of {v} on {x}",
          step.name
        );
      }
    }
  }
}

/// The steps of a row, whose type is `T` and whose values run from `L` to `H`: those of every type,
/// and `integer` adds those of an integer.
macro_rules! steps {
  (integer) => {{
    fn wrap(x: i128) -> Option<i128> {
      Some(L + (x - L).rem_euclid(H - L + 1))
    }
    let mut steps = steps!(every);
    steps.extend([
      steps!(@writes fetch_add, |x, v| wrap(x + v)),
      steps!(@writes fetch_sub, |x, v| wrap(x - v)),
      steps!(@writes fetch_and, |x, v| wrap(x & v)),
      steps!(@writes fetch_or, |x, v| wrap(x | v)),
      steps!(@writes fetch_xor, |x, v| wrap(x ^ v)),
      steps!(@writes fetch_nand, |x, v| wrap(!(x & v))),
    ]);
    steps
  }};
  (every) => {
    vec![
      steps!(@writes swap, |_, v| Some(v)),
      steps!(@writes fetch_max, |x, v| Some(x.max(v))),
      steps!(@writes fetch_min, |x, v| Some(x.min(v))),
      steps!(@writes fetch_saturating_add, |x, v| Some((x + v).clamp(L, H))),
      steps!(@writes fetch_saturating_sub, |x, v| Some((x - v).clamp(L, H))),
      steps!(@checks fetch_checked_add, |x, v| Some(x + v).filter(|y| (L..=H).contains(y))),
      steps!(@checks fetch_checked_sub, |x, v| Some(x - v).filter(|y| (L..=H).contains(y))),
    ]
  };
  (@writes $method:ident, $model:expr) => {
    Step::<T> {
      name: stringify!($method),
      run: |atomic, v| Ok(atomic.$method(v, AcqRel)),
      model: $model,
    }
  };
  (@checks $method:ident, $model:expr) => {
    Step::<T> {
      name: stringify!($method),
      run: |atomic, v| atomic.$method(v, AcqRel),
      model: $model,
    }
  };
}

macro_rules! rows {
  ($($name:ident: $value:ty, $low:expr, $high:expr, $of:expr, $steps:ident;)+) => {$(
    #[test]
    fn $name() {
      type T = $value;
      const L: i128 = $low;
      const H: i128 = $high;
      check::<T>(L, H, $of, &steps!($steps));
    }
  )+};
}

rows! {
  uint_48: u48, 0, (1 << 48) - 1, |x| u48::new(x as u64), integer;
  int_48: i48, -(1 << 47), (1 << 47) - 1, |x| i48::new(x as i64), integer;
  uint_64: Uint<U64>, 0, (1 << 64) - 1, |x| Uint::<U64>::new(x as u64), integer;
  int_64: Int<U64>, -(1 << 63), (1 << 63) - 1, |x| Int::<U64>::new(x as i64), integer;
  uint_100: u100, 0, (1 << 100) - 1, |x| u100::new(x as u128), integer;
  decimal_18: Decimal<U10, U8>, 1 - 10i128.pow(18), 10i128.pow(18) - 1,
    |x| Decimal::<U10, U8>::from_repr(x as i64).unwrap(), every;
}

#[test]
fn an_exchange_compares_the_whole_value() {
  // The two values differ in the upper 32 bits alone.
  let (a, b) = (u48::new(0x1234_5678_9abc), u48::new(0x4321_5678_9abc));
  let atomic = AtomicU48::new(a);
  assert_eq!(
    atomic.compare_exchange(b, u48::ZERO, AcqRel, Acquire),
    Err(a)
  );
  assert_eq!(atomic.load(SeqCst), a);
  assert_eq!(atomic.compare_exchange(a, b, AcqRel, Acquire), Ok(a));
  assert_eq!(atomic.load(SeqCst), b);
}

#[test]
fn threads_lose_no_update() {
  // `MAX - 100`, so the sum wraps at 48 bits.
  let atomic = AtomicU48::new(u48::new((1 << 48) - 101));
  let returned: Vec<u48> = thread::scope(|scope| {
    let handles: Vec<_> = (0..4)
      .map(|_| {
        scope.spawn(|| {
          (0..2000)
            .map(|_| atomic.fetch_add(u48::new(1), Relaxed))
            .collect::<Vec<_>>()
        })
      })
      .collect();
    handles
      .into_iter()
      .flat_map(|handle| handle.join().unwrap())
      .collect()
  });
  assert_eq!(atomic.load(SeqCst), u48::new(7899));
  let distinct: HashSet<u64> = returned.iter().map(|value| value.value()).collect();
  assert_eq!(distinct.len(), 8000);
}

#[test]
fn the_cells_are_as_the_docs_say() {
  let in_core = cfg!(target_has_atomic = "64");
  assert_eq!(AtomicU48::is_lock_free(), in_core);
  assert_eq!(AtomicU48::is_always_lock_free(), in_core);
  assert_eq!(AtomicI48::is_lock_free(), in_core);
  assert_eq!(AtomicI48::is_always_lock_free(), in_core);
  assert_eq!(AtomicDecimal::<U10, U8>::is_lock_free(), in_core);
  assert_eq!(AtomicDecimal::<U10, U8>::is_always_lock_free(), in_core);
  assert_eq!(
    AtomicU100::is_lock_free(),
    portable_atomic::AtomicU128::is_lock_free()
  );

  assert_eq!((size_of::<AtomicU48>(), align_of::<AtomicU48>()), (8, 8));
  assert_eq!(
    (
      size_of::<AtomicDecimal<U10, U8>>(),
      align_of::<AtomicDecimal<U10, U8>>()
    ),
    (8, 8)
  );
  assert_eq!(
    (size_of::<AtomicU100>(), align_of::<AtomicU100>()),
    (16, 16)
  );

  let atomic = AtomicU48::new(u48::MAX);
  assert_eq!(
    atomic.as_ptr().cast::<()>().cast_const(),
    ptr::from_ref(&atomic).cast::<()>()
  );
  assert_eq!(atomic.into_inner(), u48::MAX);
}

#[test]
fn flags_reach_every_bit() {
  let flags = AtomicBits::<U48>::new(FixedBits::ZERO);
  for index in 0..48 {
    assert!(!flags.bit_set(index, AcqRel));
    assert_eq!(flags.load(Relaxed).as_uint().value(), (2 << index) - 1);
  }
  for index in 0..48 {
    assert!(flags.bit_clear(index, AcqRel));
    assert!(!flags.bit_toggle(index, AcqRel));
    assert!(flags.bit_clear(index, AcqRel));
  }
  assert_eq!(flags.load(Relaxed).as_uint().value(), 0);
}
