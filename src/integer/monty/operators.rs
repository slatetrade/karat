//! Equality and hashing for parameters and residues, and operators for residues.

use core::{
  hash::{Hash, Hasher},
  marker::PhantomData,
  ops,
};

use super::{ConstMonty, Monty, MontyOps, MontyParams};

impl<I: PartialEq> PartialEq for MontyParams<I> {
  #[inline]
  fn eq(&self, rhs: &Self) -> bool {
    self.modulus == rhs.modulus
  }
}

impl<I: Eq> Eq for MontyParams<I> {}

impl<I: Hash> Hash for MontyParams<I> {
  #[inline]
  fn hash<H: Hasher>(&self, state: &mut H) {
    self.modulus.hash(state);
  }
}

impl<U: Clone, I> Clone for Monty<'_, U, I> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      value: self.value.clone(),
      params: self.params,
    }
  }
}

impl<U: Copy, I> Copy for Monty<'_, U, I> {}

impl<M, U: Clone> Clone for ConstMonty<M, U> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      value: self.value.clone(),
      marker: PhantomData,
    }
  }
}

impl<M, U: Copy> Copy for ConstMonty<M, U> {}

impl<U, I: PartialEq> Monty<'_, U, I> {
  #[inline]
  pub(super) fn same_ring(&self, rhs: &Self) -> bool {
    core::ptr::eq(self.params, rhs.params) || self.params == rhs.params
  }
}

impl<U: PartialEq, I: PartialEq> PartialEq for Monty<'_, U, I> {
  fn eq(&self, rhs: &Self) -> bool {
    self.same_ring(rhs) && self.value == rhs.value
  }
}

impl<U: Eq, I: Eq> Eq for Monty<'_, U, I> {}

impl<U: Hash, I: Hash> Hash for Monty<'_, U, I> {
  fn hash<H: Hasher>(&self, state: &mut H) {
    self.params.hash(state);
    self.value.hash(state);
  }
}

impl<M, U> ConstMonty<M, U> {
  #[inline]
  pub(super) fn same_ring(&self, _: &Self) -> bool {
    true
  }
}

impl<M, U: PartialEq> PartialEq for ConstMonty<M, U> {
  fn eq(&self, rhs: &Self) -> bool {
    self.value == rhs.value
  }
}

impl<M, U: Eq> Eq for ConstMonty<M, U> {}

impl<M, U: Hash> Hash for ConstMonty<M, U> {
  fn hash<H: Hasher>(&self, state: &mut H) {
    self.value.hash(state);
  }
}

macro_rules! binary {
  ([$($generics:tt)*] $element:ty, $trait:ident, $op:ident) => {
    impl<$($generics)*> ops::$trait for $element
    where
      $element: MontyOps,
    {
      type Output = Self;

      #[inline]
      #[track_caller]
      fn $op(self, rhs: Self) -> Self {
        <$element as MontyOps>::$op(&self, &rhs)
      }
    }

    impl<$($generics)*> ops::$trait<&$element> for $element
    where
      $element: MontyOps,
    {
      type Output = Self;

      #[inline]
      #[track_caller]
      fn $op(self, rhs: &Self) -> Self {
        <$element as MontyOps>::$op(&self, rhs)
      }
    }

    impl<$($generics)*> ops::$trait<$element> for &$element
    where
      $element: MontyOps,
    {
      type Output = $element;

      #[inline]
      #[track_caller]
      fn $op(self, rhs: $element) -> $element {
        <$element as MontyOps>::$op(self, &rhs)
      }
    }

    impl<$($generics)*> ops::$trait<&$element> for &$element
    where
      $element: MontyOps,
    {
      type Output = $element;

      #[inline]
      #[track_caller]
      fn $op(self, rhs: &$element) -> $element {
        <$element as MontyOps>::$op(self, rhs)
      }
    }
  };
}

macro_rules! operators {
  ([$($generics:tt)*] $element:ty) => {
    binary!([$($generics)*] $element, Add, add);
    binary!([$($generics)*] $element, Sub, sub);
    binary!([$($generics)*] $element, Mul, mul);

    impl<$($generics)*> ops::Neg for $element
    where
      $element: MontyOps,
    {
      type Output = Self;

      #[inline]
      fn neg(self) -> Self {
        <$element as MontyOps>::neg(&self)
      }
    }

    impl<$($generics)*> ops::Neg for &$element
    where
      $element: MontyOps,
    {
      type Output = $element;

      #[inline]
      fn neg(self) -> $element {
        <$element as MontyOps>::neg(self)
      }
    }
  };
}

operators!(['m, U, I] Monty<'m, U, I>);
operators!([M, U] ConstMonty<M, U>);
