//! Integration tests for the `postgres-types` (`0.2`) feature.
#![cfg(feature = "postgres-types")]

use ::postgres_types::{
  Format, FromSql, IsNull, ToSql, Type, WasNull, WrongType, private::BytesMut,
};
use karat::{
  B160, B256, Ceiling, Decimal, Down, FixedBits, FixedBytes, FixedHash, Floor, H1, H256, HalfDown,
  HalfEven, HalfUp, Int, NonZeroI1, NonZeroI7, NonZeroI15, NonZeroI17, NonZeroI31, NonZeroI33,
  NonZeroI63, NonZeroI65, NonZeroI256, NonZeroInt, NonZeroU1, NonZeroU7, NonZeroU15, NonZeroU31,
  NonZeroU63, NonZeroU256, NonZeroUint, Rounded, Saturating, Scaled, Uint, Up, Up05, Wrapping,
  aliases::{f16, f128},
  b0, b1, b256, b4096, bf16,
  db::{CanonicalText, Coefficient, DbError, OrderedBytes},
  dec, f6e2m3, f8e4m3, h, i0, i1, i7, i15, i17, i31, i33, i63, i65, i256, i1024, i4096,
  traits::{
    BytesRepr, FitsBits, FitsBytes, FixedDecimal, Layout, RoundingPolicy, Storage, UintRepr,
  },
  typenum::{
    U0, U1, U2, U3, U4, U6, U8, U9, U10, U12, U16, U18, U20, U32, U38, U60, U64, U107, U128, U197,
    U200, U256, U305, U306, U307, U308, U4096, U8192,
  },
  u0, u1, u7, u15, u31, u63, u256, u320, u1024, u4096,
  web3::{Address, Pubkey},
};

const NUMERIC_POS: u16 = 0x0000;
const NUMERIC_NEG: u16 = 0x4000;
const NUMERIC_NAN: u16 = 0xC000;
const NUMERIC_PINF: u16 = 0xD000;
const NUMERIC_NINF: u16 = 0xF000;

fn build_pg_numeric(digits: &[i16], weight: i16, sign: u16, dscale: u16) -> Vec<u8> {
  let mut raw = Vec::with_capacity(8 + digits.len() * 2);
  raw.extend_from_slice(&(digits.len() as i16).to_be_bytes());
  raw.extend_from_slice(&weight.to_be_bytes());
  raw.extend_from_slice(&sign.to_be_bytes());
  raw.extend_from_slice(&dscale.to_be_bytes());
  for &d in digits {
    raw.extend_from_slice(&d.to_be_bytes());
  }
  raw
}

fn encode<T: ToSql>(value: &T, ty: &Type) -> Vec<u8> {
  let mut out = BytesMut::new();
  let is_null = value
    .to_sql_checked(ty, &mut out)
    .expect("to_sql_checked failed");
  assert!(matches!(is_null, IsNull::No));
  out.to_vec()
}

fn round_trip<T>(value: &T, ty: &Type) -> Vec<u8>
where
  T: ToSql + for<'a> FromSql<'a> + PartialEq + core::fmt::Debug,
{
  assert!(<T as ToSql>::accepts(ty));
  assert!(<T as FromSql<'_>>::accepts(ty));
  let encoded = encode(value, ty);
  let decoded = T::from_sql(ty, &encoded).expect("from_sql failed");
  assert_eq!(&decoded, value);
  encoded
}

fn assert_db_err<T>(ty: &Type, raw: &[u8], expected: DbError)
where
  T: for<'a> FromSql<'a> + core::fmt::Debug,
{
  let err = T::from_sql(ty, raw).expect_err("expected DbError");
  let actual = err
    .downcast_ref::<DbError>()
    .unwrap_or_else(|| panic!("expected DbError::{expected:?}, got {err:?}"));
  assert_eq!(*actual, expected);
}

fn assert_wrong_type_to_sql<T: ToSql>(value: &T, ty: &Type) {
  assert!(!<T as ToSql>::accepts(ty));
  let mut out = BytesMut::new();
  let Err(err_checked) = value.to_sql_checked(ty, &mut out) else {
    panic!("expected WrongType from to_sql_checked");
  };
  assert!(err_checked.is::<WrongType>());
  out.clear();
  let Err(err_direct) = value.to_sql(ty, &mut out) else {
    panic!("expected WrongType from to_sql");
  };
  assert!(err_direct.is::<WrongType>());
}

fn assert_wrong_type_from_sql<T>(ty: &Type, raw: &[u8])
where
  T: for<'a> FromSql<'a> + core::fmt::Debug,
{
  assert!(!<T as FromSql<'_>>::accepts(ty));
  let err = T::from_sql(ty, raw).expect_err("expected WrongType from from_sql");
  assert!(err.is::<WrongType>());
}

#[test]
fn decimal_exact_wire_vectors() {
  type D10x2 = Decimal<U10, U2>;
  type D10x6 = Decimal<U10, U6>;
  type D10x8 = Decimal<U10, U8>;
  type U10x2 = Decimal<U10, U2, u64>;
  type TokenAmount = Decimal<U60, U18, u320>;

  // Exact PostgreSQL binary NUMERIC wire vectors.
  assert_eq!(
    round_trip(&D10x2::ZERO, &Type::NUMERIC),
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02]
  );
  assert_eq!(
    round_trip(&dec!(1 as D10x2), &Type::NUMERIC),
    [0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x01]
  );
  assert_eq!(
    round_trip(&dec!(-1 as D10x2), &Type::NUMERIC),
    [0x00, 0x01, 0x00, 0x00, 0x40, 0x00, 0x00, 0x02, 0x00, 0x01]
  );
  assert_eq!(
    round_trip(&dec!(0.05 as D10x2), &Type::NUMERIC),
    [0x00, 0x01, 0xff, 0xff, 0x00, 0x00, 0x00, 0x02, 0x01, 0xf4]
  );
  assert_eq!(
    round_trip(&dec!(-0.05 as D10x2), &Type::NUMERIC),
    [0x00, 0x01, 0xff, 0xff, 0x40, 0x00, 0x00, 0x02, 0x01, 0xf4]
  );
  assert_eq!(
    round_trip(&dec!(10000.00 as D10x2), &Type::NUMERIC),
    [0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x02, 0x00, 0x01]
  );
  assert_eq!(
    round_trip(&dec!(0.00001234 as D10x8), &Type::NUMERIC),
    [0x00, 0x01, 0xff, 0xfe, 0x00, 0x00, 0x00, 0x08, 0x04, 0xd2]
  );
  assert_eq!(
    round_trip(&dec!(3950.123456 as D10x6), &Type::NUMERIC),
    [
      0x00, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x06, 0x0f, 0x6e, 0x04, 0xd2, 0x15, 0xe0,
    ]
  );
  assert_eq!(
    round_trip(&dec!(-3950.123456 as D10x6), &Type::NUMERIC),
    [
      0x00, 0x03, 0x00, 0x00, 0x40, 0x00, 0x00, 0x06, 0x0f, 0x6e, 0x04, 0xd2, 0x15, 0xe0,
    ]
  );

  // `1.50::numeric(12, 2)`.
  assert_eq!(
    round_trip(&dec!(1.50 as D10x2), &Type::NUMERIC),
    [
      0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x01, 0x13, 0x88
    ]
  );

  let tok: TokenAmount = "1234567890.000000000000000001".parse().unwrap();
  assert_eq!(
    round_trip(&tok, &Type::NUMERIC),
    [
      0x00, 0x08, 0x00, 0x02, 0x00, 0x00, 0x00, 0x12, 0x00, 0x0c, 0x0d, 0x80, 0x1e, 0xd2, 0x00,
      0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x64,
    ]
  );

  // Full native and 307/308-digit wide decimal limits across all `F % 4` alignments.
  round_trip(&Decimal::<U38, U0, i128>::MAX, &Type::NUMERIC);
  round_trip(&Decimal::<U38, U0, i128>::MIN, &Type::NUMERIC);
  round_trip(&Decimal::<U38, U0, u128>::MAX, &Type::NUMERIC);
  round_trip(&Decimal::<U308, U0, u1024>::MAX, &Type::NUMERIC);
  round_trip(&Decimal::<U3, U305, u1024>::MAX, &Type::NUMERIC);
  round_trip(&Decimal::<U2, U306, u1024>::MAX, &Type::NUMERIC);
  round_trip(&Decimal::<U1, U307, u1024>::MAX, &Type::NUMERIC);
  round_trip(&Decimal::<U0, U308, u1024>::MAX, &Type::NUMERIC);
  round_trip(&Decimal::<U200, U107, i1024>::MAX, &Type::NUMERIC);
  round_trip(&Decimal::<U200, U107, i1024>::MIN, &Type::NUMERIC);

  // Unsigned storage round-trip and negative zero acceptance (`-0 == 0`).
  round_trip(&U10x2::ZERO, &Type::NUMERIC);
  round_trip(&dec!(0.05 as U10x2), &Type::NUMERIC);
  round_trip(&U10x2::MAX, &Type::NUMERIC);

  let neg_zero_empty = build_pg_numeric(&[], 0, NUMERIC_NEG, 2);
  let pos_zero_groups = build_pg_numeric(&[0, 0], 1, NUMERIC_POS, 2);
  let neg_zero_groups = build_pg_numeric(&[0, 0], 1, NUMERIC_NEG, 2);
  for z in [&neg_zero_empty, &pos_zero_groups, &neg_zero_groups] {
    assert_eq!(D10x2::from_sql(&Type::NUMERIC, z).unwrap(), D10x2::ZERO);
    assert_eq!(U10x2::from_sql(&Type::NUMERIC, z).unwrap(), U10x2::ZERO);
  }

  // Non-canonical leading and trailing zero groups decode cleanly.
  let padded = build_pg_numeric(&[0, 12, 3400, 0], 1, NUMERIC_POS, 2);
  assert_eq!(
    D10x2::from_sql(&Type::NUMERIC, &padded).unwrap(),
    dec!(12.34 as D10x2)
  );

  // Wrong types rejected for both `ToSql` and `FromSql`.
  let one = dec!(1 as D10x2);
  let one_wire = encode(&one, &Type::NUMERIC);
  for bad_ty in [Type::TEXT, Type::INT8, Type::BYTEA, Type::FLOAT8] {
    assert_wrong_type_to_sql(&one, &bad_ty);
    assert_wrong_type_from_sql::<D10x2>(&bad_ty, &one_wire);
  }
}

#[test]
fn decimal_wire_errors() {
  type D2x2 = Decimal<U2, U2>;
  type U4x2 = Decimal<U4, U2, u32>;
  type D0x2 = Decimal<U0, U2>;
  type MaxUnsigned = Decimal<U308, U0, u1024>;

  // Truncated headers and malformed payloads.
  assert_db_err::<D2x2>(&Type::NUMERIC, &[], DbError::Malformed);
  assert_db_err::<D2x2>(&Type::NUMERIC, &[0; 7], DbError::Malformed);

  // A header of 65535 groups, and none after it.
  let no_groups = [0xff, 0xff, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
  assert_db_err::<D2x2>(&Type::NUMERIC, &no_groups, DbError::Malformed);

  // Payload length mismatch (truncated digits and trailing extra byte).
  let truncated_digits = [0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01];
  assert_db_err::<D2x2>(&Type::NUMERIC, &truncated_digits, DbError::Malformed);
  let mut trailing_byte = build_pg_numeric(&[1], 0, NUMERIC_POS, 0);
  trailing_byte.push(0x00);
  assert_db_err::<D2x2>(&Type::NUMERIC, &trailing_byte, DbError::Malformed);

  // Invalid `dscale > 0x3FFF`.
  assert_db_err::<D2x2>(
    &Type::NUMERIC,
    &build_pg_numeric(&[], 0, NUMERIC_POS, 0x4000),
    DbError::Malformed,
  );
  assert_db_err::<D2x2>(
    &Type::NUMERIC,
    &build_pg_numeric(&[], 0, NUMERIC_POS, 0xFFFF),
    DbError::Malformed,
  );

  // Unrecognized sign tags.
  assert_db_err::<D2x2>(
    &Type::NUMERIC,
    &build_pg_numeric(&[], 0, 0x8000, 0),
    DbError::Malformed,
  );
  assert_db_err::<D2x2>(
    &Type::NUMERIC,
    &build_pg_numeric(&[], 0, 0x0001, 0),
    DbError::Malformed,
  );

  // Digits outside `0..=9999`.
  assert_db_err::<D2x2>(
    &Type::NUMERIC,
    &build_pg_numeric(&[-1], 0, NUMERIC_POS, 0),
    DbError::Malformed,
  );
  assert_db_err::<D2x2>(
    &Type::NUMERIC,
    &build_pg_numeric(&[10_000], 0, NUMERIC_POS, 0),
    DbError::Malformed,
  );
  assert_db_err::<D2x2>(
    &Type::NUMERIC,
    &build_pg_numeric(&[i16::MAX], 0, NUMERIC_POS, 0),
    DbError::Malformed,
  );

  // Strict precision loss, down to the smallest value that a scale can show, `10^-16383`.
  assert_db_err::<D2x2>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1, 50], 0, NUMERIC_POS, 3),
    DbError::Inexact,
  );
  assert_db_err::<D2x2>(
    &Type::NUMERIC,
    &build_pg_numeric(&[10], -4096, NUMERIC_POS, 0x3FFF),
    DbError::Inexact,
  );

  // Overflow (including `I = 0` and extreme positive weight `i16::MAX`).
  assert_db_err::<D2x2>(
    &Type::NUMERIC,
    &build_pg_numeric(&[100], 0, NUMERIC_POS, 2),
    DbError::OutOfRange,
  );
  assert_db_err::<D2x2>(
    &Type::NUMERIC,
    &build_pg_numeric(&[100], 0, NUMERIC_NEG, 2),
    DbError::OutOfRange,
  );
  assert_db_err::<D0x2>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1], 0, NUMERIC_POS, 2),
    DbError::OutOfRange,
  );
  assert_db_err::<MaxUnsigned>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1], i16::MAX, NUMERIC_POS, 0),
    DbError::OutOfRange,
  );

  // Negative non-zero into unsigned storage (both in-range and extreme weight).
  assert_db_err::<U4x2>(
    &Type::NUMERIC,
    &build_pg_numeric(&[100], -1, NUMERIC_NEG, 2),
    DbError::Negative,
  );
  assert_db_err::<U4x2>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1], i16::MAX, NUMERIC_NEG, 0),
    DbError::Negative,
  );
}

