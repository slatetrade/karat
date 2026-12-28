//! Tests for the inverse circular functions and the angle of a point: the expected results, each
//! evaluation by itself, points on the axes, on the diagonals and at infinity, the tables, the
//! first evaluations next to each of their steps, and the angles of 16-bit numbers against those of
//! `f64`.

use core::f64::consts::FRAC_PI_4;

use num_bigint::BigInt;
use typenum::{U2, U3, U4, U5, U7, U8, U10, U15, U64};

use super::{
  super::{
    BF16, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Model,
    arithmetic::Line,
    division::prev_canonical,
    exact::{self, Exact},
  },
  Evaluated, Second, calls, check_encodings, check_nan_pairs, check_nans, check_pairs, check_rows,
  check_steps, check_streams,
  circular::pi,
  golden::{Row, Stream, inverse as data},
  moved, results,
};
use crate::{
  Ieee, NanOnly, RoundingMode, X87,
  aliases::{f16, f128},
  bigint::{MODES, Tier, floats::Words, from_limbs, tier, to_limbs},
  f8e4m3, f80,
  float::{
    format::{Binary32, Binary64, Binary128, Spec},
    maths::{self, inverse::*, table::Tables},
    round::{self, Unpacked},
  },
  maths::{Approx, BigFloat, consts},
};

type Extended = (U15, U64, X87);
type Half = (U5, U10, Ieee);
type Brain = (U8, U7, Ieee);

/// The names of the functions of one operand, in radians and in half turns.
const RADIANS: [&str; 3] = ["asin", "acos", "atan"];
const HALF_TURNS: [&str; 3] = ["asin_pi", "acos_pi", "atan_pi"];

#[test]
fn every_encoding_of_the_small_formats() {
  check_encodings::<(U4, U3, NanOnly)>(data::ONE_F8E4M3);
  check_encodings::<(U5, U2, Ieee)>(data::ONE_F8E5M2);
  check_encodings::<Brain>(data::ONE_BF16);
  check_encodings::<Half>(data::ONE_F16);
}

#[test]
fn every_pair_of_the_formats_of_8_bits() {
  check_pairs::<(U4, U3, NanOnly)>(data::PAIRS_F8E4M3);
  check_pairs::<(U5, U2, Ieee)>(data::PAIRS_F8E5M2);
}

#[test]
fn streams() {
  check_streams::<Half>(F16, data::STREAMS_F16);
  check_streams::<Brain>(BF16, data::STREAMS_BF16);
  check_streams::<Binary32>(F32, data::STREAMS_F32);
  check_streams::<Binary64>(F64, data::STREAMS_F64);
  check_streams::<Extended>(F80, data::STREAMS_F80);
  check_streams::<Binary128>(F128, data::STREAMS_F128);
}

#[test]
fn rows() {
  check_rows::<Half>(F16, data::ROWS_F16);
  check_rows::<Brain>(BF16, data::ROWS_BF16);
  check_rows::<Binary32>(F32, data::ROWS_F32);
  check_rows::<Binary64>(F64, data::ROWS_F64);
  check_rows::<Extended>(F80, data::ROWS_F80);
  check_rows::<Binary128>(F128, data::ROWS_F128);
}

/// Whether a number that is not zero is below one in magnitude.
fn is_below_one(x: &Unpacked) -> bool {
  x.exponent + (u128::BITS - x.significand.leading_zeros()) as i32 <= 0
}

