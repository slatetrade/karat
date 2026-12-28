//! Tests of the float generator, the candidate lists, the search, and the `arbitrary`, `proptest`
//! and `quickcheck` impls.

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
  0x7fff_8000u128 << 96,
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

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
mod candidates_tests {
  use std::{collections::BTreeSet, vec, vec::Vec};

  use num_bigint::BigInt;
  use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

  use super::{
    BF16, BF16_EDGES, Class, F4E2M1, F4E2M1_EDGES, F6E2M3, F6E2M3_EDGES, F6E3M2, F6E3M2_EDGES,
    F8E4M3, F8E4M3_EDGES, F8E5M2, F8E5M2_EDGES, F16, F16_EDGES, F80, F80_EDGES, F128, F128_EDGES,
    Kind, MINI, MINI_EDGES, Mini, Model, SplitMix, bits,
  };
  use crate::{
    FiniteOnly, Ieee, NanOnly, X87,
    float::{format::Spec, sample::Search, tests::exact::encode},
  };

  pub(super) const F16_CANDIDATES: &[(u128, &[u128])] = &[
    (0x0000, &[]),
    (0x8000, &[0x0000]),
    (0x3c00, &[0x0000]),
    (0xbc00, &[0x0000, 0x3c00]),
    (0xc640, &[0x0000, 0xc400, 0xc600, 0x4640, 0xbe40, 0xc240]),
    (
      0x0001,
      &[0x0000, 0x3c00, 0x0c00, 0x0040, 0x0008, 0x0004, 0x0002],
    ),
    (
      0x83ff,
      &[
        0x0000, 0x8200, 0x8300, 0x8380, 0x83c0, 0x83e0, 0x83f0, 0x83f8, 0x83fc, 0x83fe, 0x03ff,
        0xbffe, 0xa3fe, 0x93fe, 0x8bfe, 0x87fe,
      ],
    ),
    (0x7e00, &[0x0000]),
    (0xfd01, &[0x0000, 0x7e00]),
    (0x7c00, &[0x0000, 0x7bff]),
    (0xfc00, &[0x0000, 0x7c00, 0xfbff]),
  ];

  pub(super) const BF16_CANDIDATES: &[(u128, &[u128])] =
    &[(0x4049, &[0x0000, 0x4000, 0x4040, 0x4048, 0x3fc9])];

  pub(super) const F8E4M3_CANDIDATES: &[(u128, &[u128])] = &[
    (0xff, &[0x00, 0x7f]),
    (0xfe, &[0x00, 0xf8, 0xfc, 0x7e, 0xbe, 0xde, 0xee, 0xf6]),
  ];

  pub(super) const F4E2M1_CANDIDATES: &[(u128, &[u128])] = &[(0xf, &[0x0, 0xe, 0x7, 0xb, 0xd])];

  pub(super) const F6E2M3_CANDIDATES: &[(u128, &[u128])] = &[(0x01, &[0x00, 0x08, 0x04, 0x02])];

  pub(super) const F80_CANDIDATES: &[(u128, &[u128])] = &[
    (
      0x8000_c000_0000_0000_0000,
      &[
        0x0000_0000_0000_0000_0000,
        0x8001_c000_0000_0000_0000,
        0x8001_8000_0000_0000_0000,
        0x0001_c000_0000_0000_0000,
        0xbfff_c000_0000_0000_0000,
        0xa000_c000_0000_0000_0000,
        0x9001_c000_0000_0000_0000,
        0x8801_c000_0000_0000_0000,
        0x8401_c000_0000_0000_0000,
        0x8201_c000_0000_0000_0000,
        0x8101_c000_0000_0000_0000,
        0x8081_c000_0000_0000_0000,
        0x8041_c000_0000_0000_0000,
        0x8021_c000_0000_0000_0000,
        0x8011_c000_0000_0000_0000,
        0x8009_c000_0000_0000_0000,
        0x8005_c000_0000_0000_0000,
        0x8003_c000_0000_0000_0000,
        0x8002_c000_0000_0000_0000,
      ],
    ),
    (
      0xbfff_0000_0000_0000_0000,
      &[0x0000_0000_0000_0000_0000, 0x7fff_c000_0000_0000_0000],
    ),
    (
      0x7fff_0000_0000_0000_0000,
      &[0x0000_0000_0000_0000_0000, 0x7fff_c000_0000_0000_0000],
    ),
    (
      0xffff_8000_0000_0000_0000,
      &[
        0x0000_0000_0000_0000_0000,
        0x7fff_8000_0000_0000_0000,
        0xfffe_ffff_ffff_ffff_ffff,
      ],
    ),
  ];

  pub(super) const F128_CANDIDATES: &[(u128, &[u128])] = &[
    (
      0x4005_9000_0000_0000_0000_0000_0000_0000,
      &[
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x4005_0000_0000_0000_0000_0000_0000_0000,
        0x4005_8000_0000_0000_0000_0000_0000_0000,
        0x3fff_9000_0000_0000_0000_0000_0000_0000,
        0x4002_9000_0000_0000_0000_0000_0000_0000,
        0x4003_9000_0000_0000_0000_0000_0000_0000,
        0x4004_9000_0000_0000_0000_0000_0000_0000,
      ],
    ),
    (
      0x0000_0000_0000_0000_0000_0000_0000_0001,
      &[
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x3fff_0000_0000_0000_0000_0000_0000_0000,
        0x1fc8_0000_0000_0000_0000_0000_0000_0000,
        0x0fad_0000_0000_0000_0000_0000_0000_0000,
        0x079f_0000_0000_0000_0000_0000_0000_0000,
        0x0398_0000_0000_0000_0000_0000_0000_0000,
        0x0195_0000_0000_0000_0000_0000_0000_0000,
        0x0093_0000_0000_0000_0000_0000_0000_0000,
        0x0012_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0002_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0002_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0002_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0200,
        0x0000_0000_0000_0000_0000_0000_0000_0020,
        0x0000_0000_0000_0000_0000_0000_0000_0008,
        0x0000_0000_0000_0000_0000_0000_0000_0004,
        0x0000_0000_0000_0000_0000_0000_0000_0002,
      ],
    ),
  ];