/// Checks that every family refuses `raw` as a `NUMERIC` with `expected`.
fn assert_every_family_refuses(raw: &[u8], expected: DbError) {
  type Price = Decimal<U10, U8>;

  assert_db_err::<Price>(&Type::NUMERIC, raw, expected);
  assert_db_err::<Decimal<U10, U8, u64>>(&Type::NUMERIC, raw, expected);
  assert_db_err::<Scaled<Price>>(&Type::NUMERIC, raw, expected);
  assert_db_err::<Rounded<Price, HalfEven>>(&Type::NUMERIC, raw, expected);
  assert_db_err::<Rounded<Scaled<Price>, HalfEven>>(&Type::NUMERIC, raw, expected);
  assert_db_err::<u256>(&Type::NUMERIC, raw, expected);
  assert_db_err::<i256>(&Type::NUMERIC, raw, expected);
  assert_db_err::<NonZeroU256>(&Type::NUMERIC, raw, expected);
  assert_db_err::<NonZeroI256>(&Type::NUMERIC, raw, expected);
}

#[test]
fn a_special_value_is_decided_by_its_sign_alone() {
  // What a server sends for `'NaN'::numeric`, `'Infinity'::numeric` and `'-Infinity'::numeric`: an
  // infinity has the display scale 32.
  let nan = [0, 0, 0, 0, 0xC0, 0, 0, 0];
  let infinity = [0, 0, 0, 0, 0xD0, 0, 0, 0x20];
  let negative_infinity = [0, 0, 0, 0, 0xF0, 0, 0, 0x20];
  assert_every_family_refuses(&nan, DbError::NotANumber);
  assert_every_family_refuses(&infinity, DbError::Infinity);
  assert_every_family_refuses(&negative_infinity, DbError::Infinity);

  // Whatever the other fields say, as for the server's own reader.
  for (sign, expected) in [
    (NUMERIC_NAN, DbError::NotANumber),
    (NUMERIC_PINF, DbError::Infinity),
    (NUMERIC_NINF, DbError::Infinity),
  ] {
    assert_every_family_refuses(&build_pg_numeric(&[], 0, sign, 0), expected);
    assert_every_family_refuses(&build_pg_numeric(&[1, 5000], -3, sign, 0xFFFF), expected);
  }
}

#[test]
fn digits_below_the_display_scale_are_malformed() {
  // 1.2345 that shows two digits, which the server's own reader would cut to 1.23, and 1.5 that
  // shows none.
  let hidden = [
    build_pg_numeric(&[1, 2345], 0, NUMERIC_POS, 2),
    build_pg_numeric(&[1, 2345], 0, NUMERIC_NEG, 3),
    build_pg_numeric(&[1, 5000], 0, NUMERIC_POS, 0),
    build_pg_numeric(&[1], i16::MIN, NUMERIC_POS, 0x3FFF),
  ];
  for raw in &hidden {
    assert_every_family_refuses(raw, DbError::Malformed);
  }

  // Zeros below the scale hide nothing.
  type Price = Decimal<U10, U8>;
  let shown = build_pg_numeric(&[1, 2300, 0], 0, NUMERIC_POS, 2);
  assert_eq!(
    Price::from_sql(&Type::NUMERIC, &shown).unwrap(),
    dec!(1.23 as Price)
  );
}

#[test]
fn a_value_of_more_than_32767_groups_is_out_of_range() {
  // `10^131071 + 1`, which a server stores: the number of groups is an unsigned field.
  let mut groups = vec![0; 32_768];
  groups[0] = 1000;
  groups[32_767] = 1;
  let raw = build_pg_numeric(&groups, i16::MAX, NUMERIC_POS, 0);
  assert_eq!(raw[..8], [0x80, 0x00, 0x7f, 0xff, 0x00, 0x00, 0x00, 0x00]);
  assert_every_family_refuses(&raw, DbError::OutOfRange);
}

/// The wire form of the number that `text` writes, from its digits alone.
fn wire_of(text: &str) -> Vec<u8> {
  let (sign, digits) = match text.strip_prefix('-') {
    Some(digits) => (NUMERIC_NEG, digits),
    None => (NUMERIC_POS, text),
  };
  let (integral, fraction) = digits.split_once('.').unwrap_or((digits, ""));
  // Zeros fill the first group and the last one.
  let first = integral.len().next_multiple_of(4);
  let last = fraction.len().next_multiple_of(4);
  let digits = format!("{integral:0>first$}{fraction:0<last$}");
  let groups: Vec<i16> = digits
    .as_bytes()
    .chunks(4)
    .map(|group| {
      group
        .iter()
        .fold(0, |value, digit| 10 * value + i16::from(digit - b'0'))
    })
    .collect();
  let leading = groups.iter().take_while(|group| **group == 0).count();
  if leading == groups.len() {
    return build_pg_numeric(&[], 0, NUMERIC_POS, fraction.len() as u16);
  }
  let trailing = groups.iter().rev().take_while(|group| **group == 0).count();
  let weight = (first / 4) as i16 - 1 - leading as i16;
  build_pg_numeric(
    &groups[leading..groups.len() - trailing],
    weight,
    sign,
    fraction.len() as u16,
  )
}

/// Checks the wire form of the limits of `D`, and of seeded values with zeros at either end of
/// their digits, against the digits of their text.
fn assert_wire_of_text<D>()
where
  D: FixedDecimal + ToSql + for<'a> FromSql<'a>,
{
  let (integral, all) = (D::INTEGRAL as usize, D::DIGITS as usize);
  let mut values = vec![D::zero(), D::max_value(), D::min_value()];
  let mut state = 0x9e37_79b9_7f4a_7c15_u64;
  let mut next = |below: usize| {
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    (state % below as u64) as usize
  };
  for _ in 0..40 {
    let mut digits: Vec<u8> = (0..all).map(|_| b'0' + next(10) as u8).collect();
    let (leading, trailing) = (next(all + 1), next(all + 1));
    digits[..leading].fill(b'0');
    digits[all - trailing..].fill(b'0');
    let digits = String::from_utf8(digits).unwrap();
    let sign = if D::SIGNED && next(2) == 1 { "-" } else { "" };
    let text = format!("{sign}0{}.{}", &digits[..integral], &digits[integral..]);
    values.push(text.parse().unwrap());
  }
  for value in values {
    let text = format!("{value:.0$}", D::FRACTION as usize);
    assert_eq!(round_trip(&value, &Type::NUMERIC), wire_of(&text), "{text}");
  }
}

#[test]
fn wire_forms_of_decimals_against_their_text() {
  assert_wire_of_text::<Decimal<U2, U2>>();
  assert_wire_of_text::<Decimal<U0, U4>>();
  assert_wire_of_text::<Decimal<U10, U8>>();
  assert_wire_of_text::<Decimal<U10, U9, u64>>();
  assert_wire_of_text::<Decimal<U20, U18>>();
  assert_wire_of_text::<Decimal<U60, U18, u320>>();

  // 307 and 308 digits, at each number of fraction digits in the last group.
  assert_wire_of_text::<Decimal<U308, U0, u1024>>();
  assert_wire_of_text::<Decimal<U3, U305, u1024>>();
  assert_wire_of_text::<Decimal<U2, U306, u1024>>();
  assert_wire_of_text::<Decimal<U1, U307, u1024>>();
  assert_wire_of_text::<Decimal<U0, U308, u1024>>();
  assert_wire_of_text::<Decimal<U200, U107, i1024>>();
}

#[test]
fn wire_forms_of_integers_against_their_text() {
  type Wide = Uint<U8192>;

  // The digits of 4119 bits always fit the buffer of the encoder, 1240 digits, and those of a
  // longer integer take a block.
  let bits = |bits: u32| Wide::ONE << bits;
  let digits = |digits: u32| Wide::from(10u64).pow(digits);
  for value in [
    Wide::ZERO,
    Wide::ONE,
    bits(4119) - Wide::ONE,
    bits(4119),
    digits(1240) - Wide::ONE,
    digits(1240),
    digits(1240) + Wide::ONE,
    bits(4120) - Wide::ONE,
    bits(4120),
    digits(2000),
    Wide::MAX,
  ] {
    let wire = wire_of(&value.to_string());
    assert_eq!(round_trip(&value, &Type::NUMERIC), wire, "{value}");
  }
  for value in [Int::<U8192>::MIN, Int::<U8192>::MAX, -Int::<U8192>::ONE] {
    let wire = wire_of(&value.to_string());
    assert_eq!(round_trip(&value, &Type::NUMERIC), wire, "{value}");
  }
  assert_eq!(
    round_trip(&i4096::MIN, &Type::NUMERIC),
    wire_of(&i4096::MIN.to_string())
  );
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn an_integer_beyond_the_range_of_numeric_does_not_encode() {
  use karat::{traits::FixedInteger, typenum::U524288};

  // `2^524288 - 1` has 157827 digits, and a `NUMERIC` holds 131072 before its point.
  let huge = <Uint<U524288, Box<[u64; 8192]>> as FixedInteger>::max_value();
  let mut out = BytesMut::new();
  let Err(error) = huge.to_sql_checked(&Type::NUMERIC, &mut out) else {
    panic!("expected Overflow");
  };
  assert_eq!(error.downcast_ref::<DbError>(), Some(&DbError::OutOfRange));
  assert!(out.is_empty());
}

#[test]
fn scaled_decimal_postgres_types() {
  type D10x4 = Decimal<U10, U4>;
  type S10x4 = Scaled<D10x4>;

  // Preserves display scale across round-trip, including 0, 6, and PostgreSQL's max 16383.
  for (text, expected_scale) in [
    ("42", 0u16),
    ("42.00", 2),
    ("-0.050000", 6),
    ("0.0000000", 7),
  ] {
    let val: S10x4 = text.parse().unwrap();
    let encoded = round_trip(&val, &Type::NUMERIC);
    let decoded = S10x4::from_sql(&Type::NUMERIC, &encoded).unwrap();
    assert_eq!(decoded.scale(), expected_scale);
  }

  let max_scale = Scaled::new(dec!(12.34 as D10x4), 0x3FFF);
  let max_wire = round_trip(&max_scale, &Type::NUMERIC);
  let max_decoded = S10x4::from_sql(&Type::NUMERIC, &max_wire).unwrap();
  assert_eq!(max_decoded.scale(), 0x3FFF);

  // When `Scaled::scale()` is smaller than actual fractional digits, wire `dscale` is raised so
  // PostgreSQL never truncates formatted digits.
  let under_scaled = Scaled::from(dec!(1.25 as D10x4));
  assert_eq!(under_scaled.scale(), 0);
  let wire = encode(&under_scaled, &Type::NUMERIC);
  assert_eq!(u16::from_be_bytes([wire[6], wire[7]]), 2);
  let back = S10x4::from_sql(&Type::NUMERIC, &wire).unwrap();
  assert_eq!(back.value(), under_scaled.value());
  assert_eq!(back.scale(), 2);

  // Scale above PostgreSQL's 16383 wire limit fails with `DbError::ScaleTooLarge`.
  let too_wide_scale = Scaled::new(dec!(1.25 as D10x4), 0x4000);
  let mut out = BytesMut::new();
  let Err(err) = too_wide_scale.to_sql_checked(&Type::NUMERIC, &mut out) else {
    panic!("expected ScaleTooLarge");
  };
  assert_eq!(err.downcast_ref::<DbError>(), Some(&DbError::ScaleTooLarge));

  // Strict decode rejects precision loss and wrong types.
  assert_db_err::<S10x4>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1, 1000, 5000], 0, NUMERIC_POS, 5),
    DbError::Inexact,
  );
  assert_wrong_type_to_sql(&under_scaled, &Type::TEXT);
  assert_wrong_type_from_sql::<S10x4>(&Type::TEXT, &wire);
}

