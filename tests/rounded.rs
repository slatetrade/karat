//! Integration tests for `Rounded<D, P>` and `RoundingPolicy`.

use core::{
  borrow::{Borrow, BorrowMut},
  hash::{Hash, Hasher},
  mem::{align_of, size_of},
};
use std::collections::hash_map::DefaultHasher;

use karat::{
  Ceiling, Decimal, Down, Floor, HalfDown, HalfEven, HalfUp, Rounded, RoundingMode, Scaled, Up,
  Up05, dec, i1024,
  rounding::{
    Ceiling as ModCeiling, Down as ModDown, Floor as ModFloor, HalfDown as ModHalfDown,
    HalfEven as ModHalfEven, HalfUp as ModHalfUp, RoundingPolicy as ModRoundingPolicy, Up as ModUp,
    Up05 as ModUp05,
  },
  traits::RoundingPolicy,
  typenum::{U0, U2, U4, U8, U10, U20, U56, U100, U207, U208},
  u256, u1024,
};

#[test]
fn policy_modes_and_layout() {
  assert_eq!(<Up as RoundingPolicy>::MODE, RoundingMode::Up);
  assert_eq!(<Down as RoundingPolicy>::MODE, RoundingMode::Down);
  assert_eq!(<Ceiling as RoundingPolicy>::MODE, RoundingMode::Ceiling);
  assert_eq!(<Floor as RoundingPolicy>::MODE, RoundingMode::Floor);
  assert_eq!(<HalfUp as RoundingPolicy>::MODE, RoundingMode::HalfUp);
  assert_eq!(<HalfDown as RoundingPolicy>::MODE, RoundingMode::HalfDown);
  assert_eq!(<HalfEven as RoundingPolicy>::MODE, RoundingMode::HalfEven);
  assert_eq!(<Up05 as RoundingPolicy>::MODE, RoundingMode::Up05);

  assert_eq!(<ModUp as ModRoundingPolicy>::MODE, RoundingMode::Up);
  assert_eq!(<ModDown as ModRoundingPolicy>::MODE, RoundingMode::Down);
  assert_eq!(
    <ModCeiling as ModRoundingPolicy>::MODE,
    RoundingMode::Ceiling
  );
  assert_eq!(<ModFloor as ModRoundingPolicy>::MODE, RoundingMode::Floor);
  assert_eq!(<ModHalfUp as ModRoundingPolicy>::MODE, RoundingMode::HalfUp);
  assert_eq!(
    <ModHalfDown as ModRoundingPolicy>::MODE,
    RoundingMode::HalfDown
  );
  assert_eq!(
    <ModHalfEven as ModRoundingPolicy>::MODE,
    RoundingMode::HalfEven
  );
  assert_eq!(<ModUp05 as ModRoundingPolicy>::MODE, RoundingMode::Up05);

  type Price = Decimal<U10, U8>;
  assert_eq!(Rounded::<Price, HalfEven>::mode(), RoundingMode::HalfEven);
  assert_eq!(size_of::<Rounded<Price, HalfEven>>(), size_of::<Price>());
  assert_eq!(align_of::<Rounded<Price, HalfEven>>(), align_of::<Price>());

  type ScaledPrice = Scaled<Price>;
  assert_eq!(
    size_of::<Rounded<ScaledPrice, HalfEven>>(),
    size_of::<ScaledPrice>()
  );
  assert_eq!(
    align_of::<Rounded<ScaledPrice, HalfEven>>(),
    align_of::<ScaledPrice>()
  );

  // Struct has no trait bounds: can wrap an arbitrary non-decimal type.
  #[derive(Debug, PartialEq)]
  struct Bare(u32);
  let w: Rounded<Bare, ()> = Rounded::new(Bare(7));
  assert_eq!(w.as_inner(), &Bare(7));
  assert_eq!(w.into_inner(), Bare(7));
}

