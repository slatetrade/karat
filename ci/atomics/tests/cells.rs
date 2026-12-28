//! karat's atomics of 48, 64 and 100 bits against native arithmetic. On a target whose core stops
//! at 32 bits, such as 32-bit PowerPC, all of them are in `portable-atomic`'s cells; elsewhere
//! those of 48 and 64 bits are in core's, and the same tests check themselves.

use std::{
  collections::HashSet,
  fmt::Debug,
  ops::{Add, Sub},
  ptr,
  sync::atomic::Ordering::{AcqRel, Acquire, Relaxed, SeqCst},
  thread,
};

use karat::{
  Atomic, AtomicBits, AtomicDecimal, AtomicF64, AtomicI48, AtomicU48, AtomicU100, Decimal,
  FixedBits, Float, Ieee, Int, Uint, i48,
  traits::{AtomicValue, BinaryFloat},
  typenum::{U5, U8, U10, U48, U64},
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

/// `f16` in a cell of 64 bits, which it does not fill: its sign is bit 15.
type Half64 = Float<U5, U10, Ieee, u64>;

/// What each method of a float leaves over `x` with the operand `v`: the sum, the difference, the
/// maximum, the minimum, the negative and the magnitude.
fn left<T>(x: T, v: T) -> [T; 6]
where
  T: AtomicValue + BinaryFloat + Add<Output = T> + Sub<Output = T>,
{
  type FloatStep<T> = fn(&Atomic<T>, T) -> T;
  let steps: [FloatStep<T>; 6] = [
    |atomic, v| atomic.fetch_add(v, AcqRel),
    |atomic, v| atomic.fetch_sub(v, AcqRel),
    |atomic, v| atomic.fetch_max(v, AcqRel),
    |atomic, v| atomic.fetch_min(v, AcqRel),
    |atomic, _| atomic.fetch_neg(AcqRel),
    |atomic, _| atomic.fetch_abs(AcqRel),
  ];
  steps.map(|step| {
    let atomic = Atomic::from(x);
    assert!(step(&atomic, v) == x);
    atomic.load(SeqCst)
  })
}

#[test]
fn floats_in_cells_of_64_bits() {
  let rows: [(u64, u64, [u64; 6]); 3] = [
    (
      0x3ff0_0000_0000_1000,
      0x4008_0000_0000_0000,
      [
        0x4010_0000_0000_0400,
        0xbfff_ffff_ffff_f000,
        0x4008_0000_0000_0000,
        0x3ff0_0000_0000_1000,
        0xbff0_0000_0000_1000,
        0x3ff0_0000_0000_1000,
      ],
    ),
    (
      0xc200_0000_0004_0000,
      0x4200_0000_000c_0000,
      [
        0x3ff0_0000_0000_0000,
        0xc210_0000_0008_0000,
        0x4200_0000_000c_0000,
        0xc200_0000_0004_0000,
        0x4200_0000_0004_0000,
        0x4200_0000_0004_0000,
      ],
    ),
    (
      0x8000_0000_0000_0000,
      0,
      [0, 0x8000_0000_0000_0000, 0, 0x8000_0000_0000_0000, 0, 0],
    ),
  ];
  for (x, v, expected) in rows {
    assert_eq!(
      left(f64::from_bits(x), f64::from_bits(v)).map(f64::to_bits),
      expected,
      "{x:#x}, {v:#x}"
    );
  }
  let halves: [(u64, u64, [u64; 6]); 2] = [
    (
      0x3c00,
      0x4000,
      [0x4200, 0xbc00, 0x4000, 0x3c00, 0xbc00, 0x3c00],
    ),
    (
      0x8000,
      0x0000,
      [0x0000, 0x8000, 0x0000, 0x8000, 0x0000, 0x0000],
    ),
  ];
  for (x, v, expected) in halves {
    let got = left(Half64::from_bits(x), Half64::from_bits(v)).map(|x| x.to_bits());
    assert_eq!(got, expected, "{x:#x}, {v:#x}");
  }

  let sum = AtomicF64::new(0.0);
  thread::scope(|scope| {
    for _ in 0..4 {
      scope.spawn(|| {
        for _ in 0..2000 {
          sum.fetch_add(1.0, Relaxed);
        }
      });
    }
  });
  assert_eq!(sum.into_inner().to_bits(), 0x40bf_4000_0000_0000); // 8000
  let in_core = cfg!(target_has_atomic = "64");
  assert_eq!(
    (AtomicF64::is_lock_free(), AtomicF64::is_always_lock_free()),
    (in_core, in_core)
  );
  assert_eq!((size_of::<AtomicF64>(), align_of::<AtomicF64>()), (8, 8));
}

#[test]
fn a_cell_lends_its_value_and_takes_a_pointer() {
  /// Aligned for every atomic.
  #[repr(C, align(16))]
  struct Aligned<T>(T);

  let mut atomic = AtomicU48::new(u48::ZERO);
  *atomic.get_mut() = u48::new((1 << 47) | 5);
  assert_eq!(atomic.load(Relaxed), u48::new((1 << 47) | 5));
  let mut all = [const { AtomicU48::new(u48::ZERO) }; 3];
  AtomicU48::get_mut_slice(&mut all)[1] = u48::MAX;
  assert_eq!(
    all.map(|atomic| atomic.load(Relaxed)),
    [u48::ZERO, u48::MAX, u48::ZERO]
  );

  let mut memory = Aligned(u48::new(7));
  // SAFETY: The pointer is aligned to 16 bytes, and no atomic to more. It points to the value in
  // `memory`, which nothing else reaches before the last use of `atomic`.
  let atomic = unsafe { AtomicU48::from_ptr(&raw mut memory.0) };
  assert_eq!(atomic.fetch_add(u48::new(1 << 32), AcqRel), u48::new(7));
  assert_eq!(memory.0, u48::new((1 << 32) | 7));
}
