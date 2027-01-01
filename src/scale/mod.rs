//! SCALE (`parity-scale-codec` 3, `no_std` + `alloc`) implementations for karat's types.
//!
//! Fixed storages share the exact wire layout and validity checks of Borsh (the size of an
//! integer is its wire width, whereas a fixed decimal uses the full width of its coefficient).
//! `GrowableDecimal` encodes as SCALE's `(bool, Vec<u8>, i32)` (`sign: u8`, `Compact<u32>`
//! magnitude length, minimal little-endian magnitude bytes, `scale: i32` little-endian),
//! differing from Borsh in the length prefix alone. For [`DynamicDecimal`](crate::DynamicDecimal),
//! one `(coefficient, scale)` pair has one encoding, whereas equal numeric values can have
//! different bytes (`1.5` and `1.50`): call
//! [`normalize()`](crate::traits::VariableScale::normalize) before bytes are hashed, signed, or
//! compared.

use parity_scale_codec::{
  Decode, DecodeWithMemTracking, Encode, EncodeLike, Error, Input, MaxEncodedLen, Output,
};

use crate::{
  BytesRepr, Decimal, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedHash, Int, IntRepr, Layout,
  NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr, Rounded, RoundingMode, Saturating,
  Scaled, Storage, Uint, UintRepr, Wrapping,
  bytes::repr::{BytesCore, sets_unused_bits},
  integer::{Parts, byte_count},
  layout::{InlineCore, Token},
  width::{IntCore, UintCore},
};

pub(crate) mod dynamic;

// Validate first, then charge the result before constructing it. Balance a successful descent
// even when the input refuses the allocation.
fn store<T>(
  input: &mut impl Input,
  heap_bytes: Option<usize>,
  build: impl FnOnce() -> T,
) -> Result<T, Error> {
  let Some(bytes) = heap_bytes else {
    return Ok(build());
  };
  input.descend_ref()?;
  let result = input.on_before_alloc_mem(bytes).map(|()| build());
  input.ascend_ref();
  result
}

trait Wire: Sized {
  const LEN: usize;

  fn with_bytes<T>(&self, f: impl FnOnce(&[u8]) -> T) -> T;
  fn read(input: &mut impl Input) -> Result<Self, Error>;

  fn write(&self, out: &mut (impl Output + ?Sized)) {
    self.with_bytes(|bytes| out.write(bytes));
  }
}

// Keep the four size queries tied to the wire width. TYPE_INFO must stay Unknown, even for
// native widths: bulk decoding must never reinterpret unchecked bytes as a karat value.
macro_rules! codec {
  ($([$($param:ident),*] $ty:ty $(where [$($bounds:tt)+])?),+ $(,)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "parity-scale-codec")))]
    impl<$($param),*> Encode for $ty $(where $($bounds)+)? {
      fn size_hint(&self) -> usize {
        Self::LEN
      }

      fn encoded_size(&self) -> usize {
        Self::LEN
      }

      fn encode_to<O: Output + ?Sized>(&self, out: &mut O) {
        self.write(out);
      }

      fn using_encoded<T, Func: FnOnce(&[u8]) -> T>(&self, f: Func) -> T {
        self.with_bytes(f)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "parity-scale-codec")))]
    impl<$($param),*> EncodeLike for $ty $(where $($bounds)+)? {}

    #[cfg_attr(docsrs, doc(cfg(feature = "parity-scale-codec")))]
    impl<$($param),*> MaxEncodedLen for $ty $(where $($bounds)+)? {
      fn max_encoded_len() -> usize {
        Self::LEN
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "parity-scale-codec")))]
    impl<$($param),*> Decode for $ty $(where $($bounds)+)? {
      fn decode<D: Input>(input: &mut D) -> Result<Self, Error> {
        Self::read(input)
      }

      fn encoded_fixed_size() -> Option<usize> {
        Some(Self::LEN)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "parity-scale-codec")))]
    impl<$($param),*> DecodeWithMemTracking for $ty $(where $($bounds)+)? {}
  )+};
}

codec!(
  [B, R] Uint<B, R> where [B: FitsBits<R>, R: UintRepr],
  [B, R] Int<B, R> where [B: FitsBits<R>, R: IntRepr],
  [B, R] NonZeroUint<B, R> where [B: FitsBits<R::Integer>, R: NonZeroUintRepr],
  [B, R] NonZeroInt<B, R> where [B: FitsBits<R::Integer>, R: NonZeroIntRepr],
  [B, R] FixedBits<B, R> where [B: FitsBits<R>, R: UintRepr],
  [B, R] FixedBytes<B, R> where [B: FitsBytes<R>, R: BytesRepr],
  [B, R] FixedHash<B, R> where [B: FitsBytes<R>, R: BytesRepr],
  [I, F, R] Decimal<I, F, R> where [R: Storage, (I, F): Layout<R>],
  [I, F, R] Scaled<Decimal<I, F, R>> where [R: Storage, (I, F): Layout<R>],
  [] RoundingMode,
);