  /// Returns `true` if `bits` encodes a finite number whose magnitude is at least 1024 (`2^10`).
  pub(super) fn prop_at_least_1024(model: Model, bits: u128) -> bool {
    let (class, _) = model.decode(bits);
    if !matches!(
      class,
      Class::Subnormal | Class::Normal | Class::PseudoDenormal
    ) {
      return false;
    }
    let (sig, exp) = model.finite(bits);
    exp + sig.ilog2() as i32 >= 10
  }

  /// Returns `true` if `bits` encodes an `f128` that is infinite or has leading exponent `>= 1000`.
  pub(super) fn prop_f128_large_or_inf(bits: u128) -> bool {
    let (class, _) = F128.decode(bits);
    match class {
      Class::Infinity => true,
      Class::Subnormal | Class::Normal => {
        let (sig, exp) = F128.finite(bits);
        exp + sig.ilog2() as i32 >= 1000
      }
      _ => false,
    }
  }

  #[derive(Clone, Copy)]
  struct Specials {
    max: u128,
    nan: Option<u128>,
    inf: Option<u128>,
  }

  fn specials_from_edges(model: Model, edges: &[u128]) -> Specials {
    Specials {
      max: edges[5],
      nan: match model.kind {
        Kind::FiniteOnly => None,
        Kind::NanOnly | Kind::Ieee | Kind::X87 => Some(edges[6]),
      },
      inf: match model.kind {
        Kind::FiniteOnly | Kind::NanOnly => None,
        Kind::Ieee | Kind::X87 => Some(edges[7]),
      },
    }
  }

  fn search_candidates<F: Spec>(bits: u128) -> Vec<u128> {
    let mut s = Search::new(bits);
    let mut out = Vec::new();
    while s.passed::<F>() {
      out.push(s.current);
    }
    out
  }

  /// Oracle candidates built directly from `decode`, `finite`, `encode` and literal special words.
  fn candidates(model: Model, specials: Specials, bits: u128) -> Vec<u128> {
    if bits == 0 {
      return Vec::new();
    }
    let mut out = vec![0u128];
    let (class, neg) = model.decode(bits);
    let sign_bit = if neg { 1u128 << (model.bits() - 1) } else { 0 };
    match class {
      Class::Zero => {}
      Class::QuietNan | Class::SignalingNan | Class::Unsupported => {
        let nan = specials.nan.expect("format has NaN");
        if nan != bits {
          out.push(nan);
        }
      }
      Class::Infinity => {
        let inf = specials.inf.expect("format has infinity");
        if inf != bits {
          out.push(inf);
        }
        out.push(sign_bit | specials.max);
      }
      Class::Subnormal | Class::Normal | Class::PseudoDenormal => {
        let (sig, exp) = model.finite(bits);
        if class.is_pseudo_denormal() {
          let canonical = encode(model, neg, &BigInt::from(sig), exp);
          if canonical != bits {
            out.push(canonical);
          }
        }
        let ones = sig.count_ones();
        if ones > 1 {
          let mut acc = 0u128;
          let mut added = 0u32;
          for pos in (0..=sig.ilog2()).rev() {
            if (sig >> pos) & 1 != 0 {
              acc += 1u128 << pos;
              added += 1;
              if added < ones {
                out.push(encode(model, neg, &BigInt::from(acc), exp));
              }
            }
          }
        }
        if neg {
          out.push(encode(model, false, &BigInt::from(sig), exp));
        }
        let own = exp + sig.ilog2() as i32;
        if own != 0 {
          let mut last = 0i32;
          out.push(encode(model, neg, &BigInt::from(sig), exp + last - own));
          while (own - last).abs() > 1 {
            last += (own - last) / 2;
            out.push(encode(model, neg, &BigInt::from(sig), exp + last - own));
          }
        }
      }
    }
    out
  }

  /// Ordering key `(kind, sign_or_default, set_bits, abs_exponent)` that strictly decreases for
  /// every shrinking candidate.
  fn simplicity(model: Model, specials: Specials, bits: u128) -> (u8, u8, u32, u32) {
    let (class, neg) = model.decode(bits);
    match class {
      Class::Zero if !neg => (0, 0, 0, 0),
      Class::Zero => (1, 1, 0, 0),
      Class::Subnormal | Class::Normal => {
        let (sig, exp) = model.finite(bits);
        let e = exp + sig.ilog2() as i32;
        (1, u8::from(neg), sig.count_ones(), e.unsigned_abs())
      }
      Class::PseudoDenormal => {
        let (sig, exp) = model.finite(bits);
        let e = exp + sig.ilog2() as i32;
        (2, u8::from(neg), sig.count_ones(), e.unsigned_abs())
      }
      Class::Infinity | Class::QuietNan | Class::SignalingNan | Class::Unsupported => {
        let is_default = specials.nan == Some(bits) || specials.inf == Some(bits);
        (3, u8::from(!is_default), 0, 0)
      }
    }
  }

  #[inline(never)]
  fn check_golden<F: Spec>(name: &str, rows: &[(u128, &[u128])]) {
    for &(value, expected) in rows {
      assert_eq!(
        search_candidates::<F>(value),
        expected,
        "{name}: {value:#x}"
      );
    }
  }

  #[test]
  fn golden_candidate_lists() {
    check_golden::<(U5, U10, Ieee)>("f16", F16_CANDIDATES);
    check_golden::<(U8, U7, Ieee)>("bf16", BF16_CANDIDATES);
    check_golden::<(U4, U3, NanOnly)>("f8e4m3", F8E4M3_CANDIDATES);
    check_golden::<(U2, U1, FiniteOnly)>("f4e2m1", F4E2M1_CANDIDATES);
    check_golden::<(U2, U3, FiniteOnly)>("f6e2m3", F6E2M3_CANDIDATES);
    check_golden::<(U15, U64, X87)>("f80", F80_CANDIDATES);
    check_golden::<(U15, U112, Ieee)>("f128", F128_CANDIDATES);
  }

