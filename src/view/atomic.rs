//! The casts between a value and its atomic, and the contract that a value meets for them.
//!
//! [`Atomic`](crate::Atomic) gives the casts out. All their `unsafe` code is here, but for the
//! declaration of its `from_ptr` and the block in it. The casts rest on three things: on
//! [`PlainBits`] for the value, on the documentation of the atomic integers that `raw_cells!` names
//! for the cell, and on constant assertions about sizes and alignments.

use crate::{Decimal, FixedBits, Float, Int, Uint};

/// One native number in memory: a native integer, a native float, or a transparent wrapper of one.
///
/// Every value of an [`Atomic`](crate::Atomic) implements it, because the sealed trait that names
/// the cell of a value asks for it. So a type gets no atomic before its memory was judged here.
///
/// # Safety
///
/// 1. `Self` is a native integer, `f32` or `f64`; or it is `#[repr(transparent)]`, has one field
///    that is not a `PhantomData`, and the type of that field implements this trait.
/// 2. Every initialized pattern of its bytes is a valid `Self`, and none of its bytes is padding.
///    What `Self` asks of its value beyond that is a logical invariant, on which no `unsafe` code
///    relies.
/// 3. `Self` has no `Drop` implementation.
pub unsafe trait PlainBits {}

macro_rules! native_numbers {
  ($($native:ident),+) => {$(
    // SAFETY:
    // 1. It is a native integer or a native float.
    // 2. Every pattern of its bytes is one of its values, and all its bytes belong to the value.
    // 3. It has no `Drop` implementation.
    unsafe impl PlainBits for $native {}
  )+};
}

native_numbers!(u8, u16, u32, u64, u128, i8, i16, i32, i64, i128, f32, f64);

// SAFETY:
// 1. `Uint<B, R>` is `#[repr(transparent)]`. Its field `repr` is an `R`, which implements this
//    trait, and its other field is a `PhantomData`.
// 2. Its bytes are those of the `R`, so every pattern of them is valid and none is padding. That
//    the bits from `B` on are zero is a logical invariant.
// 3. It has no `Drop` implementation.
unsafe impl<B, R: PlainBits> PlainBits for Uint<B, R> {}

// SAFETY:
// 1. `Int<B, R>` is `#[repr(transparent)]`. Its field `repr` is an `R`, which implements this
//    trait, and its other field is a `PhantomData`.
// 2. Its bytes are those of the `R`, so every pattern of them is valid and none is padding. That
//    the bits from `B` on repeat the sign is a logical invariant.
// 3. It has no `Drop` implementation.
unsafe impl<B, R: PlainBits> PlainBits for Int<B, R> {}

// SAFETY:
// 1. `FixedBits<B, R>` is `#[repr(transparent)]`. Its one field, `uint`, is a `Uint<B, R>`, which
//    implements this trait because `R` does.
// 2. Its bytes are those of the `Uint<B, R>`, so every pattern of them is valid and none is
//    padding.
// 3. It has no `Drop` implementation.
unsafe impl<B, R: PlainBits> PlainBits for FixedBits<B, R> {}

// SAFETY:
// 1. `Decimal<I, F, R>` is `#[repr(transparent)]`. Its field `repr` is an `R`, which implements
//    this trait, and its other field is a `PhantomData`.
// 2. Its bytes are those of the `R`, so every pattern of them is valid and none is padding. That
//    the coefficient has at most `I + F` digits is a logical invariant.
// 3. It has no `Drop` implementation.
unsafe impl<I, F, R: PlainBits> PlainBits for Decimal<I, F, R> {}

// SAFETY:
// 1. `Float<E, M, C, R>` is `#[repr(transparent)]`. Its field `repr` is an `R`, which implements
//    this trait, and its other field is a `PhantomData`.
// 2. Its bytes are those of the `R`, so every pattern of them is valid and none is padding. That
//    the bits above the encoding are zero is a logical invariant.
// 3. It has no `Drop` implementation.
unsafe impl<E, M, C, R: PlainBits> PlainBits for Float<E, M, C, R> {}

