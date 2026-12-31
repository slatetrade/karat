//! Compound assignments and owned-operand integer operators on inline and boxed storages across
//! small and wide widths.

use std::{
  hint::black_box,
  time::{Duration, Instant},
};

use criterion::{Criterion, criterion_group, criterion_main};
use karat::{
  Int, Saturating, Uint, Wrapping,
  traits::{CheckedOps, FromLimbs},
  typenum::{U256, U4096, U8192, U65536},
};

fn fill_pattern<const N: usize>(
  count: usize,
  mut state: u64,
  top_mask: u64,
  top_or: u64,
  low_or: u64,
) -> [u64; N] {
  let mut words = [0u64; N];
  for word in &mut words[..count] {
    state = state
      .wrapping_mul(6_364_136_223_846_793_005)
      .wrapping_add(1);
    *word = state;
  }
  words[0] |= low_or;
  words[count - 1] = (words[count - 1] & top_mask) | top_or;
  words
}

macro_rules! measure_reset {
  ($group:ident, $label:literal, $init:expr, $batch:expr, |$acc:ident| $step:expr) => {{
    let init = $init;
    let mut buf: Vec<_> = (0..$batch).map(|_| init.clone()).collect();
    $group.bench_function($label, |b| {
      b.iter_custom(|mut remaining| {
        let mut total = Duration::ZERO;
        while remaining > 0 {
          let chunk = (remaining as usize).min(buf.len());
          for item in &mut buf[..chunk] {
            item.clone_from(&init);
          }
          let start = Instant::now();
          for $acc in &mut buf[..chunk] {
            $step;
            black_box(&*$acc);
          }
          total += start.elapsed();
          remaining -= chunk as u64;
        }
        total
      });
    });
  }};
}

