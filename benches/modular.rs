//! Modular and Montgomery arithmetic through the public traits.

use std::{hint::black_box, time::Duration};

use criterion::{Criterion, criterion_group, criterion_main};
use karat::{
  Uint,
  traits::{FromLimbs, ModularOps, UnsignedMath},
  typenum::{U64, U256, U512, U1024, U4096, U65536},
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

fn pattern<const N: usize>(mut state: u64, top: u64, low_or: u64, low_and: u64) -> [u64; N] {
  let mut words = [0u64; N];
  for word in &mut words {
    state = state
      .wrapping_mul(6_364_136_223_846_793_005)
      .wrapping_add(1);
    *word = state;
  }
  words[0] = (words[0] & low_and) | low_or;
  words[N - 1] = (words[N - 1] & 0x00ff_ffff_ffff_ffff) | top;
  words
}

fn modular_bench(c: &mut Criterion) {
  macro_rules! rows {
    ($kind:literal, $bits:ty, $n:literal, $repr:ty, $with_pow:expr) => {{
      type U = Uint<$bits, $repr>;
      let mut group = c.benchmark_group(format!("modular/{}/{}", $kind, U::BITS));
      if U::BITS >= 4096 {
        group
          .sample_size(10)
          .warm_up_time(Duration::from_millis(20))
          .measurement_time(Duration::from_millis(100));
      }
      let m_odd_words = pattern::<$n>(3, 0xc700_0000_0000_0000, 1, u64::MAX);
      let m_even_words = pattern::<$n>(7, 0xc700_0000_0000_0000, 4, !7u64);
      let a_words = pattern::<$n>(11, 0x6500_0000_0000_0000, 1, u64::MAX);
      let b_words = pattern::<$n>(22, 0x4300_0000_0000_0000, 1, u64::MAX);
      let m_odd = <U as FromLimbs>::from_limbs(m_odd_words);
      let m_even = <U as FromLimbs>::from_limbs(m_even_words);
      let a = <U as FromLimbs>::from_limbs(a_words);
      let b = <U as FromLimbs>::from_limbs(b_words);
      let inv = Uint::<U64>::new(m_odd_words[0])
        .inv_ring()
        .unwrap()
        .wrapping_neg()
        .wrapping_cast::<u64>();

      measure!(
        group,
        "add_mod",
        ModularOps::add_mod(black_box(&a), black_box(&b), black_box(&m_odd))
      );
      measure!(
        group,
        "sub_mod",
        ModularOps::sub_mod(black_box(&a), black_box(&b), black_box(&m_odd))
      );
      measure!(
        group,
        "mul_mod",
        ModularOps::mul_mod(black_box(&a), black_box(&b), black_box(&m_odd))
      );
      measure!(
        group,
        "mul_redc",
        UnsignedMath::mul_redc(
          black_box(&a),
          black_box(&b),
          black_box(&m_odd),
          black_box(inv),
        )
      );
      measure!(
        group,
        "square_redc",
        UnsignedMath::square_redc(black_box(&a), black_box(&m_odd), black_box(inv))
      );
      measure!(group, "inv_ring", UnsignedMath::inv_ring(black_box(&m_odd)));

      if $with_pow {
        let mut e17 = [0u64; $n];
        e17[0] = 65_537;
        let exp17 = <U as FromLimbs>::from_limbs(e17);

        let mut e64 = [0u64; $n];
        e64[0] = 0xc3a5_c85c_97cb_3127;
        let exp64 = <U as FromLimbs>::from_limbs(e64);

        let exp_full =
          <U as FromLimbs>::from_limbs(pattern::<$n>(61, 0xe900_0000_0000_0000, 1, u64::MAX));

        measure!(
          group,
          "pow_mod_17",
          ModularOps::pow_mod(black_box(&a), black_box(&exp17), black_box(&m_odd))
        );
        measure!(
          group,
          "pow_mod_64",
          ModularOps::pow_mod(black_box(&a), black_box(&exp64), black_box(&m_odd))
        );
        measure!(
          group,
          "pow_mod_full",
          ModularOps::pow_mod(black_box(&a), black_box(&exp_full), black_box(&m_odd))
        );
        measure!(
          group,
          "pow_mod_even",
          ModularOps::pow_mod(black_box(&a), black_box(&exp_full), black_box(&m_even))
        );
      }
      group.finish();
    }};
  }

  macro_rules! width {
    ($bits:ty, $n:literal, $with_pow:expr) => {
      rows!("inline", $bits, $n, [u64; $n], $with_pow);
      #[cfg(any(feature = "std", feature = "alloc"))]
      rows!("box", $bits, $n, Box<[u64; $n]>, $with_pow);
    };
  }

  width!(U64, 1, true);
  width!(U256, 4, true);
  width!(U512, 8, true);
  width!(U1024, 16, true);
  width!(U4096, 64, true);
  width!(U65536, 1024, false);
}

criterion_group! {
  name = benches;
  config = Criterion::default()
    .without_plots()
    .sample_size(16)
    .warm_up_time(Duration::from_millis(50))
    .measurement_time(Duration::from_millis(200))
    .nresamples(2_000);
  targets = modular_bench
}
criterion_main!(benches);
