//! Integration tests for the `async-graphql` (`7`) collision-free scalar integrations.
#![cfg(feature = "async-graphql")]

use std::{
  future::Future,
  pin::pin,
  sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
  },
  task::{Context, Poll, Wake, Waker},
  thread::{self, Thread},
};

use ::async_graphql::{
  EmptyMutation, EmptySubscription, InputType, Number, Object, OutputType, Pos, Request,
  ScalarType, Schema, Value, Variables,
  registry::{MetaType, Registry},
  value,
};
use karat::{
  B32, B64, B256, B2048, Decimal, FixedBits, FixedBytes, FixedHash, H160, H256, H512, HalfEven,
  Int, NonZeroI1, NonZeroI33, NonZeroI256, NonZeroInt, NonZeroU1, NonZeroU31, NonZeroU256,
  NonZeroUint, Rounded, Saturating, Scaled, Uint, Up, Wrapping, b, b0, b32, b256, dec, h, i0, i1,
  i7, i33, i65, i256, n,
  typenum::{U0, U2, U4, U8, U10, U12, U20, U32, U64, U256, U308},
  u0, u7, u31, u256, u1024,
};

struct ThreadWaker(Thread);

impl Wake for ThreadWaker {
  fn wake(self: Arc<Self>) {
    self.0.unpark();
  }
}

