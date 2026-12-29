use karat::{
  DynamicDecimal, Int, Uint,
  aliases::{D18, D38, D76, D307},
  traits::VariableScale,
  typenum::{U18, U28, U38, U96, U160, U308, U1024},
  u1024,
};

#[test]
fn default_display_round_trips_exact_parts() {
  let cases: &[(i64, i32, &str)] = &[
    (0, 0, "0"),
    (0, 4, "0.0000"),
    (0, 38, "0.00000000000000000000000000000000000000"),
    (0, 39, "0e-39"),
    (0, -2, "0e2"),
    (0, i32::MIN, "0e2147483648"),
    (0, i32::MAX, "0e-2147483647"),
    (123400, 4, "12.3400"),
    (-123400, 4, "-12.3400"),
    (50, 4, "0.0050"),
    (-5, 1, "-0.5"),
    (12300, 2, "123.00"),
    (12, 0, "12"),
    (12, -5, "12e5"),
    (-12, 1000, "-12e-1000"),
    (12, 38, "0.00000000000000000000000000000000000012"),
    (12, 39, "12e-39"),
    (1, i32::MIN, "1e2147483648"),
    (-1, i32::MAX, "-1e-2147483647"),
  ];

  for &(coeff, scale, expected) in cases {
    let value = D18::from_parts(coeff, scale).expect("valid");
    let text = value.to_string();
    assert_eq!(text, expected, "coeff={coeff} scale={scale}");
    let reparsed = D18::parse(&text).expect("round-trip parse");
    assert_eq!(reparsed.into_parts(), (coeff, scale), "text={text}");
  }

  // Plain-vs-exponent threshold `max(38, l + 6)` for a 38-digit coefficient (`l + 6 = 44`).
  let max38 = D38::parse(&"9".repeat(38)).expect("38 nines");
  let at_44 = D38::from_parts(*max38.as_repr(), 44).expect("scale 44");
  let text_44 = at_44.to_string();
  assert!(text_44.starts_with("0.000000999"), "text={text_44}");
  assert_eq!(text_44.len(), 2 + 44);
  assert_eq!(
    D38::parse(&text_44).expect("reparse 44").into_parts(),
    at_44.into_parts()
  );

  let at_45 = D38::from_parts(*max38.as_repr(), 45).expect("scale 45");
  let text_45 = at_45.to_string();
  assert_eq!(text_45, format!("{}e-45", "9".repeat(38)));
  assert_eq!(
    D38::parse(&text_45).expect("reparse 45").into_parts(),
    at_45.into_parts()
  );
}

#[test]
fn precision_padding_and_flags() {
  let v1234 = D18::parse("1.234").expect("valid");
  assert_eq!(format!("{v1234:.2}"), "1.234");
  assert_eq!(format!("{v1234:.5}"), "1.23400");

  let v15 = D18::parse("1.5").expect("valid");
  assert_eq!(format!("{v15:.2}"), "1.50");
  assert_eq!(format!("{v15:+08.2}"), "+0001.50");
  assert_eq!(format!("{v15:>8.2}"), "    1.50");
  assert_eq!(format!("{v15:<8.2}"), "1.50    ");
  assert_eq!(format!("{v15:_^8.2}"), "__1.50__");

  let neg = D18::parse("-1.5").expect("valid");
  assert_eq!(format!("{neg:08.2}"), "-0001.50");

  // Precision in Display exponent fallback pads mantissa fraction digits.
  let small = D18::from_parts(12, 1000).expect("valid");
  assert_eq!(format!("{small}"), "12e-1000");
  assert_eq!(format!("{small:.2}"), "12.00e-1000");
  assert_eq!(format!("{small:+012}"), "+00012e-1000");

  let zero_neg_scale = D18::from_parts(0, -2).expect("valid");
  assert_eq!(format!("{zero_neg_scale}"), "0e2");
  assert_eq!(format!("{zero_neg_scale:.2}"), "0.00e2");
  assert_eq!(format!("{zero_neg_scale:+}"), "+0e2");
}

