//! Bitwise (`!`, `&`, `|`, `^`, `&=`, `|=`, `^=`) and logical shift (`<<`, `>>`, `<<=`, `>>=`)
//! operators for [`FixedBytes`].

use core::ops::{
  BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign, Not, Shl, ShlAssign, Shr,
  ShrAssign,
};

use super::{BytesRepr, BytesReprMut, FitsBytes, FixedBytes, repr::BytesCore};
use crate::layout::Token;

impl<B: FitsBytes<R>, R: BytesRepr> Not for FixedBytes<B, R> {
  type Output = Self;

  #[inline]
  fn not(mut self) -> Self {
    if let Some(acc) = self.repr.inline_mut(Token::new()) {
      acc.not_bits_assign(B::U32, Token::new());
      self
    } else {
      !&self
    }
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> Not for &FixedBytes<B, R> {
  type Output = FixedBytes<B, R>;

  #[inline]
  fn not(self) -> FixedBytes<B, R> {
    FixedBytes::wrap(self.repr.not_bits(B::U32, Token::new()))
  }
}

macro_rules! fixed_bytes_bitwise_operator {
  ($op:ident $method:ident, $assign:ident $assign_method:ident, $core:ident, $assign_core:ident) => {
    impl<B: FitsBytes<R>, R: BytesRepr> $op for FixedBytes<B, R> {
      type Output = Self;

      #[inline]
      fn $method(mut self, rhs: Self) -> Self {
        if let Some(acc) = self.repr.inline_mut(Token::new()) {
          acc.$assign_core(rhs.repr.inline(Token::new()), Token::new());
          self
        } else {
          $op::$method(&self, &rhs)
        }
      }
    }

    impl<B: FitsBytes<R>, R: BytesRepr> $op<&FixedBytes<B, R>> for FixedBytes<B, R> {
      type Output = Self;

      #[inline]
      fn $method(mut self, rhs: &Self) -> Self {
        if let Some(acc) = self.repr.inline_mut(Token::new()) {
          acc.$assign_core(rhs.repr.inline(Token::new()), Token::new());
          self
        } else {
          $op::$method(&self, rhs)
        }
      }
    }

    impl<B: FitsBytes<R>, R: BytesRepr> $op<FixedBytes<B, R>> for &FixedBytes<B, R> {
      type Output = FixedBytes<B, R>;

      #[inline]
      fn $method(self, mut rhs: FixedBytes<B, R>) -> FixedBytes<B, R> {
        if let Some(acc) = rhs.repr.inline_mut(Token::new()) {
          acc.$assign_core(self.repr.inline(Token::new()), Token::new());
          rhs
        } else {
          $op::$method(self, &rhs)
        }
      }
    }

    impl<B: FitsBytes<R>, R: BytesRepr> $op<&FixedBytes<B, R>> for &FixedBytes<B, R> {
      type Output = FixedBytes<B, R>;

      #[inline]
      fn $method(self, rhs: &FixedBytes<B, R>) -> FixedBytes<B, R> {
        FixedBytes::wrap(self.repr.$core(&rhs.repr, Token::new()))
      }
    }

    impl<B: FitsBytes<R>, R: BytesReprMut> $assign<&FixedBytes<B, R>> for FixedBytes<B, R> {
      #[inline]
      fn $assign_method(&mut self, rhs: &Self) {
        if let Some(acc) = self.repr.inline_mut(Token::new()) {
          acc.$assign_core(rhs.repr.inline(Token::new()), Token::new());
        }
      }
    }

    impl<B: FitsBytes<R>, R: BytesReprMut> $assign for FixedBytes<B, R> {
      #[inline]
      fn $assign_method(&mut self, rhs: Self) {
        $assign::$assign_method(self, &rhs);
      }
    }
  };
}

fixed_bytes_bitwise_operator!(BitAnd bitand, BitAndAssign bitand_assign, and, and_assign);
fixed_bytes_bitwise_operator!(BitOr bitor, BitOrAssign bitor_assign, or, or_assign);
fixed_bytes_bitwise_operator!(BitXor bitxor, BitXorAssign bitxor_assign, xor, xor_assign);

macro_rules! fixed_bytes_shift_operator {
  ($op:ident $method:ident, $assign:ident $assign_method:ident, $core:ident, $assign_core:ident) => {
    impl<B: FitsBytes<R>, R: BytesRepr> $op<u32> for FixedBytes<B, R> {
      type Output = Self;

      #[inline]
      fn $method(mut self, rhs: u32) -> Self {
        if let Some(acc) = self.repr.inline_mut(Token::new()) {
          acc.$assign_core(rhs, B::U32, Token::new());
          self
        } else {
          $op::$method(&self, rhs)
        }
      }
    }

    impl<B: FitsBytes<R>, R: BytesRepr> $op<&u32> for FixedBytes<B, R> {
      type Output = Self;

      #[inline]
      fn $method(self, rhs: &u32) -> Self {
        <Self as $op<u32>>::$method(self, *rhs)
      }
    }

    impl<B: FitsBytes<R>, R: BytesRepr> $op<u32> for &FixedBytes<B, R> {
      type Output = FixedBytes<B, R>;

      #[inline]
      fn $method(self, rhs: u32) -> FixedBytes<B, R> {
        FixedBytes::wrap(self.repr.$core(rhs, B::U32, Token::new()))
      }
    }

    impl<B: FitsBytes<R>, R: BytesRepr> $op<&u32> for &FixedBytes<B, R> {
      type Output = FixedBytes<B, R>;

      #[inline]
      fn $method(self, rhs: &u32) -> FixedBytes<B, R> {
        <Self as $op<u32>>::$method(self, *rhs)
      }
    }

    impl<B: FitsBytes<R>, R: BytesReprMut> $assign<u32> for FixedBytes<B, R> {
      #[inline]
      fn $assign_method(&mut self, rhs: u32) {
        if let Some(acc) = self.repr.inline_mut(Token::new()) {
          acc.$assign_core(rhs, B::U32, Token::new());
        }
      }
    }

    impl<B: FitsBytes<R>, R: BytesReprMut> $assign<&u32> for FixedBytes<B, R> {
      #[inline]
      fn $assign_method(&mut self, rhs: &u32) {
        <Self as $assign<u32>>::$assign_method(self, *rhs);
      }
    }
  };
}

fixed_bytes_shift_operator!(Shl shl, ShlAssign shl_assign, shl_bits, shl_bits_assign);
fixed_bytes_shift_operator!(Shr shr, ShrAssign shr_assign, shr_bits, shr_bits_assign);
