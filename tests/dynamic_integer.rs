use karat::{
  DynamicDecimal, DynamicDecimalError, Int, Uint,
  aliases::{D18, D28, D38, D76, D307},
  i1, i7, i65, i2048,
  traits::{DecimalInteger, VariableScale},
  typenum::{U0, U2, U28, U96, U308, U1024},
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
