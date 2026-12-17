//! RAII working-space buffer guards for multi-limb arithmetic.
//!
//! Temporary heap working space (and short local stack working buffers inside `with_work`) is held
//! behind these guards so that, when the `zeroize` feature is enabled, every intermediate limb is
//! volatile-zeroed and compiler-fenced in [`Drop`] before deallocation on both normal return and
//! panic unwind, adding zero extra heap allocations.

use std::vec::Vec;

/// A limb type that can back a temporary working-space buffer.
pub(crate) trait WorkLimb: Copy {
  /// Securely zeroes `slice` in place before its backing buffer is released.
  #[cfg(feature = "zeroize")]
  fn zeroize_slice(slice: &mut [Self]);
}

macro_rules! impl_work_limb {
  ($($limb:ty),+ $(,)?) => {$(
    impl WorkLimb for $limb {
      #[cfg(feature = "zeroize")]
      #[inline]
      fn zeroize_slice(slice: &mut [Self]) {
        ::zeroize::Zeroize::zeroize(slice);
      }
    }
  )+};
}

impl_work_limb!(u8, u16, u32, u64, u128);

/// RAII owner of a temporary heap working-space buffer for wide-integer arithmetic.
///
/// Under the `zeroize` feature, dropping the guard volatile-zeroes both any spare capacity and all
/// initialized limbs before `Vec` deallocates the buffer, on normal return and on unwind, without
/// introducing any additional heap allocation.
pub(crate) struct WorkBuf<L: WorkLimb> {
  buf: Vec<L>,
}

impl<L: WorkLimb> WorkBuf<L> {
  /// Wraps an already-allocated working-space `Vec` without reallocating.
  #[inline]
  pub(crate) fn new(buf: Vec<L>) -> Self {
    Self { buf }
  }

  /// Borrows the working-space limbs mutably.
  #[inline]
  pub(crate) fn as_mut_slice(&mut self) -> &mut [L] {
    self.buf.as_mut_slice()
  }

  /// Volatile-zeroes spare capacity and active limbs in place.
  #[cfg(feature = "zeroize")]
  #[inline]
  fn wipe(&mut self) {
    ::zeroize::Zeroize::zeroize(self.buf.spare_capacity_mut());
    L::zeroize_slice(self.buf.as_mut_slice());
  }
}

#[cfg(feature = "zeroize")]
impl<L: WorkLimb> Drop for WorkBuf<L> {
  #[inline]
  fn drop(&mut self) {
    self.wipe();
  }
}

/// RAII guard that volatile-zeroes a borrowed local stack working slice on drop when `zeroize` is
/// enabled.
pub(crate) struct SliceGuard<'a, L: WorkLimb> {
  slice: &'a mut [L],
}

impl<'a, L: WorkLimb> SliceGuard<'a, L> {
  /// Wraps a local working-space slice.
  #[inline]
  pub(crate) fn new(slice: &'a mut [L]) -> Self {
    Self { slice }
  }

  /// Reborrows the working-space slice mutably.
  #[inline]
  pub(crate) fn as_mut_slice(&mut self) -> &mut [L] {
    self.slice
  }
}

#[cfg(feature = "zeroize")]
impl<L: WorkLimb> Drop for SliceGuard<'_, L> {
  #[inline]
  fn drop(&mut self) {
    L::zeroize_slice(self.slice);
  }
}

#[cfg(test)]
mod tests {
  use std::vec;

  use super::{SliceGuard, WorkBuf};

  #[test]
  fn work_buf_preserves_allocation_pointer() {
    let raw = vec![0x1122_3344_5566_7788_u64; 32];
    let addr = raw.as_ptr();
    let mut guard = WorkBuf::new(raw);
    assert_eq!(guard.as_mut_slice().as_ptr(), addr);
    assert_eq!(guard.as_mut_slice().len(), 32);
    guard.as_mut_slice()[0] = 0xdead_beef;
    assert_eq!(guard.as_mut_slice()[0], 0xdead_beef);
  }

  #[test]
  fn slice_guard_exposes_borrowed_slice() {
    let mut local = [0u64; 8];
    {
      let mut guard = SliceGuard::new(&mut local);
      guard.as_mut_slice()[3] = 42;
      assert_eq!(guard.as_mut_slice()[3], 42);
    }
    #[cfg(not(feature = "zeroize"))]
    assert_eq!(local[3], 42);
    #[cfg(feature = "zeroize")]
    assert_eq!(local, [0u64; 8]);
  }