const CHUNK: usize = 256;

fn stream(out: &mut (impl Output + ?Sized), len: usize, byte_at: impl Fn(usize) -> u8) {
  let mut buf = [0; CHUNK];
  let mut offset = 0;
  while offset < len {
    let count = (len - offset).min(CHUNK);
    for (i, byte) in buf[..count].iter_mut().enumerate() {
      *byte = byte_at(offset + i);
    }
    out.write(&buf[..count]);
    offset += count;
  }
}

macro_rules! integers {
  ($int:ident, $repr:ident, $core:ident, $buffer:ty, $nz:ident, $nz_repr:ident, $read:ident) => {
    fn $read<B: FitsBits<R>, R: $repr>(
      input: &mut impl Input,
      nonzero: bool,
    ) -> Result<$int<B, R>, Error> {
      let inline = <$buffer as UintCore>::with_byte_buffer(
        B::U32,
        |bytes| {
          input.read(bytes)?;
          let value = <R::Inline as $core>::checked_read_bytes(bytes, false, B::U32, Token::new())
            .ok_or("non-canonical high bits")?;
          if nonzero && <R::Inline as $core>::is_zero(&value, Token::new()) {
            return Err(Error::from("zero for non-zero integer"));
          }
          Ok(value)
        },
        Token::new(),
      )?;
      store(input, R::HEAP_BYTES, || {
        $int::wrap(R::from_inline(&inline, Token::new()))
      })
    }

    impl<B: FitsBits<R>, R: $repr> Wire for $int<B, R> {
      const LEN: usize = byte_count(B::U32);

      fn with_bytes<T>(&self, f: impl FnOnce(&[u8]) -> T) -> T {
        <$buffer as UintCore>::with_byte_buffer(
          B::U32,
          |bytes| {
            self.repr.write_bytes(bytes, false, Token::new());
            f(bytes)
          },
          Token::new(),
        )
      }

      fn write(&self, out: &mut (impl Output + ?Sized)) {
        stream(out, Self::LEN, |i| self.repr.byte_at(i, Token::new()));
      }

      fn read(input: &mut impl Input) -> Result<Self, Error> {
        $read(input, false)
      }
    }

    impl<B: FitsBits<R::Integer>, R: $nz_repr> Wire for $nz<B, R> {
      const LEN: usize = byte_count(B::U32);

      fn with_bytes<T>(&self, f: impl FnOnce(&[u8]) -> T) -> T {
        self.integer().with_bytes(f)
      }

      fn write(&self, out: &mut (impl Output + ?Sized)) {
        self.integer().write(out);
      }

      fn read(input: &mut impl Input) -> Result<Self, Error> {
        $read::<B, R::Integer>(input, true).map(Self::known)
      }
    }
  };
}

integers!(
  Uint,
  UintRepr,
  UintCore,
  R,
  NonZeroUint,
  NonZeroUintRepr,
  read_uint
);
integers!(
  Int,
  IntRepr,
  IntCore,
  R::Unsigned,
  NonZeroInt,
  NonZeroIntRepr,
  read_int
);

impl<B: FitsBits<R>, R: UintRepr> Wire for FixedBits<B, R> {
  const LEN: usize = byte_count(B::U32);

  fn with_bytes<T>(&self, f: impl FnOnce(&[u8]) -> T) -> T {
    self.as_uint().with_bytes(f)
  }

  fn write(&self, out: &mut (impl Output + ?Sized)) {
    self.as_uint().write(out);
  }