fn block_on<F: Future>(future: F) -> F::Output {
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

fn binary(bytes: &[u8]) -> Value {
  Value::Binary(::bytes::Bytes::copy_from_slice(bytes))
}

fn float_val(v: f64) -> Value {
  Value::Number(Number::from_f64(v).unwrap())
}

fn assert_scalar_name<T: InputType + OutputType>(expected: &str) {
  assert_eq!(<T as InputType>::type_name(), expected);
  assert_eq!(<T as OutputType>::type_name(), expected);
  assert_eq!(
    <T as InputType>::qualified_type_name(),
    format!("{expected}!")
  );
  assert_eq!(
    <T as OutputType>::qualified_type_name(),
    format!("{expected}!")
  );
  assert!(<T as InputType>::parse(None).is_err());
}

#[test]
fn scalar_names_and_input_type_contract() {
  assert_scalar_name::<FixedHash<U0>>("H0");
  assert_scalar_name::<FixedHash<U12>>("H12");
  assert_scalar_name::<H160>("H160");
  assert_scalar_name::<H256>("H256");
  assert_scalar_name::<H512>("H512");

  assert_scalar_name::<FixedBytes<U0>>("B0");
  assert_scalar_name::<B32>("B32");
  assert_scalar_name::<B64>("B64");
  assert_scalar_name::<B256>("B256");
  assert_scalar_name::<B2048>("B2048");

  assert_scalar_name::<b0>("Bits0");
  assert_scalar_name::<FixedBits<U12>>("Bits12");
  assert_scalar_name::<b32>("Bits32");
  assert_scalar_name::<b256>("Bits256");

  assert_scalar_name::<u0>("U0");
  assert_scalar_name::<u7>("U7");
  assert_scalar_name::<u31>("U31");
  assert_scalar_name::<Uint<U32>>("U32");
  assert_scalar_name::<Uint<U64>>("U64");
  assert_scalar_name::<u256>("U256");

  assert_scalar_name::<i0>("I0");
  assert_scalar_name::<i1>("I1");
  assert_scalar_name::<i7>("I7");
  assert_scalar_name::<Int<U32>>("I32");
  assert_scalar_name::<i33>("I33");
  assert_scalar_name::<Int<U64>>("I64");
  assert_scalar_name::<i256>("I256");

  assert_scalar_name::<NonZeroU1>("NonZeroU1");
  assert_scalar_name::<NonZeroU31>("NonZeroU31");
  assert_scalar_name::<NonZeroUint<U32>>("NonZeroU32");
  assert_scalar_name::<NonZeroU256>("NonZeroU256");

  assert_scalar_name::<NonZeroI1>("NonZeroI1");
  assert_scalar_name::<NonZeroInt<U32>>("NonZeroI32");
  assert_scalar_name::<NonZeroI33>("NonZeroI33");
  assert_scalar_name::<NonZeroI256>("NonZeroI256");

  assert_scalar_name::<Decimal<U10, U8>>("Decimal_10_8");
  assert_scalar_name::<Decimal<U10, U8, u64>>("UnsignedDecimal_10_8");
  assert_scalar_name::<Decimal<U0, U4>>("Decimal_0_4");
  assert_scalar_name::<Decimal<U308, U0, u1024>>("UnsignedDecimal_308_0");

  assert_scalar_name::<Scaled<Decimal<U10, U8>>>("ScaledDecimal_10_8");
  assert_scalar_name::<Scaled<Decimal<U10, U8, u64>>>("UnsignedScaledDecimal_10_8");

  assert_scalar_name::<Rounded<Decimal<U10, U8>, HalfEven>>("Decimal_10_8");
  assert_scalar_name::<Rounded<Scaled<Decimal<U10, U8, u64>>, Up>>("UnsignedScaledDecimal_10_8");
  assert_scalar_name::<Wrapping<u256>>("U256");
  assert_scalar_name::<Saturating<Int<U32>>>("I32");

  // `as_raw_value` returns `Some(&self)`.
  let addr: H160 = h!("0xd8da6bf26964af9d7eed9e03e53415d37aa96045");
  assert_eq!(<H160 as InputType>::as_raw_value(&addr), Some(&addr));
  let val = u31::new(77);
  assert_eq!(<u31 as InputType>::as_raw_value(&val), Some(&val));
  let price: Decimal<U10, U8> = dec!(12.34);
  assert_eq!(
    <Decimal<U10, U8> as InputType>::as_raw_value(&price),
    Some(&price)
  );
}

#[test]
fn hex_and_binary_scalars_roundtrip_and_errors() {
  // Zero-bit width accepts `"0x"`, `"0X"`, `""`, and empty `Value::Binary`, and emits `"0x"`.
  for input in [
    Value::String("0x".into()),
    Value::String("0X".into()),
    Value::String(String::new()),
    binary(&[]),
  ] {
    assert!(<FixedHash<U0> as ScalarType>::is_valid(&input));
    assert_eq!(
      <FixedHash<U0> as ScalarType>::parse(input.clone()).unwrap(),
      FixedHash::<U0>::ZERO
    );
    assert_eq!(
      <FixedBytes<U0> as ScalarType>::parse(input.clone()).unwrap(),
      FixedBytes::<U0>::ZERO
    );
    assert_eq!(<b0 as ScalarType>::parse(input).unwrap(), b0::ZERO);
  }
  assert_eq!(
    <FixedHash<U0> as ScalarType>::to_value(&FixedHash::<U0>::ZERO),
    Value::String("0x".into())
  );
  assert_eq!(
    <FixedBytes<U0> as ScalarType>::to_value(&FixedBytes::<U0>::ZERO),
    Value::String("0x".into())
  );
  assert_eq!(
    <b0 as ScalarType>::to_value(&b0::ZERO),
    Value::String("0x".into())
  );
  assert!(<FixedHash<U0> as ScalarType>::parse(binary(&[0])).is_err());
  assert!(<FixedBytes<U0> as ScalarType>::parse(Value::String("0x00".into())).is_err());
  assert!(<b0 as ScalarType>::parse(binary(&[0])).is_err());

  // `FixedHash` (`H160`) accepts `0x`, `0X`, bare hex, and `Value::Binary`.
  let addr: H160 = h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
  let canonical = "0xd8da6bf26964af9d7eed9e03e53415d37aa96045";
  let bare = "d8dA6BF26964aF9D7eEd9e03E53415D37aA96045";
  let upper = "0Xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045";
  for input in [
    Value::String(canonical.into()),
    Value::String(bare.into()),
    Value::String(upper.into()),
    binary(&addr.to_be_bytes()),
  ] {
    let parsed = <H160 as ScalarType>::parse(input).unwrap();
    assert_eq!(parsed, addr);
    assert_eq!(
      <H160 as ScalarType>::to_value(&parsed),
      Value::String(canonical.into())
    );
  }

  // `FixedBytes` (`B32`) accepts hex and binary.
  let sel: B32 = b!("0xa905_9cbb");
  for input in [
    Value::String("0xa9059cbb".into()),
    Value::String("A9059CBB".into()),
    binary(&[0xa9, 0x05, 0x9c, 0xbb]),
  ] {
    let parsed = <B32 as ScalarType>::parse(input).unwrap();
    assert_eq!(parsed, sel);
    assert_eq!(
      <B32 as ScalarType>::to_value(&parsed),
      Value::String("0xa9059cbb".into())
    );
  }

  // Partial-width `FixedHash<U12>` and `FixedBits<U12>` validate unused high bits.
  let fh12 = FixedHash::<U12>::checked_from_be_bytes([0x0a, 0xbc]).unwrap();
  let fb12 = FixedBits::<U12>::from_uint(Uint::<U12>::new(0x0abc));
  for input in [
    Value::String("0x0abc".into()),
    Value::String("0ABC".into()),
    binary(&[0x0a, 0xbc]),
  ] {
    assert_eq!(
      <FixedHash<U12> as ScalarType>::parse(input.clone()).unwrap(),
      fh12
    );
    assert_eq!(<FixedBits<U12> as ScalarType>::parse(input).unwrap(), fb12);
  }
  assert_eq!(
    <FixedHash<U12> as ScalarType>::to_value(&fh12),
    Value::String("0x0abc".into())
  );
  assert_eq!(
    <FixedBits<U12> as ScalarType>::to_value(&fb12),
    Value::String("0x0abc".into())
  );

  // Error cases: overflow above 12 bits, wrong length, invalid digit, wrong value kind.
  for bad in [
    Value::String("0x1000".into()),
    binary(&[0x10, 0x00]),
    Value::String("0xabc".into()),
    Value::String("0x0abz".into()),
    binary(&[0x0a]),
    binary(&[0x00, 0x0a, 0xbc]),
    Value::Number(Number::from(0)),
    Value::Boolean(true),
    Value::Null,
  ] {
    assert!(
      <FixedHash<U12> as ScalarType>::parse(bad.clone()).is_err(),
      "expected H12 error for {bad:?}"
    );
    assert!(
      <FixedBits<U12> as ScalarType>::parse(bad).is_err(),
      "expected Bits12 error"
    );
  }
  assert!(!<H160 as ScalarType>::is_valid(&Value::Number(
    Number::from(1)
  )));
  assert!(!<B32 as ScalarType>::is_valid(&Value::Boolean(false)));
  assert!(!<b256 as ScalarType>::is_valid(&Value::Null));
}

#[test]
fn integer_and_nonzero_scalars_threshold_and_errors() {
  // Unsigned `<= 31` bits emit `Value::Number`; `>= 32` bits emit decimal `Value::String`.
  assert_eq!(
    <u0 as ScalarType>::to_value(&u0::ZERO),
    Value::Number(Number::from(0))
  );
  assert_eq!(
    <u7 as ScalarType>::to_value(&u7::MAX),
    Value::Number(Number::from(127))
  );
  assert_eq!(
    <u31 as ScalarType>::to_value(&u31::MAX),
    Value::Number(Number::from(i32::MAX))
  );
  assert_eq!(
    <NonZeroU1 as ScalarType>::to_value(&NonZeroU1::MAX),
    Value::Number(Number::from(1))
  );
  assert_eq!(
    <NonZeroU31 as ScalarType>::to_value(&NonZeroU31::MAX),
    Value::Number(Number::from(i32::MAX))
  );

  assert_eq!(
    <Uint<U32> as ScalarType>::to_value(&Uint::<U32>::new(42)),
    Value::String("42".into())
  );
  assert_eq!(
    <Uint<U32> as ScalarType>::to_value(&Uint::<U32>::MAX),
    Value::String("4294967295".into())
  );
  assert_eq!(
    <NonZeroUint<U32> as ScalarType>::to_value(&NonZeroUint::<U32>::MAX),
    Value::String("4294967295".into())
  );
  assert_eq!(
    <u256 as ScalarType>::to_value(&u256::MAX),
    Value::String(u256::MAX.to_string())
  );
  assert_eq!(
    <NonZeroU256 as ScalarType>::to_value(&NonZeroU256::MAX),
    Value::String(u256::MAX.to_string())
  );

  // Unsigned parsing: decimal, `0x`/`0X`/`+0x`/`+0X` hex, and exact integer `Value::Number`.
  assert_eq!(
    <u0 as ScalarType>::parse(Value::String("0".into())).unwrap(),
    u0::ZERO
  );
  assert_eq!(
    <u0 as ScalarType>::parse(Value::String("0x0".into())).unwrap(),
    u0::ZERO
  );
  assert_eq!(
    <u0 as ScalarType>::parse(Value::Number(Number::from(0))).unwrap(),
    u0::ZERO
  );
  assert_eq!(
    <u256 as ScalarType>::parse(Value::String("0xff".into())).unwrap(),
    u256::from(255u64)
  );
  assert_eq!(
    <u256 as ScalarType>::parse(Value::String("0XFF".into())).unwrap(),
    u256::from(255u64)
  );
  assert_eq!(
    <u256 as ScalarType>::parse(Value::String("+0x10".into())).unwrap(),
    u256::from(16u64)
  );
  assert_eq!(
    <u256 as ScalarType>::parse(Value::String("+0X10".into())).unwrap(),
    u256::from(16u64)
  );
  assert_eq!(
    <u256 as ScalarType>::parse(Value::Number(Number::from(u64::MAX))).unwrap(),
    u256::from(u64::MAX)
  );
  assert_eq!(
    <NonZeroU256 as ScalarType>::parse(Value::String("0x1".into())).unwrap(),
    NonZeroU256::new(u256::ONE).unwrap()
  );

  // Unsigned rejections: float `Value::Number`, negative, malformed hex, overflow, zero on NonZero.
  for bad in [
    float_val(1.0),
    float_val(1.5),
    Value::Number(Number::from(-1)),
    Value::String("-1".into()),
    Value::String("-0".into()),
    Value::String("-0x1".into()),
    Value::String("0x".into()),
    Value::String("0X".into()),
    Value::String("+0x".into()),
    Value::String("0x+1".into()),
    Value::String("0x-1".into()),
    Value::String("0xzz".into()),
    Value::String("128".into()),
    Value::String("0x80".into()),
    Value::Number(Number::from(128)),
    Value::Boolean(true),
    Value::Null,
  ] {
    assert!(
      <u7 as ScalarType>::parse(bad.clone()).is_err(),
      "expected u7 error for {bad:?}"
    );
  }
  assert!(<NonZeroU31 as ScalarType>::parse(Value::Number(Number::from(0))).is_err());
  assert!(<NonZeroU31 as ScalarType>::parse(Value::String("0".into())).is_err());
  assert!(<NonZeroU31 as ScalarType>::parse(Value::String("0x0".into())).is_err());
  assert!(<u0 as ScalarType>::parse(Value::String("0x1".into())).is_err());
  assert!(<u0 as ScalarType>::parse(Value::Number(Number::from(1))).is_err());

  // Signed `<= 32` bits emit `Value::Number`; `>= 33` bits emit decimal `Value::String`.
  assert_eq!(
    <i0 as ScalarType>::to_value(&i0::ZERO),
    Value::Number(Number::from(0))
  );
  assert_eq!(
    <i1 as ScalarType>::to_value(&i1::MIN),
    Value::Number(Number::from(-1))
  );
  assert_eq!(
    <i7 as ScalarType>::to_value(&i7::MIN),
    Value::Number(Number::from(-64))
  );
  assert_eq!(
    <Int<U32> as ScalarType>::to_value(&Int::<U32>::MIN),
    Value::Number(Number::from(i32::MIN))
  );
  assert_eq!(
    <Int<U32> as ScalarType>::to_value(&Int::<U32>::MAX),
    Value::Number(Number::from(i32::MAX))
  );
  assert_eq!(
    <NonZeroI1 as ScalarType>::to_value(&NonZeroI1::MIN),
    Value::Number(Number::from(-1))
  );
  assert_eq!(
    <NonZeroInt<U32> as ScalarType>::to_value(&NonZeroInt::<U32>::MIN),
    Value::Number(Number::from(i32::MIN))
  );

  assert_eq!(
    <i33 as ScalarType>::to_value(&i33::from(-1i8)),
    Value::String("-1".into())
  );
  assert_eq!(
    <NonZeroI33 as ScalarType>::to_value(&NonZeroI33::new(i33::from(-1i8)).unwrap()),
    Value::String("-1".into())
  );
  assert_eq!(
    <i256 as ScalarType>::to_value(&i256::MIN),
    Value::String(i256::MIN.to_string())
  );
  assert_eq!(
    <NonZeroI256 as ScalarType>::to_value(&NonZeroI256::MIN),
    Value::String(i256::MIN.to_string())
  );

  // Signed parsing: decimal, signed hex (`-0x`/`-0X`/`+0x`/`0x`), `i64` & `u64` `Value::Number`.
  assert_eq!(
    <i1 as ScalarType>::parse(Value::String("-0x1".into())).unwrap(),
    i1::MIN
  );
  assert_eq!(
    <i7 as ScalarType>::parse(Value::String("-0x40".into())).unwrap(),
    i7::MIN
  );
  assert_eq!(
    <i7 as ScalarType>::parse(Value::String("+0X3f".into())).unwrap(),
    i7::MAX
  );
  assert_eq!(
    <i0 as ScalarType>::parse(Value::String("-0x0".into())).unwrap(),
    i0::ZERO
  );
  assert_eq!(
    <Int<U64> as ScalarType>::parse(Value::Number(Number::from(i64::MIN))).unwrap(),
    Int::<U64>::MIN
  );
  assert_eq!(
    <i65 as ScalarType>::parse(Value::Number(Number::from(u64::MAX))).unwrap(),
    "18446744073709551615".parse::<i65>().unwrap()
  );
  assert_eq!(
    <NonZeroI256 as ScalarType>::parse(Value::String("-0x2a".into())).unwrap(),
    NonZeroI256::new(n!(-42)).unwrap()
  );

  // Signed rejections.
  for bad in [
    float_val(1.0),
    float_val(-2.5),
    Value::String("0x".into()),
    Value::String("-0x".into()),
    Value::String("-0X".into()),
    Value::String("-0x+1".into()),
    Value::String("-0x-1".into()),
    Value::String("+0x-1".into()),
    Value::String("-0x41".into()),
    Value::String("0x40".into()),
    Value::Number(Number::from(-65)),
    Value::Number(Number::from(64)),
    Value::Boolean(false),
    Value::Null,
  ] {
    assert!(
      <i7 as ScalarType>::parse(bad.clone()).is_err(),
      "expected i7 error for {bad:?}"
    );
  }
  assert!(<NonZeroInt<U32> as ScalarType>::parse(Value::Number(Number::from(0))).is_err());
  assert!(<NonZeroInt<U32> as ScalarType>::parse(Value::String("0".into())).is_err());
  assert!(<NonZeroInt<U32> as ScalarType>::parse(Value::String("-0x0".into())).is_err());
  assert!(<Int<U64> as ScalarType>::parse(Value::Number(Number::from(u64::MAX))).is_err());

  // `is_valid` accepts strings and integer numbers, and rejects floats/booleans/null/binary.
  assert!(<u256 as ScalarType>::is_valid(&Value::String("1".into())));
  assert!(<u256 as ScalarType>::is_valid(&Value::Number(
    Number::from(1)
  )));
  assert!(<i256 as ScalarType>::is_valid(&Value::Number(
    Number::from(-1)
  )));
  assert!(!<u256 as ScalarType>::is_valid(&float_val(1.0)));
  assert!(!<i256 as ScalarType>::is_valid(&float_val(1.0)));
  assert!(!<u256 as ScalarType>::is_valid(&binary(&[1])));
  assert!(!<i256 as ScalarType>::is_valid(&Value::Boolean(true)));
}

#[test]
fn a_signed_hexadecimal_text_is_read_without_its_prefix() {
  for (text, expected) in [
    ("-0x2a", n!(-42 as i256)),
    ("+0x2a", n!(42)),
    ("-0X2A", n!(-42)),
  ] {
    let value = Value::String(text.into());
    assert!(<i256 as ScalarType>::is_valid(&value), "{text}");
    assert_eq!(
      <i256 as ScalarType>::parse(value).unwrap(),
      expected,
      "{text}"
    );
  }

  for text in ["-0x-2a", "-0x", "+0x+1", "-0x80"] {
    let value = Value::String(text.into());
    assert!(!<i7 as ScalarType>::is_valid(&value), "{text}");
    assert!(<i7 as ScalarType>::parse(value).is_err(), "{text}");
  }
}

#[test]
fn decimal_scaled_and_wrappers_roundtrip_and_errors() {
  type SignedPrice = Decimal<U10, U8>;
  type UnsignedPrice = Decimal<U10, U8, u64>;
  type WideSigned = Decimal<U20, U2, i128>;
  type MaxUnsigned = Decimal<U308, U0, u1024>;

  let p: SignedPrice = dec!(-12345.6789);
  assert_eq!(
    <SignedPrice as ScalarType>::parse(Value::String("-12345.678900".into())).unwrap(),
    p
  );
  assert_eq!(
    <SignedPrice as ScalarType>::to_value(&p),
    Value::String("-12345.6789".into())
  );
  assert_eq!(
    <SignedPrice as ScalarType>::parse(Value::Number(Number::from(-42))).unwrap(),
    dec!(-42 as SignedPrice)
  );
  assert_eq!(
    <SignedPrice as ScalarType>::parse(Value::Number(Number::from(0))).unwrap(),
    SignedPrice::ZERO
  );
  assert_eq!(
    <WideSigned as ScalarType>::parse(Value::Number(Number::from(u64::MAX))).unwrap(),
    "18446744073709551615".parse::<WideSigned>().unwrap()
  );
  assert_eq!(
    <WideSigned as ScalarType>::parse(Value::Number(Number::from(i64::MIN))).unwrap(),
    "-9223372036854775808".parse::<WideSigned>().unwrap()
  );
  assert_eq!(
    <MaxUnsigned as ScalarType>::parse(Value::String(MaxUnsigned::MAX.to_string())).unwrap(),
    MaxUnsigned::MAX
  );

  // Decimal rejections: floats (even exact-looking `1.0`), inexact fraction, negative unsigned,
  // out of range, non-finite, wrong value kind.
  for bad in [
    float_val(1.0),
    float_val(1.25),
    Value::String("1.000000001".into()),
    Value::String("10000000000".into()),
    Value::String("NaN".into()),
    Value::String("inf".into()),
    Value::String(String::new()),
    Value::Number(Number::from(10_000_000_000_u64)),
    binary(b"12"),
    Value::Boolean(true),
    Value::Null,
  ] {
    assert!(
      <SignedPrice as ScalarType>::parse(bad.clone()).is_err(),
      "expected SignedPrice error for {bad:?}"
    );
  }
  assert!(<UnsignedPrice as ScalarType>::parse(Value::Number(Number::from(-1))).is_err());
  assert!(<UnsignedPrice as ScalarType>::parse(Value::String("-0.01".into())).is_err());
  assert!(!<SignedPrice as ScalarType>::is_valid(&float_val(1.0)));

  // `Scaled`: preserves written trailing zeros; integer `Value::Number` uses scale 0.
  type SignedScaled = Scaled<SignedPrice>;
  type UnsignedScaled = Scaled<UnsignedPrice>;

  let sp = <SignedScaled as ScalarType>::parse(Value::String("12.3400".into())).unwrap();
  assert_eq!(sp.scale(), 4);
  assert_eq!(
    <SignedScaled as ScalarType>::to_value(&sp),
    Value::String("12.3400".into())
  );
  let sp_int = <SignedScaled as ScalarType>::parse(Value::Number(Number::from(-7))).unwrap();
  assert_eq!(sp_int.scale(), 0);
  assert_eq!(
    <SignedScaled as ScalarType>::to_value(&sp_int),
    Value::String("-7".into())
  );
  let usp_int = <UnsignedScaled as ScalarType>::parse(Value::Number(Number::from(42u64))).unwrap();
  assert_eq!(usp_int.scale(), 0);
  assert_eq!(
    <UnsignedScaled as ScalarType>::to_value(&usp_int),
    Value::String("42".into())
  );
  assert!(<SignedScaled as ScalarType>::parse(float_val(1.0)).is_err());
  assert!(<UnsignedScaled as ScalarType>::parse(Value::Number(Number::from(-1))).is_err());
  assert!(<SignedScaled as ScalarType>::parse(Value::String("0e-70000".into())).is_err());

  // Transparent wrappers: `Rounded`, `Wrapping`, `Saturating`.
  type RoundedPrice = Rounded<SignedPrice, HalfEven>;
  let rp = <RoundedPrice as ScalarType>::parse(Value::String("12.34".into())).unwrap();
  assert_eq!(*rp.as_inner(), dec!(12.34 as SignedPrice));
  assert_eq!(
    <RoundedPrice as ScalarType>::to_value(&rp),
    Value::String("12.34".into())
  );
  assert!(<RoundedPrice as ScalarType>::parse(float_val(1.25)).is_err());
  assert!(!<RoundedPrice as ScalarType>::is_valid(&float_val(1.25)));

  let wp = <Wrapping<u256> as ScalarType>::parse(Value::String("0x2a".into())).unwrap();
  assert_eq!(wp, Wrapping(u256::from(42u64)));
  assert_eq!(
    <Wrapping<u256> as ScalarType>::to_value(&wp),
    Value::String("42".into())
  );

  let sat = <Saturating<Int<U32>> as ScalarType>::parse(Value::Number(Number::from(-99))).unwrap();
  assert_eq!(sat, Saturating(Int::<U32>::new(-99)));
  assert_eq!(
    <Saturating<Int<U32>> as ScalarType>::to_value(&sat),
    Value::Number(Number::from(-99))
  );
}

#[test]
fn dynamic_decimal_graphql_names_strings_and_rejections() {
  use karat::{
    DynamicDecimal,
    typenum::{U18, U76},
  };

  type SignedDyn = DynamicDecimal<U18, i64>;
  type UnsignedDyn = DynamicDecimal<U18, u64>;
  type WideDyn = DynamicDecimal<U76, i256>;

  assert_scalar_name::<SignedDyn>("DynamicDecimal_18");
  assert_scalar_name::<UnsignedDyn>("UnsignedDynamicDecimal_18");
  assert_scalar_name::<WideDyn>("DynamicDecimal_76");

  // String round-trips preserve scale and trailing zeros.
  let v = <SignedDyn as ScalarType>::parse(Value::String("1.50".into())).unwrap();
  assert_eq!(v.into_parts(), (150, 2));
  assert_eq!(
    <SignedDyn as ScalarType>::to_value(&v),
    Value::String("1.50".into())
  );

  let exp = <SignedDyn as ScalarType>::parse(Value::String("1e3".into())).unwrap();
  assert_eq!(exp.into_parts(), (1, -3));
  assert_eq!(
    <SignedDyn as ScalarType>::to_value(&exp),
    Value::String("1e3".into())
  );

  // Numbers (both integer and float) are rejected; only strings are accepted.
  assert!(<SignedDyn as ScalarType>::parse(Value::Number(Number::from(1))).is_err());
  assert!(<SignedDyn as ScalarType>::parse(float_val(1.5)).is_err());
  assert!(!<SignedDyn as ScalarType>::is_valid(&Value::Number(
    Number::from(1)
  )));
  assert!(<UnsignedDyn as ScalarType>::parse(Value::String("-1.0".into())).is_err());

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use karat::{GrowableDecimal, typenum::U4096};
    type BoxDyn = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
    assert_scalar_name::<BoxDyn>("DynamicDecimal_76");
    assert_scalar_name::<GrowableDecimal<U4096>>("DynamicDecimal_4096");

    let g = <GrowableDecimal<U4096> as ScalarType>::parse(Value::String("42.500".into())).unwrap();
    assert_eq!(g.scale(), 3);
    assert_eq!(
      <GrowableDecimal<U4096> as ScalarType>::to_value(&g),
      Value::String("42.500".into())
    );
    assert!(
      <GrowableDecimal<U4096> as ScalarType>::parse(Value::Number(Number::from(42))).is_err()
    );
  }
}