/// The casts themselves. What they must refuse stands here, each case below a twin that compiles.
///
/// A value stays borrowed for as long as the atomic that it is lent as is in use:
///
/// ```
/// use core::sync::atomic::Ordering;
///
/// use karat::{AtomicU7, u7};
///
/// let mut value = u7::ZERO;
/// let atomic = AtomicU7::from_mut(&mut value);
/// atomic.store(u7::MAX, Ordering::Relaxed);
/// value = u7::ONE;
/// ```
///
/// ```compile_fail,E0506
/// use core::sync::atomic::Ordering;
///
/// use karat::{AtomicU7, u7};
///
/// let mut value = u7::ZERO;
/// let atomic = AtomicU7::from_mut(&mut value);
/// value = u7::ONE;
/// atomic.store(u7::MAX, Ordering::Relaxed);
/// ```
///
/// A pointer becomes an atomic only where the caller vouches for it:
///
/// ```
/// use karat::{AtomicU7, u7};
///
/// let mut value = u7::ZERO;
/// // SAFETY: One byte is aligned for every type of one byte, and nothing else uses `value`.
/// let atomic = unsafe { AtomicU7::from_ptr(&mut value) };
/// ```
///
/// ```compile_fail,E0133
/// use karat::{AtomicU7, u7};
///
/// let mut value = u7::ZERO;
/// let atomic = AtomicU7::from_ptr(&mut value);
/// ```
// loom's cells are handles into its model and do not hold the integer, so a build under loom has no
// casts.
#[cfg(not(all(test, loom)))]
pub(crate) mod casts {
  use core::{ptr, slice};

  use crate::{Atomic, AtomicValue};

  /// Asserts that `T` has the size of its atomic and is aligned to no more.
  const fn assert_memory<T: AtomicValue>() {
    assert!(size_of::<T>() == size_of::<Atomic<T>>());
    assert!(align_of::<T>() <= align_of::<Atomic<T>>());
  }

  /// Asserts that the atomic of `T` is aligned to no more than `T`.
  const fn assert_aligned<T: AtomicValue>() {
    assert!(
      align_of::<Atomic<T>>() <= align_of::<T>(),
      "the atomic of this type is aligned to more than the type on this target"
    );
  }

  /// The atomic of the value that `ptr` points to.
  ///
  /// # Safety
  ///
  /// As for [`Atomic::from_ptr`].
  #[inline(always)]
  pub(crate) const unsafe fn from_ptr<'a, T: AtomicValue>(ptr: *mut T) -> &'a Atomic<T> {
    const {
      assert_memory::<T>();
    }
    let ptr = ptr.cast::<Atomic<T>>();
    // SAFETY: The caller promises that `ptr` is aligned for `Atomic<T>`, points to a `T` and is
    // valid for reads and writes of it for all of `'a`. By the assertion the bytes of the `T` are
    // those of one `Atomic<T>`. They are initialized (`PlainBits`), and any initialized bytes are a
    // valid cell: `Atomic<T>` is `#[repr(transparent)]` over an atomic integer of core or of
    // `portable-atomic`, which has the size and the bit validity of its integer. The cell is an
    // `UnsafeCell` as a whole, so the bytes may change while the reference lives. That they do so
    // without a data race is the caller's part.
    unsafe { &*ptr }
  }

  /// The value in an atomic that is borrowed exclusively.
  #[inline(always)]
  pub(crate) const fn value_mut<T: AtomicValue>(atomic: &mut Atomic<T>) -> &mut T {
    const {
      assert_memory::<T>();
    }
    let ptr = ptr::from_mut(atomic).cast::<T>();
    // SAFETY: `ptr` comes from an exclusive reference that is moved in here, and the result takes
    // its lifetime, so nothing else reaches the memory while the result lives. By the assertion
    // `ptr` is aligned for `T`, and the bytes of the atomic are those of one `T`. They hold the
    // integer of the cell, so they are initialized, and any initialized bytes are a valid `T`
    // (`PlainBits`). A `T` that is written through the result leaves initialized bytes, which are a
    // valid cell, as in `from_ptr`.
    unsafe { &mut *ptr }
  }