  fn read(input: &mut impl Input) -> Result<Self, Error> {
    Uint::<B, R>::read(input).map(Self::from_uint)
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> Wire for FixedBytes<B, R> {
  const LEN: usize = byte_count(B::U32);

  fn with_bytes<T>(&self, f: impl FnOnce(&[u8]) -> T) -> T {
    self.repr.with_be_bytes(B::U32, f, Token::new())
  }

  fn read(input: &mut impl Input) -> Result<Self, Error> {
    let inline = <R::Inline as BytesCore>::try_from_be_bytes_with(
      B::U32,
      |bytes| {
        input.read(bytes)?;
        if sets_unused_bits(bytes, B::U32) {
          return Err(Error::from("non-canonical high bits"));
        }
        Ok(())
      },
      Token::new(),
    )?;
    store(input, R::HEAP_BYTES, || {
      Self::wrap(R::from_inline(&inline, Token::new()))
    })
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> Wire for FixedHash<B, R> {
  const LEN: usize = byte_count(B::U32);

  fn with_bytes<T>(&self, f: impl FnOnce(&[u8]) -> T) -> T {
    self.bytes.with_bytes(f)
  }

  fn read(input: &mut impl Input) -> Result<Self, Error> {
    FixedBytes::<B, R>::read(input).map(Self::from_fixed_bytes)
  }
}

fn coefficient<I, F, R>(input: &mut impl Input) -> Result<R::Inline, Error>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let coeff = <R::Inline as InlineCore>::scale_decode(input, Token::new())?;
  if !coeff.within_layout::<(I, F), R>(Token::new()) {
    return Err("decimal coefficient out of range".into());
  }
  Ok(coeff)
}

impl<I, F, R> Wire for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  // Every inline coefficient is native or an integer that fills its array of u64 limbs.
  const LEN: usize = size_of::<R::Inline>();

  fn with_bytes<T>(&self, f: impl FnOnce(&[u8]) -> T) -> T {
    self
      .repr
      .twin(Token::new())
      .scale_with_bytes(f, Token::new())
  }

  fn read(input: &mut impl Input) -> Result<Self, Error> {
    let coeff = coefficient::<I, F, R>(input)?;
    store(input, R::HEAP_BYTES, || {
      Self::from_coeff(R::from_twin(coeff, Token::new()))
    })
  }
}

impl<I, F, R> Wire for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  const LEN: usize = size_of::<R::Inline>() + 2;

  fn with_bytes<T>(&self, f: impl FnOnce(&[u8]) -> T) -> T {
    // A sealed decimal storage holds at most 1024 bits, followed here by a u16.
    const CAPACITY: usize = 128 + 2;
    const { assert!(Self::LEN <= CAPACITY) };
    let mut buf = [0; CAPACITY];
    let (value, scale) = buf[..Self::LEN].split_at_mut(Self::LEN - 2);
    self
      .value()
      .with_bytes(|bytes| value.copy_from_slice(bytes));
    scale.copy_from_slice(&self.scale().to_le_bytes());
    f(&buf[..Self::LEN])
  }

  fn read(input: &mut impl Input) -> Result<Self, Error> {
    let coeff = coefficient::<I, F, R>(input)?;
    let scale = u16::decode(input)?;
    store(input, R::HEAP_BYTES, || {
      Self::new(
        Decimal::from_coeff(R::from_twin(coeff, Token::new())),
        scale,
      )
    })
  }
}

impl Wire for RoundingMode {
  const LEN: usize = 1;

  fn with_bytes<T>(&self, f: impl FnOnce(&[u8]) -> T) -> T {
    f(&[match self {
      Self::Up => 0,
      Self::Down => 1,
      Self::Ceiling => 2,
      Self::Floor => 3,
      Self::HalfUp => 4,
      Self::HalfDown => 5,
      Self::HalfEven => 6,
      Self::Up05 => 7,
    }])
  }

  fn read(input: &mut impl Input) -> Result<Self, Error> {
    match input.read_byte()? {
      0 => Ok(Self::Up),
      1 => Ok(Self::Down),
      2 => Ok(Self::Ceiling),
      3 => Ok(Self::Floor),
      4 => Ok(Self::HalfUp),
      5 => Ok(Self::HalfDown),
      6 => Ok(Self::HalfEven),
      7 => Ok(Self::Up05),
      _ => Err("invalid rounding mode tag".into()),
    }
  }
}

macro_rules! transparent {
  ($name:ident<$inner:ident $(, $policy:ident)?>, $field:ident, $wrap:expr) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "parity-scale-codec")))]
    impl<$inner: Encode, $($policy)?> Encode for $name<$inner $(, $policy)?> {
      fn size_hint(&self) -> usize {
        self.$field().size_hint()
      }

      fn encoded_size(&self) -> usize {
        self.$field().encoded_size()
      }

      fn encode_to<O: Output + ?Sized>(&self, out: &mut O) {
        self.$field().encode_to(out);
      }

      fn using_encoded<T, F: FnOnce(&[u8]) -> T>(&self, f: F) -> T {
        self.$field().using_encoded(f)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "parity-scale-codec")))]
    impl<$inner: Encode, $($policy)?> EncodeLike for $name<$inner $(, $policy)?> {}

    #[cfg_attr(docsrs, doc(cfg(feature = "parity-scale-codec")))]
    impl<$inner: MaxEncodedLen, $($policy)?> MaxEncodedLen for $name<$inner $(, $policy)?> {
      fn max_encoded_len() -> usize {
        $inner::max_encoded_len()
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "parity-scale-codec")))]
    impl<$inner: Decode, $($policy)?> Decode for $name<$inner $(, $policy)?> {
      fn decode<D: Input>(input: &mut D) -> Result<Self, Error> {
        $inner::decode(input).map($wrap)
      }

      fn encoded_fixed_size() -> Option<usize> {
        $inner::encoded_fixed_size()
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "parity-scale-codec")))]
    impl<$inner: DecodeWithMemTracking, $($policy)?> DecodeWithMemTracking
      for $name<$inner $(, $policy)?> {}
  };
}

transparent!(Rounded<V, P>, as_inner, Self::new);
transparent!(Wrapping<V>, as_ref, Self);
transparent!(Saturating<V>, as_ref, Self);

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests;