  #[inline(never)]
  fn check_candidates_for<F: Spec>(name: &str, model: Model, edges: &[u128], inputs: &[u128]) {
    let specials = specials_from_edges(model, edges);
    let mask = u128::MAX >> (128 - model.bits());
    for &value in inputs {
      let got = search_candidates::<F>(value);
      let expected = candidates(model, specials, value);
      assert_eq!(got, expected, "{name}: {value:#x}");
      let unique: BTreeSet<u128> = got.iter().copied().collect();
      assert_eq!(unique.len(), got.len(), "{name}: duplicate for {value:#x}");
      assert!(!unique.contains(&value), "{name}: self in list {value:#x}");
      let key = simplicity(model, specials, value);
      for &cand in &got {
        assert_eq!(cand & !mask, 0, "{name}: high bits in {cand:#x}");
        let (class, _) = model.decode(cand);
        assert!(
          !class.is_pseudo_denormal() && !class.is_unsupported(),
          "{name}: non-canonical candidate {cand:#x} for {value:#x}"
        );
        assert!(
          simplicity(model, specials, cand) < key,
          "{name}: {cand:#x} not simpler than {value:#x}"
        );
      }
    }
  }

  #[test]
  fn candidates_match_oracle_and_are_simpler() {
    let all = |bits: u32| -> Vec<u128> { (0u128..(1u128 << bits)).collect() };
    check_candidates_for::<(U2, U1, FiniteOnly)>("f4e2m1", F4E2M1, F4E2M1_EDGES, &all(4));
    check_candidates_for::<(U2, U3, FiniteOnly)>("f6e2m3", F6E2M3, F6E2M3_EDGES, &all(6));
    check_candidates_for::<(U3, U2, FiniteOnly)>("f6e3m2", F6E3M2, F6E3M2_EDGES, &all(6));
    check_candidates_for::<(U4, U3, NanOnly)>("f8e4m3", F8E4M3, F8E4M3_EDGES, &all(8));
    check_candidates_for::<(U5, U2, Ieee)>("f8e5m2", F8E5M2, F8E5M2_EDGES, &all(8));
    check_candidates_for::<Mini>("Mini", MINI, MINI_EDGES, &all(8));

    let stepped: Vec<u128> = (0u128..65536).step_by(97).collect();
    check_candidates_for::<(U5, U10, Ieee)>("f16", F16, F16_EDGES, &stepped);
    check_candidates_for::<(U8, U7, Ieee)>("bf16", BF16, BF16_EDGES, &stepped);

    let mut rng80 = SplitMix(0xcaad_0080);
    let draws80: Vec<u128> = (0..512)
      .map(|_| bits::<(U15, U64, X87)>(&mut rng80))
      .collect();
    check_candidates_for::<(U15, U64, X87)>("f80", F80, F80_EDGES, &draws80);

    let mut rng128 = SplitMix(0xcaad_0128);
    let draws128: Vec<u128> = (0..512)
      .map(|_| bits::<(U15, U112, Ieee)>(&mut rng128))
      .collect();
    check_candidates_for::<(U15, U112, Ieee)>("f128", F128, F128_EDGES, &draws128);
  }

  #[test]
  fn min_candidate_counts() {
    assert_eq!(search_candidates::<(U5, U10, Ieee)>(0xfbff).len(), 17);
    assert_eq!(search_candidates::<(U8, U7, Ieee)>(0xff7f).len(), 17);
    assert_eq!(
      search_candidates::<(U15, U64, X87)>(0xfffe_ffff_ffff_ffff_ffff).len(),
      80
    );
    assert_eq!(
      search_candidates::<(U15, U112, Ieee)>(0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff).len(),
      129
    );
  }
}

#[cfg(feature = "proptest")]
mod proptest_tests {
  use std::{collections::BTreeSet, vec, vec::Vec};

  use ::proptest::{
    arbitrary::any,
    prop_assert,
    strategy::{Strategy, ValueTree},
    test_runner::{Config, RngAlgorithm, TestError, TestRng, TestRunner},
  };
  use num_bigint::BigInt;
  use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

  use super::{
    BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F80, F128, MINI, Mini, Model,
    SAMPLES, SplitMix, bits,
    candidates_tests::{prop_at_least_1024, prop_f128_large_or_inf},
    check_draws,
  };
  use crate::{
    FiniteOnly, Ieee, NanOnly, X87,
    aliases::{self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80},
    float::{format::Spec, sample::Search, tests::exact::encode},
    proptest::FloatValueTree,
  };

  /// Drives `Search` as the `proptest` runner drives a value tree, returning the final failing
  /// value and every value tested after the start (the step-back test at the end included).
  fn search<F: Spec>(start: u128, mut fails: impl FnMut(u128) -> bool) -> (u128, Vec<u128>) {
    let mut s = Search::new(start);
    let mut tested = Vec::new();
    if !s.failed::<F>() {
      return (s.current, tested);
    }
    loop {
      assert!(
        tested.len() < 500,
        "search exceeded 500 tests from {start:#x}"
      );
      let current = s.current;
      tested.push(current);
      if fails(current) {
        if !s.failed::<F>() {
          return (s.current, tested);
        }
      } else {
        // Also continue when `passed` returns `false`, because `current` is then the failing
        // value, which the runner tests once more.
        s.passed::<F>();
      }
    }
  }

  fn prop_at_least(model: Model, k: i32, bits: u128) -> bool {
    let (class, _) = model.decode(bits);
    match class {
      Class::Infinity => true,
      Class::Subnormal | Class::Normal | Class::PseudoDenormal => {
        let (sig, exp) = model.finite(bits);
        exp + sig.ilog2() as i32 >= k
      }
      _ => false,
    }
  }

