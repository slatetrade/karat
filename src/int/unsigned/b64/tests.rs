use crate::int::limb_layer::tests::limb_layer_tests;

// The tests that every instance shares, with their helpers and the imports that the tests below
// use as well.
limb_layer_tests!(unsigned);
limb_layer_tests!(@output_tree);

fn from_u128(value: u128) -> [u64; 2] {
  [value as u64, (value >> 64) as u64]
}

fn to_u128(limbs: [u64; 2]) -> u128 {
  limbs[0] as u128 | (limbs[1] as u128) << 64
}

/// Values around zero, the limb boundary, the powers of ten and the limit of `u128`.
fn samples() -> Vec<u128> {
  let mut values = vec![0, 1, 2, 9, 10, u128::MAX, u128::MAX - 1];
  for boundary in [1u128 << 64, 1 << 127] {
    values.extend([boundary - 1, boundary, boundary + 1]);
  }
  for exp in 1..=38 {
    let power = 10u128.pow(exp);
    values.extend([power - 1, power, power + 1]);
  }
  values
}

#[test]
fn one_limb_matches_u64() {
  let samples: Vec<u64> = samples()
    .into_iter()
    .filter_map(|value| value.try_into().ok())
    .collect();
  for &a in &samples {
    assert_eq!(is_zero(&[a]), a == 0);
    assert_eq!(is_positive(&[a]), a > 0);
    for &b in &samples {
      assert_eq!(cmp(&[a], &[b]), a.cmp(&b));
      assert_eq!(le(&[a], &[b]), a <= b);
      let (sum, carry) = a.overflowing_add(b);
      assert_eq!(overflowing_add(&[a], &[b]), ([sum], carry));
      let (difference, borrow) = a.overflowing_sub(b);
      assert_eq!(overflowing_sub(&[a], &[b]), ([difference], borrow));
      if let Some(product) = a.checked_mul(b) {
        assert_eq!(mul(&[a], &[b]), [product]);
      }
    }
    for exp in 0..=25 {
      let power = 10u128.pow(exp);
      let product = (a as u128)
        .checked_mul(power)
        .and_then(|product| u64::try_from(product).ok());
      assert_eq!(
        checked_mul_pow10(&[a], exp),
        product.map(|product| [product])
      );
      if let Some(product) = product {
        assert_eq!(mul_pow10(&[a], exp), [product]);
      }
      let quotient = (a as u128 / power) as u64;
      let remainder = (a as u128 % power) as u64;
      assert_eq!(div_rem_pow10(&[a], exp), ([quotient], [remainder]));
    }
  }
}

#[test]
fn two_limbs_match_u128() {
  for a in samples() {
    let limbs_a = from_u128(a);
    assert_eq!(is_zero(&limbs_a), a == 0);
    for b in samples() {
      let limbs_b = from_u128(b);
      assert_eq!(cmp(&limbs_a, &limbs_b), a.cmp(&b));
      assert_eq!(le(&limbs_a, &limbs_b), a <= b);
      let (sum, carry) = a.overflowing_add(b);
      assert_eq!(overflowing_add(&limbs_a, &limbs_b), (from_u128(sum), carry));
      let (difference, borrow) = a.overflowing_sub(b);
      assert_eq!(
        overflowing_sub(&limbs_a, &limbs_b),
        (from_u128(difference), borrow)
      );
      assert_eq!(
        checked_add(&limbs_a, &limbs_b),
        a.checked_add(b).map(from_u128)
      );
      assert_eq!(
        checked_sub(&limbs_a, &limbs_b),
        a.checked_sub(b).map(from_u128)
      );
      if let Some(product) = a.checked_mul(b) {
        assert_eq!(mul(&limbs_a, &limbs_b), from_u128(product));
      }
    }
    for exp in 0..=40 {
      // Zero times any power is zero; otherwise the power itself must fit.
      let product = match a {
        0 => Some(0),
        _ => 10u128
          .checked_pow(exp)
          .and_then(|power| a.checked_mul(power)),
      };
      assert_eq!(checked_mul_pow10(&limbs_a, exp), product.map(from_u128));
      if let Some(product) = product {
        assert_eq!(mul_pow10(&limbs_a, exp), from_u128(product));
      }
      let (quotient, remainder) = div_rem_pow10(&limbs_a, exp);
      match 10u128.checked_pow(exp) {
        Some(power) => {
          assert_eq!(to_u128(quotient), a / power);
          assert_eq!(to_u128(remainder), a % power);
        }
        None => assert_eq!((quotient, remainder), ([0; 2], limbs_a)),
      }
    }

    let mut buf = [0xff; DIGITS_PER_LIMB * 2];
    let start = write_digits_into(&limbs_a, &mut buf);
    assert_eq!(&buf[start..], a.to_string().as_bytes());
  }
  for exp in 0..=38 {
    assert_eq!(to_u128(pow10(exp)), 10u128.pow(exp));
    assert_eq!(to_u128(max_magnitude(exp)), 10u128.pow(exp) - 1);
  }
}