#[test]
fn rounded_decimal_and_scaled_single_rounding() {
  type D4x2 = Decimal<U4, U2>;
  type D2x2 = Decimal<U2, U2>;
  type U4x2 = Decimal<U4, U2, u32>;

  fn decode_rounded<P: RoundingPolicy>(raw: &[u8]) -> D4x2 {
    Rounded::<D4x2, P>::from_sql(&Type::NUMERIC, raw)
      .expect("rounded decode")
      .into_inner()
  }

  // Exact ties at 10^-3 across all 8 rounding policies (positive & negative).
  // `1.005` -> quotient 100 (even, ends in 0)
  let p_1005 = build_pg_numeric(&[1, 50], 0, NUMERIC_POS, 3);
  assert_eq!(decode_rounded::<Up>(&p_1005), dec!(1.01));
  assert_eq!(decode_rounded::<Down>(&p_1005), dec!(1.00));
  assert_eq!(decode_rounded::<Ceiling>(&p_1005), dec!(1.01));
  assert_eq!(decode_rounded::<Floor>(&p_1005), dec!(1.00));
  assert_eq!(decode_rounded::<HalfUp>(&p_1005), dec!(1.01));
  assert_eq!(decode_rounded::<HalfDown>(&p_1005), dec!(1.00));
  assert_eq!(decode_rounded::<HalfEven>(&p_1005), dec!(1.00));
  assert_eq!(decode_rounded::<Up05>(&p_1005), dec!(1.01));

  // `1.015` -> quotient 101 (odd, does not end in 0 or 5)
  let p_1015 = build_pg_numeric(&[1, 150], 0, NUMERIC_POS, 3);
  assert_eq!(decode_rounded::<Up>(&p_1015), dec!(1.02));
  assert_eq!(decode_rounded::<Down>(&p_1015), dec!(1.01));
  assert_eq!(decode_rounded::<Ceiling>(&p_1015), dec!(1.02));
  assert_eq!(decode_rounded::<Floor>(&p_1015), dec!(1.01));
  assert_eq!(decode_rounded::<HalfUp>(&p_1015), dec!(1.02));
  assert_eq!(decode_rounded::<HalfDown>(&p_1015), dec!(1.01));
  assert_eq!(decode_rounded::<HalfEven>(&p_1015), dec!(1.02));
  assert_eq!(decode_rounded::<Up05>(&p_1015), dec!(1.01));

  // `1.055` -> quotient 105 (odd, ends in 5)
  let p_1055 = build_pg_numeric(&[1, 550], 0, NUMERIC_POS, 3);
  assert_eq!(decode_rounded::<Up05>(&p_1055), dec!(1.06));
  assert_eq!(decode_rounded::<HalfEven>(&p_1055), dec!(1.06));

  // `-1.005` -> negative tie (even, ends in 0)
  let n_1005 = build_pg_numeric(&[1, 50], 0, NUMERIC_NEG, 3);
  assert_eq!(decode_rounded::<Up>(&n_1005), dec!(-1.01));
  assert_eq!(decode_rounded::<Down>(&n_1005), dec!(-1.00));
  assert_eq!(decode_rounded::<Ceiling>(&n_1005), dec!(-1.00));
  assert_eq!(decode_rounded::<Floor>(&n_1005), dec!(-1.01));
  assert_eq!(decode_rounded::<HalfUp>(&n_1005), dec!(-1.01));
  assert_eq!(decode_rounded::<HalfDown>(&n_1005), dec!(-1.00));
  assert_eq!(decode_rounded::<HalfEven>(&n_1005), dec!(-1.00));
  assert_eq!(decode_rounded::<Up05>(&n_1005), dec!(-1.01));

  // `-1.015` -> negative tie (odd, does not end in 0 or 5)
  let n_1015 = build_pg_numeric(&[1, 150], 0, NUMERIC_NEG, 3);
  assert_eq!(decode_rounded::<HalfEven>(&n_1015), dec!(-1.02));
  assert_eq!(decode_rounded::<Up05>(&n_1015), dec!(-1.01));

  // Deep sticky tail: `1.005` + `1e-44` breaks the tie strictly above half in a single rounding.
  let deep_sticky = build_pg_numeric(&[1, 50, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], 0, NUMERIC_POS, 44);
  assert_eq!(decode_rounded::<HalfDown>(&deep_sticky), dec!(1.01));
  assert_eq!(decode_rounded::<HalfEven>(&deep_sticky), dec!(1.01));
  assert_eq!(decode_rounded::<Down>(&deep_sticky), dec!(1.00));

  // Just below half (`1.0049999999999999`) must NOT double-round up to `1.01`.
  let below_half = build_pg_numeric(&[1, 49, 9999, 9999, 9900], 0, NUMERIC_POS, 16);
  assert_eq!(decode_rounded::<HalfUp>(&below_half), dec!(1.00));
  assert_eq!(decode_rounded::<HalfEven>(&below_half), dec!(1.00));
  assert_eq!(decode_rounded::<Up>(&below_half), dec!(1.01));

  // The smallest value that a display scale can show, `10^-16383`, positive and negative.
  let tiny_pos = build_pg_numeric(&[10], -4096, NUMERIC_POS, 0x3FFF);
  assert_eq!(decode_rounded::<Up>(&tiny_pos), dec!(0.01));
  assert_eq!(decode_rounded::<Ceiling>(&tiny_pos), dec!(0.01));
  assert_eq!(decode_rounded::<Up05>(&tiny_pos), dec!(0.01));
  assert_eq!(decode_rounded::<Down>(&tiny_pos), dec!(0.00));
  assert_eq!(decode_rounded::<Floor>(&tiny_pos), dec!(0.00));
  assert_eq!(decode_rounded::<HalfUp>(&tiny_pos), dec!(0.00));
  assert_eq!(decode_rounded::<HalfDown>(&tiny_pos), dec!(0.00));
  assert_eq!(decode_rounded::<HalfEven>(&tiny_pos), dec!(0.00));

  let tiny_neg = build_pg_numeric(&[10], -4096, NUMERIC_NEG, 0x3FFF);
  assert_eq!(decode_rounded::<Up>(&tiny_neg), dec!(-0.01));
  assert_eq!(decode_rounded::<Floor>(&tiny_neg), dec!(-0.01));
  assert_eq!(decode_rounded::<Up05>(&tiny_neg), dec!(-0.01));
  assert_eq!(decode_rounded::<Down>(&tiny_neg), dec!(0.00));
  assert_eq!(decode_rounded::<Ceiling>(&tiny_neg), dec!(0.00));
  assert_eq!(decode_rounded::<HalfEven>(&tiny_neg), dec!(0.00));

  // Carry propagation into overflow (both small and 308-digit `u1024`).
  let carry_ovf = build_pg_numeric(&[99, 9950], 0, NUMERIC_POS, 3);
  assert_db_err::<Rounded<D2x2, HalfUp>>(&Type::NUMERIC, &carry_ovf, DbError::OutOfRange);
  assert_eq!(
    Rounded::<D2x2, Down>::from_sql(&Type::NUMERIC, &carry_ovf)
      .unwrap()
      .into_inner(),
    dec!(99.99)
  );

  let mut max308_plus_half = [9999i16; 78];
  max308_plus_half[77] = 5000;
  let max308_raw = build_pg_numeric(&max308_plus_half, 76, NUMERIC_POS, 1);
  assert_db_err::<Rounded<Decimal<U308, U0, u1024>, HalfUp>>(
    &Type::NUMERIC,
    &max308_raw,
    DbError::OutOfRange,
  );
  assert_eq!(
    Rounded::<Decimal<U308, U0, u1024>, Down>::from_sql(&Type::NUMERIC, &max308_raw)
      .unwrap()
      .into_inner(),
    Decimal::<U308, U0, u1024>::MAX
  );

  // Negative value rounding to zero on unsigned storage succeeds as `0`, otherwise fails with
  // `Negative`.
  let neg_small = build_pg_numeric(&[10], -1, NUMERIC_NEG, 3); // -0.001
  assert_eq!(
    Rounded::<U4x2, Down>::from_sql(&Type::NUMERIC, &neg_small)
      .unwrap()
      .into_inner(),
    U4x2::ZERO
  );
  assert_eq!(
    Rounded::<U4x2, Ceiling>::from_sql(&Type::NUMERIC, &neg_small)
      .unwrap()
      .into_inner(),
    U4x2::ZERO
  );
  assert_eq!(
    Rounded::<U4x2, HalfEven>::from_sql(&Type::NUMERIC, &neg_small)
      .unwrap()
      .into_inner(),
    U4x2::ZERO
  );
  assert_db_err::<Rounded<U4x2, Up>>(&Type::NUMERIC, &neg_small, DbError::Negative);
  assert_db_err::<Rounded<U4x2, Floor>>(&Type::NUMERIC, &neg_small, DbError::Negative);
  assert_db_err::<Rounded<U4x2, Up05>>(&Type::NUMERIC, &neg_small, DbError::Negative);
  assert_db_err::<Rounded<U4x2, Down>>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1], 1, NUMERIC_NEG, 0),
    DbError::Negative,
  );

  // `Rounded<Scaled<Decimal>>`: preserves `dscale` when exact, uses `FRACTION` when rounded.
  type RS4x2 = Rounded<Scaled<D4x2>, HalfEven>;
  let exact_wide_dscale = build_pg_numeric(&[1, 2000], 0, NUMERIC_POS, 4); // 1.2000
  let decoded_exact = RS4x2::from_sql(&Type::NUMERIC, &exact_wide_dscale).unwrap();
  assert_eq!(decoded_exact.as_inner().value(), &dec!(1.20 as D4x2));
  assert_eq!(decoded_exact.as_inner().scale(), 4);

  let rounded_wire = build_pg_numeric(&[1, 2350], 0, NUMERIC_POS, 3); // 1.235 -> 1.24
  let decoded_rounded = RS4x2::from_sql(&Type::NUMERIC, &rounded_wire).unwrap();
  assert_eq!(decoded_rounded.as_inner().value(), &dec!(1.24 as D4x2));
  assert_eq!(decoded_rounded.as_inner().scale(), 2);

  round_trip(&decoded_exact, &Type::NUMERIC);
  assert_wrong_type_to_sql(&decoded_exact, &Type::INT4);
  assert_wrong_type_from_sql::<RS4x2>(&Type::INT4, &exact_wide_dscale);
}

