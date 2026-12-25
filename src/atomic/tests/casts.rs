//! The casts between a value and its atomic: the place and the length of what they return, what
//! each side writes and the other reads, threads, constants, and the memory that they rest on.

use core::{
  marker::PhantomData,
  ptr,
  sync::atomic::{
    AtomicI64, AtomicU8, AtomicU16, AtomicU32, AtomicU64,
    Ordering::{Relaxed, SeqCst},
  },
};

use std::{boxed::Box, thread, vec, vec::Vec};
use typenum::{U0, U1, U2, U4, U5, U8, U10, U12};
#[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
use typenum::{U18, U20};

#[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
use crate::aliases::{f80, f128, i100, u100};
use crate::{
  Atomic, AtomicU7, AtomicU48, AtomicValue, Decimal, FixedBits, Float, Ieee,
  aliases::{f8e5m2, f16, i7, i12, i24, i48, u7, u12, u24, u48},
  atomic::sealed::PrimitiveAlignment,
  bigint::tier,
};

type Decimal8 = Decimal<U1, U0, i8>;
type Decimal16 = Decimal<U2, U2, i16>;
type Decimal32 = Decimal<U5, U4, i32>;
type Decimal64 = Decimal<U10, U8, i64>;
#[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
type Decimal128 = Decimal<U20, U18, i128>;
// Formats that do not fill their storage.
type Half32 = Float<U5, U10, Ieee, u32>;
type Half64 = Float<U5, U10, Ieee, u64>;

/// A value that the casts take.
trait Value: AtomicValue + Copy + PartialEq + Send + Sync + 'static {
  /// Three values, each different from the others.
  const VALUES: [Self; 3];

  /// `as_ptr`, which the atomics of each storage have for themselves.
  fn place(atomic: &Atomic<Self>) -> *mut Self;
}

macro_rules! values {
  ($($value:ty: $a:ident $b:ident $c:ident;)+) => {$(
    impl Value for $value {
      const VALUES: [Self; 3] = [<$value>::$a, <$value>::$b, <$value>::$c];

      fn place(atomic: &Atomic<Self>) -> *mut Self {
        atomic.as_ptr()
      }
    }
  )+};
}

values! {
  u7: ONE ZERO MAX;
  i7: MIN ONE MAX;
  Decimal8: MIN ZERO MAX;
  f8e5m2: MIN ONE MAX;
  u12: ONE ZERO MAX;
  i12: MIN ONE MAX;
  Decimal16: MIN ZERO MAX;
  f16: MIN ONE MAX;
  u24: ONE ZERO MAX;
  i24: MIN ONE MAX;
  Decimal32: MIN ZERO MAX;
  Half32: MIN ONE MAX;
  f32: MIN EPSILON MAX;
  u48: ONE ZERO MAX;
  i48: MIN ONE MAX;
  Decimal64: MIN ZERO MAX;
  Half64: MIN ONE MAX;
  f64: MIN EPSILON MAX;
}

#[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
values! {
  u100: ONE ZERO MAX;
  i100: MIN ONE MAX;
  Decimal128: MIN ZERO MAX;
  f80: MIN ONE MAX;
  f128: MIN ONE MAX;
}

impl Value for FixedBits<U12> {
  const VALUES: [Self; 3] = [
    FixedBits::from_uint(u12::ONE),
    FixedBits::from_uint(u12::ZERO),
    FixedBits::from_uint(u12::MAX),
  ];

  fn place(atomic: &Atomic<Self>) -> *mut Self {
    atomic.as_ptr()
  }
}

macro_rules! check_each {
  ($check:ident: $($value:ty),+) => {
    $($check::<$value>();)+
  };
}

/// Runs a check for one type of each kind at each width whose values `from_mut` takes on this
/// target.
macro_rules! for_values_that_can_be_lent {
  ($check:ident) => {
    check_each!($check: u7, i7, Decimal8, f8e5m2);
    check_each!($check: u12, i12, Decimal16, f16, FixedBits<U12>);
    check_each!($check: u24, i24, Decimal32, Half32, f32);
    #[cfg(target_has_atomic_primitive_alignment = "64")]
    check_each!($check: u48, i48, Decimal64, Half64, f64);
  };
}

/// Runs a check for one type of each kind at every width.
macro_rules! for_every_value {
  ($check:ident) => {
    for_values_that_can_be_lent!($check);
    #[cfg(not(target_has_atomic_primitive_alignment = "64"))]
    check_each!($check: u48, i48, Decimal64, Half64, f64);
    #[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
    check_each!($check: u100, i100, Decimal128, f80, f128);
  };
}

