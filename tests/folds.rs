//! `Sum` and `Product` folds across inline, boxed and shared storages, verified against
//! `num-bigint`, including empty/singleton/1000-item sequences, small/large/small migration,
//! saturating bound recovery, overflow in first/middle/last steps, drop order and panicking
//! iterators.

use core::fmt::Debug;
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{cell::Cell, rc::Rc};
use std::{
  hint::black_box,
  panic::{AssertUnwindSafe, catch_unwind},
};

use karat::{
  Int, Saturating, Uint, Wrapping,
  traits::{ArrayInteger, FixedInteger, IntegerBytes, IntegerOne},
  typenum::{Diff, Sum, U0, U1, U2, U3, U7, U12, U61, U64, U130, U256, U4096, U8192, U65536},
};
use num_bigint::{BigInt, BigUint, Sign};
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;

type U4160 = Sum<U4096, U64>;
type U4157 = Sum<U4096, U61>;
type U8189 = Diff<U8192, U3>;

fn overflow_checks_enabled() -> bool {
  catch_unwind(|| black_box(u8::MAX) + black_box(1u8)).is_err()
}

fn big_to_unsigned_le(value: &BigUint, byte_len: usize) -> Vec<u8> {
  let mut bytes = value.to_bytes_le();
  bytes.resize(byte_len, 0);
  bytes
}

fn big_to_signed_le(value: &BigInt, byte_len: usize) -> Vec<u8> {
  let mut bytes = value.to_signed_bytes_le();
  let fill = if value.sign() == Sign::Minus {
    0xff
  } else {
    0x00
  };
  bytes.resize(byte_len, fill);
  bytes
}

fn u_from_big<U: FixedInteger + IntegerBytes>(value: &BigUint) -> U {
  let bytes = big_to_unsigned_le(value, (U::BITS as usize).div_ceil(8));
  U::checked_from_le_slice(&bytes).expect("unsigned value fits width")
}

fn i_from_big<I: FixedInteger + IntegerBytes>(value: &BigInt) -> I {
  let bytes = big_to_signed_le(value, (I::BITS as usize).div_ceil(8));
  I::checked_from_le_slice(&bytes).expect("signed value fits width")
}

fn u_to_big<U: FixedInteger + IntegerBytes>(value: &U) -> BigUint {
  let mut buf = vec![0u8; (U::BITS as usize).div_ceil(8)];
  value.copy_le_bytes_to(&mut buf);
  BigUint::from_bytes_le(&buf)
}

fn i_to_big<I: FixedInteger + IntegerBytes>(value: &I) -> BigInt {
  let mut buf = vec![0u8; (I::BITS as usize).div_ceil(8)];
  value.copy_le_bytes_to(&mut buf);
  BigInt::from_signed_bytes_le(&buf)
}

fn limb_addr<T: ArrayInteger>(value: &T) -> usize {
  core::ptr::from_ref(value.as_limbs()) as usize
}

fn pattern_biguint(bits: u32, mut state: u64) -> BigUint {
  if bits == 0 {
    return BigUint::ZERO;
  }
  let n_bytes = (bits as usize).div_ceil(8);
  let mut bytes = vec![0u8; n_bytes];
  for byte in &mut bytes {
    state = state
      .wrapping_mul(6_364_136_223_846_793_005)
      .wrapping_add(1);
    *byte = (state >> 56) as u8;
  }
  let rem = (bits % 8) as u8;
  if rem != 0 {
    bytes[n_bytes - 1] &= (1u8 << rem) - 1;
  }
  BigUint::from_bytes_le(&bytes)
}

fn wrap_unsigned(exact: &BigUint, bits: u32) -> BigUint {
  let modulus = BigUint::from(1u8) << (bits as usize);
  exact % modulus
}

fn wrap_signed(exact: &BigInt, bits: u32) -> BigInt {
  let modulus = BigInt::from(1u8) << (bits as usize);
  let half = BigInt::from(1u8) << ((bits - 1) as usize);
  let mut r = exact % &modulus;
  if r.sign() == Sign::Minus {
    r += &modulus;
  }
  if r >= half {
    r -= &modulus;
  }
  r
}

fn clamp_unsigned(exact: &BigUint, max: &BigUint) -> BigUint {
  if exact > max {
    max.clone()
  } else {
    exact.clone()
  }
}

fn clamp_signed(exact: &BigInt, min: &BigInt, max: &BigInt) -> BigInt {
  if exact < min {
    min.clone()
  } else if exact > max {
    max.clone()
  } else {
    exact.clone()
  }
}

fn ref_u_sum_wrap(items: &[BigUint], bits: u32) -> BigUint {
  let mut acc = BigUint::ZERO;
  for x in items {
    acc = wrap_unsigned(&(acc + x), bits);
  }
  acc
}

fn ref_u_sum_sat(items: &[BigUint], max: &BigUint) -> BigUint {
  let mut acc = BigUint::ZERO;
  for x in items {
    acc = clamp_unsigned(&(acc + x), max);
  }
  acc
}