#[test]
fn standard_traits_and_accessors() {
  type Cents = Decimal<U10, U2>;
  type R = Rounded<Cents, HalfEven>;

  let mut r: R = "12.34".parse().unwrap();
  assert_eq!(*r.as_inner(), dec!(12.34 as Cents));
  assert_eq!(<R as Borrow<Cents>>::borrow(&r), &dec!(12.34 as Cents));
  assert_eq!(r.as_ref(), &dec!(12.34 as Cents));
  *r.as_inner_mut() = dec!(56.78);
  assert_eq!(r, R::from(dec!(56.78 as Cents)));
  *<R as BorrowMut<Cents>>::borrow_mut(&mut r) = dec!(-1.50);
  assert_eq!(r.to_string(), "-1.5");
  assert_eq!(format!("{r:?}"), "-1.5");
  assert_eq!(format!("{r:e}"), "-1.5e0");
  assert_eq!(format!("{r:E}"), "-1.5E0");
  *r.as_mut() = dec!(2.50);
  let unwrapped: Cents = r.into();
  assert_eq!(unwrapped, dec!(2.50));
  assert_eq!(R::default(), R::new(Cents::ZERO));

  // Hash matches inner value (Borrow contract).
  let mut h1 = DefaultHasher::new();
  let mut h2 = DefaultHasher::new();
  r.hash(&mut h1);
  r.as_inner().hash(&mut h2);
  assert_eq!(h1.finish(), h2.finish());

  // Ord matches inner value.
  let a = R::new(dec!(-1.00));
  let b = R::new(dec!(2.00));
  assert!(a < b);

  // Scaled From roundtrip.
  let s: Scaled<Cents> = "1.50".parse().unwrap();
  let rs: Rounded<Scaled<Cents>, HalfUp> = Rounded::from(s);
  let back: Scaled<Cents> = rs.into();
  assert_eq!(back, s);
  assert_eq!(back.scale(), 2);
}

#[test]
fn rounding_modes_mul_and_div() {
  type D = Decimal<U10, U2>;
  // 1.25 * 2.50 = 3.125 (exact half tie, truncated 3.12 -> even, last digit 2)
  let a: D = dec!(1.25);
  let b: D = dec!(2.50);
  assert_eq!(
    (Rounded::<D, Up>::new(a) * Rounded::new(b)).to_string(),
    "3.13"
  );
  assert_eq!(
    (Rounded::<D, Down>::new(a) * Rounded::new(b)).to_string(),
    "3.12"
  );
  assert_eq!(
    (Rounded::<D, Ceiling>::new(a) * Rounded::new(b)).to_string(),
    "3.13"
  );
  assert_eq!(
    (Rounded::<D, Floor>::new(a) * Rounded::new(b)).to_string(),
    "3.12"
  );
  assert_eq!(
    (Rounded::<D, HalfUp>::new(a) * Rounded::new(b)).to_string(),
    "3.13"
  );
  assert_eq!(
    (Rounded::<D, HalfDown>::new(a) * Rounded::new(b)).to_string(),
    "3.12"
  );
  assert_eq!(
    (Rounded::<D, HalfEven>::new(a) * Rounded::new(b)).to_string(),
    "3.12"
  );
  assert_eq!(
    (Rounded::<D, Up05>::new(a) * Rounded::new(b)).to_string(),
    "3.12"
  );

  // Negative tie: -1.25 * 2.50 = -3.125
  let na: D = dec!(-1.25);
  assert_eq!(
    (Rounded::<D, Up>::new(na) * Rounded::new(b)).to_string(),
    "-3.13"
  );
  assert_eq!(
    (Rounded::<D, Down>::new(na) * Rounded::new(b)).to_string(),
    "-3.12"
  );
  assert_eq!(
    (Rounded::<D, Ceiling>::new(na) * Rounded::new(b)).to_string(),
    "-3.12"
  );
  assert_eq!(
    (Rounded::<D, Floor>::new(na) * Rounded::new(b)).to_string(),
    "-3.13"
  );
  assert_eq!(
    (Rounded::<D, HalfUp>::new(na) * Rounded::new(b)).to_string(),
    "-3.13"
  );
  assert_eq!(
    (Rounded::<D, HalfDown>::new(na) * Rounded::new(b)).to_string(),
    "-3.12"
  );
  assert_eq!(
    (Rounded::<D, HalfEven>::new(na) * Rounded::new(b)).to_string(),
    "-3.12"
  );
  assert_eq!(
    (Rounded::<D, Up05>::new(na) * Rounded::new(b)).to_string(),
    "-3.12"
  );

  // Up05 when truncated ends in 0 or 5: 1.50 * 1.001? Use 1.25 * 2.004? Use D4: 1.00 * 0.501 / 1.00
  // 1.501 / 1 -> in U10,U2: 15.01 / 10 = 1.501 (trunc 1.50, ends in 0 -> Up05 goes to 1.51!)
  let n1: D = dec!(15.01);
  let ten: D = dec!(10);
  assert_eq!(
    (Rounded::<D, Up05>::new(n1) / Rounded::new(ten)).to_string(),
    "1.51"
  );
  // 15.51 / 10 = 1.551 (trunc 1.55, ends in 5 -> Up05 goes to 1.56!)
  let n2: D = dec!(15.51);
  assert_eq!(
    (Rounded::<D, Up05>::new(n2) / Rounded::new(ten)).to_string(),
    "1.56"
  );
  // 15.49 / 10 = 1.549 (trunc 1.54, ends in 4 -> Up05 stays 1.54!)
  let n3: D = dec!(15.49);
  assert_eq!(
    (Rounded::<D, Up05>::new(n3) / Rounded::new(ten)).to_string(),
    "1.54"
  );
}