#[test]
fn scientific_and_engineering_exponents() {
  let v = D18::parse("0.01230").expect("valid");
  assert_eq!(format!("{v:e}"), "1.230e-2");
  assert_eq!(format!("{v:E}"), "1.230E-2");
  assert_eq!(format!("{v:#e}"), "12.30e-3");
  assert_eq!(format!("{v:#E}"), "12.30E-3");
  assert_eq!(format!("{v:.1e}"), "1.230e-2");
  assert_eq!(format!("{v:.5e}"), "1.23000e-2");
  assert_eq!(format!("{v:#.1e}"), "12.30e-3");
  assert_eq!(format!("{v:#.4e}"), "12.3000e-3");
  assert_eq!(format!("{v:+012e}"), "+0001.230e-2");
  assert_eq!(
    D18::parse(&format!("{v:e}"))
      .expect("round-trip e")
      .into_parts(),
    v.into_parts()
  );

  // Engineering integral zero padding.
  let p1 = D18::parse("0.00012").expect("valid");
  assert_eq!(format!("{p1:#e}"), "120e-6");
  assert_eq!(format!("{p1:#.2e}"), "120.00e-6");
  let p2 = D18::parse("0.0001").expect("valid");
  assert_eq!(format!("{p2:#e}"), "100e-6");
  let p3 = D18::parse("-64250.50").expect("valid");
  assert_eq!(format!("{p3:e}"), "-6.425050e4");
  assert_eq!(format!("{p3:#e}"), "-64.25050e3");

  // Zero keeps `-s` as exponent in scientific form, and drops to multiple of 3 under `#`.
  let z4 = D18::from_parts(0, 4).expect("valid");
  assert_eq!(format!("{z4:e}"), "0e-4");
  assert_eq!(format!("{z4:E}"), "0E-4");
  assert_eq!(format!("{z4:#e}"), "0e-6");
  assert_eq!(format!("{z4:#.2e}"), "0.00e-6");
  assert_eq!(
    D18::parse(&format!("{z4:e}"))
      .expect("zero e round-trip")
      .into_parts(),
    (0, 4)
  );
  let z0 = D18::ZERO;
  assert_eq!(format!("{z0:e}"), "0e0");
  assert_eq!(format!("{z0:#e}"), "0e0");
  let zm2 = D18::from_parts(0, -2).expect("valid");
  assert_eq!(format!("{zm2:e}"), "0e2");
  assert_eq!(format!("{zm2:#e}"), "0e0");

  // Exponents outside i32::MIN..=i32::MAX (widened before subtraction).
  let huge_pos = D18::from_parts(99, i32::MIN).expect("valid");
  assert_eq!(format!("{huge_pos}"), "99e2147483648");
  assert_eq!(format!("{huge_pos:e}"), "9.9e2147483649");
  assert_eq!(format!("{huge_pos:E}"), "9.9E2147483649");
  assert_eq!(format!("{huge_pos:#e}"), "9.9e2147483649");
  assert_eq!(
    D18::parse(&format!("{huge_pos:e}"))
      .expect("round-trip huge exp")
      .into_parts(),
    (99, i32::MIN)
  );

  let huge_pos3 = D18::from_parts(999, i32::MIN).expect("valid");
  assert_eq!(format!("{huge_pos3:e}"), "9.99e2147483650");
  assert_eq!(format!("{huge_pos3:#e}"), "99.9e2147483649");

  let huge_neg = D18::from_parts(1, i32::MAX).expect("valid");
  assert_eq!(format!("{huge_neg:e}"), "1e-2147483647");
  assert_eq!(format!("{huge_neg:#e}"), "100e-2147483649");
  assert_eq!(format!("{huge_neg:#E}"), "100E-2147483649");
}

#[test]
fn debug_format_shows_coefficient_and_scale() {
  let v = D18::from_parts(150, 2).expect("valid");
  assert_eq!(
    format!("{v:?}"),
    "DynamicDecimal { coefficient: 150, scale: 2 }"
  );
  let neg = D18::from_parts(-42, -3).expect("valid");
  assert_eq!(
    format!("{neg:?}"),
    "DynamicDecimal { coefficient: -42, scale: -3 }"
  );

  let compact = DynamicDecimal::<U28, Int<U96, [u32; 3]>>::parse("-12.340").expect("valid");
  assert_eq!(
    format!("{compact:?}"),
    "DynamicDecimal { coefficient: -12340, scale: 3 }"
  );
}