/// A float is read by its shortest text: 0.01, whose nearest `f32` is below it and whose nearest
/// `f64` above it, stays 0.01 in both directions. Only `Rounded` reads a float, and nothing writes
/// one.
#[test]
fn rounded_reads_floats() {
  type Cents = Decimal<U10, U2>;
  type Unsigned = Decimal<U10, U2, u64>;

  let cent: Cents = "0.01".parse().unwrap();
  let real = [0x3c, 0x23, 0xd7, 0x0a];
  let double = [0x3f, 0x84, 0x7a, 0xe1, 0x47, 0xae, 0x14, 0x7b];
  for (ty, raw) in [(Type::FLOAT4, &real[..]), (Type::FLOAT8, &double[..])] {
    assert!(<Rounded<Cents, Up> as FromSql<'_>>::accepts(&ty));
    let up = Rounded::<Cents, Up>::from_sql(&ty, raw).unwrap();
    assert_eq!(up.into_inner(), cent);
    let down = Rounded::<Cents, Down>::from_sql(&ty, raw).unwrap();
    assert_eq!(down.into_inner(), cent);
    let scaled = Rounded::<Scaled<Cents>, Up>::from_sql(&ty, raw).unwrap();
    assert_eq!(scaled.to_string(), "0.01");
    assert_db_err::<Rounded<Cents, Up>>(&ty, &raw[1..], DbError::Malformed);

    assert_wrong_type_to_sql(&Rounded::<Cents, Up>::new(cent), &ty);
    assert_wrong_type_from_sql::<Cents>(&ty, raw);
    assert_wrong_type_from_sql::<Scaled<Cents>>(&ty, raw);
    assert_wrong_type_from_sql::<u31>(&ty, raw);
    assert_wrong_type_from_sql::<i31>(&ty, raw);
    assert_wrong_type_from_sql::<NonZeroU31>(&ty, raw);
  }

  for (float, error) in [
    (f64::NAN, DbError::NotANumber),
    (f64::NEG_INFINITY, DbError::Infinity),
    (1e10, DbError::OutOfRange),
  ] {
    let raw = float.to_be_bytes();
    assert_db_err::<Rounded<Cents, HalfEven>>(&Type::FLOAT8, &raw, error);
  }
  let below = (-0.01f64).to_be_bytes();
  assert_db_err::<Rounded<Unsigned, HalfEven>>(&Type::FLOAT8, &below, DbError::Negative);
}

/// A float of at most 16 bits is an `f32` or an `f64` on the wire, whichever the server asks for,
/// and the same number in both.
#[test]
fn floats_on_the_wire() {
  // 0.10009765625, and the smallest of the numbers above zero.
  let tenth = f16::from_bits(0x2e68);
  assert_eq!(round_trip(&tenth, &Type::FLOAT4), [0x3d, 0xcd, 0, 0]);
  assert_eq!(
    round_trip(&tenth, &Type::FLOAT8),
    [0x3f, 0xb9, 0xa0, 0, 0, 0, 0, 0]
  );
  let least = bf16::MIN_POSITIVE_SUBNORMAL;
  assert_eq!(round_trip(&least, &Type::FLOAT4), [0, 0x01, 0, 0]);
  assert_eq!(
    round_trip(&least, &Type::FLOAT8),
    [0x37, 0xa0, 0, 0, 0, 0, 0, 0]
  );
  assert_eq!(round_trip(&f8e4m3::MAX, &Type::FLOAT4), [0x43, 0xe0, 0, 0]);
  assert_eq!(round_trip(&f16::NEG_ZERO, &Type::FLOAT4), [0x80, 0, 0, 0]);
  assert_eq!(
    round_trip(&f16::NEG_INFINITY, &Type::FLOAT4),
    [0xff, 0x80, 0, 0]
  );
  let nan = encode(&f16::NAN, &Type::FLOAT4);
  assert_eq!(nan, [0x7f, 0xc0, 0, 0]);
  assert!(f16::from_sql(&Type::FLOAT4, &nan).unwrap().is_nan());
  let list = vec![Some(f16::ONE), None];
  round_trip(&list, &Type::FLOAT4_ARRAY);
  round_trip(&list, &Type::FLOAT8_ARRAY);

  for ty in [
    Type::NUMERIC,
    Type::INT4,
    Type::INT8,
    Type::TEXT,
    Type::BYTEA,
  ] {
    assert_wrong_type_to_sql(&tenth, &ty);
    assert_wrong_type_from_sql::<f16>(&ty, &[0x3d, 0xcd, 0, 0]);
  }

  // Rounded once, or an error.
  let above_a_middle = 1.0004882812509095f64.to_be_bytes();
  let read = f16::from_sql(&Type::FLOAT8, &above_a_middle).unwrap();
  assert_eq!(read.to_bits(), 0x3c01);
  let real = |value: f32| value.to_be_bytes();
  assert_db_err::<f8e4m3>(&Type::FLOAT4, &real(1000.0), DbError::OutOfRange);
  assert_db_err::<f8e4m3>(&Type::FLOAT4, &real(f32::INFINITY), DbError::Infinity);
  assert_db_err::<f6e2m3>(&Type::FLOAT4, &real(f32::NAN), DbError::NotANumber);
  assert_db_err::<f16>(&Type::FLOAT4, &real(1.0)[1..], DbError::Malformed);
  let double = 1e300f64.to_be_bytes();
  assert_db_err::<bf16>(&Type::FLOAT8, &double, DbError::OutOfRange);
}

/// The text of a float of any format, and no text for a NaN, of which nothing is written.
#[test]
fn texts_of_floats_on_the_wire() {
  let tenth: f128 = "0.1".parse().unwrap();
  assert_eq!(round_trip(&CanonicalText(tenth), &Type::TEXT), b"1e-1");
  let tenth: f16 = "0.1".parse().unwrap();
  assert_eq!(round_trip(&CanonicalText(tenth), &Type::VARCHAR), b"1e-1");
  assert_db_err::<CanonicalText<f16>>(&Type::TEXT, b"0.1", DbError::NotCanonical);
  assert_db_err::<CanonicalText<f16>>(&Type::TEXT, b"NaN", DbError::NotANumber);

  let mut out = BytesMut::new();
  let nan = CanonicalText(f128::NAN).to_sql_checked(&Type::TEXT, &mut out);
  let Err(error) = nan else {
    panic!("a NaN has no text");
  };
  assert_eq!(DbError::find(&*error), Some(DbError::NotANumber));
  assert!(out.is_empty());
}

/// The forms of `karat::db` on the wire, and the types that they take and refuse.
#[test]
fn stored_forms_on_the_wire() {
  type Price = Decimal<U12, U8>;
  type Small = Decimal<U10, U8>;

  let price: Price = "64250.5".parse().unwrap();
  let stored = OrderedBytes(price);
  let bytes = round_trip(&stored, &Type::BYTEA);
  assert_eq!(
    bytes,
    [
      0x00, 0x08, 0x80, 0x00, 0x00, 0x05, 0xd7, 0xf2, 0xd2, 0xaa, 0x80
    ]
  );
  for ty in [Type::TEXT, Type::NUMERIC, Type::INT8] {
    assert_wrong_type_to_sql(&stored, &ty);
    assert_wrong_type_from_sql::<OrderedBytes<Price>>(&ty, &bytes);
  }
  assert_db_err::<OrderedBytes<Price>>(&Type::BYTEA, &bytes[1..], DbError::Length);

  let stored = CanonicalText(price);
  assert_eq!(round_trip(&stored, &Type::TEXT), b"64250.5");
  assert_eq!(round_trip(&stored, &Type::VARCHAR), b"64250.5");
  // A `char(n)` pads what it stores.
  for ty in [Type::BPCHAR, Type::BYTEA, Type::NUMERIC] {
    assert_wrong_type_to_sql(&stored, &ty);
    assert_wrong_type_from_sql::<CanonicalText<Price>>(&ty, b"64250.5");
  }
  assert_db_err::<CanonicalText<Price>>(&Type::TEXT, b"64250.50", DbError::NotCanonical);
  assert_db_err::<CanonicalText<Price>>(&Type::TEXT, &[0xff], DbError::Malformed);

  let small: Small = "64250.5".parse().unwrap();
  let stored = Coefficient(small);
  let bytes = round_trip(&stored, &Type::INT8);
  assert_eq!(bytes, [0x00, 0x00, 0x05, 0xd7, 0xf2, 0xd2, 0xaa, 0x80]);
  for ty in [Type::INT2, Type::INT4, Type::NUMERIC] {
    assert!(<Coefficient<Small> as FromSql<'_>>::accepts(&ty));
    assert!(!<Coefficient<Small> as ToSql>::accepts(&ty));
  }
  for ty in [Type::FLOAT8, Type::TEXT, Type::BYTEA] {
    assert_wrong_type_to_sql(&stored, &ty);
    assert_wrong_type_from_sql::<Coefficient<Small>>(&ty, &bytes);
  }
  assert_db_err::<Coefficient<Small>>(&Type::INT8, &bytes[1..], DbError::Malformed);
  let whole = build_pg_numeric(&[12], 0, NUMERIC_POS, 0);
  let read = Coefficient::<Small>::from_sql(&Type::NUMERIC, &whole).unwrap();
  assert_eq!(read.into_inner().to_string(), "0.00000012");
  let amount = build_pg_numeric(&[12], 0, NUMERIC_POS, 8);
  assert_db_err::<Coefficient<Small>>(&Type::NUMERIC, &amount, DbError::UnexpectedType);
}

#[test]
fn fixed_bytes_hash_and_bits_bytea() {
  let addr: Address = h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
  let raw_addr = addr.to_be_bytes();
  assert_eq!(round_trip(&addr, &Type::BYTEA), raw_addr);
  assert_eq!(round_trip(addr.as_fixed_bytes(), &Type::BYTEA), raw_addr);

  let pk: Pubkey = h!("0x0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20");
  let raw_pk = pk.to_be_bytes();
  let b256_bytes = B256::from_be_bytes(raw_pk);
  let b256_u8 = FixedBytes::<U256, [u8; 32]>::from_be_bytes(raw_pk);
  let b256_u128 = FixedBytes::<U256, [u128; 2]>::from_be_bytes(raw_pk);
  let bits256 = b256::from_uint(u256::from_be_bytes(raw_pk));

  // Cross-family and cross-storage byte-for-byte BYTEA identity.
  assert_eq!(round_trip(&pk, &Type::BYTEA), raw_pk);
  assert_eq!(round_trip(&b256_bytes, &Type::BYTEA), raw_pk);
  assert_eq!(round_trip(&b256_u8, &Type::BYTEA), raw_pk);
  assert_eq!(round_trip(&b256_u128, &Type::BYTEA), raw_pk);
  assert_eq!(round_trip(&bits256, &Type::BYTEA), raw_pk);

  // Zero-bit types emit and accept 0-byte BYTEA.
  assert!(round_trip(&FixedBytes::<U0>::ZERO, &Type::BYTEA).is_empty());
  assert!(round_trip(&FixedHash::<U0>::ZERO, &Type::BYTEA).is_empty());
  assert!(round_trip(&b0::ZERO, &Type::BYTEA).is_empty());
  assert!(round_trip(&FixedBits::<U0, u8>::ZERO, &Type::BYTEA).is_empty());
  assert_db_err::<FixedBytes<U0>>(&Type::BYTEA, &[0x00], DbError::Length);
  assert_db_err::<FixedHash<U0>>(&Type::BYTEA, &[0x00], DbError::Length);
  assert_db_err::<b0>(&Type::BYTEA, &[0x00], DbError::Length);

  // Partial-byte widths: exact big-endian bytes and unused high-bit validation.
  let fb1 = FixedBytes::<U1>::try_from_slice(&[0x01]).unwrap();
  let fh1 = H1::from_fixed_bytes(fb1);
  let bits1 = b1::from_uint(u1::ONE);
  assert_eq!(round_trip(&fb1, &Type::BYTEA), [0x01]);
  assert_eq!(round_trip(&fh1, &Type::BYTEA), [0x01]);
  assert_eq!(round_trip(&bits1, &Type::BYTEA), [0x01]);
  assert_db_err::<FixedBytes<U1>>(&Type::BYTEA, &[0x02], DbError::OutOfRange);
  assert_db_err::<H1>(&Type::BYTEA, &[0x02], DbError::OutOfRange);
  assert_db_err::<b1>(&Type::BYTEA, &[0x02], DbError::OutOfRange);

  let fb12: FixedBytes<U12> = "0x0abc".parse().unwrap();
  let fh12 = FixedHash::<U12>::from_fixed_bytes(fb12);
  let bits12 = FixedBits::<U12>::from_uint(Uint::<U12>::new(0x0abc));
  assert_eq!(round_trip(&fb12, &Type::BYTEA), [0x0a, 0xbc]);
  assert_eq!(round_trip(&fh12, &Type::BYTEA), [0x0a, 0xbc]);
  assert_eq!(round_trip(&bits12, &Type::BYTEA), [0x0a, 0xbc]);
  assert_db_err::<FixedBytes<U12>>(&Type::BYTEA, &[0x1a, 0xbc], DbError::OutOfRange);
  assert_db_err::<FixedHash<U12>>(&Type::BYTEA, &[0x1a, 0xbc], DbError::OutOfRange);
  assert_db_err::<FixedBits<U12>>(&Type::BYTEA, &[0x1a, 0xbc], DbError::OutOfRange);
  assert_db_err::<FixedBits<U12>>(&Type::BYTEA, &[0x0a], DbError::Length);

  // Partial multi-word width (`U197`: 25 bytes, top 3 bits must be zero).
  let mut bytes_197 = [0xa5u8; 25];
  bytes_197[0] = 0x1f;
  let fb197 = FixedBytes::<U197, [u64; 4]>::try_from_slice(&bytes_197).unwrap();
  assert_eq!(round_trip(&fb197, &Type::BYTEA), bytes_197);
  bytes_197[0] = 0x20;
  assert_db_err::<FixedBytes<U197, [u64; 4]>>(&Type::BYTEA, &bytes_197, DbError::OutOfRange);

  // Wide `> 256` B streaming path (4096 bits = 512 bytes).
  let wide_be: Vec<u8> = (0..512u32)
    .map(|i| (i as u8).wrapping_mul(37).wrapping_add(11))
    .collect();
  let fb4096 = FixedBytes::<U4096>::try_from_slice(&wide_be).unwrap();
  let fh4096 = FixedHash::<U4096>::from_fixed_bytes(fb4096);
  let bits4096 = b4096::from_uint(u4096::checked_from_be_slice(&wide_be).unwrap());
  assert_eq!(round_trip(&fb4096, &Type::BYTEA), wide_be);
  assert_eq!(round_trip(&fh4096, &Type::BYTEA), wide_be);
  assert_eq!(round_trip(&bits4096, &Type::BYTEA), wide_be);
  assert_db_err::<FixedBytes<U4096>>(&Type::BYTEA, &wide_be[..511], DbError::Length);
  assert_db_err::<FixedHash<U4096>>(&Type::BYTEA, &wide_be[..511], DbError::Length);
  assert_db_err::<b4096>(&Type::BYTEA, &wide_be[..511], DbError::Length);

  // Wrong types rejected.
  for bad_ty in [Type::TEXT, Type::NUMERIC] {
    assert_wrong_type_to_sql(&b256_bytes, &bad_ty);
    assert_wrong_type_from_sql::<B256>(&bad_ty, &raw_pk);
    assert_wrong_type_to_sql(&pk, &bad_ty);
    assert_wrong_type_from_sql::<H256>(&bad_ty, &raw_pk);
    assert_wrong_type_to_sql(&bits256, &bad_ty);
    assert_wrong_type_from_sql::<b256>(&bad_ty, &raw_pk);
  }
}

#[test]
fn integers_accepts_and_round_trips() {
  fn check_accepts<T: ToSql + for<'a> FromSql<'a>>(int2: bool, int4: bool, int8: bool) {
    assert_eq!(<T as ToSql>::accepts(&Type::INT2), int2);
    assert_eq!(<T as ToSql>::accepts(&Type::INT4), int4);
    assert_eq!(<T as ToSql>::accepts(&Type::INT8), int8);
    assert!(<T as ToSql>::accepts(&Type::NUMERIC));
    assert!(!<T as ToSql>::accepts(&Type::TEXT));
    assert!(!<T as ToSql>::accepts(&Type::BYTEA));

    assert!(<T as FromSql<'_>>::accepts(&Type::INT2));
    assert!(<T as FromSql<'_>>::accepts(&Type::INT4));
    assert!(<T as FromSql<'_>>::accepts(&Type::INT8));
    assert!(<T as FromSql<'_>>::accepts(&Type::NUMERIC));
    assert!(!<T as FromSql<'_>>::accepts(&Type::TEXT));
    assert!(!<T as FromSql<'_>>::accepts(&Type::BYTEA));
  }

  // Exact lossless `ToSql::accepts` width thresholds.
  check_accepts::<u0>(true, true, true);
  check_accepts::<u1>(true, true, true);
  check_accepts::<u15>(true, true, true);
  check_accepts::<NonZeroU1>(true, true, true);
  check_accepts::<NonZeroU15>(true, true, true);
  check_accepts::<Uint<U16>>(false, true, true);
  check_accepts::<u31>(false, true, true);
  check_accepts::<NonZeroUint<U16>>(false, true, true);
  check_accepts::<NonZeroU31>(false, true, true);
  check_accepts::<Uint<U32>>(false, false, true);
  check_accepts::<u63>(false, false, true);
  check_accepts::<NonZeroUint<U32>>(false, false, true);
  check_accepts::<NonZeroU63>(false, false, true);
  check_accepts::<Uint<U64>>(false, false, false);
  check_accepts::<Uint<U128>>(false, false, false);
  check_accepts::<u256>(false, false, false);
  check_accepts::<u4096>(false, false, false);
  check_accepts::<NonZeroUint<U64>>(false, false, false);
  check_accepts::<NonZeroU256>(false, false, false);

  check_accepts::<i0>(true, true, true);
  check_accepts::<i1>(true, true, true);
  check_accepts::<i15>(true, true, true);
  check_accepts::<Int<U16>>(true, true, true);
  check_accepts::<NonZeroI1>(true, true, true);
  check_accepts::<NonZeroI15>(true, true, true);
  check_accepts::<NonZeroInt<U16>>(true, true, true);
  check_accepts::<i17>(false, true, true);
  check_accepts::<i31>(false, true, true);
  check_accepts::<Int<U32>>(false, true, true);
  check_accepts::<NonZeroI17>(false, true, true);
  check_accepts::<NonZeroI31>(false, true, true);
  check_accepts::<NonZeroInt<U32>>(false, true, true);
  check_accepts::<i33>(false, false, true);
  check_accepts::<i63>(false, false, true);
  check_accepts::<Int<U64>>(false, false, true);
  check_accepts::<NonZeroI33>(false, false, true);
  check_accepts::<NonZeroI63>(false, false, true);
  check_accepts::<NonZeroInt<U64>>(false, false, true);
  check_accepts::<i65>(false, false, false);
  check_accepts::<Int<U128>>(false, false, false);
  check_accepts::<i256>(false, false, false);
  check_accepts::<i4096>(false, false, false);
  check_accepts::<NonZeroI65>(false, false, false);
  check_accepts::<NonZeroI256>(false, false, false);

  // Exact big-endian INT2/INT4/INT8 encoding across signed/unsigned, zero-bit, and array storage.
  assert_eq!(round_trip(&u0::ZERO, &Type::INT2), 0i16.to_be_bytes());
  assert_eq!(round_trip(&i0::ZERO, &Type::INT2), 0i16.to_be_bytes());
  assert_eq!(round_trip(&u0::ZERO, &Type::NUMERIC), [0; 8]);
  assert_eq!(round_trip(&i0::ZERO, &Type::NUMERIC), [0; 8]);
  assert_eq!(round_trip(&u15::MAX, &Type::INT2), i16::MAX.to_be_bytes());
  assert_eq!(round_trip(&u31::MAX, &Type::INT4), i32::MAX.to_be_bytes());
  assert_eq!(round_trip(&u63::MAX, &Type::INT8), i64::MAX.to_be_bytes());
  assert_eq!(round_trip(&i1::MIN, &Type::INT2), (-1i16).to_be_bytes());
  assert_eq!(round_trip(&i7::new(-1), &Type::INT2), (-1i16).to_be_bytes());
  assert_eq!(round_trip(&i7::MIN, &Type::INT4), (-64i32).to_be_bytes());
  assert_eq!(
    round_trip(&Int::<U16>::MIN, &Type::INT2),
    i16::MIN.to_be_bytes()
  );
  assert_eq!(
    round_trip(&Int::<U32>::MIN, &Type::INT4),
    i32::MIN.to_be_bytes()
  );
  assert_eq!(
    round_trip(&Int::<U64>::MIN, &Type::INT8),
    i64::MIN.to_be_bytes()
  );

  // Non-native limb-array signed integer sign-extends cleanly into INT2/INT4/INT8.
  let neg_arr: Int<U12, [u64; 1]> = "-1".parse().unwrap();
  assert_eq!(round_trip(&neg_arr, &Type::INT2), (-1i16).to_be_bytes());
  assert_eq!(round_trip(&neg_arr, &Type::INT4), (-1i32).to_be_bytes());
  assert_eq!(round_trip(&neg_arr, &Type::INT8), (-1i64).to_be_bytes());

  // Exact 256-bit NUMERIC wire vector (verified against PostgreSQL / independent big-int codec).
  let oracle_u256 = u256::from_limbs([
    0xa8ec_9234_4438_aaf4,
    0x9819_ebdb_d1fa_aab1,
    0x573b_1a70_64c1_9c1a,
    0xc85e_f7d7_9691_fe79,
  ]);
  assert_eq!(
    round_trip(&oracle_u256, &Type::NUMERIC),
    [
      0x00, 0x14, 0x00, 0x13, 0x00, 0x00, 0x00, 0x00, 0x00, 0x09, 0x02, 0x76, 0x0e, 0x36, 0x20,
      0xf1, 0x15, 0xa2, 0x1c, 0x3b, 0x02, 0x97, 0x09, 0xbc, 0x11, 0xe6, 0x0b, 0x3e, 0x10, 0xd1,
      0x0d, 0x69, 0x00, 0xd1, 0x23, 0x40, 0x0d, 0xef, 0x1c, 0x45, 0x09, 0x1a, 0x14, 0x79, 0x00,
      0xf0, 0x12, 0xf4,
    ]
  );

  // Exact u128::MAX and i128::MIN NUMERIC wire vectors.
  assert_eq!(
    round_trip(&Uint::<U128>::MAX, &Type::NUMERIC),
    [
      0x00, 0x0a, 0x00, 0x09, 0x00, 0x00, 0x00, 0x00, 0x01, 0x54, 0x0b, 0x07, 0x1a, 0x24, 0x03,
      0xaa, 0x12, 0x1a, 0x18, 0xc1, 0x11, 0xff, 0x10, 0xdd, 0x1a, 0xa5, 0x05, 0xaf,
    ]
  );
  assert_eq!(
    round_trip(&Int::<U128>::MIN, &Type::NUMERIC),
    [
      0x00, 0x0a, 0x00, 0x09, 0x40, 0x00, 0x00, 0x00, 0x00, 0xaa, 0x05, 0x83, 0x20, 0x9a, 0x01,
      0xd5, 0x09, 0x0d, 0x0c, 0x60, 0x1c, 0x87, 0x1b, 0xf6, 0x20, 0xda, 0x16, 0x60,
    ]
  );

  // Wide stack-codec boundary (256-bit and 4096-bit) and `> 4096`-bit heap fallback (`U8192`).
  round_trip(&u256::MAX, &Type::NUMERIC);
  round_trip(&i256::MIN, &Type::NUMERIC);
  round_trip(&i256::MAX, &Type::NUMERIC);
  round_trip(&u4096::MAX, &Type::NUMERIC);
  round_trip(&i4096::MIN, &Type::NUMERIC);
  round_trip(&i4096::MAX, &Type::NUMERIC);
  round_trip(&Uint::<U8192>::MAX, &Type::NUMERIC);
  round_trip(&Int::<U8192>::MIN, &Type::NUMERIC);
  round_trip(&Int::<U8192>::MAX, &Type::NUMERIC);

  // Non-zero round-trips across INT2/INT4/INT8/NUMERIC.
  let nzu7 = NonZeroU7::new(u7::new(42)).unwrap();
  let nzi7 = NonZeroI7::new(i7::new(-5)).unwrap();
  let nzu256 = NonZeroU256::new(oracle_u256).unwrap();
  let nzi256 = NonZeroI256::new(i256::MIN).unwrap();
  assert_eq!(round_trip(&nzu7, &Type::INT2), 42i16.to_be_bytes());
  assert_eq!(round_trip(&nzi7, &Type::INT4), (-5i32).to_be_bytes());
  round_trip(&nzu7, &Type::NUMERIC);
  round_trip(&nzi7, &Type::NUMERIC);
  round_trip(&nzu256, &Type::NUMERIC);
  round_trip(&nzi256, &Type::NUMERIC);

  // Polymorphic `FromSql`: decode INT2/INT4/INT8 into wide integers, and NUMERIC into narrow ones.
  assert_eq!(
    u256::from_sql(&Type::INT2, &1234i16.to_be_bytes()).unwrap(),
    u256::from(1234u64)
  );
  assert_eq!(
    i256::from_sql(&Type::INT4, &(-999_999i32).to_be_bytes()).unwrap(),
    i256::from(-999_999i64)
  );
  assert_eq!(
    u4096::from_sql(&Type::INT8, &i64::MAX.to_be_bytes()).unwrap(),
    u4096::from(i64::MAX as u64)
  );
  assert_eq!(
    i4096::from_sql(&Type::INT8, &i64::MIN.to_be_bytes()).unwrap(),
    i4096::from(i64::MIN)
  );
  assert_eq!(
    NonZeroU256::from_sql(&Type::INT8, &77i64.to_be_bytes()).unwrap(),
    NonZeroU256::new(u256::from(77u64)).unwrap()
  );
  assert_eq!(
    NonZeroI256::from_sql(&Type::INT2, &(-1i16).to_be_bytes()).unwrap(),
    NonZeroI256::new(i256::from(-1i64)).unwrap()
  );
  assert_eq!(
    i1::from_sql(&Type::NUMERIC, &build_pg_numeric(&[1], 0, NUMERIC_NEG, 0)).unwrap(),
    i1::MIN
  );
  assert_eq!(
    i7::from_sql(&Type::NUMERIC, &build_pg_numeric(&[64], 0, NUMERIC_NEG, 0)).unwrap(),
    i7::MIN
  );

  // Error checks on integer decoding and `ToSql` width enforcement.
  assert_db_err::<u7>(&Type::INT2, &[0x00], DbError::Malformed);
  assert_db_err::<i7>(&Type::INT4, &[0x00; 3], DbError::Malformed);
  assert_db_err::<u256>(&Type::INT8, &[0x00; 7], DbError::Malformed);

  assert_db_err::<u7>(&Type::INT2, &(-1i16).to_be_bytes(), DbError::Negative);
  assert_db_err::<u256>(&Type::INT8, &i64::MIN.to_be_bytes(), DbError::Negative);
  assert_db_err::<u256>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1], 0, NUMERIC_NEG, 0),
    DbError::Negative,
  );
  assert_db_err::<NonZeroU7>(&Type::INT2, &(-1i16).to_be_bytes(), DbError::Negative);

  // Zero rejection on non-zero types (including `U0` and non-canonical `-0`).
  assert_db_err::<NonZeroU7>(&Type::INT2, &0i16.to_be_bytes(), DbError::Zero);
  assert_db_err::<NonZeroI7>(&Type::INT4, &0i32.to_be_bytes(), DbError::Zero);
  assert_db_err::<NonZeroU256>(
    &Type::NUMERIC,
    &build_pg_numeric(&[], 0, NUMERIC_NEG, 0),
    DbError::Zero,
  );
  assert_db_err::<NonZeroI256>(
    &Type::NUMERIC,
    &build_pg_numeric(&[0, 0], 1, NUMERIC_POS, 0),
    DbError::Zero,
  );
  assert_db_err::<NonZeroUint<U0>>(
    &Type::NUMERIC,
    &build_pg_numeric(&[], 0, NUMERIC_POS, 0),
    DbError::Zero,
  );
  assert_db_err::<NonZeroInt<U0>>(&Type::INT2, &0i16.to_be_bytes(), DbError::Zero);

  // Non-zero fractional digits fail with `Inexact` on all integer types, including `u0`/`i0`.
  let one_and_half = build_pg_numeric(&[1, 5000], 0, NUMERIC_POS, 1);
  assert_db_err::<u0>(&Type::NUMERIC, &one_and_half, DbError::Inexact);
  assert_db_err::<i0>(&Type::NUMERIC, &one_and_half, DbError::Inexact);
  assert_db_err::<i1>(&Type::NUMERIC, &one_and_half, DbError::Inexact);
  assert_db_err::<u256>(&Type::NUMERIC, &one_and_half, DbError::Inexact);
  assert_db_err::<i256>(&Type::NUMERIC, &one_and_half, DbError::Inexact);

  // Range overflow checks.
  assert_db_err::<u0>(&Type::INT2, &1i16.to_be_bytes(), DbError::OutOfRange);
  assert_db_err::<i0>(&Type::INT2, &1i16.to_be_bytes(), DbError::OutOfRange);
  assert_db_err::<i0>(&Type::INT2, &(-1i16).to_be_bytes(), DbError::OutOfRange);
  assert_db_err::<i1>(&Type::INT2, &1i16.to_be_bytes(), DbError::OutOfRange);
  assert_db_err::<i1>(&Type::INT2, &(-2i16).to_be_bytes(), DbError::OutOfRange);
  assert_db_err::<i1>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1], 0, NUMERIC_POS, 0),
    DbError::OutOfRange,
  );
  assert_db_err::<i1>(
    &Type::NUMERIC,
    &build_pg_numeric(&[2], 0, NUMERIC_NEG, 0),
    DbError::OutOfRange,
  );
  assert_db_err::<u7>(&Type::INT2, &128i16.to_be_bytes(), DbError::OutOfRange);
  assert_db_err::<i7>(&Type::INT2, &64i16.to_be_bytes(), DbError::OutOfRange);
  assert_db_err::<i7>(&Type::INT2, &(-65i16).to_be_bytes(), DbError::OutOfRange);
  assert_db_err::<i7>(
    &Type::NUMERIC,
    &build_pg_numeric(&[65], 0, NUMERIC_NEG, 0),
    DbError::OutOfRange,
  );
  assert_db_err::<u4096>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1], 310, NUMERIC_POS, 0),
    DbError::OutOfRange,
  );
  assert_db_err::<i4096>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1], i16::MAX, NUMERIC_NEG, 0),
    DbError::OutOfRange,
  );

  // Reject lossy `ToSql` integer column bindings with `WrongType`.
  assert_wrong_type_to_sql(&Uint::<U16>::MAX, &Type::INT2);
  assert_wrong_type_to_sql(&Uint::<U32>::MAX, &Type::INT4);
  assert_wrong_type_to_sql(&Uint::<U64>::MAX, &Type::INT8);
  assert_wrong_type_to_sql(&i17::MAX, &Type::INT2);
  assert_wrong_type_to_sql(&i33::MAX, &Type::INT4);
  assert_wrong_type_to_sql(&i65::MAX, &Type::INT8);
}