  fn prop_below(model: Model, k: i32, bits: u128) -> bool {
    let (class, _) = model.decode(bits);
    if !matches!(
      class,
      Class::Subnormal | Class::Normal | Class::PseudoDenormal
    ) {
      return false;
    }
    let (sig, exp) = model.finite(bits);
    (exp + sig.ilog2() as i32) < k
  }

  fn prop_fraction(model: Model, bits: u128) -> bool {
    let (class, _) = model.decode(bits);
    if !matches!(
      class,
      Class::Subnormal | Class::Normal | Class::PseudoDenormal
    ) {
      return false;
    }
    let (sig, exp) = model.finite(bits);
    (exp + sig.trailing_zeros() as i32) < 0
  }

  fn prop_negative(model: Model, bits: u128) -> bool {
    model.decode(bits).1
  }

  fn prop_nan(model: Model, bits: u128) -> bool {
    matches!(
      model.decode(bits).0,
      Class::QuietNan | Class::SignalingNan | Class::Unsupported
    )
  }

  fn prop_infinite(model: Model, bits: u128) -> bool {
    matches!(model.decode(bits).0, Class::Infinity)
  }

  fn prop_three_bits(model: Model, bits: u128) -> bool {
    let (class, _) = model.decode(bits);
    if !matches!(
      class,
      Class::Subnormal | Class::Normal | Class::PseudoDenormal
    ) {
      return false;
    }
    model.finite(bits).0.count_ones() >= 3
  }

  fn prop_salt(salt: u64, bits: u128) -> bool {
    SplitMix((bits as u64) ^ (salt << 32))
      .next_u64()
      .is_multiple_of(3)
  }

  #[test]
  fn golden_searches() {
    type F16Spec = (U5, U10, Ieee);
    type Bf16Spec = (U8, U7, Ieee);
    type F8E4M3Spec = (U4, U3, NanOnly);
    type F6E2M3Spec = (U2, U3, FiniteOnly);
    type F80Spec = (U15, U64, X87);
    type F128Spec = (U15, U112, Ieee);

    assert_eq!(
      search::<F16Spec>(0xf0e2, |b| prop_at_least(F16, 7, b)),
      (
        0x5800,
        vec![0x0000, 0xf000, 0x7000, 0x3c00, 0x5400, 0x6000, 0x5800]
      )
    );
    assert_eq!(
      search::<F16Spec>(0x4a53, |b| prop_fraction(F16, b)),
      (
        0x3e00,
        vec![0x0000, 0x4800, 0x4a00, 0x4a40, 0x3e40, 0x3c00, 0x3e00]
      )
    );
    assert_eq!(
      search::<F16Spec>(0xc640, |b| prop_negative(F16, b)),
      (0xbc00, vec![0x0000, 0xc400, 0x4400, 0xbc00, 0x3c00, 0xbc00])
    );
    assert_eq!(
      search::<F16Spec>(0x83ff, |b| prop_three_bits(F16, b)),
      (
        0x3f00,
        vec![
          0x0000, 0x8200, 0x8300, 0x8380, 0x0380, 0x0200, 0x0300, 0x3f00, 0x3c00, 0x3e00, 0x3f00,
        ]
      )
    );
    assert_eq!(
      search::<F16Spec>(0xfc00, |b| prop_at_least(F16, 7, b)),
      (
        0x5800,
        vec![
          0x0000, 0x7c00, 0x7bff, 0x7800, 0x3c00, 0x5800, 0x4800, 0x5000, 0x5400, 0x5800,
        ]
      )
    );
    assert_eq!(
      search::<F16Spec>(0xfc00, |b| prop_infinite(F16, b)),
      (0x7c00, vec![0x0000, 0x7c00, 0x7bff, 0x7c00])
    );
    assert_eq!(
      search::<F16Spec>(0xfd01, |b| prop_nan(F16, b)),
      (0x7e00, vec![0x0000, 0x7e00])
    );
    assert_eq!(
      search::<F16Spec>(0x8000, |b| prop_negative(F16, b)),
      (0x8000, vec![0x0000, 0x8000])
    );
    assert_eq!(
      search::<Bf16Spec>(0x0123, |b| prop_below(BF16, -3, b)),
      (
        0x3d80,
        vec![
          0x0000, 0x0100, 0x3f80, 0x2080, 0x3000, 0x3800, 0x3c00, 0x3e00, 0x3d00, 0x3d80,
        ]
      )
    );
    assert_eq!(
      search::<F8E4M3Spec>(0xff, |b| prop_nan(F8E4M3, b)),
      (0x7f, vec![0x00, 0x7f])
    );
    assert_eq!(
      search::<F8E4M3Spec>(0xee, |b| prop_three_bits(F8E4M3, b)),
      (
        0x3e,
        vec![0x00, 0xe8, 0xec, 0x6e, 0x68, 0x6c, 0x3e, 0x38, 0x3c, 0x3e]
      )
    );
    assert_eq!(
      search::<F6E2M3Spec>(0x3f, |b| prop_fraction(F6E2M3, b)),
      (
        0x0c,
        vec![
          0x00, 0x38, 0x3c, 0x3e, 0x1f, 0x18, 0x1c, 0x1e, 0x0f, 0x08, 0x0c,
        ]
      )
    );
    assert_eq!(
      search::<F80Spec>(0x8000_c000_0000_0000_0000, |b| prop_negative(F80, b)),
      (
        0xbfff_8000_0000_0000_0000,
        vec![
          0x0000_0000_0000_0000_0000,
          0x8001_c000_0000_0000_0000,
          0x8001_8000_0000_0000_0000,
          0x0001_8000_0000_0000_0000,
          0xbfff_8000_0000_0000_0000,
          0x3fff_8000_0000_0000_0000,
          0xbfff_8000_0000_0000_0000,
        ]
      )
    );
    assert_eq!(
      search::<F80Spec>(0xbfff_0000_0000_0000_0000, |b| prop_nan(F80, b)),
      (
        0x7fff_c000_0000_0000_0000,
        vec![0x0000_0000_0000_0000_0000, 0x7fff_c000_0000_0000_0000]
      )
    );
    assert_eq!(
      search::<F128Spec>(0xc0c5_5000_0000_0000_0000_0000_0000_0000, |b| {
        prop_at_least(F128, 7, b)
      }),
      (
        0x4006_0000_0000_0000_0000_0000_0000_0000,
        vec![
          0x0000_0000_0000_0000_0000_0000_0000_0000,
          0xc0c5_0000_0000_0000_0000_0000_0000_0000,
          0x40c5_0000_0000_0000_0000_0000_0000_0000,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x4062_0000_0000_0000_0000_0000_0000_0000,
          0x4030_0000_0000_0000_0000_0000_0000_0000,
          0x4017_0000_0000_0000_0000_0000_0000_0000,
          0x400b_0000_0000_0000_0000_0000_0000_0000,
          0x4005_0000_0000_0000_0000_0000_0000_0000,
          0x4008_0000_0000_0000_0000_0000_0000_0000,
          0x4006_0000_0000_0000_0000_0000_0000_0000,
        ]
      )
    );
    assert_eq!(
      search::<F128Spec>(0x0000_0000_0000_0000_0000_0000_0000_0001, |b| {
        prop_below(F128, -3, b)
      }),
      (
        0x3ffb_0000_0000_0000_0000_0000_0000_0000,
        vec![
          0x0000_0000_0000_0000_0000_0000_0000_0000,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x1fc8_0000_0000_0000_0000_0000_0000_0000,
          0x2fe4_0000_0000_0000_0000_0000_0000_0000,
          0x37f2_0000_0000_0000_0000_0000_0000_0000,
          0x3bf9_0000_0000_0000_0000_0000_0000_0000,
          0x3dfc_0000_0000_0000_0000_0000_0000_0000,
          0x3efe_0000_0000_0000_0000_0000_0000_0000,
          0x3f7f_0000_0000_0000_0000_0000_0000_0000,
          0x3fbf_0000_0000_0000_0000_0000_0000_0000,
          0x3fdf_0000_0000_0000_0000_0000_0000_0000,
          0x3fef_0000_0000_0000_0000_0000_0000_0000,
          0x3ff7_0000_0000_0000_0000_0000_0000_0000,
          0x3ffb_0000_0000_0000_0000_0000_0000_0000,
          0x3ffd_0000_0000_0000_0000_0000_0000_0000,
          0x3ffc_0000_0000_0000_0000_0000_0000_0000,
          0x3ffb_0000_0000_0000_0000_0000_0000_0000,
        ]
      )
    );
  }

