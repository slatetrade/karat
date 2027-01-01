//! Integration tests for parsing, formatting, digit counts, normalization, ordering, and hashing
//! on [`DynamicDecimal<D, Growable>`].
#![cfg(any(feature = "std", feature = "alloc"))]

use std::{
  cmp::Ordering,
  collections::hash_map::DefaultHasher,
  hash::{Hash, Hasher},
};

use karat::{
  DecimalLimits, DynamicDecimal, DynamicDecimalError, Growable,
  aliases::{D18, D76, D307},
  typenum::{U1, U18, U76, U307, U309, U4096, U1048576},
};

fn hash_of<T: Hash>(value: &T) -> u64 {
  let mut h = DefaultHasher::new();
  value.hash(&mut h);
  h.finish()
}

#[test]
fn parse_limits_error_order_and_d_plus_32_byte_ceiling() {
  type G1 = DynamicDecimal<U1, Growable>;
  type G4096 = DynamicDecimal<U4096, Growable>;
  type GMax = DynamicDecimal<U1048576, Growable>;

  // Default byte ceiling is max(4096, D + 32): at D = 4096, 4128 bytes allowed, 4129 rejected.
  let exact_ceiling = format!("0.{}1", "0".repeat(4125));
  assert_eq!(exact_ceiling.len(), 4128);
  let parsed = G4096::parse(&exact_ceiling).unwrap();
  assert_eq!(parsed.scale(), 4126);
  assert_eq!(parsed.coefficient_digits(), 1);
  assert_eq!(parsed.to_string(), "1e-4126");

  let one_past = format!("0.{}1", "0".repeat(4126));
  assert_eq!(one_past.len(), 4129);
  assert_eq!(
    G4096::parse(&one_past),
    Err(DynamicDecimalError::LimitExceeded)
  );

  // Explicit limits tighten the ceiling and check |scale| even on zero.
  let tight = DecimalLimits {
    max_bytes: 12,
    max_digits: 5,
    max_abs_scale: 3,
  };
  assert_eq!(G4096::parse_with_limits("0.000", tight).unwrap().scale(), 3);
  assert_eq!(
    G4096::parse_with_limits("0.0000", tight),
    Err(DynamicDecimalError::LimitExceeded)
  );
  assert_eq!(
    G4096::parse_with_limits("123456", tight),
    Err(DynamicDecimalError::LimitExceeded)
  );
  assert_eq!(
    G4096::parse_with_limits("0000000000001", tight),
    Err(DynamicDecimalError::LimitExceeded)
  );

  // Error precedence: empty, syntax, non-finite, scale bounds (including zero), type cap.
  assert_eq!(G4096::parse(""), Err(DynamicDecimalError::Empty));
  assert_eq!(
    G4096::parse("1.2.3"),
    Err(DynamicDecimalError::InvalidSyntax)
  );
  assert_eq!(G4096::parse("NaN"), Err(DynamicDecimalError::NotFinite));
  assert_eq!(
    G4096::parse("-Infinity"),
    Err(DynamicDecimalError::NotFinite)
  );
  assert_eq!(
    G4096::parse("0e-2147483649"),
    Err(DynamicDecimalError::ScaleOutOfRange)
  );
  assert_eq!(
    G4096::parse("0e2147483649"),
    Err(DynamicDecimalError::ScaleOutOfRange)
  );
  assert_eq!(G1::parse("10"), Err(DynamicDecimalError::OutOfRange));
  assert_eq!(G1::parse("1.0"), Err(DynamicDecimalError::OutOfRange));

  // Leading zeros ignored; signed negative zero becomes zero keeping scale.
  let z = GMax::parse("-0000.000").unwrap();
  assert!(z.is_zero() && !z.is_negative());
  assert_eq!(z.scale(), 3);
  assert_eq!(z.to_string(), "0.000");

  // Chunk split boundaries at 18, 19, 20, and 38 digits round-trip identically.
  for n in [1_usize, 18, 19, 20, 38, 39, 309, 4096] {
    let text: String = (0..n).map(|i| char::from(b'1' + (i % 9) as u8)).collect();
    let v: G4096 = text.parse().unwrap();
    assert_eq!(v.coefficient_digits(), n as u32);
    assert_eq!(v.significant_digits(), n as u32);
    assert_eq!(v.to_string(), text);
    let neg_text = format!("-{text}");
    let nv: G4096 = neg_text.parse().unwrap();
    assert_eq!(nv.to_string(), neg_text);
  }
}

