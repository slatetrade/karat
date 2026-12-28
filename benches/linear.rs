//! Direct integer results through the public traits. Filter by `linear/inline/` or `linear/box/`.

use std::{hint::black_box, time::Duration};

use criterion::{Criterion, criterion_group, criterion_main};
use karat::{
  Int, Uint,
  traits::{
    CheckedOps, FixedInteger, FromLimbs, IntegerBits, IntegerByteOrder, IntegerMath, IntegerOne,
    OverflowingOps, SaturatingOps, SignedFixedInteger, UnsignedFixedInteger, WrappingOps,
  },
  typenum::{U64, U256, U1024, U4096, U65536},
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

fn linear(c: &mut Criterion) {
  macro_rules! rows {
    ($kind:literal, $bits:ty, $n:literal, $repr:ty) => {{
      type U = Uint<$bits, $repr>;
      type I = Int<$bits, $repr>;
      let mut group = c.benchmark_group(format!("linear/{}/{}", $kind, U::BITS));
      let mut words = [0xb579_ae53_69bd_7296u64; $n];
      words[0] &= !0xff;
      words[$n - 1] &= u64::MAX >> 8;
      let a = <U as FromLimbs>::from_limbs(words);
      let b = <U as FromLimbs>::from_limbs([0xdad5_c1e7_af38_7491; $n]);
      let y = <I as FromLimbs>::from_limbs(words);
      words[$n - 1] |= u64::MAX << 56;
      let x = <I as FromLimbs>::from_limbs(words);
      let max = <U as FixedInteger>::max_value();
      let one = <U as IntegerOne>::one();
      let min = <I as FixedInteger>::min_value();
      let mut target = a.clone();
      let mut set = false;
      let shift = U::BITS / 3;

      measure!(group, "zero", <U as FixedInteger>::zero());
      measure!(group, "one", <I as IntegerOne>::one());
      measure!(group, "max", <U as FixedInteger>::max_value());
      measure!(group, "min", <I as FixedInteger>::min_value());
      measure!(
        group,
        "bit",
        IntegerBits::bit(black_box(&a), black_box(shift))
      );
      measure!(group, "set_bit", {
        set = !set;
        IntegerBits::set_bit(black_box(&mut target), black_box(shift), set);
        black_box(&target);
        set
      });
      measure!(
        group,
        "isolate_high",
        IntegerBits::isolate_highest_one(black_box(&a))
      );
      measure!(
        group,
        "isolate_low",
        IntegerBits::isolate_lowest_one(black_box(&x))
      );
      measure!(group, "and", black_box(&a) & black_box(&b));
      measure!(group, "or", black_box(&x) | black_box(&y));
      measure!(group, "xor", black_box(&a) ^ black_box(&b));
      measure!(group, "not", !black_box(&a));
      measure!(
        group,
        "shl",
        WrappingOps::wrapping_shl(black_box(&a), black_box(shift))
      );
      measure!(
        group,
        "shr",
        OverflowingOps::overflowing_shr(black_box(&x), black_box(shift))
      );
      measure!(
        group,
        "unbounded_shl",
        IntegerBits::unbounded_shl(black_box(&x), black_box(shift))
      );
      measure!(
        group,
        "unbounded_shr",
        IntegerBits::unbounded_shr(black_box(&a), black_box(shift))
      );
      measure!(
        group,
        "checked_shl",
        CheckedOps::checked_shl(black_box(&a), black_box(shift))
      );
      measure!(
        group,
        "checked_shr",
        CheckedOps::checked_shr(black_box(&x), black_box(shift))
      );
      measure!(
        group,
        "shl_exact",
        IntegerBits::shl_exact(black_box(&x), black_box(5))
      );
      measure!(
        group,
        "shr_exact",
        IntegerBits::shr_exact(black_box(&a), black_box(5))
      );
      measure!(
        group,
        "rotate_left",
        IntegerBits::rotate_left(black_box(&a), black_box(shift))
      );
      measure!(
        group,
        "rotate_right",
        IntegerBits::rotate_right(black_box(&x), black_box(shift))
      );
      measure!(group, "reverse", IntegerBits::reverse_bits(black_box(&a)));
      measure!(
        group,
        "swap_bytes",
        IntegerByteOrder::swap_bytes(black_box(&x))
      );
      measure!(
        group,
        "midpoint",
        IntegerMath::midpoint(black_box(&a), black_box(&b))
      );
      measure!(
        group,
        "signed_midpoint",
        IntegerMath::midpoint(black_box(&x), black_box(&y))
      );
      measure!(
        group,
        "abs_diff",
        IntegerMath::abs_diff(black_box(&a), black_box(&b))
      );
      measure!(
        group,
        "signed_abs_diff",
        IntegerMath::abs_diff(black_box(&x), black_box(&y))
      );
      measure!(
        group,
        "unsigned_abs",
        SignedFixedInteger::unsigned_abs(black_box(&x))
      );
      measure!(group, "signum", SignedFixedInteger::signum(black_box(&x)));
      measure!(
        group,
        "wrapping_add",
        WrappingOps::wrapping_add(black_box(&a), black_box(&b))
      );
      measure!(
        group,
        "wrapping_sub",
        WrappingOps::wrapping_sub(black_box(&x), black_box(&y))
      );
      measure!(
        group,
        "overflowing_add",
        OverflowingOps::overflowing_add(black_box(&x), black_box(&y))
      );
      measure!(
        group,
        "overflowing_sub",
        OverflowingOps::overflowing_sub(black_box(&a), black_box(&b))
      );
      measure!(
        group,
        "carrying_add",
        UnsignedFixedInteger::carrying_add(black_box(&a), black_box(&b), black_box(true))
      );
      measure!(
        group,
        "borrowing_sub",
        SignedFixedInteger::borrowing_sub(black_box(&x), black_box(&y), black_box(true))
      );
      measure!(
        group,
        "saturating_add",
        SaturatingOps::saturating_add(black_box(&a), black_box(&b))
      );
      measure!(
        group,
        "clamped_add",
        SaturatingOps::saturating_add(black_box(&max), black_box(&b))
      );
      measure!(
        group,
        "saturating_sub",
        SaturatingOps::saturating_sub(black_box(&min), black_box(&y))
      );
      measure!(group, "neg", WrappingOps::wrapping_neg(black_box(&x)));
      measure!(
        group,
        "overflowing_neg",
        OverflowingOps::overflowing_neg(black_box(&a))
      );
      measure!(
        group,
        "saturating_neg",
        SignedFixedInteger::saturating_neg(black_box(&min))
      );
      measure!(
        group,
        "add_signed",
        UnsignedFixedInteger::overflowing_add_signed(black_box(&b), black_box(&x))
      );
      measure!(
        group,
        "sub_signed",
        UnsignedFixedInteger::saturating_sub_signed(black_box(&a), black_box(&x))
      );
      measure!(
        group,
        "add_unsigned",
        SignedFixedInteger::wrapping_add_unsigned(black_box(&x), black_box(&b))
      );
      measure!(
        group,
        "sub_unsigned",
        SignedFixedInteger::overflowing_sub_unsigned(black_box(&x), black_box(&a))
      );
      measure!(
        group,
        "checked_mixed",
        UnsignedFixedInteger::checked_add_signed(black_box(&b), black_box(&x))
      );
      measure!(
        group,
        "signed_diff",
        UnsignedFixedInteger::checked_signed_diff(black_box(&a), black_box(&one))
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
  width!(U1024, 16);
  width!(U4096, 64);
  width!(U65536, 1024);

  let mut fields = c.benchmark_group("linear/fields/64");
  measure!(
    fields,
    "inline",
    <Int<U64, [u64; 1]> as IntegerBits>::extract_u128(black_box(u128::MAX / 5), black_box(13))
  );
  #[cfg(any(feature = "std", feature = "alloc"))]
  measure!(
    fields,
    "box",
    <Int<U64, Box<[u64; 1]>> as IntegerBits>::extract_u128(black_box(u128::MAX / 5), black_box(13))
  );
  fields.finish();
}

criterion_group! {
  name = benches;
  config = Criterion::default()
    .without_plots()
    .sample_size(16)
    .warm_up_time(Duration::from_millis(50))
    .measurement_time(Duration::from_millis(200))
    .nresamples(2_000);
  targets = linear
}
criterion_main!(benches);