  #[inline(never)]
  fn check_totals<F: Spec>(
    name: &str,
    width: u32,
    step: usize,
    expected: [(usize, usize, u128); 3],
  ) {
    let limit = 1usize << width;
    for (index, &want) in expected.iter().enumerate() {
      let salt = (index + 1) as u64;
      let mut starts = 0usize;
      let mut tests = 0usize;
      let mut end_sum = 0u128;
      for raw in (0..limit).step_by(step) {
        let start = raw as u128;
        if prop_salt(salt, start) {
          starts += 1;
          let (end, tested) = search::<F>(start, |b| prop_salt(salt, b));
          tests += tested.len();
          end_sum += end;
        }
      }
      assert_eq!((starts, tests, end_sum), want, "{name}: salt {salt}");
    }
  }

  #[test]
  fn search_totals_match_golden() {
    assert_eq!(SplitMix(0).next_u64(), 0xe220_a839_7b1d_cdaf);
    check_totals::<(U2, U1, FiniteOnly)>("f4e2m1", 4, 1, [(6, 18, 41), (5, 17, 26), (5, 20, 31)]);
    check_totals::<(U2, U3, FiniteOnly)>(
      "f6e2m3",
      6,
      1,
      [(23, 87, 352), (21, 103, 538), (21, 75, 246)],
    );
    check_totals::<(U3, U2, FiniteOnly)>(
      "f6e3m2",
      6,
      1,
      [(23, 87, 422), (21, 113, 591), (21, 100, 417)],
    );
    check_totals::<(U4, U3, NanOnly)>(
      "f8e4m3",
      8,
      1,
      [(91, 502, 6_637), (81, 553, 7_039), (88, 555, 8_413)],
    );
    check_totals::<(U5, U2, Ieee)>(
      "f8e5m2",
      8,
      1,
      [(91, 646, 8_435), (81, 498, 7_494), (88, 617, 6_706)],
    );
    check_totals::<Mini>(
      "Mini",
      8,
      1,
      [(91, 412, 9_651), (81, 361, 8_703), (88, 388, 10_128)],
    );
    check_totals::<(U5, U10, Ieee)>(
      "f16",
      16,
      61,
      [
        (374, 3_890, 10_434_740),
        (372, 3_440, 8_251_334),
        (380, 3_827, 10_566_065),
      ],
    );
    check_totals::<(U8, U7, Ieee)>(
      "bf16",
      16,
      61,
      [
        (374, 4_982, 9_544_098),
        (372, 3_815, 9_623_946),
        (380, 3_829, 9_362_735),
      ],
    );
  }

  #[derive(Clone, Copy)]
  enum Prop {
    AtLeast(i32),
    Below(i32),
    Fraction,
    Negative,
    Nan,
    Infinite,
    ThreeBits,
    Salt(u64),
  }

  impl Prop {
    fn eval(self, model: Model, bits: u128) -> bool {
      match self {
        Self::AtLeast(k) => prop_at_least(model, k, bits),
        Self::Below(k) => prop_below(model, k, bits),
        Self::Fraction => prop_fraction(model, bits),
        Self::Negative => prop_negative(model, bits),
        Self::Nan => prop_nan(model, bits),
        Self::Infinite => prop_infinite(model, bits),
        Self::ThreeBits => prop_three_bits(model, bits),
        Self::Salt(salt) => prop_salt(salt, bits),
      }
    }
  }