/// A type that a server receives in the text format.
#[derive(Debug)]
struct Texted;

impl ToSql for Texted {
  fn to_sql(
    &self,
    _: &Type,
    out: &mut BytesMut,
  ) -> Result<IsNull, Box<dyn core::error::Error + Sync + Send>> {
    out.extend_from_slice(b"text");
    Ok(IsNull::No)
  }

  fn accepts(_: &Type) -> bool {
    true
  }

  fn encode_format(&self, _: &Type) -> Format {
    Format::Text
  }

  ::postgres_types::to_sql_checked!();
}

#[test]
fn wrappers_arrays_nulls_and_generics() {
  // `Wrapping` and `Saturating` delegate transparently.
  let wu7 = Wrapping(u7::new(77));
  let si7 = Saturating(i7::new(-33));
  let wu256 = Wrapping(u256::from(123_456_789u64));
  let si256 = Saturating(i256::from(-123_456_789i64));

  assert_eq!(round_trip(&wu7, &Type::INT2), encode(&wu7.0, &Type::INT2));
  assert_eq!(round_trip(&si7, &Type::INT4), encode(&si7.0, &Type::INT4));
  assert_eq!(
    round_trip(&wu256, &Type::NUMERIC),
    encode(&wu256.0, &Type::NUMERIC)
  );
  assert_eq!(
    round_trip(&si256, &Type::NUMERIC),
    encode(&si256.0, &Type::NUMERIC)
  );
  assert_wrong_type_to_sql(&wu256, &Type::INT8);
  assert_wrong_type_from_sql::<Saturating<i7>>(&Type::TEXT, &[]);

  // The format too, that of a type that writes text among them.
  assert!(matches!(wu7.encode_format(&Type::INT2), Format::Binary));
  assert!(matches!(
    Wrapping(Texted).encode_format(&Type::TEXT),
    Format::Text
  ));
  assert!(matches!(
    Saturating(Texted).encode_format(&Type::TEXT),
    Format::Text
  ));

  // PostgreSQL array round-trips via `postgres-types`'s blanket `Vec<T>` impls.
  type D10x2 = Decimal<U10, U2>;
  let dec_arr = vec![
    dec!(0.00 as D10x2),
    dec!(12.34 as D10x2),
    dec!(-99.99 as D10x2),
  ];
  round_trip(&dec_arr, &Type::NUMERIC_ARRAY);

  let hash_arr = vec![H256::ZERO, H256::repeat_byte(0xab)];
  round_trip(&hash_arr, &Type::BYTEA_ARRAY);

  let u256_arr = vec![u256::ZERO, u256::ONE, u256::MAX];
  round_trip(&u256_arr, &Type::NUMERIC_ARRAY);

  let i16_arr = vec![Int::<U16>::MIN, Int::<U16>::ZERO, Int::<U16>::MAX];
  round_trip(&i16_arr, &Type::INT2_ARRAY);

  let wrap_arr = vec![Wrapping(u7::ZERO), Wrapping(u7::MAX)];
  round_trip(&wrap_arr, &Type::INT2_ARRAY);

  // `Option<T>` and SQL NULL handling.
  let mut out = BytesMut::new();
  let none_dec: Option<D10x2> = None;
  let null_res = none_dec.to_sql_checked(&Type::NUMERIC, &mut out).unwrap();
  assert!(matches!(null_res, IsNull::Yes));
  assert!(out.is_empty());
  assert_eq!(
    Option::<D10x2>::from_sql_nullable(&Type::NUMERIC, None).unwrap(),
    None
  );
  let was_null_dec = D10x2::from_sql_nullable(&Type::NUMERIC, None).unwrap_err();
  assert!(was_null_dec.is::<WasNull>());
  let was_null_wrap = Wrapping::<u7>::from_sql_nullable(&Type::INT2, None).unwrap_err();
  assert!(was_null_wrap.is::<WasNull>());

  // Minimal generic bounds: `Rounded::to_sql` does NOT require `P: RoundingPolicy`.
  fn generic_decimal<I, F, R>(val: &Decimal<I, F, R>) -> Decimal<I, F, R>
  where
    R: Storage,
    (I, F): Layout<R>,
  {
    let raw = encode(val, &Type::NUMERIC);
    Decimal::from_sql(&Type::NUMERIC, &raw).unwrap()
  }

  fn generic_rounded_encode<I, F, R, P>(val: &Rounded<Decimal<I, F, R>, P>) -> Vec<u8>
  where
    R: Storage,
    (I, F): Layout<R>,
  {
    encode(val, &Type::NUMERIC)
  }

  fn generic_bytes<B, R>(val: &FixedBytes<B, R>) -> FixedBytes<B, R>
  where
    B: FitsBytes<R>,
    R: BytesRepr,
  {
    let raw = encode(val, &Type::BYTEA);
    FixedBytes::from_sql(&Type::BYTEA, &raw).unwrap()
  }

  fn generic_uint<B, R>(val: &Uint<B, R>) -> Uint<B, R>
  where
    B: FitsBits<R>,
    R: UintRepr,
  {
    let raw = encode(val, &Type::NUMERIC);
    Uint::from_sql(&Type::NUMERIC, &raw).unwrap()
  }

  struct NonPolicy;
  let d = dec!(123.45 as D10x2);
  assert_eq!(generic_decimal(&d), d);
  let r = Rounded::<D10x2, NonPolicy>::new(d);
  assert_eq!(generic_rounded_encode(&r), encode(&d, &Type::NUMERIC));
  let b = B160::repeat_byte(0x42);
  assert_eq!(generic_bytes(&b), b);
  let x = u7::new(77);
  assert_eq!(generic_uint(&x), x);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_storages_postgres_types() {
  use std::rc::Rc;

  use karat::{traits::FixedNonZero, typenum::U320};

  type BoxU256 = Uint<U256, Box<[u64; 4]>>;
  type RcI256 = Int<U256, Rc<[u64; 4]>>;
  type BoxNzU256 = NonZeroUint<U256, Box<[u64; 4]>>;
  type RcNzI256 = NonZeroInt<U256, Rc<[u64; 4]>>;
  type BoxFb256 = FixedBits<U256, Box<[u64; 4]>>;
  type BoxFby256 = FixedBytes<U256, Box<[u64; 4]>>;
  type RcFh256 = FixedHash<U256, Rc<[u64; 4]>>;
  type BoxDec = Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>;
  type RcDec = Decimal<U60, U18, Uint<U320, Rc<[u64; 5]>>>;

  let inline_u = u256::from(0xdead_beef_cafe_babeu64);
  let inline_i = i256::from(-0x1234_5678_9abc_def0i64);
  let inline_fb = b256::from_uint(inline_u);
  let inline_fby = B256::repeat_byte(0xab);
  let inline_fh = H256::from_fixed_bytes(inline_fby);
  let inline_d: Decimal<U60, U18, u320> = "1234567890.000000000000000001".parse().unwrap();

  let u_wire = encode(&inline_u, &Type::NUMERIC);
  let i_wire = encode(&inline_i, &Type::NUMERIC);
  let fb_wire = encode(&inline_fb, &Type::BYTEA);
  let fby_wire = encode(&inline_fby, &Type::BYTEA);
  let fh_wire = encode(&inline_fh, &Type::BYTEA);
  assert_eq!(fby_wire, fh_wire);
  let d_wire = encode(&inline_d, &Type::NUMERIC);

  let box_u = BoxU256::from_sql(&Type::NUMERIC, &u_wire).unwrap();
  assert_eq!(round_trip(&box_u, &Type::NUMERIC), u_wire);

  let rc_i = RcI256::from_sql(&Type::NUMERIC, &i_wire).unwrap();
  assert_eq!(round_trip(&rc_i, &Type::NUMERIC), i_wire);

  let box_nzu = BoxNzU256::new(box_u.clone()).unwrap();
  assert_eq!(round_trip(&box_nzu, &Type::NUMERIC), u_wire);
  assert_db_err::<BoxNzU256>(
    &Type::NUMERIC,
    &build_pg_numeric(&[], 0, NUMERIC_POS, 0),
    DbError::Zero,
  );

  let rc_nzi = RcNzI256::new(rc_i.clone()).unwrap();
  assert_eq!(round_trip(&rc_nzi, &Type::NUMERIC), i_wire);
  assert_db_err::<RcNzI256>(&Type::INT8, &0i64.to_be_bytes(), DbError::Zero);

  let box_fb = BoxFb256::from_sql(&Type::BYTEA, &fb_wire).unwrap();
  assert_eq!(round_trip(&box_fb, &Type::BYTEA), fb_wire);

  let box_fby = BoxFby256::from_sql(&Type::BYTEA, &fby_wire).unwrap();
  assert_eq!(round_trip(&box_fby, &Type::BYTEA), fby_wire);

  let rc_fh = RcFh256::from_sql(&Type::BYTEA, &fh_wire).unwrap();
  assert_eq!(round_trip(&rc_fh, &Type::BYTEA), fh_wire);

  let box_dec = BoxDec::from_inline(inline_d);
  let rc_dec = RcDec::from_inline(inline_d);
  assert_eq!(round_trip(&box_dec, &Type::NUMERIC), d_wire);
  assert_eq!(round_trip(&rc_dec, &Type::NUMERIC), d_wire);
  assert_db_err::<BoxDec>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1], 16, NUMERIC_POS, 0),
    DbError::OutOfRange,
  );

  let box_scaled = Scaled::new(box_dec.clone(), 20);
  let scaled_wire = round_trip(&box_scaled, &Type::NUMERIC);
  assert_eq!(
    Scaled::<BoxDec>::from_sql(&Type::NUMERIC, &scaled_wire)
      .unwrap()
      .scale(),
    20
  );

  let rc_rounded = Rounded::<RcDec, HalfEven>::new(rc_dec);
  assert_eq!(round_trip(&rc_rounded, &Type::NUMERIC), d_wire);
  assert_eq!(round_trip(&Wrapping(box_u.clone()), &Type::NUMERIC), u_wire);
  assert_eq!(round_trip(&Saturating(rc_i), &Type::NUMERIC), i_wire);

  // `Box` storage is `Sync`, so `Vec<BoxDec>` round-trips over `NUMERIC_ARRAY`.
  let box_arr = vec![box_dec];
  round_trip(&box_arr, &Type::NUMERIC_ARRAY);

  #[cfg(target_has_atomic = "ptr")]
  {
    use std::sync::Arc;

    type ArcU256 = Uint<U256, Arc<[u64; 4]>>;
    type ArcFh160 = FixedHash<karat::typenum::U160, Arc<[u8; 20]>>;
    type ArcDec = Decimal<U60, U18, Uint<U320, Arc<[u64; 5]>>>;

    let arc_u = ArcU256::from_sql(&Type::NUMERIC, &u_wire).unwrap();
    assert_eq!(round_trip(&arc_u, &Type::NUMERIC), u_wire);

    let addr: Address = h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
    let addr_wire = encode(&addr, &Type::BYTEA);
    let arc_addr = ArcFh160::from_sql(&Type::BYTEA, &addr_wire).unwrap();
    assert_eq!(round_trip(&arc_addr, &Type::BYTEA), addr_wire);

    let arc_dec = ArcDec::from_inline(inline_d);
    assert_eq!(round_trip(&arc_dec, &Type::NUMERIC), d_wire);
    let arc_u_arr = vec![arc_u];
    let arc_dec_arr = vec![arc_dec];
    round_trip(&arc_u_arr, &Type::NUMERIC_ARRAY);
    round_trip(&arc_dec_arr, &Type::NUMERIC_ARRAY);
  }
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_storages_postgres_types() {
  use karat::{
    traits::FixedNonZero,
    typenum::{U160, U320},
  };

  type TriU256 = Uint<U256, triomphe::Arc<[u64; 4]>>;
  type TriNzU256 = NonZeroUint<U256, triomphe::Arc<[u64; 4]>>;
  type TriFh160 = FixedHash<U160, triomphe::Arc<[u8; 20]>>;
  type TriDec = Decimal<U60, U18, Uint<U320, triomphe::Arc<[u64; 5]>>>;

  let inline_u = u256::from(987_654_321u64);
  let u_wire = encode(&inline_u, &Type::NUMERIC);
  let tri_u = TriU256::from_sql(&Type::NUMERIC, &u_wire).unwrap();
  assert_eq!(round_trip(&tri_u, &Type::NUMERIC), u_wire);

  let tri_nzu = TriNzU256::new(tri_u).unwrap();
  assert_eq!(round_trip(&tri_nzu, &Type::NUMERIC), u_wire);
  assert_db_err::<TriNzU256>(
    &Type::NUMERIC,
    &build_pg_numeric(&[], 0, NUMERIC_POS, 0),
    DbError::Zero,
  );

  let addr: Address = h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
  let addr_wire = encode(&addr, &Type::BYTEA);
  let tri_addr = TriFh160::from_sql(&Type::BYTEA, &addr_wire).unwrap();
  assert_eq!(round_trip(&tri_addr, &Type::BYTEA), addr_wire);

  let inline_d: Decimal<U60, U18, u320> = "42.125".parse().unwrap();
  let d_wire = encode(&inline_d, &Type::NUMERIC);
  let tri_dec = TriDec::from_inline(inline_d);
  assert_eq!(round_trip(&tri_dec, &Type::NUMERIC), d_wire);
  let tri_dec_arr = vec![tri_dec];
  round_trip(&tri_dec_arr, &Type::NUMERIC_ARRAY);
}

