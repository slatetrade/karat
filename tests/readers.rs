//! Integration tests for borrowing readers: `Decimal::as_repr`, `FixedNonZero::as_integer`, and
//! `IntegerBytes::word`.

use core::{fmt::Debug, num::NonZero, ops::Deref};

use karat::{
  Decimal, Int, NonZeroInt, NonZeroUint, Scaled, Uint, i0, i7, i256,
  traits::{
    FixedDecimal, FixedInteger, FixedNonZero, IntegerBytes, IntegerOne, SignedFixedInteger,
  },
  typenum::{U7, U8, U9, U10, U18, U58, U60, U64, U65, U128, U200, U256},
  u0, u7, u320,
};

const CONST_DECIMAL_REPR: i64 = *Decimal::<U10, U8>::ONE.as_repr();
const CONST_U7_WORD_0: u64 = u7::MAX.word(0);
const CONST_I7_WORD_MAX: u64 = i7::new(-1).word(usize::MAX);
const CONST_U200_WORD_3: u64 = Uint::<U200, [u8; 25]>::MAX.word(3);

fn check_as_repr<D: FixedDecimal>(value: &D)
where
  D::Repr: PartialEq + Debug,
{
  assert_eq!(value.as_repr(), &value.clone().into_repr());
}

/// Generic helper with the single bound `N: FixedNonZero`.
fn borrow_integer<N: FixedNonZero>(value: &N) -> impl Deref<Target = N::Integer> {
  value.as_integer()
}

/// Derives the 64-bit word at `index` from `copy_le_bytes_to` by hand, extending with `0x00` for
/// unsigned or non-negative values and `0xff` for negative signed values beyond `BYTES`.
fn expected_word_from_bytes<T: FixedInteger + IntegerBytes>(value: &T, index: usize) -> u64 {
  let mut buf = [0u8; 64];
  let len = value.copy_le_bytes_to(&mut buf);
  assert_eq!(len, T::BYTES);
  let fill = if T::SIGNED && len > 0 && (buf[len - 1] & 0x80) != 0 {
    0xff
  } else {
    0x00
  };
  let mut word_bytes = [fill; 8];
  if let Some(base) = index.checked_mul(8) {
    for (k, slot) in word_bytes.iter_mut().enumerate() {
      if let Some(byte) = base.checked_add(k).and_then(|pos| buf[..len].get(pos)) {
        *slot = *byte;
      }
    }
  }
  u64::from_le_bytes(word_bytes)
}

fn check_words_of<T: FixedInteger + IntegerBytes>(value: &T) {
  let word_count = T::BYTES.div_ceil(8);
  for index in 0..word_count + 2 {
    assert_eq!(
      IntegerBytes::word(value, index),
      expected_word_from_bytes(value, index),
      "word({index}) mismatch for {value:?}"
    );
  }
  assert_eq!(
    IntegerBytes::word(value, usize::MAX),
    expected_word_from_bytes(value, usize::MAX),
    "word(usize::MAX) mismatch for {value:?}"
  );
}

fn check_unsigned_words<T: FixedInteger + IntegerOne + IntegerBytes>() {
  for value in [T::zero(), T::one(), T::min_value(), T::max_value()] {
    check_words_of(&value);
  }
}

fn check_signed_words<T: FixedInteger + IntegerOne + SignedFixedInteger + IntegerBytes>() {
  let neg_one = -T::one();
  for value in [T::zero(), T::one(), T::min_value(), T::max_value(), neg_one] {
    check_words_of(&value);
  }
}

#[test]
fn as_repr_inline_and_scaled() {
  type Price = Decimal<U10, U8>;
  let pos: Price = "64250.5".parse().unwrap();
  let neg: Price = "-64250.5".parse().unwrap();
  assert_eq!(*pos.as_repr(), pos.into_repr());
  assert_eq!(*neg.as_repr(), neg.into_repr());
  check_as_repr(&pos);
  check_as_repr(&neg);
  assert_eq!(CONST_DECIMAL_REPR, 100_000_000);

  type Volume = Decimal<U10, U9, u64>;
  let vol: Volume = "12.345".parse().unwrap();
  assert_eq!(*vol.as_repr(), vol.into_repr());
  check_as_repr(&vol);

  type Wide = Decimal<U58, U18, i256>;
  let wide_pos: Wide = "1234567890.12345".parse().unwrap();
  let wide_neg: Wide = "-1234567890.12345".parse().unwrap();
  assert_eq!(*wide_pos.as_repr(), wide_pos.into_repr());
  assert_eq!(*wide_neg.as_repr(), wide_neg.into_repr());
  check_as_repr(&wide_pos);
  check_as_repr(&wide_neg);

  type Token = Decimal<U60, U18, u320>;
  let token: Token = "1.5".parse().unwrap();
  assert_eq!(*token.as_repr(), token.into_repr());
  check_as_repr(&token);

  let scaled_neg: Scaled<Price> = "-12.3400".parse().unwrap();
  check_as_repr(&scaled_neg);
  assert!(core::ptr::eq(
    FixedDecimal::as_repr(&scaled_neg),
    scaled_neg.value().as_repr()
  ));

  let scaled_wide: Scaled<Wide> = "-99.0500".parse().unwrap();
  check_as_repr(&scaled_wide);
  assert!(core::ptr::eq(
    FixedDecimal::as_repr(&scaled_wide),
    scaled_wide.value().as_repr()
  ));
}

