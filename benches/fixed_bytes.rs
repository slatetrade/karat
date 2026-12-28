//! Direct byte-sequence results through the public traits. Filter by `fixed_bytes/inline/` or
//! `fixed_bytes/box/`.

use std::{hint::black_box, time::Duration};

use criterion::{Criterion, criterion_group, criterion_main};
use karat::{
  FixedBytes,
  traits::FixedByteSeq,
  typenum::{U64, U256, U512, U2048, U4096, U65536},
};

// Observe the result in place, including the storage behind a pointer.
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

fn fixed_bytes(c: &mut Criterion) {
  macro_rules! rows {
    ($kind:literal, $bits:ty, $repr:ty) => {{
      type T = FixedBytes<$bits, $repr>;
      let mut group = c.benchmark_group(format!("fixed_bytes/{}/{}", $kind, T::BITS));
      let bytes_a: Vec<u8> = (0..T::BYTES)
        .map(|i| i.wrapping_mul(37).wrapping_add(0x5a) as u8)
        .collect();
      let bytes_b: Vec<u8> = (0..T::BYTES)
        .map(|i| i.wrapping_mul(73).wrapping_add(0xa5) as u8)
        .collect();
      let a = <T as FixedByteSeq>::try_from_slice(&bytes_a).unwrap();
      let b = <T as FixedByteSeq>::try_from_slice(&bytes_b).unwrap();
      let hex = a.to_string();
      let mut out = vec![0u8; T::BYTES];
      let shift = T::BITS / 3;

      measure!(group, "and", black_box(&a) & black_box(&b));
      measure!(group, "xor", black_box(&a) ^ black_box(&b));
      measure!(group, "not", !black_box(&a));
      measure!(group, "shl", black_box(&a) << black_box(shift));
      measure!(group, "shr", black_box(&a) >> black_box(shift));
      measure!(
        group,
        "rotate_left",
        FixedByteSeq::rotate_left(black_box(&a), black_box(shift))
      );
      measure!(
        group,
        "reverse_bits",
        FixedByteSeq::reverse_bits(black_box(&a))
      );
      measure!(group, "swap_bytes", FixedByteSeq::swap_bytes(black_box(&a)));
      measure!(
        group,
        "from_hex",
        <T as FixedByteSeq>::try_from_hex_str(black_box(hex.as_str()))
      );
      measure!(group, "parse", black_box(hex.as_str()).parse::<T>());
      measure!(
        group,
        "from_slice",
        <T as FixedByteSeq>::try_from_slice(black_box(bytes_a.as_slice()))
      );
      measure!(group, "copy_to", {
        FixedByteSeq::copy_be_bytes_to(black_box(&a), black_box(out.as_mut_slice()));
        black_box(out.as_slice());
      });
      group.finish();
    }};
  }

  macro_rules! width {
    ($bits:ty, $n:literal) => {
      rows!("inline", $bits, [u64; $n]);
      #[cfg(any(feature = "std", feature = "alloc"))]
      rows!("box", $bits, Box<[u64; $n]>);
    };
  }

  width!(U64, 1);
  width!(U256, 4);
  width!(U512, 8);
  width!(U2048, 32);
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
  targets = fixed_bytes
}
criterion_main!(benches);