fn assign_bench(c: &mut Criterion) {
  macro_rules! rows {
    ($kind:literal, $bits:ty, $n:literal, $repr:ty, $batch:literal) => {{
      type U = Uint<$bits, $repr>;
      type I = Int<$bits, $repr>;
      let mut group = c.benchmark_group(format!("assign_{}_{}", $kind, U::BITS));
      if U::BITS >= 4096 {
        group
          .sample_size(10)
          .warm_up_time(Duration::from_millis(20))
          .measurement_time(Duration::from_millis(100));
      }

      let half = $n / 2;

      // Top limb of `step` is 0 so repeated non-wrapping additions/subtractions stay far inside
      // range while propagating carries/borrows through `N - 1` limbs every iteration.
      let mut step_words = fill_pattern::<$n>($n - 1, 7, u64::MAX, 0, 1);
      step_words[$n - 1] = 0;
      let step = <U as FromLimbs>::from_limbs(step_words);

      let add_init = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        $n,
        3,
        0x0fff_ffff_ffff_ffff,
        0x1000_0000_0000_0000,
        1,
      ));
      let sub_init = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        $n,
        5,
        0x0fff_ffff_ffff_ffff,
        0xe000_0000_0000_0000,
        1,
      ));
      let sub_hi = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        $n,
        11,
        0x0fff_ffff_ffff_ffff,
        0xb500_0000_0000_0000,
        1,
      ));
      let sub_lo = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        $n,
        13,
        0x0fff_ffff_ffff_ffff,
        0x3500_0000_0000_0000,
        1,
      ));
      let int_init = <I as FromLimbs>::from_limbs(fill_pattern::<$n>(
        $n,
        17,
        0x3fff_ffff_ffff_ffff,
        0x3500_0000_0000_0000,
        1,
      ));
      let full_b = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        $n,
        19,
        u64::MAX,
        0x9000_0000_0000_0000,
        1,
      ));

      let mul_a = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        half,
        23,
        0x3fff_ffff_ffff_ffff,
        0x3500_0000_0000_0000,
        1,
      ));
      let mul_b = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        half,
        29,
        0x3fff_ffff_ffff_ffff,
        0x2300_0000_0000_0000,
        1,
      ));
      let div_num = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        $n,
        31,
        0x0fff_ffff_ffff_ffff,
        0xc500_0000_0000_0000,
        1,
      ));
      let shift = U::BITS / 3;

      assert!(CheckedOps::checked_add(&add_init, &step).is_some());
      assert!(CheckedOps::checked_sub(&sub_init, &step).is_some());
      assert!(CheckedOps::checked_sub(&sub_hi, &sub_lo).is_some());
      assert!(CheckedOps::checked_mul(&mul_a, &mul_b).is_some());

      group.bench_function("add_assign", |b| {
        let mut acc = add_init.clone();
        b.iter_custom(|iters| {
          acc.clone_from(&add_init);
          let start = Instant::now();
          for _ in 0..iters {
            *black_box(&mut acc) += black_box(&step);
          }
          let elapsed = start.elapsed();
          black_box(&acc);
          elapsed
        });
      });

      group.bench_function("sub_assign", |b| {
        let mut acc = sub_init.clone();
        b.iter_custom(|iters| {
          acc.clone_from(&sub_init);
          let start = Instant::now();
          for _ in 0..iters {
            *black_box(&mut acc) -= black_box(&step);
          }
          let elapsed = start.elapsed();
          black_box(&acc);
          elapsed
        });
      });

      group.bench_function("rsub_owned", |b| {
        b.iter_custom(|iters| {
          let mut x = sub_lo.clone();
          let start = Instant::now();
          for _ in 0..iters {
            x = black_box(&sub_hi) - x;
            black_box(&x);
          }
          let elapsed = start.elapsed();
          black_box(&x);
          elapsed
        });
      });

      group.bench_function("neg_owned", |b| {
        b.iter_custom(|iters| {
          let mut x = int_init.clone();
          let start = Instant::now();
          for _ in 0..iters {
            x = -x;
            black_box(&x);
          }
          let elapsed = start.elapsed();
          black_box(&x);
          elapsed
        });
      });

      group.bench_function("xor_assign", |b| {
        let mut acc = add_init.clone();
        b.iter(|| {
          *black_box(&mut acc) ^= black_box(&full_b);
          black_box(&acc);
        });
      });

      group.bench_function("not_owned", |b| {
        b.iter_custom(|iters| {
          let mut x = add_init.clone();
          let start = Instant::now();
          for _ in 0..iters {
            x = !x;
            black_box(&x);
          }
          let elapsed = start.elapsed();
          black_box(&x);
          elapsed
        });
      });

      measure_reset!(group, "shl_assign", add_init.clone(), $batch, |acc| {
        *black_box(&mut *acc) <<= black_box(shift);
      });

      measure_reset!(group, "shr_assign", div_num.clone(), $batch, |acc| {
        *black_box(&mut *acc) >>= black_box(shift);
      });

      measure_reset!(group, "mul_assign", mul_a.clone(), $batch, |acc| {
        *black_box(&mut *acc) *= black_box(&mul_b);
      });

      measure_reset!(group, "div_assign", div_num.clone(), $batch, |acc| {
        *black_box(&mut *acc) /= black_box(&mul_b);
      });

      measure_reset!(group, "rem_assign", div_num.clone(), $batch, |acc| {
        *black_box(&mut *acc) %= black_box(&mul_b);
      });

      let wrap_b = Wrapping(full_b.clone());
      group.bench_function("wrapping_add_assign", |b| {
        let mut acc = Wrapping(add_init.clone());
        b.iter(|| {
          *black_box(&mut acc) += black_box(&wrap_b);
          black_box(&acc);
        });
      });

      let sat_step = Saturating(step.clone());
      let sat_init = Saturating(sub_init.clone());
      group.bench_function("saturating_sub_assign", |b| {
        let mut acc = sat_init.clone();
        b.iter_custom(|iters| {
          acc.clone_from(&sat_init);
          let start = Instant::now();
          for _ in 0..iters {
            *black_box(&mut acc) -= black_box(&sat_step);
          }
          let elapsed = start.elapsed();
          black_box(&acc);
          elapsed
        });
      });

      group.finish();
    }};
  }

  macro_rules! width {
    ($bits:ty, $n:literal, $batch:literal) => {
      rows!("inline", $bits, $n, [u64; $n], $batch);
      #[cfg(any(feature = "std", feature = "alloc"))]
      rows!("box", $bits, $n, Box<[u64; $n]>, $batch);
    };
  }

  width!(U256, 4, 1024);
  width!(U4096, 64, 32);
  width!(U8192, 128, 16);
  width!(U65536, 1024, 4);
}

criterion_group! {
  name = benches;
  config = Criterion::default()
    .without_plots()
    .sample_size(16)
    .warm_up_time(Duration::from_millis(50))
    .measurement_time(Duration::from_millis(200))
    .nresamples(2_000);
  targets = assign_bench
}
criterion_main!(benches);