/// Plain wire oracle. Divide the whole binary magnitude by 10^16 and
/// split its remainder into four groups, keeping the weight before
/// dropping low zero groups.
fn plain_numeric(words: &[u64], negative: bool) -> Vec<u8> {
  let mut x = words.to_vec();
  let mut low = Vec::new();
  while x.iter().any(|&v| v != 0) {
    let mut r = 0u128;
    for word in x.iter_mut().rev() {
      let window = (r << 64) | u128::from(*word);
      *word = (window / 10_000_000_000_000_000) as u64;
      r = window % 10_000_000_000_000_000;
    }
    let last = x.iter().all(|&v| v == 0);
    for _ in 0..4 {
      if last && r == 0 {
        break;
      }
      low.push((r % 10_000) as i16);
      r /= 10_000;
    }
  }
  let weight = low.len().saturating_sub(1) as i16;
  let sign = if negative && !low.is_empty() {
    NUMERIC_NEG
  } else {
    NUMERIC_POS
  };
  let start = low.iter().position(|&x| x != 0).unwrap_or(low.len());
  low[start..].reverse();
  build_pg_numeric(&low[start..], weight, sign, 0)
}

#[test]
fn numeric_matches_plain_word_division_in_both_directions() {
  type U = Uint<U8192>;
  type I = Int<U8192>;
  let check = |words: [u64; 128]| {
    let unsigned = U::from_limbs(words);
    let bytes = plain_numeric(&words, false);
    assert_eq!(encode(&unsigned, &Type::NUMERIC), bytes);
    assert_eq!(U::from_sql(&Type::NUMERIC, &bytes).unwrap(), unsigned);

    let mut carry = true;
    let negative = I::from_limbs(words.map(|w| {
      let (lo, next) = (!w).overflowing_add(u64::from(carry));
      carry = next;
      lo
    }));
    let bytes = plain_numeric(&words, true);
    assert_eq!(encode(&negative, &Type::NUMERIC), bytes);
    assert_eq!(I::from_sql(&Type::NUMERIC, &bytes).unwrap(), negative);
  };
  check([0; 128]);
  for bits in [
    1usize, 13, 14, 52, 53, 54, 63, 64, 65, 105, 106, 107, 127, 128, 129, 158, 159, 160, 255, 256,
    257, 511, 512, 513, 1023, 1024, 1025, 4095, 4096, 4118, 4119, 4120, 4121, 8191, 8192,
  ] {
    let mut words = [0u64; 128];
    let i = (bits - 1) / 64;
    words[i] = 1 << ((bits - 1) % 64);
    check(words);
    if bits < 8192 {
      for (j, w) in words[..i].iter_mut().enumerate() {
        *w = if j.is_multiple_of(3) {
          u64::MAX
        } else {
          0x871c_2ade_b6a4_3f91
        };
      }
      words[0] |= 1;
      check(words);
    }
  }
  // At this boundary the quotient stays two words long. Immediately
  // below it the last word needs five groups after a full remainder.
  for (high, low) in [(10u64.pow(16) - 1, u64::MAX), (10u64.pow(16), 0)] {
    let mut words = [0; 128];
    words[0] = low;
    words[1] = high;
    check(words);
  }
  for exp in [4, 8, 12, 16, 20, 24, 28, 32, 64, 320, 1232, 1240, 2000] {
    let p = U::from(10u8).pow(exp);
    for x in [p - U::ONE, p, p + U::ONE] {
      check(x.to_limbs());
    }
  }

  let short = [u64::MAX; 4];
  assert_eq!(
    round_trip(&u256::MAX, &Type::NUMERIC),
    plain_numeric(&short, false)
  );
  assert_eq!(
    round_trip(&i256::MIN, &Type::NUMERIC),
    plain_numeric(&[0, 0, 0, 1 << 63], true)
  );
  assert_eq!(
    round_trip(&Uint::<U64>::MAX, &Type::NUMERIC),
    plain_numeric(&[u64::MAX], false)
  );
  assert_eq!(
    round_trip(&Int::<U128>::MIN, &Type::NUMERIC),
    plain_numeric(&[0, 1 << 63], true)
  );
}

