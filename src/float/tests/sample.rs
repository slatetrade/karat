//! Tests of the float generator and of the `arbitrary`, `proptest` and `quickcheck` impls.

use std::{vec, vec::Vec};

use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F80, F128, Kind, MINI, Mini, Model,
  StoragePattern,
};
use crate::{
  FiniteOnly, Float, FloatLayout, Ieee, NanOnly, X87,
  aliases::{self, f80},
  float::{
    format::Spec,
    sample::{bits, float},
  },
  sample::tests::{SAMPLES, SplitMix, paths},
};

const F16_EDGES: &[u128] = &[
  0x0000, 0x0001, 0x03ff, 0x0400, 0x3c00, 0x7bff, 0x7e00, 0x7c00,
];
const BF16_EDGES: &[u128] = &[
  0x0000, 0x0001, 0x007f, 0x0080, 0x3f80, 0x7f7f, 0x7fc0, 0x7f80,
];
const F128_EDGES: &[u128] = &[
  0,
  1,
  0x0000_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
  0x0001u128 << 112,
  0x3fffu128 << 112,
  0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
  0x7fff_8u128 << 108,
  0x7fffu128 << 112,
];
const F80_EDGES: &[u128] = &[
  0,
  1,
  0x0000_7fff_ffff_ffff_ffff,
  0x0001_8000_0000_0000_0000,
  0x3fff_8000_0000_0000_0000,
  0x7ffe_ffff_ffff_ffff_ffff,
  0x7fff_c000_0000_0000_0000,
  0x7fff_8000_0000_0000_0000,
  0x0000_8000_0000_0000_0000,
];
const F8E4M3_EDGES: &[u128] = &[0x00, 0x01, 0x07, 0x08, 0x38, 0x7e, 0x7f];
const F8E5M2_EDGES: &[u128] = &[0x00, 0x01, 0x03, 0x04, 0x3c, 0x7b, 0x7e, 0x7c];
const F6E2M3_EDGES: &[u128] = &[0x00, 0x01, 0x07, 0x08, 0x08, 0x1f];
const F6E3M2_EDGES: &[u128] = &[0x00, 0x01, 0x03, 0x04, 0x0c, 0x1f];
const F4E2M1_EDGES: &[u128] = &[0x0, 0x1, 0x1, 0x2, 0x2, 0x7];
const MINI_EDGES: &[u128] = &[0x00, 0x01, 0x07, 0x18, 0x38, 0x6f, 0x7c, 0x78, 0x08];

/// Checks 4,096 drawn encodings of `model`: no bit above the width, every class of the format with
/// both signs (quiet and signaling NaNs as one class, and for `X87` pseudo-denormals and
/// unsupported encodings too), and every bit of the width both 1 and 0.
#[inline(never)]
fn check_draws(name: &str, model: Model, values: &[u128]) {
  assert_eq!(values.len(), SAMPLES, "{name}");
  let mask = u128::MAX >> (128 - model.bits());
  let mut ones = 0u128;
  let mut zeros = 0u128;
  let mut zero = [false; 2];
  let mut subnormal = [false; 2];
  let mut normal = [false; 2];
  let mut infinity = [false; 2];
  let mut nan = [false; 2];
  let mut pseudo_denormal = [false; 2];
  let mut unsupported = [false; 2];

  for &bits in values {
    assert_eq!(bits & !mask, 0, "{name}: high bits in {bits:#x}");
    ones |= bits;
    zeros |= !bits & mask;
    let (class, neg) = model.decode(bits);
    let sign = usize::from(neg);
    match class {
      Class::Zero => zero[sign] = true,
      Class::Subnormal => subnormal[sign] = true,
      Class::Normal => normal[sign] = true,
      Class::PseudoDenormal => pseudo_denormal[sign] = true,
      Class::Infinity => infinity[sign] = true,
      Class::QuietNan | Class::SignalingNan => nan[sign] = true,
      Class::Unsupported => unsupported[sign] = true,
    }
  }

  assert_eq!(ones, mask, "{name}: bit never 1 ({ones:#x})");
  assert_eq!(zeros, mask, "{name}: bit never 0 ({zeros:#x})");
  assert_eq!(zero, [true, true], "{name}: zeros");
  assert_eq!(subnormal, [true, true], "{name}: subnormals");
  assert_eq!(normal, [true, true], "{name}: normals");
  match model.kind {
    Kind::FiniteOnly => {
      assert_eq!(infinity, [false, false], "{name}: infinities");
      assert_eq!(nan, [false, false], "{name}: nans");
      assert_eq!(pseudo_denormal, [false, false], "{name}: pseudo-denormals");
      assert_eq!(unsupported, [false, false], "{name}: unsupported");
    }
    Kind::NanOnly => {
      assert_eq!(infinity, [false, false], "{name}: infinities");
      assert_eq!(nan, [true, true], "{name}: nans");
      assert_eq!(pseudo_denormal, [false, false], "{name}: pseudo-denormals");
      assert_eq!(unsupported, [false, false], "{name}: unsupported");
    }
    Kind::Ieee => {
      assert_eq!(infinity, [true, true], "{name}: infinities");
      assert_eq!(nan, [true, true], "{name}: nans");
      assert_eq!(pseudo_denormal, [false, false], "{name}: pseudo-denormals");
      assert_eq!(unsupported, [false, false], "{name}: unsupported");
    }
    Kind::X87 => {
      assert_eq!(infinity, [true, true], "{name}: infinities");
      assert_eq!(nan, [true, true], "{name}: nans");
      assert_eq!(pseudo_denormal, [true, true], "{name}: pseudo-denormals");
      assert_eq!(unsupported, [true, true], "{name}: unsupported");
    }
  }
}

