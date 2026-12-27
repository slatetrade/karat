//! Public integer roots. Input construction and the power for each boundary pair are untimed.

use std::{hint::black_box, time::Duration};

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use karat::{traits::IntegerMath, u256, u512, u1024, u4096};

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

criterion_group! {
  name = integers;
  config = Criterion::default()
    .without_plots()
    .sample_size(20)
    .warm_up_time(Duration::from_millis(150))
    .measurement_time(Duration::from_millis(650))
    .nresamples(2_000);
  targets = roots
}
criterion_main!(integers);
