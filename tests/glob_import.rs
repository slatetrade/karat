//! `use karat::*` brings no trait into scope, so every method of a native number is reached through
//! a reference as without it.

use karat::*;

const fn bits(x: &f32) -> u32 {
  x.to_bits()
}

#[test]
fn the_glob_hides_no_method_of_a_native_number() {
  let (x, y): (&f32, &f64) = (&1.5, &-2.5);
  assert_eq!(x.max(2.0), 2.0);
  assert_eq!(x.min(2.0), 1.5);
  assert_eq!(x.copysign(-1.0), -1.5);
  assert_eq!(y.clamp(-1.0, 1.0), -1.0);
  assert_eq!(bits(x), 0x3fc0_0000);
  let (n, m): (&u32, &i64) = (&12, &-7);
  assert_eq!(n.pow(2), 144);
  assert_eq!(n.checked_add(1), Some(13));
  assert_eq!(n.wrapping_sub(13), u32::MAX);
  assert_eq!(n.leading_zeros(), 28);
  assert_eq!(m.rem_euclid(5), 3);
  assert_eq!(u7::MAX, u7::new(127));
}
