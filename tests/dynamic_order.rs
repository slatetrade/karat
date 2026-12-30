use core::{
  cmp::Ordering,
  hash::{Hash, Hasher},
};
use std::collections::HashMap;

use karat::{
  DynamicDecimal, Int, Uint,
  aliases::{D18, D38, D76, D307},
  traits::VariableScale,
  typenum::{U2, U18, U28, U38, U96, U160, U308, U1024},
  u1024,
};

/// Records exact hash inputs so tests verify identical hash feeds, not merely matching digests.
#[derive(Default, PartialEq, Eq, Debug)]
struct FeedRecorder {
  events: Vec<(&'static str, Vec<u8>)>,
}

impl Hasher for FeedRecorder {
  fn finish(&self) -> u64 {
    0
  }

  fn write(&mut self, bytes: &[u8]) {
    self.events.push(("bytes", bytes.to_vec()));
  }

  fn write_u8(&mut self, i: u8) {
    self.events.push(("u8", i.to_le_bytes().to_vec()));
  }

  fn write_i32(&mut self, i: i32) {
    self.events.push(("i32", i.to_le_bytes().to_vec()));
  }

  fn write_u64(&mut self, i: u64) {
    self.events.push(("u64", i.to_le_bytes().to_vec()));
  }

  fn write_usize(&mut self, i: usize) {
    self.events.push(("usize", i.to_le_bytes().to_vec()));
  }
}

fn hash_feed<T: Hash>(value: &T) -> FeedRecorder {
  let mut rec = FeedRecorder::default();
  value.hash(&mut rec);
  rec
}

/// Minimal exact unsigned big-integer (base 10^9) for independent cross-product comparison.
#[derive(Clone, PartialEq, Eq)]
struct BigUint10(Vec<u32>);

impl BigUint10 {
  const BASE: u64 = 1_000_000_000;

  fn from_u128(mut n: u128) -> Self {
    let mut limbs = Vec::new();
    while n > 0 {
      limbs.push((n % Self::BASE as u128) as u32);
      n /= Self::BASE as u128;
    }
    Self(limbs)
  }

  fn mul_pow10(&self, mut exp: u32) -> Self {
    if self.0.is_empty() || exp == 0 {
      return self.clone();
    }
    let mut out = self.0.clone();
    while exp > 0 {
      let step = exp.min(9);
      let factor = 10_u64.pow(step);
      let mut carry = 0_u64;
      for limb in &mut out {
        let prod = u64::from(*limb) * factor + carry;
        *limb = (prod % Self::BASE) as u32;
        carry = prod / Self::BASE;
      }
      if carry > 0 {
        out.push(carry as u32);
      }
      exp -= step;
    }
    Self(out)
  }

