//! Public integer operations. Input construction and boundary powers are untimed.
//! Select a family with the filter `roots/`, `logarithms/`, `text/` or `parse/`.

use std::{
  fmt::{Display, Write},
  hint::black_box,
  time::Duration,
};

use criterion::{Bencher, BenchmarkId, Criterion, criterion_group, criterion_main};
#[cfg(any(feature = "std", feature = "alloc"))]
use karat::traits::FixedInteger;
use karat::{
  Decimal, Uint,
  traits::{CheckedOps, IntegerMath, UnsignedDigits},
  typenum::{U2, U16, U36, U65536},
  u256, u512, u1024, u4096,
};

fn roots(c: &mut Criterion) {
  macro_rules! width {
    ($ty:ty, $bits:literal) => {{
      let mut group = c.benchmark_group(concat!("roots/", stringify!($ty)));
      let dense = <$ty>::from_le_bytes([0xb7; $bits / 8]);
      let short = <$ty>::from(0x1234_5679u32);
      for degree in [2u32, 3, 5, 17] {
        // The power fits even when the root fills its top bit.
        let bits = $bits / degree as usize;
        let mut bytes = [0u8; $bits / 8];
        bytes[..bits / 8].fill(0xd3);
        if !bits.is_multiple_of(8) {
          bytes[bits / 8] = 0xd3 >> (8 - bits % 8);
        }
        let power = <$ty>::from_le_bytes(bytes).checked_pow(degree).unwrap();
        for (case, value) in [
          ("dense", dense),
          ("short", short),
          ("power", power),
          ("predecessor", power - <$ty>::from(1u8)),
        ] {
          if degree == 2 {
            group.bench_with_input(BenchmarkId::new("isqrt", case), &value, |b, x| {
              b.iter(|| IntegerMath::isqrt(black_box(x)));
            });
          } else {
            group.bench_with_input(
              BenchmarkId::new(format!("nth_root_{degree}"), case),
              &value,
              |b, x| b.iter(|| IntegerMath::nth_root(black_box(x), black_box(degree))),
            );
          }
        }
      }
      group.finish();
    }};
  }

  width!(u64, 64);
  width!(u128, 128);
  width!(u256, 256);
  width!(u512, 512);
  width!(u1024, 1024);
  width!(u4096, 4096);
}

fn logarithms(c: &mut Criterion) {
  macro_rules! width {
    ($ty:ty, $bits:literal) => {{
      let mut group = c.benchmark_group(concat!("logarithms/", stringify!($ty)));
      group.warm_up_time(Duration::from_millis(100));
      group.measurement_time(Duration::from_millis(450));
      let dense = <$ty>::from_le_bytes([0xb7; $bits / 8]);
      let short = <$ty>::from(0x1234_5679u32);
      let mut bytes = [0xb7; $bits / 8];
      bytes[$bits / 16..].fill(0);
      let wide = <$ty>::from_le_bytes(bytes);
      let mut word = [0; $bits / 8];
      word[..8].copy_from_slice(&7u64.pow(20).to_le_bytes());
      for (name, base) in [
        ("ilog10", <$ty>::from(10u8)),
        ("ilog_3", <$ty>::from(3u8)),
        ("ilog_7_pow_20", <$ty>::from_le_bytes(word)),
        ("ilog_half_width", wide),
      ] {
        let mut power = base;
        while let Some(next) = CheckedOps::checked_mul(&power, &base) {
          power = next;
        }
        for (case, value) in [
          ("dense", dense),
          ("short", short),
          ("power", power),
          ("predecessor", power - <$ty>::from(1u8)),
        ] {
          let id = BenchmarkId::new(name, case);
          if name == "ilog10" {
            group.bench_with_input(id, &value, |b, x| {
              b.iter(|| IntegerMath::ilog10(black_box(x)));
            });
          } else {
            group.bench_with_input(id, &value, |b, x| {
              b.iter(|| IntegerMath::ilog(black_box(x), black_box(&base)));
            });
          }
        }
      }
      group.finish();
    }};
  }

  width!(u64, 64);
  width!(u128, 128);
  width!(u256, 256);
  width!(u512, 512);
  width!(u1024, 1024);
  width!(u4096, 4096);
}