  #[inline(never)]
  fn check_search_invariants<F: Spec>(name: &str, model: Model, starts: &[u128]) {
    let properties = [
      Prop::AtLeast(7),
      Prop::Below(-3),
      Prop::Fraction,
      Prop::Negative,
      Prop::Nan,
      Prop::Infinite,
      Prop::ThreeBits,
      Prop::Salt(1),
      Prop::Salt(2),
      Prop::Salt(3),
    ];

    for (prop_index, prop) in properties.into_iter().enumerate() {
      let fails = |b: u128| prop.eval(model, b);
      for &start in starts {
        if !fails(start) {
          continue;
        }
        let (end, tested) = search::<F>(start, fails);
        assert!(fails(end), "{name} prop {prop_index}: end {end:#x} passes");

        // No value is tested twice except the failing value stepped back to as the last test.
        if let Some((&last, body)) = tested.split_last() {
          let mut seen = BTreeSet::new();
          seen.insert(start);
          for &value in body {
            assert!(
              seen.insert(value),
              "{name} prop {prop_index}: {value:#x} tested twice from {start:#x}"
            );
          }
          if seen.contains(&last) {
            assert_eq!(
              last, end,
              "{name} prop {prop_index}: non-end repeat {last:#x} from {start:#x}"
            );
          }
        }

        if end != 0 {
          assert!(!fails(0), "{name} prop {prop_index}: +0 fails for {end:#x}");
        }
        let (class, neg) = model.decode(end);
        if matches!(
          class,
          Class::Subnormal | Class::Normal | Class::PseudoDenormal
        ) {
          let (sig, exp) = model.finite(end);
          let ones = sig.count_ones();
          if ones > 1 {
            let mut acc = 0u128;
            let mut added = 0u32;
            for pos in (0..=sig.ilog2()).rev() {
              if (sig >> pos) & 1 != 0 {
                acc += 1u128 << pos;
                added += 1;
                if added < ones {
                  let pref = encode(model, neg, &BigInt::from(acc), exp);
                  assert!(
                    !fails(pref),
                    "{name} prop {prop_index}: prefix {pref:#x} fails for {end:#x}"
                  );
                }
              }
            }
          }
          if neg {
            let pos = encode(model, false, &BigInt::from(sig), exp);
            assert!(
              !fails(pos),
              "{name} prop {prop_index}: magnitude {pos:#x} fails for {end:#x}"
            );
          }
          let own = exp + sig.ilog2() as i32;
          if own != 0 {
            let at_zero = encode(model, neg, &BigInt::from(sig), exp - own);
            assert!(
              !fails(at_zero),
              "{name} prop {prop_index}: exp 0 ({at_zero:#x}) fails for {end:#x}"
            );
            let nearer = if own > 0 { own - 1 } else { own + 1 };
            let at_nearer = encode(model, neg, &BigInt::from(sig), exp + nearer - own);
            assert!(
              !fails(at_nearer),
              "{name} prop {prop_index}: exp {nearer} ({at_nearer:#x}) fails for {end:#x}"
            );
          }
        }
      }
    }
  }

  #[test]
  fn search_invariants_across_formats() {
    let all = |width: u32| -> Vec<u128> { (0u128..(1u128 << width)).collect() };
    check_search_invariants::<(U2, U1, FiniteOnly)>("f4e2m1", F4E2M1, &all(4));
    check_search_invariants::<(U2, U3, FiniteOnly)>("f6e2m3", F6E2M3, &all(6));
    check_search_invariants::<(U3, U2, FiniteOnly)>("f6e3m2", F6E3M2, &all(6));
    check_search_invariants::<(U4, U3, NanOnly)>("f8e4m3", F8E4M3, &all(8));
    check_search_invariants::<(U5, U2, Ieee)>("f8e5m2", F8E5M2, &all(8));
    check_search_invariants::<Mini>("Mini", MINI, &all(8));

    let stepped: Vec<u128> = (0u128..65536).step_by(331).collect();
    check_search_invariants::<(U5, U10, Ieee)>("f16", F16, &stepped);
    check_search_invariants::<(U8, U7, Ieee)>("bf16", BF16, &stepped);

    let mut rng80 = SplitMix(0x5ea2_0080);
    let draws80: Vec<u128> = (0..512)
      .map(|_| bits::<(U15, U64, X87)>(&mut rng80))
      .collect();
    check_search_invariants::<(U15, U64, X87)>("f80", F80, &draws80);

    let mut rng128 = SplitMix(0x5ea2_0128);
    let draws128: Vec<u128> = (0..512)
      .map(|_| bits::<(U15, U112, Ieee)>(&mut rng128))
      .collect();
    check_search_invariants::<(U15, U112, Ieee)>("f128", F128, &draws128);
  }

  #[test]
  fn passed_to_end_always_returns_to_last_failing() {
    type F16Spec = (U5, U10, Ieee);
    let fails = |b: u128| prop_at_least(F16, 7, b);

    // Directly from the start before any `failed()` call.
    let mut from_start = Search::new(0xf0e2);
    let mut guard = 0usize;
    while from_start.passed::<F16Spec>() {
      guard += 1;
      assert!(guard < 500, "passed did not end from start");
    }
    assert_eq!(from_start.current, 0xf0e2);

    // After each number of tests `0..=7` along the search from `0xf0e2`.
    for tests in 0..=7usize {
      let mut s = Search::new(0xf0e2);
      let mut last_failing = 0xf0e2u128;
      assert!(s.failed::<F16Spec>());
      for _ in 0..tests {
        let cur = s.current;
        if fails(cur) {
          last_failing = cur;
          if !s.failed::<F16Spec>() {
            break;
          }
        } else {
          s.passed::<F16Spec>();
        }
      }
      let mut guard = 0usize;
      while s.passed::<F16Spec>() {
        guard += 1;
        assert!(guard < 500, "passed did not end after {tests} tests");
      }
      assert_eq!(s.current, last_failing, "after {tests} tests");
    }
  }

  fn runner(config: Config) -> TestRunner {
    TestRunner::new_with_rng(config, TestRng::deterministic_rng(RngAlgorithm::ChaCha))
  }