#[test]
fn dynamic_decimal_is_valid_agrees_with_parse() {
  use karat::{
    DynamicDecimal,
    typenum::{U18, U76},
  };

  fn check<T: ScalarType>() {
    assert!(<T as ScalarType>::is_valid(&Value::String("1.50".into())));
    assert!(!<T as ScalarType>::is_valid(&Value::String("".into())));

    let mut texts = [
      "",
      "0",
      "-0",
      "1.50",
      "-1.50",
      "+7",
      "1e3",
      "1.",
      ".5",
      "1_0",
      " 1",
      "NaN",
      "-Infinity",
      "1e2147483648",
      "1e-2147483648",
    ]
    .map(String::from)
    .to_vec();
    texts.extend([18, 19, 76, 77, 4096, 4097].map(|digits| "9".repeat(digits)));
    texts.push(format!("0.{}1", "0".repeat(5_000)));

    for text in texts {
      let value = Value::String(text);
      assert_eq!(
        <T as ScalarType>::is_valid(&value),
        <T as ScalarType>::parse(value.clone()).is_ok(),
        "{value:?}"
      );
    }
  }

  check::<DynamicDecimal<U18, i64>>();
  check::<DynamicDecimal<U18, u64>>();
  check::<DynamicDecimal<U76, i256>>();

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use karat::{GrowableDecimal, typenum::U4096};
    check::<DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>>();
    check::<GrowableDecimal<U4096>>();
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
struct DynamicPairQuery;

#[cfg(any(feature = "std", feature = "alloc"))]
#[Object]
impl DynamicPairQuery {
  async fn fixed(
    &self,
    v: karat::DynamicDecimal<karat::typenum::U18, i64>,
  ) -> karat::DynamicDecimal<karat::typenum::U18, i64> {
    v
  }

  async fn growable(
    &self,
    v: karat::GrowableDecimal<karat::typenum::U18>,
  ) -> karat::GrowableDecimal<karat::typenum::U18> {
    v
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn dynamic_and_growable_share_one_scalar_in_schema() {
  let sdl = Schema::new(DynamicPairQuery, EmptyMutation, EmptySubscription).sdl();
  assert_eq!(
    sdl.matches("scalar DynamicDecimal_18\n").count(),
    1,
    "expected one DynamicDecimal_18 scalar in SDL:\n{sdl}"
  );
  assert_eq!(
    sdl
      .lines()
      .filter(|line| line.starts_with("scalar "))
      .count(),
    1,
    "expected exactly one scalar declaration in SDL:\n{sdl}"
  );
}

/// A schema keeps the description of the type that it registers first under a name, so a wrapper
/// gives the one that its inner scalar gives, as an input and as an output.
#[test]
fn a_wrapper_has_the_description_of_its_scalar() {
  fn descriptions<T: InputType + OutputType>() -> [String; 2] {
    let of = |register: fn(&mut Registry) -> String| {
      let mut registry = Registry::default();
      register(&mut registry);
      match registry.types.remove(&*<T as InputType>::type_name()) {
        Some(MetaType::Scalar { description, .. }) => description.expect("a description"),
        _ => panic!("no scalar"),
      }
    };
    [
      of(<T as InputType>::create_type_info),
      of(<T as OutputType>::create_type_info),
    ]
  }

  type Price = Decimal<U10, U8>;

  let price = descriptions::<Price>();
  assert_eq!(price[0], price[1]);
  assert!(price[0].starts_with("Exact fixed-point decimal scalar ("));
  assert_eq!(descriptions::<Rounded<Price, HalfEven>>(), price);
  assert_eq!(
    descriptions::<Rounded<Scaled<Price>, Up>>(),
    descriptions::<Scaled<Price>>()
  );
  assert_eq!(descriptions::<Wrapping<u256>>(), descriptions::<u256>());
  assert_eq!(descriptions::<Saturating<i256>>(), descriptions::<i256>());
  assert_eq!(
    descriptions::<Wrapping<Saturating<u7>>>(),
    descriptions::<u7>()
  );
}

/// The message that a client gets for a `value` that is not one of the scalar `T`.
fn rejection<T: ScalarType + InputType>(value: Value) -> String {
  match <T as ScalarType>::parse(value) {
    Ok(_) => panic!("a value of {}", <T as InputType>::type_name()),
    Err(error) => error.into_server_error(Pos::default()).message,
  }
}

/// An error names the scalar that the client wrote to, also where the value is read as another
/// type first, and says what is wrong with the value.
#[test]
fn errors_name_their_own_scalar() {
  type UnsignedPrice = Decimal<U10, U8, u64>;

  let too_large = "128".parse::<u7>().unwrap_err();
  let no_digit = "x".parse::<i256>().unwrap_err();
  let negative = "-1".parse::<UnsignedPrice>().unwrap_err();
  let number = |value: i64| Value::Number(Number::from(value));
  for (message, expected) in [
    (
      rejection::<u7>(Value::String("128".into())),
      format!("Failed to parse \"U7\": {too_large}"),
    ),
    (
      rejection::<u7>(number(128)),
      "Failed to parse \"U7\": number out of range".into(),
    ),
    (
      rejection::<Wrapping<u7>>(number(-1)),
      "Failed to parse \"U7\": number out of range".into(),
    ),
    (
      rejection::<NonZeroI256>(Value::String("0x".into())),
      format!("Failed to parse \"NonZeroI256\": {no_digit}"),
    ),
    (
      rejection::<NonZeroU31>(number(0)),
      "Failed to parse \"NonZeroU31\": zero is not a value of a non-zero integer".into(),
    ),
    (
      rejection::<NonZeroI256>(Value::String("-0x0".into())),
      "Failed to parse \"NonZeroI256\": zero is not a value of a non-zero integer".into(),
    ),
    (
      rejection::<NonZeroU256>(Value::Boolean(true)),
      "Expected input type \"NonZeroU256\", found true.".into(),
    ),
    (
      rejection::<UnsignedPrice>(number(-1)),
      format!("Failed to parse \"UnsignedDecimal_10_8\": {negative}"),
    ),
  ] {
    assert_eq!(message, expected);
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_storages_send_sync_and_rc_negative() {
  use std::rc::Rc;

  use karat::typenum::{U18, U60, U160, U320};

  // Autoref probe confirming `!Send + !Sync` `Rc` storages do not implement `InputType`.
  struct InputTypeProbe<T>(core::marker::PhantomData<T>);
  trait HasInputType {
    fn has_input_type(&self) -> bool;
  }
  impl<T: InputType> HasInputType for InputTypeProbe<T> {
    fn has_input_type(&self) -> bool {
      true
    }
  }
  trait NoInputType {
    fn has_input_type(&self) -> bool;
  }
  impl<T> NoInputType for &InputTypeProbe<T> {
    fn has_input_type(&self) -> bool {
      false
    }
  }
  macro_rules! has_input_type {
    ($ty:ty) => {{
      let probe = &InputTypeProbe::<$ty>(core::marker::PhantomData);
      probe.has_input_type()
    }};
  }

  assert!(has_input_type!(Uint<U256, Box<[u64; 4]>>));
  assert!(has_input_type!(Uint<U256, Arc<[u64; 4]>>));
  assert!(!has_input_type!(Uint<U256, Rc<[u64; 4]>>));
  assert!(!has_input_type!(FixedHash<U160, Rc<[u8; 20]>>));

  type BoxU256 = Uint<U256, Box<[u64; 4]>>;
  type ArcI256 = Int<U256, Arc<[u64; 4]>>;
  type BoxNzU256 = NonZeroUint<U256, Box<[u64; 4]>>;
  type ArcNzI256 = NonZeroInt<U256, Arc<[u64; 4]>>;
  type BoxBits256 = FixedBits<U256, Box<[u64; 4]>>;
  type ArcBytes256 = FixedBytes<U256, Arc<[u64; 4]>>;
  type BoxHash160 = FixedHash<U160, Box<[u8; 20]>>;
  type BoxDec = Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>;
  type ArcScaled = Scaled<Decimal<U60, U18, Uint<U320, Arc<[u64; 5]>>>>;

  assert_scalar_name::<BoxU256>("U256");
  assert_scalar_name::<ArcI256>("I256");
  assert_scalar_name::<BoxNzU256>("NonZeroU256");
  assert_scalar_name::<ArcNzI256>("NonZeroI256");
  assert_scalar_name::<BoxBits256>("Bits256");
  assert_scalar_name::<ArcBytes256>("B256");
  assert_scalar_name::<BoxHash160>("H160");
  assert_scalar_name::<BoxDec>("UnsignedDecimal_60_18");
  assert_scalar_name::<ArcScaled>("UnsignedScaledDecimal_60_18");

  let bu = <BoxU256 as ScalarType>::parse(Value::String("0xdeadbeef".into())).unwrap();
  assert_eq!(
    <BoxU256 as ScalarType>::to_value(&bu),
    Value::String("3735928559".into())
  );

  let ai = <ArcI256 as ScalarType>::parse(Value::String("-123456789012345678901234567890".into()))
    .unwrap();
  assert_eq!(
    <ArcI256 as ScalarType>::to_value(&ai),
    Value::String("-123456789012345678901234567890".into())
  );

  let bnzu = <BoxNzU256 as ScalarType>::parse(Value::Number(Number::from(7u64))).unwrap();
  assert_eq!(
    <BoxNzU256 as ScalarType>::to_value(&bnzu),
    Value::String("7".into())
  );
  assert!(<BoxNzU256 as ScalarType>::parse(Value::Number(Number::from(0))).is_err());

  let anzi = <ArcNzI256 as ScalarType>::parse(Value::Number(Number::from(-9))).unwrap();
  assert_eq!(
    <ArcNzI256 as ScalarType>::to_value(&anzi),
    Value::String("-9".into())
  );

  let raw32 = [0x42u8; 32];
  let expected32 = format!("0x{}", "42".repeat(32));
  let bbits = <BoxBits256 as ScalarType>::parse(binary(&raw32)).unwrap();
  assert_eq!(
    <BoxBits256 as ScalarType>::to_value(&bbits),
    Value::String(expected32.clone())
  );
  let abytes = <ArcBytes256 as ScalarType>::parse(binary(&raw32)).unwrap();
  assert_eq!(
    <ArcBytes256 as ScalarType>::to_value(&abytes),
    Value::String(expected32)
  );

  let raw20 = [0x11u8; 20];
  let bhash = <BoxHash160 as ScalarType>::parse(binary(&raw20)).unwrap();
  assert_eq!(
    <BoxHash160 as ScalarType>::to_value(&bhash),
    Value::String(format!("0x{}", "11".repeat(20)))
  );

  let bdec = <BoxDec as ScalarType>::parse(Value::String("9876543210.00012345".into())).unwrap();
  assert_eq!(
    <BoxDec as ScalarType>::to_value(&bdec),
    Value::String("9876543210.00012345".into())
  );

  let ascaled = <ArcScaled as ScalarType>::parse(Value::String("42.5000".into())).unwrap();
  assert_eq!(ascaled.scale(), 4);
  assert_eq!(
    <ArcScaled as ScalarType>::to_value(&ascaled),
    Value::String("42.5000".into())
  );
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_storages_graphql() {
  use karat::typenum::{U18, U60, U160, U320};
  use triomphe::Arc as TriompheArc;

  type TriU256 = Uint<U256, TriompheArc<[u64; 4]>>;
  type TriI256 = Int<U256, TriompheArc<[u64; 4]>>;
  type TriHash160 = FixedHash<U160, TriompheArc<[u8; 20]>>;
  type TriDec = Decimal<U60, U18, Uint<U320, TriompheArc<[u64; 5]>>>;
  type TriScaled = Scaled<Decimal<U60, U18, Uint<U320, TriompheArc<[u64; 5]>>>>;

  assert_scalar_name::<TriU256>("U256");
  assert_scalar_name::<TriI256>("I256");
  assert_scalar_name::<TriHash160>("H160");
  assert_scalar_name::<TriDec>("UnsignedDecimal_60_18");
  assert_scalar_name::<TriScaled>("UnsignedScaledDecimal_60_18");

  let u = <TriU256 as ScalarType>::parse(Value::String("1000".into())).unwrap();
  assert_eq!(
    <TriU256 as ScalarType>::to_value(&u),
    Value::String("1000".into())
  );

  let i = <TriI256 as ScalarType>::parse(Value::String("-1000".into())).unwrap();
  assert_eq!(
    <TriI256 as ScalarType>::to_value(&i),
    Value::String("-1000".into())
  );

  let h = <TriHash160 as ScalarType>::parse(binary(&[0xab; 20])).unwrap();
  assert_eq!(
    <TriHash160 as ScalarType>::to_value(&h),
    Value::String(format!("0x{}", "ab".repeat(20)))
  );

  let d = <TriDec as ScalarType>::parse(Value::String("123.45".into())).unwrap();
  assert_eq!(
    <TriDec as ScalarType>::to_value(&d),
    Value::String("123.45".into())
  );

  let s = <TriScaled as ScalarType>::parse(Value::String("123.4500".into())).unwrap();
  assert_eq!(
    <TriScaled as ScalarType>::to_value(&s),
    Value::String("123.4500".into())
  );
}

struct AllScalarsQuery;

#[Object]
impl AllScalarsQuery {
  async fn addr(&self, v: H160) -> H160 {
    v
  }

  async fn tx_hash(&self, v: H256) -> H256 {
    v
  }

  async fn selector(&self, v: B32) -> B32 {
    v
  }

  async fn raw_bytes(&self, v: B256) -> B256 {
    v
  }

  async fn small_bits(&self, v: FixedBits<U12>) -> FixedBits<U12> {
    v
  }

  async fn wide_bits(&self, v: b256) -> b256 {
    v
  }

  async fn small_uint(&self, v: u31) -> u31 {
    v
  }

  async fn mid_uint(&self, v: Uint<U32>) -> Uint<U32> {
    v
  }

  async fn wide_uint(&self, v: u256) -> u256 {
    v
  }

  // Distinct storage sharing the same `U256` scalar name must not collide in the registry.
  async fn wide_uint_bytes(&self, v: Uint<U256, [u8; 32]>) -> Uint<U256, [u8; 32]> {
    v
  }

  async fn small_int(&self, v: Int<U32>) -> Int<U32> {
    v
  }

  async fn mid_int(&self, v: i33) -> i33 {
    v
  }

  async fn wide_int(&self, v: i256) -> i256 {
    v
  }

  async fn nz_small_uint(&self, v: NonZeroU31) -> NonZeroU31 {
    v
  }

  async fn nz_wide_uint(&self, v: NonZeroU256) -> NonZeroU256 {
    v
  }

  async fn nz_small_int(&self, v: NonZeroInt<U32>) -> NonZeroInt<U32> {
    v
  }

  async fn nz_wide_int(&self, v: NonZeroI256) -> NonZeroI256 {
    v
  }

  async fn signed_dec(&self, v: Decimal<U10, U8>) -> Decimal<U10, U8> {
    v
  }

  async fn unsigned_dec(&self, v: Decimal<U10, U8, u64>) -> Decimal<U10, U8, u64> {
    v
  }

  async fn other_dec(&self, v: Decimal<U12, U4>) -> Decimal<U12, U4> {
    v
  }

  async fn scaled_dec(&self, v: Scaled<Decimal<U10, U8>>) -> Scaled<Decimal<U10, U8>> {
    v
  }

  async fn unsigned_scaled(
    &self,
    v: Scaled<Decimal<U10, U8, u64>>,
  ) -> Scaled<Decimal<U10, U8, u64>> {
    v
  }

  async fn rounded_dec(
    &self,
    v: Rounded<Decimal<U10, U8>, HalfEven>,
  ) -> Rounded<Decimal<U10, U8>, HalfEven> {
    v
  }

  async fn wrapped_uint(&self, v: Wrapping<u256>) -> Wrapping<u256> {
    v
  }

  async fn sat_int(&self, v: Saturating<Int<U32>>) -> Saturating<Int<U32>> {
    v
  }
}

#[test]
fn sdl_export_is_collision_free_across_all_families_and_storages() {
  let sdl = Schema::new(AllScalarsQuery, EmptyMutation, EmptySubscription).sdl();

  for scalar in [
    "H160",
    "H256",
    "B32",
    "B256",
    "Bits12",
    "Bits256",
    "U31",
    "U32",
    "U256",
    "I32",
    "I33",
    "I256",
    "NonZeroU31",
    "NonZeroU256",
    "NonZeroI32",
    "NonZeroI256",
    "Decimal_10_8",
    "UnsignedDecimal_10_8",
    "Decimal_12_4",
    "ScaledDecimal_10_8",
    "UnsignedScaledDecimal_10_8",
  ] {
    let decl = format!("scalar {scalar}\n");
    assert_eq!(
      sdl.matches(&decl).count(),
      1,
      "expected exactly one `{decl}` in SDL:\n{sdl}"
    );
  }
}

#[test]
#[cfg_attr(
  miri,
  ignore = "pest stack probing casts a stack pointer to usize under -Zmiri-strict-provenance"
)]
fn schema_executes_roundtrip_and_rejects_invalid_inputs() {
  let schema = Schema::new(AllScalarsQuery, EmptyMutation, EmptySubscription);

  let addr_bytes = h!("0xd8da6bf26964af9d7eed9e03e53415d37aa96045" as H160).to_be_bytes();
  let req = Request::new(
    r#"
      query Echo(
        $addr: H160!,
        $sel: B32!,
        $bits: Bits12!,
        $su: U31!,
        $wu: U256!,
        $si: I32!,
        $wi: I256!,
        $nzu: NonZeroU31!,
        $nzi: NonZeroI256!,
        $sd: Decimal_10_8!,
        $ud: UnsignedDecimal_10_8!,
        $sc: ScaledDecimal_10_8!,
        $rd: Decimal_10_8!,
        $wr: U256!,
        $st: I32!
      ) {
        addr(v: $addr)
        selector(v: $sel)
        smallBits(v: $bits)
        smallUint(v: $su)
        wideUint(v: $wu)
        smallInt(v: $si)
        wideInt(v: $wi)
        nzSmallUint(v: $nzu)
        nzWideInt(v: $nzi)
        signedDec(v: $sd)
        unsignedDec(v: $ud)
        scaledDec(v: $sc)
        roundedDec(v: $rd)
        wrappedUint(v: $wr)
        satInt(v: $st)
      }
    "#,
  )
  .variables(Variables::from_value(value!({
    "addr": ::bytes::Bytes::copy_from_slice(&addr_bytes),
    "sel": ::bytes::Bytes::from_static(&[0xa9, 0x05, 0x9c, 0xbb]),
    "bits": "0x0abc",
    "su": 2_147_483_647,
    "wu": "0x10000000000000000",
    "si": -2_147_483_648,
    "wi": "-0xff",
    "nzu": 7,
    "nzi": "-42",
    "sd": "-123.4500",
    "ud": 100,
    "sc": "99.5000",
    "rd": "1.25",
    "wr": "0x2a",
    "st": -5
  })));

  let resp = block_on(schema.execute(req));
  assert!(
    resp.errors.is_empty(),
    "unexpected errors: {:?}",
    resp.errors
  );
  assert_eq!(
    resp.data,
    value!({
      "addr": "0xd8da6bf26964af9d7eed9e03e53415d37aa96045",
      "selector": "0xa9059cbb",
      "smallBits": "0x0abc",
      "smallUint": 2_147_483_647,
      "wideUint": "18446744073709551616",
      "smallInt": -2_147_483_648,
      "wideInt": "-255",
      "nzSmallUint": 7,
      "nzWideInt": "-42",
      "signedDec": "-123.45",
      "unsignedDec": "100",
      "scaledDec": "99.5000",
      "roundedDec": "1.25",
      "wrappedUint": "42",
      "satInt": -5
    })
  );

  // Reject float passed to `Decimal_10_8` and `Rounded`.
  let float_dec = block_on(
    schema.execute(
      Request::new("query ($d: Decimal_10_8!) { signedDec(v: $d) }")
        .variables(Variables::from_value(value!({ "d": 1.25 }))),
    ),
  );
  assert!(!float_dec.errors.is_empty());

  let float_rounded = block_on(
    schema.execute(
      Request::new("query ($d: Decimal_10_8!) { roundedDec(v: $d) }")
        .variables(Variables::from_value(value!({ "d": 1.25 }))),
    ),
  );
  assert!(!float_rounded.errors.is_empty());

  // Reject zero for `NonZeroU31`.
  let zero_nz = block_on(
    schema.execute(
      Request::new("query ($u: NonZeroU31!) { nzSmallUint(v: $u) }")
        .variables(Variables::from_value(value!({ "u": 0 }))),
    ),
  );
  assert!(!zero_nz.errors.is_empty());

  // Reject negative for `UnsignedDecimal_10_8`.
  let neg_unsigned = block_on(
    schema.execute(
      Request::new("query ($d: UnsignedDecimal_10_8!) { unsignedDec(v: $d) }")
        .variables(Variables::from_value(value!({ "d": -1 }))),
    ),
  );
  assert!(!neg_unsigned.errors.is_empty());

  // Reject malformed hex for `H160`.
  let bad_addr = block_on(
    schema.execute(
      Request::new("query ($a: H160!) { addr(v: $a) }")
        .variables(Variables::from_value(value!({ "a": "0x1234" }))),
    ),
  );
  assert!(!bad_addr.errors.is_empty());
}

#[test]
fn is_valid_refuses_bad_values_of_the_right_kind_for_every_scalar() {
  type Dec2 = Decimal<U10, U2>;
  type UDec2 = Decimal<U10, U2, u64>;
  type Scaled2 = Scaled<Dec2>;
  type UScaled2 = Scaled<UDec2>;
  type Rounded2 = Rounded<Dec2, HalfEven>;

  macro_rules! refused {
    ($ty:ty, $good:expr, [$($bad:expr),+ $(,)?]) => {{
      let good: Value = $good;
      assert!(<$ty as ScalarType>::is_valid(&good));
      assert!(<$ty as ScalarType>::parse(good).is_ok());
      for bad in [$($bad),+] {
        assert!(
          !<$ty as ScalarType>::is_valid(&bad),
          "expected is_valid == false for {} on {bad:?}",
          core::any::type_name::<$ty>()
        );
        assert!(
          <$ty as ScalarType>::parse(bad).is_err(),
          "expected parse error for {}",
          core::any::type_name::<$ty>()
        );
      }
    }};
  }

  refused!(
    FixedHash<U12>,
    Value::String("0x0abc".into()),
    [Value::String("0x1000".into()), binary(&[0x10, 0x00])]
  );
  refused!(
    B32,
    Value::String("0xa9059cbb".into()),
    [
      Value::String("0x1234".into()),
      Value::String("0x1234567z".into()),
      binary(&[0xa9, 0x05]),
    ]
  );
  refused!(
    FixedBits<U12>,
    Value::String("0x0abc".into()),
    [Value::String("0x1000".into()), binary(&[0x10, 0x00])]
  );
  refused!(
    u7,
    Value::Number(Number::from(127)),
    [
      Value::String("128".into()),
      Value::String("-1".into()),
      Value::String("0x".into()),
      Value::Number(Number::from(128)),
      Value::Number(Number::from(-1)),
    ]
  );
  refused!(
    i7,
    Value::Number(Number::from(-64)),
    [
      Value::String("64".into()),
      Value::String("-65".into()),
      Value::String("-0x".into()),
      Value::Number(Number::from(64)),
      Value::Number(Number::from(-65)),
    ]
  );
  refused!(
    NonZeroU31,
    Value::Number(Number::from(1)),
    [
      Value::String("0".into()),
      Value::String("0x0".into()),
      Value::Number(Number::from(0)),
    ]
  );
  refused!(
    NonZeroInt<U32>,
    Value::Number(Number::from(-1)),
    [
      Value::String("0".into()),
      Value::String("-0x0".into()),
      Value::Number(Number::from(0)),
    ]
  );
  refused!(
    Dec2,
    Value::String("1.25".into()),
    [
      Value::String("1.001".into()),
      Value::String("NaN".into()),
      Value::Number(Number::from(10_000_000_000_u64)),
    ]
  );
  refused!(
    UDec2,
    Value::String("1.25".into()),
    [
      Value::String("-0.01".into()),
      Value::Number(Number::from(-1)),
    ]
  );
  refused!(
    Scaled2,
    Value::String("1.25".into()),
    [
      Value::String("1.001".into()),
      Value::String("0e-70000".into()),
    ]
  );
  refused!(
    UScaled2,
    Value::String("1.25".into()),
    [
      Value::String("-1.00".into()),
      Value::Number(Number::from(-1)),
    ]
  );
  refused!(
    Rounded2,
    Value::String("1.25".into()),
    [
      Value::String("1.001".into()),
      Value::Number(Number::from(10_000_000_000_u64)),
    ]
  );
  refused!(
    Wrapping<u7>,
    Value::Number(Number::from(42)),
    [
      Value::String("128".into()),
      Value::Number(Number::from(128))
    ]
  );
  refused!(
    Saturating<i7>,
    Value::Number(Number::from(-42)),
    [Value::String("64".into()), Value::Number(Number::from(-65))]
  );
}

struct CountingMutation {
  calls: Arc<AtomicUsize>,
}

#[Object]
impl CountingMutation {
  async fn first(&self, v: Decimal<U10, U2>) -> Decimal<U10, U2> {
    self.calls.fetch_add(1, Ordering::SeqCst);
    v
  }

  async fn second(&self, v: Decimal<U10, U2>) -> Decimal<U10, U2> {
    self.calls.fetch_add(1, Ordering::SeqCst);
    v
  }
}

#[test]
#[cfg_attr(
  miri,
  ignore = "pest stack probing casts a stack pointer to usize under -Zmiri-strict-provenance"
)]
fn invalid_second_mutation_argument_runs_no_resolver() {
  let calls = Arc::new(AtomicUsize::new(0));
  let schema = Schema::new(
    AllScalarsQuery,
    CountingMutation {
      calls: Arc::clone(&calls),
    },
    EmptySubscription,
  );

  // `"1.001"` has the right kind (`String`) for `Decimal_10_2`, but too many fraction digits;
  // validation must reject the whole request before `first` runs.
  let bad = block_on(schema.execute(Request::new(
    r#"mutation { first(v: "1.00") second(v: "1.001") }"#,
  )));
  assert!(!bad.errors.is_empty());
  assert_eq!(calls.load(Ordering::SeqCst), 0);

  // Control: when both arguments are valid, both mutations execute in order.
  let good = block_on(schema.execute(Request::new(
    r#"mutation { first(v: "1.00") second(v: "2.50") }"#,
  )));
  assert!(
    good.errors.is_empty(),
    "unexpected errors: {:?}",
    good.errors
  );
  assert_eq!(
    good.data,
    value!({
      "first": "1",
      "second": "2.5"
    })
  );
  assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[test]
fn detached_integer_sign_preserves_range_and_syntax_errors() {
  let min = format!("-0X8{}", "0".repeat(63));
  let past = format!("-0x8{}1", "0".repeat(62));
  let invalid = "x".parse::<i256>().unwrap_err();
  let low = "-129".parse::<i8>().unwrap_err();
  assert_eq!(
    <i256 as ScalarType>::parse(Value::String(min.clone())).unwrap(),
    i256::MIN
  );
  assert_eq!(
    <u256 as ScalarType>::parse(Value::String("+0Xff".into())).unwrap(),
    u256::from(255u8)
  );
  for (s, expected) in [
    (format!("{min}!"), &invalid),
    (format!("{past}!"), &low),
    (format!("-0x{}-1", "0".repeat(64)), &invalid),
    (format!("-0x{}!", "f".repeat(65_537)), &low),
  ] {
    assert_eq!(
      rejection::<i256>(Value::String(s)),
      format!("Failed to parse \"I256\": {expected}")
    );
  }
  for s in ["-0x80!", "-0x81!", "-0x+1", "+0X-1"] {
    let err = if s == "-0x81!" { &low } else { &invalid };
    let value = Value::String(s.into());
    assert_eq!(
      rejection::<Int<U8>>(value.clone()),
      format!("Failed to parse \"I8\": {err}")
    );
    assert_eq!(
      rejection::<Int<U8, [u8; 1]>>(value),
      format!("Failed to parse \"I8\": {err}")
    );
  }
  let padded = format!("-0x{}1", "0".repeat(65_537));
  assert_eq!(
    <i256 as ScalarType>::parse(Value::String(padded)).unwrap(),
    -i256::ONE
  );
  let bad = Value::String("f".repeat(65_537));
  assert!(!<b256 as ScalarType>::is_valid(&bad));
  assert!(!<b256 as ScalarType>::is_valid(&binary(&[0; 33])));
  for s in ["-0x0", "+0X00", "-0"] {
    assert!(
      rejection::<NonZeroI256>(Value::String(s.into()))
        .ends_with("zero is not a value of a non-zero integer")
    );
  }
  assert!(rejection::<NonZeroU256>(Value::String("-0x0".into())).ends_with(&invalid.to_string()));
}

fn agree<T: ScalarType>(values: &[Value]) {
  for value in values {
    assert_eq!(
      <T as ScalarType>::is_valid(value),
      <T as ScalarType>::parse(value.clone()).is_ok(),
      "{} on {}",
      core::any::type_name::<T>(),
      format!("{value:?}").chars().take(160).collect::<String>()
    );
  }
}

/// A value of each kind, whatever the scalar reads.
fn values_of_every_kind() -> Vec<Value> {
  let mut values = [
    "", " ", "-", "+", "0", "-0", "+0", "00", "1", "-1", "+1", "0x", "0X", "0x0", "0X0", "-0x0",
    "+0x0", "+0x1", "-0x1", "0x-1", "0x+1", "-0x", "0x_1", "0xg", "x1", "0b1", " 1", "1 ", "_1",
    "1_0", "1.5", "-1.5", ".5", "1.", "1e3", "1e-3", "NaN", "inf", "a",
  ]
  .map(|text| Value::String(text.into()))
  .to_vec();
  values.extend(
    [0, 1, 127, 128, 255, 256, i64::MAX as u64, u64::MAX]
      .map(|literal| Value::Number(Number::from(literal))),
  );
  values
    .extend([-1, -128, -129, i64::MIN].map(|literal: i64| Value::Number(Number::from(literal))));
  values.extend([
    float_val(1.0),
    float_val(1.5),
    Value::Null,
    Value::Boolean(true),
    Value::List(Vec::new()),
    binary(&[]),
    binary(&[0]),
  ]);
  values
}

/// `2^exponent - 1`, `2^exponent` and `2^exponent + 1`, in decimal.
fn decimal_near_power_of_two(exponent: u32) -> [String; 3] {
  const BASE: u64 = 1_000_000_000;
  // Limbs of nine digits, the lowest first.
  let mut limbs = vec![1_u64];
  let mut left = exponent;
  while left > 0 {
    let step = left.min(29);
    let mut carry = 0;
    for limb in &mut limbs {
      let shifted = (*limb << step) + carry;
      *limb = shifted % BASE;
      carry = shifted / BASE;
    }
    while carry > 0 {
      limbs.push(carry % BASE);
      carry /= BASE;
    }
    left -= step;
  }
  let mut text = limbs.pop().unwrap().to_string();
  text.extend(limbs.iter().rev().map(|limb| format!("{limb:09}")));
  // A power of two ends in 1, 2, 4, 6 or 8, so its neighbours differ from it in that digit alone.
  let last = text.pop().unwrap().to_digit(10).unwrap();
  [last - 1, last, last + 1].map(|digit| format!("{text}{digit}"))
}

/// `2^exponent - 1`, `2^exponent` and `2^exponent + 1`, in hexadecimal.
fn hex_near_power_of_two(exponent: u32) -> [String; 3] {
  let zeros = (exponent / 4) as usize;
  let top = 1_u32 << (exponent % 4);
  let below = match (top - 1, "f".repeat(zeros)) {
    (0, digits) if digits.is_empty() => "0".into(),
    (0, digits) => digits,
    (first, digits) => format!("{first:x}{digits}"),
  };
  let above = match zeros.checked_sub(1) {
    None => format!("{:x}", top + 1),
    Some(between) => format!("{top:x}{}1", "0".repeat(between)),
  };
  [below, format!("{top:x}{}", "0".repeat(zeros)), above]
}

/// The values at the edges of the integers of `bits` bits, signed and unsigned.
fn integer_values(bits: u32) -> Vec<Value> {
  let mut texts = Vec::new();
  for exponent in [bits.saturating_sub(1), bits] {
    for text in decimal_near_power_of_two(exponent) {
      texts.extend(["", "+", "-", "0"].map(|prefix| format!("{prefix}{text}")));
    }
    for digits in hex_near_power_of_two(exponent) {
      texts.extend(["0x", "0X0", "+0x", "-0x"].map(|prefix| format!("{prefix}{digits}")));
    }
  }
  let zeros = "0".repeat(70_000);
  texts.extend([
    "9".repeat(70_000),
    format!("{}z", "9".repeat(20_000)),
    format!("{zeros}1"),
    format!("0x{zeros}"),
    format!("-0x{zeros}1"),
    zeros,
  ]);
  let mut values = values_of_every_kind();
  values.extend(texts.into_iter().map(Value::String));
  values
}

/// The texts and the byte strings at the edges of a byte sequence of `bits` bits.
fn byte_values(bits: u32) -> Vec<Value> {
  let bytes = bits.div_ceil(8) as usize;
  let rem = bits % 8;
  let mut values = values_of_every_kind();
  let mut texts = Vec::new();
  for length in [
    (2 * bytes).saturating_sub(2),
    (2 * bytes).saturating_sub(1),
    2 * bytes,
    2 * bytes + 1,
    2 * bytes + 2,
  ] {
    for digit in ["0", "f"] {
      texts.extend(["", "0x", "0X"].map(|prefix| format!("{prefix}{}", digit.repeat(length))));
    }
  }
  for length in [bytes.saturating_sub(1), bytes, bytes + 1] {
    for byte in [0, 0xff] {
      values.push(binary(&vec![byte; length]));
    }
  }
  if bytes > 0 {
    let zeros = "0".repeat(2 * bytes - 1);
    texts.extend([
      format!("g{zeros}"),
      format!("{zeros}g"),
      format!("+{zeros}"),
      format!("-{zeros}"),
    ]);
    // The largest first byte, and the smallest one with an unused bit.
    let largest = if rem == 0 { 0xff } else { (1_u8 << rem) - 1 };
    let beyond = (rem != 0).then(|| 1_u8 << rem);
    for first in [Some(largest), beyond].into_iter().flatten() {
      texts.push(format!("0x{first:02x}{}", "f".repeat(2 * bytes - 2)));
      let mut wire = vec![0; bytes];
      wire[0] = first;
      values.push(binary(&wire));
    }
  }
  values.extend(texts.into_iter().map(Value::String));
  values
}

#[test]
fn integer_is_valid_agrees_with_parse() {
  use karat::typenum::{U1, U7, U2048, U65536};

  macro_rules! four {
    ($values:expr, $($args:ty),+) => {{
      agree::<Uint<$($args),+>>($values);
      agree::<Int<$($args),+>>($values);
      agree::<NonZeroUint<$($args),+>>($values);
      agree::<NonZeroInt<$($args),+>>($values);
    }};
  }
  macro_rules! widths {
    ($($bits:ty: $width:literal, $limbs:literal;)+) => {$({
      let values = integer_values($width);
      // The default storage is inline.
      four!(&values, $bits);
      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        four!(&values, $bits, Box<[u64; $limbs]>);
        four!(&values, $bits, Arc<[u64; $limbs]>);
      }
      #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
      four!(&values, $bits, triomphe::Arc<[u64; $limbs]>);
    })+};
  }

  widths!(
    U0: 0, 0;
    U1: 1, 1;
    U7: 7, 1;
    U8: 8, 1;
    U64: 64, 1;
    U256: 256, 4;
    U2048: 2048, 32;
    U65536: 65536, 1024;
  );

  // The same in a storage above the 512 bytes up to which a text is read in place.
  #[cfg(any(
    feature = "std",
    feature = "alloc",
    all(feature = "triomphe", target_has_atomic = "ptr")
  ))]
  {
    use karat::typenum::{U128, U130};

    macro_rules! long {
      ($($bits:ty: $width:literal;)+) => {$({
        let values = integer_values($width);
        #[cfg(any(feature = "std", feature = "alloc"))]
        four!(&values, $bits, Box<[u64; 65]>);
        #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
        four!(&values, $bits, triomphe::Arc<[u64; 65]>);
      })+};
    }

    long!(
      U0: 0;
      U1: 1;
      U8: 8;
      U64: 64;
      U128: 128;
      U130: 130;
      U256: 256;
    );
  }
}