/// Checks each evaluation of the function `name` by itself. The operands are numbers and not zero:
/// the angle of anything else is a special value, and so is the inverse sine and cosine from one
/// on.
fn check_each<F: Spec>(name: &str, a: u128, second: Second) {
  let expected = results::<F>(name, a, second);
  let a = round::unpack::<F>(a);
  let two = match second {
    Second::Float(b) => Some(round::unpack::<F>(b)),
    Second::None => None,
    Second::Integer(_) => panic!("{name} takes no integer"),
  };
  match (name, two) {
    ("asin" | "acos" | "asin_pi" | "acos_pi", None) if !is_below_one(&a) => {}
    ("asin", None) if asin_cutoff::<F>(a).is_none() => check_steps!(F, asin_at, 1, (a), expected),
    ("acos", None) => check_steps!(F, acos_at, 1, (a), expected),
    ("atan", None) if atan_cutoff::<F>(a).is_none() => check_steps!(F, atan_at, 1, (a), expected),
    ("asin_pi", None) => check_steps!(F, asin_pi_at, 1, (a), expected),
    ("acos_pi", None) if acos_pi_cutoff::<F>(a).is_none() => {
      check_steps!(F, acos_pi_at, 1, (a), expected)
    }
    ("atan_pi", None) if atan_pi_cutoff::<F>(a).is_none() && atan_pi_exact::<F>(a).is_none() => {
      check_steps!(F, atan_pi_at, 1, (a), expected)
    }
    ("atan2", Some(b)) if atan2_exact::<F>(a, b).is_none() => {
      check_steps!(F, atan2_at, 2, (a, b), expected)
    }
    ("atan2_pi", Some(b))
      if atan2_pi_cutoff::<F>(a, b).is_none() && atan2_pi_exact::<F>(a, b).is_none() =>
    {
      check_steps!(F, atan2_pi_at, 2, (a, b), expected)
    }
    ("asin" | "atan" | "acos_pi" | "atan_pi", None) | ("atan2" | "atan2_pi", Some(_)) => {}
    _ => panic!("{name} takes other operands"),
  }
}

/// Every evaluation by itself: for the operands of the streams and of the single results; for the
/// smallest number, whose angle in half turns the last evaluation has to find from nothing; and for
/// the numbers right below one, whose inverse cosine is made of what one leaves of them.
fn check_evaluations<F: Spec>(model: Model, streams: &[Stream], rows: &[Row]) {
  let sign = 1u128 << (model.bits() - 1);
  let step = if tier().is_full() { 1 } else { 101 };
  for stream in streams {
    for (a, second) in calls::<F>(model, stream).into_iter().step_by(step) {
      check_each::<F>(stream.0, a, second);
    }
  }
  let step = if tier().is_miri() { 7 } else { 1 };
  for &(name, a, second, _, _) in rows.iter().step_by(step) {
    check_each::<F>(name, a, second);
  }
  let below = prev_canonical(model, exact::encode(model, false, &BigInt::from(1u8), 0));
  let far = prev_canonical(model, below);
  for x in [1, below, far] {
    for name in RADIANS.into_iter().chain(HALF_TURNS) {
      check_each::<F>(name, x, Second::None);
      check_each::<F>(name, sign | x, Second::None);
    }
  }
}

#[test]
fn every_evaluation_by_itself() {
  check_evaluations::<Half>(F16, data::STREAMS_F16, data::ROWS_F16);
  check_evaluations::<Brain>(BF16, data::STREAMS_BF16, data::ROWS_BF16);
  check_evaluations::<Binary32>(F32, data::STREAMS_F32, data::ROWS_F32);
  check_evaluations::<Binary64>(F64, data::STREAMS_F64, data::ROWS_F64);
  check_evaluations::<Extended>(F80, data::STREAMS_F80, data::ROWS_F80);
  check_evaluations::<Binary128>(F128, data::STREAMS_F128, data::ROWS_F128);
}

