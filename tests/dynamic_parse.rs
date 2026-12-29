use core::str::FromStr;

use karat::{
  DecimalLimits, DynamicDecimal, DynamicDecimalError, Int, Uint,
  aliases::{D18, D38, D76, D307},
  traits::VariableScale,
  typenum::{U2, U9, U18, U19, U28, U32, U38, U76, U96, U128, U160, U256, U308, U1024},
  u1024,
};

const ALL_OPEN: DecimalLimits = DecimalLimits {
  max_bytes: u32::MAX,
  max_digits: u32::MAX,
  max_abs_scale: u32::MAX,
};

/// Independent reference parser for valid finite decimal strings with `|coeff| < 2^128`.
fn reference_parse(text: &str) -> (i128, i32) {
  let bytes = text.as_bytes();
  let mut pos = 0;
  let negative = bytes[0] == b'-';
  if negative || bytes[0] == b'+' {
    pos += 1;
  }
  let mut coeff: u128 = 0;
  let mut frac: i128 = 0;
  let mut seen_point = false;
  while pos < bytes.len() && bytes[pos] != b'e' && bytes[pos] != b'E' {
    let b = bytes[pos];
    if b == b'.' {
      seen_point = true;
    } else if b.is_ascii_digit() {
      coeff = coeff * 10 + u128::from(b - b'0');
      if seen_point {
        frac += 1;
      }
    }
    pos += 1;
  }
  let mut exp: i128 = 0;
  if pos < bytes.len() {
    pos += 1;
    let mut exp_neg = false;
    if bytes[pos] == b'-' || bytes[pos] == b'+' {
      exp_neg = bytes[pos] == b'-';
      pos += 1;
    }
    while pos < bytes.len() {
      let b = bytes[pos];
      if b.is_ascii_digit() {
        exp = exp * 10 + i128::from(b - b'0');
      }
      pos += 1;
    }
    if exp_neg {
      exp = -exp;
    }
  }
  let scale = i32::try_from(frac - exp).expect("reference scale in i32");
  let signed = if coeff == 0 {
    0
  } else if negative {
    -(coeff as i128)
  } else {
    coeff as i128
  };
  (signed, scale)
}