/// A scan of the digits decides these checks. They take no array of the width of the type, so a
/// small stack is enough.
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn wide_integers_are_checked_on_a_small_stack() {
  use karat::typenum::{U1, U67108864};

  type Wide = NonZeroUint<U67108864, triomphe::Arc<[u64; 1_048_576]>>;
  // One bit, in a storage above the 512 bytes up to which a text is read in place.
  type Bit = Uint<U1, triomphe::Arc<[u64; 65]>>;

  let checks = || {
    let text = |text: &str| Value::String(text.to_string());
    let long = format!("1{}", "0".repeat(40));
    assert!(!<Wide as ScalarType>::is_valid(&Value::Number(
      Number::from(0)
    )));
    assert!(<Wide as ScalarType>::is_valid(&Value::Number(
      Number::from(1)
    )));
    assert!(!<Wide as ScalarType>::is_valid(&text("0")));
    assert!(<Wide as ScalarType>::is_valid(&text("1")));
    assert!(<Wide as ScalarType>::is_valid(&text(&long)));
    assert!(!<Wide as ScalarType>::is_valid(&text(&format!("{long}!"))));
    assert!(<Bit as ScalarType>::is_valid(&text("1")));
    assert!(!<Bit as ScalarType>::is_valid(&text("2")));
    assert!(!<Bit as ScalarType>::is_valid(&text("10")));
  };
  let thread = thread::Builder::new().stack_size(256 * 1024);
  thread.spawn(checks).unwrap().join().unwrap();
}

