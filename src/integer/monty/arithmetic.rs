//! The inline and pointer forms call the same limb layer. Inside an operation all operands
//! are borrowed arrays and only the final result enters the caller's storage.

use core::{fmt, marker::PhantomData};

use super::{ConstMonty, Monty, MontyModulus, MontyOps, MontyParams};
use crate::{
  Uint,
  int::unsigned,
  layout::{Token, Work},
  traits::{ArrayInteger, FitsBits, UintRepr},
};

#[cold]
#[track_caller]
const fn mismatch() -> ! {
  panic!("Montgomery moduli must agree")
}

// A native storage is the one-limb case, including when the width is less than a limb.
macro_rules! lend {
  (native, $x:expr) => {
    core::array::from_ref(&($x).repr)
  };
  (array, $x:expr) => {
    &($x).repr
  };
  (heap, $x:expr) => {
    &*($x).repr
  };
}

macro_rules! store {
  (native, $r:ty, $x:expr) => {
    Uint::wrap(($x)[0])
  };
  (array, $r:ty, $x:expr) => {
    Uint::wrap($x)
  };
  (heap, $r:ty, $x:expr) => {
    Uint::wrap(<$r as crate::width::UintCore>::from_inline(
      $x,
      Token::new(),
    ))
  };
}

macro_rules! place {
  (native) => {
    Work::Stack
  };
  (array) => {
    Token::with_heap(false).place()
  };
  (heap) => {
    Token::with_heap(true).place()
  };
}

macro_rules! parameters {
  ([$($generics:tt)*] $limb:ident, $layer:ident, $n:tt, $kind:ident, $inline:ty) => {
    impl<B: FitsBits<$inline>, $($generics)*> MontyParams<Uint<B, $inline>> {
      /// Compute parameters for an odd modulus, including one.
      ///
      /// # Panics
      ///
      /// Panics for zero or an even modulus. Use `checked_new` for external input.
      #[inline]
      #[track_caller]
      #[must_use]
      pub const fn new(modulus: Uint<B, $inline>) -> Self {
        match Self::checked_new(modulus) {
          Some(p) => p,
          None => panic!("Montgomery modulus must be odd"),
        }
      }

      /// Compute the parameters, returning `None` for an even modulus, including zero.
      #[must_use]
      pub const fn checked_new(modulus: Uint<B, $inline>) -> Option<Self> {
        match unsigned::$layer::monty_setup(lend!($kind, modulus), B::U32) {
          Some(setup) => Some(Self {
            modulus,
            one: store!($kind, $inline, setup.one),
            r2: store!($kind, $inline, setup.r2),
            neg_inv: setup.neg_inv as u128,
            len: setup.len,
          }),
          None => None,
        }
      }

      #[inline(always)]
      const fn ctx(&self) -> unsigned::$layer::MontyCtx<'_, $n> {
        // With a fixed loop bound the small products can keep their limbs in registers.
        let len = if const { B::U32 <= 1024 } {
          const { B::U32.div_ceil($limb::BITS) as usize }
        } else {
          self.len
        };
        unsigned::$layer::MontyCtx {
          modulus: lend!($kind, self.modulus),
          neg_inv: self.neg_inv as $limb,
          len,
          bits: B::U32,
        }
      }

      /// Reduce any integer of this width and enter Montgomery form.
      #[inline]
      #[must_use]
      pub const fn encode(&self, x: &Uint<B, $inline>) -> Monty<'_, Uint<B, $inline>> {
        let z = self.ctx().mul(lend!($kind, self.r2), lend!($kind, x));
        Monty { value: store!($kind, $inline, z), params: self }
      }

      /// The additive identity in this ring.
      #[inline]
      #[must_use]
      pub const fn zero(&self) -> Monty<'_, Uint<B, $inline>> {
        Monty { value: Uint::<B, $inline>::ZERO, params: self }
      }

      /// The multiplicative identity, equal to zero modulo one.
      #[inline]
      #[must_use]
      pub const fn one(&self) -> Monty<'_, Uint<B, $inline>> {
        Monty { value: self.one, params: self }
      }
    }
  };
}