/// The angles that are multiples of `π/4`: of points on the axes and the diagonals, with zeros and
/// infinities of either sign, and the same of the functions of one operand. `f64` tells which
/// multiple, and whether there is an angle at all.
fn check_multiples_of_an_eighth<F: Spec>(model: Model) {
  let sign = 1u128 << (model.bits() - 1);
  let nan = model.nan_bits().expect("the format has a NaN");
  // `π` to 256 bits, and a little more.
  let half_turn = pi(320) >> 64usize;
  let check = |name: &str, a: u128, second: Second, angle: f64| {
    let count = angle / FRAC_PI_4;
    if !(count.is_nan() || (count - count.round()).abs() < 1e-9) {
      return;
    }
    let negative = angle.is_sign_negative();
    let count = count.abs().round();
    let expected = if count.is_nan() {
      [nan; 8]
    } else if count == 0.0 {
      [if negative { sign } else { 0 }; 8]
    } else {
      let count = BigInt::from(count as u8);
      let value = if name.ends_with("_pi") {
        Exact {
          negative,
          significand: count,
          exponent: -2,
        }
      } else {
        exact::above(Exact {
          negative,
          significand: count * &half_turn,
          exponent: -258,
        })
      };
      MODES.map(|mode| exact::round(model, &value, mode).bits)
    };
    let results = results::<F>(name, a, second);
    assert_eq!(results, expected, "{name}, {model:?}, {a:#x}, {second:x?}");
  };
  let mut operands = std::vec![(0, 0.0f64)];
  for (significand, exponent, value) in [(1u8, -1, 0.5), (1, 0, 1.0), (1, 1, 2.0), (3, 0, 3.0)] {
    let bits = exact::encode(model, false, &BigInt::from(significand), exponent);
    operands.push((bits, value));
  }
  if let Some(infinity) = model.infinity_bits() {
    operands.push((infinity, f64::INFINITY));
  }
  let operands: std::vec::Vec<_> = operands
    .into_iter()
    .flat_map(|(bits, value)| [(bits, value), (sign | bits, -value)])
    .collect();
  for &(y, ordinate) in &operands {
    for name in ["asin", "asin_pi"] {
      check(name, y, Second::None, ordinate.asin());
    }
    for name in ["acos", "acos_pi"] {
      check(name, y, Second::None, ordinate.acos());
    }
    for name in ["atan", "atan_pi"] {
      check(name, y, Second::None, ordinate.atan());
    }
    for &(x, abscissa) in &operands {
      for name in ["atan2", "atan2_pi"] {
        check(name, y, Second::Float(x), ordinate.atan2(abscissa));
      }
    }
  }
}

#[test]
fn special_operands() {
  fn check<F: Spec>(model: Model) {
    check_nans::<F>(model, &RADIANS);
    check_nans::<F>(model, &HALF_TURNS);
    check_nan_pairs::<F>(model, "atan2");
    check_nan_pairs::<F>(model, "atan2_pi");
    check_multiples_of_an_eighth::<F>(model);
  }
  check::<(U4, U3, NanOnly)>(F8E4M3);
  check::<(U5, U2, Ieee)>(F8E5M2);
  check::<Half>(F16);
  check::<Brain>(BF16);
  check::<Binary32>(F32);
  check::<Binary64>(F64);
  check::<Extended>(F80);
  check::<Binary128>(F128);
}

/// Every entry of the tables against the angle in ten limbs, and the constants against `π`.
#[test]
fn tables() {
  let one = Approx::exact(BigFloat::<10, true>::from_u64(1, 10));
  let check = |entry: &[u64; 3], tangent: u64, shift: i64| {
    let tangent = Approx::exact(BigFloat::<10, true>::from_u64(tangent, 10).shl_exp(-shift));
    let value = Evaluated::new(&tangent.atan(&one));
    let error = BigInt::from(1u8) << ((value.err - value.exponent) as usize);
    let dropped = (-192 - value.exponent) as usize;
    let floor: BigInt = (&value.significand - &error) >> dropped;
    assert_eq!(
      floor,
      (value.significand + error) >> dropped,
      "the error reaches an integer"
    );
    assert_eq!(from_limbs(entry, false), floor);
  };
  let (wide, narrow) = (Tables::<3>::ATAN_32, Tables::<3>::ATAN_1024);
  assert_eq!((wide[0], narrow[0]), ([0; 3], [0; 3]));
  for (i, entry) in (0..).zip(wide).skip(1) {
    check(entry, i, 5);
  }
  for (j, entry) in (0..).zip(narrow).skip(1) {
    check(entry, j, 10);
  }
  fn check_width<const N: usize>() {
    for (short, long) in Tables::<N>::ATAN_32.iter().zip(Tables::<3>::ATAN_32) {
      assert_eq!(short[..], long[3 - N..]);
    }
    for (short, long) in Tables::<N>::ATAN_1024.iter().zip(Tables::<3>::ATAN_1024) {
      assert_eq!(short[..], long[3 - N..]);
    }
  }
  check_width::<1>();
  check_width::<2>();

  let inverse = (BigInt::from(1u8) << (640 - consts::INVERSE_PI_EXP2 as i32 + 704)) / pi(704);
  assert_eq!(from_limbs(&consts::INVERSE_PI_MANT, false), inverse);
  assert_eq!(BigInt::from(PI), pi(320) >> (320 - 126) as usize);
  let three_quarters = (pi(320) * 3u8) >> (320 - 124) as usize;
  assert_eq!(BigInt::from(THREE_QUARTERS_OF_PI), three_quarters);
}