#[test]
fn wide_array_and_308_digit_formatting() {
  type Compact = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  let c = Compact::parse("-12345678901234567890.0050").expect("valid");
  assert_eq!(c.to_string(), "-12345678901234567890.0050");
  assert_eq!(format!("{c:e}"), "-1.23456789012345678900050e19");
  assert_eq!(format!("{c:#e}"), "-12.3456789012345678900050e18");
  assert_eq!(
    Compact::parse(&c.to_string())
      .expect("reparse")
      .into_parts(),
    c.into_parts()
  );

  type Wide32 = DynamicDecimal<U38, Int<U160, [u32; 5]>>;
  let w32 = Wide32::parse("-0.001234567890123456789000").expect("valid");
  assert_eq!(w32.to_string(), "-0.001234567890123456789000");
  assert_eq!(
    Wide32::parse(&w32.to_string())
      .expect("reparse")
      .into_parts(),
    w32.into_parts()
  );

  let d76 = D76::parse("123456789012345678901234567890.0000").expect("valid");
  assert_eq!(d76.to_string(), "123456789012345678901234567890.0000");
  assert_eq!(
    D76::parse(&d76.to_string()).expect("reparse").into_parts(),
    d76.into_parts()
  );

  let max307_text = format!("-{}.0", "9".repeat(306));
  let max307 = D307::parse(&max307_text).expect("307 digits");
  assert_eq!(max307.to_string(), max307_text);

  let max308_text = format!("{}.90", "9".repeat(306));
  type Max64 = DynamicDecimal<U308, u1024>;
  type Max32 = DynamicDecimal<U308, Uint<U1024, [u32; 32]>>;
  let m64 = Max64::parse(&max308_text).expect("308 digits u64");
  let m32 = Max32::parse(&max308_text).expect("308 digits u32");
  assert_eq!(m64.to_string(), max308_text);
  assert_eq!(m32.to_string(), max308_text);
  assert_eq!(format!("{m64:e}"), format!("9.{}90e305", "9".repeat(305)));
  assert_eq!(format!("{m32:e}"), format!("9.{}90e305", "9".repeat(305)));
}

fn format_generic<T: VariableScale>(value: &T) -> (String, String) {
  (format!("{value}"), format!("{value:?}"))
}

#[test]
fn generic_variable_scale_display_and_debug() {
  let v = DynamicDecimal::<U18, u64>::parse("42.500").expect("valid");
  let (disp, dbg) = format_generic(&v);
  assert_eq!(disp, "42.500");
  assert_eq!(dbg, "DynamicDecimal { coefficient: 42500, scale: 3 }");
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_formatting() {
  use std::rc::Rc;

  use karat::typenum::{U76, U256};

  type BoxedSmall = DynamicDecimal<U28, Int<U96, Box<[u32; 3]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

  let b = BoxedSmall::parse("-0.01230").expect("valid");
  assert_eq!(format!("{b}"), "-0.01230");
  assert_eq!(format!("{b:#e}"), "-12.30e-3");
  assert_eq!(
    format!("{b:?}"),
    "DynamicDecimal { coefficient: -1230, scale: 5 }"
  );

  let r = RcWide::parse("99e2147483648").expect("valid");
  assert_eq!(format!("{r}"), "99e2147483648");
  assert_eq!(format!("{r:e}"), "9.9e2147483649");
  let (disp, dbg) = format_generic(&r);
  assert_eq!(disp, "99e2147483648");
  assert_eq!(
    dbg,
    "DynamicDecimal { coefficient: 99, scale: -2147483648 }"
  );
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn arc_formatting() {
  use std::sync::Arc;

  use karat::typenum::{U76, U256};

  type ArcWide = DynamicDecimal<U76, Uint<U256, Arc<[u64; 4]>>>;
  let a = ArcWide::parse("12.3400").expect("valid");
  assert_eq!(format!("{a}"), "12.3400");
  assert_eq!(format!("{a:+010.5}"), "+012.34000");
  assert_eq!(format!("{a:E}"), "1.23400E1");
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_arc_formatting() {
  use karat::typenum::{U76, U256};

  type TriWide = DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>;
  let t = TriWide::parse("-0.01230").expect("valid");
  assert_eq!(format!("{t}"), "-0.01230");
  assert_eq!(format!("{t:#e}"), "-12.30e-3");
}