#[test]
fn as_integer_inline() {
  let nu7 = NonZeroUint::<U7>::new(u7::new(42)).unwrap();
  let ni7 = NonZeroInt::<U7>::new(i7::new(-42)).unwrap();
  let nu64 = NonZeroUint::<U64>::new(Uint::<U64>::new(0xdead_beef)).unwrap();
  let ni128 = NonZeroInt::<U128>::new(Int::<U128>::new(-123_456_789)).unwrap();
  let std_u = NonZero::<u64>::new(7).unwrap();
  let std_i = NonZero::<i8>::new(-7).unwrap();

  assert_eq!(&*borrow_integer(&nu7), &FixedNonZero::get(nu7));
  assert_eq!(&*borrow_integer(&ni7), &FixedNonZero::get(ni7));
  assert_eq!(&*borrow_integer(&nu64), &FixedNonZero::get(nu64));
  assert_eq!(&*borrow_integer(&ni128), &FixedNonZero::get(ni128));
  assert_eq!(&*borrow_integer(&std_u), &FixedNonZero::get(std_u));
  assert_eq!(&*borrow_integer(&std_i), &FixedNonZero::get(std_i));

  let au =
    NonZeroUint::<U256, [u64; 4]>::new(Uint::<U256, [u64; 4]>::from_limbs([1, 2, 3, 4])).unwrap();
  let ai =
    NonZeroInt::<U256, [u64; 4]>::new(Int::<U256, [u64; 4]>::from_limbs([1, 2, 3, u64::MAX]))
      .unwrap();
  assert_eq!(&*borrow_integer(&au), &FixedNonZero::get(au));
  assert_eq!(&*borrow_integer(&ai), &FixedNonZero::get(ai));
  assert!(core::ptr::eq(&*borrow_integer(&au), &*borrow_integer(&au)));
  assert!(core::ptr::eq(&*borrow_integer(&ai), &*borrow_integer(&ai)));
}