fn text(c: &mut Criterion) {
  fn display<T: Display>(b: &mut Bencher<'_>, value: &T) {
    let mut buf = value.to_string();
    b.iter(|| {
      buf.clear();
      write!(buf, "{}", black_box(value)).unwrap();
      black_box(buf.as_str());
    });
  }

  macro_rules! width {
    ($ty:ty, $bits:literal) => {
      width!($ty, $bits, <$ty>::from_le_bytes([0xb7; $bits / 8]))
    };
    ($ty:ty, $bits:literal, $dense:expr) => {{
      let mut group = c.benchmark_group(concat!("text/u", stringify!($bits)));
      group.warm_up_time(Duration::from_millis(80));
      group.measurement_time(Duration::from_millis(400));
      group.sampling_mode(criterion::SamplingMode::Flat);
      let dense = $dense;
      let short = <$ty>::from(0x1234_5679u32);
      let exp = $bits * 30103u32 / 100000;
      let power = <$ty>::from(10u8).checked_pow(exp).unwrap();
      let cases = [("dense", dense), ("short", short), ("power", power)];
      let magnitudes = [("digits_21", 10u128.pow(20)), ("digits_39", u128::MAX)]
        .into_iter()
        .filter_map(|(case, x)| <$ty>::try_from(x).ok().map(|v| (case, v)));
      for (case, value) in cases.into_iter().chain(magnitudes) {
        group.bench_with_input(BenchmarkId::new("display", case), &value, display);
        group.bench_with_input(BenchmarkId::new("to_string", case), &value, |b, x| {
          b.iter(|| black_box(x).to_string());
        });
        group.bench_with_input(BenchmarkId::new("lower_exp", case), &value, |b, x| {
          b.iter(|| format!("{:e}", black_box(x)));
        });
        #[cfg(any(feature = "std", feature = "alloc"))]
        for radix in [3, 10, 16, 36] {
          group.bench_with_input(
            BenchmarkId::new(format!("to_str_radix_{radix}"), case),
            &value,
            |b, x| b.iter(|| FixedInteger::to_str_radix(black_box(x), black_box(radix))),
          );
        }
        #[cfg(any(feature = "std", feature = "alloc"))]
        group.bench_with_input(BenchmarkId::new("to_radix_be_10", case), &value, |b, x| {
          b.iter(|| UnsignedDigits::to_radix_be(black_box(x), 10));
        });
        #[cfg(any(feature = "std", feature = "alloc"))]
        group.bench_with_input(BenchmarkId::new("to_base_be_1000", case), &value, |b, x| {
          b.iter(|| UnsignedDigits::to_base_be(black_box(x), 1000).fold(0, u64::wrapping_add));
        });
      }
      group.finish();
    }};
  }

  type Wide = Uint<U65536>;
  width!(u64, 64);
  width!(u128, 128);
  width!(u256, 256);
  width!(u512, 512);
  width!(u1024, 1024);
  width!(u4096, 4096);
  width!(Wide, 65536, Wide::from_limbs([0xb7b7_b7b7_b7b7_b7b7; 1024]));

  fn decimals<T: Display>(c: &mut Criterion, name: &str, cases: [(&str, T); 3]) {
    let mut group = c.benchmark_group(name);
    group.warm_up_time(Duration::from_millis(80));
    group.measurement_time(Duration::from_millis(400));
    group.sampling_mode(criterion::SamplingMode::Flat);
    for (case, value) in cases {
      group.bench_with_input(BenchmarkId::new("display", case), &value, display);
    }
    group.finish();
  }

  type Price = Decimal<U16, U2, i64>;
  type Quantity = Decimal<U36, U2, i128>;
  decimals(
    c,
    "text/Decimal_i64",
    [
      ("digits_6", Price::from_repr(123_456).unwrap()),
      ("digits_12", Price::from_repr(123_456_789_123).unwrap()),
      (
        "digits_18",
        Price::from_repr(123_456_789_123_456_789).unwrap(),
      ),
    ],
  );
  decimals(
    c,
    "text/Decimal_i128",
    [
      ("digits_6", Quantity::from_repr(123_456).unwrap()),
      (
        "digits_21",
        Quantity::from_repr(123_456_789_012_345_678_901).unwrap(),
      ),
      (
        "digits_38",
        Quantity::from_repr(12_345_678_901_234_567_890_123_456_789_012_345_678).unwrap(),
      ),
    ],
  );
}

fn parse(c: &mut Criterion) {
  fn digits<T: UnsignedDigits>(value: &T, radix: u32) -> Vec<u8> {
    let mut v: Vec<_> = value.to_base_le(radix.into()).map(|d| d as u8).collect();
    v.reverse();
    v
  }

  macro_rules! width {
    ($ty:ty, $bits:literal) => {{
      let mut group = c.benchmark_group(concat!("parse/u", stringify!($bits)));
      group.warm_up_time(Duration::from_millis(80));
      group.measurement_time(Duration::from_millis(400));
      group.sampling_mode(criterion::SamplingMode::Flat);
      for radix in [10, 3, 16, 36] {
        let max = digits(&<$ty>::MAX, radix);
        let short = digits(&<$ty>::from(0x1234_5679u32), radix);
        let mut padded = vec![0; 64];
        padded.extend_from_slice(&max);
        let mut invalid = max.clone();
        *invalid.last_mut().unwrap() = u8::MAX;
        for (case, raw) in [
          ("max", max),
          ("short", short),
          ("padded", padded),
          ("invalid", invalid),
        ] {
          let s: String = raw
            .iter()
            .map(|&d| char::from_digit(d.into(), radix).unwrap_or('!'))
            .collect();
          if radix == 10 {
            group.bench_with_input(BenchmarkId::new("from_str", case), &s, |b, x| {
              b.iter(|| black_box(x.as_str()).parse::<$ty>());
            });
            group.bench_with_input(BenchmarkId::new("from_radix_be_10", case), &raw, |b, x| {
              b.iter(|| {
                <$ty as UnsignedDigits>::checked_from_radix_be(black_box(x.as_slice()), 10)
              });
            });
          } else {
            group.bench_with_input(
              BenchmarkId::new(format!("from_str_radix_{radix}"), case),
              &s,
              |b, x| {
                b.iter(|| <$ty>::from_str_radix(black_box(x.as_str()), black_box(radix)));
              },
            );
          }
        }
      }
      group.finish();
    }};
  }
  width!(u64, 64);
  width!(u128, 128);
  width!(u256, 256);
  width!(u512, 512);
  width!(u1024, 1024);
  width!(u4096, 4096);
  width!(Uint<U65536>, 65536);
}

criterion_group! {
  name = integers;
  config = Criterion::default()
    .without_plots()
    .sample_size(20)
    .warm_up_time(Duration::from_millis(150))
    .measurement_time(Duration::from_millis(650))
    .nresamples(2_000);
  targets = roots, logarithms, text, parse
}
criterion_main!(integers);