/// At the full width of one and two limbs, the arithmetic of a width and `overflowing_mul` are the
/// overflowing arithmetic of `u64` and `u128`.
#[test]
fn full_width_arithmetic_matches_u64_and_u128() {
  for a in samples() {
    let limbs_a = from_u128(a);
    assert_eq!(is_one(&limbs_a), a == 1);
    let (negated, borrow) = a.overflowing_neg();
    assert_eq!(
      overflowing_neg_bits(&limbs_a, 128),
      (from_u128(negated), borrow)
    );
    if let Ok(a) = u64::try_from(a) {
      let (negated, borrow) = a.overflowing_neg();
      assert_eq!(overflowing_neg_bits(&[a], 64), ([negated], borrow));
    }
    for b in samples() {
      let limbs_b = from_u128(b);
      let (sum, carry) = a.overflowing_add(b);
      assert_eq!(
        overflowing_add_bits(&limbs_a, &limbs_b, 128),
        (from_u128(sum), carry)
      );
      let (difference, borrow) = a.overflowing_sub(b);
      assert_eq!(
        overflowing_sub_bits(&limbs_a, &limbs_b, 128),
        (from_u128(difference), borrow)
      );
      let (product, overflow) = a.overflowing_mul(b);
      assert_eq!(
        overflowing_mul(&limbs_a, &limbs_b),
        (from_u128(product), overflow)
      );
      assert_eq!(
        overflowing_mul_bits(&limbs_a, &limbs_b, 128),
        (from_u128(product), overflow)
      );
      if let (Ok(a), Ok(b)) = (u64::try_from(a), u64::try_from(b)) {
        let (sum, carry) = a.overflowing_add(b);
        assert_eq!(overflowing_add_bits(&[a], &[b], 64), ([sum], carry));
        let (difference, borrow) = a.overflowing_sub(b);
        assert_eq!(overflowing_sub_bits(&[a], &[b], 64), ([difference], borrow));
        let (product, overflow) = a.overflowing_mul(b);
        assert_eq!(overflowing_mul(&[a], &[b]), ([product], overflow));
        assert_eq!(overflowing_mul_bits(&[a], &[b], 64), ([product], overflow));
      }
    }
  }
}

#[test]
fn division_matches_u64_and_u128() {
  let samples = bigint::thin(samples());
  for &a in &samples {
    for &b in samples.iter().filter(|&&b| b != 0) {
      if let (Ok(a), Ok(b)) = (u64::try_from(a), u64::try_from(b)) {
        assert_eq!(div_rem(&[a], &[b]), ([a / b], [a % b]), "{a} / {b}");
      }
      assert_eq!(
        div_rem(&from_u128(a), &from_u128(b)),
        (from_u128(a / b), from_u128(a % b)),
        "{a} / {b}"
      );
    }
  }
}

/// Steps whose window has the divisor's top limb on top, where the quotient of the window's top two
/// limbs by that limb, `2^64` or `2^64 + 1`, does not fit a limb, and the three-by-two step divides
/// the window as any other; and a divisor of two limbs below a dividend whose top limb has its high
/// bit set.
#[test]
fn division_estimates_reach_two_pow_64() {
  const MAX: u64 = u64::MAX;
  division_with_equal_top_limbs();
  // Two steps with shift 0, each exact, as every step by a divisor of two limbs is: nothing is
  // added back.
  let a = [0x9a86_1c5d_6121_668a, 1, 0, 0x8000_0000_0000_0001];
  let b = [MAX, MAX - 1, 0, 0];
  assert_eq!(
    div_rem(&a, &b),
    (
      [0x8000_0000_0000_0002, 0x8000_0000_0000_0001, 0, 0],
      [0x1a86_1c5d_6121_668c, 5, 0, 0]
    )
  );
  check_division(&a, &b);
}

