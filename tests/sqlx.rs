//! Integration tests for the `sqlx` (`0.9`) features (`sqlx`, `sqlx-postgres`, `sqlx-mysql`,
//! `sqlx-sqlite`).
#![cfg(feature = "sqlx")]

use ::sqlx::{
  Any, Arguments, Decode, Encode, Type, Value,
  any::{AnyArguments, AnyTypeInfo, AnyTypeInfoKind, AnyValue},
};
use karat::{
  B160, B256, BytesRepr, Ceiling, Decimal, Down, FitsBits, FitsBytes, FixedBits, FixedBytes,
  FixedHash, Floor, H1, HalfDown, HalfEven, HalfUp, Int, Layout, NonZeroI1, NonZeroI7, NonZeroI63,
  NonZeroI256, NonZeroU1, NonZeroU7, NonZeroU63, NonZeroU256, Rounded, RoundingPolicy, Saturating,
  Scaled, Storage, TryFromSliceError, Uint, UintRepr, Up, Up05, Wrapping, b0, b1, b256, b4096, dec,
  h, i0, i1, i7, i63, i65, i256, i4096,
  typenum::{U0, U1, U2, U4, U10, U12, U16, U18, U32, U60, U64, U128, U308, U4096},
  u0, u1, u7, u63, u256, u320, u1024, u4096,
  web3::{Address, Pubkey},
};

fn any_encode<'q, T>(value: T) -> AnyValue
where
  T: Encode<'q, Any> + Type<Any>,
{
  let mut args = AnyArguments::default();
  args.add(value).expect("AnyArguments::add failed");
  let kind = args.values.0.pop().expect("encoded Any value");
  AnyValue { kind }
}

fn any_round_trip<T>(value: T)
where
  T: for<'q> Encode<'q, Any>
    + for<'r> Decode<'r, Any>
    + Type<Any>
    + PartialEq
    + core::fmt::Debug
    + Clone,
{
  let encoded = any_encode(value.clone());
  assert!(T::compatible(encoded.type_info().as_ref()));
  let decoded = T::decode(encoded.as_ref()).expect("Any decode failed");
  assert_eq!(decoded, value);
}

#[test]
fn any_decimal_scaled_and_rounded() {
  type D10x2 = Decimal<U10, U2>;
  type D2x2 = Decimal<U2, U2>;
  type U4x2 = Decimal<U4, U2, u32>;
  type S10x4 = Scaled<Decimal<U10, U4>>;
  type TokenAmount = Decimal<U60, U18, u320>;

  assert_eq!(D10x2::type_info().kind(), AnyTypeInfoKind::Text);
  assert!(D10x2::compatible(&AnyTypeInfo {
    kind: AnyTypeInfoKind::Text
  }));
  assert!(D10x2::compatible(&AnyTypeInfo {
    kind: AnyTypeInfoKind::BigInt
  }));
  assert!(!D10x2::compatible(&AnyTypeInfo {
    kind: AnyTypeInfoKind::Double
  }));
  assert!(!D10x2::compatible(&AnyTypeInfo {
    kind: AnyTypeInfoKind::Blob
  }));
  assert!(Rounded::<D10x2, HalfEven>::compatible(&AnyTypeInfo {
    kind: AnyTypeInfoKind::Double
  }));
  assert!(Rounded::<D10x2, HalfEven>::compatible(&AnyTypeInfo {
    kind: AnyTypeInfoKind::Real
  }));

  any_round_trip(D10x2::ZERO);
  any_round_trip(dec!(12345.67 as D10x2));
  any_round_trip(dec!(-9876.54 as D10x2));
  any_round_trip(dec!(42.05 as U4x2));
  any_round_trip(Decimal::<U308, U0, u1024>::MAX);
  let tok: TokenAmount = "1234567890.000000000000000001".parse().unwrap();
  any_round_trip(tok);

  // `Scaled` preserves display scale across `Any` text round-trip.
  let scaled: S10x4 = "-0.050000".parse().unwrap();
  let enc = any_encode(scaled);
  let dec_scaled = S10x4::decode(enc.as_ref()).unwrap();
  assert_eq!(dec_scaled, scaled);
  assert_eq!(dec_scaled.scale(), 6);

  // Lossless integer decoding into `Decimal` and `Scaled`.
  let int_v = any_encode(-42i64);
  assert_eq!(
    D10x2::decode(int_v.as_ref()).unwrap(),
    dec!(-42.00 as D10x2)
  );
  let sc_int = S10x4::decode(int_v.as_ref()).unwrap();
  assert_eq!(sc_int.value(), &dec!(-42 as Decimal<U10, U4>));
  assert_eq!(sc_int.scale(), 0);
  let small_v = any_encode(7i16);
  assert_eq!(D10x2::decode(small_v.as_ref()).unwrap(), dec!(7 as D10x2));
  let i32_v = any_encode(123i32);
  assert_eq!(D10x2::decode(i32_v.as_ref()).unwrap(), dec!(123 as D10x2));

  // Strict `Decimal` / `Scaled` reject floats, precision loss, overflow, and unsupported types.
  let f64_v = any_encode(1.25f64);
  let f32_v = any_encode(1.5f32);
  let bool_v = any_encode(true);
  assert!(D10x2::decode(f64_v.as_ref()).is_err());
  assert!(D10x2::decode(f32_v.as_ref()).is_err());
  assert!(S10x4::decode(f64_v.as_ref()).is_err());
  assert!(D10x2::decode(bool_v.as_ref()).is_err());
  assert!(D10x2::decode(any_encode("1.005").as_ref()).is_err());
  assert!(U4x2::decode(any_encode(-1i64).as_ref()).is_err());

  // `Rounded` performs single-rounding on text and `f32`/`f64` floats across policies.
  fn dec_rounded<P: RoundingPolicy>(val: &AnyValue) -> D2x2 {
    Rounded::<D2x2, P>::decode(val.as_ref())
      .unwrap()
      .into_inner()
  }
  let tie = any_encode("1.005");
  assert_eq!(dec_rounded::<Up>(&tie), dec!(1.01));
  assert_eq!(dec_rounded::<Down>(&tie), dec!(1.00));
  assert_eq!(dec_rounded::<Ceiling>(&tie), dec!(1.01));
  assert_eq!(dec_rounded::<Floor>(&tie), dec!(1.00));
  assert_eq!(dec_rounded::<HalfUp>(&tie), dec!(1.01));
  assert_eq!(dec_rounded::<HalfDown>(&tie), dec!(1.00));
  assert_eq!(dec_rounded::<HalfEven>(&tie), dec!(1.00));
  assert_eq!(dec_rounded::<Up05>(&tie), dec!(1.01));

  // Binary float `0.1f64` (> 0.1) rounds up under `Up`/`Ceiling` and to `0.10` under `HalfEven`.
  let f_point1 = any_encode(0.1f64);
  assert_eq!(dec_rounded::<HalfEven>(&f_point1), dec!(0.10));
  assert_eq!(dec_rounded::<Up>(&f_point1), dec!(0.11));
  assert_eq!(dec_rounded::<Ceiling>(&f_point1), dec!(0.11));
  assert_eq!(dec_rounded::<Floor>(&f_point1), dec!(0.10));
  assert_eq!(dec_rounded::<HalfEven>(&f32_v), dec!(1.50));
  assert!(Rounded::<D2x2, HalfEven>::decode(any_encode(f64::NAN).as_ref()).is_err());
  assert!(Rounded::<D2x2, HalfEven>::decode(any_encode(f64::INFINITY).as_ref()).is_err());

  // `Rounded<Scaled<D>, P>` preserves exact scale or switches to `FRACTION` when rounded.
  type RS2x2 = Rounded<Scaled<D2x2>, HalfEven>;
  let exact_rs = RS2x2::decode(any_encode("1.2000").as_ref()).unwrap();
  assert_eq!(exact_rs.as_inner().value(), &dec!(1.20 as D2x2));
  assert_eq!(exact_rs.as_inner().scale(), 4);
  let rounded_rs = RS2x2::decode(any_encode("1.235").as_ref()).unwrap();
  assert_eq!(rounded_rs.as_inner().value(), &dec!(1.24 as D2x2));
  assert_eq!(rounded_rs.as_inner().scale(), 2);
  let float_rs = RS2x2::decode(any_encode(1.25f64).as_ref()).unwrap();
  assert_eq!(float_rs.as_inner().value(), &dec!(1.25 as D2x2));
  assert_eq!(float_rs.as_inner().scale(), 2);
  any_round_trip(exact_rs);
}