macro_rules! stored {
  ($limb:ident) => {
    impl<B: FitsBits<[$limb; N]>, const N: usize> MontyParams<Uint<B, [$limb; N]>> {
      #[inline]
      fn stored<S>(&self, limbs: [$limb; N]) -> Monty<'_, Uint<B, S>, Uint<B, [$limb; N]>>
      where
        Uint<B, S>: ArrayInteger<Array = [$limb; N]>,
      {
        // Every caller supplies a reduced encoding for B bits.
        let value = match <Uint<B, S> as ArrayInteger>::checked_from_limbs(limbs) {
          Some(value) => value,
          None => unreachable!(),
        };
        Monty {
          value,
          params: self,
        }
      }

      /// Encode an integer in an array or heap storage with these same limbs. The result
      /// uses the input storage type and borrows these parameters.
      #[inline]
      #[must_use]
      pub fn encode_stored<S>(&self, x: &Uint<B, S>) -> Monty<'_, Uint<B, S>, Uint<B, [$limb; N]>>
      where
        Uint<B, S>: ArrayInteger<Array = [$limb; N]>,
      {
        self.stored(self.ctx().mul(&self.r2.repr, x.as_limbs()))
      }

      /// The additive identity in the chosen array or heap storage.
      #[inline]
      #[must_use]
      pub fn zero_stored<S>(&self) -> Monty<'_, Uint<B, S>, Uint<B, [$limb; N]>>
      where
        Uint<B, S>: ArrayInteger<Array = [$limb; N]>,
      {
        self.stored([0; N])
      }

      /// The multiplicative identity in the chosen array or heap storage.
      #[inline]
      #[must_use]
      pub fn one_stored<S>(&self) -> Monty<'_, Uint<B, S>, Uint<B, [$limb; N]>>
      where
        Uint<B, S>: ArrayInteger<Array = [$limb; N]>,
      {
        self.stored(self.one.repr)
      }
    }
  };
}

// Each binary entry checks the ring before taking any shortcut. Operators can use pointer
// identity. Const evaluation can compare only the modulus values.
macro_rules! checked {
  ([$($qual:tt)*] $op:ident, $checked:ident, $doc:literal) => {
    #[doc = $doc]
    #[inline]
    #[must_use]
    pub $($qual)* fn $checked(&self, rhs: &Self) -> Option<Self> {
      if self.matches(rhs) {
        Some(self.with_value(self.params.ctx().$op(self.limbs(), rhs.limbs())))
      } else {
        None
      }
    }
  };
}

macro_rules! binary {
  ([$($qual:tt)*] $op:ident, $doc:literal) => {
    #[doc = $doc]
    ///
    /// # Panics
    ///
    /// On `Monty`, panics if the moduli differ. On `ConstMonty` the type rules this out.
    #[inline]
    #[track_caller]
    #[must_use]
    pub $($qual)* fn $op(&self, rhs: &Self) -> Self {
      if !self.matches(rhs) {
        mismatch();
      }
      self.with_value(self.params().ctx().$op(self.limbs(), rhs.limbs()))
    }
  };
}

macro_rules! runtime_binary {
  ($op:ident) => {
    #[inline]
    #[track_caller]
    fn $op(&self, rhs: &Self) -> Self {
      if !self.same_ring(rhs) {
        mismatch();
      }
      self.with_value(self.params().ctx().$op(self.limbs(), rhs.limbs()))
    }
  };
}

macro_rules! const_or_stored {
  ([const] $inline:expr, $stored:expr) => {
    $inline
  };
  ([] $inline:expr, $stored:expr) => {
    $stored
  };
}

