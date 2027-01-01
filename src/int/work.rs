//! The heap blocks that karat allocates for itself and frees: the working space of the wide
//! arithmetic, the digits behind an iterator, the groups of a long `NUMERIC`, and the bytes of a
//! value on their way into the buffer of `diesel`.

extern crate alloc;

use core::ops::{Deref, DerefMut};

use self::alloc::vec::Vec;

/// An element of a [`WorkBuf`].
pub(crate) trait WorkLimb: Copy {
  /// Zeroes `slice` with writes that the compiler keeps, although nothing reads them.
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

/// A heap block that karat allocates for itself. With the `zeroize` feature its elements are zeroed
/// before it is freed, on return and on unwinding.
///
/// Only the elements that the `Vec` holds at the end are: a `Vec` that grows out of its block frees
/// it as it is, and an element that it gives up stays in its spare capacity. So the owner reserves
/// what it needs first, and removes nothing.
#[derive(Default)]
pub(crate) struct WorkBuf<L: WorkLimb> {
  buf: Vec<L>,
}

impl<L: WorkLimb> WorkBuf<L> {
  /// The block of `buf`, without another allocation.
  #[inline]
  pub(crate) fn new(buf: Vec<L>) -> Self {
    Self { buf }
  }

  /// Append within a reserved block so no earlier allocation is freed
  /// while it still holds digits.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  pub(crate) fn push_reserved(&mut self, digit: L) {
    debug_assert!(self.buf.len() < self.buf.capacity());
    self.buf.push(digit);
  }
}

impl<L: WorkLimb> Deref for WorkBuf<L> {
  type Target = [L];

  #[inline]
  fn deref(&self) -> &[L] {
    &self.buf
  }
}

impl<L: WorkLimb> DerefMut for WorkBuf<L> {
  #[inline]
  fn deref_mut(&mut self) -> &mut [L] {
    &mut self.buf
  }
}

#[cfg(feature = "zeroize")]
impl<L: WorkLimb> Drop for WorkBuf<L> {
  #[inline]
  fn drop(&mut self) {
    L::zeroize_slice(&mut self.buf);
  }
}

/// Elements on the stack, of which the first `len` are lent. With the `zeroize` feature these are
/// zeroed at the end, on return and on unwinding.
#[cfg(any(feature = "std", feature = "alloc"))]
struct Local<L: WorkLimb, const N: usize> {
  limbs: [L; N],
  len: usize,
}

#[cfg(all(feature = "zeroize", any(feature = "std", feature = "alloc")))]
impl<L: WorkLimb, const N: usize> Drop for Local<L, N> {
  #[inline]
  fn drop(&mut self) {
    L::zeroize_slice(&mut self.limbs[..self.len]);
  }
}

/// Calls `f` with `len` zeroed elements of working space: on the stack up to `N`, and in one block
/// above that. With the `zeroize` feature they are zeroed again when `f` returns or unwinds.
///
/// Returns `None`, without a call, if the block would pass `isize::MAX` bytes.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn with_scratch<L: WorkLimb + Default, const N: usize, T>(
  len: usize,
  f: impl FnOnce(&mut [L]) -> T,
) -> Option<T> {
  let mut local = Local {
    limbs: [L::default(); N],
    len: if len <= N { len } else { 0 },
  };
  let mut block: WorkBuf<L>;
  let limbs = if len <= N {
    &mut local.limbs[..local.len]
  } else {
    if len.checked_mul(size_of::<L>())? > isize::MAX as usize {
      return None;
    }
    block = WorkBuf::new(self::alloc::vec![L::default(); len]);
    &mut block[..]
  };
  Some(f(limbs))
}

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests {
  #[cfg(feature = "zeroize")]
  use core::cell::Cell;
  use std::vec;

  use super::WorkBuf;
  #[cfg(feature = "zeroize")]
  use super::WorkLimb;
  #[cfg(any(feature = "std", feature = "alloc"))]
  use super::with_scratch;

  #[cfg(feature = "zeroize")]
  std::thread_local! {
    static ZEROED: Cell<usize> = const { Cell::new(0) };
  }

  /// The memory of a freed block, or of a frame that is gone, is not there to look at, so an
  /// element that counts stands in for it. `tests/allocations.rs` looks at the blocks in its
  /// allocator.
  #[cfg(feature = "zeroize")]
  #[derive(Clone, Copy, Default)]
  struct Counted(u64);

  #[cfg(feature = "zeroize")]
  impl WorkLimb for Counted {
    fn zeroize_slice(slice: &mut [Self]) {
      for limb in slice.iter_mut() {
        ::zeroize::Zeroize::zeroize(&mut limb.0);
        assert_eq!(limb.0, 0);
      }
      ZEROED.set(ZEROED.get() + slice.len());
    }
  }

  #[test]
  fn a_work_buf_keeps_the_block_of_its_vec() {
    let block = vec![0x1122_3344_5566_7788_u64; 32];
    let address = block.as_ptr();
    let mut work = WorkBuf::new(block);
    assert_eq!(work.as_ptr(), address);
    assert_eq!(work.len(), 32);
    work[0] = 0xdead_beef;
    assert_eq!(work[0], 0xdead_beef);
  }

  #[cfg(feature = "zeroize")]
  #[test]
  fn a_work_buf_is_zeroed_on_return_and_on_unwinding() {
    ZEROED.set(0);
    drop(WorkBuf::new(vec![Counted(0xa5a5_5a5a); 37]));
    assert_eq!(ZEROED.get(), 37);

    let unwind = std::panic::catch_unwind(|| {
      let mut work = WorkBuf::new(vec![Counted(0x1357_9bdf); 53]);
      work[52] = Counted(0x2468_ace0);
      panic!("a step that panics");
    });
    assert!(unwind.is_err());
    assert_eq!(ZEROED.get(), 37 + 53);
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn scratch_is_lent_in_its_length_and_zeroed() {
    for len in [0, 1, 4, 5, 37] {
      let sum = with_scratch::<u64, 4, _>(len, |limbs| {
        assert_eq!(limbs.len(), len);
        assert!(limbs.iter().all(|&limb| limb == 0));
        limbs.fill(3);
        limbs.iter().sum::<u64>()
      });
      assert_eq!(sum, Some(3 * len as u64));
    }
    // No block is so long.
    for len in [isize::MAX as usize / 8 + 1, usize::MAX] {
      assert_eq!(with_scratch::<u64, 4, _>(len, |limbs| limbs.len()), None);
    }
  }

  /// Up to eight elements are on the stack, and only those that are lent count.
  #[cfg(all(feature = "zeroize", any(feature = "std", feature = "alloc")))]
  #[test]
  fn scratch_is_zeroed_on_return_and_on_unwinding() {
    for len in [0, 5, 8, 9, 37] {
      ZEROED.set(0);
      with_scratch::<Counted, 8, _>(len, |limbs| limbs.fill(Counted(0xa5a5_5a5a)));
      assert_eq!(ZEROED.get(), len);

      ZEROED.set(0);
      let unwind = std::panic::catch_unwind(|| {
        with_scratch::<Counted, 8, ()>(len, |limbs| {
          limbs.fill(Counted(0x1357_9bdf));
          panic!("a step that panics");
        })
      });
      assert!(unwind.is_err());
      assert_eq!(ZEROED.get(), len);
    }
  }
}
