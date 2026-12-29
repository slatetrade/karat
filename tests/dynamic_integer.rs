use karat::{
  DynamicDecimal, DynamicDecimalError, Int, Uint,
  aliases::{D18, D28, D38, D76, D307},
  i1, i7, i65, i2048,
  traits::{DecimalInteger, VariableScale},
  typenum::{U0, U1, U2, U28, U96, U308, U1024},
  u7, u1024, u2048,
};

#[test]
fn import_native_zero_bit_partial_and_wide_integers() {
  type D2 = DynamicDecimal<U2, i8>;
  type U2Dec = DynamicDecimal<U2, u8>;
  type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  type Max64 = DynamicDecimal<U308, u1024>;
  type Max32 = DynamicDecimal<U308, Uint<U1024, [u32; 32]>>;

  // Zero-bit integers import as 0 @ 0 for both signed and unsigned.
  let zu0 = Uint::<U0>::ZERO;
  let zi0 = Int::<U0>::ZERO;
  assert_eq!(D2::from_integer(&zu0).unwrap().into_parts(), (0, 0));
  assert_eq!(D2::from_integer(&zi0).unwrap().into_parts(), (0, 0));
  assert_eq!(U2Dec::from_integer(&zi0).unwrap().into_parts(), (0, 0));

  // Signed 1-bit (-1 and 0) and 7-bit partial integers.
  let neg_one = i1::MIN;
  assert_eq!(D2::from_integer(&neg_one).unwrap().into_parts(), (-1, 0));
  assert_eq!(
    U2Dec::from_integer(&neg_one).err(),
    Some(DynamicDecimalError::Negative)
  );
  assert_eq!(D2::from_integer(&i7::MIN).unwrap().into_parts(), (-64, 0));
  assert_eq!(
    D2::from_integer(&u7::MAX).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(D18::from_integer(&u7::MAX).unwrap().into_parts(), (127, 0));

  // Native MIN/MAX including i8::MIN, i128::MIN, u128::MAX, usize, isize.
  assert_eq!(
    D2::from_integer(&i8::MIN).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    U2Dec::from_integer(&i8::MIN).err(),
    Some(DynamicDecimalError::Negative)
  );
  assert_eq!(D18::from_integer(&i8::MIN).unwrap().into_parts(), (-128, 0));

  assert_eq!(
    D38::from_integer(&i128::MIN).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D38::from_integer(&u128::MAX).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  let i128_min_76 = D76::from_integer(&i128::MIN).unwrap();
  assert_eq!(i128_min_76.scale(), 0);
  assert_eq!(i128_min_76.to_string(), i128::MIN.to_string());
  let u128_max_76 = D76::from_integer(&u128::MAX).unwrap();
  assert_eq!(u128_max_76.scale(), 0);
  assert_eq!(u128_max_76.to_string(), u128::MAX.to_string());

  let us: usize = 9876;
  let is: isize = -9876;
  assert_eq!(D18::from_integer(&us).unwrap().into_parts(), (9876, 0));
  assert_eq!(D18::from_integer(&is).unwrap().into_parts(), (-9876, 0));
  assert_eq!(
    U2Dec::from_integer(&is).err(),
    Some(DynamicDecimalError::Negative)
  );

  // Signed 65-bit MIN (-2^64) crosses the 64-bit word boundary cleanly.
  let min65 = i65::MIN;
  let d38_min65 = D38::from_integer(&min65).unwrap();
  assert_eq!(d38_min65.into_parts(), (-(1_i128 << 64), 0));
  let c28_min65 = Compact28::from_integer(&min65).unwrap();
  assert_eq!(c28_min65.to_string(), "-18446744073709551616");
  assert_eq!(
    U2Dec::from_integer(&min65).err(),
    Some(DynamicDecimalError::Negative)
  );

  // Wide 2048-bit integers: small values succeed, huge values fail OutOfRange (or Negative first
  // for unsigned destinations).
  let small_wide_neg = i2048::from(-42_i8);
  assert_eq!(
    D18::from_integer(&small_wide_neg).unwrap().into_parts(),
    (-42, 0)
  );
  let small_wide_pos = u2048::from(12345_u16);
  assert_eq!(
    D28::from_integer(&small_wide_pos).unwrap().into_parts(),
    (12345, 0)
  );

  assert_eq!(
    D307::from_integer(&i2048::MIN).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    Max64::from_integer(&i2048::MIN).err(),
    Some(DynamicDecimalError::Negative)
  );
  assert_eq!(
    Max64::from_integer(&u2048::MAX).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    Max32::from_integer(&u2048::MAX).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Generic helper over both traits.
  fn import_generic<D: VariableScale, U: DecimalInteger>(x: &U) -> Result<D, DynamicDecimalError> {
    D::from_integer(x)
  }

  let g: D76 = import_generic(&u128::MAX).unwrap();
  assert_eq!(g.to_string(), u128::MAX.to_string());
}

#[test]
fn export_refusal_order_bounds_and_wide_expansion() {
  use num_bigint::BigUint;

  type D1 = DynamicDecimal<U1, i8>;

  // Refusal order: negative nonzero for unsigned beats OutOfRange and Inexact.
  assert_eq!(
    D18::parse("-0.5").unwrap().to_integer::<u8>().err(),
    Some(DynamicDecimalError::Negative)
  );
  assert_eq!(
    D18::parse("-256.5").unwrap().to_integer::<u8>().err(),
    Some(DynamicDecimalError::Negative)
  );
  assert_eq!(
    D1::from_parts(-1, i32::MIN)
      .unwrap()
      .to_integer::<u2048>()
      .err(),
    Some(DynamicDecimalError::Negative)
  );
  assert_eq!(
    D18::parse("-0.5").unwrap().to_integer::<Uint<U0>>().err(),
    Some(DynamicDecimalError::Negative)
  );

  // Truncated range beats Inexact: 256.1 -> OutOfRange, 255.1 -> Inexact, 255.00 -> Ok(255).
  assert_eq!(
    D18::parse("256.1").unwrap().to_integer::<u8>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D18::parse("255.1").unwrap().to_integer::<u8>().err(),
    Some(DynamicDecimalError::Inexact)
  );
  assert_eq!(
    D18::parse("255.00").unwrap().to_integer::<u8>().unwrap(),
    255_u8
  );

  // Asymmetric signed bounds: -128.00 fits i8, -128.5 is Inexact, -129.5 & 128.0 & 128.5 are
  // OutOfRange.
  assert_eq!(
    D18::parse("-128.00").unwrap().to_integer::<i8>().unwrap(),
    i8::MIN
  );
  assert_eq!(
    D18::parse("-128.5").unwrap().to_integer::<i8>().err(),
    Some(DynamicDecimalError::Inexact)
  );
  assert_eq!(
    D18::parse("-129.5").unwrap().to_integer::<i8>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D18::parse("128.0").unwrap().to_integer::<i8>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D18::parse("128.5").unwrap().to_integer::<i8>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Zero-bit targets admit zero at any scale, reject nonzero fractions as Inexact (if |x|<1) or
  // OutOfRange (if |trunc(x)|>=1).
  assert_eq!(
    D18::from_parts(0, i32::MIN)
      .unwrap()
      .to_integer::<Uint<U0>>()
      .unwrap(),
    Uint::<U0>::ZERO
  );
  assert_eq!(
    D18::from_parts(0, i32::MAX)
      .unwrap()
      .to_integer::<Int<U0>>()
      .unwrap(),
    Int::<U0>::ZERO
  );
  assert_eq!(
    D18::parse("-0.5").unwrap().to_integer::<Int<U0>>().err(),
    Some(DynamicDecimalError::Inexact)
  );
  assert_eq!(
    D18::parse("-1.5").unwrap().to_integer::<Int<U0>>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D18::parse("1").unwrap().to_integer::<Int<U0>>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Signed 1-bit (-1 and 0 only).
  assert_eq!(
    D18::parse("-1.00").unwrap().to_integer::<i1>().unwrap(),
    i1::MIN
  );
  assert_eq!(
    D18::parse("0.00").unwrap().to_integer::<i1>().unwrap(),
    i1::ZERO
  );
  assert_eq!(
    D18::parse("1").unwrap().to_integer::<i1>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D18::parse("-1.5").unwrap().to_integer::<i1>().err(),
    Some(DynamicDecimalError::Inexact)
  );
  assert_eq!(
    D18::parse("-2").unwrap().to_integer::<i1>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D1::from_parts(-1, -1).unwrap().to_integer::<i1>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Exact round-trips for i8::MIN, signed 65-bit MIN (-2^64), i128::MIN, u128::MAX via D76, plus
  // one-past-limit refusals.
  let rt_i8 = D76::from_integer(&i8::MIN).unwrap();
  assert_eq!(rt_i8.to_integer::<i8>().unwrap(), i8::MIN);

  let rt_i65 = D76::from_integer(&i65::MIN).unwrap();
  assert_eq!(rt_i65.to_integer::<i65>().unwrap(), i65::MIN);
  assert_eq!(
    (rt_i65.clone() - D76::ONE).to_integer::<i65>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D76::from_integer(&i65::MAX)
      .unwrap()
      .to_integer::<i65>()
      .unwrap(),
    i65::MAX
  );
  assert_eq!(
    (D76::from_integer(&i65::MAX).unwrap() + D76::ONE)
      .to_integer::<i65>()
      .err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  let rt_i128 = D76::from_integer(&i128::MIN).unwrap();
  assert_eq!(rt_i128.to_integer::<i128>().unwrap(), i128::MIN);
  assert_eq!(
    (rt_i128 - D76::ONE).to_integer::<i128>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  let rt_u128 = D76::from_integer(&u128::MAX).unwrap();
  assert_eq!(rt_u128.to_integer::<u128>().unwrap(), u128::MAX);
  assert_eq!(
    (rt_u128 + D76::ONE).to_integer::<u128>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Partial-bit and byte-array integers at negative scales.
  assert_eq!(
    D18::from_parts(12, -1).unwrap().to_integer::<u7>().unwrap(),
    u7::new(120)
  );
  assert_eq!(
    D18::from_parts(13, -1).unwrap().to_integer::<u7>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D18::from_parts(-6, -1).unwrap().to_integer::<i7>().unwrap(),
    i7::new(-60)
  );
  assert_eq!(
    D18::from_parts(-7, -1).unwrap().to_integer::<i7>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D18::from_parts(12, -2)
      .unwrap()
      .to_integer::<Uint<karat::typenum::U16, [u8; 2]>>()
      .unwrap()
      .to_string(),
    "1200"
  );
  assert_eq!(
    D18::from_parts(-5, -3)
      .unwrap()
      .to_integer::<Int<karat::typenum::U20, [u8; 3]>>()
      .unwrap()
      .to_string(),
    "-5000"
  );

  // Export 1 @ -400 to Uint<U2048> and -1 @ -400 to Int<U2048>, and reject huge shifts cheaply!
  let pow400_str = BigUint::from(10_u32).pow(400).to_string();
  let one_e400 = D1::from_parts(1, -400).unwrap();
  let u2048_val: u2048 = one_e400.to_integer().unwrap();
  assert_eq!(u2048_val.to_string(), pow400_str);

  let neg_e400 = D1::from_parts(-1, -400).unwrap();
  let i2048_val: i2048 = neg_e400.to_integer().unwrap();
  assert_eq!(i2048_val.to_string(), format!("-{pow400_str}"));

  // 1 @ -617 exceeds 2^2048 (10^616 < 2^2048 < 10^617); 1 @ i32::MIN rejected in O(1).
  assert_eq!(
    D1::from_parts(1, -616)
      .unwrap()
      .to_integer::<u2048>()
      .unwrap()
      .to_string(),
    BigUint::from(10_u32).pow(616).to_string()
  );
  assert_eq!(
    D1::from_parts(1, -617).unwrap().to_integer::<u2048>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D1::from_parts(1, i32::MIN)
      .unwrap()
      .to_integer::<u2048>()
      .err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D1::from_parts(1, i32::MIN)
      .unwrap()
      .to_integer::<u128>()
      .err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Native usize/isize negative-scale export and generic round-trip.
  assert_eq!(
    D18::from_parts(123, -2)
      .unwrap()
      .to_integer::<usize>()
      .unwrap(),
    12_300_usize
  );
  assert_eq!(
    D18::from_parts(-123, -2)
      .unwrap()
      .to_integer::<isize>()
      .unwrap(),
    -12_300_isize
  );

  fn round_trip_generic<D: VariableScale, U: DecimalInteger + Eq + core::fmt::Debug>(x: U) {
    let d = D::from_integer(&x).unwrap();
    let back: U = d.to_integer().unwrap();
    assert_eq!(back, x);
  }

  round_trip_generic::<D76, u128>(u128::MAX);
  round_trip_generic::<D76, i128>(i128::MIN);
  round_trip_generic::<D38, i65>(i65::MIN);
  round_trip_generic::<D28, i64>(i64::MIN);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_integer_exports_and_workbuf_expansion() {
  use std::rc::Rc;

  use karat::typenum::{U76, U256, U2048, U65536};
  use num_bigint::BigUint;

  type D1 = DynamicDecimal<U1, i8>;
  type BoxDyn = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type BoxU2048 = Uint<U2048, Box<[u64; 32]>>;
  type BoxI2048 = Int<U2048, Box<[u64; 32]>>;
  type RcU2048 = Uint<U2048, Rc<[u64; 32]>>;
  type BoxU65536 = Uint<U65536, Box<[u64; 1024]>>;
  type BoxU256 = Uint<U256, Box<[u64; 4]>>;

  let pow400 = BigUint::from(10_u32).pow(400).to_string();
  let one_e400 = D1::from_parts(1, -400).unwrap();
  let neg_e400 = D1::from_parts(-1, -400).unwrap();

  let b_u: BoxU2048 = one_e400.to_integer().unwrap();
  assert_eq!(b_u.to_string(), pow400);
  let b_i: BoxI2048 = neg_e400.to_integer().unwrap();
  assert_eq!(b_i.to_string(), format!("-{pow400}"));
  let r_u: RcU2048 = one_e400.to_integer().unwrap();
  assert_eq!(r_u.to_string(), pow400);

  // Huge negative shift on 65536-bit boxed target fails immediately without OOM.
  assert_eq!(
    D1::from_parts(1, i32::MIN)
      .unwrap()
      .to_integer::<BoxU65536>()
      .err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  // Seed wider than target bit width is rejected before expanding.
  let huge_seed = D307::parse(&format!("{}e1", "9".repeat(307))).unwrap();
  assert_eq!(
    huge_seed.to_integer::<BoxU256>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Heap DynamicDecimal exporting to native and heap integers.
  let b_dyn = BoxDyn::parse("-123456.000").unwrap();
  assert_eq!(b_dyn.to_integer::<i64>().unwrap(), -123_456);
  assert_eq!(
    b_dyn.to_integer::<BoxI2048>().unwrap().to_string(),
    "-123456"
  );
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn arc_integer_exports() {
  use std::sync::Arc;

  use karat::typenum::U2048;
  use num_bigint::BigUint;

  type D1 = DynamicDecimal<U1, i8>;
  type ArcU2048 = Uint<U2048, Arc<[u64; 32]>>;

  let val: ArcU2048 = D1::from_parts(1, -400).unwrap().to_integer().unwrap();
  assert_eq!(val.to_string(), BigUint::from(10_u32).pow(400).to_string());
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_arc_integer_exports() {
  use karat::typenum::U2048;
  use num_bigint::BigUint;

  type D1 = DynamicDecimal<U1, i8>;
  type TriU2048 = Uint<U2048, triomphe::Arc<[u64; 32]>>;

  let val: TriU2048 = D1::from_parts(1, -400).unwrap().to_integer().unwrap();
  assert_eq!(val.to_string(), BigUint::from(10_u32).pow(400).to_string());
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_integer_imports() {
  use std::rc::Rc;

  use karat::typenum::{U76, U256, U2048};

  type BoxDyn = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type RcDyn = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;
  type BoxI2048 = Int<U2048, Box<[u64; 32]>>;

  let src = BoxI2048::from(-987_654_321_i64);
  let dst = BoxDyn::from_integer(&src).unwrap();
  assert_eq!(dst.to_string(), "-987654321");
  assert_eq!(dst.scale(), 0);

  let rc_dst = RcDyn::from_integer(&i128::MIN).unwrap();
  assert_eq!(rc_dst.to_string(), i128::MIN.to_string());
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn arc_integer_imports() {
  use std::sync::Arc;

  use karat::typenum::{U76, U256};

  type ArcDyn = DynamicDecimal<U76, Int<U256, Arc<[u64; 4]>>>;
  type ArcI256 = Int<U256, Arc<[u64; 4]>>;
  let src = ArcI256::from(-123_456_789_i64);
  assert_eq!(
    ArcDyn::from_integer(&src).unwrap().to_string(),
    "-123456789"
  );
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_arc_integer_imports() {
  use karat::typenum::{U76, U256};

  type TriDyn = DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>;
  type TriI256 = Int<U256, triomphe::Arc<[u64; 4]>>;
  let src = TriI256::from(123_456_789_i64);
  assert_eq!(TriDyn::from_integer(&src).unwrap().to_string(), "123456789");
}