/// Sums of angles that are `π/4`, in ten limbs: `atan(1)`, `4 atan(1/5) - atan(1/239)`, and
/// `atan(1/2) + atan(1/3)`. An error below the three limbs of the first evaluation shows nowhere
/// else.
#[test]
fn ten_limbs_of_an_angle() {
  let integer = |value| Approx::exact(BigFloat::<10, true>::from_u64(value, 10));
  let sums: [&[(i8, u64)]; 3] = [&[(1, 1)], &[(4, 5), (-1, 239)], &[(1, 2), (1, 3)]];
  for angles in sums {
    let (mut sum, mut errors) = (BigInt::ZERO, BigInt::ZERO);
    for &(times, divisor) in angles {
      let angle = Evaluated::new(&integer(1).atan(&integer(divisor)));
      let shift = |exponent: i64| (exponent + 800) as usize;
      sum += (angle.significand << shift(angle.exponent)) * times;
      errors += (BigInt::from(1u8) << shift(angle.err)) * times.unsigned_abs();
    }
    // `2^-600` is far above the errors, and far below what a wrong term would change.
    assert!(errors < BigInt::from(1u8) << (800 - 600) as usize);
    assert!(
      (sum - pi(798)).magnitude() <= errors.magnitude(),
      "{angles:?}"
    );
  }
}

/// Compares an angle in `N` limbs with that in ten, for the same `n / d` with `n` not above `d`.
fn check_first<const N: usize>((n, n_exp2): ([u64; N], i64), (d, d_exp2): ([u64; N], i64)) {
  fn number<const N: usize, const M: usize>(mant: &[u64; N], exp2: i64) -> Approx<M, true> {
    let exp2 = exp2 - 64 * N as i64;
    Approx::exact(BigFloat::from_limbs_slice(mant, false, M, exp2))
  }
  let short = number::<N, N>(&n, n_exp2).atan(&number(&d, d_exp2));
  let long = number::<N, 10>(&n, n_exp2).atan(&number(&d, d_exp2));
  assert!(
    Evaluated::new(&short).meets(&Evaluated::new(&long)),
    "{N} limbs, {n:x?}, {n_exp2}, {d:x?}, {d_exp2}"
  );
}

/// Quotients next to the entries of both tables and to the middles between them, on both sides,
/// next to `2^-12`, where the tables begin, small ones, and any.
fn check_first_evaluations<const N: usize>(seed: u64) {
  let count = match tier() {
    Tier::Full => 1usize << 12,
    Tier::Debug => 48,
    Tier::Miri => 1,
  };
  let mut words = Words::new(seed);
  let mut mantissa = || {
    let mut mant = [0; N];
    mant.fill_with(|| words.next());
    mant[N - 1] |= 1 << 63;
    mant
  };
  for index in 0..count {
    let (mut d, n) = (mantissa(), mantissa());
    if index % 4 == 0 {
      d = [0; N];
      d[N - 1] = 1 << 63;
    }
    let [word, more] = [n[0], d[0] ^ n[N - 1]];
    // `d` times `k / 64`, `k / 2048` or `2^-12`, moved by up to two units.
    let (k, shift) = match word % 4 {
      0 => (1 + (word >> 8) % 64, 6),
      1 => (1, 12),
      _ => (1 + (word >> 8) % 2048, 11),
    };
    let product = (from_limbs(&d, false) * k) >> shift as usize;
    let zeros = 64 * N as u64 - product.bits();
    let near = to_limbs::<N>(&(product << zeros as usize), false).expect("N limbs");
    let (near, exp2) = moved(&near, -(zeros as i64), (more >> 8) % 5);
    if (exp2, from_limbs(&near, false)) <= (0, from_limbs(&d, false)) {
      check_first::<N>((near, exp2), (d, 0));
    }
    check_first::<N>((n, -1 - ((more >> 16) % 20) as i64), (d, 0));
    check_first::<N>((n, -1 - ((more >> 16) % 40_000) as i64), (d, 0));
  }
}

#[test]
fn first_evaluations_keep_their_bound() {
  check_first_evaluations::<1>(151);
  check_first_evaluations::<2>(152);
  check_first_evaluations::<3>(153);
}