#[test]
#[allow(clippy::op_ref, reason = "the operators on references are under test")]
fn all_operator_combinations_and_checked() {
  type D = Decimal<U10, U2>;
  type R = Rounded<D, HalfUp>;

  let a = R::new(dec!(7.50));
  let b = R::new(dec!(2.00));

  // Value/ref binary ops.
  assert_eq!(a + b, R::new(dec!(9.50)));
  assert_eq!(a + &b, R::new(dec!(9.50)));
  assert_eq!(&a + b, R::new(dec!(9.50)));
  assert_eq!(&a + &b, R::new(dec!(9.50)));

  assert_eq!(a - b, R::new(dec!(5.50)));
  assert_eq!(a - &b, R::new(dec!(5.50)));
  assert_eq!(&a - b, R::new(dec!(5.50)));
  assert_eq!(&a - &b, R::new(dec!(5.50)));

  assert_eq!(a * b, R::new(dec!(15.00)));
  assert_eq!(a * &b, R::new(dec!(15.00)));
  assert_eq!(&a * b, R::new(dec!(15.00)));
  assert_eq!(&a * &b, R::new(dec!(15.00)));

  assert_eq!(a / b, R::new(dec!(3.75)));
  assert_eq!(a / &b, R::new(dec!(3.75)));
  assert_eq!(&a / b, R::new(dec!(3.75)));
  assert_eq!(&a / &b, R::new(dec!(3.75)));

  assert_eq!(a % b, R::new(dec!(1.50)));
  assert_eq!(a % &b, R::new(dec!(1.50)));
  assert_eq!(&a % b, R::new(dec!(1.50)));
  assert_eq!(&a % &b, R::new(dec!(1.50)));

  assert_eq!(-a, R::new(dec!(-7.50)));
  assert_eq!(-&a, R::new(dec!(-7.50)));

  // Compound assignments with Rounded, &Rounded, D, &D.
  let mut acc = R::new(dec!(1.00));
  acc += R::new(dec!(2.00));
  acc += &R::new(dec!(3.00));
  acc += dec!(4.00 as D);
  acc += &dec!(5.00 as D);
  assert_eq!(acc, R::new(dec!(15.00)));

  acc -= R::new(dec!(1.00));
  acc -= &R::new(dec!(2.00));
  acc -= dec!(1.00 as D);
  acc -= &dec!(1.00 as D);
  assert_eq!(acc, R::new(dec!(10.00)));

  acc *= R::new(dec!(1.50));
  acc *= &R::new(dec!(2.00));
  acc *= dec!(0.50 as D);
  acc *= &dec!(2.00 as D);
  assert_eq!(acc, R::new(dec!(30.00)));

  acc /= R::new(dec!(2.00));
  acc /= &R::new(dec!(3.00));
  acc /= dec!(2.00 as D);
  acc /= &dec!(1.25 as D);
  assert_eq!(acc, R::new(dec!(2.00)));

  let mut rem_acc = R::new(dec!(17.50));
  rem_acc %= R::new(dec!(10.00));
  rem_acc %= &R::new(dec!(4.00));
  rem_acc %= dec!(2.00 as D);
  rem_acc %= &dec!(1.00 as D);
  assert_eq!(rem_acc, R::new(dec!(0.50)));

  // Checked ops.
  assert_eq!(R::new(D::MAX).checked_add(&R::new(dec!(0.01))), None);
  assert_eq!(R::new(D::MIN).checked_sub(&R::new(dec!(0.01))), None);
  assert_eq!(R::new(D::MAX).checked_mul(&R::new(dec!(2.00))), None);
  assert_eq!(a.checked_div(&R::new(D::ZERO)), None);
  assert_eq!(R::new(D::MAX).checked_div(&R::new(dec!(0.01))), None);
  assert_eq!(a.checked_rem(&R::new(D::ZERO)), None);

  // Sum and Product.
  let items = [R::new(dec!(1.50)), R::new(dec!(2.50)), R::new(dec!(3.00))];
  assert_eq!(items.iter().sum::<R>(), R::new(dec!(7.00)));
  assert_eq!(items.into_iter().sum::<R>(), R::new(dec!(7.00)));
  assert_eq!(core::iter::empty::<R>().sum::<R>(), R::new(D::ZERO));

  assert_eq!(items.iter().product::<R>(), R::new(dec!(11.25)));
  assert_eq!(items.into_iter().product::<R>(), R::new(dec!(11.25)));
  assert_eq!(core::iter::empty::<R>().product::<R>(), R::new(D::ONE));
}

