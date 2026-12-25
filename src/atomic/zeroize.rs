//! `Zeroize` for [`Atomic`].

use ::zeroize::Zeroize;

use super::{Atomic, AtomicValue, sealed::RawCell};

#[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
impl<T: AtomicValue> Zeroize for Atomic<T> {
  /// Zeroes the integer in the cell, which is a zero of every type that an atomic holds.
  ///
  /// The write is not atomic, and need not be: the exclusive reference proves that no other thread
  /// has the atomic.
  #[inline]
  fn zeroize(&mut self) {
    self.cell.wipe();
  }
}
