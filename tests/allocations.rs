//! The allocations and the frees of the operations of the integers in a heap storage, counted by a
//! global allocator that this test binary alone has.
//!
//! The address of the limbs shows where a result lives, and not an allocation that came and went:
//! an operation may allocate, free and end at the address it started from. So each check counts the
//! calls of the allocator around one operation, on the thread of its test, and compares them with
//! what the heap storages promise: an operation builds only the integers that it returns, none
//! when it returns `None` or an error, and one that takes its integer by value stores its result
//! in that allocation, where the storage holds its value in place, as a `Box` does. The casts of
//! the cast traits, such as `checked_cast` and `widen`, are the exception there: they build their
//! target from the words of their source. A shared storage never writes a value that it holds: a
//! result is a new allocation, unless it is the allocation of an operand, which it then shares or
//! takes over, as the absolute value of a value that is not negative and the conversions into a
//! non-zero integer do, and an integer that an operation takes gives up its share unless the
//! result is its allocation, which frees the allocation only where no other owner holds it.
//!
//! The digits and the forms that return a `Vec` or a `String` are counted too, in a heap storage
//! and in the inline twin: a constructor from digits builds the integer that it returns and
//! nothing for `None`. A nonempty lazy iterator over a heap value owns one allocation. A collected
//! writer reserves its result once and may also use a single block of working space.
//!
//! The decimals over a heap storage are counted last, by the same rules but one, which their docs
//! give: a decimal stores the value that it computed, so in a shared storage a result that equals
//! an operand is a new allocation, and not a share of the operand.

#![cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]

#[cfg(any(feature = "std", feature = "alloc"))]
use std::rc::Rc;
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
use std::{
  alloc::{GlobalAlloc, Layout, System},
  cell::Cell,
  hint::black_box,
  thread::LocalKey,
};

use karat::{
  B256, FixedBits, FixedBytes, Int, NonZeroInt, NonZeroUint, Saturating, Uint, Wrapping,
  traits::{
    ArrayInteger, CheckedCastFrom, CheckedOps, ExtendedGcd, FixedByteSeq, FixedInteger,
    FixedNonZero, FromLimbs, IntegerBits, IntegerByteOrder, IntegerFloat, IntegerMath, IntegerOne,
    ModularOps, NonZeroLimits, SaturatingOps, SignedBits, SignedFixedInteger, SignedNonZero,
    UnsignedBits, UnsignedDigits, UnsignedFixedInteger, UnsignedMath, UnsignedNonZero, WidenFrom,
    WrappingOps,
  },
  typenum::{U0, U7, U12, U100, U128, U130, U256},
};
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;

/// The system allocator, with the calls of each thread counted.
struct Counting;

thread_local! {
  /// The calls of `alloc`, `alloc_zeroed` and `realloc` on this thread.
  static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };

  /// The calls of `dealloc` on this thread.
  static FREES: Cell<usize> = const { Cell::new(0) };

  /// The calls of `alloc_zeroed` on this thread, which `ALLOCATIONS` counts too.
  static ZEROED: Cell<usize> = const { Cell::new(0) };

  /// The blocks that this thread allocated, less those that it freed. It may free a block of
  /// another thread, so that there can be less than none.
  static LIVE: Cell<isize> = const { Cell::new(0) };

  /// The most that `LIVE` was since a check set it.
  static PEAK: Cell<isize> = const { Cell::new(0) };

  /// Whether this thread is watched: it frees only blocks that it allocates meanwhile, and each of
  /// them is looked at before it is freed.
  static WATCHED: Cell<bool> = const { Cell::new(false) };

  /// The blocks of this thread that held a byte that is not zero when they were freed, while it
  /// was watched.
  static DIRTY: Cell<usize> = const { Cell::new(0) };

  /// Minimum block size inspected while `WATCHED` is set (0 watches every block).
  #[cfg(all(feature = "zeroize", any(feature = "std", feature = "alloc")))]
  static WATCH_MIN: Cell<usize> = const { Cell::new(0) };

  /// Count of blocks with size at least `WATCH_MIN` freed while `WATCHED` is set.
  #[cfg(all(feature = "zeroize", any(feature = "std", feature = "alloc")))]
  static WATCHED_FREES: Cell<usize> = const { Cell::new(0) };
}

/// Adds one to `counter` on this thread.
///
/// The standard library guarantees that its thread-locals never allocate with the global
/// allocator, also on a target that allocates their storage on first use, and these cells have a
/// constant initializer and no destructor, so an access registers nothing: the allocator is not
/// entered again from here. `try_with` leaves a call uncounted that arrives while the locals of its
/// thread are being destroyed, and the addition wraps, so that nothing here can panic, which an
/// allocator must not do.
fn count(counter: &'static LocalKey<Cell<usize>>) {
  let _ = counter.try_with(|calls| calls.set(calls.get().wrapping_add(1)));
}

/// Adds `change` to the live blocks of this thread, in the way in which [`count`] adds one.
fn change_live(change: isize) {
  let _ = LIVE.try_with(|live| {
    let blocks = live.get().wrapping_add(change);
    live.set(blocks);
    let _ = PEAK.try_with(|peak| peak.set(peak.get().max(blocks)));
  });
}

// SAFETY: each method gives its arguments unchanged to the method of the same name of `System`, or
// `alloc` to `alloc_zeroed`, which promises more, and returns what that returns. So what a caller
// must guarantee to this allocator is what `System` requires, the blocks of this allocator are
// those of `System`, and `System` keeps the contract of `GlobalAlloc` towards the caller. The
// counting touches no block, the watch reads one before it is freed, and neither can unwind.
unsafe impl GlobalAlloc for Counting {
  unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
    count(&ALLOCATIONS);
    change_live(1);
    if WATCHED.try_with(Cell::get).unwrap_or(false) {
      // Every byte of a block that is looked at has a value.
      // SAFETY: the caller guarantees that `layout` has a size that is not zero.
      return unsafe { System.alloc_zeroed(layout) };
    }
    // SAFETY: the caller guarantees that `layout` has a size that is not zero.
    unsafe { System.alloc(layout) }
  }

  unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
    count(&ALLOCATIONS);
    count(&ZEROED);
    change_live(1);
    // SAFETY: the caller guarantees that `layout` has a size that is not zero.
    unsafe { System.alloc_zeroed(layout) }
  }

  unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
    count(&ALLOCATIONS);
    // A block that moves is freed as it is, and the bytes that it gains have no value, so it counts
    // as one that was not zero, and the watch ends.
    if WATCHED.try_with(Cell::take).unwrap_or(false) {
      count(&DIRTY);
    }
    // SAFETY: the caller guarantees that `ptr` is a block that this allocator, and so `System`,
    // has allocated and not freed, that `layout` is the layout it was allocated with, and that
    // `new_size` is not zero and does not overflow `isize` when it is rounded up to the alignment
    // of `layout`.
    unsafe { System.realloc(ptr, layout, new_size) }
  }

  unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
    count(&FREES);
    change_live(-1);
    if WATCHED.try_with(Cell::get).unwrap_or(false) {
      #[cfg(all(feature = "zeroize", any(feature = "std", feature = "alloc")))]
      let check = layout.size() >= WATCH_MIN.try_with(Cell::get).unwrap_or(0);
      #[cfg(not(all(feature = "zeroize", any(feature = "std", feature = "alloc"))))]
      let check = true;
      if check {
        #[cfg(all(feature = "zeroize", any(feature = "std", feature = "alloc")))]
        count(&WATCHED_FREES);
        // SAFETY: the caller guarantees that `ptr` is a block of `layout.size()` bytes that nothing
        // else uses, and it is freed only below. A watched thread frees only blocks that it
        // allocated while it was watched, which were zeroed then, and the operations that are
        // watched write integers alone, which have no padding. So every byte of them has a value.
        let block = unsafe { std::slice::from_raw_parts(ptr, layout.size()) };
        if block.iter().any(|byte| *byte != 0) {
          count(&DIRTY);
        }
      }
    }
    // SAFETY: the caller guarantees that `ptr` is a block that this allocator, and so `System`,
    // has allocated and not freed, and that `layout` is the layout it was allocated with.
    unsafe { System.dealloc(ptr, layout) }
  }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// What `operation` returns, with the allocations and the frees of this thread while it ran. The
/// result is still alive when the counts are read, so its own allocation is not freed in them.
///
/// The result goes through `black_box`, and so do the operands that the tests build: an optimizing
/// compiler may remove an allocation that nothing observes, with its free, and the counts are
/// those of the operations as written only while every value in them is observed.
fn counted<T>(operation: impl FnOnce() -> T) -> (T, [usize; 2]) {
  let before = [ALLOCATIONS.get(), FREES.get()];
  let result = black_box(operation());
  let after = [ALLOCATIONS.get(), FREES.get()];
  (
    result,
    [
      after[0].wrapping_sub(before[0]),
      after[1].wrapping_sub(before[1]),
    ],
  )
}

/// Asserts that `$operation` allocates `$allocations` times and frees `$frees` times, and gives its
/// result. The operation borrows what it only reads and takes what it consumes, so a consumed
/// operand that the operation does not return is freed inside the count, and a borrowed one is
/// not.
macro_rules! allocates {
  ($allocations:expr, $frees:expr; $operation:expr) => {{
    let (result, counts) = counted(|| $operation);
    assert_eq!(counts, [$allocations, $frees], "{}", stringify!($operation));
    result
  }};
}

/// As `allocates!`, and asserts that the operation has `$alive` blocks at its peak, those of its
/// result included.
#[cfg(any(feature = "std", feature = "alloc"))]
macro_rules! blocks {
  ($allocations:expr, $frees:expr, $alive:expr; $operation:expr) => {{
    let before = LIVE.get();
    PEAK.set(before);
    let result = allocates!($allocations, $frees; $operation);
    let alive = PEAK.get().abs_diff(before);
    assert_eq!(alive, $alive, "{}", stringify!($operation));
    result
  }};
}

/// Heap working-space allocations per spilling call when `WORK_STACK` is zero and an allocator
/// feature is enabled.
const WORK: usize =
  (karat::WORK_STACK == 0 && cfg!(any(feature = "std", feature = "alloc"))) as usize;

/// The inline twin of `Boxed` and of each `Shared`.
type Inline = Uint<U256, [u64; 4]>;

static PANIC_HOOK: std::sync::Once = std::sync::Once::new();

thread_local! {
  static AT_PANIC: Cell<Option<[usize; 2]>> = const { Cell::new(None) };
  #[cfg(all(feature = "zeroize", any(feature = "std", feature = "alloc")))]
  static SILENT_PANIC: Cell<bool> = const { Cell::new(false) };
}

fn install_panic_hook() {
  PANIC_HOOK.call_once(|| {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
      let silent = AT_PANIC.with(|slot| match slot.get() {
        Some(_) => {
          slot.set(Some([ALLOCATIONS.get(), FREES.get()]));
          true
        }
        None => false,
      });
      #[cfg(all(feature = "zeroize", any(feature = "std", feature = "alloc")))]
      let silent = silent || SILENT_PANIC.with(Cell::get);
      if !silent {
        previous(info);
      }
    }));
  });
}

#[cfg(all(feature = "zeroize", any(feature = "std", feature = "alloc")))]
fn catch_silent_panic<T>(operation: impl FnOnce() -> T) -> std::thread::Result<T> {
  install_panic_hook();
  SILENT_PANIC.with(|flag| flag.set(true));
  let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(operation));
  SILENT_PANIC.with(|flag| flag.set(false));
  res
}

/// Asserts that `operation` panics without allocating or freeing any block before entering the
/// panic machinery.
fn assert_panics_without_allocating<T>(operation: impl FnOnce() -> T) {
  install_panic_hook();
  AT_PANIC.with(|slot| slot.set(Some([0, 0])));
  let _ = std::panic::catch_unwind(|| black_box(Inline::MAX).strict_add(&black_box(Inline::ONE)));
  AT_PANIC.with(|slot| slot.set(None));

  AT_PANIC.with(|slot| slot.set(Some([0, 0])));
  let before = [ALLOCATIONS.get(), FREES.get()];
  let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(operation));
  let at_panic = AT_PANIC
    .with(|slot| slot.replace(None))
    .expect("captured slot");
  assert!(result.is_err(), "expected operation to panic");
  let counts = [
    at_panic[0].wrapping_sub(before[0]),
    at_panic[1].wrapping_sub(before[1]),
  ];
  assert_eq!(counts, [0, 0], "allocated before panicking");
}

/// Asserts the allocation contract of the twenty-one mixed signed and unsigned arithmetic methods
/// on `$uint` and `$int`: one allocation on `Some` and on the overflowing, wrapping, saturating and
/// in-range strict forms, zero allocations on `None`, and zero allocations before a strict panic.
macro_rules! mixed_arithmetic_allocations {
  ($uint:ty, $int:ty, $pair:expr, $make_int:ident, $largest:expr, $smallest:expr) => {{
    let (a, b) = $pair;
    let most = $largest;
    let zero = black_box(<$uint as FixedInteger>::zero());
    let (sa, sb) = ($make_int(-1_000_000), $make_int(7));
    let least = $smallest;
    let greatest = black_box(<$int as FixedInteger>::max_value());

    assert!(allocates!(1, 0; a.checked_add_signed(&sb)).is_some());
    assert!(allocates!(1, 0; a.checked_add_signed(&sa)).is_some());
    assert!(allocates!(1, 0; a.checked_sub_signed(&sb)).is_some());
    assert!(allocates!(1, 0; a.checked_sub_signed(&sa)).is_some());
    assert!(allocates!(1, 0; a.checked_signed_diff(&b)).is_some());
    assert!(allocates!(1, 0; b.checked_signed_diff(&a)).is_some());
    assert!(allocates!(1, 0; sa.checked_add_unsigned(&a)).is_some());
    assert!(allocates!(1, 0; sb.checked_sub_unsigned(&a)).is_some());
    assert!(allocates!(1, 0; least.checked_add_unsigned(&most)).is_some());
    assert!(allocates!(1, 0; greatest.checked_sub_unsigned(&most)).is_some());

    assert!(allocates!(0, 0; most.checked_add_signed(&sb)).is_none());
    assert!(allocates!(0, 0; b.checked_add_signed(&sa)).is_none());
    assert!(allocates!(0, 0; most.checked_sub_signed(&sa)).is_none());
    assert!(allocates!(0, 0; zero.checked_sub_signed(&sb)).is_none());
    assert!(allocates!(0, 0; most.checked_signed_diff(&zero)).is_none());
    assert!(allocates!(0, 0; zero.checked_signed_diff(&most)).is_none());
    assert!(allocates!(0, 0; greatest.checked_add_unsigned(&b)).is_none());
    assert!(allocates!(0, 0; sa.checked_add_unsigned(&most)).is_none());
    assert!(allocates!(0, 0; least.checked_sub_unsigned(&b)).is_none());
    assert!(allocates!(0, 0; sb.checked_sub_unsigned(&most)).is_none());

    let (_, flag) = allocates!(1, 0; a.overflowing_add_signed(&sb));
    assert!(!flag);
    let (_, flag) = allocates!(1, 0; most.overflowing_add_signed(&sb));
    assert!(flag);
    let (_, flag) = allocates!(1, 0; b.overflowing_add_signed(&sa));
    assert!(flag);
    let (_, flag) = allocates!(1, 0; a.overflowing_sub_signed(&sb));
    assert!(!flag);
    let (_, flag) = allocates!(1, 0; most.overflowing_sub_signed(&sa));
    assert!(flag);
    let (_, flag) = allocates!(1, 0; zero.overflowing_sub_signed(&sb));
    assert!(flag);
    let (_, flag) = allocates!(1, 0; sa.overflowing_add_unsigned(&b));
    assert!(!flag);
    let (_, flag) = allocates!(1, 0; greatest.overflowing_add_unsigned(&b));
    assert!(flag);
    let (_, flag) = allocates!(1, 0; sa.overflowing_sub_unsigned(&b));
    assert!(!flag);
    let (_, flag) = allocates!(1, 0; least.overflowing_sub_unsigned(&b));
    assert!(flag);

    allocates!(1, 0; a.wrapping_add_signed(&sb));
    allocates!(1, 0; most.wrapping_add_signed(&sb));
    allocates!(1, 0; a.wrapping_sub_signed(&sb));
    allocates!(1, 0; zero.wrapping_sub_signed(&sb));
    allocates!(1, 0; sa.wrapping_add_unsigned(&b));
    allocates!(1, 0; greatest.wrapping_add_unsigned(&b));
    allocates!(1, 0; sa.wrapping_sub_unsigned(&b));
    allocates!(1, 0; least.wrapping_sub_unsigned(&b));

    allocates!(1, 0; a.saturating_add_signed(&sb));
    allocates!(1, 0; most.saturating_add_signed(&sb));
    allocates!(1, 0; b.saturating_add_signed(&sa));
    allocates!(1, 0; a.saturating_sub_signed(&sb));
    allocates!(1, 0; most.saturating_sub_signed(&sa));
    allocates!(1, 0; zero.saturating_sub_signed(&sb));
    allocates!(1, 0; sa.saturating_add_unsigned(&b));
    allocates!(1, 0; greatest.saturating_add_unsigned(&b));
    allocates!(1, 0; sa.saturating_sub_unsigned(&b));
    allocates!(1, 0; least.saturating_sub_unsigned(&b));

    allocates!(1, 0; a.strict_add_signed(&sb));
    allocates!(1, 0; a.strict_sub_signed(&sb));
    allocates!(1, 0; sa.strict_add_unsigned(&b));
    allocates!(1, 0; sa.strict_sub_unsigned(&b));

    assert_panics_without_allocating(|| most.strict_add_signed(&sb));
    assert_panics_without_allocating(|| b.strict_add_signed(&sa));
    assert_panics_without_allocating(|| most.strict_sub_signed(&sa));
    assert_panics_without_allocating(|| zero.strict_sub_signed(&sb));
    assert_panics_without_allocating(|| greatest.strict_add_unsigned(&b));
    assert_panics_without_allocating(|| least.strict_sub_unsigned(&b));
  }};
}

/// Asserts the allocation contract of `extract_u8` through `extract_i128` on heap storages over
/// `$pointer`: one allocation for the integer returned, and zero allocations before a panic when
/// `start_bit + Bits` exceeds the bits of the source (including at `u32::MAX`).
macro_rules! bit_field_allocations {
  ($pointer:ident) => {{
    type U0Heap = Uint<U0, $pointer<[u64; 1]>>;
    type I0Heap = Int<U0, $pointer<[u64; 1]>>;
    type U7Heap = Uint<U7, $pointer<[u64; 1]>>;
    type I7Heap = Int<U7, $pointer<[u64; 1]>>;
    type U100Heap = Uint<U100, $pointer<[u64; 2]>>;
    type I100Heap = Int<U100, $pointer<[u64; 2]>>;
    type U128Heap = Uint<U128, $pointer<[u64; 2]>>;
    type I128Heap = Int<U128, $pointer<[u64; 4]>>;

    allocates!(1, 0; U0Heap::extract_u8(black_box(0xff), black_box(8)));
    allocates!(1, 0; I0Heap::extract_i128(black_box(-1), black_box(128)));

    allocates!(1, 0; U7Heap::extract_u8(black_box(0xa5), black_box(1)));
    allocates!(1, 0; U7Heap::extract_u16(black_box(0x1234), black_box(9)));
    allocates!(1, 0; U7Heap::extract_u32(black_box(0xdead_beef), black_box(25)));
    allocates!(1, 0; U7Heap::extract_u64(black_box(u64::MAX), black_box(57)));
    allocates!(1, 0; U7Heap::extract_u128(black_box(u128::MAX), black_box(121)));
    allocates!(1, 0; U7Heap::extract_i8(black_box(-5), black_box(1)));
    allocates!(1, 0; U7Heap::extract_i16(black_box(-5), black_box(9)));
    allocates!(1, 0; U7Heap::extract_i32(black_box(-5), black_box(25)));
    allocates!(1, 0; U7Heap::extract_i64(black_box(-5), black_box(57)));
    allocates!(1, 0; U7Heap::extract_i128(black_box(-5), black_box(121)));

    allocates!(1, 0; I7Heap::extract_u8(black_box(0xff), black_box(1)));
    allocates!(1, 0; I7Heap::extract_u16(black_box(0xffff), black_box(9)));
    allocates!(1, 0; I7Heap::extract_u32(black_box(u32::MAX), black_box(25)));
    allocates!(1, 0; I7Heap::extract_u64(black_box(u64::MAX), black_box(57)));
    allocates!(1, 0; I7Heap::extract_u128(black_box(u128::MAX), black_box(121)));
    allocates!(1, 0; I7Heap::extract_i8(black_box(-1), black_box(1)));
    allocates!(1, 0; I7Heap::extract_i16(black_box(-1), black_box(9)));
    allocates!(1, 0; I7Heap::extract_i32(black_box(-1), black_box(25)));
    allocates!(1, 0; I7Heap::extract_i64(black_box(-1), black_box(57)));
    allocates!(1, 0; I7Heap::extract_i128(black_box(-1), black_box(121)));

    allocates!(1, 0; U100Heap::extract_u128(black_box(u128::MAX), black_box(28)));
    allocates!(1, 0; I100Heap::extract_i128(black_box(-1), black_box(28)));
    allocates!(1, 0; U128Heap::extract_u128(black_box(u128::MAX), black_box(0)));
    allocates!(1, 0; I128Heap::extract_i128(black_box(i128::MIN), black_box(0)));

    assert_panics_without_allocating(|| U0Heap::extract_u8(black_box(0), black_box(9)));
    assert_panics_without_allocating(|| I0Heap::extract_i8(black_box(0), black_box(u32::MAX)));
    assert_panics_without_allocating(|| U7Heap::extract_u8(black_box(0), black_box(2)));
    assert_panics_without_allocating(|| I7Heap::extract_i8(black_box(-1), black_box(2)));
    assert_panics_without_allocating(|| U7Heap::extract_u16(black_box(0), black_box(10)));
    assert_panics_without_allocating(|| I7Heap::extract_i16(black_box(-1), black_box(10)));
    assert_panics_without_allocating(|| U7Heap::extract_u32(black_box(0), black_box(26)));
    assert_panics_without_allocating(|| I7Heap::extract_i32(black_box(-1), black_box(26)));
    assert_panics_without_allocating(|| U7Heap::extract_u64(black_box(0), black_box(58)));
    assert_panics_without_allocating(|| I7Heap::extract_i64(black_box(-1), black_box(58)));
    assert_panics_without_allocating(|| U7Heap::extract_u128(black_box(0), black_box(122)));
    assert_panics_without_allocating(|| I7Heap::extract_i128(black_box(-1), black_box(122)));
    assert_panics_without_allocating(|| U7Heap::extract_u128(black_box(0), black_box(u32::MAX)));
    assert_panics_without_allocating(|| U128Heap::extract_u128(black_box(0), black_box(1)));
    assert_panics_without_allocating(|| I128Heap::extract_i128(black_box(0), black_box(u32::MAX)));
  }};
}

/// The address of the limbs of `value`: that of its allocation.
fn address<T: ArrayInteger>(value: &T) -> *const T::Array {
  std::ptr::from_ref(value.as_limbs())
}

// The width ends two bits into the third limb. Compare the entire result, including the
// spare fourth limb. An equal result must still be independent of the borrowed operands.
macro_rules! linear_results {
  ($pointer:ident) => {{
    type U = Uint<U130, $pointer<[u64; 4]>>;
    type I = Int<U130, $pointer<[u64; 4]>>;
    let max = allocates!(1, 0; U::max_value());
    let min = allocates!(1, 0; I::min_value());
    let one = allocates!(1, 0; U::one());
    let minus = allocates!(1, 0; min.signum());
    assert_eq!(max.to_limbs(), [u64::MAX, u64::MAX, 3, 0]);
    assert_eq!(min.to_limbs(), [0, 0, u64::MAX - 1, u64::MAX]);
    assert_eq!(minus.to_limbs(), [u64::MAX; 4]);
    let saturated = allocates!(1, 0; max.saturating_add(&one));
    assert_eq!(saturated, max);
    assert_ne!(address(&saturated), address(&max));
    let empty = allocates!(1, 0; U::zero());
    let (zero, carry) = allocates!(1, 0; max.carrying_add(&empty, true));
    assert!(carry && zero.is_zero());
    let (hi, overflow) = allocates!(1, 0; min.borrowing_sub(&minus, false));
    assert!(!overflow);
    assert_eq!(hi.to_limbs(), [1, 0, u64::MAX - 1, u64::MAX]);
    let negated = allocates!(1, 0; min.saturating_neg());
    assert_eq!(negated.to_limbs(), [u64::MAX, u64::MAX, 1, 0]);
    assert_eq!(allocates!(1, 0; min.abs_diff(&negated)), max);
    assert_eq!(allocates!(1, 0; min.midpoint(&negated)), I::zero());
    assert_eq!(allocates!(1, 0; min.unsigned_abs()).to_limbs(), [0, 0, 2, 0]);
    let sum = allocates!(1, 0; max.checked_add_signed(&min)).unwrap();
    assert_eq!(sum.to_limbs(), negated.to_limbs());
    assert_eq!(allocates!(1, 0; min.saturating_sub_unsigned(&one)), min);
    assert_eq!(allocates!(1, 0; zero.saturating_add_signed(&minus)), zero);
    assert!(allocates!(0, 0; min.checked_sub_unsigned(&one)).is_none());
    assert!(allocates!(0, 0; max.checked_signed_diff(&one)).is_none());
    assert!(allocates!(0, 0; min.checked_shr(130)).is_none());
    assert!(allocates!(0, 0; one.checked_shl(u32::MAX)).is_none());
    assert!(allocates!(0, 0; min.shl_exact(1)).is_none());
    assert!(allocates!(0, 0; minus.shr_exact(1)).is_none());
    assert_eq!(allocates!(1, 0; min.shr_exact(129)).unwrap(), minus);
    assert_eq!(allocates!(1, 0; minus.shl_exact(129)).unwrap(), min);
    assert_eq!(allocates!(1, 0; min.unbounded_shr(u32::MAX)), minus);
    assert_eq!(allocates!(1, 0; one.reverse_bits()).to_limbs(), [0, 0, 2, 0]);
    assert_eq!(allocates!(1, 0; min.rotate_left(1)).to_limbs(), [1, 0, 0, 0]);
    assert_eq!(allocates!(1, 0; min.isolate_lowest_one()), min);
    assert_eq!(allocates!(1, 0; &one ^ &max), allocates!(1, 0; !&one));
    assert_eq!(allocates!(1, 0; &one | &max), max);
    assert_eq!(allocates!(1, 0; &max & &one), one);
    let wrapped = Wrapping(max);
    let addend = Wrapping(one);
    assert_eq!(allocates!(1, 0; &wrapped + &addend).0, zero);
    let saturated = Saturating(min);
    assert_eq!(allocates!(1, 0; -&saturated).0, negated);
  }};
}

// One row for each byte, limb, float, cast, hex and ordered-bytes source built directly into
// heap storage, plus refused inputs and zero-bit widths.
macro_rules! source_results {
  ($pointer:ident, $zst_allocs:expr) => {{
    use karat::{
      FromFloatError, RoundingMode,
      aliases::{f16, f128},
      db::OrderedBytes,
      traits::{
        BoundedCastFrom, ByteArray, FixedHexText, FromByteArray, IntegerBytes, TruncateFrom,
      },
      typenum::U64,
    };

    type U = Uint<U130, $pointer<[u64; 4]>>;
    type I = Int<U130, $pointer<[u64; 4]>>;
    type NzU = NonZeroUint<U130, $pointer<[u64; 4]>>;
    type NzI = NonZeroInt<U130, $pointer<[u64; 4]>>;
    type U8Limb = Uint<U130, $pointer<[u8; 18]>>;
    type I8Limb = Int<U130, $pointer<[u8; 18]>>;
    type U256Heap = Uint<U256, $pointer<[u64; 4]>>;
    type I256Heap = Int<U256, $pointer<[u64; 4]>>;
    type U64Heap = Uint<U64, $pointer<[u64; 2]>>;
    type I64Heap = Int<U64, $pointer<[u64; 2]>>;
    type NzU64Heap = NonZeroUint<U64, $pointer<[u64; 2]>>;
    type NzI64Heap = NonZeroInt<U64, $pointer<[u64; 2]>>;
    type U0Empty = Uint<U0, $pointer<[u64; 0]>>;
    type I0Empty = Int<U0, $pointer<[u64; 0]>>;
    type U0Spare = Uint<U0, $pointer<[u64; 1]>>;
    type I0Spare = Int<U0, $pointer<[u64; 1]>>;
    type NzU0Empty = NonZeroUint<U0, $pointer<[u64; 0]>>;

    // Byte slice readers (LE and BE), in-range, overflowing, saturating and refused.
    let mut le_ok_u = [0x55u8; 17];
    le_ok_u[16] = 0x03;
    let mut le_bad_u = le_ok_u;
    le_bad_u[16] = 0x04;
    let mut be_ok_u = le_ok_u;
    be_ok_u.reverse();
    let mut be_bad_u = le_bad_u;
    be_bad_u.reverse();

    let mut le_ok_i = [0xaau8; 17];
    le_ok_i[16] = 0xfe;
    let mut le_bad_hi_i = [0x55u8; 17];
    le_bad_hi_i[16] = 0x02;
    let mut le_bad_lo_i = [0x00u8; 17];
    le_bad_lo_i[16] = 0xfc;
    let mut be_ok_i = le_ok_i;
    be_ok_i.reverse();
    let mut be_bad_hi_i = le_bad_hi_i;
    be_bad_hi_i.reverse();
    let mut be_bad_lo_i = le_bad_lo_i;
    be_bad_lo_i.reverse();

    assert!(allocates!(1, 0; U::checked_from_le_slice(&le_ok_u)).is_some());
    assert!(allocates!(0, 0; U::checked_from_le_slice(&le_bad_u)).is_none());
    assert!(allocates!(1, 0; U::checked_from_be_slice(&be_ok_u)).is_some());
    assert!(allocates!(0, 0; U::checked_from_be_slice(&be_bad_u)).is_none());
    assert_eq!(allocates!(1, 0; U::wrapping_from_le_slice(&le_bad_u)).to_limbs()[3], 0);
    assert_eq!(allocates!(1, 0; U::wrapping_from_be_slice(&be_bad_u)).to_limbs()[3], 0);
    assert!(!allocates!(1, 0; U::overflowing_from_le_slice(&le_ok_u)).1);
    assert!(allocates!(1, 0; U::overflowing_from_le_slice(&le_bad_u)).1);
    assert!(!allocates!(1, 0; U::overflowing_from_be_slice(&be_ok_u)).1);
    assert!(allocates!(1, 0; U::overflowing_from_be_slice(&be_bad_u)).1);
    assert_eq!(allocates!(1, 0; U::saturating_from_le_slice(&le_bad_u)), U::max_value());
    assert_eq!(allocates!(1, 0; U::saturating_from_be_slice(&be_bad_u)), U::max_value());
    assert_eq!(allocates!(1, 0; U::saturating_from_le_slice(&le_ok_u)).to_limbs()[3], 0);
    assert_eq!(allocates!(1, 0; U::strict_from_le_slice(&le_ok_u)).to_limbs()[3], 0);
    assert_eq!(allocates!(1, 0; U::strict_from_be_slice(&be_ok_u)).to_limbs()[3], 0);
    assert_panics_without_allocating(|| U::strict_from_le_slice(black_box(&le_bad_u)));
    assert_panics_without_allocating(|| U::strict_from_be_slice(black_box(&be_bad_u)));

    assert!(allocates!(1, 0; I::checked_from_le_slice(&le_ok_i)).is_some());
    assert!(allocates!(0, 0; I::checked_from_le_slice(&le_bad_hi_i)).is_none());
    assert!(allocates!(0, 0; I::checked_from_le_slice(&le_bad_lo_i)).is_none());
    assert!(allocates!(1, 0; I::checked_from_be_slice(&be_ok_i)).is_some());
    assert!(allocates!(0, 0; I::checked_from_be_slice(&be_bad_hi_i)).is_none());
    assert_eq!(allocates!(1, 0; I::wrapping_from_le_slice(&le_bad_lo_i)).to_limbs()[3], 0);
    assert_eq!(allocates!(1, 0; I::wrapping_from_be_slice(&be_bad_lo_i)).to_limbs()[3], 0);
    assert!(!allocates!(1, 0; I::overflowing_from_le_slice(&le_ok_i)).1);
    assert!(allocates!(1, 0; I::overflowing_from_le_slice(&le_bad_lo_i)).1);
    assert!(!allocates!(1, 0; I::overflowing_from_be_slice(&be_ok_i)).1);
    assert!(allocates!(1, 0; I::overflowing_from_be_slice(&be_bad_hi_i)).1);
    assert_eq!(allocates!(1, 0; I::saturating_from_le_slice(&le_bad_hi_i)), I::max_value());
    assert_eq!(allocates!(1, 0; I::saturating_from_le_slice(&le_bad_lo_i)), I::min_value());
    assert_eq!(allocates!(1, 0; I::saturating_from_be_slice(&be_bad_hi_i)), I::max_value());
    assert_eq!(allocates!(1, 0; I::saturating_from_be_slice(&be_bad_lo_i)), I::min_value());
    assert_eq!(allocates!(1, 0; I::strict_from_le_slice(&le_ok_i)).to_limbs()[3], u64::MAX);
    assert_eq!(allocates!(1, 0; I::strict_from_be_slice(&be_ok_i)).to_limbs()[3], u64::MAX);
    assert_panics_without_allocating(|| I::strict_from_le_slice(black_box(&le_bad_hi_i)));
    assert_panics_without_allocating(|| I::strict_from_be_slice(black_box(&be_bad_lo_i)));

    // Byte array readers (`ByteArray` and `FromByteArray`).
    assert!(allocates!(1, 0; U::checked_from_le_bytes(le_ok_u)).is_some());
    assert!(allocates!(0, 0; U::checked_from_le_bytes(le_bad_u)).is_none());
    assert!(allocates!(1, 0; U::checked_from_be_bytes(be_ok_u)).is_some());
    assert!(allocates!(0, 0; U::checked_from_be_bytes(be_bad_u)).is_none());
    assert!(allocates!(1, 0; I::checked_from_ne_bytes(if cfg!(target_endian = "big") { be_ok_i } else { le_ok_i })).is_some());
    assert!(allocates!(0, 0; I::checked_from_ne_bytes(if cfg!(target_endian = "big") { be_bad_hi_i } else { le_bad_hi_i })).is_none());
    let full_bytes = [0x3cu8; 32];
    let _ = allocates!(1, 0; U256Heap::from_le_bytes(full_bytes));
    let _ = allocates!(1, 0; U256Heap::from_be_bytes(full_bytes));
    let _ = allocates!(1, 0; I256Heap::from_ne_bytes(full_bytes));

    // Limb slice readers (`u64` and `u8` limbs).
    let ok_u_limbs = [1u64, 2, 3, 0];
    let bad_u_limbs = [1u64, 2, 4, 0];
    let ok_i_limbs = [1u64, 2, u64::MAX - 1, u64::MAX];
    let bad_hi_i_limbs = [0u64, 0, 2, 0];
    let bad_lo_i_limbs = [0u64, 0, u64::MAX - 3, u64::MAX];

    assert!(allocates!(1, 0; U::checked_from_limbs_slice(&ok_u_limbs)).is_some());
    assert!(allocates!(0, 0; U::checked_from_limbs_slice(&bad_u_limbs)).is_none());
    assert_eq!(allocates!(1, 0; U::wrapping_from_limbs_slice(&bad_u_limbs)).to_limbs(), [1, 2, 0, 0]);
    assert!(!allocates!(1, 0; U::overflowing_from_limbs_slice(&ok_u_limbs)).1);
    assert!(allocates!(1, 0; U::overflowing_from_limbs_slice(&bad_u_limbs)).1);
    assert_eq!(allocates!(1, 0; U::saturating_from_limbs_slice(&bad_u_limbs)), U::max_value());
    assert_eq!(allocates!(1, 0; U::strict_from_limbs_slice(&ok_u_limbs)).to_limbs(), ok_u_limbs);
    assert_panics_without_allocating(|| U::strict_from_limbs_slice(black_box(&bad_u_limbs)));

    assert!(allocates!(1, 0; I::checked_from_limbs_slice(&ok_i_limbs)).is_some());
    assert!(allocates!(0, 0; I::checked_from_limbs_slice(&bad_hi_i_limbs)).is_none());
    assert!(allocates!(0, 0; I::checked_from_limbs_slice(&bad_lo_i_limbs)).is_none());
    assert_eq!(allocates!(1, 0; I::wrapping_from_limbs_slice(&bad_lo_i_limbs)).to_limbs(), [0; 4]);
    assert!(!allocates!(1, 0; I::overflowing_from_limbs_slice(&ok_i_limbs)).1);
    assert!(allocates!(1, 0; I::overflowing_from_limbs_slice(&bad_hi_i_limbs)).1);
    assert_eq!(allocates!(1, 0; I::saturating_from_limbs_slice(&bad_hi_i_limbs)), I::max_value());
    assert_eq!(allocates!(1, 0; I::saturating_from_limbs_slice(&bad_lo_i_limbs)), I::min_value());
    assert_eq!(allocates!(1, 0; I::strict_from_limbs_slice(&ok_i_limbs)).to_limbs(), ok_i_limbs);
    assert_panics_without_allocating(|| I::strict_from_limbs_slice(black_box(&bad_lo_i_limbs)));

    assert!(allocates!(1, 0; U8Limb::checked_from_limbs_slice(&le_ok_u)).is_some());
    assert!(allocates!(0, 0; U8Limb::checked_from_limbs_slice(&le_bad_u)).is_none());
    assert_eq!(allocates!(1, 0; I8Limb::saturating_from_limbs_slice(&le_bad_lo_i)), I8Limb::min_value());

    // Float readers (`f64`, `f32`, `f16`, `f128`).
    assert!(allocates!(1, 0; U::checked_from_f64(123.75)).is_some());
    assert!(allocates!(0, 0; U::checked_from_f64(-1.0)).is_none());
    assert!(allocates!(0, 0; U::checked_from_f64(f64::NAN)).is_none());
    assert!(allocates!(0, 0; U::checked_from_f64(2.0f64.powi(130))).is_none());
    assert!(allocates!(1, 0; I::checked_from_f64(-123.75)).is_some());
    assert!(allocates!(0, 0; I::checked_from_f64(2.0f64.powi(129))).is_none());
    assert!(allocates!(1, 0; U::checked_from_f32(42.5)).is_some());
    assert!(allocates!(0, 0; U::checked_from_f32(f32::INFINITY)).is_none());
    assert!(allocates!(1, 0; I::checked_from_f32(-42.5)).is_some());
    assert!(allocates!(0, 0; I::checked_from_f32(f32::NEG_INFINITY)).is_none());

    assert_eq!(allocates!(1, 0; U::saturating_from_f64(f64::INFINITY)), U::max_value());
    assert_eq!(allocates!(1, 0; U::saturating_from_f64(f64::NEG_INFINITY)), U::zero());
    assert_eq!(allocates!(1, 0; U::saturating_from_f64(f64::NAN)), U::zero());
    assert_eq!(allocates!(1, 0; I::saturating_from_f64(f64::INFINITY)), I::max_value());
    assert_eq!(allocates!(1, 0; I::saturating_from_f64(f64::NEG_INFINITY)), I::min_value());
    assert_eq!(allocates!(1, 0; I::saturating_from_f32(f32::NEG_INFINITY)), I::min_value());
    assert_eq!(allocates!(1, 0; U::saturating_from_f32(f32::INFINITY)), U::max_value());

    let _ = allocates!(1, 0; U::strict_from_f64(42.0));
    let _ = allocates!(1, 0; I::strict_from_f32(-42.0));
    assert_panics_without_allocating(|| U::strict_from_f64(black_box(-1.0)));
    assert_panics_without_allocating(|| I::strict_from_f32(black_box(f32::NAN)));

    assert!(allocates!(1, 0; U::round_from_f64(2.5, RoundingMode::HalfEven)).is_ok());
    assert_eq!(
      allocates!(0, 0; U::round_from_f64(-0.5, RoundingMode::Up)),
      Err(FromFloatError::NegOverflow)
    );
    assert!(allocates!(1, 0; I::round_from_f32(-2.5, RoundingMode::Floor)).is_ok());
    assert_eq!(
      allocates!(0, 0; I::round_from_f32(f32::NAN, RoundingMode::Down)),
      Err(FromFloatError::Nan)
    );

    assert!(allocates!(1, 0; U::exact_from_f64(-0.0)).is_ok());
    assert_eq!(allocates!(0, 0; U::exact_from_f64(0.5)), Err(FromFloatError::Inexact));
    assert_eq!(allocates!(0, 0; U::exact_from_f64(-0.5)), Err(FromFloatError::NegOverflow));
    assert!(allocates!(1, 0; I::exact_from_f64(-2.0f64.powi(129))).is_ok());
    assert_eq!(
      allocates!(0, 0; I::exact_from_f64(2.0f64.powi(129))),
      Err(FromFloatError::PosOverflow)
    );
    assert!(allocates!(1, 0; I::exact_from_f32(-16.0)).is_ok());
    assert_eq!(allocates!(0, 0; I::exact_from_f32(-0.5)), Err(FromFloatError::Inexact));

    assert!(allocates!(1, 0; U::checked_from_float(f16::ONE)).is_some());
    assert!(allocates!(0, 0; U::checked_from_float(f16::NAN)).is_none());
    assert_eq!(allocates!(1, 0; I::saturating_from_float(f128::NEG_INFINITY)), I::min_value());
    assert!(allocates!(1, 0; I::round_from_float(f128::from_f64(-3.5), RoundingMode::HalfUp)).is_ok());
    assert!(allocates!(0, 0; U::exact_from_float(f128::from_f64(0.5))).is_err());
    assert_panics_without_allocating(|| I::strict_from_float(black_box(f16::INFINITY)));

    // Casts (checked, wrapping, saturating, strict, widen, truncate, NonZero targets, From).
    let wide_u = allocates!(1, 0; U256Heap::max_value());
    let wide_i = allocates!(1, 0; I256Heap::min_value());
    let small_u = allocates!(1, 0; U64Heap::from(99u64));
    let small_i = allocates!(1, 0; I64Heap::from(-99i64));
    let nz_small_u = allocates!(1, 0; NzU64Heap::checked_cast_from(77u64)).unwrap();
    let nz_small_i = allocates!(1, 0; NzI64Heap::checked_cast_from(-77i64)).unwrap();

    assert!(allocates!(0, 0; U::checked_cast_from(&wide_u)).is_none());
    assert!(allocates!(1, 0; U::checked_cast_from(&small_u)).is_some());
    assert!(allocates!(0, 0; I::checked_cast_from(&wide_i)).is_none());
    assert!(allocates!(1, 0; I::checked_cast_from(&small_i)).is_some());
    assert_eq!(allocates!(1, 0; U::wrapping_cast_from(&wide_u)), U::max_value());
    assert_eq!(allocates!(1, 0; I::wrapping_cast_from(&wide_i)), I::zero());
    assert_eq!(allocates!(1, 0; U::saturating_cast_from(&wide_u)), U::max_value());
    assert_eq!(allocates!(1, 0; U::saturating_cast_from(&wide_i)), U::zero());
    assert_eq!(allocates!(1, 0; I::saturating_cast_from(&wide_u)), I::max_value());
    assert_eq!(allocates!(1, 0; I::saturating_cast_from(&wide_i)), I::min_value());
    assert_eq!(allocates!(1, 0; U::strict_cast_from(&small_u)).to_limbs()[0], 99);
    assert_panics_without_allocating(|| U::strict_cast_from(black_box(&wide_u)));
    assert_panics_without_allocating(|| I::strict_cast_from(black_box(&wide_i)));

    assert_eq!(allocates!(1, 0; U::widen_from(&small_u)).to_limbs(), [99, 0, 0, 0]);
    assert_eq!(
      allocates!(1, 0; I::widen_from(&small_i)).to_limbs(),
      [(-99i64) as u64, u64::MAX, u64::MAX, u64::MAX]
    );
    assert_eq!(allocates!(1, 0; NzU::widen_from(&nz_small_u)).as_integer().to_limbs()[0], 77);
    assert_eq!(allocates!(1, 0; NzI::widen_from(&nz_small_i)).as_integer().to_limbs()[3], u64::MAX);

    assert_eq!(allocates!(1, 0; U64Heap::truncate_from(&wide_u)), U64Heap::max_value());
    assert!(allocates!(0, 0; U64Heap::checked_truncate_from(&wide_u)).is_none());
    assert_eq!(allocates!(1, 0; U64Heap::saturating_truncate_from(&wide_u)), U64Heap::max_value());
    assert_eq!(allocates!(1, 0; I64Heap::saturating_truncate_from(&wide_i)), I64Heap::min_value());

    // Non-zero cast targets: zero and out-of-range refuse before allocating.
    assert!(allocates!(0, 0; NzU::checked_cast_from(0u64)).is_none());
    assert!(allocates!(0, 0; NzI::checked_cast_from(0i64)).is_none());
    assert!(allocates!(0, 0; NzU::checked_cast_from(&wide_u)).is_none());
    assert!(allocates!(0, 0; NzI::checked_cast_from(&wide_i)).is_none());
    assert!(allocates!(1, 0; NzU::checked_cast_from(&small_u)).is_some());
    assert!(allocates!(1, 0; NzI::checked_cast_from(&small_i)).is_some());
    assert_panics_without_allocating(|| NzU::strict_cast_from(black_box(0u64)));
    assert_panics_without_allocating(|| NzI::strict_cast_from(black_box(0i64)));

    let _ = allocates!(1, 0; U::from(true));
    let _ = allocates!(1, 0; I::from(true));

    // Zero-bit widths: empty storage vs spare limb.
    assert!(allocates!($zst_allocs, 0; U0Empty::checked_from_le_slice(&[])).is_some());
    assert!(allocates!($zst_allocs, 0; I0Empty::checked_from_be_slice(&[0])).is_some());
    assert!(allocates!($zst_allocs, 0; U0Empty::checked_from_limbs_slice(&[])).is_some());
    assert!(allocates!($zst_allocs, 0; I0Empty::exact_from_f64(-0.0)).is_ok());
    assert!(allocates!($zst_allocs, 0; U0Empty::checked_cast_from(0u64)).is_some());
    assert!(allocates!(0, 0; U0Empty::checked_from_le_slice(&[1])).is_none());
    assert!(allocates!(0, 0; I0Empty::checked_from_be_slice(&[0xff])).is_none());
    assert!(allocates!(0, 0; U0Empty::checked_from_limbs_slice(&[1])).is_none());
    assert!(allocates!(0, 0; I0Empty::exact_from_f64(1.0)).is_err());
    assert!(allocates!(0, 0; U0Empty::checked_cast_from(1u64)).is_none());
    assert!(allocates!(0, 0; NzU0Empty::checked_cast_from(0u64)).is_none());

    assert_eq!(allocates!(1, 0; U0Spare::checked_from_le_slice(&[])).unwrap().to_limbs(), [0]);
    assert_eq!(allocates!(1, 0; I0Spare::saturating_from_be_slice(&[0xff])).to_limbs(), [0]);
    assert!(allocates!(0, 0; U0Spare::checked_from_le_slice(&[1])).is_none());
    assert!(allocates!(0, 0; I0Spare::checked_from_limbs_slice(&[1])).is_none());
    assert!(allocates!(0, 0; U0Spare::round_from_f64(1.0, RoundingMode::Down)).is_err());
    assert!(allocates!(0, 0; I0Spare::checked_cast_from(-1i64)).is_none());

    // Direct callers: FixedHexText and OrderedBytes on integers and non-zero integers.
    let hex_nz = b"0x03ffffffffffffffffffffffffffffffff";
    let hex_zero = b"0x0000000000000000000000000000000000";
    let hex_bad = b"0x0400000000000000000000000000000000";
    assert!(allocates!(1, 0; U::from_fixed_hex(hex_nz)).is_ok());
    assert!(allocates!(0, 0; U::from_fixed_hex(hex_bad)).is_err());
    assert!(allocates!(1, 0; I::from_fixed_hex(hex_nz)).is_ok());
    assert!(allocates!(1, 0; NzU::from_fixed_hex(hex_nz)).is_ok());
    assert!(allocates!(0, 0; NzU::from_fixed_hex(hex_zero)).is_err());
    assert!(allocates!(1, 0; NzI::from_fixed_hex(hex_nz)).is_ok());
    assert!(allocates!(0, 0; NzI::from_fixed_hex(hex_zero)).is_err());

    let mut ord_u = [0u8; OrderedBytes::<U>::BYTES];
    ord_u[16] = 1;
    let mut ord_u_bad = [0u8; OrderedBytes::<U>::BYTES];
    ord_u_bad[0] = 0x04;
    let ord_u_zero = [0u8; OrderedBytes::<U>::BYTES];
    assert!(allocates!(1, 0; OrderedBytes::<U>::try_from_slice(&ord_u)).is_ok());
    assert!(allocates!(0, 0; OrderedBytes::<U>::try_from_slice(&ord_u_bad)).is_err());
    assert!(allocates!(1, 0; OrderedBytes::<NzU>::try_from_slice(&ord_u)).is_ok());
    assert!(allocates!(0, 0; OrderedBytes::<NzU>::try_from_slice(&ord_u_zero)).is_err());
    assert!(allocates!(0, 0; OrderedBytes::<NzU>::try_from_slice(&ord_u_bad)).is_err());

    let mut ord_i_zero = [0u8; OrderedBytes::<I>::BYTES];
    ord_i_zero[0] = 0x80;
    let mut ord_i_pos = ord_i_zero;
    ord_i_pos[16] = 1;
    let ord_i_bad = [0u8; OrderedBytes::<I>::BYTES];
    assert!(allocates!(1, 0; OrderedBytes::<I>::try_from_slice(&ord_i_pos)).is_ok());
    assert!(allocates!(0, 0; OrderedBytes::<I>::try_from_slice(&ord_i_bad)).is_err());
    assert!(allocates!(1, 0; OrderedBytes::<NzI>::try_from_slice(&ord_i_pos)).is_ok());
    assert!(allocates!(0, 0; OrderedBytes::<NzI>::try_from_slice(&ord_i_zero)).is_err());
    assert!(allocates!(0, 0; OrderedBytes::<NzI>::try_from_slice(&ord_i_bad)).is_err());
  }};
}

/// The digits of `2^256` in the radix 256, most significant first: one more than the largest value
/// of 256 bits.
const OVER_BE: [u8; 33] = {
  let mut digits = [0; 33];
  digits[0] = 1;
  digits
};

/// The same digits, least significant first.
const OVER_LE: [u8; 33] = {
  let mut digits = [0; 33];
  digits[32] = 1;
  digits
};

/// The digits of `2^256` in the base `2^32`, most significant first.
const OVER_WORDS_BE: [u64; 9] = [1, 0, 0, 0, 0, 0, 0, 0, 0];

/// The same digits, least significant first.
const OVER_WORDS_LE: [u64; 9] = [0, 0, 0, 0, 0, 0, 0, 0, 1];

/// Asserts what the unsigned integer `$uint`, of 256 bits, allocates when it reads digits and when
/// it writes them through its iterator. A constructor allocates `$built` times for the integer
/// that it returns, once in a heap storage and never inline, and not at all for `None`, whether a
/// digit is not below the base or the value is `2^256`: a reader that built a value and dropped it
/// would return the same `None`, and only the count tells the two apart. The iterator of the
/// digits owns one copy in the storage's allocation tier.
macro_rules! reads_digits {
  ($uint:ty, $built:literal) => {{
    let radix_be = <$uint as UnsignedDigits>::checked_from_radix_be;
    let radix_le = <$uint as UnsignedDigits>::checked_from_radix_le;

    assert!(allocates!(0, 0; radix_be(&[1, 10], 10)).is_none());
    assert!(allocates!(0, 0; radix_le(&[10, 1], 10)).is_none());
    assert!(allocates!(0, 0; <$uint>::checked_from_base_be([1, 10], 10)).is_none());
    assert!(allocates!(0, 0; <$uint>::checked_from_base_le([10, 1], 10)).is_none());

    assert!(allocates!(0, 0; radix_be(&OVER_BE, 256)).is_none());
    assert!(allocates!(0, 0; radix_le(&OVER_LE, 256)).is_none());
    assert!(allocates!(0, 0; <$uint>::checked_from_base_be(OVER_WORDS_BE, 1 << 32)).is_none());
    assert!(allocates!(0, 0; <$uint>::checked_from_base_le(OVER_WORDS_LE, 1 << 32)).is_none());

    // In the base 256 a reader adds the last digits after its loop, and builds nothing there for
    // `None` either.
    let (over_be, over_le) = (OVER_BE.map(u64::from), OVER_LE.map(u64::from));
    assert!(allocates!(0, 0; <$uint>::checked_from_base_be(over_be, 256)).is_none());
    assert!(allocates!(0, 0; <$uint>::checked_from_base_le(over_le, 256)).is_none());

    assert!(allocates!($built, 0; radix_be(&[1, 2, 7], 10)).is_some());
    assert!(allocates!($built, 0; radix_le(&[7, 2, 1], 10)).is_some());
    assert!(allocates!($built, 0; <$uint>::checked_from_base_be([1, 2, 7], 10)).is_some());
    assert!(allocates!($built, 0; <$uint>::checked_from_base_le([7, 2, 1], 10)).is_some());

    let largest = black_box(<$uint as FixedInteger>::max_value());
    let mut digits = allocates!($built, 0; largest.to_base_le(10));
    assert_eq!(allocates!(0, 0; digits.next()), Some(5));
    // Digit 21 of 2^256 - 1 is in the second 19-digit group.
    assert_eq!(allocates!(0, 0; digits.nth(20)), Some(9));
    allocates!(0, $built; drop(digits));
    assert_eq!(allocates!($built, $built; largest.to_base_le(10).count()), 78);
    let zero = black_box(<$uint as FixedInteger>::zero());
    assert_eq!(allocates!(0, 0; zero.to_base_le(10).count()), 0);
  }};
}

/// Asserts that each form of the integers `$uint` and `$int`, of 256 bits, and of their non-zero
/// integers `$nonzero` and `$nonzero_int`, that returns a `Vec` or a `String` allocates what it
/// returns once, plus any work block for a nonbinary radix, and that the digits of a
/// base, most significant first, are collected in one `Vec`, which their iterator frees. Each
/// capacity is a bound of what is written, which the largest value meets exactly in the bases and
/// the radixes 2 and 256, and the smallest signed one in the radix 2 with its sign: a writer that
/// reserved one less would reallocate, which the allocator counts. What is empty is not allocated:
/// the digits of zero in a base, and its trimmed bytes.
#[cfg(any(feature = "std", feature = "alloc"))]
macro_rules! writes_vectors_and_text {
  ($uint:ty, $int:ty, $nonzero:ty, $nonzero_int:ty, $work:expr) => {{
    let work = $work;
    let most = black_box(<$uint as FixedInteger>::max_value());
    let zero = black_box(<$uint as FixedInteger>::min_value());
    let least = black_box(<$int as FixedInteger>::min_value());
    let greatest = black_box(<$int as FixedInteger>::max_value());
    let minus_one = black_box(<$int>::from(-1i64));
    let nothing = black_box(<$int>::from(0i64));
    let nonzero = black_box(<$nonzero as NonZeroLimits>::max_value());
    let negative = black_box(<$nonzero_int as NonZeroLimits>::min_value());

    // The digits of a base, most significant first, which fill the capacity in the bases 2 and
    // 256. The iterator is observed before it is counted, so that the `Vec` that it holds is one
    // that the harness sees, and counting the digits frees it.
    let digits = allocates!(1, 0; most.to_base_be(2));
    assert_eq!(allocates!(0, 1; digits.count()), 256);
    let digits = allocates!(1, 0; most.to_base_be(10));
    assert_eq!(allocates!(0, 1; digits.count()), 78);
    let digits = allocates!(1, 0; most.to_base_be(1000));
    assert_eq!(allocates!(0, 1; digits.count()), 26);
    let digits = allocates!(1, 0; most.to_base_be(256));
    assert_eq!(allocates!(0, 1; digits.count()), 32);
    let digits = allocates!(0, 0; zero.to_base_be(10));
    assert_eq!(allocates!(0, 0; digits.count()), 0);

    // The digits of a radix, which fill the capacity in the radixes 2 and 256.
    assert_eq!(allocates!(1, 0; most.to_radix_le(2)).len(), 256);
    assert_eq!(allocates!(1, 0; most.to_radix_be(2)).len(), 256);
    assert_eq!(allocates!(1 + work, work; most.to_radix_le(3)).len(), 162);
    assert_eq!(allocates!(1 + work, work; most.to_radix_be(3)).len(), 162);
    assert_eq!(allocates!(1 + work, work; most.to_radix_le(10)).len(), 78);
    assert_eq!(allocates!(1 + work, work; most.to_radix_be(10)).len(), 78);
    assert_eq!(allocates!(1, 0; most.to_radix_le(256)).len(), 32);
    assert_eq!(allocates!(1, 0; most.to_radix_be(256)).len(), 32);
    assert_eq!(allocates!(1, 0; zero.to_radix_le(2)), [0]);
    assert_eq!(allocates!(1, 0; zero.to_radix_be(2)), [0]);
    assert_eq!(allocates!(1, 0; zero.to_radix_le(3)), [0]);
    assert_eq!(allocates!(1, 0; zero.to_radix_be(3)), [0]);
    assert_eq!(allocates!(1, 0; zero.to_radix_le(10)), [0]);
    assert_eq!(allocates!(1, 0; zero.to_radix_be(10)), [0]);
    assert_eq!(allocates!(1, 0; zero.to_radix_le(256)), [0]);
    assert_eq!(allocates!(1, 0; zero.to_radix_be(256)), [0]);

    // The text, which fills the capacity in the radix 2, with the sign of a negative value.
    assert_eq!(allocates!(1, 0; most.to_str_radix(2)).len(), 256);
    assert_eq!(allocates!(1 + work, work; most.to_str_radix(36)).len(), 50);
    assert_eq!(allocates!(1, 0; zero.to_str_radix(2)), "0");
    assert_eq!(allocates!(1, 0; zero.to_str_radix(36)), "0");
    assert_eq!(allocates!(1, 0; least.to_str_radix(2)).len(), 257);
    assert_eq!(allocates!(1 + work, work; least.to_str_radix(36)).len(), 51);
    assert_eq!(allocates!(1, 0; minus_one.to_str_radix(2)), "-1");
    assert_eq!(allocates!(1, 0; minus_one.to_str_radix(36)), "-1");
    assert_eq!(allocates!(1, 0; greatest.to_str_radix(2)).len(), 255);
    assert_eq!(allocates!(1, 0; nothing.to_str_radix(2)), "0");
    assert_eq!(allocates!(1, 0; nonzero.to_str_radix(2)).len(), 256);
    // Nonzero forwards the same storage policy as its integer. At limit
    // zero a spilling call keeps the radix-36 quotient in one work block.
    assert_eq!(allocates!(1 + work, work; nonzero.to_str_radix(36)).len(), 50);
    assert_eq!(allocates!(1, 0; negative.to_str_radix(2)).len(), 257);
    assert_eq!(allocates!(1 + work, work; negative.to_str_radix(36)).len(), 51);

    // The bytes: the 32 of the width, and the shortest ones, of which zero has none.
    assert_eq!(allocates!(1, 0; most.to_le_bytes_vec()).len(), 32);
    assert_eq!(allocates!(1, 0; most.to_be_bytes_vec()).len(), 32);
    assert_eq!(allocates!(1, 0; most.to_le_bytes_trimmed_vec()).len(), 32);
    assert_eq!(allocates!(1, 0; most.to_be_bytes_trimmed_vec()).len(), 32);
    assert_eq!(allocates!(1, 0; zero.to_le_bytes_vec()).len(), 32);
    assert_eq!(allocates!(1, 0; zero.to_be_bytes_vec()).len(), 32);
    assert!(allocates!(0, 0; zero.to_le_bytes_trimmed_vec()).is_empty());
    assert!(allocates!(0, 0; zero.to_be_bytes_trimmed_vec()).is_empty());
    assert_eq!(allocates!(1, 0; minus_one.to_le_bytes_vec()).len(), 32);
    assert_eq!(allocates!(1, 0; minus_one.to_be_bytes_vec()).len(), 32);
    assert_eq!(allocates!(1, 0; minus_one.to_le_bytes_trimmed_vec()), [0xff]);
    assert_eq!(allocates!(1, 0; minus_one.to_be_bytes_trimmed_vec()), [0xff]);
    assert_eq!(allocates!(1, 0; least.to_le_bytes_vec()).len(), 32);
    assert_eq!(allocates!(1, 0; least.to_be_bytes_vec()).len(), 32);
    assert_eq!(allocates!(1, 0; least.to_le_bytes_trimmed_vec()).len(), 32);
    assert_eq!(allocates!(1, 0; least.to_be_bytes_trimmed_vec()).len(), 32);
    assert_eq!(allocates!(1, 0; greatest.to_le_bytes_vec()).len(), 32);
    assert_eq!(allocates!(1, 0; greatest.to_be_bytes_vec()).len(), 32);
    assert_eq!(allocates!(1, 0; greatest.to_le_bytes_trimmed_vec()).len(), 32);
    assert_eq!(allocates!(1, 0; greatest.to_be_bytes_trimmed_vec()).len(), 32);
    assert_eq!(allocates!(1, 0; nothing.to_le_bytes_vec()).len(), 32);
    assert_eq!(allocates!(1, 0; nothing.to_be_bytes_vec()).len(), 32);
    assert!(allocates!(0, 0; nothing.to_le_bytes_trimmed_vec()).is_empty());
    assert!(allocates!(0, 0; nothing.to_be_bytes_trimmed_vec()).is_empty());
  }};
}

/// The inline twin reads digits, and writes them through its iterator, without allocating.
#[test]
fn the_inline_twin_reads_digits_without_allocating() {
  reads_digits!(Inline, 0);
}

/// Only `small-stack` permits a work allocation on the inline twin.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn the_inline_twin_allocates_what_a_writer_returns() {
  writes_vectors_and_text!(
    Inline,
    Int<U256, [u64; 4]>,
    NonZeroUint<U256, [u64; 4]>,
    NonZeroInt<U256, [u64; 4]>,
    WORK * usize::from(cfg!(feature = "small-stack"))
  );
}

/// The checks of the storage that holds its value in place, `Box<[u64; 4]>` at 256 bits.
#[cfg(any(feature = "std", feature = "alloc"))]
mod boxed {
  use karat::traits::IntegerBytes;

  use super::*;

  /// An unsigned integer of 256 bits in a box of four limbs.
  type Boxed = Uint<U256, Box<[u64; 4]>>;

  /// The signed integer of the same width and storage.
  type BoxedInt = Int<U256, Box<[u64; 4]>>;

  /// The non-zero integer over `Boxed`.
  type BoxedNonZero = NonZeroUint<U256, Box<[u64; 4]>>;

  /// The non-zero integer over `BoxedInt`.
  type BoxedNonZeroInt = NonZeroInt<U256, Box<[u64; 4]>>;

  #[test]
  fn linear_rows_fill_the_returned_box() {
    linear_results!(Box);
    let mut a = boxed_int(7);
    let before = address(&a);
    allocates!(0, 0; a.set_bit(255, true));
    assert_eq!(before, address(&a));
    assert!(a.is_negative());
    assert_panics_without_allocating(|| a.set_bit(256, false));
    assert_eq!(before, address(&a));
    let swapped = allocates!(1, 0; a.swap_bytes());
    assert_eq!(swapped.to_limbs(), [128, 0, 0, 7 << 56]);
  }

  #[test]
  fn source_rows_fill_the_returned_box() {
    use karat::{
      RoundingMode,
      traits::BoundedCastFrom,
      typenum::{Diff, U8, U2048, U4096},
    };

    source_results!(Box, 0);

    // Physical array staging boundaries: 255, 256, 257 and 511, 512, 513 bytes.
    macro_rules! check_boundary {
      ($bits:ty, $n:literal) => {{
        type U = Uint<$bits, Box<[u8; $n]>>;
        type I = Int<$bits, Box<[u8; $n]>>;
        let ok = [0x55u8; $n];
        let mut over = [0x55u8; $n + 2];
        over[$n + 1] = 0x7f;
        assert!(allocates!(1, 0; U::checked_from_le_slice(&ok[..U::BYTES])).is_some());
        assert!(allocates!(0, 0; U::checked_from_le_slice(&over)).is_none());
        assert_eq!(allocates!(1, 0; U::saturating_from_le_slice(&over)), U::max_value());
        assert!(allocates!(1, 0; I::checked_from_limbs_slice(&ok[..I::BYTES])).is_some());
        assert!(allocates!(0, 0; I::checked_from_limbs_slice(&over)).is_none());
        assert_eq!(allocates!(1, 0; I::saturating_from_limbs_slice(&over)), I::max_value());
        assert!(allocates!(1, 0; U::round_from_f64(2.0f64.powi(500), RoundingMode::Down)).is_ok());
        assert!(allocates!(0, 0; U::round_from_f64(-1.0, RoundingMode::Down)).is_err());
        assert!(allocates!(1, 0; I::checked_cast_from(-7i64)).is_some());
        assert_eq!(allocates!(1, 0; U::saturating_cast_from(-7i64)), U::zero());
      }};
    }

    check_boundary!(Diff<U2048, U8>, 255);
    check_boundary!(U2048, 256);
    check_boundary!(U2048, 257);
    check_boundary!(Diff<U4096, U8>, 511);
    check_boundary!(U4096, 512);
    check_boundary!(U4096, 513);
  }

  /// The boxed unsigned integer of `value`, observed.
  fn boxed(value: u64) -> Boxed {
    black_box(Boxed::from(value))
  }

  /// The boxed signed integer of `value`, observed.
  fn boxed_int(value: i64) -> BoxedInt {
    black_box(BoxedInt::from(value))
  }

  /// Two boxed integers, a larger and a smaller one.
  fn pair() -> (Boxed, Boxed) {
    (boxed(1_000_000), boxed(7))
  }

  /// A boxed non-zero integer.
  fn divisor() -> BoxedNonZero {
    black_box(BoxedNonZero::new(boxed(3)).expect("not zero"))
  }

  /// The largest boxed unsigned integer, observed.
  fn largest() -> Boxed {
    black_box(<Boxed as FixedInteger>::max_value())
  }

  /// The smallest boxed signed integer, observed.
  fn smallest() -> BoxedInt {
    black_box(<BoxedInt as FixedInteger>::min_value())
  }

  /// An operation on references that returns an integer allocates that integer, and nothing else.
  #[test]
  fn operations_on_references_allocate_their_result() {
    let (a, b) = pair();
    allocates!(1, 0; &a + &b);
    allocates!(1, 0; &a - &b);
    allocates!(1, 0; &a * &b);
    allocates!(1, 0; &a / &b);
    allocates!(1, 0; &a % &b);
    allocates!(1, 0; &a & &b);
    allocates!(1, 0; &a | &b);
    allocates!(1, 0; &a ^ &b);
    allocates!(1, 0; !&a);
    allocates!(1, 0; &a << 7u32);
    allocates!(1, 0; &a >> 7u32);
    allocates!(1, 0; a.isqrt());
    allocates!(1, 0; a.gcd(&b));
    allocates!(1, 0; a.lcm(&b));
    allocates!(3, 0; a.extended_gcd(&b));
    let most = largest();
    allocates!(1, 0; a.mul_redc(&b, &most, 1));
    allocates!(1 + WORK, WORK; a.square_redc(&most, 1));
    let wide_a = black_box(Boxed::from_limbs([5, 0, 0, 1]));
    let wide_b = black_box(Boxed::from_limbs([3, 1, 0, 0]));
    let mod_odd = black_box(Boxed::from_limbs([3, 0, 12, 0]));
    allocates!(1, 0; a.reduce_mod(&b));
    allocates!(1, 0; wide_a.reduce_mod(&b));
    allocates!(1, 0; wide_b.reduce_mod(&wide_a));
    allocates!(1 + WORK, WORK; wide_a.reduce_mod(&wide_b));
    allocates!(1, 0; a.add_mod(&b, &most));
    allocates!(1, 0; a.sub_mod(&b, &most));
    allocates!(1, 0; b.sub_mod(&a, &most));
    allocates!(1, 0; a.neg_mod(&most));
    allocates!(1 + WORK, WORK; wide_a.add_mod(&b, &wide_b));
    allocates!(1 + WORK, WORK; b.add_mod(&wide_a, &wide_b));
    allocates!(1 + WORK, WORK; wide_a.sub_mod(&b, &wide_b));
    allocates!(1 + WORK, WORK; b.sub_mod(&wide_a, &wide_b));
    allocates!(1 + WORK, WORK; wide_a.neg_mod(&wide_b));
    allocates!(1, 0; wide_a.mul_mod(&wide_b, &b));
    allocates!(1 + WORK, WORK; wide_a.mul_mod(&wide_b, &mod_odd));
    allocates!(1 + WORK, WORK; wide_a.pow_mod(&b, &mod_odd));
    allocates!(1 + WORK, WORK; a.wrapping_pow(3));
    allocates!(1, 0; a.checked_add(&b));
    allocates!(1, 0; a.wrapping_mul(&b));
    let divisor = divisor();
    allocates!(1, 0; &a / &divisor);
    allocates!(1, 0; &a % &divisor);
    let negative = boxed_int(-1_000_000);
    allocates!(1, 0; -&negative);
    let sb = boxed_int(7);
    let sexp_neg = boxed_int(-5);
    let least = smallest();
    let swide_a = black_box(-BoxedInt::from_limbs([5, 0, 0, 1]));
    let swide_b = black_box(-BoxedInt::from_limbs([3, 1, 0, 0]));
    let scoprime = black_box(-BoxedInt::from_limbs([5, 0, 2, 0]));
    let smod_odd = black_box(-BoxedInt::from_limbs([3, 0, 12, 0]));
    allocates!(1, 0; negative.reduce_mod(&sb));
    allocates!(1, 0; swide_a.reduce_mod(&sb));
    allocates!(1, 0; swide_b.reduce_mod(&swide_a));
    allocates!(1 + WORK, WORK; swide_a.reduce_mod(&swide_b));
    allocates!(1 + WORK, WORK; least.reduce_mod(&swide_b));
    allocates!(1, 0; negative.add_mod(&sb, &least));
    allocates!(1, 0; negative.sub_mod(&sb, &least));
    allocates!(1, 0; negative.neg_mod(&least));
    allocates!(1 + WORK, WORK; swide_a.add_mod(&sb, &swide_b));
    allocates!(1 + WORK, WORK; sb.add_mod(&swide_a, &swide_b));
    allocates!(1 + WORK, WORK; swide_a.sub_mod(&sb, &swide_b));
    allocates!(1 + WORK, WORK; sb.sub_mod(&swide_a, &swide_b));
    allocates!(1 + WORK, WORK; swide_a.neg_mod(&swide_b));
    allocates!(1 + WORK, WORK; least.neg_mod(&swide_b));
    allocates!(1, 0; swide_a.mul_mod(&swide_b, &sb));
    allocates!(1 + WORK, WORK; swide_a.mul_mod(&swide_b, &smod_odd));
    allocates!(1 + WORK, WORK; scoprime.pow_mod(&sb, &smod_odd));
    allocates!(1 + WORK, WORK; scoprime.pow_mod(&sexp_neg, &smod_odd));
  }

  /// An operator with an owned operand stores its result in the allocation of that operand, the
  /// left one of two, and frees the other operand that it owns.
  #[test]
  fn operators_with_an_owned_operand_reuse_its_allocation() {
    let (a, b) = pair();
    allocates!(0, 1; a + b);
    let (a, b) = pair();
    allocates!(0, 0; a + &b);
    let (a, b) = pair();
    allocates!(0, 0; &a - b);
    let (a, b) = pair();
    allocates!(0, 1; a * b);
    let (a, b) = pair();
    allocates!(0, 1; a / b);
    let (a, b) = pair();
    allocates!(0, 0; &a % b);
    let (a, b) = pair();
    allocates!(0, 0; a ^ &b);
    let (a, _) = pair();
    allocates!(0, 0; !a);
    let (a, _) = pair();
    allocates!(0, 0; a << 3u32);
    let (a, _) = pair();
    allocates!(0, 0; a >> 3u32);
    let negative = boxed_int(-1_000_000);
    allocates!(0, 0; -negative);

    // By a non-zero divisor: the dividend that the operator owns holds the result, or else the
    // divisor that it owns.
    let (a, _) = pair();
    let by = divisor();
    allocates!(0, 1; a / by);
    let (a, _) = pair();
    let by = divisor();
    allocates!(0, 0; a % &by);
    let (a, _) = pair();
    let by = divisor();
    allocates!(0, 0; &a / by);
  }

  /// A compound assignment, `set_bit` and `clone_from` store in the allocation of their target. An
  /// operand that the assignment owns is freed.
  #[test]
  fn assignments_store_in_their_target() {
    let (mut a, b) = pair();
    allocates!(0, 0; a += &b);
    allocates!(0, 0; a -= &b);
    allocates!(0, 0; a *= &b);
    allocates!(0, 0; a /= &b);
    allocates!(0, 0; a %= &b);
    allocates!(0, 0; a &= &b);
    allocates!(0, 0; a |= &b);
    allocates!(0, 0; a ^= &b);
    allocates!(0, 0; a <<= 9u32);
    allocates!(0, 0; a >>= 2u32);
    allocates!(0, 0; a.set_bit(100, true));
    allocates!(0, 0; a.clone_from(&b));
    let by = divisor();
    allocates!(0, 0; a /= &by);
    allocates!(0, 0; a %= &by);
    let (_, owned) = pair();
    allocates!(0, 1; a += owned);
    let owned = divisor();
    allocates!(0, 1; a /= owned);
  }

  /// `Sum` and `Product` compute on the stack and store once: of values in the allocation of the
  /// first item, with the other items freed, and of references, or of no item, in a new allocation.
  #[test]
  fn folds_store_once() {
    let values = [boxed(3), boxed(5), boxed(7)];
    allocates!(1, 0; values.iter().sum::<Boxed>());
    allocates!(1, 0; values.iter().product::<Boxed>());
    let first = address(&values[0]);
    let sum = allocates!(0, 2; values.into_iter().sum::<Boxed>());
    assert_eq!(address(&sum), first);

    let values = [boxed(3), boxed(5), boxed(7)];
    let first = address(&values[0]);
    let product = allocates!(0, 2; values.into_iter().product::<Boxed>());
    assert_eq!(address(&product), first);

    allocates!(1, 0; std::iter::empty::<Boxed>().sum::<Boxed>());
    allocates!(1, 0; std::iter::empty::<Boxed>().product::<Boxed>());
    allocates!(1, 0; std::iter::empty::<&Boxed>().sum::<Boxed>());
    allocates!(1, 0; std::iter::empty::<&Boxed>().product::<Boxed>());
  }

  /// Each constructor allocates its result once. Parsing a value above the scalar
  /// range can also take working space. `clone` allocates the copy.
  #[test]
  fn construction_allocates_once() {
    let zeroed = ZEROED.get();
    allocates!(1, 0; <Boxed as FixedInteger>::zero());
    allocates!(1, 0; Boxed::default());
    assert_eq!(
      ZEROED.get().wrapping_sub(zeroed),
      2,
      "zero takes zeroed memory"
    );
    allocates!(1, 0; <Boxed as IntegerOne>::one());
    allocates!(1, 0; <Boxed as FixedInteger>::min_value());
    allocates!(1, 0; <Boxed as FixedInteger>::max_value());
    allocates!(1, 0; <BoxedInt as FixedInteger>::min_value());
    allocates!(1, 0; Boxed::from(5u64));
    allocates!(1, 0; Boxed::checked_cast_from(5u64));
    let parsed =
      allocates!(1 + WORK, WORK; "340282366920938463463374607431768211456".parse::<Boxed>());
    assert!(parsed.is_ok());
    let inline = black_box(Inline::from(5u64));
    allocates!(1, 0; Boxed::widen_from(&inline));
    let (a, _) = pair();
    allocates!(1, 0; a.clone());
  }

  /// The pointer moves into an integer and out of it without a copy, an array of limbs is put in
  /// one allocation, and the limbs of an integer that is taken leave its allocation, which is
  /// freed.
  #[test]
  fn pointers_move_and_limbs_are_stored_once() {
    let pointer = black_box(Box::new([1u64, 2, 3, 4]));
    let limbs = std::ptr::from_ref(&*pointer);
    let integer = allocates!(0, 0; Boxed::from(pointer));
    assert_eq!(address(&integer), limbs);
    let pointer = allocates!(0, 0; Box::<[u64; 4]>::from(integer));
    assert_eq!(std::ptr::from_ref(&*pointer), limbs);
    allocates!(1, 0; Boxed::from_limbs(*pointer));
    let integer = allocates!(1, 0; Boxed::checked_from_limbs(*pointer)).expect("in range");
    allocates!(0, 1; integer.into_limbs());
  }

  /// What reads a value without returning an integer in a heap storage does not allocate: the casts
  /// into an inline integer, the comparisons and the queries of the bits.
  #[test]
  fn reads_do_not_allocate() {
    let (a, b) = pair();
    allocates!(0, 0; u64::checked_cast_from(&a));
    allocates!(0, 0; Inline::widen_from(&a));
    allocates!(0, 0; a == b);
    allocates!(0, 0; a < b);
    allocates!(0, 0; a.cmp(&b));
    allocates!(0, 0; a.count_ones());
    allocates!(0, 0; a.leading_zeros());
    allocates!(0, 0; a.bit(3));
    allocates!(0, 0; IntegerBytes::word(&a, 0));
  }

  /// The text of a boxed integer allocates what the text of its inline twin does: the `String`.
  #[test]
  fn the_text_allocates_as_for_the_inline_twin() {
    let (a, _) = pair();
    let twin = black_box(Inline::from(1_000_000u64));
    let (inline, expected) = counted(|| twin.to_string());
    let (boxed, counts) = counted(|| a.to_string());
    assert_eq!((boxed, counts), (inline, expected));
    let (inline, expected) = counted(|| format!("{twin:x}"));
    let (boxed, counts) = counted(|| format!("{a:x}"));
    assert_eq!((boxed, counts), (inline, expected));
  }

  /// The pointer is its own non-zero storage: the conversions between an integer and its non-zero
  /// integer and the casts between the signs move it. A row that returns no integer lends it, and
  /// one that returns an integer allocates that integer.
  #[test]
  fn nonzero_integers_move_and_lend_their_pointer() {
    let (a, b) = pair();
    let nonzero = allocates!(0, 0; BoxedNonZero::new(a)).expect("not zero");
    allocates!(0, 0; FixedNonZero::as_integer(&nonzero));
    let integer = allocates!(0, 0; nonzero.get());
    let nonzero = allocates!(0, 0; BoxedNonZero::try_from(integer)).expect("not zero");
    let signed = allocates!(0, 0; nonzero.cast_signed());
    let nonzero = allocates!(0, 0; signed.cast_unsigned());
    allocates!(0, 0; nonzero.leading_zeros());
    allocates!(0, 0; nonzero.count_ones());
    let other = BoxedNonZero::new(b).expect("not zero");
    allocates!(1, 0; nonzero.checked_mul(&other));
    let negative = black_box(BoxedNonZeroInt::new(boxed_int(-5)).expect("not zero"));
    allocates!(1, 0; negative.unsigned_abs());
    allocates!(1, 0; <BoxedNonZero as NonZeroLimits>::min_value());
    allocates!(1, 0; <BoxedNonZero as NonZeroLimits>::max_value());
    allocates!(1, 0; <BoxedNonZeroInt as NonZeroLimits>::min_value());
  }

  /// A checked method that returns `None` builds no integer, and one that returns `Some` builds
  /// that one.
  #[test]
  fn checked_methods_build_nothing_for_none() {
    let (a, b) = pair();
    let most = largest();
    assert!(allocates!(0, 0; most.checked_add(&b)).is_none());
    assert!(allocates!(0, 0; b.checked_sub(&a)).is_none());
    assert!(allocates!(0, 0; most.checked_mul(&a)).is_none());
    assert!(allocates!(0, 0; a.checked_neg()).is_none());
    assert!(allocates!(WORK, WORK; most.checked_pow(2)).is_none());
    assert!(allocates!(0, 0; a.checked_shl(256)).is_none());
    assert!(allocates!(0, 0; a.checked_shr(256)).is_none());
    assert!(allocates!(1, 0; a.checked_sub(&b)).is_some());
    assert!(allocates!(1, 0; a.checked_lcm(&b)).is_some());
    assert!(allocates!(WORK, WORK; most.checked_lcm(&b)).is_none());
    assert!(allocates!(1, 0; b.inv_ring()).is_some());
    assert!(allocates!(0, 0; a.inv_ring()).is_none());
    assert!(allocates!(1, 0; a.checked_mul_redc(&b, &most, 1)).is_some());
    assert!(allocates!(1 + WORK, WORK; a.checked_square_redc(&most, 1)).is_some());
    assert!(allocates!(0, 0; a.checked_mul_redc(&b, &a, 1)).is_none());
    assert!(allocates!(0, 0; a.checked_mul_redc(&b, &most, 3)).is_none());
    assert!(allocates!(0, 0; a.checked_square_redc(&a, 1)).is_none());
    assert!(allocates!(0, 0; a.checked_square_redc(&most, 3)).is_none());
    let zero = black_box(<Boxed as FixedInteger>::zero());
    let wide_a = black_box(Boxed::from_limbs([5, 0, 0, 1]));
    let wide_b = black_box(Boxed::from_limbs([3, 1, 0, 0]));
    let coprime = black_box(Boxed::from_limbs([5, 0, 2, 0]));
    let no_inv = black_box(Boxed::from_limbs([3, 0, 6, 0]));
    let mod_odd = black_box(Boxed::from_limbs([3, 0, 12, 0]));
    assert!(allocates!(0, 0; wide_a.checked_reduce_mod(&zero)).is_none());
    assert!(allocates!(0, 0; wide_a.checked_add_mod(&wide_b, &zero)).is_none());
    assert!(allocates!(0, 0; wide_a.checked_sub_mod(&wide_b, &zero)).is_none());
    assert!(allocates!(0, 0; wide_a.checked_neg_mod(&zero)).is_none());
    assert!(allocates!(0, 0; wide_a.checked_mul_mod(&wide_b, &zero)).is_none());
    assert!(allocates!(0, 0; wide_a.checked_pow_mod(&b, &zero)).is_none());
    assert!(allocates!(0, 0; wide_a.checked_inv_mod(&zero)).is_none());
    assert!(allocates!(1, 0; a.checked_reduce_mod(&b)).is_some());
    assert!(allocates!(1 + WORK, WORK; wide_a.checked_reduce_mod(&wide_b)).is_some());
    assert!(allocates!(1, 0; a.checked_add_mod(&b, &most)).is_some());
    assert!(allocates!(1, 0; b.checked_sub_mod(&a, &most)).is_some());
    assert!(allocates!(1, 0; a.checked_neg_mod(&most)).is_some());
    assert!(allocates!(1 + WORK, WORK; wide_a.checked_add_mod(&b, &wide_b)).is_some());
    assert!(allocates!(1 + WORK, WORK; wide_a.checked_sub_mod(&b, &wide_b)).is_some());
    assert!(allocates!(1 + WORK, WORK; wide_a.checked_neg_mod(&wide_b)).is_some());
    assert!(allocates!(1 + WORK, WORK; wide_a.checked_mul_mod(&wide_b, &mod_odd)).is_some());
    assert!(allocates!(1 + WORK, WORK; wide_a.checked_pow_mod(&b, &mod_odd)).is_some());
    assert!(allocates!(1 + WORK, WORK; coprime.inv_mod(&mod_odd)).is_some());
    assert!(allocates!(1 + WORK, WORK; coprime.checked_inv_mod(&mod_odd)).is_some());
    assert!(allocates!(WORK, WORK; no_inv.inv_mod(&mod_odd)).is_none());
    assert!(allocates!(WORK, WORK; no_inv.checked_inv_mod(&mod_odd)).is_none());
    let (c, d) = (boxed_int(-1_000_000), boxed_int(7));
    allocates!(1, 0; c.gcd(&d));
    allocates!(1, 0; c.lcm(&d));
    assert!(allocates!(1, 0; c.checked_lcm(&d)).is_some());
    allocates!(3, 0; c.extended_gcd(&d));
    let least = smallest();
    assert!(allocates!(WORK, WORK; least.checked_lcm(&d)).is_none());
    assert!(allocates!(0, 0; least.checked_abs()).is_none());
    assert!(allocates!(0, 0; least.checked_neg()).is_none());
    let szero = black_box(<BoxedInt as FixedInteger>::zero());
    let sexp_neg = boxed_int(-5);
    let swide_a = black_box(-BoxedInt::from_limbs([5, 0, 0, 1]));
    let swide_b = black_box(-BoxedInt::from_limbs([3, 1, 0, 0]));
    let scoprime = black_box(-BoxedInt::from_limbs([5, 0, 2, 0]));
    let sno_inv = black_box(-BoxedInt::from_limbs([3, 0, 6, 0]));
    let smod_odd = black_box(-BoxedInt::from_limbs([3, 0, 12, 0]));
    assert!(allocates!(0, 0; swide_a.checked_reduce_mod(&szero)).is_none());
    assert!(allocates!(0, 0; swide_a.checked_add_mod(&swide_b, &szero)).is_none());
    assert!(allocates!(0, 0; swide_a.checked_sub_mod(&swide_b, &szero)).is_none());
    assert!(allocates!(0, 0; swide_a.checked_neg_mod(&szero)).is_none());
    assert!(allocates!(0, 0; swide_a.checked_mul_mod(&swide_b, &szero)).is_none());
    assert!(allocates!(0, 0; swide_a.checked_pow_mod(&sexp_neg, &szero)).is_none());
    assert!(allocates!(0, 0; swide_a.checked_inv_mod(&szero)).is_none());
    assert!(allocates!(1, 0; c.checked_reduce_mod(&d)).is_some());
    assert!(allocates!(1 + WORK, WORK; swide_a.checked_reduce_mod(&swide_b)).is_some());
    assert!(allocates!(1, 0; c.checked_add_mod(&d, &least)).is_some());
    assert!(allocates!(1, 0; c.checked_sub_mod(&d, &least)).is_some());
    assert!(allocates!(1, 0; c.checked_neg_mod(&least)).is_some());
    assert!(allocates!(1 + WORK, WORK; swide_a.checked_add_mod(&d, &swide_b)).is_some());
    assert!(allocates!(1 + WORK, WORK; swide_a.checked_sub_mod(&d, &swide_b)).is_some());
    assert!(allocates!(1 + WORK, WORK; swide_a.checked_neg_mod(&swide_b)).is_some());
    assert!(allocates!(1 + WORK, WORK; swide_a.checked_mul_mod(&swide_b, &smod_odd)).is_some());
    assert!(allocates!(1 + WORK, WORK; scoprime.checked_pow_mod(&sexp_neg, &smod_odd)).is_some());
    assert!(allocates!(WORK, WORK; sno_inv.checked_pow_mod(&sexp_neg, &smod_odd)).is_none());
    assert!(allocates!(1 + WORK, WORK; scoprime.inv_mod(&smod_odd)).is_some());
    assert!(allocates!(1 + WORK, WORK; scoprime.checked_inv_mod(&smod_odd)).is_some());
    assert!(allocates!(WORK, WORK; sno_inv.inv_mod(&smod_odd)).is_none());
    assert!(allocates!(WORK, WORK; sno_inv.checked_inv_mod(&smod_odd)).is_none());
  }

  /// A saturating method that saturates builds its bound, and no wrapped result beside it.
  #[test]
  fn saturating_methods_build_their_bound_alone() {
    let (a, b) = pair();
    let most = largest();
    allocates!(1, 0; most.saturating_add(&b));
    allocates!(1, 0; b.saturating_sub(&a));
    allocates!(1, 0; most.saturating_mul(&a));
    allocates!(1 + WORK, WORK; most.saturating_pow(2));
    let least = smallest();
    let one = boxed_int(1);
    let minus_one = boxed_int(-1);
    allocates!(1, 0; least.saturating_add(&minus_one));
    allocates!(1, 0; least.saturating_sub(&one));
    allocates!(1, 0; least.saturating_mul(&minus_one));
    allocates!(1, 0; least.saturating_div(&minus_one));
    allocates!(1 + WORK, WORK; least.saturating_pow(3));
    allocates!(1, 0; least.saturating_neg());
    allocates!(1, 0; least.saturating_abs());
  }

  /// The carrying addition and the borrowing subtraction build their result alone, also with a
  /// carry or a borrow to take in, whatever flag they return.
  #[test]
  fn carries_and_borrows_build_one_integer() {
    let (a, b) = pair();
    let most = largest();
    let (_, carry) = allocates!(1, 0; a.carrying_add(&b, true));
    assert!(!carry);
    let (_, carry) = allocates!(1, 0; most.carrying_add(&b, true));
    assert!(carry);
    let (_, borrow) = allocates!(1, 0; a.borrowing_sub(&b, true));
    assert!(!borrow);
    let (_, borrow) = allocates!(1, 0; b.borrowing_sub(&a, true));
    assert!(borrow);
  }

  /// The carrying addition and the borrowing subtraction of `Int` build their result alone, with a
  /// carry or a borrow to take in or without, whether the exact value overflows the range or not.
  #[test]
  fn signed_carries_and_borrows_build_one_integer() {
    let (a, b) = (boxed_int(-1_000_000), boxed_int(7));
    let least = smallest();
    let greatest = black_box(<BoxedInt as FixedInteger>::max_value());
    let (_, overflow) = allocates!(1, 0; a.carrying_add(&b, true));
    assert!(!overflow);
    let (_, overflow) = allocates!(1, 0; greatest.carrying_add(&b, true));
    assert!(overflow);
    let (_, overflow) = allocates!(1, 0; a.carrying_add(&b, false));
    assert!(!overflow);
    let (_, overflow) = allocates!(1, 0; least.carrying_add(&a, false));
    assert!(overflow);
    let (_, overflow) = allocates!(1, 0; a.borrowing_sub(&b, true));
    assert!(!overflow);
    let (_, overflow) = allocates!(1, 0; least.borrowing_sub(&b, true));
    assert!(overflow);
    let (_, overflow) = allocates!(1, 0; a.borrowing_sub(&b, false));
    assert!(!overflow);
    let (_, overflow) = allocates!(1, 0; greatest.borrowing_sub(&a, false));
    assert!(overflow);
  }

  /// The products with a carry build the two halves that they return, of both signs: the low half
  /// of a signed product is the unsigned integer in a box.
  #[test]
  fn carrying_products_build_both_halves() {
    let (a, b) = pair();
    let halves = allocates!(2, 0; a.carrying_mul(&b, &b));
    assert_eq!(halves, (boxed(7_000_007), boxed(0)));
    let halves = allocates!(2, 0; a.carrying_mul_add(&b, &b, &a));
    assert_eq!(halves, (boxed(8_000_007), boxed(0)));
    let (c, d, e) = (boxed_int(-1_000_000), boxed_int(7), boxed_int(-3));
    let (_, high) = allocates!(2, 0; c.carrying_mul(&d, &e));
    assert_eq!(high, boxed_int(-1));
    let (_, high) = allocates!(2, 0; c.carrying_mul_add(&d, &e, &d));
    assert_eq!(high, boxed_int(-1));
  }

  /// The widening product is in the default storage of its width, which is inline, so it allocates
  /// nothing, of two boxed operands, of a boxed operand by an inline one and the reverse, of both
  /// signs.
  #[test]
  fn widening_products_allocate_nothing() {
    let (a, b) = pair();
    let twin = black_box(Inline::from(5u64));
    allocates!(0, 0; a.widening_mul(&b));
    allocates!(0, 0; a.widening_mul(&twin));
    allocates!(0, 0; twin.widening_mul(&a));
    let (c, d) = (boxed_int(-1_000_000), boxed_int(7));
    let signed_twin = black_box(Int::<U256, [u64; 4]>::from(-5i64));
    allocates!(0, 0; c.widening_mul(&d));
    allocates!(0, 0; c.widening_mul(&signed_twin));
    allocates!(0, 0; signed_twin.widening_mul(&c));
  }

  /// The mixed signed and unsigned arithmetic methods build the one integer that they return, none
  /// for `None`, and none before a strict overflow panic.
  #[test]
  fn mixed_arithmetic_builds_only_what_it_returns() {
    mixed_arithmetic_allocations!(Boxed, BoxedInt, pair(), boxed_int, largest(), smallest());
  }

  /// Bit-field extraction builds the one integer that it returns, and allocates nothing before an
  /// out-of-range panic.
  #[test]
  fn bit_fields_build_only_what_they_return() {
    bit_field_allocations!(Box);
  }

  /// The exact division builds its quotient, and nothing for a division that leaves a remainder.
  #[test]
  fn exact_division_builds_only_a_quotient() {
    let (a, b) = pair();
    assert!(allocates!(0, 0; a.div_exact(&b)).is_none());
    let by = boxed(1_000);
    assert!(allocates!(1, 0; a.div_exact(&by)).is_some());
  }

  /// The casts between the signs, the saturating ones that change the value too, and the
  /// conversions from a byte order keep the allocation of the integer that they take.
  #[test]
  fn casts_and_byte_orders_keep_the_allocation() {
    let (a, b) = pair();
    let limbs = address(&a);
    let signed = allocates!(0, 0; a.cast_signed());
    assert_eq!(address(&signed), limbs);

    // The largest unsigned value is above every signed one, and saturates.
    let most = largest();
    let limbs = address(&most);
    let signed = allocates!(0, 0; most.saturating_cast_signed());
    assert_eq!(address(&signed), limbs);
    assert_eq!(signed, <BoxedInt as FixedInteger>::max_value());

    // A negative value saturates to zero.
    let negative = boxed_int(-5);
    let limbs = address(&negative);
    let unsigned = allocates!(0, 0; negative.saturating_cast_unsigned());
    assert_eq!(address(&unsigned), limbs);
    assert_eq!(unsigned, <Boxed as FixedInteger>::zero());

    // One of the two reverses the bytes, on every target.
    let limbs = address(&b);
    let b = allocates!(0, 0; <Boxed as IntegerByteOrder>::from_be(b));
    assert_eq!(address(&b), limbs);
    let b = allocates!(0, 0; <Boxed as IntegerByteOrder>::from_le(b));
    assert_eq!(address(&b), limbs);

    // The conversions to a byte order borrow their integer, and each builds one of its own.
    allocates!(2, 0; (b.to_be(), b.to_le()));
  }

  /// The rows of the non-zero integers build what they return: nothing for `None`, and the bound
  /// alone where they saturate. `|=` changes its target in place without allocating.
  #[test]
  fn nonzero_methods_build_only_what_they_return() {
    let least = black_box(<BoxedNonZeroInt as NonZeroLimits>::min_value());
    assert!(allocates!(0, 0; least.checked_neg()).is_none());
    allocates!(1, 0; least.saturating_neg());
    assert!(allocates!(0, 0; least.checked_abs()).is_none());
    allocates!(1, 0; least.saturating_abs());
    allocates!(1, 0; least.unsigned_abs());

    let most = black_box(<BoxedNonZero as NonZeroLimits>::max_value());
    let one = boxed(1);
    assert!(allocates!(0, 0; most.checked_mul(&most)).is_none());
    allocates!(1, 0; most.saturating_mul(&most));
    assert!(allocates!(WORK, WORK; most.checked_pow(2)).is_none());
    allocates!(1 + WORK, WORK; most.saturating_pow(2));
    assert!(allocates!(0, 0; most.checked_add(&one)).is_none());
    allocates!(1, 0; most.saturating_add(&one));

    let mut target = divisor();
    let other = divisor();
    let limbs = address(&*target.as_integer());
    allocates!(0, 0; target |= &other);
    assert_eq!(address(&*target.as_integer()), limbs);

    // The absolute value of a value that is not negative is a copy of it.
    let positive = black_box(BoxedNonZeroInt::new(boxed_int(5)).expect("not zero"));
    assert!(allocates!(1, 0; positive.checked_abs()).is_some());

    // An operator that takes its non-zero integer stores its result in it.
    allocates!(0, 0; target | &other);
    let negative = black_box(BoxedNonZeroInt::new(boxed_int(-5)).expect("not zero"));
    allocates!(0, 0; -negative);
  }

  /// A conversion that fails on its last check builds no integer: the text of zero and the cast of
  /// zero into a non-zero integer, and the exact conversion of a float with a fraction.
  #[test]
  fn errors_build_nothing() {
    assert!(allocates!(0, 0; "0".parse::<BoxedNonZero>()).is_err());
    assert!(allocates!(1, 0; "5".parse::<BoxedNonZero>()).is_ok());
    assert!(allocates!(0, 0; BoxedNonZero::checked_cast_from(0u64)).is_none());
    assert!(allocates!(1, 0; BoxedNonZero::checked_cast_from(5u64)).is_some());
    assert!(allocates!(0, 0; Boxed::exact_from_f64(0.5)).is_err());
    assert!(allocates!(1, 0; Boxed::exact_from_f64(5.0)).is_ok());
  }

  /// Converting a boxed integer with floats allocates only the integer returned, and nothing on
  /// failure or when converting into a float.
  #[test]
  fn float_bridge_allocates_only_what_it_returns() {
    use karat::{
      RoundingMode,
      aliases::{f16, f128},
    };

    let (x, _) = pair();
    allocates!(0, 0; f128::round_from(&x, RoundingMode::HalfEven));
    allocates!(0, 0; IntegerFloat::to_f128(&x));
    assert!(allocates!(0, 0; Boxed::checked_from_float(f16::NAN)).is_none());
    assert!(allocates!(0, 0; Boxed::checked_from_float(-1.0f64)).is_none());
    assert!(allocates!(0, 0; Boxed::round_from_float(f128::INFINITY, RoundingMode::Down)).is_err());
    assert!(allocates!(0, 0; Boxed::exact_from_float(0.5f32)).is_err());
    assert!(allocates!(1, 0; Boxed::round_from_float(5.5f64, RoundingMode::Up)).is_ok());
    assert!(allocates!(1, 0; Boxed::exact_from_float(f16::ONE)).is_ok());
    allocates!(1, 0; Boxed::saturating_from_float(f64::INFINITY));
    allocates!(1, 0; Boxed::saturating_from_float(f64::NAN));
  }

  /// The forms of `karat::db` over a box: as for the decimals, and zero is refused before a
  /// non-zero integer is built.
  #[test]
  fn stored_forms_build_only_what_they_return() {
    use karat::db::{CanonicalText, OrderedBytes};

    let stored = OrderedBytes(divisor());
    let mut bytes = [0; OrderedBytes::<BoxedNonZero>::BYTES];
    allocates!(0, 0; stored.copy_bytes_to(&mut bytes));
    allocates!(1, 0; stored.to_bytes_vec());
    let read = OrderedBytes::<BoxedNonZero>::try_from_slice;
    assert!(allocates!(1, 0; read(&bytes)).is_ok());
    assert!(allocates!(0, 0; read(&bytes[1..])).is_err());
    assert!(allocates!(0, 0; read(&[0; 32])).is_err());

    let read = |text: &str| text.parse::<CanonicalText<BoxedNonZero>>();
    assert!(allocates!(1, 0; read("3")).is_ok());
    // A spelling error is decided before constructing the heap integer.
    assert_eq!(
      allocates!(0, 0; read("+3")),
      Err(karat::db::DbError::NotCanonical)
    );
    assert!(allocates!(0, 0; read("0")).is_err());
    assert!(allocates!(0, 0; read("x")).is_err());
    let max = Inline::MAX.to_string();
    let other = format!("+{max}");
    // Only parsing can take work. Checking canonicality neither builds
    // a second magnitude nor formats the successful value.
    assert!(allocates!(1 + WORK, WORK; read(&max)).is_ok());
    assert_eq!(
      allocates!(WORK, WORK; read(&other)),
      Err(karat::db::DbError::NotCanonical)
    );
  }

  /// The casts of the cast traits build their target from the words of their source, also where
  /// both are one type: a cast allocates its target, and frees a source given by value.
  #[test]
  fn casts_build_their_target() {
    let (a, b) = pair();
    assert!(allocates!(1, 1; Boxed::checked_cast_from(a)).is_some());
    assert!(allocates!(1, 0; Boxed::checked_cast_from(&b)).is_some());
    assert!(allocates!(1, 1; BoxedInt::checked_cast_from(b)).is_some());
  }

  /// A constructor from digits builds the integer that it returns and nothing for `None`, and the
  /// iterator of the digits owns one private copy.
  #[test]
  fn digits_are_read_into_the_integer_alone() {
    reads_digits!(Boxed, 1);
  }

  /// Each writer allocates its result once, plus any temporary working space.
  #[test]
  fn vectors_and_texts_are_allocated_once() {
    writes_vectors_and_text!(Boxed, BoxedInt, BoxedNonZero, BoxedNonZeroInt, WORK);
  }

  /// `Wrapping` and `Saturating` over `Box` obey the integer's allocation contract: an operator on
  /// two references allocates once (also when saturating to a bound); an operator with an owned
  /// operand stores its result in place in that operand (the left one when both are owned) and
  /// frees any other owned operand; compound assignments with wrappers or bare integers store in
  /// place without allocating; `Sum` and `Product` of values reuse the first item's allocation; and
  /// zero-divisor `/` and `%` and `Saturating(MIN) % Saturating(-1)` allocate nothing before
  /// panicking.
  #[test]
  fn wrappers_obey_the_box_allocation_contract() {
    let (a, b) = pair();
    let (wa, wb) = (Wrapping(a), Wrapping(b));
    let (war, wbr) = (&wa, &wb);
    let shift = 7u32;
    let shift_r = &shift;
    allocates!(1, 0; war + wbr);
    allocates!(1, 0; war - wbr);
    allocates!(1, 0; war * wbr);
    allocates!(1, 0; war / wbr);
    allocates!(1, 0; war % wbr);
    allocates!(1, 0; war & wbr);
    allocates!(1, 0; war | wbr);
    allocates!(1, 0; war ^ wbr);
    allocates!(1, 0; -war);
    allocates!(1, 0; !war);
    allocates!(1, 0; war << shift);
    allocates!(1, 0; war >> shift_r);
    allocates!(1 + WORK, WORK; wa.pow(3));
    allocates!(1, 0; wa.rotate_left(7));
    allocates!(1, 0; wa.reverse_bits());
    allocates!(1, 0; wa.swap_bytes());
    allocates!(2, 0; (wa.to_be(), wa.to_le()));
    allocates!(1, 0; wa.next_power_of_two());
    allocates!(0, 0; (wa.count_ones(), wa.leading_zeros(), wa.is_power_of_two()));

    let (most, small) = (Wrapping(largest()), Wrapping(boxed(7)));
    let (smost, ssmall) = (Saturating(largest()), Saturating(boxed(7)));
    let (smostr, ssmallr) = (&smost, &ssmall);
    allocates!(1, 0; smostr + ssmallr);
    allocates!(1, 0; ssmallr - smostr);
    allocates!(1, 0; smostr * ssmallr);
    allocates!(1, 0; smostr / ssmallr);
    allocates!(1, 0; smostr % ssmallr);
    allocates!(1, 0; smostr & ssmallr);
    allocates!(1, 0; smostr | ssmallr);
    allocates!(1, 0; smostr ^ ssmallr);
    allocates!(1, 0; !smostr);
    allocates!(1 + WORK, WORK; smost.pow(3));

    let least = smallest();
    let m1 = boxed_int(-1);
    let (wleast, wm1) = (Wrapping(least.clone()), Wrapping(m1.clone()));
    let (sleast, sm1) = (Saturating(least), Saturating(m1));
    allocates!(1, 0; &wleast / &wm1);
    allocates!(1, 0; &wleast % &wm1);
    allocates!(1, 0; -&wleast);
    allocates!(1, 0; wleast.abs());
    allocates!(1, 0; wleast.signum());
    allocates!(1, 0; &sleast / &sm1);
    allocates!(1, 0; -&sleast);
    allocates!(1, 0; sleast.abs());
    allocates!(0, 0; (sleast.is_negative(), sleast.is_positive()));

    // Owned-operand reuse: `(W, W)` keeps left and frees right; `(W, &W)` keeps left; `(&W, W)`
    // keeps right; unary and byte-order conversions by value reuse their operand.
    let left_addr = address(&most.0);
    let sum_owned = allocates!(0, 1; most + small);
    assert_eq!(address(&sum_owned.0), left_addr);

    let (wa, wb) = (Wrapping(boxed(1_000_000)), Wrapping(boxed(7)));
    let left_addr = address(&wa.0);
    let diff_lr = allocates!(0, 0; wa - &wb);
    assert_eq!(address(&diff_lr.0), left_addr);

    let right_addr = address(&wb.0);
    let quot_rl = allocates!(0, 0; &diff_lr / wb);
    assert_eq!(address(&quot_rl.0), right_addr);

    let addr = address(&quot_rl.0);
    let neg_owned = allocates!(0, 0; -quot_rl);
    assert_eq!(address(&neg_owned.0), addr);
    let sh_owned = allocates!(0, 0; neg_owned << 5u32);
    assert_eq!(address(&sh_owned.0), addr);
    let be_owned = allocates!(0, 0; Wrapping::from_be(sh_owned));
    assert_eq!(address(&be_owned.0), addr);
    let raw_back = allocates!(0, 0; Boxed::from(be_owned));
    assert_eq!(address(&raw_back), addr);
    let wrap_again = allocates!(0, 0; Wrapping::from(raw_back));
    assert_eq!(address(&wrap_again.0), addr);

    // Saturating owned-operand reuse, including when clamping to `MAX` or `MIN`.
    let s_addr = address(&smost.0);
    let clamped = allocates!(0, 1; smost + ssmall);
    assert_eq!(address(&clamped.0), s_addr);
    let s3 = Saturating(boxed(3));
    let s3_addr = address(&s3.0);
    let sub_zero = allocates!(0, 0; s3 - &clamped);
    assert_eq!(address(&sub_zero.0), s3_addr);
    assert_eq!(sub_zero.0, <Boxed as FixedInteger>::zero());
    let s2 = Saturating(boxed(2));
    let right_s_addr = address(&clamped.0);
    let mul_clamp = allocates!(0, 0; &s2 * clamped);
    assert_eq!(address(&mul_clamp.0), right_s_addr);

    let sl_addr = address(&sleast.0);
    let neg_clamp = allocates!(0, 0; -sleast);
    assert_eq!(address(&neg_clamp.0), sl_addr);

    // Compound assignments (`W`, `&W`, `T`, `&T`) write in place without allocating.
    let mut target = Wrapping(boxed(1_000_000));
    let target_addr = address(&target.0);
    let other_raw = boxed(7);
    let other_wrap = Wrapping(boxed(11));
    allocates!(0, 0; target += &other_wrap);
    allocates!(0, 0; target += &other_raw);
    allocates!(0, 0; target -= &other_raw);
    allocates!(0, 0; target *= &other_raw);
    allocates!(0, 0; target /= &other_raw);
    allocates!(0, 0; target %= &other_raw);
    allocates!(0, 0; target &= &other_raw);
    allocates!(0, 0; target |= &other_raw);
    allocates!(0, 0; target ^= &other_raw);
    allocates!(0, 0; target <<= 9u32);
    allocates!(0, 0; target >>= shift_r);
    allocates!(0, 1; target += other_wrap);
    let other13 = boxed(13);
    allocates!(0, 1; target += other13);
    assert_eq!(address(&target.0), target_addr);

    let mut starget = Saturating(largest());
    let starget_addr = address(&starget.0);
    allocates!(0, 0; starget += &other_raw);
    allocates!(0, 0; starget %= &other_raw);
    let s5 = Saturating(boxed(5));
    allocates!(0, 1; starget += s5);
    let raw3 = boxed(3);
    allocates!(0, 1; starget /= raw3);
    assert_eq!(address(&starget.0), starget_addr);

    // `Sum` and `Product` reuse the first item's allocation on owned items, and allocate once on
    // borrowed or empty iterators.
    let w_items = [Wrapping(boxed(3)), Wrapping(boxed(5)), Wrapping(boxed(7))];
    allocates!(1, 0; w_items.iter().sum::<Wrapping<Boxed>>());
    allocates!(1, 0; w_items.iter().product::<Wrapping<Boxed>>());
    let first_w = address(&w_items[0].0);
    let w_sum = allocates!(0, 2; w_items.into_iter().sum::<Wrapping<Boxed>>());
    assert_eq!(address(&w_sum.0), first_w);

    let s_items = [
      Saturating(largest()),
      Saturating(boxed(5)),
      Saturating(boxed(7)),
    ];
    allocates!(1, 0; s_items.iter().sum::<Saturating<Boxed>>());
    allocates!(1, 0; s_items.iter().product::<Saturating<Boxed>>());
    let first_s = address(&s_items[0].0);
    let s_prod = allocates!(0, 2; s_items.into_iter().product::<Saturating<Boxed>>());
    assert_eq!(address(&s_prod.0), first_s);

    allocates!(1, 0; std::iter::empty::<Wrapping<Boxed>>().sum::<Wrapping<Boxed>>());
    allocates!(1, 0; std::iter::empty::<Wrapping<Boxed>>().product::<Wrapping<Boxed>>());
    allocates!(1, 0; std::iter::empty::<&Saturating<Boxed>>().sum::<Saturating<Boxed>>());
    allocates!(1, 0; std::iter::empty::<&Saturating<Boxed>>().product::<Saturating<Boxed>>());

    // Zero allocations before panicking on zero divisor or `Saturating(MIN) % Saturating(-1)`.
    let wz = Wrapping(boxed(0));
    let sz = Saturating(boxed(0));
    let raw_z = boxed(0);
    assert_panics_without_allocating(|| &wrap_again / &wz);
    assert_panics_without_allocating(|| &wrap_again % &wz);
    assert_panics_without_allocating(|| &mul_clamp / &sz);
    assert_panics_without_allocating(|| &mul_clamp % &sz);
    let mut tw = Wrapping(boxed(9));
    assert_panics_without_allocating(|| tw /= &raw_z);
    let mut ts = Saturating(boxed(9));
    assert_panics_without_allocating(|| ts %= &raw_z);
    let sleast2 = Saturating(smallest());
    assert_panics_without_allocating(|| &sleast2 % &sm1);
    let mut ts_min = Saturating(smallest());
    assert_panics_without_allocating(|| ts_min %= &sm1);
  }

  /// `FixedBits` over `Box` matches `Uint`'s allocation counts: bridge conversions move the box
  /// without allocating; reference operators and value-returning methods allocate once; owned
  /// bitwise and shift operators (including shifts `>= Bits`) reuse the owned operand's allocation
  /// in place (the left one when both are owned) and free any other owned operand; compound
  /// assignments, `set_bit` and `clone_from` store in place without allocating; reads and
  /// formatting into a sink allocate nothing; `to_be_bytes_vec` and `to_le_bytes_vec` allocate
  /// their vector once (and nothing at zero bits); and failed parses/slice checks and out-of-range
  /// panics allocate nothing.
  #[test]
  fn fixed_bits_obeys_the_box_allocation_contract() {
    use std::{
      fmt::{self, Write as _},
      hash::{DefaultHasher, Hash, Hasher},
    };

    type BoxBits = FixedBits<U256, Box<[u64; 4]>>;
    type PartialBoxBits = FixedBits<U12, Box<[u64; 1]>>;
    type ZeroBoxBits = FixedBits<U0, Box<[u64; 0]>>;

    struct Sink;
    impl fmt::Write for Sink {
      fn write_str(&mut self, _: &str) -> fmt::Result {
        Ok(())
      }
    }

    let (raw_a, raw_b) = pair();
    let addr_a = address(&raw_a);
    let fb_a = allocates!(0, 0; BoxBits::from_uint(raw_a));
    assert_eq!(address(fb_a.as_uint()), addr_a);
    let raw_a = allocates!(0, 0; fb_a.into_uint());
    assert_eq!(address(&raw_a), addr_a);
    let fb_a = allocates!(0, 0; BoxBits::from(raw_a));
    assert_eq!(address(fb_a.as_uint()), addr_a);
    let fb_b = allocates!(0, 0; BoxBits::from_uint(raw_b));

    // Construction and checked / parsed failures.
    allocates!(1, 0; BoxBits::default());
    let hex_ok = "0x00000000000000000000000000000000000000000000000000000000deadbeef";
    assert!(allocates!(1, 0; hex_ok.parse::<BoxBits>()).is_ok());
    assert!(allocates!(0, 0; "deadbeef".parse::<BoxBits>()).is_err());
    assert!(allocates!(0, 0; "0xdead".parse::<BoxBits>()).is_err());
    assert!(allocates!(0, 0; "0x1000".parse::<PartialBoxBits>()).is_err());
    assert!(allocates!(0, 0; "0x00gg".parse::<PartialBoxBits>()).is_err());
    assert!(allocates!(1, 0; "0x0fff".parse::<PartialBoxBits>()).is_ok());
    allocates!(1, 0; BoxBits::from_be_bytes([0xa5; 32]));
    allocates!(1, 0; BoxBits::from_le_bytes([0x5a; 32]));
    allocates!(1, 0; BoxBits::from_ne_bytes([0x3c; 32]));
    assert!(allocates!(1, 0; PartialBoxBits::checked_from_be_bytes([0x0f, 0xff])).is_some());
    assert!(allocates!(0, 0; PartialBoxBits::checked_from_be_bytes([0x1f, 0xff])).is_none());
    assert!(allocates!(1, 0; PartialBoxBits::checked_from_le_bytes([0xff, 0x0f])).is_some());
    assert!(allocates!(0, 0; PartialBoxBits::checked_from_le_bytes([0xff, 0x1f])).is_none());
    assert!(allocates!(1, 0; PartialBoxBits::checked_from_ne_bytes(if cfg!(target_endian = "big") { [0x0f, 0xff] } else { [0xff, 0x0f] })).is_some());
    assert!(allocates!(0, 0; PartialBoxBits::checked_from_ne_bytes(if cfg!(target_endian = "big") { [0x1f, 0xff] } else { [0xff, 0x1f] })).is_none());
    assert!(allocates!(1, 0; PartialBoxBits::checked_from_be_slice(&[0x0f, 0xff])).is_some());
    assert!(allocates!(0, 0; PartialBoxBits::checked_from_be_slice(&[0x10, 0x00])).is_none());
    assert!(allocates!(1, 0; PartialBoxBits::checked_from_le_slice(&[0xff, 0x0f])).is_some());
    assert!(allocates!(0, 0; PartialBoxBits::checked_from_le_slice(&[0x00, 0x10])).is_none());

    // Reads and streaming formatting allocate nothing.
    let mut buf = [0u8; 32];
    let mut hasher = DefaultHasher::new();
    allocates!(0, 0; {
      let _ = (
        fb_a == fb_b,
        fb_a.cmp(&fb_b),
        fb_a.bit(4),
        fb_a.count_ones(),
        fb_a.count_zeros(),
        fb_a.leading_zeros(),
        fb_a.trailing_zeros(),
        fb_a.leading_ones(),
        fb_a.trailing_ones(),
        fb_a.highest_one(),
        fb_a.lowest_one(),
        fb_a.byte(0),
        fb_a.to_be_bytes(),
        fb_a.to_le_bytes(),
        fb_a.copy_be_bytes_to(&mut buf),
        fb_a.copy_le_bytes_to(&mut buf),
      );
      fb_a.hash(&mut hasher);
      let _ = hasher.finish();
      write!(Sink, "{fb_a} {fb_a:?} {fb_a:#68x} {fb_a:_<68X}").expect("sink");
    });

    // Reference operators and value-returning methods allocate once.
    let (ar, br) = (&fb_a, &fb_b);
    let shift = 7u32;
    let shift_r = &shift;
    let over = 300u32;
    let over_r = &over;
    allocates!(1, 0; ar & br);
    allocates!(1, 0; ar | br);
    allocates!(1, 0; ar ^ br);
    allocates!(1, 0; !ar);
    allocates!(1, 0; ar << shift);
    allocates!(1, 0; ar >> shift_r);
    allocates!(1, 0; ar << over_r);
    allocates!(1, 0; ar >> over);
    allocates!(1, 0; fb_a.reverse_bits());
    allocates!(1, 0; fb_a.rotate_left(13));
    allocates!(1, 0; fb_a.rotate_right(13));
    allocates!(1, 0; fb_a.swap_bytes());
    allocates!(1, 0; fb_a.clone());

    // Vec byte forms allocate once at non-zero widths, and nothing at zero bits.
    allocates!(1, 0; fb_a.to_be_bytes_vec());
    allocates!(1, 0; fb_a.to_le_bytes_vec());
    let zero_bits = ZeroBoxBits::default();
    allocates!(0, 0; zero_bits.to_be_bytes_vec());
    allocates!(0, 0; zero_bits.to_le_bytes_vec());

    // Owned-operand reuse on bitwise and shift operators (including `shift >= Bits`).
    let left_addr = address(fb_a.as_uint());
    let and_owned = allocates!(0, 1; fb_a & fb_b);
    assert_eq!(address(and_owned.as_uint()), left_addr);

    let other = BoxBits::from_uint(boxed(0xff));
    let or_lr = allocates!(0, 0; and_owned | &other);
    assert_eq!(address(or_lr.as_uint()), left_addr);

    let right_addr = address(other.as_uint());
    let xor_rl = allocates!(0, 0; &or_lr ^ other);
    assert_eq!(address(xor_rl.as_uint()), right_addr);

    let not_owned = allocates!(0, 0; !xor_rl);
    assert_eq!(address(not_owned.as_uint()), right_addr);
    let shl_owned = allocates!(0, 0; not_owned << 9u32);
    assert_eq!(address(shl_owned.as_uint()), right_addr);
    let shr_owned = allocates!(0, 0; shl_owned >> shift_r);
    assert_eq!(address(shr_owned.as_uint()), right_addr);
    let shl_over = allocates!(0, 0; shr_owned << 300u32);
    assert_eq!(address(shl_over.as_uint()), right_addr);
    assert_eq!(shl_over, BoxBits::default());
    let shr_over = allocates!(0, 0; (!shl_over) >> over_r);
    assert_eq!(address(shr_over.as_uint()), right_addr);

    // Compound assignments, `set_bit` and `clone_from` store in place without allocating.
    let mut target = BoxBits::from_uint(boxed(0x1234));
    let target_addr = address(target.as_uint());
    let rhs_ref = BoxBits::from_uint(boxed(0x00ff));
    allocates!(0, 0; target &= &rhs_ref);
    allocates!(0, 0; target |= &rhs_ref);
    allocates!(0, 0; target ^= &rhs_ref);
    allocates!(0, 0; target <<= 5u32);
    allocates!(0, 0; target >>= shift_r);
    allocates!(0, 0; target <<= 300u32);
    allocates!(0, 0; target >>= over_r);
    allocates!(0, 0; target.set_bit(42, true));
    allocates!(0, 0; target.clone_from(&rhs_ref));
    let rhs_and = BoxBits::from_uint(boxed(0x55));
    let rhs_or = BoxBits::from_uint(boxed(0xaa));
    let rhs_xor = BoxBits::from_uint(boxed(0x0f));
    allocates!(0, 1; target &= rhs_and);
    allocates!(0, 1; target |= rhs_or);
    allocates!(0, 1; target ^= rhs_xor);
    assert_eq!(address(target.as_uint()), target_addr);

    // Zero allocations before panicking.
    let mut t_bit = BoxBits::from_uint(boxed(1));
    assert_panics_without_allocating(|| t_bit.set_bit(256, true));
    assert_panics_without_allocating(|| target.byte(32));
    assert_panics_without_allocating(|| {
      let mut short = [0u8; 31];
      target.copy_be_bytes_to(&mut short);
    });
    assert_panics_without_allocating(|| {
      let mut short = [0u8; 31];
      target.copy_le_bytes_to(&mut short);
    });
  }

  /// Zero-copy views (`from_ref`, `from_mut`, slice/array views, `from_vec`, `into_inner_vec`,
  /// `from_boxed_slice`, `into_inner_boxed_slice`, `from_rc_slice`, `into_inner_rc_slice`,
  /// `from_arc_slice`, `into_inner_arc_slice`) allocate and free nothing across `Wrapping`,
  /// `Saturating` and `FixedBits`, and dropping round-tripped collections of `Box`-backed integers
  /// frees each inner allocation and collection buffer once.
  #[test]
  fn transparent_views_do_not_allocate_or_free_and_drop_once() {
    type BoxBits = FixedBits<U256, Box<[u64; 4]>>;
    type InlineBits = FixedBits<U256, [u64; 4]>;
    type ZeroUint = Uint<U0, [u64; 0]>;
    type ZeroBits = FixedBits<U0, [u64; 0]>;

    // Reference, slice and array views over `Box`-backed integers allocate and free nothing.
    let mut single = boxed(42);
    let mut single_int = boxed_int(-42);
    let mut arr = [boxed(1), boxed(2)];
    let mut arr_int = [boxed_int(-1), boxed_int(2)];
    allocates!(0, 0; {
      let _ = Wrapping::from_ref(&single);
      let _ = Wrapping::from_mut(&mut single);
      let _ = Saturating::from_ref(&single_int);
      let _ = Saturating::from_mut(&mut single_int);
      let _ = BoxBits::from_ref(&single);
      let _ = BoxBits::from_mut(&mut single);

      let ws = Wrapping::from_slice(&arr);
      let _ = Wrapping::as_inner_slice(ws);
      let wsm = Wrapping::from_slice_mut(&mut arr);
      let _ = Wrapping::as_inner_slice_mut(wsm);
      let wa = Wrapping::from_array_ref(&arr);
      let _ = Wrapping::as_inner_array(wa);
      let wam = Wrapping::from_array_mut(&mut arr);
      let _ = Wrapping::as_inner_array_mut(wam);

      let ss = Saturating::from_slice(&arr_int);
      let _ = Saturating::as_inner_slice(ss);
      let ssm = Saturating::from_slice_mut(&mut arr_int);
      let _ = Saturating::as_inner_slice_mut(ssm);
      let sa = Saturating::from_array_ref(&arr_int);
      let _ = Saturating::as_inner_array(sa);
      let sam = Saturating::from_array_mut(&mut arr_int);
      let _ = Saturating::as_inner_array_mut(sam);

      let bs = BoxBits::from_slice(&arr);
      let _ = BoxBits::as_inner_slice(bs);
      let bsm = BoxBits::from_slice_mut(&mut arr);
      let _ = BoxBits::as_inner_slice_mut(bsm);
      let ba = BoxBits::from_array_ref(&arr);
      let _ = BoxBits::as_inner_array(ba);
      let bam = BoxBits::from_array_mut(&mut arr);
      let _ = BoxBits::as_inner_array_mut(bam);
    });

    // Inline and zero-sized integers through `Vec`, `Box<[T]>`, `Rc<[T]>` and `Arc<[T]>`.
    let inline_vec = black_box(vec![
      Inline::from(1u64),
      Inline::from(2u64),
      Inline::from(3u64),
    ]);
    let w_in = allocates!(0, 0; Wrapping::from_vec(inline_vec));
    let inline_vec = allocates!(0, 0; Wrapping::into_inner_vec(w_in));
    let s_in = allocates!(0, 0; Saturating::from_vec(inline_vec));
    let inline_vec = allocates!(0, 0; Saturating::into_inner_vec(s_in));
    let b_in = allocates!(0, 0; InlineBits::from_vec(inline_vec));
    let inline_vec = allocates!(0, 0; InlineBits::into_inner_vec(b_in));
    allocates!(0, 1; drop(inline_vec));

    let zst_vec = black_box(vec![ZeroUint::ZERO; 5]);
    let w_zst = allocates!(0, 0; Wrapping::from_vec(zst_vec));
    let zst_vec = allocates!(0, 0; Wrapping::into_inner_vec(w_zst));
    let s_zst = allocates!(0, 0; Saturating::from_vec(zst_vec));
    let zst_vec = allocates!(0, 0; Saturating::into_inner_vec(s_zst));
    let b_zst = allocates!(0, 0; ZeroBits::from_vec(zst_vec));
    allocates!(0, 0; drop(b_zst));

    let small_box: Box<[Uint<U7>]> = black_box(Box::from([Uint::<U7>::new(5), Uint::<U7>::new(9)]));
    let w_sb = allocates!(0, 0; Wrapping::from_boxed_slice(small_box));
    let small_box = allocates!(0, 0; Wrapping::into_inner_boxed_slice(w_sb));
    let s_sb = allocates!(0, 0; Saturating::from_boxed_slice(small_box));
    let small_box = allocates!(0, 0; Saturating::into_inner_boxed_slice(s_sb));
    let b_sb = allocates!(0, 0; FixedBits::from_boxed_slice(small_box));
    let small_box = allocates!(0, 0; FixedBits::into_inner_boxed_slice(b_sb));
    allocates!(0, 1; drop(small_box));

    // `Vec` of `Box`-backed integers with `capacity > len`: `[0, 0]` across all conversions, and
    // `[0, len + 1]` on drop (each element's `Box<[u64; 4]>` plus the `Vec` buffer).
    let empty_vec: Vec<Boxed> = black_box(Vec::new());
    let w_empty = allocates!(0, 0; Wrapping::from_vec(empty_vec));
    let empty_vec = allocates!(0, 0; Wrapping::into_inner_vec(w_empty));
    let b_empty = allocates!(0, 0; BoxBits::from_vec(empty_vec));
    allocates!(0, 0; drop(b_empty));

    let mut v = Vec::with_capacity(8);
    v.push(boxed(10));
    v.push(boxed(20));
    v.push(boxed(30));
    let v = black_box(v);
    let buf_ptr = v.as_ptr().cast::<()>();
    let cap = v.capacity();
    let elem_addrs = [address(&v[0]), address(&v[1]), address(&v[2])];

    let w_vec = allocates!(0, 0; Wrapping::from_vec(v));
    assert_eq!(
      (w_vec.as_ptr().cast::<()>(), w_vec.len(), w_vec.capacity()),
      (buf_ptr, 3, cap)
    );
    let v = allocates!(0, 0; Wrapping::into_inner_vec(w_vec));
    let s_vec = allocates!(0, 0; Saturating::from_vec(v));
    let v = allocates!(0, 0; Saturating::into_inner_vec(s_vec));
    let fb_vec = allocates!(0, 0; BoxBits::from_vec(v));
    assert_eq!(
      [
        address(fb_vec[0].as_uint()),
        address(fb_vec[1].as_uint()),
        address(fb_vec[2].as_uint()),
      ],
      elem_addrs
    );
    let v = allocates!(0, 0; BoxBits::into_inner_vec(fb_vec));
    allocates!(0, 4; drop(v));

    // Direct drop in each wrapped `Vec` representation frees every element box and the buffer once.
    let w_raw = black_box(vec![boxed(1), boxed(2), boxed(3)]);
    let w_drop = allocates!(0, 0; Wrapping::from_vec(w_raw));
    allocates!(0, 4; drop(w_drop));
    let s_raw = black_box(vec![boxed_int(-1), boxed_int(2), boxed_int(-3)]);
    let s_drop = allocates!(0, 0; Saturating::from_vec(s_raw));
    allocates!(0, 4; drop(s_drop));
    let mut spare = Vec::with_capacity(6);
    spare.push(boxed(7));
    spare.push(boxed(8));
    let fb_drop = allocates!(0, 0; BoxBits::from_vec(black_box(spare)));
    allocates!(0, 3; drop(fb_drop));

    // `Box<[T]>` of `Box`-backed integers: `[0, 0]` across conversions, `[0, len + 1]` on drop.
    let empty_bs: Box<[Boxed]> = black_box(Box::from([]));
    let w_ebs = allocates!(0, 0; Wrapping::from_boxed_slice(empty_bs));
    let empty_bs = allocates!(0, 0; Wrapping::into_inner_boxed_slice(w_ebs));
    allocates!(0, 0; drop(empty_bs));

    let bs: Box<[Boxed]> = black_box(Box::from([boxed(100), boxed(200), boxed(300)]));
    let bs_ptr = bs.as_ptr().cast::<()>();
    let w_bs = allocates!(0, 0; Wrapping::from_boxed_slice(bs));
    assert_eq!(w_bs.as_ptr().cast::<()>(), bs_ptr);
    let bs = allocates!(0, 0; Wrapping::into_inner_boxed_slice(w_bs));
    let s_bs = allocates!(0, 0; Saturating::from_boxed_slice(bs));
    let bs = allocates!(0, 0; Saturating::into_inner_boxed_slice(s_bs));
    let fb_bs = allocates!(0, 0; BoxBits::from_boxed_slice(bs));
    assert_eq!(fb_bs.as_ptr().cast::<()>(), bs_ptr);
    allocates!(0, 4; drop(fb_bs));

    let w_bs_raw: Box<[BoxedInt]> = black_box(Box::from([boxed_int(-5), boxed_int(6)]));
    let w_bs_int = allocates!(0, 0; Wrapping::from_boxed_slice(w_bs_raw));
    allocates!(0, 3; drop(w_bs_int));
    let s_bs_raw: Box<[BoxedInt]> = black_box(Box::from([boxed_int(-5), boxed_int(6)]));
    let s_bs_int = allocates!(0, 0; Saturating::from_boxed_slice(s_bs_raw));
    allocates!(0, 3; drop(s_bs_int));

    // `Rc<[T]>` of `Box`-backed integers with a second strong owner and a `Weak`: conversions and
    // dropping the first strong owner free nothing, dropping the last strong owner frees the 2
    // inner `Box` allocations, and dropping the `Weak` frees the 1 `RcInner` allocation.
    let rc: Rc<[Boxed]> = black_box(Rc::from([boxed(11), boxed(22)]));
    let rc_ptr = rc.as_ptr().cast::<()>();
    let rc_keep = allocates!(0, 0; Rc::clone(&rc));
    let rc_weak = allocates!(0, 0; Rc::downgrade(&rc));
    let w_rc = allocates!(0, 0; Wrapping::from_rc_slice(rc));
    assert_eq!(w_rc.as_ptr().cast::<()>(), rc_ptr);
    let rc = allocates!(0, 0; Wrapping::into_inner_rc_slice(w_rc));
    let s_rc = allocates!(0, 0; Saturating::from_rc_slice(rc));
    let rc = allocates!(0, 0; Saturating::into_inner_rc_slice(s_rc));
    let fb_rc = allocates!(0, 0; BoxBits::from_rc_slice(rc));
    let rc = allocates!(0, 0; BoxBits::into_inner_rc_slice(fb_rc));
    let fb_rc = allocates!(0, 0; BoxBits::from_rc_slice(rc));
    assert_eq!(fb_rc.as_ptr().cast::<()>(), rc_ptr);
    allocates!(0, 0; drop(rc_keep));
    allocates!(0, 2; drop(fb_rc));
    assert!(rc_weak.upgrade().is_none());
    allocates!(0, 1; drop(rc_weak));

    #[cfg(target_has_atomic = "ptr")]
    {
      let zst_arc: Arc<[ZeroUint]> = black_box(Arc::from([ZeroUint::ZERO, ZeroUint::ZERO]));
      let w_za = allocates!(0, 0; Wrapping::from_arc_slice(zst_arc));
      let zst_arc = allocates!(0, 0; Wrapping::into_inner_arc_slice(w_za));
      let s_za = allocates!(0, 0; Saturating::from_arc_slice(zst_arc));
      let zst_arc = allocates!(0, 0; Saturating::into_inner_arc_slice(s_za));
      let b_za = allocates!(0, 0; ZeroBits::from_arc_slice(zst_arc));
      allocates!(0, 1; drop(b_za));

      let arc: Arc<[Boxed]> = black_box(Arc::from([boxed(33), boxed(44)]));
      let arc_ptr = arc.as_ptr().cast::<()>();
      let arc_keep = allocates!(0, 0; Arc::clone(&arc));
      let arc_weak = allocates!(0, 0; Arc::downgrade(&arc));
      let w_arc = allocates!(0, 0; Wrapping::from_arc_slice(arc));
      assert_eq!(w_arc.as_ptr().cast::<()>(), arc_ptr);
      let arc = allocates!(0, 0; Wrapping::into_inner_arc_slice(w_arc));
      let s_arc = allocates!(0, 0; Saturating::from_arc_slice(arc));
      let arc = allocates!(0, 0; Saturating::into_inner_arc_slice(s_arc));
      let fb_arc = allocates!(0, 0; BoxBits::from_arc_slice(arc));
      let arc = allocates!(0, 0; BoxBits::into_inner_arc_slice(fb_arc));
      let fb_arc = allocates!(0, 0; BoxBits::from_arc_slice(arc));
      assert_eq!(fb_arc.as_ptr().cast::<()>(), arc_ptr);
      allocates!(0, 0; drop(arc_keep));
      allocates!(0, 2; drop(fb_arc));
      assert!(arc_weak.upgrade().is_none());
      allocates!(0, 1; drop(arc_weak));
    }
  }
}

/// Emits the checks of a shared storage, the pointer `$pointer` of four limbs at 256 bits, in the
/// module `$module`. A result is a new allocation, also where a `Box` stores in place, unless it is
/// the allocation of an operand, and an integer that an operation takes gives up its share unless
/// the result is its allocation: the allocation is freed where the integer was its only owner, and
/// kept, with its value, where another owner holds it.
macro_rules! shared_storage {
  ($module:ident, $pointer:ident) => {
    mod $module {
      use super::*;

      /// An unsigned integer of 256 bits in a shared pointer to four limbs.
      type Shared = Uint<U256, $pointer<[u64; 4]>>;

      /// The signed integer of the same width and storage.
      type SharedInt = Int<U256, $pointer<[u64; 4]>>;

      /// The non-zero integer over `Shared`.
      type SharedNonZero = NonZeroUint<U256, $pointer<[u64; 4]>>;

      /// The non-zero integer over `SharedInt`.
      type SharedNonZeroInt = NonZeroInt<U256, $pointer<[u64; 4]>>;

      #[test]
      fn linear_rows_fill_a_fresh_shared_result() {
        linear_results!($pointer);
        let mut a = shared_int(7);
        let witness = a.clone();
        allocates!(1, 0; a.set_bit(255, true));
        assert_ne!(address(&a), address(&witness));
        assert_eq!(witness.to_limbs(), [7, 0, 0, 0]);
        assert!(a.is_negative());
        assert_panics_without_allocating(|| a.set_bit(256, false));
        let swapped = allocates!(1, 0; a.swap_bytes());
        assert_eq!(swapped.to_limbs(), [128, 0, 0, 7 << 56]);
      }

      #[test]
      fn source_rows_fill_a_fresh_shared_result() {
        source_results!($pointer, 1);
        let a = shared_int(-7);
        let witness = a.clone();
        let widened = allocates!(1, 0; Int::<U256, $pointer<[u64; 4]>>::widen_from(&a));
        assert_ne!(address(&widened), address(&a));
        assert_eq!(witness.to_limbs(), [(-7i64) as u64, u64::MAX, u64::MAX, u64::MAX]);
      }

      /// The shared unsigned integer of `value`, with one owner, observed.
      fn shared(value: u64) -> Shared {
        black_box(Shared::from(value))
      }

      /// The shared signed integer of `value`, with one owner, observed.
      fn shared_int(value: i64) -> SharedInt {
        black_box(SharedInt::from(value))
      }

      /// Two shared integers, a larger and a smaller one, each with one owner.
      fn pair() -> (Shared, Shared) {
        (shared(1_000_000), shared(7))
      }

      /// A shared non-zero integer, with one owner.
      fn divisor() -> SharedNonZero {
        black_box(SharedNonZero::new(shared(3)).expect("not zero"))
      }

      /// The largest shared unsigned integer, observed.
      fn largest() -> Shared {
        black_box(<Shared as FixedInteger>::max_value())
      }

      /// The smallest shared signed integer, observed.
      fn smallest() -> SharedInt {
        black_box(<SharedInt as FixedInteger>::min_value())
      }

      /// An operation on references that returns an integer allocates that integer, and nothing
      /// else.
      #[test]
      fn results_are_new_allocations() {
        let (a, b) = pair();
        allocates!(1, 0; &a + &b);
        allocates!(1, 0; &a - &b);
        allocates!(1, 0; &a * &b);
        allocates!(1, 0; &a / &b);
        allocates!(1, 0; &a % &b);
        allocates!(1, 0; &a & &b);
        allocates!(1, 0; &a | &b);
        allocates!(1, 0; &a ^ &b);
        allocates!(1, 0; !&a);
        allocates!(1, 0; &a << 7u32);
        allocates!(1, 0; &a >> 7u32);
        allocates!(1, 0; a.isqrt());
        let dense = black_box(Shared::from_limbs([0xaaaa_aaaa_aaaa_aaaa; 4]));
        allocates!(1 + WORK, WORK; dense.isqrt());
        allocates!(1 + WORK, WORK; dense.nth_root(3));
        assert!(allocates!(0, 0; dense.checked_nth_root(0)).is_none());
        let three = shared(3);
        let maximum = largest();
        assert_eq!(allocates!(WORK, WORK; maximum.ilog10()), 77);
        assert_eq!(allocates!(0, 0; maximum.ilog(&three)), 161);
        assert_eq!(allocates!(0, 0; a.ilog(&three)), 12);
        allocates!(1 + WORK, WORK; a.wrapping_pow(3));
        allocates!(1, 0; a.checked_add(&b));
        allocates!(1, 0; a.wrapping_mul(&b));
        let divisor = divisor();
        allocates!(1, 0; &a / &divisor);
        allocates!(1, 0; &a % &divisor);
        let negative = shared_int(-1_000_000);
        allocates!(1, 0; -&negative);
      }

      /// An operator with an owned operand allocates its result, where a `Box` stores it in that
      /// operand, and frees each operand that it owns alone.
      #[test]
      fn owned_operands_give_up_their_share() {
        let (a, b) = pair();
        allocates!(1, 2; a + b);
        let (a, b) = pair();
        allocates!(1, 1; a + &b);
        let (a, b) = pair();
        allocates!(1, 1; &a - b);
        let (a, b) = pair();
        allocates!(1, 2; a * b);
        let (a, b) = pair();
        allocates!(1, 2; a / b);
        let (a, b) = pair();
        allocates!(1, 1; &a % b);
        let (a, b) = pair();
        allocates!(1, 1; a ^ &b);
        let (a, _) = pair();
        allocates!(1, 1; !a);
        let (a, _) = pair();
        allocates!(1, 1; a << 3u32);
        let (a, _) = pair();
        allocates!(1, 1; a >> 3u32);
        let negative = shared_int(-1_000_000);
        allocates!(1, 1; -negative);

        // By a non-zero divisor.
        let (a, _) = pair();
        let by = divisor();
        allocates!(1, 2; a / by);
        let (a, _) = pair();
        let by = divisor();
        allocates!(1, 1; a % &by);
        let (a, _) = pair();
        let by = divisor();
        allocates!(1, 1; &a / by);

        // An operand that another owner holds too is not freed, and keeps its value where it is.
        let (a, b) = pair();
        let (first, second) = (a.clone(), b.clone());
        let (at_first, at_second) = (address(&first), address(&second));
        let sum = allocates!(1, 0; a + b);
        assert_eq!(sum.to_string(), "1000007");
        assert_eq!((address(&first), address(&second)), (at_first, at_second));
        assert_eq!(first.to_string(), "1000000");
        assert_eq!(second.to_string(), "7");
        assert_ne!(address(&sum), at_first);
        assert_ne!(address(&sum), at_second);
      }

      /// `clone` shares the allocation, `clone_from` takes a share of the source's, and `set_bit`
      /// puts the changed value in a new allocation, which leaves the other owners their value.
      #[test]
      fn shares_and_writes() {
        let (mut a, b) = pair();
        let other = allocates!(0, 0; a.clone());
        assert_eq!(address(&other), address(&a));

        // `a` has another owner: its old allocation stays, with its value.
        allocates!(1, 0; a.set_bit(100, true));
        assert_ne!(address(&other), address(&a));
        assert!(a.bit(100));
        assert!(!other.bit(100));

        // `a` is now the only owner of its allocation, which a second write frees.
        allocates!(1, 1; a.set_bit(101, true));
        assert!(a.bit(100) && a.bit(101));

        // The target gives up its allocation and shares that of the source.
        allocates!(0, 1; a.clone_from(&b));
        assert_eq!(address(&a), address(&b));
      }

      /// `Sum` and `Product` compute on the stack and allocate their result once. The items that
      /// the fold owns alone are freed, and those that another owner holds are kept.
      #[test]
      fn folds_allocate_once() {
        let values = [shared(3), shared(5), shared(7)];
        allocates!(1, 0; values.iter().sum::<Shared>());
        allocates!(1, 0; values.iter().product::<Shared>());
        let sum = allocates!(1, 3; values.into_iter().sum::<Shared>());
        assert_eq!(sum.to_string(), "15");

        let values = [shared(3), shared(5), shared(7)];
        let product = allocates!(1, 3; values.into_iter().product::<Shared>());
        assert_eq!(product.to_string(), "105");

        let values = [shared(3), shared(5), shared(7)];
        let others = values.clone();
        let first = address(&others[0]);
        let sum = allocates!(1, 0; values.into_iter().sum::<Shared>());
        assert_ne!(address(&sum), first);
        assert_eq!(address(&others[0]), first);
        assert_eq!(others[0].to_string(), "3");

        allocates!(1, 0; std::iter::empty::<Shared>().sum::<Shared>());
        allocates!(1, 0; std::iter::empty::<Shared>().product::<Shared>());
        allocates!(1, 0; std::iter::empty::<&Shared>().sum::<Shared>());
        allocates!(1, 0; std::iter::empty::<&Shared>().product::<Shared>());
      }

      /// One result allocation per constructor, plus any temporary parsing block.
      #[test]
      fn construction_allocates_once() {
        allocates!(1, 0; <Shared as FixedInteger>::zero());
        allocates!(1, 0; Shared::default());
        allocates!(1, 0; <Shared as IntegerOne>::one());
        allocates!(1, 0; <Shared as FixedInteger>::min_value());
        allocates!(1, 0; <Shared as FixedInteger>::max_value());
        allocates!(1, 0; <SharedInt as FixedInteger>::min_value());
        allocates!(1, 0; Shared::from(5u64));
        allocates!(1, 0; Shared::checked_cast_from(5u64));
        let parsed =
          allocates!(1 + WORK, WORK; "340282366920938463463374607431768211456".parse::<Shared>());
        assert!(parsed.is_ok());
        let inline = black_box(Inline::from(5u64));
        allocates!(1, 0; Shared::widen_from(&inline));
      }

      /// The pointer moves into an integer and out of it without a copy, an array of limbs is put
      /// in one allocation, and the limbs of an integer that is taken leave its allocation, which
      /// is freed.
      #[test]
      fn pointers_move_and_limbs_are_stored_once() {
        let pointer = black_box($pointer::new([1u64, 2, 3, 4]));
        let limbs = std::ptr::from_ref(&*pointer);
        let integer = allocates!(0, 0; Shared::from(pointer));
        assert_eq!(address(&integer), limbs);
        let pointer = allocates!(0, 0; <$pointer<[u64; 4]>>::from(integer));
        assert_eq!(std::ptr::from_ref(&*pointer), limbs);
        allocates!(1, 0; Shared::from_limbs(*pointer));
        let integer = allocates!(1, 0; Shared::checked_from_limbs(*pointer)).expect("in range");
        allocates!(0, 1; integer.into_limbs());
      }

      /// What reads a value without returning an integer in a heap storage does not allocate.
      #[test]
      fn reads_do_not_allocate() {
        let (a, b) = pair();
        allocates!(0, 0; u64::checked_cast_from(&a));
        allocates!(0, 0; Inline::widen_from(&a));
        allocates!(0, 0; a == b);
        allocates!(0, 0; a < b);
        allocates!(0, 0; a.cmp(&b));
        allocates!(0, 0; a.count_ones());
        allocates!(0, 0; a.leading_zeros());
        allocates!(0, 0; a.bit(3));
      }

      /// The text of a shared integer allocates what the text of its inline twin does.
      #[test]
      fn the_text_allocates_as_for_the_inline_twin() {
        let (a, _) = pair();
        let twin = black_box(Inline::from(1_000_000u64));
        let (inline, expected) = counted(|| twin.to_string());
        let (text, counts) = counted(|| a.to_string());
        assert_eq!((text, counts), (inline, expected));
        let (inline, expected) = counted(|| format!("{twin:x}"));
        let (text, counts) = counted(|| format!("{a:x}"));
        assert_eq!((text, counts), (inline, expected));
      }

      /// The pointer is its own non-zero storage: the conversions between an integer and its
      /// non-zero integer move it, and a row that returns no integer lends it. A cast between the
      /// signs, which a `Box` makes in place, allocates its result.
      #[test]
      fn nonzero_integers_move_and_lend_their_pointer() {
        let (a, b) = pair();
        let nonzero = allocates!(0, 0; SharedNonZero::new(a)).expect("not zero");
        let integer = allocates!(0, 0; nonzero.get());
        let nonzero = allocates!(0, 0; SharedNonZero::try_from(integer)).expect("not zero");
        let signed = allocates!(1, 1; nonzero.cast_signed());
        let nonzero = allocates!(1, 1; signed.cast_unsigned());
        allocates!(0, 0; nonzero.leading_zeros());
        allocates!(0, 0; nonzero.count_ones());
        let other = SharedNonZero::new(b).expect("not zero");
        allocates!(1, 0; nonzero.checked_mul(&other));
        let negative = black_box(SharedNonZeroInt::new(shared_int(-5)).expect("not zero"));
        allocates!(1, 0; negative.unsigned_abs());
        allocates!(1, 0; <SharedNonZero as NonZeroLimits>::min_value());
        allocates!(1, 0; <SharedNonZero as NonZeroLimits>::max_value());
        allocates!(1, 0; <SharedNonZeroInt as NonZeroLimits>::min_value());
      }

      /// A checked method that returns `None` builds no integer, and one that returns `Some`
      /// builds that one, or shares the value of its operand where that is the result.
      #[test]
      fn checked_methods_build_nothing_for_none() {
        let (a, b) = pair();
        let most = largest();
        assert!(allocates!(0, 0; most.checked_add(&b)).is_none());
        assert!(allocates!(0, 0; b.checked_sub(&a)).is_none());
        assert!(allocates!(0, 0; most.checked_mul(&a)).is_none());
        assert!(allocates!(0, 0; a.checked_neg()).is_none());
        assert!(allocates!(WORK, WORK; most.checked_pow(2)).is_none());
        assert!(allocates!(0, 0; a.checked_shl(256)).is_none());
        assert!(allocates!(0, 0; a.checked_shr(256)).is_none());
        assert!(allocates!(1, 0; a.checked_sub(&b)).is_some());
        assert!(allocates!(1, 0; a.checked_lcm(&b)).is_some());
        assert!(allocates!(WORK, WORK; most.checked_lcm(&b)).is_none());
        allocates!(1, 0; a.gcd(&b));
        allocates!(1, 0; a.lcm(&b));
        allocates!(3, 0; a.extended_gcd(&b));
        allocates!(1, 0; a.mul_redc(&b, &most, 1));
        allocates!(1 + WORK, WORK; a.square_redc(&most, 1));
        assert!(allocates!(1, 0; b.inv_ring()).is_some());
        assert!(allocates!(0, 0; a.inv_ring()).is_none());
        assert!(allocates!(1, 0; a.checked_mul_redc(&b, &most, 1)).is_some());
        assert!(allocates!(1 + WORK, WORK; a.checked_square_redc(&most, 1)).is_some());
        assert!(allocates!(0, 0; a.checked_mul_redc(&b, &a, 1)).is_none());
        assert!(allocates!(0, 0; a.checked_mul_redc(&b, &most, 3)).is_none());
        assert!(allocates!(0, 0; a.checked_square_redc(&a, 1)).is_none());
        assert!(allocates!(0, 0; a.checked_square_redc(&most, 3)).is_none());
        let zero = black_box(<Shared as FixedInteger>::zero());
        let wide_a = black_box(Shared::from_limbs([5, 0, 0, 1]));
        let wide_b = black_box(Shared::from_limbs([3, 1, 0, 0]));
        let coprime = black_box(Shared::from_limbs([5, 0, 2, 0]));
        let no_inv = black_box(Shared::from_limbs([3, 0, 6, 0]));
        let mod_odd = black_box(Shared::from_limbs([3, 0, 12, 0]));
        allocates!(1, 0; a.reduce_mod(&b));
        allocates!(1, 0; wide_a.reduce_mod(&b));
        allocates!(1, 0; wide_b.reduce_mod(&wide_a));
        allocates!(1 + WORK, WORK; wide_a.reduce_mod(&wide_b));
        allocates!(1, 0; a.add_mod(&b, &most));
        allocates!(1, 0; a.sub_mod(&b, &most));
        allocates!(1, 0; b.sub_mod(&a, &most));
        allocates!(1, 0; a.neg_mod(&most));
        allocates!(1 + WORK, WORK; wide_a.add_mod(&b, &wide_b));
        allocates!(1 + WORK, WORK; b.add_mod(&wide_a, &wide_b));
        allocates!(1 + WORK, WORK; wide_a.sub_mod(&b, &wide_b));
        allocates!(1 + WORK, WORK; b.sub_mod(&wide_a, &wide_b));
        allocates!(1 + WORK, WORK; wide_a.neg_mod(&wide_b));
        allocates!(1 + WORK, WORK; wide_a.mul_mod(&wide_b, &mod_odd));
        allocates!(1 + WORK, WORK; wide_a.pow_mod(&b, &mod_odd));
        assert!(allocates!(0, 0; wide_a.checked_reduce_mod(&zero)).is_none());
        assert!(allocates!(0, 0; wide_a.checked_add_mod(&wide_b, &zero)).is_none());
        assert!(allocates!(0, 0; wide_a.checked_sub_mod(&wide_b, &zero)).is_none());
        assert!(allocates!(0, 0; wide_a.checked_neg_mod(&zero)).is_none());
        assert!(allocates!(0, 0; wide_a.checked_mul_mod(&wide_b, &zero)).is_none());
        assert!(allocates!(0, 0; wide_a.checked_pow_mod(&b, &zero)).is_none());
        assert!(allocates!(0, 0; wide_a.checked_inv_mod(&zero)).is_none());
        assert!(allocates!(1, 0; a.checked_reduce_mod(&b)).is_some());
        assert!(allocates!(1 + WORK, WORK; wide_a.checked_reduce_mod(&wide_b)).is_some());
        assert!(allocates!(1, 0; a.checked_add_mod(&b, &most)).is_some());
        assert!(allocates!(1, 0; b.checked_sub_mod(&a, &most)).is_some());
        assert!(allocates!(1, 0; a.checked_neg_mod(&most)).is_some());
        assert!(allocates!(1 + WORK, WORK; wide_a.checked_add_mod(&b, &wide_b)).is_some());
        assert!(allocates!(1 + WORK, WORK; wide_a.checked_sub_mod(&b, &wide_b)).is_some());
        assert!(allocates!(1 + WORK, WORK; wide_a.checked_neg_mod(&wide_b)).is_some());
        assert!(allocates!(1 + WORK, WORK; wide_a.checked_mul_mod(&wide_b, &mod_odd)).is_some());
        assert!(allocates!(1 + WORK, WORK; wide_a.checked_pow_mod(&b, &mod_odd)).is_some());
        assert!(allocates!(1 + WORK, WORK; coprime.inv_mod(&mod_odd)).is_some());
        assert!(allocates!(1 + WORK, WORK; coprime.checked_inv_mod(&mod_odd)).is_some());
        assert!(allocates!(WORK, WORK; no_inv.inv_mod(&mod_odd)).is_none());
        assert!(allocates!(WORK, WORK; no_inv.checked_inv_mod(&mod_odd)).is_none());
        let (c, d) = (shared_int(-1_000_000), shared_int(7));
        allocates!(1, 0; c.gcd(&d));
        allocates!(1, 0; c.lcm(&d));
        assert!(allocates!(1, 0; c.checked_lcm(&d)).is_some());
        allocates!(3, 0; c.extended_gcd(&d));
        let least = smallest();
        assert!(allocates!(WORK, WORK; least.checked_lcm(&d)).is_none());
        assert!(allocates!(0, 0; least.checked_abs()).is_none());
        assert!(allocates!(0, 0; least.checked_neg()).is_none());
        let szero = black_box(<SharedInt as FixedInteger>::zero());
        let sexp_neg = shared_int(-5);
        let swide_a = black_box(-SharedInt::from_limbs([5, 0, 0, 1]));
        let swide_b = black_box(-SharedInt::from_limbs([3, 1, 0, 0]));
        let scoprime = black_box(-SharedInt::from_limbs([5, 0, 2, 0]));
        let sno_inv = black_box(-SharedInt::from_limbs([3, 0, 6, 0]));
        let smod_odd = black_box(-SharedInt::from_limbs([3, 0, 12, 0]));
        allocates!(1, 0; c.reduce_mod(&d));
        allocates!(1, 0; swide_a.reduce_mod(&d));
        allocates!(1, 0; swide_b.reduce_mod(&swide_a));
        allocates!(1 + WORK, WORK; swide_a.reduce_mod(&swide_b));
        allocates!(1, 0; c.add_mod(&d, &least));
        allocates!(1, 0; c.sub_mod(&d, &least));
        allocates!(1, 0; c.neg_mod(&least));
        allocates!(1 + WORK, WORK; swide_a.add_mod(&d, &swide_b));
        allocates!(1 + WORK, WORK; d.add_mod(&swide_a, &swide_b));
        allocates!(1 + WORK, WORK; swide_a.sub_mod(&d, &swide_b));
        allocates!(1 + WORK, WORK; d.sub_mod(&swide_a, &swide_b));
        allocates!(1 + WORK, WORK; swide_a.neg_mod(&swide_b));
        allocates!(1, 0; swide_a.mul_mod(&swide_b, &d));
        allocates!(1 + WORK, WORK; swide_a.mul_mod(&swide_b, &smod_odd));
        allocates!(1 + WORK, WORK; scoprime.pow_mod(&d, &smod_odd));
        allocates!(1 + WORK, WORK; scoprime.pow_mod(&sexp_neg, &smod_odd));
        assert!(allocates!(0, 0; swide_a.checked_reduce_mod(&szero)).is_none());
        assert!(allocates!(0, 0; swide_a.checked_add_mod(&swide_b, &szero)).is_none());
        assert!(allocates!(0, 0; swide_a.checked_sub_mod(&swide_b, &szero)).is_none());
        assert!(allocates!(0, 0; swide_a.checked_neg_mod(&szero)).is_none());
        assert!(allocates!(0, 0; swide_a.checked_mul_mod(&swide_b, &szero)).is_none());
        assert!(allocates!(0, 0; swide_a.checked_pow_mod(&sexp_neg, &szero)).is_none());
        assert!(allocates!(0, 0; swide_a.checked_inv_mod(&szero)).is_none());
        assert!(
          allocates!(1 + WORK, WORK; scoprime.checked_pow_mod(&sexp_neg, &smod_odd)).is_some()
        );
        assert!(allocates!(WORK, WORK; sno_inv.checked_pow_mod(&sexp_neg, &smod_odd)).is_none());
        assert!(allocates!(1 + WORK, WORK; scoprime.inv_mod(&smod_odd)).is_some());
        assert!(allocates!(1 + WORK, WORK; scoprime.checked_inv_mod(&smod_odd)).is_some());
        assert!(allocates!(WORK, WORK; sno_inv.inv_mod(&smod_odd)).is_none());
        assert!(allocates!(WORK, WORK; sno_inv.checked_inv_mod(&smod_odd)).is_none());

        // The absolute value of a value that is not negative is that value, which it shares.
        let positive = shared_int(5);
        let same = allocates!(0, 0; positive.checked_abs()).expect("in range");
        assert_eq!(address(&same), address(&positive));
      }

      /// A saturating method that saturates builds its bound, and no wrapped result beside it.
      #[test]
      fn saturating_methods_build_their_bound_alone() {
        let (a, b) = pair();
        let most = largest();
        allocates!(1, 0; most.saturating_add(&b));
        allocates!(1, 0; b.saturating_sub(&a));
        allocates!(1, 0; most.saturating_mul(&a));
        allocates!(1 + WORK, WORK; most.saturating_pow(2));
        let least = smallest();
        let one = shared_int(1);
        let minus_one = shared_int(-1);
        allocates!(1, 0; least.saturating_add(&minus_one));
        allocates!(1, 0; least.saturating_sub(&one));
        allocates!(1, 0; least.saturating_mul(&minus_one));
        allocates!(1, 0; least.saturating_div(&minus_one));
        allocates!(1 + WORK, WORK; least.saturating_pow(3));
        allocates!(1, 0; least.saturating_neg());
        allocates!(1, 0; least.saturating_abs());
      }

      /// The carrying addition and the borrowing subtraction build their result alone, also with
      /// a carry or a borrow to take in, whatever flag they return.
      #[test]
      fn carries_and_borrows_build_one_integer() {
        let (a, b) = pair();
        let most = largest();
        let (_, carry) = allocates!(1, 0; a.carrying_add(&b, true));
        assert!(!carry);
        let (_, carry) = allocates!(1, 0; most.carrying_add(&b, true));
        assert!(carry);
        let (_, borrow) = allocates!(1, 0; a.borrowing_sub(&b, true));
        assert!(!borrow);
        let (_, borrow) = allocates!(1, 0; b.borrowing_sub(&a, true));
        assert!(borrow);
      }

      /// The carrying addition and the borrowing subtraction of `Int` build their result alone,
      /// with a carry or a borrow to take in or without, whether the exact value overflows the
      /// range or not. No result is the value of an operand, which it would share.
      #[test]
      fn signed_carries_and_borrows_build_one_integer() {
        let (a, b) = (shared_int(-1_000_000), shared_int(7));
        let least = smallest();
        let greatest = black_box(<SharedInt as FixedInteger>::max_value());
        let (_, overflow) = allocates!(1, 0; a.carrying_add(&b, true));
        assert!(!overflow);
        let (_, overflow) = allocates!(1, 0; greatest.carrying_add(&b, true));
        assert!(overflow);
        let (_, overflow) = allocates!(1, 0; a.carrying_add(&b, false));
        assert!(!overflow);
        let (_, overflow) = allocates!(1, 0; least.carrying_add(&a, false));
        assert!(overflow);
        let (_, overflow) = allocates!(1, 0; a.borrowing_sub(&b, true));
        assert!(!overflow);
        let (_, overflow) = allocates!(1, 0; least.borrowing_sub(&b, true));
        assert!(overflow);
        let (_, overflow) = allocates!(1, 0; a.borrowing_sub(&b, false));
        assert!(!overflow);
        let (_, overflow) = allocates!(1, 0; greatest.borrowing_sub(&a, false));
        assert!(overflow);
      }

      /// The products with a carry build the two halves that they return, of both signs, and no
      /// half is the value of an operand, which it would share: the low half of a signed product
      /// is the unsigned integer in a pointer of the same kind.
      #[test]
      fn carrying_products_build_both_halves() {
        let (a, b) = pair();
        let halves = allocates!(2, 0; a.carrying_mul(&b, &b));
        assert_eq!(halves, (shared(7_000_007), shared(0)));
        let halves = allocates!(2, 0; a.carrying_mul_add(&b, &b, &a));
        assert_eq!(halves, (shared(8_000_007), shared(0)));
        let (c, d, e) = (shared_int(-1_000_000), shared_int(7), shared_int(-3));
        let (_, high) = allocates!(2, 0; c.carrying_mul(&d, &e));
        assert_eq!(high, shared_int(-1));
        let (_, high) = allocates!(2, 0; c.carrying_mul_add(&d, &e, &d));
        assert_eq!(high, shared_int(-1));
      }

      /// The widening product is in the default storage of its width, which is inline, so it
      /// allocates nothing, of two shared operands, of a shared operand by an inline one and the
      /// reverse, of both signs.
      #[test]
      fn widening_products_allocate_nothing() {
        let (a, b) = pair();
        let twin = black_box(Inline::from(5u64));
        allocates!(0, 0; a.widening_mul(&b));
        allocates!(0, 0; a.widening_mul(&twin));
        allocates!(0, 0; twin.widening_mul(&a));
        let (c, d) = (shared_int(-1_000_000), shared_int(7));
        let signed_twin = black_box(Int::<U256, [u64; 4]>::from(-5i64));
        allocates!(0, 0; c.widening_mul(&d));
        allocates!(0, 0; c.widening_mul(&signed_twin));
        allocates!(0, 0; signed_twin.widening_mul(&c));
      }

      /// The mixed signed and unsigned arithmetic methods build the one integer that they return,
      /// none for `None`, and none before a strict overflow panic.
      #[test]
      fn mixed_arithmetic_builds_only_what_it_returns() {
        mixed_arithmetic_allocations!(
          Shared,
          SharedInt,
          pair(),
          shared_int,
          largest(),
          smallest()
        );
      }

      /// Bit-field extraction builds the one integer that it returns, and allocates nothing before
      /// an out-of-range panic.
      #[test]
      fn bit_fields_build_only_what_they_return() {
        bit_field_allocations!($pointer);
      }

      /// The exact division builds its quotient, and nothing for a division that leaves a
      /// remainder.
      #[test]
      fn exact_division_builds_only_a_quotient() {
        let (a, b) = pair();
        assert!(allocates!(0, 0; a.div_exact(&b)).is_none());
        let by = shared(1_000);
        assert!(allocates!(1, 0; a.div_exact(&by)).is_some());
      }

      /// The casts between the signs and the conversion from a byte order that reverses the bytes
      /// allocate their result, where a `Box` keeps its allocation, and free the integer that they
      /// take where it was the only owner.
      #[test]
      fn casts_and_byte_orders_allocate_their_result() {
        let (a, b) = pair();
        let other = a.clone();
        let signed = allocates!(1, 0; a.cast_signed());
        assert_ne!(address(&signed), address(&other));
        assert_eq!(other.to_string(), "1000000");
        let unsigned = allocates!(1, 1; signed.cast_unsigned());
        assert_eq!(unsigned, other);

        // The largest unsigned value is above every signed one, and saturates.
        let most = largest();
        let signed = allocates!(1, 1; most.saturating_cast_signed());
        assert_eq!(signed, <SharedInt as FixedInteger>::max_value());

        // A negative value saturates to zero.
        let negative = shared_int(-5);
        let unsigned = allocates!(1, 1; negative.saturating_cast_unsigned());
        assert_eq!(unsigned, <Shared as FixedInteger>::zero());

        // One of the two reverses the bytes, on every target, and the other returns its integer.
        let twice = allocates!(1, 1; Shared::from_le(Shared::from_be(b)));
        assert_eq!(twice, shared(7).swap_bytes());

        // The conversions to a byte order borrow their integer: the one that reverses the bytes
        // builds an integer, and the other shares the value.
        allocates!(1, 0; (twice.to_be(), twice.to_le()));
      }

      /// The rows of the non-zero integers build what they return: nothing for `None`, and the
      /// bound alone where they saturate.
      #[test]
      fn nonzero_methods_build_only_what_they_return() {
        let least = black_box(<SharedNonZeroInt as NonZeroLimits>::min_value());
        assert!(allocates!(0, 0; least.checked_neg()).is_none());
        allocates!(1, 0; least.saturating_neg());
        assert!(allocates!(0, 0; least.checked_abs()).is_none());
        allocates!(1, 0; least.saturating_abs());
        allocates!(1, 0; least.unsigned_abs());

        let most = black_box(<SharedNonZero as NonZeroLimits>::max_value());
        let one = shared(1);
        assert!(allocates!(0, 0; most.checked_mul(&most)).is_none());
        allocates!(1, 0; most.saturating_mul(&most));
        assert!(allocates!(WORK, WORK; most.checked_pow(2)).is_none());
        allocates!(1 + WORK, WORK; most.saturating_pow(2));
        assert!(allocates!(0, 0; most.checked_add(&one)).is_none());
        allocates!(1, 0; most.saturating_add(&one));

        // The absolute value of a value that is not negative is that value, which it shares.
        let positive = black_box(SharedNonZeroInt::new(shared_int(5)).expect("not zero"));
        let same = allocates!(0, 0; positive.checked_abs()).expect("in range");
        assert_eq!(address(&same.get()), address(&positive.get()));

        // An operator that takes its non-zero integer allocates its result and gives up its share.
        let (taken, other) = (divisor(), divisor());
        allocates!(1, 1; taken | &other);
        let negative = black_box(SharedNonZeroInt::new(shared_int(-5)).expect("not zero"));
        allocates!(1, 1; -negative);
      }

      /// A conversion that fails on its last check builds no integer.
      #[test]
      fn errors_build_nothing() {
        assert!(allocates!(0, 0; "0".parse::<SharedNonZero>()).is_err());
        assert!(allocates!(1, 0; "5".parse::<SharedNonZero>()).is_ok());
        assert!(allocates!(0, 0; SharedNonZero::checked_cast_from(0u64)).is_none());
        assert!(allocates!(1, 0; SharedNonZero::checked_cast_from(5u64)).is_some());
        assert!(allocates!(0, 0; Shared::exact_from_f64(0.5)).is_err());
        assert!(allocates!(1, 0; Shared::exact_from_f64(5.0)).is_ok());
      }

      /// Converting a shared integer with floats allocates only the integer returned, and nothing
      /// on failure or when converting into a float.
      #[test]
      fn float_bridge_allocates_only_what_it_returns() {
        use karat::{
          RoundingMode,
          aliases::{f16, f128},
        };

        let (x, _) = pair();
        allocates!(0, 0; f128::round_from(&x, RoundingMode::HalfEven));
        allocates!(0, 0; IntegerFloat::to_f128(&x));
        assert!(allocates!(0, 0; Shared::checked_from_float(f16::NAN)).is_none());
        assert!(allocates!(0, 0; Shared::checked_from_float(-1.0f64)).is_none());
        assert!(
          allocates!(0, 0; Shared::round_from_float(f128::INFINITY, RoundingMode::Down)).is_err()
        );
        assert!(allocates!(0, 0; Shared::exact_from_float(0.5f32)).is_err());
        assert!(allocates!(1, 0; Shared::round_from_float(5.5f64, RoundingMode::Up)).is_ok());
        assert!(allocates!(1, 0; Shared::exact_from_float(f16::ONE)).is_ok());
        allocates!(1, 0; Shared::saturating_from_float(f64::INFINITY));
        allocates!(1, 0; Shared::saturating_from_float(f64::NAN));
      }

      /// The casts of the cast traits build their target from the words of their source, also
      /// where both are one type: a cast allocates its target, and a source given by value gives up
      /// its share.
      #[test]
      fn casts_build_their_target() {
        let (a, b) = pair();
        assert!(allocates!(1, 1; Shared::checked_cast_from(a)).is_some());
        assert!(allocates!(1, 0; Shared::checked_cast_from(&b)).is_some());
        let other = b.clone();
        assert!(allocates!(1, 0; SharedInt::checked_cast_from(b)).is_some());
        assert_eq!(other.to_string(), "7");
      }

      /// A constructor from digits builds the integer that it returns and nothing for `None`, and
      /// the iterator of the digits owns one private copy.
      #[test]
      fn digits_are_read_into_the_integer_alone() {
        reads_digits!(Shared, 1);
      }

      /// Each writer allocates its result once, plus any temporary working space.
      #[cfg(any(feature = "std", feature = "alloc"))]
      #[test]
      fn vectors_and_texts_are_allocated_once() {
        writes_vectors_and_text!(Shared, SharedInt, SharedNonZero, SharedNonZeroInt, WORK);
      }

      /// `Wrapping` and `Saturating` over a shared pointer allocate their result once, release any
      /// sole-owned operand share, keep shared allocations with other owners untouched, and
      /// allocate nothing before a division or remainder panic.
      #[test]
      fn wrappers_obey_the_shared_allocation_contract() {
        let (a, b) = pair();
        let (wa, wb) = (Wrapping(a), Wrapping(b));
        allocates!(1, 0; &wa + &wb);
        allocates!(1, 0; &wa - &wb);
        allocates!(1, 0; &wa * &wb);
        allocates!(1, 0; &wa / &wb);
        allocates!(1, 0; &wa % &wb);
        allocates!(1, 0; &wa & &wb);
        allocates!(1, 0; -&wa);
        allocates!(1, 0; !&wa);
        allocates!(1, 0; &wa << 7u32);
        allocates!(1 + WORK, WORK; wa.pow(3));

        let (smost, sb) = (Saturating(largest()), Saturating(shared(7)));
        allocates!(1, 0; &smost + &sb);
        allocates!(1, 0; &sb - &smost);
        allocates!(1, 0; &smost * &sb);
        allocates!(1, 0; &smost / &sb);
        allocates!(1, 0; &smost % &sb);

        // Owned operands release their sole share (`(1, 2)` or `(1, 1)`), and keep it when another
        // clone exists.
        let (a1, b1) = pair();
        allocates!(1, 2; Wrapping(a1) + Wrapping(b1));
        let (a2, b2) = pair();
        let keep = black_box(a2.clone());
        allocates!(1, 1; Wrapping(a2) + Wrapping(b2));
        assert_eq!(keep, shared(1_000_000));
        let (a3, b3) = pair();
        let wb3 = Wrapping(b3);
        allocates!(1, 1; Wrapping(a3) + &wb3);
        let (a4, b4) = pair();
        let wa4 = Wrapping(a4);
        allocates!(1, 1; &wa4 + Wrapping(b4));
        let a5 = shared(42);
        allocates!(1, 1; -Wrapping(a5));
        let least = smallest();
        allocates!(1, 1; -Saturating(least));

        // Byte order on shared wrappers: one direction is identity (`0, 0`) and one reverses
        // (`1, 1`), so composing both allocates `(1, 1)`.
        let wb_order = Wrapping(shared(7));
        let round = allocates!(1, 1; Wrapping::from_le(Wrapping::from_be(wb_order)));
        allocates!(1, 0; (round.to_be(), round.to_le()));

        // `Sum` and `Product`.
        let w_items = [Wrapping(shared(3)), Wrapping(shared(5)), Wrapping(shared(7))];
        allocates!(1, 0; w_items.iter().sum::<Wrapping<Shared>>());
        allocates!(1, 0; w_items.iter().product::<Wrapping<Shared>>());
        allocates!(1, 3; w_items.into_iter().sum::<Wrapping<Shared>>());
        let s_items = [Saturating(largest()), Saturating(shared(5)), Saturating(shared(7))];
        allocates!(1, 3; s_items.into_iter().product::<Saturating<Shared>>());
        allocates!(1, 0; std::iter::empty::<Wrapping<Shared>>().sum::<Wrapping<Shared>>());
        allocates!(1, 0; std::iter::empty::<Saturating<Shared>>().product::<Saturating<Shared>>());

        // Zero allocations before panicking.
        let wz = Wrapping(shared(0));
        let sz = Saturating(shared(0));
        assert_panics_without_allocating(|| &wa / &wz);
        assert_panics_without_allocating(|| &wa % &wz);
        assert_panics_without_allocating(|| &smost / &sz);
        assert_panics_without_allocating(|| &smost % &sz);
        let sleast = Saturating(smallest());
        let sm1 = Saturating(shared_int(-1));
        assert_panics_without_allocating(|| &sleast % &sm1);
      }

      /// `FixedBits` over a shared pointer allocates each result once, shares on `clone` and
      /// `clone_from`, releases sole-owned operand shares while leaving other owners untouched,
      /// and allocates nothing on parse/checked failures or before panics.
      #[test]
      fn fixed_bits_obeys_the_shared_allocation_contract() {
        type SharedBits = FixedBits<U256, $pointer<[u64; 4]>>;
        type PartialSharedBits = FixedBits<U12, $pointer<[u64; 1]>>;

        let (raw_a, raw_b) = pair();
        let addr_a = address(&raw_a);
        let a = allocates!(0, 0; SharedBits::from_uint(raw_a));
        assert_eq!(address(a.as_uint()), addr_a);
        let b = allocates!(0, 0; SharedBits::from_uint(raw_b));

        allocates!(1, 0; &a & &b);
        allocates!(1, 0; &a | &b);
        allocates!(1, 0; &a ^ &b);
        allocates!(1, 0; !&a);
        allocates!(1, 0; &a << 7u32);
        allocates!(1, 0; &a >> 7u32);
        allocates!(1, 0; &a << 300u32);
        allocates!(1, 0; &a >> 300u32);
        allocates!(1, 0; a.reverse_bits());
        allocates!(1, 0; a.rotate_left(9));
        allocates!(1, 0; a.swap_bytes());
        allocates!(1, 0; SharedBits::default());

        // `clone`, `set_bit` copy-on-write, and `clone_from`.
        let mut copy = allocates!(0, 0; a.clone());
        assert_eq!(address(copy.as_uint()), address(a.as_uint()));
        allocates!(1, 0; copy.set_bit(100, true));
        assert_ne!(address(copy.as_uint()), address(a.as_uint()));
        assert!(copy.bit(100) && !a.bit(100));
        allocates!(1, 1; copy.set_bit(101, true));
        allocates!(0, 1; copy.clone_from(&b));
        assert_eq!(address(copy.as_uint()), address(b.as_uint()));

        // Owned operands release sole shares (`(1, 2)` or `(1, 1)`) and preserve shared ones.
        let (x1, y1) = (SharedBits::from_uint(shared(15)), SharedBits::from_uint(shared(7)));
        allocates!(1, 2; x1 & y1);
        let (x2, y2) = (SharedBits::from_uint(shared(15)), SharedBits::from_uint(shared(7)));
        let keep = black_box(x2.clone());
        allocates!(1, 1; x2 | y2);
        assert_eq!(keep, SharedBits::from_uint(shared(15)));
        let x3 = SharedBits::from_uint(shared(15));
        allocates!(1, 1; x3 << 5u32);
        let x4 = SharedBits::from_uint(shared(15));
        allocates!(1, 1; x4 >> 300u32);
        let x5 = SharedBits::from_uint(shared(15));
        allocates!(1, 1; !x5);

        // Parse/checked errors and panics allocate nothing.
        assert!(allocates!(0, 0; "dead".parse::<SharedBits>()).is_err());
        assert!(allocates!(0, 0; "0x1000".parse::<PartialSharedBits>()).is_err());
        assert!(allocates!(1, 0; "0x0fff".parse::<PartialSharedBits>()).is_ok());
        assert!(allocates!(0, 0; PartialSharedBits::checked_from_be_bytes([0x1f, 0xff])).is_none());

        #[cfg(any(feature = "std", feature = "alloc"))]
        {
          allocates!(1, 0; a.to_be_bytes_vec());
          allocates!(1, 0; a.to_le_bytes_vec());
        }

        assert_panics_without_allocating(|| {
          let mut t = a.clone();
          t.set_bit(256, true);
        });
        assert_panics_without_allocating(|| a.byte(32));
        assert_panics_without_allocating(|| {
          let mut short = [0u8; 31];
          a.copy_be_bytes_to(&mut short);
        });
        assert_panics_without_allocating(|| {
          let mut short = [0u8; 31];
          a.copy_le_bytes_to(&mut short);
        });
      }
    }
  };
}

#[cfg(any(feature = "std", feature = "alloc"))]
shared_storage!(rc, Rc);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
shared_storage!(arc, Arc);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
shared_storage!(triomphe_arc, TriompheArc);

/// The checks that the decimals over every heap storage share, at 256 bits: the operations whose
/// counts do not depend on the pointer.
///
/// A decimal over a heap storage computes in its inline twin, the decimal over `Int<U256, [u64;
/// 4]>`, and builds its storage once, for the value that it returns, after every check: nothing
/// for `None` or an error, and nothing before a panic. Here the decimals differ from the integers
/// above: a decimal stores the twin that it computed and does not compare it with the value that
/// it had, so in a shared storage too a result that equals an operand is a new allocation, and
/// never a share of the operand.
macro_rules! heap_decimal {
  ($pointer:ident) => {
    use std::{
      fmt::{self, Write as _},
      hash::{DefaultHasher, Hash, Hasher},
      num::NonZero,
    };

    use karat::{
      Decimal, RoundingMode, Scaled,
      aliases::{f16, f128},
      traits::{BinaryFloat, DecimalFloat, DecimalOne, FixedDecimal, SignedFixedDecimal},
      typenum::{U8, U10, U18, U58, U60, U320},
    };

    /// A signed decimal of 58 integral and 18 fraction digits over a heap storage of 256 bits.
    type Heap = Decimal<U58, U18, Int<U256, $pointer<[u64; 4]>>>;

    /// A decimal of two integral digits more over a heap storage of 320 bits: a wider target.
    type Wider = Decimal<U60, U18, Int<U320, $pointer<[u64; 5]>>>;

    /// A decimal of 10 integral and 8 fraction digits over the same heap storage as `Heap`.
    type HeapNarrow = Decimal<U10, U8, Int<U256, $pointer<[u64; 4]>>>;

    /// The inline twin of `Heap`.
    type Twin = Decimal<U58, U18, Int<U256, [u64; 4]>>;

    /// An inline decimal too narrow for the largest values of `Heap`.
    type Narrow = Decimal<U10, U8, i64>;

    /// A writer that keeps nothing, so that a format allocates only what the decimal allocates.
    struct Sink;

    impl fmt::Write for Sink {
      fn write_str(&mut self, _: &str) -> fmt::Result {
        Ok(())
      }
    }

    /// The decimal of `text`, with one owner, observed.
    fn heap(text: &str) -> Heap {
      black_box(text.parse().expect("a value of the type"))
    }

    /// Two decimals, a positive and a negative one, each with one owner.
    fn pair() -> (Heap, Heap) {
      (heap("1234.5"), heap("-0.25"))
    }

    /// The largest decimal of the type, observed.
    fn largest() -> Heap {
      black_box(<Heap as FixedDecimal>::max_value())
    }

    /// The `Scaled` over `Heap` of `text`, with one owner, observed.
    fn scaled(text: &str) -> Scaled<Heap> {
      black_box(text.parse().expect("a value of the type"))
    }

    /// Reading a decimal allocates nothing: its twin, its predicates and counts, a comparison, a
    /// hash, a format into a sink, its floats, and the exact product, which is inline.
    #[test]
    fn decimal_reads_allocate_nothing() {
      let (a, b) = pair();
      allocates!(0, 0; a.as_repr());
      allocates!(0, 0; a.to_inline());
      allocates!(0, 0; a.is_zero());
      allocates!(0, 0; a.is_positive());
      allocates!(0, 0; b.is_negative());
      allocates!(0, 0; a.is_integer());
      allocates!(0, 0; a.is_multiple_of(&b));
      allocates!(0, 0; a.significant_digits());
      allocates!(0, 0; a.fraction_digits());
      allocates!(0, 0; a.order_of_magnitude());
      allocates!(0, 0; a == b);
      allocates!(0, 0; a.cmp(&b));
      allocates!(0, 0; {
        let mut hasher = DefaultHasher::new();
        a.hash(&mut hasher);
        hasher.finish()
      });
      allocates!(0, 0; write!(Sink, "{a} {b:e} {a:E} {b:?}")).expect("a sink never fails");
      allocates!(0, 0; a.to_f64());
      allocates!(0, 0; a.to_f32());
      allocates!(0, 0; a.to_f128());
      allocates!(0, 0; f16::round_from(&a, RoundingMode::HalfEven));
      allocates!(0, 0; f128::round_from(&a, RoundingMode::HalfEven));
      allocates!(0, 0; f64::round_from(&a, RoundingMode::HalfEven));
      allocates!(0, 0; a.widening_mul(&b));
    }

    /// `into_repr` and `from_repr` in range move the storage, and `from_repr` out of range drops the
    /// storage that it was given: the largest value of the storage, and `10^DIGITS` and
    /// `-10^DIGITS`, the first coefficients beyond the limits of the type.
    #[test]
    fn decimal_storages_move() {
      let (a, _) = pair();
      let repr = allocates!(0, 0; a.into_repr());
      allocates!(0, 0; Heap::from_repr(repr)).expect("in range");
      let beyond = black_box(<Int<U256, $pointer<[u64; 4]>> as FixedInteger>::max_value());
      assert!(allocates!(0, 1; Heap::from_repr(beyond)).is_none());
      let one = Int::<U256, [u64; 4]>::ONE;
      for coefficient in [Twin::MAX.into_repr() + one, Twin::MIN.into_repr() - one] {
        let limbs = coefficient.into_limbs();
        let storage = black_box(<Int<U256, $pointer<[u64; 4]>> as FromLimbs>::from_limbs(limbs));
        assert!(allocates!(0, 1; Heap::from_repr(storage)).is_none());
      }
    }

    /// A constructor allocates the decimal that it returns, and nothing for an error.
    #[test]
    fn decimal_builders_allocate_their_result() {
      allocates!(1, 0; Heap::from_inline(Twin::ZERO));
      allocates!(1, 0; <Heap as FixedDecimal>::zero());
      allocates!(1, 0; <Heap as FixedDecimal>::max_value());
      allocates!(1, 0; <Heap as FixedDecimal>::min_value());
      allocates!(1, 0; <Heap as DecimalOne>::one());
      allocates!(1, 0; Heap::default());
      allocates!(1, 0; "1234.5".parse::<Heap>()).expect("a value of the type");
      assert!(allocates!(0, 0; "12x".parse::<Heap>()).is_err());
      let mode = RoundingMode::HalfEven;
      allocates!(1, 0; Heap::round_from_f64(1.5, mode)).expect("in range");
      allocates!(1, 0; Heap::round_from_f32(1.5, mode)).expect("in range");
      allocates!(1, 0; Heap::round_from_float(f16::from_f64(0.5), mode)).expect("in range");
      allocates!(1, 0; Heap::round_from_float(f128::from_f64(0.5), mode)).expect("in range");
      allocates!(1, 0; Heap::shortest_from_f64(1.5, mode)).expect("in range");
      allocates!(1, 0; Heap::shortest_from_f32(1.5, mode)).expect("in range");
      allocates!(1, 0; Heap::shortest_from_float(f16::from_f64(0.5), mode)).expect("in range");
      allocates!(1, 0; Heap::shortest_from_float(f128::from_f64(0.5), mode)).expect("in range");
      // The trait's readings of the shortest text, beside the inherent ones of every storage.
      allocates!(1, 0; <Heap as DecimalFloat>::shortest_from_f64(1.5, mode)).expect("in range");
      allocates!(1, 0; <Heap as DecimalFloat>::shortest_from_f32(1.5, mode)).expect("in range");
      allocates!(1, 0; <Heap as DecimalFloat>::shortest_from_float(f16::from_f64(0.5), mode))
        .expect("in range");
      assert!(allocates!(0, 0; Heap::round_from_f64(f64::NAN, mode)).is_err());
      assert!(allocates!(0, 0; Heap::round_from_f32(f32::INFINITY, mode)).is_err());
      assert!(allocates!(0, 0; Heap::round_from_float(f16::NAN, mode)).is_err());
      assert!(allocates!(0, 0; Heap::round_from_float(f128::INFINITY, mode)).is_err());
      assert!(allocates!(0, 0; Heap::round_from_float(f128::MAX, mode)).is_err());
      assert!(allocates!(0, 0; Heap::round_from_float(f128::MIN, mode)).is_err());
      assert!(allocates!(0, 0; Heap::shortest_from_float(f16::NAN, mode)).is_err());
      assert!(allocates!(0, 0; Heap::shortest_from_float(f128::INFINITY, mode)).is_err());
      assert!(allocates!(0, 0; Heap::shortest_from_float(f128::MAX, mode)).is_err());
      assert!(allocates!(0, 0; Heap::shortest_from_float(f128::MIN, mode)).is_err());
      assert!(
        allocates!(0, 0; <Heap as DecimalFloat>::shortest_from_float(f128::MAX, mode)).is_err()
      );
      // A finite value above the range: the twin reads it, and refuses it.
      assert!(allocates!(0, 0; Heap::round_from_f64(1e300, mode)).is_err());
      assert!(allocates!(0, 0; Heap::shortest_from_f64(1e300, mode)).is_err());
      assert!(allocates!(0, 0; <Heap as DecimalFloat>::shortest_from_f64(1e300, mode)).is_err());
      // Every finite `f32` is below `10^39`, which 58 integral digits hold: only a value that is
      // not finite fails here, and a finite one above the ten integral digits of `HeapNarrow`.
      assert!(allocates!(0, 0; Heap::shortest_from_f32(f32::NEG_INFINITY, mode)).is_err());
      assert!(allocates!(0, 0; HeapNarrow::round_from_f32(1e38, mode)).is_err());
      assert!(allocates!(0, 0; HeapNarrow::shortest_from_f32(1e38, mode)).is_err());
      assert!(
        allocates!(0, 0; <HeapNarrow as DecimalFloat>::shortest_from_f32(1e38, mode)).is_err()
      );
    }

    /// `Deserialize` allocates the decimal, here with a deserializer that lends the string, and
    /// `Serialize` nothing, with a serializer whose `collect_str` does not allocate: the text of
    /// a `Scaled` whose scale is above its fraction digits goes through `collect_str`.
    #[cfg(feature = "serde")]
    #[test]
    fn decimal_serde_allocates_the_value_that_it_reads() {
      allocates!(1, 0; serde_json::from_str::<Heap>("\"1234.5\"")).expect("a value of the type");
      let (a, _) = pair();
      let mut buffer = [0u8; 512];
      allocates!(0, 0; postcard::to_slice(&a, &mut buffer).map(|bytes| bytes.len()))
        .expect("the buffer holds the text");
      let below = Scaled::new(a, 3);
      allocates!(0, 0; postcard::to_slice(&below, &mut buffer).map(|bytes| bytes.len()))
        .expect("the buffer holds the text");
      let above = Scaled::new(heap("1.5"), 30);
      allocates!(0, 0; postcard::to_slice(&above, &mut buffer).map(|bytes| bytes.len()))
        .expect("the buffer holds the text");
    }

    /// A generated decimal is one allocation.
    #[cfg(feature = "arbitrary")]
    #[test]
    fn decimal_generation_allocates_the_value() {
      let bytes = [0x5a; 64];
      allocates!(1, 0; <Heap as arbitrary::Arbitrary>::arbitrary(
        &mut arbitrary::Unstructured::new(&bytes)
      ))
      .expect("enough bytes");
    }

    /// A checked or fallible method allocates the decimal that it returns, and nothing for `None`
    /// or an error.
    #[test]
    fn decimal_fallible_methods_allocate_their_result() {
      let (a, b) = pair();
      let big = largest();
      let zero = heap("0");
      let mode = RoundingMode::HalfEven;
      allocates!(1, 0; a.checked_add(&b)).expect("in range");
      allocates!(1, 0; a.checked_sub(&b)).expect("in range");
      allocates!(1, 0; a.checked_rem(&b)).expect("not zero");
      assert!(allocates!(0, 0; big.checked_add(&a)).is_none());
      assert!(allocates!(0, 0; big.checked_sub(&b)).is_none());
      assert!(allocates!(0, 0; a.checked_rem(&zero)).is_none());
      let step = heap("0.5");
      allocates!(1, 0; a.quantize(&step, mode)).expect("in range");
      assert!(allocates!(0, 0; big.quantize(&step, RoundingMode::Up)).is_err());
      allocates!(1, 0; a.floor()).expect("in range");
      allocates!(1, 0; a.ceil()).expect("in range");
      assert!(allocates!(0, 0; big.ceil()).is_err());
      let digits = NonZero::new(3).expect("not zero");
      allocates!(1, 0; a.round_significant(digits, mode)).expect("in range");
      let one = NonZero::new(1).expect("not zero");
      assert!(allocates!(0, 0; big.round_significant(one, RoundingMode::Up)).is_err());
    }

    /// An infallible method allocates the decimal that it returns, also where its value is that of
    /// the operand.
    #[test]
    fn decimal_methods_allocate_their_result() {
      let (a, b) = pair();
      let big = largest();
      let whole = heap("12");
      let positive = heap("5");
      allocates!(1, 0; a.saturating_add(&b));
      allocates!(1, 0; big.saturating_add(&a));
      allocates!(1, 0; a.saturating_sub(&b));
      allocates!(1, 0; a.trunc());
      allocates!(1, 0; whole.trunc());
      allocates!(1, 0; a.fract());
      allocates!(1, 0; SignedFixedDecimal::neg(&a));
      allocates!(1, 0; SignedFixedDecimal::abs(&b));
      allocates!(1, 0; SignedFixedDecimal::abs(&positive));
      allocates!(1, 0; &a + &b);
      allocates!(1, 0; &a - &b);
    }

    /// A change of type allocates the target where it is a heap decimal, and frees the source
    /// that it takes where that is one.
    #[test]
    fn decimal_changes_of_type_allocate_the_target() {
      let mode = RoundingMode::HalfEven;
      let (a, _) = pair();
      let _: Wider = allocates!(1, 1; a.widen());
      let (a, _) = pair();
      let _: Wider = allocates!(1, 1; a.try_convert()).expect("fits");
      let (a, _) = pair();
      let _: Wider = allocates!(1, 1; a.round_to(mode)).expect("fits");
      let big = largest();
      let failed: Result<HeapNarrow, _> = allocates!(0, 1; big.try_convert());
      assert!(failed.is_err());
      let big = largest();
      let failed: Result<HeapNarrow, _> = allocates!(0, 1; big.round_to(mode));
      assert!(failed.is_err());
      let (a, _) = pair();
      let _: Narrow = allocates!(0, 1; a.try_convert()).expect("fits");
      let (a, _) = pair();
      let _: Narrow = allocates!(0, 1; a.round_to(mode)).expect("fits");
      let inline: Narrow = black_box("1234.5".parse().expect("a value of the type"));
      let _: Heap = allocates!(1, 0; inline.widen());
      let _: Heap = allocates!(1, 0; inline.try_convert()).expect("fits");
    }

    /// `div_round` allocates the quotient where it is a heap decimal, and nothing for an error or
    /// for an inline quotient.
    #[test]
    fn decimal_quotients_allocate_their_result() {
      let mode = RoundingMode::HalfEven;
      let (a, b) = pair();
      let zero = heap("0");
      allocates!(1, 0; a.div_round::<U58, U18, Int<U256, $pointer<[u64; 4]>>, _, _, _>(&b, mode))
        .expect("in range");
      assert!(
        allocates!(0, 0; a.div_round::<U58, U18, Int<U256, $pointer<[u64; 4]>>, _, _, _>(&zero, mode))
          .is_err()
      );
      allocates!(0, 0; a.div_round::<U58, U18, Int<U256, [u64; 4]>, _, _, _>(&b, mode))
        .expect("in range");
      // The quotient of the largest value by -0.25 is beyond the ten integral digits of
      // `HeapNarrow`: it is computed, and refused.
      let big = largest();
      let failed: Result<HeapNarrow, _> = allocates!(0, 0; big.div_round(&b, mode));
      assert!(failed.is_err());
    }

    /// A `Scaled` over a heap decimal allocates as its decimal, but for its sums of values, which
    /// fold in the inline twin and free every value.
    #[test]
    fn scaled_heap_decimals_allocate_as_their_decimal() {
      let s = scaled("1234.50");
      let t = scaled("-0.250");
      allocates!(1, 0; "1234.50".parse::<Scaled<Heap>>()).expect("a value of the type");
      allocates!(1, 0; s.checked_add(&t)).expect("in range");
      allocates!(1, 0; &s + &t);
      let values = [scaled("1"), scaled("2.0"), scaled("3.00")];
      allocates!(1, 3; values.into_iter().sum::<Scaled<Heap>>());
      allocates!(1, 0; [&s, &t, &s].into_iter().sum::<Scaled<Heap>>());
    }

    /// The forms of `karat::db`: writing one allocates the `Vec` alone that it returns, and reading
    /// one the decimal alone that it returns. An error allocates nothing, but for another spelling
    /// of a decimal, which is built, compared and dropped.
    #[test]
    fn decimal_stored_forms_allocate_what_they_return() {
      use karat::db::{CanonicalText, OrderedBytes};

      let stored = OrderedBytes(heap("1234.5"));
      let mut bytes = [0; OrderedBytes::<Heap>::BYTES];
      allocates!(0, 0; stored.copy_bytes_to(&mut bytes));
      #[cfg(any(feature = "std", feature = "alloc"))]
      allocates!(1, 0; stored.to_bytes_vec());
      let read = OrderedBytes::<Heap>::try_from_slice;
      allocates!(1, 0; read(&bytes)).expect("the bytes of a value");
      assert!(allocates!(0, 0; read(&bytes[1..])).is_err());
      // 17 fraction digits, and the largest coefficient of the bytes.
      bytes[1] = 17;
      assert!(allocates!(0, 0; read(&bytes)).is_err());
      bytes = [0xff; OrderedBytes::<Heap>::BYTES];
      bytes[..2].copy_from_slice(&[0, 18]);
      assert!(allocates!(0, 0; read(&bytes)).is_err());

      let stored = CanonicalText(heap("1234.5"));
      allocates!(0, 0; write!(Sink, "{stored}")).expect("a sink never fails");
      let read = |text: &str| text.parse::<CanonicalText<Heap>>();
      allocates!(1, 0; read("1234.5")).expect("the text of a value");
      assert!(allocates!(1, 1; read("1234.50")).is_err());
      assert!(allocates!(0, 0; read("12x")).is_err());
      assert!(allocates!(0, 0; read("1e58")).is_err());
    }
  };
}

/// The decimals over a `Box`, which holds its coefficient in place: an operator, a sum or an
/// assignment that takes its decimal by value stores the result in that allocation.
#[cfg(any(feature = "std", feature = "alloc"))]
mod boxed_decimal {
  use super::*;

  heap_decimal!(Box);

  /// An operator with an owned operand stores its result in the allocation of that operand, the
  /// left one of two, and frees the other operand that it owns.
  #[test]
  fn decimal_operators_with_an_owned_operand_reuse_its_allocation() {
    let (a, b) = pair();
    allocates!(0, 1; a + b);
    let (a, b) = pair();
    allocates!(0, 1; a - b);
    let (a, b) = pair();
    allocates!(0, 0; a + &b);
    let (a, b) = pair();
    allocates!(0, 0; a - &b);
    let (a, b) = pair();
    allocates!(0, 0; &a + b);
    let (a, b) = pair();
    allocates!(0, 0; &a - b);
    let (a, _) = pair();
    allocates!(0, 0; -a);
    let (mut a, b) = pair();
    allocates!(0, 1; a += b);
    let (mut a, b) = pair();
    allocates!(0, 0; a += &b);
    let (mut a, b) = pair();
    allocates!(0, 1; a -= b);
    let (mut a, b) = pair();
    allocates!(0, 0; a -= &b);
  }

  /// A sum of values stores the total in the first value and frees the others; a sum of
  /// references, or of nothing, allocates the total.
  #[test]
  fn decimal_sums_reuse_the_first_value() {
    let values = [heap("1"), heap("2"), heap("3")];
    allocates!(0, 2; values.into_iter().sum::<Heap>());
    let one = [heap("1")];
    allocates!(0, 0; one.into_iter().sum::<Heap>());
    allocates!(1, 0; std::iter::empty::<Heap>().sum::<Heap>());
    let (a, b) = pair();
    allocates!(1, 0; [&a, &b, &a].into_iter().sum::<Heap>());
    allocates!(1, 0; std::iter::empty::<&Heap>().sum::<Heap>());
  }

  /// A clone allocates its value; `clone_from` writes into the allocation that it has.
  #[test]
  fn decimal_clones_copy_the_value() {
    let (a, mut b) = pair();
    allocates!(1, 0; a.clone());
    allocates!(0, 0; b.clone_from(&a));
    let s = scaled("1.50");
    allocates!(1, 0; s.clone());
    let mut t = scaled("2.5");
    allocates!(0, 0; t.clone_from(&s));
  }

  /// A `Scaled` over a boxed decimal stores as its decimal: its operator with owned operands
  /// keeps the left allocation, one with an owned operand keeps the allocation of that operand,
  /// and its assignment by reference writes in place.
  #[test]
  fn scaled_boxed_decimals_store_in_place() {
    let s = scaled("1234.50");
    let t = scaled("-0.250");
    allocates!(0, 1; s + t);
    let s = scaled("1234.50");
    let t = scaled("-0.250");
    allocates!(0, 0; s + &t);
    let s = scaled("1234.50");
    let t = scaled("-0.250");
    allocates!(0, 0; &s + t);
    let mut s = scaled("1234.50");
    let t = scaled("-0.250");
    allocates!(0, 0; s += &t);
  }
}

/// The checks of the decimals over the shared pointer `$pointer`, in the module `$module`. A shared
/// pointer never writes the coefficient that it holds: every result is a new allocation, the
/// operands that an operation takes give up their shares, which frees an allocation where the
/// decimal was its only owner, and a clone shares.
macro_rules! shared_decimal {
  ($module:ident, $pointer:ident) => {
    mod $module {
      use super::*;

      heap_decimal!($pointer);

      /// An operator with an owned operand allocates its result and gives up the shares of the
      /// operands that it takes; with a second owner of an operand, that allocation stays.
      #[test]
      fn decimal_operators_with_an_owned_operand_allocate_their_result() {
        let (a, b) = pair();
        allocates!(1, 2; a + b);
        let (a, b) = pair();
        allocates!(1, 2; a - b);
        let (a, b) = pair();
        allocates!(1, 1; a + &b);
        let (a, b) = pair();
        allocates!(1, 1; a - &b);
        let (a, b) = pair();
        allocates!(1, 1; &a + b);
        let (a, b) = pair();
        allocates!(1, 1; &a - b);
        let (a, _) = pair();
        allocates!(1, 1; -a);
        let (a, b) = pair();
        let _owner = black_box(a.clone());
        allocates!(1, 1; a + b);
      }

      /// A sum allocates its total and gives up the shares of the values that it takes.
      #[test]
      fn decimal_sums_allocate_their_total() {
        let values = [heap("1"), heap("2"), heap("3")];
        allocates!(1, 3; values.into_iter().sum::<Heap>());
        let one = [heap("1")];
        allocates!(1, 1; one.into_iter().sum::<Heap>());
        allocates!(1, 0; std::iter::empty::<Heap>().sum::<Heap>());
        let (a, b) = pair();
        allocates!(1, 0; [&a, &b, &a].into_iter().sum::<Heap>());
        allocates!(1, 0; std::iter::empty::<&Heap>().sum::<Heap>());
      }

      /// A clone shares the allocation; `clone_from` gives up the share that it had.
      #[test]
      fn decimal_clones_share_the_value() {
        let (a, mut b) = pair();
        allocates!(0, 0; a.clone());
        allocates!(0, 1; b.clone_from(&a));
        let s = scaled("1.50");
        allocates!(0, 0; s.clone());
        let mut t = scaled("2.5");
        allocates!(0, 1; t.clone_from(&s));
      }

      /// A `Scaled` over a shared decimal allocates as its decimal: its result is a new allocation,
      /// and the operands that it takes give up their shares.
      #[test]
      fn scaled_shared_decimals_allocate_their_result() {
        let s = scaled("1234.50");
        let t = scaled("-0.250");
        allocates!(1, 2; s + t);
        let s = scaled("1234.50");
        let t = scaled("-0.250");
        allocates!(1, 1; s + &t);
        let s = scaled("1234.50");
        let t = scaled("-0.250");
        allocates!(1, 1; &s + t);
      }
    }
  };
}

#[cfg(any(feature = "std", feature = "alloc"))]
shared_decimal!(rc_decimal, Rc);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
shared_decimal!(arc_decimal, Arc);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
shared_decimal!(triomphe_arc_decimal, TriompheArc);

/// Formatting a `Float` into a sink allocates nothing across all four text forms, shortest and
/// with a precision.
#[test]
fn float_text_allocates_nothing() {
  use core::fmt::{self, Write as _};

  struct Sink;

  impl fmt::Write for Sink {
    fn write_str(&mut self, _: &str) -> fmt::Result {
      Ok(())
    }
  }

  macro_rules! check {
    ($val:expr) => {{
      let x = black_box($val);
      allocates!(0, 0; write!(Sink, "{x} {x:?} {x:e} {x:E}")).expect("a sink never fails");
      allocates!(0, 0; write!(Sink, "{x:.3} {x:.40e} {x:.5000}")).expect("a sink never fails");
    }};
  }

  check!(karat::aliases::f16::MAX);
  check!(karat::f8e4m3::MAX);
  check!(karat::f80::MAX);
  check!(karat::f80::MIN_POSITIVE_SUBNORMAL);
  check!(karat::aliases::f128::MAX);
  check!(karat::aliases::f128::MIN_POSITIVE_SUBNORMAL);
}

/// Parsing a `Float` allocates nothing, even for long inputs and inputs near half the smallest
/// subnormal of `f128`.
#[test]
fn float_parse_allocates_nothing() {
  use karat::aliases::{f16, f128};

  let mut long_digits = std::string::String::with_capacity(5_002);
  long_digits.push_str("1.");
  for _ in 0..4_999 {
    long_digits.push('3');
  }
  let cases = [
    "0.1",
    long_digits.as_str(),
    "3.237587559719012555462219479113823276249e-4966",
    "3.237587559719012555462219479113823276250e-4966",
  ];
  for text in cases {
    let text = black_box(text);
    let _ = allocates!(0, 0; f16::parse(text));
    let _ = allocates!(0, 0; f16::exact_from_str(text));
    let _ = allocates!(0, 0; f128::parse(text));
    let _ = allocates!(0, 0; f128::exact_from_str(text));
  }
}

/// `WORK_STACK` matches `--cfg karat_work_stack` and the target default.
#[test]
fn work_stack_matches_cfg() {
  let default = if cfg!(any(target_os = "none", target_os = "espidf")) {
    1024
  } else {
    usize::try_from(65_536u32).unwrap_or(usize::MAX)
  };
  let expected = if cfg!(karat_work_stack = "0") {
    0
  } else if cfg!(karat_work_stack = "256") {
    256
  } else if cfg!(karat_work_stack = "512") {
    512
  } else if cfg!(karat_work_stack = "1k") {
    1024
  } else if cfg!(karat_work_stack = "2k") {
    2048
  } else if cfg!(karat_work_stack = "4k") {
    4096
  } else if cfg!(karat_work_stack = "8k") {
    8192
  } else if cfg!(karat_work_stack = "16k") {
    16_384
  } else if cfg!(karat_work_stack = "32k") {
    32_768
  } else if cfg!(karat_work_stack = "64k") {
    usize::try_from(65_536u32).unwrap_or(usize::MAX)
  } else if cfg!(karat_work_stack = "128k") {
    usize::try_from(131_072u32).unwrap_or(usize::MAX)
  } else if cfg!(karat_work_stack = "256k") {
    usize::try_from(262_144u32).unwrap_or(usize::MAX)
  } else if cfg!(karat_work_stack = "max") {
    usize::MAX
  } else {
    default
  };
  assert_eq!(black_box(karat::WORK_STACK), expected);
}

/// Working-space allocation contract checks on `Box` storages (including storage-direct and
/// cross-width calls) and inline twin comparisons under `small-stack`.
#[cfg(any(feature = "std", feature = "alloc"))]
mod working_space {
  use karat::{
    traits::OverflowingOps,
    typenum::{U1024, U2048, U4096, U8192, U16384, U65536},
  };

  use super::*;

  type Boxed256 = Uint<U256, Box<[u64; 4]>>;
  type Boxed256Int = Int<U256, Box<[u64; 4]>>;
  type Boxed4096 = Uint<U4096, Box<[u64; 64]>>;
  type Boxed65536 = Uint<U65536, Box<[u64; 1024]>>;
  type Boxed4096Int = Int<U4096, Box<[u64; 64]>>;
  type Boxed4096NonZero = NonZeroUint<U4096, Box<[u64; 64]>>;
  type Boxed16384 = Uint<U16384, Box<[u64; 256]>>;
  type Boxed16384Int = Int<U16384, Box<[u64; 256]>>;
  type Inline256Int = Int<U256, [u64; 4]>;
  type Inline2048 = Uint<U2048, [u64; 32]>;
  type Inline4096 = Uint<U4096, [u64; 64]>;
  type Inline8192 = Uint<U8192, [u64; 128]>;
  type Inline8192Int = Int<U8192, [u64; 128]>;

  // A constant starts with its repeated word and patches just its boundary.
  // Even beyond the inline limit there is no zeroed allocation request.
  #[test]
  fn boxed_constants_use_one_ordinary_allocation() {
    let before = ZEROED.get();
    let one = allocates!(1, 0; Boxed256Int::one());
    let min = allocates!(1, 0; Boxed4096Int::min_value());
    let max = allocates!(1, 0; Boxed4096Int::max_value());
    let wide_one = allocates!(1, 0; Boxed65536::one());
    let all = allocates!(1, 0; Boxed65536::max_value());
    assert_eq!(ZEROED.get(), before);
    assert_eq!(one.as_limbs(), &[1, 0, 0, 0]);
    assert_eq!(min.as_limbs()[63], 1 << 63);
    assert!(min.as_limbs()[..63].iter().all(|&x| x == 0));
    assert_eq!(max.as_limbs()[63], u64::MAX >> 1);
    assert!(max.as_limbs()[..63].iter().all(|&x| x == u64::MAX));
    assert_eq!(wide_one.as_limbs()[0], 1);
    assert!(wide_one.as_limbs()[1..].iter().all(|&x| x == 0));
    assert!(all.as_limbs().iter().all(|&x| x == u64::MAX));
  }

  #[test]
  fn linear_results_need_no_work_block() {
    let all = allocates!(1, 0; Boxed65536::max_value());
    let one = allocates!(1, 0; Boxed65536::one());
    let (sum, flag) = allocates!(1, 0; all.overflowing_add(&one));
    assert!(flag && sum.is_zero());
    let top = allocates!(1, 0; one.rotate_right(1));
    assert_eq!(top.highest_one(), Some(65535));
    assert_eq!(allocates!(1, 0; all.midpoint(&one)), top);
    assert_eq!(allocates!(1, 0; top.reverse_bits()), one);
    assert!(allocates!(0, 0; top.shl_exact(1)).is_none());
  }

  const INLINE_WORK: usize = if cfg!(feature = "small-stack") {
    WORK
  } else {
    0
  };

  /// Returns an observed 256-bit boxed integer from `limbs`.
  fn boxed256(limbs: [u64; 4]) -> Boxed256 {
    black_box(Boxed256::from_limbs(limbs))
  }

  /// Returns an observed 16384-bit boxed integer whose only nonzero limb is `value`, at `index`.
  fn boxed16384(index: usize, value: u64) -> Boxed16384 {
    let mut limbs = [0; 256];
    limbs[index] = value;
    black_box(Boxed16384::from_limbs(limbs))
  }

  /// Returns an observed 16384-bit boxed signed integer, the negation of the power of two whose
  /// only nonzero limb is at `index`.
  fn minus_boxed16384(index: usize) -> Boxed16384Int {
    let mut limbs = [0; 256];
    limbs[index] = 1;
    black_box(-Boxed16384Int::from_limbs(limbs))
  }

  /// Asserts that the `Product` of three values `$item` in the wrapper `$wrapper`, by reference and
  /// by value, takes one block of working space for the fold, and is `$product`.
  macro_rules! fold_takes_one_block {
    ($wrapper:ident<$ty:ty>: $item:expr, $product:expr) => {{
      let items = [$wrapper($item), $wrapper($item), $wrapper($item)];
      let product = $wrapper($product);
      assert_eq!(
        allocates!(1 + WORK, WORK; items.iter().product::<$wrapper<$ty>>()),
        product
      );
      assert_eq!(
        allocates!(WORK, 2 + WORK; items.into_iter().product::<$wrapper<$ty>>()),
        product
      );
    }};
  }

  /// Builds a 64-limb array whose significant length is `len` (`1 <= len <= 64`) with low limb
  /// `low` and top limb `1`.
  fn limbs_at(len: usize, low: u64) -> [u64; 64] {
    let mut limbs = [0; 64];
    limbs[0] = low;
    limbs[len - 1] = 1;
    limbs
  }

  /// Returns an observed 4096-bit boxed integer with `len` significant limbs.
  fn boxed4096(len: usize, low: u64) -> Boxed4096 {
    black_box(Boxed4096::from_limbs(limbs_at(len, low)))
  }

  #[test]
  fn input_distinguishes_early_and_late_failure() {
    use core::num::IntErrorKind;

    let max = black_box(Inline::MAX.to_string());
    let invalid = format!("{max}!");
    let excess = format!("{max}0!");
    let long = format!("{}!", "9".repeat(10_000));
    let padded = format!("{}7", "0".repeat(10_000));
    assert!(allocates!(1, 0; padded.parse::<Boxed256>()).is_ok());
    assert!(allocates!(0, 0; long.parse::<Boxed256>()).is_err());
    assert!(allocates!(0, 0; "x".parse::<Boxed256>()).is_err());
    assert!(allocates!(1 + WORK, WORK; max.parse::<Boxed256>()).is_ok());
    let e = allocates!(WORK, WORK; invalid.parse::<Boxed256>()).unwrap_err();
    assert_eq!(*e.kind(), IntErrorKind::InvalidDigit);
    let e = allocates!(WORK, WORK; excess.parse::<Boxed256>()).unwrap_err();
    assert_eq!(*e.kind(), IntErrorKind::PosOverflow);
    assert!(allocates!(1 + WORK, WORK; Boxed256::from_str_radix(&max,10)).is_ok());
    let min = black_box(Inline256Int::MIN.to_string());
    assert!(allocates!(1 + WORK, WORK; min.parse::<Boxed256Int>()).is_ok());
    let low = format!("{min}0!");
    let e = allocates!(WORK, WORK; low.parse::<Boxed256Int>()).unwrap_err();
    assert_eq!(*e.kind(), IntErrorKind::NegOverflow);
    let binary = "f".repeat(64);
    assert!(allocates!(1, 0; Boxed256::from_str_radix(&binary,16)).is_ok());
    assert_eq!(
      allocates!(0, 0; Inline::from_str_radix(&max,10)).unwrap(),
      Inline::MAX
    );
    assert_eq!(
      allocates!(INLINE_WORK, INLINE_WORK; max.parse::<Inline>()).unwrap(),
      Inline::MAX
    );
    let digits = max.bytes().map(|b| b - b'0').collect::<Vec<_>>();
    assert!(allocates!(1 + WORK, WORK; Boxed256::checked_from_radix_be(&digits,10)).is_some());
    assert!(allocates!(1, 0; Boxed256::checked_from_radix_le(&[255;32],256)).is_some());
    let mut bad = digits;
    bad.push(10);
    assert!(allocates!(0, 0; Boxed256::checked_from_radix_be(&bad,10)).is_none());
  }

  #[test]
  fn input_stream_reserves_once_after_promotion() {
    let be = usize::from(karat::WORK_STACK < 512);
    let le = usize::from(karat::WORK_STACK < 1024);
    let digits = black_box([9u64; 100]);
    assert!(allocates!(1 + be, be; Boxed4096::checked_from_base_be(digits,10)).is_some());
    assert!(allocates!(1 + le, le; Boxed4096::checked_from_base_le(digits,10)).is_some());
    let mut bad = digits;
    bad[83] = 10;
    assert!(allocates!(be, be; Boxed4096::checked_from_base_be(bad,10)).is_none());
    assert!(allocates!(le, le; Boxed4096::checked_from_base_le(bad,10)).is_none());
    for little in [true, false] {
      let digits = if little { OVER_LE } else { OVER_BE };
      let words = digits.map(u64::from);
      let x = allocates!(1 + be, be; if little {
        Boxed4096::checked_from_base_le(words,256)
      } else {
        Boxed4096::checked_from_base_be(words,256)
      });
      assert_eq!(x.unwrap().as_limbs()[4], 1);
    }
    let zeros = core::iter::once(1).chain(core::iter::repeat_n(0, 10000));
    assert!(allocates!(1, 0; Boxed4096::checked_from_base_le(zeros,10)).is_some());
    let text = "9".repeat(100);
    let plain = usize::from(karat::WORK_STACK < 7 * 8);
    assert!(allocates!(1 + plain, plain; text.parse::<Boxed4096NonZero>()).is_ok());
    assert!(allocates!(0, 0; "0000".parse::<Boxed4096NonZero>()).is_err());
  }

  #[test]
  #[inline(never)]
  fn input_tree_keeps_the_failed_magnitude_in_one_block() {
    let work = usize::from(karat::WORK_STACK < 8usize.saturating_mul(8192));
    let valid = black_box(format!("1{}", "0".repeat(19728)));
    let invalid = format!("{valid}!");
    let overflow = format!("{}!", "9".repeat(19729));
    let raw = valid.bytes().map(|b| b - b'0').collect::<Vec<_>>();
    assert!(allocates!(1 + work, work; valid.parse::<Boxed65536>()).is_ok());
    assert!(allocates!(work, work; invalid.parse::<Boxed65536>()).is_err());
    assert!(allocates!(work, work; overflow.parse::<Boxed65536>()).is_err());
    assert!(allocates!(1 + work, work; Boxed65536::checked_from_radix_be(&raw,10)).is_some());
    let short = black_box(format!("{}1", "0".repeat(65536)));
    assert!(allocates!(1, 0; short.parse::<Boxed65536>()).is_ok());
  }

  #[test]
  fn fixed_base_collector_borrows_the_boxed_input() {
    type Boxed512 = Uint<karat::typenum::U512, Box<[u64; 8]>>;
    let value = black_box(Boxed512::from_limbs([u64::MAX; 8]));
    // Only the returned digits need an owner, even at limit zero.
    let digits = allocates!(1, 0; value.to_base_be(1000));
    assert_eq!(allocates!(0, 1; digits.count()), 52);
    assert_eq!(*value.as_limbs(), [u64::MAX; 8]);
  }

  #[test]
  fn output_uses_one_work_block_and_releases_it_on_error() {
    use core::fmt::{self, Write};

    struct Sink(usize);
    impl Write for Sink {
      fn write_str(&mut self, s: &str) -> fmt::Result {
        if !s.is_empty() {
          self.0 = self.0.checked_sub(1).ok_or(fmt::Error)?;
        }
        Ok(())
      }
    }

    let work = usize::from(karat::WORK_STACK < 8 * 512);
    let inline_work = work * usize::from(cfg!(feature = "small-stack"));
    let a = black_box(Boxed4096::from_limbs([u64::MAX; 64]));
    let b = black_box(Inline4096::MAX);
    let neg = black_box(<Boxed4096Int as FixedInteger>::min_value());
    let small = black_box(Boxed4096::from(123u8));
    let mut sink = Sink(usize::MAX);
    allocates!(0, 0; write!(sink, "{small} {small:e} {neg:#x} {neg:o} {neg:b}")).unwrap();
    allocates!(work, work; write!(sink, "{a}")).unwrap();
    allocates!(work, work; write!(sink, "{a:?}")).unwrap();
    allocates!(work, work; write!(sink, "{neg:.5e}")).unwrap();
    allocates!(work, work; write!(sink, "{a:E}")).unwrap();
    allocates!(inline_work, inline_work; write!(sink, "{b}")).unwrap();
    assert!(allocates!(work, work; write!(Sink(1), "{a}")).is_err());
    let nz = Boxed4096NonZero::new(a.clone()).unwrap();
    allocates!(work, work; write!(sink, "{nz:e}")).unwrap();
    let (expected, [alloc, free]) = counted(|| b.to_string());
    let (actual, counts) = counted(|| a.to_string());
    assert_eq!(actual, expected);
    assert_eq!(
      counts,
      [alloc - inline_work + work, free - inline_work + work]
    );
    assert_eq!(allocates!(1, 0; neg.to_str_radix(16)).len(), 1025);
    assert_eq!(allocates!(1 + work, work; a.to_str_radix(10)), expected);
    assert_eq!(allocates!(1 + work, work; a.to_radix_le(10)).len(), 1234);
    assert_eq!(allocates!(1 + work, work; a.to_radix_be(10)).len(), 1234);
    let digits = allocates!(1 + work, work; a.to_base_be(10));
    assert_eq!(allocates!(0, 1; digits.count()), 1234);
    let grouped = allocates!(1, 0; a.to_base_be(1000));
    assert_eq!(allocates!(0, 1; grouped.count()), 412);

    // At 2048 bits the 33 slots, 31 ladder words and 49 division
    // words still fit a 1 KiB local buffer.
    let x = black_box(Uint::<U2048, Box<[u64; 32]>>::from_limbs([u64::MAX; 32]));
    let local = usize::from(karat::WORK_STACK < 113 * 8);
    allocates!(local, local; write!(sink, "{x}")).unwrap();

    // The 39- and 40-word magnitudes both split off 16 groups and
    // require 127 and 129 work words respectively.
    let mut limbs = [0; 64];
    limbs[..39].fill(u64::MAX);
    let last = black_box(Boxed4096::from_limbs(limbs));
    limbs[39] = u64::MAX;
    let next = black_box(Boxed4096::from_limbs(limbs));
    let short_work = usize::from(karat::WORK_STACK < 127 * 8);
    allocates!(short_work, short_work; write!(sink, "{last}")).unwrap();
    allocates!(work, work; write!(sink, "{next}")).unwrap();
  }

  #[test]
  fn roots_take_one_block_for_all_levels() {
    use karat::traits::SignedMath;

    let mut limbs = [0; 64];
    limbs[0] = u64::MAX;
    let word = black_box(Boxed4096::from_limbs(limbs));
    allocates!(1, 0; word.isqrt());
    allocates!(1, 0; word.nth_root(17));
    let inline = black_box(Inline4096::from_limbs(limbs));
    allocates!(0, 0; IntegerMath::isqrt(&inline));
    allocates!(0, 0; IntegerMath::nth_root(&inline, 17));
    let small = boxed256([5, 1, 0, 0]);
    allocates!(1, 0; small.isqrt());
    allocates!(1, 0; small.nth_root(3));
    let dense = boxed256([0xaaaa_aaaa_aaaa_aaaa; 4]);
    allocates!(1 + WORK, WORK; dense.isqrt());
    allocates!(1 + WORK, WORK; dense.nth_root(2));
    allocates!(1 + WORK, WORK; dense.nth_root(3));
    allocates!(1 + WORK, WORK; dense.nth_root(19));
    allocates!(1, 0; dense.nth_root(1));
    allocates!(1, 0; dense.nth_root(256));
    allocates!(1, 0; dense.nth_root(u32::MAX));
    assert!(allocates!(0, 0; dense.checked_nth_root(0)).is_none());

    // At 64 limbs sqrt uses 96 limbs, the other roots exceed the local buffer.
    let square = usize::from(karat::WORK_STACK < 96 * 8);
    let other = usize::from(karat::WORK_STACK < 6 * 64 * 8);
    let a = black_box(Boxed4096::from_limbs([0xaaaa_aaaa_aaaa_aaaa; 64]));
    allocates!(1 + square, square; a.isqrt());
    allocates!(1 + square, square; a.nth_root(2));
    for k in [3, 5, 17, 2048] {
      allocates!(1 + other, other; a.nth_root(k));
    }
    let negative = black_box(Boxed4096Int::from_limbs([0xaaaa_aaaa_aaaa_aaaa; 64]));
    assert!(allocates!(0, 0; negative.checked_isqrt()).is_none());
    assert!(allocates!(0, 0; negative.checked_nth_root(4)).is_none());
    allocates!(1 + other, other; negative.nth_root(3));
    let positive = black_box(Boxed4096Int::from_limbs([5; 64]));
    allocates!(1 + square, square; positive.checked_isqrt());
    let inline = black_box(Inline4096::from_limbs([0xaaaa_aaaa_aaaa_aaaa; 64]));
    let i = usize::from(cfg!(feature = "small-stack"));
    allocates!(0, 0; inline.isqrt());
    allocates!(0, 0; inline.nth_root(3));
    allocates!(i * square, i * square; IntegerMath::isqrt(&inline));
    allocates!(i * other, i * other; IntegerMath::nth_root(&inline, 3));
    let short = boxed4096(3, 7);
    allocates!(1 + WORK, WORK; short.nth_root(5));
    let maximum = <Boxed4096 as FixedInteger>::max_value();
    allocates!(1, 0; maximum.isqrt());
    let power = boxed4096(64, 0);
    allocates!(1, 0; power.nth_root(3));
  }

  #[test]
  #[inline(never)]
  fn widest_roots_use_the_storage_bound() {
    let a = black_box(Boxed65536::from_limbs([0xaaaa_aaaa_aaaa_aaaa; 1024]));
    let square = usize::from(karat::WORK_STACK < 3 * 8192);
    let other = usize::from(karat::WORK_STACK < 6 * 8192);
    allocates!(1 + square, square; a.isqrt());
    allocates!(1 + other, other; a.nth_root(5));
  }

  #[test]
  fn word_logarithms_use_the_storage_then_the_significant_width() {
    type Small = Uint<U1024, [u64; 16]>;
    type Boxed = Uint<U1024, Box<[u64; 16]>>;
    let base = black_box(Small::from(3u8));
    let power = black_box(base.pow(646));
    assert_eq!(allocates!(0, 0; IntegerMath::ilog(&power, &base)), 646);
    let x = black_box(Boxed::from_limbs(power.to_limbs()));
    let b = black_box(Boxed::from(3u8));
    assert_eq!(allocates!(0, 0; x.ilog(&b)), 646);

    // The same value in wider storage needs 32 work limbs. The next
    // power crosses the binary threshold and needs 17 + 18 limbs.
    let b = black_box(Boxed4096::from(3u8));
    let power = |k| {
      black_box(Boxed4096::from_limbs(
        Inline4096::from(3u8).pow(k).to_limbs(),
      ))
    };
    let short = power(646);
    let next = power(647);
    let work = usize::from(karat::WORK_STACK < 35 * 8);
    assert_eq!(allocates!(WORK, WORK; short.ilog(&b)), 646);
    assert_eq!(allocates!(work, work; next.ilog(&b)), 647);
  }

  #[test]
  fn logarithms_take_work_only_for_ambiguous_intervals() {
    let three = black_box(Boxed4096::from(3u8));
    let ten = black_box(Boxed4096::from(10u8));
    let two = black_box(Boxed4096::from(2u8));
    let zero = black_box(Boxed4096::from(0u8));
    let one = black_box(Boxed4096::from(1u8));
    let mut limbs = [0u64; 64];
    limbs[63] = 1 << 62;
    let decided = black_box(Boxed4096::from_limbs(limbs));
    assert_eq!(allocates!(0, 0; zero.checked_ilog10()), None);
    assert_eq!(allocates!(0, 0; zero.checked_ilog(&three)), None);
    assert_eq!(allocates!(0, 0; decided.checked_ilog(&one)), None);
    assert_eq!(allocates!(0, 0; decided.ilog2()), 4094);
    assert_eq!(allocates!(0, 0; decided.ilog(&two)), 4094);
    assert_eq!(allocates!(0, 0; decided.ilog10()), 1232);
    assert_eq!(allocates!(0, 0; decided.ilog(&three)), 2583);
    assert_eq!(allocates!(0, 0; three.ilog(&decided)), 0);
    assert_eq!(allocates!(0, 0; decided.ilog(&decided)), 1);

    // Both powers have 64 significant limbs, crossing the five-array threshold.
    let binary = black_box(Inline4096::from(3u8).pow(2560));
    let decimal = black_box(Inline4096::from(10u8).pow(1220));
    let x = black_box(Boxed4096::from_limbs(binary.to_limbs()));
    let y = black_box(Boxed4096::from_limbs(decimal.to_limbs()));
    let work = usize::from(karat::WORK_STACK < 5 * 512);
    assert_eq!(allocates!(work, work; x.ilog(&three)), 2560);
    assert_eq!(allocates!(work, work; y.ilog10()), 1220);
    assert_eq!(allocates!(work, work; y.ilog(&ten)), 1220);
    let signed = black_box(Boxed4096Int::from_limbs(binary.to_limbs()));
    let positive = black_box(Boxed4096Int::from(3i8));
    let negative = black_box(Boxed4096Int::from(-3i8));
    assert_eq!(allocates!(work, work; signed.ilog(&positive)), 2560);
    assert_eq!(allocates!(0, 0; negative.checked_ilog10()), None);
    assert_eq!(allocates!(0, 0; negative.checked_ilog(&positive)), None);
    assert_eq!(allocates!(0, 0; signed.checked_ilog(&negative)), None);
    let signed = black_box(Boxed4096Int::from_limbs(decimal.to_limbs()));
    assert_eq!(allocates!(work, work; signed.ilog10()), 1220);
    let nonzero = Boxed4096NonZero::new(y).unwrap();
    assert_eq!(allocates!(work, work; nonzero.ilog10()), 1220);

    let base = black_box(Inline4096::from(3u8));
    let inline = if cfg!(feature = "small-stack") {
      work
    } else {
      0
    };
    assert_eq!(allocates!(0, 0; binary.ilog(&base)), 2560);
    assert_eq!(allocates!(0, 0; decimal.ilog10()), 1220);
    assert_eq!(
      allocates!(inline, inline; IntegerMath::ilog(&binary, &base)),
      2560
    );
    assert_eq!(
      allocates!(inline, inline; IntegerMath::ilog10(&decimal)),
      1220
    );

    // A short comparison in a wide type fits even the 256-byte local buffer.
    let short = black_box(Boxed4096::from_limbs(base.pow(500).to_limbs()));
    assert_eq!(allocates!(WORK, WORK; short.ilog(&three)), 500);
    let short = black_box(Boxed4096::from_limbs(
      Inline4096::from(10u8).pow(75).to_limbs(),
    ));
    assert_eq!(allocates!(WORK, WORK; short.ilog10()), 75);
  }

  // Five storage arrays exceed the desktop default. The 62-limb power takes
  // just 125 limbs. The 63-limb one can require recursive scratch.
  #[test]
  #[inline(never)]
  fn logarithms_cross_the_local_buffer_in_padded_storage() {
    type Padded = Uint<U4096, Box<[u64; 2048]>>;
    let three = black_box(Padded::from(3u8));
    let power = |exp| {
      let mut limbs = [0u64; 2048];
      limbs[..64].copy_from_slice(Inline4096::from(3u8).pow(exp).as_limbs());
      black_box(Padded::checked_from_limbs(limbs).unwrap())
    };
    let last = power(2500);
    let next = power(2520);
    let small = usize::from(karat::WORK_STACK < 125 * 8);
    let work = usize::from(karat::WORK_STACK < 5usize.saturating_mul(2048 * 8));
    assert_eq!(allocates!(small, small; last.ilog(&three)), 2500);
    assert_eq!(allocates!(work, work; next.ilog(&three)), 2520);
  }

  /// Products and powers on `Box`: short operands, and a square that the result holds, allocate no
  /// working space, while wide Karatsuba products, a power whose last product passes the storage,
  /// `Product` folds, and storage-direct trait methods allocate one block under
  /// `karat_work_stack = "0"`.
  #[test]
  fn boxed_multiplication_working_space() {
    let (a256, b256) = (boxed256([1_000_000, 0, 0, 0]), boxed256([7, 0, 0, 0]));
    allocates!(1, 0; &a256 * &b256);

    let dense = boxed256([0xdad5_c1e7_af38_7491; 4]);
    allocates!(1 + WORK, WORK; dense.wrapping_pow(3));
    allocates!(1, 0; dense.wrapping_mul(&dense));
    let packed = black_box(Int::<U256, Box<[u32; 8]>>::min_value());
    allocates!(0, 0; packed.widening_mul(&packed));
    let wide = black_box(Boxed65536::max_value());
    let factor = black_box(Boxed65536::from(7u8));
    allocates!(1, 0; wide.wrapping_mul(&factor));
    allocates!(1, 0; factor.wrapping_mul(&wide));

    let a32 = boxed4096(32, 3);
    let b32 = boxed4096(32, 5);
    allocates!(1 + WORK, WORK; &a32 * &b32);

    let (owned_a, owned_b) = (black_box(a32.clone()), black_box(b32.clone()));
    allocates!(WORK, 1 + WORK; owned_a * owned_b);
    let owned_a = black_box(a32.clone());
    allocates!(WORK, WORK; owned_a * &b32);
    let mut mut_a = black_box(a32.clone());
    allocates!(WORK, WORK; mut_a *= &b32);

    let items = [black_box(a32.clone()), black_box(b32.clone())];
    allocates!(1 + WORK, WORK; items.iter().product::<Boxed4096>());
    allocates!(WORK, 1 + WORK; items.into_iter().product::<Boxed4096>());

    allocates!(1 + WORK, WORK; OverflowingOps::overflowing_mul(&a32, &b32));
    allocates!(1, 0; a32.pow(2));
    allocates!(1 + WORK, WORK; OverflowingOps::overflowing_pow(&a32, 3));
    let one4096 = black_box(Boxed4096::from(1u64));
    allocates!(1, 0; one4096.pow(5));

    let sa = black_box(-Boxed4096Int::from_limbs(limbs_at(32, 3)));
    let sb = black_box(Boxed4096Int::from_limbs(limbs_at(32, 5)));
    let szero = black_box(<Boxed4096Int as FixedInteger>::zero());
    allocates!(2 + WORK, WORK; sa.carrying_mul(&sb, &szero));
    allocates!(2 + WORK, WORK; sa.carrying_mul_add(&sb, &szero, &sb));
  }

  #[test]
  fn product_results_share_only_the_scratch() {
    let a = black_box(Boxed4096Int::from_limbs([0x8765_4321_a123_9877; 64]));
    let b = black_box(Boxed4096Int::from_limbs([0x9321_0fed_abcd_4321; 64]));
    // Both negative input magnitudes are live alongside the low product,
    // or the full product and its scratch. Each exact need exceeds 1 KiB.
    let low = usize::from(karat::WORK_STACK < 6 * 512);
    let full = usize::from(karat::WORK_STACK < 7 * 512);
    allocates!(1 + low, low; a.overflowing_mul(&b));
    allocates!(2 + full, full; a.carrying_mul_add(&b, &a, &b));
    allocates!(1 + full, full; a.wrapping_pow(5));
    allocates!(1, 0; a.saturating_mul(&b));
    allocates!(1, 0; a.saturating_pow(5));
    let (x, y) = (Wrapping(a), Wrapping(b));
    allocates!(1 + low, low; &x * &y);
    let (x, y) = (Saturating(x.0), Saturating(y.0));
    allocates!(1, 0; &x * &y);
    let short = black_box(Boxed4096Int::from(-3i8));
    allocates!(1, 0; short.wrapping_pow(2));
    let max = black_box(Boxed4096::max_value());
    assert!(allocates!(0, 0; max.checked_next_power_of_two()).is_none());
    allocates!(1, 0; max.wrapping_next_power_of_two());
    let top = max.isolate_highest_one();
    assert!(allocates!(1, 0; top.checked_next_power_of_two()).is_some());
    let a = black_box(Boxed4096::from_limbs([3; 64]));
    let work = usize::from(karat::WORK_STACK < 5 * 512);
    allocates!(2 + work, work; a.carrying_mul(&a, &a));
  }

  /// A `Product` of boxed values takes at most one block of working space for the whole fold,
  /// under `karat_work_stack = "0"` at its first step that spills: of three values `2^5376`, of 85
  /// limbs, whose products of 85 limbs by 85 and of 169 by 85 both spill; and of `3`, `2^5376`
  /// and `2^5376`, whose product of one limb by 85 takes rows and whose product of 85 limbs by 85
  /// spills. A product of short values takes none. Each of values and of references, against the
  /// power of two or the multiple of one that the product is. The steps of a `Product` in
  /// `Wrapping` and in `Saturating` share their working space in the same way, for both signs.
  #[test]
  fn product_folds_take_one_block() {
    let powers = [boxed16384(84, 1), boxed16384(84, 1), boxed16384(84, 1)];
    let power = boxed16384(252, 1);
    assert_eq!(
      allocates!(1 + WORK, WORK; powers.iter().product::<Boxed16384>()),
      power
    );
    assert_eq!(
      allocates!(WORK, 2 + WORK; powers.into_iter().product::<Boxed16384>()),
      power
    );

    let late = [boxed16384(0, 3), boxed16384(84, 1), boxed16384(84, 1)];
    let multiple = boxed16384(168, 3);
    assert_eq!(
      allocates!(1 + WORK, WORK; late.iter().product::<Boxed16384>()),
      multiple
    );
    assert_eq!(
      allocates!(WORK, 2 + WORK; late.into_iter().product::<Boxed16384>()),
      multiple
    );

    let short = [boxed16384(0, 3), boxed16384(0, 5), boxed16384(0, 7)];
    let small = boxed16384(0, 105);
    assert_eq!(
      allocates!(1, 0; short.iter().product::<Boxed16384>()),
      small
    );
    assert_eq!(
      allocates!(0, 2; short.into_iter().product::<Boxed16384>()),
      small
    );

    fold_takes_one_block!(Wrapping<Boxed16384>: boxed16384(84, 1), boxed16384(252, 1));
    fold_takes_one_block!(Saturating<Boxed16384>: boxed16384(84, 1), boxed16384(252, 1));
    fold_takes_one_block!(Wrapping<Boxed16384Int>: minus_boxed16384(84), minus_boxed16384(252));
    fold_takes_one_block!(Saturating<Boxed16384Int>: minus_boxed16384(84), minus_boxed16384(252));
  }

  /// A checked product and a checked power whose overflow the bit lengths of the operands prove
  /// allocate nothing, under every limit, and the saturating ones and those of `Saturating` build
  /// their bound alone, for both signs in a `Box`, and for an inline storage through the trait. The
  /// wrapped product of the same operands takes a block of 136 limbs where its four arrays, of 2
  /// KiB, pass the limit, so these counts show that none is computed.
  #[test]
  fn proven_overflows_take_no_working_space() {
    let low_product = (karat::WORK_STACK < 2048) as usize;
    let max = black_box(<Boxed4096 as FixedInteger>::max_value());
    let wide = boxed4096(64, 3);
    allocates!(1 + low_product, low_product; max.overflowing_mul(&wide));
    assert!(allocates!(0, 0; max.checked_mul(&wide)).is_none());
    assert!(allocates!(0, 0; wide.checked_pow(2)).is_none());
    assert_eq!(allocates!(1, 0; max.saturating_mul(&wide)), max);
    assert_eq!(allocates!(1, 0; wide.saturating_pow(2)), max);

    let least = black_box(<Boxed4096Int as FixedInteger>::min_value());
    let most = black_box(<Boxed4096Int as FixedInteger>::max_value());
    allocates!(1 + low_product, low_product; least.overflowing_mul(&most));
    assert!(allocates!(0, 0; least.checked_mul(&most)).is_none());
    assert!(allocates!(0, 0; least.checked_pow(3)).is_none());
    assert_eq!(allocates!(1, 0; least.saturating_mul(&most)), least);
    assert_eq!(allocates!(1, 0; least.saturating_pow(3)), least);

    let (s_max, s_wide) = (Saturating(max), Saturating(wide));
    assert_eq!(allocates!(1, 0; &s_max * &s_wide), s_max);
    assert_eq!(allocates!(1, 0; s_wide.pow(2)), s_max);
    let mut target = black_box(s_wide.clone());
    allocates!(0, 0; target *= &s_max);
    assert_eq!(target, s_max);
    let (s_least, s_most) = (Saturating(least), Saturating(most));
    assert_eq!(allocates!(1, 0; &s_least * &s_most), s_least);
    assert_eq!(allocates!(1, 0; s_least.pow(3)), s_least);

    let inline = black_box(Inline4096::MAX);
    assert!(allocates!(0, 0; CheckedOps::checked_mul(&inline, &inline)).is_none());
    assert!(allocates!(0, 0; CheckedOps::checked_pow(&inline, 2)).is_none());
    assert!(allocates!(0, 0; inline.checked_mul(&inline)).is_none());
  }

  /// Divisions, remainders, non-zero divisors, and `is_multiple_of` on `Box`: one-limb divisors,
  /// shorter dividends, and zero divisors allocate no working space, while multi-limb divisors
  /// allocate one block under `karat_work_stack = "0"`.
  #[test]
  fn boxed_division_working_space() {
    let div_a = boxed256([5, 0, 0, 1]);
    let div_b = boxed256([3, 1, 0, 0]);
    let one_limb = boxed256([7, 0, 0, 0]);
    let zero256 = black_box(<Boxed256 as FixedInteger>::zero());

    allocates!(1 + WORK, WORK; &div_a / &div_b);
    allocates!(1 + WORK, WORK; &div_a % &div_b);
    allocates!(1, 0; &div_a / &one_limb);
    allocates!(1, 0; &div_b / &div_a);

    let (owned_a, owned_b) = (black_box(div_a.clone()), black_box(div_b.clone()));
    allocates!(WORK, 1 + WORK; owned_a / owned_b);
    let owned_a = black_box(div_a.clone());
    allocates!(WORK, WORK; owned_a / &div_b);
    let mut mut_a = black_box(div_a.clone());
    allocates!(WORK, WORK; mut_a /= &div_b);
    assert!(allocates!(0, 0; div_a.checked_div(&zero256)).is_none());

    let div_a4096 = boxed4096(4, 5);
    let div_b4096 = boxed4096(2, 3);
    let nz4096 = black_box(Boxed4096NonZero::new(div_b4096.clone()).expect("not zero"));
    allocates!(1 + WORK, WORK; &div_a4096 / &nz4096);
    allocates!(1 + WORK, WORK; &div_a4096 % &nz4096);
    allocates!(WORK, WORK; UnsignedMath::is_multiple_of(&div_a4096, &div_b4096));
  }

  #[test]
  fn division_result_selection() {
    type U = Uint<U8192, Box<[u64; 128]>>;
    type I = Int<U8192, Box<[u64; 128]>>;
    let mut words = [0; 128];
    words[0] = 3;
    words[63] = 1;
    let divisor = black_box(U::from_limbs(words));
    let d = black_box(I::from_limbs(words));
    let a = black_box(U::max_value());
    let x = black_box(I::min_value());
    // The normalized dividend and divisor alone exceed 1 KiB. A quotient
    // uses four arrays at the halves threshold. Omitting it, or holding an
    // unvalidated quotient inside working space, requires five.
    let q = usize::from(karat::WORK_STACK < 4 * 1024);
    let r = usize::from(karat::WORK_STACK < 5 * 1024);
    allocates!(1 + q, q; &a / &divisor);
    allocates!(1 + r, r; &a % &divisor);
    allocates!(1 + q, q; x.div_floor(&d));
    allocates!(1 + q, q; x.div_ceil(&d));
    allocates!(1 + r, r; x.rem_euclid(&d));
    allocates!(1 + r, r; x.checked_next_multiple_of(&d));
    assert!(!allocates!(r, r; a.is_multiple_of(&divisor)));
    assert!(allocates!(r, r; x.checked_div_exact(&d)).is_none());
    let nz = NonZeroUint::<U8192, Box<[u64; 128]>>::new(divisor.clone()).unwrap();
    allocates!(1 + q, q; &a / &nz);
    allocates!(1 + r, r; &a % &nz);
    #[cfg(feature = "num-traits")]
    {
      let (quotient, rem) = allocates!(2 + q, q; num_traits::Euclid::div_rem_euclid(&x, &d));
      assert_eq!(quotient, x.div_euclid(&d));
      assert_eq!(rem, x.rem_euclid(&d));
      assert_ne!(quotient.as_limbs().as_ptr(), rem.as_limbs().as_ptr());
    }
    let (zero, one, minus) = (
      black_box(I::zero()),
      black_box(I::one()),
      black_box(I::from(-1i8)),
    );
    assert!(allocates!(0, 0; x.checked_div(&minus)).is_none());
    assert!(allocates!(0, 0; x.checked_rem_euclid(&minus)).is_none());
    assert!(allocates!(0, 0; x.checked_next_multiple_of(&zero)).is_none());
    assert!(allocates!(0, 0; one.checked_div_exact(&d)).is_none());
    assert_eq!(allocates!(1, 0; x.next_multiple_of(&minus)), x);
    assert_eq!(allocates!(1, 0; one.next_multiple_of(&d)), d);
    let small = black_box(I::from(17i8));
    let seven = black_box(I::from(7i8));
    assert_eq!(
      allocates!(1, 0; small.next_multiple_of(&seven)),
      I::from(21i8)
    );
    assert_eq!(allocates!(1, 0; x.div_exact(&one)), Some(x.clone()));
    assert_eq!(allocates!(1, 0; &one % &d), one);
    assert_eq!(allocates!(1, 0; x.wrapping_rem(&minus)), zero);
    assert_panics_without_allocating(|| x.div_exact(&minus));
    assert_panics_without_allocating(|| x.div_floor(&minus));
    assert_panics_without_allocating(|| &x % &zero);
    assert_panics_without_allocating(|| x.next_multiple_of(&zero));
  }

  /// Mixed-width and equal-width `widening_mul` on `Box` operands delegates working space to the
  /// heap regardless of whether the boxed storage is the left or right operand, and whether it is
  /// the wider or the narrower one, while returning an inline result. The boxed operands have 32
  /// significant limbs, the Karatsuba threshold, so every product here needs scratch.
  #[test]
  fn mixed_width_widening_mul_working_space() {
    let a4096 = boxed4096(32, 3);
    let b4096 = boxed4096(32, 5);
    allocates!(WORK, WORK; a4096.widening_mul(&b4096));

    let inline2048 = black_box(Inline2048::from_limbs([3u64; 32]));
    allocates!(WORK, WORK; a4096.widening_mul(&inline2048));
    allocates!(WORK, WORK; inline2048.widening_mul(&a4096));

    // The narrower box still selects heap work. Even the input words
    // alone (32 + 128) exceed the 128-word local buffer.
    let inline8192 = black_box(Inline8192::from_limbs([3u64; 128]));
    let work = usize::from(karat::WORK_STACK < 6 * 192 * 8);
    allocates!(work, work; a4096.widening_mul(&inline8192));
    allocates!(work, work; inline8192.widening_mul(&a4096));

    let sa4096 = black_box(-Boxed4096Int::from_limbs(limbs_at(32, 3)));
    let sb4096 = black_box(Boxed4096Int::from_limbs(limbs_at(32, 5)));
    allocates!(WORK, WORK; sa4096.widening_mul(&sb4096));

    let signed8192 = black_box(Inline8192Int::from_limbs([3u64; 128]));
    allocates!(work, work; sa4096.widening_mul(&signed8192));
    allocates!(work, work; signed8192.widening_mul(&sa4096));
  }

  /// `gcd`, `lcm`, `checked_lcm` and `extended_gcd` on `Box`: zero operands and operands of at
  /// most 128 bits allocate no working space, while operands above 128 bits allocate one block
  /// under `karat_work_stack = "0"`, freed before returning `Some`, `None`, or the Bézout triple.
  #[test]
  fn boxed_gcd_working_space() {
    let zero256 = black_box(<Boxed256 as FixedInteger>::zero());
    let short_a = boxed256([1_000_000, 1, 0, 0]);
    let short_b = boxed256([7, 1, 0, 0]);
    allocates!(1, 0; short_a.gcd(&short_b));
    allocates!(3, 0; short_a.extended_gcd(&short_b));

    let wide_a = boxed256([0, 0, 6, 0]);
    let wide_b = boxed256([0, 0, 10, 0]);
    allocates!(1, 0; wide_a.gcd(&zero256));
    allocates!(1, 0; zero256.gcd(&wide_a));
    allocates!(1 + WORK, WORK; wide_a.gcd(&wide_b));
    allocates!(1 + WORK, WORK; wide_a.lcm(&wide_b));
    assert!(allocates!(1 + WORK, WORK; wide_a.checked_lcm(&wide_b)).is_some());
    allocates!(3 + WORK, WORK; wide_a.extended_gcd(&wide_b));

    let over_a = boxed256([3, 0, 0, 1]);
    let over_b = boxed256([5, 0, 0, 1]);
    assert!(allocates!(WORK, WORK; over_a.checked_lcm(&over_b)).is_none());

    let sa = black_box(-Boxed4096Int::from_limbs(limbs_at(32, 3)));
    let sb = black_box(Boxed4096Int::from_limbs(limbs_at(32, 5)));
    let s_zero = black_box(<Boxed4096Int as FixedInteger>::zero());
    let s_short_a = black_box(-Boxed4096Int::from_limbs(limbs_at(2, 97)));
    let s_short_b = black_box(Boxed4096Int::from_limbs(limbs_at(2, 35)));
    allocates!(1, 0; sa.gcd(&s_zero));
    allocates!(1, 0; s_zero.gcd(&sa));
    allocates!(3, 0; sa.extended_gcd(&s_zero));
    allocates!(3, 0; s_zero.extended_gcd(&sa));
    allocates!(1, 0; s_short_a.gcd(&s_short_b));
    allocates!(3, 0; s_short_a.extended_gcd(&s_short_b));
    allocates!(1 + WORK, WORK; sa.gcd(&sb));
    allocates!(1 + WORK, WORK; sa.lcm(&sb));
    assert!(allocates!(1 + WORK, WORK; sa.checked_lcm(&sb)).is_some());
    allocates!(3 + WORK, WORK; sa.extended_gcd(&sb));

    // Above the 512-byte box staging cap: one result allocation for gcd, three for extended_gcd,
    // and at most one working-space block when spilling.
    type Boxed8192 = Uint<U8192, Box<[u64; 128]>>;
    type Boxed8192Int = Int<U8192, Box<[u64; 128]>>;
    let mut u8k_a = [0u64; 128];
    let mut u8k_b = [0u64; 128];
    u8k_a[..64].fill(0x9e37_79b9_7f4a_7c15);
    u8k_b[..64].fill(0xd1b5_4a32_d192_ed03);
    let ua8k = black_box(Boxed8192::from_limbs(u8k_a));
    let ub8k = black_box(Boxed8192::from_limbs(u8k_b));
    let gcd8k_work = usize::from(karat::WORK_STACK < 5 * 1024);
    let ext8k_work = usize::from(karat::WORK_STACK < 6 * 1024);
    allocates!(1 + gcd8k_work, gcd8k_work; ua8k.gcd(&ub8k));
    allocates!(3 + ext8k_work, ext8k_work; ua8k.extended_gcd(&ub8k));
    let sa8k = black_box(-Boxed8192Int::from_limbs(u8k_a));
    let sb8k = black_box(Boxed8192Int::from_limbs(u8k_b));
    allocates!(1 + gcd8k_work, gcd8k_work; sa8k.gcd(&sb8k));
    allocates!(3 + ext8k_work, ext8k_work; sa8k.extended_gcd(&sb8k));
  }

  /// `inv_ring`, `mul_redc`, `checked_mul_redc`, `square_redc` and `checked_square_redc` on `Box`:
  /// `inv_ring` below 180 limbs, even inputs, wrong `inv`, zero operands and 256-bit CIOS allocate
  /// no working space, while `square_redc` and 4096-bit `mul_redc` allocate one block under
  /// `karat_work_stack = "0"`.
  #[test]
  fn boxed_montgomery_working_space() {
    let zero256 = black_box(<Boxed256 as FixedInteger>::zero());
    let even256 = boxed256([1_000_000, 0, 0, 0]);
    let rhs256 = boxed256([7, 1, 0, 0]);
    let odd256 = black_box(<Boxed256 as FixedInteger>::max_value());
    assert!(allocates!(1, 0; odd256.inv_ring()).is_some());
    assert!(allocates!(0, 0; even256.inv_ring()).is_none());
    assert!(allocates!(0, 0; zero256.inv_ring()).is_none());
    allocates!(1, 0; even256.mul_redc(&rhs256, &odd256, 1));
    allocates!(1 + WORK, WORK; even256.square_redc(&odd256, 1));
    allocates!(1, 0; zero256.square_redc(&odd256, 1));
    assert!(allocates!(1, 0; even256.checked_mul_redc(&rhs256, &odd256, 1)).is_some());
    assert!(allocates!(1 + WORK, WORK; even256.checked_square_redc(&odd256, 1)).is_some());
    assert!(allocates!(0, 0; even256.checked_mul_redc(&rhs256, &even256, 1)).is_none());
    assert!(allocates!(0, 0; even256.checked_mul_redc(&rhs256, &odd256, 3)).is_none());
    assert!(allocates!(0, 0; even256.checked_square_redc(&even256, 1)).is_none());
    assert!(allocates!(0, 0; even256.checked_square_redc(&odd256, 3)).is_none());

    let zero4096 = black_box(<Boxed4096 as FixedInteger>::zero());
    let a4096 = boxed4096(32, 3);
    let b4096 = boxed4096(32, 5);
    let even4096 = boxed4096(32, 2);
    let odd4096 = black_box(<Boxed4096 as FixedInteger>::max_value());
    assert!(allocates!(1, 0; odd4096.inv_ring()).is_some());
    assert!(allocates!(0, 0; even4096.inv_ring()).is_none());
    allocates!(1 + WORK, WORK; a4096.mul_redc(&b4096, &odd4096, 1));
    allocates!(1, 0; zero4096.mul_redc(&b4096, &odd4096, 1));
    allocates!(1 + WORK, WORK; a4096.square_redc(&odd4096, 1));
    assert!(allocates!(1 + WORK, WORK; a4096.checked_mul_redc(&b4096, &odd4096, 1)).is_some());
    assert!(allocates!(0, 0; a4096.checked_mul_redc(&b4096, &even4096, 1)).is_none());
    assert!(allocates!(0, 0; a4096.checked_mul_redc(&b4096, &odd4096, 3)).is_none());
    assert!(allocates!(0, 0; a4096.checked_square_redc(&odd4096, 3)).is_none());
  }

  /// `ModularOps` on `Box`: zero-modulus checked forms allocate nothing; operands below the
  /// modulus in `add_mod`, `sub_mod` and `neg_mod`, and one-limb or shorter `reduce_mod`, allocate
  /// only the result; multi-limb reductions, `mul_mod`, `pow_mod` (`exp >= 3` bits) and `inv_mod`
  /// above 128 bits allocate one working-space block under `karat_work_stack = "0"`, and 65536-bit
  /// `pow_mod` allocates one working-space block even under the default stack limit. An inverse, or
  /// a power with a negative exponent, of an even value modulo an even modulus takes no work, and
  /// neither does the power of a power of two that is below the modulus.
  #[test]
  fn boxed_modular_working_space() {
    let zero256 = black_box(<Boxed256 as FixedInteger>::zero());
    let small_a = boxed256([1_000_000, 0, 0, 0]);
    let two = boxed256([2, 0, 0, 0]);
    let one_limb = boxed256([7, 0, 0, 0]);
    let div_a = boxed256([5, 0, 0, 1]);
    let div_b = boxed256([3, 1, 0, 0]);
    let coprime = boxed256([5, 0, 2, 0]);
    let no_inv = boxed256([3, 0, 6, 0]);
    let mod_odd = boxed256([3, 0, 12, 0]);
    let even = boxed256([2, 0, 4, 0]);
    let mod_even = boxed256([6, 0, 12, 0]);
    let most256 = black_box(<Boxed256 as FixedInteger>::max_value());

    assert!(allocates!(0, 0; div_a.checked_reduce_mod(&zero256)).is_none());
    assert!(allocates!(0, 0; div_a.checked_add_mod(&div_b, &zero256)).is_none());
    assert!(allocates!(0, 0; div_a.checked_sub_mod(&div_b, &zero256)).is_none());
    assert!(allocates!(0, 0; div_a.checked_neg_mod(&zero256)).is_none());
    assert!(allocates!(0, 0; div_a.checked_mul_mod(&div_b, &zero256)).is_none());
    assert!(allocates!(0, 0; div_a.checked_pow_mod(&one_limb, &zero256)).is_none());
    assert!(allocates!(0, 0; div_a.checked_inv_mod(&zero256)).is_none());

    allocates!(1 + WORK, WORK; div_a.reduce_mod(&div_b));
    allocates!(1, 0; div_a.reduce_mod(&one_limb));
    allocates!(1, 0; div_b.reduce_mod(&div_a));

    allocates!(1, 0; small_a.add_mod(&one_limb, &most256));
    allocates!(1, 0; small_a.sub_mod(&one_limb, &most256));
    allocates!(1, 0; one_limb.sub_mod(&small_a, &most256));
    allocates!(1, 0; small_a.neg_mod(&most256));

    allocates!(1 + WORK, WORK; div_a.add_mod(&one_limb, &div_b));
    allocates!(1 + WORK, WORK; one_limb.add_mod(&div_a, &div_b));
    allocates!(1 + WORK, WORK; div_a.sub_mod(&one_limb, &div_b));
    allocates!(1 + WORK, WORK; one_limb.sub_mod(&div_a, &div_b));
    allocates!(1 + WORK, WORK; div_a.neg_mod(&div_b));

    allocates!(1 + WORK, WORK; div_a.mul_mod(&div_b, &mod_odd));
    allocates!(1 + WORK, WORK; div_a.pow_mod(&one_limb, &mod_odd));
    allocates!(1, 0; two.pow_mod(&one_limb, &mod_odd));
    assert!(allocates!(1 + WORK, WORK; coprime.inv_mod(&mod_odd)).is_some());
    assert!(allocates!(1 + WORK, WORK; coprime.checked_inv_mod(&mod_odd)).is_some());
    assert!(allocates!(WORK, WORK; no_inv.inv_mod(&mod_odd)).is_none());
    assert!(allocates!(WORK, WORK; no_inv.checked_inv_mod(&mod_odd)).is_none());
    assert!(allocates!(0, 0; even.inv_mod(&mod_even)).is_none());
    assert!(allocates!(0, 0; even.checked_inv_mod(&mod_even)).is_none());

    let szero256 = black_box(<Boxed256Int as FixedInteger>::zero());
    let ssmall_a = black_box(Boxed256Int::from(-1_000_000i64));
    let sone_limb = black_box(Boxed256Int::from(7i64));
    let sexp_neg = black_box(Boxed256Int::from(-5i64));
    let sexp_m1 = black_box(Boxed256Int::from(-1i64));
    let sdiv_a = black_box(-Boxed256Int::from_limbs([5, 0, 0, 1]));
    let sdiv_b = black_box(-Boxed256Int::from_limbs([3, 1, 0, 0]));
    let scoprime = black_box(-Boxed256Int::from_limbs([5, 0, 2, 0]));
    let sno_inv = black_box(-Boxed256Int::from_limbs([3, 0, 6, 0]));
    let smod_odd = black_box(-Boxed256Int::from_limbs([3, 0, 12, 0]));
    let sval_even = black_box(-Boxed256Int::from_limbs([2, 0, 4, 0]));
    let smod_even = black_box(-Boxed256Int::from_limbs([6, 0, 12, 0]));
    let sleast256 = black_box(<Boxed256Int as FixedInteger>::min_value());

    assert!(allocates!(0, 0; sdiv_a.checked_reduce_mod(&szero256)).is_none());
    assert!(allocates!(0, 0; sdiv_a.checked_add_mod(&sdiv_b, &szero256)).is_none());
    assert!(allocates!(0, 0; sdiv_a.checked_sub_mod(&sdiv_b, &szero256)).is_none());
    assert!(allocates!(0, 0; sdiv_a.checked_neg_mod(&szero256)).is_none());
    assert!(allocates!(0, 0; sdiv_a.checked_mul_mod(&sdiv_b, &szero256)).is_none());
    assert!(allocates!(0, 0; sdiv_a.checked_pow_mod(&sexp_neg, &szero256)).is_none());
    assert!(allocates!(0, 0; sdiv_a.checked_inv_mod(&szero256)).is_none());

    allocates!(1 + WORK, WORK; sdiv_a.reduce_mod(&sdiv_b));
    allocates!(1 + WORK, WORK; sleast256.reduce_mod(&sdiv_b));
    allocates!(1, 0; sdiv_a.reduce_mod(&sone_limb));
    allocates!(1, 0; sdiv_b.reduce_mod(&sdiv_a));

    allocates!(1, 0; ssmall_a.add_mod(&sone_limb, &sleast256));
    allocates!(1, 0; ssmall_a.sub_mod(&sone_limb, &sleast256));
    allocates!(1, 0; ssmall_a.neg_mod(&sleast256));

    allocates!(1 + WORK, WORK; sdiv_a.add_mod(&sone_limb, &sdiv_b));
    allocates!(1 + WORK, WORK; sone_limb.add_mod(&sdiv_a, &sdiv_b));
    allocates!(1 + WORK, WORK; sdiv_a.sub_mod(&sone_limb, &sdiv_b));
    allocates!(1 + WORK, WORK; sone_limb.sub_mod(&sdiv_a, &sdiv_b));
    allocates!(1 + WORK, WORK; sdiv_a.neg_mod(&sdiv_b));
    allocates!(1 + WORK, WORK; sleast256.neg_mod(&sdiv_b));

    allocates!(1, 0; sdiv_a.mul_mod(&sdiv_b, &sone_limb));
    allocates!(1 + WORK, WORK; sdiv_a.mul_mod(&sdiv_b, &smod_odd));
    allocates!(1 + WORK, WORK; scoprime.pow_mod(&sone_limb, &smod_odd));
    allocates!(1 + WORK, WORK; scoprime.pow_mod(&sexp_neg, &smod_odd));
    assert!(allocates!(1 + WORK, WORK; scoprime.checked_pow_mod(&sexp_neg, &smod_odd)).is_some());
    assert!(allocates!(WORK, WORK; sno_inv.checked_pow_mod(&sexp_neg, &smod_odd)).is_none());
    assert!(allocates!(WORK, WORK; sno_inv.checked_pow_mod(&sexp_m1, &smod_odd)).is_none());
    assert!(allocates!(1 + WORK, WORK; scoprime.inv_mod(&smod_odd)).is_some());
    assert!(allocates!(1 + WORK, WORK; scoprime.checked_inv_mod(&smod_odd)).is_some());
    assert!(allocates!(WORK, WORK; sno_inv.inv_mod(&smod_odd)).is_none());
    assert!(allocates!(WORK, WORK; sno_inv.checked_inv_mod(&smod_odd)).is_none());
    assert!(allocates!(0, 0; sval_even.inv_mod(&smod_even)).is_none());
    assert!(allocates!(0, 0; sval_even.checked_pow_mod(&sexp_neg, &smod_even)).is_none());
    assert!(allocates!(0, 0; sval_even.checked_pow_mod(&sexp_m1, &smod_even)).is_none());

    let boxed65536 = |low: u64, second: u64, top: u64| -> Boxed65536 {
      let limbs: Box<[u64]> = (0..1024)
        .map(|i| match i {
          0 => low,
          1 => second,
          1023 => top,
          _ => 0,
        })
        .collect();
      let array: Box<[u64; 1024]> = limbs.try_into().expect("1024 limbs");
      black_box(Boxed65536::from(array))
    };

    let limit24k = usize::try_from(24_576u32).unwrap_or(usize::MAX);
    let limit48k = usize::try_from(49_152u32).unwrap_or(usize::MAX);
    let limit64k = usize::try_from(65_536u32).unwrap_or(usize::MAX);

    // Full-width odd 256-bit `pow_mod` takes the fixed-array path when its 18 arrays fit
    // `WORK_STACK`, and one temporary heap work block otherwise.
    let fixed_mod = boxed256([0xd1b5_4a32_d192_ed03, 1, 2, 0xc700_0000_0000_0001]);
    let fixed_exp = boxed256([65_537, 0, 0, 0]);
    let fixed256_work = usize::from(karat::WORK_STACK < 18 * 32);
    allocates!(1 + fixed256_work, fixed256_work; div_a.pow_mod(&fixed_exp, &fixed_mod));
    let sfixed_mod = black_box(Boxed256Int::from_limbs([
      0xd1b5_4a32_d192_ed03,
      1,
      2,
      0x4700_0000_0000_0001,
    ]));
    let sfixed_exp = black_box(Boxed256Int::from(65_537i64));
    allocates!(1 + fixed256_work, fixed256_work; sdiv_a.pow_mod(&sfixed_exp, &sfixed_mod));

    // Above the 512-byte box staging cap: one result allocation and at most one working block,
    // zero allocations on refused moduli.
    type Boxed8192 = Uint<U8192, Box<[u64; 128]>>;
    type Boxed8192Int = Int<U8192, Box<[u64; 128]>>;
    let mut u8k_a = [0u64; 128];
    let mut u8k_b = [0u64; 128];
    let mut u8k_m = [0u64; 128];
    u8k_a[..64].fill(0x9e37_79b9_7f4a_7c15);
    u8k_b[..64].fill(0xd1b5_4a32_d192_ed03);
    u8k_m[..128].fill(0x5555_5555_5555_5555);
    u8k_m[0] |= 1;
    let ua8k = black_box(Boxed8192::from_limbs(u8k_a));
    let ub8k = black_box(Boxed8192::from_limbs(u8k_b));
    let um8k = black_box(Boxed8192::from_limbs(u8k_m));
    let uzero8k = black_box(<Boxed8192 as FixedInteger>::zero());
    let ueven8k = black_box(Boxed8192::from_limbs({
      let mut w = u8k_m;
      w[0] &= !1;
      w
    }));
    let inv8k = 3u64;
    let redc8k_work = usize::from(karat::WORK_STACK < 5 * 1024);
    let mul8k_work = usize::from(karat::WORK_STACK < 7 * 1024);
    let limit74k = usize::try_from(74 * 1024u32).unwrap_or(usize::MAX);
    let pow8k_work = usize::from(karat::WORK_STACK < limit74k);
    assert!(allocates!(0, 0; ueven8k.inv_ring()).is_none());
    assert!(allocates!(1, 0; um8k.inv_ring()).is_some());
    assert!(allocates!(0, 0; ua8k.checked_mul_redc(&ub8k, &um8k, inv8k ^ 2)).is_none());
    assert!(allocates!(0, 0; ua8k.checked_square_redc(&um8k, inv8k ^ 2)).is_none());
    allocates!(1 + redc8k_work, redc8k_work; ua8k.mul_redc(&ub8k, &um8k, inv8k));
    allocates!(1 + redc8k_work, redc8k_work; ua8k.square_redc(&um8k, inv8k));
    assert!(allocates!(0, 0; ua8k.checked_add_mod(&ub8k, &uzero8k)).is_none());
    assert!(allocates!(0, 0; ua8k.checked_sub_mod(&ub8k, &uzero8k)).is_none());
    assert!(allocates!(0, 0; ua8k.checked_neg_mod(&uzero8k)).is_none());
    assert!(allocates!(0, 0; ua8k.checked_mul_mod(&ub8k, &uzero8k)).is_none());
    assert!(allocates!(0, 0; ua8k.checked_pow_mod(&ub8k, &uzero8k)).is_none());
    allocates!(1, 0; ua8k.add_mod(&ub8k, &um8k));
    allocates!(1, 0; ua8k.sub_mod(&ub8k, &um8k));
    allocates!(1, 0; ua8k.neg_mod(&um8k));
    allocates!(1 + mul8k_work, mul8k_work; ua8k.mul_mod(&ub8k, &um8k));
    let mut e8k_w = [0u64; 128];
    e8k_w[0] = 7;
    let e8k = black_box(Boxed8192::from_limbs(e8k_w));
    allocates!(1 + pow8k_work, pow8k_work; ua8k.pow_mod(&e8k, &um8k));

    let sa8k = black_box(-Boxed8192Int::from_limbs(u8k_a));
    let sb8k = black_box(Boxed8192Int::from_limbs(u8k_b));
    let sm8k = black_box(-Boxed8192Int::from_limbs(u8k_m));
    let szero8k = black_box(<Boxed8192Int as FixedInteger>::zero());
    let se8k = black_box(Boxed8192Int::from_limbs(e8k_w));
    assert!(allocates!(0, 0; sa8k.checked_add_mod(&sb8k, &szero8k)).is_none());
    assert!(allocates!(0, 0; sa8k.checked_pow_mod(&se8k, &szero8k)).is_none());
    allocates!(1, 0; sa8k.add_mod(&sb8k, &sm8k));
    allocates!(1, 0; sa8k.sub_mod(&sb8k, &sm8k));
    allocates!(1, 0; sa8k.neg_mod(&sm8k));
    allocates!(1 + mul8k_work, mul8k_work; sa8k.mul_mod(&sb8k, &sm8k));
    allocates!(1 + pow8k_work, pow8k_work; sa8k.pow_mod(&se8k, &sm8k));
    if !cfg!(miri)
      && !cfg!(debug_assertions)
      && karat::WORK_STACK < usize::MAX
      && karat::WORK_STACK <= limit64k
    {
      let base65536 = boxed65536(0x1234_5678_9abc_def1, 0, 0x7fff_ffff_ffff_ffff);
      let exp65536 = boxed65536(0xd1b5_4a32_d192_ed03, 0x9e37_79b9_7f4a_7c15, 0);
      let odd65536 = boxed65536(0xd1b5_4a32_d192_ed03, 0, 0x9000_0000_0000_0001);
      let no_inv65536 = boxed65536(3, 0, 0x3000_0000_0000_0000);
      let mod_odd65536 = boxed65536(9, 0, 0x9000_0000_0000_0000);
      let even65536 = boxed65536(10, 0, 0x4000_0000_0000_0000);
      let mod_even65536 = boxed65536(6, 0, 0x9000_0000_0000_0000);
      let ring64k_work = (karat::WORK_STACK < limit24k) as usize;
      assert!(allocates!(1 + ring64k_work, ring64k_work; odd65536.inv_ring()).is_some());
      let gcd64k_work = (karat::WORK_STACK < limit48k) as usize;
      allocates!(1 + gcd64k_work, gcd64k_work; base65536.gcd(&odd65536));
      allocates!(4, 1; base65536.extended_gcd(&odd65536));
      assert!(allocates!(2, 1; base65536.inv_mod(&odd65536)).is_some());
      assert!(allocates!(2, 1; base65536.checked_inv_mod(&odd65536)).is_some());
      assert!(allocates!(1, 1; no_inv65536.inv_mod(&mod_odd65536)).is_none());
      assert!(allocates!(0, 0; even65536.inv_mod(&mod_even65536)).is_none());
      allocates!(2, 1; base65536.pow_mod(&exp65536, &odd65536));
      assert!(allocates!(2, 1; base65536.checked_pow_mod(&exp65536, &odd65536)).is_some());
    } else {
      let _ = boxed65536;
    }
  }

  /// Inline integers' operators, trait methods, and inherent non-`const` `widening_mul` use heap
  /// working space under `small-stack`, while inherent `const fn` methods always keep working
  /// space on the stack.
  #[test]
  #[allow(clippy::op_ref, reason = "the operators on references are under test")]
  fn inline_twin_working_space() {
    let inline_a = black_box(Inline::from_limbs([5, 0, 0, 1]));
    let inline_b = black_box(Inline::from_limbs([3, 1, 0, 0]));
    let odd_inline = black_box(Inline::MAX);
    let inline_coprime = black_box(Inline::from_limbs([5, 0, 2, 0]));
    let inline_mod = black_box(Inline::from_limbs([3, 0, 12, 0]));
    allocates!(INLINE_WORK, INLINE_WORK; &inline_a / &inline_b);
    allocates!(INLINE_WORK, INLINE_WORK; &inline_a % &inline_b);
    let checked =
      allocates!(INLINE_WORK, INLINE_WORK; CheckedOps::checked_div(&inline_a, &inline_b));
    assert!(checked.is_some());
    assert!(allocates!(0, 0; inline_a.checked_div(&inline_b)).is_some());
    allocates!(INLINE_WORK, INLINE_WORK; IntegerMath::gcd(&inline_a, &inline_b));
    allocates!(0, 0; inline_a.gcd(&inline_b));
    allocates!(INLINE_WORK, INLINE_WORK; ExtendedGcd::extended_gcd(&inline_a, &inline_b));
    allocates!(0, 0; inline_a.extended_gcd(&inline_b));
    assert!(allocates!(0, 0; UnsignedMath::inv_ring(&odd_inline)).is_some());
    assert!(allocates!(0, 0; odd_inline.inv_ring()).is_some());
    allocates!(0, 0; UnsignedMath::mul_redc(&inline_a, &inline_b, &odd_inline, 1));
    allocates!(INLINE_WORK, INLINE_WORK; UnsignedMath::square_redc(&inline_a, &odd_inline, 1));
    allocates!(0, 0; inline_a.square_redc(&odd_inline, 1));
    allocates!(INLINE_WORK, INLINE_WORK; ModularOps::mul_mod(&inline_a, &inline_b, &inline_mod));
    allocates!(0, 0; inline_a.mul_mod(&inline_b, &inline_mod));
    allocates!(INLINE_WORK, INLINE_WORK; ModularOps::pow_mod(&inline_a, &inline_b, &inline_mod));
    allocates!(0, 0; inline_a.pow_mod(&inline_b, &inline_mod));
    assert!(
      allocates!(INLINE_WORK, INLINE_WORK; ModularOps::inv_mod(&inline_coprime, &inline_mod))
        .is_some()
    );
    assert!(allocates!(0, 0; inline_coprime.inv_mod(&inline_mod)).is_some());

    let sinline_a = black_box(-Inline256Int::from_limbs([5, 0, 0, 1]));
    let sinline_b = black_box(-Inline256Int::from_limbs([3, 1, 0, 0]));
    let sinline_coprime = black_box(-Inline256Int::from_limbs([5, 0, 2, 0]));
    let sinline_no_inv = black_box(-Inline256Int::from_limbs([3, 0, 6, 0]));
    let sinline_mod = black_box(-Inline256Int::from_limbs([3, 0, 12, 0]));
    let sinline_exp = black_box(Inline256Int::from(-5i64));
    allocates!(INLINE_WORK, INLINE_WORK; ModularOps::mul_mod(&sinline_a, &sinline_b, &sinline_mod));
    allocates!(0, 0; sinline_a.mul_mod(&sinline_b, &sinline_mod));
    allocates!(
      INLINE_WORK,
      INLINE_WORK;
      ModularOps::pow_mod(&sinline_coprime, &sinline_exp, &sinline_mod)
    );
    allocates!(0, 0; sinline_coprime.pow_mod(&sinline_exp, &sinline_mod));
    assert!(
      allocates!(
        INLINE_WORK,
        INLINE_WORK;
        ModularOps::checked_pow_mod(&sinline_no_inv, &sinline_exp, &sinline_mod)
      )
      .is_none()
    );
    assert!(allocates!(0, 0; sinline_no_inv.checked_pow_mod(&sinline_exp, &sinline_mod)).is_none());
    assert!(
      allocates!(INLINE_WORK, INLINE_WORK; ModularOps::inv_mod(&sinline_coprime, &sinline_mod))
        .is_some()
    );
    assert!(allocates!(0, 0; sinline_coprime.inv_mod(&sinline_mod)).is_some());

    let inline32_a = black_box(Inline4096::from_limbs(limbs_at(32, 3)));
    let inline32_b = black_box(Inline4096::from_limbs(limbs_at(32, 5)));
    let odd4096 = black_box(Inline4096::MAX);
    let (a32, b32, m32) = (&inline32_a, &inline32_b, &odd4096);
    allocates!(INLINE_WORK, INLINE_WORK; a32 * b32);
    assert!(allocates!(0, 0; inline32_a.checked_mul(&inline32_b)).is_some());
    allocates!(INLINE_WORK, INLINE_WORK; inline32_a.widening_mul(&inline32_b));
    allocates!(INLINE_WORK, INLINE_WORK; UnsignedMath::mul_redc(a32, b32, m32, 1));
    allocates!(0, 0; inline32_a.mul_redc(&inline32_b, &odd4096, 1));
  }

  /// `Wrapping` and `Saturating` pass `Token::with_heap(R::HEAP)` on every `*`, `/`, `%` and
  /// `Product`: `Box` storages spill working space above `WORK_STACK` even without `small-stack`
  /// (including under `--cfg karat_work_stack = "0"` and at 65536 bits), while inline storages
  /// spill only under `small-stack`.
  #[test]
  fn wrapper_working_space() {
    // 4096-bit `*`, `*=`, `Product` and `pow` on `Box`. A product of 32 limbs by 32, and of the 63
    // limbs that it gives by 32, needs 32 limbs (256 bytes) of working space, which the local
    // buffer holds from a `WORK_STACK` of 256 bytes up: only a limit of zero takes a block
    // (`WORK`). The square of 32 limbs, which the result holds whole, needs none.
    let a32 = Wrapping(boxed4096(32, 3));
    let b32 = Wrapping(boxed4096(32, 5));
    allocates!(1 + WORK, WORK; &a32 * &b32);
    let (oa, ob) = (black_box(a32.clone()), black_box(b32.clone()));
    allocates!(WORK, 1 + WORK; oa * ob);
    let mut ma = black_box(a32.clone());
    allocates!(WORK, WORK; ma *= &b32);
    allocates!(WORK, WORK; ma *= &b32.0);
    let mut ma_raw = black_box(a32.clone());
    allocates!(WORK, WORK; ma_raw *= &b32.0);
    let w_items = [black_box(a32.clone()), black_box(b32.clone())];
    allocates!(1 + WORK, WORK; w_items.iter().product::<Wrapping<Boxed4096>>());
    allocates!(WORK, 1 + WORK; w_items.into_iter().product::<Wrapping<Boxed4096>>());
    allocates!(1, 0; a32.pow(2));

    let sa32 = Saturating(boxed4096(32, 3));
    let sb32 = Saturating(boxed4096(32, 5));
    allocates!(1 + WORK, WORK; &sa32 * &sb32);
    let (soa, sob) = (black_box(sa32.clone()), black_box(sb32.clone()));
    allocates!(WORK, 1 + WORK; soa * sob);
    let mut sma = black_box(sa32.clone());
    allocates!(WORK, WORK; sma *= &sb32);
    // The bit lengths prove that the product of 63 limbs by 32 overflows.
    allocates!(0, 0; sma *= &sb32.0);
    let s_items = [black_box(sa32.clone()), black_box(sb32.clone())];
    allocates!(1 + WORK, WORK; s_items.iter().product::<Saturating<Boxed4096>>());
    allocates!(WORK, 1 + WORK; s_items.into_iter().product::<Saturating<Boxed4096>>());
    allocates!(1, 0; sa32.pow(2));

    // Signed 4096-bit Karatsuba `*` and `Product` on `Wrapping` and `Saturating`.
    let sia = Wrapping(black_box(-Boxed4096Int::from_limbs(limbs_at(32, 3))));
    let sib = Wrapping(black_box(Boxed4096Int::from_limbs(limbs_at(32, 5))));
    allocates!(1 + WORK, WORK; &sia * &sib);
    let s_sia = Saturating(sia.0.clone());
    let s_sib = Saturating(sib.0.clone());
    allocates!(1 + WORK, WORK; &s_sia * &s_sib);
    let si_items = [s_sia, s_sib];
    allocates!(1 + WORK, WORK; si_items.iter().product::<Saturating<Boxed4096Int>>());

    // 256-bit multi-limb `/` and `%` on `Box`: 2-limb divisors spill `WORK`, 1-limb divisors
    // (including `MIN / -1` and `MIN % -1`) do not.
    let div_a = Wrapping(boxed256([5, 0, 0, 1]));
    let div_b = Wrapping(boxed256([3, 1, 0, 0]));
    let one_limb = Wrapping(boxed256([7, 0, 0, 0]));
    allocates!(1 + WORK, WORK; &div_a / &div_b);
    allocates!(1 + WORK, WORK; &div_a % &div_b);
    allocates!(1, 0; &div_a / &one_limb);
    let mut mdiv = black_box(div_a.clone());
    allocates!(WORK, WORK; mdiv /= &div_b);
    allocates!(WORK, WORK; mdiv %= &div_b);

    let sdiv_a = Saturating(div_a.0);
    let sdiv_b = Saturating(div_b.0);
    allocates!(1 + WORK, WORK; &sdiv_a / &sdiv_b);
    allocates!(1 + WORK, WORK; &sdiv_a % &sdiv_b);
    let mut smdiv = black_box(sdiv_a.clone());
    allocates!(WORK, WORK; smdiv /= &sdiv_b);
    allocates!(WORK, WORK; smdiv %= &sdiv_b);

    let least256 = black_box(<Boxed256Int as FixedInteger>::min_value());
    let m1_256 = black_box(Boxed256Int::from(-1i64));
    let sdiv256 = black_box(-Boxed256Int::from_limbs([3, 1, 0, 0]));
    let w_least256 = Wrapping(least256.clone());
    let w_m1_256 = Wrapping(m1_256.clone());
    let w_sdiv256 = Wrapping(sdiv256.clone());
    let s_least256 = Saturating(least256);
    let s_m1_256 = Saturating(m1_256);
    let s_sdiv256 = Saturating(sdiv256);
    allocates!(1, 0; &w_least256 / &w_m1_256);
    allocates!(1, 0; &w_least256 % &w_m1_256);
    allocates!(1, 0; &s_least256 / &s_m1_256);
    allocates!(1 + WORK, WORK; &w_least256 / &w_sdiv256);
    allocates!(1 + WORK, WORK; &s_least256 % &s_sdiv256);

    // Inline twins spill working space only when `small-stack` is enabled (`INLINE_WORK`).
    let in_a = Wrapping(black_box(Inline::from_limbs([5, 0, 0, 1])));
    let in_b = Wrapping(black_box(Inline::from_limbs([3, 1, 0, 0])));
    let (in_ar, in_br) = (&in_a, &in_b);
    allocates!(INLINE_WORK, INLINE_WORK; in_ar / in_br);
    allocates!(INLINE_WORK, INLINE_WORK; in_ar % in_br);
    let sin_a = Saturating(in_a.0);
    let sin_b = Saturating(in_b.0);
    let (sin_ar, sin_br) = (&sin_a, &sin_b);
    allocates!(INLINE_WORK, INLINE_WORK; sin_ar / sin_br);
    allocates!(INLINE_WORK, INLINE_WORK; sin_ar % sin_br);

    let in32_a = Wrapping(black_box(Inline4096::from_limbs(limbs_at(32, 3))));
    let in32_b = Wrapping(black_box(Inline4096::from_limbs(limbs_at(32, 5))));
    let (in32_ar, in32_br) = (&in32_a, &in32_b);
    allocates!(INLINE_WORK, INLINE_WORK; in32_ar * in32_br);
    let in32_items = [in32_a, in32_b];
    allocates!(INLINE_WORK, INLINE_WORK; in32_items.iter().product::<Wrapping<Inline4096>>());
    let sin32_a = Saturating(in32_items[0].0);
    let sin32_b = Saturating(in32_items[1].0);
    let (sin32_ar, sin32_br) = (&sin32_a, &sin32_b);
    allocates!(INLINE_WORK, INLINE_WORK; sin32_ar * sin32_br);

    // 65536-bit `Box` (`[u64; 1024]`, 8192 bytes per array): `*`, `/` and `%` declare 4 arrays
    // (32768 bytes), spilling whenever `WORK_STACK < 32768`.
    let make65536 = |low: u64, mid: u64, top: u64| -> Boxed65536 {
      let limbs: Box<[u64]> = (0..1024)
        .map(|i| match i {
          0 => low,
          512 => mid,
          1023 => top,
          _ => 0,
        })
        .collect();
      let array: Box<[u64; 1024]> = limbs.try_into().expect("1024 limbs");
      black_box(Boxed65536::from(array))
    };
    let limit32k = usize::try_from(32_768u32).unwrap_or(usize::MAX);
    let limit64k = usize::try_from(65_536u32).unwrap_or(usize::MAX);
    if !cfg!(miri)
      && !cfg!(debug_assertions)
      && karat::WORK_STACK < usize::MAX
      && karat::WORK_STACK <= limit64k
    {
      let work32k = (karat::WORK_STACK < limit32k) as usize;
      let w64_a = Wrapping(make65536(3, 7, 1));
      let w64_b = Wrapping(make65536(5, 11, 0));
      allocates!(1 + work32k, work32k; &w64_a * &w64_b);
      allocates!(1 + work32k, work32k; &w64_a / &w64_b);
      allocates!(1 + work32k, work32k; &w64_a % &w64_b);
      let s64_a = Saturating(w64_a.0);
      let s64_b = Saturating(w64_b.0);
      // The bit lengths prove the overflow.
      allocates!(1, 0; &s64_a * &s64_b);
      allocates!(1 + work32k, work32k; &s64_a / &s64_b);
      allocates!(1 + work32k, work32k; &s64_a % &s64_b);
    } else {
      let _ = make65536;
    }
  }
}

/// Allocation counts for [`FixedBytes`] over heap storages (`Box`, `Rc`, `Arc`, and
/// `triomphe::Arc`).
mod fixed_bytes {
  use super::*;

  const RAW_A: [u8; 32] = [
    0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32, 0x10,
    0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff, 0x00,
  ];
  const RAW_B: [u8; 32] = [
    0xaa, 0x55, 0xaa, 0x55, 0x0f, 0xf0, 0x0f, 0xf0, 0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0,
    0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0xf1, 0xe2, 0xd3, 0xc4, 0xb5, 0xa6, 0x97, 0x88,
  ];
  const HEX_A: &str = "0x0123456789abcdeffedcba9876543210112233445566778899aabbccddeeff00";
  const HEX_BAD_DIGIT: &str = "0x0123456789abcdeffedcba9876543210112233445566778899aabbccddeeff0g";
  const HEX_OVERFLOW_130: &str = "0x0400000000000000000000000000000000";

  const OK_130: [u8; 17] = [
    0x03, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff,
    0x42,
  ];
  const BAD_130: [u8; 17] = [
    0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00,
  ];

  /// Hashing allocates nothing at any width, inline and in a heap storage.
  #[test]
  fn hashing_allocates_nothing() {
    use std::hash::{DefaultHasher, Hash};

    use karat::typenum::{Add1, U65536};

    type Width = Add1<U65536>;

    let mut hasher = DefaultHasher::new();
    let wide = black_box(FixedBytes::<Width, [u64; 2048]>::ZERO);
    allocates!(0, 0; wide.hash(&mut hasher));
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      let boxed = black_box(FixedBytes::<Width, Box<[u64; 2048]>>::zero());
      allocates!(0, 0; boxed.hash(&mut hasher));
      let shared = black_box(FixedBytes::<U256, Rc<[u64; 4]>>::from_be_bytes(RAW_A));
      allocates!(0, 0; shared.hash(&mut hasher));
    }
  }

  // Wide padded storage (520 bytes > 512) exercises in-place allocation for every moved
  // operation on both `FixedBytes` and `FixedHash`, plus zero allocations on refused inputs.
  macro_rules! bytes_direct_results {
    ($pointer:ident, $shared:literal) => {{
      type Wide = FixedBytes<U4096, $pointer<[u64; 65]>>;
      type Partial = FixedBytes<U4095, $pointer<[u64; 65]>>;
      type WideHash = FixedHash<U4096, $pointer<[u64; 65]>>;
      type PartialHash = FixedHash<U4095, $pointer<[u64; 65]>>;

      let shared: bool = $shared;
      let raw_a = [0x5au8; 512];
      let raw_b = [0xa5u8; 512];
      let mut ok_partial = [0x5au8; 512];
      ok_partial[0] &= 0x7f;
      let mut bad_partial = [0x00u8; 512];
      bad_partial[0] = 0x80;
      let too_long = [0u8; 513];

      let hex_a = format!("0x{}", "5a".repeat(512));
      let hex_bad_digit = format!("0x{}5g", "5a".repeat(511));
      let hex_bad_partial = format!("0x80{}", "00".repeat(511));
      let hex_bare = "5a".repeat(512);

      let z = allocates!(1, 0; Wide::zero());
      assert_eq!(z.as_words()[0], 0);
      let rep = allocates!(1, 0; Wide::repeat_byte(0x5a));
      assert_eq!(rep.as_words()[0], 0);
      let a = allocates!(1, 0; Wide::from_be_bytes(black_box(raw_a)));
      let b = allocates!(1, 0; Wide::from_be_bytes(black_box(raw_b)));
      assert_eq!(a.as_words()[0], 0);
      assert_eq!(allocates!(1, 0; Wide::from_le_bytes(black_box(raw_a))).as_words()[0], 0);
      assert_eq!(allocates!(1, 0; Wide::from_ne_bytes(black_box(raw_a))).as_words()[0], 0);

      assert!(allocates!(1, 0; Partial::checked_from_be_bytes(black_box(ok_partial))).is_some());
      assert!(allocates!(0, 0; Partial::checked_from_be_bytes(black_box(bad_partial))).is_none());
      let mut ok_partial_le = ok_partial;
      ok_partial_le.reverse();
      let mut bad_partial_le = bad_partial;
      bad_partial_le.reverse();
      assert!(allocates!(1, 0; Partial::checked_from_le_bytes(black_box(ok_partial_le))).is_some());
      assert!(allocates!(0, 0; Partial::checked_from_le_bytes(black_box(bad_partial_le))).is_none());

      assert!(allocates!(1, 0; Wide::try_from_slice(black_box(&raw_a))).is_ok());
      assert!(allocates!(0, 0; Wide::try_from_slice(black_box(&raw_a[..511]))).is_err());
      assert!(allocates!(0, 0; Partial::try_from_slice(black_box(&bad_partial))).is_err());

      assert!(allocates!(1, 0; Wide::left_padding_from(black_box(&raw_a[..16]))).is_some());
      assert!(allocates!(0, 0; Wide::left_padding_from(black_box(&too_long))).is_none());
      assert!(allocates!(1, 0; Wide::right_padding_from(black_box(&raw_a[..16]))).is_some());
      assert!(allocates!(0, 0; Wide::right_padding_from(black_box(&too_long))).is_none());

      assert!(allocates!(1, 0; Wide::try_from_hex_str(black_box(&hex_a))).is_ok());
      assert!(allocates!(1, 0; Wide::try_from_hex_str(black_box(&hex_bare))).is_ok());
      assert!(allocates!(0, 0; Wide::try_from_hex_str(black_box("0x00"))).is_err());
      assert!(allocates!(0, 0; Wide::try_from_hex_str(black_box(&hex_bad_digit))).is_err());
      assert!(allocates!(0, 0; Partial::try_from_hex_str(black_box(&hex_bad_partial))).is_err());

      assert!(allocates!(1, 0; black_box(hex_a.as_str()).parse::<Wide>()).is_ok());
      assert!(allocates!(0, 0; black_box(hex_bare.as_str()).parse::<Wide>()).is_err());
      assert!(allocates!(0, 0; black_box(hex_bad_digit.as_str()).parse::<Wide>()).is_err());
      assert!(allocates!(0, 0; black_box(hex_bad_partial.as_str()).parse::<Partial>()).is_err());

      let uint = black_box(a.to_uint_be());
      assert_eq!(allocates!(1, 0; Wide::from_uint_be(uint)).as_words()[0], 0);
      let uint_le = black_box(allocates!(0, 0; a.to_uint_le()));
      assert_eq!(allocates!(1, 0; Wide::from_uint_le(uint_le)).as_words()[0], 0);

      let witness = shared.then(|| (a.clone(), std::ptr::from_ref(a.as_words())));
      let r_and = allocates!(1, 0; &a & &b);
      let r_or = allocates!(1, 0; &a | &b);
      let r_xor = allocates!(1, 0; &a ^ &b);
      let r_not = allocates!(1, 0; !&a);
      let r_shl = allocates!(1, 0; &a << 137u32);
      let r_shr = allocates!(1, 0; &a >> 137u32);
      let r_rol = allocates!(1, 0; a.rotate_left(137));
      let r_ror = allocates!(1, 0; a.rotate_right(137));
      let r_rev = allocates!(1, 0; a.reverse_bits());
      let r_swp = allocates!(1, 0; a.swap_bytes());
      for res in [
        &r_and, &r_or, &r_xor, &r_not, &r_shl, &r_shr, &r_rol, &r_ror, &r_rev, &r_swp,
      ] {
        assert_eq!(res.as_words()[0], 0);
      }
      if let Some((kept, addr)) = witness {
        assert_eq!(std::ptr::from_ref(kept.as_words()), addr);
        assert_eq!(kept, a);
        assert_ne!(std::ptr::from_ref(r_xor.as_words()), addr);
      }

      // `FixedHash` direct-result rows and zero-allocation `common_prefix_len`.
      let ha = allocates!(1, 0; WideHash::repeat_byte(0x5a));
      let hb = allocates!(1, 0; WideHash::from_be_bytes(black_box(raw_b)));
      assert!(allocates!(1, 0; WideHash::try_from_slice(black_box(&raw_a))).is_ok());
      assert!(allocates!(1, 0; WideHash::try_from_hex_str(black_box(&hex_a))).is_ok());
      assert!(allocates!(1, 0; black_box(hex_a.as_str()).parse::<WideHash>()).is_ok());
      assert!(allocates!(0, 0; PartialHash::try_from_slice(black_box(&bad_partial))).is_err());
      assert!(
        allocates!(0, 0; PartialHash::try_from_hex_str(black_box(&hex_bad_partial))).is_err()
      );
      assert_eq!(allocates!(1, 0; &ha ^ &hb).as_words()[0], 0);
      assert_eq!(allocates!(1, 0; ha.xor_distance(&hb)).as_words()[0], 0);
      assert_eq!(allocates!(1, 0; &ha << 73u32).as_words()[0], 0);
      assert_eq!(allocates!(1, 0; ha.rotate_left(73)).as_words()[0], 0);
      assert_eq!(allocates!(1, 0; ha.reverse_bits()).as_words()[0], 0);
      assert_eq!(allocates!(1, 0; ha.swap_bytes()).as_words()[0], 0);
      assert_eq!(allocates!(0, 0; ha.common_prefix_len(&hb)), 0);
    }};
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  mod boxed {
    use karat::{
      FixedHash,
      typenum::{U160, U4095, U4096},
    };

    use super::*;

    type Box256 = FixedBytes<U256, Box<[u64; 4]>>;
    type Box160 = FixedBytes<U160, Box<[u8; 20]>>;
    type Box130 = FixedBytes<U130, Box<[u8; 17]>>;
    type Box0 = FixedBytes<U0, Box<[u8; 0]>>;

    fn pair() -> (Box256, Box256) {
      (
        black_box(Box256::from_be_bytes(RAW_A)),
        black_box(Box256::from_be_bytes(RAW_B)),
      )
    }

    #[test]
    fn construction_and_errors() {
      let zeroed = ZEROED.get();
      allocates!(1, 0; Box256::zero());
      allocates!(1, 0; Box256::default());
      allocates!(1, 0; <Box256 as FixedByteSeq>::zero());
      assert_eq!(
        ZEROED.get().wrapping_sub(zeroed),
        3,
        "zero allocates zeroed memory"
      );

      allocates!(0, 0; Box0::zero());
      allocates!(0, 0; Box0::zero().to_vec());

      allocates!(1, 0; Box256::repeat_byte(0xaa));
      allocates!(1, 0; Box256::from_be_bytes(black_box(RAW_A)));
      allocates!(1, 0; Box256::from_le_bytes(black_box(RAW_A)));
      allocates!(1, 0; Box256::from_ne_bytes(black_box(RAW_A)));
      assert!(allocates!(1, 0; Box256::checked_from_be_bytes(black_box(RAW_A))).is_some());
      assert!(allocates!(1, 0; Box256::checked_from_le_bytes(black_box(RAW_A))).is_some());
      assert!(allocates!(1, 0; Box256::checked_from_ne_bytes(black_box(RAW_A))).is_some());
      assert!(allocates!(1, 0; Box130::checked_from_be_bytes(black_box(OK_130))).is_some());
      assert!(allocates!(0, 0; Box130::checked_from_be_bytes(black_box(BAD_130))).is_none());
      let mut ok_130_le = OK_130;
      ok_130_le.reverse();
      let mut bad_130_le = BAD_130;
      bad_130_le.reverse();
      assert!(allocates!(1, 0; Box130::checked_from_le_bytes(black_box(ok_130_le))).is_some());
      assert!(allocates!(0, 0; Box130::checked_from_le_bytes(black_box(bad_130_le))).is_none());

      assert!(allocates!(1, 0; Box130::try_from_slice(black_box(&OK_130))).is_ok());
      assert!(allocates!(0, 0; Box130::try_from_slice(black_box(&[0u8; 16]))).is_err());
      assert!(allocates!(0, 0; Box130::try_from_slice(black_box(&BAD_130))).is_err());

      assert!(allocates!(1, 0; Box256::left_padding_from(black_box(&[1, 2, 3, 4]))).is_some());
      assert!(allocates!(0, 0; Box256::left_padding_from(black_box(&[0u8; 33]))).is_none());
      assert!(allocates!(1, 0; Box256::right_padding_from(black_box(&[1, 2, 3, 4]))).is_some());
      assert!(allocates!(0, 0; Box256::right_padding_from(black_box(&[0u8; 33]))).is_none());

      assert!(allocates!(1, 0; black_box(HEX_A).parse::<Box256>()).is_ok());
      assert!(allocates!(0, 0; black_box("deadbeef").parse::<Box256>()).is_err());
      assert!(allocates!(0, 0; black_box("0x00").parse::<Box256>()).is_err());
      assert!(allocates!(0, 0; black_box(HEX_BAD_DIGIT).parse::<Box256>()).is_err());
      assert!(allocates!(0, 0; black_box(HEX_OVERFLOW_130).parse::<Box130>()).is_err());

      let inline = black_box(B256::from_be_bytes(RAW_A));
      let u = black_box(inline.to_uint_be());
      let fbits = black_box(inline.to_fixed_bits_be());
      allocates!(1, 0; Box256::from_uint_be(u));
      allocates!(1, 0; Box256::from_fixed_bits_be(fbits));
      let u_le = black_box(inline.to_uint_le());
      let fbits_le = black_box(inline.to_fixed_bits_le());
      allocates!(1, 0; Box256::from_uint_le(u_le));
      allocates!(1, 0; Box256::from_fixed_bits_le(fbits_le));

      let (a, _) = pair();
      allocates!(1, 0; a.clone());
    }

    #[test]
    fn operators_and_in_place_reuse() {
      let (a, b) = pair();
      allocates!(1, 0; &a & &b);
      allocates!(1, 0; &a | &b);
      allocates!(1, 0; &a ^ &b);
      allocates!(1, 0; !&a);
      allocates!(1, 0; &a << 7u32);
      allocates!(1, 0; &a >> 7u32);
      allocates!(1, 0; a.reverse_bits());
      allocates!(1, 0; a.rotate_left(13));
      allocates!(1, 0; a.rotate_right(13));
      allocates!(1, 0; a.swap_bytes());

      // Owned operands reuse their box in place, freeing any second owned box.
      let (a, b) = pair();
      let addr_a = std::ptr::from_ref(a.as_words());
      let res = allocates!(0, 0; a & &b);
      assert_eq!(std::ptr::from_ref(res.as_words()), addr_a);

      let (a, b) = pair();
      let addr_b = std::ptr::from_ref(b.as_words());
      let res = allocates!(0, 0; &a | b);
      assert_eq!(std::ptr::from_ref(res.as_words()), addr_b);

      let (a, b) = pair();
      let addr_a = std::ptr::from_ref(a.as_words());
      let res = allocates!(0, 1; a ^ b);
      assert_eq!(std::ptr::from_ref(res.as_words()), addr_a);

      let (a, _) = pair();
      let addr_a = std::ptr::from_ref(a.as_words());
      let res = allocates!(0, 0; !a);
      assert_eq!(std::ptr::from_ref(res.as_words()), addr_a);

      let (a, _) = pair();
      let addr_a = std::ptr::from_ref(a.as_words());
      let res = allocates!(0, 0; a << 11u32);
      assert_eq!(std::ptr::from_ref(res.as_words()), addr_a);

      let (a, _) = pair();
      let addr_a = std::ptr::from_ref(a.as_words());
      let res = allocates!(0, 0; a >> 11u32);
      assert_eq!(std::ptr::from_ref(res.as_words()), addr_a);

      // Compound assignments, `set_bit`, and `clone_from` mutate in place without allocating.
      let (mut a, b) = pair();
      let addr_a = std::ptr::from_ref(a.as_words());
      allocates!(0, 0; a &= &b);
      allocates!(0, 0; a |= &b);
      allocates!(0, 0; a ^= &b);
      allocates!(0, 0; a <<= 9u32);
      allocates!(0, 0; a >>= 3u32);
      allocates!(0, 0; a.set_bit(100, true));
      allocates!(0, 0; a.clone_from(&b));
      assert_eq!(std::ptr::from_ref(a.as_words()), addr_a);

      let (_, owned) = pair();
      allocates!(0, 1; a ^= owned);
      assert_eq!(std::ptr::from_ref(a.as_words()), addr_a);
    }

    #[test]
    fn pointers_reads_and_panics() {
      let ptr = black_box(Box::new([1u64, 2, 3, 4]));
      let addr = std::ptr::from_ref(&*ptr);
      let fb = allocates!(0, 0; Box256::from(ptr));
      assert_eq!(std::ptr::from_ref(fb.as_words()), addr);
      let ptr = allocates!(0, 0; Box::<[u64; 4]>::from(fb));
      assert_eq!(std::ptr::from_ref(&*ptr), addr);

      let ptr20 = black_box(Box::new([0x11u8; 20]));
      let addr20 = std::ptr::from_ref(&*ptr20);
      let fb20 = allocates!(0, 0; Box160::from(ptr20));
      assert_eq!(std::ptr::from_ref(fb20.as_bytes()), addr20);
      let ptr20 = allocates!(0, 0; Box::<[u8; 20]>::from(fb20));
      assert_eq!(std::ptr::from_ref(&*ptr20), addr20);

      let (a, b) = pair();
      let mut buf = [0u8; 32];
      allocates!(0, 0; a == b);
      allocates!(0, 0; a < b);
      allocates!(0, 0; a.cmp(&b));
      allocates!(0, 0; a.is_zero());
      allocates!(0, 0; a.byte(0));
      allocates!(0, 0; a.bit(5));
      allocates!(0, 0; a.count_ones());
      allocates!(0, 0; a.count_zeros());
      allocates!(0, 0; a.leading_zeros());
      allocates!(0, 0; a.trailing_zeros());
      allocates!(0, 0; a.leading_ones());
      allocates!(0, 0; a.trailing_ones());
      allocates!(0, 0; a.highest_one());
      allocates!(0, 0; a.lowest_one());
      allocates!(0, 0; a.to_be_bytes());
      allocates!(0, 0; a.to_le_bytes());
      allocates!(0, 0; a.to_ne_bytes());
      allocates!(0, 0; a.copy_be_bytes_to(&mut buf));
      assert_eq!(allocates!(0, 0; a.try_copy_be_bytes_to(&mut buf)), Ok(()));
      allocates!(0, 0; a.copy_le_bytes_to(&mut buf));
      assert_eq!(allocates!(0, 0; a.try_copy_le_bytes_to(&mut buf)), Ok(()));
      allocates!(0, 0; a.to_uint_be());
      allocates!(0, 0; a.to_uint_le());
      allocates!(0, 0; a.to_fixed_bits_be());
      allocates!(0, 0; a.to_fixed_bits_le());
      allocates!(0, 0; a.split::<U128, U128>());
      allocates!(0, 0; a.split_at::<U128>());
      allocates!(0, 0; a.concat(&b));

      assert_eq!(allocates!(1, 0; a.to_vec()).len(), 32);
      // A vector takes over the box of the bytes that it holds. Words, and bytes with some to
      // spare, are copied.
      let (owned, _) = pair();
      assert_eq!(allocates!(1, 1; Vec::<u8>::from(owned)).len(), 32);
      let padded = black_box(FixedBytes::<U160, Box<[u8; 32]>>::repeat_byte(0x11));
      assert_eq!(allocates!(1, 1; Vec::<u8>::from(padded)), [0x11; 20]);
      let filled = black_box(Box160::repeat_byte(0x11));
      let address = filled.as_slice().as_ptr();
      let bytes = allocates!(0, 0; Vec::<u8>::from(filled));
      assert_eq!(
        (bytes.as_ptr(), bytes.as_slice()),
        (address, &[0x11; 20][..])
      );
      let partial = black_box(Box130::try_from_slice(&OK_130).unwrap());
      assert_eq!(allocates!(0, 0; Vec::<u8>::from(partial)), OK_130);
      assert!(allocates!(0, 0; Vec::<u8>::from(Box0::zero())).is_empty());

      let inline = black_box(B256::from_be_bytes(RAW_A));
      let (inline_text, expected) = counted(|| inline.to_string());
      let (boxed_text, counts) = counted(|| a.to_string());
      assert_eq!((boxed_text, counts), (inline_text, expected));

      let mut target = Box256::from_be_bytes(RAW_A);
      assert_panics_without_allocating(|| a.byte(32));
      assert_panics_without_allocating(|| {
        let mut short = [0u8; 31];
        a.copy_be_bytes_to(&mut short);
      });
      assert_panics_without_allocating(|| target.set_bit(256, true));
    }

    #[test]
    fn direct_results_in_place() {
      bytes_direct_results!(Box, false);

      // Zero-bit boxed results perform zero allocations across all moved operations.
      let z = allocates!(0, 0; Box0::zero());
      let z2 = allocates!(0, 0; Box0::repeat_byte(0xaa));
      assert!(allocates!(0, 0; Box0::try_from_slice(&[])).is_ok());
      assert!(allocates!(0, 0; Box0::try_from_hex_str("0x")).is_ok());
      assert!(allocates!(0, 0; "0x".parse::<Box0>()).is_ok());
      allocates!(0, 0; &z & &z2);
      allocates!(0, 0; &z | &z2);
      allocates!(0, 0; &z ^ &z2);
      allocates!(0, 0; !&z);
      allocates!(0, 0; &z << 1u32);
      allocates!(0, 0; &z >> 1u32);
      allocates!(0, 0; z.rotate_left(1));
      allocates!(0, 0; z.rotate_right(1));
      allocates!(0, 0; z.reverse_bits());
      allocates!(0, 0; z.swap_bytes());
    }
  }

  macro_rules! shared_fixed_bytes {
    ($module:ident, $pointer:ident) => {
      mod $module {
        use super::*;

        type Shared256 = FixedBytes<U256, $pointer<[u64; 4]>>;
        type Shared130 = FixedBytes<U130, $pointer<[u8; 17]>>;

        fn pair() -> (Shared256, Shared256) {
          (
            black_box(Shared256::from_be_bytes(RAW_A)),
            black_box(Shared256::from_be_bytes(RAW_B)),
          )
        }

        #[test]
        fn construction_and_errors() {
          allocates!(1, 0; Shared256::zero());
          allocates!(1, 0; Shared256::default());
          allocates!(1, 0; <Shared256 as FixedByteSeq>::zero());
          allocates!(1, 0; Shared256::repeat_byte(0x55));
          allocates!(1, 0; Shared256::from_be_bytes(black_box(RAW_A)));
          assert!(allocates!(1, 0; Shared256::checked_from_be_bytes(black_box(RAW_A))).is_some());
          assert!(allocates!(1, 0; Shared130::checked_from_be_bytes(black_box(OK_130))).is_some());
          assert!(allocates!(0, 0; Shared130::checked_from_be_bytes(black_box(BAD_130))).is_none());

          assert!(allocates!(1, 0; Shared130::try_from_slice(black_box(&OK_130))).is_ok());
          assert!(allocates!(0, 0; Shared130::try_from_slice(black_box(&[0u8; 16]))).is_err());
          assert!(allocates!(0, 0; Shared130::try_from_slice(black_box(&BAD_130))).is_err());

          assert!(
            allocates!(1, 0; Shared256::left_padding_from(black_box(&[1, 2, 3, 4]))).is_some()
          );
          assert!(allocates!(0, 0; Shared256::left_padding_from(black_box(&[0u8; 33]))).is_none());
          assert!(
            allocates!(1, 0; Shared256::right_padding_from(black_box(&[1, 2, 3, 4]))).is_some()
          );
          assert!(
            allocates!(0, 0; Shared256::right_padding_from(black_box(&[0u8; 33]))).is_none()
          );

          assert!(allocates!(1, 0; black_box(HEX_A).parse::<Shared256>()).is_ok());
          assert!(allocates!(0, 0; black_box("deadbeef").parse::<Shared256>()).is_err());
          assert!(allocates!(0, 0; black_box("0x00").parse::<Shared256>()).is_err());
          assert!(allocates!(0, 0; black_box(HEX_BAD_DIGIT).parse::<Shared256>()).is_err());
          assert!(allocates!(0, 0; black_box(HEX_OVERFLOW_130).parse::<Shared130>()).is_err());

          let inline = black_box(B256::from_be_bytes(RAW_A));
          let u = black_box(inline.to_uint_be());
          let fbits = black_box(inline.to_fixed_bits_be());
          allocates!(1, 0; Shared256::from_uint_be(u));
          allocates!(1, 0; Shared256::from_fixed_bits_be(fbits));
        }

        #[test]
        fn sharing_operators_and_reads() {
          let (a, b) = pair();
          let addr_a = std::ptr::from_ref(a.as_words());
          let cloned = allocates!(0, 0; a.clone());
          assert_eq!(std::ptr::from_ref(cloned.as_words()), addr_a);

          allocates!(1, 0; &a & &b);
          allocates!(1, 0; &a | &b);
          allocates!(1, 0; &a ^ &b);
          allocates!(1, 0; !&a);
          allocates!(1, 0; &a << 7u32);
          allocates!(1, 0; &a >> 7u32);
          allocates!(1, 0; a.reverse_bits());
          allocates!(1, 0; a.rotate_left(9));
          allocates!(1, 0; a.rotate_right(9));
          allocates!(1, 0; a.swap_bytes());

          // Unique owned operands free their old allocation and build a fresh result.
          let (u1, u2) = pair();
          allocates!(1, 1; u1 & &u2);
          let (u1, u2) = pair();
          allocates!(1, 1; &u1 | u2);
          let (u1, u2) = pair();
          allocates!(1, 2; u1 ^ u2);
          let (u1, _) = pair();
          allocates!(1, 1; !u1);
          let (u1, _) = pair();
          allocates!(1, 1; u1 << 5u32);
          let (u1, _) = pair();
          allocates!(1, 1; u1 >> 5u32);

          // Shared owned operands keep the other owner's allocation intact and unfreed.
          let (s1, s2) = pair();
          let keep = s1.clone();
          let before = keep.to_be_bytes();
          allocates!(1, 0; s1 ^ &s2);
          assert_eq!(keep.to_be_bytes(), before);

          let (s1, _) = pair();
          let keep = s1.clone();
          allocates!(1, 0; !s1);
          assert_eq!(keep.to_be_bytes(), before);

          let (s1, _) = pair();
          let keep = s1.clone();
          allocates!(1, 0; s1 << 7u32);
          assert_eq!(keep.to_be_bytes(), before);

          // Pointer `From` moves without copying or allocating.
          let ptr = black_box($pointer::new([1u64, 2, 3, 4]));
          let addr = std::ptr::from_ref(&*ptr);
          let fb = allocates!(0, 0; Shared256::from(ptr));
          assert_eq!(std::ptr::from_ref(fb.as_words()), addr);
          let ptr = allocates!(0, 0; $pointer::<[u64; 4]>::from(fb));
          assert_eq!(std::ptr::from_ref(&*ptr), addr);

          // Read-only queries allocate nothing.
          let mut buf = [0u8; 32];
          allocates!(0, 0; a == b);
          allocates!(0, 0; a < b);
          allocates!(0, 0; a.cmp(&b));
          allocates!(0, 0; a.is_zero());
          allocates!(0, 0; a.byte(0));
          allocates!(0, 0; a.bit(5));
          allocates!(0, 0; a.count_ones());
          allocates!(0, 0; a.leading_zeros());
          allocates!(0, 0; a.to_be_bytes());
          allocates!(0, 0; a.copy_be_bytes_to(&mut buf));
          allocates!(0, 0; a.to_uint_be());
          allocates!(0, 0; a.to_fixed_bits_be());

          #[cfg(any(feature = "std", feature = "alloc"))]
          assert_eq!(allocates!(1, 0; a.to_vec()).len(), 32);
        }

        #[test]
        fn direct_results_in_place() {
          use karat::{
            FixedHash,
            typenum::{U4095, U4096},
          };

          bytes_direct_results!($pointer, true);
        }
      }
    };
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  shared_fixed_bytes!(rc, Rc);

  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  shared_fixed_bytes!(arc, Arc);

  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  shared_fixed_bytes!(triomphe_arc, TriompheArc);
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
mod fixed_hash {
  use core::{fmt::Write as _, hint::black_box};
  #[cfg(any(feature = "std", feature = "alloc"))]
  use std::rc::Rc;
  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  use std::sync::Arc;

  use karat::{
    FixedHash,
    typenum::{U130, U256},
  };
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  use triomphe::Arc as TriompheArc;

  use super::*;

  const RAW_A: [u8; 32] = [
    0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32, 0x10,
    0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff, 0x00,
  ];
  const RAW_B: [u8; 32] = [
    0x80, 0x70, 0x60, 0x50, 0x40, 0x30, 0x20, 0x10, 0x0f, 0x1e, 0x2d, 0x3c, 0x4b, 0x5a, 0x69, 0x78,
    0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff, 0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99,
  ];
  const HEX_A: &str = "0x0123456789abcdeffedcba9876543210112233445566778899aabbccddeeff00";
  const HEX_BAD_DIGIT: &str = "0x0123456789abcdeffedcba9876543210112233445566778899aabbccddeeff0g";
  const HEX_OVERFLOW_130: &str = "0x0400000000000000000000000000000000";

  #[cfg(any(feature = "std", feature = "alloc"))]
  mod boxed {
    use karat::{
      FixedBytes, H256,
      traits::FixedByteSeq,
      typenum::{U0, U128, U160},
      web3::BoxedBloom,
    };

    use super::*;

    const HEX_A_BARE: &str = "0123456789abcdeffedcba9876543210112233445566778899aabbccddeeff00";
    const OK_130: [u8; 17] = [
      0x03, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
      0xff, 0x42,
    ];
    const BAD_130: [u8; 17] = [
      0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
      0x00, 0x00,
    ];

    type BoxH256 = FixedHash<U256, Box<[u64; 4]>>;
    type BoxH160 = FixedHash<U160, Box<[u8; 20]>>;
    type BoxH130 = FixedHash<U130, Box<[u8; 17]>>;
    type BoxH0 = FixedHash<U0, Box<[u8; 0]>>;

    fn pair() -> (BoxH256, BoxH256) {
      (
        black_box(BoxH256::from_be_bytes(RAW_A)),
        black_box(BoxH256::from_be_bytes(RAW_B)),
      )
    }

    #[test]
    fn construction_and_errors() {
      allocates!(1, 0; BoxH256::zero());
      allocates!(1, 0; BoxH256::default());
      allocates!(1, 0; <BoxH256 as FixedByteSeq>::zero());
      allocates!(0, 0; BoxH0::zero());
      allocates!(0, 0; BoxH0::zero().to_vec());

      allocates!(1, 0; BoxH256::repeat_byte(0xaa));
      allocates!(1, 0; BoxH256::from_be_bytes(black_box(RAW_A)));
      allocates!(1, 0; BoxH256::from_le_bytes(black_box(RAW_A)));
      allocates!(1, 0; BoxH256::from_ne_bytes(black_box(RAW_A)));
      assert!(allocates!(1, 0; BoxH130::checked_from_be_bytes(black_box(OK_130))).is_some());
      assert!(allocates!(0, 0; BoxH130::checked_from_be_bytes(black_box(BAD_130))).is_none());
      let mut ok_130_le = OK_130;
      ok_130_le.reverse();
      let mut bad_130_le = BAD_130;
      bad_130_le.reverse();
      assert!(allocates!(1, 0; BoxH130::checked_from_le_bytes(black_box(ok_130_le))).is_some());
      assert!(allocates!(0, 0; BoxH130::checked_from_le_bytes(black_box(bad_130_le))).is_none());

      let inline_h = black_box(H256::from_be_bytes(RAW_A));
      let u_h = black_box(inline_h.to_uint_le());
      let fb_h = black_box(inline_h.to_fixed_bits_le());
      allocates!(1, 0; BoxH256::from_uint_le(u_h));
      allocates!(1, 0; BoxH256::from_fixed_bits_le(fb_h));

      assert!(allocates!(1, 0; BoxH130::try_from_slice(black_box(&OK_130))).is_ok());
      assert!(allocates!(0, 0; BoxH130::try_from_slice(black_box(&[0u8; 16]))).is_err());
      assert!(allocates!(0, 0; BoxH130::try_from_slice(black_box(&BAD_130))).is_err());

      assert!(allocates!(1, 0; BoxH256::left_padding_from(black_box(&[1, 2, 3, 4]))).is_some());
      assert!(allocates!(0, 0; BoxH256::left_padding_from(black_box(&[0u8; 33]))).is_none());
      assert!(allocates!(1, 0; BoxH256::right_padding_from(black_box(&[1, 2, 3, 4]))).is_some());
      assert!(allocates!(0, 0; BoxH256::right_padding_from(black_box(&[0u8; 33]))).is_none());

      // Strict FromStr and optional-prefix try_from_hex_str / from_hex_str.
      assert!(allocates!(1, 0; black_box(HEX_A).parse::<BoxH256>()).is_ok());
      assert!(allocates!(0, 0; black_box("deadbeef").parse::<BoxH256>()).is_err());
      assert!(allocates!(0, 0; black_box(HEX_BAD_DIGIT).parse::<BoxH256>()).is_err());
      assert!(allocates!(0, 0; black_box(HEX_OVERFLOW_130).parse::<BoxH130>()).is_err());

      assert!(allocates!(1, 0; BoxH256::try_from_hex_str(black_box(HEX_A))).is_ok());
      assert!(allocates!(1, 0; BoxH256::try_from_hex_str(black_box(HEX_A_BARE))).is_ok());
      allocates!(1, 0; BoxH256::from_hex_str(black_box(HEX_A)));
      assert!(allocates!(0, 0; BoxH256::try_from_hex_str(black_box("0x00"))).is_err());
      assert!(allocates!(0, 0; BoxH256::try_from_hex_str(black_box(HEX_BAD_DIGIT))).is_err());
      assert!(allocates!(0, 0; BoxH130::try_from_hex_str(black_box(HEX_OVERFLOW_130))).is_err());

      // BoxedBloom allocation and in-place reuse.
      let mut bloom = allocates!(1, 0; BoxedBloom::zero());
      let bloom_other = allocates!(1, 0; BoxedBloom::repeat_byte(0x0f));
      let addr_bloom = std::ptr::from_ref(bloom.as_words());
      allocates!(0, 0; bloom |= &bloom_other);
      assert_eq!(std::ptr::from_ref(bloom.as_words()), addr_bloom);
    }

    #[test]
    fn operators_kademlia_abbr_and_reuse() {
      let (a, b) = pair();
      allocates!(1, 0; &a & &b);
      allocates!(1, 0; &a | &b);
      allocates!(1, 0; &a ^ &b);
      allocates!(1, 0; !&a);
      allocates!(1, 0; &a << 7u32);
      allocates!(1, 0; &a >> 7u32);
      allocates!(1, 0; a.xor_distance(&b));
      allocates!(0, 0; a.common_prefix_len(&b));
      allocates!(0, 0; a.ct_eq(&b));

      // `into_nonzero` moves without allocating (dropping on zero).
      let (nz, _) = pair();
      let addr_nz = std::ptr::from_ref(nz.as_words());
      let kept = allocates!(0, 0; nz.into_nonzero()).unwrap();
      assert_eq!(std::ptr::from_ref(kept.as_words()), addr_nz);
      let z = BoxH256::zero();
      assert!(allocates!(0, 1; z.into_nonzero()).is_none());

      // Owned operators reuse Box in place.
      let (a, b) = pair();
      let addr_a = std::ptr::from_ref(a.as_words());
      let res = allocates!(0, 1; a ^ b);
      assert_eq!(std::ptr::from_ref(res.as_words()), addr_a);

      let (a, b) = pair();
      let addr_a = std::ptr::from_ref(a.as_words());
      let res = allocates!(0, 0; a & &b);
      assert_eq!(std::ptr::from_ref(res.as_words()), addr_a);

      let (a, b) = pair();
      let addr_b = std::ptr::from_ref(b.as_words());
      let res = allocates!(0, 0; &a | b);
      assert_eq!(std::ptr::from_ref(res.as_words()), addr_b);

      let (a, _) = pair();
      let addr_a = std::ptr::from_ref(a.as_words());
      let res = allocates!(0, 0; !a);
      assert_eq!(std::ptr::from_ref(res.as_words()), addr_a);

      let (a, _) = pair();
      let addr_a = std::ptr::from_ref(a.as_words());
      let res = allocates!(0, 0; a << 5u32);
      assert_eq!(std::ptr::from_ref(res.as_words()), addr_a);

      let (mut a, b) = pair();
      let addr_a = std::ptr::from_ref(a.as_words());
      allocates!(0, 0; a &= &b);
      allocates!(0, 0; a |= &b);
      allocates!(0, 0; a ^= &b);
      allocates!(0, 0; a <<= 3u32);
      allocates!(0, 0; a >>= 3u32);
      allocates!(0, 0; a.set_bit(10, true));
      allocates!(0, 0; a.clone_from(&b));
      assert_eq!(std::ptr::from_ref(a.as_words()), addr_a);

      // Zero-copy pointer and FixedBytes bridges.
      let ptr = black_box(Box::new([1u64, 2, 3, 4]));
      let addr = std::ptr::from_ref(&*ptr);
      let h = allocates!(0, 0; BoxH256::from(ptr));
      let fb: FixedBytes<U256, Box<[u64; 4]>> = allocates!(0, 0; h.into_fixed_bytes());
      let h = allocates!(0, 0; BoxH256::from_fixed_bytes(fb));
      let ptr = allocates!(0, 0; Box::<[u64; 4]>::from(h));
      assert_eq!(std::ptr::from_ref(&*ptr), addr);

      let ptr20 = black_box(Box::new([0x33u8; 20]));
      let addr20 = std::ptr::from_ref(&*ptr20);
      let h20 = allocates!(0, 0; BoxH160::from(ptr20));
      let ptr20 = allocates!(0, 0; Box::<[u8; 20]>::from(h20));
      assert_eq!(std::ptr::from_ref(&*ptr20), addr20);
      let h20 = BoxH160::from(ptr20);
      assert_eq!(allocates!(0, 0; Vec::<u8>::from(h20)), [0x33; 20]);

      // Zero-allocation .abbr() and .abbr_bytes() formatting into a pre-sized buffer.
      let (a, _) = pair();
      let mut out = String::with_capacity(64);
      allocates!(0, 0; write!(&mut out, "{}", a.abbr()).unwrap());
      assert_eq!(out, "0x01234567..ddeeff00");
      out.clear();
      allocates!(0, 0; write!(&mut out, "{:_>24}", a.abbr_bytes::<2, 2>()).unwrap());
      assert_eq!(out, "____________0x0123..ff00");

      // Split/concat/uint/bits queries allocate nothing on stack results.
      allocates!(0, 0; a.split::<U128, U128>());
      allocates!(0, 0; a.split_at::<U128>());
      allocates!(0, 0; a.concat(&b));
      allocates!(0, 0; a.to_uint_be());
      allocates!(0, 0; a.to_uint_le());
      allocates!(0, 0; a.to_fixed_bits_be());
      allocates!(0, 0; a.to_fixed_bits_le());

      let inline = black_box(H256::from_be_bytes(RAW_A));
      let (inline_text, expected) = counted(|| inline.to_string());
      let (boxed_text, counts) = counted(|| a.to_string());
      assert_eq!((boxed_text, counts), (inline_text, expected));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serde_allocations() {
      use karat::{
        B2048,
        serde::{fixed_hex, hex_no_prefix, raw_bytes},
      };

      #[derive(Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
      #[serde(crate = "serde_full", bound = "")]
      struct RawWrap<T: raw_bytes::RawBytes>(
        #[serde(with = "karat::serde::raw_bytes::required")] T,
      );

      #[derive(Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
      #[serde(crate = "serde_full", bound = "")]
      struct HexWrap<T: fixed_hex::FixedHex>(
        #[serde(with = "karat::serde::fixed_hex::required")] T,
      );

      #[derive(Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
      #[serde(crate = "serde_full", bound = "")]
      struct BareWrap<T: hex_no_prefix::HexNoPrefix>(
        #[serde(with = "karat::serde::hex_no_prefix::required")] T,
      );

      let (a, _) = pair();
      let bloom = black_box(BoxedBloom::repeat_byte(0x5a));
      let hex_a = HexWrap(a.clone());
      let bare_a = BareWrap(a.clone());
      let raw_a = RawWrap(a.clone());
      let raw_bloom = RawWrap(bloom.clone());
      let bare_bloom = BareWrap(bloom.clone());
      let mut wire = [0u8; 600];

      // `Serialize` from the stack (`<= 65` B) and `raw_bytes` allocate zero times on the heap.
      let used_def = allocates!(0, 0; postcard::to_slice(&a, &mut wire).unwrap().len());
      let used_hex = allocates!(0, 0; postcard::to_slice(&hex_a, &mut wire).unwrap().len());
      let used_bare = allocates!(0, 0; postcard::to_slice(&bare_a, &mut wire).unwrap().len());
      let used_raw = allocates!(0, 0; postcard::to_slice(&raw_a, &mut wire).unwrap().len());
      let used_bloom_raw =
        allocates!(0, 0; postcard::to_slice(&raw_bloom, &mut wire).unwrap().len());
      assert!(used_def > 0 && used_hex > 0 && used_bare > 0 && used_raw > 0 && used_bloom_raw > 0);

      // Nor does `raw_bytes` allocate above `8192` B, to write words and to read a sequence into an
      // inline storage.
      type Wide = FixedBytes<karat::typenum::Add1<karat::typenum::U65536>, [u64; 2048]>;
      let wide = black_box(RawWrap(Wide::ZERO));
      let mut wide_wire = [0u8; 8300];
      let used_wide = allocates!(0, 0; postcard::to_slice(&wide, &mut wide_wire).unwrap().len());
      assert_eq!(used_wide, 2 + Wide::BYTES);
      let sequence = serde_json::to_string(&wide).unwrap();
      let read = allocates!(0, 0; serde_json::from_str::<RawWrap<Wide>>(&sequence).unwrap());
      assert_eq!(read, wide);

      // `serde_json::to_writer` streams `BoxedBloom` (`256` B, `collect_str`) with zero heap
      // allocations.
      let mut json_buf = [0u8; 600];
      allocates!(0, 0; serde_json::to_writer(&mut json_buf[..], &bloom).unwrap());
      allocates!(0, 0; serde_json::to_writer(&mut json_buf[..], &bare_bloom).unwrap());

      // `postcard::from_bytes` allocates once on valid input and zero times on `U0` or error.
      let def_wire = postcard::to_stdvec(&a).unwrap();
      let bare_wire = postcard::to_stdvec(&bare_a).unwrap();
      let raw_wire = postcard::to_stdvec(&raw_a).unwrap();
      let bloom_raw_wire = postcard::to_stdvec(&raw_bloom).unwrap();
      let z0_wire = postcard::to_stdvec(&BoxH0::zero()).unwrap();

      assert_eq!(
        allocates!(1, 0; postcard::from_bytes::<BoxH256>(&def_wire).unwrap()),
        a
      );
      assert_eq!(
        allocates!(1, 0; postcard::from_bytes::<HexWrap<BoxH256>>(&def_wire).unwrap()).0,
        a
      );
      assert_eq!(
        allocates!(1, 0; postcard::from_bytes::<BareWrap<BoxH256>>(&bare_wire).unwrap()).0,
        a
      );
      assert_eq!(
        allocates!(1, 0; postcard::from_bytes::<RawWrap<BoxH256>>(&raw_wire).unwrap()).0,
        a
      );
      assert_eq!(
        allocates!(1, 0; postcard::from_bytes::<RawWrap<BoxedBloom>>(&bloom_raw_wire).unwrap()).0,
        bloom
      );
      assert_eq!(
        allocates!(0, 0; postcard::from_bytes::<BoxH0>(&z0_wire).unwrap()),
        BoxH0::zero()
      );

      // Error paths allocate zero times on heap storages.
      let bad_prefix = postcard::to_stdvec(HEX_A_BARE).unwrap();
      let bad_digit = postcard::to_stdvec(HEX_BAD_DIGIT).unwrap();
      let bad_overflow = postcard::to_stdvec(HEX_OVERFLOW_130).unwrap();
      let bad_raw_len = postcard::to_stdvec(&RawWrap(BoxH160::zero())).unwrap();
      let mut bad_raw_overflow = postcard::to_stdvec(&RawWrap(
        FixedHash::<U130>::try_from_slice(&OK_130).unwrap(),
      ))
      .unwrap();
      bad_raw_overflow[1] = 0x04;

      assert!(allocates!(0, 0; postcard::from_bytes::<BoxH256>(&bad_prefix)).is_err());
      assert!(allocates!(0, 0; postcard::from_bytes::<BoxH256>(&bad_digit)).is_err());
      assert!(allocates!(0, 0; postcard::from_bytes::<BoxH130>(&bad_overflow)).is_err());
      assert!(allocates!(0, 0; postcard::from_bytes::<BareWrap<BoxH130>>(&bad_overflow)).is_err());
      assert!(allocates!(0, 0; postcard::from_bytes::<RawWrap<BoxH256>>(&bad_raw_len)).is_err());
      assert!(
        allocates!(0, 0; postcard::from_bytes::<RawWrap<BoxH130>>(&bad_raw_overflow)).is_err()
      );

      // JSON error paths allocate the exact same count as the inline twin (zero extra heap
      // storage allocations on error).
      let zeros = "00".repeat(255);
      let bloom_json_bad = format!("\"0x{zeros}0g\"");
      let (_, inline_err_counts) = counted(|| serde_json::from_str::<B2048>(&bloom_json_bad));
      let (res, boxed_err_counts) = counted(|| serde_json::from_str::<BoxedBloom>(&bloom_json_bad));
      assert!(res.is_err());
      assert_eq!(boxed_err_counts, inline_err_counts);

      let bad_seq = "[1,2,3]";
      let (_, inline_seq_counts) = counted(|| serde_json::from_str::<RawWrap<H256>>(bad_seq));
      let (res, boxed_seq_counts) = counted(|| serde_json::from_str::<RawWrap<BoxH256>>(bad_seq));
      assert!(res.is_err());
      assert_eq!(boxed_seq_counts, inline_seq_counts);
    }

    #[cfg(any(feature = "eip55", feature = "bs58"))]
    #[test]
    fn web3_codec_allocations() {
      #[cfg(feature = "eip55")]
      {
        const VITALIK: &str = "0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045";
        const VITALIK_LOWER: &str = "0xd8da6bf26964af9d7eed9e03e53415d37aa96045";
        const VITALIK_BAD_MIXED: &str = "0xd8da6BF26964aF9D7eEd9e03E53415D37aA96045";
        type BoxH160Words = FixedHash<U160, Box<[u64; 3]>>;

        let addr = allocates!(1, 0; BoxH160::from_eip55_str(black_box(VITALIK))).unwrap();
        let addr_w = allocates!(1, 0; BoxH160Words::from_eip55_str(black_box(VITALIK))).unwrap();
        assert_eq!(allocates!(0, 0; addr.to_eip55()).as_str(), VITALIK);
        assert_eq!(allocates!(0, 0; addr_w.to_eip55()).as_str(), VITALIK);
        assert_eq!(
          allocates!(1, 0; BoxH160::from_eip55_str_lenient(black_box(VITALIK_LOWER))).unwrap(),
          addr
        );

        for bad in [
          &VITALIK[2..],
          "0x1234",
          "0xd8da6bf26964af9d7eed9e03e53415d37aa9604g",
          VITALIK_LOWER,
          VITALIK_BAD_MIXED,
        ] {
          assert!(allocates!(0, 0; BoxH160::from_eip55_str(black_box(bad))).is_err());
          assert!(allocates!(0, 0; BoxH160Words::from_eip55_str(black_box(bad))).is_err());
        }
        for bad in [
          &VITALIK[2..],
          "0x1234",
          "0xd8da6bf26964af9d7eed9e03e53415d37aa9604g",
          VITALIK_BAD_MIXED,
        ] {
          assert!(allocates!(0, 0; BoxH160::from_eip55_str_lenient(black_box(bad))).is_err());
        }

        #[cfg(feature = "serde")]
        {
          use karat::serde::{eip55, eip55_strict};

          #[derive(Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
          #[serde(crate = "serde_full", bound = "")]
          struct Eip55Wrap<T: eip55::Eip55>(#[serde(with = "karat::serde::eip55::required")] T);

          #[derive(Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
          #[serde(crate = "serde_full", bound = "")]
          struct StrictWrap<T: eip55_strict::Eip55Strict>(
            #[serde(with = "karat::serde::eip55_strict::required")] T,
          );

          let mut wire = [0u8; 64];
          let wrapped = Eip55Wrap(addr.clone());
          let len = allocates!(0, 0; postcard::to_slice(&wrapped, &mut wire).unwrap().len());
          assert_eq!(
            allocates!(1, 0; postcard::from_bytes::<Eip55Wrap<BoxH160>>(&wire[..len]).unwrap()).0,
            addr
          );
          assert_eq!(
            allocates!(1, 0; postcard::from_bytes::<StrictWrap<BoxH160>>(&wire[..len]).unwrap()).0,
            addr
          );

          let bad_wire = postcard::to_stdvec(VITALIK_BAD_MIXED).unwrap();
          let lower_wire = postcard::to_stdvec(VITALIK_LOWER).unwrap();
          assert!(allocates!(0, 0; postcard::from_bytes::<Eip55Wrap<BoxH160>>(&bad_wire)).is_err());
          assert!(
            allocates!(0, 0; postcard::from_bytes::<StrictWrap<BoxH160>>(&lower_wire)).is_err()
          );
        }
      }

      #[cfg(feature = "bs58")]
      {
        const TOKEN: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
        const U130_OK: &str = "2zup8XQppfmaf5iy4tTFMG5";
        const U130_OVER: &str = "3BSygqzdMNCizMyKyy8YUNj";

        let pk = allocates!(1, 0; BoxH256::from_base58_str(black_box(TOKEN))).unwrap();
        let pk_bytes =
          allocates!(1, 0; FixedBytes::<U256, Box<[u64; 4]>>::from_base58_str(black_box(TOKEN)))
            .unwrap();
        assert_eq!(
          allocates!(1, 0; BoxH130::from_base58_str(black_box(U130_OK)))
            .unwrap()
            .to_string(),
          "0x03aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        );
        assert_eq!(
          allocates!(0, 0; BoxH0::from_base58_str(black_box(""))).unwrap(),
          BoxH0::zero()
        );

        let mut out = String::with_capacity(400);
        allocates!(0, 0; write!(&mut out, "{}", pk.fmt_base58()).unwrap());
        assert_eq!(out, TOKEN);
        out.clear();
        allocates!(0, 0; write!(&mut out, "{}", pk_bytes.fmt_base58()).unwrap());
        assert_eq!(out, TOKEN);

        let bloom = black_box(BoxedBloom::repeat_byte(0x5a));
        out.clear();
        allocates!(0, 0; write!(&mut out, "{}", bloom.fmt_base58()).unwrap());
        assert_eq!(
          allocates!(1, 0; BoxedBloom::from_base58_str(black_box(&out))).unwrap(),
          bloom
        );

        // Above `1024` B of words, and above `8192` B, the text and the bytes stay on the stack.
        type Wide = FixedBytes<karat::typenum::U16384>;
        type Wider = FixedBytes<karat::typenum::U131072, [u64; 2048]>;
        let wide = black_box(Wide::repeat_byte(0x5a));
        let mut wide_out = String::with_capacity(2900);
        allocates!(0, 0; write!(&mut wide_out, "{}", wide.fmt_base58()).unwrap());
        assert_eq!(
          allocates!(0, 0; Wide::from_base58_str(black_box(&wide_out))),
          Ok(wide)
        );
        let zeros = "1".repeat(16_384);
        assert_eq!(
          allocates!(0, 0; Wider::from_base58_str(black_box(&zeros))),
          Ok(Wider::ZERO)
        );

        let rep33 = "1".repeat(33);
        let rep44 = "z".repeat(44);
        let rep255 = "1".repeat(255);
        for bad in ["0OIl", "111", rep33.as_str(), rep44.as_str()] {
          assert!(allocates!(0, 0; BoxH256::from_base58_str(black_box(bad))).is_err());
          assert!(
            allocates!(0, 0; FixedBytes::<U256, Box<[u64; 4]>>::from_base58_str(black_box(bad)))
              .is_err()
          );
        }
        assert!(allocates!(0, 0; BoxH130::from_base58_str(black_box(U130_OVER))).is_err());
        assert!(allocates!(0, 0; BoxedBloom::from_base58_str(black_box("1110"))).is_err());
        assert!(allocates!(0, 0; BoxedBloom::from_base58_str(black_box(&rep255))).is_err());

        #[cfg(feature = "serde")]
        {
          use karat::serde::base58;

          #[derive(Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
          #[serde(crate = "serde_full", bound = "")]
          struct B58Wrap<T: base58::Base58>(#[serde(with = "karat::serde::base58::required")] T);

          let mut wire = [0u8; 64];
          let wrapped = B58Wrap(pk.clone());
          let len = allocates!(0, 0; postcard::to_slice(&wrapped, &mut wire).unwrap().len());
          assert_eq!(
            allocates!(1, 0; postcard::from_bytes::<B58Wrap<BoxH256>>(&wire[..len]).unwrap()).0,
            pk
          );

          let mut json_buf = [0u8; 400];
          let bloom_wrap = B58Wrap(bloom);
          allocates!(0, 0; serde_json::to_writer(&mut json_buf[..], &bloom_wrap).unwrap());

          let bad_char = postcard::to_stdvec("Tokenkeg0").unwrap();
          let bad_len = postcard::to_stdvec("111").unwrap();
          let bad_ov = postcard::to_stdvec(U130_OVER).unwrap();
          assert!(allocates!(0, 0; postcard::from_bytes::<B58Wrap<BoxH256>>(&bad_char)).is_err());
          assert!(allocates!(0, 0; postcard::from_bytes::<B58Wrap<BoxH256>>(&bad_len)).is_err());
          assert!(allocates!(0, 0; postcard::from_bytes::<B58Wrap<BoxH130>>(&bad_ov)).is_err());
        }
      }
    }
  }

  macro_rules! shared_fixed_hash {
    ($module:ident, $pointer:ident) => {
      mod $module {
        use super::*;

        type SharedH256 = FixedHash<U256, $pointer<[u64; 4]>>;
        type SharedH130 = FixedHash<U130, $pointer<[u8; 17]>>;

        fn pair() -> (SharedH256, SharedH256) {
          (
            black_box(SharedH256::from_be_bytes(RAW_A)),
            black_box(SharedH256::from_be_bytes(RAW_B)),
          )
        }

        #[test]
        fn construction_sharing_and_queries() {
          allocates!(1, 0; SharedH256::zero());
          assert!(allocates!(1, 0; SharedH256::try_from_hex_str(black_box(HEX_A))).is_ok());
          assert!(
            allocates!(0, 0; SharedH256::try_from_hex_str(black_box(HEX_BAD_DIGIT))).is_err()
          );
          assert!(
            allocates!(0, 0; SharedH130::try_from_hex_str(black_box(HEX_OVERFLOW_130))).is_err()
          );

          let (a, b) = pair();
          let addr_a = std::ptr::from_ref(a.as_words());
          let cloned = allocates!(0, 0; a.clone());
          assert_eq!(std::ptr::from_ref(cloned.as_words()), addr_a);

          allocates!(1, 0; a.xor_distance(&b));
          allocates!(0, 0; a.common_prefix_len(&b));
          allocates!(0, 0; a.ct_eq(&b));

          let z = SharedH256::zero();
          assert!(allocates!(0, 1; z.into_nonzero()).is_none());
          let keep = a.clone();
          let kept = allocates!(0, 0; keep.into_nonzero()).unwrap();
          assert_eq!(std::ptr::from_ref(kept.as_words()), addr_a);

          let ptr = black_box($pointer::new([1u64, 2, 3, 4]));
          let addr = std::ptr::from_ref(&*ptr);
          let h = allocates!(0, 0; SharedH256::from(ptr));
          let ptr = allocates!(0, 0; $pointer::<[u64; 4]>::from(h));
          assert_eq!(std::ptr::from_ref(&*ptr), addr);

          let mut out = String::with_capacity(64);
          allocates!(0, 0; write!(&mut out, "{}", a.abbr()).unwrap());
          assert_eq!(out, "0x01234567..ddeeff00");

          #[cfg(feature = "serde")]
          {
            let mut wire = [0u8; 128];
            let len = allocates!(0, 0; postcard::to_slice(&a, &mut wire).unwrap().len());
            assert_eq!(
              allocates!(1, 0; postcard::from_bytes::<SharedH256>(&wire[..len]).unwrap()),
              a
            );
            let bad = postcard::to_stdvec(HEX_BAD_DIGIT).unwrap();
            assert!(allocates!(0, 0; postcard::from_bytes::<SharedH256>(&bad)).is_err());
            let bad_ov = postcard::to_stdvec(HEX_OVERFLOW_130).unwrap();
            assert!(allocates!(0, 0; postcard::from_bytes::<SharedH130>(&bad_ov)).is_err());
          }

          #[cfg(feature = "eip55")]
          {
            use karat::typenum::U160;

            const VITALIK: &str = "0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045";
            const VITALIK_LOWER: &str = "0xd8da6bf26964af9d7eed9e03e53415d37aa96045";
            const VITALIK_BAD: &str = "0xd8da6BF26964aF9D7eEd9e03E53415D37aA96045";
            type SharedH160 = FixedHash<U160, $pointer<[u8; 20]>>;

            let addr = allocates!(1, 0; SharedH160::from_eip55_str(black_box(VITALIK))).unwrap();
            assert_eq!(allocates!(0, 0; addr.to_eip55()).as_str(), VITALIK);
            assert_eq!(
              allocates!(1, 0; SharedH160::from_eip55_str_lenient(black_box(VITALIK_LOWER)))
                .unwrap(),
              addr
            );
            assert!(
              allocates!(0, 0; SharedH160::from_eip55_str(black_box(VITALIK_LOWER))).is_err()
            );
            assert!(allocates!(0, 0; SharedH160::from_eip55_str(black_box(VITALIK_BAD))).is_err());
            assert!(
              allocates!(0, 0; SharedH160::from_eip55_str_lenient(black_box(VITALIK_BAD))).is_err()
            );
          }

          #[cfg(feature = "bs58")]
          {
            const TOKEN: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
            const U130_OVER: &str = "3BSygqzdMNCizMyKyy8YUNj";

            let pk = allocates!(1, 0; SharedH256::from_base58_str(black_box(TOKEN))).unwrap();
            let mut b58_out = String::with_capacity(64);
            allocates!(0, 0; write!(&mut b58_out, "{}", pk.fmt_base58()).unwrap());
            assert_eq!(b58_out, TOKEN);
            assert!(allocates!(0, 0; SharedH256::from_base58_str(black_box("0OIl"))).is_err());
            assert!(allocates!(0, 0; SharedH256::from_base58_str(black_box("111"))).is_err());
            assert!(allocates!(0, 0; SharedH130::from_base58_str(black_box(U130_OVER))).is_err());
          }
        }
      }
    };
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  shared_fixed_hash!(rc, Rc);

  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  shared_fixed_hash!(arc, Arc);

  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  shared_fixed_hash!(triomphe_arc, TriompheArc);
}

mod rounded_decimal {
  use karat::{
    Decimal, HalfEven, Rounded,
    typenum::{U20, U56},
  };

  use super::*;

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn box_rounded_reuses_allocation_and_zero_alloc_on_none() {
    type BoxD = Decimal<U20, U56, Int<U256, Box<[u64; 4]>>>;
    type R = Rounded<BoxD, HalfEven>;

    let mk = |s: &str| black_box(s.parse::<R>().unwrap());
    let (a, b) = (mk("12.5"), mk("2.5"));
    allocates!(0, 1; a * b);
    let (a, b) = (mk("12.5"), mk("2.5"));
    allocates!(0, 0; a * &b);
    let (a, b) = (mk("12.5"), mk("2.5"));
    allocates!(0, 0; &a * b);
    let (a, b) = (mk("12.5"), mk("2.5"));
    allocates!(1, 0; &a * &b);

    let (mut a, b) = (mk("12.5"), mk("2.5"));
    allocates!(0, 0; a *= &b);
    allocates!(0, 0; a /= &b);
    allocates!(0, 0; a += &b);
    allocates!(0, 0; a -= &b);
    allocates!(0, 0; a %= &b);

    let zero = mk("0");
    let big = mk("99999999999999999999");
    assert!(allocates!(0, 0; a.checked_div(&zero)).is_none());
    assert!(allocates!(0, 0; big.checked_mul(&big)).is_none());
    assert!(allocates!(1, 0; a.checked_mul(&b)).is_some());

    let items = [mk("2"), mk("3"), mk("4")];
    let prod = allocates!(0, 2; items.into_iter().product::<R>());
    assert_eq!(prod.to_string(), "24");
  }

  macro_rules! shared_rounded_decimal {
    ($module:ident, $pointer:ident) => {
      mod $module {
        use super::*;

        type SharedD = Decimal<U20, U56, Int<U256, $pointer<[u64; 4]>>>;
        type R = Rounded<SharedD, HalfEven>;

        #[test]
        fn shared_rounded_allocates_once_and_zero_on_none() {
          let a = black_box("12.5".parse::<R>().unwrap());
          let b = black_box("2.5".parse::<R>().unwrap());
          let zero = black_box("0".parse::<R>().unwrap());
          allocates!(1, 0; &a * &b);
          allocates!(1, 0; &a / &b);
          assert!(allocates!(0, 0; a.checked_div(&zero)).is_none());
        }
      }
    };
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  shared_rounded_decimal!(rc, Rc);

  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  shared_rounded_decimal!(arc, Arc);

  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  shared_rounded_decimal!(triomphe_arc, TriompheArc);
}

#[cfg(feature = "maths")]
mod decimal_maths {
  use karat::{
    Decimal, RoundingMode, i1024,
    typenum::{U20, U56, U207},
  };

  use super::*;

  #[test]
  fn inline_307_digit_maths_never_allocates() {
    type Big = Decimal<U100, U207, i1024>;
    let x = black_box("2.5".parse::<Big>().unwrap());
    let half = black_box("0.5".parse::<Big>().unwrap());
    let m = RoundingMode::HalfEven;

    assert!(allocates!(0, 0; x.try_sqrt(m)).is_ok());
    assert!(allocates!(0, 0; x.try_exp(m)).is_ok());
    assert!(allocates!(0, 0; x.try_exp_m1(m)).is_ok());
    assert!(allocates!(0, 0; x.try_ln(m)).is_ok());
    assert!(allocates!(0, 0; x.try_log10(m)).is_ok());
    assert!(allocates!(0, 0; x.try_log2(m)).is_ok());
    assert!(allocates!(0, 0; x.try_powu(7, m)).is_ok());
    assert!(allocates!(0, 0; x.try_powi(-3, m)).is_ok());
    assert!(allocates!(0, 0; x.try_powd(&half, m)).is_ok());
    assert!(allocates!(0, 0; x.try_powf(1.5, m)).is_ok());
    assert!(allocates!(0, 0; x.try_sin(m)).is_ok());
    assert!(allocates!(0, 0; x.try_cos(m)).is_ok());
    assert!(allocates!(0, 0; x.try_tan(m)).is_ok());
    assert!(allocates!(0, 0; x.try_sin_cos(m)).is_ok());
    assert!(allocates!(0, 0; Big::checked_pi(m)).is_some());
    assert!(allocates!(0, 0; Big::checked_tau(m)).is_some());
    assert!(allocates!(0, 0; Big::checked_e(m)).is_some());
    assert!(allocates!(0, 0; Big::checked_ln2(m)).is_some());
    assert!(allocates!(0, 0; Big::checked_ln10(m)).is_some());
    assert!(allocates!(0, 0; Big::checked_sqrt2(m)).is_some());
  }

  macro_rules! heap_maths {
    ($module:ident, $pointer:ident) => {
      mod $module {
        use super::*;

        type HeapD = Decimal<U20, U56, Int<U256, $pointer<[u64; 4]>>>;
        type ZeroIntD = Decimal<U0, U56, Int<U256, $pointer<[u64; 4]>>>;

        #[test]
        fn allocates_once_on_ok_and_zero_on_err() {
          let m = RoundingMode::HalfEven;
          let pos = black_box("2.5".parse::<HeapD>().unwrap());
          let half = black_box("0.5".parse::<HeapD>().unwrap());
          let neg = black_box("-2.5".parse::<HeapD>().unwrap());
          let zero = black_box("0".parse::<HeapD>().unwrap());
          let huge = black_box("1000".parse::<HeapD>().unwrap());
          let z_frac = black_box("0".parse::<ZeroIntD>().unwrap());

          // Success paths: 1 allocation for single result, 2 for (sin, cos).
          assert!(allocates!(1, 0; pos.try_sqrt(m)).is_ok());
          assert!(allocates!(1, 0; pos.try_exp(m)).is_ok());
          assert!(allocates!(1, 0; pos.try_exp_m1(m)).is_ok());
          assert!(allocates!(1, 0; pos.try_ln(m)).is_ok());
          assert!(allocates!(1, 0; pos.try_log10(m)).is_ok());
          assert!(allocates!(1, 0; pos.try_log2(m)).is_ok());
          assert!(allocates!(1, 0; pos.try_powu(3, m)).is_ok());
          assert!(allocates!(1, 0; pos.try_powi(-2, m)).is_ok());
          assert!(allocates!(1, 0; pos.try_powd(&half, m)).is_ok());
          assert!(allocates!(1, 0; pos.try_powf(1.5, m)).is_ok());
          assert!(allocates!(1, 0; pos.try_sin(m)).is_ok());
          assert!(allocates!(1, 0; pos.try_cos(m)).is_ok());
          assert!(allocates!(1, 0; pos.try_tan(m)).is_ok());
          assert!(allocates!(2, 0; pos.try_sin_cos(m)).is_ok());
          assert!(allocates!(1, 0; HeapD::checked_pi(m)).is_some());

          // Error / None paths: 0 allocations, 0 frees.
          assert!(allocates!(0, 0; neg.try_sqrt(m)).is_err());
          assert!(allocates!(0, 0; zero.try_ln(m)).is_err());
          assert!(allocates!(0, 0; zero.try_log10(m)).is_err());
          assert!(allocates!(0, 0; zero.try_log2(m)).is_err());
          assert!(allocates!(0, 0; zero.try_powi(-1, m)).is_err());
          assert!(allocates!(0, 0; neg.try_powd(&half, m)).is_err());
          assert!(allocates!(0, 0; pos.try_powf(f64::NAN, m)).is_err());
          assert!(allocates!(0, 0; huge.try_exp(m)).is_err());
          assert!(allocates!(0, 0; huge.try_exp_m1(m)).is_err());
          assert!(allocates!(0, 0; z_frac.try_cos(m)).is_err());
          assert!(allocates!(0, 0; z_frac.try_sin_cos(m)).is_err());
          assert!(allocates!(0, 0; ZeroIntD::checked_pi(m)).is_none());
        }
      }
    };
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  heap_maths!(boxed, Box);

  #[cfg(any(feature = "std", feature = "alloc"))]
  heap_maths!(rc, Rc);

  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  heap_maths!(arc, Arc);

  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  heap_maths!(triomphe_arc, TriompheArc);
}

/// The traits of `num-traits` keep the counts of the operators: a method by reference builds what
/// it returns and nothing else, and a method that takes its operands stores the result in the left
/// one, or, where the pointer is shared, in a new allocation that replaces it.
#[cfg(feature = "num-traits")]
mod with_num_traits {
  use karat::{
    Decimal, DynamicDecimal, HalfEven, Rounded, Scaled,
    typenum::{U20, U56, U76},
  };
  use num_traits::{CheckedEuclid, Euclid, One, Pow, Saturating as NumSaturating};

  use super::*;

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn a_growable_one_is_recognized_without_building_it() {
    use karat::{
      GrowableDecimal,
      typenum::{U2, U4096},
    };

    let parse = |text: &str| black_box(GrowableDecimal::<U4096>::parse(text).expect("a decimal"));

    // The sign, the scale, the length and the digits at the low end tell, or a power that the stack
    // holds.
    for (text, expected) in [
      ("0".to_string(), false),
      ("-1".to_string(), false),
      ("1e1".to_string(), false),
      ("0.1".to_string(), false),
      ("1.01".to_string(), false),
      ("-1.00".to_string(), false),
      ("2.00".to_string(), false),
      ("1".to_string(), true),
      ("1.00".to_string(), true),
      (format!("1.{}", "0".repeat(38)), true),
      (format!("1.{}", "0".repeat(39)), true),
      (format!("1.{}", "0".repeat(326)), true),
      (format!("1.{}1", "0".repeat(3999)), false),
      // `10^39 + 2^64` has the length and the low zeros of `10^39`, and `14 * 10^40` and
      // `14 * 10^4000` have those of `10^41` and `10^4001`.
      (
        "1.000000000000000000018446744073709551616".to_string(),
        false,
      ),
      (format!("1.4{}", "0".repeat(40)), false),
      (format!("1.4{}", "0".repeat(4000)), false),
    ] {
      let value = parse(&text);
      assert_eq!(allocates!(0, 0; One::is_one(&value)), expected, "{text}");
    }
    // Up to `10^110` a power is its leading 256 bits and zeros below them.
    for scale in [78, 97, 110] {
      for (text, expected) in [
        (format!("1.{}", "0".repeat(scale)), true),
        (format!("1.{}1", "0".repeat(scale - 1)), false),
        (format!("0.{}", "9".repeat(scale)), false),
      ] {
        let value = parse(&text);
        assert_eq!(allocates!(0, 0; One::is_one(&value)), expected, "{text}");
      }
    }
    // A longer power is built to be compared with, and freed.
    let longest = parse(&format!("1.{}", "0".repeat(4000)));
    assert!(allocates!(1, 1; One::is_one(&longest)));
    // So is one for a value that differs from it only above the digits that are looked at first,
    // which are in the words 62 and 63.
    let mut words = [0; 208];
    assert_eq!(longest.copy_magnitude_to(&mut words), Ok(208));
    words[64] ^= 1;
    let near = GrowableDecimal::<U4096>::from_le_words(&words, false, 4000).expect("a decimal");
    let near = black_box(near);
    assert!(!allocates!(1, 1; One::is_one(&near)));
    // No value is `1` at a negative scale, or at a scale that leaves no room for the digit.
    for scale in [2, -1] {
      let value = GrowableDecimal::<U2>::from_le_words(&[1], false, scale).expect("a decimal");
      let value = black_box(value);
      assert!(!allocates!(0, 0; One::is_one(&value)));
    }
  }

  macro_rules! heap_num_traits {
    ($module:ident, $pointer:ident, $replaced:literal) => {
      mod $module {
        use super::*;

        type HeapUint = Uint<U256, $pointer<[u64; 4]>>;
        type HeapInt = Int<U256, $pointer<[u64; 4]>>;
        type HeapDecimal = Decimal<U20, U56, HeapInt>;

        /// The allocations of a result that is stored into an owned operand, and as many frees of
        /// the allocation that the operand had: none in a `Box`, one in a shared pointer.
        const REPLACED: usize = $replaced;

        fn uint(value: u64) -> HeapUint {
          black_box(HeapUint::from(value))
        }

        fn int(value: i64) -> HeapInt {
          black_box(HeapInt::from(value))
        }

        fn largest() -> HeapUint {
          black_box(<HeapUint as FixedInteger>::max_value())
        }

        fn smallest() -> HeapInt {
          black_box(<HeapInt as FixedInteger>::min_value())
        }

        fn decimal(text: &str) -> HeapDecimal {
          black_box(text.parse().expect("a decimal"))
        }

        fn rounded(text: &str) -> Rounded<HeapDecimal, HalfEven> {
          Rounded::new(decimal(text))
        }

        #[test]
        fn setting_integer_constants_keeps_or_replaces_the_owner() {
          let mut x = smallest();
          let original = address(&x);
          allocates!(REPLACED, REPLACED; One::set_one(&mut x));
          assert_eq!(x.to_limbs(), [1, 0, 0, 0]);
          assert_eq!(address(&x) == original, REPLACED == 0);
          allocates!(REPLACED, REPLACED; num_traits::Zero::set_zero(&mut x));
          assert_eq!(x.to_limbs(), [0; 4]);
        }

        /// A Euclidean division builds its quotient and its remainder, and neither for `None` or
        /// before a panic.
        #[test]
        fn euclidean_divisions_build_what_they_return() {
          let (a, b, zero) = (uint(1_000_000), uint(7), uint(0));
          let parts = allocates!(2, 0; Euclid::div_rem_euclid(&a, &b));
          assert_eq!(parts, (uint(142_857), uint(1)));
          assert!(allocates!(2, 0; CheckedEuclid::checked_div_rem_euclid(&a, &b)).is_some());
          assert!(allocates!(0, 0; CheckedEuclid::checked_div_rem_euclid(&a, &zero)).is_none());
          assert_panics_without_allocating(|| Euclid::div_rem_euclid(&a, &zero));

          let least = smallest();
          let (minus_one, minus_two, zero) = (int(-1), int(-2), int(0));
          allocates!(2, 0; Euclid::div_rem_euclid(&least, &minus_two));
          for divisor in [&minus_one, &zero] {
            let parts = allocates!(0, 0; CheckedEuclid::checked_div_rem_euclid(&least, divisor));
            assert!(parts.is_none());
          }
          assert_panics_without_allocating(|| Euclid::div_rem_euclid(&least, &minus_one));
          assert_panics_without_allocating(|| Euclid::div_rem_euclid(&least, &zero));
        }

        /// A value is compared with one without a one to compare with.
        #[test]
        fn one_is_recognized_without_building_it() {
          let (one, seven) = (Wrapping(uint(1)), Wrapping(uint(7)));
          assert!(allocates!(0, 0; One::is_one(&one)));
          assert!(!allocates!(0, 0; One::is_one(&seven)));
          let (one, minus_one) = (Saturating(int(1)), Saturating(int(-1)));
          assert!(allocates!(0, 0; One::is_one(&one)));
          assert!(!allocates!(0, 0; One::is_one(&minus_one)));
          let (one, half) = (rounded("1"), rounded("0.5"));
          assert!(allocates!(0, 0; One::is_one(&one)));
          assert!(!allocates!(0, 0; One::is_one(&half)));
          for (text, expected) in [
            ("1", true),
            ("1.00", true),
            ("1.01", false),
            ("0.1", false),
            ("1e1", false),
            ("-1", false),
            ("0", false),
          ] {
            let value = black_box(DynamicDecimal::<U76, HeapInt>::parse(text).expect("a decimal"));
            assert_eq!(allocates!(0, 0; One::is_one(&value)), expected, "{text}");
          }
        }

        /// A sum and a difference, also a limit, go into the left operand, and the right one is
        /// freed.
        #[test]
        fn saturating_methods_store_into_the_left_operand() {
          let (a, b) = (uint(1_000_000), uint(7));
          let sum = allocates!(REPLACED, 1 + REPLACED; NumSaturating::saturating_add(a, b));
          assert_eq!(sum, uint(1_000_007));
          let (a, b) = (largest(), uint(7));
          let sum = allocates!(REPLACED, 1 + REPLACED; NumSaturating::saturating_add(a, b));
          assert_eq!(sum, largest());
          let (a, b) = (uint(7), uint(1_000_000));
          let zero = allocates!(REPLACED, 1 + REPLACED; NumSaturating::saturating_sub(a, b));
          assert_eq!(zero, uint(0));

          let (a, b) = (smallest(), int(-1));
          let sum = allocates!(REPLACED, 1 + REPLACED; NumSaturating::saturating_add(a, b));
          assert_eq!(sum, smallest());
          let (a, b) = (Saturating(smallest()), Saturating(int(1)));
          let least = allocates!(REPLACED, 1 + REPLACED; NumSaturating::saturating_sub(a, b));
          assert_eq!(least, Saturating(smallest()));

          let (a, b) = (decimal("12.5"), decimal("2.5"));
          let sum = allocates!(REPLACED, 1 + REPLACED; NumSaturating::saturating_add(a, b));
          assert_eq!(sum, decimal("15"));
          let (a, b) = (Scaled::new(decimal("12.5"), 1), Scaled::new(decimal("2.5"), 2));
          let ten = allocates!(REPLACED, 1 + REPLACED; NumSaturating::saturating_sub(a, b));
          assert_eq!(ten.to_string(), "10.00");
          let (a, b) = (rounded("12.5"), rounded("2.5"));
          let sum = allocates!(REPLACED, 1 + REPLACED; NumSaturating::saturating_add(a, b));
          assert_eq!(sum, rounded("15"));
        }

        /// A power goes into its base, and the power of a reference into one allocation. Its
        /// working space, where it spills, is one block.
        #[test]
        fn powers_store_into_the_base() {
          let base = uint(1_000_000);
          let cube = allocates!(REPLACED + WORK, REPLACED + WORK; Pow::pow(base, 3u32));
          assert_eq!(cube, uint(1_000_000_000_000_000_000));
          let base = int(-1_000_000);
          let cube = allocates!(REPLACED + WORK, REPLACED + WORK; Pow::pow(base, &3u32));
          assert_eq!(cube, int(-1_000_000_000_000_000_000));
          let base = Wrapping(int(-1_000_000));
          allocates!(REPLACED + WORK, REPLACED + WORK; Pow::pow(base, 3u32));
          let base = Saturating(largest());
          let most = allocates!(REPLACED + WORK, REPLACED + WORK; Pow::pow(base, 2u32));
          assert_eq!(most, Saturating(largest()));

          let base = uint(1_000_000);
          allocates!(1 + WORK, WORK; Pow::pow(&base, 3u32));
          let base = Wrapping(base);
          allocates!(1 + WORK, WORK; Pow::pow(&base, 3u32));
          let base = Saturating(int(-1_000_000));
          allocates!(1 + WORK, WORK; Pow::pow(&base, 3u32));
        }

        /// The maths functions compute on the stack, so a power of `Rounded` takes no working
        /// space.
        #[cfg(feature = "maths")]
        #[test]
        fn a_power_of_rounded_stores_into_the_base() {
          let base = rounded("1.5");
          let cube = allocates!(REPLACED, REPLACED; Pow::pow(base, 3u32));
          assert_eq!(cube, rounded("3.375"));
          allocates!(1, 0; Pow::pow(&cube, 2u32));
          let base = Rounded::<_, HalfEven>::new(Scaled::new(decimal("1.5"), 1));
          allocates!(REPLACED, REPLACED; Pow::pow(base, &3u32));
        }
      }
    };
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  heap_num_traits!(boxed, Box, 0);

  #[cfg(any(feature = "std", feature = "alloc"))]
  heap_num_traits!(rc, Rc, 1);

  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  heap_num_traits!(arc, Arc, 1);

  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  heap_num_traits!(triomphe_arc, TriompheArc, 1);
}

/// The sampling of `rand` builds each value that it returns once, however many trials it takes, a
/// sampler its two limits, and nothing for an empty range. A growable range also takes a block for
/// a bound that it converts.
#[cfg(feature = "rand")]
mod with_rand {
  use core::convert::Infallible;

  use karat::{
    Decimal, DynamicDecimal, HalfEven, Rounded,
    traits::VariableScale,
    typenum::{U20, U28, U56, U76, U96},
  };
  use rand::{
    Rng, RngExt, TryRng,
    distr::{
      Distribution, StandardUniform, Uniform,
      uniform::{SampleUniform, UniformSampler},
    },
  };

  use super::*;

  /// Gives the states of a linear congruential generator, which allocates nothing.
  struct Congruential(u64);

  impl TryRng for Congruential {
    type Error = Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Infallible> {
      Ok((self.next_u64() >> 32) as u32)
    }

    fn try_next_u64(&mut self) -> Result<u64, Infallible> {
      self.0 = self
        .0
        .wrapping_mul(0x5851_f42d_4c95_7f2d)
        .wrapping_add(0x1405_7b7e_f767_814f);
      Ok(self.0)
    }

    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Infallible> {
      for chunk in dst.chunks_mut(8) {
        let bytes = self.next_u64().to_le_bytes();
        chunk.copy_from_slice(&bytes[..chunk.len()]);
      }
      Ok(())
    }
  }

  struct PanicOnSecondWord(u32);

  impl TryRng for PanicOnSecondWord {
    type Error = Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Infallible> {
      panic!("expected 64-bit draws")
    }

    fn try_next_u64(&mut self) -> Result<u64, Infallible> {
      self.0 += 1;
      if self.0 == 2 {
        panic!("second word")
      }
      Ok(1)
    }

    fn try_fill_bytes(&mut self, _: &mut [u8]) -> Result<(), Infallible> {
      panic!("expected 64-bit draws")
    }
  }

  fn check_second_word<T>()
  where
    StandardUniform: Distribution<T>,
  {
    let mut rng = black_box(PanicOnSecondWord(0));
    assert_panics_without_allocating(|| rng.random::<T>());
    assert_eq!(rng.0, 2);
  }

  /// Checks the counts of a type with ranges, for the range from `low` to `high`.
  fn check_samples<T>(low: T, high: T)
  where
    T: SampleUniform,
    StandardUniform: Distribution<T>,
  {
    let (low, high) = (black_box(low), black_box(high));
    let mut rng = black_box(Congruential(42));
    allocates!(1, 0; rng.random::<T>());
    let range = allocates!(2, 0; Uniform::<T>::new_inclusive(&low, &high)).expect("a range");
    allocates!(1, 0; range.sample(&mut rng));
    let single =
      allocates!(1, 0; <T::Sampler as UniformSampler>::sample_single(&low, &high, &mut rng));
    assert!(single.is_ok());
    assert!(allocates!(0, 0; Uniform::<T>::new(&high, &low)).is_err());
    let empty =
      allocates!(0, 0; <T::Sampler as UniformSampler>::sample_single(&high, &low, &mut rng));
    assert!(empty.is_err());
  }

  /// Checks that the ranges of a run-time decimal build what they return and nothing beside it,
  /// where the two bounds have different scales.
  fn check_dynamic_ranges<T>(low: &str, high: &str)
  where
    T: VariableScale + SampleUniform,
  {
    let parse = |text: &str| black_box(T::parse(text).expect("a decimal"));
    let (low, high) = (parse(low), parse(high));
    let mut rng = black_box(Congruential(42));

    let closed = allocates!(2, 0; Uniform::<T>::new_inclusive(&low, &high)).expect("a range");
    allocates!(1, 0; closed.sample(&mut rng));
    let open = allocates!(2, 0; Uniform::<T>::new(&low, &high)).expect("a range");
    allocates!(1, 0; open.sample(&mut rng));
    let drawn =
      allocates!(1, 0; <T::Sampler as UniformSampler>::sample_single(&low, &high, &mut rng));
    assert!(drawn.is_ok());
    let drawn = allocates!(
      1, 0; <T::Sampler as UniformSampler>::sample_single_inclusive(&low, &high, &mut rng)
    );
    assert!(drawn.is_ok());

    // One value: its sampler hands out clones.
    let (_, [cloned, _]) = counted(|| low.clone());
    let one = allocates!(2, 0; Uniform::<T>::new_inclusive(&low, &low)).expect("a range");
    allocates!(cloned, 0; one.sample(&mut rng));
    let drawn = allocates!(
      1, 0; <T::Sampler as UniformSampler>::sample_single_inclusive(&low, &low, &mut rng)
    );
    assert!(drawn.is_ok());

    assert!(allocates!(0, 0; Uniform::<T>::new(&high, &low)).is_err());
    assert!(allocates!(0, 0; Uniform::<T>::new_inclusive(&high, &low)).is_err());
    assert!(allocates!(0, 0; Uniform::<T>::new(&low, &low)).is_err());
    let empty =
      allocates!(0, 0; <T::Sampler as UniformSampler>::sample_single(&high, &low, &mut rng));
    assert!(empty.is_err());
  }

  /// Checks that bounds without a common scale and a generator that panics leave no block behind.
  /// `large` has too many digits at the scale of `fine`, and `0..large` takes two words.
  fn check_dynamic_refusals<T>(fine: &str, large: &str)
  where
    T: VariableScale + SampleUniform,
  {
    let parse = |text: &str| black_box(T::parse(text).expect("a decimal"));
    let (fine, large, zero) = (parse(fine), parse(large), parse("0"));
    let mut rng = black_box(Congruential(42));
    assert!(allocates!(0, 0; Uniform::<T>::new(&fine, &large)).is_err());
    assert!(allocates!(0, 0; Uniform::<T>::new_inclusive(&fine, &large)).is_err());
    let refused =
      allocates!(0, 0; <T::Sampler as UniformSampler>::sample_single(&fine, &large, &mut rng));
    assert!(refused.is_err());

    let mut rng = black_box(PanicOnSecondWord(0));
    assert_panics_without_allocating(|| {
      <T::Sampler as UniformSampler>::sample_single(&zero, &large, &mut rng)
    });
    assert_eq!(rng.0, 2);
    let range = Uniform::<T>::new(&zero, &large).expect("a range");
    let mut rng = black_box(PanicOnSecondWord(0));
    assert_panics_without_allocating(|| range.sample(&mut rng));
    assert_eq!(rng.0, 2);
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn growable_ranges_convert_each_bound_once() {
    use karat::{
      GrowableDecimal,
      typenum::{U2, U4096, U8192},
    };
    use rand::distr::uniform::Error;

    type Grown = GrowableDecimal<U4096>;
    type Sampler = <Grown as SampleUniform>::Sampler;
    let parse = |text: &str| black_box(Grown::parse(text).expect("a decimal"));
    let mut rng = black_box(Congruential(42));

    // Bounds of one scale are borrowed: a sampler builds its two limits, and a draw its value.
    for (low, high) in [("1.50", "2.50"), ("-2.50", "-1.50")] {
      let (low, high) = (parse(low), parse(high));
      let closed = allocates!(2, 0; Uniform::<Grown>::new_inclusive(&low, &high));
      let closed = closed.expect("a range");
      allocates!(1, 0; closed.sample(&mut rng));
      let open = allocates!(2, 0; Uniform::<Grown>::new(&low, &high)).expect("a range");
      allocates!(1, 0; open.sample(&mut rng));
      let drawn =
        allocates!(1, 0; <Sampler as UniformSampler>::sample_single(&low, &high, &mut rng));
      assert!(drawn.is_ok());
      let drawn = allocates!(
        1, 0; <Sampler as UniformSampler>::sample_single_inclusive(&low, &high, &mut rng)
      );
      assert!(drawn.is_ok());
    }

    // The low bound is converted, and the sampler keeps it.
    let (low, high) = (parse("1.5"), parse("2.50"));
    let closed = allocates!(2, 0; Uniform::<Grown>::new_inclusive(&low, &high));
    assert!(closed.is_ok());
    let drawn =
      allocates!(2, 1; <Sampler as UniformSampler>::sample_single_inclusive(&low, &high, &mut rng));
    assert!(drawn.is_ok());

    // The high bound is converted, and the sampler keeps it.
    let (low, high) = (parse("1.50"), parse("2.5"));
    let closed = allocates!(2, 0; Uniform::<Grown>::new_inclusive(&low, &high));
    assert!(closed.is_ok());
    let drawn =
      allocates!(2, 1; <Sampler as UniformSampler>::sample_single_inclusive(&low, &high, &mut rng));
    assert!(drawn.is_ok());

    // The last value of an open range is one unit below its high bound: in the block of a bound
    // that was converted, in one of its own, or in none for zero.
    for (low, high, blocks) in [("1.50", "2.5", 2), ("-5", "0", 2), ("-5", "1", 1)] {
      let (low, high) = (parse(low), parse(high));
      let open = allocates!(blocks, 0; Uniform::<Grown>::new(&low, &high));
      assert!(open.is_ok());
    }

    // A range of one value has nothing to draw.
    let nines = "9".repeat(4096);
    for text in ["1.50", nines.as_str()] {
      let value = parse(text);
      let one = allocates!(2, 0; Uniform::<Grown>::new_inclusive(&value, &value)).expect("a range");
      allocates!(1, 0; one.sample(&mut rng));
      let drawn = allocates!(
        1, 0; <Sampler as UniformSampler>::sample_single_inclusive(&value, &value, &mut rng)
      );
      assert!(drawn.is_ok());
    }

    // That value takes the block of a bound that was converted.
    let (low, high) = (parse("1.50"), parse("1.5"));
    let drawn =
      allocates!(1, 0; <Sampler as UniformSampler>::sample_single_inclusive(&low, &high, &mut rng));
    assert_eq!(drawn.expect("a range").to_string(), "1.50");
    let low = parse("1.49");
    let drawn = allocates!(1, 0; <Sampler as UniformSampler>::sample_single(&low, &high, &mut rng));
    assert_eq!(drawn.expect("a range").to_string(), "1.49");

    let (low, high) = (parse("1.50"), parse("2.50"));
    assert!(allocates!(0, 0; Uniform::<Grown>::new(&high, &low)).is_err());
    assert!(allocates!(0, 0; Uniform::<Grown>::new_inclusive(&high, &low)).is_err());
    assert!(allocates!(0, 0; Uniform::<Grown>::new(&low, &low)).is_err());
    assert!(
      allocates!(0, 0; <Sampler as UniformSampler>::sample_single(&high, &low, &mut rng)).is_err()
    );
    assert!(
      allocates!(0, 0; <Sampler as UniformSampler>::sample_single_inclusive(&high, &low, &mut rng))
        .is_err()
    );
    assert!(
      allocates!(0, 0; <Sampler as UniformSampler>::sample_single(&low, &low, &mut rng)).is_err()
    );

    // `99` has too many digits at the scale of `0.1`.
    type Two = GrowableDecimal<U2>;
    let parse_two = |text: &str| black_box(Two::parse(text).expect("a decimal"));
    let (tenth, most) = (parse_two("0.1"), parse_two("99"));
    assert!(allocates!(0, 0; Uniform::<Two>::new(&tenth, &most)).is_err());
    assert!(allocates!(0, 0; Uniform::<Two>::new_inclusive(&tenth, &most)).is_err());

    // A span of more than sixteen words takes no block either.
    let zero = parse("0");
    let wide = black_box(parse("1e350").rescale_exact(0).expect("a decimal"));
    let drawn =
      allocates!(1, 0; <Sampler as UniformSampler>::sample_single(&zero, &wide, &mut rng));
    assert!(drawn.is_ok());
    let (low, high) = (parse("1"), parse(&format!("2.{}", "0".repeat(4000))));
    let closed = allocates!(2, 0; Uniform::<Grown>::new_inclusive(&low, &high));
    assert!(closed.is_ok());
    let drawn = allocates!(
      2, 1; <Sampler as UniformSampler>::sample_single_inclusive(&low, &high, &mut rng)
    );
    assert!(drawn.is_ok());

    // An empty range is refused before a bound is converted, unless only the digits of more than
    // thirty-six words tell.
    for (low, high, blocks) in [
      ("1".to_string(), "0e-4000".to_string(), 0),
      ("2".to_string(), format!("1.{}", "0".repeat(4000)), 0),
      ("1.5".to_string(), "1.50".to_string(), 0),
      (format!("2.{}", "0".repeat(39)), "2".to_string(), 0),
      (format!("2.{}", "0".repeat(4000)), "2".to_string(), 1),
    ] {
      let (low, high) = (parse(&low), parse(&high));
      let open = allocates!(blocks, blocks; Uniform::<Grown>::new(&low, &high));
      assert_eq!(open.err(), Some(Error::EmptyRange));
      let drawn = allocates!(
        blocks, blocks; <Sampler as UniformSampler>::sample_single(&low, &high, &mut rng)
      );
      assert_eq!(drawn.err(), Some(Error::EmptyRange));
    }

    // 8192 digits have no room for one more. Their length tells, unless it is that of `10^8191`,
    // which is then built to compare with.
    type Longer = GrowableDecimal<U8192>;
    let parse_longer = |text: &str| black_box(Longer::parse(text).expect("a decimal"));
    let tenth = parse_longer("0.1");
    for (high, blocks) in [("9".repeat(8192), 0), (format!("1{}", "0".repeat(8191)), 1)] {
      let high = parse_longer(&high);
      let open = allocates!(blocks, blocks; Uniform::<Longer>::new(&tenth, &high));
      assert_eq!(open.err(), Some(Error::NonFinite));
      let drawn = allocates!(
        blocks, blocks;
        <<Longer as SampleUniform>::Sampler as UniformSampler>::sample_single(
          &tenth, &high, &mut rng
        )
      );
      assert_eq!(drawn.err(), Some(Error::NonFinite));
    }
  }

  /// A draw takes one block for its value, and a zero does not keep it.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn a_growable_zero_that_is_drawn_keeps_no_block() {
    use karat::GrowableDecimal;

    type Sampler = <GrowableDecimal as SampleUniform>::Sampler;
    let parse = |text: &str| black_box(<GrowableDecimal>::parse(text).expect("a decimal"));
    let (low, high) = (parse("-1"), parse("1"));
    let range = Uniform::<GrowableDecimal>::new_inclusive(&low, &high).expect("a range");
    let mut rng = black_box(Congruential(42));
    let mut zeros = 0;
    for _ in 0..16 {
      let drawn = counted(|| range.sample(&mut rng));
      let single = counted(|| {
        <Sampler as UniformSampler>::sample_single_inclusive(&low, &high, &mut rng)
          .expect("a range")
      });
      for (value, counts) in [drawn, single] {
        let zero = usize::from(value.is_zero());
        assert_eq!(counts, [1, zero]);
        zeros += zero;
      }
    }
    assert!((1..32).contains(&zeros));
  }

  macro_rules! heap_rand {
    ($module:ident, $pointer:ident) => {
      mod $module {
        use super::*;

        type HeapUint = Uint<U256, $pointer<[u64; 4]>>;
        type HeapInt = Int<U256, $pointer<[u64; 4]>>;
        type HeapDecimal = Decimal<U20, U56, HeapInt>;

        #[test]
        fn a_panicking_generator_allocates_nothing() {
          // The padding puts even a Box beyond the 512-byte staging limit.
          check_second_word::<Uint<U256, $pointer<[u64; 65]>>>();
          check_second_word::<Int<U256, $pointer<[u64; 65]>>>();
        }

        #[test]
        fn samples_are_built_once() {
          check_samples(HeapUint::from(7u64), HeapUint::from(1_000_000u64));
          check_samples(HeapInt::from(-7i64), HeapInt::from(1_000_000i64));
          let decimal = |text: &str| text.parse::<HeapDecimal>().expect("a decimal");
          check_samples(decimal("-1.5"), decimal("2.5"));
          check_samples(Wrapping(HeapInt::from(-7i64)), Wrapping(HeapInt::from(7i64)));
          check_samples(
            Rounded::<_, HalfEven>::new(decimal("-1.5")),
            Rounded::<_, HalfEven>::new(decimal("2.5")),
          );

          let mut rng = black_box(Congruential(42));
          allocates!(1, 0; rng.random::<NonZeroUint<U256, $pointer<[u64; 4]>>>());
          allocates!(1, 0; rng.random::<FixedBits<U256, $pointer<[u64; 4]>>>());
          allocates!(1, 0; rng.random::<FixedBytes<U256, $pointer<[u8; 32]>>>());
        }

        #[test]
        fn ranges_of_run_time_decimals_build_what_they_return() {
          type Wide = DynamicDecimal<U76, HeapInt>;
          type Small = DynamicDecimal<U28, Uint<U96, $pointer<[u32; 3]>>>;

          check_dynamic_ranges::<Wide>("-1.5", "2.50");
          check_dynamic_ranges::<Small>("0.5", "2.50");
          check_dynamic_refusals::<Wide>("1e-76", "1e24");
          check_dynamic_refusals::<Small>("1e-28", "1e24");
        }
      }
    };
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  heap_rand!(boxed, Box);

  #[cfg(any(feature = "std", feature = "alloc"))]
  heap_rand!(rc, Rc);

  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  heap_rand!(arc, Arc);

  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  heap_rand!(triomphe_arc, TriompheArc);
}

#[cfg(feature = "borsh")]
mod with_borsh {
  use ::borsh::{from_slice, to_writer};
  use karat::{FixedHash, b4096, f80, i4096, typenum::U4096, u4096};

  use super::*;

  /// Writes `$value` into a buffer with room and reads it back, which allocates `$storage` blocks:
  /// those of its storage.
  macro_rules! round_trips {
    ($storage:expr, $ty:ty, $value:expr) => {{
      let value: $ty = black_box($value);
      let mut out = Vec::<u8>::with_capacity(512);
      allocates!(0, 0; to_writer(&mut out, &value)).unwrap();
      let back = allocates!($storage, 0; from_slice::<$ty>(&out)).unwrap();
      assert_eq!(back, value);
    }};
  }

  #[test]
  fn a_value_is_read_without_a_block_of_its_bytes() {
    round_trips!(0, u4096, u4096::MAX);
    round_trips!(0, i4096, i4096::MIN);
    round_trips!(0, b4096, b4096::from_uint(u4096::MAX));
    round_trips!(0, FixedBytes<U4096>, FixedBytes::<U4096>::repeat_byte(0xa5));
    round_trips!(0, FixedHash<U4096>, FixedHash::<U4096>::repeat_byte(0xa5));
    round_trips!(0, f80, f80::MAX);
    round_trips!(0, karat::aliases::f128, karat::aliases::f128::MIN);
  }

  /// A value is checked before its storage is built, and a zero for a non-zero integer is refused
  /// there too: a failure costs what the same failure costs in the inline storage, its error.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn a_boxed_value_is_built_once_it_is_checked() {
    type Boxed = Uint<U4096, Box<[u64; 64]>>;
    type BoxedNonZero = NonZeroUint<U4096, Box<[u64; 64]>>;
    type BoxedNonZeroInt = NonZeroInt<U4096, Box<[u64; 64]>>;
    type BoxedPartial = Int<U100, Box<[u64; 2]>>;

    fn failure<T: ::borsh::BorshDeserialize>(bytes: &[u8]) -> [usize; 2] {
      let (result, counts) = counted(|| from_slice::<T>(black_box(bytes)));
      assert!(result.is_err());
      counts
    }

    round_trips!(1, Boxed, <Boxed as FixedInteger>::max_value());

    let zero = [0; 512];
    let inline = failure::<NonZeroUint<U4096>>(&zero);
    assert_eq!(failure::<BoxedNonZero>(&zero), inline);
    assert_eq!(failure::<BoxedNonZeroInt>(&zero), inline);

    let mut unused_bit = [0; 13];
    unused_bit[12] = 0x10;
    let inline = failure::<Int<U100>>(&unused_bit);
    assert_eq!(failure::<BoxedPartial>(&unused_bit), inline);
  }
}

#[cfg(feature = "postgres-types")]
mod with_postgres_types {
  use ::bytes::BytesMut;
  use ::postgres_types::{FromSql, ToSql, Type};
  use karat::{
    Decimal, HalfEven, Rounded, Scaled,
    typenum::{U8, U10, U18, U60, U8192},
    u320, u4096,
  };

  use super::*;

  /// Writes `value` as a `NUMERIC` into a buffer with room, which allocates `$blocks` blocks and
  /// frees them, and reads it back, which allocates nothing.
  macro_rules! round_trips {
    ($blocks:expr, $ty:ty, $value:expr) => {{
      let value: $ty = black_box($value);
      let mut out = BytesMut::with_capacity(1 << 13);
      allocates!($blocks, $blocks; value.to_sql(&Type::NUMERIC, &mut out)).unwrap();
      let back = allocates!(0, 0; <$ty>::from_sql(&Type::NUMERIC, &out)).unwrap();
      assert_eq!(back, value);
    }};
  }

  #[test]
  fn only_the_digits_of_a_long_integer_take_a_block() {
    type Price = Decimal<U10, U8>;
    type Amount = Decimal<U60, U18, u320>;

    round_trips!(0, Price, "-64250.5".parse().unwrap());
    round_trips!(0, Scaled<Price>, "-64250.500".parse().unwrap());
    round_trips!(0, Rounded<Price, HalfEven>, Rounded::new(Price::MAX));
    round_trips!(0, Amount, Amount::MAX);
    round_trips!(0, u4096, u4096::MAX);
    round_trips!(0, Uint<U8192>, Uint::<U8192>::ONE << 4118u32);
    round_trips!(1, Uint<U8192>, Uint::<U8192>::ONE << 4119u32);
    round_trips!(1, Uint<U8192>, Uint::<U8192>::MAX);
    round_trips!(1, Int<U8192>, Int::<U8192>::MIN);
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn numeric_live_prefix_uses_only_the_returned_allocation() {
    type Wide = Uint<U8192, Box<[u64; 128]>>;
    let mut out = BytesMut::with_capacity(2048);
    let value = black_box(Wide::from_limbs([u64::MAX; 128]));
    allocates!(1, 1; value.to_sql(&Type::NUMERIC, &mut out)).unwrap();
    let back = allocates!(1, 0; Wide::from_sql(&Type::NUMERIC, &out)).unwrap();
    assert_eq!(back, value);
  }

  /// A value in a heap storage is read into the block that it returns.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn a_boxed_value_is_read_into_its_storage() {
    type Boxed = Uint<U256, Box<[u64; 4]>>;

    let mut out = BytesMut::with_capacity(1 << 13);
    let value = black_box(Boxed::from_limbs([1, 2, 3, 4]));
    allocates!(0, 0; value.to_sql(&Type::NUMERIC, &mut out)).unwrap();
    let back = allocates!(1, 0; Boxed::from_sql(&Type::NUMERIC, &out)).unwrap();
    assert_eq!(back, value);

    // From the other types too. An error allocates its own box alone.
    let read = |raw: &[u8]| Boxed::from_sql(&Type::INT8, raw);
    assert!(allocates!(1, 0; read(&[0, 0, 0, 0, 0, 0, 0, 5])).is_ok());
    assert!(allocates!(1, 0; read(&[0xff; 8])).is_err());

    type Amount = Rounded<Decimal<U10, U8, Int<U256, Box<[u64; 4]>>>, HalfEven>;
    let read = |float: f64| Amount::from_sql(&Type::FLOAT8, &float.to_be_bytes());
    assert!(allocates!(1, 0; read(0.01)).is_ok());
    assert!(allocates!(1, 0; read(f64::NAN)).is_err());
    assert!(allocates!(1, 0; read(1e10)).is_err());
  }

  /// The forms of `karat::db` are written into the buffer and read into the storage of the value,
  /// without a block in between.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn a_stored_form_is_read_into_its_storage() {
    use karat::db::{CanonicalText, Coefficient, OrderedBytes};

    type Boxed = Decimal<U10, U8, Int<U256, Box<[u64; 4]>>>;

    macro_rules! check {
      ($form:ident: $ty:ident) => {{
        let stored = black_box($form("-2.5".parse::<Boxed>().unwrap()));
        let mut out = BytesMut::with_capacity(1 << 8);
        allocates!(0, 0; stored.to_sql(&Type::$ty, &mut out)).unwrap();
        let back = allocates!(1, 0; $form::<Boxed>::from_sql(&Type::$ty, &out)).unwrap();
        assert_eq!(back, stored);
      }};
    }
    check!(OrderedBytes: BYTEA);
    check!(CanonicalText: TEXT);
    check!(Coefficient: INT8);
  }
}

#[cfg(all(feature = "zeroize", any(feature = "std", feature = "alloc")))]
mod zeroize_allocations {
  use ::zeroize::{Zeroize, Zeroizing};
  use karat::{
    Decimal, FixedHash, HalfEven, Rounded, Scaled,
    traits::FixedDecimal,
    typenum::{U20, U56, U160, U4096},
    web3::BoxedBloom,
  };

  use super::*;

  #[test]
  fn boxed_zeroize_is_in_place_and_preserves_allocation_counts() {
    type BoxU256 = Uint<U256, Box<[u64; 4]>>;
    type BoxI256 = Int<U256, Box<[u64; 4]>>;
    type BoxU4096 = Uint<U4096, Box<[u64; 64]>>;
    type BoxBits256 = FixedBits<U256, Box<[u64; 4]>>;
    type BoxBytes256 = FixedBytes<U256, Box<[u64; 4]>>;
    type BoxHash256 = FixedHash<U256, Box<[u64; 4]>>;
    type BoxHash160 = FixedHash<U160, Box<[u8; 20]>>;
    type BoxDec = Decimal<U20, U56, Int<U256, Box<[u64; 4]>>>;

    let mut u256 = black_box(BoxU256::from_limbs([1, 2, 3, u64::MAX]));
    let addr = address(&u256);
    allocates!(0, 0; u256.zeroize());
    assert!(u256.is_zero());
    assert_eq!(address(&u256), addr);

    let mut u4096 = black_box(BoxU4096::from_limbs([0xa5a5_5a5a_u64; 64]));
    let addr = address(&u4096);
    allocates!(0, 0; u4096.zeroize());
    assert!(u4096.is_zero());
    assert_eq!(address(&u4096), addr);

    let mut i256 = black_box(BoxI256::from_limbs([u64::MAX; 4]));
    let addr = address(&i256);
    allocates!(0, 0; i256.zeroize());
    assert!(i256.is_zero());
    assert_eq!(address(&i256), addr);

    let mut bits = black_box(BoxBits256::from_uint(BoxU256::from_limbs([0x55; 4])));
    let addr = address(bits.as_uint());
    allocates!(0, 0; bits.zeroize());
    assert!(bits.as_uint().is_zero());
    assert_eq!(bits.count_ones(), 0);
    assert_eq!(address(bits.as_uint()), addr);

    let mut bytes = black_box(BoxBytes256::repeat_byte(0xab));
    let addr = std::ptr::from_ref(bytes.as_words());
    allocates!(0, 0; bytes.zeroize());
    assert!(bytes.is_zero());
    assert_eq!(std::ptr::from_ref(bytes.as_words()), addr);

    let mut bloom = black_box(BoxedBloom::repeat_byte(0x7f));
    let addr = std::ptr::from_ref(bloom.as_words());
    allocates!(0, 0; bloom.zeroize());
    assert!(bloom.is_zero());
    assert_eq!(std::ptr::from_ref(bloom.as_words()), addr);

    let mut hash256 = black_box(BoxHash256::repeat_byte(0xde));
    let addr = std::ptr::from_ref(hash256.as_words());
    allocates!(0, 0; hash256.zeroize());
    assert!(hash256.is_zero());
    assert_eq!(std::ptr::from_ref(hash256.as_words()), addr);

    let mut hash160 = black_box(BoxHash160::repeat_byte(0x33));
    let addr = std::ptr::from_ref(hash160.as_words());
    allocates!(0, 0; hash160.zeroize());
    assert!(hash160.is_zero());
    assert_eq!(std::ptr::from_ref(hash160.as_words()), addr);

    let raw_dec = black_box(Box::new([123_456u64, 789, 0, 0]));
    let addr = std::ptr::from_ref(&*raw_dec);
    let mut dec = black_box(BoxDec::from_repr(BoxI256::from(raw_dec)).unwrap());
    allocates!(0, 0; dec.zeroize());
    assert!(dec.is_zero());
    assert_eq!(address(&dec.into_repr()), addr);

    let raw_scaled = black_box(Box::new([222_333u64, 444, 0, 0]));
    let addr = std::ptr::from_ref(&*raw_scaled);
    let mut scaled = black_box(Scaled::new(
      BoxDec::from_repr(BoxI256::from(raw_scaled)).unwrap(),
      8,
    ));
    allocates!(0, 0; scaled.zeroize());
    assert!(scaled.value().is_zero());
    assert_eq!(scaled.scale(), 0);
    assert_eq!(address(&scaled.into_value().into_repr()), addr);

    let raw_rounded = black_box(Box::new([555_666u64, 777, 0, 0]));
    let addr = std::ptr::from_ref(&*raw_rounded);
    let mut rounded: Rounded<BoxDec, HalfEven> = black_box(Rounded::new(
      BoxDec::from_repr(BoxI256::from(raw_rounded)).unwrap(),
    ));
    allocates!(0, 0; rounded.zeroize());
    assert!(rounded.as_inner().is_zero());
    assert_eq!(address(&rounded.into_inner().into_repr()), addr);

    let mut wrap = black_box(Wrapping(BoxU256::from_limbs([9, 8, 7, 6])));
    let addr = address(&wrap.0);
    allocates!(0, 0; wrap.zeroize());
    assert!(wrap.0.is_zero());
    assert_eq!(address(&wrap.0), addr);

    let mut sat = black_box(Saturating(BoxI256::from_limbs([u64::MAX; 4])));
    let addr = address(&sat.0);
    allocates!(0, 0; sat.zeroize());
    assert!(sat.0.is_zero());
    assert_eq!(address(&sat.0), addr);

    // Dropping `Zeroizing<BoxU256>` zeroes in place and frees once without allocating.
    let secret = black_box(Zeroizing::new(BoxU256::from_limbs([0xdead_beef; 4])));
    allocates!(0, 1; drop(secret));
  }

  #[test]
  fn working_space_drop_zeroize_adds_zero_allocations() {
    type BoxU256 = Uint<U256, Box<[u64; 4]>>;
    type BoxU4096 = Uint<U4096, Box<[u64; 64]>>;

    let div_a = black_box(BoxU256::from_limbs([5, 0, 0, 1]));
    let div_b = black_box(BoxU256::from_limbs([3, 1, 0, 0]));
    let one_limb = black_box(BoxU256::from_limbs([7, 0, 0, 0]));
    let coprime = black_box(BoxU256::from_limbs([5, 0, 2, 0]));
    let no_inv = black_box(BoxU256::from_limbs([3, 0, 6, 0]));
    let mod_odd = black_box(BoxU256::from_limbs([3, 0, 12, 0]));
    let wide_g1 = black_box(BoxU256::from_limbs([0, 0, 6, 0]));
    let wide_g2 = black_box(BoxU256::from_limbs([0, 0, 10, 0]));

    let mut pow_res = allocates!(1 + WORK, WORK; div_a.pow_mod(&one_limb, &mod_odd));
    allocates!(0, 0; pow_res.zeroize());
    assert!(pow_res.is_zero());

    let mut inv_res = allocates!(1 + WORK, WORK; coprime.inv_mod(&mod_odd)).unwrap();
    allocates!(0, 0; inv_res.zeroize());
    assert!(inv_res.is_zero());

    assert!(allocates!(WORK, WORK; no_inv.inv_mod(&mod_odd)).is_none());
    allocates!(1 + WORK, WORK; div_a.mul_mod(&div_b, &mod_odd));
    allocates!(1 + WORK, WORK; wide_g1.gcd(&wide_g2));
    allocates!(3 + WORK, WORK; wide_g1.extended_gcd(&wide_g2));

    let mut limbs_a = [0u64; 64];
    let mut limbs_b = [0u64; 64];
    limbs_a[..32].fill(3);
    limbs_b[..32].fill(5);
    let a4096 = black_box(BoxU4096::from_limbs(limbs_a));
    let b4096 = black_box(BoxU4096::from_limbs(limbs_b));
    let odd4096 = black_box(<BoxU4096 as FixedInteger>::max_value());
    allocates!(1 + WORK, WORK; &a4096 * &b4096);
    allocates!(1 + WORK, WORK; a4096.mul_redc(&b4096, &odd4096, 1));
    allocates!(1 + WORK, WORK; a4096.square_redc(&odd4096, 1));
  }

  /// The blocks that `operation` freed, and those among them that held a byte that is not zero. It
  /// must free only blocks that it allocates. Its result is freed after the watch.
  fn freed<T>(operation: impl FnOnce() -> T) -> [usize; 2] {
    DIRTY.set(0);
    WATCHED.set(true);
    let (result, [_, frees]) = counted(operation);
    WATCHED.set(false);
    drop(result);
    [frees, DIRTY.get()]
  }

  /// Every block that karat allocates for itself is zero when it is freed. A wide operation takes
  /// one only above `WORK_STACK`, and the iterator of the digits at every width.
  #[test]
  fn a_block_is_zeroed_before_it_is_freed() {
    type Boxed = Uint<U4096, Box<[u64; 64]>>;

    macro_rules! frees_zeroed {
      ($blocks:expr; $operation:expr) => {
        assert_eq!(
          freed(|| $operation),
          [$blocks, 0],
          "{}",
          stringify!($operation)
        )
      };
    }

    // The watch sees a block that is not zero.
    assert_eq!(freed(|| drop(black_box(vec![3u64; 64]))), [1, 1]);

    let half = |limb: u64| {
      let mut limbs = [0u64; 64];
      limbs[..32].fill(limb);
      black_box(Boxed::from_limbs(limbs))
    };
    let (a, b) = (half(3), half(5));
    let one = black_box(<Boxed as IntegerOne>::one());
    let odd = black_box(<Boxed as FixedInteger>::max_value());

    let negative = black_box(Int::<U4096, Box<[u64; 64]>>::from_limbs([u64::MAX - 3; 64]));
    let carry = usize::from(karat::WORK_STACK < 7 * 512);
    frees_zeroed!(carry; negative.carrying_mul(&negative, &negative));
    frees_zeroed!(carry; negative.wrapping_pow(3));
    frees_zeroed!(usize::from(karat::WORK_STACK < 6 * 1024); negative.widening_mul(&negative));
    frees_zeroed!(WORK; &a * &b);
    frees_zeroed!(WORK; &odd / &b);
    frees_zeroed!(WORK; &odd % &b);
    // Halves write an omitted quotient into the same guarded allocation.
    type Larger = Uint<karat::typenum::U8192, Box<[u64; 128]>>;
    let mut limbs = [0; 128];
    limbs[..64].fill(7);
    let d = black_box(Larger::from_limbs(limbs));
    let n = black_box(Larger::max_value());
    let remainder_work = usize::from(karat::WORK_STACK < 5 * 1024);
    frees_zeroed!(remainder_work; &n % &d);
    frees_zeroed!(remainder_work; n.is_multiple_of(&d));
    frees_zeroed!(WORK; a.wrapping_pow(3));
    frees_zeroed!(usize::from(karat::WORK_STACK < 48 * 8); a.isqrt());
    frees_zeroed!(usize::from(karat::WORK_STACK < 98 * 8); a.nth_root(3));
    let three = black_box(Boxed::from(3u8));
    let p = black_box(three.pow(2560));
    let work = usize::from(karat::WORK_STACK < 5 * 512);
    frees_zeroed!(work; p.ilog(&three));
    frees_zeroed!(work; odd.ilog10());
    frees_zeroed!(WORK; odd.gcd(&a));
    frees_zeroed!(WORK; odd.extended_gcd(&a));
    frees_zeroed!(WORK; odd.checked_lcm(&a));
    frees_zeroed!(WORK; a.mul_redc(&b, &odd, 1));
    frees_zeroed!(WORK; a.square_redc(&odd, 1));
    frees_zeroed!(WORK; a.mul_mod(&b, &odd));
    frees_zeroed!(WORK; a.inv_mod(&odd));
    frees_zeroed!(WORK; a.pow_mod(&b, &odd));
    // The steps of a product share one block.
    frees_zeroed!(WORK; [&a, &b, &one].into_iter().product::<Boxed>());

    // The digits of an iterator that is read to its end, and of one that is not.
    let output = usize::from(karat::WORK_STACK < 8 * 512);
    let fixed = black_box(Inline::MAX);
    frees_zeroed!(1; fixed.to_base_be(1000).next());
    frees_zeroed!(1; fixed.to_base_be(3).count());
    frees_zeroed!(1 + output; odd.to_base_be(10).count());
    frees_zeroed!(1 + output; odd.to_base_be(10).next());
    frees_zeroed!(1; odd.to_base_le(10).next());
    frees_zeroed!(1; odd.to_base_le(1 << 63).count());
    let input = "9".repeat(1234);
    let one = usize::from(karat::WORK_STACK < 512);
    frees_zeroed!(one; input.parse::<Boxed>());
    frees_zeroed!(one; Boxed::checked_from_base_be([9;100], 10));
    frees_zeroed!(usize::from(karat::WORK_STACK < 1024); Boxed::checked_from_base_le([9;100],10));
  }

  /// So are the groups of a long integer on their way to PostgreSQL.
  #[cfg(feature = "postgres-types")]
  #[test]
  fn the_groups_of_a_numeric_are_zeroed_before_they_are_freed() {
    use ::postgres_types::{ToSql, Type};
    use karat::typenum::U8192;

    let value = black_box(Uint::<U8192>::MAX);
    let mut out = ::bytes::BytesMut::with_capacity(1 << 13);
    let blocks = freed(|| value.to_sql(&Type::NUMERIC, &mut out).unwrap());
    assert_eq!(blocks, [1, 0]);
  }

  /// The blocks of size at least `min_size` that `operation` freed, and those among them that held
  /// a byte that is not zero.
  fn freed_at_least<T>(min_size: usize, operation: impl FnOnce() -> T) -> [usize; 2] {
    DIRTY.set(0);
    WATCHED_FREES.set(0);
    WATCH_MIN.set(min_size);
    WATCHED.set(true);
    let result = black_box(operation());
    WATCHED.set(false);
    WATCH_MIN.set(0);
    drop(result);
    [WATCHED_FREES.get(), DIRTY.get()]
  }

  /// Late-failing heap operations above the 512-byte staging limit wipe every working block before
  /// freeing it, and `Pending` / `WorkBuf` in fallible byte reads wipe their payload on both error
  /// and panic.
  #[test]
  fn late_result_failures_and_pending_panics_are_wiped() {
    type U4160 = karat::typenum::Sum<karat::typenum::U4096, karat::typenum::U64>;
    type U = Uint<U4160, Box<[u64; 65]>>;
    type I = Int<U4160, Box<[u64; 65]>>;
    type NzU = NonZeroUint<U4160, Box<[u64; 65]>>;

    let mut open_a_w = [0u64; 65];
    open_a_w[..31].fill(0x9e37_79b9_7f4a_7c15);
    open_a_w[31] = 0xf000_0000_0000_0000;
    open_a_w[32] = 1;
    let mut open_b_w = [0u64; 65];
    open_b_w[..32].fill(0xd1b5_4a32_d192_ed03);
    open_b_w[32] = 0x9000_0000_0000_0000;
    let open_a = black_box(U::from_limbs(open_a_w));
    let open_b = black_box(U::from_limbs(open_b_w));

    // Open product overflow (s == 4161) frees at most one block, always zeroed.
    let [n, dirty] = freed(|| assert!(open_a.checked_mul(&open_b).is_none()));
    assert!(n <= 1 && dirty == 0, "open mul: [{n}, {dirty}]");

    // Open power overflow: bit_len == 1387, exp == 3 -> 3 * 1386 = 4158 < 4160 < 3 * 1387.
    let mut cube_w = [0u64; 65];
    cube_w[21] = 0x0000_07ff_ffff_ffff;
    cube_w[0] = 3;
    let cube_base = black_box(U::from_limbs(cube_w));
    let [n, dirty] = freed(|| assert!(cube_base.checked_pow(3).is_none()));
    assert!(n <= 1 && dirty == 0, "open pow: [{n}, {dirty}]");

    // Non-exact division, next multiple overflow, lcm overflow, no inverse, neg pow_mod no inverse.
    let max_u = black_box(U::max_value());
    let mut d_w = [0u64; 65];
    d_w[0] = 7;
    d_w[31] = 1;
    let d_u = black_box(U::from_limbs(d_w));
    let [n, dirty] = freed(|| assert!(max_u.checked_div_exact(&d_u).is_none()));
    assert!(n <= 1 && dirty == 0, "div_exact: [{n}, {dirty}]");
    let [n, dirty] = freed(|| assert!(max_u.checked_next_multiple_of(&d_u).is_none()));
    assert!(n <= 1 && dirty == 0, "next_multiple: [{n}, {dirty}]");
    let [n, dirty] = freed(|| assert!(max_u.checked_lcm(&d_u).is_none()));
    assert!(n <= 1 && dirty == 0, "checked_lcm: [{n}, {dirty}]");

    let three = U::from(3u8);
    let m3 = black_box(d_u.wrapping_mul(&three));
    let a3 = black_box(open_a.wrapping_mul(&three));
    let [n, dirty] = freed(|| assert!(a3.inv_mod(&m3).is_none()));
    assert!(n <= 1 && dirty == 0, "inv_mod: [{n}, {dirty}]");

    let sm3 = black_box(I::from_limbs(*m3.as_limbs()));
    let sa3 = black_box(I::from_limbs(*a3.as_limbs()));
    let neg_exp = black_box(I::from(-5i8));
    let [n, dirty] = freed(|| assert!(sa3.checked_pow_mod(&neg_exp, &sm3).is_none()));
    assert!(n <= 1 && dirty == 0, "neg pow_mod: [{n}, {dirty}]");

    // Failing decimal parse (overflow and bad last digit) and failing base stream.
    let bad_dec = format!("{}g", "9".repeat(1250));
    let [n, dirty] = freed(|| assert!(bad_dec.parse::<U>().is_err()));
    assert!(n <= 1 && dirty == 0, "bad_dec: [{n}, {dirty}]");
    let [n, dirty] = freed(|| assert!(bad_dec.parse::<NzU>().is_err()));
    assert!(n <= 1 && dirty == 0, "bad_dec nz: [{n}, {dirty}]");
    let [n, dirty] = freed(|| assert!(U::checked_from_base_be([9u64; 1300], 10).is_none()));
    assert!(n <= 1 && dirty == 0, "base_be: [{n}, {dirty}]");

    // Positive control for `freed_at_least`.
    assert_eq!(
      freed_at_least(520, || drop(black_box(vec![0xa5u8; 520]))),
      [1, 1]
    );

    // Panicking iterator during wide borrowed `Sum` (PendingLimbs) and borrowed `Product`
    // (WorkBuf when spilled) wipes every freed temporary block.
    {
      let _ = catch_silent_panic(|| panic!("warm unwind"));

      let a = black_box(U::from_limbs([0x5a5a_5a5a_5a5a_5a5a; 65]));
      let mut wide_w = [0u64; 65];
      wide_w[..32].fill(0xa5a5_a5a5_a5a5_a5a5);
      wide_w[0] |= 1;
      let wide = black_box(U::from_limbs(wide_w));

      let sum_items = [&a, &a];
      let [n, dirty] = freed_at_least(520, || {
        let mut idx = 0usize;
        assert!(
          catch_silent_panic(|| {
            core::iter::from_fn(|| {
              if idx == 2 {
                panic!("sum iterator panic");
              }
              let item = sum_items[idx];
              idx += 1;
              Some(item)
            })
            .sum::<U>()
          })
          .is_err()
        );
      });
      assert_eq!(n, 1, "wide borrowed Sum pending block freed on panic");
      assert_eq!(dirty, 0, "wide borrowed Sum pending block wiped on panic");

      let prod_items = [&wide, &wide];
      let [n, dirty] = freed_at_least(520, || {
        let mut idx = 0usize;
        assert!(
          catch_silent_panic(|| {
            core::iter::from_fn(|| {
              if idx == 2 {
                panic!("product iterator panic");
              }
              let item = prod_items[idx];
              idx += 1;
              Some(item)
            })
            .product::<U>()
          })
          .is_err()
        );
      });
      let prod_spills = usize::from(6 * 520 > karat::WORK_STACK);
      assert_eq!(n, prod_spills, "wide borrowed Product block freed on panic");
      assert_eq!(dirty, 0, "wide borrowed Product block wiped on panic");
    }

    #[cfg(feature = "serde")]
    {
      use karat::serde::raw_bytes;
      use serde_core::de::{self, Deserializer, IntoDeserializer, SeqAccess, Visitor};

      struct FailingSeq {
        sent: usize,
        limit: usize,
        do_panic: bool,
      }

      impl<'de> SeqAccess<'de> for FailingSeq {
        type Error = de::value::Error;

        fn next_element_seed<T: de::DeserializeSeed<'de>>(
          &mut self,
          seed: T,
        ) -> Result<Option<T::Value>, Self::Error> {
          if self.sent == self.limit {
            if self.do_panic {
              panic!("serde fill panic");
            }
            return Err(de::Error::custom("stopped"));
          }
          self.sent += 1;
          seed
            .deserialize(IntoDeserializer::<de::value::Error>::into_deserializer(
              0xa5u8,
            ))
            .map(Some)
        }
      }

      struct SeqDe(usize, bool);

      impl<'de> Deserializer<'de> for SeqDe {
        type Error = de::value::Error;

        fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Self::Error> {
          unreachable!()
        }

        fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
          visitor.visit_seq(FailingSeq {
            sent: 0,
            limit: self.0,
            do_panic: self.1,
          })
        }

        serde_core::forward_to_deserialize_any! {
          bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
          byte_buf option unit unit_struct newtype_struct seq tuple tuple_struct
          map struct enum identifier ignored_any
        }
      }

      macro_rules! check_serde_wipe {
        ($repr:ty) => {{
          type B = FixedBytes<U4160, $repr>;
          assert_eq!(
            freed_at_least(520, || {
              assert!(raw_bytes::required::deserialize::<B, _>(SeqDe(200, false)).is_err());
            }),
            [1, 0]
          );
          assert_eq!(
            freed_at_least(520, || {
              catch_silent_panic(|| {
                let _ = raw_bytes::required::deserialize::<B, _>(SeqDe(200, true));
              })
              .unwrap_err()
            }),
            [1, 0]
          );
        }};
      }

      check_serde_wipe!(Box<[u8; 520]>);
      check_serde_wipe!(Rc<[u8; 520]>);
      #[cfg(target_has_atomic = "ptr")]
      check_serde_wipe!(Arc<[u8; 520]>);
      check_serde_wipe!(Box<[u64; 65]>);
    }

    #[cfg(feature = "borsh")]
    {
      use ::borsh::{BorshDeserialize, io};

      struct FailRead {
        pos: usize,
        limit: usize,
        do_panic: bool,
      }

      impl io::Read for FailRead {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
          if self.pos >= self.limit {
            if self.do_panic {
              panic!("borsh fill panic");
            }
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "short"));
          }
          let take = buf.len().min(self.limit - self.pos);
          buf[..take].fill(0xa5);
          self.pos += take;
          Ok(take)
        }
      }

      macro_rules! check_borsh_wipe {
        ($repr:ty) => {{
          type B = FixedBytes<U4160, $repr>;
          assert_eq!(
            freed_at_least(520, || {
              let mut r = FailRead {
                pos: 0,
                limit: 200,
                do_panic: false,
              };
              assert!(B::deserialize_reader(&mut r).is_err());
            }),
            [1, 0]
          );
          assert_eq!(
            freed_at_least(520, || {
              let mut r = FailRead {
                pos: 0,
                limit: 200,
                do_panic: true,
              };
              catch_silent_panic(|| {
                let _ = B::deserialize_reader(&mut r);
              })
              .unwrap_err()
            }),
            [1, 0]
          );
        }};
      }

      check_borsh_wipe!(Box<[u8; 520]>);
      check_borsh_wipe!(Rc<[u8; 520]>);
      #[cfg(target_has_atomic = "ptr")]
      check_borsh_wipe!(Arc<[u8; 520]>);
      check_borsh_wipe!(Box<[u64; 65]>);
    }
  }

  #[cfg(feature = "serde")]
  #[test]
  fn integer_serde_buffers_are_wiped_on_failure() {
    use karat::serde::be_bytes;
    use serde_core::de::value::{Error, SeqDeserializer};
    type Heap = Uint<U256, Box<[u64; 4]>>;
    #[derive(serde_full::Serialize)]
    #[serde(crate = "serde_full")]
    struct Bytes(#[serde(with = "karat::serde::be_bytes::required")] Heap);
    let seq = SeqDeserializer::<_, Error>::new([255u8; 32].into_iter());
    assert_eq!(
      freed(|| be_bytes::required::deserialize::<Heap, _>(seq).unwrap()),
      [WORK, 0]
    );
    let value = Bytes(Heap::from_limbs([u64::MAX; 4]));
    // Postcard's fixed output is too short. Its error owns no bytes.
    assert_eq!(
      freed(|| postcard::to_slice(&value, &mut [0; 1]).unwrap_err()),
      [WORK, 0]
    );
  }

  #[test]
  fn growable_decimal_wipes_on_replacement_error_and_unwind() {
    use core::any::Any;
    use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

    use karat::{
      DynamicDecimal, DynamicDecimalError, Growable,
      typenum::{U20, U4096},
    };

    type G20 = DynamicDecimal<U20, Growable>;
    type G4096 = DynamicDecimal<U4096, Growable>;

    // Replacement during clone_from and += growth wipes the superseded 1-word guarded block.
    let wider =
      black_box(G4096::from_le_words(&[0x1111, 0x2222, 0x3333, 0x4444], true, 2).unwrap());
    assert_eq!(
      freed(|| {
        let mut small = G4096::from_le_words(&[0xdead_beef_cafe_babe], false, 1).unwrap();
        small.clone_from(&wider);
        small
      }),
      [1, 0]
    );
    let big_add = black_box(G4096::from_le_words(&[1, 2, 3, 4], false, 1).unwrap());
    assert_eq!(
      freed(|| {
        let mut small = G4096::from_le_words(&[0xdead_beef_cafe_babe], false, 1).unwrap();
        small += &big_add;
        small
      }),
      [1, 0]
    );

    // Error path: moving an out-of-range Growable into a narrower budget drops and wipes it.
    assert_eq!(
      freed(|| {
        let big = G4096::from_le_words(&[0x1111, 0x2222, 0x3333], true, 0).unwrap();
        let (coeff, _) = big.into_parts();
        let err = G20::from_parts(coeff, 0).err();
        assert_eq!(err, Some(DynamicDecimalError::OutOfRange));
      }),
      [1, 0]
    );

    // Unwind path: measure baseline of an empty prebuilt resume_unwind, prove an unguarded Vec
    // adds a dirty free, and prove Growable adds one freed block with zero additional dirty bytes.
    let base_payload: Box<dyn Any + Send> = Box::new(0x5a5a_u64);
    let base = freed(|| catch_unwind(AssertUnwindSafe(|| resume_unwind(base_payload))));

    let dirty_payload: Box<dyn Any + Send> = Box::new(0x5a5a_u64);
    let with_raw = freed(|| {
      let caught = catch_unwind(AssertUnwindSafe(|| {
        let raw = vec![0xdead_beef_u64, 0xcafe_babe, 0x1357_9bdf];
        black_box(&raw);
        resume_unwind(dirty_payload);
      }));
      assert!(caught.is_err());
      caught
    });
    assert_eq!(with_raw[0] - base[0], 1);
    assert_eq!(with_raw[1] - base[1], 1);

    let payload: Box<dyn Any + Send> = Box::new(0x5a5a_u64);
    let with_secret = freed(|| {
      let caught = catch_unwind(AssertUnwindSafe(|| {
        let secret =
          G4096::from_le_words(&[0xdead_beef, 0xcafe_babe, 0x1357_9bdf], true, 4).unwrap();
        black_box(&secret);
        resume_unwind(payload);
      }));
      assert!(caught.is_err());
      caught
    });
    assert_eq!(with_secret[0] - base[0], 1);
    assert_eq!(with_secret[1], base[1]);
  }
}

/// Writing and reading floats with postcard allocates nothing, for valid values and for errors.
#[cfg(feature = "serde")]
#[test]
fn float_serde_allocates_nothing() {
  use karat::{
    aliases::{f16, f128},
    f8e4m3, f80,
  };

  let mut buf = [0u8; 64];

  let f16_max = black_box(f16::MAX);
  let len = allocates!(0, 0; postcard::to_slice(&f16_max, &mut buf).unwrap().len());
  let round: f16 = allocates!(0, 0; postcard::from_bytes(&buf[..len])).unwrap();
  assert_eq!(round.to_bits(), f16::MAX.to_bits());

  let f80_max = black_box(f80::MAX);
  let len = allocates!(0, 0; postcard::to_slice(&f80_max, &mut buf).unwrap().len());
  let round: f80 = allocates!(0, 0; postcard::from_bytes(&buf[..len])).unwrap();
  assert_eq!(round.to_bits(), f80::MAX.to_bits());

  let f128_max = black_box(f128::MAX);
  let len = allocates!(0, 0; postcard::to_slice(&f128_max, &mut buf).unwrap().len());
  let round: f128 = allocates!(0, 0; postcard::from_bytes(&buf[..len])).unwrap();
  assert_eq!(round.to_bits(), f128::MAX.to_bits());

  let len = postcard::to_slice(&1000.0f32, &mut buf).unwrap().len();
  assert!(allocates!(0, 0; postcard::from_bytes::<f8e4m3>(&buf[..len])).is_err());

  let len = postcard::to_slice("1e5000", &mut buf).unwrap().len();
  assert!(allocates!(0, 0; postcard::from_bytes::<f128>(&buf[..len])).is_err());
}

#[cfg(all(feature = "serde", any(feature = "std", feature = "alloc")))]
#[test]
fn integer_serde_buffers_follow_the_storage() {
  use karat::serde::{be_bytes, le_bytes, ruint};
  use serde_core::de::value::{BytesDeserializer, Error, SeqDeserializer, StrDeserializer};

  type Heap = Uint<U256, Box<[u64; 4]>>;
  type Positive = NonZeroUint<U256, Box<[u64; 4]>>;

  #[derive(serde_full::Serialize)]
  #[serde(crate = "serde_full")]
  struct Binary(#[serde(with = "karat::serde::be_bytes::required")] Heap);

  let value = Binary(black_box(Heap::from_limbs([u64::MAX; 4])));
  let mut out = [0; 40];
  assert_eq!(
    allocates!(WORK, WORK; postcard::to_slice(&value, &mut out).unwrap().len()),
    33
  );
  assert_eq!(&out[1..33], &[255; 32]);
  let raw = black_box([255u8; 32]);
  let input = || BytesDeserializer::<Error>::new(&raw);
  let sequence = || SeqDeserializer::<_, Error>::new(raw.iter().copied());
  // A borrowed byte string is already contiguous. A sequence requires
  // a temporary buffer of the width, released on both exits.
  assert!(allocates!(1, 0; be_bytes::required::deserialize::<Heap, _>(input())).is_ok());
  assert!(
    allocates!(1 + WORK, WORK; le_bytes::required::deserialize::<Positive, _>(sequence())).is_ok()
  );
  let small = WORK * usize::from(cfg!(feature = "small-stack"));
  assert!(
    allocates!(small, small; be_bytes::required::deserialize::<Inline, _>(sequence())).is_ok()
  );

  let max = Inline::MAX.to_string().replace('1', "1_");
  let digits = || StrDeserializer::<Error>::new(&max);
  assert!(
    allocates!(1 + WORK, WORK; ruint::required::deserialize::<Positive, _>(digits())).is_ok()
  );
  let hex = format!("0x{}", "_ff".repeat(32));
  let text = StrDeserializer::<Error>::new(&hex);
  assert!(allocates!(1, 0; ruint::required::deserialize::<Heap, _>(text)).is_ok());
}

#[cfg(all(feature = "async-graphql", any(feature = "std", feature = "alloc")))]
#[test]
fn graphql_signed_text_needs_no_joined_buffer() {
  use async_graphql::{ScalarType, Value};
  type Signed = Int<U256, [u64; 4]>;
  type Nonzero = NonZeroInt<U256, Box<[u64; 4]>>;
  let padded = black_box(Value::String(format!("-0x{}1", "0".repeat(65_537))));
  assert!(allocates!(0, 0; <Signed as ScalarType>::is_valid(&padded)));
  let zero = black_box(Value::String("-0x0".into()));
  assert!(!allocates!(0, 0; <Nonzero as ScalarType>::is_valid(&zero)));
  let long = black_box(Value::String("9".repeat(65_537)));
  assert!(!allocates!(0, 0; <Signed as ScalarType>::is_valid(&long)));
}

#[cfg(all(feature = "async-graphql", any(feature = "std", feature = "alloc")))]
#[test]
fn graphql_checks_a_run_time_decimal_without_building_it() {
  use async_graphql::{ScalarType, Value};
  use karat::{
    DynamicDecimal, GrowableDecimal,
    typenum::{U76, U4096},
  };

  type Boxed = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type Long = GrowableDecimal<U4096>;
  let nines = |digits: usize| black_box(Value::String("9".repeat(digits)));
  let (short, long) = (nines(76), nines(4096));
  assert!(allocates!(0, 0; <Boxed as ScalarType>::is_valid(&short)));
  assert!(!allocates!(0, 0; <Boxed as ScalarType>::is_valid(&long)));
  assert!(allocates!(0, 0; <Long as ScalarType>::is_valid(&long)));
}

#[cfg(all(feature = "async-graphql", any(feature = "std", feature = "alloc")))]
#[test]
fn graphql_checks_build_no_value() {
  use async_graphql::{ScalarType, Value};
  use karat::{
    Decimal, FixedHash, Scaled,
    typenum::{U38, U65536},
  };

  type Limbs = Box<[u64; 4]>;
  type Price = Decimal<U38, U38, Int<U256, Limbs>>;
  let text = |text: String| black_box(Value::String(text));

  let hex = text(format!("0x{}", "f".repeat(64)));
  assert!(allocates!(0, 0; <FixedHash<U256, Limbs> as ScalarType>::is_valid(&hex)));
  assert!(allocates!(0, 0; <FixedBytes<U256, Limbs> as ScalarType>::is_valid(&hex)));
  assert!(allocates!(0, 0; <FixedBits<U256, Limbs> as ScalarType>::is_valid(&hex)));

  // 76 digits are more than `u128` holds, so the decimal reader takes working space where none
  // may be on the stack.
  let digits = text("9".repeat(76));
  assert!(allocates!(WORK, WORK; <Uint<U256, Limbs> as ScalarType>::is_valid(&digits)));
  assert!(allocates!(WORK, WORK; <Int<U256, Limbs> as ScalarType>::is_valid(&digits)));
  assert!(allocates!(WORK, WORK; <NonZeroUint<U256, Limbs> as ScalarType>::is_valid(&digits)));
  assert!(allocates!(WORK, WORK; <NonZeroInt<U256, Limbs> as ScalarType>::is_valid(&digits)));
  assert!(allocates!(0, 0; <Uint<U256, Limbs> as ScalarType>::is_valid(&hex)));
  let negative = text(format!("-0x{}", "7".repeat(64)));
  assert!(allocates!(0, 0; <Int<U256, Limbs> as ScalarType>::is_valid(&negative)));
  assert!(allocates!(0, 0; <NonZeroInt<U256, Limbs> as ScalarType>::is_valid(&negative)));

  let decimal = text(format!("{0}.{0}", "9".repeat(38)));
  assert!(allocates!(0, 0; <Price as ScalarType>::is_valid(&decimal)));
  assert!(allocates!(0, 0; <Scaled<Price> as ScalarType>::is_valid(&decimal)));

  type Long = Box<[u64; 1024]>;
  type Unsigned = Uint<U65536, Long>;
  type Signed = Int<U65536, Long>;
  type NonZeroUnsigned = NonZeroUint<U65536, Long>;
  type NonZeroSigned = NonZeroInt<U65536, Long>;

  // A long decimal text takes one block of working space where the eight arrays of the reader, 64
  // KiB here, pass `WORK_STACK`, and no block for a value.
  let block = usize::from(karat::WORK_STACK < 65_536);
  let digits = text("9".repeat(19_728));
  let negative = text(format!("-{}", "9".repeat(19_728)));
  assert!(allocates!(block, block; <Unsigned as ScalarType>::is_valid(&digits)));
  assert!(allocates!(block, block; <NonZeroUnsigned as ScalarType>::is_valid(&digits)));
  assert!(allocates!(block, block; <Signed as ScalarType>::is_valid(&negative)));
  assert!(allocates!(block, block; <NonZeroSigned as ScalarType>::is_valid(&negative)));

  // A text of so few digits that it fits, or one with a wrong byte, is only scanned.
  type Wider = Uint<karat::typenum::U131072, Box<[u64; 2048]>>;
  let digits = text("9".repeat(16_384));
  assert!(allocates!(0, 0; <Unsigned as ScalarType>::is_valid(&digits)));
  let wrong = text(format!("{}!", "9".repeat(19_728)));
  assert!(!allocates!(0, 0; <Unsigned as ScalarType>::is_valid(&wrong)));
  let wrong = text(format!("{}-", "9".repeat(39_000)));
  assert!(!allocates!(0, 0; <Wider as ScalarType>::is_valid(&wrong)));

  // So is a hexadecimal text.
  let hex = text(format!("0x{}", "f".repeat(16_384)));
  assert!(allocates!(0, 0; <Unsigned as ScalarType>::is_valid(&hex)));
  assert!(allocates!(0, 0; <NonZeroUnsigned as ScalarType>::is_valid(&hex)));
  let smallest = text(format!("-0x8{}", "0".repeat(16_383)));
  assert!(allocates!(0, 0; <Signed as ScalarType>::is_valid(&smallest)));
  assert!(allocates!(0, 0; <NonZeroSigned as ScalarType>::is_valid(&smallest)));

  // Twice as wide, the reader passes the 64 KiB of a hosted target too.
  #[cfg(feature = "zeroize")]
  {
    let digits = text("9".repeat(39_000));
    DIRTY.set(0);
    WATCHED.set(true);
    let (valid, [_, frees]) = counted(|| <Wider as ScalarType>::is_valid(&digits));
    WATCHED.set(false);
    assert!(valid);
    assert_eq!([frees, DIRTY.get()], [1, 0], "the working space is wiped");
  }
}

#[cfg(all(feature = "rkyv", any(feature = "std", feature = "alloc")))]
#[test]
fn archive_allocates_only_the_result() {
  use karat::{Decimal, typenum::U2};
  use rkyv::{
    Archived,
    api::low,
    rancor::Failure,
    ser::{allocator::SubAllocator, writer::Buffer},
  };

  type Value = NonZeroUint<U130, Box<[u64; 3]>>;
  type Price = Decimal<U2, U2, Int<U256, Rc<[u64; 4]>>>;
  let zero = [0; 17];
  let bad = [0x7f; 32];
  assert!(allocates!(0, 0; low::from_bytes::<Value, Failure>(&zero)).is_err());
  assert!(allocates!(0, 0; low::from_bytes::<Price, Failure>(&bad)).is_err());
  let mut bytes = [0; 32];
  bytes[0] = 42;
  let price = allocates!(1, 0; low::from_bytes::<Price, Failure>(&bytes)).unwrap();
  let mut out = [0; 32];
  let buffer = Buffer::from(&mut out);
  let stored = allocates!(0, 0; low::to_bytes_in_with_alloc::<_, _, Failure>(
    &price, buffer, SubAllocator::empty()
  ))
  .unwrap();
  let raw = allocates!(0, 0; low::access::<Archived<Price>, Failure>(&stored)).unwrap();
  let checked = allocates!(0, 0; raw.checked()).unwrap();
  assert!(allocates!(0, 0; checked == price));
  let copy = allocates!(1, 0; checked.try_to_native()).unwrap();
  assert_eq!(copy, price);
  let value = allocates!(1, 0; low::from_bytes::<Value, Failure>(&bytes[..17])).unwrap();
  assert!(
    allocates!(0, 0; low::access::<Archived<Value>, Failure>(&bytes[..17]).unwrap().eq(&value))
  );
}

#[cfg(feature = "parity-scale-codec")]
mod with_scale {
  use super::*;
  use karat::{
    Decimal, HalfEven, Rounded, Scaled, i4096,
    typenum::{U2, U4096},
  };
  use parity_scale_codec::{Decode, Encode};

  fn check<T: Encode + Decode + Eq + core::fmt::Debug>(value: T, size: usize, blocks: usize) {
    let mut out = Vec::<u8>::with_capacity(size);
    assert_eq!(allocates!(0, 0; value.size_hint()), size);
    assert_eq!(allocates!(0, 0; value.encoded_size()), size);
    allocates!(0, 0; value.encode_to(&mut out));
    allocates!(0, 0; value.using_encoded(|bytes| assert_eq!(bytes, out)));
    let result = allocates!(blocks, 0; T::decode(&mut &out[..])).unwrap();
    assert_eq!(result, value);
  }

  #[test]
  fn only_the_result_allocates() {
    check(i4096::MIN, 512, 0);
    check(Wrapping(Inline::MAX), 32, 0);
    check(FixedBytes::<U4096>::repeat_byte(0xa5), 512, 0);
    let scaled = Scaled::new(Decimal::<U2, U2>::MAX, u16::MAX);
    check(Rounded::<_, HalfEven>::new(scaled), 4, 0);
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      type Empty = Uint<U0, Box<[u64; 0]>>;
      type Wide = Uint<U4096, Box<[u64; 64]>>;
      check(<Empty as FixedInteger>::zero(), 0, 0);
      check(<Wide as FixedInteger>::max_value(), 512, 1);
      let mut input = &[0u8; 512][..];
      let mut reader = parity_scale_codec::MemTrackingInput::new(&mut input, 1);
      assert!(allocates!(0, 0; Wide::decode(&mut reader)).is_err());
    }
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn a_growable_decimal_without_its_scale_takes_no_block() {
    use karat::GrowableDecimal;

    // A sign, the compact length 1 and the magnitude, without the scale and with it.
    let short = black_box([0_u8, 4, 1]);
    let result = allocates!(0, 0; GrowableDecimal::<U100>::decode(&mut &short[..]));
    assert!(result.is_err());
    let whole = black_box([0_u8, 4, 1, 0, 0, 0, 0]);
    let value = allocates!(1, 0; GrowableDecimal::<U100>::decode(&mut &whole[..])).unwrap();
    assert_eq!(value.to_string(), "1");
  }
}

#[cfg(all(feature = "alloy-rlp", target_has_atomic = "ptr"))]
#[test]
fn rlp_uses_the_callers_buffer() {
  use alloy_rlp::{Decodable, Encodable};
  use karat::u4096;

  let value = black_box(u4096::MAX);
  let mut out = Vec::<u8>::with_capacity(515);
  assert_eq!(allocates!(0, 0; value.length()), 515);
  allocates!(0, 0; value.encode(&mut out));
  assert_eq!(
    allocates!(0, 0; u4096::decode(&mut &out[..])).unwrap(),
    value
  );
}

#[cfg(feature = "num-bigint")]
#[test]
fn oversized_integer_needs_no_copy() {
  use num_bigint::{BigInt, BigUint};

  let huge = BigUint::ONE << 1_000_000usize;
  assert!(allocates!(0, 0; Inline::try_from(&huge)).is_err());
  let negative = -BigInt::from(huge);
  assert!(allocates!(0, 0; Int::<U256>::try_from(&negative)).is_err());
  assert!(allocates!(0, 0; Inline::try_from(&negative)).is_err());
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn number_texts_and_decimal_coefficients_allocate_only_results() {
  use karat::{
    Decimal, FixedHash, Scaled, i256,
    traits::{FixedDecimal, FixedHexText, QuantityText},
    typenum::{U18, U58, U200},
  };

  type BoxU256 = Uint<U256, Box<[u64; 4]>>;
  type BoxI256 = Int<U256, Box<[u64; 4]>>;
  type BoxNzU256 = NonZeroUint<U256, Box<[u64; 4]>>;
  type BoxNzI256 = NonZeroInt<U256, Box<[u64; 4]>>;
  type BoxBits256 = FixedBits<U256, Box<[u64; 4]>>;
  type BoxBytes256 = FixedBytes<U256, Box<[u64; 4]>>;
  type BoxHash256 = FixedHash<U256, Box<[u64; 4]>>;
  type BoxU200 = Uint<U200, Box<[u64; 4]>>;
  type BoxDec = Decimal<U58, U18, BoxI256>;
  type BoxScaled = Scaled<BoxDec>;

  let u = black_box(BoxU256::from(0xdead_beef_u64));
  let i = black_box(BoxI256::from(-42i64));
  let nzu = black_box(BoxNzU256::new(BoxU256::from(7u64)).unwrap());
  let nzi = black_box(BoxNzI256::new(BoxI256::from(-7i64)).unwrap());
  let bits = black_box(BoxBits256::from_uint(BoxU256::from(0x1234u64)));
  let bytes = black_box(BoxBytes256::repeat_byte(0xab));
  let hash = black_box(BoxHash256::repeat_byte(0xcd));

  let mut buf = [0u8; 66];
  assert_eq!(allocates!(0, 0; u.quantity_len()), 10);
  assert_eq!(
    allocates!(0, 0; u.write_quantity(&mut buf)),
    Some("0xdeadbeef")
  );
  assert_eq!(allocates!(0, 0; u.write_quantity(&mut buf[..9])), None);
  assert_eq!(allocates!(0, 0; nzu.quantity_len()), 3);
  assert_eq!(allocates!(0, 0; nzu.write_quantity(&mut buf)), Some("0x7"));

  assert!(allocates!(0, 0; u.write_fixed_hex(&mut buf)).is_some());
  assert!(allocates!(0, 0; u.write_fixed_hex(&mut buf[..65])).is_none());
  assert!(allocates!(0, 0; i.write_fixed_hex(&mut buf)).is_some());
  assert!(allocates!(0, 0; nzu.write_fixed_hex(&mut buf)).is_some());
  assert!(allocates!(0, 0; nzi.write_fixed_hex(&mut buf)).is_some());
  assert!(allocates!(0, 0; bits.write_fixed_hex(&mut buf)).is_some());
  assert!(allocates!(0, 0; bytes.write_fixed_hex(&mut buf)).is_some());
  assert!(allocates!(0, 0; hash.write_fixed_hex(&mut buf)).is_some());

  // Good reads allocate once (plus one temporary work block on wide decimal under WORK_STACK=0).
  assert!(allocates!(1, 0; <BoxU256 as QuantityText>::from_quantity(b"0xdeadbeef")).is_ok());
  assert!(allocates!(1, 0; BoxU256::from_quantity(b"0x0")).is_ok());
  assert!(allocates!(1, 0; BoxNzU256::from_quantity(b"0x7")).is_ok());
  assert!(allocates!(1, 0; BoxU256::from_prefixed(b"0xde_ad_be_ef")).is_ok());
  assert!(allocates!(1, 0; BoxU256::from_prefixed(b"0o77_77")).is_ok());
  assert!(allocates!(1, 0; BoxU256::from_prefixed(b"0b1010_0101")).is_ok());
  assert!(allocates!(1, 0; BoxU256::from_prefixed(b"123_456")).is_ok());
  let wide_dec = Inline::MAX.to_string();
  assert!(allocates!(1 + WORK, WORK; BoxU256::from_prefixed(wide_dec.as_bytes())).is_ok());
  assert!(allocates!(1, 0; BoxNzU256::from_prefixed(b"0x00_07")).is_ok());

  let good_hex = format!("0x{}", "a5".repeat(32));
  let good_bytes = good_hex.as_bytes();
  assert!(allocates!(1, 0; <BoxU256 as FixedHexText>::from_fixed_hex(good_bytes)).is_ok());
  assert!(allocates!(1, 0; BoxI256::from_fixed_hex(good_bytes)).is_ok());
  assert!(allocates!(1, 0; BoxNzU256::from_fixed_hex(good_bytes)).is_ok());
  assert!(allocates!(1, 0; BoxNzI256::from_fixed_hex(good_bytes)).is_ok());
  assert!(allocates!(1, 0; BoxBits256::from_fixed_hex(good_bytes)).is_ok());
  assert!(allocates!(1, 0; BoxBytes256::from_fixed_hex(good_bytes)).is_ok());
  assert!(allocates!(1, 0; BoxHash256::from_fixed_hex(good_bytes)).is_ok());

  // Refused texts allocate nothing.
  let over_hex = format!("0x1{}", "0".repeat(64));
  let zero_hex = format!("0x{}", "0".repeat(64));
  for bad in [
    b"".as_slice(),
    b"123",
    b"0x",
    b"0x01",
    b"0xdeadbeeg",
    over_hex.as_bytes(),
  ] {
    assert!(allocates!(0, 0; BoxU256::from_quantity(bad)).is_err());
    assert!(allocates!(0, 0; BoxNzU256::from_quantity(bad)).is_err());
  }
  assert!(allocates!(0, 0; BoxNzU256::from_quantity(b"0x0")).is_err());
  assert!(allocates!(0, 0; BoxU256::from_prefixed(b"0xdeadbeeg")).is_err());
  assert!(allocates!(0, 0; BoxU256::from_prefixed(over_hex.as_bytes())).is_err());
  assert!(allocates!(0, 0; BoxU256::from_prefixed(b"123z")).is_err());
  assert!(allocates!(0, 0; BoxNzU256::from_prefixed(b"0x0")).is_err());
  assert!(allocates!(0, 0; BoxNzU256::from_prefixed(b"")).is_err());

  let bad_digit_hex = format!("0x{}g", "0".repeat(63));
  for bad in [
    b"".as_slice(),
    b"00",
    b"0x00",
    over_hex.as_bytes(),
    bad_digit_hex.as_bytes(),
  ] {
    assert!(allocates!(0, 0; BoxU256::from_fixed_hex(bad)).is_err());
    assert!(allocates!(0, 0; BoxI256::from_fixed_hex(bad)).is_err());
    assert!(allocates!(0, 0; BoxBits256::from_fixed_hex(bad)).is_err());
    assert!(allocates!(0, 0; BoxBytes256::from_fixed_hex(bad)).is_err());
    assert!(allocates!(0, 0; BoxHash256::from_fixed_hex(bad)).is_err());
  }
  assert!(allocates!(0, 0; BoxNzU256::from_fixed_hex(zero_hex.as_bytes())).is_err());
  assert!(allocates!(0, 0; BoxNzI256::from_fixed_hex(zero_hex.as_bytes())).is_err());
  let over_u200 = format!("0x01{}", "0".repeat(50));
  assert!(allocates!(0, 0; BoxU200::from_fixed_hex(over_u200.as_bytes())).is_err());

  // Decimal coefficient byte methods on boxed Decimal and Scaled.
  let dec = black_box("12345.6789".parse::<BoxDec>().unwrap());
  let scaled = black_box("-12345.678900".parse::<BoxScaled>().unwrap());
  let mut cbuf = [0u8; 32];
  assert_eq!(
    allocates!(0, 0; dec.checked_copy_coefficient_le(&mut cbuf)),
    Some(())
  );
  assert_eq!(
    allocates!(0, 0; dec.checked_copy_coefficient_le(&mut cbuf[..1])),
    None
  );
  assert_eq!(
    allocates!(0, 0; scaled.checked_copy_coefficient_le(&mut cbuf)),
    Some(())
  );
  assert_eq!(
    allocates!(0, 0; scaled.checked_copy_coefficient_le(&mut cbuf[..1])),
    None
  );

  assert!(allocates!(1, 0; <BoxDec as FixedDecimal>::checked_from_coefficient_le(&cbuf)).is_some());
  assert!(allocates!(1, 0; BoxScaled::checked_from_coefficient_le(&cbuf)).is_some());

  // Refused coefficient: too wide for i256, and 10^76 (fits i256, exceeds DIGITS = 76).
  let too_wide = [0x01u8; 33];
  assert!(allocates!(0, 0; BoxDec::checked_from_coefficient_le(&too_wide)).is_none());
  assert!(allocates!(0, 0; BoxScaled::checked_from_coefficient_le(&too_wide)).is_none());
  let ten_pow_76 = i256::from_str_radix(&format!("1{}", "0".repeat(76)), 10).unwrap();
  let over_digits = ten_pow_76.to_le_bytes();
  assert!(allocates!(0, 0; BoxDec::checked_from_coefficient_le(&over_digits)).is_none());
  assert!(allocates!(0, 0; BoxScaled::checked_from_coefficient_le(&over_digits)).is_none());
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn boxed_nonzero_number_texts_allocate_directly() {
  use karat::{ParseNumberErrorKind, traits::QuantityText, typenum::U65536};

  macro_rules! check_width {
    ($bits_ty:ty, $limbs:expr, $bits:expr) => {{
      type BoxU = Uint<$bits_ty, Box<[u64; $limbs]>>;
      type BoxNz = NonZeroUint<$bits_ty, Box<[u64; $limbs]>>;

      let hex_len = $bits / 4;
      let max_hex = format!("0x{}", "f".repeat(hex_len));
      let over_hex = format!("0x1{}", "0".repeat(hex_len));
      let over_bad_hex = format!("0x{}g", "f".repeat(hex_len));

      // Quantity: 1 allocation for values, 0 for refusals.
      let q_zero = allocates!(0, 0; BoxNz::from_quantity(b"0x0")).unwrap_err();
      assert_eq!((q_zero.kind(), q_zero.index()), (ParseNumberErrorKind::Zero, 2));

      for good in [b"0x1".as_slice(), max_hex.as_bytes()] {
        let expected = BoxU::from_quantity(good).unwrap();
        let actual = allocates!(1, 0; BoxNz::from_quantity(good)).unwrap();
        assert_eq!(FixedNonZero::get(actual), expected);
      }

      for bad in [over_hex.as_bytes(), b"0x1g".as_slice(), b"".as_slice()] {
        let expected = BoxU::from_quantity(bad).unwrap_err();
        let actual = allocates!(0, 0; BoxNz::from_quantity(bad)).unwrap_err();
        assert_eq!(actual, expected);
      }

      // Prefixed: 1 allocation for values, 0 for refusals.
      for (zero_text, index) in [
        (b"0x0".as_slice(), 2usize),
        (b"0o0".as_slice(), 2),
        (b"0b0".as_slice(), 2),
        (b"0".as_slice(), 0),
        (b"00_00".as_slice(), 0),
        (b"_".as_slice(), 0),
        (b"".as_slice(), 0),
      ] {
        assert!(FixedInteger::is_zero(
          &BoxU::from_prefixed(zero_text).unwrap()
        ));
        let err = allocates!(0, 0; BoxNz::from_prefixed(zero_text)).unwrap_err();
        assert_eq!((err.kind(), err.index()), (ParseNumberErrorKind::Zero, index));
      }

      for good in [
        b"0x1".as_slice(),
        b"0x00_01".as_slice(),
        b"1".as_slice(),
        b"0o1".as_slice(),
        b"0b1".as_slice(),
        max_hex.as_bytes(),
      ] {
        let expected = BoxU::from_prefixed(good).unwrap();
        let actual = allocates!(1, 0; BoxNz::from_prefixed(good)).unwrap();
        assert_eq!(FixedNonZero::get(actual), expected);
      }

      for bad in [
        over_hex.as_bytes(),
        b"0x1g".as_slice(),
        b"123z".as_slice(),
        over_bad_hex.as_bytes(),
      ] {
        let expected = BoxU::from_prefixed(bad).unwrap_err();
        let actual = allocates!(0, 0; BoxNz::from_prefixed(bad)).unwrap_err();
        assert_eq!(actual, expected);
      }
    }};
  }

  check_width!(U256, 4, 256);
  check_width!(U65536, 1024, 65536);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn dynamic_decimal_box_and_shared_operator_allocations() {
  use std::panic::{AssertUnwindSafe, catch_unwind};

  use karat::{
    DynamicDecimal,
    typenum::{U28, U76, U96, U256},
  };

  type BoxWide = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type BoxSmall = DynamicDecimal<U28, Int<U96, Box<[u32; 3]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

  // Owned Box left/right reuse and in-place assignments.
  let a = black_box(BoxWide::parse("12.50").unwrap());
  let b = black_box(BoxWide::parse("3.2").unwrap());
  let a_ptr = a.as_repr().as_limbs().as_ptr();

  let r_owned_both = allocates!(0, 1; a + b);
  assert!(core::ptr::eq(
    r_owned_both.as_repr().as_limbs().as_ptr(),
    a_ptr
  ));
  assert_eq!(r_owned_both.to_string(), "15.70");

  let c = black_box(BoxWide::parse("4.25").unwrap());
  let d = black_box(BoxWide::parse("1.5").unwrap());
  let c_ptr = c.as_repr().as_limbs().as_ptr();
  let r_left = allocates!(0, 0; c - &d);
  assert!(core::ptr::eq(r_left.as_repr().as_limbs().as_ptr(), c_ptr));
  assert_eq!(r_left.to_string(), "2.75");

  let d_ptr = d.as_repr().as_limbs().as_ptr();
  let r_right = allocates!(0, 0; &r_left - d);
  assert!(core::ptr::eq(r_right.as_repr().as_limbs().as_ptr(), d_ptr));
  assert_eq!(r_right.to_string(), "1.25");

  let e = black_box(BoxWide::parse("0.5").unwrap());
  let e_ptr = e.as_repr().as_limbs().as_ptr();
  let r_rem = allocates!(0, 0; &r_right % e);
  assert!(core::ptr::eq(r_rem.as_repr().as_limbs().as_ptr(), e_ptr));
  assert_eq!(r_rem.to_string(), "0.25");

  let r_rem_ptr = r_rem.as_repr().as_limbs().as_ptr();
  let r_neg = allocates!(0, 0; -r_rem);
  assert!(core::ptr::eq(
    r_neg.as_repr().as_limbs().as_ptr(),
    r_rem_ptr
  ));
  assert_eq!(r_neg.to_string(), "-0.25");

  // Borrowed Box ops allocate once on success, zero on panic.
  let r_borrow = allocates!(1, 0; &r_left * &r_neg);
  assert_eq!(r_borrow.to_string(), "-0.6875");
  let r_neg_ref = allocates!(1, 0; -&r_neg);
  assert_eq!(r_neg_ref.to_string(), "0.25");

  // Box assignments reuse allocation in place.
  let mut target = black_box(BoxWide::parse("10.0").unwrap());
  let target_ptr = target.as_repr().as_limbs().as_ptr();
  let step = black_box(BoxWide::parse("2.50").unwrap());
  allocates!(0, 0; target += &step);
  allocates!(0, 0; target -= &step);
  allocates!(0, 0; target *= &step);
  allocates!(0, 0; target %= &step);
  assert!(core::ptr::eq(
    target.as_repr().as_limbs().as_ptr(),
    target_ptr
  ));
  assert_eq!(target.to_string(), "0.0000");

  // Owned Box Sum reuses first item's Box; borrowed Sum allocates once; empty allocates once.
  let s1 = black_box(BoxWide::parse("1.1").unwrap());
  let s2 = black_box(BoxWide::parse("2.20").unwrap());
  let s3 = black_box(BoxWide::parse("3.300").unwrap());
  let s1_ptr = s1.as_repr().as_limbs().as_ptr();
  let owned_sum: BoxWide = allocates!(0, 2; [s1, s2, s3].into_iter().sum());
  assert!(core::ptr::eq(
    owned_sum.as_repr().as_limbs().as_ptr(),
    s1_ptr
  ));
  assert_eq!(owned_sum.to_string(), "6.600");

  let empty_sum: BoxWide = allocates!(1, 0; core::iter::empty::<BoxWide>().sum());
  assert_eq!(empty_sum.into_parts().1, 0);

  let refs = [
    black_box(BoxWide::parse("1.5").unwrap()),
    black_box(BoxWide::parse("2.50").unwrap()),
  ];
  let ref_sum: BoxWide = allocates!(1, 0; refs.iter().sum());
  assert_eq!(ref_sum.to_string(), "4.00");

  // Failed Box ops panic without allocating, and failed assignments leave target intact.
  let mut max28 = black_box(BoxSmall::parse(&"9".repeat(28)).unwrap());
  let max28_ptr = max28.as_repr().as_limbs().as_ptr();
  let one28 = black_box(BoxSmall::parse("1").unwrap());
  let zero28 = black_box(BoxSmall::parse("0").unwrap());
  assert_panics_without_allocating(|| &max28 + &one28);
  assert_panics_without_allocating(|| &max28 * &max28);
  assert_panics_without_allocating(|| &max28 % &zero28);
  assert_panics_without_allocating(|| [&max28, &one28].into_iter().sum::<BoxSmall>());
  assert!(catch_unwind(AssertUnwindSafe(|| max28 += &one28)).is_err());
  assert!(core::ptr::eq(
    max28.as_repr().as_limbs().as_ptr(),
    max28_ptr
  ));
  assert_eq!(max28.to_string(), "9".repeat(28));

  // Shared Rc ops always allocate a fresh result and never allocate on panic.
  let ra = black_box(RcWide::parse("7.50").unwrap());
  let rb = black_box(RcWide::parse("2").unwrap());
  let r_add = allocates!(1, 0; &ra + &rb);
  let r_add_rc: Rc<[u64; 4]> = r_add.into_parts().0.into();
  assert!(Rc::try_unwrap(r_add_rc).is_ok());

  let ra_keep = ra.clone();
  let r_own = allocates!(1, 0; ra + &rb);
  let r_own_rc: Rc<[u64; 4]> = r_own.into_parts().0.into();
  assert!(Rc::try_unwrap(r_own_rc).is_ok());

  let r_zero = black_box(RcWide::parse("0").unwrap());
  assert_panics_without_allocating(|| &ra_keep % &r_zero);
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn dynamic_decimal_arc_operator_allocations() {
  use karat::{
    DynamicDecimal,
    typenum::{U76, U256},
  };

  type ArcWide = DynamicDecimal<U76, Int<U256, Arc<[u64; 4]>>>;
  let a = black_box(ArcWide::parse("7.50").unwrap());
  let b = black_box(ArcWide::parse("2").unwrap());
  let r = allocates!(1, 0; &a - &b);
  let r_arc: Arc<[u64; 4]> = r.into_parts().0.into();
  assert!(Arc::try_unwrap(r_arc).is_ok());
  let z = black_box(ArcWide::parse("0").unwrap());
  assert_panics_without_allocating(|| &a % &z);
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn dynamic_decimal_triomphe_operator_allocations() {
  use karat::{
    DynamicDecimal,
    typenum::{U76, U256},
  };

  type TriWide = DynamicDecimal<U76, Int<U256, TriompheArc<[u64; 4]>>>;
  let a = black_box(TriWide::parse("7.50").unwrap());
  let b = black_box(TriWide::parse("2").unwrap());
  let r = allocates!(1, 0; &a * &b);
  let r_arc: TriompheArc<[u64; 4]> = r.into_parts().0.into();
  assert!(TriompheArc::try_unwrap(r_arc).is_ok());
  let z = black_box(TriWide::parse("0").unwrap());
  assert_panics_without_allocating(|| &a % &z);
}

#[cfg(all(feature = "rust-decimal", any(feature = "std", feature = "alloc")))]
#[test]
fn dynamic_rust_decimal_adapter_allocations() {
  use ::rust_decimal::Decimal as Rd;
  use karat::{
    DynamicDecimal, DynamicDecimalError,
    aliases::{D28, D38},
    typenum::{U28, U76, U96, U256},
  };

  type BoxWide = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type BoxU28 = DynamicDecimal<U28, Uint<U96, Box<[u32; 3]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

  let max_pos = black_box(Rd::from_parts(u32::MAX, u32::MAX, u32::MAX, false, 28));
  let max_neg = black_box(Rd::from_parts(u32::MAX, u32::MAX, u32::MAX, true, 0));

  // Inline import/export allocates nothing on success or failure.
  let d38 = allocates!(0, 0; D38::try_from(&max_pos)).unwrap();
  assert_eq!(
    allocates!(0, 0; D28::try_from(&max_pos)),
    Err(DynamicDecimalError::OutOfRange)
  );
  let rt = allocates!(0, 0; Rd::try_from(&d38)).unwrap();
  assert_eq!(rt.unpack(), max_pos.unpack());

  let too_big = black_box(D38::from_parts(1_i128 << 96, 0).unwrap());
  let bad_scale = black_box(D38::from_parts(0, -1).unwrap());
  assert_eq!(
    allocates!(0, 0; Rd::try_from(&too_big)),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    allocates!(0, 0; Rd::try_from(&bad_scale)),
    Err(DynamicDecimalError::ScaleOutOfRange)
  );

  // Heap import allocates only the returned storage on success and zero on failure.
  let boxed = allocates!(1, 0; BoxWide::try_from(&max_pos)).unwrap();
  let shared = allocates!(1, 0; RcWide::try_from(&max_neg)).unwrap();
  assert_eq!(
    allocates!(0, 0; BoxU28::try_from(&max_pos)),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    allocates!(0, 0; BoxU28::try_from(&max_neg)),
    Err(DynamicDecimalError::Negative)
  );

  // Heap export allocates nothing on success or failure.
  let _ = allocates!(0, 0; Rd::try_from(&boxed)).unwrap();
  let _ = allocates!(0, 0; Rd::try_from(&shared)).unwrap();
  let third_word = black_box(BoxWide::from_le_words(&[0, 0, 1], false, 0).unwrap());
  assert_eq!(
    allocates!(0, 0; Rd::try_from(&third_word)),
    Err(DynamicDecimalError::OutOfRange)
  );
}

#[cfg(all(
  feature = "rust-decimal",
  feature = "triomphe",
  target_has_atomic = "ptr"
))]
#[test]
fn dynamic_rust_decimal_triomphe_allocations() {
  use ::rust_decimal::Decimal as Rd;
  use karat::{
    DynamicDecimal, DynamicDecimalError,
    typenum::{U28, U76, U96, U256},
  };

  type TriWide = DynamicDecimal<U76, Int<U256, TriompheArc<[u64; 4]>>>;
  type TriU28 = DynamicDecimal<U28, Uint<U96, TriompheArc<[u32; 3]>>>;

  let max_pos = black_box(Rd::from_parts(u32::MAX, u32::MAX, u32::MAX, false, 28));
  let val = allocates!(1, 0; TriWide::try_from(&max_pos)).unwrap();
  let _ = allocates!(0, 0; Rd::try_from(&val)).unwrap();
  assert_eq!(
    allocates!(0, 0; TriU28::try_from(&max_pos)),
    Err(DynamicDecimalError::OutOfRange)
  );
}

#[cfg(all(feature = "bigdecimal", any(feature = "std", feature = "alloc")))]
#[test]
fn dynamic_bigdecimal_adapter_allocations() {
  use ::bigdecimal::{
    BigDecimal as Bd,
    num_bigint::{BigInt as BdInt, BigUint as BdUint, Sign as BdSign},
  };
  use karat::{
    DynamicDecimal, DynamicDecimalError, GrowableDecimal,
    aliases::{D38, D307},
    typenum::{U76, U256, U308, U1024, U4096, U16384},
    u1024,
  };

  type BoxWide = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type BoxU308 = DynamicDecimal<U308, Uint<U1024, Box<[u64; 16]>>>;
  type MaxU308 = DynamicDecimal<U308, u1024>;

  let ten308 = BdUint::from(10_u32).pow(308);
  let max308_bd = black_box(Bd::new(
    BdInt::from_biguint(BdSign::Plus, &ten308 - 1_u32),
    5,
  ));
  let over308_bd = black_box(Bd::new(BdInt::from_biguint(BdSign::Plus, ten308), 5));
  let small_bd = black_box(Bd::new(BdInt::from(-123_400_i64), 4));
  let hostile_bd = black_box(Bd::new(
    BdInt::from_biguint(BdSign::Plus, BdUint::from(1_u32) << 4096_u32),
    0,
  ));
  let bad_scale_bd = black_box(Bd::new(BdInt::from(0_i64), i64::from(i32::MAX) + 1));

  // Inline imports allocate nothing on success or failure (including 16-word max and 4097-bit).
  let inline_max = allocates!(0, 0; MaxU308::try_from(&max308_bd)).unwrap();
  assert_eq!(
    allocates!(0, 0; MaxU308::try_from(&over308_bd)),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    allocates!(0, 0; D307::try_from(&hostile_bd)),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    allocates!(0, 0; D38::try_from(&bad_scale_bd)),
    Err(DynamicDecimalError::ScaleOutOfRange)
  );

  // Heap imports allocate only the returned storage on success (no heap scratch) and 0 on error.
  let boxed_wide = allocates!(1, 0; BoxWide::try_from(&small_bd)).unwrap();
  let boxed_max = allocates!(1, 0; BoxU308::try_from(&max308_bd)).unwrap();
  assert_eq!(
    allocates!(0, 0; BoxU308::try_from(&hostile_bd)),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    allocates!(0, 0; BoxU308::try_from(&small_bd)),
    Err(DynamicDecimalError::Negative)
  );
  assert_eq!(
    allocates!(0, 0; BoxWide::try_from(&bad_scale_bd)),
    Err(DynamicDecimalError::ScaleOutOfRange)
  );

  // Zero export allocates nothing; nonzero fixed export uses stack scratch only (0 frees).
  let zero = black_box(D38::from_parts(0, i32::MIN).unwrap());
  let exported_zero = allocates!(0, 0; Bd::try_from(&zero)).unwrap();
  assert_eq!(exported_zero.fractional_digit_count(), i64::from(i32::MIN));

  let frees_before = FREES.get();
  let exported_max = Bd::try_from(black_box(&inline_max)).unwrap();
  let exported_boxed = Bd::try_from(black_box(&boxed_max)).unwrap();
  let exported_small = Bd::try_from(black_box(&boxed_wide)).unwrap();
  assert_eq!(FREES.get().wrapping_sub(frees_before), 0);
  assert_eq!(
    exported_max.as_bigint_and_scale(),
    max308_bd.as_bigint_and_scale()
  );
  assert_eq!(
    exported_boxed.as_bigint_and_scale(),
    max308_bd.as_bigint_and_scale()
  );
  assert_eq!(
    exported_small.as_bigint_and_scale(),
    small_bd.as_bigint_and_scale()
  );

  // A growable value of more than sixteen words keeps the block that the import fills.
  type Grown = GrowableDecimal<U4096>;
  let ten = BdUint::from(10_u32);
  let long_bd = black_box(Bd::new(
    BdInt::from_biguint(BdSign::Plus, ten.pow(400) - 1_u32),
    7,
  ));
  let too_long_bd = black_box(Bd::new(BdInt::from_biguint(BdSign::Plus, ten.pow(4100)), 0));
  let long = allocates!(1, 0; Grown::try_from(&long_bd)).unwrap();
  let exported_long = Bd::try_from(&long).unwrap();
  assert_eq!(
    exported_long.as_bigint_and_scale(),
    long_bd.as_bigint_and_scale()
  );
  let small = allocates!(1, 0; Grown::try_from(&small_bd)).unwrap();
  assert_eq!(small.to_string(), "-12.3400");
  assert_eq!(
    allocates!(0, 0; Grown::try_from(&too_long_bd)),
    Err(DynamicDecimalError::OutOfRange)
  );

  // `2^54427` has one bit more than `10^16384`, which its length alone tells.
  let one_over = black_box(Bd::new(
    BdInt::from_biguint(BdSign::Plus, BdUint::from(1_u32) << 54_427_u32),
    0,
  ));
  assert_eq!(
    allocates!(0, 0; GrowableDecimal::<U16384>::try_from(&one_over)),
    Err(DynamicDecimalError::OutOfRange)
  );
}

#[cfg(all(
  feature = "bigdecimal",
  feature = "triomphe",
  target_has_atomic = "ptr"
))]
#[test]
fn dynamic_bigdecimal_triomphe_allocations() {
  use ::bigdecimal::{
    BigDecimal as Bd,
    num_bigint::{BigInt as BdInt, BigUint as BdUint, Sign as BdSign},
  };
  use karat::{
    DynamicDecimal, DynamicDecimalError,
    typenum::{U76, U256},
  };

  type TriWide = DynamicDecimal<U76, Int<U256, TriompheArc<[u64; 4]>>>;

  let small_bd = black_box(Bd::new(BdInt::from(123_400_i64), 4));
  let hostile_bd = black_box(Bd::new(
    BdInt::from_biguint(BdSign::Plus, BdUint::from(1_u32) << 4096_u32),
    0,
  ));
  let val = allocates!(1, 0; TriWide::try_from(&small_bd)).unwrap();
  assert_eq!(
    allocates!(0, 0; TriWide::try_from(&hostile_bd)),
    Err(DynamicDecimalError::OutOfRange)
  );
  let frees_before = FREES.get();
  let exported = Bd::try_from(black_box(&val)).unwrap();
  assert_eq!(FREES.get().wrapping_sub(frees_before), 0);
  assert_eq!(
    exported.as_bigint_and_scale(),
    small_bd.as_bigint_and_scale()
  );
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn dynamic_decimal_float_input_allocations() {
  use karat::{
    DynamicDecimal, DynamicDecimalError, RoundingMode,
    aliases::D76,
    typenum::{U28, U76, U96, U256},
  };

  type BoxWide = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type BoxU28 = DynamicDecimal<U28, Uint<U96, Box<[u32; 3]>>>;

  // Inline never allocates.
  let _ = allocates!(0, 0; D76::exact_from_f64(black_box(0.1))).unwrap();
  assert_eq!(
    allocates!(0, 0; D76::exact_from_f64(black_box(f64::NAN))),
    Err(DynamicDecimalError::NotFinite)
  );

  // Fixed heap allocates only the returned storage on success and zero on failure.
  let _ = allocates!(1, 0; BoxWide::exact_from_f64(black_box(0.1))).unwrap();
  let _ = allocates!(1, 0; BoxWide::shortest_from_f64(black_box(1000.0))).unwrap();
  let _ =
    allocates!(1, 0; BoxWide::round_from_f64(black_box(1.005), 2, RoundingMode::HalfUp)).unwrap();
  assert_eq!(
    allocates!(0, 0; BoxWide::exact_from_f64(black_box(f64::INFINITY))),
    Err(DynamicDecimalError::NotFinite)
  );
  assert_eq!(
    allocates!(0, 0; BoxU28::exact_from_f64(black_box(0.1))),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    allocates!(0, 0; BoxU28::round_from_f64(black_box(-0.25), 0, RoundingMode::Floor)),
    Err(DynamicDecimalError::Negative)
  );

  // Float exports (exact, shortest, rounded) allocate nothing on inline or fixed heap storages.
  let heap_exact = black_box(BoxWide::exact_from_f64(0.1).unwrap());
  let heap_short = black_box(BoxWide::shortest_from_f64(0.1).unwrap());
  let heap_over = black_box(BoxWide::parse("1e500").unwrap());
  assert_eq!(
    allocates!(0, 0; heap_exact.exact_to_f64())
      .unwrap()
      .to_bits(),
    0.1_f64.to_bits()
  );
  assert_eq!(
    allocates!(0, 0; heap_exact.shortest_to_f64()),
    Err(DynamicDecimalError::Inexact)
  );
  assert_eq!(
    allocates!(0, 0; heap_short.shortest_to_f64())
      .unwrap()
      .to_bits(),
    0.1_f64.to_bits()
  );
  assert_eq!(
    allocates!(0, 0; heap_over.round_to_f64(RoundingMode::HalfEven)),
    Err(DynamicDecimalError::OutOfRange)
  );
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn dynamic_decimal_box_reuse_borrowed_return_and_error_paths() {
  use core::{fmt::Write as _, num::NonZeroU32};
  use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
  };

  use karat::{
    DecimalLimits, DynamicDecimal, DynamicDecimalError, RoundingMode,
    typenum::{U28, U76, U96},
  };

  type BoxWide = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type BoxU28 = DynamicDecimal<U28, Uint<U96, Box<[u32; 3]>>>;

  // Deterministic Box reuse via clone_from + compound assignment across repeated writes.
  let canary = black_box(BoxWide::parse("77777.77").unwrap());
  let lhs = black_box(BoxWide::parse("400001.1234").unwrap());
  let rhs = black_box(BoxWide::parse("500002.4321").unwrap());
  let mut dst = canary.clone();
  let dst_ptr = dst.as_repr().as_limbs().as_ptr();
  for _ in 0..8 {
    allocates!(0, 0; {
      dst.clone_from(&lhs);
      dst += &rhs;
    });
    assert!(core::ptr::eq(dst.as_repr().as_limbs().as_ptr(), dst_ptr));
    assert_eq!(dst.scale(), 4);
    assert!(dst.as_parts() != canary.as_parts());
  }
  assert_eq!(dst.to_string(), "900003.5555");

  // Borrowed checked methods allocate only the single returned Box (0 frees).
  let one = black_box(BoxWide::parse("1.00").unwrap());
  let two = black_box(BoxWide::parse("2").unwrap());
  let three = black_box(BoxWide::parse("3").unwrap());
  let step = black_box(BoxWide::parse("0.05").unwrap());
  let half = allocates!(1, 0; one.div_exact(&two)).unwrap();
  assert_eq!(half.scale(), 2);
  assert_eq!(half.to_string(), "0.50");
  let _ = allocates!(1, 0; one.div_round(&three, 10, RoundingMode::HalfEven)).unwrap();
  let _ =
    allocates!(1, 0; one.div_significant(&three, NonZeroU32::new(6).unwrap(), RoundingMode::HalfEven))
      .unwrap();
  let _ = allocates!(1, 0; lhs.try_add(&rhs)).unwrap();
  let _ = allocates!(1, 0; rhs.try_sub(&lhs)).unwrap();
  let _ = allocates!(1, 0; lhs.try_mul(&two)).unwrap();
  let _ = allocates!(1, 0; lhs.try_rem(&step)).unwrap();
  let _ = allocates!(1, 0; two.try_pow(12)).unwrap();
  let _ = allocates!(1, 0; lhs.rescale(2, RoundingMode::HalfEven)).unwrap();
  let _ = allocates!(1, 0; one.rescale_exact(1)).unwrap();
  let _ = allocates!(1, 0; lhs.quantize(&step, RoundingMode::HalfEven)).unwrap();
  let _ = allocates!(1, 0; one.normalize());
  let _ = allocates!(1, 0; BoxWide::try_sum([&lhs, &rhs])).unwrap();
  let _ = allocates!(1, 0; BoxWide::parse(black_box("12.3400"))).unwrap();

  // Error paths allocate nothing on Box storages.
  let max76 = black_box(BoxWide::parse(&"9".repeat(76)).unwrap());
  let zero = black_box(BoxWide::parse("0").unwrap());
  let neg = black_box(BoxWide::parse("-1.50").unwrap());
  let tiny_limits = DecimalLimits {
    max_bytes: 8,
    max_digits: 4,
    max_abs_scale: 2,
  };
  assert_eq!(
    allocates!(0, 0; max76.try_add(&one)),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    allocates!(0, 0; one.div_exact(&three)),
    Err(DynamicDecimalError::NonTerminating)
  );
  assert_eq!(
    allocates!(0, 0; one.div_exact(&zero)),
    Err(DynamicDecimalError::DivisionByZero)
  );
  assert_eq!(
    allocates!(0, 0; lhs.rescale_exact(1)),
    Err(DynamicDecimalError::Inexact)
  );
  assert_eq!(
    allocates!(0, 0; lhs.quantize(&zero, RoundingMode::HalfEven)),
    Err(DynamicDecimalError::InvalidStep)
  );
  assert_eq!(
    allocates!(0, 0; neg.to_precision::<BoxU28>()),
    Err(DynamicDecimalError::Negative)
  );
  assert_eq!(
    allocates!(0, 0; BoxWide::parse(black_box("NaN"))),
    Err(DynamicDecimalError::NotFinite)
  );
  assert_eq!(
    allocates!(0, 0; BoxWide::parse_with_limits(black_box("0.000"), tiny_limits)),
    Err(DynamicDecimalError::LimitExceeded)
  );

  // Formatting into a preallocated String, equality, ordering, and hashing allocate nothing.
  let mut fmt_buf = String::with_capacity(96);
  allocates!(0, 0; write!(&mut fmt_buf, "{lhs}").unwrap());
  assert_eq!(fmt_buf, "400001.1234");

  let a15 = black_box(BoxWide::parse("1.5").unwrap());
  let a150 = black_box(BoxWide::parse("1.50").unwrap());
  assert!(allocates!(0, 0; a15 == a150));
  assert!(allocates!(0, 0; a15.as_parts() != a150.as_parts()));
  let h1 = allocates!(0, 0; {
    let mut h = DefaultHasher::new();
    a15.hash(&mut h);
    h.finish()
  });
  let h2 = allocates!(0, 0; {
    let mut h = DefaultHasher::new();
    a150.hash(&mut h);
    h.finish()
  });
  assert_eq!(h1, h2);
}

#[cfg(all(feature = "serde", any(feature = "std", feature = "alloc")))]
#[test]
fn dynamic_decimal_serde_allocations() {
  use core::fmt;

  use karat::{DynamicDecimal, aliases::D18, typenum::U76};
  use serde_core::{Deserialize, de::value::StrDeserializer};

  #[derive(Debug)]
  struct NoAllocError;

  impl fmt::Display for NoAllocError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
      f.write_str("error")
    }
  }

  impl core::error::Error for NoAllocError {}

  impl serde_core::de::Error for NoAllocError {
    fn custom<T: fmt::Display>(_: T) -> Self {
      Self
    }
  }

  type BoxWide = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;

  let inline_val =
    allocates!(0, 0; D18::deserialize(StrDeserializer::<NoAllocError>::new(black_box("12.3400"))))
      .unwrap();
  assert_eq!(inline_val.into_parts(), (123_400, 4));
  assert!(
    allocates!(0, 0; D18::deserialize(StrDeserializer::<NoAllocError>::new(black_box("bad"))))
      .is_err()
  );

  let box_val = allocates!(
    1,
    0;
    BoxWide::deserialize(StrDeserializer::<NoAllocError>::new(black_box("12.3400")))
  )
  .unwrap();
  assert_eq!(box_val.scale(), 4);
  assert_eq!(box_val.to_string(), "12.3400");
  assert!(
    allocates!(0, 0; BoxWide::deserialize(StrDeserializer::<NoAllocError>::new(black_box("NaN"))))
      .is_err()
  );
}

#[cfg(all(feature = "postgres-types", any(feature = "std", feature = "alloc")))]
#[test]
fn dynamic_decimal_postgres_types_allocations() {
  use ::postgres_types::{FromSql, ToSql, Type, private::BytesMut};
  use karat::{
    DynamicDecimal, GrowableDecimal,
    aliases::D18,
    typenum::{U76, U4096, U8192},
  };

  type BoxWide = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;

  let wire = [
    0x00_u8, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x0c, 0x0d, 0x48,
  ];
  let inline_val = allocates!(0, 0; D18::from_sql(&Type::NUMERIC, black_box(&wire))).unwrap();
  assert_eq!(inline_val.into_parts(), (123_400, 4));

  let box_val = allocates!(1, 0; BoxWide::from_sql(&Type::NUMERIC, black_box(&wire))).unwrap();
  assert_eq!(box_val.scale(), 4);
  assert_eq!(box_val.to_string(), "12.3400");

  let mut out = BytesMut::with_capacity(64);
  allocates!(0, 0; box_val.to_sql(&Type::NUMERIC, &mut out).unwrap());
  assert_eq!(out.as_ref(), &wire);

  // Refused wire decode (NaN) and invalid write scale allocate only the driver's boxed error.
  let nan_wire = [0x00_u8, 0x00, 0x00, 0x00, 0xc0, 0x00, 0x00, 0x00];
  assert!(allocates!(1, 0; BoxWide::from_sql(&Type::NUMERIC, black_box(&nan_wire))).is_err());
  let neg_scale = black_box(BoxWide::parse("1e3").unwrap());
  let len_before = out.len();
  assert!(allocates!(1, 0; neg_scale.to_sql(&Type::NUMERIC, &mut out)).is_err());
  assert_eq!(out.len(), len_before);

  type Grown = GrowableDecimal<U4096>;
  let mut out = BytesMut::with_capacity(1024);
  let short = allocates!(1, 0; Grown::from_sql(&Type::NUMERIC, black_box(&wire))).unwrap();
  allocates!(0, 0; short.to_sql(&Type::NUMERIC, &mut out).unwrap());
  assert_eq!(out.as_ref(), &wire);

  // More than sixteen words are written by way of two buffers, and read into the one kept.
  let long = format!("{}.1234500", "9".repeat(393));
  let long = black_box(Grown::parse(&long).unwrap());
  out.clear();
  allocates!(2, 2; long.to_sql(&Type::NUMERIC, &mut out).unwrap());
  let back = allocates!(1, 0; Grown::from_sql(&Type::NUMERIC, black_box(&out[..]))).unwrap();
  assert_eq!(back.as_parts(), long.as_parts());

  // Sixteen words of ones have 309 digits, which the groups on the stack hold.
  for scale in 0..4 {
    let most = black_box(Grown::from_le_words(&[u64::MAX; 16], false, scale).unwrap());
    out.clear();
    allocates!(0, 0; most.to_sql(&Type::NUMERIC, &mut out).unwrap());
    let back = allocates!(1, 0; Grown::from_sql(&Type::NUMERIC, black_box(&out[..]))).unwrap();
    assert_eq!(back.as_parts(), most.as_parts(), "scale {scale}");
  }

  // 2048 groups of 9999 and the weight 2047: 8192 nines, the most that the budget holds.
  type Longest = GrowableDecimal<U8192>;
  let mut wire = vec![0x08_u8, 0x00, 0x07, 0xff, 0x00, 0x00, 0x00, 0x00];
  wire.extend(std::iter::repeat_n(9999_u16.to_be_bytes(), 2048).flatten());
  let most = allocates!(1, 0; Longest::from_sql(&Type::NUMERIC, black_box(&wire))).unwrap();
  assert_eq!(most.to_string(), "9".repeat(8192));

  // 128 nines have the leading bits of `10^128`, which is compared with them on the stack.
  type Most = GrowableDecimal<U128>;
  let mut wire = vec![0x00_u8, 0x20, 0x00, 0x1f, 0x00, 0x00, 0x00, 0x00];
  wire.extend(std::iter::repeat_n(9999_u16.to_be_bytes(), 32).flatten());
  let most = allocates!(1, 0; Most::from_sql(&Type::NUMERIC, black_box(&wire))).unwrap();
  assert_eq!(most.to_string(), "9".repeat(128));
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn growable_decimals_at_two_scales_compare_in_place() {
  use core::cmp::Ordering::{self, Equal, Greater, Less};

  use karat::{GrowableDecimal, typenum::U4096};

  type Grown = GrowableDecimal<U4096>;
  let parse = |text: &str| black_box(Grown::parse(text).expect("a decimal"));
  let one = |zeros| format!("1.{}", "0".repeat(zeros));
  let (short, long) = (one(39), one(4000));

  let told: [(&str, &str, Ordering); 8] = [
    ("1.5", "1.50", Equal),
    ("1.5", "1.49", Greater),
    ("0.99", "1.5", Less),
    ("-1.5", "-1.50", Equal),
    ("1", "-1.0", Greater),
    ("0", "0.00", Equal),
    ("2", &short, Greater),
    ("9", &long, Greater),
  ];
  for (a, b, order) in told {
    let (a, b) = (parse(a), parse(b));
    assert_eq!(allocates!(0, 0; a.cmp(&b)), order, "{a} and {b}");
    assert_eq!(allocates!(0, 0; b.cmp(&a)), order.reverse(), "{b} and {a}");
  }

  // Two that nearly agree are compared at one scale: on the stack up to thirty-six words, and in
  // one block above that.
  for (text, blocks) in [
    (short, 0),
    (one(308), 0),
    (one(693), 0),
    (one(694), 1),
    (long, 1),
  ] {
    let (one, long) = (parse("1"), parse(&text));
    assert_eq!(allocates!(blocks, blocks; one.cmp(&long)), Equal);
    assert_eq!(allocates!(blocks, blocks; long.cmp(&one)), Equal);
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn growable_sums_are_built_in_one_block() {
  use karat::{
    DynamicDecimalError, GrowableDecimal,
    typenum::{U2, U308, U4096, U8192, U16384},
  };

  const OUT_OF_RANGE: DynamicDecimalError = DynamicDecimalError::OutOfRange;

  // Up to sixteen words a sum is computed on the stack, and its value alone takes a block.
  type Grown = GrowableDecimal<U4096>;
  let parse = |text: &str| black_box(Grown::parse(text).expect("a decimal"));
  let (a, b) = (parse("1.5"), parse("0.25"));
  assert_eq!(allocates!(1, 0; a.try_add(&b)).unwrap().to_string(), "1.75");
  let (a, b) = (parse("1.50"), parse("1.5"));
  assert_eq!(allocates!(0, 0; a.try_sub(&b)).unwrap().to_string(), "0.00");
  assert_eq!(allocates!(0, 0; &a - &b).to_string(), "0.00");
  let (mut a, b) = (parse("1.5"), parse("0.000"));
  allocates!(0, 0; a += &b);
  assert_eq!(a.to_string(), "1.500");
  let (mut a, b) = (parse(&"9".repeat(300)), parse("0.01"));
  allocates!(0, 0; a += &b);
  assert_eq!(a.to_string(), format!("{}.01", "9".repeat(300)));

  // The sum of two values of sixteen words has one word more.
  let most = black_box(Grown::from_le_words(&[u64::MAX; 16], false, 0).expect("a decimal"));
  let one = parse("1");
  let mut less = most.clone();
  allocates!(0, 0; less -= &one);
  assert!(less < most);
  assert_eq!(allocates!(1, 0; &most + &most).magnitude_len(), 17);

  // So are the digits of a value counted, and compared with the budget.
  for digits in [77, 300] {
    let nines = parse(&"9".repeat(digits));
    assert_eq!(
      allocates!(0, 0; nines.coefficient_digits()) as usize,
      digits
    );
  }
  macro_rules! most_digits {
    ($digits:ty) => {{
      type Most = GrowableDecimal<$digits>;
      let text = "9".repeat(Most::DIGITS as usize);
      let mut words = [0; 16];
      let used = parse(&text).copy_magnitude_to(&mut words).expect("at most sixteen words");
      let value = allocates!(1, 0; Most::from_le_words(&words[..used], false, 0));
      assert_eq!(value.expect("a decimal").to_string(), text);
    }};
  }
  most_digits!(U128);
  most_digits!(U308);

  // A longer sum is computed in the block that it keeps, whichever operand is the larger one.
  type Long = GrowableDecimal<U16384>;
  let parse = |text: &str| black_box(Long::parse(text).expect("a decimal"));
  let (nines, tenth) = (parse(&"9".repeat(8192)), parse("0.1"));
  let sum = allocates!(1, 0; nines.try_add(&tenth)).unwrap();
  assert_eq!(sum.to_string(), format!("{}.1", "9".repeat(8192)));
  let rest = allocates!(1, 0; nines.try_sub(&tenth)).unwrap();
  assert_eq!(rest.to_string(), format!("{}8.9", "9".repeat(8191)));
  let rest = allocates!(1, 0; tenth.try_sub(&nines)).unwrap();
  assert_eq!(rest.to_string(), format!("-{}8.9", "9".repeat(8191)));
  let mut assigned = nines.clone();
  allocates!(1, 1; assigned += &tenth);
  assert_eq!(assigned.as_parts(), sum.as_parts());

  // At one scale a difference and a sum with zero are values, and need no check.
  type Longest = GrowableDecimal<U8192>;
  let parse = |text: &str| black_box(Longest::parse(text).expect("a decimal"));
  let (nines, zero) = (parse(&"9".repeat(8192)), parse("0"));
  let (one, tenth) = (parse("1"), parse("0.1"));
  assert_eq!(allocates!(1, 0; zero.try_add(&nines)).unwrap(), nines);
  let less = allocates!(1, 0; nines.try_sub(&one)).unwrap();
  assert_eq!(less.to_string(), format!("{}8", "9".repeat(8191)));
  assert!(allocates!(0, 0; nines.try_sub(&nines)).unwrap().is_zero());
  assert_eq!(allocates!(1, 0; nines.rescale_exact(0)).unwrap(), nines);
  // A sum of the length of `10^8192` is compared with that power. What its length refuses takes no
  // block.
  assert_eq!(allocates!(2, 2; nines.try_add(&one)), Err(OUT_OF_RANGE));
  assert_eq!(allocates!(0, 0; nines.try_add(&tenth)), Err(OUT_OF_RANGE));
  assert_eq!(allocates!(0, 0; nines.rescale_exact(1)), Err(OUT_OF_RANGE));

  type Two = GrowableDecimal<U2>;
  let parse = |text: &str| black_box(Two::parse(text).expect("a decimal"));
  let most = parse("99");
  for text in ["1", "0.1"] {
    let small = parse(text);
    assert_eq!(allocates!(0, 0; most.try_add(&small)), Err(OUT_OF_RANGE));
  }
}

/// A sum that is too long by the digits of one operand is refused before it is computed.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn growable_sums_that_cannot_fit_are_not_computed() {
  use karat::{
    DynamicDecimalError, GrowableDecimal,
    typenum::{U16384, U1048576},
  };

  const OUT_OF_RANGE: DynamicDecimalError = DynamicDecimalError::OutOfRange;

  type Most = GrowableDecimal<U1048576>;
  let parse = |text: &str| black_box(Most::parse(text).expect("a decimal"));
  let (one, zero) = (parse("1"), parse("0"));
  let long = format!("1{}e1048226", "2".repeat(350));
  for text in ["1e1048576", "10e1048575", long.as_str()] {
    let (value, negative) = (parse(text), parse(&format!("-{text}")));
    for refused in [
      allocates!(0, 0; value.try_add(&one)),
      allocates!(0, 0; one.try_add(&value)),
      allocates!(0, 0; negative.try_sub(&one)),
      allocates!(0, 0; value.try_sub(&zero)),
    ] {
      assert_eq!(refused, Err(OUT_OF_RANGE), "{text}");
    }
  }
  // These are too long also less one.
  for text in ["11e1048575", long.as_str()] {
    let value = parse(text);
    for refused in [
      allocates!(0, 0; value.try_sub(&one)),
      allocates!(0, 0; one.try_sub(&value)),
    ] {
      assert_eq!(refused, Err(OUT_OF_RANGE), "{text}");
    }
  }

  // One digit less fits, and is not checked again. Nor is the power itself less one.
  type Long = GrowableDecimal<U16384>;
  let parse = |text: &str| black_box(Long::parse(text).expect("a decimal"));
  let (nine, ten, one) = (parse("9e16383"), parse("10e16383"), parse("1"));
  let sum = allocates!(1, 0; nine.try_add(&one)).unwrap();
  assert_eq!(sum.to_string(), format!("9{}1", "0".repeat(16382)));
  let rest = allocates!(1, 0; ten.try_sub(&one)).unwrap();
  assert_eq!(rest.to_string(), "9".repeat(16384));

  // A long operand can carry: that sum is computed and then compared with the power. What is added
  // to the power itself makes no difference.
  let carry = parse(&format!("1{}", "0".repeat(16383)));
  assert_eq!(allocates!(2, 2; nine.try_add(&carry)), Err(OUT_OF_RANGE));
  let nines = parse(&"9".repeat(16384));
  assert_eq!(allocates!(0, 0; ten.try_add(&nines)), Err(OUT_OF_RANGE));
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn growable_decimal_storage_allocations_and_reuse() {
  use karat::{
    DynamicDecimal, DynamicDecimalError, Growable,
    typenum::{U20, U4096, U1048576},
  };

  type G20 = DynamicDecimal<U20, Growable>;
  type G4096 = DynamicDecimal<U4096, Growable>;
  type GMax = DynamicDecimal<U1048576, Growable>;

  // Zero allocates nothing, even at the maximum 1,048,576-digit budget.
  let z = allocates!(0, 0; GMax::zero());
  let z_neg = allocates!(0, 0; GMax::from_le_words(&[0, 0, 0], true, -5)).unwrap();
  assert!(z.is_zero() && z_neg.is_zero());

  // Nonzero value allocates exactly one guarded block.
  let mut val = allocates!(1, 0; GMax::from_le_words(&[42], false, 2)).unwrap();
  let small_clone = allocates!(1, 0; val.clone());
  let zero_clone = allocates!(0, 0; z.clone());
  assert_eq!(small_clone.magnitude_len(), 1);
  assert!(zero_clone.is_zero());

  // Huge out-of-range slice is rejected before any allocation.
  let huge = [u64::MAX; 64];
  assert_eq!(
    allocates!(0, 0; G20::from_le_words(&huge, false, 0)).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Growing via clone_from replaces the block (1 alloc, 1 free); shrinking and zeroing retain
  // reserve (0 allocs, 0 frees); re-growing within reserve reuses it (0 allocs, 0 frees).
  let four = black_box(GMax::from_le_words(&[1, 2, 3, 4], true, 7).unwrap());
  let two = black_box(GMax::from_le_words(&[5, 6], false, 3).unwrap());
  allocates!(1, 1; val.clone_from(&four));
  allocates!(0, 0; val.clone_from(&two));
  allocates!(0, 0; val.clone_from(&z));
  assert!(val.is_zero());
  allocates!(0, 0; val.clone_from(&four));
  assert_eq!(val.magnitude_len(), 4);

  // from_parts reuses the supplied Growable allocation on success.
  let (coeff, scale) = val.into_parts();
  let moved = allocates!(0, 0; G4096::from_parts(coeff, scale)).unwrap();
  assert_eq!(moved.magnitude_len(), 4);

  // Unchecked huge exponent on |c| >= 2, huge division shift, and parse rejections allocate
  // nothing.
  let two_val = black_box(G4096::parse("2").unwrap());
  assert_eq!(
    allocates!(0, 0; two_val.try_pow(u32::MAX)),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    allocates!(0, 0; two_val.div_round(&two_val, 5000, karat::RoundingMode::HalfEven)),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    allocates!(0, 0; G4096::parse(black_box("NaN"))),
    Err(DynamicDecimalError::NotFinite)
  );
  let over_len = "9".repeat(4097);
  assert_eq!(
    allocates!(0, 0; G4096::parse(black_box(&over_len))),
    Err(DynamicDecimalError::OutOfRange)
  );

  // Owned operators and compound assignments reuse sufficient Growable reserve with zero heap
  // allocations across repeated writes, shrinks, and cross-scale adds.
  let lhs = black_box(G4096::parse("400001.1234").unwrap());
  let rhs = black_box(G4096::parse("500002.43").unwrap());
  let factor = black_box(G4096::parse("3").unwrap());
  let mut dst = black_box(G4096::from_le_words(&[1, 2, 3, 4], false, 4).unwrap());
  for _ in 0..8 {
    allocates!(0, 0; {
      dst.clone_from(&lhs);
      dst += &rhs;
      dst -= &rhs;
      dst *= &factor;
    });
  }
  assert_eq!(dst.to_string(), "1200003.3702");
  let owned_neg = allocates!(0, 0; -dst);
  assert_eq!(owned_neg.to_string(), "-1200003.3702");
  let owned_sum = allocates!(0, 0; owned_neg + &lhs);
  assert_eq!(owned_sum.to_string(), "-800002.2468");
  let owned_sub = allocates!(0, 0; &lhs - owned_sum);
  assert_eq!(owned_sub.to_string(), "1200003.3702");

  // Checked sum of 1,000 growable decimals keeps a single accumulator with at most 4 allocations.
  let items: Vec<G4096> = (1..=1000)
    .map(|i| G4096::parse(&format!("{i}.25")).unwrap())
    .collect();
  let (sum, [allocs, _frees]) = counted(|| G4096::try_sum(items.iter()).unwrap());
  assert_eq!(sum.to_string(), "500750.00");
  assert!(allocs <= 4, "try_sum allocated {allocs} blocks (max 4)");
  let (checked, [allocs_checked, _]) = counted(|| G4096::checked_sum(items.iter()).unwrap());
  assert_eq!(checked.to_string(), "500750.00");
  assert!(
    allocs_checked <= 4,
    "checked_sum allocated {allocs_checked} blocks (max 4)"
  );
}

/// A growable zero that an operation computes keeps no block: what the operation took, it freed.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn computed_growable_zeros_keep_no_block() {
  use karat::{GrowableDecimal, RoundingMode};

  fn check(operation: impl FnOnce() -> GrowableDecimal) {
    let (zero, [allocations, frees]) = counted(operation);
    assert!(zero.is_zero());
    assert_ne!(allocations, 0);
    assert_eq!(allocations, frees);
  }
  let parse = |text: &str| black_box(<GrowableDecimal>::parse(text).expect("a decimal"));

  // Less than half a unit, in one word and in six.
  for text in ["0.4".to_string(), format!("0.{}", "4".repeat(100))] {
    let value = parse(&text);
    check(|| {
      value
        .rescale(0, RoundingMode::HalfEven)
        .expect("zero at scale 0")
    });
  }
}

/// A quotient holds one block of working space beside its value, and none where its operands have
/// at most 308 digits at one scale.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn growable_quotients_hold_one_block_of_working_space() {
  use core::num::NonZeroU32;

  use karat::{
    DynamicDecimalError, GrowableDecimal,
    RoundingMode::{self, Ceiling, Down, Floor, HalfDown, HalfEven, HalfUp, Up, Up05},
    traits::VariableScale,
    typenum::{U20, U8192, U16384},
  };

  const MODES: [RoundingMode; 8] = [Up, Down, Ceiling, Floor, HalfUp, HalfDown, HalfEven, Up05];
  const INEXACT: DynamicDecimalError = DynamicDecimalError::Inexact;
  const NON_TERMINATING: DynamicDecimalError = DynamicDecimalError::NonTerminating;
  const OUT_OF_RANGE: DynamicDecimalError = DynamicDecimalError::OutOfRange;

  type Grown = GrowableDecimal<U8192>;
  let parse = |text: &str| black_box(Grown::parse(text).expect("a decimal"));
  let sevens = |digits| parse(&"7".repeat(digits));
  let (one, three) = (parse("1"), parse("3"));
  let five_digits = NonZeroU32::new(5).expect("not zero");

  // The digits of a divisor and of a quotient, and the blocks of their working space. The dividend
  // of 300 digits has 308 at the eighth place.
  for (divisor, quotient, space) in [(1, 7, 0), (150, 150, 0), (400, 600, 1), (2500, 3500, 1)] {
    let (divisor, quotient) = (sevens(divisor), sevens(quotient));
    let exact = black_box(&divisor * &quotient);
    let more = black_box(&exact + &one);

    for mode in MODES {
      for dividend in [&exact, &more] {
        let rounded = blocks!(1 + space, space, 1 + space; dividend.div_round(&divisor, 8, mode));
        assert!(rounded.is_ok());
        let multiple = blocks!(1 + space, space, 1 + space; dividend.quantize(&divisor, mode));
        assert!(multiple.is_ok());
      }
    }
    let at = blocks!(1 + space, space, 1 + space; exact.div_exact_at(&divisor, 0));
    assert_eq!(at.as_ref(), Ok(&quotient));
    let at = blocks!(space, space, space; more.div_exact_at(&divisor, 0));
    assert_eq!(at, Err(INEXACT));
    let ratio = blocks!(1 + space, space, 1 + space; exact.div_exact(&divisor));
    assert_eq!(ratio.as_ref(), Ok(&quotient));
    let ratio = blocks!(space, space, space; more.div_exact(&divisor));
    assert_eq!(ratio, Err(NON_TERMINATING));
    // The order of the quotient takes the space first, to compare the operands at one length.
    let digits = blocks!(
      1 + 2 * space, 2 * space, 1 + space; more.div_significant(&divisor, five_digits, HalfEven)
    );
    assert!(digits.is_ok());

    // A third is rounded to zero.
    let triple = black_box(&exact * &three);
    let zero = blocks!(space, space, space; exact.div_round(&triple, 0, HalfEven));
    assert!(zero.expect("zero").is_zero());
    let zero = blocks!(space, space, space; exact.quantize(&triple, HalfEven));
    assert!(zero.expect("zero").is_zero());
  }

  /// Quotients that are refused, or below a tenth of a unit, and the blocks of their working space.
  fn check_refusals<T: VariableScale>(space: usize) {
    let parse = |text: &str| black_box(T::parse(text).expect("a decimal"));
    let digits = T::DIGITS as usize;
    let power = format!("1{}", "0".repeat(digits - 1));

    // The bits of the operands tell first, so that the digits of a power of ten are not counted,
    // which would build it. Then the digits tell, since nine has as many bits as ten. Then the bits
    // of the quotient do, and then its leading ones: `1.01 * 10^DIGITS` has as many bits as
    // `10^DIGITS`.
    for (dividend, divisor, places, taken) in [
      (power.as_str(), "1", digits, 0),
      ("9", "1", digits + 1, 0),
      ("1", "9", digits + 1, 0),
      ("9", "1", digits, space),
      ("101", "1", digits - 2, space),
    ] {
      let (dividend, step) = (parse(dividend), parse(&format!("{divisor}e-{places}")));
      let (divisor, scale) = (parse(divisor), step.scale());
      for refused in [
        blocks!(taken, taken, taken; dividend.div_round(&divisor, scale, HalfEven)),
        blocks!(taken, taken, taken; dividend.div_exact_at(&divisor, scale)),
        blocks!(taken, taken, taken; dividend.quantize(&step, HalfEven)),
      ] {
        assert_eq!(
          refused,
          Err(OUT_OF_RANGE),
          "{dividend} by {divisor} at {places}"
        );
      }
    }
    // `0.89 * 10^DIGITS` has as many bits as `10^DIGITS` too, and is not exact.
    let (dividend, divisor, scale) = (parse("98"), parse("11"), T::DIGITS as i32 - 1);
    let inexact = blocks!(space, space, space; dividend.div_exact_at(&divisor, scale));
    assert_eq!(inexact, Err(INEXACT));
    // A product with more bits than `10^DIGITS` is not computed, and one with as many is.
    for (dividend, places, taken) in [("3", digits, space), ("101", digits - 2, 1 + space)] {
      let (dividend, step) = (parse(dividend), parse(&format!("7e-{places}")));
      let refused = blocks!(taken, taken, taken; dividend.quantize(&step, HalfEven));
      assert_eq!(refused, Err(OUT_OF_RANGE));
    }

    // Below a tenth of a unit the bits tell too, then the digits: eight has as many bits as ten.
    for (dividend, divisor, places) in [("1", &power, 1), ("8", &"7".repeat(digits), digits - 3)] {
      let (dividend, step) = (parse(dividend), parse(&format!("{divisor}e-{places}")));
      let (divisor, scale) = (parse(divisor), step.scale());
      let inexact = blocks!(0, 0, 0; dividend.div_exact_at(&divisor, scale));
      assert_eq!(inexact, Err(INEXACT));
      for zero in [
        blocks!(0, 0, 0; dividend.div_round(&divisor, scale, HalfEven)),
        blocks!(0, 0, 0; dividend.quantize(&step, HalfEven)),
      ] {
        assert!(zero.expect("zero").is_zero());
      }
    }

    // Of a terminating quotient the bits of its digits tell, and then the leading ones.
    let (nines, binary) = (parse(&"9".repeat(digits)), parse("1024"));
    let refused = blocks!(space, space, space; nines.div_exact(&binary));
    assert_eq!(refused, Err(OUT_OF_RANGE));
    let (above, five) = (
      parse(&format!("505{}1", "0".repeat(digits - 4))),
      parse("5"),
    );
    let refused = blocks!(1 + space, 1 + space, 1 + space; above.div_exact(&five));
    assert_eq!(refused, Err(OUT_OF_RANGE));

    let digits = NonZeroU32::new(T::DIGITS + 1).expect("not zero");
    let refused = blocks!(0, 0, 0; above.div_significant(&five, digits, HalfEven));
    assert_eq!(refused, Err(OUT_OF_RANGE));
  }
  check_refusals::<GrowableDecimal<U20>>(0);
  check_refusals::<Grown>(1);

  // A copy of a value takes its block alone.
  blocks!(1, 0, 1; Grown::one());
  for digits in [1, 1000, 6000] {
    let value = sevens(digits);
    let mut words = vec![0; value.magnitude_len()];
    value
      .copy_magnitude_to(&mut words)
      .expect("room for its words");
    blocks!(1, 0, 1; value.clone());
    let negative = blocks!(1, 0, 1; value.try_neg()).expect("a decimal");
    assert_eq!(blocks!(1, 0, 1; negative.abs()), value);
    let read = blocks!(1, 0, 1; Grown::from_le_words(&words, false, 0));
    assert_eq!(read.as_ref(), Ok(&value));
    assert_eq!(
      blocks!(0, 0, 0; value.coefficient_digits()) as usize,
      digits
    );
    let (coefficient, scale) = value.into_parts();
    assert!(blocks!(0, 0, 0; Grown::from_parts(coefficient, scale)).is_ok());
  }

  // Two values that nearly agree are compared at one scale.
  for (zeros, space) in [(1, 0), (306, 0), (1000, 1), (6000, 1)] {
    let near = parse(&format!("1.{}1", "0".repeat(zeros)));
    assert!(blocks!(space, space, space; one.cmp(&near)).is_lt());
  }

  // `9 * 10^16383 + 1` has as many bits as `10^16384`, but its leading bits are below those of the
  // power. Only where they agree is the power itself built, to be compared with.
  type Long = GrowableDecimal<U16384>;
  let parse = |text: &str| black_box(Long::parse(text).expect("a decimal"));
  let six = parse(&format!("6{}", "0".repeat(16_383)));
  let three = parse(&format!("3{}1", "0".repeat(16_382)));
  assert!(blocks!(1, 0, 1; six.try_add(&three)).is_ok());
  let power = parse(&format!("1{}", "0".repeat(5000)));
  assert_eq!(blocks!(1, 1, 1; power.coefficient_digits()), 5001);
}

/// A remainder holds one block of working space beside its value, and none where its operands are
/// short.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn growable_remainders_hold_one_block_of_working_space() {
  use karat::{GrowableDecimal, typenum::U8192};

  type Grown = GrowableDecimal<U8192>;
  let parse = |text: &str| black_box(Grown::parse(text).expect("a decimal"));
  let five = parse("5");

  // The digits of a divisor, and the blocks of its working space.
  for (digits, space) in [(20, 0), (700, 1)] {
    let sevens = format!("{}9", "7".repeat(digits - 1));
    let nines = "9".repeat(2 * digits);

    // At one scale, with a finer dividend, with coarser ones, and as far apart as scales can be.
    for (exponent, divisor_exponent) in [
      (0, 0),
      (-3, 0),
      (3, 0),
      (1000, 0),
      (2_147_483_648_i64, -2_147_483_647_i64),
    ] {
      let mut dividend = parse(&format!("{nines}e{exponent}"));
      let divisor = parse(&format!("{sevens}e{divisor_exponent}"));
      let rem = blocks!(1 + space, space, 1 + space; dividend.try_rem(&divisor));
      assert!(!blocks!(space, space, space; dividend.is_multiple_of(&divisor)));
      // The dividend has room for the remainder: the block in which that is computed is freed.
      blocks!(2 * space, 2 * space, 2 * space; dividend %= &divisor);
      assert_eq!(rem, Ok(dividend));
    }

    let (divisor, multiple) = (parse(&sevens), parse(&format!("{sevens}00000")));
    let zero = blocks!(space, space, space; multiple.try_rem(&divisor));
    assert!(zero.expect("zero").is_zero());
    assert!(blocks!(space, space, space; multiple.is_multiple_of(&divisor)));

    // By a longer divisor nothing is divided.
    let rem = blocks!(1, 0, 1; five.try_rem(&divisor));
    assert_eq!(rem.as_ref(), Ok(&five));
    assert!(!blocks!(0, 0, 0; five.is_multiple_of(&divisor)));
  }

  // The space is free before a short remainder takes its block.
  let (nines, divisor) = (parse(&"9".repeat(3000)), parse("7919"));
  assert!(blocks!(2, 1, 1; nines.try_rem(&divisor)).is_ok());
  assert!(!blocks!(1, 1, 1; nines.is_multiple_of(&divisor)));
}

/// A product is computed in the block that it keeps. One that is cut, and a power, hold one block
/// of working space beside their value, and none where they are short.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn growable_products_hold_one_block_of_working_space() {
  use core::ops::MulAssign;

  use karat::{
    DynamicDecimalError, GrowableDecimal,
    RoundingMode::{self, Ceiling, Down, Floor, HalfDown, HalfEven, HalfUp, Up, Up05},
    traits::VariableScale,
    typenum::{U38, U4096, U8192},
  };

  const MODES: [RoundingMode; 8] = [Up, Down, Ceiling, Floor, HalfUp, HalfDown, HalfEven, Up05];
  const OUT_OF_RANGE: DynamicDecimalError = DynamicDecimalError::OutOfRange;

  /// Products of two numbers of `len` digits, and products that are refused, with the blocks of
  /// their working space.
  fn check_products<T>(len: usize, space: usize)
  where
    T: VariableScale + for<'a> MulAssign<&'a T>,
  {
    let parse = |text: &str| black_box(T::parse(text).expect("a decimal"));
    let with_zeros = |digits: &str, zeros| parse(&format!("{digits}{}", "0".repeat(zeros)));
    let (sevens, eights) = (parse(&"7".repeat(len)), parse(&"8".repeat(len)));

    let product = blocks!(1, 0, 1; sevens.try_mul(&eights)).expect("a product");
    assert!(blocks!(1, 0, 1; sevens.mul_round(&eights, 3, HalfEven)).is_ok());
    for mode in MODES {
      let cut = blocks!(1 + space, space, 1 + space; sevens.mul_round(&eights, -5, mode));
      assert!(cut.is_ok());
    }
    // A value with room for the product: the block in which that is computed is freed.
    let mut assigned = black_box(product.clone());
    assigned.clone_from(&sevens);
    blocks!(space, space, space; assigned *= &eights);
    assert_eq!(assigned, product);

    // The bits of the factors tell that a product is rounded to zero, or their digits do, or only
    // the product does.
    let places = 2 * len as i32 + 2;
    let (nineties, three) = (with_zeros("95", len - 1), with_zeros("3", len));
    for zero in [
      blocks!(0, 0, 0; sevens.mul_round(&eights, -places, HalfEven)),
      blocks!(0, 0, 0; nineties.mul_round(&nineties, -places - 1, HalfEven)),
      blocks!(space, space, space; three.mul_round(&three, -places, HalfEven)),
    ] {
      assert!(zero.expect("zero").is_zero());
    }

    // The bits of the factors tell that a product is too long, or only their digits do:
    // `1.21 * 10^DIGITS` has as many bits as the power.
    let (digits, half) = (T::DIGITS as usize, T::DIGITS as usize / 2);
    let (nines, thousand) = (parse(&"9".repeat(digits)), parse("1000"));
    let eleven = with_zeros("11", half - 1);
    for refused in [
      blocks!(0, 0, 0; nines.try_mul(&thousand)),
      blocks!(0, 0, 0; eleven.try_mul(&eleven)),
      blocks!(0, 0, 0; eleven.mul_round(&eleven, 0, Down)),
    ] {
      assert_eq!(refused, Err(OUT_OF_RANGE));
    }
    // Only the product tells: `1.2 * 10^DIGITS` has one digit less than its factors together.
    let (four, forty) = (with_zeros("4", half - 1), with_zeros("4", half));
    let three = with_zeros("3", half);
    for refused in [
      blocks!(space, space, space; four.try_mul(&three)),
      blocks!(1, 1, 1; four.mul_round(&three, 0, Down)),
      blocks!(space, space, space; forty.mul_round(&three, -1, Down)),
    ] {
      assert_eq!(refused, Err(OUT_OF_RANGE));
    }

    // The digits of a long power of ten are not counted where their bounds tell enough, because
    // the count builds the power.
    let (power, nine) = (with_zeros("1", digits - 19), with_zeros("9", 18));
    assert!(blocks!(1, 0, 1; power.try_mul(&nine)).is_ok());
    let refused = blocks!(0, 0, 0; power.mul_round(&nines, 0, Down));
    assert_eq!(refused, Err(OUT_OF_RANGE));
    let zero = blocks!(0, 0, 0; power.mul_round(&nine, -2 * T::DIGITS as i32, HalfEven));
    assert!(zero.expect("zero").is_zero());
  }
  check_products::<GrowableDecimal<U38>>(15, 0);
  check_products::<GrowableDecimal<U8192>>(2500, 1);

  type Grown = GrowableDecimal<U4096>;
  let parse = |text: &str| black_box(Grown::parse(text).expect("a decimal"));
  let (growth, two, three) = (parse("1.05"), parse("2"), parse("3"));
  let (ten, power) = (parse("10"), parse(&format!("1{}", "0".repeat(1000))));
  assert!(blocks!(1, 0, 1; growth.try_pow(20)).is_ok());
  assert!(blocks!(1, 0, 1; two.try_pow(1000)).is_ok());
  assert!(blocks!(2, 1, 2; three.try_pow(8000)).is_ok());
  assert!(blocks!(2, 1, 2; power.try_pow(4)).is_ok());
  // The base tells that a power is too long, or the factors of a product on the way do, or only
  // the power itself does, which is `1.06 * 10^4096` here.
  let above = parse(&format!("22{}", "0".repeat(1364)));
  for (base, exponent, taken) in [
    (&two, u32::MAX, 0),
    (&power, 5, 0),
    (&ten, 4096, 0),
    (&three, 10_000, 1),
    (&above, 3, 1),
  ] {
    let refused = blocks!(taken, taken, taken; base.try_pow(exponent));
    assert_eq!(refused, Err(OUT_OF_RANGE), "{base}^{exponent}");
  }
}

/// A difference that is much shorter than its operands gives back the block in which it was
/// computed.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn short_growable_differences_keep_no_long_block() {
  use karat::{GrowableDecimal, typenum::U8192};

  let parse = |text: &str| black_box(GrowableDecimal::<U8192>::parse(text).expect("a decimal"));
  let (sevens, more) = (
    parse(&"7".repeat(6000)),
    parse(&format!("{}8", "7".repeat(5999))),
  );
  let one = blocks!(2, 1, 2; more.try_sub(&sevens)).expect("a difference");
  assert_eq!(one.magnitude_len(), 1);
}

/// A number is rounded in the block that its value keeps. Beside that, one block of working space
/// holds the long power of ten with which nines are compared.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn growable_decimals_are_rounded_in_one_block() {
  use core::num::NonZeroU32;

  use karat::{
    Decimal, DynamicDecimalError, GrowableDecimal,
    RoundingMode::{self, Ceiling, Down, Floor, HalfDown, HalfEven, HalfUp, Up, Up05},
    Scaled,
    typenum::{U4, U8192},
  };

  const MODES: [RoundingMode; 8] = [Up, Down, Ceiling, Floor, HalfUp, HalfDown, HalfEven, Up05];
  const INEXACT: DynamicDecimalError = DynamicDecimalError::Inexact;
  const OUT_OF_RANGE: DynamicDecimalError = DynamicDecimalError::OutOfRange;

  type Grown = GrowableDecimal<U8192>;
  let parse = |text: &str| black_box(Grown::parse(text).expect("a decimal"));
  let nonzero = |digits| NonZeroU32::new(digits).expect("not zero");

  // The digits of a number, and the blocks that are freed where one digit stays: a value that is
  // much shorter than a long number gets a block of its own.
  for (digits, freed) in [(2_i32, 0), (300, 0), (1000, 1), (6000, 1)] {
    let sevens = "7".repeat(digits as usize);
    let (whole, half) = (parse(&sevens), parse(&format!("{sevens}e-{}", digits / 2)));
    for mode in MODES {
      let kept = nonzero(digits as u32 / 2);
      for value in [
        blocks!(1, 0, 1; half.round_integer(mode)),
        blocks!(1, 0, 1; half.round_dp(1, mode)),
        blocks!(1, 0, 1; half.round_significant(kept, mode)),
        blocks!(1 + freed, freed, 1 + freed; whole.rescale(1 - digits, mode)),
      ] {
        assert!(value.is_ok());
      }
    }

    // Zeros, as many as the budget holds, and one more.
    let zeros = Grown::DIGITS as i32 - digits;
    assert!(blocks!(1, 0, 1; whole.rescale(zeros, HalfEven)).is_ok());
    assert!(blocks!(1, 0, 1; whole.rescale_exact(zeros)).is_ok());
    for refused in [
      blocks!(0, 0, 0; whole.rescale(zeros + 1, HalfEven)),
      blocks!(0, 0, 0; whole.rescale_exact(zeros + 1)),
    ] {
      assert_eq!(refused, Err(OUT_OF_RANGE));
    }

    // All of the digits go, or one that is not zero and so refuses an exact shift.
    let zero = blocks!(1, 1, 1; whole.rescale(-digits, Down));
    assert!(zero.expect("zero").is_zero());
    let one = blocks!(1 + freed, freed, 1 + freed; whole.rescale(-digits, Up));
    assert!(one.is_ok());
    assert_eq!(blocks!(1, 1, 1; whole.rescale_exact(-1)), Err(INEXACT));

    // The digits tell that the number is below a tenth of a unit, and that its first digit alone
    // would need a scale below the least one.
    let zero = blocks!(0, 0, 0; whole.rescale(-digits - 1, Down));
    assert!(zero.expect("zero").is_zero());
    assert!(blocks!(1, 0, 1; whole.rescale(-digits - 1, Up)).is_ok());
    let inexact = blocks!(0, 0, 0; whole.rescale_exact(-digits - 1));
    assert_eq!(inexact, Err(INEXACT));
    let coarsest = parse(&format!("{sevens}e2147483648"));
    let refused = blocks!(0, 0, 0; coarsest.round_significant(nonzero(1), HalfEven));
    assert_eq!(refused, Err(DynamicDecimalError::ScaleOutOfRange));
  }

  // Nines are counted by a comparison with the power of ten above them, and a carry is found by one
  // with the power that it gives. Up to `10^693` the power stands on the stack.
  let one = parse("1");
  for (digits, kept, count, carry) in [(300, 299, 0, 0), (2000, 693, 1, 0), (2000, 694, 1, 1)] {
    let (nines, kept) = (parse(&"9".repeat(digits)), nonzero(kept));
    let space = count + carry;
    let power = blocks!(1 + space, space, 1 + carry; nines.round_significant(kept, HalfEven));
    assert_eq!(power.expect("a power of ten").significant_digits(), 1);
    assert!(blocks!(1 + count, count, 1; nines.round_significant(kept, Down)).is_ok());
    // A division compares its operands at one length first, and then it divides.
    let space = 3 * count + carry;
    let power = blocks!(
      1 + space, space, 1 + count; nines.div_significant(&one, kept, HalfEven)
    );
    assert_eq!(power.expect("a power of ten").significant_digits(), 1);
  }

  // A fixed decimal, `12.3400`, at another scale.
  let fixed = Decimal::<U4, U4, i64>::parse("12.34").expect("a decimal");
  let at = |scale| black_box(Scaled::new(fixed, scale));
  assert!(blocks!(1, 0, 1; Grown::from_scaled(&at(2))).is_ok());
  assert!(blocks!(1, 0, 1; Grown::from_scaled(&at(5000))).is_ok());
  assert_eq!(
    blocks!(0, 0, 0; Grown::from_scaled(&at(9000))),
    Err(OUT_OF_RANGE)
  );
  assert_eq!(blocks!(1, 1, 1; Grown::from_scaled(&at(1))), Err(INEXACT));
}

/// The digits of a number are written in working space, and its last zeros are taken off there: in
/// one block at a time for a long number, and in none for a short one. A number that does not end
/// in a zero is not copied.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn growable_zeros_and_text_hold_one_block_of_working_space() {
  use core::fmt::Write as _;
  use std::hash::{DefaultHasher, Hash, Hasher};

  use karat::{GrowableDecimal, RoundingMode::HalfEven, typenum::U8192};

  type Grown = GrowableDecimal<U8192>;
  let parse = |text: &str| black_box(Grown::parse(text).expect("a decimal"));

  for (digits, space) in [(300, 0), (1000, 1), (6000, 1)] {
    for (zeros, stripped) in [(0, 0), (20, space)] {
      let text = format!("{}{}", "7".repeat(digits - zeros), "0".repeat(zeros));
      let source = black_box(format!("{text}e-20"));
      let value = blocks!(1, 0, 1; Grown::parse(&source)).expect("a decimal");

      blocks!(stripped, stripped, stripped; {
        let mut hasher = DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
      });
      let significant = blocks!(stripped, stripped, stripped; value.significant_digits());
      assert_eq!(significant as usize, digits - zeros);
      let whole = blocks!(stripped, stripped, stripped; value.is_integer());
      assert_eq!(whole, zeros == 20);
      assert_eq!(blocks!(1, 0, 1; value.normalize()), value);

      let mut out = String::with_capacity(digits + 10);
      blocks!(space, space, space; write!(out, "{value}")).expect("text");
      out.clear();
      blocks!(space, space, space; write!(out, "{value:e}")).expect("text");
      out.clear();
      let (coefficient, _) = value.into_parts();
      blocks!(space, space, space; write!(out, "{coefficient:?}")).expect("text");
      assert_eq!(out, text);
    }
  }
  // A value that is much shorter than the number gets a block of its own.
  let seven = parse(&format!("7{}", "0".repeat(1000)));
  assert_eq!(blocks!(2, 1, 2; seven.normalize()).magnitude_len(), 1);

  // A float is read from the text. Its shortest digits are compared with the number without zeros.
  for (zeros, space) in [(0, 0), (300, 0), (1000, 1)] {
    let value = parse(&format!("1.5{}", "0".repeat(zeros)));
    for float in [
      blocks!(space, space, space; value.exact_to_f64()),
      blocks!(space, space, space; value.round_to_f64(HalfEven)),
      blocks!(2 * space, 2 * space, space; value.shortest_to_f64()),
    ] {
      assert_eq!(float, Ok(1.5));
    }
    for float in [
      blocks!(space, space, space; value.exact_to_float::<f32>()),
      blocks!(space, space, space; value.round_to_float::<f32>(HalfEven)),
      blocks!(2 * space, 2 * space, space; value.shortest_to_float::<f32>()),
    ] {
      assert_eq!(float, Ok(1.5));
    }
  }
}

/// A conversion holds one block of working space beside its value, and none where the number and
/// what it is at the other scale are short.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn growable_conversions_hold_one_block_of_working_space() {
  use karat::{
    DynamicDecimal, DynamicDecimalError, GrowableDecimal,
    RoundingMode::HalfEven,
    typenum::{U2, U4, U20, U38, U4096, U8192},
    u4096,
  };

  const INEXACT: DynamicDecimalError = DynamicDecimalError::Inexact;
  const OUT_OF_RANGE: DynamicDecimalError = DynamicDecimalError::OutOfRange;

  type Boxed = Uint<U4096, Box<[u64; 64]>>;
  type Grown = GrowableDecimal<U8192>;
  let parse = |text: &str| black_box(Grown::parse(text).expect("a decimal"));

  // An integer and a fixed decimal of a number whose last digits go.
  for (zeros, space) in [(3, 0), (300, 0), (1000, 1)] {
    let zeros = "0".repeat(zeros);
    let (five, more) = (parse(&format!("5.{zeros}")), parse(&format!("5.{zeros}1")));
    assert_eq!(
      blocks!(space, space, space; five.to_integer::<u64>()),
      Ok(5)
    );
    assert_eq!(
      blocks!(space, space, space; five.to_integer::<i128>()),
      Ok(5)
    );
    assert!(blocks!(space, space, space; five.to_integer::<u4096>()).is_ok());
    assert!(blocks!(1 + space, space, 1 + space; five.to_integer::<Boxed>()).is_ok());
    let inexact = blocks!(space, space, space; more.to_integer::<Boxed>());
    assert_eq!(inexact, Err(INEXACT));

    assert!(blocks!(space, space, space; five.to_decimal::<U4, U2, i64>()).is_ok());
    assert!(blocks!(space, space, space; five.to_scaled::<U4, U2, i64>()).is_ok());
    let inexact = blocks!(space, space, space; more.to_decimal::<U4, U2, i64>());
    assert_eq!(inexact, Err(INEXACT));
  }

  // An integer of a number that its scale gives zeros.
  for (text, space) in [("5e3", 0), ("5e300", 0), ("5e1000", 1)] {
    let value = parse(text);
    assert!(blocks!(space, space, space; value.to_integer::<u4096>()).is_ok());
    assert!(blocks!(1 + space, space, 1 + space; value.to_integer::<Boxed>()).is_ok());
  }
  let thousands = parse("5e3");
  assert_eq!(blocks!(0, 0, 0; thousands.to_integer::<u64>()), Ok(5000));
  assert_eq!(blocks!(0, 0, 0; thousands.to_integer::<i128>()), Ok(5000));
  assert!(blocks!(0, 0, 0; thousands.to_decimal::<U4, U2, i64>()).is_ok());
  let inline = black_box(DynamicDecimal::<U38, i128>::parse("5e3").expect("a decimal"));
  assert!(blocks!(1, 0, 1; inline.to_integer::<Boxed>()).is_ok());
  // The bits of the number and of the power tell that the integer is too long, or only the integer
  // does: `1.05 * 10^1233` has as many bits as `2^4096`.
  for (text, space) in [("5e1300", 0), ("105e1231", 1)] {
    let value = parse(text);
    let refused = blocks!(space, space, space; value.to_integer::<u4096>());
    assert_eq!(refused, Err(OUT_OF_RANGE), "{text}");
    let refused = blocks!(space, space, space; value.to_integer::<Boxed>());
    assert_eq!(refused, Err(OUT_OF_RANGE), "{text}");
  }

  // `0.1` has 55 digits as an `f64`, and the least `f64` has 751.
  let (tenth, narrow, least) = (black_box(0.1), black_box(0.1_f32), black_box(5e-324));
  for value in [
    blocks!(1, 0, 1; Grown::exact_from_f64(tenth)),
    blocks!(1, 0, 1; Grown::round_from_f64(tenth, 20, HalfEven)),
    blocks!(1, 0, 1; Grown::shortest_from_f64(tenth)),
    blocks!(1, 0, 1; Grown::exact_from_float(narrow)),
    blocks!(1, 0, 1; Grown::round_from_float(narrow, 20, HalfEven)),
    blocks!(1, 0, 1; Grown::shortest_from_float(narrow)),
    blocks!(2, 1, 2; Grown::exact_from_f64(least)),
    blocks!(2, 1, 2; Grown::round_from_f64(least, 1000, HalfEven)),
    blocks!(1, 0, 1; Grown::shortest_from_f64(least)),
  ] {
    assert!(value.is_ok());
  }
  for (float, scale) in [(tenth, 0), (least, 323)] {
    let zero = blocks!(0, 0, 0; Grown::round_from_f64(float, scale, HalfEven));
    assert!(zero.expect("zero").is_zero());
  }
  let refused = blocks!(0, 0, 0; GrowableDecimal::<U20>::exact_from_f64(least));
  assert_eq!(refused, Err(OUT_OF_RANGE));
}

/// Above the 512-byte staging limit (`U4160` = 520 bytes and `U8192` = 1024 bytes), every
/// late-failing operation across `Box`, `Rc`, and `Arc` allocates at most one temporary block on
/// failure (and no result), and at most one temporary block plus the result on success, at every
/// `karat_work_stack` setting.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn late_results_above_staging_limit() {
  use karat::traits::StrictOps;

  type U4160 = karat::typenum::Sum<karat::typenum::U4096, karat::typenum::U64>;

  fn assert_fail<T>(op: impl FnOnce() -> T) -> T {
    let (res, [allocs, frees]) = counted(op);
    assert_eq!(allocs, frees, "failure leaked a block: [{allocs}, {frees}]");
    assert!(allocs <= 1, "failure allocated {allocs} blocks (max 1)");
    res
  }

  fn assert_ok<T>(op: impl FnOnce() -> T) -> T {
    let (res, [allocs, frees]) = counted(op);
    assert_eq!(
      allocs,
      frees + 1,
      "success must allocate exactly one result plus temp work: [{allocs}, {frees}]"
    );
    assert!(frees <= 1, "success used {frees} temp blocks (max 1)");
    res
  }

  macro_rules! check_pointer {
    ($pointer:ident) => {{
      type U = Uint<U4160, $pointer<[u64; 65]>>;
      type I = Int<U4160, $pointer<[u64; 65]>>;
      type NzU = NonZeroUint<U4160, $pointer<[u64; 65]>>;
      type NzI = NonZeroInt<U4160, $pointer<[u64; 65]>>;

      let zero_u = black_box(U::zero());
      let one_u = black_box(U::one());
      let max_u = black_box(U::max_value());
      let small_u = black_box(U::from(123_456u64));
      let min_i = black_box(I::min_value());
      let max_i = black_box(I::max_value());
      let neg_one = black_box(I::from(-1i8));
      let one_i = black_box(I::one());
      let zero_i = black_box(I::zero());

      // Checked add/sub/neg & borrowed operators: zero allocs on failure, one on success.
      assert!(allocates!(0, 0; max_u.checked_add(&one_u)).is_none());
      assert!(allocates!(1, 0; small_u.checked_add(&one_u)).is_some());
      assert!(allocates!(0, 0; zero_u.checked_sub(&one_u)).is_none());
      assert!(allocates!(1, 0; max_u.checked_sub(&one_u)).is_some());
      assert!(allocates!(0, 0; one_u.checked_neg()).is_none());
      assert!(allocates!(1, 0; zero_u.checked_neg()).is_some());
      assert!(allocates!(0, 0; min_i.checked_neg()).is_none());
      assert!(allocates!(1, 0; max_i.checked_neg()).is_some());
      allocates!(1, 0; &small_u + &one_u);
      allocates!(1, 0; &max_u - &one_u);
      allocates!(1, 0; -&max_i);
      assert_panics_without_allocating(|| max_u.strict_add(&one_u));
      assert_panics_without_allocating(|| zero_u.strict_sub(&one_u));
      assert_panics_without_allocating(|| min_i.strict_neg());

      // Products: length-decided fits, length-decided overflow (0 alloc), open fits, open overflow.
      let mut half_a_w = [0u64; 65];
      half_a_w[..32].fill(0x3500_0000_0000_0001);
      let mut half_b_w = [0u64; 65];
      half_b_w[..32].fill(0x2300_0000_0000_0001);
      let half_a = black_box(U::from_limbs(half_a_w));
      let half_b = black_box(U::from_limbs(half_b_w));
      assert!(assert_ok(|| half_a.checked_mul(&half_b)).is_some());
      assert_ok(|| &half_a * &half_b);
      assert!(allocates!(0, 0; max_u.checked_mul(&half_b)).is_none());
      assert_panics_without_allocating(|| max_u.strict_mul(&half_b));

      let mut open_a_w = [0u64; 65];
      open_a_w[32] = 1;
      open_a_w[0] = 3;
      let mut open_fit_b_w = [0u64; 65];
      open_fit_b_w[32] = 0x9000_0000_0000_0000;
      let mut open_over_a_w = [0u64; 65];
      open_over_a_w[32] = 1;
      open_over_a_w[31] = 0xf000_0000_0000_0000;
      let open_a = black_box(U::from_limbs(open_a_w));
      let open_fit_b = black_box(U::from_limbs(open_fit_b_w));
      let open_over_a = black_box(U::from_limbs(open_over_a_w));
      assert!(assert_ok(|| open_a.checked_mul(&open_fit_b)).is_some());
      assert!(assert_fail(|| open_over_a.checked_mul(&open_fit_b)).is_none());

      // Powers: fits, length-decided overflow (0 alloc), open overflow.
      let mut p_fit_w = [0u64; 65];
      p_fit_w[15] = 0x1000_0000_0000_0001;
      let p_fit = black_box(U::from_limbs(p_fit_w));
      let mut p_open_over_w = [0u64; 65];
      p_open_over_w[21] = 0x0000_07ff_ffff_ffff;
      p_open_over_w[0] = 3;
      let p_open_over = black_box(U::from_limbs(p_open_over_w));
      assert!(assert_ok(|| p_fit.checked_pow(3)).is_some());
      assert_ok(|| p_fit.pow(3));
      assert!(allocates!(0, 0; max_u.checked_pow(2)).is_none());
      assert_panics_without_allocating(|| max_u.strict_pow(2));
      assert!(assert_fail(|| p_open_over.checked_pow(3)).is_none());

      // Exact division, next multiple, lcm, inv_mod, signed negative pow_mod.
      let exact_num = black_box(half_a.wrapping_mul(&half_b));
      let non_exact = black_box(exact_num.wrapping_add(&one_u));
      let below_exact = black_box(exact_num.wrapping_sub(&one_u));
      assert!(assert_ok(|| exact_num.checked_div_exact(&half_b)).is_some());
      assert!(assert_fail(|| non_exact.checked_div_exact(&half_b)).is_none());
      assert!(assert_ok(|| below_exact.checked_next_multiple_of(&half_b)).is_some());
      assert!(assert_fail(|| max_u.checked_next_multiple_of(&half_b)).is_none());
      assert!(assert_ok(|| half_a.checked_lcm(&half_b)).is_some());
      assert!(assert_fail(|| max_u.checked_lcm(&half_b)).is_none());

      let mut m_w = [0u64; 65];
      m_w[64] = 0xc700_0000_0000_0001;
      m_w[0] = 9;
      let m_u = black_box(U::from_limbs(m_w));
      let three_u = U::from(3u8);
      let m3_u = black_box(half_a.wrapping_mul(&three_u));
      let a3_u = black_box(half_b.wrapping_mul(&three_u));
      assert!(allocates!(0, 0; one_u.checked_inv_mod(&zero_u)).is_none());
      assert!(assert_fail(|| a3_u.inv_mod(&m3_u)).is_none());
      let mut cop_w = *half_a.as_limbs();
      let cop_u = black_box(loop {
        let cand = U::from_limbs(cop_w);
        if cand.checked_inv_mod(&m_u).is_some() {
          break cand;
        }
        cop_w[0] = cop_w[0].wrapping_add(2);
      });
      assert!(assert_ok(|| cop_u.inv_mod(&m_u)).is_some());

      let sm3 = black_box(I::from_limbs(*m3_u.as_limbs()));
      let sa3 = black_box(I::from_limbs(*a3_u.as_limbs()));
      let sm_cop = black_box(I::from_limbs(*half_b.as_limbs()));
      let sa_cop = black_box(I::from(1i8));
      assert!(allocates!(0, 0; one_i.checked_pow_mod(&neg_one, &zero_i)).is_none());
      assert!(assert_fail(|| sa3.checked_pow_mod(&neg_one, &sm3)).is_none());
      assert!(assert_ok(|| sa_cop.checked_pow_mod(&neg_one, &sm_cop)).is_some());

      // Parsers: binary/hex (0 temp), decimal, NonZero, radix slices, base streams.
      let hex_ok = format!("{:x}", max_u);
      let hex_bad = format!("{hex_ok}g");
      assert!(allocates!(1, 0; U::from_str_radix(&hex_ok, 16)).is_ok());
      assert!(allocates!(0, 0; U::from_str_radix(&hex_bad, 16)).is_err());
      assert!(allocates!(0, 0; NzU::from_str_radix("0", 16)).is_err());
      assert!(allocates!(0, 0; NzI::from_str_radix("-0", 16)).is_err());
      let dec_ok = exact_num.to_string();
      let dec_bad = format!("{dec_ok}g");
      assert!(assert_ok(|| dec_ok.parse::<U>()).is_ok());
      assert!(assert_fail(|| dec_bad.parse::<U>()).is_err());
      assert!(assert_ok(|| dec_ok.parse::<NzU>()).is_ok());
      assert!(allocates!(0, 0; "0".parse::<NzU>()).is_err());
      assert!(assert_fail(|| dec_bad.parse::<NzU>()).is_err());
      let raw_ok = vec![9u8; 100];
      let mut raw_bad = raw_ok.clone();
      raw_bad[99] = 10;
      assert!(assert_ok(|| U::checked_from_radix_be(&raw_ok, 10)).is_some());
      assert!(assert_fail(|| U::checked_from_radix_be(&raw_bad, 10)).is_none());
      assert!(assert_ok(|| U::checked_from_base_be([9u64; 100], 10)).is_some());
      assert!(assert_fail(|| U::checked_from_base_be([9u64; 1300], 10)).is_none());
      assert!(assert_ok(|| U::checked_from_base_le([9u64; 100], 10)).is_some());
      assert!(assert_fail(|| U::checked_from_base_le([9u64; 1300], 10)).is_none());
    }};
  }

  check_pointer!(Box);
  check_pointer!(Rc);
  #[cfg(target_has_atomic = "ptr")]
  check_pointer!(Arc);
}

/// Above the 512-byte staging limit (`U4160` = 520 bytes, `U8192` = 1024 bytes, and `U65536` =
/// 8192 bytes), linear compound assignments and owned-box operators allocate nothing and keep the
/// operand's box address; nonlinear ones take at most one temporary work block freed before return;
/// panicking assignments allocate nothing and leave the target's limbs and address unchanged; and
/// shared pointers (`Rc`/`Arc`) allocate a fresh result without modifying other clones.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn assign_in_place_above_staging_limit() {
  use karat::{
    FixedHash,
    typenum::{Sum, U64, U4096, U8192, U65536},
  };

  type U4160 = Sum<U4096, U64>;

  fn assert_in_place_work<T>(op: impl FnOnce() -> T) -> T {
    let (res, [allocs, frees]) = counted(op);
    assert_eq!(
      allocs, frees,
      "in-place op leaked or allocated a result: [{allocs}, {frees}]"
    );
    assert!(allocs <= 1, "in-place op used {allocs} temp blocks (max 1)");
    res
  }

  fn assert_owned_pair_work<T>(op: impl FnOnce() -> T) -> T {
    let (res, [allocs, frees]) = counted(op);
    assert_eq!(
      allocs + 1,
      frees,
      "owned pair must free one operand plus temp work: [{allocs}, {frees}]"
    );
    assert!(allocs <= 1, "owned pair used {allocs} temp blocks (max 1)");
    res
  }

  let overflow_checks = std::panic::catch_unwind(|| black_box(u8::MAX) + black_box(1u8)).is_err();

  macro_rules! check_box_width {
    ($bits:ty, $n:literal) => {{
      type U = Uint<$bits, Box<[u64; $n]>>;
      type I = Int<$bits, Box<[u64; $n]>>;
      type NzU = NonZeroUint<$bits, Box<[u64; $n]>>;
      type NzI = NonZeroInt<$bits, Box<[u64; $n]>>;
      type FB = FixedBits<$bits, Box<[u64; $n]>>;
      type Bytes = FixedBytes<$bits, Box<[u64; $n]>>;
      type Hash = FixedHash<$bits, Box<[u64; $n]>>;

      let addr_u = |v: &U| core::ptr::from_ref(v.as_limbs()) as usize;
      let addr_i = |v: &I| core::ptr::from_ref(v.as_limbs()) as usize;

      let half = $n / 2;
      let mut low_a_w = [0u64; $n];
      low_a_w[..half].fill(0x2500_0000_0000_0001);
      let mut low_b_w = [0u64; $n];
      low_b_w[..half].fill(0x1300_0000_0000_0001);
      let mut hi_w = [0u64; $n];
      hi_w.fill(0x5555_5555_5555_5555);
      hi_w[$n - 1] = 0x3500_0000_0000_0000;

      let a = black_box(U::from_limbs(hi_w));
      let b = black_box(U::from_limbs(low_a_w));
      let c = black_box(U::from_limbs(low_b_w));
      let zero = black_box(U::zero());

      // Linear Box compound assignments and owned forms: 0 allocations, address preserved.
      let mut t = a.clone();
      let p = addr_u(&t);
      allocates!(0, 0; t += &b);
      assert_eq!(addr_u(&t), p);
      allocates!(0, 0; t -= &b);
      assert_eq!(addr_u(&t), p);
      allocates!(0, 0; t &= &b);
      assert_eq!(addr_u(&t), p);
      allocates!(0, 0; t |= &b);
      assert_eq!(addr_u(&t), p);
      allocates!(0, 0; t ^= &b);
      assert_eq!(addr_u(&t), p);
      allocates!(0, 0; t <<= 65u32);
      assert_eq!(addr_u(&t), p);
      allocates!(0, 0; t >>= 65u32);
      assert_eq!(addr_u(&t), p);

      let t1 = a.clone();
      let b1 = b.clone();
      let p = addr_u(&t1);
      let t1 = allocates!(0, 1; t1 + b1);
      assert_eq!(addr_u(&t1), p);
      let t2 = b.clone();
      let p = addr_u(&t2);
      let t2 = allocates!(0, 0; &a - t2);
      assert_eq!(addr_u(&t2), p);
      let t3 = a.clone();
      let p = addr_u(&t3);
      let t3 = allocates!(0, 0; !t3);
      assert_eq!(addr_u(&t3), p);
      let t4 = a.clone();
      let p = addr_u(&t4);
      let t4 = allocates!(0, 0; <U as IntegerByteOrder>::from_be(t4));
      assert_eq!(addr_u(&t4), p);
      let t4 = allocates!(0, 0; <U as IntegerByteOrder>::from_le(t4));
      assert_eq!(addr_u(&t4), p);

      // Signed unary neg and Wrapping/Saturating linear ops: 0 allocations, address preserved.
      let ia = black_box(I::from_limbs(low_a_w));
      let p = addr_i(&ia);
      let ineg = allocates!(0, 0; -ia);
      assert_eq!(addr_i(&ineg), p);

      let mut wu = Wrapping(a.clone());
      let wb = Wrapping(b.clone());
      let p = addr_u(&wu.0);
      allocates!(0, 0; wu += &wb);
      assert_eq!(addr_u(&wu.0), p);
      allocates!(0, 0; wu -= &wb);
      assert_eq!(addr_u(&wu.0), p);
      allocates!(0, 0; wu <<= 65u32);
      assert_eq!(addr_u(&wu.0), p);
      allocates!(0, 0; wu >>= 65u32);
      assert_eq!(addr_u(&wu.0), p);

      let mut su = Saturating(U::max_value());
      let sb = Saturating(b.clone());
      let p = addr_u(&su.0);
      allocates!(0, 0; su += &sb);
      assert_eq!(addr_u(&su.0), p);
      allocates!(0, 0; su -= &sb);
      assert_eq!(addr_u(&su.0), p);

      let smin = Saturating(I::min_value());
      let p = addr_i(&smin.0);
      let sneg = allocates!(0, 0; -smin);
      assert_eq!(addr_i(&sneg.0), p);

      // NonZeroUint and NonZeroInt |= in place: 0 allocations, address preserved.
      let mut nzu = NzU::new(a.clone()).unwrap();
      let nzb = NzU::new(b.clone()).unwrap();
      let p = addr_u(&*nzu.as_integer());
      allocates!(0, 0; nzu |= &nzb);
      assert_eq!(addr_u(&*nzu.as_integer()), p);

      let mut nzi = NzI::new(I::from_limbs(low_a_w)).unwrap();
      let nzib = NzI::new(I::from_limbs(low_b_w)).unwrap();
      let p = addr_i(&*nzi.as_integer());
      allocates!(0, 0; nzi |= &nzib);
      assert_eq!(addr_i(&*nzi.as_integer()), p);

      // FixedBits, FixedBytes, FixedHash in place: 0 allocations, address preserved.
      let mut fb = FB::from_uint(a.clone());
      let fb2 = FB::from_uint(b.clone());
      let p = addr_u(fb.as_uint());
      allocates!(0, 0; fb ^= &fb2);
      assert_eq!(addr_u(fb.as_uint()), p);
      allocates!(0, 0; fb <<= 65u32);
      assert_eq!(addr_u(fb.as_uint()), p);
      allocates!(0, 0; fb >>= 65u32);
      assert_eq!(addr_u(fb.as_uint()), p);

      let mut by = Bytes::repeat_byte(0x5a);
      let by2 = Bytes::repeat_byte(0x3c);
      let p = core::ptr::from_ref(by.as_words()) as usize;
      allocates!(0, 0; by ^= &by2);
      assert_eq!(core::ptr::from_ref(by.as_words()) as usize, p);
      allocates!(0, 0; by <<= 65u32);
      assert_eq!(core::ptr::from_ref(by.as_words()) as usize, p);
      allocates!(0, 0; by >>= 65u32);
      assert_eq!(core::ptr::from_ref(by.as_words()) as usize, p);

      let mut hh = Hash::repeat_byte(0x5a);
      let hh2 = Hash::repeat_byte(0x3c);
      let p = core::ptr::from_ref(hh.as_fixed_bytes().as_words()) as usize;
      allocates!(0, 0; hh |= &hh2);
      assert_eq!(core::ptr::from_ref(hh.as_fixed_bytes().as_words()) as usize, p);

      // Nonlinear Box ops (*=, /=, %=, &a / b, &a % b, Wrapping/Saturating, Pow):
      // 0 result allocs and at most 1 temporary work block freed before return.
      let mut tm = b.clone();
      let p = addr_u(&tm);
      assert_in_place_work(|| tm *= &c);
      assert_eq!(addr_u(&tm), p);

      let tm2 = b.clone();
      let c2 = c.clone();
      let p = addr_u(&tm2);
      let tm2 = assert_owned_pair_work(|| tm2 * c2);
      assert_eq!(addr_u(&tm2), p);

      let mut td = a.clone();
      let p = addr_u(&td);
      assert_in_place_work(|| td /= &c);
      assert_eq!(addr_u(&td), p);

      let mut tr = a.clone();
      let p = addr_u(&tr);
      assert_in_place_work(|| tr %= &c);
      assert_eq!(addr_u(&tr), p);

      let rc_div = c.clone();
      let p = addr_u(&rc_div);
      let rc_div = assert_in_place_work(|| &a / rc_div);
      assert_eq!(addr_u(&rc_div), p);

      let rc_rem = c.clone();
      let p = addr_u(&rc_rem);
      let rc_rem = assert_in_place_work(|| &a % rc_rem);
      assert_eq!(addr_u(&rc_rem), p);

      let mut wm = Wrapping(a.clone());
      let wc = Wrapping(c.clone());
      let p = addr_u(&wm.0);
      assert_in_place_work(|| wm *= &wc);
      assert_eq!(addr_u(&wm.0), p);
      assert_in_place_work(|| wm /= &wc);
      assert_eq!(addr_u(&wm.0), p);

      let mut sm = Saturating(a.clone());
      let sc = Saturating(c.clone());
      let p = addr_u(&sm.0);
      assert_in_place_work(|| sm *= &sc);
      assert_eq!(addr_u(&sm.0), p);
      assert_in_place_work(|| sm /= &sc);
      assert_eq!(addr_u(&sm.0), p);

      #[cfg(feature = "num-traits")]
      {
        use num_traits::Pow;
        let mut base_w = [0u64; $n];
        base_w[0] = 7;
        let base = U::from_limbs(base_w);
        let p = addr_u(&base);
        let res = assert_in_place_work(|| Pow::pow(base, 3u32));
        assert_eq!(addr_u(&res), p);
      }

      // Panicking assignments allocate nothing and leave target limbs and address unchanged.
      let mut tp = a.clone();
      let p = addr_u(&tp);
      assert_panics_without_allocating(|| tp /= &zero);
      assert_eq!(tp, a);
      assert_eq!(addr_u(&tp), p);
      assert_panics_without_allocating(|| tp %= &zero);
      assert_eq!(tp, a);
      assert_eq!(addr_u(&tp), p);

      let mut imin = I::min_value();
      let p = addr_i(&imin);
      let im1 = I::from(-1i8);
      assert_panics_without_allocating(|| imin /= &im1);
      assert_eq!(imin, I::min_value());
      assert_eq!(addr_i(&imin), p);
      assert_panics_without_allocating(|| imin %= &im1);
      assert_eq!(imin, I::min_value());
      assert_eq!(addr_i(&imin), p);

      if overflow_checks {
        let mut umax = U::max_value();
        let p = addr_u(&umax);
        let one = U::one();
        assert_panics_without_allocating(|| umax += &one);
        assert_eq!(umax, U::max_value());
        assert_eq!(addr_u(&umax), p);

        let mut uz = U::zero();
        let p = addr_u(&uz);
        assert_panics_without_allocating(|| uz -= &one);
        assert_eq!(uz, U::zero());
        assert_eq!(addr_u(&uz), p);

        let mut um = U::max_value();
        let p = addr_u(&um);
        let two = U::from(2u8);
        assert_panics_without_allocating(|| um *= &two);
        assert_eq!(um, U::max_value());
        assert_eq!(addr_u(&um), p);

        let mut us = a.clone();
        let p = addr_u(&us);
        assert_panics_without_allocating(|| us <<= U::BITS);
        assert_eq!(us, a);
        assert_eq!(addr_u(&us), p);
      }
    }};
  }

  macro_rules! check_shared_width {
    ($pointer:ident, $bits:ty, $n:literal) => {{
      type U = Uint<$bits, $pointer<[u64; $n]>>;
      let a = black_box(U::from(1_000_000u64));
      let b = black_box(U::from(7u64));
      let keep = a.clone();
      let res = allocates!(1, 0; a + &b);
      assert_ne!(
        core::ptr::from_ref(res.as_limbs()) as usize,
        core::ptr::from_ref(keep.as_limbs()) as usize
      );
      assert_eq!(keep, U::from(1_000_000u64));
    }};
  }

  check_box_width!(U4160, 65);
  check_box_width!(U8192, 128);
  if !cfg!(miri) {
    check_box_width!(U65536, 1024);
  }
  check_shared_width!(Rc, U4160, 65);
  #[cfg(target_has_atomic = "ptr")]
  check_shared_width!(Arc, U4160, 65);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn wide_folds_keep_one_accumulator_and_at_most_one_work_block() {
  use karat::typenum::{Sum, U64, U4096, U8192, U65536};

  type U4160 = Sum<U4096, U64>;

  macro_rules! check_box_fold {
    ($bits:ty, $n:literal, $items:expr) => {{
      type U = Uint<$bits, Box<[u64; $n]>>;
      type I = Int<$bits, Box<[u64; $n]>>;

      let addr_u = |x: &U| core::ptr::from_ref(x.as_limbs()) as usize;
      let addr_i = |x: &I| core::ptr::from_ref(x.as_limbs()) as usize;

      // Sum: owned allocates nothing and keeps first box; borrowed allocates only the result.
      let mut sum_w = [0u64; $n];
      sum_w[0] = 7;
      sum_w[$n - 1] = 1;
      let sum_item = U::from_limbs(sum_w);
      let sum_list: [U; $items] = core::array::from_fn(|_| sum_item.clone());
      let _ = allocates!(1, 0; sum_list.iter().sum::<U>());
      let first_addr = addr_u(&sum_list[0]);
      let owned_sum = allocates!(0, $items - 1; sum_list.into_iter().sum::<U>());
      assert_eq!(addr_u(&owned_sum), first_addr);

      let w_list: [Wrapping<U>; $items] = core::array::from_fn(|_| Wrapping(sum_item.clone()));
      let _ = allocates!(1, 0; w_list.iter().sum::<Wrapping<U>>());
      let first_w = addr_u(&w_list[0].0);
      let owned_w = allocates!(0, $items - 1; w_list.into_iter().sum::<Wrapping<U>>());
      assert_eq!(addr_u(&owned_w.0), first_w);

      let s_item = I::from_limbs(sum_w);
      let s_list: [Saturating<I>; $items] = core::array::from_fn(|_| Saturating(s_item.clone()));
      let _ = allocates!(1, 0; s_list.iter().sum::<Saturating<I>>());
      let first_s = addr_i(&s_list[0].0);
      let owned_s = allocates!(0, $items - 1; s_list.into_iter().sum::<Saturating<I>>());
      assert_eq!(addr_i(&owned_s.0), first_s);

      // Short product of many items allocates zero work blocks even at WORK_STACK == 0.
      let short_list: [U; $items] = core::array::from_fn(|k| U::from((k as u64 % 5) + 1));
      let _ = allocates!(1, 0; short_list.iter().product::<U>());
      let first_p = addr_u(&short_list[0]);
      let owned_p = allocates!(0, $items - 1; short_list.into_iter().product::<U>());
      assert_eq!(addr_u(&owned_p), first_p);

      // Small -> large -> small product takes at most one block across all items.
      let mut wide_w = [0u64; $n];
      wide_w[0] = 3;
      wide_w[$n / 4] = 1;
      let wide = U::from_limbs(wide_w);
      let mixed: [Wrapping<U>; $items] = core::array::from_fn(|k| {
        if k == 0 {
          Wrapping(U::from(3u64))
        } else if k == 1 || k.is_multiple_of(4) {
          Wrapping(wide.clone())
        } else {
          Wrapping(U::from(((k as u64) % 7) * 2 + 1))
        }
      });
      let own_spills = usize::from(5 * ($n * 8) > karat::WORK_STACK);
      let ref_spills = usize::from(6 * ($n * 8) > karat::WORK_STACK);
      let _ = allocates!(1 + ref_spills, ref_spills; mixed.iter().product::<Wrapping<U>>());
      let first_m = addr_u(&mixed[0].0);
      let owned_m = allocates!(
        own_spills,
        $items - 1 + own_spills;
        mixed.into_iter().product::<Wrapping<U>>()
      );
      assert_eq!(addr_u(&owned_m.0), first_m);

      // Signed saturating product with large negative factors: at most one block.
      let mut neg_w = [0u64; $n];
      neg_w[0] = 5;
      neg_w[$n / 4] = 1;
      let neg_item = -I::from_limbs(neg_w);
      let s_prod: [Saturating<I>; 4] = [
        Saturating(I::from(3i8)),
        Saturating(neg_item.clone()),
        Saturating(neg_item),
        Saturating(I::from(-1i8)),
      ];
      let s_own_spills = usize::from(7 * ($n * 8) > karat::WORK_STACK);
      let s_ref_spills = usize::from(8 * ($n * 8) > karat::WORK_STACK);
      let _ = allocates!(
        1 + s_ref_spills,
        s_ref_spills;
        s_prod.iter().product::<Saturating<I>>()
      );
      let first_sp = addr_i(&s_prod[0].0);
      let owned_sp = allocates!(
        s_own_spills,
        3 + s_own_spills;
        s_prod.into_iter().product::<Saturating<I>>()
      );
      assert_eq!(addr_i(&owned_sp.0), first_sp);
    }};
  }

  macro_rules! check_shared_fold {
    ($pointer:ident, $bits:ty, $n:literal) => {{
      type U = Uint<$bits, $pointer<[u64; $n]>>;
      let mut wide_w = [0u64; $n];
      wide_w[0] = 3;
      wide_w[$n / 4] = 1;
      let wide = U::from_limbs(wide_w);
      let items = [Wrapping(U::from(5u64)), Wrapping(wide.clone()), Wrapping(wide)];
      let keep = items.clone();
      let ref_spills = usize::from(6 * ($n * 8) > karat::WORK_STACK);
      let _ = allocates!(1, 0; items.iter().sum::<Wrapping<U>>());
      let _ = allocates!(1, 0; items.clone().into_iter().sum::<Wrapping<U>>());
      let _ = allocates!(1 + ref_spills, ref_spills; items.iter().product::<Wrapping<U>>());
      let _ = allocates!(1 + ref_spills, ref_spills; items.into_iter().product::<Wrapping<U>>());
      // Sole owners drop all 3 inputs on owned fold.
      let sole = [Wrapping(U::from(5u64)), Wrapping(U::from(7u64)), Wrapping(U::from(9u64))];
      let _ = allocates!(1, 3; sole.into_iter().sum::<Wrapping<U>>());
      drop(keep);
    }};
  }

  check_box_fold!(U4160, 65, 16);
  check_box_fold!(U8192, 128, 16);
  if !cfg!(miri) {
    check_box_fold!(U65536, 1024, 16);
  }
  check_shared_fold!(Rc, U4160, 65);
  #[cfg(target_has_atomic = "ptr")]
  check_shared_fold!(Arc, U4160, 65);
}
