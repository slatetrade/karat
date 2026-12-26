//! The casts between a value and its atomic, under the names that core's atomics give them.

use super::{
  Atomic, AtomicValue,
  sealed::{AtomicCell, PrimitiveAlignment},
};
use crate::view::atomic::casts;

impl<T: AtomicValue> Atomic<T> {
  /// Creates a reference to an atomic from a pointer to a value.
  ///
  /// # Safety
  ///
  /// - `ptr` must be aligned to `align_of::<Atomic<T>>()`. On some targets that is more than
  ///   `align_of::<T>()`: an atomic of 64 bits is aligned to 8 bytes also where `u64` is aligned to
  ///   4, and one of 128 bits always to 16.
  /// - `ptr` must be [valid] for reads and writes for the whole lifetime `'a`, and point to a value
  ///   of `T`. So no `&T` or `&mut T` to that value may be in use while the atomic is.
  /// - You must adhere to the [memory model for atomic accesses]: conflicting atomic and non-atomic
  ///   accesses, and atomic accesses of different sizes, must not be mixed without synchronization.
  /// - Where [`is_lock_free`](Self::is_lock_free) is `false`, every other access to the value, an
  ///   atomic one too, must happen before or after each operation of this type: the operations
  ///   exclude one another by a lock that the other access does not take.
  ///
  /// [valid]: core::ptr#safety
  /// [memory model for atomic accesses]: core::sync::atomic#memory-model-for-atomic-accesses
  ///
  /// ```
  /// use core::sync::atomic::Ordering;
  ///
  /// use karat::{AtomicU7, u7};
  ///
  /// // One byte is aligned for `AtomicU7` on every target.
  /// let ptr = Box::into_raw(Box::new(u7::ZERO));
  /// {
  ///   // SAFETY: `ptr` is aligned, points to a `u7`, and nothing else uses it in this block.
  ///   let atomic = unsafe { AtomicU7::from_ptr(ptr) };
  ///   atomic.store(u7::new(100), Ordering::Relaxed);
  /// }
  /// // SAFETY: `ptr` comes from `Box::into_raw`, and the atomic is no longer in use.
  /// assert_eq!(*unsafe { Box::from_raw(ptr) }, u7::new(100));
  /// ```
  #[must_use]
  #[inline]
  pub const unsafe fn from_ptr<'a>(ptr: *mut T) -> &'a Self {
    // SAFETY: The caller promises what `casts::from_ptr` asks for.
    unsafe { casts::from_ptr(ptr) }
  }

  /// Returns a mutable reference to the value.
  ///
  /// This is safe because the mutable reference to the atomic guarantees that no other thread is
  /// accessing it.
  ///
  /// ```
  /// use core::sync::atomic::Ordering;
  ///
  /// use karat::{AtomicU7, u7};
  ///
  /// let mut hits = AtomicU7::new(u7::new(10));
  /// *hits.get_mut() = u7::new(15);
  /// assert_eq!(hits.load(Ordering::Relaxed), u7::new(15));
  /// ```
  #[must_use]
  #[inline]
  pub const fn get_mut(&mut self) -> &mut T {
    casts::value_mut(self)
  }

  /// Lends a slice of atomics as the slice of their values.
  ///
  /// This is safe because the mutable reference to the slice guarantees that no other thread is
  /// accessing the atomics.
  ///
  /// ```
  /// use core::sync::atomic::Ordering;
  ///
  /// use karat::{AtomicU7, u7};
  ///
  /// let mut hits = [const { AtomicU7::new(u7::ZERO) }; 4];
  /// AtomicU7::get_mut_slice(&mut hits).fill(u7::new(9));
  /// assert_eq!(hits[3].load(Ordering::Relaxed), u7::new(9));
  /// ```
  #[must_use]
  #[inline]
  pub const fn get_mut_slice(this: &mut [Self]) -> &mut [T] {
    casts::values_mut(this)
  }
}

impl<T: AtomicValue> Atomic<T>
where
  <T as AtomicCell>::Cell: PrimitiveAlignment,
{
  /// Lends a value as an atomic.
  ///
  /// It exists where `target_has_atomic_primitive_alignment` holds for the width of the storage,
  /// since `T` must be aligned as `Atomic<T>` is. That leaves out 64 bits on 32-bit x86 Linux, for
  /// example. For an atomic of `portable-atomic`'s it never exists, and so not for 128 bits. A type
  /// that is aligned to less than the integer of its width, as `f64` is on AIX, does not compile
  /// with it.
  ///
  /// ```
  /// use core::sync::atomic::Ordering;
  ///
  /// use karat::{AtomicU7, u7};
  ///
  /// let mut hits = u7::new(120);
  /// AtomicU7::from_mut(&mut hits).fetch_add(u7::new(10), Ordering::Relaxed);
  /// // 7 bits wrap at 128.
  /// assert_eq!(hits, u7::new(2));
  /// ```
  #[must_use]
  #[inline]
  pub const fn from_mut(value: &mut T) -> &mut Self {
    casts::atomic_mut(value)
  }

  /// Lends a slice of values as a slice of atomics.
  ///
  /// It exists where [`from_mut`](Self::from_mut) does.
  ///
  /// ```
  /// use core::sync::atomic::Ordering;
  /// use std::thread;
  ///
  /// use karat::{AtomicU7, u7};
  ///
  /// let mut hits = [u7::ZERO; 4];
  /// let atomics = &*AtomicU7::from_mut_slice(&mut hits);
  /// thread::scope(|scope| {
  ///   for hit in atomics {
  ///     scope.spawn(move || hit.fetch_add(u7::new(3), Ordering::Relaxed));
  ///   }
  /// });
  /// assert_eq!(hits, [u7::new(3); 4]);
  /// ```
  #[must_use]
  #[inline]
  pub const fn from_mut_slice(values: &mut [T]) -> &mut [Self] {
    casts::atomics_mut(values)
  }
}