  #[cfg(feature = "zeroize")]
  #[test]
  fn slice_guard_zeroizes_on_normal_drop_and_unwind() {
    let mut u8_buf = [0xa5u8; 32];
    {
      let mut guard = SliceGuard::new(&mut u8_buf);
      guard.as_mut_slice()[0] = 0xff;
    }
    assert_eq!(u8_buf, [0u8; 32]);

    let mut u16_buf = [0x5a5au16; 16];
    {
      let mut guard = SliceGuard::new(&mut u16_buf);
      guard.as_mut_slice()[15] = 0xffff;
    }
    assert_eq!(u16_buf, [0u16; 16]);

    let mut u32_buf = [0xdead_beef_u32; 8];
    {
      let mut guard = SliceGuard::new(&mut u32_buf);
      guard.as_mut_slice()[1] = 0x1234_5678;
    }
    assert_eq!(u32_buf, [0u32; 8]);

    let mut u64_buf = [0xcafe_babe_dead_beef_u64; 16];
    let unwind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
      let mut guard = SliceGuard::new(&mut u64_buf);
      guard.as_mut_slice()[7] = 0xfeed_face_0123_4567;
      panic!("simulated unwind");
    }));
    assert!(unwind.is_err());
    assert_eq!(u64_buf, [0u64; 16]);

    let mut u128_buf = [u128::MAX; 4];
    {
      let mut guard = SliceGuard::new(&mut u128_buf);
      guard.as_mut_slice()[2] = 0x0123_4567_89ab_cdef;
    }
    assert_eq!(u128_buf, [0u128; 4]);
  }

  #[cfg(feature = "zeroize")]
  #[test]
  fn work_buf_wipe_and_drop_run_on_normal_return_and_unwind() {
    use core::cell::Cell;

    use super::WorkLimb;

    // Verify in-place wipe on a real `u64` `WorkBuf` preserves allocation address and zeroes all
    // limbs.
    let mut buf = WorkBuf::new(vec![0xdead_beef_cafe_babe_u64; 64]);
    let ptr = buf.as_mut_slice().as_ptr();
    buf.wipe();
    assert_eq!(buf.as_mut_slice().as_ptr(), ptr);
    assert_eq!(buf.as_mut_slice(), &[0u64; 64]);

    // Verify `Drop` executes `WorkLimb::zeroize_slice` on both normal drop and panic unwind.
    std::thread_local! {
      static DROP_CALLS: Cell<usize> = const { Cell::new(0) };
      static LIMBS_ZEROED: Cell<usize> = const { Cell::new(0) };
    }

    #[derive(Clone, Copy)]
    struct TrackedLimb(u64);

    impl WorkLimb for TrackedLimb {
      fn zeroize_slice(slice: &mut [Self]) {
        for limb in slice {
          ::zeroize::Zeroize::zeroize(&mut limb.0);
          assert_eq!(limb.0, 0);
        }
        DROP_CALLS.with(|c| c.set(c.get() + 1));
        LIMBS_ZEROED.with(|c| c.set(c.get() + slice.len()));
      }
    }

    DROP_CALLS.with(|c| c.set(0));
    LIMBS_ZEROED.with(|c| c.set(0));

    {
      let mut tracked = WorkBuf::new(vec![TrackedLimb(0xa5a5_5a5a); 37]);
      assert_eq!(tracked.as_mut_slice()[0].0, 0xa5a5_5a5a);
    }
    assert_eq!(DROP_CALLS.with(Cell::get), 1);
    assert_eq!(LIMBS_ZEROED.with(Cell::get), 37);

    let unwind = std::panic::catch_unwind(|| {
      let mut tracked = WorkBuf::new(vec![TrackedLimb(0x1357_9bdf); 53]);
      tracked.as_mut_slice()[52] = TrackedLimb(0x2468_ace0);
      panic!("simulated working-space unwind");
    });
    assert!(unwind.is_err());
    assert_eq!(DROP_CALLS.with(Cell::get), 2);
    assert_eq!(LIMBS_ZEROED.with(Cell::get), 37 + 53);
  }
}