macro_rules! methods {
  ([$($qual:tt)*] $limb:ident, $layer:ident, $n:tt, $kind:ident, $storage:ty, $in:ident) => {
    #[inline(always)]
    $($qual)* fn limbs(&self) -> &[$limb; $n] {
      lend!($kind, self.value)
    }

    /// The ordinary representative from zero up to, but excluding, the modulus.
    #[inline]
    #[must_use]
    pub $($qual)* fn to_uint(&self) -> Uint<B, $storage> {
      store!($kind, $storage, self.params().ctx().decode(self.limbs()))
    }

    /// Whether this is the additive identity.
    #[inline]
    #[must_use]
    pub $($qual)* fn is_zero(&self) -> bool {
      unsigned::$layer::is_zero(self.limbs())
    }

    /// Whether this is the multiplicative identity, including zero modulo one.
    #[inline]
    #[must_use]
    pub $($qual)* fn is_one(&self) -> bool {
      unsigned::$layer::eq(self.limbs(), lend!($in, self.params().one))
    }

    binary!([$($qual)*] add, "The reduced sum.");
    binary!([$($qual)*] sub, "The reduced difference.");
    binary!([$($qual)*] mul, "The reduced product.");

    /// The additive inverse.
    #[inline]
    #[must_use]
    pub $($qual)* fn neg(&self) -> Self {
      self.with_value(self.params().ctx().sub(&[0; $n], self.limbs()))
    }

    /// The sum of this value with itself.
    #[inline]
    #[must_use]
    pub $($qual)* fn double(&self) -> Self {
      self.with_value(self.params().ctx().add(self.limbs(), self.limbs()))
    }

    /// The unique residue whose double is this value.
    #[inline]
    #[must_use]
    pub $($qual)* fn halve(&self) -> Self {
      self.with_value(self.params().ctx().halve(self.limbs()))
    }

    /// The square of this value.
    #[inline]
    #[must_use]
    pub $($qual)* fn square(&self) -> Self {
      const_or_stored!([$($qual)*]
        self.with_value(self.params().ctx().square(self.limbs())),
        MontyOps::square(self)
      )
    }

    /// The multiplicative inverse, or `None` for a nonunit. Modulo one returns `Some` of zero.
    #[must_use]
    pub $($qual)* fn inv(&self) -> Option<Self> {
      const_or_stored!([$($qual)*] {
        let p = self.params();
        let ctx = p.ctx();
        match unsigned::$layer::inv_mod(&ctx.decode(self.limbs()), ctx.modulus) {
          Some(Some(x)) => Some(self.with_value(ctx.mul(lend!($in, p.r2), &x))),
          _ => None,
        }
      }, MontyOps::inv(self))
    }

    /// Raise this value to a public unsigned exponent of any width by binary exponentiation.
    /// A zero exponent, including a zero-bit value, gives one.
    #[inline]
    #[must_use]
    pub fn pow<D: FitsBits<T>, T: UintRepr>(&self, exp: &Uint<D, T>) -> Self {
      let p = self.params();
      self.with_value(p.ctx().pow_at(
        self.limbs(),
        lend!($in, p.one),
        D::U32.div_ceil(64) as usize,
        |i| exp.repr.word(i, Token::new()),
        place!($kind),
      ))
    }

    /// Raise this value to a public exponent given as least-significant-first 64-bit words.
    /// An empty slice gives one. Leading zero words do not affect the value.
    #[must_use]
    pub $($qual)* fn pow_le_words(&self, exp: &[u64]) -> Self {
      const_or_stored!([$($qual)*] {
        let p = self.params();
        self.with_value(p.ctx().pow_words(self.limbs(), lend!($in, p.one), exp))
      }, MontyOps::pow_le_words(self, exp))
    }
  };
}

