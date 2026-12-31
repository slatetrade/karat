//! The scale is invisible to a round trip if both conversions use the same wrong radix.

use crate::{MontyParams, Uint, typenum::U7, u7};

#[test]
fn radix_is_the_logical_width() {
  let p = MontyParams::<u7>::new(u7::new(101));
  assert_eq!(p.one.value(), 27);
  assert_eq!(p.r2.value(), 22);
  let x = p.encode(&u7::new(30));
  assert_eq!(x.value.value(), 2);
  assert_eq!(x.inv().unwrap().value.value(), 11);

  type Padded = Uint<U7, [u128; 2]>;
  let m = Padded::checked_from_limbs([101, 0]).unwrap();
  let wide = MontyParams::<Padded>::new(m);
  assert_eq!(wide.one.to_limbs(), [27, 0]);
  assert_eq!(wide.r2.to_limbs(), [22, 0]);
  assert_eq!(101u128.wrapping_mul(wide.neg_inv), u128::MAX);
  assert_eq!(wide.encode(&Padded::MAX).value.to_limbs(), [96, 0]);
}
