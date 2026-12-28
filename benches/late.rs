//! Late-failing integer operations on inline and boxed storages across small and wide widths.

use std::{hint::black_box, time::Duration};

use criterion::{Criterion, criterion_group, criterion_main};
use karat::{
  Uint,
  traits::{CheckedOps, FixedInteger, FromLimbs, IntegerMath, IntegerOne, ModularOps, WrappingOps},
  typenum::{U256, U4096, U8192, U65536},
};

macro_rules! measure {
  ($group:ident, $label:literal, $expr:expr) => {
    $group.bench_function($label, |b| {
      b.iter(|| {
        let result = $expr;
        black_box(&result);
      });
    });
  };
}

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

fn late_bench(c: &mut Criterion) {
  macro_rules! rows {
    ($kind:literal, $bits:ty, $n:literal, $repr:ty) => {{
      type U = Uint<$bits, $repr>;
      let mut group = c.benchmark_group(format!("late_{}_{}", $kind, U::BITS));
      if U::BITS >= 4096 {
        group
          .sample_size(10)
          .warm_up_time(Duration::from_millis(20))
          .measurement_time(Duration::from_millis(100));
      }

      let half = $n / 2;
      let quarter = $n / 4;

      let add_a = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        $n,
        3,
        0x3fff_ffff_ffff_ffff,
        0x3500_0000_0000_0000,
        1,
      ));
      let add_b = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        $n,
        7,
        0x3fff_ffff_ffff_ffff,
        0x2400_0000_0000_0000,
        1,
      ));
      let add_over_a = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        $n,
        11,
        0x0fff_ffff_ffff_ffff,
        0xb000_0000_0000_0000,
        1,
      ));
      let add_over_b = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        $n,
        13,
        0x0fff_ffff_ffff_ffff,
        0x9000_0000_0000_0000,
        1,
      ));

      let mul_fits_a = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        half,
        17,
        0x3fff_ffff_ffff_ffff,
        0x3500_0000_0000_0000,
        1,
      ));
      let mul_fits_b = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        half,
        19,
        0x3fff_ffff_ffff_ffff,
        0x2300_0000_0000_0000,
        1,
      ));

      // s == bits + 1 and product < 2^bits: open_a has bits/2 + 1 bits (< 1.25 * 2^(bits/2)),
      // open_b has bits/2 bits (< 0.625 * 2^(bits/2)).
      let mut open_a_words = fill_pattern::<$n>(half, 23, 0x3fff_ffff_ffff_ffff, 0, 1);
      open_a_words[half] = 1;
      let mul_open_a = <U as FromLimbs>::from_limbs(open_a_words);
      let mul_open_b = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        half,
        29,
        0x0fff_ffff_ffff_ffff,
        0x9000_0000_0000_0000,
        1,
      ));
      assert!(CheckedOps::checked_add(&add_a, &add_b).is_some());
      assert!(CheckedOps::checked_add(&add_over_a, &add_over_b).is_none());
      assert!(CheckedOps::checked_mul(&mul_fits_a, &mul_fits_b).is_some());
      assert!(CheckedOps::checked_mul(&mul_open_a, &mul_open_b).is_some());

      let mul_over_a = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        $n,
        31,
        0x0fff_ffff_ffff_ffff,
        0xc000_0000_0000_0000,
        1,
      ));
      let mul_over_b = mul_fits_b.clone();

      let pow_base = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        quarter,
        37,
        0x3fff_ffff_ffff_ffff,
        0x3500_0000_0000_0000,
        1,
      ));

      let exact_den = mul_fits_b.clone();
      let exact_num = WrappingOps::wrapping_mul(&mul_fits_a, &exact_den);
      let mult_a = WrappingOps::wrapping_sub(&exact_num, &<U as IntegerOne>::one());

      let lcm_a = mul_fits_a.clone();
      let lcm_b = mul_fits_b.clone();

      let mod_odd = <U as FromLimbs>::from_limbs(fill_pattern::<$n>(
        $n,
        41,
        0x0fff_ffff_ffff_ffff,
        0xc700_0000_0000_0000,
        1,
      ));
      let mut inv_a_words =
        fill_pattern::<$n>($n, 43, 0x0fff_ffff_ffff_ffff, 0x6500_0000_0000_0000, 1);
      let inv_a = loop {
        let candidate = <U as FromLimbs>::from_limbs(inv_a_words);
        if ModularOps::checked_inv_mod(&candidate, &mod_odd).is_some() {
          break candidate;
        }
        inv_a_words[0] = inv_a_words[0].wrapping_add(2);
      };

      let three = U::from(3u8);
      let mod_odd_3 = WrappingOps::wrapping_mul(
        &<U as FromLimbs>::from_limbs(fill_pattern::<$n>(
          $n,
          47,
          0x1fff_ffff_ffff_ffff,
          0x2700_0000_0000_0000,
          1,
        )),
        &three,
      );
      let no_inv = WrappingOps::wrapping_mul(
        &<U as FromLimbs>::from_limbs(fill_pattern::<$n>(
          $n,
          53,
          0x1fff_ffff_ffff_ffff,
          0x1500_0000_0000_0000,
          1,
        )),
        &three,
      );
      assert!(ModularOps::checked_inv_mod(&no_inv, &mod_odd_3).is_none());

      let dec_str = exact_num.to_string();

      measure!(
        group,
        "checked_add_ok",
        CheckedOps::checked_add(black_box(&add_a), black_box(&add_b))
      );
      measure!(
        group,
        "checked_add_over",
        CheckedOps::checked_add(black_box(&add_over_a), black_box(&add_over_b))
      );
      measure!(
        group,
        "checked_mul_fits",
        CheckedOps::checked_mul(black_box(&mul_fits_a), black_box(&mul_fits_b))
      );
      measure!(
        group,
        "checked_mul_open",
        CheckedOps::checked_mul(black_box(&mul_open_a), black_box(&mul_open_b))
      );
      measure!(
        group,
        "checked_mul_over",
        CheckedOps::checked_mul(black_box(&mul_over_a), black_box(&mul_over_b))
      );
      measure!(
        group,
        "checked_pow",
        CheckedOps::checked_pow(black_box(&pow_base), black_box(3))
      );
      measure!(
        group,
        "div_exact",
        CheckedOps::checked_div_exact(black_box(&exact_num), black_box(&exact_den))
      );
      measure!(
        group,
        "next_multiple",
        CheckedOps::checked_next_multiple_of(black_box(&mult_a), black_box(&exact_den))
      );
      measure!(
        group,
        "checked_lcm",
        IntegerMath::checked_lcm(black_box(&lcm_a), black_box(&lcm_b))
      );
      measure!(
        group,
        "inv_mod",
        ModularOps::checked_inv_mod(black_box(&inv_a), black_box(&mod_odd))
      );
      measure!(
        group,
        "inv_mod_none",
        ModularOps::checked_inv_mod(black_box(&no_inv), black_box(&mod_odd_3))
      );
      measure!(
        group,
        "from_str",
        <U as FixedInteger>::from_str_radix(black_box(&dec_str), 10)
      );

      group.finish();
    }};
  }

  macro_rules! width {
    ($bits:ty, $n:literal) => {
      rows!("inline", $bits, $n, [u64; $n]);
      #[cfg(any(feature = "std", feature = "alloc"))]
      rows!("box", $bits, $n, Box<[u64; $n]>);
    };
  }

  width!(U256, 4);
  width!(U4096, 64);
  width!(U8192, 128);
  width!(U65536, 1024);
}

criterion_group! {
  name = benches;
  config = Criterion::default()
    .without_plots()
    .sample_size(16)
    .warm_up_time(Duration::from_millis(50))
    .measurement_time(Duration::from_millis(200))
    .nresamples(2_000);
  targets = late_bench
}
criterion_main!(benches);
