//! Public integer adapters. All input buffers, including the owned
//! GraphQL strings, are prepared outside the timed operations.

use std::{hint::black_box, time::Duration};

use async_graphql::{ScalarType, Value};
use bytes::BytesMut;
use criterion::{BatchSize, Criterion, SamplingMode, criterion_group, criterion_main};
use karat::{
  Int, Uint,
  serde::{be_bytes, ruint},
  typenum::{U64, U128, U256, U512, U1024, U4096},
};
use postgres_types::{FromSql, ToSql, Type};
use serde_core::de::value::{BytesDeserializer, Error, SeqDeserializer, StrDeserializer};

#[derive(serde_full::Serialize)]
#[serde(crate = "serde_full", bound = "")]
struct Bytes<T: be_bytes::BeBytes>(#[serde(with = "karat::serde::be_bytes::required")] T);

fn callers(c: &mut Criterion) {
  macro_rules! width {
    ($bits:literal, $width:ty) => {{
      type U = Uint<$width>;
      type I = Int<$width>;
      let mut group = c.benchmark_group(concat!("callers/", stringify!($bits)));
      group.sampling_mode(SamplingMode::Flat);
      let value = U::MAX;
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
            ruint::required::deserialize::<U, _>(StrDeserializer::<Error>::new(black_box(
              input.as_str(),
            )))
            .unwrap()
          })
        });
      }
      let raw = [0xffu8; $bits / 8];
      group.bench_function("serde_be_read", |b| {
        b.iter(|| {
          be_bytes::required::deserialize::<U, _>(BytesDeserializer::<Error>::new(black_box(&raw)))
            .unwrap()
        })
      });
      group.bench_function("serde_be_sequence", |b| {
        b.iter(|| {
          let seq = SeqDeserializer::<_, Error>::new(black_box(&raw).iter().copied());
          be_bytes::required::deserialize::<U, _>(seq).unwrap()
        })
      });
      let mut dst = [0u8; $bits / 8 + 8];
      let bytes = Bytes(value);
      group.bench_function("serde_be_write", |b| {
        b.iter(|| black_box(postcard::to_slice(black_box(&bytes), &mut dst).unwrap()).len())
      });

      // The two's complement of the minimum is also its unsigned magnitude.
      let text = Value::String(format!("-0x{:x}", I::MIN));
      group.bench_function("graphql_negative_hex", |b| {
        b.iter_batched(
          || text.clone(),
          |x| <I as ScalarType>::parse(black_box(x)).unwrap(),
          BatchSize::LargeInput,
        )
      });
      let mut out = BytesMut::with_capacity($bits / 4 + 8);
      let number = I::MIN;
      number.to_sql(&Type::NUMERIC, &mut out).unwrap();
      group.bench_function("numeric_read", |b| {
        b.iter(|| I::from_sql(&Type::NUMERIC, black_box(&out[..])).unwrap())
      });
      group.bench_function("numeric_write", |b| {
        b.iter(|| {
          out.clear();
          black_box(&number).to_sql(&Type::NUMERIC, &mut out).unwrap();
          black_box(&out[..]).len()
        })
      });
      group.finish();
    }};
  }

  width!(64, U64);
  width!(128, U128);
  width!(256, U256);
  width!(512, U512);
  width!(1024, U1024);
  width!(4096, U4096);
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