fn ref_u_prod_wrap(items: &[BigUint], bits: u32) -> BigUint {
  let mut acc = BigUint::from(1u8);
  for x in items {
    acc = wrap_unsigned(&(acc * x), bits);
  }
  acc
}

fn ref_u_prod_sat(items: &[BigUint], max: &BigUint) -> BigUint {
  let mut acc = BigUint::from(1u8);
  for x in items {
    acc = clamp_unsigned(&(acc * x), max);
  }
  acc
}

fn ref_i_sum_wrap(items: &[BigInt], bits: u32) -> BigInt {
  let mut acc = BigInt::ZERO;
  for x in items {
    acc = wrap_signed(&(acc + x), bits);
  }
  acc
}

fn ref_i_sum_sat(items: &[BigInt], min: &BigInt, max: &BigInt) -> BigInt {
  let mut acc = BigInt::ZERO;
  for x in items {
    acc = clamp_signed(&(acc + x), min, max);
  }
  acc
}

fn ref_i_prod_wrap(items: &[BigInt], bits: u32) -> BigInt {
  let mut acc = BigInt::from(1u8);
  for x in items {
    acc = wrap_signed(&(acc * x), bits);
  }
  acc
}

fn ref_i_prod_sat(items: &[BigInt], min: &BigInt, max: &BigInt) -> BigInt {
  let mut acc = BigInt::from(1u8);
  for x in items {
    acc = clamp_signed(&(acc * x), min, max);
  }
  acc
}

/// Iterator that yields items from `items` and panics on the `panic_at`-th call to `next`
/// (0-indexed).
struct PanicIter<T> {
  items: Vec<Option<T>>,
  index: usize,
  panic_at: usize,
}

impl<T> PanicIter<T> {
  fn new(items: Vec<T>, panic_at: usize) -> Self {
    Self {
      items: items.into_iter().map(Some).collect(),
      index: 0,
      panic_at,
    }
  }
}

impl<T> Iterator for PanicIter<T> {
  type Item = T;

  fn next(&mut self) -> Option<T> {
    if self.index == self.panic_at {
      panic!("iterator panic at item {}", self.index);
    }
    if self.index >= self.items.len() {
      return None;
    }
    let item = self.items[self.index].take();
    self.index += 1;
    item
  }
}

fn assert_forward_result<T: PartialEq + Debug>(
  checks: bool,
  actual: impl FnOnce() -> T,
  expected_wrapped: T,
  should_overflow: bool,
) {
  let res = catch_unwind(AssertUnwindSafe(actual));
  if should_overflow && checks {
    assert!(res.is_err(), "expected overflow panic with checks enabled");
  } else {
    assert_eq!(res.expect("unexpected panic"), expected_wrapped);
  }
}