/// `get_mut` is the place of the atomic, and each side reads what the other has written.
#[inline(never)]
fn check_get_mut<T: Value>() {
  let [a, b, c] = T::VALUES;
  let mut atomic = Atomic::from(a);
  let place = ptr::from_ref(&atomic).cast::<T>();
  let value = atomic.get_mut();
  assert!(ptr::eq(value, place));
  assert!(*value == a);
  *value = b;
  assert!(atomic.load(Relaxed) == b);
  assert!(atomic.swap(c, SeqCst) == b);
  assert!(*atomic.get_mut() == c);
}

#[test]
fn an_atomic_lends_its_value() {
  for_every_value!(check_get_mut);
}

/// `from_mut` is the place of the value. What the atomic writes is there afterwards, and the values
/// beside it stay.
#[inline(never)]
fn check_from_mut<T: Value>()
where
  T::Cell: PrimitiveAlignment,
{
  let [a, b, c] = T::VALUES;
  let mut values = [a, b, c];
  let place = ptr::from_ref(&values[1]);
  let atomic = Atomic::from_mut(&mut values[1]);
  assert!(ptr::eq(ptr::from_mut(atomic).cast::<T>(), place));
  assert!(atomic.load(Relaxed) == b);
  atomic.store(c, Relaxed);
  // A shared reborrow writes too.
  let shared = &*atomic;
  assert!(shared.swap(a, SeqCst) == c);
  assert!(atomic.load(Relaxed) == a);
  assert!(values == [a, a, c]);
  // The value can be lent again.
  assert!(Atomic::from_mut(&mut values[1]).swap(b, SeqCst) == a);
  assert!(values == [a, b, c]);
}

#[test]
fn a_value_is_lent_as_an_atomic() {
  for_values_that_can_be_lent!(check_from_mut);
}

/// `get_mut_slice` has the place and the length of the slice, each value at its index, and leaves
/// the atomics outside the slice alone.
#[inline(never)]
fn check_get_mut_slice<T: Value>() {
  let [a, b, c] = T::VALUES;
  for len in [0, 1, 5] {
    let mut atomics: Vec<Atomic<T>> = (0..len).map(|_| Atomic::from(a)).collect();
    let place = atomics.as_ptr().cast::<T>();
    let values = Atomic::get_mut_slice(&mut atomics);
    assert_eq!(values.len(), len);
    assert!(ptr::eq(values.as_ptr(), place));
    for (index, value) in values.iter_mut().enumerate() {
      assert!(*value == a);
      *value = [b, c][index % 2];
    }
    for (index, atomic) in atomics.iter().enumerate() {
      assert!(atomic.load(Relaxed) == [b, c][index % 2]);
    }
  }

  let mut atomics = [a; 5].map(Atomic::<T>::from);
  Atomic::get_mut_slice(&mut atomics[1..4]).fill(b);
  assert!(atomics.map(|atomic| atomic.load(Relaxed)) == [a, b, b, b, a]);
}

#[test]
fn a_slice_of_atomics_lends_its_values() {
  for_every_value!(check_get_mut_slice);
}

/// The same for `from_mut_slice`.
#[inline(never)]
fn check_from_mut_slice<T: Value>()
where
  T::Cell: PrimitiveAlignment,
{
  let [a, b, c] = T::VALUES;
  for len in [0, 1, 5] {
    let mut values = vec![a; len];
    let place = values.as_ptr();
    let atomics = Atomic::from_mut_slice(&mut values);
    assert_eq!(atomics.len(), len);
    assert!(ptr::eq(atomics.as_ptr().cast::<T>(), place));
    for (index, atomic) in atomics.iter().enumerate() {
      assert!(atomic.swap([b, c][index % 2], SeqCst) == a);
    }
    for (index, value) in values.iter().enumerate() {
      assert!(*value == [b, c][index % 2]);
    }
  }

  let mut values = [a; 5];
  for atomic in Atomic::from_mut_slice(&mut values[1..4]) {
    atomic.store(b, Relaxed);
  }
  assert!(values == [a, b, b, b, a]);
}

#[test]
fn a_slice_of_values_is_lent_as_atomics() {
  for_values_that_can_be_lent!(check_from_mut_slice);
}

/// Memory that is aligned for every atomic. A value alone may be aligned to less: a `u48` in a
/// variable or in a `Box` is aligned to 4 bytes on 32-bit x86 Linux, and its atomic to 8.
#[repr(C, align(16))]
struct Aligned<T>(T);

