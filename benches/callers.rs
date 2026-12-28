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

criterion_group! {
  name = adapter_benches;
  config = Criterion::default()
    .without_plots()
    .sample_size(20)
    .warm_up_time(Duration::from_millis(80))
    .measurement_time(Duration::from_millis(400))
    .nresamples(2_000);
  targets = callers
}
criterion_main!(adapter_benches);