#[test]
fn word_inline_and_native() {
  assert_eq!(CONST_U7_WORD_0, 0x7f);
  assert_eq!(CONST_I7_WORD_MAX, u64::MAX);
  assert_eq!(CONST_U200_WORD_3, 0xff);

  check_unsigned_words::<u7>();
  check_signed_words::<i7>();
  check_unsigned_words::<Uint<U65>>();
  check_signed_words::<Int<U65>>();
  check_unsigned_words::<Uint<U200, [u8; 25]>>();
  check_signed_words::<Int<U200, [u8; 25]>>();
  check_unsigned_words::<Uint<U200, [u64; 4]>>();
  check_signed_words::<Int<U200, [u64; 4]>>();
  check_unsigned_words::<Uint<U256, [u128; 2]>>();
  check_signed_words::<Int<U256, [u128; 2]>>();
  check_unsigned_words::<u8>();
  check_signed_words::<i8>();
  check_signed_words::<i128>();

  check_words_of(&u0::ZERO);
  check_words_of(&i0::ZERO);

  let patterned_bytes = Uint::<U200, [u8; 25]>::from_le_bytes(core::array::from_fn(|i| {
    (i as u8).wrapping_mul(11).wrapping_add(1)
  }));
  check_words_of(&patterned_bytes);
  for index in 0..6 {
    assert_eq!(
      patterned_bytes.word(index),
      IntegerBytes::word(&patterned_bytes, index)
    );
  }
  assert_eq!(patterned_bytes.word(usize::MAX), 0);

  let patterned_u256 = Uint::<U256, [u128; 2]>::from_limbs([
    0x0123_4567_89ab_cdef_fedc_ba98_7654_3210,
    0x1122_3344_5566_7788_99aa_bbcc_ddee_ff00,
  ]);
  check_words_of(&patterned_u256);
  assert_eq!(patterned_u256.word(0), 0xfedc_ba98_7654_3210);
  assert_eq!(patterned_u256.word(1), 0x0123_4567_89ab_cdef);
  assert_eq!(patterned_u256.word(2), 0x99aa_bbcc_ddee_ff00);
  assert_eq!(patterned_u256.word(3), 0x1122_3344_5566_7788);
  assert_eq!(patterned_u256.word(4), 0);
  assert_eq!(patterned_u256.word(usize::MAX), 0);

  let patterned_i256 = Int::<U256, [u128; 2]>::from_limbs([
    0x0123_4567_89ab_cdef_fedc_ba98_7654_3210,
    0x9122_3344_5566_7788_99aa_bbcc_ddee_ff00,
  ]);
  check_words_of(&patterned_i256);
  assert_eq!(patterned_i256.word(4), u64::MAX);
  assert_eq!(patterned_i256.word(usize::MAX), u64::MAX);
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod heap {
  use std::rc::Rc;

  use karat::{
    Decimal, Int, NonZeroInt, NonZeroUint, Scaled, Uint,
    traits::{ArrayInteger, FixedDecimal, FixedNonZero, FromLimbs, IntegerBytes},
    typenum::{U18, U58, U256},
  };

  use super::{
    borrow_integer, check_as_repr, check_signed_words, check_unsigned_words, check_words_of,
  };

  #[test]
  fn as_repr_boxed() {
    type BoxedDec = Decimal<U58, U18, Int<U256, Box<[u64; 4]>>>;
    let pos: BoxedDec = "12345.6789".parse().unwrap();
    let neg: BoxedDec = "-98765.4321".parse().unwrap();
    assert_eq!(pos.as_repr(), &pos.clone().into_repr());
    assert_eq!(neg.as_repr(), &neg.clone().into_repr());
    check_as_repr(&pos);
    check_as_repr(&neg);
    assert!(core::ptr::eq(pos.as_repr(), pos.as_repr()));
    assert!(core::ptr::eq(FixedDecimal::as_repr(&pos), pos.as_repr()));
    assert!(core::ptr::eq(
      ArrayInteger::as_limbs(pos.as_repr()),
      ArrayInteger::as_limbs(pos.as_repr()),
    ));
    assert!(core::ptr::eq(neg.as_repr(), neg.as_repr()));

    let scaled: Scaled<BoxedDec> = "-42.1000".parse().unwrap();
    check_as_repr(&scaled);
    assert!(core::ptr::eq(
      FixedDecimal::as_repr(&scaled),
      FixedDecimal::as_repr(&scaled),
    ));
    assert!(core::ptr::eq(
      FixedDecimal::as_repr(&scaled),
      scaled.value().as_repr(),
    ));
  }

  #[test]
  fn as_integer_heap() {
    type BoxUint = Uint<U256, Box<[u64; 4]>>;
    type BoxInt = Int<U256, Box<[u64; 4]>>;
    type BoxNzUint = NonZeroUint<U256, Box<[u64; 4]>>;
    type BoxNzInt = NonZeroInt<U256, Box<[u64; 4]>>;

    let bu: BoxNzUint =
      FixedNonZero::new(<BoxUint as FromLimbs>::from_limbs([1, 2, 3, 4])).unwrap();
    let bi: BoxNzInt =
      FixedNonZero::new(<BoxInt as FromLimbs>::from_limbs([1, 2, 3, u64::MAX])).unwrap();
    assert_eq!(&*borrow_integer(&bu), &FixedNonZero::get(bu.clone()));
    assert_eq!(&*borrow_integer(&bi), &FixedNonZero::get(bi.clone()));
    assert!(core::ptr::eq(&*borrow_integer(&bu), &*borrow_integer(&bu)));
    assert!(core::ptr::eq(&*borrow_integer(&bi), &*borrow_integer(&bi)));
    assert!(core::ptr::eq(
      ArrayInteger::as_limbs(&*borrow_integer(&bu)),
      ArrayInteger::as_limbs(&*borrow_integer(&bu)),
    ));

    type RcUint = Uint<U256, Rc<[u64; 4]>>;
    type RcInt = Int<U256, Rc<[u64; 4]>>;
    type RcNzUint = NonZeroUint<U256, Rc<[u64; 4]>>;
    type RcNzInt = NonZeroInt<U256, Rc<[u64; 4]>>;

    let ru: RcNzUint = FixedNonZero::new(<RcUint as FromLimbs>::from_limbs([5, 6, 7, 8])).unwrap();
    let ri: RcNzInt =
      FixedNonZero::new(<RcInt as FromLimbs>::from_limbs([5, 6, 7, u64::MAX])).unwrap();
    assert_eq!(&*borrow_integer(&ru), &FixedNonZero::get(ru.clone()));
    assert_eq!(&*borrow_integer(&ri), &FixedNonZero::get(ri.clone()));
    assert!(core::ptr::eq(&*borrow_integer(&ru), &*borrow_integer(&ru)));
    assert!(core::ptr::eq(&*borrow_integer(&ri), &*borrow_integer(&ri)));
    assert!(core::ptr::eq(
      ArrayInteger::as_limbs(&*borrow_integer(&ru)),
      ArrayInteger::as_limbs(&*borrow_integer(&ru)),
    ));
  }

  #[test]
  fn word_boxed() {
    check_unsigned_words::<Uint<U256, Box<[u64; 4]>>>();
    check_signed_words::<Int<U256, Box<[u64; 4]>>>();

    let bu = <Uint<U256, Box<[u64; 4]>> as FromLimbs>::from_limbs([0x11, 0x22, 0x33, 0x44]);
    check_words_of(&bu);

    let bi = <Int<U256, Box<[u64; 4]>> as FromLimbs>::from_limbs([
      0x11,
      0x22,
      0x33,
      0x8000_0000_0000_0044,
    ]);
    check_words_of(&bi);
    assert_eq!(IntegerBytes::word(&bi, 4), u64::MAX);
    assert_eq!(IntegerBytes::word(&bi, usize::MAX), u64::MAX);
  }
}