/// Checks the angles of random points of a 16-bit format, to nearest, by those of `f64`, whose
/// error is far below the distance of two middles. The two exponents are near one another, where
/// the angle is not that of an axis. An angle within that error of a middle may round either way
/// here.
fn check_against_f64<F: Spec>(model: Model, seed: u64) {
  let line = Line::new(model);
  let (sign, max) = (1u128 << (model.bits() - 1), model.max_bits() as usize);
  let count = match tier() {
    Tier::Full => 1usize << 25,
    Tier::Debug => 1 << 11,
    Tier::Miri => 4,
  };
  let check = |half_turns: bool, y: u128, x: u128, angle: f64| {
    let value = if half_turns {
      atan2_pi::<F>(y, x)
    } else {
      atan2::<F>(y, x)
    };
    let bits = maths::finish::<F>(value, RoundingMode::HalfEven);
    let index = (bits & !sign) as usize;
    let low = if index == 0 {
      0.0
    } else {
      line.edge[index - 1]
    };
    let near = angle * 1e-12;
    assert!(
      low - near <= angle && angle <= line.edge[index] + near && bits & sign == y & sign,
      "{model:?}, {half_turns}, {y:#x}, {x:#x}: {bits:#x}, {angle}"
    );
  };
  // Four binades more than the precision, on both sides.
  let width = (2 * model.precision() as usize + 8) << (model.precision() - 1);
  let mut words = Words::new(seed);
  for index in 0..count {
    let word = words.next();
    let y = 1 + word as u16 as usize % max;
    let x = (y + (word >> 32) as usize % width).saturating_sub(width / 2);
    let x = x.clamp(1, max);
    let (below, left) = (word >> 16 & 1 == 1, word >> 17 & 1 == 1);
    let abscissa = if left { -line.value[x] } else { line.value[x] };
    let angle = line.value[y].atan2(abscissa);
    let y = if below { sign | y as u128 } else { y as u128 };
    let x = if left { sign | x as u128 } else { x as u128 };
    check(false, y, x, angle);
    if index.is_multiple_of(8) {
      check(true, y, x, angle / core::f64::consts::PI);
    }
  }
}

#[test]
fn angles_of_f16_and_bf16_against_f64() {
  check_against_f64::<Half>(F16, 161);
  check_against_f64::<Brain>(BF16, 162);
}

/// Each function in a constant, one of them where it takes ten limbs.
#[test]
fn constants() {
  const ONE: (f16, f80, f128) = (f16::ONE, f80::ONE, f128::ONE);
  const ASIN: f80 = ONE.1.asin();
  assert_eq!(ASIN.to_bits(), 0x3fff_c90f_daa2_2168_c235);
  const ACOS: f128 = f128::from_f64(-1.0).acos();
  assert_eq!(ACOS.to_bits(), 0x4000_921f_b544_42d1_8469_898c_c517_01b8);
  const ATAN: f16 = ONE.0.atan();
  assert_eq!(ATAN.to_bits(), 0x3a48);
  const SIXTH: f128 = f128::from_f64(0.5).asin_pi();
  assert_eq!(SIXTH.to_bits(), 0x3ffc_5555_5555_5555_5555_5555_5555_5555);
  const THIRD: f80 = f80::from_f64(0.5).acos_pi();
  assert_eq!(THIRD.to_bits(), 0x3ffd_aaaa_aaaa_aaaa_aaab);
  const QUARTER: f8e4m3 = f8e4m3::ONE.atan_pi();
  assert_eq!(QUARTER.to_bits(), f8e4m3::from_f64(0.25).to_bits());
  const DIAGONAL: f16 = ONE.0.atan2(&f16::from_f64(-1.0));
  assert_eq!(DIAGONAL.to_bits(), 0x40b6);
  const TURNED: f16 = ONE.0.atan2_pi(&f16::from_f64(-1.0));
  assert_eq!(TURNED.to_bits(), f16::from_f64(0.75).to_bits());
  // Below `2^-54` by about `2^-335` of it: no point of `f128` is known that comes nearer.
  const HARD: f128 = f128::from_bits(0x406e_dfff_ffff_ffff_ffff_ffff_ffff_fffe)
    .atan2(&f128::from_bits(0x40a4_dfff_ffff_ffff_ffff_ffff_ffff_fff4));
  assert_eq!(HARD.to_bits(), 0x3fc9 << 112);
}