#[inline(never)]
fn check_small_paths<F: Spec>(name: &str, model: Model, edges: &[u128], expected_paths: usize) {
  let k = edges.len() as u128;
  let total_weight = 8 * 2 * k * 2048;
  let count = 1usize << model.bits();
  let mut weights = vec![0u128; count];
  let mut path_count = 0usize;
  paths(
    &[],
    |source| bits::<F>(source),
    |path, value| {
      assert!(value < count as u128, "{name}: {value:#x} above width");
      let product: u128 = path.iter().map(|&(_, bound)| u128::from(bound)).product();
      assert_eq!(total_weight % product, 0, "{name}: {path:?}");
      weights[value as usize] += total_weight / product;
      path_count += 1;
    },
  );
  assert_eq!(path_count, expected_paths, "{name}");

  let sign_bit = 1u128 << (model.bits() - 1);
  for (enc, &weight) in weights.iter().enumerate() {
    let enc_u128 = enc as u128;
    let mag = enc_u128 & (sign_bit - 1);
    let edge_hits = edges.iter().filter(|&&edge| edge == mag).count() as u128;
    let pattern_weight = match model.kind {
      Kind::X87 => {
        let (class, _) = model.decode(enc_u128);
        if class.is_pseudo_denormal() || class.is_unsupported() {
          2 * k * 7
        } else {
          2 * k * 105
        }
      }
      Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => 2 * k * 2048 * 7 / count as u128,
    };
    let expected = edge_hits * 2048 + pattern_weight;
    assert_eq!(weight, expected, "{name}: encoding {enc:#x}");
  }
}

#[test]
fn small_formats_every_path_has_exact_weight() {
  check_small_paths::<(U2, U1, FiniteOnly)>("f4e2m1", F4E2M1, F4E2M1_EDGES, 1804);
  check_small_paths::<(U2, U3, FiniteOnly)>("f6e2m3", F6E2M3, F6E2M3_EDGES, 1804);
  check_small_paths::<(U3, U2, FiniteOnly)>("f6e3m2", F6E3M2, F6E3M2_EDGES, 1804);
  check_small_paths::<(U4, U3, NanOnly)>("f8e4m3", F8E4M3, F8E4M3_EDGES, 1806);
  check_small_paths::<(U5, U2, Ieee)>("f8e5m2", F8E5M2, F8E5M2_EDGES, 1808);
  check_small_paths::<Mini>("Mini", MINI, MINI_EDGES, 14354);
}

#[inline(never)]
fn check_wide_edges<F: Spec>(name: &str, model: Model, edges: &[u128]) {
  let sign_bit = 1u128 << (model.bits() - 1);
  let total = 2 * edges.len() as u32;
  for choice in 0..total {
    let mut visited = 0usize;
    paths(
      &[0, choice],
      |source| bits::<F>(source),
      |path, value| {
        visited += 1;
        assert_eq!(path, [(0, 8), (choice, total)], "{name}: choice {choice}");
        let sign = if choice.is_multiple_of(2) {
          0
        } else {
          sign_bit
        };
        let expected = sign | edges[(choice / 2) as usize];
        assert_eq!(value, expected, "{name}: choice {choice}");
      },
    );
    assert_eq!(visited, 1, "{name}: choice {choice}");
  }
}

