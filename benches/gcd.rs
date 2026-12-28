//! Greatest common divisor and extended GCD through the public traits.

use std::{hint::black_box, time::Duration};

use criterion::{Criterion, criterion_group, criterion_main};
use karat::{
  Int, Uint,
  traits::{ExtendedGcd, FixedInteger, FromLimbs, IntegerMath},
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

fn gcd_bench(c: &mut Criterion) {
  macro_rules! rows {
    ($kind:literal, $bits:ty, $n:literal, $repr:ty) => {{
      type U = Uint<$bits, $repr>;
      type I = Int<$bits, $repr>;
      let mut group = c.benchmark_group(format!("gcd/{}/{}", $kind, U::BITS));
      if U::BITS == 65536 {
        group
          .sample_size(10)
          .warm_up_time(Duration::from_millis(20))
          .measurement_time(Duration::from_millis(100));
      }
      let words = [0xdad5_c1e7_af38_7491u64; $n];
      let a = <U as FromLimbs>::from_limbs(words);
      let full = <U as FromLimbs>::from_limbs([0x91b5_79ae_5369_bd73; $n]);
      let zero = <U as FixedInteger>::zero();
      let mut limbs = [0u64; $n];
      limbs[0] = 0x41f9_ba97_e241_6a53;
      let limb = <U as FromLimbs>::from_limbs(limbs);
      let half_bits = U::BITS as usize / 2;
      limbs[..half_bits / 64].fill(0xf3a1_2369_ac53_409b);
      if !half_bits.is_multiple_of(64) {
        limbs[half_bits / 64] = 0xe541_cda7;
      }
      let half = <U as FromLimbs>::from_limbs(limbs);
      let neg = <I as FromLimbs>::from_limbs(words);
      let pos = <I as FromLimbs>::from_limbs([0x51b5_79ae_5369_bd73; $n]);

      measure!(
        group,
        "gcd_full",
        IntegerMath::gcd(black_box(&a), black_box(&full))
      );
      measure!(
        group,
        "gcd_half",
        IntegerMath::gcd(black_box(&a), black_box(&half))
      );
      measure!(
        group,
        "gcd_limb",
        IntegerMath::gcd(black_box(&a), black_box(&limb))
      );
      measure!(
        group,
        "gcd_zero",
        IntegerMath::gcd(black_box(&a), black_box(&zero))
      );
      measure!(
        group,
        "ext_full",
        ExtendedGcd::extended_gcd(black_box(&a), black_box(&full))
      );
      measure!(
        group,
        "ext_half",
        ExtendedGcd::extended_gcd(black_box(&a), black_box(&half))
      );
      measure!(
        group,
        "signed_gcd",
        IntegerMath::gcd(black_box(&neg), black_box(&pos))
      );
      measure!(
        group,
        "signed_ext",
        ExtendedGcd::extended_gcd(black_box(&neg), black_box(&pos))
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

  width!(U64, 1);
  width!(U256, 4);
  width!(U512, 8);
  width!(U1024, 16);
  width!(U4096, 64);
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
  targets = gcd_bench
}
criterion_main!(benches);