// Formatting decodes to the inline integer, so a heap value needs no result allocation.
macro_rules! runtime {
  ([$($generics:tt)*] $element:ty, $kind:ident, $storage:ty, $in:ident, $inline:ty,
   $layer:ident, $name:literal) => {
    impl<$($generics)*> fmt::Display for $element {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let raw = self.params().ctx().decode(self.limbs());
        let value: Uint<B, $inline> = store!($in, $inline, raw);
        let token = Token::with_heap(<$storage as crate::width::UintCore>::HEAP);
        crate::width::UintCore::fmt_decimal(&value.repr, f, token)
      }
    }

    impl<$($generics)*> fmt::Debug for $element {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct($name)
          .field("value", &format_args!("{}", self))
          .field("modulus", self.params().modulus())
          .finish()
      }
    }

    impl<$($generics)*> MontyOps for $element {
      type Integer = Uint<B, $storage>;

      #[inline]
      fn to_uint(&self) -> Self::Integer {
        Self::to_uint(self)
      }

      #[inline]
      fn is_zero(&self) -> bool {
        Self::is_zero(self)
      }

      #[inline]
      fn is_one(&self) -> bool {
        Self::is_one(self)
      }

      runtime_binary!(add);
      runtime_binary!(sub);
      runtime_binary!(mul);

      #[inline]
      fn neg(&self) -> Self {
        Self::neg(self)
      }

      #[inline]
      fn double(&self) -> Self {
        Self::double(self)
      }

      #[inline]
      fn halve(&self) -> Self {
        Self::halve(self)
      }

      #[inline]
      fn square(&self) -> Self {
        self.with_value(self.params().ctx().square_at(self.limbs(), place!($kind)))
      }

      #[inline]
      fn inv(&self) -> Option<Self> {
        let p = self.params();
        let ctx = p.ctx();
        let decoded = ctx.decode(self.limbs());
        let x = unsigned::$layer::inv_mod_at(&decoded, ctx.modulus, place!($kind))??;
        Some(self.with_value(ctx.mul(lend!($in, p.r2), &x)))
      }

      #[inline]
      fn pow<D: FitsBits<T>, T: UintRepr>(&self, exp: &Uint<D, T>) -> Self {
        Self::pow(self, exp)
      }

      #[inline]
      fn pow_le_words(&self, exp: &[u64]) -> Self {
        let p = self.params();
        self.with_value(p.ctx().pow_at(
          self.limbs(), lend!($in, p.one), exp.len(), |i| exp[i], place!($kind),
        ))
      }
    }
  };
}

macro_rules! identities {
  ([const] $inline:ty) => {
    /// The additive identity.
    pub const ZERO: Self = {
      let _ = Self::PARAMS;
      Self {
        value: Uint::<B, $inline>::ZERO,
        marker: PhantomData,
      }
    };

    /// The multiplicative identity, equal to zero modulo one.
    pub const ONE: Self = Self {
      value: Self::PARAMS.one,
      marker: PhantomData,
    };

    /// The additive identity.
    #[inline]
    #[must_use]
    pub const fn zero() -> Self {
      Self::ZERO
    }

    /// The multiplicative identity.
    #[inline]
    #[must_use]
    pub const fn one() -> Self {
      Self::ONE
    }
  };
  ([] $storage:ty) => {
    /// The additive identity.
    #[inline]
    #[must_use]
    pub fn zero() -> Self {
      let _ = Self::PARAMS;
      Self {
        value: Uint::wrap(<$storage as crate::width::UintCore>::zero(Token::new())),
        marker: PhantomData,
      }
    }

    /// The multiplicative identity.
    #[inline]
    #[must_use]
    pub fn one() -> Self {
      Self {
        value: store!(heap, $storage, Self::PARAMS.one.repr),
        marker: PhantomData,
      }
    }
  };
}