/// `from_ptr` on a value: the atomic and the pointer read what the other has written.
#[inline(never)]
fn check_pointer_to_a_value<T: Value>() {
  let [a, b, c] = T::VALUES;
  let mut memory = Aligned(a);
  let place = ptr::from_mut(&mut memory.0);
  // SAFETY: `place` is aligned to 16 bytes, and no atomic to more. It points to the `T` in
  // `memory`, which this thread alone reaches, and only through `place` until the last use of
  // `atomic`.
  let atomic = unsafe { Atomic::from_ptr(place) };
  assert!(atomic.load(Relaxed) == a);
  assert!(atomic.swap(b, SeqCst) == a);
  // SAFETY: As above. The read lies between two operations of the atomic on one thread.
  let read = unsafe { place.read() };
  assert!(read == b);
  // SAFETY: As above, for a write.
  unsafe { place.write(c) };
  assert!(atomic.load(Relaxed) == c);
  atomic.store(a, Relaxed);
  assert!(memory.0 == a);
}

#[test]
fn a_pointer_to_a_value_is_an_atomic() {
  for_every_value!(check_pointer_to_a_value);
}

/// `from_ptr` on the pointer that `as_ptr` gives, and on a block that was allocated as an atomic.
#[inline(never)]
fn check_pointer_to_an_atomic<T: Value>() {
  let [a, b, c] = T::VALUES;
  let first = Atomic::from(a);
  let place = T::place(&first);
  // SAFETY: `place` comes from `as_ptr` of `first`, so it is aligned for the atomic and points to
  // the value in it, which outlives `second`. This thread alone uses the two.
  let second = unsafe { Atomic::from_ptr(place) };
  assert!(ptr::eq(second, &first));
  assert!(second.swap(b, SeqCst) == a);
  assert!(first.swap(c, SeqCst) == b);
  // SAFETY: As above. The write lies between two operations of the atomics on one thread.
  unsafe { place.write(a) };
  assert!(second.load(Relaxed) == a);

  let block = Box::into_raw(Box::new(Atomic::<T>::from(b)));
  // SAFETY: `block` was allocated and written as an `Atomic<T>`, so it is aligned for one and holds
  // a `T`. It lives until it is freed below, after the last use of `atomic`.
  let atomic = unsafe { Atomic::from_ptr(block.cast::<T>()) };
  assert!(atomic.swap(c, SeqCst) == b);
  // SAFETY: `block` comes from `Box::into_raw`, and nothing uses it or `atomic` after this.
  let freed = unsafe { Box::from_raw(block) };
  assert!(freed.load(Relaxed) == c);
}

#[test]
fn a_pointer_to_an_atomic_is_that_atomic() {
  for_every_value!(check_pointer_to_an_atomic);
}

/// How many threads add, and how often each does, a multiple of 4.
fn work() -> (usize, usize) {
  if tier().is_miri() { (2, 8) } else { (4, 1000) }
}

/// Runs `add` on several threads through a pointer to a value, and returns the value afterwards.
#[inline(never)]
fn through_a_pointer<T: Value>(value: T, add: fn(&Atomic<T>)) -> T
where
  T::Cell: Sync,
{
  let (threads, times) = work();
  let mut memory = Aligned(value);
  // SAFETY: The pointer is aligned to 16 bytes, and no atomic to more. It points to the `T` in
  // `memory`, which nothing but `atomic` reaches until the scope has joined its threads.
  let atomic = unsafe { Atomic::from_ptr(ptr::from_mut(&mut memory.0)) };
  thread::scope(|scope| {
    for _ in 0..threads {
      scope.spawn(|| (0..times).for_each(|_| add(atomic)));
    }
  });
  memory.0
}

#[test]
fn threads_share_a_pointer() {
  let (threads, times) = work();
  let sum = threads * times;
  let hits = through_a_pointer(u7::ZERO, |hits| {
    hits.fetch_add(u7::ONE, Relaxed);
  });
  assert_eq!(usize::from(hits.value()), sum % 128);
  let hits = through_a_pointer(u48::ZERO, |hits| {
    hits.fetch_add(u48::ONE, Relaxed);
  });
  assert_eq!(hits, u48::new(sum as u64));
  #[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
  {
    let hits = through_a_pointer(u100::ZERO, |hits| {
      hits.fetch_add(u100::ONE, Relaxed);
    });
    assert_eq!(hits, u100::new(sum as u128));
  }
}