#[test]
fn scaled_rounded_arithmetic() {
  type D = Decimal<U10, U4>;
  type S = Scaled<D>;
  type R = Rounded<S, HalfEven>;

  let a: R = "1.50".parse().unwrap();
  let b: R = "2.250".parse().unwrap();
  let sum = a + b;
  assert_eq!(sum.to_string(), "3.750");
  assert_eq!(sum.as_inner().scale(), 3);

  let prod = a * b;
  assert_eq!(prod.to_string(), "3.3750");
  assert_eq!(prod.as_inner().scale(), 4);

  let quot = b / a;
  assert_eq!(quot.to_string(), "1.5000");
  assert_eq!(quot.as_inner().scale(), 4);

  let rem = b % a;
  assert_eq!(rem.to_string(), "0.750");
  assert_eq!(rem.as_inner().scale(), 3);

  let neg = -a;
  assert_eq!(neg.to_string(), "-1.50");
  assert_eq!(neg.as_inner().scale(), 2);

  // Sum & Product over Scaled.
  let empty_sum: R = core::iter::empty::<R>().sum();
  assert_eq!(empty_sum.to_string(), "0");
  assert_eq!(empty_sum.as_inner().scale(), 0);

  let empty_prod: R = core::iter::empty::<R>().product();
  assert_eq!(empty_prod.to_string(), "1");
  assert_eq!(empty_prod.as_inner().scale(), 0);

  let pair = [a, b];
  let p_ref: R = pair.iter().product();
  assert_eq!(p_ref.to_string(), "3.3750");
  assert_eq!(p_ref.as_inner().scale(), 4);
}

#[test]
fn wide_308_digit_and_unsigned_rounded() {
  // Unsigned 308-digit closed multiplication & division (exceeds widening_mul's 308-digit cap).
  type BigU = Decimal<U100, U208, u1024>;
  type RBigU = Rounded<BigU, HalfEven>;

  let a = RBigU::new("1.5".parse().unwrap());
  let b = RBigU::new("2.5".parse().unwrap());
  assert_eq!((a * b).to_string(), "3.75");
  assert_eq!((b / a).checked_mul(&a).unwrap().to_string(), "2.5");

  // Signed 307-digit closed multiplication & division.
  type BigI = Decimal<U100, U207, i1024>;
  type RBigI = Rounded<BigI, HalfUp>;
  let one = RBigI::new(BigI::ONE);
  let three = RBigI::new("3".parse().unwrap());
  let third = one / three;
  assert!(third.to_string().starts_with("0.33333333333333333333"));
  assert_eq!(third.to_string().len(), 209); // "0." + 207 threes

  // Unsigned underflow in checked_sub.
  type SmallU = Decimal<U2, U0, u8>;
  assert_eq!(
    Rounded::<SmallU, Down>::new(dec!(1)).checked_sub(&Rounded::new(dec!(2))),
    None
  );

  // Wide u256.
  type MidU = Decimal<U20, U56, u256>;
  let x = Rounded::<MidU, HalfEven>::new("1000000000000.125".parse().unwrap());
  let y = Rounded::<MidU, HalfEven>::new("0.5".parse().unwrap());
  assert_eq!((x * y).to_string(), "500000000000.0625");
}

#[test]
#[should_panic(expected = "attempt to multiply with overflow")]
fn mul_overflow_panics() {
  type R = Rounded<Decimal<U2, U0, i8>, HalfEven>;
  let _ = R::new(dec!(50)) * R::new(dec!(2));
}

