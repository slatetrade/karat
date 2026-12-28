//! Direct source reads and casts through the public traits.
//! Filter by `sources/inline/` or `sources/box/`.

use std::{hint::black_box, time::Duration};

use criterion::{Criterion, criterion_group, criterion_main};
use karat::{
  Int, RoundingMode, Uint,
  traits::{
    ArrayInteger, BoundedCastFrom, CheckedCastFrom, FixedInteger, IntegerBytes, IntegerFloat,
    WidenFrom,
  },
  typenum::{U32, U64, U128, U256, U512, U1024, U2048, U4096, U8192, U32768, U65536, U131072},
};

// Observe the result in place, including flags and the storage behind a pointer.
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

fn sources(c: &mut Criterion) {
  macro_rules! rows {
    (
      $kind:literal,
      $bits:ty, $n:literal, $repr:ty,
      $half:ty, $half_n:literal, $half_repr:ty,
      $double:ty, $double_repr:ty
    ) => {{
      type U = Uint<$bits, $repr>;
      type I = Int<$bits, $repr>;
      type Half = Uint<$half, $half_repr>;
      type Double = Uint<$double, $double_repr>;

      let mut group = c.benchmark_group(format!("sources/{}/{}", $kind, U::BITS));
      let limbs_ok = vec![0xb579_ae53_69bd_7296u64; $n];
      let limbs_over = vec![u64::MAX; $n + 1];
      let bytes_ok = vec![0x55u8; $n * 8];
      let bytes_over = vec![0xffu8; $n * 8 + 1];

      let u_val = <U as ArrayInteger>::checked_from_limbs_slice(&limbs_ok).unwrap();
      let half_src = <Half as ArrayInteger>::wrapping_from_limbs_slice(&limbs_ok[..$half_n]);
      let double_fit = <Double as WidenFrom<&U>>::widen_from(&u_val);
      let double_over = <Double as FixedInteger>::max_value();
      let exp = (U::BITS.min(1000) as i32) - 4;
      let float_pos = 2.0f64.powi(exp) + 0.5;
      let float_neg = -float_pos;

      measure!(
        group,
        "checked_le_bytes",
        <U as IntegerBytes>::checked_from_le_slice(black_box(&bytes_ok))
      );
      measure!(
        group,
        "checked_be_bytes",
        <U as IntegerBytes>::checked_from_be_slice(black_box(&bytes_ok))
      );
      measure!(
        group,
        "wrapping_le_bytes",
        <U as IntegerBytes>::wrapping_from_le_slice(black_box(&bytes_over))
      );
      measure!(
        group,
        "saturating_be_bytes",
        <U as IntegerBytes>::saturating_from_be_slice(black_box(&bytes_over))
      );
      measure!(
        group,
        "checked_limbs",
        <U as ArrayInteger>::checked_from_limbs_slice(black_box(&limbs_ok))
      );
      measure!(
        group,
        "wrapping_limbs",
        <U as ArrayInteger>::wrapping_from_limbs_slice(black_box(&limbs_over))
      );
      measure!(
        group,
        "saturating_limbs",
        <U as ArrayInteger>::saturating_from_limbs_slice(black_box(&limbs_over))
      );
      measure!(
        group,
        "cast_from_half",
        <U as WidenFrom<&Half>>::widen_from(black_box(&half_src))
      );
      measure!(
        group,
        "cast_from_double",
        <U as CheckedCastFrom<&Double>>::checked_cast_from(black_box(&double_fit))
      );
      measure!(
        group,
        "saturating_cast",
        <U as BoundedCastFrom<&Double>>::saturating_cast_from(black_box(&double_over))
      );
      measure!(
        group,
        "round_from_f64",
        <U as IntegerFloat>::round_from_f64(
          black_box(float_pos),
          black_box(RoundingMode::HalfEven)
        )
      );
      measure!(
        group,
        "round_from_f64_signed",
        <I as IntegerFloat>::round_from_f64(
          black_box(float_neg),
          black_box(RoundingMode::HalfEven)
        )
      );
      group.finish();
    }};
  }

  macro_rules! width {
    ($bits:ty, $n:literal, $half:ty, $half_n:literal, $double:ty, $double_n:literal) => {
      rows!(
        "inline",
        $bits,
        $n,
        [u64; $n],
        $half,
        $half_n,
        [u64; $half_n],
        $double,
        [u64; $double_n]
      );
      #[cfg(any(feature = "std", feature = "alloc"))]
      rows!(
        "box",
        $bits,
        $n,
        Box<[u64; $n]>,
        $half,
        $half_n,
        Box<[u64; $half_n]>,
        $double,
        Box<[u64; $double_n]>
      );
    };
  }

  width!(U64, 1, U32, 1, U128, 2);
  width!(U256, 4, U128, 2, U512, 8);
  width!(U512, 8, U256, 4, U1024, 16);
  width!(U2048, 32, U1024, 16, U4096, 64);
  width!(U4096, 64, U2048, 32, U8192, 128);
  width!(U65536, 1024, U32768, 512, U131072, 2048);
}

criterion_group! {
  name = benches;
  config = Criterion::default()
    .without_plots()
    .sample_size(16)
    .warm_up_time(Duration::from_millis(50))
    .measurement_time(Duration::from_millis(200))
    .nresamples(2_000);
  targets = sources
}
criterion_main!(benches);