#[test]
fn any_bytes_hash_and_bits() {
  let addr: Address = h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
  let pk: Pubkey = h!("0x0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20");
  let raw_pk = pk.to_be_bytes();
  let b256_bytes = B256::from_be_bytes(raw_pk);
  let bits256 = b256::from_uint(u256::from_be_bytes(raw_pk));

  assert_eq!(Address::type_info().kind(), AnyTypeInfoKind::Blob);
  any_round_trip(addr);
  any_round_trip(*addr.as_fixed_bytes());
  any_round_trip(pk);
  any_round_trip(b256_bytes);
  any_round_trip(bits256);

  // Zero-bit types emit and accept empty blobs, rejecting non-empty slices.
  any_round_trip(FixedBytes::<U0>::ZERO);
  any_round_trip(FixedHash::<U0>::ZERO);
  any_round_trip(b0::ZERO);
  let one_byte = any_encode(vec![0u8]);
  assert_eq!(
    FixedBytes::<U0>::decode(one_byte.as_ref())
      .unwrap_err()
      .downcast_ref::<TryFromSliceError>(),
    Some(&TryFromSliceError::Length)
  );
  assert_eq!(
    b0::decode(one_byte.as_ref())
      .unwrap_err()
      .downcast_ref::<TryFromSliceError>(),
    Some(&TryFromSliceError::Length)
  );

  // Partial-byte widths enforce unused high-bit zero validation.
  let fb1 = FixedBytes::<U1>::try_from_slice(&[0x01]).unwrap();
  let fh1 = H1::from_fixed_bytes(fb1);
  let bits1 = b1::from_uint(u1::ONE);
  any_round_trip(fb1);
  any_round_trip(fh1);
  any_round_trip(bits1);
  let dirty1 = any_encode(vec![0x02u8]);
  assert_eq!(
    FixedBytes::<U1>::decode(dirty1.as_ref())
      .unwrap_err()
      .downcast_ref::<TryFromSliceError>(),
    Some(&TryFromSliceError::Overflow)
  );
  assert_eq!(
    b1::decode(dirty1.as_ref())
      .unwrap_err()
      .downcast_ref::<TryFromSliceError>(),
    Some(&TryFromSliceError::Overflow)
  );

  let fb12: FixedBytes<U12> = "0x0abc".parse().unwrap();
  let bits12 = FixedBits::<U12>::from_uint(Uint::<U12>::new(0x0abc));
  any_round_trip(fb12);
  any_round_trip(bits12);
  let dirty12 = any_encode(vec![0x1au8, 0xbc]);
  assert_eq!(
    FixedBytes::<U12>::decode(dirty12.as_ref())
      .unwrap_err()
      .downcast_ref::<TryFromSliceError>(),
    Some(&TryFromSliceError::Overflow)
  );
  assert_eq!(
    FixedBits::<U12>::decode(dirty12.as_ref())
      .unwrap_err()
      .downcast_ref::<TryFromSliceError>(),
    Some(&TryFromSliceError::Overflow)
  );

  // Wide (> 256 B) path.
  let wide_be: Vec<u8> = (0..512u32)
    .map(|i| (i as u8).wrapping_mul(37).wrapping_add(11))
    .collect();
  let fb4096 = FixedBytes::<U4096>::try_from_slice(&wide_be).unwrap();
  let fh4096 = FixedHash::<U4096>::from_fixed_bytes(fb4096);
  let bits4096 = b4096::from_uint(u4096::checked_from_be_slice(&wide_be).unwrap());
  any_round_trip(fb4096);
  any_round_trip(fh4096);
  any_round_trip(bits4096);
}

#[test]
fn any_integers_and_wrappers() {
  assert_eq!(u0::type_info().kind(), AnyTypeInfoKind::SmallInt);
  assert_eq!(u7::type_info().kind(), AnyTypeInfoKind::SmallInt);
  assert_eq!(Uint::<U16>::type_info().kind(), AnyTypeInfoKind::Integer);
  assert_eq!(Uint::<U32>::type_info().kind(), AnyTypeInfoKind::BigInt);
  assert_eq!(u63::type_info().kind(), AnyTypeInfoKind::BigInt);
  assert_eq!(Uint::<U64>::type_info().kind(), AnyTypeInfoKind::Text);
  assert_eq!(u256::type_info().kind(), AnyTypeInfoKind::Text);

  assert_eq!(i0::type_info().kind(), AnyTypeInfoKind::SmallInt);
  assert_eq!(Int::<U16>::type_info().kind(), AnyTypeInfoKind::SmallInt);
  assert_eq!(Int::<U32>::type_info().kind(), AnyTypeInfoKind::Integer);
  assert_eq!(Int::<U64>::type_info().kind(), AnyTypeInfoKind::BigInt);
  assert_eq!(i65::type_info().kind(), AnyTypeInfoKind::Text);
  assert_eq!(i256::type_info().kind(), AnyTypeInfoKind::Text);

  any_round_trip(u0::ZERO);
  any_round_trip(u1::ONE);
  any_round_trip(u7::MAX);
  any_round_trip(Uint::<U16>::MAX);
  any_round_trip(Uint::<U32>::MAX);
  any_round_trip(u63::MAX);
  any_round_trip(Uint::<U64>::MAX);
  any_round_trip(Uint::<U128>::MAX);
  any_round_trip(u256::MAX);
  any_round_trip(u4096::MAX);

  any_round_trip(i0::ZERO);
  any_round_trip(i1::MIN);
  any_round_trip(i7::MIN);
  any_round_trip(Int::<U16>::MIN);
  any_round_trip(Int::<U32>::MIN);
  any_round_trip(i63::MAX);
  any_round_trip(Int::<U64>::MIN);
  any_round_trip(i65::MIN);
  any_round_trip(i256::MIN);
  any_round_trip(i4096::MIN);

  any_round_trip(NonZeroU1::ONE);
  any_round_trip(NonZeroU7::MAX);
  any_round_trip(NonZeroU63::MAX);
  any_round_trip(NonZeroU256::MAX);
  any_round_trip(NonZeroI1::MIN);
  any_round_trip(NonZeroI7::MIN);
  any_round_trip(NonZeroI63::MAX);
  any_round_trip(NonZeroI256::MIN);

  // Wrappers delegate transparently.
  any_round_trip(Wrapping(u256::MAX));
  any_round_trip(Saturating(i256::MIN));
  any_round_trip(Wrapping(dec!(12.34 as Decimal<U10, U2>)));
  any_round_trip(Saturating(dec!(-56.78 as Decimal<U10, U2>)));

  // Polymorphic decode & rejections.
  assert_eq!(
    u256::decode(any_encode(42i16).as_ref()).unwrap(),
    u256::from(42u64)
  );
  assert_eq!(
    i256::decode(any_encode(-99i32).as_ref()).unwrap(),
    i256::from(-99i64)
  );
  assert_eq!(u7::decode(any_encode("127.00").as_ref()).unwrap(), u7::MAX);
  assert!(u7::decode(any_encode("127.5").as_ref()).is_err());
  assert!(u7::decode(any_encode(-1i64).as_ref()).is_err());
  assert!(NonZeroU7::decode(any_encode(0i64).as_ref()).is_err());
  assert!(NonZeroI7::decode(any_encode("0.0").as_ref()).is_err());
  assert!(u7::decode(any_encode(1.0f64).as_ref()).is_err());
}

