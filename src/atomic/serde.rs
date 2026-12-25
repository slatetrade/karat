//! `serde` support for [`Atomic`], written against `serde_core`.

use core::sync::atomic::Ordering;

use serde_core::{Deserialize, Deserializer, Serialize, Serializer};

use super::{Atomic, AtomicValue};

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<T: AtomicValue + Serialize> Serialize for Atomic<T> {
  #[inline]
  fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
    self.load(Ordering::Relaxed).serialize(serializer)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<'de, T: AtomicValue + Deserialize<'de>> Deserialize<'de> for Atomic<T> {
  #[inline]
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    T::deserialize(deserializer).map(Self::from)
  }
}
