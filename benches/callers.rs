//! Public integer adapters. All input buffers, including the owned
//! GraphQL strings, are prepared outside the timed operations.

use std::{hint::black_box, time::Duration};

use async_graphql::{ScalarType, Value};
use bytes::BytesMut;
use criterion::{BatchSize, Criterion, SamplingMode, criterion_group, criterion_main};
use karat::{
  Int, Uint,
  serde::{be_bytes, ruint},
  typenum::{U64, U128, U256, U320, U512, U576, U1024, U2048, U4096, U8192},
};
use postgres_types::{FromSql, ToSql, Type};
use serde_core::de::value::{BytesDeserializer, Error, SeqDeserializer, StrDeserializer};

#[derive(serde_full::Serialize)]
#[serde(crate = "serde_full", bound = "")]
struct Bytes<T: be_bytes::BeBytes>(#[serde(with = "karat::serde::be_bytes::required")] T);

// Make the entire result observable, including every byte written to
// reusable storage. Use the same check on both sides of the comparison.
#[inline(never)]
fn observe<T: PartialEq + ?Sized>(got: &T, expected: &T) {
  assert!(black_box(got) == black_box(expected));
}

fn callers(c: &mut Criterion) {
  macro_rules! numeric {
    ($group:ident, $bits:literal, $width:ty) => {{
      type Number = Int<$width>;
      let number = black_box(Number::MIN);
      let mut wire = BytesMut::with_capacity($bits / 4 + 8);
      number.to_sql(&Type::NUMERIC, &mut wire).unwrap();
      $group.bench_function("numeric_read", |b| {
        b.iter(|| {
          let got = Number::from_sql(&Type::NUMERIC, black_box(&wire[..])).unwrap();
          observe(&got, &number);
        })
      });
      let mut out = BytesMut::with_capacity(wire.len());
      $group.bench_function("numeric_write", |b| {
        b.iter(|| {
          out.clear();
          black_box(&number)
            .to_sql(&Type::NUMERIC, black_box(&mut out))
            .unwrap();
          observe(&out[..], &wire[..]);
        })
      });
    }};
  }

  macro_rules! width {
    (numeric $bits:literal, $width:ty) => {{
      let mut group = c.benchmark_group(concat!("callers/", stringify!($bits)));
      group.sampling_mode(SamplingMode::Flat);
      numeric!(group, $bits, $width);
      group.finish();
    }};
    ($bits:literal, $width:ty) => {{
      type U = Uint<$width>;
      type I = Int<$width>;
      let mut group = c.benchmark_group(concat!("callers/", stringify!($bits)));
      group.sampling_mode(SamplingMode::Flat);
      let value = black_box(U::MAX);
      let decimal = value.to_string();
      let separated = format!("_{}_", decimal.replace('1', "_1_"));
      let hex = format!("0x{value:x}");
      for (case, input) in [
        ("ruint_hex", &hex),
        ("ruint_decimal", &decimal),
        ("ruint_separated", &separated),
      ] {
        group.bench_function(case, |b| {
          b.iter(|| {
            let source = StrDeserializer::<Error>::new(black_box(input.as_str()));
            let got = ruint::required::deserialize::<U, _>(source).unwrap();
            observe(&got, &value);
          })
        });
      }
      // The byte pattern distinguishes the words. Pass a slice through
      // the barrier so even the number of elements is opaque.
      let raw: Vec<u8> = (0..$bits / 8)
        .map(|i| (i as u8).wrapping_mul(73).wrapping_add(183))
        .collect();
      let value = U::checked_from_be_slice(black_box(raw.as_slice())).unwrap();
      group.bench_function("serde_be_read", |b| {
        b.iter(|| {
          let source = BytesDeserializer::<Error>::new(black_box(raw.as_slice()));
          let got = be_bytes::required::deserialize::<U, _>(source).unwrap();
          observe(&got, &value);
        })
      });
      group.bench_function("serde_be_sequence", |b| {
        b.iter(|| {
          let input = black_box(raw.as_slice());
          let seq = SeqDeserializer::<_, Error>::new(black_box(input.iter().copied()));
          let got = be_bytes::required::deserialize::<U, _>(seq).unwrap();
          observe(&got, &value);
        })
      });
      let mut dst = [0u8; $bits / 8 + 8];
      let bytes = Bytes(value);
      let expected = postcard::to_stdvec(&bytes).unwrap();
      group.bench_function("serde_be_write", |b| {
        b.iter(|| {
          let got = postcard::to_slice(black_box(&bytes), black_box(&mut dst[..])).unwrap();
          observe::<[u8]>(got, expected.as_slice());
        })
      });

      // The two's complement of the minimum is also its unsigned magnitude.
      let text = Value::String(format!("-0x{:x}", I::MIN));
      group.bench_function("graphql_negative_hex", |b| {
        b.iter_batched(
          || text.clone(),
          |x| {
            let got = <I as ScalarType>::parse(black_box(x)).unwrap();
            observe(&got, &I::MIN);
          },
          BatchSize::LargeInput,
        )
      });
      numeric!(group, $bits, $width);
      group.finish();
    }};
  }

  width!(64, U64);
  width!(128, U128);
  width!(256, U256);
  width!(numeric 320, U320);
  width!(512, U512);
  width!(numeric 576, U576);
  width!(1024, U1024);
  width!(numeric 2048, U2048);
  width!(4096, U4096);
  width!(numeric 8192, U8192);
}

fn dynamic_callers(c: &mut Criterion) {
  #[cfg(any(feature = "std", feature = "alloc"))]
  use karat::typenum::{U76, U256};
  use karat::{
    DynamicDecimal,
    aliases::{D18, D28, D38, D76, D100, D307},
    traits::VariableScale,
    typenum::{U28, U96, U308},
    u1024,
  };
  use serde_core::{Deserialize, Serialize};

  fn bench_row<T>(c: &mut Criterion, label: &str, text: &str, expected_wire: Option<&[u8]>)
  where
    T: VariableScale
      + Serialize
      + for<'de> Deserialize<'de>
      + ToSql
      + for<'a> FromSql<'a>
      + PartialEq
      + core::fmt::Debug,
    T::Repr: PartialEq,
  {
    let expected = T::parse(text).unwrap();
    assert_eq!(expected.to_string(), text);

    // Pre-encode PostgreSQL binary NUMERIC outside timing and verify exact parts round-trip.
    let mut wire = BytesMut::with_capacity(text.len() + 16);
    expected.to_sql_checked(&Type::NUMERIC, &mut wire).unwrap();
    if let Some(exact) = expected_wire {
      assert_eq!(wire.as_ref(), exact);
    }
    let decoded_pg = T::from_sql(&Type::NUMERIC, &wire[..]).unwrap();
    assert!(decoded_pg.as_parts() == expected.as_parts());

    // Precheck PostgreSQL encode into a reused BytesMut starting from a distinct non-zero canary.
    let mut pg_out = BytesMut::with_capacity(wire.len() + 32);
    pg_out.extend_from_slice(b"canary_nonzero_pg_wire");
    assert_ne!(&pg_out[..], &wire[..]);
    pg_out.clear();
    expected.to_sql(&Type::NUMERIC, &mut pg_out).unwrap();
    assert_eq!(&pg_out[..], &wire[..]);

    // Precheck string serde deserialize via StrDeserializer and JSON serialize into reused Vec.
    let source = StrDeserializer::<Error>::new(text);
    let decoded_serde = T::deserialize(source).unwrap();
    assert!(decoded_serde.as_parts() == expected.as_parts());

    let expected_json = serde_json::to_vec(&expected).unwrap();
    assert_eq!(expected_json, format!("\"{text}\"").into_bytes());
    let mut json_out = Vec::with_capacity(expected_json.len() + 32);
    json_out.extend_from_slice(b"canary_nonzero_serde_json");
    assert_ne!(json_out.as_slice(), expected_json.as_slice());
    json_out.clear();
    serde_json::to_writer(&mut json_out, &expected).unwrap();
    assert_eq!(json_out.as_slice(), expected_json.as_slice());

    let mut group = c.benchmark_group(format!("dynamic_callers/{label}"));
    group.sampling_mode(SamplingMode::Flat);

    group.bench_function("pg_numeric_decode", |b| {
      b.iter(|| {
        let got = T::from_sql(&Type::NUMERIC, black_box(&wire[..])).unwrap();
        observe(&got.as_parts(), &expected.as_parts());
      });
    });

    group.bench_function("pg_numeric_encode", |b| {
      b.iter(|| {
        pg_out.clear();
        black_box(&expected)
          .to_sql(&Type::NUMERIC, black_box(&mut pg_out))
          .unwrap();
        observe(&pg_out[..], &wire[..]);
      });
    });

    group.bench_function("serde_str_deserialize", |b| {
      b.iter(|| {
        let source = StrDeserializer::<Error>::new(black_box(text));
        let got = T::deserialize(source).unwrap();
        observe(&got.as_parts(), &expected.as_parts());
      });
    });

    group.bench_function("serde_json_serialize", |b| {
      b.iter(|| {
        json_out.clear();
        serde_json::to_writer(black_box(&mut json_out), black_box(&expected)).unwrap();
        observe(json_out.as_slice(), expected_json.as_slice());
      });
    });

    group.finish();
  }

  // Exact PostgreSQL binary wire bytes for 12.3400 -> (123400, 4).
  let literal_12_3400 = [
    0x00_u8, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x0c, 0x0d, 0x48,
  ];
  bench_row::<D18>(c, "d18_12_3400", "12.3400", Some(&literal_12_3400));
  bench_row::<D28>(c, "d28_i128", "123456789012345678901234.5600", None);
  bench_row::<DynamicDecimal<U28, Int<U96, [u32; 3]>>>(
    c,
    "d28_compact_u32x3",
    "123456789012345678901234.5600",
    None,
  );
  bench_row::<D38>(
    c,
    "d38_i128",
    "-1234567890123456789012345678901234.5600",
    None,
  );
  let text_76 = format!("123456{}.7800", "7".repeat(66));
  bench_row::<D76>(c, "d76_u64x4", &text_76, None);
  #[cfg(any(feature = "std", feature = "alloc"))]
  bench_row::<DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>>(c, "d76_box_u64x4", &text_76, None);

  let text_100 = format!("-123456{}.7800", "7".repeat(90));
  bench_row::<D100>(c, "d100_u64x6", &text_100, None);

  let text_307 = format!("123456{}.7800", "7".repeat(297));
  bench_row::<D307>(c, "d307_u64x16", &text_307, None);

  // 308-digit unsigned value exceeding 2^1023 (bit 1023 set).
  type MaxU308 = DynamicDecimal<U308, u1024>;
  let text_308 = format!("9{}.2221", "2".repeat(303));
  let check_308 = MaxU308::parse(&text_308).unwrap();
  let mut words = [0_u64; 16];
  assert_eq!(check_308.copy_magnitude_to(&mut words).unwrap(), 16);
  assert_eq!(words[15] >> 63, 1);
  bench_row::<MaxU308>(c, "d308_unsigned_u64x16", &text_308, None);
}

criterion_group! {
  name = adapter_benches;
  config = Criterion::default()
    .without_plots()
    .sample_size(20)
    .warm_up_time(Duration::from_millis(80))
    .measurement_time(Duration::from_millis(400))
    .nresamples(2_000);
  targets = callers, dynamic_callers
}
criterion_main!(adapter_benches);