macro_rules! elements {
  ([$($generics:tt)*] [$($qual:tt)*] $limb:ident, $layer:ident, $n:tt,
    $in:ident, $inline:ty, $kind:ident, $storage:ty) => {
    impl<B: FitsBits<$inline>, $($generics)*> Monty<'_, Uint<B, $storage>, Uint<B, $inline>> {
      #[inline(always)]
      $($qual)* fn with_value(&self, z: [$limb; $n]) -> Self {
        Self { value: store!($kind, $storage, z), params: self.params }
      }

      #[inline]
      $($qual)* fn matches(&self, rhs: &Self) -> bool {
        const_or_stored!([$($qual)*]
          unsigned::$layer::eq(
            lend!($in, self.params.modulus),
            lend!($in, rhs.params.modulus),
          ),
          self.same_ring(rhs)
        )
      }

      checked!([$($qual)*] add, checked_add, "The sum, or `None` if the moduli differ.");
      checked!([$($qual)*] sub, checked_sub, "The difference, or `None` if the moduli differ.");
      checked!([$($qual)*] mul, checked_mul, "The product, or `None` if the moduli differ.");

      methods!([$($qual)*] $limb, $layer, $n, $kind, $storage, $in);
    }

    runtime!(
      [B: FitsBits<$inline>, $($generics)*]
      Monty<'_, Uint<B, $storage>, Uint<B, $inline>>,
      $kind, $storage, $in, $inline, $layer, "Monty"
    );

    impl<B: FitsBits<$inline> + 'static, M: MontyModulus<Uint<B, $inline>>, $($generics)*>
      ConstMonty<M, Uint<B, $storage>>
    {
      /// The parameters fixed by the modulus type.
      pub const PARAMS: &'static MontyParams<Uint<B, $inline>> = M::PARAMS;

      identities!([$($qual)*] $storage);

      /// Reduce any integer of this width and enter Montgomery form.
      #[inline]
      #[must_use]
      pub $($qual)* fn from_uint(x: &Uint<B, $storage>) -> Self {
        let p = Self::PARAMS;
        let z = p.ctx().mul(lend!($in, p.r2), lend!($kind, x));
        Self { value: store!($kind, $storage, z), marker: PhantomData }
      }

      #[inline(always)]
      const fn params(&self) -> &'static MontyParams<Uint<B, $inline>> {
        Self::PARAMS
      }

      #[inline(always)]
      $($qual)* fn with_value(&self, z: [$limb; $n]) -> Self {
        Self { value: store!($kind, $storage, z), marker: PhantomData }
      }

      #[inline]
      const fn matches(&self, _: &Self) -> bool {
        true
      }

      methods!([$($qual)*] $limb, $layer, $n, $kind, $storage, $in);
    }

    runtime!(
      [B: FitsBits<$inline> + 'static, M: MontyModulus<Uint<B, $inline>>, $($generics)*]
      ConstMonty<M, Uint<B, $storage>>, $kind, $storage, $in, $inline, $layer, "ConstMonty"
    );
  };
}

macro_rules! storages {
  ($limb:ident, $layer:ident) => {
    parameters!([] $limb, $layer, 1, native, $limb);
    parameters!([const N: usize] $limb, $layer, N, array, [$limb; N]);
    stored!($limb);

    elements!([] [const] $limb, $layer, 1, native, $limb, native, $limb);
    elements!([const N: usize] [const] $limb, $layer, N, array, [$limb; N], array, [$limb; N]);

    #[cfg(any(feature = "std", feature = "alloc"))]
    elements!(
      [const N: usize] [] $limb, $layer, N, array, [$limb; N], heap, std::boxed::Box<[$limb; N]>
    );
    #[cfg(any(feature = "std", feature = "alloc"))]
    elements!(
      [const N: usize] [] $limb, $layer, N, array, [$limb; N], heap, std::rc::Rc<[$limb; N]>
    );
    #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
    elements!(
      [const N: usize] [] $limb, $layer, N, array, [$limb; N], heap, std::sync::Arc<[$limb; N]>
    );
    #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
    elements!(
      [const N: usize] [] $limb, $layer, N, array, [$limb; N], heap, triomphe::Arc<[$limb; N]>
    );
  };
}

storages!(u8, b8);
storages!(u16, b16);
storages!(u32, b32);
storages!(u64, b64);
storages!(u128, b128);
