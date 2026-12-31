use karat::{
  Decimal, DynamicDecimal, DynamicDecimalError, Int, Scaled, Uint,
  aliases::{D18, D28, D38, D76, D307},
  dec, i256, i1024,
  traits::VariableScale,
  typenum::{U0, U1, U2, U3, U4, U8, U10, U18, U28, U38, U58, U96, U160, U289, U300, U308, U1024},
  u1024,
};

#[test]
fn fixed_decimal_and_scaled_vectors_and_refusal_order() {
  type D1 = DynamicDecimal<U1, i8>;
  type D2 = DynamicDecimal<U2, i8>;
  type U2Dec = DynamicDecimal<U2, u8>;
  type Fix10x2 = Decimal<U10, U2>;
  type Fix10x1 = Decimal<U10, U1>;
  type Fix4x0 = Decimal<U4, U0>;
  type FixU2x0 = Decimal<U2, U0, u8>;

  // Bare Decimal import always preserves F, including zeros.
  let zero_fix = Fix10x2::ZERO;
  let imported_zero = D18::from_decimal(&zero_fix).unwrap();
  assert_eq!(imported_zero.into_parts(), (0, 2));
  assert_eq!(imported_zero.to_string(), "0.00");

  let pos_fix = dec!(12.30 as Fix10x2);
  let dyn_pos = D18::from_decimal(&pos_fix).unwrap();
  assert_eq!(dyn_pos.into_parts(), (1230, 2));
  assert_eq!(dyn_pos.to_decimal::<U10, U2, i64>().unwrap(), pos_fix);

  // Scaled 1.25 minimum 1 fails Inexact; Scaled 1.20 minimum 4 gives 12000 @ 4.
  let s_inexact = Scaled::new(dec!(1.25 as Fix10x2), 1);
  assert_eq!(
    D18::from_scaled(&s_inexact).err(),
    Some(DynamicDecimalError::Inexact)
  );
  // Ignoring metadata via from_decimal(x.value()) imports at F=2 cleanly.
  assert_eq!(
    D18::from_decimal(s_inexact.value()).unwrap().into_parts(),
    (125, 2)
  );

  let s_pad = Scaled::new(dec!(1.20 as Fix10x2), 4);
  let dyn_pad = D18::from_scaled(&s_pad).unwrap();
  assert_eq!(dyn_pad.into_parts(), (12_000, 4));
  assert_eq!(dyn_pad.to_string(), "1.2000");

  // Scaled zero with huge presentation scale preserves metadata cleanly; nonzero excess fails
  // OutOfRange without looping.
  let s_zero_big = Scaled::new(Fix10x2::ZERO, 50_000);
  assert_eq!(
    D18::from_scaled(&s_zero_big).unwrap().into_parts(),
    (0, 50_000)
  );
  let s_one_big = Scaled::new(dec!(1.00 as Fix10x2), 50_000);
  assert_eq!(
    D18::from_scaled(&s_one_big).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Export 1.2000 (12000 @ 4) to Scaled<Decimal<U10, U1>> (F = 1) keeps presentation scale 4!
  let exported_scaled: Scaled<Fix10x1> = dyn_pad.to_scaled().unwrap();
  assert_eq!(*exported_scaled.value(), dec!(1.2 as Fix10x1));
  assert_eq!(exported_scaled.scale(), 4);
  assert_eq!(exported_scaled.to_string(), "1.2000");

  // Reject -1 and 65536 as Scaled metadata FIRST (even for zero or negative into unsigned).
  for bad_scale in [-1, 65_536, i32::MIN, i32::MAX] {
    let z = D18::from_parts(0, bad_scale).unwrap();
    assert_eq!(
      z.to_scaled::<U10, U2, i64>().err(),
      Some(DynamicDecimalError::ScaleOutOfRange)
    );
    let neg = D18::from_parts(-5, bad_scale).unwrap();
    assert_eq!(
      neg.to_scaled::<U2, U0, u8>().err(),
      Some(DynamicDecimalError::ScaleOutOfRange)
    );
  }
  // Boundary scales 0 and 65535 are accepted as metadata for zero.
  assert_eq!(
    D18::from_parts(0, 0)
      .unwrap()
      .to_scaled::<U10, U2, i64>()
      .unwrap()
      .scale(),
    0
  );
  assert_eq!(
    D18::from_parts(0, 65_535)
      .unwrap()
      .to_scaled::<U10, U2, i64>()
      .unwrap()
      .scale(),
    65_535
  );

  // Convert 1 @ -3 from D=1 into four integral digits (Decimal<U4, U0>) despite D=1!
  let one_thousand = D1::from_parts(1, -3).unwrap();
  let fixed_thousand: Fix4x0 = one_thousand.to_decimal().unwrap();
  assert_eq!(fixed_thousand, dec!(1000 as Fix4x0));
  let neg_thousand = D1::from_parts(-1, -3).unwrap();
  assert_eq!(
    neg_thousand.to_decimal::<U4, U0, i16>().unwrap(),
    dec!(-1000 as Fix4x0)
  );
  // 1 @ -4 = 10000 exceeds 4 integral digits.
  assert_eq!(
    D1::from_parts(1, -4)
      .unwrap()
      .to_decimal::<U4, U0, i16>()
      .err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Reduction checks target range BEFORE Inexact, and never fails early on source width.
  assert_eq!(
    D18::parse("1000.0")
      .unwrap()
      .to_decimal::<U4, U0, i16>()
      .unwrap(),
    dec!(1000 as Fix4x0)
  );
  assert_eq!(
    D18::parse("10000.5")
      .unwrap()
      .to_decimal::<U4, U0, i16>()
      .err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D18::parse("9999.5")
      .unwrap()
      .to_decimal::<U4, U0, i16>()
      .err(),
    Some(DynamicDecimalError::Inexact)
  );

  // Negative nonzero for unsigned destination beats OutOfRange and Inexact.
  assert_eq!(
    D18::parse("-0.5").unwrap().to_decimal::<U2, U0, u8>().err(),
    Some(DynamicDecimalError::Negative)
  );
  assert_eq!(
    D18::parse("-9999.5")
      .unwrap()
      .to_decimal::<U2, U0, u8>()
      .err(),
    Some(DynamicDecimalError::Negative)
  );
  // Unsigned dynamic importing negative Scaled or Decimal rejects Negative BEFORE Inexact/OutOfRange.
  let neg_s_inexact = Scaled::new(dec!(-123.45 as Fix10x2), 1);
  assert_eq!(
    U2Dec::from_scaled(&neg_s_inexact).err(),
    Some(DynamicDecimalError::Negative)
  );
  assert_eq!(
    U2Dec::from_decimal(neg_s_inexact.value()).err(),
    Some(DynamicDecimalError::Negative)
  );

  // Fixed unsigned round-trip and extreme scale reductions (drop > 308 -> Inexact for nonzero).
  let u_fix = dec!(42 as FixU2x0);
  let u_dyn = U2Dec::from_decimal(&u_fix).unwrap();
  assert_eq!(u_dyn.into_parts(), (42, 0));
  assert_eq!(u_dyn.to_decimal::<U2, U0, u8>().unwrap(), u_fix);

  let tiny = D2::from_parts(1, i32::MAX).unwrap();
  assert_eq!(
    tiny.to_decimal::<U4, U0, i16>().err(),
    Some(DynamicDecimalError::Inexact)
  );
  let huge = D2::from_parts(1, i32::MIN).unwrap();
  assert_eq!(
    huge.to_decimal::<U4, U0, i16>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );
}

#[test]
fn wide_307_308_and_generic_fixed_conversions() {
  type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  type Wide32 = DynamicDecimal<U38, Int<U160, [u32; 5]>>;
  type Fix58x18 = Decimal<U58, U18, i256>;
  type Fix289x18 = Decimal<U289, U18, i1024>;
  type Fix300x8 = Decimal<U300, U8, u1024>;
  type Max64 = DynamicDecimal<U308, u1024>;
  type Max32 = DynamicDecimal<U308, Uint<U1024, [u32; 32]>>;

  // Compact28, D28, D38, Wide32, D76 with Fix58x18.
  let c28 = Compact28::parse("-1234567890.123456000").unwrap();
  let f76: Fix58x18 = c28.to_decimal().unwrap();
  let d76 = D76::from_decimal(&f76).unwrap();
  assert_eq!(d76.scale(), 18);
  assert_eq!(d76.to_decimal::<U58, U18, i256>().unwrap(), f76);

  let w32 = Wide32::parse("98765432109876543210.2500").unwrap();
  let s76: Scaled<Fix58x18> = w32.to_scaled().unwrap();
  assert_eq!(s76.scale(), 4);
  assert_eq!(Wide32::from_scaled(&s76).unwrap().scale(), 4);
  assert_eq!(Wide32::from_scaled(&s76).unwrap(), w32);

  // D307 <-> Decimal<U289, U18, i1024> at full 307-digit bounds.
  let f307_max = Fix289x18::MAX;
  let d307_max = D307::from_decimal(&f307_max).unwrap();
  assert_eq!(d307_max.scale(), 18);
  assert_eq!(d307_max.to_decimal::<U289, U18, i1024>().unwrap(), f307_max);
  let f307_min = Fix289x18::MIN;
  let d307_min = D307::from_decimal(&f307_min).unwrap();
  assert_eq!(d307_min.to_decimal::<U289, U18, i1024>().unwrap(), f307_min);

  // U308 unsigned (u1024 and [u32; 32]) <-> Decimal<U300, U8, u1024>.
  let f308_max = Fix300x8::MAX;
  let u64_308 = Max64::from_decimal(&f308_max).unwrap();
  assert_eq!(u64_308.scale(), 8);
  assert_eq!(u64_308.to_decimal::<U300, U8, u1024>().unwrap(), f308_max);
  let u32_308 = Max32::from_decimal(&f308_max).unwrap();
  assert_eq!(u32_308.to_decimal::<U300, U8, u1024>().unwrap(), f308_max);
  assert_eq!(
    D307::from_decimal(&f308_max).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Generic VariableScale round-trip with Decimal and Scaled.
  fn round_trip_fixed<T: VariableScale>(text: &str) -> (T, T) {
    let x = T::parse(text).unwrap();
    let f: Decimal<U18, U3> = x.to_decimal().unwrap();
    let back_f = T::from_decimal(&f).unwrap();
    let s: Scaled<Decimal<U18, U3>> = x.to_scaled().unwrap();
    let back_s = T::from_scaled(&s).unwrap();
    (back_f, back_s)
  }

  let (bf, bs) = round_trip_fixed::<D28>("-42.50");
  assert_eq!(bf.to_string(), "-42.500");
  assert_eq!(bs.to_string(), "-42.50");
  let (bf38, bs38) = round_trip_fixed::<D38>("1234.50000");
  assert_eq!(bf38.to_string(), "1234.500");
  assert_eq!(bs38.to_string(), "1234.50000");
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_dynamic_and_heap_fixed_conversions() {
  use std::rc::Rc;

  use karat::typenum::{U76, U256};

  type BoxDyn = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type RcDyn = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;
  type BoxFix = Decimal<U58, U18, Int<U256, Box<[u64; 4]>>>;

  let b = BoxDyn::parse("-999.12500").unwrap();
  let f: BoxFix = b.to_decimal().unwrap();
  assert_eq!(f.to_string(), "-999.125");
  let s: Scaled<BoxFix> = b.to_scaled().unwrap();
  assert_eq!(s.scale(), 5);
  assert_eq!(s.to_string(), "-999.12500");

  let r = RcDyn::from_scaled(&s).unwrap();
  assert_eq!(r.to_string(), "-999.12500");
  assert_eq!(RcDyn::from_decimal(&f).unwrap().scale(), 18);
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn arc_fixed_conversions() {
  use std::sync::Arc;

  use karat::typenum::{U76, U256};

  type ArcDyn = DynamicDecimal<U76, Int<U256, Arc<[u64; 4]>>>;
  type ArcFix = Decimal<U58, U18, Int<U256, Arc<[u64; 4]>>>;

  let a = ArcDyn::parse("12.3400").unwrap();
  let s: Scaled<ArcFix> = a.to_scaled().unwrap();
  assert_eq!(s.scale(), 4);
  assert_eq!(ArcDyn::from_scaled(&s).unwrap().to_string(), "12.3400");
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_arc_fixed_conversions() {
  use karat::typenum::{U76, U256};

  type TriDyn = DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>;
  type TriFix = Decimal<U58, U18, Int<U256, triomphe::Arc<[u64; 4]>>>;

  let t = TriDyn::parse("-0.0500").unwrap();
  let s: Scaled<TriFix> = t.to_scaled().unwrap();
  assert_eq!(s.scale(), 4);
  assert_eq!(TriDyn::from_scaled(&s).unwrap().to_string(), "-0.0500");
}
