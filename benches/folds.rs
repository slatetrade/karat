//! `Sum` and `Product` folds on inline and boxed integer storages across small and wide widths.

use std::{
  hint::black_box,
  time::{Duration, Instant},
};

use criterion::{Criterion, criterion_group, criterion_main};
use karat::{
  Uint, Wrapping,
  traits::{FixedInteger, FromLimbs},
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

fn fill_bits<const N: usize>(bit_count: u32, mut state: u64) -> [u64; N] {
  let mut words = [0u64; N];
  let full = (bit_count / 64) as usize;
  let rem = bit_count % 64;
  let len = full + usize::from(rem != 0);
  for word in &mut words[..len] {
    state = state
      .wrapping_mul(6_364_136_223_846_793_005)
      .wrapping_add(1);
    *word = state;
  }
  if rem != 0 {
    let mask = (1u64 << rem) - 1;
    let top_bit = 1u64 << (rem - 1);
    words[len - 1] = (words[len - 1] & mask) | top_bit;
  } else if len > 0 {
    words[len - 1] |= 1u64 << 63;
  }
  words[0] |= 1;
  words
}

fn folds_bench(c: &mut Criterion) {
  const ITEMS: usize = 16;
  const PRIMES: [u64; ITEMS] = [3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53, 59];

  macro_rules! rows {
    ($kind:literal, $bits:ty, $n:literal, $repr:ty, $batch:literal) => {{
      type U = Uint<$bits, $repr>;
      let mut group = c.benchmark_group(format!("folds_{}_{}", $kind, U::BITS));
      if U::BITS >= 4096 {
        group
          .sample_size(10)
          .warm_up_time(Duration::from_millis(20))
          .measurement_time(Duration::from_millis(100));
      }

      // 16 values whose sum propagates carries through every limb without overflowing `U::BITS`.
      let sum_items: Vec<U> = (0..ITEMS)
        .map(|i| {
          <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
            $n,
            11 + (i as u64) * 37,
            0x07ff_ffff_ffff_ffff,
            0x0100_0000_0000_0000,
            1,
          ))
        })
        .collect();

      let wrap_items: Vec<Wrapping<U>> = (0..ITEMS)
        .map(|i| {
          Wrapping(<U as FromLimbs>::from_limbs(fill_pattern::<$n>(
            $n,
            97 + (i as u64) * 53,
            u64::MAX,
            0x9000_0000_0000_0000,
            1,
          )))
        })
        .collect();

      let short_items: Vec<U> = PRIMES
        .iter()
        .map(|&p| {
          let mut words = [0u64; $n];
          words[0] = p;
          <U as FromLimbs>::from_limbs(words)
        })
        .collect();

      // 16 factors of `U::BITS / 17` bits each: product stays below `U::BITS` while growing into
      // wide multi-limb products at 4096, 8192 and 65536 bits.
      let factor_bits = U::BITS / 17;
      let long_items: Vec<U> = (0..ITEMS)
        .map(|i| <U as FromLimbs>::from_limbs(fill_bits::<$n>(factor_bits, 211 + (i as u64) * 71)))
        .collect();

      assert_ne!(sum_items.iter().sum::<U>(), <U as FixedInteger>::zero());
      assert_ne!(
        short_items.iter().product::<U>(),
        <U as FixedInteger>::zero()
      );
      assert_ne!(
        long_items.iter().product::<U>(),
        <U as FixedInteger>::zero()
      );

      {
        let mut pool: Vec<Option<U>> = vec![None; $batch * ITEMS];
        let mut results: Vec<U> = Vec::with_capacity($batch);
        group.bench_function("sum_owned", |b| {
          b.iter_custom(|mut remaining| {
            let mut total = Duration::ZERO;
            while remaining > 0 {
              let chunk = (remaining as usize).min($batch);
              results.clear();
              for i in 0..chunk {
                for j in 0..ITEMS {
                  pool[i * ITEMS + j] = Some(sum_items[j].clone());
                }
              }
              let start = Instant::now();
              for slice in pool[..chunk * ITEMS].chunks_mut(ITEMS) {
                let sum = slice
                  .iter_mut()
                  .map(|slot| slot.take().expect("slot initialized"))
                  .sum::<U>();
                results.push(black_box(sum));
              }
              total += start.elapsed();
              remaining -= chunk as u64;
            }
            total
          });
        });
      }

      group.bench_function("sum_borrowed", |b| {
        b.iter(|| black_box(black_box(&sum_items).iter().sum::<U>()));
      });

      group.bench_function("product_short", |b| {
        b.iter(|| black_box(black_box(&short_items).iter().product::<U>()));
      });

      group.bench_function("product_long", |b| {
        b.iter(|| black_box(black_box(&long_items).iter().product::<U>()));
      });

      group.bench_function("wrapping_sum", |b| {
        b.iter(|| black_box(black_box(&wrap_items).iter().sum::<Wrapping<U>>()));
      });

      group.finish();
    }};
  }

  rows!("inline", U256, 4, [u64; 4], 64);
  rows!("inline", U4096, 64, [u64; 64], 16);
  rows!("inline", U8192, 128, [u64; 128], 8);
  rows!("inline", U65536, 1024, [u64; 1024], 4);

  rows!("box", U256, 4, Box<[u64; 4]>, 64);
  rows!("box", U4096, 64, Box<[u64; 64]>, 16);
  rows!("box", U8192, 128, Box<[u64; 128]>, 8);
  rows!("box", U65536, 1024, Box<[u64; 1024]>, 4);
}

criterion_group!(benches, folds_bench);
criterion_main!(benches);