#[test]
fn all_four_formats_extremes_and_fixed_parity() {
  type G18 = DynamicDecimal<U18, Growable>;
  type G76 = DynamicDecimal<U76, Growable>;
  type G307 = DynamicDecimal<U307, Growable>;

  let samples = [
    "0",
    "0.00",
    "0e-2147483647",
    "0e2147483648",
    "1.5",
    "1.50",
    "-12.3400",
    "1e-2147483647",
    "-1e2147483648",
    "123456789012345678",
    "1234567890123456.78",
    "12e3",
  ];

  for s in samples {
    let f = D18::parse(s).unwrap();
    let g = G18::parse(s).unwrap();
    assert_eq!(g.to_string(), f.to_string(), "{s}");
    assert_eq!(format!("{g:.4}"), format!("{f:.4}"), "{s}");
    assert_eq!(format!("{g:e}"), format!("{f:e}"), "{s}");
    assert_eq!(format!("{g:E}"), format!("{f:E}"), "{s}");
    assert_eq!(format!("{g:#e}"), format!("{f:#e}"), "{s}");
    assert_eq!(format!("{g:#E}"), format!("{f:#E}"), "{s}");
    assert_eq!(g.coefficient_digits(), f.coefficient_digits(), "{s}");
    assert_eq!(g.significant_digits(), f.significant_digits(), "{s}");
    assert_eq!(g.is_integer(), f.is_integer(), "{s}");
    assert_eq!(hash_of(&g), hash_of(&f), "{s}");
  }

  let wide76 = format!("-{}.0000", "9876543210".repeat(7));
  let f76 = D76::parse(&wide76).unwrap();
  let g76 = G76::parse(&wide76).unwrap();
  assert_eq!(g76.to_string(), f76.to_string());
  assert_eq!(format!("{g76:e}"), format!("{f76:e}"));
  assert_eq!(format!("{g76:#e}"), format!("{f76:#e}"));
  assert_eq!(hash_of(&g76), hash_of(&f76));

  let wide307 = format!("1{}00000000000000000000", "23456789".repeat(35));
  let f307 = D307::parse(&wide307).unwrap();
  let g307 = G307::parse(&wide307).unwrap();
  assert_eq!(g307.to_string(), f307.to_string());
  assert_eq!(g307.coefficient_digits(), f307.coefficient_digits());
  assert_eq!(g307.significant_digits(), f307.significant_digits());
  assert_eq!(hash_of(&g307), hash_of(&f307));
}

#[test]
fn ordering_normalization_hashing_and_is_integer_at_extremes() {
  type G309 = DynamicDecimal<U309, Growable>;
  type G4096 = DynamicDecimal<U4096, Growable>;

  // Equal numeric values across scales compare equal and hash identically.
  let a = G4096::parse("12.34").unwrap();
  let b = G4096::parse("12.340000000000000000000000").unwrap();
  let c = G4096::parse("1234e-2").unwrap();
  assert_eq!(a, b);
  assert_eq!(b, c);
  assert_eq!(hash_of(&a), hash_of(&b));
  assert_eq!(hash_of(&b), hash_of(&c));
  assert_eq!(b.normalize().to_string(), "12.34");
  assert_eq!(b.normalize().scale(), 2);
  assert!(core::ptr::eq(a.min_ref(&b), &a));
  assert!(core::ptr::eq(a.max_ref(&b), &b));

  // All zeros compare equal and share one hash.
  let z0 = G4096::parse("0").unwrap();
  let zmin = G4096::parse("0e2147483648").unwrap();
  let zmax = G4096::parse("0e-2147483647").unwrap();
  assert_eq!(z0, zmin);
  assert_eq!(z0, zmax);
  assert_eq!(hash_of(&z0), hash_of(&zmin));
  assert_eq!(hash_of(&z0), hash_of(&zmax));
  assert_eq!(zmin.normalize().scale(), 0);
  assert_eq!(zmax.normalize().scale(), 0);

  // Normalization stops at i32::MIN while significant_digits and is_integer still count all zeros.
  let at_floor = G309::parse("100000000000000000000e2147483648").unwrap();
  assert_eq!(at_floor.scale(), i32::MIN);
  assert_eq!(at_floor.coefficient_digits(), 21);
  assert_eq!(at_floor.significant_digits(), 1);
  assert!(at_floor.is_integer());
  assert_eq!(at_floor.normalize().scale(), i32::MIN);
  assert_eq!(at_floor.normalize().coefficient_digits(), 21);

  let just_above_floor = G309::parse("10000e2147483646").unwrap(); // scale = i32::MIN + 2
  let norm_floor = just_above_floor.normalize();
  assert_eq!(norm_floor.scale(), i32::MIN);
  assert_eq!(norm_floor.coefficient_digits(), 3); // dropped only 2 of 4 zeros
  assert_eq!(hash_of(&just_above_floor), hash_of(&norm_floor));

  // Exact integer detection with >19 trailing zeros past the decimal point.
  let int_30 = G4096::parse(&format!("7.{}", "0".repeat(30))).unwrap();
  assert!(int_30.is_integer());
  assert_eq!(int_30.significant_digits(), 1);
  let non_int = G4096::parse(&format!("7.{}1", "0".repeat(29))).unwrap();
  assert!(!non_int.is_integer());

  // Multi-scale ordering including gap >= D, equal-order alignment, and negative reversal.
  let huge = G4096::parse("1e5000").unwrap();
  let small_fine = G4096::parse("9.9999999999999999999999").unwrap();
  assert_eq!(huge.compare(&small_fine), Ordering::Greater);
  assert_eq!(
    G4096::parse("-1e5000")
      .unwrap()
      .compare(&G4096::parse("-1").unwrap()),
    Ordering::Less
  );

  // Equal adjusted order across wide scale gap (gap = 40, > 2 chunks).
  let left = G4096::parse("123456789012345678901234567890").unwrap();
  let right_eq = G4096::parse(&format!(
    "123456789012345678901234567890.{}",
    "0".repeat(40)
  ))
  .unwrap();
  let right_gt = G4096::parse(&format!(
    "123456789012345678901234567890.{}1",
    "0".repeat(39)
  ))
  .unwrap();
  assert_eq!(left.compare(&right_eq), Ordering::Equal);
  assert_eq!(left.compare(&right_gt), Ordering::Less);
  assert_eq!(hash_of(&left), hash_of(&right_eq));
}