#[test]
fn numeric_at_fixed_and_live_word_boundaries() {
  use karat::typenum::{U320, U512, U576, U1024};

  macro_rules! compare {
    ($width:ty, $n:literal) => {{
      let words = core::array::from_fn::<_, $n, _>(|i| {
        if i.is_multiple_of(3) {
          0
        } else {
          0x1234_5678_9abc_def0u64
        }
      });
      let x = Uint::<$width>::from_limbs(words);
      assert_eq!(round_trip(&x, &Type::NUMERIC), plain_numeric(&words, false));
      let mut min = [0u64; $n];
      min[$n - 1] = 1 << 63;
      assert_eq!(
        round_trip(&Int::<$width>::MIN, &Type::NUMERIC),
        plain_numeric(&min, true)
      );
    }};
  }
  compare!(U256, 4);
  compare!(U320, 5);
  compare!(U512, 8);
  compare!(U576, 9);
  compare!(U1024, 16);
  compare!(U4096, 64);

  let mut above = [0u64; 10];
  above[9] = 1;
  let overflow = plain_numeric(&above, false);
  let implicit = build_pg_numeric(&[1], 44, NUMERIC_POS, 0);
  let max = plain_numeric(&[u64::MAX; 9], false);
  macro_rules! check_limb {
    ($limb:ty, $n:literal) => {{
      type U = Uint<U576, [$limb; $n]>;
      assert_eq!(U::from_sql(&Type::NUMERIC, &max).unwrap(), U::MAX);
      assert_db_err::<U>(&Type::NUMERIC, &overflow, DbError::OutOfRange);
      assert_db_err::<U>(&Type::NUMERIC, &implicit, DbError::OutOfRange);
    }};
  }
  check_limb!(u8, 72);
  check_limb!(u16, 36);
  check_limb!(u32, 18);
  check_limb!(u64, 9);
  check_limb!(u128, 5);
}

#[test]
fn numeric_external_lengths_are_checked_before_conversion() {
  let mut raw = build_pg_numeric(&[1], i16::MAX, NUMERIC_POS, 0);
  assert_db_err::<u256>(&Type::NUMERIC, &raw, DbError::OutOfRange);
  raw[..2].copy_from_slice(&u16::MAX.to_be_bytes());
  assert_db_err::<u256>(&Type::NUMERIC, &raw, DbError::Malformed);
  raw[4..6].copy_from_slice(&NUMERIC_NAN.to_be_bytes());
  assert_db_err::<i256>(&Type::NUMERIC, &raw, DbError::NotANumber);
  let mut long = build_pg_numeric(&[1], 0, NUMERIC_POS, 0);
  long.resize(131_080, 0);
  assert_db_err::<i256>(&Type::NUMERIC, &long, DbError::Malformed);
  let mut tail = build_pg_numeric(&[1, 0, 0, 0, 123], 5, NUMERIC_NEG, 0);
  assert_eq!(
    i256::from_sql(&Type::NUMERIC, &tail).unwrap().to_string(),
    "-100000000000001230000"
  );
  tail[2..4].copy_from_slice(&3i16.to_be_bytes());
  tail[6..8].copy_from_slice(&4u16.to_be_bytes());
  assert_db_err::<i256>(&Type::NUMERIC, &tail, DbError::Inexact);
  assert_db_err::<u256>(&Type::NUMERIC, &tail, DbError::Negative);
}

