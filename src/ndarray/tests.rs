use ::ndarray::arr1;
use typenum::{U2, U8, U16, U18, U28, U96};

use super::*;
use crate::{HalfEven, aliases::f16, i256, u256};

#[test]
fn scalar_operands() {
  fn scalar<T: ScalarOperand>() {}
  type Price = Decimal<U8, U2>;
  scalar::<Uint<U16>>();
  scalar::<i256>();
  scalar::<Price>();
  scalar::<Scaled<Price>>();
  scalar::<DynamicDecimal<U18, i64>>();
  scalar::<DynamicDecimal<U28, Int<U96, [u32; 3]>>>();
  scalar::<Rounded<Price, HalfEven>>();
  scalar::<Wrapping<u256>>();
  scalar::<Saturating<i256>>();
  scalar::<f16>();
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    scalar::<Uint<U16, std::boxed::Box<[u8; 2]>>>();
    scalar::<DynamicDecimal<typenum::U76, Int<typenum::U256, std::boxed::Box<[u64; 4]>>>>();
    scalar::<crate::GrowingDecimal<U18>>();
  }
}

#[test]
fn dynamic_decimal_scalar_operations() {
  type D18 = DynamicDecimal<U18, i64>;
  let a = arr1(&[D18::parse("1.25").unwrap(), D18::parse("1.75").unwrap()]);
  let half = D18::parse("0.5").unwrap();
  let prod = &a * half;
  assert_eq!(prod[0].into_parts(), (625, 3));
  assert_eq!(prod[1].into_parts(), (875, 3));
  let sum = &a + half;
  assert_eq!(sum[0].into_parts(), (175, 2));
  assert_eq!(sum[1].into_parts(), (225, 2));

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    type G18 = crate::GrowingDecimal<U18>;
    let ga = arr1(&[G18::parse("1.25").unwrap(), G18::parse("1.75").unwrap()]);
    let ghalf = G18::parse("0.5").unwrap();
    let gprod = &ga * ghalf.clone();
    assert_eq!(
      gprod[0].into_parts(),
      G18::parse("0.625").unwrap().into_parts()
    );
    assert_eq!(
      gprod[1].into_parts(),
      G18::parse("0.875").unwrap().into_parts()
    );
    let gsum = &ga + ghalf;
    assert_eq!(
      gsum[0].into_parts(),
      G18::parse("1.75").unwrap().into_parts()
    );
    assert_eq!(
      gsum[1].into_parts(),
      G18::parse("2.25").unwrap().into_parts()
    );
  }
}

#[test]
fn price_on_the_right_uses_its_rounding_policy() {
  type Price = Rounded<Decimal<U8, U2>, HalfEven>;
  let a = arr1(&["1.25".parse::<Price>().unwrap(), "1.75".parse().unwrap()]);
  let half = "0.50".parse::<Price>().unwrap();
  let result = &a * half;
  assert_eq!(result[0], "0.62".parse::<Price>().unwrap());
  assert_eq!(result[1], "0.88".parse::<Price>().unwrap());
}

#[cfg(feature = "num-traits")]
#[test]
fn sums_and_products() {
  let a = arr1(&[Uint::<U16>::new(3), Uint::<U16>::new(4)]);
  assert_eq!(a.sum().value(), 7);
  assert_eq!(a.dot(&a).value(), 25);
}