#[test]
fn wide_formats_edge_values() {
  check_wide_edges::<(U5, U10, Ieee)>("f16", F16, F16_EDGES);
  check_wide_edges::<(U8, U7, Ieee)>("bf16", BF16, BF16_EDGES);
  check_wide_edges::<(U15, U112, Ieee)>("f128", F128, F128_EDGES);
  check_wide_edges::<(U15, U64, X87)>("f80", F80, F80_EDGES);
}

#[inline(never)]
fn check_wide_bits<F: Spec>(name: &str, model: Model) {
  let mask = u128::MAX >> (128 - model.bits());
  let n_bytes = model.bits().div_ceil(8) as usize;
  let mut patterns = vec![0u128, mask];
  for bit in 0..model.bits() {
    patterns.push(1u128 << bit);
  }
  for pattern in patterns {
    let mut prefix = vec![1u32];
    for i in (0..n_bytes).rev() {
      prefix.push(((pattern >> (i * 8)) & 0xff) as u32);
    }
    if matches!(model.kind, Kind::X87) {
      prefix.push(0);
    }
    let mut visited = 0usize;
    paths(
      &prefix,
      |source| bits::<F>(source),
      |path, value| {
        visited += 1;
        assert_eq!(path.len(), prefix.len(), "{name}: pattern {pattern:#x}");
        assert_eq!(value, pattern, "{name}: pattern {pattern:#x}");
      },
    );
    assert_eq!(visited, 1, "{name}: pattern {pattern:#x}");
  }
}

#[test]
fn wide_formats_every_bit_of_pattern() {
  check_wide_bits::<(U5, U10, Ieee)>("f16", F16);
  check_wide_bits::<(U8, U7, Ieee)>("bf16", BF16);
  check_wide_bits::<(U15, U112, Ieee)>("f128", F128);
  check_wide_bits::<(U15, U64, X87)>("f80", F80);
}

#[test]
fn f80_integer_bit_adjustment() {
  let cases: [(u128, u128); 6] = [
    (0x3fff_0000_0000_0000_0000, 0x3fff_8000_0000_0000_0000),
    (0xbfff_7fff_ffff_ffff_ffff, 0xbfff_ffff_ffff_ffff_ffff),
    (0x0000_8000_0000_0000_0001, 0x0000_0000_0000_0000_0001),
    (0x8000_8000_0000_0000_0000, 0x8000_0000_0000_0000_0000),
    (0x7fff_0000_0000_0000_0000, 0x7fff_8000_0000_0000_0000),
    (0x0001_8000_0000_0000_0000, 0x0001_8000_0000_0000_0000),
  ];
  for (drawn, adjusted) in cases {
    for last in 0..8u32 {
      let mut prefix = vec![1u32];
      for i in (0..10).rev() {
        prefix.push(((drawn >> (i * 8)) & 0xff) as u32);
      }
      prefix.push(last);
      let mut visited = 0usize;
      paths(
        &prefix,
        |source| bits::<(U15, U64, X87)>(source),
        |path, value| {
          visited += 1;
          assert_eq!(path.len(), 12);
          let expected = if last == 0 { drawn } else { adjusted };
          assert_eq!(value, expected, "drawn {drawn:#x}, last {last}");
        },
      );
      assert_eq!(visited, 1);
    }
  }
}

#[inline(never)]
fn draw_256<E, M, C, R>(seed: u64, to_bits: fn(&Float<E, M, C, R>) -> R) -> Vec<u128>
where
  R: StoragePattern,
  (E, M, C): FloatLayout<R>,
{
  let mut source = SplitMix(seed);
  (0..256)
    .map(|_| {
      let value: Float<E, M, C, R> = float(&mut source);
      to_bits(&value).to_u128()
    })
    .collect()
}