#[test]
fn numeric_negative_partial_word_uses_the_declared_width() {
  // The magnitude of -2^64 starts at the second word. The sign above
  // bit 64 occupies most of the storage, in either limb layout.
  type Narrow = Int<karat::typenum::U65, [u8; 256]>;
  type Wide = Int<karat::typenum::U65, [u128; 16]>;
  for (text, words) in [
    ("-18446744073709551616", [0, 1]),
    ("-18446744073709551615", [u64::MAX, 0]),
    ("-1", [1, 0]),
  ] {
    let expected = plain_numeric(&words, true);
    let narrow = text.parse::<Narrow>().unwrap();
    let wide = text.parse::<Wide>().unwrap();
    assert_eq!(round_trip(&narrow, &Type::NUMERIC), expected);
    assert_eq!(round_trip(&wide, &Type::NUMERIC), expected);
  }
}

#[test]
fn numeric_short_values_match_plain_writer() {
  // Every narrower integer value is in one of these two domains.
  for bits in u16::MIN..=u16::MAX {
    let unsigned = Uint::<U16>::new(bits);
    let bytes = plain_numeric(&[u64::from(bits)], false);
    assert_eq!(encode(&unsigned, &Type::NUMERIC), bytes);
    assert_eq!(
      Uint::<U16>::from_sql(&Type::NUMERIC, &bytes).unwrap(),
      unsigned
    );
    let n = bits as i16;
    let signed = Int::<U16>::new(n);
    let bytes = plain_numeric(&[u64::from(n.unsigned_abs())], n < 0);
    assert_eq!(encode(&signed, &Type::NUMERIC), bytes);
    assert_eq!(
      Int::<U16>::from_sql(&Type::NUMERIC, &bytes).unwrap(),
      signed
    );
  }
}

#[test]
fn dynamic_decimal_postgres_types_matrix() {
  use karat::{
    DynamicDecimal,
    aliases::{D18, D38},
    typenum::{U28, U96},
  };

  type D2 = DynamicDecimal<U2, i8>;
  type U4Dec = DynamicDecimal<U4, u16>;
  type U18Dec = DynamicDecimal<U18, u64>;
  type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  type MaxU308 = DynamicDecimal<U308, u1024>;

  // Core vectors: groups [12, 3400] weight 0 d=4 -> (123400, 4).
  let w_123400 = build_pg_numeric(&[12, 3400], 0, NUMERIC_POS, 4);
  assert_eq!(
    w_123400,
    [
      0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x0c, 0x0d, 0x48
    ]
  );
  let v_123400 = D18::from_sql(&Type::NUMERIC, &w_123400).unwrap();
  assert_eq!(v_123400.into_parts(), (123_400, 4));
  assert_eq!(round_trip(&v_123400, &Type::NUMERIC), w_123400);

  // [1200] weight -1 d=2 -> (12, 2); [1201] there hides a nonzero digit -> Malformed.
  let w_012 = build_pg_numeric(&[1200], -1, NUMERIC_POS, 2);
  let v_012 = D18::from_sql(&Type::NUMERIC, &w_012).unwrap();
  assert_eq!(v_012.into_parts(), (12, 2));
  assert_eq!(round_trip(&v_012, &Type::NUMERIC), w_012);
  assert_db_err::<D18>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1201], -1, NUMERIC_POS, 2),
    DbError::Malformed,
  );

  // [1] weight 1 d=2 -> (1_000_000, 2) (trailing zero groups preserved in weight).
  let w_10000 = build_pg_numeric(&[1], 1, NUMERIC_POS, 2);
  let v_10000 = D18::from_sql(&Type::NUMERIC, &w_10000).unwrap();
  assert_eq!(v_10000.into_parts(), (1_000_000, 2));
  assert_eq!(round_trip(&v_10000, &Type::NUMERIC), w_10000);

  // Extra leading and trailing zero groups normalize cleanly while keeping dscale.
  let padded = build_pg_numeric(&[0, 12, 3400, 0], 1, NUMERIC_POS, 4);
  let from_padded = D18::from_sql(&Type::NUMERIC, &padded).unwrap();
  assert_eq!(from_padded.into_parts(), (123_400, 4));
  assert_eq!(encode(&from_padded, &Type::NUMERIC), w_123400);

  // Signs of zero across empty and all-zero group payloads and scales 0, 2, 16383.
  for dscale in [0_u16, 2, 0x3FFF] {
    let canonical_zero = build_pg_numeric(&[], 0, NUMERIC_POS, dscale);
    for wire in [
      canonical_zero.clone(),
      build_pg_numeric(&[], 0, NUMERIC_NEG, dscale),
      build_pg_numeric(&[0, 0], 1, NUMERIC_POS, dscale),
      build_pg_numeric(&[0, 0], -5, NUMERIC_NEG, dscale),
      build_pg_numeric(&[0], i16::MIN, NUMERIC_POS, dscale),
    ] {
      let zs = D18::from_sql(&Type::NUMERIC, &wire).unwrap();
      assert_eq!(zs.into_parts(), (0, i32::from(dscale)));
      assert_eq!(encode(&zs, &Type::NUMERIC), canonical_zero);

      let zu = U18Dec::from_sql(&Type::NUMERIC, &wire).unwrap();
      assert_eq!(zu.into_parts(), (0, i32::from(dscale)));
      assert_eq!(encode(&zu, &Type::NUMERIC), canonical_zero);
    }
  }

  // All four remainders of s % 4 across positive, negative, trailing-zero, and sub-unit values.
  for (coeff, scale, expected_groups, expected_weight, sign) in [
    (123_456_i64, 0_i32, &[12_i16, 3456][..], 1_i16, NUMERIC_POS),
    (-123_456, 1, &[1, 2345, 6000], 1, NUMERIC_NEG),
    (123_456, 2, &[1234, 5600], 0, NUMERIC_POS),
    (-123_456, 3, &[123, 4560], 0, NUMERIC_NEG),
    (123_456, 4, &[12, 3456], 0, NUMERIC_POS),
    (100_000, 1, &[1], 1, NUMERIC_POS),
    (1_000_000, 2, &[1], 1, NUMERIC_POS),
    (10_000_000, 3, &[1], 1, NUMERIC_POS),
    (1, 1, &[1000], -1, NUMERIC_POS),
    (-1, 2, &[100], -1, NUMERIC_NEG),
    (1, 3, &[10], -1, NUMERIC_POS),
    (-1, 4, &[1], -1, NUMERIC_NEG),
    (1, 16_383, &[10], -4096, NUMERIC_POS),
    (-12_345, 16_383, &[12, 3450], -4095, NUMERIC_NEG),
  ] {
    let val = D18::from_parts(coeff, scale).unwrap();
    let expected_wire = build_pg_numeric(expected_groups, expected_weight, sign, scale as u16);
    assert_eq!(
      round_trip(&val, &Type::NUMERIC),
      expected_wire,
      "({coeff}, {scale})"
    );
    let back = D18::from_sql(&Type::NUMERIC, &expected_wire).unwrap();
    assert_eq!(back.into_parts(), (coeff, scale));
  }

  // `10^308 - 1` at scales 0, 1, 2, 3, and 16383 on unsigned `u1024`.
  let max308_coeff = "9".repeat(308);
  let mut max308_s1_groups = [9999_i16; 78];
  max308_s1_groups[0] = 999;
  max308_s1_groups[77] = 9000;
  let max308_s1_wire = build_pg_numeric(&max308_s1_groups, 76, NUMERIC_POS, 1);
  let max308_s1 = MaxU308::from_sql(&Type::NUMERIC, &max308_s1_wire).unwrap();
  assert_eq!(max308_s1.scale(), 1);
  assert_eq!(round_trip(&max308_s1, &Type::NUMERIC), max308_s1_wire);

  for scale in [0_i32, 1, 2, 3, 16_383] {
    let text = format!("{max308_coeff}e-{scale}");
    let val: MaxU308 = text.parse().unwrap();
    let wire = round_trip(&val, &Type::NUMERIC);
    let back = MaxU308::from_sql(&Type::NUMERIC, &wire).unwrap();
    assert_eq!(back.scale(), scale);
    assert_eq!(back, val);
  }

  // Boundary d=16384 fails decode (Malformed) and write (ScaleTooLarge).
  assert_db_err::<D18>(
    &Type::NUMERIC,
    &build_pg_numeric(&[], 0, NUMERIC_POS, 16_384),
    DbError::Malformed,
  );
  assert_db_err::<D18>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1], 0, NUMERIC_POS, 0xFFFF),
    DbError::Malformed,
  );

  // Framing and header errors: truncated, odd length, count mismatch, unknown sign, bad group.
  assert_db_err::<D18>(&Type::NUMERIC, &[], DbError::Malformed);
  assert_db_err::<D18>(&Type::NUMERIC, &[0; 7], DbError::Malformed);
  assert_db_err::<D18>(&Type::NUMERIC, &[0; 9], DbError::Malformed);
  assert_db_err::<D18>(
    &Type::NUMERIC,
    &[0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01],
    DbError::Malformed,
  );
  let mut trailing = build_pg_numeric(&[1], 0, NUMERIC_POS, 0);
  trailing.push(0);
  assert_db_err::<D18>(&Type::NUMERIC, &trailing, DbError::Malformed);
  assert_db_err::<D18>(
    &Type::NUMERIC,
    &build_pg_numeric(&[], 0, 0x8000, 0),
    DbError::Malformed,
  );
  assert_db_err::<D18>(
    &Type::NUMERIC,
    &build_pg_numeric(&[], 0, 0x0001, 0),
    DbError::Malformed,
  );
  assert_db_err::<D18>(
    &Type::NUMERIC,
    &build_pg_numeric(&[10_000], 0, NUMERIC_POS, 0),
    DbError::Malformed,
  );
  assert_db_err::<D18>(
    &Type::NUMERIC,
    &build_pg_numeric(&[-1], 0, NUMERIC_POS, 0),
    DbError::Malformed,
  );

  // Special nonfinite values.
  assert_db_err::<D18>(
    &Type::NUMERIC,
    &build_pg_numeric(&[], 0, NUMERIC_NAN, 0),
    DbError::NotANumber,
  );
  assert_db_err::<D18>(
    &Type::NUMERIC,
    &build_pg_numeric(&[], 0, NUMERIC_PINF, 32),
    DbError::Infinity,
  );
  assert_db_err::<D18>(
    &Type::NUMERIC,
    &build_pg_numeric(&[], 0, NUMERIC_NINF, 32),
    DbError::Infinity,
  );

  // Weight extremes and capacity overflow.
  assert_db_err::<D2>(
    &Type::NUMERIC,
    &build_pg_numeric(&[100], 0, NUMERIC_POS, 0),
    DbError::OutOfRange,
  );
  assert_db_err::<D2>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1, 0], 0, NUMERIC_POS, 2),
    DbError::OutOfRange,
  );
  assert_db_err::<MaxU308>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1], i16::MAX, NUMERIC_POS, 0),
    DbError::OutOfRange,
  );
  assert_db_err::<D38>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1], i16::MIN, NUMERIC_POS, 0x3FFF),
    DbError::Malformed,
  );

  // Unsigned rejects negative nonzero BEFORE capacity check (even at weight = i16::MAX).
  assert_db_err::<U4Dec>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1], 0, NUMERIC_NEG, 0),
    DbError::Negative,
  );
  assert_db_err::<U4Dec>(
    &Type::NUMERIC,
    &build_pg_numeric(&[1], i16::MAX, NUMERIC_NEG, 0),
    DbError::Negative,
  );

  // Negative and excessive write scales preserve prefixed output buffer.
  for (val, expected) in [
    (D18::from_parts(0, -1).unwrap(), DbError::Scale),
    (D18::from_parts(42, -5).unwrap(), DbError::Scale),
    (D18::from_parts(0, 16_384).unwrap(), DbError::ScaleTooLarge),
    (
      D18::from_parts(42, i32::MAX).unwrap(),
      DbError::ScaleTooLarge,
    ),
  ] {
    let mut buf = BytesMut::from(&b"head"[..]);
    let Err(err) = val.to_sql_checked(&Type::NUMERIC, &mut buf) else {
      panic!("expected {expected:?}");
    };
    assert_eq!(err.downcast_ref::<DbError>(), Some(&expected));
    assert_eq!(buf.as_ref(), b"head");
  }

  // Wrong types rejected for both ToSql and FromSql.
  for bad_ty in [Type::TEXT, Type::INT8, Type::FLOAT8, Type::BYTEA] {
    assert_wrong_type_to_sql(&v_123400, &bad_ty);
    assert_wrong_type_from_sql::<D18>(&bad_ty, &w_123400);
  }

  // Compact [u32; 3] row round-trip.
  let c = Compact28::from_sql(&Type::NUMERIC, &w_123400).unwrap();
  assert_eq!(round_trip(&c, &Type::NUMERIC), w_123400);
}
