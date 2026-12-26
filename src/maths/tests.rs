//! The kernels with the precision of their capacity against the same kernels with one that is
//! chosen at run time, whose errors the unit tests of the decimals bound; and in constants, against
//! literals.

use super::{Approx, BigFloat, consts, series};
use crate::bigint::{floats::Words, tier};

/// The fields of a number but its precision.
fn fields<const N: usize, const FULL: bool>(x: &BigFloat<N, FULL>) -> (bool, [u64; N], i64, bool) {
  (x.neg, x.mant, x.exp2, x.is_zero)
}

/// A random number of the exponent `exp2`, with a precision that is chosen at run time and with that
/// of its capacity. The field `prec` of the second is wrong on purpose: nothing may read it.
fn random<const N: usize>(words: &mut Words, exp2: i64) -> (BigFloat<N, false>, BigFloat<N, true>) {
  let mut mant: [u64; N] = core::array::from_fn(|_| words.next());
  mant[N - 1] |= 1 << 63;
  let neg = words.next() % 2 == 1;
  let is_zero = false;
  (
    BigFloat {
      neg,
      mant,
      exp2,
      prec: N,
      is_zero,
    },
    BigFloat {
      neg,
      mant,
      exp2,
      prec: 0,
      is_zero,
    },
  )
}

/// Checks every operation on random numbers with `N` limbs.
#[inline(never)]
fn check_operations<const N: usize>() {
  let mut words = Words::new(N as u64);
  let rounds = if tier().is_miri() { 1 } else { 200 };
  for _ in 0..rounds {
    // Of one size, one bit apart, within a limb, a limb apart, and further than the precision.
    for apart in [0, 1, 40, 64, 64 * N as i64 + 2] {
      let (mut a, mut full_a) = random::<N>(&mut words, 3);
      let (b, full_b) = random::<N>(&mut words, 3 - apart);
      assert_eq!(fields(&full_a.add(&full_b)), fields(&a.add(&b)));
      assert_eq!(fields(&full_a.sub(&full_b)), fields(&a.sub(&b)));
      assert_eq!(fields(&full_a.mul(&full_b)), fields(&a.mul(&b)));
      assert_eq!(fields(&full_a.div(&full_b)), fields(&a.div(&b)));
      assert_eq!(full_a.cmp_abs(&full_b), a.cmp_abs(&b));
      assert_eq!(full_a.bound(5), a.bound(5));
      let factor = words.next();
      assert_eq!(fields(&full_a.mul_u64(factor)), fields(&a.mul_u64(factor)));
      let divisor = factor >> 32 | 1;
      assert_eq!(
        fields(&full_a.div_u64(divisor)),
        fields(&a.div_u64(divisor))
      );
      a.neg = false;
      full_a.neg = false;
      assert_eq!(fields(&full_a.sqrt()), fields(&a.sqrt()));
    }
  }
}

/// Checks every series on random numbers with `N` limbs, in the domain of each.
#[inline(never)]
fn check_series<const N: usize>() {
  let mut words = Words::new(N as u64);
  let rounds = if tier().is_miri() { 1 } else { 50 };
  for _ in 0..rounds {
    for exp2 in [-1, -7, -200] {
      let (x, full) = random::<N>(&mut words, exp2);
      assert_eq!(
        fields(&series::exp_m1_series(&full)),
        fields(&series::exp_m1_series(&x))
      );
      let ((sin, cos), (full_sin, full_cos)) = (series::sin_cos(&x), series::sin_cos(&full));
      assert_eq!(fields(&full_sin), fields(&sin));
      assert_eq!(fields(&full_cos), fields(&cos));
    }
    for exp2 in [9, 1, -5] {
      let (x, full) = random::<N>(&mut words, exp2);
      assert_eq!(fields(&series::exp(&full)), fields(&series::exp(&x)));
    }
    let (x, full) = random::<N>(&mut words, -7);
    assert_eq!(
      fields(&series::two_atanh(&full)),
      fields(&series::two_atanh(&x))
    );
    for exp2 in [300, 0, -300] {
      let (mut x, mut full) = random::<N>(&mut words, exp2);
      x.neg = false;
      full.neg = false;
      assert_eq!(fields(&series::ln(&full)), fields(&series::ln(&x)));
    }
  }
}

#[test]
fn a_fixed_precision_is_the_capacity() {
  check_operations::<2>();
  check_operations::<3>();
  check_operations::<4>();
  check_operations::<10>();
  check_series::<4>();
  if !tier().is_miri() {
    check_series::<10>();
  }
}

/// Every operation and every series computes in a constant. The literals are the top 192 bits of the
/// exact values, computed with MPFR, least significant limb first.
#[test]
fn kernels_compute_in_constants() {
  type Number = BigFloat<4, true>;

  const TWO: Number = BigFloat::from_u64(2, 4);
  const HALF: Number = TWO.shl_exp(-2);
  const SIN_COS: (Number, Number) = series::sin_cos(&HALF);
  const HALF_PI: Approx<4, true> =
    Approx::from_const(&consts::PI_OVER_2_MANT, consts::PI_OVER_2_EXP2, 4);
  const SQUARE: Approx<4, true> = HALF_PI.mul(&HALF_PI);
  const VALUES: [(&str, Number, i64, [u64; 3]); 9] = [
    (
      "e^2",
      series::exp(&TWO),
      3,
      [0x23d73d7b27910fd6, 0x9d1dd1035b455dd4, 0xec7325c6a6ed6e61],
    ),
    (
      "e^(1/4) - 1",
      series::exp_m1_series(&HALF.shl_exp(-1)),
      -1,
      [0x88710e2c977c5615, 0xf7876d37557ca69d, 0x916bc787d030ccec],
    ),
    (
      "ln(3)",
      series::ln(&BigFloat::from_u64(3, 4)),
      1,
      [0xdf0a216cdbf046f8, 0x520cc6aa829dbe5a, 0x8c9f53d5681854bb],
    ),
    (
      "2 atanh(1/64)",
      series::two_atanh(&HALF.shl_exp(-5)),
      -4,
      [0x858fd5f2f133c6be, 0x069d2b156769945a, 0x8002aac44568e4c7],
    ),
    (
      "sin(1/2)",
      SIN_COS.0,
      -1,
      [0x25e8b69f95e279ab, 0xb25e1b27ec1bdb33, 0xf57743a2582f7f43],
    ),
    (
      "cos(1/2)",
      SIN_COS.1,
      0,
      [0x56566b3a89f43eab, 0xbddd9da2fafad985, 0xe0a94032dbea7ced],
    ),
    (
      "sqrt(2)",
      TWO.sqrt(),
      1,
      [0x1d6f60ba893ba84c, 0x597d89b3754abe9f, 0xb504f333f9de6484],
    ),
    (
      "(pi / 2)^2",
      SQUARE.value,
      2,
      [0x08566a3fe0d0a228, 0x56e26cd9808c1ac7, 0x9de9e64df22ef2d2],
    ),
    (
      "2 / pi",
      HALF_PI.div(&SQUARE).value,
      0,
      [0xdb6295993c439041, 0xfc2757d1f534ddc0, 0xa2f9836e4e441529],
    ),
  ];

  for (name, value, exp2, top) in VALUES {
    let (neg, mant, value_exp2, is_zero) = fields(&value);
    assert!(!neg && !is_zero, "{name}");
    assert_eq!((value_exp2, &mant[1..]), (exp2, &top[..]), "{name}");
  }
}