#[test]
fn alternate_storages_draw_identical_bits() {
  let seed = 0xf10a_7001;
  assert_eq!(
    draw_256::<U5, U10, Ieee, [u8; 2]>(seed, Float::<U5, U10, Ieee, [u8; 2]>::to_bits),
    draw_256::<U5, U10, Ieee, u16>(seed, aliases::f16::to_bits),
  );
  let f80_default = draw_256::<U15, U64, X87, u128>(seed, f80::to_bits);
  assert_eq!(
    draw_256::<U15, U64, X87, [u8; 10]>(seed, Float::<U15, U64, X87, [u8; 10]>::to_bits),
    f80_default,
  );
  assert_eq!(
    draw_256::<U15, U64, X87, [u32; 3]>(seed, Float::<U15, U64, X87, [u32; 3]>::to_bits),
    f80_default,
  );
}

#[cfg(feature = "arbitrary")]
mod arbitrary_tests {
  use std::{vec, vec::Vec};

  use ::arbitrary::{Arbitrary, Unstructured};
  use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

  use super::{
    BF16, BF16_EDGES, F4E2M1, F4E2M1_EDGES, F6E2M3, F6E2M3_EDGES, F6E3M2, F6E3M2_EDGES, F8E4M3,
    F8E4M3_EDGES, F8E5M2, F8E5M2_EDGES, F16, F16_EDGES, F80, F80_EDGES, F128, F128_EDGES, Kind,
    Model, SAMPLES, SplitMix, StoragePattern, check_draws,
  };
  use crate::{
    FiniteOnly, Float, FloatLayout, Ieee, NanOnly, X87,
    aliases::{self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80},
  };

  #[inline(never)]
  fn check_arbitrary_format<E, M, C, R>(
    name: &str,
    model: Model,
    edges: &[u128],
    expected_upper: usize,
    to_bits: fn(&Float<E, M, C, R>) -> R,
  ) where
    R: StoragePattern,
    (E, M, C): FloatLayout<R>,
  {
    assert_eq!(
      <Float<E, M, C, R> as Arbitrary<'_>>::size_hint(0),
      (2, Some(expected_upper)),
      "{name}: size_hint"
    );

    let sign_bit = 1u128 << (model.bits() - 1);
    let mask = u128::MAX >> (128 - model.bits());

    // Every edge value reads 2 bytes.
    for choice in 0..(2 * edges.len()) {
      let input = [0u8, choice as u8, 0xff, 0xff];
      let mut data = Unstructured::new(&input);
      let value = <Float<E, M, C, R> as Arbitrary<'_>>::arbitrary(&mut data).unwrap();
      assert_eq!(input.len() - data.len(), 2, "{name}: edge choice {choice}");
      let sign = if choice.is_multiple_of(2) {
        0
      } else {
        sign_bit
      };
      assert_eq!(
        to_bits(&value).to_u128(),
        sign | edges[choice / 2],
        "{name}: edge choice {choice}"
      );
    }

    // All-ones pattern and a distinct-byte pattern both read the upper bound of `size_hint`.
    let n_bytes = model.bits().div_ceil(8) as usize;
    let mut custom_bytes = Vec::with_capacity(n_bytes);
    for i in 0..n_bytes {
      custom_bytes.push(0x95u8.wrapping_add((i as u8).wrapping_mul(0x1d)));
    }
    for raw_bytes in [vec![0xffu8; n_bytes], custom_bytes] {
      let mut input = vec![1u8];
      input.extend_from_slice(&raw_bytes);
      input.extend_from_slice(&[0u8, 0xff, 0xff]);
      let mut data = Unstructured::new(&input);
      let value = <Float<E, M, C, R> as Arbitrary<'_>>::arbitrary(&mut data).unwrap();
      assert_eq!(
        input.len() - data.len(),
        expected_upper,
        "{name}: pattern bytes read"
      );
      let mut expected = 0u128;
      for &b in &raw_bytes {
        expected = (expected << 8) | u128::from(b);
      }
      expected &= mask;
      assert_eq!(to_bits(&value).to_u128(), expected, "{name}: pattern value");
    }

    // Empty data gives `+0`.
    let mut empty = Unstructured::new(&[]);
    let zero = <Float<E, M, C, R> as Arbitrary<'_>>::arbitrary(&mut empty).unwrap();
    assert_eq!(to_bits(&zero).to_u128(), 0, "{name}: empty gives +0");

    // Short data: every prefix of `[1, 0x3f, 0xff, ...]` (17 bytes) succeeds without error.
    let mut short_src = [0xffu8; 17];
    short_src[0] = 1;
    short_src[1] = 0x3f;
    for len in 0..=17 {
      let mut data = Unstructured::new(&short_src[..len]);
      let value = <Float<E, M, C, R> as Arbitrary<'_>>::arbitrary(&mut data).unwrap();
      let got = to_bits(&value).to_u128();
      assert_eq!(got & !mask, 0, "{name}: prefix len {len}");
      if len == 0 {
        assert_eq!(got, 0, "{name}: len 0");
      } else if !matches!(model.kind, Kind::X87) || len < 12 {
        let mut expected = 0u128;
        for i in 0..n_bytes {
          let b = short_src[..len].get(1 + i).copied().unwrap_or(0);
          expected = (expected << 8) | u128::from(b);
        }
        expected &= mask;
        assert_eq!(got, expected, "{name}: prefix len {len}");
      }
    }

    // 4,096 random draws cover every class, sign and bit.
    let mut rng = SplitMix(0xa4b1_f000 ^ u64::from(model.bits()) ^ (edges.len() as u64));
    let raw: Vec<u8> = (0..SAMPLES * expected_upper)
      .map(|_| rng.next_u64() as u8)
      .collect();
    let mut data = Unstructured::new(&raw);
    let values: Vec<u128> = (0..SAMPLES)
      .map(|_| {
        let before = data.len();
        let value = <Float<E, M, C, R> as Arbitrary<'_>>::arbitrary(&mut data).unwrap();
        let used = before - data.len();
        assert!(
          (2..=expected_upper).contains(&used),
          "{name}: used {used} outside 2..={expected_upper}"
        );
        to_bits(&value).to_u128()
      })
      .collect();
    check_draws(name, model, &values);
  }