  /// The values in a slice of atomics that is borrowed exclusively.
  #[inline(always)]
  pub(crate) const fn values_mut<T: AtomicValue>(atomics: &mut [Atomic<T>]) -> &mut [T] {
    const {
      assert_memory::<T>();
    }
    let len = atomics.len();
    let ptr = atomics.as_mut_ptr().cast::<T>();
    // SAFETY: `len` is read before `as_mut_ptr`, so that no shared reborrow of `atomics` takes the
    // permission of `ptr` away. `ptr` comes from an exclusive slice that is moved in here, and the
    // result takes its lifetime, so nothing else reaches the memory while the result lives. By the
    // assertion a `T` has the size of its atomic and is aligned to no more. So `ptr` is not null
    // and is aligned for `T`, also where `len` is zero, and the `len` values lie where the `len`
    // atomics do: in one allocation, in at most `isize::MAX` bytes. Each is valid in both
    // directions, as in `value_mut`.
    unsafe { slice::from_raw_parts_mut(ptr, len) }
  }

  /// A value that is borrowed exclusively, as an atomic.
  #[inline(always)]
  pub(crate) const fn atomic_mut<T: AtomicValue>(value: &mut T) -> &mut Atomic<T> {
    const {
      assert_memory::<T>();
      assert_aligned::<T>();
    }
    let ptr = ptr::from_mut(value).cast::<Atomic<T>>();
    // SAFETY: `ptr` comes from an exclusive reference that is moved in here, and the result takes
    // its lifetime, so nothing else reaches the memory while the result lives. By the assertions
    // `ptr` is aligned for `Atomic<T>`, and the bytes of the `T` are those of one `Atomic<T>`. They
    // are initialized (`PlainBits`), and any initialized bytes are a valid cell, as in `from_ptr`.
    // Threads may write through a shared reborrow of the result, because the cell is an
    // `UnsafeCell` as a whole, and the value stays borrowed until that has ended. Whatever an
    // operation leaves in the cell is initialized, so it is a valid `T`.
    unsafe { &mut *ptr }
  }

  /// A slice of values that is borrowed exclusively, as a slice of atomics.
  #[inline(always)]
  pub(crate) const fn atomics_mut<T: AtomicValue>(values: &mut [T]) -> &mut [Atomic<T>] {
    const {
      assert_memory::<T>();
      assert_aligned::<T>();
    }
    let len = values.len();
    let ptr = values.as_mut_ptr().cast::<Atomic<T>>();
    // SAFETY: `len` is read before `as_mut_ptr`, so that no shared reborrow of `values` takes the
    // permission of `ptr` away. `ptr` comes from an exclusive slice that is moved in here, and the
    // result takes its lifetime, so nothing else reaches the memory while the result lives. By the
    // assertions an `Atomic<T>` has the size and the alignment of its `T`. So `ptr` is not null and
    // is aligned for `Atomic<T>`, also where `len` is zero, and the `len` atomics lie where the
    // `len` values do: in one allocation, in at most `isize::MAX` bytes. Each is valid in both
    // directions, also where threads write it, as in `atomic_mut`.
    unsafe { slice::from_raw_parts_mut(ptr, len) }
  }

  /// A value of 128 bits cannot be lent, also where it is aligned as its atomic is:
  ///
  /// ```
  /// use karat::{AtomicU100, u100};
  ///
  /// let mut atomic = AtomicU100::new(u100::ZERO);
  /// let value = atomic.get_mut();
  /// ```
  ///
  /// ```compile_fail,E0599
  /// use karat::{AtomicU100, u100};
  ///
  /// let mut value = u100::ZERO;
  /// let atomic = AtomicU100::from_mut(&mut value);
  /// ```
  #[cfg(all(doctest, feature = "portable-atomic", target_has_atomic = "ptr"))]
  mod refused_at_128_bits {}
}