/// Sums of lengths around N straddle the direct write,
/// the extra word and the truncated product. A one-limb guard surrounds
/// each exact request. Neither magnitude copy may overlap the scratch.
#[test]
fn product_workspace_phases() {
  if cfg!(miri) {
    return;
  }
  const N: usize = 96;
  let modulus = BigInt::from(1u8) << (64 * N);
  let mask = &modulus - 1u8;
  // A carry into free space belongs in the result. Only a carry past
  // the physical end sets the flag, and every spare limb must be cleared.
  let mut factor = [0; N];
  factor[0] = 7;
  for len in [0, 1, N - 2, N - 1, N] {
    let mut x = [0; N];
    x[..len].fill(u64::MAX);
    let expected = bigint::from_limbs(&x, false) * 7u8;
    for (a, b) in [(&x, &factor), (&factor, &x)] {
      let mut out = [0xa5; N];
      let flag = product_into_at::<N, false>(&mut out, a, b, 64 * N as u32, false, Work::Heap);
      assert_eq!(bigint::from_limbs(&out, false), &expected & &mask);
      assert_eq!(flag, expected >= modulus);
    }
  }
  let input = |len: usize, negative: bool| {
    let mut x = [0; N];
    x[..len].fill(0x5634_5953_d151_45df);
    x[0] = 0;
    if negative {
      negate_in_place(&mut x);
    }
    x
  };
  for (la, lb) in [
    (32, 32),
    (63, 32),
    (64, 32),
    (65, 32),
    (80, 32),
    (72, 58),
    (96, 96),
  ] {
    for (na, nb) in [(false, false), (false, true), (true, false), (true, true)] {
      let (x, y) = (input(la, na), input(lb, nb));
      let (a, b) = (operand_view(&x, true), operand_view(&y, true));
      let z = bigint::from_limbs(&x, true) * bigint::from_limbs(&y, true);
      let mag = if na != nb { -&z } else { z.clone() };
      for wide in [false, true] {
        let need = direct_mul_need(a, b, N, wide);
        let bound = direct_mul_bound(N, wide, na || nb);
        assert!(need <= bound && bound <= direct_mul_arrays(N, wide, na || nb) * N);
        let mut buf = vec![0x5a; need + 2];
        let (mut low, mut high) = ([0; N], [0; N]);
        let flag = direct_mul_in(
          &mut low,
          if wide { Some(&mut high) } else { None },
          (&x, &y),
          a,
          b,
          &mut buf[1..=need],
        );
        assert_eq!((buf[0], buf[need + 1]), (0x5a, 0x5a));
        assert_eq!(bigint::from_limbs(&low, false), &mag & &mask);
        if wide {
          assert_eq!(bigint::from_limbs(&high, false), &mag >> (64 * N));
        } else {
          assert_eq!(flag, mag >= modulus);
        }
      }
      let (mut low, mut high) = ([1; N], [1; N]);
      carry_into_at::<N, true>(
        &mut low,
        &mut high,
        &x,
        &y,
        (&x, Some(&y)),
        64 * N as u32,
        Work::Heap,
      );
      let sum = z + bigint::from_limbs(&x, true) + bigint::from_limbs(&y, true);
      assert_eq!(bigint::from_limbs(&low, false), &sum & &mask);
      assert_eq!(bigint::from_limbs(&high, true), sum >> (64 * N));
    }
  }
  for len in [2, 32, 43, 48, 49, 96] {
    for negative in [false, true] {
      let x = input(len, negative);
      let a = operand_view(&x, true);
      for exp in [2, 3, 5] {
        let value = bigint::from_limbs(&x, true).pow(exp);
        let mag = if negative && exp & 1 != 0 {
          -value
        } else {
          value
        };
        let check = |out: &[u64; N], flag| {
          assert_eq!(bigint::from_limbs(out, false), &mag & &mask);
          assert_eq!(flag, mag >= modulus);
        };
        let mut out = [1; N];
        let flag = direct_pow_rows(&mut out, a, exp);
        check(&out, flag);
        for t in [THRESHOLDS, PLAIN] {
          let need = direct_pow_need(a, exp, N, t);
          let bound = direct_pow_bound(N, negative, t);
          assert!(need <= bound && bound <= direct_pow_arrays(N, negative) * N);
          let mut buf = vec![0x5a; need + 2];
          out.fill(1);
          let flag = direct_pow_in(&mut out, a, exp, &mut buf[1..=need], t);
          assert_eq!((buf[0], buf[need + 1]), (0x5a, 0x5a));
          check(&out, flag);
        }
      }
    }
  }
  let mut x = [u64::MAX; 32];
  x[31] = 0x7fff_ffff;
  let word = |i: usize| x[i];
  let z = bigint::from_limbs(&x, false).pow(2);
  let bits = 31 * 64 + 31;
  let out = wide_words_at::<63>(word, word, (bits, bits), false, Work::Heap);
  assert_eq!(bigint::from_limbs(&out, false), z);
  assert!(wide_words_need(32, 32, 63) <= wide_words_bound(63));
  assert_eq!(wide_words_bound(62), 0);
  assert_eq!(wide_words_need(31, 64, 95), 0);
  assert!(wide_words_need(32, 64, 96) <= wide_words_bound(96));
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
#[test]
fn product_dirty_root_outputs() {
  let inputs = [
    [0; 4],
    [121, 0, 0, 0],
    [u64::MAX - 26, u64::MAX, u64::MAX, u64::MAX],
    [1, 2, 3, 4],
    [1, 2, 3, u64::MAX - 7],
  ];
  for x in inputs {
    let value = bigint::from_limbs(&x, true);
    for degree in [1, 2, 3, 5, 259] {
      if degree == 2 && value < BigInt::ZERO {
        continue;
      }
      let mut out = [0xa5; 4];
      root_result_at::<4, true>(&mut out, &x, degree, Work::Heap);
      assert_eq!(bigint::from_limbs(&out, true), value.nth_root(degree));
    }
  }
}

/// A missing quotient changes the live scratch only at the halves boundary.
/// Both normalizing carries and all four destination selections are exercised.
#[test]
fn division_destination_workspace() {
  if cfg!(miri) {
    return;
  }
  const N: usize = 192;
  let k = THRESHOLDS.division_halves;
  for (ln, dn) in [(N, k - 1), (2 * k - 1, k), (2 * k, k), (N, k), (N, k + 1)] {
    for carry in [false, true] {
      let mut a = [0u64; N];
      let mut b = [0u64; N];
      a[..ln].fill(0x1234_5678_abcd_0123);
      b[..dn].fill(0x2234_5678_abcd_0127);
      if carry {
        a[ln - 1] = 1 << 62;
      }
      a[0] = 0;
      negate_in_place(&mut a);
      let (x, y) = (bigint::from_limbs(&a, true), bigint::from_limbs(&b, true));
      let plan = division_plan::<N, true>(&a, &b, N as u32 * 64).unwrap();
      let (quotient, remainder) = (&x / &y, &x % &y);
      let exact = remainder == BigInt::ZERO;
      for mode in [RoundingMode::HalfEven, RoundingMode::Up05] {
        let mut rem = [1; N];
        let rule = DivMode::Round(mode);
        let flags =
          division_into_at::<N, true, false>(None, Some(&mut rem), &a, &b, plan, rule, Work::Heap);
        let away = quotient != bigint::round(&x, &y, mode);
        assert_eq!(flags.away, away);
        assert_eq!(bigint::from_limbs(&rem, true), remainder);
        let flags =
          division_request::<N, true, false>(None, Some(&mut rem), &a, &b, plan, rule).single();
        assert_eq!(flags.away, away);
      }
      for q in [true, false] {
        let extra = if !q && dn >= k && ln - dn >= k {
          ln - dn + usize::from(carry)
        } else {
          0
        };
        let need = division_need(ln, dn, carry, !q, THRESHOLDS);
        assert_eq!(need, div_rem_need(ln, dn, carry, THRESHOLDS) + extra);
        let bound = division_bound(N, !q, THRESHOLDS);
        assert!(need <= bound && bound <= division_arrays(N, !q) * N);
        for r in [true, false] {
          let mut work = vec![0xa5; need + 2];
          let (mut quo, mut rem) = ([1; N], [2; N]);
          let request = division_request::<N, true, false>(
            q.then_some(&mut quo),
            r.then_some(&mut rem),
            &a,
            &b,
            plan,
            DivMode::Truncate,
          );
          let flags = request.long_in(&mut work[1..=need], THRESHOLDS);
          assert_eq!((work[0], work[need + 1]), (0xa5, 0xa5));
          assert_eq!(flags.exact, exact);
          if q {
            assert_eq!(bigint::from_limbs(&quo, true), quotient);
          }
          if r {
            assert_eq!(bigint::from_limbs(&rem, true), remainder);
          }
          let flags = division_request::<N, true, false>(
            q.then_some(&mut quo),
            r.then_some(&mut rem),
            &a,
            &b,
            plan,
            DivMode::Euclid,
          )
          .single();
          assert_eq!(flags.exact, exact);
          if q {
            assert_eq!(bigint::from_limbs(&quo, true), &quotient - u8::from(!exact));
          }
          if r {
            assert_eq!(
              bigint::from_limbs(&rem, true),
              if exact { BigInt::ZERO } else { &remainder + &y }
            );
          }
        }
      }
    }
  }
}

#[test]
fn division_rounding_and_exact_signs() {
  use crate::int::signed::b64;
  let raw = |x: &BigInt| bigint::to_limbs_of::<u64, 8>(x, true).unwrap();
  // Each half comparison happens on a different dividend length or shift.
  for width in [3usize, 64, 65, 127, 129, 191, 192] {
    let d = (BigInt::from(1u8) << width) + 2u8;
    for q in [0u32, 1, 2, 5, 10, 11] {
      for delta in [-1i8, 0, 1] {
        let value = &d * q + (&d >> 1usize) + delta;
        for x in [&value, &-&value] {
          for y in [&d, &-&d] {
            let (a, b) = (raw(x), raw(y));
            let numerator = if y < &BigInt::ZERO { -x } else { x.clone() };
            for mode in bigint::MODES {
              let expected = bigint::round(&numerator, &d, mode);
              let rule = DivMode::Round(mode);
              let out = b64::quotient_bits(&a, &b, 512, rule).unwrap();
              assert_eq!(bigint::from_limbs(&out, true), expected);
              let (r, flags) = division_part::<8, true, true>(&a, &b, 512, rule).unwrap();
              assert_eq!(bigint::from_limbs(&r, true), x % y);
              assert_eq!(flags.away, expected != x / y);
            }
          }
        }
      }
    }
  }
  // The high word changes the Up05 decision in both directions.
  for q in [
    BigInt::from(1u8) << 128usize,
    (BigInt::from(1u8) << 128usize) + 4u8,
  ] {
    let x = raw(&(&q * 7u8 + 1u8));
    let d = raw(&BigInt::from(7u8));
    let rule = DivMode::Round(RoundingMode::Up05);
    let (r, flags) = division_part::<8, false, true>(&x, &d, 512, rule).unwrap();
    assert_eq!(flags.away, &q % 5u8 == BigInt::ZERO);
    assert_eq!(r, raw(&BigInt::from(1u8)));
  }
  // The divisor's low span must be copied for a negative whole-limb
  // shift, and shifted and complemented in the same span otherwise.
  for shift in [0usize, 1, 63, 64, 65] {
    let d = -(((BigInt::from(1u8) << 130usize) + 3u8) << shift);
    let q = (BigInt::from(1u8) << 191usize) + 7u8;
    for factor in [&q, &-&q] {
      let a = raw(&(&d * factor));
      let b = raw(&d);
      let out = b64::exact_quotient_bits(&a, &b, 512);
      assert_eq!(bigint::from_limbs(&out, true), *factor);
    }
  }
}

#[test]
fn small_division_matches_the_writer() {
  use crate::int::unsigned::{b32, b64};

  fn next_u64(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
  }

  fn sample_values(bits: u32, signed: bool, seed: &mut u64) -> Vec<BigInt> {
    if bits == 0 {
      return vec![BigInt::ZERO];
    }
    let modulus = BigInt::from(1u8) << (bits as usize);
    let (min, max) = if signed {
      let half = BigInt::from(1u8) << ((bits - 1) as usize);
      (-&half, half - 1u8)
    } else {
      (BigInt::ZERO, &modulus - 1u8)
    };
    let mut values = Vec::new();
    let mut push = |v: BigInt| {
      if v >= min && v <= max && !values.contains(&v) {
        values.push(v);
      }
    };
    push(BigInt::ZERO);
    push(BigInt::from(1u8));
    push(BigInt::from(2u8));
    push(BigInt::from(3u8));
    push(max.clone());
    push(&max - 1u8);
    if signed {
      push(min.clone());
      push(&min + 1u8);
      push(BigInt::from(-1i8));
      push(BigInt::from(-2i8));
    }
    if bits >= 3 {
      let pow2 = BigInt::from(1u8) << ((bits / 2) as usize);
      push(&pow2 - 1u8);
      push(pow2.clone());
      push(&pow2 + 1u8);
      if signed {
        push(-(&pow2 - 1u8));
        push(-&pow2);
        push(-(&pow2 + 1u8));
      }
    }
    if bits > 10 {
      push(&max >> 10usize);
    }
    let randoms = if cfg!(miri) { 1 } else { 3 };
    let byte_count = (bits as usize).div_ceil(8);
    for _ in 0..randoms {
      let mut bytes = vec![0u8; byte_count];
      for chunk in bytes.chunks_mut(8) {
        let word = next_u64(seed).to_le_bytes();
        chunk.copy_from_slice(&word[..chunk.len()]);
      }
      let extra = bits % 8;
      if extra != 0 {
        bytes[byte_count - 1] &= (1u8 << extra) - 1;
      }
      let raw = BigInt::from_bytes_le(num_bigint::Sign::Plus, &bytes);
      let value = if signed && raw > max {
        raw - &modulus
      } else {
        raw
      };
      push(value);
    }
    if cfg!(miri) && values.len() > 7 {
      let mut thin = Vec::new();
      for idx in [0, 1, 2, 4, 6, values.len() - 2, values.len() - 1] {
        let v = values[idx].clone();
        if !thin.contains(&v) {
          thin.push(v);
        }
      }
      return thin;
    }
    values
  }

  fn oracle(x: &BigInt, y: &BigInt, mode: DivMode) -> (BigInt, BigInt, bool, bool) {
    let tq = x / y;
    let tr = x % y;
    let exact = tr == BigInt::ZERO;
    match mode {
      DivMode::Truncate => (tq, tr, exact, false),
      DivMode::Euclid => {
        let adj = !exact && x < &BigInt::ZERO;
        let q = if adj {
          if y < &BigInt::ZERO {
            &tq + 1u8
          } else {
            &tq - 1u8
          }
        } else {
          tq
        };
        let r = x - &q * y;
        (q, r, exact, adj)
      }
      DivMode::Multiple => {
        let mag = if tr < BigInt::ZERO { -tr } else { tr };
        (tq, mag, exact, false)
      }
      DivMode::Round(rm) => {
        let (num, den) = if y < &BigInt::ZERO {
          (-x, -y)
        } else {
          (x.clone(), y.clone())
        };
        let q = bigint::round(&num, &den, rm);
        let away = q != tq;
        (q, tr, exact, away)
      }
    }
  }

  macro_rules! check_layer {
    ($mod:ident, $limb:ty, $n:literal, $widths:expr, $seed:ident) => {{
      const LIMB_BITS: u32 = <$limb>::BITS;
      let mut modes = vec![DivMode::Truncate, DivMode::Euclid, DivMode::Multiple];
      for rm in bigint::MODES {
        modes.push(DivMode::Round(rm));
      }
      let check_sign = |bits: u32, signed: bool, seed: &mut u64| {
        let values = sample_values(bits, signed, seed);
        let min = if signed && bits > 0 {
          -(BigInt::from(1u8) << ((bits - 1) as usize))
        } else {
          BigInt::ZERO
        };
        let mut limbs_list: Vec<[$limb; $n]> = Vec::with_capacity(values.len());
        for v in &values {
          limbs_list.push(bigint::to_limbs_of::<$limb, $n>(v, signed).unwrap());
        }
        for (xi, x) in values.iter().enumerate() {
          let a = &limbs_list[xi];
          for (yi, y) in values.iter().enumerate() {
            let b = &limbs_list[yi];
            let expected_err = if *y == BigInt::ZERO {
              Some(DivError::Zero)
            } else if signed && bits > 0 && *y == BigInt::from(-1i8) && *x == min {
              Some(DivError::Overflow)
            } else {
              None
            };
            for &mode in &modes {
              let (mut sq, mut sr) = ([0; $n], [0; $n]);
              let (mut q_only, mut r_untouched) = ([0; $n], [0; $n]);
              let (mut q_untouched, mut r_only) = ([0; $n], [0; $n]);
              let (mut q_none, mut r_none) = ([0; $n], [0; $n]);
              let res_qr = if signed {
                $mod::small_into::<$n, true, true, true>(&mut sq, &mut sr, a, b, bits, mode)
              } else {
                $mod::small_into::<$n, false, true, true>(&mut sq, &mut sr, a, b, bits, mode)
              };
              let res_q = if signed {
                $mod::small_into::<$n, true, true, false>(
                  &mut q_only,
                  &mut r_untouched,
                  a,
                  b,
                  bits,
                  mode,
                )
              } else {
                $mod::small_into::<$n, false, true, false>(
                  &mut q_only,
                  &mut r_untouched,
                  a,
                  b,
                  bits,
                  mode,
                )
              };
              let res_r = if signed {
                $mod::small_into::<$n, true, false, true>(
                  &mut q_untouched,
                  &mut r_only,
                  a,
                  b,
                  bits,
                  mode,
                )
              } else {
                $mod::small_into::<$n, false, false, true>(
                  &mut q_untouched,
                  &mut r_only,
                  a,
                  b,
                  bits,
                  mode,
                )
              };
              let res_none = if !matches!(mode, DivMode::Round(_)) {
                Some(if signed {
                  $mod::small_into::<$n, true, false, false>(
                    &mut q_none,
                    &mut r_none,
                    a,
                    b,
                    bits,
                    mode,
                  )
                } else {
                  $mod::small_into::<$n, false, false, false>(
                    &mut q_none,
                    &mut r_none,
                    a,
                    b,
                    bits,
                    mode,
                  )
                })
              } else {
                None
              };
              let plan = if signed {
                $mod::division_plan::<$n, true>(a, b, bits)
              } else {
                $mod::division_plan::<$n, false>(a, b, bits)
              };
              assert_eq!(r_untouched, [0; $n]);
              assert_eq!(q_untouched, [0; $n]);
              assert_eq!(q_none, [0; $n]);
              assert_eq!(r_none, [0; $n]);
              if let Some(err) = expected_err {
                assert_eq!(res_qr.err(), Some(err));
                assert_eq!(res_q.err(), Some(err));
                assert_eq!(res_r.err(), Some(err));
                if let Some(rn) = res_none {
                  assert_eq!(rn.err(), Some(err));
                }
                assert_eq!(sq, [0; $n]);
                assert_eq!(sr, [0; $n]);
                assert_eq!(q_only, [0; $n]);
                assert_eq!(r_only, [0; $n]);
                assert_eq!(plan.err(), Some(err));
                continue;
              }
              let sf = res_qr.unwrap();
              let sf_q = res_q.unwrap();
              let sf_r = res_r.unwrap();
              assert_eq!(q_only, sq);
              assert_eq!(r_only, sr);
              assert_eq!((sf_q.exact, sf_q.away), (sf.exact, sf.away));
              assert_eq!((sf_r.exact, sf_r.away), (sf.exact, sf.away));
              if let Some(rn) = res_none {
                let sf_n = rn.unwrap();
                assert_eq!((sf_n.exact, sf_n.away), (sf.exact, sf.away));
              }
              let plan = plan.unwrap();
              let (mut wq, mut wr) = ([<$limb>::MAX; $n], [<$limb>::MAX; $n]);
              let wf = if signed {
                $mod::division_into::<$n, true, false>(
                  Some(&mut wq),
                  Some(&mut wr),
                  a,
                  b,
                  plan,
                  mode,
                )
              } else {
                $mod::division_into::<$n, false, false>(
                  Some(&mut wq),
                  Some(&mut wr),
                  a,
                  b,
                  plan,
                  mode,
                )
              };
              assert_eq!(sq, wq);
              assert_eq!(sr, wr);
              assert_eq!((sf.exact, sf.away), (wf.exact, wf.away));
              let (eq, er, eexact, eaway) = oracle(x, y, mode);
              let r_signed = signed && !matches!(mode, DivMode::Multiple);
              assert_eq!(bigint::from_limbs(&sq, signed), eq);
              assert_eq!(bigint::from_limbs(&sr, r_signed), er);
              assert_eq!((sf.exact, sf.away), (eexact, eaway));
              if const { $n * LIMB_BITS <= 128 }
                && matches!(mode, DivMode::Truncate | DivMode::Euclid)
              {
                let to_u128 = |arr: &[$limb; $n]| -> u128 {
                  let mut raw = 0u128;
                  for (i, &w) in arr.iter().enumerate() {
                    raw |= (w as u128) << (i as u32 * LIMB_BITS);
                  }
                  if signed && arr[$n - 1] >> (LIMB_BITS - 1) != 0 && const { $n * LIMB_BITS < 128 }
                  {
                    raw |= (!0u128).unbounded_shl($n as u32 * LIMB_BITS);
                  }
                  raw
                };
                if signed {
                  let (ax, by) = (to_u128(a) as i128, to_u128(b) as i128);
                  let (nq, nr) = if matches!(mode, DivMode::Euclid) {
                    (ax.div_euclid(by), ax.rem_euclid(by))
                  } else {
                    (ax / by, ax % by)
                  };
                  assert_eq!(to_u128(&sq) as i128, nq);
                  assert_eq!(to_u128(&sr) as i128, nr);
                } else {
                  let (ax, by) = (to_u128(a), to_u128(b));
                  assert_eq!(to_u128(&sq), ax / by);
                  assert_eq!(to_u128(&sr), ax % by);
                }
              }
            }
            let small_mult = if signed {
              $mod::small_next_multiple_of_bits::<$n, true>(a, b, bits)
            } else {
              $mod::small_next_multiple_of_bits::<$n, false>(a, b, bits)
            };
            let writer_mult = {
              let plan = if signed {
                $mod::division_plan::<$n, true>(a, b, bits)
              } else {
                $mod::division_plan::<$n, false>(a, b, bits)
              };
              match plan {
                Ok(plan) => {
                  let mut out = [<$limb>::MAX; $n];
                  let flags = if signed {
                    $mod::division_into::<$n, true, false>(
                      None,
                      Some(&mut out),
                      a,
                      b,
                      plan,
                      DivMode::Multiple,
                    )
                  } else {
                    $mod::division_into::<$n, false, false>(
                      None,
                      Some(&mut out),
                      a,
                      b,
                      plan,
                      DivMode::Multiple,
                    )
                  };
                  let overflow = if signed {
                    $mod::finish_multiple::<$n, true>(&mut out, a, b, bits, plan, flags.exact)
                  } else {
                    $mod::finish_multiple::<$n, false>(&mut out, a, b, bits, plan, flags.exact)
                  };
                  Some((out, overflow))
                }
                Err(DivError::Zero) => None,
                Err(DivError::Overflow) => Some((*a, false)),
              }
            };
            assert_eq!(small_mult, writer_mult);
          }
        }
      };
      for &bits in $widths {
        check_sign(bits, false, &mut $seed);
        check_sign(bits, true, &mut $seed);
      }
    }};
  }

  let mut seed = 0x51a7_e7ad_e123_4567u64;
  if cfg!(miri) {
    check_layer!(b64, u64, 1, &[0u32, 1, 63, 64], seed);
    check_layer!(b64, u64, 2, &[65u32, 128], seed);
    check_layer!(b64, u64, 3, &[130u32, 192], seed);
    check_layer!(b64, u64, 4, &[255u32, 256], seed);
    check_layer!(b64, u64, 8, &[511u32, 512], seed);
    check_layer!(b32, u32, 1, &[0u32, 1, 31, 32], seed);
    check_layer!(b32, u32, 2, &[33u32, 64], seed);
    check_layer!(b32, u32, 5, &[159u32, 160], seed);
  } else {
    check_layer!(b64, u64, 1, &[0u32, 1, 7, 63, 64], seed);
    check_layer!(b64, u64, 2, &[0u32, 1, 65, 127, 128], seed);
    check_layer!(b64, u64, 3, &[1u32, 130, 191, 192], seed);
    check_layer!(b64, u64, 4, &[1u32, 130, 255, 256], seed);
    check_layer!(b64, u64, 8, &[1u32, 257, 511, 512], seed);
    check_layer!(b32, u32, 1, &[0u32, 1, 17, 31, 32], seed);
    check_layer!(b32, u32, 2, &[1u32, 33, 63, 64], seed);
    check_layer!(b32, u32, 5, &[1u32, 97, 159, 160], seed);
  }
}

#[test]
fn gcd_dirty_destinations() {
  use std::boxed::Box;

  use crate::int::signed::b64 as sb64;

  fn alternating<const N: usize>(first: u64, second: u64) -> Box<[u64; N]> {
    let mut v = vec![0u64; N];
    for (i, word) in v.iter_mut().enumerate() {
      *word = if i.is_multiple_of(2) { first } else { second };
    }
    v.into_boxed_slice().try_into().unwrap()
  }

  fn check_pair<const N: usize>(a: &[u64; N], b: &[u64; N]) {
    let ug = gcd(a, b);
    let uext = extended_gcd(a, b);
    let sg = sb64::gcd(a, b);
    let sext = sb64::extended_gcd(a, b);

    for (first, second) in [
      (u64::MAX, u64::MAX),
      (0xa5a5_a5a5_a5a5_a5a5, 0x5a5a_5a5a_5a5a_5a5a),
    ] {
      for place in [Work::Stack, Work::Heap] {
        let mut out = alternating::<N>(first, second);
        gcd_into_at::<N, false, false>(&mut out, a, b, place);
        assert_eq!(*out, ug);

        let mut out = alternating::<N>(first, second);
        gcd_into_at::<N, true, false>(&mut out, a, b, place);
        assert_eq!(*out, sg);

        let mut g = alternating::<N>(first, second);
        let mut x = alternating::<N>(second, first);
        let mut y = alternating::<N>(first, second);
        extended_gcd_into_at::<N, false, false>((&mut g, &mut x, &mut y), a, b, place);
        assert_eq!((*g, *x, *y), uext);

        let mut g = alternating::<N>(first, second);
        let mut x = alternating::<N>(second, first);
        let mut y = alternating::<N>(first, second);
        extended_gcd_into_at::<N, true, false>((&mut g, &mut x, &mut y), a, b, place);
        assert_eq!((*g, *x, *y), sext);
      }

      let mut out = alternating::<N>(first, second);
      gcd_into::<N, false, false>(&mut out, a, b);
      assert_eq!(*out, ug);

      let mut out = alternating::<N>(first, second);
      gcd_into::<N, true, false>(&mut out, a, b);
      assert_eq!(*out, sg);

      let mut g = alternating::<N>(first, second);
      let mut x = alternating::<N>(second, first);
      let mut y = alternating::<N>(first, second);
      extended_gcd_into::<N, false, false>((&mut g, &mut x, &mut y), a, b);
      assert_eq!((*g, *x, *y), uext);

      let mut g = alternating::<N>(first, second);
      let mut x = alternating::<N>(second, first);
      let mut y = alternating::<N>(first, second);
      extended_gcd_into::<N, true, false>((&mut g, &mut x, &mut y), a, b);
      assert_eq!((*g, *x, *y), sext);
    }
  }

  fn check_small<const N: usize>() {
    let zero = [0u64; N];
    let mut one = [0u64; N];
    one[0] = 1;
    let neg_one = [u64::MAX; N];
    let mut min = [0u64; N];
    min[N - 1] = 1u64 << 63;
    let mut low_zero = [0u64; N];
    low_zero[N - 1] = 0x1234_5678_9abc_def0;
    let mut dense = [0x9e37_79b9_7f4a_7c15u64; N];
    dense[0] |= 1;
    let mut neg_dense = [0xd1b5_4a32_d192_ed03u64; N];
    neg_dense[N - 1] |= 1u64 << 63;
    let samples = [zero, one, neg_one, min, low_zero, dense, neg_dense];
    for a in &samples {
      for b in &samples {
        check_pair(a, b);
      }
    }
  }

  fn check_threshold<const N: usize>() {
    let mut a_vec = vec![0u64; N];
    let mut b_vec = vec![0u64; N];
    let mut state = 0x736c_6174_6500_0001u64 ^ (N as u64);
    for (aw, bw) in a_vec.iter_mut().zip(&mut b_vec) {
      state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1);
      *aw = state;
      state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1);
      *bw = state;
    }
    a_vec[0] |= 1;
    b_vec[0] &= !1;
    a_vec[N - 1] |= 1u64 << 63;
    b_vec[N - 1] &= !(1u64 << 63);
    let a: Box<[u64; N]> = a_vec.into_boxed_slice().try_into().unwrap();
    let b: Box<[u64; N]> = b_vec.into_boxed_slice().try_into().unwrap();
    check_pair(&a, &b);

    // Pair with matching low zero limbs and an exact multiple.
    let mut c_vec = vec![0u64; N];
    c_vec[2..N - 1].copy_from_slice(&a[2..N - 1]);
    let mut d_vec = vec![0u64; N];
    d_vec[2..N / 2].copy_from_slice(&b[2..N / 2]);
    let c: Box<[u64; N]> = c_vec.into_boxed_slice().try_into().unwrap();
    let d: Box<[u64; N]> = d_vec.into_boxed_slice().try_into().unwrap();
    check_pair(&c, &d);
  }

  check_small::<1>();
  check_small::<2>();
  check_small::<4>();
  check_small::<8>();
  if !cfg!(miri) {
    check_threshold::<{ THRESHOLDS.gcdext_long - 1 }>();
    check_threshold::<{ THRESHOLDS.gcdext_long + 1 }>();
    check_threshold::<{ THRESHOLDS.gcd_long - 1 }>();
    check_threshold::<{ THRESHOLDS.gcd_long + 1 }>();
  }
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
#[test]
fn modular_dirty_destinations() {
  use std::boxed::Box;

  use crate::int::signed::b64 as sb64;

  fn dirty<const N: usize>(first: u64, second: u64) -> Box<[u64; N]> {
    let mut v = vec![0u64; N];
    for (i, word) in v.iter_mut().enumerate() {
      *word = if i.is_multiple_of(2) { first } else { second };
    }
    v.into_boxed_slice().try_into().unwrap()
  }

  fn check_width<const N: usize>(bits: u32) {
    let mut state = 0x4d4f_4455_4c41_5201u64 ^ (N as u64);
    let mut next = || -> u64 {
      state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1);
      state
    };
    let make_vec = |fill_limbs: usize, odd: bool, high_bit: bool, next: &mut dyn FnMut() -> u64| {
      let mut v = vec![0u64; N];
      for word in v.iter_mut().take(fill_limbs) {
        *word = next();
      }
      if fill_limbs > 0 {
        if odd {
          v[0] |= 1;
        } else {
          v[0] &= !1;
        }
        if high_bit {
          v[fill_limbs - 1] |= 1u64 << 63;
        } else {
          v[fill_limbs - 1] &= !(1u64 << 63);
        }
      }
      let out: Box<[u64; N]> = v.into_boxed_slice().try_into().unwrap();
      out
    };

    let a = make_vec(N, true, false, &mut next);
    let b = make_vec(N, false, false, &mut next);
    let a_neg = make_vec(N, true, true, &mut next);
    let b_neg = make_vec(N, false, true, &mut next);
    let mut exp_v = vec![0u64; N];
    exp_v[0] = 65_537;
    if N >= 2 {
      exp_v[1] = 0x0012_3456_789a_bcde;
    }
    let exp_pos: Box<[u64; N]> = exp_v.into_boxed_slice().try_into().unwrap();
    let mut exp_one_v = vec![0u64; N];
    exp_one_v[0] = 1;
    let exp_one: Box<[u64; N]> = exp_one_v.into_boxed_slice().try_into().unwrap();
    let exp_zero: Box<[u64; N]> = vec![0u64; N].into_boxed_slice().try_into().unwrap();

    let mod_full_odd = make_vec(N, true, false, &mut next);
    let mod_full_even = make_vec(N, false, false, &mut next);
    let short_limbs = if N > 1 { N / 2 } else { 1 };
    let mod_short_odd = make_vec(short_limbs, true, false, &mut next);
    let mut mod_one_v = vec![0u64; N];
    mod_one_v[0] = 1;
    let mod_one: Box<[u64; N]> = mod_one_v.into_boxed_slice().try_into().unwrap();
    let mod_neg_odd = make_vec(N, true, true, &mut next);

    let patterns = [
      (u64::MAX, u64::MAX),
      (0xa5a5_a5a5_a5a5_a5a5, 0x5a5a_5a5a_5a5a_5a5a),
    ];

    for (first, second) in patterns {
      for place in [Work::Stack, Work::Heap] {
        for m in [&mod_full_odd, &mod_short_odd, &mod_one] {
          assert!(inv_ring_ready(m, bits));
          let expected = inv_ring_bits(m, bits).unwrap();
          let mut out = dirty::<N>(first, second);
          assert!(inv_ring_row_into::<N, false>(&mut out, m, bits, place));
          assert_eq!(*out, expected);
        }

        // Mask operands to `bits` bits for Montgomery reduction.
        let mut ma = *a;
        let mut mb = *b;
        let mut mm = *mod_full_odd;
        if bits < (N as u32) * 64 {
          let keep = (bits / 64) as usize;
          let rem = bits % 64;
          let mask = (1u64 << rem) - 1;
          for arr in [&mut ma, &mut mb, &mut mm] {
            if rem != 0 {
              arr[keep] &= mask;
            }
            for w in &mut arr[keep + usize::from(rem != 0)..] {
              *w = 0;
            }
          }
          mm[0] |= 1;
        }
        let inv64 = inv_ring_bits(&[mm[0]], 64).unwrap()[0].wrapping_neg();
        assert!(montgomery_ready(&mm, inv64, bits));
        let mut out = dirty::<N>(first, second);
        assert!(mul_redc_row_into::<N, false>(
          &mut out, &ma, &mb, &mm, inv64, bits, place
        ));
        assert_eq!(*out, mul_redc_bits(&ma, &mb, &mm, inv64, bits).unwrap());

        let mut out = dirty::<N>(first, second);
        assert!(square_redc_row_into::<N, false>(
          &mut out, &ma, &mm, inv64, bits, place
        ));
        assert_eq!(*out, square_redc_bits(&ma, &mm, inv64, bits).unwrap());

        for m in [&mod_full_odd, &mod_full_even, &mod_short_odd, &mod_one] {
          let mut out = dirty::<N>(first, second);
          assert!(add_mod_row_into::<N, false>(&mut out, &a, &b, m, place));
          assert_eq!(*out, add_mod(&a, &b, m).unwrap());

          let mut out = dirty::<N>(first, second);
          assert!(sub_mod_row_into::<N, false>(&mut out, &a, &b, m, place));
          assert_eq!(*out, sub_mod(&a, &b, m).unwrap());

          let mut out = dirty::<N>(first, second);
          assert!(neg_mod_row_into::<N, false>(&mut out, &a, m, place));
          assert_eq!(*out, neg_mod(&a, m).unwrap());

          let mut out = dirty::<N>(first, second);
          assert!(mul_mod_row_into::<N, false>(&mut out, &a, &b, m, place));
          assert_eq!(*out, mul_mod(&a, &b, m).unwrap());

          for e in [&exp_zero, &exp_one, &exp_pos] {
            let mut out = dirty::<N>(first, second);
            assert!(pow_mod_row_into::<N, false>(&mut out, &a, e, m, place));
            assert_eq!(*out, pow_mod(&a, e, m).unwrap());
          }
        }

        for m in [&mod_full_odd, &mod_neg_odd, &mod_short_odd, &mod_one] {
          let mut out = dirty::<N>(first, second);
          assert!(sb64::signed_add_mod_row_into::<N, false>(
            &mut out, &a_neg, &b_neg, m, place
          ));
          assert_eq!(*out, sb64::add_mod(&a_neg, &b_neg, m).unwrap());

          let mut out = dirty::<N>(first, second);
          assert!(sb64::signed_sub_mod_row_into::<N, false>(
            &mut out, &a_neg, &b_neg, m, place
          ));
          assert_eq!(*out, sb64::sub_mod(&a_neg, &b_neg, m).unwrap());

          let mut out = dirty::<N>(first, second);
          assert!(sb64::signed_neg_mod_row_into::<N, false>(
            &mut out, &a_neg, m, place
          ));
          assert_eq!(*out, sb64::neg_mod(&a_neg, m).unwrap());

          let mut out = dirty::<N>(first, second);
          assert!(sb64::signed_mul_mod_row_into::<N, false>(
            &mut out, &a_neg, &b_neg, m, place
          ));
          assert_eq!(*out, sb64::mul_mod(&a_neg, &b_neg, m).unwrap());

          for e in [&exp_zero, &exp_one, &exp_pos] {
            let mut out = dirty::<N>(first, second);
            sb64::signed_pow_mod_nonneg_row_into::<N, false>(&mut out, &a_neg, e, m, place);
            assert_eq!(*out, sb64::pow_mod(&a_neg, e, m).unwrap().unwrap());
          }
        }
      }
    }
  }

  check_width::<1>(64);
  check_width::<1>(53);
  check_width::<2>(128);
  check_width::<4>(256);
  check_width::<4>(200);
  if !cfg!(miri) {
    check_width::<8>(512);
    check_width::<16>(1024);
    check_width::<64>(4096);
  }
}