  fn default_config() -> Config {
    Config {
      failure_persistence: None,
      ..Config::default()
    }
  }

  #[inline(never)]
  fn check_proptest_draws<T>(name: &str, model: Model, to_u128: fn(&T) -> u128)
  where
    T: ::proptest::arbitrary::Arbitrary,
  {
    let mut r = runner(default_config());
    let strategy = any::<T>();
    let values: Vec<u128> = (0..SAMPLES)
      .map(|_| to_u128(&strategy.new_tree(&mut r).expect("a tree").current()))
      .collect();
    check_draws(name, model, &values);
  }

  #[test]
  fn proptest_drawn_values_all_formats() {
    check_proptest_draws::<aliases::f16>("f16", F16, |x| u128::from(x.to_bits()));
    check_proptest_draws::<bf16>("bf16", BF16, |x| u128::from(x.to_bits()));
    check_proptest_draws::<aliases::f128>("f128", F128, |x| x.to_bits());
    check_proptest_draws::<f80>("f80", F80, |x| x.to_bits());
    check_proptest_draws::<f8e4m3>("f8e4m3", F8E4M3, |x| u128::from(x.to_bits()));
    check_proptest_draws::<f8e5m2>("f8e5m2", F8E5M2, |x| u128::from(x.to_bits()));
    check_proptest_draws::<f6e2m3>("f6e2m3", F6E2M3, |x| u128::from(x.to_bits()));
    check_proptest_draws::<f6e3m2>("f6e3m2", F6E3M2, |x| u128::from(x.to_bits()));
    check_proptest_draws::<f4e2m1>("f4e2m1", F4E2M1, |x| u128::from(x.to_bits()));
  }

  #[test]
  fn proptest_failing_runs_end_at_expected_values() {
    match runner(default_config()).run(&any::<aliases::f16>(), |x| {
      prop_assert!(!prop_at_least_1024(F16, u128::from(x.to_bits())));
      Ok(())
    }) {
      Err(TestError::Fail(_, value)) => assert_eq!(value.to_bits(), 0x6400),
      other => panic!("expected f16 failure, got {other:?}"),
    }

    match runner(default_config()).run(&any::<bf16>(), |x| {
      prop_assert!(!prop_at_least_1024(BF16, u128::from(x.to_bits())));
      Ok(())
    }) {
      Err(TestError::Fail(_, value)) => assert_eq!(value.to_bits(), 0x4480),
      other => panic!("expected bf16 failure, got {other:?}"),
    }

    match runner(default_config()).run(&any::<f8e5m2>(), |x| {
      prop_assert!(!prop_at_least_1024(F8E5M2, u128::from(x.to_bits())));
      Ok(())
    }) {
      Err(TestError::Fail(_, value)) => assert_eq!(value.to_bits(), 0x64),
      other => panic!("expected f8e5m2 failure, got {other:?}"),
    }

    match runner(default_config()).run(&any::<aliases::f128>(), |x| {
      prop_assert!(!prop_f128_large_or_inf(x.to_bits()));
      Ok(())
    }) {
      Err(TestError::Fail(_, value)) => assert_eq!(value.to_bits(), 0x43e7u128 << 112),
      other => panic!("expected f128 failure, got {other:?}"),
    }
  }

  #[test]
  fn proptest_two_arguments_shrink_both() {
    let config = Config {
      cases: 4096,
      failure_persistence: None,
      ..Config::default()
    };
    let strategy = (any::<aliases::f16>(), any::<aliases::f16>());
    match runner(config).run(&strategy, |(a, b)| {
      prop_assert!(
        !(prop_at_least_1024(F16, u128::from(a.to_bits()))
          && prop_at_least_1024(F16, u128::from(b.to_bits())))
      );
      Ok(())
    }) {
      Err(TestError::Fail(_, (a, b))) => assert_eq!((a.to_bits(), b.to_bits()), (0x6400, 0x6400)),
      other => panic!("expected tuple failure, got {other:?}"),
    }
  }

  #[test]
  fn proptest_giving_up_reports_failing_value() {
    for max_shrink_iters in 1..=12 {
      let config = Config {
        failure_persistence: None,
        max_shrink_iters,
        ..Config::default()
      };
      match runner(config).run(&any::<aliases::f16>(), |x| {
        prop_assert!(!prop_at_least_1024(F16, u128::from(x.to_bits())));
        Ok(())
      }) {
        Err(TestError::Fail(_, value)) => {
          assert!(
            prop_at_least_1024(F16, u128::from(value.to_bits())),
            "max_shrink_iters {max_shrink_iters}: reported passing value {:#06x}",
            value.to_bits()
          );
        }
        other => panic!("max_shrink_iters {max_shrink_iters}: got {other:?}"),
      }
    }
  }

  #[test]
  fn proptest_exhausted_tree_stays_put() {
    let mut zero = FloatValueTree::<U5, U10, Ieee, u16>::new(0);
    for _ in 0..3 {
      assert!(!zero.simplify());
      assert!(!zero.complicate());
      assert_eq!(zero.current().to_bits(), 0);
    }

    // `f16::ONE` (`0x3c00`) when `+0` passes: `complicate` steps back to `0x3c00` and ends.
    let mut one = FloatValueTree::<U5, U10, Ieee, u16>::new(0x3c00);
    assert!(one.simplify());
    assert_eq!(one.current().to_bits(), 0);
    assert!(one.complicate());
    assert_eq!(one.current().to_bits(), 0x3c00);
    for _ in 0..3 {
      assert!(!one.simplify());
      assert!(!one.complicate());
      assert_eq!(one.current().to_bits(), 0x3c00);
    }

    // `f16::ONE` when `+0` fails: `simplify` ends at `+0`.
    let mut one_to_zero = FloatValueTree::<U5, U10, Ieee, u16>::new(0x3c00);
    assert!(one_to_zero.simplify());
    assert_eq!(one_to_zero.current().to_bits(), 0);
    assert!(!one_to_zero.simplify());
    for _ in 0..3 {
      assert!(!one_to_zero.simplify());
      assert!(!one_to_zero.complicate());
      assert_eq!(one_to_zero.current().to_bits(), 0);
    }
  }
}

