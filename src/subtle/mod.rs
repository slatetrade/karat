//! Karat arithmetic, parsing and text formatting are **not** constant-time. Implementing these
//! traits changes none of them. The timing argument excludes builds with debug assertions,
//! which can scan for a nonzero limb.
//!
//! Each loop visits the whole storage, including its padding. The public storage type fixes the
//! bounds, shifts and addresses. The native operations and `Choice` barriers come from `subtle`.
//! This is a source-level argument for optimized builds, with no guarantee about instruction
//! selection, processor timing, debug checks or the code that uses a result.

use ::subtle::{
  Choice, ConditionallySelectable, ConstantTimeEq, ConstantTimeGreater, ConstantTimeLess,
};

use crate::{
  BytesRepr, FitsBytes, FixedBits, FixedBytes, FixedHash, Int, IntRepr, NonZeroInt, NonZeroIntRepr,
  NonZeroUint, NonZeroUintRepr, Uint, UintRepr, integer::Parts, layout::Token,
};

#[cfg_attr(docsrs, doc(cfg(feature = "subtle")))]
impl<B, R: UintRepr> ConstantTimeEq for Uint<B, R> {
  fn ct_eq(&self, other: &Self) -> Choice {
    // Words beyond the last partial limb are zero. Each AND needs both inputs.
    let mut equal = Choice::from(1);
    for i in 0..size_of::<R::Inline>().div_ceil(8) {
      let a = self.repr.word(i, Token::new());
      let b = other.repr.word(i, Token::new());
      equal &= a.ct_eq(&b);
    }
    equal
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "subtle")))]
impl<B, R: IntRepr> ConstantTimeEq for Int<B, R> {
  fn ct_eq(&self, other: &Self) -> Choice {
    // Read the stored two's complement directly. No sign test is needed, even for a partial
    // word, and the reduction cannot stop at a differing byte.
    let mut equal = Choice::from(1);
    for i in 0..size_of::<R::Inline>() {
      let a = self.repr.byte_at(i, Token::new());
      let b = other.repr.byte_at(i, Token::new());
      equal &= a.ct_eq(&b);
    }
    equal
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "subtle")))]
impl<B, R: UintRepr> ConstantTimeGreater for Uint<B, R> {
  fn ct_gt(&self, other: &Self) -> Choice {
    // From low to high, keep the lower words' answer exactly when this pair ties.
    // Bitwise operations on Choice evaluate both comparisons for every word.
    let mut greater = Choice::from(0);
    for i in 0..size_of::<R::Inline>().div_ceil(8) {
      let a = self.repr.word(i, Token::new());
      let b = other.repr.word(i, Token::new());
      greater = a.ct_gt(&b) | (a.ct_eq(&b) & greater);
    }
    greater
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "subtle")))]
impl<B, R: UintRepr> ConstantTimeLess for Uint<B, R> {
  fn ct_lt(&self, other: &Self) -> Choice {
    // Exchanging the arguments leaves the word schedule unchanged.
    other.ct_gt(self)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "subtle")))]
impl<B: FitsBytes<R>, R: BytesRepr> ConstantTimeEq for FixedBytes<B, R> {
  fn ct_eq(&self, other: &Self) -> Choice {
    // le_word addresses the words from the end of the array by index alone. All participate,
    // even the zero-filled words above the width.
    let mut equal = Choice::from(1);
    for i in 0..size_of::<R::Inline>().div_ceil(8) {
      let a = self.repr.le_word(i, B::U32, Token::new());
      let b = other.repr.le_word(i, B::U32, Token::new());
      equal &= a.ct_eq(&b);
    }
    equal
  }
}

// The storage lends an array or copies a native NonZero's integer, as fixed by R alone.
macro_rules! nonzero {
  ($name:ident, $int:ident, $repr:ident) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "subtle")))]
    impl<B, R: $repr> ConstantTimeEq for $name<B, R> {
      fn ct_eq(&self, other: &Self) -> Choice {
        ConstantTimeEq::ct_eq(&*self.integer(), &*other.integer())
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "subtle")))]
    impl<B, R: $repr + Copy> ConditionallySelectable for $name<B, R>
    where
      R::Integer: ConditionallySelectable,
    {
      fn conditional_select(a: &Self, b: &Self, choice: Choice) -> Self {
        // One mask selects every limb from the same input. The result is nonzero, so the
        // native constructor's zero check has the same outcome for either choice.
        let value = $int::<B, R::Integer>::conditional_select(&a.integer(), &b.integer(), choice);
        <Self as Parts>::known(value)
      }
    }
  };
}

nonzero!(NonZeroUint, Uint, NonZeroUintRepr);
nonzero!(NonZeroInt, Int, NonZeroIntRepr);

// A single mask selects the entire representation, padding and sign included. The array
// implementation in subtle applies the native mask to all N limbs in index order.
macro_rules! select {
  ($name:ident, $repr:ident) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "subtle")))]
    impl<B, R: $repr + ConditionallySelectable> ConditionallySelectable for $name<B, R> {
      fn conditional_select(a: &Self, b: &Self, choice: Choice) -> Self {
        Self::wrap(R::conditional_select(&a.repr, &b.repr, choice))
      }
    }
  };
}

select!(Uint, UintRepr);
select!(Int, IntRepr);
select!(FixedBytes, BytesRepr);

// These wrappers only borrow or rewrap the same storage. Neither operation inspects its bits.
#[cfg_attr(docsrs, doc(cfg(feature = "subtle")))]
impl<B, R: UintRepr> ConstantTimeEq for FixedBits<B, R> {
  fn ct_eq(&self, other: &Self) -> Choice {
    self.as_uint().ct_eq(other.as_uint())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "subtle")))]
impl<B, R: UintRepr + ConditionallySelectable> ConditionallySelectable for FixedBits<B, R> {
  fn conditional_select(a: &Self, b: &Self, choice: Choice) -> Self {
    Self::from_uint(Uint::conditional_select(a.as_uint(), b.as_uint(), choice))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "subtle")))]
impl<B: FitsBytes<R>, R: BytesRepr> ConstantTimeEq for FixedHash<B, R> {
  fn ct_eq(&self, other: &Self) -> Choice {
    ConstantTimeEq::ct_eq(&self.bytes, &other.bytes)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "subtle")))]
impl<B, R: BytesRepr + ConditionallySelectable> ConditionallySelectable for FixedHash<B, R> {
  fn conditional_select(a: &Self, b: &Self, choice: Choice) -> Self {
    Self::from_fixed_bytes(FixedBytes::conditional_select(&a.bytes, &b.bytes, choice))
  }
}

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests;