#[test]
fn const_parse_across_inline_storages() {
  const P1: D18 = match D18::parse("001.200e2") {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const P2: DynamicDecimal<U28, Int<U96, [u32; 3]>> =
    match DynamicDecimal::<U28, Int<U96, [u32; 3]>>::parse("-123_456.789_000e-3") {
      Ok(v) => v,
      Err(_) => panic!("valid"),
    };
  const P3: DynamicDecimal<U18, i64> = match DynamicDecimal::<U18, i64>::parse_with_limits(
    "42.50",
    DecimalLimits {
      max_bytes: 5,
      max_digits: 4,
      max_abs_scale: 2,
    },
  ) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const P4: DynamicDecimal<U76, Int<U256, [u64; 4]>> =
    match DynamicDecimal::<U76, Int<U256, [u64; 4]>>::parse("100000000000000000000.00") {
      Ok(v) => v,
      Err(_) => panic!("valid"),
    };

  assert_eq!(P1.into_parts(), (1200, 1));
  assert_eq!(P2.scale(), 9);
  assert!(P2.is_negative());
  assert_eq!(P2.as_repr().to_string(), "-123456789000");
  assert_eq!(P3.into_parts(), (4250, 2));
  assert_eq!(P4.scale(), 2);
  assert_eq!(P4.as_repr().to_string(), "10000000000000000000000");
}

#[test]
fn lexical_forms_match_reference() {
  let valid = [
    "0",
    "+0",
    "-0",
    "0.000",
    "-0.000",
    "001.200e2",
    "5_.5",
    "5_0__.5_0__",
    "+.5",
    "-.5",
    ".0",
    "5.",
    "-5.",
    "1e+_5",
    "1E-__5_",
    "0_0.0_0e+1_0",
    "+0000012.3400e-2",
    "-99999999999999999999999999999999999999",
  ];

  for text in valid {
    let expected = reference_parse(text);
    let parsed: D38 = text.parse().expect("should parse");
    assert_eq!(parsed.into_parts(), expected, "text={text}");
    assert_eq!(
      D38::parse(text).expect("const parse").into_parts(),
      expected,
      "text={text}"
    );
    if !text.starts_with('-') {
      let unsigned = DynamicDecimal::<U38, u128>::parse(text).expect("unsigned parse");
      assert_eq!(
        unsigned.into_parts(),
        (expected.0 as u128, expected.1),
        "text={text}"
      );
    }
  }
}

#[test]
fn rejected_syntax_nonfinite_and_unsigned_sign() {
  assert_eq!(D18::parse("").err(), Some(DynamicDecimalError::Empty));
  assert_eq!(
    DynamicDecimal::<U18, u64>::parse("").err(),
    Some(DynamicDecimalError::Empty)
  );

  let bad_syntax = [
    " ",
    " 1",
    "1 ",
    "+",
    "-",
    ".",
    "+.",
    "-.",
    "_1",
    "+_1",
    "._5",
    "1._5",
    "1e",
    "1e+",
    "1e-",
    "1e_",
    "1e+_",
    "1e-_",
    "1.2.3",
    "1,000",
    "1e1.5",
    "1e1e1",
    "abc",
    "inf1",
    "infinity0",
    "nanx",
    "snan_1",
    "-abc",
    // Syntax beats range and scale overflow.
    "9999999999999999999999999999999999999999999.bad",
    "1e9999999999999999999999999999.5",
    "-9999999999999999999999999999999999999999.bad",
  ];
  for text in bad_syntax {
    assert_eq!(
      D18::parse(text).err(),
      Some(DynamicDecimalError::InvalidSyntax),
      "signed text={text}"
    );
    assert_eq!(
      DynamicDecimal::<U18, u64>::parse(text).err(),
      Some(DynamicDecimalError::InvalidSyntax),
      "unsigned text={text}"
    );
  }

  let nonfinite = [
    "NaN",
    "nan",
    "+NaN",
    "-NaN",
    "NaN123",
    "-nan0",
    "sNaN",
    "-sNaN42",
    "inf",
    "+inf",
    "-inf",
    "Infinity",
    "+INFINITY",
    "-infinity",
  ];
  for text in nonfinite {
    assert_eq!(
      D18::parse(text).err(),
      Some(DynamicDecimalError::NotFinite),
      "signed text={text}"
    );
    assert_eq!(
      DynamicDecimal::<U18, u64>::parse(text).err(),
      Some(DynamicDecimalError::NotFinite),
      "unsigned text={text}"
    );
  }

  // Unsigned rejects leading minus even on zero, huge magnitude, or extreme exponent.
  for text in [
    "-0",
    "-0.0",
    "-0e5",
    "-0e99999999999999999999",
    "-1",
    "-99999999999999999999999999999",
  ] {
    assert_eq!(
      DynamicDecimal::<U18, u64>::parse(text).err(),
      Some(DynamicDecimalError::Negative),
      "unsigned text={text}"
    );
    assert_eq!(
      DynamicDecimal::<U9, Uint<U32, [u32; 1]>>::parse(text).err(),
      Some(DynamicDecimalError::Negative),
      "unsigned array text={text}"
    );
  }
}

#[test]
fn capacity_preserves_trailing_zeros_and_strips_leading_zeros() {
  type D2 = DynamicDecimal<U2, i8>;
  assert_eq!(D2::parse("1.0").expect("2 digits").into_parts(), (10, 1));
  assert_eq!(
    D2::parse("0000001.0")
      .expect("leading zeros ignored")
      .into_parts(),
    (10, 1)
  );
  assert_eq!(
    D2::parse("00000.000")
      .expect("all zero has 1 digit")
      .into_parts(),
    (0, 3)
  );
  assert_eq!(
    D2::parse("1.00").err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D2::parse("-100").err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(D2::parse("99").expect("max").into_parts(), (99, 0));
  assert_eq!(D2::parse("-99").expect("min").into_parts(), (-99, 0));

  // `u64` holds 19 digits; `i64` holds 18.
  assert_eq!(
    DynamicDecimal::<U19, u64>::parse("9999999999999999999")
      .expect("19 nines")
      .into_parts(),
    (9_999_999_999_999_999_999, 0)
  );
  assert_eq!(
    DynamicDecimal::<U19, u64>::parse("10000000000000000000").err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D18::parse("1000000000000000000").err(),
    Some(DynamicDecimalError::OutOfRange)
  );
}

#[test]
fn scale_endpoints_and_huge_exponents_including_zero() {
  assert_eq!(
    D18::parse("1e2147483648").expect("scale MIN").into_parts(),
    (1, i32::MIN)
  );
  assert_eq!(
    D18::parse("0.1e2147483649")
      .expect("frac 1 - exp gives scale MIN")
      .into_parts(),
    (1, i32::MIN)
  );
  assert_eq!(
    D18::parse("1e-2147483647").expect("scale MAX").into_parts(),
    (1, i32::MAX)
  );
  assert_eq!(
    D18::parse("0.1e-2147483646")
      .expect("frac 1 + exp gives scale MAX")
      .into_parts(),
    (1, i32::MAX)
  );
  assert_eq!(
    D18::parse("0e2147483648")
      .expect("zero at MIN")
      .into_parts(),
    (0, i32::MIN)
  );
  assert_eq!(
    D18::parse("-0e-2147483647")
      .expect("signed zero at MAX")
      .into_parts(),
    (0, i32::MAX)
  );

  // Neighbors outside i32::MIN..=i32::MAX and saturated exponents, including signed zero.
  for text in [
    "1e2147483649",
    "1e-2147483648",
    "0.1e-2147483647",
    "0e2147483649",
    "-0e2147483649",
    "0e-2147483648",
    "-0.0e99999999999999999999999999999",
    "-0.0e-99999999999999999999999999999",
    "1e99999999999999999999999999999",
    "1e-99999999999999999999999999999",
  ] {
    assert_eq!(
      D18::parse(text).err(),
      Some(DynamicDecimalError::ScaleOutOfRange),
      "text={text}"
    );
  }
}

#[test]
fn byte_digit_and_scale_limits() {
  // Default byte ceiling is max(4096, D + 32) = 4096 for all fixed types.
  let at_limit = "0".repeat(4096);
  let over_limit = "0".repeat(4097);
  assert_eq!(
    D18::parse(&at_limit).expect("4096 bytes").into_parts(),
    (0, 0)
  );
  assert_eq!(
    D18::parse(&over_limit).err(),
    Some(DynamicDecimalError::LimitExceeded)
  );
  // Explicit max_bytes cannot raise the ceiling above 4096.
  assert_eq!(
    D18::parse_with_limits(&over_limit, ALL_OPEN).err(),
    Some(DynamicDecimalError::LimitExceeded)
  );
  // Byte limit runs before syntax check.
  let bad_over_limit = "!".repeat(4097);
  assert_eq!(
    D18::parse(&bad_over_limit).err(),
    Some(DynamicDecimalError::LimitExceeded)
  );

  // Tightened byte limit.
  let lim_bytes = DecimalLimits {
    max_bytes: 4,
    max_digits: u32::MAX,
    max_abs_scale: u32::MAX,
  };
  assert_eq!(
    D18::parse_with_limits("12.3", lim_bytes)
      .expect("4 bytes")
      .into_parts(),
    (123, 1)
  );
  assert_eq!(
    D18::parse_with_limits("12.34", lim_bytes).err(),
    Some(DynamicDecimalError::LimitExceeded)
  );
  let zero_bytes = DecimalLimits {
    max_bytes: 0,
    max_digits: u32::MAX,
    max_abs_scale: u32::MAX,
  };
  assert_eq!(
    D18::parse_with_limits("", zero_bytes).err(),
    Some(DynamicDecimalError::Empty)
  );
  assert_eq!(
    D18::parse_with_limits("0", zero_bytes).err(),
    Some(DynamicDecimalError::LimitExceeded)
  );
  assert_eq!(
    D18::parse_with_limits("!", zero_bytes).err(),
    Some(DynamicDecimalError::LimitExceeded)
  );

  // All-zero has coefficient length 1, so max_digits = 0 rejects zero.
  let zero_digits = DecimalLimits {
    max_bytes: u32::MAX,
    max_digits: 0,
    max_abs_scale: u32::MAX,
  };
  for text in ["0", "0.000", "-0", "0000"] {
    assert_eq!(
      D18::parse_with_limits(text, zero_digits).err(),
      Some(DynamicDecimalError::LimitExceeded),
      "text={text}"
    );
  }
  let one_digit = DecimalLimits {
    max_bytes: u32::MAX,
    max_digits: 1,
    max_abs_scale: u32::MAX,
  };
  assert_eq!(
    D18::parse_with_limits("0.000", one_digit)
      .expect("zero has 1 digit")
      .into_parts(),
    (0, 3)
  );
  assert_eq!(
    D18::parse_with_limits("0005", one_digit)
      .expect("leading zeros ignored")
      .into_parts(),
    (5, 0)
  );
  assert_eq!(
    D18::parse_with_limits("5.0", one_digit).err(),
    Some(DynamicDecimalError::LimitExceeded)
  );

  // Caller max_digits beats type capacity OutOfRange.
  type D2 = DynamicDecimal<U2, i8>;
  let lim_d2 = DecimalLimits {
    max_bytes: u32::MAX,
    max_digits: 2,
    max_abs_scale: u32::MAX,
  };
  assert_eq!(
    D2::parse_with_limits("123", lim_d2).err(),
    Some(DynamicDecimalError::LimitExceeded)
  );
  let lim_d5 = DecimalLimits {
    max_bytes: u32::MAX,
    max_digits: 5,
    max_abs_scale: u32::MAX,
  };
  assert_eq!(
    D2::parse_with_limits("123", lim_d5).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Absolute scale limit applies to zero and uses unsigned_abs (i32::MIN needs 2^31).
  let lim_scale = DecimalLimits {
    max_bytes: u32::MAX,
    max_digits: u32::MAX,
    max_abs_scale: 2,
  };
  assert_eq!(
    D18::parse_with_limits("0.00", lim_scale)
      .expect("scale 2")
      .into_parts(),
    (0, 2)
  );
  assert_eq!(
    D18::parse_with_limits("0e2", lim_scale)
      .expect("scale -2")
      .into_parts(),
    (0, -2)
  );
  assert_eq!(
    D18::parse_with_limits("0.000", lim_scale).err(),
    Some(DynamicDecimalError::LimitExceeded)
  );
  assert_eq!(
    D18::parse_with_limits("0e3", lim_scale).err(),
    Some(DynamicDecimalError::LimitExceeded)
  );
  // i32 scale overflow beats caller max_abs_scale.
  assert_eq!(
    D18::parse_with_limits("1e2147483649", lim_scale).err(),
    Some(DynamicDecimalError::ScaleOutOfRange)
  );
  // i32::MIN has unsigned_abs = 2_147_483_648 > i32::MAX as u32.
  let lim_i32_max = DecimalLimits {
    max_bytes: u32::MAX,
    max_digits: u32::MAX,
    max_abs_scale: i32::MAX as u32,
  };
  assert_eq!(
    D18::parse_with_limits("1e2147483648", lim_i32_max).err(),
    Some(DynamicDecimalError::LimitExceeded)
  );
  let lim_i32_min = DecimalLimits {
    max_bytes: u32::MAX,
    max_digits: u32::MAX,
    max_abs_scale: i32::MIN.unsigned_abs(),
  };
  assert_eq!(
    D18::parse_with_limits("1e2147483648", lim_i32_min)
      .expect("i32::MIN fits unsigned_abs limit")
      .into_parts(),
    (1, i32::MIN)
  );
}

#[test]
fn wide_array_and_308_digit_parsing() {
  // Small [u32; 3] (96-bit) and [u64; 2] (128-bit) arrays.
  type SmallU32 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  let s96 = SmallU32::parse("-9999999999999999999999999999e-4").expect("28 nines");
  assert_eq!(s96.scale(), 4);
  assert_eq!(s96.as_repr().to_string(), "-9999999999999999999999999999");
  assert_eq!(
    SmallU32::parse("10000000000000000000000000000").err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  type SmallU64 = DynamicDecimal<U38, Uint<U128, [u64; 2]>>;
  let u128_arr = SmallU64::parse("00123456789012345678901234567890123456.70").expect("38 digits");
  assert_eq!(u128_arr.scale(), 2);
  assert_eq!(
    u128_arr.as_repr().to_string(),
    "12345678901234567890123456789012345670"
  );

  // Wide [u32; 5] (160-bit) and D76 ([u64; 4]) and D307 ([u64; 16]).
  type WideU32 = DynamicDecimal<U38, Int<U160, [u32; 5]>>;
  let w32 = WideU32::parse("-123456789012345678901234567890.00").expect("wide u32");
  assert_eq!(w32.scale(), 2);
  assert_eq!(
    w32.as_repr().to_string(),
    "-12345678901234567890123456789000"
  );

  let w76: D76 = "-0.0001234567890123456789012345678900"
    .parse()
    .expect("D76");
  assert_eq!(w76.scale(), 35);
  assert_eq!(
    w76.as_repr().to_string(),
    "-1234567890123456789012345678900"
  );

  let nines_307 = "9".repeat(307);
  let neg_307 = format!("-{nines_307}");
  let max_307 = D307::parse(&neg_307).expect("307 digits");
  assert_eq!(max_307.scale(), 0);
  assert_eq!(max_307.as_repr().to_string(), neg_307);

  let nines_308 = "9".repeat(308);
  assert_eq!(
    D307::parse(&nines_308).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // 308 digits in both u1024 ([u64; 16]) and Uint<U1024, [u32; 32]>.
  type Max64 = DynamicDecimal<U308, u1024>;
  type Max32 = DynamicDecimal<U308, Uint<U1024, [u32; 32]>>;
  let m64 = Max64::parse(&nines_308).expect("308 digits in u64 limbs");
  let m32 = Max32::parse(&nines_308).expect("308 digits in u32 limbs");
  assert_eq!(m64.as_repr().to_string(), nines_308);
  assert_eq!(m32.as_repr().to_string(), nines_308);
  let nines_309 = "9".repeat(309);
  assert_eq!(
    Max64::parse(&nines_309).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    Max32::parse(&nines_309).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
}

fn parse_generic<T: VariableScale>(text: &str) -> Result<T, DynamicDecimalError> {
  let via_from_str = T::from_str(text)?;
  let via_parse = T::parse(text)?;
  assert_eq!(via_from_str.scale(), via_parse.scale());
  Ok(via_parse)
}

#[test]
fn generic_variable_scale_parse() {
  let v = parse_generic::<D18>("12.3400").expect("generic D18");
  assert_eq!(v.into_parts(), (123400, 4));
  let v2 = parse_generic::<DynamicDecimal<U28, Int<U96, [u32; 3]>>>("-0.050").expect("generic u32");
  assert_eq!(v2.scale(), 3);
  assert_eq!(v2.as_repr().to_string(), "-50");
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_parse_and_errors() {
  use std::rc::Rc;

  type BoxedSmall = DynamicDecimal<U28, Int<U96, Box<[u32; 3]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

  let b = parse_generic::<BoxedSmall>("-12.3400").expect("boxed small");
  assert_eq!(b.scale(), 4);
  assert_eq!(b.as_repr().to_string(), "-123400");
  assert_eq!(
    BoxedSmall::parse("1e2147483649").err(),
    Some(DynamicDecimalError::ScaleOutOfRange)
  );

  let r = RcWide::parse_with_limits(
    "001.200e2",
    DecimalLimits {
      max_bytes: 16,
      max_digits: 4,
      max_abs_scale: 1,
    },
  )
  .expect("rc wide");
  assert_eq!(r.scale(), 1);
  assert_eq!(r.as_repr().to_string(), "1200");
  assert_eq!(
    RcWide::parse_with_limits(
      "001.200e2",
      DecimalLimits {
        max_bytes: 16,
        max_digits: 3,
        max_abs_scale: 1,
      },
    )
    .err(),
    Some(DynamicDecimalError::LimitExceeded)
  );
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn arc_parse() {
  use std::sync::Arc;

  type ArcWide = DynamicDecimal<U76, Uint<U256, Arc<[u64; 4]>>>;
  let a: ArcWide = "98765432109876543210.00".parse().expect("arc parse");
  assert_eq!(a.scale(), 2);
  assert_eq!(a.as_repr().to_string(), "9876543210987654321000");
  assert_eq!(
    ArcWide::parse("-0").err(),
    Some(DynamicDecimalError::Negative)
  );
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_arc_parse() {
  type TriWide = DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>;
  let t = parse_generic::<TriWide>("-42.000e-3").expect("triomphe parse");
  assert_eq!(t.scale(), 6);
  assert_eq!(t.as_repr().to_string(), "-42000");
}
