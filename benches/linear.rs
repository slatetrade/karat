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
  targets = linear, dynamic_d28, decimal_adapters
}
criterion_main!(benches);