/// Verifies `Sum` and `Product` (plain, `Wrapping`, `Saturating`, owned and borrowed) for `Uint`
/// and `Int` at one `(bits, repr)` pair against `num-bigint`.
macro_rules! check_width {
  ($bits:ty, $repr:ty, $is_box:expr, $many:expr) => {{
    type U = Uint<$bits, $repr>;
    type I = Int<$bits, $repr>;

    let bits = U::BITS;
    let checks = overflow_checks_enabled();
    let max_u = (BigUint::from(1u8) << (bits as usize)) - BigUint::from(1u8);
    let max_i = (BigInt::from(1u8) << ((bits - 1) as usize)) - BigInt::from(1u8);
    let min_i = -(BigInt::from(1u8) << ((bits - 1) as usize));

    // Empty (0 items) and singleton (1 item).
    assert_eq!(
      u_to_big(&core::iter::empty::<U>().sum::<U>()),
      BigUint::ZERO
    );
    assert_eq!(
      u_to_big(&core::iter::empty::<&U>().sum::<U>()),
      BigUint::ZERO
    );
    assert_eq!(
      u_to_big(&core::iter::empty::<U>().product::<U>()),
      BigUint::from(1u8)
    );
    assert_eq!(
      u_to_big(&core::iter::empty::<&U>().product::<U>()),
      BigUint::from(1u8)
    );
    assert_eq!(i_to_big(&core::iter::empty::<I>().sum::<I>()), BigInt::ZERO);
    assert_eq!(
      i_to_big(&core::iter::empty::<&I>().sum::<I>()),
      BigInt::ZERO
    );
    assert_eq!(
      i_to_big(&core::iter::empty::<I>().product::<I>()),
      BigInt::from(1u8)
    );
    assert_eq!(
      i_to_big(&core::iter::empty::<&I>().product::<I>()),
      BigInt::from(1u8)
    );

    assert_eq!(
      u_to_big(&core::iter::empty::<Wrapping<U>>().sum::<Wrapping<U>>().0),
      BigUint::ZERO
    );
    assert_eq!(
      u_to_big(
        &core::iter::empty::<Wrapping<U>>()
          .product::<Wrapping<U>>()
          .0
      ),
      BigUint::from(1u8)
    );
    assert_eq!(
      i_to_big(
        &core::iter::empty::<Saturating<I>>()
          .sum::<Saturating<I>>()
          .0
      ),
      BigInt::ZERO
    );
    assert_eq!(
      i_to_big(
        &core::iter::empty::<Saturating<I>>()
          .product::<Saturating<I>>()
          .0
      ),
      BigInt::from(1u8)
    );

    // Singleton preserves exact value (including signed MIN) and reuses box address.
    let single_u_b = pattern_biguint(bits, 17) | BigUint::from(1u8);
    let single_u = u_from_big::<U>(&single_u_b);
    {
      let owned = single_u.clone();
      let p = limb_addr(&owned);
      let s = [owned].into_iter().sum::<U>();
      assert_eq!(u_to_big(&s), single_u_b);
      if $is_box {
        assert_eq!(limb_addr(&s), p);
      }
      let owned = single_u.clone();
      let p = limb_addr(&owned);
      let prod = [owned].into_iter().product::<U>();
      assert_eq!(u_to_big(&prod), single_u_b);
      if $is_box {
        assert_eq!(limb_addr(&prod), p);
      }
    }
    assert_eq!(u_to_big(&[single_u.clone()].iter().sum::<U>()), single_u_b);
    assert_eq!(
      u_to_big(&[single_u.clone()].iter().product::<U>()),
      single_u_b
    );

    let min_int = I::min_value();
    assert_eq!(i_to_big(&[min_int.clone()].iter().sum::<I>()), min_i);
    assert_eq!(i_to_big(&[min_int.clone()].into_iter().sum::<I>()), min_i);
    assert_eq!(i_to_big(&[min_int.clone()].iter().product::<I>()), min_i);
    assert_eq!(i_to_big(&[min_int].into_iter().product::<I>()), min_i);

    // Two-item and small -> large -> small sequences (unsigned & signed).
    let small_a_b = BigUint::from(3u64);
    let small_b_b = BigUint::from(7u64);
    let big_b = pattern_biguint(bits / 2 - 4, 41) | BigUint::from(1u8);
    let mid_b = pattern_biguint(bits / 3, 53) | BigUint::from(1u8);
    let seq_u_b = vec![
      small_a_b.clone(),
      small_b_b.clone(),
      big_b.clone(),
      BigUint::from(1u8),
      mid_b.clone(),
      BigUint::from(5u8),
      BigUint::from(11u8),
    ];
    let seq_u: Vec<U> = seq_u_b.iter().map(u_from_big::<U>).collect();

    // Non-overflowing sum (owned & borrowed) + box reuse check.
    let exp_sum_u: BigUint = seq_u_b.iter().sum();
    assert_eq!(u_to_big(&seq_u.iter().sum::<U>()), exp_sum_u);
    {
      let owned = seq_u.clone();
      let first_addr = limb_addr(&owned[0]);
      let got = owned.into_iter().sum::<U>();
      assert_eq!(u_to_big(&got), exp_sum_u);
      if $is_box {
        assert_eq!(limb_addr(&got), first_addr);
      }
    }

    // Small -> large -> small product (fits within `bits`: bits/2 - 4 + bits/3 + ~12 < bits).
    let exp_prod_u: BigUint = seq_u_b.iter().product();
    assert!(exp_prod_u <= max_u);
    assert_eq!(u_to_big(&seq_u.iter().product::<U>()), exp_prod_u);
    {
      let owned = seq_u.clone();
      let first_addr = limb_addr(&owned[0]);
      let got = owned.into_iter().product::<U>();
      assert_eq!(u_to_big(&got), exp_prod_u);
      if $is_box {
        assert_eq!(limb_addr(&got), first_addr);
      }
    }

    // Product with 1 and 0 in the middle (both while short and after migrating to full block).
    let zero_mid_u = vec![
      u_from_big::<U>(&big_b),
      u_from_big::<U>(&mid_b),
      U::one(),
      U::zero(),
      u_from_big::<U>(&big_b),
    ];
    assert_eq!(u_to_big(&zero_mid_u.iter().product::<U>()), BigUint::ZERO);
    assert_eq!(
      u_to_big(&zero_mid_u.clone().into_iter().product::<U>()),
      BigUint::ZERO
    );
    let short_zero_u = vec![
      U::from(3u8),
      U::one(),
      U::from(5u8),
      U::zero(),
      u_from_big::<U>(&big_b),
    ];
    assert_eq!(u_to_big(&short_zero_u.iter().product::<U>()), BigUint::ZERO);
    assert_eq!(
      u_to_big(&short_zero_u.into_iter().product::<U>()),
      BigUint::ZERO
    );

    // Signed small -> large -> small with negative items, 1, -1, 0.
    let seq_i_b = vec![
      BigInt::from(-3i64),
      BigInt::from(7i64),
      -BigInt::from_biguint(Sign::Plus, big_b.clone()),
      BigInt::from(-1i64),
      BigInt::from_biguint(Sign::Plus, mid_b.clone()),
      BigInt::from(1i64),
      BigInt::from(-5i64),
    ];
    let seq_i: Vec<I> = seq_i_b.iter().map(i_from_big::<I>).collect();
    let exp_sum_i: BigInt = seq_i_b.iter().sum();
    let exp_prod_i: BigInt = seq_i_b.iter().product();
    assert!(exp_prod_i >= min_i && exp_prod_i <= max_i);
    assert_eq!(i_to_big(&seq_i.iter().sum::<I>()), exp_sum_i);
    {
      let owned = seq_i.clone();
      let first_addr = limb_addr(&owned[0]);
      let got = owned.into_iter().sum::<I>();
      assert_eq!(i_to_big(&got), exp_sum_i);
      if $is_box {
        assert_eq!(limb_addr(&got), first_addr);
      }
    }
    assert_eq!(i_to_big(&seq_i.iter().product::<I>()), exp_prod_i);
    {
      let owned = seq_i.clone();
      let first_addr = limb_addr(&owned[0]);
      let got = owned.into_iter().product::<I>();
      assert_eq!(i_to_big(&got), exp_prod_i);
      if $is_box {
        assert_eq!(limb_addr(&got), first_addr);
      }
    }

    // Many items (1000 for widths where `$many` is true, else 32).
    let count = if $many { 1000usize } else { 32usize };
    let many_u_b: Vec<BigUint> = (0..count)
      .map(|k| pattern_biguint(bits - 12, 101 + (k as u64) * 19))
      .collect();
    let many_u: Vec<U> = many_u_b.iter().map(u_from_big::<U>).collect();
    let exp_many_sum = ref_u_sum_wrap(&many_u_b, bits);
    assert_eq!(u_to_big(&many_u.iter().sum::<U>()), exp_many_sum);
    assert_eq!(
      u_to_big(&many_u.clone().into_iter().sum::<U>()),
      exp_many_sum
    );
    let many_wrap: Vec<Wrapping<U>> = many_u.iter().cloned().map(Wrapping).collect();
    assert_eq!(
      u_to_big(&many_wrap.iter().sum::<Wrapping<U>>().0),
      exp_many_sum
    );
    assert_eq!(
      u_to_big(&many_wrap.into_iter().sum::<Wrapping<U>>().0),
      exp_many_sum
    );
    let many_sat: Vec<Saturating<U>> = many_u.iter().cloned().map(Saturating).collect();
    let exp_many_sat = ref_u_sum_sat(&many_u_b, &max_u);
    assert_eq!(
      u_to_big(&many_sat.iter().sum::<Saturating<U>>().0),
      exp_many_sat
    );
    assert_eq!(
      u_to_big(&many_sat.into_iter().sum::<Saturating<U>>().0),
      exp_many_sat
    );

    // 1000-item wrapping product (small and wide factors mixed).
    let many_prod_b: Vec<BigUint> = (0..count)
      .map(|k| {
        if k.is_multiple_of(31) {
          pattern_biguint(bits / 2, 307 + k as u64) | BigUint::from(1u8)
        } else {
          BigUint::from(((k as u64) % 97) * 2 + 1)
        }
      })
      .collect();
    let many_prod_w: Vec<Wrapping<U>> = many_prod_b
      .iter()
      .map(|x| Wrapping(u_from_big::<U>(x)))
      .collect();
    let exp_many_prod_w = ref_u_prod_wrap(&many_prod_b, bits);
    assert_eq!(
      u_to_big(&many_prod_w.iter().product::<Wrapping<U>>().0),
      exp_many_prod_w
    );
    assert_eq!(
      u_to_big(&many_prod_w.into_iter().product::<Wrapping<U>>().0),
      exp_many_prod_w
    );

    // Wrapping & Saturating signed sums and products with heavy overflow and bound recovery.
    let recover_sum_b = vec![
      max_i.clone(),
      BigInt::from(1000i64),
      BigInt::from(-250i64),
      -BigInt::from_biguint(Sign::Plus, big_b.clone()),
      min_i.clone(),
      BigInt::from(-77i64),
      BigInt::from(12345i64),
    ];
    let recover_sum_s: Vec<Saturating<I>> = recover_sum_b
      .iter()
      .map(|x| Saturating(i_from_big::<I>(x)))
      .collect();
    let exp_rec_sum_s = ref_i_sum_sat(&recover_sum_b, &min_i, &max_i);
    assert_eq!(
      i_to_big(&recover_sum_s.iter().sum::<Saturating<I>>().0),
      exp_rec_sum_s
    );
    assert_eq!(
      i_to_big(&recover_sum_s.into_iter().sum::<Saturating<I>>().0),
      exp_rec_sum_s
    );

    let recover_sum_w: Vec<Wrapping<I>> = recover_sum_b
      .iter()
      .map(|x| Wrapping(i_from_big::<I>(x)))
      .collect();
    let exp_rec_sum_w = ref_i_sum_wrap(&recover_sum_b, bits);
    assert_eq!(
      i_to_big(&recover_sum_w.iter().sum::<Wrapping<I>>().0),
      exp_rec_sum_w
    );
    assert_eq!(
      i_to_big(&recover_sum_w.into_iter().sum::<Wrapping<I>>().0),
      exp_rec_sum_w
    );

    // Saturating signed product hits MAX, flips to -MAX via -1, then to MIN via 2, then MAX via -1,
    // then 0 via 0, then stays 0 — and another sequence that ends at -MAX!
    let sat_prod_neg_max_b = vec![
      max_i.clone(),
      BigInt::from(3i64),
      BigInt::from(-1i64),
      BigInt::from(1i64),
    ];
    let sat_prod_neg_max: Vec<Saturating<I>> = sat_prod_neg_max_b
      .iter()
      .map(|x| Saturating(i_from_big::<I>(x)))
      .collect();
    let exp_neg_max = ref_i_prod_sat(&sat_prod_neg_max_b, &min_i, &max_i);
    assert_eq!(exp_neg_max, -&max_i);
    assert_eq!(
      i_to_big(&sat_prod_neg_max.iter().product::<Saturating<I>>().0),
      exp_neg_max
    );
    assert_eq!(
      i_to_big(&sat_prod_neg_max.into_iter().product::<Saturating<I>>().0),
      exp_neg_max
    );

    let sat_prod_flip_b = vec![
      BigInt::from(7i64),
      max_i.clone(),
      BigInt::from(-2i64),
      BigInt::from(-1i64),
      BigInt::from(0i64),
      BigInt::from(9i64),
    ];
    let sat_prod_flip: Vec<Saturating<I>> = sat_prod_flip_b
      .iter()
      .map(|x| Saturating(i_from_big::<I>(x)))
      .collect();
    assert_eq!(
      i_to_big(&sat_prod_flip.iter().product::<Saturating<I>>().0),
      BigInt::ZERO
    );
    assert_eq!(
      i_to_big(&sat_prod_flip.into_iter().product::<Saturating<I>>().0),
      BigInt::ZERO
    );

    let sat_prod_u_b = vec![
      BigUint::from(3u8),
      max_u.clone(),
      BigUint::from(5u8),
      BigUint::from(1u8),
    ];
    let sat_prod_u: Vec<Saturating<U>> = sat_prod_u_b
      .iter()
      .map(|x| Saturating(u_from_big::<U>(x)))
      .collect();
    let exp_sat_prod_u = ref_u_prod_sat(&sat_prod_u_b, &max_u);
    assert_eq!(
      u_to_big(&sat_prod_u.iter().product::<Saturating<U>>().0),
      exp_sat_prod_u
    );
    assert_eq!(
      u_to_big(&sat_prod_u.into_iter().product::<Saturating<U>>().0),
      exp_sat_prod_u
    );

    let wrap_prod_i_b = vec![
      BigInt::from(-5i64),
      BigInt::from_biguint(Sign::Plus, big_b.clone()),
      -BigInt::from_biguint(Sign::Plus, big_b.clone()),
      BigInt::from(-3i64),
      min_i.clone(),
      BigInt::from(-1i64),
    ];
    let wrap_prod_i: Vec<Wrapping<I>> = wrap_prod_i_b
      .iter()
      .map(|x| Wrapping(i_from_big::<I>(x)))
      .collect();
    let exp_wrap_prod_i = ref_i_prod_wrap(&wrap_prod_i_b, bits);
    assert_eq!(
      i_to_big(&wrap_prod_i.iter().product::<Wrapping<I>>().0),
      exp_wrap_prod_i
    );
    assert_eq!(
      i_to_big(&wrap_prod_i.into_iter().product::<Wrapping<I>>().0),
      exp_wrap_prod_i
    );

    // Overflow in FIRST, MIDDLE, and LAST step for Sum and Product (owned and borrowed).
    let half_plus = (BigUint::from(1u8) << ((bits - 1) as usize)) + BigUint::from(7u8);
    let big_pow = BigUint::from(1u8) << ((bits / 2 + 2) as usize);

    // Sum overflow: first (step 1), middle (step 2 of 4), last (step 3 of 4).
    let sum_ov_cases = [
      vec![max_u.clone(), BigUint::from(1u8), BigUint::from(5u8)],
      vec![
        BigUint::from(3u8),
        half_plus.clone(),
        half_plus.clone(),
        BigUint::from(9u8),
      ],
      vec![
        BigUint::from(3u8),
        BigUint::from(5u8),
        BigUint::from(7u8),
        max_u.clone(),
      ],
    ];
    for case in &sum_ov_cases {
      let items: Vec<U> = case.iter().map(u_from_big::<U>).collect();
      let wrapped = u_from_big::<U>(&ref_u_sum_wrap(case, bits));
      assert_forward_result(checks, || items.iter().sum::<U>(), wrapped.clone(), true);
      assert_forward_result(
        checks,
        || items.clone().into_iter().sum::<U>(),
        wrapped,
        true,
      );
    }

    // Product overflow: first (step 1), middle (step 2 of 4), last (step 3 of 4).
    let prod_ov_cases = [
      vec![big_pow.clone(), big_pow.clone(), BigUint::from(3u8)],
      vec![
        BigUint::from(3u8),
        big_pow.clone(),
        big_pow.clone(),
        BigUint::from(5u8),
      ],
      vec![
        BigUint::from(3u8),
        BigUint::from(5u8),
        big_pow.clone(),
        big_pow.clone(),
      ],
    ];
    for case in &prod_ov_cases {
      let items: Vec<U> = case.iter().map(u_from_big::<U>).collect();
      let wrapped = u_from_big::<U>(&ref_u_prod_wrap(case, bits));
      assert_forward_result(
        checks,
        || items.iter().product::<U>(),
        wrapped.clone(),
        true,
      );
      assert_forward_result(
        checks,
        || items.clone().into_iter().product::<U>(),
        wrapped,
        true,
      );
    }

    // Signed MIN * -1 overflow in first, middle, and last step.
    let signed_ov_cases = [
      vec![min_i.clone(), BigInt::from(-1i64), BigInt::from(3i64)],
      vec![
        BigInt::from(1i64),
        min_i.clone(),
        BigInt::from(-1i64),
        BigInt::from(2i64),
      ],
      vec![
        BigInt::from(1i64),
        BigInt::from(1i64),
        min_i.clone(),
        BigInt::from(-1i64),
      ],
    ];
    for case in &signed_ov_cases {
      let items: Vec<I> = case.iter().map(i_from_big::<I>).collect();
      let wrapped = i_from_big::<I>(&ref_i_prod_wrap(case, bits));
      assert_forward_result(
        checks,
        || items.iter().product::<I>(),
        wrapped.clone(),
        true,
      );
      assert_forward_result(
        checks,
        || items.clone().into_iter().product::<I>(),
        wrapped,
        true,
      );
    }

    // Panicking iterator at the third item (index 2): unwinds cleanly for owned & borrowed
    // Sum & Product, including after migrating a product into its full block.
    let panic_items = vec![
      u_from_big::<U>(&big_b),
      u_from_big::<U>(&mid_b),
      u_from_big::<U>(&small_a_b),
    ];
    assert!(
      catch_unwind(AssertUnwindSafe(|| {
        PanicIter::new(panic_items.clone(), 2).sum::<U>()
      }))
      .is_err()
    );
    assert!(
      catch_unwind(AssertUnwindSafe(|| {
        let refs: Vec<&U> = panic_items.iter().collect();
        PanicIter::new(refs, 2).sum::<U>()
      }))
      .is_err()
    );
    assert!(
      catch_unwind(AssertUnwindSafe(|| {
        PanicIter::new(panic_items.clone(), 2).product::<U>()
      }))
      .is_err()
    );
    assert!(
      catch_unwind(AssertUnwindSafe(|| {
        let refs: Vec<&U> = panic_items.iter().collect();
        PanicIter::new(refs, 2).product::<U>()
      }))
      .is_err()
    );
  }};
}