  fn cmp_big(&self, other: &Self) -> Ordering {
    self.0.len().cmp(&other.0.len()).then_with(|| {
      for (&a, &b) in self.0.iter().rev().zip(other.0.iter().rev()) {
        match a.cmp(&b) {
          Ordering::Equal => continue,
          ord => return ord,
        }
      }
      Ordering::Equal
    })
  }
}

/// Independent exact rational comparison of `(a, sa)` and `(b, sb)` for small gaps.
fn reference_cmp(a: i128, sa: i32, b: i128, sb: i32) -> Ordering {
  if a == 0 && b == 0 {
    return Ordering::Equal;
  }
  if a == 0 {
    return if b < 0 {
      Ordering::Greater
    } else {
      Ordering::Less
    };
  }
  if b == 0 {
    return if a < 0 {
      Ordering::Less
    } else {
      Ordering::Greater
    };
  }
  if (a < 0) != (b < 0) {
    return if a < 0 {
      Ordering::Less
    } else {
      Ordering::Greater
    };
  }
  let mag_a = BigUint10::from_u128(a.unsigned_abs());
  let mag_b = BigUint10::from_u128(b.unsigned_abs());
  let ord = if sa < sb {
    let gap = u32::try_from(i64::from(sb) - i64::from(sa)).expect("small gap");
    mag_a.mul_pow10(gap).cmp_big(&mag_b)
  } else {
    let gap = u32::try_from(i64::from(sa) - i64::from(sb)).expect("small gap");
    mag_a.cmp_big(&mag_b.mul_pow10(gap))
  };
  if a < 0 { ord.reverse() } else { ord }
}

#[test]
fn const_digits_normalize_and_compare() {
  const A: D18 = match D18::parse("12.3400") {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const B: D18 = match D18::parse("12.34") {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const NORM_A: D18 = A.normalize();
  const CMP_AB: Ordering = A.compare(&B);
  const COEFF_DIGITS: u32 = A.coefficient_digits();
  const SIG_DIGITS: u32 = A.significant_digits();
  const INT_A: bool = A.is_integer();
  const INT_HUNDRED: bool = match D18::parse("1.00") {
    Ok(v) => v.is_integer(),
    Err(_) => panic!("valid"),
  };

  assert_eq!(NORM_A.into_parts(), (1234, 2));
  assert_eq!(CMP_AB, Ordering::Equal);
  assert_eq!(COEFF_DIGITS, 6);
  assert_eq!(SIG_DIGITS, 4);
  const { assert!(!INT_A) };
  const { assert!(INT_HUNDRED) };

  // Const min_ref / max_ref tie rules: min returns first, max returns last.
  const MIN_AB: &D18 = A.min_ref(&B);
  const MAX_AB: &D18 = A.max_ref(&B);
  assert_eq!(MIN_AB.into_parts(), (123400, 4));
  assert_eq!(MAX_AB.into_parts(), (1234, 2));
}

#[test]
fn min_scale_normalization_and_significant_digits() {
  // 100 @ (i32::MIN + 1) can drop only 1 zero before hitting i32::MIN,
  // while significant_digits is uncapped and equals 1.
  let near_min = D18::from_parts(100, i32::MIN + 1).expect("valid");
  let norm = near_min.normalize();
  assert_eq!(norm.into_parts(), (10, i32::MIN));
  assert_eq!(near_min.coefficient_digits(), 3);
  assert_eq!(near_min.significant_digits(), 1);
  assert_eq!(norm.coefficient_digits(), 2);
  assert_eq!(norm.significant_digits(), 1);
  assert!(near_min.is_integer());
  assert!(norm.is_integer());
  assert_eq!(near_min, norm);
  assert_eq!(hash_feed(&near_min), hash_feed(&norm));

  // Already at i32::MIN cannot drop further, still equal and same hash feed.
  let at_min = D18::from_parts(10, i32::MIN).expect("valid");
  assert_eq!(at_min.normalize().into_parts(), (10, i32::MIN));
  assert_eq!(at_min.significant_digits(), 1);
  assert_eq!(near_min, at_min);
  assert_eq!(hash_feed(&near_min), hash_feed(&at_min));

  // Negative near i32::MIN behaves identically.
  let neg_near_min = D18::from_parts(-100, i32::MIN + 1).expect("valid");
  assert_eq!(neg_near_min.normalize().into_parts(), (-10, i32::MIN));
  assert_eq!(neg_near_min.significant_digits(), 1);
  assert_eq!(
    hash_feed(&neg_near_min),
    hash_feed(&D18::from_parts(-10, i32::MIN).expect("valid"))
  );

  // Zero at any scale normalizes to 0 @ 0 and has 1 coefficient and significant digit.
  for scale in [i32::MIN, -5, 0, 5, i32::MAX] {
    let z = D18::from_parts(0, scale).expect("zero");
    assert_eq!(z.normalize().into_parts(), (0, 0));
    assert_eq!(z.coefficient_digits(), 1);
    assert_eq!(z.significant_digits(), 1);
    assert!(z.is_integer());
  }

  // Positive integers with trailing zeros normalize into negative scale.
  let k = D18::from_parts(12000, 0).expect("valid");
  assert_eq!(k.normalize().into_parts(), (12, -3));
  assert_eq!(k.coefficient_digits(), 5);
  assert_eq!(k.significant_digits(), 2);
  assert!(k.is_integer());

  // Integrality boundary: scale == D is always false for nonzero, scale == zeros is true.
  let ten_at_1 = DynamicDecimal::<U2, i8>::from_parts(10, 1).expect("valid");
  let ten_at_2 = DynamicDecimal::<U2, i8>::from_parts(10, 2).expect("valid");
  let one_at_max = D18::from_parts(1, i32::MAX).expect("valid");
  assert!(ten_at_1.is_integer());
  assert!(!ten_at_2.is_integer());
  assert!(!one_at_max.is_integer());
}

#[test]
fn ordering_matches_bigint_reference_with_antisymmetry_and_transitivity() {
  let coeffs: &[i64] = &[
    -999_999_999_999_999_999,
    -1000,
    -150,
    -15,
    -10,
    -5,
    -2,
    -1,
    0,
    1,
    2,
    5,
    10,
    15,
    150,
    1000,
    999_999_999_999_999_999,
  ];
  let scales: &[i32] = &[-3, -1, 0, 1, 2, 4];

  let mut values = Vec::new();
  for &c in coeffs {
    for &s in scales {
      values.push((c, s, D18::from_parts(c, s).expect("valid")));
    }
  }

  for &(ca, sa, a) in &values {
    for &(cb, sb, b) in &values {
      let expected = reference_cmp(i128::from(ca), sa, i128::from(cb), sb);
      assert_eq!(a.cmp(&b), expected, "a=({ca},{sa}) b=({cb},{sb})");
      assert_eq!(a.compare(&b), expected);
      assert_eq!(a.partial_cmp(&b), Some(expected));
      assert_eq!(a == b, expected == Ordering::Equal);
      assert_eq!(b.cmp(&a), expected.reverse());
      if expected == Ordering::Equal {
        assert_eq!(
          hash_feed(&a),
          hash_feed(&b),
          "hash mismatch ({ca},{sa}) vs ({cb},{sb})"
        );
      }
    }
  }

  // Transitivity over a representative subset (full triple sweep outside Miri).
  let subset_len = if cfg!(miri) { 12 } else { 24 };
  let step = (values.len() / subset_len).max(1);
  let sample: Vec<_> = values.iter().step_by(step).map(|&(_, _, v)| v).collect();
  for &a in &sample {
    for &b in &sample {
      if a <= b {
        for &c in &sample {
          if b <= c {
            assert!(a <= c, "transitivity failed for {a:?}, {b:?}, {c:?}");
          }
        }
      }
    }
  }
}

#[test]
fn extreme_scale_endpoints_and_mixed_limb_boundaries() {
  // +/- 1 at opposite scale endpoints.
  let neg_min = D18::from_parts(-1, i32::MIN).expect("valid");
  let neg_max = D18::from_parts(-1, i32::MAX).expect("valid");
  let zero_min = D18::from_parts(0, i32::MIN).expect("valid");
  let zero_max = D18::from_parts(0, i32::MAX).expect("valid");
  let pos_max = D18::from_parts(1, i32::MAX).expect("valid");
  let pos_min = D18::from_parts(1, i32::MIN).expect("valid");

  assert!(neg_min < neg_max);
  assert!(neg_max < zero_min);
  assert_eq!(zero_min, zero_max);
  assert!(zero_max < pos_max);
  assert!(pos_max < pos_min);
  assert_eq!(pos_min.cmp(&pos_max), Ordering::Greater);
  assert_eq!(neg_min.cmp(&neg_max), Ordering::Less);

  // Gap = D vs D - 1 boundary at D = 2.
  type D2 = DynamicDecimal<U2, i8>;
  let one_0 = D2::from_parts(1, 0).expect("1");
  let n99_2 = D2::from_parts(99, 2).expect("0.99");
  let n99_1 = D2::from_parts(99, 1).expect("9.9");
  assert!(one_0 > n99_2);
  assert!(one_0 < n99_1);
  assert!(D2::from_parts(-1, 0).expect("-1") < D2::from_parts(-99, 2).expect("-0.99"));
  assert!(D2::from_parts(-1, 0).expect("-1") > D2::from_parts(-99, 1).expect("-9.9"));

  // Mixed limb boundaries across 32-bit, 64-bit, 128-bit, 160-bit, 256-bit, and 1024-bit rows.
  let boundaries = [
    "4294967295",                   // 2^32 - 1
    "4294967296",                   // 2^32
    "4294967297",                   // 2^32 + 1
    "18446744073709551615",         // 2^64 - 1
    "18446744073709551616",         // 2^64
    "18446744073709551617",         // 2^64 + 1
    "1000000000000000000000000000", // 10^27
    "9999999999999999999999999999", // 10^28 - 1
  ];
  type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  type Wide32 = DynamicDecimal<U38, Int<U160, [u32; 5]>>;

  for s in boundaries {
    let a = Compact28::parse(s).expect("compact");
    let b = D38::parse(&format!("{s}.000")).expect("d38");
    let c = Wide32::parse(&format!("{s}.000000")).expect("wide32");
    let d = D76::parse(&format!("{s}.0000000000")).expect("d76");

    assert_eq!(
      a.normalize().as_repr().to_string(),
      b.normalize().as_repr().to_string()
    );
    assert_eq!(b.normalize().scale(), c.normalize().scale());
    assert_eq!(c.normalize().scale(), d.normalize().scale());
    assert_eq!(hash_feed(&a), hash_feed(&b), "u32-small vs i128 for {s}");
    assert_eq!(hash_feed(&b), hash_feed(&c), "i128 vs u32-wide for {s}");
    assert_eq!(hash_feed(&c), hash_feed(&d), "u32-wide vs u64-wide for {s}");

    // Also test negative boundaries and wide comparison.
    let neg_c = Wide32::parse(&format!("-{s}.000")).expect("neg wide32");
    let neg_c2 = Wide32::parse(&format!("-{s}")).expect("neg wide32 plain");
    assert_eq!(neg_c, neg_c2);
    assert!(neg_c < c);
    assert_eq!(hash_feed(&neg_c), hash_feed(&neg_c2));
    assert_eq!(neg_c.coefficient_digits(), s.len() as u32 + 3);
    assert_eq!(
      neg_c.significant_digits(),
      s.trim_end_matches('0').len() as u32
    );
    assert!(neg_c.is_integer());
  }

  // 1024-bit 308-digit boundary in both u1024 ([u64; 16]) and Uint<U1024, [u32; 32]>.
  type Max64 = DynamicDecimal<U308, u1024>;
  type Max32 = DynamicDecimal<U308, Uint<U1024, [u32; 32]>>;
  let nines_308 = "9".repeat(308);
  let ten_307 = format!("1{}", "0".repeat(307));

  let m64_max = Max64::parse(&format!("{nines_308}e-308")).expect("max u64 @ 308");
  let m64_one = Max64::parse("1").expect("1 @ 0");
  let m64_99 = Max64::parse("99").expect("99 @ 0");
  let m64_max_307 = Max64::parse(&format!("{nines_308}e-307")).expect("max u64 @ 307");
  assert!(m64_one > m64_max);
  assert!(m64_one < m64_max_307);
  // 99 * 10^307 overflows u1024 during alignment, proving 99 > (10^308 - 1) * 10^-307.
  assert!(m64_99 > m64_max_307);
  assert_eq!(m64_max.coefficient_digits(), 308);
  assert_eq!(m64_max.significant_digits(), 308);

  let m64_pow = Max64::parse(&format!("{ten_307}e-307")).expect("10^307 @ 307 == 1");
  let m32_pow = Max32::parse(&format!("{ten_307}e-307")).expect("10^307 @ 307 u32 == 1");
  assert_eq!(m64_pow, m64_one);
  assert!(m64_pow.is_integer());
  assert_eq!(m64_pow.coefficient_digits(), 308);
  assert_eq!(m64_pow.significant_digits(), 1);
  assert_eq!(m64_pow.normalize().into_parts(), (u1024::ONE, 0));
  assert_eq!(m32_pow.coefficient_digits(), 308);
  assert_eq!(m32_pow.significant_digits(), 1);
  assert!(m32_pow.is_integer());
  assert_eq!(hash_feed(&m64_pow), hash_feed(&m64_one));
  assert_eq!(hash_feed(&m64_pow), hash_feed(&m32_pow));

  // D307 signed negative 307-digit power of ten.
  let neg_ten_306 = format!("-1{}e-306", "0".repeat(306));
  let d307_neg_one = D307::parse("-1").expect("-1");
  let d307_scaled = D307::parse(&neg_ten_306).expect("-10^306 @ 306");
  assert_eq!(d307_neg_one, d307_scaled);
  assert_eq!(d307_scaled.significant_digits(), 1);
  assert!(d307_scaled.is_integer());
  assert_eq!(hash_feed(&d307_neg_one), hash_feed(&d307_scaled));
}

#[test]
fn hash_feeds_and_hashmap_lookup() {
  let pos1 = D18::from_parts(15, 1).expect("1.5");
  let pos2 = D18::from_parts(150, 2).expect("1.50");
  let pos3 = D18::from_parts(150_000, 5).expect("1.50000");
  assert_eq!(pos1, pos2);
  assert_eq!(pos2, pos3);
  assert_eq!(hash_feed(&pos1), hash_feed(&pos2));
  assert_eq!(hash_feed(&pos2), hash_feed(&pos3));

  let neg1 = D18::from_parts(-15, 1).expect("-1.5");
  let neg2 = D18::from_parts(-150, 2).expect("-1.50");
  let neg3 = D18::from_parts(-150_000, 5).expect("-1.50000");
  assert_eq!(neg1, neg2);
  assert_eq!(neg2, neg3);
  assert_eq!(hash_feed(&neg1), hash_feed(&neg2));
  assert_eq!(hash_feed(&neg2), hash_feed(&neg3));
  assert_ne!(hash_feed(&pos1), hash_feed(&neg1));

  let zeros = [
    D18::from_parts(0, i32::MIN).expect("0@min"),
    D18::from_parts(0, -10).expect("0@-10"),
    D18::from_parts(0, 0).expect("0@0"),
    D18::from_parts(0, 4).expect("0@4"),
    D18::from_parts(0, i32::MAX).expect("0@max"),
  ];
  for z in &zeros {
    assert_eq!(*z, zeros[0]);
    assert_eq!(hash_feed(z), hash_feed(&zeros[0]));
    assert_ne!(hash_feed(z), hash_feed(&pos1));
    assert_ne!(hash_feed(z), hash_feed(&neg1));
  }

  let mut map: HashMap<D18, &str> = HashMap::new();
  map.insert(pos1, "one_and_a_half");
  map.insert(neg1, "minus_one_and_a_half");
  map.insert(zeros[0], "zero");

  assert_eq!(map.get(&pos2), Some(&"one_and_a_half"));
  assert_eq!(map.get(&pos3), Some(&"one_and_a_half"));
  assert_eq!(map.get(&neg2), Some(&"minus_one_and_a_half"));
  assert_eq!(map.get(&neg3), Some(&"minus_one_and_a_half"));
  for z in &zeros {
    assert_eq!(map.get(z), Some(&"zero"));
  }
  assert_eq!(map.len(), 3);
}

#[test]
fn tie_selection_for_min_max_and_refs() {
  let a = D18::from_parts(15, 1).expect("1.5");
  let b = D18::from_parts(150, 2).expect("1.50");
  assert_eq!(a, b);

  // Ord::min returns first; Ord::max returns last.
  assert_eq!(a.min(b).into_parts(), (15, 1));
  assert_eq!(b.min(a).into_parts(), (150, 2));
  assert_eq!(a.max(b).into_parts(), (150, 2));
  assert_eq!(b.max(a).into_parts(), (15, 1));

  // min_ref returns first; max_ref returns last (exact pointer identity).
  assert!(core::ptr::eq(a.min_ref(&b), &a));
  assert!(core::ptr::eq(b.min_ref(&a), &b));
  assert!(core::ptr::eq(a.max_ref(&b), &b));
  assert!(core::ptr::eq(b.max_ref(&a), &a));

  // Non-equal pairs return the true smaller/larger reference.
  let c = D18::from_parts(16, 1).expect("1.6");
  assert!(core::ptr::eq(a.min_ref(&c), &a));
  assert!(core::ptr::eq(c.min_ref(&a), &a));
  assert!(core::ptr::eq(a.max_ref(&c), &c));
  assert!(core::ptr::eq(c.max_ref(&a), &c));
}

fn check_generic<T: VariableScale>(a: &T, b: &T) {
  assert_eq!(a.compare(b), Ordering::Equal);
  assert_eq!(a, b);
  assert_eq!(hash_feed(a), hash_feed(b));
  assert!(core::ptr::eq(a.min_ref(b), a));
  assert!(core::ptr::eq(a.max_ref(b), b));
  assert_eq!(a.normalize().scale(), b.normalize().scale());
  assert_eq!(a.significant_digits(), b.significant_digits());
  assert_eq!(a.is_integer(), b.is_integer());
}

#[test]
fn generic_variable_scale_order_and_hash() {
  let a = DynamicDecimal::<U18, u64>::parse("15.0").expect("15.0");
  let b = DynamicDecimal::<U18, u64>::parse("15.000").expect("15.000");
  check_generic(&a, &b);
  assert_eq!(a.coefficient_digits(), 3);
  assert_eq!(b.coefficient_digits(), 5);
  assert_eq!(a.significant_digits(), 2);
  assert!(a.is_integer());
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_order_hash_and_tie_reads() {
  use std::rc::Rc;

  use karat::{
    traits::ArrayInteger,
    typenum::{U76, U256},
  };

  type BoxedSmall = DynamicDecimal<U28, Int<U96, Box<[u32; 3]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

  let b1 = BoxedSmall::parse("-15.0").expect("b1");
  let b2 = BoxedSmall::parse("-15.000").expect("b2");
  let b1_ptr = b1.as_repr().as_limbs().as_ptr();
  let b2_ptr = b2.as_repr().as_limbs().as_ptr();
  assert!(!core::ptr::eq(b1_ptr, b2_ptr));
  check_generic(&b1, &b2);
  assert!(core::ptr::eq(
    b1.min_ref(&b2).as_repr().as_limbs().as_ptr(),
    b1_ptr
  ));
  assert!(core::ptr::eq(
    b1.max_ref(&b2).as_repr().as_limbs().as_ptr(),
    b2_ptr
  ));
  assert_eq!(hash_feed(&b1), hash_feed(&D18::parse("-15").expect("d18")));
  assert_eq!(b1.clone().min(b2.clone()).scale(), 1);
  assert_eq!(b1.clone().max(b2.clone()).scale(), 3);

  let r1 = RcWide::parse("1234567890123456789000.00").expect("r1");
  let r2 = RcWide::parse("1234567890123456789000").expect("r2");
  let r1_ptr = r1.as_repr().as_limbs().as_ptr();
  let r2_ptr = r2.as_repr().as_limbs().as_ptr();
  assert!(!core::ptr::eq(r1_ptr, r2_ptr));
  check_generic(&r1, &r2);
  assert!(core::ptr::eq(
    r1.min_ref(&r2).as_repr().as_limbs().as_ptr(),
    r1_ptr
  ));
  assert!(core::ptr::eq(
    r1.max_ref(&r2).as_repr().as_limbs().as_ptr(),
    r2_ptr
  ));
  assert_eq!(r1.coefficient_digits(), 24);
  assert_eq!(r1.significant_digits(), 19);
  assert!(r1.is_integer());
  assert_eq!(r1.normalize().scale(), -3);

  let mut map: HashMap<RcWide, u8> = HashMap::new();
  map.insert(r1, 7);
  assert_eq!(map.get(&r2), Some(&7));
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn arc_order_and_hash() {
  use std::sync::Arc;

  use karat::typenum::{U76, U256};

  type ArcWide = DynamicDecimal<U76, Uint<U256, Arc<[u64; 4]>>>;
  let a1 = ArcWide::parse("15.00").expect("a1");
  let a2 = ArcWide::parse("15.0000").expect("a2");
  check_generic(&a1, &a2);
  assert_eq!(hash_feed(&a1), hash_feed(&D18::parse("15").expect("d18")));
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_arc_order_and_hash() {
  use karat::typenum::{U76, U256};

  type TriWide = DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>;
  let t1 = TriWide::parse("-0.00").expect("t1");
  let t2 = TriWide::parse("0e100").expect("t2");
  check_generic(&t1, &t2);
  assert_eq!(hash_feed(&t1), hash_feed(&D18::ZERO));
}
