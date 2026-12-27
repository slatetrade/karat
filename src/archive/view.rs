use core::{
  cmp::Ordering,
  fmt,
  hash::{Hash, Hasher},
};

use super::{ArchiveValue, ArchivedValue, CheckedValue, order};
use crate::{
  Decimal, FixedBits, FixedBytes, FixedHash, Float, Int, NonZeroInt, NonZeroUint, Rounded,
  RoundingMode, Saturating, Scaled, Uint, Wrapping, layout::Token,
};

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

macro_rules! reverse {
  (eq [$($param:ident),*] $ty:ty $(where $bound:ident)?) => {
    impl<$($param),*> PartialEq<ArchivedValue<$ty>> for $ty $(where Self: $bound)? {
      fn eq(&self, other: &ArchivedValue<Self>) -> bool {
        other.eq(self)
      }
    }

    impl<$($param),*> PartialEq<CheckedValue<'_, $ty>> for $ty $(where Self: $bound)? {
      fn eq(&self, other: &CheckedValue<'_, Self>) -> bool {
        other.eq(self)
      }
    }
  };
  ($([$($param:ident),+] $ty:ty),+ $(,)?) => {$(
    reverse!(eq [$($param),+] $ty where ArchiveValue);

    impl<$($param),*> PartialOrd<ArchivedValue<$ty>> for $ty
    where
      Self: ArchiveValue + PartialOrd,
    {
      fn partial_cmp(&self, other: &ArchivedValue<Self>) -> Option<Ordering> {
        other.partial_cmp(self).map(Ordering::reverse)
      }
    }

    impl<$($param),*> PartialOrd<CheckedValue<'_, $ty>> for $ty
    where
      Self: ArchiveValue + PartialOrd,
    {
      fn partial_cmp(&self, other: &CheckedValue<'_, Self>) -> Option<Ordering> {
        other.partial_cmp(self).map(Ordering::reverse)
      }
    }
  )+};
}

reverse!(
  [B, R] Uint<B, R>,
  [B, R] Int<B, R>,
  [B, R] NonZeroUint<B, R>,
  [B, R] NonZeroInt<B, R>,
  [B, R] FixedBits<B, R>,
  [B, R] FixedBytes<B, R>,
  [B, R] FixedHash<B, R>,
  [I, F, R] Decimal<I, F, R>,
  [I, F, R] Scaled<Decimal<I, F, R>>,
  [T, P] Rounded<T, P>,
  [T] Wrapping<T>,
  [T] Saturating<T>,
  [E, M, C, R] Float<E, M, C, R>,
);
reverse!(eq [] RoundingMode);