#[test]
fn threads_share_lent_values() {
  let (threads, times) = work();
  let sum = threads * times;

  let mut value = u7::ZERO;
  let atomic = &*AtomicU7::from_mut(&mut value);
  thread::scope(|scope| {
    for _ in 0..threads {
      scope.spawn(|| {
        for _ in 0..times {
          atomic.fetch_add(u7::ONE, Relaxed);
        }
      });
    }
  });
  assert_eq!(usize::from(value.value()), sum % 128);

  let mut values = [u7::ZERO; 4];
  let atomics = &*AtomicU7::from_mut_slice(&mut values);
  thread::scope(|scope| {
    for _ in 0..threads {
      scope.spawn(|| {
        for index in 0..times {
          atomics[index % 4].fetch_add(u7::ONE, Relaxed);
        }
      });
    }
  });
  let sums = values.map(|value| usize::from(value.value()));
  assert_eq!(sums, [sum / 4 % 128; 4]);
}

/// What the compiler's interpreter runs in every build. It checks that each reference is aligned,
/// within its memory and to a valid value.
const LENT: [u7; 4] = {
  let mut values = [u7::new(1), u7::new(2)];
  *AtomicU7::from_mut(&mut values[0]) = AtomicU7::new(u7::new(3));
  AtomicU7::from_mut_slice(&mut values)[1] = AtomicU7::new(u7::new(4));
  let mut atomics = [AtomicU7::new(u7::new(5)), AtomicU7::new(u7::new(6))];
  *atomics[0].get_mut() = u7::new(7);
  AtomicU7::get_mut_slice(&mut atomics)[1] = u7::new(8);
  let [first, second] = atomics;
  let [a, b] = values;
  [a, b, first.into_inner(), second.into_inner()]
};

/// The same for `from_ptr`, and for `get_mut` at a width whose value can be aligned to less.
const POINTED: [u48; 2] = {
  let mut memory = Aligned(u48::new(1));
  // SAFETY: The pointer is aligned to 16 bytes, and no atomic to more. It points to the value in
  // `memory`, which nothing else reaches before the last use of `atomic`.
  let atomic = unsafe { AtomicU48::from_ptr(&raw mut memory.0) };
  // SAFETY: `as_ptr` gives the pointer to that value back, and it is valid for a write.
  unsafe { atomic.as_ptr().write(u48::new(2)) };
  let mut owned = AtomicU48::new(u48::new(3));
  *owned.get_mut() = u48::new(4);
  [memory.0, owned.into_inner()]
};

#[test]
fn the_casts_run_in_constants() {
  assert_eq!(LENT, [u7::new(3), u7::new(4), u7::new(7), u7::new(8)]);
  assert_eq!(POINTED, [u48::new(2), u48::new(4)]);
}

/// An atomic has the size of its value, and is aligned to that size.
#[inline(never)]
fn check_memory<T: Value>() {
  assert_eq!(size_of::<Atomic<T>>(), size_of::<T>());
  assert_eq!(align_of::<Atomic<T>>(), size_of::<T>());
  assert!(align_of::<T>() <= align_of::<Atomic<T>>());
}

#[test]
fn the_memory_that_the_casts_rest_on() {
  for_every_value!(check_memory);
  assert_eq!(
    align_of::<u48>() == align_of::<AtomicU48>(),
    cfg!(target_has_atomic_primitive_alignment = "64")
  );
}

/// Autoref probe for `PrimitiveAlignment`: a cell that implements it finds the method of `Lends`,
/// and any other type that of `DoesNotLend`.
struct Probe<C>(PhantomData<C>);

trait Lends {
  fn lends(&self) -> bool;
}

impl<C: PrimitiveAlignment> Lends for Probe<C> {
  fn lends(&self) -> bool {
    true
  }
}

trait DoesNotLend {
  fn lends(&self) -> bool;
}

impl<C> DoesNotLend for &Probe<C> {
  fn lends(&self) -> bool {
    false
  }
}

macro_rules! lends {
  ($cell:ty) => {{
    let probe = &Probe::<$cell>(PhantomData);
    probe.lends()
  }};
}

/// On most targets `u128` has the alignment of its atomic, so that the assertion in the cast would
/// let it through: the trait alone keeps `from_mut` from 128 bits.
#[test]
fn only_cells_of_core_lend_values() {
  assert!(!lends!(()));
  assert!(lends!(AtomicU8) && lends!(AtomicU16) && lends!(AtomicU32));
  let lends_64_bits = cfg!(target_has_atomic_primitive_alignment = "64");
  assert_eq!(lends!(AtomicU64), lends_64_bits);
  assert_eq!(lends!(AtomicI64), lends_64_bits);
  #[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
  {
    assert!(!lends!(portable_atomic::AtomicU128));
    assert!(!lends!(portable_atomic::AtomicI128));
  }
}
