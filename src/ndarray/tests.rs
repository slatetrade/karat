use ::ndarray::arr1;
use typenum::{U2, U8, U16};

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
  scalar::<Rounded<Price, HalfEven>>();
  scalar::<Wrapping<u256>>();
  scalar::<Saturating<i256>>();
  scalar::<f16>();
  #[cfg(any(feature = "std", feature = "alloc"))]
  scalar::<Uint<U16, std::boxed::Box<[u8; 2]>>>();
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