#[test]
fn inline_folds_match_bigint() {
  check_width!(U256, [u64; 4], false, true);
  check_width!(U4096, [u64; 64], false, !cfg!(miri));
  check_width!(U4160, [u64; 65], false, false);
  check_width!(U4157, [u64; 65], false, false);
  check_width!(U8192, [u64; 128], false, false);
  if !cfg!(miri) {
    check_width!(U8189, [u64; 128], false, false);
    check_width!(U65536, [u64; 1024], false, false);
  }
}

#[test]
fn partial_and_narrow_widths_match_bigint() {
  // Zero width (Sum only).
  type U0Arr = Uint<U0, [u64; 0]>;
  assert_eq!(core::iter::empty::<U0Arr>().sum::<U0Arr>(), U0Arr::zero());
  assert_eq!(
    [U0Arr::zero(), U0Arr::zero()].iter().sum::<U0Arr>(),
    U0Arr::zero()
  );

  // 1-bit unsigned and 2-bit signed products and sums.
  type U1Arr = Uint<U1, [u8; 1]>;
  type I2Arr = Int<U2, [u8; 1]>;
  assert_eq!(
    core::iter::empty::<U1Arr>().product::<U1Arr>(),
    U1Arr::one()
  );
  assert_eq!(
    [U1Arr::one(), U1Arr::one()].iter().product::<U1Arr>(),
    U1Arr::one()
  );
  assert_eq!(
    [Wrapping(U1Arr::one()), Wrapping(U1Arr::one())]
      .iter()
      .sum::<Wrapping<U1Arr>>()
      .0,
    U1Arr::zero()
  );
  assert_eq!(
    core::iter::empty::<I2Arr>().product::<I2Arr>(),
    I2Arr::one()
  );
  assert_eq!(
    [
      Saturating(I2Arr::max_value()),
      Saturating(I2Arr::checked_from_limbs([(-2i8).cast_unsigned()]).unwrap())
    ]
    .iter()
    .product::<Saturating<I2Arr>>()
    .0,
    I2Arr::min_value()
  );

  // Narrow partial widths 7 and 12 bits (exercises short-buffer signed & unsigned wrap/saturate).
  {
    type U7Arr = Uint<U7, [u8; 1]>;
    type I7Arr = Int<U7, [u8; 1]>;
    let u7 = |v: u8| U7Arr::checked_from_limbs([v]).unwrap();
    let i7 = |v: i8| I7Arr::checked_from_limbs([v.cast_unsigned()]).unwrap();
    let checks = overflow_checks_enabled();
    assert_eq!(
      [Wrapping(u7(20)), Wrapping(u7(9))]
        .iter()
        .product::<Wrapping<U7Arr>>()
        .0,
      u7(52)
    );
    assert_eq!(
      [Saturating(i7(16)), Saturating(i7(-4))]
        .iter()
        .product::<Saturating<I7Arr>>()
        .0,
      I7Arr::min_value()
    );
    assert_eq!(
      [
        Saturating(I7Arr::max_value()),
        Saturating(i7(2)),
        Saturating(i7(-1))
      ]
      .iter()
      .product::<Saturating<I7Arr>>()
      .0,
      i7(-63)
    );
    assert_eq!(
      [Wrapping(i7(-16)), Wrapping(i7(5)), Wrapping(i7(-3))]
        .iter()
        .product::<Wrapping<I7Arr>>()
        .0,
      i7(-16)
    );
    assert_forward_result(
      checks,
      || [I7Arr::min_value(), i7(-1)].iter().product::<I7Arr>(),
      I7Arr::min_value(),
      true,
    );

    type U12Arr = Uint<U12, [u16; 1]>;
    type I12Arr = Int<U12, [u16; 1]>;
    let u12 = |v: u16| U12Arr::checked_from_limbs([v]).unwrap();
    let i12 = |v: i16| I12Arr::checked_from_limbs([v.cast_unsigned()]).unwrap();
    assert_eq!(
      [u12(3), u12(5), u12(7)].iter().product::<U12Arr>(),
      u12(105)
    );
    assert_eq!(
      [
        Saturating(I12Arr::max_value()),
        Saturating(i12(10)),
        Saturating(i12(-5))
      ]
      .iter()
      .sum::<Saturating<I12Arr>>()
      .0,
      i12(2042)
    );
  }

  // Partial 130-bit and non-u64-limb 256-bit widths.
  check_width!(U130, [u32; 5], false, false);
  check_width!(U256, [u32; 8], false, false);
  check_width!(U256, [u128; 2], false, false);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn boxed_folds_match_bigint() {
  check_width!(U256, Box<[u64; 4]>, true, true);
  check_width!(U4096, Box<[u64; 64]>, true, !cfg!(miri));
  check_width!(U4160, Box<[u64; 65]>, true, false);
  check_width!(U4157, Box<[u64; 65]>, true, false);
  check_width!(U8192, Box<[u64; 128]>, true, false);
  if !cfg!(miri) {
    check_width!(U8189, Box<[u64; 128]>, true, false);
    check_width!(U65536, Box<[u64; 1024]>, true, false);
  }
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_folds_match_bigint() {
  type U = Uint<U4160, TriompheArc<[u64; 65]>>;
  let big_b = pattern_biguint(1500, 911) | BigUint::from(1u8);
  let mid_b = pattern_biguint(1100, 919) | BigUint::from(1u8);
  let items_b = vec![BigUint::from(3u64), big_b, mid_b, BigUint::from(7u64)];
  let items: Vec<U> = items_b.iter().map(u_from_big::<U>).collect();
  let keep = items.clone();
  let exp_sum: BigUint = items_b.iter().sum();
  let exp_prod: BigUint = items_b.iter().product();
  assert_eq!(u_to_big(&items.iter().sum::<U>()), exp_sum);
  assert_eq!(u_to_big(&items.iter().product::<U>()), exp_prod);
  assert_eq!(u_to_big(&items.clone().into_iter().sum::<U>()), exp_sum);
  assert_eq!(u_to_big(&items.into_iter().product::<U>()), exp_prod);
  for (k, orig_b) in keep.iter().zip(items_b.iter()) {
    assert_eq!(u_to_big(k), *orig_b);
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn shared_folds_leave_other_owners_unchanged_and_drop_in_order() {
  macro_rules! check_shared {
    ($bits:ty, $n:literal, $pointer:ident) => {{
      type U = Uint<$bits, $pointer<[u64; $n]>>;
      type I = Int<$bits, $pointer<[u64; $n]>>;

      let big_b = pattern_biguint(U::BITS / 2 - 4, 313) | BigUint::from(1u8);
      let mid_b = pattern_biguint(U::BITS / 3, 317) | BigUint::from(1u8);
      let items_b = vec![
        BigUint::from(3u64),
        big_b.clone(),
        mid_b.clone(),
        BigUint::from(7u64),
      ];
      let items: Vec<U> = items_b.iter().map(u_from_big::<U>).collect();
      let retained: Vec<U> = items.clone();
      let retained_addrs: Vec<usize> = retained.iter().map(limb_addr).collect();

      let exp_sum: BigUint = items_b.iter().sum();
      let exp_prod: BigUint = items_b.iter().product();

      let s_ref = items.iter().sum::<U>();
      let p_ref = items.iter().product::<U>();
      let s_own = items.clone().into_iter().sum::<U>();
      let p_own = items.into_iter().product::<U>();

      assert_eq!(u_to_big(&s_ref), exp_sum);
      assert_eq!(u_to_big(&s_own), exp_sum);
      assert_eq!(u_to_big(&p_ref), exp_prod);
      assert_eq!(u_to_big(&p_own), exp_prod);

      for ((r, orig_addr), orig_b) in retained
        .iter()
        .zip(retained_addrs.iter())
        .zip(items_b.iter())
      {
        assert_eq!(limb_addr(r), *orig_addr);
        assert_eq!(u_to_big(r), *orig_b);
        assert_ne!(limb_addr(&s_own), *orig_addr);
        assert_ne!(limb_addr(&p_own), *orig_addr);
      }

      // Signed shared folds including saturating bound recovery.
      let max_i = (BigInt::from(1u8) << ((I::BITS - 1) as usize)) - BigInt::from(1u8);
      let min_i = -(BigInt::from(1u8) << ((I::BITS - 1) as usize));
      let si_b = vec![
        max_i.clone(),
        BigInt::from(5i64),
        BigInt::from(-2i64),
        BigInt::from(-1i64),
      ];
      let si: Vec<Saturating<I>> = si_b
        .iter()
        .map(|x| Saturating(i_from_big::<I>(x)))
        .collect();
      let si_keep = si.clone();
      assert_eq!(
        i_to_big(&si.iter().sum::<Saturating<I>>().0),
        ref_i_sum_sat(&si_b, &min_i, &max_i)
      );
      assert_eq!(
        i_to_big(&si.into_iter().product::<Saturating<I>>().0),
        ref_i_prod_sat(&si_b, &min_i, &max_i)
      );
      for (k, orig_b) in si_keep.iter().zip(si_b.iter()) {
        assert_eq!(i_to_big(&k.0), *orig_b);
      }

      // Panicking iterator on shared owned & borrowed Sum and Product.
      assert!(
        catch_unwind(AssertUnwindSafe(|| {
          PanicIter::new(retained.clone(), 2).sum::<U>()
        }))
        .is_err()
      );
      assert!(
        catch_unwind(AssertUnwindSafe(|| {
          PanicIter::new(retained.clone(), 2).product::<U>()
        }))
        .is_err()
      );
    }};
  }

  check_shared!(U256, 4, Rc);
  check_shared!(U4096, 64, Rc);
  check_shared!(U4160, 65, Rc);
  check_shared!(U8192, 128, Rc);
  #[cfg(target_has_atomic = "ptr")]
  {
    check_shared!(U256, 4, Arc);
    check_shared!(U4160, 65, Arc);
    check_shared!(U8192, 128, Arc);
  }

  // Verify drop order on owned Rc folds: each yielded item is dropped before `next` asks for the
  // following item (checked via `Rc::strong_count` on retained clones).
  type Rc4160 = Uint<U4160, Rc<[u64; 65]>>;
  let big_b = pattern_biguint(1500, 777) | BigUint::from(1u8);
  let r0 = u_from_big::<Rc4160>(&big_b);
  let r1 = u_from_big::<Rc4160>(&BigUint::from(5u64));
  let r2 = u_from_big::<Rc4160>(&big_b);
  let raw_refs = [
    Rc::<[u64; 65]>::from(r0.clone()),
    Rc::<[u64; 65]>::from(r1.clone()),
    Rc::<[u64; 65]>::from(r2.clone()),
  ];

  // For both Sum and Product of owned `Rc`, before `next()` produces item `i` (`i >= 1`),
  // item `i - 1`'s temporary handle handed to the fold must already have been dropped.
  for is_product in [false, true] {
    let mut queued = vec![Some(r0.clone()), Some(r1.clone()), Some(r2.clone())];
    let step = Cell::new(0usize);
    let iter = core::iter::from_fn(|| {
      let i = step.get();
      if i > 0 {
        assert_eq!(
          Rc::strong_count(&raw_refs[i - 1]),
          2,
          "item {} was not dropped before asking for item {} (is_product={})",
          i - 1,
          i,
          is_product
        );
      }
      if i >= queued.len() {
        return None;
      }
      step.set(i + 1);
      queued[i].take()
    });
    if is_product {
      let _ = iter.product::<Rc4160>();
    } else {
      let _ = iter.sum::<Rc4160>();
    }
    assert_eq!(step.get(), 3);
  }
}