#[test]
fn generic_minimal_bounds_any() {
  type D10x2 = Decimal<U10, U2>;

  fn generic_dec<I, F, R>(val: Decimal<I, F, R>) -> Decimal<I, F, R>
  where
    R: Storage,
    (I, F): Layout<R>,
  {
    let enc = any_encode(val);
    Decimal::decode(enc.as_ref()).unwrap()
  }

  fn generic_rounded_encode<I, F, R, P>(val: Rounded<Decimal<I, F, R>, P>) -> AnyValue
  where
    R: Storage,
    (I, F): Layout<R>,
  {
    any_encode(val)
  }

  fn generic_bytes<B, R>(val: FixedBytes<B, R>) -> FixedBytes<B, R>
  where
    B: FitsBytes<R>,
    R: BytesRepr,
  {
    let enc = any_encode(val);
    FixedBytes::decode(enc.as_ref()).unwrap()
  }

  fn generic_uint<B, R>(val: Uint<B, R>) -> Uint<B, R>
  where
    B: FitsBits<R>,
    R: UintRepr,
  {
    let enc = any_encode(val);
    Uint::decode(enc.as_ref()).unwrap()
  }

  struct NonPolicy;
  let d = dec!(123.45 as D10x2);
  assert_eq!(generic_dec(d), d);
  let r_enc = generic_rounded_encode(Rounded::<D10x2, NonPolicy>::new(d));
  assert_eq!(D10x2::decode(r_enc.as_ref()).unwrap(), d);
  let b = B160::repeat_byte(0x42);
  assert_eq!(generic_bytes(b), b);
  let x = u7::new(77);
  assert_eq!(generic_uint(x), x);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn any_heap_storages() {
  use std::rc::Rc;

  use karat::{
    FixedNonZero, NonZeroUint,
    typenum::{U256, U320},
  };

  type BoxU256 = Uint<U256, Box<[u64; 4]>>;
  type RcI256 = Int<U256, Rc<[u64; 4]>>;
  type BoxNzU256 = NonZeroUint<U256, Box<[u64; 4]>>;
  type RcFb256 = FixedBytes<U256, Rc<[u64; 4]>>;
  type BoxDec = Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>;

  let inline_u = u256::from(0xdead_beef_cafe_babeu64);
  let inline_i = i256::from(-0x1234_5678_9abc_def0i64);
  let inline_d: Decimal<U60, U18, u320> = "1234567890.000000000000000001".parse().unwrap();

  let box_u = BoxU256::decode(any_encode(inline_u).as_ref()).unwrap();
  any_round_trip(box_u.clone());
  let box_nz = BoxNzU256::new(box_u).unwrap();
  any_round_trip(box_nz);
  let rc_i = RcI256::decode(any_encode(inline_i).as_ref()).unwrap();
  any_round_trip(rc_i);
  let rc_fb = RcFb256::decode(any_encode(B256::repeat_byte(0xab)).as_ref()).unwrap();
  any_round_trip(rc_fb);
  let box_dec = BoxDec::from_inline(inline_d);
  any_round_trip(box_dec);

  #[cfg(target_has_atomic = "ptr")]
  {
    use std::sync::Arc;

    type ArcDec = Decimal<U60, U18, Uint<U320, Arc<[u64; 5]>>>;
    any_round_trip(ArcDec::from_inline(inline_d));
  }
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn any_triomphe_storages() {
  use karat::typenum::{U256, U320};

  type TriU256 = Uint<U256, triomphe::Arc<[u64; 4]>>;
  type TriDec = Decimal<U60, U18, Uint<U320, triomphe::Arc<[u64; 5]>>>;

  let inline_u = u256::from(987_654_321u64);
  let inline_d: Decimal<U60, U18, u320> = "42.125".parse().unwrap();
  let tri_u = TriU256::decode(any_encode(inline_u).as_ref()).unwrap();
  any_round_trip(tri_u);
  any_round_trip(TriDec::from_inline(inline_d));
}

// ============================================================================
// `sqlx-postgres` offline wire, type-info, and `PgHasArrayType` tests
// ============================================================================

#[cfg(feature = "sqlx-postgres")]
mod postgres_tests {
  use ::sqlx::{
    Encode, Postgres, Type,
    encode::IsNull,
    postgres::{PgArgumentBuffer, PgHasArrayType, PgTypeInfo, types::Oid},
  };
  use karat::{
    B256, Decimal, FixedBits, FixedBytes, FixedHash, H256, HalfEven, Int, NonZeroI15, NonZeroI17,
    NonZeroI31, NonZeroI33, NonZeroI63, NonZeroI65, NonZeroI256, NonZeroInt, NonZeroU15,
    NonZeroU31, NonZeroU63, NonZeroU256, PgNumericError, Rounded, Saturating, Scaled, Uint,
    Wrapping, b256, dec, h, i0, i1, i15, i17, i31, i33, i63, i65, i256,
    typenum::{U0, U2, U4, U6, U8, U10, U12, U16, U18, U32, U60, U64, U128, U8192},
    u0, u15, u31, u63, u256, u320,
    web3::Address,
  };

  fn pg_encode<T: for<'q> Encode<'q, Postgres>>(value: &T) -> Vec<u8> {
    let mut buf = PgArgumentBuffer::default();
    let is_null = value.encode_by_ref(&mut buf).expect("Pg encode failed");
    assert!(matches!(is_null, IsNull::No));
    buf.to_vec()
  }

  #[test]
  fn postgres_type_info_and_arrays() {
    type D10x2 = Decimal<U10, U2>;
    type S10x4 = Scaled<Decimal<U10, U4>>;
    type R10x2 = Rounded<D10x2, HalfEven>;

    let oid_numeric = PgTypeInfo::with_oid(Oid(1700));
    let name_numeric = PgTypeInfo::with_name("numeric");
    let oid_numeric_arr = PgTypeInfo::with_oid(Oid(1231));
    let arr_numeric = PgTypeInfo::array_of("numeric");
    let legacy_numeric_arr = PgTypeInfo::with_name("_numeric");
    let text_ty = <String as Type<Postgres>>::type_info();
    let int4_ty = <i32 as Type<Postgres>>::type_info();
    let bytea_ty = <Vec<u8> as Type<Postgres>>::type_info();
    let bytea_arr = <Vec<u8> as PgHasArrayType>::array_type_info();

    // `Decimal`, `Scaled`, `Rounded`: `NUMERIC` and `NUMERIC[]`.
    assert!(D10x2::compatible(&oid_numeric));
    assert!(D10x2::compatible(&name_numeric));
    assert!(!D10x2::compatible(&text_ty));
    assert!(!D10x2::compatible(&int4_ty));
    assert!(!D10x2::compatible(&bytea_ty));
    assert!(D10x2::array_compatible(&oid_numeric_arr));
    assert!(D10x2::array_compatible(&arr_numeric));
    assert!(D10x2::array_compatible(&legacy_numeric_arr));
    assert!(!D10x2::array_compatible(&bytea_arr));
    assert!(S10x4::compatible(&oid_numeric));
    assert!(S10x4::array_compatible(&oid_numeric_arr));
    assert!(R10x2::compatible(&oid_numeric));
    assert!(R10x2::array_compatible(&oid_numeric_arr));
    assert!(<Vec<D10x2> as Type<Postgres>>::compatible(&oid_numeric_arr));

    // `FixedBytes`, `FixedHash`, `FixedBits`: `BYTEA` and `BYTEA[]`.
    assert!(B256::compatible(&bytea_ty));
    assert!(H256::compatible(&bytea_ty));
    assert!(b256::compatible(&bytea_ty));
    assert!(B256::array_compatible(&bytea_arr));
    assert!(H256::array_compatible(&bytea_arr));
    assert!(b256::array_compatible(&bytea_arr));
    assert!(!B256::array_compatible(&oid_numeric_arr));
    assert!(<Vec<B256> as Type<Postgres>>::compatible(&bytea_arr));

    // Exact `INT2`/`INT4`/`INT8`/`NUMERIC` width thresholds and matching array types.
    let int2_ty = <i16 as Type<Postgres>>::type_info();
    let int8_ty = <i64 as Type<Postgres>>::type_info();
    let int2_arr = <i16 as PgHasArrayType>::array_type_info();
    let int4_arr = <i32 as PgHasArrayType>::array_type_info();
    let int8_arr = <i64 as PgHasArrayType>::array_type_info();

    assert!(u0::type_info().type_eq(&int2_ty));
    assert!(u15::type_info().type_eq(&int2_ty));
    assert!(u15::array_type_info().type_eq(&int2_arr));
    assert!(NonZeroU15::type_info().type_eq(&int2_ty));
    assert!(Uint::<U16>::type_info().type_eq(&int4_ty));
    assert!(u31::type_info().type_eq(&int4_ty));
    assert!(u31::array_type_info().type_eq(&int4_arr));
    assert!(NonZeroU31::type_info().type_eq(&int4_ty));
    assert!(Uint::<U32>::type_info().type_eq(&int8_ty));
    assert!(u63::type_info().type_eq(&int8_ty));
    assert!(u63::array_type_info().type_eq(&int8_arr));
    assert!(NonZeroU63::type_info().type_eq(&int8_ty));
    assert!(Uint::<U64>::type_info().type_eq(&name_numeric));
    assert!(u256::array_type_info().type_eq(&arr_numeric));
    assert!(NonZeroU256::type_info().type_eq(&name_numeric));

    assert!(i0::type_info().type_eq(&int2_ty));
    assert!(i1::type_info().type_eq(&int2_ty));
    assert!(i15::type_info().type_eq(&int2_ty));
    assert!(Int::<U16>::type_info().type_eq(&int2_ty));
    assert!(NonZeroI15::type_info().type_eq(&int2_ty));
    assert!(NonZeroInt::<U16>::type_info().type_eq(&int2_ty));
    assert!(i17::type_info().type_eq(&int4_ty));
    assert!(i31::type_info().type_eq(&int4_ty));
    assert!(Int::<U32>::type_info().type_eq(&int4_ty));
    assert!(NonZeroI17::type_info().type_eq(&int4_ty));
    assert!(NonZeroI31::type_info().type_eq(&int4_ty));
    assert!(i33::type_info().type_eq(&int8_ty));
    assert!(i63::type_info().type_eq(&int8_ty));
    assert!(Int::<U64>::type_info().type_eq(&int8_ty));
    assert!(NonZeroI33::type_info().type_eq(&int8_ty));
    assert!(NonZeroI63::type_info().type_eq(&int8_ty));
    assert!(i65::type_info().type_eq(&name_numeric));
    assert!(i256::array_type_info().type_eq(&arr_numeric));
    assert!(NonZeroI65::type_info().type_eq(&name_numeric));
    assert!(NonZeroI256::type_info().type_eq(&name_numeric));

    // Polymorphic compatibility on integers (`INT2`/`INT4`/`INT8`/`NUMERIC`).
    for ty in [&int2_ty, &int4_ty, &int8_ty, &oid_numeric, &name_numeric] {
      assert!(u15::compatible(ty));
      assert!(u256::compatible(ty));
      assert!(i256::compatible(ty));
    }
    assert!(!u256::compatible(&text_ty));
    assert!(!u256::compatible(&bytea_ty));

    // Wrappers delegate `PgHasArrayType` transparently.
    assert!(Wrapping::<D10x2>::array_compatible(&oid_numeric_arr));
    assert!(Saturating::<u31>::array_type_info().type_eq(&int4_arr));
  }

  #[test]
  fn postgres_wire_encode_vectors() {
    type D10x2 = Decimal<U10, U2>;
    type D10x6 = Decimal<U10, U6>;
    type D10x8 = Decimal<U10, U8>;
    type TokenAmount = Decimal<U60, U18, u320>;

    assert_eq!(
      pg_encode(&D10x2::ZERO),
      [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02]
    );
    assert_eq!(
      pg_encode(&dec!(-0.05 as D10x2)),
      [0x00, 0x01, 0xff, 0xff, 0x40, 0x00, 0x00, 0x02, 0x01, 0xf4]
    );
    assert_eq!(
      pg_encode(&dec!(0.00001234 as D10x8)),
      [0x00, 0x01, 0xff, 0xfe, 0x00, 0x00, 0x00, 0x08, 0x04, 0xd2]
    );
    assert_eq!(
      pg_encode(&dec!(3950.123456 as D10x6)),
      [
        0x00, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x06, 0x0f, 0x6e, 0x04, 0xd2, 0x15, 0xe0,
      ]
    );
    let tok: TokenAmount = "1234567890.000000000000000001".parse().unwrap();
    assert_eq!(
      pg_encode(&tok),
      [
        0x00, 0x08, 0x00, 0x02, 0x00, 0x00, 0x00, 0x12, 0x00, 0x0c, 0x0d, 0x80, 0x1e, 0xd2, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x64,
      ]
    );

    // `Scaled` scale > 16383 fails with `PgNumericError::ScaleOverflow`.
    let too_wide_scale = Scaled::new(dec!(1.25 as D10x2), 0x4000);
    let mut buf = PgArgumentBuffer::default();
    let err = too_wide_scale.encode_by_ref(&mut buf).unwrap_err();
    assert_eq!(
      err.downcast_ref::<PgNumericError>(),
      Some(&PgNumericError::ScaleOverflow)
    );

    // `FixedBytes`/`FixedHash`/`FixedBits` encode raw big-endian bytes.
    let addr: Address = h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
    assert_eq!(pg_encode(&addr), addr.to_be_bytes());
    assert!(pg_encode(&FixedBytes::<U0>::ZERO).is_empty());
    let fb12: FixedBytes<U12> = "0x0abc".parse().unwrap();
    assert_eq!(pg_encode(&fb12), [0x0a, 0xbc]);
    assert_eq!(
      pg_encode(&FixedBits::<U12>::from_uint(Uint::<U12>::new(0x0abc))),
      [0x0a, 0xbc]
    );
    assert_eq!(
      pg_encode(&FixedHash::<U12>::from_fixed_bytes(fb12)),
      [0x0a, 0xbc]
    );

    // Native `INT2`/`INT4`/`INT8`, 128/256-bit `NUMERIC`, and wide `> 4096`-bit `NUMERIC`.
    assert_eq!(pg_encode(&u15::MAX), i16::MAX.to_be_bytes());
    assert_eq!(pg_encode(&u31::MAX), i32::MAX.to_be_bytes());
    assert_eq!(pg_encode(&u63::MAX), i64::MAX.to_be_bytes());
    assert_eq!(pg_encode(&Int::<U16>::MIN), i16::MIN.to_be_bytes());
    assert_eq!(pg_encode(&Int::<U32>::MIN), i32::MIN.to_be_bytes());
    assert_eq!(pg_encode(&Int::<U64>::MIN), i64::MIN.to_be_bytes());
    assert_eq!(
      pg_encode(&Uint::<U128>::MAX),
      [
        0x00, 0x0a, 0x00, 0x09, 0x00, 0x00, 0x00, 0x00, 0x01, 0x54, 0x0b, 0x07, 0x1a, 0x24, 0x03,
        0xaa, 0x12, 0x1a, 0x18, 0xc1, 0x11, 0xff, 0x10, 0xdd, 0x1a, 0xa5, 0x05, 0xaf,
      ]
    );
    let wide_8192 = Uint::<U8192>::MAX;
    let wide_wire = pg_encode(&wide_8192);
    assert!(wide_wire.len() > 8);
    assert_eq!(pg_encode(&Wrapping(u15::MAX)), i16::MAX.to_be_bytes());
    assert_eq!(
      pg_encode(&Saturating(Int::<U64>::MIN)),
      i64::MIN.to_be_bytes()
    );

    // `Vec<T>` PostgreSQL binary array encoding works for both fixed-OID and `NUMERIC` elements.
    let dec_arr = vec![dec!(1.25 as D10x2), dec!(-0.50 as D10x2)];
    let dec_arr_wire = pg_encode(&dec_arr);
    assert_eq!(&dec_arr_wire[0..4], &1i32.to_be_bytes()); // ndim = 1
    assert_eq!(&dec_arr_wire[12..16], &2i32.to_be_bytes()); // len = 2

    let int_arr = vec![u31::MAX, u31::ZERO];
    let int_arr_wire = pg_encode(&int_arr);
    assert_eq!(&int_arr_wire[0..4], &1i32.to_be_bytes());
    assert_eq!(&int_arr_wire[8..12], &23u32.to_be_bytes()); // INT4 OID = 23
    assert_eq!(&int_arr_wire[12..16], &2i32.to_be_bytes());

    let bytes_arr = vec![addr];
    let bytes_arr_wire = pg_encode(&bytes_arr);
    assert_eq!(&bytes_arr_wire[8..12], &17u32.to_be_bytes()); // BYTEA OID = 17
    assert_eq!(&bytes_arr_wire[12..16], &1i32.to_be_bytes());
  }
}

// ============================================================================
// `sqlx-mysql` offline wire and type-info tests
// ============================================================================

#[cfg(feature = "sqlx-mysql")]
mod mysql_tests {
  use ::sqlx::{Encode, MySql, Type, TypeInfo, encode::IsNull};
  use karat::{
    B160, Decimal, FixedBits, FixedBytes, HalfEven, Int, NonZeroInt, NonZeroUint, Rounded,
    Saturating, Scaled, Uint, Wrapping, dec, h, i0, i7, i15, i31, i63, i65, i256,
    typenum::{U0, U2, U4, U8, U10, U12, U16, U32, U64, U128},
    u0, u7, u15, u31, u63, u256,
    web3::Address,
  };

  fn mysql_encode<T: for<'q> Encode<'q, MySql>>(value: &T) -> Vec<u8> {
    let mut buf = Vec::new();
    let is_null = value.encode_by_ref(&mut buf).expect("MySql encode failed");
    assert!(matches!(is_null, IsNull::No));
    buf
  }

  #[test]
  fn mysql_type_info_and_wire_encode() {
    type D10x2 = Decimal<U10, U2>;
    type S10x4 = Scaled<Decimal<U10, U4>>;
    type R10x2 = Rounded<D10x2, HalfEven>;

    let str_ty = <str as Type<MySql>>::type_info();
    let i8_ty = <i8 as Type<MySql>>::type_info();
    let i16_ty = <i16 as Type<MySql>>::type_info();
    let i32_ty = <i32 as Type<MySql>>::type_info();
    let i64_ty = <i64 as Type<MySql>>::type_info();
    let u8_ty = <u8 as Type<MySql>>::type_info();
    let u16_ty = <u16 as Type<MySql>>::type_info();
    let u32_ty = <u32 as Type<MySql>>::type_info();
    let u64_ty = <u64 as Type<MySql>>::type_info();

    assert_eq!(D10x2::type_info().name(), str_ty.name());
    assert!(D10x2::compatible(&str_ty));
    assert!(S10x4::compatible(&str_ty));
    assert!(R10x2::compatible(&str_ty));
    assert!(!D10x2::compatible(&i64_ty));

    // Lossless native MySQL signed and unsigned integer widths up to 64 bits.
    assert_eq!(u0::type_info(), u8_ty);
    assert_eq!(u7::type_info(), u8_ty);
    assert_eq!(Uint::<U8>::type_info(), u8_ty);
    assert_eq!(u15::type_info(), u16_ty);
    assert_eq!(Uint::<U16>::type_info(), u16_ty);
    assert_eq!(u31::type_info(), u32_ty);
    assert_eq!(Uint::<U32>::type_info(), u32_ty);
    assert_eq!(u63::type_info(), u64_ty);
    assert_eq!(Uint::<U64>::type_info(), u64_ty);
    assert_eq!(Uint::<U128>::type_info().name(), str_ty.name());
    assert_eq!(u256::type_info().name(), str_ty.name());

    assert_eq!(i0::type_info(), i8_ty);
    assert_eq!(i7::type_info(), i8_ty);
    assert_eq!(Int::<U8>::type_info(), i8_ty);
    assert_eq!(i15::type_info(), i16_ty);
    assert_eq!(Int::<U16>::type_info(), i16_ty);
    assert_eq!(i31::type_info(), i32_ty);
    assert_eq!(Int::<U32>::type_info(), i32_ty);
    assert_eq!(i63::type_info(), i64_ty);
    assert_eq!(Int::<U64>::type_info(), i64_ty);
    assert_eq!(i65::type_info().name(), str_ty.name());
    assert_eq!(i256::type_info().name(), str_ty.name());

    for ty in [
      &i8_ty, &i16_ty, &i32_ty, &i64_ty, &u8_ty, &u16_ty, &u32_ty, &u64_ty, &str_ty,
    ] {
      assert!(u7::compatible(ty));
      assert!(u256::compatible(ty));
      assert!(i256::compatible(ty));
      assert!(NonZeroUint::<U64>::compatible(ty));
      assert!(NonZeroInt::<U64>::compatible(ty));
    }

    // Length-encoded ASCII decimal text for `Decimal`, `Scaled`, `Rounded`, and wide ints.
    let mut expected_dec = vec![6u8];
    expected_dec.extend_from_slice(b"-12.34");
    assert_eq!(mysql_encode(&dec!(-12.34 as D10x2)), expected_dec);
    assert_eq!(
      mysql_encode(&Rounded::<D10x2, HalfEven>::new(dec!(-12.34 as D10x2))),
      expected_dec
    );
    let scaled: S10x4 = "1.5000".parse().unwrap();
    let mut expected_scaled = vec![6u8];
    expected_scaled.extend_from_slice(b"1.5000");
    assert_eq!(mysql_encode(&scaled), expected_scaled);

    // Native little-endian binary integers up to 64 bits.
    assert_eq!(mysql_encode(&Uint::<U8>::MAX), u8::MAX.to_le_bytes());
    assert_eq!(mysql_encode(&Uint::<U16>::MAX), u16::MAX.to_le_bytes());
    assert_eq!(mysql_encode(&Uint::<U32>::MAX), u32::MAX.to_le_bytes());
    assert_eq!(mysql_encode(&Uint::<U64>::MAX), u64::MAX.to_le_bytes());
    assert_eq!(mysql_encode(&Int::<U8>::MIN), i8::MIN.to_le_bytes());
    assert_eq!(mysql_encode(&Int::<U16>::MIN), i16::MIN.to_le_bytes());
    assert_eq!(mysql_encode(&Int::<U32>::MIN), i32::MIN.to_le_bytes());
    assert_eq!(mysql_encode(&Int::<U64>::MIN), i64::MIN.to_le_bytes());
    assert_eq!(
      mysql_encode(&NonZeroUint::<U64>::MAX),
      u64::MAX.to_le_bytes()
    );
    assert_eq!(
      mysql_encode(&NonZeroInt::<U64>::MIN),
      i64::MIN.to_le_bytes()
    );

    // Wide integers emit length-encoded decimal ASCII.
    let u256_text = u256::MAX.to_string();
    let mut expected_u256 = vec![u256_text.len() as u8];
    expected_u256.extend_from_slice(u256_text.as_bytes());
    assert_eq!(mysql_encode(&u256::MAX), expected_u256);

    // Binary fixed bytes/hash/bits emit length-encoded big-endian bytes.
    let addr: Address = h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
    let mut expected_addr = vec![20u8];
    expected_addr.extend_from_slice(&addr.to_be_bytes());
    assert_eq!(mysql_encode(&addr), expected_addr);
    assert_eq!(
      mysql_encode(&B160::from_be_bytes(addr.to_be_bytes())),
      expected_addr
    );
    assert_eq!(mysql_encode(&FixedBytes::<U0>::ZERO), [0u8]);
    let bits12 = FixedBits::<U12>::from_uint(Uint::<U12>::new(0x0abc));
    assert_eq!(mysql_encode(&bits12), [2u8, 0x0a, 0xbc]);

    // Wrappers delegate transparently.
    assert_eq!(
      mysql_encode(&Wrapping(Uint::<U64>::MAX)),
      u64::MAX.to_le_bytes()
    );
    assert_eq!(
      mysql_encode(&Saturating(dec!(-12.34 as D10x2))),
      expected_dec
    );
  }
}

// ============================================================================
// `sqlx-sqlite` live in-memory `sqlite::memory:` round-trip & error tests
// ============================================================================

#[cfg(feature = "sqlx-sqlite")]
mod sqlite_tests {
  use std::{
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Wake, Waker},
    thread::{self, Thread},
  };

  use ::sqlx::{Any, AnyConnection, Connection, Sqlite, SqliteConnection, Type};
  use karat::{
    B256, Ceiling, Decimal, Down, FixedBits, FixedBytes, FixedHash, Floor, H1, H256, HalfDown,
    HalfEven, HalfUp, Int, NonZeroI1, NonZeroI7, NonZeroI63, NonZeroI256, NonZeroU1, NonZeroU7,
    NonZeroU63, NonZeroU256, Rounded, RoundingPolicy, Saturating, Scaled, Uint, Up, Up05, Wrapping,
    b0, b1, b256, b4096, dec, h, i0, i1, i7, i63, i65, i256, i4096,
    typenum::{U0, U1, U2, U4, U10, U12, U18, U60, U64, U308, U4096},
    u0, u1, u7, u63, u256, u320, u1024, u4096,
    web3::{Address, Pubkey},
  };

  fn block_on<F: core::future::Future>(future: F) -> F::Output {
    struct ThreadWaker(Thread);
    impl Wake for ThreadWaker {
      fn wake(self: Arc<Self>) {
        self.0.unpark();
      }
      fn wake_by_ref(self: &Arc<Self>) {
        self.0.unpark();
      }
    }

    let waker = Waker::from(Arc::new(ThreadWaker(thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = pin!(future);
    loop {
      match future.as_mut().poll(&mut cx) {
        Poll::Ready(output) => return output,
        Poll::Pending => thread::park(),
      }
    }
  }

  #[test]
  fn sqlite_decimals_exact_scaled_rounded_and_floats() {
    type D10x2 = Decimal<U10, U2>;
    type D2x2 = Decimal<U2, U2>;
    type U4x2 = Decimal<U4, U2, u32>;
    type S10x4 = Scaled<Decimal<U10, U4>>;
    type TokenAmount = Decimal<U60, U18, u320>;

    block_on(async {
      let mut conn = SqliteConnection::connect("sqlite::memory:").await.unwrap();
      ::sqlx::query(
        "CREATE TABLE decs (id INTEGER PRIMARY KEY, val TEXT, raw_i INTEGER, raw_r REAL)",
      )
      .execute(&mut conn)
      .await
      .unwrap();

      let d1 = dec!(12345.67 as D10x2);
      let d2 = dec!(-0.05 as D10x2);
      let s1: S10x4 = "-42.500000".parse().unwrap();
      let tok: TokenAmount = "1234567890.000000000000000001".parse().unwrap();
      let max308 = Decimal::<U308, U0, u1024>::MAX;

      ::sqlx::query("INSERT INTO decs (id, val, raw_i, raw_r) VALUES (1, ?1, -42, 0.1)")
        .bind(d1)
        .execute(&mut conn)
        .await
        .unwrap();
      ::sqlx::query("INSERT INTO decs (id, val, raw_i, raw_r) VALUES (2, ?1, 7, 1.5)")
        .bind(s1)
        .execute(&mut conn)
        .await
        .unwrap();
      ::sqlx::query("INSERT INTO decs (id, val) VALUES (3, NULL)")
        .execute(&mut conn)
        .await
        .unwrap();

      // Exact round-trips including NULL and wide 308-digit decimals.
      let got_d1: D10x2 = ::sqlx::query_scalar("SELECT val FROM decs WHERE id = 1")
        .fetch_one(&mut conn)
        .await
        .unwrap();
      assert_eq!(got_d1, d1);

      let got_d2: D10x2 = ::sqlx::query_scalar("SELECT ?1")
        .bind(d2)
        .fetch_one(&mut conn)
        .await
        .unwrap();
      assert_eq!(got_d2, d2);

      let got_s1: S10x4 = ::sqlx::query_scalar("SELECT val FROM decs WHERE id = 2")
        .fetch_one(&mut conn)
        .await
        .unwrap();
      assert_eq!(got_s1, s1);
      assert_eq!(got_s1.scale(), 6);

      let got_null: Option<D10x2> = ::sqlx::query_scalar("SELECT val FROM decs WHERE id = 3")
        .fetch_one(&mut conn)
        .await
        .unwrap();
      assert_eq!(got_null, None);

      let got_tok: TokenAmount = ::sqlx::query_scalar("SELECT ?1")
        .bind(tok)
        .fetch_one(&mut conn)
        .await
        .unwrap();
      assert_eq!(got_tok, tok);

      let got_max308: Decimal<U308, U0, u1024> = ::sqlx::query_scalar("SELECT ?1")
        .bind(max308)
        .fetch_one(&mut conn)
        .await
        .unwrap();
      assert_eq!(got_max308, max308);

      // Lossless SQLite `INTEGER` decodes into `Decimal` & `Scaled`.
      let from_int: D10x2 = ::sqlx::query_scalar("SELECT raw_i FROM decs WHERE id = 1")
        .fetch_one(&mut conn)
        .await
        .unwrap();
      assert_eq!(from_int, dec!(-42 as D10x2));

      let from_int_sc: S10x4 = ::sqlx::query_scalar("SELECT raw_i FROM decs WHERE id = 2")
        .fetch_one(&mut conn)
        .await
        .unwrap();
      assert_eq!(from_int_sc.value(), &dec!(7 as Decimal<U10, U4>));
      assert_eq!(from_int_sc.scale(), 0);

      // Strict `Decimal` / `Scaled` reject SQLite `REAL` (`LossyFloat`), precision loss, negative
      // unsigned, and BLOB columns.
      assert!(
        ::sqlx::query_scalar::<Sqlite, D10x2>("SELECT raw_r FROM decs WHERE id = 1")
          .fetch_one(&mut conn)
          .await
          .is_err()
      );
      assert!(
        ::sqlx::query_scalar::<Sqlite, S10x4>("SELECT raw_r FROM decs WHERE id = 2")
          .fetch_one(&mut conn)
          .await
          .is_err()
      );
      assert!(
        ::sqlx::query_scalar::<Sqlite, D2x2>("SELECT '1.005'")
          .fetch_one(&mut conn)
          .await
          .is_err()
      );
      assert!(
        ::sqlx::query_scalar::<Sqlite, U4x2>("SELECT -1")
          .fetch_one(&mut conn)
          .await
          .is_err()
      );
      assert!(
        ::sqlx::query_scalar::<Sqlite, D2x2>("SELECT X'0102'")
          .fetch_one(&mut conn)
          .await
          .is_err()
      );

      // `Rounded` accepts excess-precision TEXT (single-rounding) and SQLite `REAL` via `P::MODE`.
      async fn fetch_rounded<P: RoundingPolicy>(
        conn: &mut SqliteConnection,
        sql: &'static str,
      ) -> D2x2 {
        ::sqlx::query_scalar::<Sqlite, Rounded<D2x2, P>>(sql)
          .fetch_one(conn)
          .await
          .unwrap()
          .into_inner()
      }

      assert_eq!(
        fetch_rounded::<Up>(&mut conn, "SELECT '1.005'").await,
        dec!(1.01)
      );
      assert_eq!(
        fetch_rounded::<Down>(&mut conn, "SELECT '1.005'").await,
        dec!(1.00)
      );
      assert_eq!(
        fetch_rounded::<Ceiling>(&mut conn, "SELECT '1.005'").await,
        dec!(1.01)
      );
      assert_eq!(
        fetch_rounded::<Floor>(&mut conn, "SELECT '1.005'").await,
        dec!(1.00)
      );
      assert_eq!(
        fetch_rounded::<HalfUp>(&mut conn, "SELECT '1.005'").await,
        dec!(1.01)
      );
      assert_eq!(
        fetch_rounded::<HalfDown>(&mut conn, "SELECT '1.005'").await,
        dec!(1.00)
      );
      assert_eq!(
        fetch_rounded::<HalfEven>(&mut conn, "SELECT '1.005'").await,
        dec!(1.00)
      );
      assert_eq!(
        fetch_rounded::<Up05>(&mut conn, "SELECT '1.005'").await,
        dec!(1.01)
      );

      // `raw_r` at id=1 is `0.1` (`f64` > 1/10); `Up`/`Ceiling` -> `0.11`, `HalfEven` -> `0.10`.
      assert_eq!(
        fetch_rounded::<HalfEven>(&mut conn, "SELECT raw_r FROM decs WHERE id = 1").await,
        dec!(0.10)
      );
      assert_eq!(
        fetch_rounded::<Up>(&mut conn, "SELECT raw_r FROM decs WHERE id = 1").await,
        dec!(0.11)
      );
      assert_eq!(
        fetch_rounded::<Floor>(&mut conn, "SELECT raw_r FROM decs WHERE id = 1").await,
        dec!(0.10)
      );

      // `Rounded<Scaled<D>, P>` preserves exact scale on TEXT, uses `FRACTION` when rounded/float.
      type RS2x2 = Rounded<Scaled<D2x2>, HalfEven>;
      let rs_exact: RS2x2 = ::sqlx::query_scalar("SELECT '1.2000'")
        .fetch_one(&mut conn)
        .await
        .unwrap();
      assert_eq!(rs_exact.as_inner().value(), &dec!(1.20 as D2x2));
      assert_eq!(rs_exact.as_inner().scale(), 4);

      let rs_rounded: RS2x2 = ::sqlx::query_scalar("SELECT '1.235'")
        .fetch_one(&mut conn)
        .await
        .unwrap();
      assert_eq!(rs_rounded.as_inner().value(), &dec!(1.24 as D2x2));
      assert_eq!(rs_rounded.as_inner().scale(), 2);

      let rs_float: RS2x2 = ::sqlx::query_scalar("SELECT raw_r FROM decs WHERE id = 2")
        .fetch_one(&mut conn)
        .await
        .unwrap();
      assert_eq!(rs_float.as_inner().value(), &dec!(1.50 as D2x2));
      assert_eq!(rs_float.as_inner().scale(), 2);

      conn.close().await.unwrap();
    });
  }

  #[test]
  fn sqlite_bytes_integers_wrappers_and_any_connection() {
    block_on(async {
      let mut conn = SqliteConnection::connect("sqlite::memory:").await.unwrap();
      ::sqlx::query("CREATE TABLE items (b BLOB, i INTEGER, t TEXT)")
        .execute(&mut conn)
        .await
        .unwrap();

      let addr: Address = h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
      let pk: Pubkey = h!("0x0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20");
      let b256_val = B256::from_be_bytes(pk.to_be_bytes());
      let bits256 = b256::from_uint(u256::from_be_bytes(pk.to_be_bytes()));

      assert_eq!(u63::type_info(), <i64 as Type<Sqlite>>::type_info());
      assert_eq!(Uint::<U64>::type_info(), <str as Type<Sqlite>>::type_info());
      assert_eq!(Int::<U64>::type_info(), <i64 as Type<Sqlite>>::type_info());
      assert_eq!(i65::type_info(), <str as Type<Sqlite>>::type_info());

      // `FixedBytes`, `FixedHash`, `FixedBits` round-trips (`BLOB`, `U0`, partial-byte `U12`,
      // and wide 4096-bit).
      let got_addr: Address = ::sqlx::query_scalar("SELECT ?1")
        .bind(addr)
        .fetch_one(&mut conn)
        .await
        .unwrap();
      assert_eq!(got_addr, addr);
      let got_b256: B256 = ::sqlx::query_scalar("SELECT ?1")
        .bind(b256_val)
        .fetch_one(&mut conn)
        .await
        .unwrap();
      assert_eq!(got_b256, b256_val);
      let got_bits: b256 = ::sqlx::query_scalar("SELECT ?1")
        .bind(bits256)
        .fetch_one(&mut conn)
        .await
        .unwrap();
      assert_eq!(got_bits, bits256);

      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, FixedBytes<U0>>("SELECT ?1")
          .bind(FixedBytes::<U0>::ZERO)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        FixedBytes::<U0>::ZERO
      );
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, b0>("SELECT ?1")
          .bind(b0::ZERO)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        b0::ZERO
      );
      let fb1 = FixedBytes::<U1>::try_from_slice(&[0x01]).unwrap();
      let fh1 = H1::from_fixed_bytes(fb1);
      let bits1 = b1::from_uint(u1::ONE);
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, H1>("SELECT ?1")
          .bind(fh1)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        fh1
      );
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, b1>("SELECT ?1")
          .bind(bits1)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        bits1
      );
      let fb12: FixedBytes<U12> = "0x0abc".parse().unwrap();
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, FixedBytes<U12>>("SELECT ?1")
          .bind(fb12)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        fb12
      );
      assert!(
        ::sqlx::query_scalar::<Sqlite, FixedBytes<U12>>("SELECT X'1abc'")
          .fetch_one(&mut conn)
          .await
          .is_err()
      );
      assert!(
        ::sqlx::query_scalar::<Sqlite, FixedHash<U12>>("SELECT X'0a'")
          .fetch_one(&mut conn)
          .await
          .is_err()
      );
      assert!(
        ::sqlx::query_scalar::<Sqlite, FixedBits<U12>>("SELECT X'1abc'")
          .fetch_one(&mut conn)
          .await
          .is_err()
      );

      let wide_be: Vec<u8> = (0..512u32).map(|i| (i as u8).wrapping_mul(17)).collect();
      let bits4096 = b4096::from_uint(u4096::checked_from_be_slice(&wide_be).unwrap());
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, b4096>("SELECT ?1")
          .bind(bits4096)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        bits4096
      );

      // Lossless `INTEGER` (`<= 63` unsigned / `<= 64` signed) and `TEXT` (`>= 64` unsigned /
      // `>= 65` signed).
      ::sqlx::query("INSERT INTO items (b, i, t) VALUES (?1, ?2, ?3)")
        .bind(pk)
        .bind(u63::MAX)
        .bind(u256::MAX)
        .execute(&mut conn)
        .await
        .unwrap();

      let got_pk: H256 = ::sqlx::query_scalar("SELECT b FROM items")
        .fetch_one(&mut conn)
        .await
        .unwrap();
      assert_eq!(got_pk, pk);
      let got_u63: u63 = ::sqlx::query_scalar("SELECT i FROM items")
        .fetch_one(&mut conn)
        .await
        .unwrap();
      assert_eq!(got_u63, u63::MAX);
      let got_u256: u256 = ::sqlx::query_scalar("SELECT t FROM items")
        .fetch_one(&mut conn)
        .await
        .unwrap();
      assert_eq!(got_u256, u256::MAX);

      // Polymorphic `INTEGER` -> `u256`/`i256` and `TEXT` -> `u7`/`i7`, plus `NonZero*` & wrappers.
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, u256>("SELECT i FROM items")
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        u256::from(i64::MAX as u64)
      );
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, u7>("SELECT '127.00'")
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        u7::MAX
      );
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, u0>("SELECT ?1")
          .bind(u0::ZERO)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        u0::ZERO
      );
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, i0>("SELECT ?1")
          .bind(i0::ZERO)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        i0::ZERO
      );
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, Int<U64>>("SELECT ?1")
          .bind(Int::<U64>::MIN)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        Int::<U64>::MIN
      );
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, i256>("SELECT ?1")
          .bind(i256::MIN)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        i256::MIN
      );
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, u4096>("SELECT ?1")
          .bind(u4096::MAX)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        u4096::MAX
      );
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, i4096>("SELECT ?1")
          .bind(i4096::MIN)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        i4096::MIN
      );
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, NonZeroU1>("SELECT ?1")
          .bind(NonZeroU1::ONE)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        NonZeroU1::ONE
      );
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, NonZeroU63>("SELECT ?1")
          .bind(NonZeroU63::MAX)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        NonZeroU63::MAX
      );
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, NonZeroU256>("SELECT ?1")
          .bind(NonZeroU256::MAX)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        NonZeroU256::MAX
      );
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, NonZeroI1>("SELECT ?1")
          .bind(NonZeroI1::MIN)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        NonZeroI1::MIN
      );
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, NonZeroI63>("SELECT ?1")
          .bind(NonZeroI63::MAX)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        NonZeroI63::MAX
      );
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, NonZeroI256>("SELECT ?1")
          .bind(NonZeroI256::MIN)
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        NonZeroI256::MIN
      );
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, Wrapping<u256>>("SELECT ?1")
          .bind(Wrapping(u256::MAX))
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        Wrapping(u256::MAX)
      );
      assert_eq!(
        ::sqlx::query_scalar::<Sqlite, Saturating<i63>>("SELECT ?1")
          .bind(Saturating(i63::MIN))
          .fetch_one(&mut conn)
          .await
          .unwrap(),
        Saturating(i63::MIN)
      );

      // Integer error paths (negative unsigned, overflow, zero-for-nonzero, fractional, float).
      assert!(
        ::sqlx::query_scalar::<Sqlite, u7>("SELECT -1")
          .fetch_one(&mut conn)
          .await
          .is_err()
      );
      assert!(
        ::sqlx::query_scalar::<Sqlite, u7>("SELECT 128")
          .fetch_one(&mut conn)
          .await
          .is_err()
      );
      assert!(
        ::sqlx::query_scalar::<Sqlite, i7>("SELECT 64")
          .fetch_one(&mut conn)
          .await
          .is_err()
      );
      assert!(
        ::sqlx::query_scalar::<Sqlite, NonZeroU7>("SELECT 0")
          .fetch_one(&mut conn)
          .await
          .is_err()
      );
      assert!(
        ::sqlx::query_scalar::<Sqlite, NonZeroI7>("SELECT '0.00'")
          .fetch_one(&mut conn)
          .await
          .is_err()
      );
      assert!(
        ::sqlx::query_scalar::<Sqlite, u7>("SELECT '1.5'")
          .fetch_one(&mut conn)
          .await
          .is_err()
      );
      assert!(
        ::sqlx::query_scalar::<Sqlite, u7>("SELECT 1.0")
          .fetch_one(&mut conn)
          .await
          .is_err()
      );

      // Heap storages (`Box`, `Arc`, `triomphe::Arc` are `Send`, so they work with `query_scalar`).
      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        use karat::typenum::{U256, U320};

        type BoxU256 = Uint<U256, Box<[u64; 4]>>;
        type BoxDec = Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>;

        let inline_d: Decimal<U60, U18, u320> = "42.125".parse().unwrap();
        let box_u: BoxU256 = ::sqlx::query_scalar("SELECT ?1")
          .bind(u256::MAX)
          .fetch_one(&mut conn)
          .await
          .unwrap();
        assert_eq!(
          ::sqlx::query_scalar::<Sqlite, BoxU256>("SELECT ?1")
            .bind(box_u.clone())
            .fetch_one(&mut conn)
            .await
            .unwrap(),
          box_u
        );
        let box_d = BoxDec::from_inline(inline_d);
        assert_eq!(
          ::sqlx::query_scalar::<Sqlite, BoxDec>("SELECT ?1")
            .bind(box_d.clone())
            .fetch_one(&mut conn)
            .await
            .unwrap(),
          box_d
        );

        #[cfg(target_has_atomic = "ptr")]
        {
          type ArcDec = Decimal<U60, U18, Uint<U320, Arc<[u64; 5]>>>;
          let arc_d = ArcDec::from_inline(inline_d);
          assert_eq!(
            ::sqlx::query_scalar::<Sqlite, ArcDec>("SELECT ?1")
              .bind(arc_d.clone())
              .fetch_one(&mut conn)
              .await
              .unwrap(),
            arc_d
          );
        }
      }

      #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
      {
        use karat::typenum::U320;

        type TriDec = Decimal<U60, U18, Uint<U320, triomphe::Arc<[u64; 5]>>>;
        let inline_d: Decimal<U60, U18, u320> = "42.125".parse().unwrap();
        let tri_d = TriDec::from_inline(inline_d);
        assert_eq!(
          ::sqlx::query_scalar::<Sqlite, TriDec>("SELECT ?1")
            .bind(tri_d.clone())
            .fetch_one(&mut conn)
            .await
            .unwrap(),
          tri_d
        );
      }

      conn.close().await.unwrap();

      // Live end-to-end `sqlx::AnyConnection` backed by SQLite.
      ::sqlx::any::install_default_drivers();
      let mut any_conn = AnyConnection::connect("sqlite::memory:").await.unwrap();
      let d = dec!(123.45 as Decimal<U10, U2>);
      assert_eq!(
        ::sqlx::query_scalar::<Any, Decimal<U10, U2>>("SELECT ?")
          .bind(d)
          .fetch_one(&mut any_conn)
          .await
          .unwrap(),
        d
      );
      assert_eq!(
        ::sqlx::query_scalar::<Any, Address>("SELECT ?")
          .bind(addr)
          .fetch_one(&mut any_conn)
          .await
          .unwrap(),
        addr
      );
      assert_eq!(
        ::sqlx::query_scalar::<Any, u256>("SELECT ?")
          .bind(u256::MAX)
          .fetch_one(&mut any_conn)
          .await
          .unwrap(),
        u256::MAX
      );
      assert_eq!(
        ::sqlx::query_scalar::<Any, i1>("SELECT ?")
          .bind(i1::MIN)
          .fetch_one(&mut any_conn)
          .await
          .unwrap(),
        i1::MIN
      );
      any_conn.close().await.unwrap();
    });
  }
}