#[test]
#[should_panic(expected = "attempt to divide by zero")]
fn div_by_zero_panics() {
  type R = Rounded<Decimal<U2, U0, i8>, HalfEven>;
  let _ = R::new(dec!(5)) / R::new(dec!(0));
}

#[test]
#[should_panic(expected = "attempt to divide with overflow")]
fn div_overflow_panics() {
  type R = Rounded<Decimal<U0, U2, i8>, HalfEven>;
  let _ = R::new(dec!(0.50)) / R::new(dec!(0.10));
}

#[test]
#[should_panic(expected = "attempt to calculate the remainder with a divisor of zero")]
fn rem_by_zero_panics() {
  type R = Rounded<Decimal<U2, U0, i8>, HalfEven>;
  let _ = R::new(dec!(5)) % R::new(dec!(0));
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_storages_rounded() {
  use karat::{Int, typenum::U256};
  use std::{boxed::Box, rc::Rc};

  type BoxD = Decimal<U20, U56, Int<U256, Box<[u64; 4]>>>;
  type RcD = Decimal<U20, U56, Int<U256, Rc<[u64; 4]>>>;

  let mut a: Rounded<BoxD, HalfEven> = "12.5".parse().unwrap();
  let b: Rounded<BoxD, HalfEven> = "2.5".parse().unwrap();
  a *= &b;
  assert_eq!(a.to_string(), "31.25");
  a /= &b;
  assert_eq!(a.to_string(), "12.5");
  let c = &a + &b;
  assert_eq!(c.to_string(), "15");

  let r1: Rounded<RcD, HalfUp> = "1".parse().unwrap();
  let r2: Rounded<RcD, HalfUp> = "4".parse().unwrap();
  assert_eq!((&r1 / &r2).to_string(), "0.25");

  #[cfg(target_has_atomic = "ptr")]
  {
    use std::sync::Arc;
    type ArcD = Decimal<U20, U56, Int<U256, Arc<[u64; 4]>>>;
    let a1: Rounded<ArcD, Down> = "10".parse().unwrap();
    let a2: Rounded<ArcD, Down> = "3".parse().unwrap();
    assert!((&a1 / &a2).to_string().starts_with("3.3333333333"));
  }
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_storage_rounded() {
  use karat::{Int, typenum::U256};
  type TriD = Decimal<U20, U56, Int<U256, triomphe::Arc<[u64; 4]>>>;
  let a: Rounded<TriD, HalfEven> = "1.5".parse().unwrap();
  let b: Rounded<TriD, HalfEven> = "2.0".parse().unwrap();
  assert_eq!((&a * &b).to_string(), "3");
}

#[cfg(feature = "serde")]
#[test]
fn transparent_serde_rounded() {
  use serde_test::{Token, assert_tokens};

  type D = Decimal<U10, U2>;
  type R = Rounded<D, HalfEven>;

  let v = R::new(dec!(123.45));
  assert_tokens(&v, &[Token::Str("123.45")]);

  let json = serde_json::to_string(&v).unwrap();
  assert_eq!(json, "\"123.45\"");
  let back: R = serde_json::from_str(&json).unwrap();
  assert_eq!(back, v);

  // Binary format (postcard) matches inner Decimal transparently.
  let bin_r = postcard::to_stdvec(&v).unwrap();
  let bin_d = postcard::to_stdvec(v.as_inner()).unwrap();
  assert_eq!(bin_r, bin_d);
  let back_bin: R = postcard::from_bytes(&bin_r).unwrap();
  assert_eq!(back_bin, v);
}

#[cfg(feature = "arbitrary")]
#[test]
fn arbitrary_rounded() {
  use ::arbitrary::{Arbitrary, Unstructured};
  type R = Rounded<Decimal<U10, U2>, HalfEven>;
  let bytes = [0x12u8; 64];
  let mut u = Unstructured::new(&bytes);
  let v = R::arbitrary(&mut u).unwrap();
  assert_eq!(R::new(*v.as_inner()), v);
  assert_eq!(R::size_hint(0), Decimal::<U10, U2>::size_hint(0));
}

#[cfg(feature = "proptest")]
#[test]
fn proptest_rounded() {
  use ::proptest::{
    prelude::{Strategy, any},
    strategy::ValueTree,
    test_runner::TestRunner,
  };
  type R = Rounded<Decimal<U10, U2>, HalfEven>;
  let mut runner = TestRunner::default();
  let strat = any::<R>();
  for _ in 0..8 {
    let tree = strat.new_tree(&mut runner).unwrap();
    let val = tree.current();
    assert_eq!(R::new(*val.as_inner()), val);
  }
}

#[cfg(feature = "quickcheck")]
#[test]
fn quickcheck_rounded() {
  use ::quickcheck::{Arbitrary, Gen};
  type R = Rounded<Decimal<U10, U2>, HalfEven>;
  let mut g = Gen::new(16);
  let v = R::arbitrary(&mut g);
  assert_eq!(R::new(*v.as_inner()), v);
  let _shrunk: Vec<R> = v.shrink().take(4).collect();
}

#[cfg(feature = "maths")]
#[test]
fn rounded_mode_free_maths() {
  type D = Decimal<U10, U8>;
  type R = Rounded<D, HalfEven>;

  assert_eq!(
    R::new(dec!(2)).checked_sqrt().unwrap().to_string(),
    "1.41421356"
  );
  assert_eq!(R::new(dec!(-1)).try_sqrt(), Err(karat::MathsError::Domain));
  assert_eq!(
    R::new(dec!(1)).checked_exp().unwrap().to_string(),
    "2.71828183"
  );
  assert_eq!(
    R::new(dec!(1)).checked_exp_m1().unwrap().to_string(),
    "1.71828183"
  );
  assert_eq!(
    R::new(dec!(2)).checked_ln().unwrap().to_string(),
    "0.69314718"
  );
  assert_eq!(R::new(dec!(100)).checked_log10().unwrap().to_string(), "2");
  assert_eq!(R::new(dec!(8)).checked_log2().unwrap().to_string(), "3");
  assert_eq!(
    R::new(dec!(2)).checked_powi(-3).unwrap().to_string(),
    "0.125"
  );
  assert_eq!(
    R::new(dec!(1.5)).checked_powu(2).unwrap().to_string(),
    "2.25"
  );
  assert_eq!(
    R::new(dec!(4))
      .checked_powd(&R::new(dec!(0.5)))
      .unwrap()
      .to_string(),
    "2"
  );
  assert_eq!(R::new(dec!(9)).checked_powf(0.5).unwrap().to_string(), "3");
  assert_eq!(
    R::new(dec!(0.5)).checked_sin().unwrap().to_string(),
    "0.47942554"
  );
  assert_eq!(
    R::new(dec!(0.5)).checked_cos().unwrap().to_string(),
    "0.87758256"
  );
  assert_eq!(
    R::new(dec!(0.5)).checked_tan().unwrap().to_string(),
    "0.54630249"
  );
  let (s, c) = R::new(dec!(0.5)).checked_sin_cos().unwrap();
  assert_eq!(s.to_string(), "0.47942554");
  assert_eq!(c.to_string(), "0.87758256");

  assert_eq!(R::checked_pi().unwrap().to_string(), "3.14159265");
  assert_eq!(R::checked_tau().unwrap().to_string(), "6.28318531");
  assert_eq!(R::checked_e().unwrap().to_string(), "2.71828183");
  assert_eq!(R::checked_ln2().unwrap().to_string(), "0.69314718");
  assert_eq!(R::checked_ln10().unwrap().to_string(), "2.30258509");
  assert_eq!(R::checked_sqrt2().unwrap().to_string(), "1.41421356");

  // Also on Rounded<Scaled<D>, P>.
  type RS = Rounded<Scaled<D>, Up>;
  let r_pi = RS::checked_pi().unwrap();
  assert_eq!(r_pi.to_string(), "3.14159266");
  assert_eq!(r_pi.as_inner().scale(), 8);

  // Cross-layout Rounded::checked_powd / try_powd across distinct storage and policy types.
  use karat::typenum::U1;
  type UnsignedR = Rounded<Decimal<U10, U8, u64>, HalfEven>;
  type SignedExpR = Rounded<Decimal<U2, U0>, Down>;
  assert_eq!(
    UnsignedR::new(dec!(2))
      .try_powd(&SignedExpR::new(dec!(-3)))
      .unwrap()
      .to_string(),
    "0.125"
  );
  type IntCeilR = Rounded<Decimal<U10, U0>, Ceiling>;
  type FracExpR = Rounded<Decimal<U2, U1>, HalfEven>;
  assert_eq!(
    IntCeilR::new(dec!(4))
      .checked_powd(&FracExpR::new(dec!(1.5)))
      .unwrap()
      .to_string(),
    "8"
  );
}
