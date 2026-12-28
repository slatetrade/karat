use core::{
  cmp::Ordering,
  fmt,
  hash::{Hash, Hasher},
};

use super::{ArchiveValue, ArchivedValue, CheckedValue, order};
use crate::layout::Token;

impl<T: ArchiveValue> fmt::Debug for ArchivedValue<T> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self.checked() {
      Ok(value) => fmt::Debug::fmt(&value, f),
      Err(_) => f.write_str("<invalid karat value>"),
    }
  }
}

impl<T: ArchiveValue> fmt::Debug for CheckedValue<'_, T> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    T::fmt_field(self.bytes, true, f, Token::new())
  }
}

impl<T: ArchiveValue> fmt::Display for CheckedValue<'_, T> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    T::fmt_field(self.bytes, false, f, Token::new())
  }
}

impl<T: ArchiveValue> PartialEq for CheckedValue<'_, T> {
  fn eq(&self, other: &Self) -> bool {
    let order: Option<Ordering> = T::compare_fields(self.bytes, other.bytes, Token::new()).into();
    order == Some(Ordering::Equal)
  }
}

impl<T: ArchiveValue> PartialEq<T> for CheckedValue<'_, T> {
  fn eq(&self, other: &T) -> bool {
    let order: Option<Ordering> = T::compare_value(self.bytes, other, Token::new()).into();
    order == Some(Ordering::Equal)
  }
}

impl<T: ArchiveValue + PartialOrd> PartialOrd for CheckedValue<'_, T> {
  fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
    T::compare_fields(self.bytes, other.bytes, Token::new()).into()
  }
}

impl<T: ArchiveValue + PartialOrd> PartialOrd<T> for CheckedValue<'_, T> {
  fn partial_cmp(&self, other: &T) -> Option<Ordering> {
    T::compare_value(self.bytes, other, Token::new()).into()
  }
}

impl<T: ArchiveValue + Eq> Eq for CheckedValue<'_, T> {}

impl<T: ArchiveValue<Order = Ordering> + Ord> Ord for CheckedValue<'_, T> {
  fn cmp(&self, other: &Self) -> Ordering {
    order::<T>(T::compare_fields(self.bytes, other.bytes, Token::new()))
  }
}

impl<T: ArchiveValue + Hash> Hash for CheckedValue<'_, T> {
  fn hash<H: Hasher>(&self, state: &mut H) {
    T::hash_field(self.bytes, state, Token::new());
  }
}

// A malformed amount has no order, even relative to itself. Never compare two Results,
// which would give errors a rank and could make two invalid values equal.
impl<T: ArchiveValue> PartialEq for ArchivedValue<T> {
  fn eq(&self, other: &Self) -> bool {
    matches!((self.checked(), other.checked()), (Ok(a), Ok(b)) if a == b)
  }
}

impl<T: ArchiveValue> PartialEq<T> for ArchivedValue<T> {
  fn eq(&self, other: &T) -> bool {
    self.checked().is_ok_and(|value| value.eq(other))
  }
}

impl<T: ArchiveValue + PartialOrd> PartialOrd for ArchivedValue<T> {
  fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
    self.checked().ok()?.partial_cmp(&other.checked().ok()?)
  }
}

impl<T: ArchiveValue + PartialOrd> PartialOrd<T> for ArchivedValue<T> {
  fn partial_cmp(&self, other: &T) -> Option<Ordering> {
    self.checked().ok()?.partial_cmp(other)
  }
}