#[test]
fn byte_is_valid_agrees_with_parse() {
  use karat::typenum::{U1, U7, U2048, U65536};

  macro_rules! three {
    ($values:expr, $($args:ty),+) => {{
      agree::<FixedHash<$($args),+>>($values);
      agree::<FixedBytes<$($args),+>>($values);
      agree::<FixedBits<$($args),+>>($values);
    }};
  }
  macro_rules! widths {
    ($($bits:ty: $width:literal, $limbs:literal;)+) => {$({
      let values = byte_values($width);
      three!(&values, $bits, [u64; $limbs]);
      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        three!(&values, $bits, Box<[u64; $limbs]>);
        three!(&values, $bits, Arc<[u64; $limbs]>);
      }
      #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
      three!(&values, $bits, triomphe::Arc<[u64; $limbs]>);
    })+};
  }

  widths!(
    U0: 0, 0;
    U1: 1, 1;
    U7: 7, 1;
    U8: 8, 1;
    U64: 64, 1;
    U256: 256, 4;
    U2048: 2048, 32;
    U65536: 65536, 1024;
  );
}

#[test]
fn decimal_is_valid_agrees_with_parse() {
  use karat::typenum::U38;

  let mut values = values_of_every_kind();
  let mut texts = Vec::new();
  for count in [1, 2, 3, 4, 5, 8, 9, 10, 11, 18, 19, 38, 39, 76, 77, 78] {
    let nines = "9".repeat(count);
    texts.extend([
      format!("-{nines}"),
      format!("0.{nines}"),
      format!("{nines}.{nines}"),
      nines,
    ]);
  }
  for places in [65_535, 65_536] {
    let zeros = "0".repeat(places);
    texts.extend([
      format!("0.{zeros}"),
      format!("1.{zeros}"),
      format!("0.{zeros}1"),
      format!("0e-{places}"),
    ]);
  }
  values.extend(texts.into_iter().map(Value::String));

  macro_rules! both {
    ($($decimal:ty),+ $(,)?) => {$(
      agree::<$decimal>(&values);
      agree::<Scaled<$decimal>>(&values);
    )+};
  }

  both!(
    Decimal<U2, U2>,
    Decimal<U10, U8, i64>,
    Decimal<U10, U2, u64>,
    Decimal<U38, U38, Int<U256, [u64; 4]>>,
    Decimal<U38, U38, Uint<U256, [u64; 4]>>,
  );
  #[cfg(any(feature = "std", feature = "alloc"))]
  both!(
    Decimal<U38, U38, Int<U256, Box<[u64; 4]>>>,
    Decimal<U38, U38, Uint<U256, Box<[u64; 4]>>>,
    Decimal<U38, U38, Int<U256, Arc<[u64; 4]>>>,
    Decimal<U38, U38, Uint<U256, Arc<[u64; 4]>>>,
  );
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  both!(
    Decimal<U38, U38, Int<U256, triomphe::Arc<[u64; 4]>>>,
    Decimal<U38, U38, Uint<U256, triomphe::Arc<[u64; 4]>>>,
  );
}