  #[test]
  fn arbitrary_all_formats() {
    check_arbitrary_format::<U5, U10, Ieee, u16>("f16", F16, F16_EDGES, 3, aliases::f16::to_bits);
    check_arbitrary_format::<U8, U7, Ieee, u16>("bf16", BF16, BF16_EDGES, 3, bf16::to_bits);
    check_arbitrary_format::<U15, U112, Ieee, u128>(
      "f128",
      F128,
      F128_EDGES,
      17,
      aliases::f128::to_bits,
    );
    check_arbitrary_format::<U15, U64, X87, u128>("f80", F80, F80_EDGES, 12, f80::to_bits);
    check_arbitrary_format::<U15, U64, X87, [u8; 10]>(
      "f80[u8;10]",
      F80,
      F80_EDGES,
      12,
      Float::<U15, U64, X87, [u8; 10]>::to_bits,
    );
    check_arbitrary_format::<U4, U3, NanOnly, u8>(
      "f8e4m3",
      F8E4M3,
      F8E4M3_EDGES,
      2,
      f8e4m3::to_bits,
    );
    check_arbitrary_format::<U5, U2, Ieee, u8>("f8e5m2", F8E5M2, F8E5M2_EDGES, 2, f8e5m2::to_bits);
    check_arbitrary_format::<U2, U3, FiniteOnly, u8>(
      "f6e2m3",
      F6E2M3,
      F6E2M3_EDGES,
      2,
      f6e2m3::to_bits,
    );
    check_arbitrary_format::<U3, U2, FiniteOnly, u8>(
      "f6e3m2",
      F6E3M2,
      F6E3M2_EDGES,
      2,
      f6e3m2::to_bits,
    );
    check_arbitrary_format::<U2, U1, FiniteOnly, u8>(
      "f4e2m1",
      F4E2M1,
      F4E2M1_EDGES,
      2,
      f4e2m1::to_bits,
    );
  }

  #[test]
  fn arbitrary_f128_short_data_prefixes() {
    let mut input = [0xffu8; 17];
    input[0] = 1;
    input[1] = 0x3f;

    let read = |len: usize| -> u128 {
      let mut data = Unstructured::new(&input[..len]);
      aliases::f128::arbitrary(&mut data).unwrap().to_bits()
    };

    assert_eq!(read(0), 0);
    assert_eq!(read(1), 0);
    assert_eq!(read(2), 0x3fu128 << 120);
    assert_eq!(read(3), 0x3fffu128 << 112);
    for len in 4..=17 {
      let trailing_zeros = (17 - len) * 8;
      let expected =
        (0x3fff_ffff_ffff_ffff_ffff_ffff_ffff_ffffu128 >> trailing_zeros) << trailing_zeros;
      assert_eq!(read(len), expected, "len {len}");
    }
  }
}
