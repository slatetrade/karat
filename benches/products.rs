//! Integer results over the public traits, including paired division from `num-traits`.

use std::{hint::black_box, time::Duration};

use criterion::{Criterion, criterion_group, criterion_main};
use karat::{
  Int, Uint,
  traits::{CheckedOps, FromLimbs, IntegerMath, UnsignedMath, WrappingOps},
  typenum::{U64, U256, U512, U1024, U4096, U65536},
};
use num_traits::Euclid;

macro_rules! measure {
  ($group:ident, $label:expr, $expr:expr) => {
    $group.bench_function($label, |b| {
      b.iter(|| {
        let result = $expr;
        black_box(&result);
      });
    });
  };
}

macro_rules! division {
  ($group:ident, $a:ident, $d:ident, $length:literal) => {
    measure!(
      $group,
      concat!("div_", $length),
      black_box(&$a) / black_box(&$d)
    );
    measure!(
      $group,
      concat!("rem_", $length),
      black_box(&$a) % black_box(&$d)
    );
    measure!(
      $group,
      concat!("both_", $length),
      Euclid::div_rem_euclid(black_box(&$a), black_box(&$d))
    );
    measure!(
      $group,
      concat!("multiple_", $length),
      UnsignedMath::is_multiple_of(black_box(&$a), black_box(&$d))
    );
  };
  (digit, $group:ident, $a:ident, $d:ident) => {
    measure!($group, "div_digit", black_box(&$a) / black_box(&$d));
    measure!(
      $group,
      "both_digit",
      Euclid::div_rem_euclid(black_box(&$a), black_box(&$d))
    );
  };
}

// A double-width result must itself have a default storage. Keep the expensive
// repeated products and lifts out of the largest group as well.
macro_rules! arithmetic {
  (wide, $g:ident, $a:ident, $x:ident, $full:ident, $limb:ident) => {
    measure!(
      $g,
      "wrapping_mul_limb",
      WrappingOps::wrapping_mul(black_box(&$a), black_box(&$limb))
    );
    measure!($g, "isqrt_limb", IntegerMath::isqrt(black_box(&$limb)));
  };
  (regular, $g:ident, $a:ident, $x:ident, $full:ident, $limb:ident) => {
    measure!(
      $g,
      "wrapping_mul",
      WrappingOps::wrapping_mul(black_box(&$a), black_box(&$full))
    );
    measure!(
      $g,
      "widening_mul",
      black_box(&$x).widening_mul(black_box(&$x))
    );
    measure!(
      $g,
      "pow_short",
      WrappingOps::wrapping_pow(black_box(&$a), black_box(3))
    );
    measure!(
      $g,
      "pow_long",
      WrappingOps::wrapping_pow(black_box(&$x), black_box(0xa539_b6c7))
    );
    measure!($g, "isqrt", IntegerMath::isqrt(black_box(&$a)));
    measure!(
      $g,
      "fifth_root",
      IntegerMath::nth_root(black_box(&$x), black_box(5))
    );
  };
}

fn products(c: &mut Criterion) {
  macro_rules! rows {
    ($kind:literal, $bits:ty, $n:literal, $repr:ty, $size:ident) => {{
      type U = Uint<$bits, $repr>;
      type I = Int<$bits, $repr>;
      let mut group = c.benchmark_group(format!("products/{}/{}", $kind, U::BITS));
      let words = [0xdad5_c1e7_af38_7491u64; $n];
      let a = <U as FromLimbs>::from_limbs(words);
      let x = <I as FromLimbs>::from_limbs(words);
      let full = <U as FromLimbs>::from_limbs([0x91b5_79ae_5369_bd73; $n]);
      let mut limbs = [0; $n];
      limbs[0] = 0x41f9_ba97_e241_6a53;
      let limb = <U as FromLimbs>::from_limbs(limbs);
      let half_bits = U::BITS as usize / 2;
      limbs[..half_bits / 64].fill(0xf3a1_2369_ac53_409b);
      if !half_bits.is_multiple_of(64) {
        limbs[half_bits / 64] = 0xe541_cda7;
      }
      let half = <U as FromLimbs>::from_limbs(limbs);
      let positive = <I as FromLimbs>::from_limbs(limbs);
      let digit = WrappingOps::wrapping_shr(&full, 10);
      arithmetic!($size, group, a, x, full, limb);
      division!(group, a, limb, "limb");
      division!(group, a, half, "half");
      division!(group, a, full, "full");
      division!(digit, group, a, digit);
      measure!(
        group,
        "euclid_negative",
        IntegerMath::div_euclid(black_box(&x), black_box(&positive))
      );
      if U::BITS <= 1024 {
        let short = U::from(97u8);
        let small = U::from(7u8);
        measure!(group, "short_div", black_box(&short) / black_box(&small));
      }
      if U::BITS == 256 {
        let multiple = WrappingOps::wrapping_shl(&half, 63);
        measure!(group, "below", black_box(&limb) / black_box(&full));
        measure!(
          group,
          "floor",
          IntegerMath::div_floor(black_box(&x), black_box(&positive))
        );
        measure!(
          group,
          "ceil",
          IntegerMath::div_ceil(black_box(&a), black_box(&half))
        );
        measure!(
          group,
          "rem_euclid",
          IntegerMath::rem_euclid(black_box(&x), black_box(&positive))
        );
        measure!(
          group,
          "exact",
          CheckedOps::checked_div_exact(black_box(&multiple), black_box(&half))
        );
        measure!(
          group,
          "next_multiple",
          CheckedOps::checked_next_multiple_of(black_box(&a), black_box(&half))
        );
      }
      group.finish();
    }};
  }

  macro_rules! width {
    ($bits:ty, $n:literal, $size:ident) => {
      rows!("inline", $bits, $n, [u64; $n], $size);
      #[cfg(any(feature = "std", feature = "alloc"))]
      rows!("box", $bits, $n, Box<[u64; $n]>, $size);
    };
  }

  width!(U64, 1, regular);
  width!(U256, 4, regular);
  width!(U512, 8, regular);
  width!(U1024, 16, regular);
  width!(U4096, 64, regular);
  width!(U65536, 1024, wide);
}

criterion_group! {
  name = benches;
  config = Criterion::default()
    .without_plots()
    .sample_size(16)
    .warm_up_time(Duration::from_millis(50))
    .measurement_time(Duration::from_millis(200))
    .nresamples(2_000);
  targets = products
}
criterion_main!(benches);
