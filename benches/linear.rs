//! Direct integer results through the public traits. Filter by `linear/inline/` or `linear/box/`.

use std::{hint::black_box, time::Duration};

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use karat::{
  DynamicDecimal, Int, Uint,
  traits::{
    CheckedOps, FixedInteger, FromLimbs, IntegerBits, IntegerByteOrder, IntegerMath, IntegerOne,
    OverflowingOps, SaturatingOps, SignedFixedInteger, UnsignedFixedInteger, WrappingOps,
  },
  typenum::{U28, U64, U96, U256, U1024, U4096, U65536},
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

/// Compares the explicit compact 96-bit `[u32; 3]` 28-digit dynamic decimal (16-byte stride)
/// against the default `i128`-backed 28-digit dynamic decimal (32-byte stride), independent of the
/// `D28` alias. Filter by `dynamic_d28/`.
fn dynamic_d28(c: &mut Criterion) {
  type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  type Default28 = DynamicDecimal<U28, i128>;

  const CYCLE_LEN: usize = 1024;
  const WRITE_LEN: usize = 1_000_000;

  let compact_from_i128 = |coeff: i128, scale: i32| -> Compact28 {
    let bits = coeff as u128;
    let limbs = [bits as u32, (bits >> 32) as u32, (bits >> 64) as u32];
    Compact28::from_parts(<Int<U96, [u32; 3]> as FromLimbs>::from_limbs(limbs), scale).unwrap()
  };

  // Prebuild identical high-word signed values (magnitudes above 2^64, exercising all 3 u32 words)
  // outside timing, and verify compact <-> default parity before measuring.
  let same_scale_raw: Vec<i128> = (0..CYCLE_LEN)
    .map(|i| {
      let step = ((i as i128).wrapping_mul(1_000_000_007) & 0x0fff_ffff) * 1_000_000_000_000_000;
      let mag = 100_000_000_000_000_000_000_000_000_i128 + step;
      if i % 2 == 0 { mag } else { -mag }
    })
    .collect();

  // Verify load/store round-trip across high-word positive and negative values.
  for &raw in &same_scale_raw[..8] {
    let c_val = compact_from_i128(raw, 8);
    let d_val = Default28::from_parts(raw, 8).unwrap();
    assert_eq!(c_val.to_string(), d_val.to_string());
  }

  let compact_cycle: Vec<Compact28> = same_scale_raw
    .iter()
    .map(|&v| compact_from_i128(v, 8))
    .collect();
  let default_cycle: Vec<Default28> = same_scale_raw
    .iter()
    .map(|&v| Default28::from_parts(v, 8).unwrap())
    .collect();

  // Dependent same-scale add/sub cycle: telescoping pairs of identical sign prevent prefix
  // overflow and return to the initial accumulator after every full pass.
  {
    let seed_raw = 50_000_000_000_000_000_000_000_000_i128;
    let c_seed = compact_from_i128(seed_raw, 8);
    let d_seed = Default28::from_parts(seed_raw, 8).unwrap();

    let mut c_check = c_seed;
    let mut d_check = d_seed;
    for i in 0..CYCLE_LEN {
      let next = (i + 2) % CYCLE_LEN;
      c_check = c_check.try_add(&compact_cycle[i]).unwrap();
      c_check = c_check.try_sub(&compact_cycle[next]).unwrap();
      d_check = d_check.try_add(&default_cycle[i]).unwrap();
      d_check = d_check.try_sub(&default_cycle[next]).unwrap();
    }
    assert_eq!(c_check, c_seed);
    assert_eq!(d_check, d_seed);

    let mut group = c.benchmark_group("dynamic_d28/same_scale_add_sub");
    group.throughput(Throughput::Elements((2 * CYCLE_LEN) as u64));
    group.bench_function(format!("compact_stride_{}", size_of::<Compact28>()), |b| {
      b.iter(|| {
        let vals = black_box(compact_cycle.as_slice());
        let mut acc = black_box(c_seed);
        for i in 0..CYCLE_LEN {
          let next = (i + 2) & (CYCLE_LEN - 1);
          acc = acc.try_add(&vals[i]).unwrap();
          acc = acc.try_sub(&vals[next]).unwrap();
        }
        black_box(&acc);
      });
    });
    group.bench_function(format!("default_stride_{}", size_of::<Default28>()), |b| {
      b.iter(|| {
        let vals = black_box(default_cycle.as_slice());
        let mut acc = black_box(d_seed);
        for i in 0..CYCLE_LEN {
          let next = (i + 2) & (CYCLE_LEN - 1);
          acc = acc.try_add(&vals[i]).unwrap();
          acc = acc.try_sub(&vals[next]).unwrap();
        }
        black_box(&acc);
      });
    });
    group.finish();
  }

  // Gap-3 cancellation with opposite-sign high-word inputs (scale 5 vs scale 8).
  {
    let gap_raw: Vec<(i128, i128)> = (0..CYCLE_LEN)
      .map(|i| {
        let coarse_mag = 3_000_000_000_000_000_000_000_000_i128 + (i as i128) * 97_000_000_000_000;
        let fine_mag = coarse_mag * 1_000 - (123_456_789_012_345_i128 + i as i128);
        if i % 2 == 0 {
          (coarse_mag, -fine_mag)
        } else {
          (-coarse_mag, fine_mag)
        }
      })
      .collect();
    let compact_pairs: Vec<(Compact28, Compact28)> = gap_raw
      .iter()
      .map(|&(a, b)| (compact_from_i128(a, 5), compact_from_i128(b, 8)))
      .collect();
    let default_pairs: Vec<(Default28, Default28)> = gap_raw
      .iter()
      .map(|&(a, b)| {
        (
          Default28::from_parts(a, 5).unwrap(),
          Default28::from_parts(b, 8).unwrap(),
        )
      })
      .collect();
    for ((ca, cb), (da, db)) in compact_pairs.iter().zip(default_pairs.iter()) {
      assert_eq!(
        ca.try_add(cb).unwrap().to_string(),
        da.try_add(db).unwrap().to_string()
      );
    }

    let mut group = c.benchmark_group("dynamic_d28/gap3_cancel");
    group.throughput(Throughput::Elements(CYCLE_LEN as u64));
    group.bench_function(format!("compact_stride_{}", size_of::<Compact28>()), |b| {
      b.iter(|| {
        for (lhs, rhs) in black_box(compact_pairs.as_slice()) {
          let result = lhs.try_add(rhs).unwrap();
          black_box(&result);
        }
      });
    });
    group.bench_function(format!("default_stride_{}", size_of::<Default28>()), |b| {
      b.iter(|| {
        for (lhs, rhs) in black_box(default_pairs.as_slice()) {
          let result = lhs.try_add(rhs).unwrap();
          black_box(&result);
        }
      });
    });
    group.finish();
  }

  // Fitting products whose 28-digit signed results populate all three u32 words.
  {
    let mul_raw: Vec<(i128, i32, i128, i32)> = (0..CYCLE_LEN)
      .map(|i| {
        let a = 20_000_000_000_000_i128 + (i as i128) * 1_000_003;
        let b = 30_000_000_000_000_i128 + (i as i128) * 1_000_033;
        let sa = 2 + (i % 5) as i32;
        let sb = 3 + ((i / 2) % 4) as i32;
        let signed_a = if i % 2 == 0 { a } else { -a };
        let signed_b = if (i / 2) % 2 == 0 { b } else { -b };
        (signed_a, sa, signed_b, sb)
      })
      .collect();
    let compact_pairs: Vec<(Compact28, Compact28)> = mul_raw
      .iter()
      .map(|&(a, sa, b, sb)| (compact_from_i128(a, sa), compact_from_i128(b, sb)))
      .collect();
    let default_pairs: Vec<(Default28, Default28)> = mul_raw
      .iter()
      .map(|&(a, sa, b, sb)| {
        (
          Default28::from_parts(a, sa).unwrap(),
          Default28::from_parts(b, sb).unwrap(),
        )
      })
      .collect();
    for ((ca, cb), (da, db)) in compact_pairs.iter().zip(default_pairs.iter()) {
      assert_eq!(
        ca.try_mul(cb).unwrap().to_string(),
        da.try_mul(db).unwrap().to_string()
      );
    }

    let mut group = c.benchmark_group("dynamic_d28/fitting_mul");
    group.throughput(Throughput::Elements(CYCLE_LEN as u64));
    group.bench_function(format!("compact_stride_{}", size_of::<Compact28>()), |b| {
      b.iter(|| {
        for (lhs, rhs) in black_box(compact_pairs.as_slice()) {
          let result = lhs.try_mul(rhs).unwrap();
          black_box(&result);
        }
      });
    });
    group.bench_function(format!("default_stride_{}", size_of::<Default28>()), |b| {
      b.iter(|| {
        for (lhs, rhs) in black_box(default_pairs.as_slice()) {
          let result = lhs.try_mul(rhs).unwrap();
          black_box(&result);
        }
      });
    });
    group.finish();
  }

  // One million independent equal-scale writes into preallocated output buffers, isolating stride.
  {
    let mut group = c.benchmark_group("dynamic_d28/million_writes");
    group.throughput(Throughput::Elements(WRITE_LEN as u64));

    {
      let lhs: Vec<Compact28> = (0..WRITE_LEN)
        .map(|i| compact_cycle[i & (CYCLE_LEN - 1)])
        .collect();
      let rhs: Vec<Compact28> = (0..WRITE_LEN)
        .map(|i| compact_cycle[(i + 1) & (CYCLE_LEN - 1)])
        .collect();
      let mut out = vec![Compact28::ZERO; WRITE_LEN];
      for ((a, b), dst) in lhs
        .iter()
        .zip(rhs.iter())
        .zip(out.iter_mut())
        .take(CYCLE_LEN)
      {
        *dst = a.try_add(b).unwrap();
      }
      group.bench_function(format!("compact_stride_{}", size_of::<Compact28>()), |b| {
        b.iter(|| {
          let lhs = black_box(lhs.as_slice());
          let rhs = black_box(rhs.as_slice());
          let out = black_box(out.as_mut_slice());
          for ((a, b), dst) in lhs.iter().zip(rhs.iter()).zip(out.iter_mut()) {
            *dst = a.try_add(b).unwrap();
          }
          black_box(out);
        });
      });
    }

    {
      let lhs: Vec<Default28> = (0..WRITE_LEN)
        .map(|i| default_cycle[i & (CYCLE_LEN - 1)])
        .collect();
      let rhs: Vec<Default28> = (0..WRITE_LEN)
        .map(|i| default_cycle[(i + 1) & (CYCLE_LEN - 1)])
        .collect();
      let mut out = vec![Default28::ZERO; WRITE_LEN];
      for ((a, b), dst) in lhs
        .iter()
        .zip(rhs.iter())
        .zip(out.iter_mut())
        .take(CYCLE_LEN)
      {
        *dst = a.try_add(b).unwrap();
      }
      group.bench_function(format!("default_stride_{}", size_of::<Default28>()), |b| {
        b.iter(|| {
          let lhs = black_box(lhs.as_slice());
          let rhs = black_box(rhs.as_slice());
          let out = black_box(out.as_mut_slice());
          for ((a, b), dst) in lhs.iter().zip(rhs.iter()).zip(out.iter_mut()) {
            *dst = a.try_add(b).unwrap();
          }
          black_box(out);
        });
      });
    }

    group.finish();
  }
}

/// Benchmarks borrowed exact conversions and matched-semantics arithmetic against external decimal
/// crates when their adapter features are enabled. Filter by `decimal_adapters/`.
fn decimal_adapters(c: &mut Criterion) {
  let _ = c;

  #[cfg(feature = "rust-decimal")]
  {
    use ::rust_decimal::Decimal as Rd;
    use karat::{
      RoundingMode,
      aliases::{D28, D38},
    };

    // 28-digit operands with identical scale whose sum stays within 28 digits.
    let rd_a = Rd::from_i128_with_scale(1_234_567_890_123_456_789_012_345_678, 8);
    let rd_b = Rd::from_i128_with_scale(2_345_678_901_234_567_890_123_456_789, 8);
    let dd38_a = D38::try_from(&rd_a).unwrap();
    let dd28_a = D28::try_from(&rd_a).unwrap();
    let dd28_b = D28::try_from(&rd_b).unwrap();

    let rt38 = Rd::try_from(&dd38_a).unwrap();
    assert_eq!(
      (rt38.mantissa(), rt38.scale()),
      (rd_a.mantissa(), rd_a.scale())
    );
    let rt28 = Rd::try_from(&dd28_a).unwrap();
    assert_eq!(
      (rt28.mantissa(), rt28.scale()),
      (rd_a.mantissa(), rd_a.scale())
    );

    let mut conv = c.benchmark_group("decimal_adapters/rust_decimal/convert");
    measure!(conv, "import_d38", D38::try_from(black_box(&rd_a)).unwrap());
    measure!(conv, "import_d28", D28::try_from(black_box(&rd_a)).unwrap());
    measure!(
      conv,
      "export_d38",
      Rd::try_from(black_box(&dd38_a)).unwrap()
    );
    measure!(
      conv,
      "export_d28",
      Rd::try_from(black_box(&dd28_a)).unwrap()
    );
    conv.finish();

    let rd_sum = rd_a.checked_add(rd_b).unwrap();
    let dd_sum = dd28_a.try_add(&dd28_b).unwrap();
    assert_eq!(
      (rd_sum.mantissa(), rd_sum.scale()),
      (dd_sum.into_parts().0, dd_sum.into_parts().1 as u32)
    );

    let mut add = c.benchmark_group("decimal_adapters/rust_decimal/add_28");
    measure!(
      add,
      "rust_decimal",
      black_box(rd_a).checked_add(black_box(rd_b)).unwrap()
    );
    measure!(
      add,
      "karat_d28",
      black_box(&dd28_a).try_add(black_box(&dd28_b)).unwrap()
    );
    add.finish();

    // Two 14-digit factors whose exact 27-digit product fits both 96-bit and D28 at scale 8.
    let rd_m1 = Rd::from_i128_with_scale(12_345_678_901_234, 4);
    let rd_m2 = Rd::from_i128_with_scale(23_456_789_012_345, 4);
    let dd_m1 = D28::try_from(&rd_m1).unwrap();
    let dd_m2 = D28::try_from(&rd_m2).unwrap();
    let rd_prod = rd_m1.checked_mul(rd_m2).unwrap();
    let dd_prod = dd_m1.try_mul(&dd_m2).unwrap();
    assert_eq!(
      (rd_prod.mantissa(), rd_prod.scale()),
      (dd_prod.into_parts().0, dd_prod.into_parts().1 as u32)
    );

    let mut mul = c.benchmark_group("decimal_adapters/rust_decimal/mul_28");
    measure!(
      mul,
      "rust_decimal",
      black_box(rd_m1).checked_mul(black_box(rd_m2)).unwrap()
    );
    measure!(
      mul,
      "karat_d28",
      black_box(&dd_m1).try_mul(black_box(&dd_m2)).unwrap()
    );
    mul.finish();

    if Rd::MAX_SCALE == 28 {
      let rd_one = Rd::new(1, 0);
      let rd_three = Rd::new(3, 0);
      let dd_one = D28::from_parts(1, 0).unwrap();
      let dd_three = D28::from_parts(3, 0).unwrap();
      let rd_q = rd_one.checked_div(rd_three).unwrap();
      let dd_q = dd_one
        .div_round(&dd_three, 28, RoundingMode::HalfEven)
        .unwrap();
      assert_eq!(
        (rd_q.mantissa(), rd_q.scale()),
        (dd_q.into_parts().0, dd_q.into_parts().1 as u32)
      );

      let mut div = c.benchmark_group("decimal_adapters/rust_decimal/div_1_over_3_at_28");
      measure!(
        div,
        "rust_decimal",
        black_box(rd_one).checked_div(black_box(rd_three)).unwrap()
      );
      measure!(
        div,
        "karat_d28",
        black_box(&dd_one)
          .div_round(black_box(&dd_three), 28, RoundingMode::HalfEven)
          .unwrap()
      );
      div.finish();
    }
  }

  #[cfg(feature = "bigdecimal")]
  {
    use ::bigdecimal::{BigDecimal as Bd, Context as BdContext, num_bigint::BigInt as BdInt};
    use karat::{RoundingMode, aliases::D100};

    // 100-digit operands at scale 20 whose sum stays within 100 digits with no carry out.
    let a_int: BdInt = "1234567890".repeat(10).parse().unwrap();
    let b_int: BdInt = "2345678901".repeat(10).parse().unwrap();
    let bd_a = Bd::new(a_int, 20);
    let bd_b = Bd::new(b_int, 20);
    let dd_a = D100::try_from(&bd_a).unwrap();
    let dd_b = D100::try_from(&bd_b).unwrap();

    let rt_a = Bd::try_from(&dd_a).unwrap();
    assert_eq!(rt_a.as_bigint_and_scale(), bd_a.as_bigint_and_scale());

    let mut conv = c.benchmark_group("decimal_adapters/bigdecimal/convert");
    measure!(
      conv,
      "import_d100",
      D100::try_from(black_box(&bd_a)).unwrap()
    );
    measure!(conv, "export_d100", Bd::try_from(black_box(&dd_a)).unwrap());
    conv.finish();

    let bd_sum = &bd_a + &bd_b;
    let dd_sum = dd_a.try_add(&dd_b).unwrap();
    assert_eq!(
      bd_sum.as_bigint_and_scale(),
      Bd::try_from(&dd_sum).unwrap().as_bigint_and_scale()
    );

    let mut add = c.benchmark_group("decimal_adapters/bigdecimal/add_100");
    measure!(add, "bigdecimal", black_box(&bd_a) + black_box(&bd_b));
    measure!(
      add,
      "karat_d100",
      black_box(&dd_a).try_add(black_box(&dd_b)).unwrap()
    );
    add.finish();

    // Two 50-digit factors whose exact 99-digit product fits D100 at scale 20.
    let m1_int: BdInt = "1234567890".repeat(5).parse().unwrap();
    let m2_int: BdInt = "2345678901".repeat(5).parse().unwrap();
    let bd_m1 = Bd::new(m1_int, 10);
    let bd_m2 = Bd::new(m2_int, 10);
    let dd_m1 = D100::try_from(&bd_m1).unwrap();
    let dd_m2 = D100::try_from(&bd_m2).unwrap();
    let bd_prod = &bd_m1 * &bd_m2;
    let dd_prod = dd_m1.try_mul(&dd_m2).unwrap();
    assert_eq!(
      bd_prod.as_bigint_and_scale(),
      Bd::try_from(&dd_prod).unwrap().as_bigint_and_scale()
    );

    let mut mul = c.benchmark_group("decimal_adapters/bigdecimal/mul_100");
    measure!(mul, "bigdecimal", black_box(&bd_m1) * black_box(&bd_m2));
    measure!(
      mul,
      "karat_d100",
      black_box(&dd_m1).try_mul(black_box(&dd_m2)).unwrap()
    );
    mul.finish();

    if BdContext::default().precision().get() == 100 {
      let bd_one = Bd::new(BdInt::from(1_i64), 0);
      let bd_three = Bd::new(BdInt::from(3_i64), 0);
      let dd_one = D100::ONE;
      let dd_three = D100::from_integer(&3_u8).unwrap();
      let bd_q = &bd_one / &bd_three;
      let dd_q = dd_one
        .div_round(&dd_three, 100, RoundingMode::HalfEven)
        .unwrap();
      assert_eq!(
        bd_q.as_bigint_and_scale(),
        Bd::try_from(&dd_q).unwrap().as_bigint_and_scale()
      );

      let mut div = c.benchmark_group("decimal_adapters/bigdecimal/div_1_over_3_at_100");
      measure!(div, "bigdecimal", black_box(&bd_one) / black_box(&bd_three));
      measure!(
        div,
        "karat_d100",
        black_box(&dd_one)
          .div_round(black_box(&dd_three), 100, RoundingMode::HalfEven)
          .unwrap()
      );
      div.finish();
    }
  }
}

criterion_group! {
  name = benches;
  config = Criterion::default()
    .without_plots()
    .sample_size(16)
    .warm_up_time(Duration::from_millis(50))
    .measurement_time(Duration::from_millis(200))
    .nresamples(2_000);
  targets = linear, dynamic_d28, decimal_adapters, dynamic_linear
}
criterion_main!(benches);

mod dynamic_bench {
  use core::fmt::Write as _;
  #[cfg(any(feature = "std", feature = "alloc"))]
  use std::rc::Rc;
  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  use std::sync::Arc;
  use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    hint::black_box,
  };

  #[cfg(any(feature = "std", feature = "alloc"))]
  use criterion::BatchSize;
  use criterion::{Criterion, Throughput};
  use karat::{
    DynamicDecimal, DynamicDecimalError, Int, RoundingMode, Uint,
    aliases::{D18, D28, D38, D76, D100, D307},
    traits::VariableScale,
    typenum::{U2, U18, U28, U38, U64, U76, U96, U100, U128, U256, U307, U308, U384, U1024},
    u1024,
  };
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  use triomphe::Arc as TriompheArc;

  /// Canonical storage-independent snapshot of a `DynamicDecimal` value.
  #[derive(Debug, Clone, PartialEq, Eq)]
  struct ReprSnapshot {
    negative: bool,
    words: Vec<u64>,
    scale: i32,
    text: String,
  }

  fn snapshot<T: VariableScale>(value: &T) -> ReprSnapshot {
    let len = value.magnitude_len();
    let mut words = vec![0_u64; len];
    let written = value.copy_magnitude_to(&mut words).unwrap();
    assert_eq!(written, len);
    ReprSnapshot {
      negative: value.is_negative(),
      words,
      scale: value.scale(),
      text: value.to_string(),
    }
  }

  /// Parses `text` into `T`, verifying digit capacity, signedness, and exact word/scale/text
  /// parity against any previously verified representation for the same fixture.
  fn parse_checked<T: VariableScale>(
    text: &str,
    expected_digits: u32,
    expected_signed: bool,
    reference: &mut Option<ReprSnapshot>,
  ) -> T {
    assert_eq!(T::DIGITS, expected_digits);
    assert_eq!(T::SIGNED, expected_signed);
    let value = T::parse(text).unwrap();
    let snap = snapshot(&value);
    if let Some(prev) = reference.as_ref() {
      assert_eq!(&snap, prev, "fixture mismatch for {text}");
    } else {
      *reference = Some(snap);
    }
    value
  }

  fn hash_one<T: Hash>(value: &T) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
  }

  /// Precomputed text fixtures for a given decimal digit capacity `D >= 18`.
  struct CapacityTexts {
    digits: u32,
    add_eq_a: String,
    add_eq_b: String,
    add_eq_sum: String,
    add_mix_a: String,
    add_mix_b: String,
    cancel_chunk_a: String,
    cancel_chunk_b: String,
    cancel_gap_a: String,
    cancel_gap_b: String,
    max_text: String,
    mul_dense_a: String,
    mul_dense_b: String,
    mul_short_a: &'static str,
    mul_short_b: &'static str,
    div_exact_a: &'static str,
    div_exact_b: &'static str,
    div_exact_q: &'static str,
    div_odd_a: &'static str,
    div_odd_b: &'static str,
    div_odd_q: &'static str,
    div_zeros_a: String,
    div_zeros_b: String,
    div_third_q: String,
    rem_a: &'static str,
    rem_b: &'static str,
    rem_q: &'static str,
    norm_zeros: String,
    norm_dense: String,
  }

  impl CapacityTexts {
    fn new(digits: u32) -> Self {
      let d = digits as usize;
      assert!(d >= 18);
      let half = d / 2;

      let add_eq_a = format!("4{}.5555", "5".repeat(d - 5));
      let add_eq_b = format!("4{}.6666", "6".repeat(d - 5));
      let add_eq_sum = format!("9{}.2221", "2".repeat(d - 5));

      let add_mix_a = format!("12{}.45", "3".repeat(d - 8));
      let add_mix_b = format!("23{}.567891", "4".repeat(d - 8));

      // 10^(D - 9) - (10^D - 1) * 10^-9 = 10^-9 (gap = 9, 1-chunk cancellation above M).
      let cancel_chunk_a = format!("1{}", "0".repeat(d - 9));
      let cancel_chunk_b = format!("{}.999999999", "9".repeat(d - 9));

      // 1eD - (10^D - 1) = 1 (gap = D cancellation).
      let cancel_gap_a = format!("1e{digits}");
      let cancel_gap_b = "9".repeat(d);

      let max_text = "9".repeat(d);

      let mul_dense_a = format!("2{}.45", "3".repeat(half - 3));
      let mul_dense_b = format!("3{}.567", "4".repeat(half - 4));

      let div_zeros_a = format!("3{}", "0".repeat(d - 1));
      let div_zeros_b = format!("2{}", "0".repeat(d - 1));

      let div_third_q = format!("0.{}", "3".repeat(d));

      let norm_zeros = format!("123456{}.0000", "0".repeat(d - 10));
      let norm_dense = format!("123456{}.8912", "7".repeat(d - 10));

      Self {
        digits,
        add_eq_a,
        add_eq_b,
        add_eq_sum,
        add_mix_a,
        add_mix_b,
        cancel_chunk_a,
        cancel_chunk_b,
        cancel_gap_a,
        cancel_gap_b,
        max_text,
        mul_dense_a,
        mul_dense_b,
        mul_short_a: "123.45",
        mul_short_b: "6.789",
        div_exact_a: "123456789.00",
        div_exact_b: "125",
        div_exact_q: "987654.312",
        div_odd_a: "6913580250.5",
        div_odd_b: "7",
        div_odd_q: "987654321.5",
        div_zeros_a,
        div_zeros_b,
        div_third_q,
        rem_a: "123456789.125",
        rem_b: "0.75",
        rem_q: "0.125",
        norm_zeros,
        norm_dense,
      }
    }
  }

  /// Holds reference snapshots across all storages benchmarked at one digit capacity.
  #[derive(Default)]
  struct CapacityRefs {
    add_eq_a: Option<ReprSnapshot>,
    add_eq_b: Option<ReprSnapshot>,
    add_eq_sum: Option<ReprSnapshot>,
    add_mix_a: Option<ReprSnapshot>,
    add_mix_b: Option<ReprSnapshot>,
    add_mix_sum: Option<ReprSnapshot>,
    cancel_chunk_a: Option<ReprSnapshot>,
    cancel_chunk_b: Option<ReprSnapshot>,
    cancel_gap_a: Option<ReprSnapshot>,
    cancel_gap_b: Option<ReprSnapshot>,
    mul_dense_a: Option<ReprSnapshot>,
    mul_dense_b: Option<ReprSnapshot>,
    mul_dense_prod: Option<ReprSnapshot>,
    mul_short_a: Option<ReprSnapshot>,
    mul_short_b: Option<ReprSnapshot>,
    div_exact_a: Option<ReprSnapshot>,
    div_exact_b: Option<ReprSnapshot>,
    div_odd_a: Option<ReprSnapshot>,
    div_odd_b: Option<ReprSnapshot>,
    div_zeros_a: Option<ReprSnapshot>,
    div_zeros_b: Option<ReprSnapshot>,
    div_third_q: Option<ReprSnapshot>,
    rem_a: Option<ReprSnapshot>,
    rem_b: Option<ReprSnapshot>,
    norm_zeros: Option<ReprSnapshot>,
    norm_zeros_out: Option<ReprSnapshot>,
    norm_dense: Option<ReprSnapshot>,
  }

  fn check_ref(slot: &mut Option<ReprSnapshot>, snap: ReprSnapshot) {
    if let Some(prev) = slot.as_ref() {
      assert_eq!(&snap, prev);
    } else {
      *slot = Some(snap);
    }
  }

  /// Benchmarks every core operation for one `(D, Repr)` storage under shared fixtures.
  fn bench_storage<T: VariableScale>(
    c: &mut Criterion,
    size_label: &str,
    repr_label: &str,
    expected_signed: bool,
    texts: &CapacityTexts,
    refs: &mut CapacityRefs,
  ) {
    let tag = format!("{size_label}/{repr_label}");
    let d = texts.digits;

    let eq_a: T = parse_checked(&texts.add_eq_a, d, expected_signed, &mut refs.add_eq_a);
    let eq_b: T = parse_checked(&texts.add_eq_b, d, expected_signed, &mut refs.add_eq_b);
    let eq_sum = eq_a.try_add(&eq_b).unwrap();
    let eq_sum_snap = snapshot(&eq_sum);
    assert_eq!(eq_sum_snap.text, texts.add_eq_sum);
    assert_eq!(eq_sum_snap.scale, 4);
    if d == 308 {
      // Verify the 308-digit unsigned high bit (bit 1023) is set on 9.222...e307 > 2^1023.
      assert_eq!(eq_sum_snap.words.len(), 16);
      assert_eq!(eq_sum_snap.words[15] >> 63, 1);
    }
    check_ref(&mut refs.add_eq_sum, eq_sum_snap);

    let mix_a: T = parse_checked(&texts.add_mix_a, d, expected_signed, &mut refs.add_mix_a);
    let mix_b: T = parse_checked(&texts.add_mix_b, d, expected_signed, &mut refs.add_mix_b);
    let mix_sum = mix_a.try_add(&mix_b).unwrap();
    assert_eq!(mix_sum.scale(), 6);
    check_ref(&mut refs.add_mix_sum, snapshot(&mix_sum));

    let cc_a: T = parse_checked(
      &texts.cancel_chunk_a,
      d,
      expected_signed,
      &mut refs.cancel_chunk_a,
    );
    let cc_b: T = parse_checked(
      &texts.cancel_chunk_b,
      d,
      expected_signed,
      &mut refs.cancel_chunk_b,
    );
    let cc_diff = cc_a.try_sub(&cc_b).unwrap();
    assert_eq!(cc_diff.scale(), 9);
    assert_eq!(cc_diff.to_string(), "0.000000001");

    let cg_a: T = parse_checked(
      &texts.cancel_gap_a,
      d,
      expected_signed,
      &mut refs.cancel_gap_a,
    );
    let cg_b: T = parse_checked(
      &texts.cancel_gap_b,
      d,
      expected_signed,
      &mut refs.cancel_gap_b,
    );
    let cg_diff = cg_a.try_sub(&cg_b).unwrap();
    assert_eq!(cg_diff.scale(), 0);
    assert_eq!(cg_diff.to_string(), "1");

    let max_val = T::parse(&texts.max_text).unwrap();
    if d == 308 {
      let max_snap = snapshot(&max_val);
      assert_eq!(max_snap.words.len(), 16);
      assert_eq!(max_snap.words[15] >> 63, 1);
    }
    let one = T::one();
    let three = T::parse("3").unwrap();
    let huge_gap_fine = T::parse("1e-1000000").unwrap();
    assert_eq!(max_val.try_add(&one), Err(DynamicDecimalError::OutOfRange));
    assert_eq!(
      one.try_add(&huge_gap_fine),
      Err(DynamicDecimalError::OutOfRange)
    );

    let md_a: T = parse_checked(
      &texts.mul_dense_a,
      d,
      expected_signed,
      &mut refs.mul_dense_a,
    );
    let md_b: T = parse_checked(
      &texts.mul_dense_b,
      d,
      expected_signed,
      &mut refs.mul_dense_b,
    );
    let md_prod = md_a.try_mul(&md_b).unwrap();
    assert_eq!(md_prod.scale(), 5);
    check_ref(&mut refs.mul_dense_prod, snapshot(&md_prod));

    let ms_a: T = parse_checked(texts.mul_short_a, d, expected_signed, &mut refs.mul_short_a);
    let ms_b: T = parse_checked(texts.mul_short_b, d, expected_signed, &mut refs.mul_short_b);
    let ms_prod = ms_a.try_mul(&ms_b).unwrap();
    assert_eq!(ms_prod.scale(), 5);
    assert_eq!(ms_prod.to_string(), "838.10205");

    // Precheck exact 1.00 / 2 -> 0.50 on every storage.
    let one_hundred_cents = T::parse("1.00").unwrap();
    let two = T::parse("2").unwrap();
    let half = one_hundred_cents.div_exact(&two).unwrap();
    assert_eq!(half.scale(), 2);
    assert_eq!(half.to_string(), "0.50");

    let de_a: T = parse_checked(texts.div_exact_a, d, expected_signed, &mut refs.div_exact_a);
    let de_b: T = parse_checked(texts.div_exact_b, d, expected_signed, &mut refs.div_exact_b);
    let de_q = de_a.div_exact(&de_b).unwrap();
    assert_eq!(de_q.scale(), 3);
    assert_eq!(de_q.to_string(), texts.div_exact_q);

    // A divisor with a factor other than two and five takes a real division.
    let odd_a: T = parse_checked(texts.div_odd_a, d, expected_signed, &mut refs.div_odd_a);
    let odd_b: T = parse_checked(texts.div_odd_b, d, expected_signed, &mut refs.div_odd_b);
    let odd_q = odd_a.div_exact(&odd_b).unwrap();
    assert_eq!(odd_q.scale(), 1);
    assert_eq!(odd_q.to_string(), texts.div_odd_q);

    // Operands that fill the storage and share their trailing zeros.
    let zeros_a: T = parse_checked(
      &texts.div_zeros_a,
      d,
      expected_signed,
      &mut refs.div_zeros_a,
    );
    let zeros_b: T = parse_checked(
      &texts.div_zeros_b,
      d,
      expected_signed,
      &mut refs.div_zeros_b,
    );
    let zeros_q = zeros_a.div_exact(&zeros_b).unwrap();
    assert_eq!(zeros_q.scale(), 1);
    assert_eq!(zeros_q.to_string(), "1.5");

    let third = one
      .div_round(&three, d as i32, RoundingMode::HalfEven)
      .unwrap();
    let third_snap = snapshot(&third);
    assert_eq!(third_snap.text, texts.div_third_q);
    assert_eq!(third_snap.scale, d as i32);
    check_ref(&mut refs.div_third_q, third_snap);

    let rem_a: T = parse_checked(texts.rem_a, d, expected_signed, &mut refs.rem_a);
    let rem_b: T = parse_checked(texts.rem_b, d, expected_signed, &mut refs.rem_b);
    let rem_out = rem_a.try_rem(&rem_b).unwrap();
    assert_eq!(rem_out.scale(), 3);
    assert_eq!(rem_out.to_string(), texts.rem_q);

    let nz_in: T = parse_checked(&texts.norm_zeros, d, expected_signed, &mut refs.norm_zeros);
    let nz_out = nz_in.normalize();
    assert_eq!(nz_out.scale(), 10 - d as i32);
    assert_eq!(hash_one(&nz_in), hash_one(&nz_out));
    check_ref(&mut refs.norm_zeros_out, snapshot(&nz_out));

    let nd_in: T = parse_checked(&texts.norm_dense, d, expected_signed, &mut refs.norm_dense);
    let nd_out = nd_in.normalize();
    assert_eq!(nd_out.scale(), 4);
    assert_eq!(nd_out.to_string(), texts.norm_dense);

    let mut fmt_buf = String::with_capacity(d as usize + 32);
    fmt_buf.push_str("canary_nonzero_display");
    fmt_buf.clear();
    write!(&mut fmt_buf, "{nd_in}").unwrap();
    assert_eq!(fmt_buf, texts.norm_dense);

    {
      let mut g = c.benchmark_group("dynamic_linear/add_equal_scale");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let r = black_box(&eq_a).try_add(black_box(&eq_b)).unwrap();
          black_box(&r);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/add_mixed_scale");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let r = black_box(&mix_a).try_add(black_box(&mix_b)).unwrap();
          black_box(&r);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/cancel_one_chunk");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let r = black_box(&cc_a).try_sub(black_box(&cc_b)).unwrap();
          black_box(&r);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/cancel_gap_d");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let r = black_box(&cg_a).try_sub(black_box(&cg_b)).unwrap();
          black_box(&r);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/refusal_overflow");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let r = black_box(&max_val).try_add(black_box(&one));
          black_box(&r);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/refusal_huge_gap");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let r = black_box(&one).try_add(black_box(&huge_gap_fine));
          black_box(&r);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/mul_dense");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let r = black_box(&md_a).try_mul(black_box(&md_b)).unwrap();
          black_box(&r);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/mul_short");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let r = black_box(&ms_a).try_mul(black_box(&ms_b)).unwrap();
          black_box(&r);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/div_exact");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let r = black_box(&de_a).div_exact(black_box(&de_b)).unwrap();
          black_box(&r);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/div_exact_odd");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let r = black_box(&odd_a).div_exact(black_box(&odd_b)).unwrap();
          black_box(&r);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/div_exact_zeros");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let r = black_box(&zeros_a).div_exact(black_box(&zeros_b)).unwrap();
          black_box(&r);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/div_one_third");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let r = black_box(&one)
            .div_round(
              black_box(&three),
              black_box(d as i32),
              RoundingMode::HalfEven,
            )
            .unwrap();
          black_box(&r);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/rem_mixed");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let r = black_box(&rem_a).try_rem(black_box(&rem_b)).unwrap();
          black_box(&r);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/normalize_trailing_zeros");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let r = black_box(&nz_in).normalize();
          black_box(&r);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/normalize_no_trailing_zeros");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let r = black_box(&nd_in).normalize();
          black_box(&r);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/hash_trailing_zeros");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let h = hash_one(black_box(&nz_in));
          black_box(h);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/hash_no_trailing_zeros");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let h = hash_one(black_box(&nd_in));
          black_box(h);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/parse");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          let r = T::parse(black_box(texts.norm_dense.as_str())).unwrap();
          black_box(&r);
        });
      });
      g.finish();
    }
    {
      let mut g = c.benchmark_group("dynamic_linear/display");
      g.bench_function(&tag, |b| {
        b.iter(|| {
          fmt_buf.clear();
          write!(&mut fmt_buf, "{}", black_box(&nd_in)).unwrap();
          black_box(fmt_buf.as_bytes());
        });
      });
      g.finish();
    }
  }

  /// Benchmarks dependent latency (reversible chain) and 1M-element throughput comparing borrowed
  /// output, assignment reuse (`clone_from` + `+=`), and staged temporary writes with distinct
  /// non-zero output canaries.
  fn bench_latency_and_throughput<T>(c: &mut Criterion, label: &str)
  where
    T: VariableScale + for<'a> core::ops::AddAssign<&'a T> + for<'a> core::ops::SubAssign<&'a T>,
    T::Repr: PartialEq,
  {
    const CYCLE_LEN: usize = 1024;
    const WRITE_LEN: usize = 1_000_000;

    let seed = T::parse("500000.1234").unwrap();
    let canary = T::parse("77777.77").unwrap();
    let steps: Vec<T> = (0..CYCLE_LEN)
      .map(|i| T::parse(&format!("{}.{:04}", 1000 + i, (i * 37) % 10_000)).unwrap())
      .collect();

    // Verify reversible dependent chain returns identically (both parts) to `seed`.
    {
      let mut acc = seed.clone();
      for s in &steps {
        acc = acc.try_add(s).unwrap();
        acc = acc.try_sub(s).unwrap();
      }
      assert_eq!(snapshot(&acc), snapshot(&seed));

      let mut acc_assign = seed.clone();
      for s in &steps {
        acc_assign += s;
        acc_assign -= s;
      }
      assert_eq!(snapshot(&acc_assign), snapshot(&seed));

      let mut g = c.benchmark_group("dynamic_linear/dependent_latency");
      g.throughput(Throughput::Elements((2 * CYCLE_LEN) as u64));
      g.bench_function(format!("{label}/borrowed_output"), |b| {
        b.iter(|| {
          let mut acc = black_box(seed.clone());
          for s in black_box(steps.as_slice()) {
            acc = acc.try_add(s).unwrap();
            acc = acc.try_sub(s).unwrap();
          }
          black_box(&acc);
        });
      });
      g.bench_function(format!("{label}/assign_reuse"), |b| {
        b.iter(|| {
          let mut acc = black_box(seed.clone());
          for s in black_box(steps.as_slice()) {
            acc += s;
            acc -= s;
          }
          black_box(&acc);
        });
      });
      g.finish();
    }

    // Throughput into a preallocated 1M-element buffer seeded with a distinct non-zero canary.
    let lhs_cycle: Vec<T> = (0..CYCLE_LEN)
      .map(|i| T::parse(&format!("{}.{:04}", 400_000 + i, (i * 19) % 10_000)).unwrap())
      .collect();
    let rhs_cycle: Vec<T> = (0..CYCLE_LEN)
      .map(|i| T::parse(&format!("{}.{:04}", 500_000 + i, (i * 23) % 10_000)).unwrap())
      .collect();
    let expected_cycle: Vec<T> = lhs_cycle
      .iter()
      .zip(rhs_cycle.iter())
      .map(|(a, b)| a.try_add(b).unwrap())
      .collect();
    for exp in &expected_cycle {
      assert!(exp.as_parts() != canary.as_parts());
      assert!(exp != &canary);
    }

    let lhs: Vec<T> = (0..WRITE_LEN)
      .map(|i| lhs_cycle[i & (CYCLE_LEN - 1)].clone())
      .collect();
    let rhs: Vec<T> = (0..WRITE_LEN)
      .map(|i| rhs_cycle[i & (CYCLE_LEN - 1)].clone())
      .collect();

    // Precheck all three write strategies against distinct canaries and expected parts.
    let mut out: Vec<T> = vec![canary.clone(); WRITE_LEN];
    for ((a, b), dst) in lhs
      .iter()
      .zip(rhs.iter())
      .zip(out.iter_mut())
      .take(CYCLE_LEN)
    {
      *dst = a.try_add(b).unwrap();
    }
    for (got, exp) in out.iter().zip(expected_cycle.iter()) {
      assert!(got.as_parts() == exp.as_parts());
      assert!(got.as_parts() != canary.as_parts());
    }

    for dst in out.iter_mut().take(CYCLE_LEN) {
      dst.clone_from(&canary);
    }
    for ((a, b), dst) in lhs
      .iter()
      .zip(rhs.iter())
      .zip(out.iter_mut())
      .take(CYCLE_LEN)
    {
      dst.clone_from(a);
      *dst += b;
    }
    for (got, exp) in out.iter().zip(expected_cycle.iter()) {
      assert!(got.as_parts() == exp.as_parts());
    }

    let mut stage = canary.clone();
    for dst in out.iter_mut().take(CYCLE_LEN) {
      dst.clone_from(&canary);
    }
    for ((a, b), dst) in lhs
      .iter()
      .zip(rhs.iter())
      .zip(out.iter_mut())
      .take(CYCLE_LEN)
    {
      stage.clone_from(a);
      stage += b;
      dst.clone_from(&stage);
    }
    for (got, exp) in out.iter().zip(expected_cycle.iter()) {
      assert!(got.as_parts() == exp.as_parts());
    }

    let mut g = c.benchmark_group("dynamic_linear/throughput_1m");
    g.throughput(Throughput::Elements(WRITE_LEN as u64));
    g.bench_function(format!("{label}/borrowed_output"), |b| {
      b.iter(|| {
        let lhs = black_box(lhs.as_slice());
        let rhs = black_box(rhs.as_slice());
        let out = black_box(out.as_mut_slice());
        for ((a, b), dst) in lhs.iter().zip(rhs.iter()).zip(out.iter_mut()) {
          *dst = a.try_add(b).unwrap();
        }
        black_box(out);
      });
    });
    g.bench_function(format!("{label}/assign_reuse"), |b| {
      b.iter(|| {
        let lhs = black_box(lhs.as_slice());
        let rhs = black_box(rhs.as_slice());
        let out = black_box(out.as_mut_slice());
        for ((a, b), dst) in lhs.iter().zip(rhs.iter()).zip(out.iter_mut()) {
          dst.clone_from(a);
          *dst += b;
        }
        black_box(out);
      });
    });
    g.bench_function(format!("{label}/staged_temporary"), |b| {
      b.iter(|| {
        let lhs = black_box(lhs.as_slice());
        let rhs = black_box(rhs.as_slice());
        let out = black_box(out.as_mut_slice());
        let mut tmp = black_box(canary.clone());
        for ((a, b), dst) in lhs.iter().zip(rhs.iter()).zip(out.iter_mut()) {
          tmp.clone_from(a);
          tmp += b;
          dst.clone_from(&tmp);
        }
        black_box(out);
      });
    });
    g.finish();
  }

  /// Bench-only constant-length word copy.
  #[inline(never)]
  fn copy_words_const<const N: usize>(src: &[u64; N], dst: &mut [u64; N]) {
    *dst = *src;
  }

  /// Bench-only runtime-length slice copy over the same word workload.
  #[inline(never)]
  fn copy_words_slice(src: &[u64], dst: &mut [u64]) {
    dst.copy_from_slice(src);
  }

  fn bench_word_copy_const_vs_slice<const N: usize>(c: &mut Criterion, label: &str) {
    let mut src = [0_u64; N];
    for (i, w) in src.iter_mut().enumerate() {
      *w = 0xa5a5_0000_0000_0001_u64.wrapping_add((i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    }
    let canary = [0x5a5a_5a5a_5a5a_5a5a_u64; N];
    let mut dst = canary;
    assert_ne!(dst, src);
    copy_words_const(&src, &mut dst);
    assert_eq!(dst, src);
    dst = canary;
    copy_words_slice(&src[..], &mut dst[..]);
    assert_eq!(dst, src);

    let mut g = c.benchmark_group("dynamic_linear/word_copy_const_vs_slice");
    g.bench_function(format!("{label}/const_len_{N}"), |b| {
      b.iter(|| {
        copy_words_const(black_box(&src), black_box(&mut dst));
        black_box(&dst);
      });
    });
    g.bench_function(format!("{label}/runtime_slice_{N}"), |b| {
      b.iter(|| {
        let len = black_box(N);
        copy_words_slice(black_box(&src[..len]), black_box(&mut dst[..len]));
        black_box(&dst[..len]);
      });
    });
    g.finish();
  }

  pub(super) fn run(c: &mut Criterion) {
    // Explicit D=2 refusal and signed-to-unsigned refusal prechecks and benchmarks.
    {
      type D2 = DynamicDecimal<U2, i8>;
      type U18Dec = DynamicDecimal<U18, u64>;

      let d2_a = D2::parse("9.9").unwrap();
      let d2_b = D2::parse("0.1").unwrap();
      assert_eq!(d2_a.try_add(&d2_b), Err(DynamicDecimalError::OutOfRange));
      let d2_1e2 = D2::parse("1e2").unwrap();
      let d2_99 = D2::parse("99").unwrap();
      assert_eq!(d2_1e2.try_sub(&d2_99).unwrap().into_parts(), (1, 0));

      let neg18 = D18::parse("-1.50").unwrap();
      assert_eq!(
        neg18.to_precision::<U18Dec>(),
        Err(DynamicDecimalError::Negative)
      );

      let mut g = c.benchmark_group("dynamic_linear/refusal_special");
      g.bench_function("d2_9_9_plus_0_1_overflow", |b| {
        b.iter(|| {
          let r = black_box(&d2_a).try_add(black_box(&d2_b));
          black_box(&r);
        });
      });
      g.bench_function("signed_to_unsigned_negative", |b| {
        b.iter(|| {
          let r = black_box(&neg18).to_precision::<U18Dec>();
          black_box(&r);
        });
      });
      g.finish();
    }

    // D = 18: native signed & unsigned, [u32; 2], [u64; 1], Box, Rc, Arc, triomphe::Arc.
    {
      let texts = CapacityTexts::new(18);
      let mut refs = CapacityRefs::default();
      bench_storage::<D18>(c, "d18", "native_i64", true, &texts, &mut refs);
      bench_storage::<DynamicDecimal<U18, u64>>(c, "d18", "native_u64", false, &texts, &mut refs);
      bench_storage::<DynamicDecimal<U18, Int<U64, [u32; 2]>>>(
        c, "d18", "u32x2", true, &texts, &mut refs,
      );
      bench_storage::<DynamicDecimal<U18, Int<U64, [u64; 1]>>>(
        c, "d18", "u64x1", true, &texts, &mut refs,
      );
      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        bench_storage::<DynamicDecimal<U18, Int<U64, Box<[u64; 1]>>>>(
          c,
          "d18",
          "box_u64x1",
          true,
          &texts,
          &mut refs,
        );
        bench_storage::<DynamicDecimal<U18, Int<U64, Rc<[u64; 1]>>>>(
          c, "d18", "rc_u64x1", true, &texts, &mut refs,
        );
      }
      #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
      bench_storage::<DynamicDecimal<U18, Int<U64, Arc<[u64; 1]>>>>(
        c,
        "d18",
        "arc_u64x1",
        true,
        &texts,
        &mut refs,
      );
      #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
      bench_storage::<DynamicDecimal<U18, Int<U64, TriompheArc<[u64; 1]>>>>(
        c,
        "d18",
        "triomphe_u64x1",
        true,
        &texts,
        &mut refs,
      );
    }

    // D = 28: default i128, compact [u32; 3], [u64; 2], Box, Rc.
    {
      let texts = CapacityTexts::new(28);
      let mut refs = CapacityRefs::default();
      bench_storage::<D28>(c, "d28", "native_i128", true, &texts, &mut refs);
      bench_storage::<DynamicDecimal<U28, Int<U96, [u32; 3]>>>(
        c,
        "d28",
        "compact_u32x3",
        true,
        &texts,
        &mut refs,
      );
      bench_storage::<DynamicDecimal<U28, Int<U128, [u64; 2]>>>(
        c, "d28", "u64x2", true, &texts, &mut refs,
      );
      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        bench_storage::<DynamicDecimal<U28, Int<U96, Box<[u32; 3]>>>>(
          c,
          "d28",
          "box_u32x3",
          true,
          &texts,
          &mut refs,
        );
        bench_storage::<DynamicDecimal<U28, Int<U96, Rc<[u32; 3]>>>>(
          c, "d28", "rc_u32x3", true, &texts, &mut refs,
        );
      }
    }

    // D = 38: native i128 & u128, [u32; 4], [u64; 2], Box.
    {
      let texts = CapacityTexts::new(38);
      let mut refs = CapacityRefs::default();
      bench_storage::<D38>(c, "d38", "native_i128", true, &texts, &mut refs);
      bench_storage::<DynamicDecimal<U38, u128>>(c, "d38", "native_u128", false, &texts, &mut refs);
      bench_storage::<DynamicDecimal<U38, Int<U128, [u32; 4]>>>(
        c, "d38", "u32x4", true, &texts, &mut refs,
      );
      bench_storage::<DynamicDecimal<U38, Int<U128, [u64; 2]>>>(
        c, "d38", "u64x2", true, &texts, &mut refs,
      );
      #[cfg(any(feature = "std", feature = "alloc"))]
      bench_storage::<DynamicDecimal<U38, Int<U128, Box<[u64; 2]>>>>(
        c,
        "d38",
        "box_u64x2",
        true,
        &texts,
        &mut refs,
      );
    }

    // D = 76: [u64; 4], [u32; 8], Box, Rc, Arc, triomphe::Arc.
    {
      let texts = CapacityTexts::new(76);
      let mut refs = CapacityRefs::default();
      bench_storage::<D76>(c, "d76", "u64x4", true, &texts, &mut refs);
      bench_storage::<DynamicDecimal<U76, Int<U256, [u32; 8]>>>(
        c, "d76", "u32x8", true, &texts, &mut refs,
      );
      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        bench_storage::<DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>>(
          c,
          "d76",
          "box_u64x4",
          true,
          &texts,
          &mut refs,
        );
        bench_storage::<DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>>(
          c, "d76", "rc_u64x4", true, &texts, &mut refs,
        );
      }
      #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
      bench_storage::<DynamicDecimal<U76, Int<U256, Arc<[u64; 4]>>>>(
        c,
        "d76",
        "arc_u64x4",
        true,
        &texts,
        &mut refs,
      );
      #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
      bench_storage::<DynamicDecimal<U76, Int<U256, TriompheArc<[u64; 4]>>>>(
        c,
        "d76",
        "triomphe_u64x4",
        true,
        &texts,
        &mut refs,
      );
    }

    // D = 100: [u64; 6], [u32; 12], Box, Rc.
    {
      let texts = CapacityTexts::new(100);
      let mut refs = CapacityRefs::default();
      bench_storage::<D100>(c, "d100", "u64x6", true, &texts, &mut refs);
      bench_storage::<DynamicDecimal<U100, Int<U384, [u32; 12]>>>(
        c, "d100", "u32x12", true, &texts, &mut refs,
      );
      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        bench_storage::<DynamicDecimal<U100, Int<U384, Box<[u64; 6]>>>>(
          c,
          "d100",
          "box_u64x6",
          true,
          &texts,
          &mut refs,
        );
        bench_storage::<DynamicDecimal<U100, Int<U384, Rc<[u64; 6]>>>>(
          c, "d100", "rc_u64x6", true, &texts, &mut refs,
        );
      }
    }

    // D = 307 (signed max): [u64; 16], [u32; 32], Box.
    {
      let texts = CapacityTexts::new(307);
      let mut refs = CapacityRefs::default();
      bench_storage::<D307>(c, "d307", "u64x16", true, &texts, &mut refs);
      bench_storage::<DynamicDecimal<U307, Int<U1024, [u32; 32]>>>(
        c, "d307", "u32x32", true, &texts, &mut refs,
      );
      #[cfg(any(feature = "std", feature = "alloc"))]
      bench_storage::<DynamicDecimal<U307, Int<U1024, Box<[u64; 16]>>>>(
        c,
        "d307",
        "box_u64x16",
        true,
        &texts,
        &mut refs,
      );
    }

    // D = 308 (unsigned only, verifying bit 1023 high-bit preservation): u1024, [u32; 32], Box.
    {
      let texts = CapacityTexts::new(308);
      let mut refs = CapacityRefs::default();
      bench_storage::<DynamicDecimal<U308, u1024>>(
        c,
        "d308",
        "unsigned_u64x16",
        false,
        &texts,
        &mut refs,
      );
      bench_storage::<DynamicDecimal<U308, Uint<U1024, [u32; 32]>>>(
        c,
        "d308",
        "unsigned_u32x32",
        false,
        &texts,
        &mut refs,
      );
      #[cfg(any(feature = "std", feature = "alloc"))]
      bench_storage::<DynamicDecimal<U308, Uint<U1024, Box<[u64; 16]>>>>(
        c,
        "d308",
        "unsigned_box_u64x16",
        false,
        &texts,
        &mut refs,
      );
    }

    // Dependent latency & 1M throughput comparing inline and Box reuse strategies.
    bench_latency_and_throughput::<D28>(c, "d28_i128");
    bench_latency_and_throughput::<DynamicDecimal<U28, Int<U96, [u32; 3]>>>(c, "d28_compact_u32x3");
    bench_latency_and_throughput::<D76>(c, "d76_u64x4");
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      type BoxWide = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
      bench_latency_and_throughput::<BoxWide>(c, "d76_box_u64x4");

      // Owned-operand Box addition reusing the left allocation (setup via iter_batched).
      let batch_lhs: Vec<BoxWide> = (0..1024)
        .map(|i| BoxWide::parse(&format!("{}.{:04}", 400_000 + i, (i * 19) % 10_000)).unwrap())
        .collect();
      let batch_rhs: Vec<BoxWide> = (0..1024)
        .map(|i| BoxWide::parse(&format!("{}.{:04}", 500_000 + i, (i * 23) % 10_000)).unwrap())
        .collect();
      let mut g = c.benchmark_group("dynamic_linear/box_owned_reuse");
      g.throughput(Throughput::Elements(batch_lhs.len() as u64));
      g.bench_function("d76_box_owned_lhs_add_ref", |b| {
        b.iter_batched(
          || batch_lhs.clone(),
          |owned_lhs| {
            let rhs = black_box(batch_rhs.as_slice());
            for (a, b) in owned_lhs.into_iter().zip(rhs.iter()) {
              let sum = a + b;
              black_box(&sum);
            }
          },
          BatchSize::LargeInput,
        );
      });
      g.finish();
    }

    // Bench-only runtime-length slice vs constant-length word copy across 128..1024-bit widths.
    bench_word_copy_const_vs_slice::<2>(c, "w128_d38");
    bench_word_copy_const_vs_slice::<4>(c, "w256_d76");
    bench_word_copy_const_vs_slice::<6>(c, "w384_d100");
    bench_word_copy_const_vs_slice::<16>(c, "w1024_d307_308");

    // Matched-output D=28 comparison against rust_decimal (arithmetic separated from conversion).
    #[cfg(feature = "rust-decimal")]
    {
      use ::rust_decimal::Decimal as Rd;
      type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;

      let rd_a = Rd::from_i128_with_scale(1_234_567_890_123_456_789_012_345_678, 8);
      let rd_b = Rd::from_i128_with_scale(2_345_678_901_234_567_890_123_456_789, 8);
      let dd_a = D28::try_from(&rd_a).unwrap();
      let dd_b = D28::try_from(&rd_b).unwrap();
      let cmp_a = Compact28::try_from(&rd_a).unwrap();
      let cmp_b = Compact28::try_from(&rd_b).unwrap();

      let rd_sum = rd_a.checked_add(rd_b).unwrap();
      let dd_sum = dd_a.try_add(&dd_b).unwrap();
      let cmp_sum = cmp_a.try_add(&cmp_b).unwrap();
      assert_eq!(Rd::try_from(&dd_sum).unwrap().unpack(), rd_sum.unpack());
      assert_eq!(Rd::try_from(&cmp_sum).unwrap().unpack(), rd_sum.unpack());

      let mut conv = c.benchmark_group("dynamic_linear/adapter_d28/convert");
      conv.bench_function("import_d28_i128", |b| {
        b.iter(|| {
          let r = D28::try_from(black_box(&rd_a)).unwrap();
          black_box(&r);
        });
      });
      conv.bench_function("import_d28_compact_u32x3", |b| {
        b.iter(|| {
          let r = Compact28::try_from(black_box(&rd_a)).unwrap();
          black_box(&r);
        });
      });
      conv.bench_function("export_d28_i128", |b| {
        b.iter(|| {
          let r = Rd::try_from(black_box(&dd_a)).unwrap();
          black_box(&r);
        });
      });
      conv.bench_function("export_d28_compact_u32x3", |b| {
        b.iter(|| {
          let r = Rd::try_from(black_box(&cmp_a)).unwrap();
          black_box(&r);
        });
      });
      conv.finish();

      let mut add = c.benchmark_group("dynamic_linear/adapter_d28/add_matched_parts");
      add.bench_function("rust_decimal", |b| {
        b.iter(|| {
          let r = black_box(rd_a).checked_add(black_box(rd_b)).unwrap();
          black_box(&r);
        });
      });
      add.bench_function("karat_d28_i128", |b| {
        b.iter(|| {
          let r = black_box(&dd_a).try_add(black_box(&dd_b)).unwrap();
          black_box(&r);
        });
      });
      add.bench_function("karat_d28_compact_u32x3", |b| {
        b.iter(|| {
          let r = black_box(&cmp_a).try_add(black_box(&cmp_b)).unwrap();
          black_box(&r);
        });
      });
      add.finish();

      // Semantic difference noted in group name: rust_decimal fixes implicit 28-digit half-even
      // division whereas DynamicDecimal requires an explicit target scale and rounding mode.
      if Rd::MAX_SCALE == 28 {
        let rd_one = Rd::new(1, 0);
        let rd_three = Rd::new(3, 0);
        let dd_one = D28::ONE;
        let dd_three = D28::from_parts(3, 0).unwrap();
        let cmp_one = Compact28::ONE;
        let cmp_three = Compact28::parse("3").unwrap();
        let rd_q = rd_one.checked_div(rd_three).unwrap();
        let dd_q = dd_one
          .div_round(&dd_three, 28, RoundingMode::HalfEven)
          .unwrap();
        let cmp_q = cmp_one
          .div_round(&cmp_three, 28, RoundingMode::HalfEven)
          .unwrap();
        assert_eq!(Rd::try_from(&dd_q).unwrap().unpack(), rd_q.unpack());
        assert_eq!(Rd::try_from(&cmp_q).unwrap().unpack(), rd_q.unpack());

        let mut div = c.benchmark_group(
          "dynamic_linear/adapter_d28/div_1_over_3_explicit_scale_vs_rd_implicit_28",
        );
        div.bench_function("rust_decimal_implicit_28", |b| {
          b.iter(|| {
            let r = black_box(rd_one).checked_div(black_box(rd_three)).unwrap();
            black_box(&r);
          });
        });
        div.bench_function("karat_d28_i128_explicit_28", |b| {
          b.iter(|| {
            let r = black_box(&dd_one)
              .div_round(black_box(&dd_three), 28, RoundingMode::HalfEven)
              .unwrap();
            black_box(&r);
          });
        });
        div.bench_function("karat_d28_compact_u32x3_explicit_28", |b| {
          b.iter(|| {
            let r = black_box(&cmp_one)
              .div_round(black_box(&cmp_three), 28, RoundingMode::HalfEven)
              .unwrap();
            black_box(&r);
          });
        });
        div.finish();
      }
    }

    // Matched-output D=100 comparison against bigdecimal (arithmetic separated from conversion).
    #[cfg(feature = "bigdecimal")]
    {
      use ::bigdecimal::{BigDecimal as Bd, Context as BdContext, num_bigint::BigInt as BdInt};
      type D100U32 = DynamicDecimal<U100, Int<U384, [u32; 12]>>;

      let a_int: BdInt = "1234567890".repeat(10).parse().unwrap();
      let b_int: BdInt = "2345678901".repeat(10).parse().unwrap();
      let bd_a = Bd::new(a_int, 20);
      let bd_b = Bd::new(b_int, 20);
      let dd_a = D100::try_from(&bd_a).unwrap();
      let dd_b = D100::try_from(&bd_b).unwrap();
      let u32_a = D100U32::try_from(&bd_a).unwrap();
      let u32_b = D100U32::try_from(&bd_b).unwrap();

      let bd_sum = &bd_a + &bd_b;
      let dd_sum = dd_a.try_add(&dd_b).unwrap();
      let u32_sum = u32_a.try_add(&u32_b).unwrap();
      assert_eq!(
        Bd::try_from(&dd_sum).unwrap().as_bigint_and_scale(),
        bd_sum.as_bigint_and_scale()
      );
      assert_eq!(
        Bd::try_from(&u32_sum).unwrap().as_bigint_and_scale(),
        bd_sum.as_bigint_and_scale()
      );

      let mut conv = c.benchmark_group("dynamic_linear/adapter_d100/convert");
      conv.bench_function("import_d100_u64x6", |b| {
        b.iter(|| {
          let r = D100::try_from(black_box(&bd_a)).unwrap();
          black_box(&r);
        });
      });
      conv.bench_function("import_d100_u32x12", |b| {
        b.iter(|| {
          let r = D100U32::try_from(black_box(&bd_a)).unwrap();
          black_box(&r);
        });
      });
      conv.bench_function("export_d100_u64x6", |b| {
        b.iter(|| {
          let r = Bd::try_from(black_box(&dd_a)).unwrap();
          black_box(&r);
        });
      });
      conv.bench_function("export_d100_u32x12", |b| {
        b.iter(|| {
          let r = Bd::try_from(black_box(&u32_a)).unwrap();
          black_box(&r);
        });
      });
      conv.finish();

      let mut add = c.benchmark_group("dynamic_linear/adapter_d100/add_matched_parts");
      add.bench_function("bigdecimal", |b| {
        b.iter(|| {
          let r = black_box(&bd_a) + black_box(&bd_b);
          black_box(&r);
        });
      });
      add.bench_function("karat_d100_u64x6", |b| {
        b.iter(|| {
          let r = black_box(&dd_a).try_add(black_box(&dd_b)).unwrap();
          black_box(&r);
        });
      });
      add.bench_function("karat_d100_u32x12", |b| {
        b.iter(|| {
          let r = black_box(&u32_a).try_add(black_box(&u32_b)).unwrap();
          black_box(&r);
        });
      });
      add.finish();

      if BdContext::default().precision().get() == 100 {
        let bd_one = Bd::new(BdInt::from(1_i64), 0);
        let bd_three = Bd::new(BdInt::from(3_i64), 0);
        let dd_one = D100::ONE;
        let dd_three = D100::from_integer(&3_u8).unwrap();
        let u32_one = D100U32::ONE;
        let u32_three = D100U32::from_integer(&3_u8).unwrap();
        let bd_q = &bd_one / &bd_three;
        let dd_q = dd_one
          .div_round(&dd_three, 100, RoundingMode::HalfEven)
          .unwrap();
        let u32_q = u32_one
          .div_round(&u32_three, 100, RoundingMode::HalfEven)
          .unwrap();
        assert_eq!(
          Bd::try_from(&dd_q).unwrap().as_bigint_and_scale(),
          bd_q.as_bigint_and_scale()
        );
        assert_eq!(
          Bd::try_from(&u32_q).unwrap().as_bigint_and_scale(),
          bd_q.as_bigint_and_scale()
        );

        let mut div = c.benchmark_group(
          "dynamic_linear/adapter_d100/div_1_over_3_explicit_scale_vs_bd_default_context",
        );
        div.bench_function("bigdecimal_default_context_100", |b| {
          b.iter(|| {
            let r = black_box(&bd_one) / black_box(&bd_three);
            black_box(&r);
          });
        });
        div.bench_function("karat_d100_u64x6_explicit_100", |b| {
          b.iter(|| {
            let r = black_box(&dd_one)
              .div_round(black_box(&dd_three), 100, RoundingMode::HalfEven)
              .unwrap();
            black_box(&r);
          });
        });
        div.bench_function("karat_d100_u32x12_explicit_100", |b| {
          b.iter(|| {
            let r = black_box(&u32_one)
              .div_round(black_box(&u32_three), 100, RoundingMode::HalfEven)
              .unwrap();
            black_box(&r);
          });
        });
        div.finish();
      }
    }

    // GrowableDecimal benchmarks beside fixed storage: small 1-word values, 309-digit values, and
    // 4096-digit values (including owned-buffer += reuse).
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use karat::GrowableDecimal;

      let small_a = <GrowableDecimal>::parse("12345678901234.5678").unwrap();
      let small_b = <GrowableDecimal>::parse("23456789012345.6789").unwrap();
      let small_step = <GrowableDecimal>::parse("0.05").unwrap();
      let small_tick = <GrowableDecimal>::parse("0.0500").unwrap();
      let long_a =
        <GrowableDecimal>::parse(&format!("{}123456.1234", "1234567890".repeat(9))).unwrap();
      let mid_a = <GrowableDecimal>::parse(&format!("{}.1234", "1234567890".repeat(30))).unwrap();
      let mid_b = <GrowableDecimal>::parse(&format!("{}.5678", "2345678901".repeat(30))).unwrap();
      let wide_a_text = format!("{}.1234", "1234567890".repeat(200));
      let wide_b_text = format!("{}.5678", "2345678901".repeat(200));
      let wide_a = <GrowableDecimal>::parse(&wide_a_text).unwrap();
      let wide_b = <GrowableDecimal>::parse(&wide_b_text).unwrap();
      let small_odd = <GrowableDecimal>::parse("0.07").unwrap();
      let small_mixed = <GrowableDecimal>::parse("0.75").unwrap();
      let small_fine = <GrowableDecimal>::parse("0.000007").unwrap();
      let small_rate = <GrowableDecimal>::parse("1.05").unwrap();
      let small_zeros = <GrowableDecimal>::parse("1500.00").unwrap();
      let factor = <GrowableDecimal>::parse("1543.125").unwrap();
      let mid_product = mid_b.try_mul(&factor).unwrap();
      let wide_product = wide_b.try_mul(&factor).unwrap();
      assert_eq!(mid_product.div_exact(&mid_b).unwrap(), factor);
      assert_eq!(wide_product.div_exact(&wide_b).unwrap(), factor);

      let mut group = c.benchmark_group("dynamic_linear/growable");
      group.bench_function("small_add_borrowed", |b| {
        b.iter(|| black_box(black_box(&small_a).try_add(black_box(&small_b)).unwrap()));
      });
      group.bench_function("small_add_assign_reuse", |b| {
        let mut dst = small_a.clone();
        b.iter(|| {
          dst.clone_from(black_box(&small_a));
          dst += black_box(&small_b);
          black_box(&dst);
        });
      });
      group.bench_function("small_rem_assign_tick", |b| {
        let mut dst = small_a.clone();
        b.iter(|| {
          dst.clone_from(black_box(&small_a));
          dst %= black_box(&small_tick);
          black_box(&dst);
        });
      });
      group.bench_function("d100_rem_assign_tick", |b| {
        let mut dst = long_a.clone();
        b.iter(|| {
          dst.clone_from(black_box(&long_a));
          dst %= black_box(&small_tick);
          black_box(&dst);
        });
      });
      group.bench_function("small_mul_borrowed", |b| {
        b.iter(|| black_box(black_box(&small_a).try_mul(black_box(&small_b)).unwrap()));
      });
      group.bench_function("small_div_round_6", |b| {
        b.iter(|| {
          black_box(
            black_box(&small_a)
              .div_round(black_box(&small_step), 6, RoundingMode::HalfEven)
              .unwrap(),
          )
        });
      });
      group.bench_function("d304_add", |b| {
        b.iter(|| black_box(black_box(&mid_a).try_add(black_box(&mid_b)).unwrap()));
      });
      group.bench_function("d304_mul", |b| {
        b.iter(|| black_box(black_box(&mid_a).try_mul(black_box(&mid_b)).unwrap()));
      });
      group.bench_function("d2004_parse", |b| {
        b.iter(|| black_box(<GrowableDecimal>::parse(black_box(&wide_a_text)).unwrap()));
      });
      group.bench_function("d2004_add", |b| {
        b.iter(|| black_box(black_box(&wide_a).try_add(black_box(&wide_b)).unwrap()));
      });
      group.bench_function("d2004_mul_4008", |b| {
        b.iter(|| black_box(black_box(&wide_a).try_mul(black_box(&wide_b)).unwrap()));
      });
      group.bench_function("d2004_div_round_100", |b| {
        b.iter(|| {
          black_box(
            black_box(&wide_a)
              .div_round(black_box(&wide_b), 100, RoundingMode::HalfEven)
              .unwrap(),
          )
        });
      });
      group.bench_function("one", |b| {
        b.iter(|| black_box(<GrowableDecimal>::one()));
      });
      group.bench_function("small_div_round_odd", |b| {
        b.iter(|| {
          black_box(
            black_box(&small_a)
              .div_round(black_box(&small_odd), 6, RoundingMode::HalfEven)
              .unwrap(),
          )
        });
      });
      group.bench_function("small_div_exact", |b| {
        b.iter(|| {
          black_box(
            black_box(&small_a)
              .div_exact(black_box(&small_step))
              .unwrap(),
          )
        });
      });
      group.bench_function("d304_div_exact", |b| {
        b.iter(|| {
          black_box(
            black_box(&mid_product)
              .div_exact(black_box(&mid_b))
              .unwrap(),
          )
        });
      });
      group.bench_function("d2004_div_exact", |b| {
        b.iter(|| {
          black_box(
            black_box(&wide_product)
              .div_exact(black_box(&wide_b))
              .unwrap(),
          )
        });
      });
      group.bench_function("small_rem_mixed", |b| {
        b.iter(|| {
          black_box(
            black_box(&small_a)
              .try_rem(black_box(&small_mixed))
              .unwrap(),
          )
        });
      });
      group.bench_function("small_rem_coarse", |b| {
        b.iter(|| black_box(black_box(&small_b).try_rem(black_box(&small_fine)).unwrap()));
      });
      group.bench_function("small_pow_20", |b| {
        b.iter(|| black_box(black_box(&small_rate).try_pow(black_box(20)).unwrap()));
      });
      group.bench_function("small_hash_zeros", |b| {
        b.iter(|| black_box(hash_one(black_box(&small_zeros))));
      });
      group.bench_function("small_from_f64", |b| {
        b.iter(|| black_box(<GrowableDecimal>::exact_from_f64(black_box(0.1)).unwrap()));
      });
      group.bench_function("d2004_display", |b| {
        let mut text = String::with_capacity(wide_a_text.len());
        b.iter(|| {
          text.clear();
          write!(&mut text, "{}", black_box(&wide_a)).unwrap();
          black_box(text.as_bytes());
        });
      });
      group.finish();
    }
  }
}

/// Benchmarks `DynamicDecimal` operations across digit capacities, limb widths, heap storages,
/// dependent latency, 1M-element throughput, word copy shapes, and matched adapter comparisons.
/// Filter by `dynamic_linear/`.
fn dynamic_linear(c: &mut Criterion) {
  dynamic_bench::run(c);
}