#[cfg(feature = "quickcheck")]
mod quickcheck_tests {
  use std::vec::Vec;

  use ::quickcheck::{Arbitrary, Gen};
  use typenum::{U15, U64};

  use super::{
    BF16, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F80, F128, Model, SAMPLES, StoragePattern,
    candidates_tests::{
      BF16_CANDIDATES, F4E2M1_CANDIDATES, F6E2M3_CANDIDATES, F8E4M3_CANDIDATES, F16_CANDIDATES,
      F80_CANDIDATES, F128_CANDIDATES, prop_at_least_1024, prop_f128_large_or_inf,
    },
    check_draws,
  };
  use crate::{
    Float, X87,
    aliases::{self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80},
  };

  #[inline(never)]
  fn check_qc_draws<T: Arbitrary>(name: &str, model: Model, to_u128: fn(&T) -> u128) {
    let mut g = Gen::from_size_and_seed(100, 0x9c4e_0002);
    let values: Vec<u128> = (0..SAMPLES)
      .map(|_| to_u128(&T::arbitrary(&mut g)))
      .collect();
    check_draws(name, model, &values);
  }

  #[test]
  fn quickcheck_drawn_values_all_formats() {
    check_qc_draws::<aliases::f16>("f16", F16, |x| u128::from(x.to_bits()));
    check_qc_draws::<bf16>("bf16", BF16, |x| u128::from(x.to_bits()));
    check_qc_draws::<aliases::f128>("f128", F128, |x| x.to_bits());
    check_qc_draws::<f80>("f80", F80, |x| x.to_bits());
    check_qc_draws::<f8e4m3>("f8e4m3", F8E4M3, |x| u128::from(x.to_bits()));
    check_qc_draws::<f8e5m2>("f8e5m2", F8E5M2, |x| u128::from(x.to_bits()));
    check_qc_draws::<f6e2m3>("f6e2m3", F6E2M3, |x| u128::from(x.to_bits()));
    check_qc_draws::<f6e3m2>("f6e3m2", F6E3M2, |x| u128::from(x.to_bits()));
    check_qc_draws::<f4e2m1>("f4e2m1", F4E2M1, |x| u128::from(x.to_bits()));
  }

  #[inline(never)]
  fn check_qc_shrink<T: Arbitrary>(
    name: &str,
    rows: &[(u128, &[u128])],
    from_u128: fn(u128) -> T,
    to_u128: fn(&T) -> u128,
  ) {
    for &(value, expected) in rows {
      let shrunk: Vec<u128> = from_u128(value)
        .shrink()
        .map(|candidate| to_u128(&candidate))
        .collect();
      assert_eq!(shrunk, expected, "{name}: {value:#x}");
    }
  }

  #[test]
  fn quickcheck_shrink_matches_golden_lists() {
    check_qc_shrink(
      "f16",
      F16_CANDIDATES,
      |b| aliases::f16::from_bits(b as u16),
      |x| u128::from(x.to_bits()),
    );
    check_qc_shrink(
      "bf16",
      BF16_CANDIDATES,
      |b| bf16::from_bits(b as u16),
      |x| u128::from(x.to_bits()),
    );
    check_qc_shrink(
      "f8e4m3",
      F8E4M3_CANDIDATES,
      |b| f8e4m3::from_bits(b as u8),
      |x| u128::from(x.to_bits()),
    );
    check_qc_shrink(
      "f4e2m1",
      F4E2M1_CANDIDATES,
      |b| f4e2m1::from_bits(b as u8),
      |x| u128::from(x.to_bits()),
    );
    check_qc_shrink(
      "f6e2m3",
      F6E2M3_CANDIDATES,
      |b| f6e2m3::from_bits(b as u8),
      |x| u128::from(x.to_bits()),
    );
    check_qc_shrink("f80", F80_CANDIDATES, f80::from_bits, |x| x.to_bits());
    check_qc_shrink(
      "f80[u8;10]",
      F80_CANDIDATES,
      |b| Float::<U15, U64, X87, [u8; 10]>::from_bits(<[u8; 10] as StoragePattern>::from_u128(b)),
      |x| x.to_bits().to_u128(),
    );
    check_qc_shrink("f128", F128_CANDIDATES, aliases::f128::from_bits, |x| {
      x.to_bits()
    });
  }

  fn shrink_greedy<T: Arbitrary>(start: T, fails: fn(&T) -> bool) -> T {
    let mut value = start;
    let mut candidates = value.shrink();
    let mut steps = 0usize;
    while let Some(candidate) = candidates.next() {
      steps += 1;
      assert!(steps < 5000, "greedy shrinking exceeded 5000 steps");
      if fails(&candidate) {
        value = candidate;
        candidates = value.shrink();
      }
    }
    value
  }

  #[test]
  fn quickcheck_greedy_shrinking() {
    let mut g = Gen::from_size_and_seed(100, 0x9c4e_0003);
    let mut tested_f16 = 0usize;
    while tested_f16 < 512 {
      let value = aliases::f16::arbitrary(&mut g);
      if prop_at_least_1024(F16, u128::from(value.to_bits())) {
        let end = shrink_greedy(value, |x| prop_at_least_1024(F16, u128::from(x.to_bits())));
        assert_eq!(end.to_bits(), 0x6400);
        tested_f16 += 1;
      }
    }

    let mut tested_f128 = 0usize;
    while tested_f128 < 512 {
      let value = aliases::f128::arbitrary(&mut g);
      if prop_f128_large_or_inf(value.to_bits()) {
        let end = shrink_greedy(value, |x| prop_f128_large_or_inf(x.to_bits()));
        assert_eq!(end.to_bits(), 0x43e7u128 << 112);
        tested_f128 += 1;
      }
    }
  }
}
