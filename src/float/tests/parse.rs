//! Tests for float parsing (`parse`, `FromStr`, `round_from_str`, `saturating_from_str`,
//! `checked_from_str`, `exact_from_str`, and [`ParseFloatError`]): grammar against core, every
//! boundary of the small formats, wide boundaries and ends, `f32`/`f64` against core, round-trips
//! with karat's text, literal and error tables, `const` evaluation, and storage parity.

use core::{
  fmt::{Debug, Display, LowerExp, UpperExp, Write as _},
  str::FromStr,
};

use num_bigint::{BigInt, Sign};
use std::{format, string::String, vec, vec::Vec};
use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F32, F64, F80, F80_SPECIAL_PATTERNS,
  F128, MINI, Mini, Model, StoragePattern, exact, small_encodings,
};
use crate::{
  BinaryFloat, FiniteOnly, Float, FloatLayout, Ieee, NanOnly, ParseFloatError, ParseFloatErrorKind,
  RoundingMode, X87,
  aliases::{self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80},
  bigint::{MODES, Tier, floats::Words, tier},
  float::{
    format::{Binary32, Binary64, Spec},
    parse,
  },
};

type SpecF16 = (U5, U10, Ieee);
type SpecBf16 = (U8, U7, Ieee);
type SpecF128 = (U15, U112, Ieee);
type SpecF80 = (U15, U64, X87);
type SpecF8E4M3 = (U4, U3, NanOnly);
type SpecF8E5M2 = (U5, U2, Ieee);
type SpecF6E2M3 = (U2, U3, FiniteOnly);
type SpecF6E3M2 = (U3, U2, FiniteOnly);
type SpecF4E2M1 = (U2, U1, FiniteOnly);

/// Tests every text of up to `n` characters over `0 1 . e + - _ ` against core's `f64::from_str`.
#[test]
fn grammar_alphabet_against_core() {
  const ALPHABET: [u8; 8] = [b'0', b'1', b'.', b'e', b'+', b'-', b'_', b' '];
  let (max_len, expected_count) = match tier() {
    Tier::Full => (6usize, 299_593usize),
    Tier::Debug => (4usize, 4_681usize),
    Tier::Miri => (2usize, 73usize),
  };

  let mut buf = Vec::with_capacity(max_len);
  let mut count = 0usize;

  fn visit(buf: &mut Vec<u8>, max_len: usize, count: &mut usize) {
    let text = core::str::from_utf8(buf).expect("ASCII alphabet");
    let got = parse::rounded::<Binary64>(text, RoundingMode::HalfEven);
    match text.parse::<f64>() {
      Ok(value) => {
        assert_eq!(
          got,
          Ok(u128::from(value.to_bits())),
          "accepted text {text:?}"
        );
      }
      Err(_) => {
        let kind = if text.is_empty() {
          ParseFloatErrorKind::Empty
        } else {
          ParseFloatErrorKind::Invalid
        };
        assert_eq!(
          got,
          Err(ParseFloatError::new(kind)),
          "rejected text {text:?}"
        );
      }
    }
    *count += 1;
    if buf.len() == max_len {
      return;
    }
    for &byte in &ALPHABET {
      buf.push(byte);
      visit(buf, max_len, count);
      buf.pop();
    }
  }

  visit(&mut buf, max_len, &mut count);
  assert_eq!(count, expected_count);
}

/// Tests `inf`, `infinity` and `nan` in every combination of sign and ASCII case against core.
#[test]
fn grammar_words_against_core() {
  const SIGNS: [&str; 3] = ["", "+", "-"];
  let words: [&[u8]; 3] = [b"inf", b"infinity", b"nan"];
  let mut count = 0usize;

  for word in words {
    let combinations = if tier().is_miri() {
      1usize
    } else {
      1usize << word.len()
    };
    for mask in 0..combinations {
      let mut cased = String::with_capacity(word.len() + 1);
      for sign in SIGNS {
        cased.clear();
        cased.push_str(sign);
        for (i, &b) in word.iter().enumerate() {
          let ch = if (mask >> i) & 1 != 0 {
            b.to_ascii_uppercase()
          } else {
            b
          };
          cased.push(ch as char);
        }
        let core_val = cased.parse::<f64>().expect("core accepts special word");
        let got = parse::rounded::<Binary64>(&cased, RoundingMode::HalfEven)
          .expect("parser accepts special word");
        if word == b"nan" {
          assert!(core_val.is_nan());
          let expected_nan = if sign == "-" {
            0xfff8_0000_0000_0000u128
          } else {
            0x7ff8_0000_0000_0000u128
          };
          assert_eq!(got, expected_nan, "nan bits for {cased:?}");
        } else {
          assert_eq!(
            got,
            u128::from(core_val.to_bits()),
            "inf bits for {cased:?}"
          );
        }
        count += 1;
      }
    }
  }

  let expected_count = if tier().is_miri() { 9 } else { 816 };
  assert_eq!(count, expected_count);
}

/// Tests rejected texts against core and `f16::parse`.
#[test]
fn grammar_invalid_texts() {
  const BAD: [&str; 21] = [
    "in",
    "infinit",
    "infinityy",
    "inf0",
    "nan0",
    "nan(1)",
    "snan",
    "+-inf",
    "--1",
    "e5",
    "1e",
    "1e+",
    "1e5.0",
    "1.2.3",
    "0x10",
    "1f",
    "1,5",
    "\u{0661}",
    "\u{FF11}",
    "1\0",
    "1\n",
  ];
  for text in BAD {
    assert!(text.parse::<f64>().is_err(), "core should reject {text:?}");
    assert_eq!(
      parse::rounded::<Binary64>(text, RoundingMode::HalfEven),
      Err(ParseFloatError::new(ParseFloatErrorKind::Invalid)),
      "Binary64 should reject {text:?}"
    );
    assert_eq!(
      aliases::f16::parse(text),
      Err(ParseFloatError::new(ParseFloatErrorKind::Invalid)),
      "f16 should reject {text:?}"
    );
  }
}

/// Checks one spelled positive decimal `(digits, power)` with sign `negative` across all four
/// parser forms and `modes` against `exact::place` and `exact::settle`.
#[inline(never)]
fn check_parsed_against_model<F: Spec>(
  model: Model,
  text: &str,
  negative: bool,
  digits: &BigInt,
  power: i64,
  modes: &[RoundingMode],
) {
  let sign_bit = if negative {
    1u128 << (model.bits() - 1)
  } else {
    0
  };
  let (k, step, half) = exact::place(&model, digits, power);
  for &mode in modes {
    let exp = exact::settle(
      model,
      negative,
      k.clone(),
      step,
      half,
      (k.clone(), half),
      mode,
    );
    assert_eq!(
      parse::rounded::<F>(text, mode),
      Ok(exp.bits),
      "rounded {model:?} text={text} mode={mode:?}"
    );
    let sat = if exp.overflow {
      sign_bit | model.max_bits()
    } else {
      exp.bits
    };
    assert_eq!(
      parse::saturating::<F>(text, mode),
      Ok(sat),
      "saturating {model:?} text={text} mode={mode:?}"
    );
    let chk = if exp.overflow {
      Err(ParseFloatError::new(ParseFloatErrorKind::Overflow))
    } else {
      Ok(exp.bits)
    };
    assert_eq!(
      parse::checked::<F>(text, mode),
      chk,
      "checked {model:?} text={text} mode={mode:?}"
    );
  }
  let up = exact::settle(
    model,
    negative,
    k.clone(),
    step,
    half,
    (k, half),
    RoundingMode::Up,
  );
  let ex = if up.overflow {
    Err(ParseFloatError::new(ParseFloatErrorKind::Overflow))
  } else if up.inexact {
    Err(ParseFloatError::new(ParseFloatErrorKind::Inexact))
  } else {
    Ok(up.bits)
  };
  assert_eq!(parse::exact::<F>(text), ex, "exact {model:?} text={text}");
}

/// Converts a positive dyadic boundary `sig * 2^exp` into its exact decimal `(digits, power)` and
/// checks the boundary, a value just above it with zeros and a trailing 1, a value just below it,
/// and (when `all_kinds`) prefixes of 18, 19, 20, 37, 38 and 39 digits and those plus one.
#[inline(never)]
fn check_boundary<F: Spec>(
  model: Model,
  sig: u128,
  exp: i32,
  all_kinds: bool,
  modes: &[RoundingMode],
  words: &mut Words,
) {
  assert!(sig > 0);
  let tz = sig.trailing_zeros();
  let odd = sig >> tz;
  let e = exp + tz as i32;
  let (digits, power) = if e >= 0 {
    (BigInt::from(odd) << (e as usize), 0i64)
  } else {
    let places = (-e) as u32;
    (
      BigInt::from(odd) * BigInt::from(5u8).pow(places),
      -(places as i64),
    )
  };

  let check_one = |words: &mut Words, d: BigInt, p: i64| {
    let neg = (words.next() & 1) != 0;
    let text = exact::spell(neg, &d, p, words);
    check_parsed_against_model::<F>(model, &text, neg, &d, p, modes);
  };

  // 1. The exact boundary.
  check_one(words, digits.clone(), power);

  // 2. The boundary with trailing zeros and a 1.
  let max_z = match tier() {
    Tier::Full => 3_000u64,
    Tier::Debug => 60,
    Tier::Miri => 10,
  };
  let z = 1 + (words.next() % max_z) as u32;
  let above_d = &digits * BigInt::from(10u8).pow(z + 1) + 1u8;
  check_one(words, above_d, power - i64::from(z + 1));

  // 3. Just below the boundary: `digits * 10^45 - 1` at `power - 45`.
  let below_d = &digits * BigInt::from(10u8).pow(45) - 1u8;
  check_one(words, below_d, power - 45);

  // 4. Prefixes of 18, 19, 20, 37, 38 and 39 digits, and each plus one in the last place.
  if all_kinds {
    let decimal = digits.to_str_radix(10);
    for cut in [18usize, 19, 20, 37, 38, 39] {
      if decimal.len() > cut {
        let cut_d = BigInt::parse_bytes(&decimal.as_bytes()[..cut], 10).unwrap();
        let cut_p = power + (decimal.len() - cut) as i64;
        check_one(words, cut_d.clone(), cut_p);
        check_one(words, cut_d + 1u8, cut_p);
      }
    }
  }
}

/// Checks every value and every midpoint above it (including half the smallest subnormal and the
/// midpoint above `MAX`) for a small format.
#[inline(never)]
fn check_small_boundaries<F: Spec>(model: Model, seed: u64) {
  let mut words = Words::new(seed);
  let miri_modes = [RoundingMode::HalfEven, RoundingMode::Up05];
  let modes: &[RoundingMode] = if tier().is_miri() {
    &miri_modes
  } else {
    &MODES
  };

  let mut finite_vals = Vec::new();
  let half_space = 1u128 << (model.bits() - 1);
  for bits in 0..half_space {
    let (class, neg) = model.decode(bits);
    if !neg && matches!(class, Class::Zero | Class::Subnormal | Class::Normal) {
      finite_vals.push(bits);
    }
  }

  let selected: Vec<u128> = match tier() {
    Tier::Full => {
      let step = if model.bits() <= 8 { 1 } else { 7 };
      finite_vals.into_iter().step_by(step).collect()
    }
    Tier::Debug => {
      let step = if model.bits() <= 8 { 3 } else { 401 };
      finite_vals.into_iter().step_by(step).collect()
    }
    Tier::Miri => vec![0, model.max_bits()],
  };

  for bits in selected {
    let (c, q) = model.finite(bits);
    if c != 0 {
      check_boundary::<F>(model, 2 * c, q - 1, true, modes, &mut words);
    }
    check_boundary::<F>(model, 2 * c + 1, q - 1, true, modes, &mut words);
  }
}

#[test]
fn boundaries_f4e2m1() {
  check_small_boundaries::<SpecF4E2M1>(F4E2M1, 0x421);
}

#[test]
fn boundaries_f6e2m3() {
  check_small_boundaries::<SpecF6E2M3>(F6E2M3, 0x623);
}

#[test]
fn boundaries_f6e3m2() {
  check_small_boundaries::<SpecF6E3M2>(F6E3M2, 0x632);
}

#[test]
fn boundaries_f8e4m3() {
  check_small_boundaries::<SpecF8E4M3>(F8E4M3, 0x843);
}

#[test]
fn boundaries_f8e5m2() {
  check_small_boundaries::<SpecF8E5M2>(F8E5M2, 0x852);
}

#[test]
fn boundaries_mini() {
  check_small_boundaries::<Mini>(MINI, 0x887);
}

#[test]
fn boundaries_f16() {
  check_small_boundaries::<SpecF16>(F16, 0x16);
}

#[test]
fn boundaries_bf16() {
  check_small_boundaries::<SpecBf16>(BF16, 0xb16);
}

/// Generates a random significand of `bits` bits (either uniform with top bit set, all ones, or a
/// power of two) when `normal`, or in `1..(1 << bits)` when subnormal.
fn random_sig(bits: u32, normal: bool, words: &mut Words) -> u128 {
  let mask = (1u128 << bits) - 1;
  let kind = words.next() % 3;
  if normal {
    let top = 1u128 << (bits - 1);
    match kind {
      0 => ((u128::from(words.next()) << 64 | u128::from(words.next())) & mask) | top,
      1 => mask,
      _ => top,
    }
  } else {
    match kind {
      0 => {
        let v = (u128::from(words.next()) << 64 | u128::from(words.next())) & mask;
        if v == 0 { 1 } else { v }
      }
      1 => mask,
      _ => 1u128 << (words.next() % u64::from(bits)),
    }
  }
}

/// Checks random boundaries of a wide or native format, both near zero (`±300`) and across the
/// full exponent range.
#[inline(never)]
fn check_wide_boundaries<F: Spec>(model: Model, seed: u64) {
  let mut words = Words::new(seed);
  let p = model.precision();
  let near_count = match tier() {
    Tier::Full => 1usize << 12,
    Tier::Debug => 24,
    Tier::Miri => 1,
  };
  let any_count = match tier() {
    Tier::Full => {
      if model.bits() <= 64 {
        1usize << 12
      } else {
        1usize << 6
      }
    }
    Tier::Debug => {
      if model.bits() <= 64 {
        24
      } else {
        1
      }
    }
    Tier::Miri => 0,
  };

  let lo_near = model.emin().max(-300);
  let hi_near = model.emax().min(300);
  let near_span = (hi_near - lo_near + 1) as u64;
  for i in 0..near_count {
    let binade = lo_near + (words.next() % near_span) as i32;
    let sig = random_sig(p, true, &mut words);
    let q = binade - (p as i32 - 1);
    let b_sig = if i.is_multiple_of(2) {
      2 * sig
    } else {
      2 * sig + 1
    };
    check_boundary::<F>(model, b_sig, q - 1, true, &MODES, &mut words);
  }

  let full_span = (model.emax() - model.emin() + 1) as u64;
  for i in 0..any_count {
    let (sig, q) = if i.is_multiple_of(5) {
      (random_sig(p - 1, false, &mut words), model.quantum())
    } else if i % 5 == 1 {
      (
        random_sig(p, true, &mut words),
        model.emax() - (p as i32 - 1),
      )
    } else {
      let binade = model.emin() + (words.next() % full_span) as i32;
      (random_sig(p, true, &mut words), binade - (p as i32 - 1))
    };
    let b_sig = if i.is_multiple_of(2) {
      2 * sig
    } else {
      2 * sig + 1
    };
    check_boundary::<F>(model, b_sig, q - 1, true, &MODES, &mut words);
  }
}

#[test]
fn wide_boundaries_f32() {
  check_wide_boundaries::<Binary32>(F32, 0x32);
}

#[test]
fn wide_boundaries_f64() {
  check_wide_boundaries::<Binary64>(F64, 0x64);
}

#[test]
fn wide_boundaries_f80() {
  check_wide_boundaries::<SpecF80>(F80, 0x80);
}

#[test]
fn wide_boundaries_f128() {
  check_wide_boundaries::<SpecF128>(F128, 0x128);
}

/// Checks the five end boundaries and the boundaries surrounding `2^emin` for one format.
#[inline(never)]
fn check_ends_and_threshold<F: Spec>(model: Model, all_kinds: bool, seed: u64) {
  let mut words = Words::new(seed);
  let p = model.precision();
  let half_sub = model.emin() - p as i32;
  let (max_sig, max_exp) = model.finite(model.max_bits());

  // The five end boundaries: `2^(emin-p)`, `3*2^(emin-p)`, `MAX`, midpoint above `MAX`,
  // and `2^(emax+1)`.
  let ends = [
    (1u128, half_sub),
    (3u128, half_sub),
    (max_sig, max_exp),
    (2 * max_sig + 1, max_exp - 1),
    (1u128, model.emax() + 1),
  ];
  for (sig, exp) in ends {
    check_boundary::<F>(model, sig, exp, all_kinds, &MODES, &mut words);
  }

  // Last 12 boundaries below `2^emin` (clamped for narrow formats) and first 6 above it.
  let two_p = 1u128 << p;
  let start = two_p.saturating_sub(12).max(1);
  for m in start..=(two_p + 6) {
    check_boundary::<F>(model, m, half_sub, all_kinds, &MODES, &mut words);
  }
}

#[test]
fn ends_and_threshold_small_and_native() {
  if tier().is_miri() {
    return;
  }
  check_ends_and_threshold::<SpecF4E2M1>(F4E2M1, true, 0xe421);
  check_ends_and_threshold::<SpecF6E2M3>(F6E2M3, true, 0xe623);
  check_ends_and_threshold::<SpecF6E3M2>(F6E3M2, true, 0xe632);
  check_ends_and_threshold::<SpecF8E4M3>(F8E4M3, true, 0xe843);
  check_ends_and_threshold::<SpecF8E5M2>(F8E5M2, true, 0xe852);
  check_ends_and_threshold::<Mini>(MINI, true, 0xe887);
  check_ends_and_threshold::<SpecF16>(F16, true, 0xe16);
  check_ends_and_threshold::<SpecBf16>(BF16, true, 0xeb16);
  check_ends_and_threshold::<Binary32>(F32, true, 0xe32);
  check_ends_and_threshold::<Binary64>(F64, true, 0xe64);
}

#[test]
fn ends_and_threshold_f80() {
  if tier().is_miri() {
    return;
  }
  check_ends_and_threshold::<SpecF80>(F80, tier().is_full(), 0xe80);
}

#[test]
fn ends_and_threshold_f128() {
  if tier().is_miri() {
    return;
  }
  check_ends_and_threshold::<SpecF128>(F128, tier().is_full(), 0xe128);
}

/// Builds a random decimal text of `1..=25` digits (1 in 8 up to 800) with exponent in `[lo, hi]`.
fn random_decimal_text(buf: &mut String, lo: i32, hi: i32, words: &mut Words) {
  buf.clear();
  if (words.next() & 1) != 0 {
    buf.push('-');
  }
  let max_long = if tier().is_miri() { 40usize } else { 800usize };
  let len = if words.next().is_multiple_of(8) {
    26 + (words.next() as usize % (max_long - 25))
  } else {
    1 + (words.next() as usize % 25)
  };
  let split = (words.next() as usize) % (len + 1);
  for i in 0..len {
    if i == split {
      buf.push('.');
    }
    let digit = b'0' + (words.next() % 10) as u8;
    buf.push(digit as char);
  }
  let span = (hi - lo + 1) as u64;
  let exp = lo + (words.next() % span) as i32;
  write!(buf, "e{exp}").unwrap();
}

#[test]
fn f32_against_core() {
  let count = match tier() {
    Tier::Full => 1usize << 20,
    Tier::Debug => 1usize << 12,
    Tier::Miri => 16,
  };
  let mut words = Words::new(0xf32c_0001);
  let mut buf = String::with_capacity(832);
  for i in 0..count {
    if i.is_multiple_of(2) {
      random_decimal_text(&mut buf, -60, 50, &mut words);
    } else {
      let x = f32::from_bits(words.next() as u32);
      buf.clear();
      if i % 4 == 1 {
        write!(&mut buf, "{x:e}").unwrap();
      } else {
        write!(&mut buf, "{x:.25e}").unwrap();
      }
    }
    let expected = buf.parse::<f32>().expect("core parses valid text");
    let got_bits =
      parse::rounded::<Binary32>(&buf, RoundingMode::HalfEven).expect("karat parses valid text");
    let got = f32::from_bits(got_bits as u32);
    if expected.is_nan() {
      assert!(got.is_nan(), "NaN mismatch for {buf}");
    } else {
      assert_eq!(got.to_bits(), expected.to_bits(), "f32 mismatch for {buf}");
    }
  }
}

#[test]
fn f64_against_core() {
  let count = match tier() {
    Tier::Full => 1usize << 20,
    Tier::Debug => 1usize << 12,
    Tier::Miri => 16,
  };
  let mut words = Words::new(0xf64c_0001);
  let mut buf = String::with_capacity(832);
  for i in 0..count {
    if i.is_multiple_of(2) {
      random_decimal_text(&mut buf, -400, 400, &mut words);
    } else {
      let x = f64::from_bits(words.next());
      buf.clear();
      if i % 4 == 1 {
        write!(&mut buf, "{x:e}").unwrap();
      } else {
        write!(&mut buf, "{x:.25e}").unwrap();
      }
    }
    let expected = buf.parse::<f64>().expect("core parses valid text");
    let got_bits =
      parse::rounded::<Binary64>(&buf, RoundingMode::HalfEven).expect("karat parses valid text");
    let got = f64::from_bits(got_bits as u64);
    if expected.is_nan() {
      assert!(got.is_nan(), "NaN mismatch for {buf}");
    } else {
      assert_eq!(got.to_bits(), expected.to_bits(), "f64 mismatch for {buf}");
    }
  }
}

/// Canonical bits expected when parsing back the shortest text of `bits` in `model`.
fn canonical_roundtrip_bits(model: Model, bits: u128) -> u128 {
  let (class, _) = model.decode(bits);
  match class {
    Class::Zero | Class::Subnormal | Class::Normal | Class::Infinity => bits,
    Class::PseudoDenormal => bits | (1u128 << model.sig_bits),
    Class::QuietNan | Class::SignalingNan | Class::Unsupported => model.nan_bits().unwrap(),
  }
}

#[inline(never)]
fn check_roundtrip_text<T>(
  model: Model,
  patterns: &[u128],
  check_exact_prec: bool,
  from_bits: fn(u128) -> T,
  to_bits: fn(&T) -> u128,
  parse_fn: fn(&str) -> Result<T, ParseFloatError>,
  exact_fn: fn(&str) -> Result<T, ParseFloatError>,
) where
  T: Copy + Display + Debug + LowerExp + UpperExp + FromStr<Err = ParseFloatError>,
{
  let mut buf = String::with_capacity(128);
  for &bits in patterns {
    let x = from_bits(bits);
    let expected = canonical_roundtrip_bits(model, bits);

    for fmt_kind in 0..4u8 {
      buf.clear();
      match fmt_kind {
        0 => write!(&mut buf, "{x}").unwrap(),
        1 => write!(&mut buf, "{x:?}").unwrap(),
        2 => write!(&mut buf, "{x:e}").unwrap(),
        _ => write!(&mut buf, "{x:E}").unwrap(),
      }
      let p = parse_fn(&buf).expect("parse reads back formatted float");
      assert_eq!(
        to_bits(&p),
        expected,
        "parse {model:?} bits={bits:#x} fmt={fmt_kind} text={buf}"
      );
      let s: T = FromStr::from_str(&buf).expect("FromStr reads back formatted float");
      assert_eq!(
        to_bits(&s),
        expected,
        "FromStr {model:?} bits={bits:#x} fmt={fmt_kind} text={buf}"
      );
    }

    if check_exact_prec {
      let (class, _) = model.decode(bits);
      if matches!(
        class,
        Class::Zero | Class::Subnormal | Class::Normal | Class::PseudoDenormal
      ) {
        let (sig, exp) = model.finite(bits);
        let prec = if sig == 0 {
          0usize
        } else {
          let q = exp + sig.trailing_zeros() as i32;
          (-q).max(0) as usize
        };
        buf.clear();
        write!(&mut buf, "{x:.prec$}").unwrap();
        let ex = exact_fn(&buf).expect("exact_from_str reads back exact decimal");
        assert_eq!(
          to_bits(&ex),
          expected,
          "exact_from_str {model:?} bits={bits:#x} prec={prec} text={buf}"
        );
      }
    }
  }
}

#[test]
fn roundtrip_karat_text_small() {
  let small_set = |model: Model| -> Vec<u128> {
    let all = small_encodings(model.bits());
    if tier().is_debug() && model.bits() == 16 {
      all.into_iter().step_by(61).collect()
    } else {
      all
    }
  };
  check_roundtrip_text(
    F16,
    &small_set(F16),
    true,
    |b| aliases::f16::from_bits(b as u16),
    |x| u128::from(x.to_bits()),
    aliases::f16::parse,
    aliases::f16::exact_from_str,
  );
  check_roundtrip_text(
    BF16,
    &small_set(BF16),
    true,
    |b| bf16::from_bits(b as u16),
    |x| u128::from(x.to_bits()),
    bf16::parse,
    bf16::exact_from_str,
  );
  check_roundtrip_text(
    F8E4M3,
    &small_set(F8E4M3),
    true,
    |b| f8e4m3::from_bits(b as u8),
    |x| u128::from(x.to_bits()),
    f8e4m3::parse,
    f8e4m3::exact_from_str,
  );
  check_roundtrip_text(
    F8E5M2,
    &small_set(F8E5M2),
    true,
    |b| f8e5m2::from_bits(b as u8),
    |x| u128::from(x.to_bits()),
    f8e5m2::parse,
    f8e5m2::exact_from_str,
  );
  check_roundtrip_text(
    F6E2M3,
    &small_set(F6E2M3),
    true,
    |b| f6e2m3::from_bits(b as u8),
    |x| u128::from(x.to_bits()),
    f6e2m3::parse,
    f6e2m3::exact_from_str,
  );
  check_roundtrip_text(
    F6E3M2,
    &small_set(F6E3M2),
    true,
    |b| f6e3m2::from_bits(b as u8),
    |x| u128::from(x.to_bits()),
    f6e3m2::parse,
    f6e3m2::exact_from_str,
  );
  check_roundtrip_text(
    F4E2M1,
    &small_set(F4E2M1),
    true,
    |b| f4e2m1::from_bits(b as u8),
    |x| u128::from(x.to_bits()),
    f4e2m1::parse,
    f4e2m1::exact_from_str,
  );
}

#[test]
fn roundtrip_karat_text_wide() {
  let rand_count = match tier() {
    Tier::Full => 1usize << 14,
    Tier::Debug => 64,
    Tier::Miri => 6,
  };
  let mut words = Words::new(0x80_128_777);

  // `f80` random + binade endpoints + special patterns.
  let mut f80_pats: Vec<u128> = F80_SPECIAL_PATTERNS.to_vec();
  let f80_mask = (1u128 << 80) - 1;
  for _ in 0..rand_count {
    let raw = (u128::from(words.next()) << 64 | u128::from(words.next())) & f80_mask;
    f80_pats.push(raw);
  }
  if tier().is_full() {
    for exp in (0u128..=32_766).step_by(64) {
      let (lo, hi) = if exp == 0 {
        (1u128, (1u128 << 63) - 1)
      } else {
        (
          (exp << 64) | (1u128 << 63),
          (exp << 64) | ((1u128 << 64) - 1),
        )
      };
      f80_pats.extend([lo, hi, lo | (1u128 << 79), hi | (1u128 << 79)]);
    }
  }
  check_roundtrip_text(
    F80,
    &f80_pats,
    false,
    f80::from_bits,
    f80::to_bits,
    f80::parse,
    f80::exact_from_str,
  );

  // `f80` exact `{:.N}` within exponents `±300`.
  let mut f80_mid = Vec::with_capacity(rand_count);
  for _ in 0..rand_count {
    let sign = (u128::from(words.next()) & 1) << 79;
    let biased = (16_383 - 230 + (words.next() % 531)) as u128;
    let sig = (1u128 << 63) | u128::from(words.next());
    f80_mid.push(sign | (biased << 64) | sig);
  }
  check_roundtrip_text(
    F80,
    &f80_mid,
    true,
    f80::from_bits,
    f80::to_bits,
    f80::parse,
    f80::exact_from_str,
  );

  // `f128` random + binade endpoints.
  let mut f128_pats = Vec::with_capacity(rand_count + 2050);
  for _ in 0..rand_count {
    f128_pats.push(u128::from(words.next()) << 64 | u128::from(words.next()));
  }
  if tier().is_full() {
    for exp in (0u128..=32_766).step_by(64) {
      let (lo, hi) = if exp == 0 {
        (1u128, (1u128 << 112) - 1)
      } else {
        (exp << 112, (exp << 112) | ((1u128 << 112) - 1))
      };
      f128_pats.extend([lo, hi, lo | (1u128 << 127), hi | (1u128 << 127)]);
    }
  }
  check_roundtrip_text(
    F128,
    &f128_pats,
    false,
    aliases::f128::from_bits,
    aliases::f128::to_bits,
    aliases::f128::parse,
    aliases::f128::exact_from_str,
  );

  // `f128` exact `{:.N}` within exponents `±300`.
  let mut f128_mid = Vec::with_capacity(rand_count);
  let frac_mask = (1u128 << 112) - 1;
  for _ in 0..rand_count {
    let sign = (u128::from(words.next()) & 1) << 127;
    let biased = (16_383 - 180 + (words.next() % 481)) as u128;
    let frac = (u128::from(words.next()) << 64 | u128::from(words.next())) & frac_mask;
    f128_mid.push(sign | (biased << 112) | frac);
  }
  check_roundtrip_text(
    F128,
    &f128_mid,
    true,
    aliases::f128::from_bits,
    aliases::f128::to_bits,
    aliases::f128::parse,
    aliases::f128::exact_from_str,
  );
}

#[inline(never)]
fn count_exact_exp<T>(
  model: Model,
  from_bits: fn(u128) -> T,
  to_bits: fn(&T) -> u128,
  exact_fn: fn(&str) -> Result<T, ParseFloatError>,
  expected: (usize, usize, usize, usize),
) where
  T: Copy + LowerExp,
{
  let mut total = 0usize;
  let mut ok = 0usize;
  let mut inexact = 0usize;
  let mut overflow = 0usize;
  let mut buf = String::with_capacity(32);

  for bits in 1..=model.max_bits() {
    let x = from_bits(bits);
    buf.clear();
    write!(&mut buf, "{x:e}").unwrap();
    total += 1;
    match exact_fn(&buf) {
      Ok(parsed) => {
        assert_eq!(
          to_bits(&parsed),
          bits,
          "exact {x:e} for {model:?} {bits:#x}"
        );
        ok += 1;
      }
      Err(err) => match err.kind() {
        ParseFloatErrorKind::Inexact => inexact += 1,
        ParseFloatErrorKind::Overflow => overflow += 1,
        other => panic!("unexpected error {other:?} for {model:?} {bits:#x} ({buf})"),
      },
    }
  }
  assert_eq!((total, ok, inexact, overflow), expected, "{model:?}");
}

#[test]
fn exact_from_str_exp_counts() {
  if tier().is_miri() {
    return;
  }
  count_exact_exp(
    F8E4M3,
    |b| f8e4m3::from_bits(b as u8),
    |x| u128::from(x.to_bits()),
    f8e4m3::exact_from_str,
    (126, 47, 78, 1),
  );
  count_exact_exp(
    F8E5M2,
    |b| f8e5m2::from_bits(b as u8),
    |x| u128::from(x.to_bits()),
    f8e5m2::exact_from_str,
    (123, 24, 98, 1),
  );
  count_exact_exp(
    F6E2M3,
    |b| f6e2m3::from_bits(b as u8),
    |x| u128::from(x.to_bits()),
    f6e2m3::exact_from_str,
    (31, 15, 16, 0),
  );
  count_exact_exp(
    F6E3M2,
    |b| f6e3m2::from_bits(b as u8),
    |x| u128::from(x.to_bits()),
    f6e3m2::exact_from_str,
    (31, 20, 11, 0),
  );
  count_exact_exp(
    F4E2M1,
    |b| f4e2m1::from_bits(b as u8),
    |x| u128::from(x.to_bits()),
    f4e2m1::exact_from_str,
    (7, 7, 0, 0),
  );
  if tier().is_full() {
    count_exact_exp(
      F16,
      |b| aliases::f16::from_bits(b as u16),
      |x| u128::from(x.to_bits()),
      aliases::f16::exact_from_str,
      (31_743, 6_073, 25_670, 0),
    );
    count_exact_exp(
      BF16,
      |b| bf16::from_bits(b as u16),
      |x| u128::from(x.to_bits()),
      bf16::exact_from_str,
      (32_639, 791, 31_847, 1),
    );
  }
}

/// Checks a table of `(text, [bits for each of MODES])` rows against the inherent parsing methods
/// and, when the exponent has at most 6 digits, also against the `exact` model.
#[inline(never)]
fn check_literal_rows<T>(
  model: Model,
  rows: &[(&str, [u128; 8])],
  parse_fn: fn(&str) -> Result<T, ParseFloatError>,
  round_fn: fn(&str, RoundingMode) -> Result<T, ParseFloatError>,
  to_bits: fn(&T) -> u128,
) where
  T: FromStr<Err = ParseFloatError>,
{
  let sign_bit = 1u128 << (model.bits() - 1);
  for &(text, expected) in rows {
    assert_eq!(
      parse_fn(text).map(|v| to_bits(&v)),
      Ok(expected[6]),
      "parse {model:?} {text}"
    );
    assert_eq!(
      <T as FromStr>::from_str(text).map(|v| to_bits(&v)),
      Ok(expected[6]),
      "FromStr {model:?} {text}"
    );
    for (idx, &mode) in MODES.iter().enumerate() {
      assert_eq!(
        round_fn(text, mode).map(|v| to_bits(&v)),
        Ok(expected[idx]),
        "round_from_str {model:?} {text} {mode:?}"
      );
    }

    // Cross-check the exact model on every row whose exponent has at most 6 digits.
    let short_exp = match text.split_once(['e', 'E']) {
      Some((_, e)) => {
        let digits = e.trim_start_matches(['+', '-']);
        digits.len() <= 6 && (!tier().is_miri() || digits.len() <= 2)
      }
      None => true,
    };
    if short_exp {
      let (neg, digits, power) = exact::number(text);
      if digits.sign() == Sign::NoSign {
        let zero = if neg { sign_bit } else { 0 };
        for &exp in &expected {
          assert_eq!(exp, zero, "model zero {model:?} {text}");
        }
      } else {
        let (k, step, half) = exact::place(&model, &digits, power);
        for (idx, &mode) in MODES.iter().enumerate() {
          let settled = exact::settle(model, neg, k.clone(), step, half, (k.clone(), half), mode);
          assert_eq!(
            settled.bits, expected[idx],
            "model {model:?} {text} {mode:?}"
          );
        }
      }
    }
  }
}

#[test]
fn literal_rows_and_errors() {
  const F16_ROWS: &[(&str, [u128; 8])] = &[
    (
      "0",
      [
        0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
      ],
    ),
    (
      "-0.0e5",
      [
        0x8000, 0x8000, 0x8000, 0x8000, 0x8000, 0x8000, 0x8000, 0x8000,
      ],
    ),
    (
      "1",
      [
        0x3c00, 0x3c00, 0x3c00, 0x3c00, 0x3c00, 0x3c00, 0x3c00, 0x3c00,
      ],
    ),
    (
      "+.5E+1",
      [
        0x4500, 0x4500, 0x4500, 0x4500, 0x4500, 0x4500, 0x4500, 0x4500,
      ],
    ),
    (
      "5.",
      [
        0x4500, 0x4500, 0x4500, 0x4500, 0x4500, 0x4500, 0x4500, 0x4500,
      ],
    ),
    (
      "0.1",
      [
        0x2e67, 0x2e66, 0x2e67, 0x2e66, 0x2e66, 0x2e66, 0x2e66, 0x2e67,
      ],
    ),
    (
      "-0.1",
      [
        0xae67, 0xae66, 0xae66, 0xae67, 0xae66, 0xae66, 0xae66, 0xae67,
      ],
    ),
    (
      "3.14159265358979323846264338327950288",
      [
        0x4249, 0x4248, 0x4249, 0x4248, 0x4248, 0x4248, 0x4248, 0x4249,
      ],
    ),
    (
      "2049",
      [
        0x6801, 0x6800, 0x6801, 0x6800, 0x6801, 0x6800, 0x6800, 0x6801,
      ],
    ),
    (
      "2049.00000000000000000000000000000000000000000001",
      [
        0x6801, 0x6800, 0x6801, 0x6800, 0x6801, 0x6801, 0x6801, 0x6801,
      ],
    ),
    (
      "2048.99999999999999999999999999999999999999999999",
      [
        0x6801, 0x6800, 0x6801, 0x6800, 0x6800, 0x6800, 0x6800, 0x6801,
      ],
    ),
    (
      "65504",
      [
        0x7bff, 0x7bff, 0x7bff, 0x7bff, 0x7bff, 0x7bff, 0x7bff, 0x7bff,
      ],
    ),
    (
      "65519.9999999999999999999999999999",
      [
        0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7bff, 0x7bff, 0x7bff, 0x7bff,
      ],
    ),
    (
      "65520",
      [
        0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7bff,
      ],
    ),
    (
      "-65520",
      [
        0xfc00, 0xfbff, 0xfbff, 0xfc00, 0xfc00, 0xfbff, 0xfc00, 0xfbff,
      ],
    ),
    (
      "1e10",
      [
        0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7c00, 0x7c00, 0x7bff,
      ],
    ),
    (
      "2.98023223876953125e-8",
      [
        0x0001, 0x0000, 0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0001,
      ],
    ),
    (
      "2.98023223876953125000000000000000000000001e-8",
      [
        0x0001, 0x0000, 0x0001, 0x0000, 0x0001, 0x0001, 0x0001, 0x0001,
      ],
    ),
    (
      "5.9604644775390625e-8",
      [
        0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
      ],
    ),
    (
      "1e-30",
      [
        0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0000, 0x0000, 0x0001,
      ],
    ),
    (
      "-1e-30",
      [
        0x8001, 0x8000, 0x8000, 0x8001, 0x8000, 0x8000, 0x8000, 0x8001,
      ],
    ),
    (
      "999.99999999999999999999999999999999",
      [
        0x63d0, 0x63cf, 0x63d0, 0x63cf, 0x63d0, 0x63d0, 0x63d0, 0x63cf,
      ],
    ),
    (
      "100000000000000000000000000000000000000000000e-44",
      [
        0x3c00, 0x3c00, 0x3c00, 0x3c00, 0x3c00, 0x3c00, 0x3c00, 0x3c00,
      ],
    ),
    (
      "0.00000000000000000000000000000000001e35",
      [
        0x3c00, 0x3c00, 0x3c00, 0x3c00, 0x3c00, 0x3c00, 0x3c00, 0x3c00,
      ],
    ),
  ];
  const BF16_ROWS: &[(&str, [u128; 8])] = &[
    (
      "0.1",
      [
        0x3dcd, 0x3dcc, 0x3dcd, 0x3dcc, 0x3dcd, 0x3dcd, 0x3dcd, 0x3dcd,
      ],
    ),
    (
      "257",
      [
        0x4381, 0x4380, 0x4381, 0x4380, 0x4381, 0x4380, 0x4380, 0x4381,
      ],
    ),
    (
      "3.4e38",
      [
        0x7f80, 0x7f7f, 0x7f80, 0x7f7f, 0x7f80, 0x7f80, 0x7f80, 0x7f7f,
      ],
    ),
    (
      "1e39",
      [
        0x7f80, 0x7f7f, 0x7f80, 0x7f7f, 0x7f80, 0x7f80, 0x7f80, 0x7f7f,
      ],
    ),
    (
      "9e-41",
      [
        0x0001, 0x0000, 0x0001, 0x0000, 0x0001, 0x0001, 0x0001, 0x0001,
      ],
    ),
    (
      "4.59e-41",
      [
        0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0000, 0x0000, 0x0001,
      ],
    ),
    (
      "1e-45",
      [
        0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0000, 0x0000, 0x0001,
      ],
    ),
  ];
  const F8E4M3_ROWS: &[(&str, [u128; 8])] = &[
    ("464", [0x7f, 0x7e, 0x7f, 0x7e, 0x7f, 0x7e, 0x7e, 0x7e]),
    (
      "464.00000000000000000000000000001",
      [0x7f, 0x7e, 0x7f, 0x7e, 0x7f, 0x7f, 0x7f, 0x7e],
    ),
    ("465", [0x7f, 0x7e, 0x7f, 0x7e, 0x7f, 0x7f, 0x7f, 0x7e]),
    ("-1e5", [0xff, 0xfe, 0xfe, 0xff, 0xff, 0xff, 0xff, 0xfe]),
    ("0.001", [0x01, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x01]),
    (
      "0.0009765625",
      [0x01, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x01],
    ),
  ];
  const F8E5M2_ROWS: &[(&str, [u128; 8])] = &[
    ("61440", [0x7c, 0x7b, 0x7c, 0x7b, 0x7c, 0x7b, 0x7c, 0x7b]),
    (
      "61439.999999999999999999999999",
      [0x7c, 0x7b, 0x7c, 0x7b, 0x7b, 0x7b, 0x7b, 0x7b],
    ),
    ("1e6", [0x7c, 0x7b, 0x7c, 0x7b, 0x7c, 0x7c, 0x7c, 0x7b]),
    ("0.09", [0x2e, 0x2d, 0x2e, 0x2d, 0x2e, 0x2e, 0x2e, 0x2d]),
  ];
  const F6E2M3_ROWS: &[(&str, [u128; 8])] = &[
    ("7.5", [0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f]),
    ("7.75", [0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f]),
    ("-8", [0x3f, 0x3f, 0x3f, 0x3f, 0x3f, 0x3f, 0x3f, 0x3f]),
    ("1e100", [0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f]),
    ("0.0625", [0x01, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x01]),
    ("0.3", [0x03, 0x02, 0x03, 0x02, 0x02, 0x02, 0x02, 0x03]),
  ];
  const F6E3M2_ROWS: &[(&str, [u128; 8])] = &[
    ("30", [0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f]),
    ("0.03", [0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x01]),
  ];
  const F4E2M1_ROWS: &[(&str, [u128; 8])] = &[
    ("2.5", [0x5, 0x4, 0x5, 0x4, 0x5, 0x4, 0x4, 0x5]),
    ("0.25", [0x1, 0x0, 0x1, 0x0, 0x1, 0x0, 0x0, 0x1]),
    ("-7", [0xf, 0xf, 0xf, 0xf, 0xf, 0xf, 0xf, 0xf]),
  ];
  const F80_ROWS: &[(&str, [u128; 8])] = &[
    (
      "0.1",
      [
        0x3ffb_cccc_cccc_cccc_cccd,
        0x3ffb_cccc_cccc_cccc_cccc,
        0x3ffb_cccc_cccc_cccc_cccd,
        0x3ffb_cccc_cccc_cccc_cccc,
        0x3ffb_cccc_cccc_cccc_cccd,
        0x3ffb_cccc_cccc_cccc_cccd,
        0x3ffb_cccc_cccc_cccc_cccd,
        0x3ffb_cccc_cccc_cccc_cccd,
      ],
    ),
    (
      "1.0000000000000000000542101086242752217003726400434970855712890625",
      [
        0x3fff_8000_0000_0000_0001,
        0x3fff_8000_0000_0000_0000,
        0x3fff_8000_0000_0000_0001,
        0x3fff_8000_0000_0000_0000,
        0x3fff_8000_0000_0000_0001,
        0x3fff_8000_0000_0000_0000,
        0x3fff_8000_0000_0000_0000,
        0x3fff_8000_0000_0000_0001,
      ],
    ),
    (
      "1.000000000000000000054210108624275221700372640043497085571289062500000000000000000000000000000000000000001",
      [
        0x3fff_8000_0000_0000_0001,
        0x3fff_8000_0000_0000_0000,
        0x3fff_8000_0000_0000_0001,
        0x3fff_8000_0000_0000_0000,
        0x3fff_8000_0000_0000_0001,
        0x3fff_8000_0000_0000_0001,
        0x3fff_8000_0000_0000_0001,
        0x3fff_8000_0000_0000_0001,
      ],
    ),
    (
      "4e-4951",
      [
        0x0000_0000_0000_0000_0002,
        0x0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0002,
        0x0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0001,
      ],
    ),
    (
      "1.82e-4951",
      [
        0x0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0001,
      ],
    ),
    (
      "1e-4951",
      [
        0x0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0001,
      ],
    ),
    (
      "1.9e4932",
      [
        0x7fff_8000_0000_0000_0000,
        0x7ffe_ffff_ffff_ffff_ffff,
        0x7fff_8000_0000_0000_0000,
        0x7ffe_ffff_ffff_ffff_ffff,
        0x7fff_8000_0000_0000_0000,
        0x7fff_8000_0000_0000_0000,
        0x7fff_8000_0000_0000_0000,
        0x7ffe_ffff_ffff_ffff_ffff,
      ],
    ),
    (
      "1.1897e4932",
      [
        0x7ffe_fffe_43dc_caa3_3c19,
        0x7ffe_fffe_43dc_caa3_3c18,
        0x7ffe_fffe_43dc_caa3_3c19,
        0x7ffe_fffe_43dc_caa3_3c18,
        0x7ffe_fffe_43dc_caa3_3c18,
        0x7ffe_fffe_43dc_caa3_3c18,
        0x7ffe_fffe_43dc_caa3_3c18,
        0x7ffe_fffe_43dc_caa3_3c19,
      ],
    ),
    (
      "-1e5000",
      [
        0xffff_8000_0000_0000_0000,
        0xfffe_ffff_ffff_ffff_ffff,
        0xfffe_ffff_ffff_ffff_ffff,
        0xffff_8000_0000_0000_0000,
        0xffff_8000_0000_0000_0000,
        0xffff_8000_0000_0000_0000,
        0xffff_8000_0000_0000_0000,
        0xfffe_ffff_ffff_ffff_ffff,
      ],
    ),
    (
      "1.822599765941237301264202966809709908199e-4951",
      [
        0x0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0001,
      ],
    ),
    (
      "1.822599765941237301264202966809709908200e-4951",
      [
        0x0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0001,
      ],
    ),
  ];
  const F128_ROWS: &[(&str, [u128; 8])] = &[
    (
      "0.1",
      [
        0x3ffb_9999_9999_9999_9999_9999_9999_999a,
        0x3ffb_9999_9999_9999_9999_9999_9999_9999,
        0x3ffb_9999_9999_9999_9999_9999_9999_999a,
        0x3ffb_9999_9999_9999_9999_9999_9999_9999,
        0x3ffb_9999_9999_9999_9999_9999_9999_999a,
        0x3ffb_9999_9999_9999_9999_9999_9999_999a,
        0x3ffb_9999_9999_9999_9999_9999_9999_999a,
        0x3ffb_9999_9999_9999_9999_9999_9999_9999,
      ],
    ),
    (
      "1.00000000000000000000000000000000009629649721936179265279889712924636592690508241076940976199693977832794189453125",
      [
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
        0x3fff_0000_0000_0000_0000_0000_0000_0000,
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
        0x3fff_0000_0000_0000_0000_0000_0000_0000,
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
        0x3fff_0000_0000_0000_0000_0000_0000_0000,
        0x3fff_0000_0000_0000_0000_0000_0000_0000,
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
      ],
    ),
    (
      "1.0000000000000000000000000000000000962964972193617926527988971292463659269050824107694097619969397783279418945312500000000000000000000000000000000000000001",
      [
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
        0x3fff_0000_0000_0000_0000_0000_0000_0000,
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
        0x3fff_0000_0000_0000_0000_0000_0000_0000,
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
      ],
    ),
    (
      "0.333333333333333333333333333333333333333333333333",
      [
        0x3ffd_5555_5555_5555_5555_5555_5555_5556,
        0x3ffd_5555_5555_5555_5555_5555_5555_5555,
        0x3ffd_5555_5555_5555_5555_5555_5555_5556,
        0x3ffd_5555_5555_5555_5555_5555_5555_5555,
        0x3ffd_5555_5555_5555_5555_5555_5555_5555,
        0x3ffd_5555_5555_5555_5555_5555_5555_5555,
        0x3ffd_5555_5555_5555_5555_5555_5555_5555,
        0x3ffd_5555_5555_5555_5555_5555_5555_5555,
      ],
    ),
    (
      "1e4932",
      [
        0x7ffe_ae59_6552_b8fd_ed99_d037_e3d0_4b75,
        0x7ffe_ae59_6552_b8fd_ed99_d037_e3d0_4b74,
        0x7ffe_ae59_6552_b8fd_ed99_d037_e3d0_4b75,
        0x7ffe_ae59_6552_b8fd_ed99_d037_e3d0_4b74,
        0x7ffe_ae59_6552_b8fd_ed99_d037_e3d0_4b75,
        0x7ffe_ae59_6552_b8fd_ed99_d037_e3d0_4b75,
        0x7ffe_ae59_6552_b8fd_ed99_d037_e3d0_4b75,
        0x7ffe_ae59_6552_b8fd_ed99_d037_e3d0_4b75,
      ],
    ),
    (
      "1.2e4932",
      [
        0x7fff_0000_0000_0000_0000_0000_0000_0000,
        0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        0x7fff_0000_0000_0000_0000_0000_0000_0000,
        0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        0x7fff_0000_0000_0000_0000_0000_0000_0000,
        0x7fff_0000_0000_0000_0000_0000_0000_0000,
        0x7fff_0000_0000_0000_0000_0000_0000_0000,
        0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      ],
    ),
    (
      "6e-4966",
      [
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
      ],
    ),
    (
      "3.3e-4966",
      [
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
      ],
    ),
    (
      "3.2e-4966",
      [
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
      ],
    ),
    (
      "1e-4966",
      [
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
      ],
    ),
    (
      "1e99999999999999999999",
      [
        0x7fff_0000_0000_0000_0000_0000_0000_0000,
        0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        0x7fff_0000_0000_0000_0000_0000_0000_0000,
        0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        0x7fff_0000_0000_0000_0000_0000_0000_0000,
        0x7fff_0000_0000_0000_0000_0000_0000_0000,
        0x7fff_0000_0000_0000_0000_0000_0000_0000,
        0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      ],
    ),
    (
      "1e-99999999999999999999",
      [
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
      ],
    ),
    (
      "3.237587559719012555462219479113823276249e-4966",
      [
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
      ],
    ),
    (
      "3.237587559719012555462219479113823276250e-4966",
      [
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
      ],
    ),
    (
      "823e91",
      [
        0x4136_f905_e2b0_43ae_1e88_ab01_a80c_fd65,
        0x4136_f905_e2b0_43ae_1e88_ab01_a80c_fd64,
        0x4136_f905_e2b0_43ae_1e88_ab01_a80c_fd65,
        0x4136_f905_e2b0_43ae_1e88_ab01_a80c_fd64,
        0x4136_f905_e2b0_43ae_1e88_ab01_a80c_fd65,
        0x4136_f905_e2b0_43ae_1e88_ab01_a80c_fd65,
        0x4136_f905_e2b0_43ae_1e88_ab01_a80c_fd65,
        0x4136_f905_e2b0_43ae_1e88_ab01_a80c_fd65,
      ],
    ),
    (
      "1503e73",
      [
        0x40fc_09d5_6da3_9628_7fe2_fec9_38cf_6f71,
        0x40fc_09d5_6da3_9628_7fe2_fec9_38cf_6f70,
        0x40fc_09d5_6da3_9628_7fe2_fec9_38cf_6f71,
        0x40fc_09d5_6da3_9628_7fe2_fec9_38cf_6f70,
        0x40fc_09d5_6da3_9628_7fe2_fec9_38cf_6f71,
        0x40fc_09d5_6da3_9628_7fe2_fec9_38cf_6f71,
        0x40fc_09d5_6da3_9628_7fe2_fec9_38cf_6f71,
        0x40fc_09d5_6da3_9628_7fe2_fec9_38cf_6f71,
      ],
    ),
    (
      "2603e-13",
      [
        0x3fdf_1e33_efba_62f7_f963_9978_31ca_7d41,
        0x3fdf_1e33_efba_62f7_f963_9978_31ca_7d40,
        0x3fdf_1e33_efba_62f7_f963_9978_31ca_7d41,
        0x3fdf_1e33_efba_62f7_f963_9978_31ca_7d40,
        0x3fdf_1e33_efba_62f7_f963_9978_31ca_7d41,
        0x3fdf_1e33_efba_62f7_f963_9978_31ca_7d41,
        0x3fdf_1e33_efba_62f7_f963_9978_31ca_7d41,
        0x3fdf_1e33_efba_62f7_f963_9978_31ca_7d41,
      ],
    ),
    (
      "2833e-55",
      [
        0x3f53_b227_eebf_0464_040f_af2b_c0d8_edef,
        0x3f53_b227_eebf_0464_040f_af2b_c0d8_edee,
        0x3f53_b227_eebf_0464_040f_af2b_c0d8_edef,
        0x3f53_b227_eebf_0464_040f_af2b_c0d8_edee,
        0x3f53_b227_eebf_0464_040f_af2b_c0d8_edef,
        0x3f53_b227_eebf_0464_040f_af2b_c0d8_edef,
        0x3f53_b227_eebf_0464_040f_af2b_c0d8_edef,
        0x3f53_b227_eebf_0464_040f_af2b_c0d8_edef,
      ],
    ),
    (
      "191e-44",
      [
        0x3f74_54c1_6104_b6ec_8212_47fb_7687_97cc,
        0x3f74_54c1_6104_b6ec_8212_47fb_7687_97cb,
        0x3f74_54c1_6104_b6ec_8212_47fb_7687_97cc,
        0x3f74_54c1_6104_b6ec_8212_47fb_7687_97cb,
        0x3f74_54c1_6104_b6ec_8212_47fb_7687_97cb,
        0x3f74_54c1_6104_b6ec_8212_47fb_7687_97cb,
        0x3f74_54c1_6104_b6ec_8212_47fb_7687_97cb,
        0x3f74_54c1_6104_b6ec_8212_47fb_7687_97cb,
      ],
    ),
  ];

  check_literal_rows(
    F16,
    F16_ROWS,
    aliases::f16::parse,
    aliases::f16::round_from_str,
    |x| u128::from(x.to_bits()),
  );
  check_literal_rows(BF16, BF16_ROWS, bf16::parse, bf16::round_from_str, |x| {
    u128::from(x.to_bits())
  });
  check_literal_rows(
    F8E4M3,
    F8E4M3_ROWS,
    f8e4m3::parse,
    f8e4m3::round_from_str,
    |x| u128::from(x.to_bits()),
  );
  check_literal_rows(
    F8E5M2,
    F8E5M2_ROWS,
    f8e5m2::parse,
    f8e5m2::round_from_str,
    |x| u128::from(x.to_bits()),
  );
  check_literal_rows(
    F6E2M3,
    F6E2M3_ROWS,
    f6e2m3::parse,
    f6e2m3::round_from_str,
    |x| u128::from(x.to_bits()),
  );
  check_literal_rows(
    F6E3M2,
    F6E3M2_ROWS,
    f6e3m2::parse,
    f6e3m2::round_from_str,
    |x| u128::from(x.to_bits()),
  );
  check_literal_rows(
    F4E2M1,
    F4E2M1_ROWS,
    f4e2m1::parse,
    f4e2m1::round_from_str,
    |x| u128::from(x.to_bits()),
  );
  check_literal_rows(F80, F80_ROWS, f80::parse, f80::round_from_str, f80::to_bits);
  check_literal_rows(
    F128,
    F128_ROWS,
    aliases::f128::parse,
    aliases::f128::round_from_str,
    aliases::f128::to_bits,
  );

  // Built long texts.
  let mut s_above = String::from("65520.");
  for _ in 0..1_000 {
    s_above.push('0');
  }
  s_above.push('1');
  let mut s_below = String::from("65519.");
  for _ in 0..1_000 {
    s_below.push('9');
  }
  let mut s_f128_above = String::from(
    "1.00000000000000000000000000000000009629649721936179265279889712924636592690508241076940976199693977832794189453125",
  );
  for _ in 0..20_000 {
    s_f128_above.push('0');
  }
  s_f128_above.push('1');

  let f16_long = [
    (
      s_above.as_str(),
      [
        0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7c00, 0x7c00, 0x7bff,
      ],
    ),
    (
      s_below.as_str(),
      [
        0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7bff, 0x7bff, 0x7bff, 0x7bff,
      ],
    ),
  ];
  for (text, expected) in f16_long {
    for (idx, &mode) in MODES.iter().enumerate() {
      assert_eq!(
        aliases::f16::round_from_str(text, mode).map(|x| u128::from(x.to_bits())),
        Ok(expected[idx]),
        "long f16 {mode:?}"
      );
    }
  }
  let f128_long_expected = [
    0x3fff_0000_0000_0000_0000_0000_0000_0001u128,
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0x3fff_0000_0000_0000_0000_0000_0000_0001,
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0x3fff_0000_0000_0000_0000_0000_0000_0001,
    0x3fff_0000_0000_0000_0000_0000_0000_0001,
    0x3fff_0000_0000_0000_0000_0000_0000_0001,
    0x3fff_0000_0000_0000_0000_0000_0000_0001,
  ];
  for (idx, &mode) in MODES.iter().enumerate() {
    assert_eq!(
      aliases::f128::round_from_str(&s_f128_above, mode).map(|x| x.to_bits()),
      Ok(f128_long_expected[idx]),
      "long f128 {mode:?}"
    );
  }
  if !tier().is_miri() {
    let mut s_frac_one = String::with_capacity(70_010);
    s_frac_one.push_str("0.");
    for _ in 0..70_000 {
      s_frac_one.push('0');
    }
    s_frac_one.push_str("1e70001");

    let mut s_int_one = String::with_capacity(70_010);
    s_int_one.push('1');
    for _ in 0..70_000 {
      s_int_one.push('0');
    }
    s_int_one.push_str("e-70000");

    for text in [s_frac_one.as_str(), s_int_one.as_str()] {
      for &mode in &MODES {
        assert_eq!(
          aliases::f16::round_from_str(text, mode).map(|x| x.to_bits()),
          Ok(0x3c00),
          "70000-zero f16 {mode:?}"
        );
      }
    }
  }

  // Error table across `parse`, `checked_from_str(..., HalfEven)` and `exact_from_str`.
  let empty = Err(ParseFloatError::new(ParseFloatErrorKind::Empty));
  let invalid = Err(ParseFloatError::new(ParseFloatErrorKind::Invalid));
  let unrep = Err(ParseFloatError::new(ParseFloatErrorKind::Unrepresentable));
  let ovf = Err(ParseFloatError::new(ParseFloatErrorKind::Overflow));
  let inexact = Err(ParseFloatError::new(ParseFloatErrorKind::Inexact));

  macro_rules! check_err_row {
    ($ty:ty, $text:literal, $p:expr, $c:expr, $e:expr) => {
      assert_eq!(<$ty>::parse($text).map(|v| u128::from(v.to_bits())), $p);
      assert_eq!(
        <$ty>::checked_from_str($text, RoundingMode::HalfEven).map(|v| u128::from(v.to_bits())),
        $c
      );
      assert_eq!(
        <$ty>::exact_from_str($text).map(|v| u128::from(v.to_bits())),
        $e
      );
    };
  }

  check_err_row!(aliases::f16, "", empty, empty, empty);
  check_err_row!(aliases::f16, "-", invalid, invalid, invalid);
  check_err_row!(aliases::f16, "1_0", invalid, invalid, invalid);
  check_err_row!(aliases::f16, "65519", Ok(0x7bff), Ok(0x7bff), ovf);
  check_err_row!(aliases::f16, "65520", Ok(0x7c00), ovf, ovf);
  check_err_row!(aliases::f16, "0.1", Ok(0x2e66), Ok(0x2e66), inexact);
  check_err_row!(
    aliases::f16,
    "0.0999755859375",
    Ok(0x2e66),
    Ok(0x2e66),
    Ok(0x2e66)
  );
  check_err_row!(aliases::f16, "1e-30", Ok(0x0000), Ok(0x0000), inexact);
  check_err_row!(aliases::f16, "-inf", Ok(0xfc00), Ok(0xfc00), Ok(0xfc00));
  check_err_row!(aliases::f16, "-NaN", Ok(0xfe00), Ok(0xfe00), Ok(0xfe00));
  check_err_row!(f8e4m3, "inf", unrep, unrep, unrep);
  check_err_row!(f8e4m3, "-nan", Ok(0xff), Ok(0xff), Ok(0xff));
  check_err_row!(f8e4m3, "450", Ok(0x7e), Ok(0x7e), ovf);
  check_err_row!(f8e4m3, "1e3", Ok(0x7f), ovf, ovf);
  check_err_row!(f6e2m3, "infinity", unrep, unrep, unrep);
  check_err_row!(f4e2m1, "nan", unrep, unrep, unrep);
  check_err_row!(f6e2m3, "7.6", Ok(0x1f), Ok(0x1f), ovf);
  check_err_row!(f6e2m3, "8", Ok(0x1f), ovf, ovf);

  for mode in MODES {
    assert_eq!(
      aliases::f16::saturating_from_str("inf", mode).map(|x| x.to_bits()),
      Ok(0x7bff),
      "f16 saturating inf {mode:?}"
    );
    assert_eq!(
      f8e4m3::saturating_from_str("1e3", mode).map(|x| x.to_bits()),
      Ok(0x7e),
      "f8e4m3 saturating 1e3 {mode:?}"
    );
  }
}

const CONST_F16_TENTH: Result<aliases::f16, ParseFloatError> = aliases::f16::parse("0.1");
const CONST_F128_LO: Result<aliases::f128, ParseFloatError> = aliases::f128::round_from_str(
  "3.237587559719012555462219479113823276249e-4966",
  RoundingMode::HalfUp,
);
const CONST_F128_HI: Result<aliases::f128, ParseFloatError> = aliases::f128::round_from_str(
  "3.237587559719012555462219479113823276250e-4966",
  RoundingMode::HalfUp,
);
const CONST_E4M3_OVERFLOW: Result<f8e4m3, ParseFloatError> = f8e4m3::exact_from_str("450");

#[test]
fn const_eval_parsing() {
  assert_eq!(CONST_F16_TENTH.unwrap().to_bits(), 0x2e66);
  assert_eq!(CONST_F128_LO.unwrap().to_bits(), 0);
  assert_eq!(CONST_F128_HI.unwrap().to_bits(), 1);
  assert_eq!(
    CONST_E4M3_OVERFLOW.unwrap_err().kind(),
    ParseFloatErrorKind::Overflow
  );
}

const STORAGE_TEXTS: [&str; 16] = [
  "",
  "-",
  "0",
  "-0.0",
  "1",
  "0.1",
  "-0.1",
  "2.5",
  "65520",
  "1e100",
  "-1e100",
  "1e-100",
  "inf",
  "-infinity",
  "nan",
  "-NaN",
];

struct ParseOps<E, M, C, R> {
  to_bits: fn(&Float<E, M, C, R>) -> R,
  parse: fn(&str) -> Result<Float<E, M, C, R>, ParseFloatError>,
  round_from_str: fn(&str, RoundingMode) -> Result<Float<E, M, C, R>, ParseFloatError>,
  saturating_from_str: fn(&str, RoundingMode) -> Result<Float<E, M, C, R>, ParseFloatError>,
  checked_from_str: fn(&str, RoundingMode) -> Result<Float<E, M, C, R>, ParseFloatError>,
  exact_from_str: fn(&str) -> Result<Float<E, M, C, R>, ParseFloatError>,
}

macro_rules! parse_ops_for {
  ($ty:ty) => {
    ParseOps {
      to_bits: <$ty>::to_bits,
      parse: <$ty>::parse,
      round_from_str: <$ty>::round_from_str,
      saturating_from_str: <$ty>::saturating_from_str,
      checked_from_str: <$ty>::checked_from_str,
      exact_from_str: <$ty>::exact_from_str,
    }
  };
}

#[inline(never)]
fn check_storage_parse<E, M, C, R, D>(alt: &ParseOps<E, M, C, R>, def: &ParseOps<E, M, C, D>)
where
  (E, M, C): FloatLayout<R> + FloatLayout<D>,
  R: StoragePattern,
  D: StoragePattern,
{
  let bits_of =
    |res: Result<Float<E, M, C, R>, ParseFloatError>| res.map(|x| (alt.to_bits)(&x).to_u128());
  let def_bits_of =
    |res: Result<Float<E, M, C, D>, ParseFloatError>| res.map(|x| (def.to_bits)(&x).to_u128());

  fn check_trait<T, E, M, C, R>(alt: &ParseOps<E, M, C, R>)
  where
    T: BinaryFloat<Repr = R>,
    (E, M, C): FloatLayout<R>,
    R: StoragePattern,
  {
    let t_bits = |res: Result<T, ParseFloatError>| res.map(|x| x.to_bits().to_u128());
    let inh_bits =
      |res: Result<Float<E, M, C, R>, ParseFloatError>| res.map(|x| (alt.to_bits)(&x).to_u128());
    for text in STORAGE_TEXTS {
      assert_eq!(
        t_bits(T::parse(text)),
        inh_bits((alt.parse)(text)),
        "BinaryFloat::parse {text:?}"
      );
      assert_eq!(
        t_bits(T::exact_from_str(text)),
        inh_bits((alt.exact_from_str)(text)),
        "BinaryFloat::exact_from_str {text:?}"
      );
      for mode in MODES {
        assert_eq!(
          t_bits(T::round_from_str(text, mode)),
          inh_bits((alt.round_from_str)(text, mode)),
          "BinaryFloat::round_from_str {text:?} {mode:?}"
        );
        assert_eq!(
          t_bits(T::saturating_from_str(text, mode)),
          inh_bits((alt.saturating_from_str)(text, mode)),
          "BinaryFloat::saturating_from_str {text:?} {mode:?}"
        );
        assert_eq!(
          t_bits(T::checked_from_str(text, mode)),
          inh_bits((alt.checked_from_str)(text, mode)),
          "BinaryFloat::checked_from_str {text:?} {mode:?}"
        );
      }
    }
  }

  for text in STORAGE_TEXTS {
    let exp_p = def_bits_of((def.parse)(text));
    assert_eq!(bits_of((alt.parse)(text)), exp_p, "parse {text:?}");
    assert_eq!(bits_of(FromStr::from_str(text)), exp_p, "FromStr {text:?}");
    assert_eq!(
      bits_of((alt.exact_from_str)(text)),
      def_bits_of((def.exact_from_str)(text)),
      "exact_from_str {text:?}"
    );
    for mode in MODES {
      assert_eq!(
        bits_of((alt.round_from_str)(text, mode)),
        def_bits_of((def.round_from_str)(text, mode)),
        "round_from_str {text:?} {mode:?}"
      );
      assert_eq!(
        bits_of((alt.saturating_from_str)(text, mode)),
        def_bits_of((def.saturating_from_str)(text, mode)),
        "saturating_from_str {text:?} {mode:?}"
      );
      assert_eq!(
        bits_of((alt.checked_from_str)(text, mode)),
        def_bits_of((def.checked_from_str)(text, mode)),
        "checked_from_str {text:?} {mode:?}"
      );
    }
  }
  check_trait::<Float<E, M, C, R>, E, M, C, R>(alt);
}

macro_rules! check_storage {
  ($fn_name:ident, $e:ty, $m:ty, $c:ty, $r:ty, $def:ty) => {{
    #[inline(never)]
    fn $fn_name() {
      let alt = parse_ops_for!(Float<$e, $m, $c, $r>);
      let def = parse_ops_for!($def);
      check_storage_parse(&alt, &def);
    }
    $fn_name();
  }};
}

#[test]
fn storages_parse_parity() {
  check_storage!(f16_u16, U5, U10, Ieee, u16, aliases::f16);
  check_storage!(f16_u32, U5, U10, Ieee, u32, aliases::f16);
  check_storage!(f16_u128, U5, U10, Ieee, u128, aliases::f16);
  check_storage!(f16_u8_2, U5, U10, Ieee, [u8; 2], aliases::f16);
  check_storage!(f16_u8_3, U5, U10, Ieee, [u8; 3], aliases::f16);
  check_storage!(f16_u16_1, U5, U10, Ieee, [u16; 1], aliases::f16);
  check_storage!(f16_u64_1, U5, U10, Ieee, [u64; 1], aliases::f16);
  check_storage!(f16_u128_1, U5, U10, Ieee, [u128; 1], aliases::f16);

  check_storage!(bf16_u16, U8, U7, Ieee, u16, bf16);
  check_storage!(bf16_u32, U8, U7, Ieee, u32, bf16);
  check_storage!(bf16_u8_2, U8, U7, Ieee, [u8; 2], bf16);
  check_storage!(bf16_u8_3, U8, U7, Ieee, [u8; 3], bf16);
  check_storage!(bf16_u16_1, U8, U7, Ieee, [u16; 1], bf16);
  check_storage!(bf16_u64_1, U8, U7, Ieee, [u64; 1], bf16);
  check_storage!(bf16_u128_1, U8, U7, Ieee, [u128; 1], bf16);

  check_storage!(e4m3_u8, U4, U3, NanOnly, u8, f8e4m3);
  check_storage!(e4m3_u32, U4, U3, NanOnly, u32, f8e4m3);
  check_storage!(e4m3_u8_1, U4, U3, NanOnly, [u8; 1], f8e4m3);
  check_storage!(e4m3_u8_2, U4, U3, NanOnly, [u8; 2], f8e4m3);
  check_storage!(e4m3_u16_1, U4, U3, NanOnly, [u16; 1], f8e4m3);
  check_storage!(e4m3_u64_1, U4, U3, NanOnly, [u64; 1], f8e4m3);
  check_storage!(e4m3_u128_1, U4, U3, NanOnly, [u128; 1], f8e4m3);

  check_storage!(e5m2_u8, U5, U2, Ieee, u8, f8e5m2);
  check_storage!(e5m2_u32, U5, U2, Ieee, u32, f8e5m2);
  check_storage!(e5m2_u8_1, U5, U2, Ieee, [u8; 1], f8e5m2);
  check_storage!(e5m2_u8_2, U5, U2, Ieee, [u8; 2], f8e5m2);
  check_storage!(e5m2_u16_1, U5, U2, Ieee, [u16; 1], f8e5m2);
  check_storage!(e5m2_u64_1, U5, U2, Ieee, [u64; 1], f8e5m2);
  check_storage!(e5m2_u128_1, U5, U2, Ieee, [u128; 1], f8e5m2);

  check_storage!(e2m3_u8, U2, U3, FiniteOnly, u8, f6e2m3);
  check_storage!(e2m3_u32, U2, U3, FiniteOnly, u32, f6e2m3);
  check_storage!(e2m3_u8_1, U2, U3, FiniteOnly, [u8; 1], f6e2m3);
  check_storage!(e2m3_u8_2, U2, U3, FiniteOnly, [u8; 2], f6e2m3);
  check_storage!(e2m3_u16_1, U2, U3, FiniteOnly, [u16; 1], f6e2m3);
  check_storage!(e2m3_u64_1, U2, U3, FiniteOnly, [u64; 1], f6e2m3);
  check_storage!(e2m3_u128_1, U2, U3, FiniteOnly, [u128; 1], f6e2m3);

  check_storage!(e3m2_u8, U3, U2, FiniteOnly, u8, f6e3m2);
  check_storage!(e3m2_u32, U3, U2, FiniteOnly, u32, f6e3m2);
  check_storage!(e3m2_u8_1, U3, U2, FiniteOnly, [u8; 1], f6e3m2);
  check_storage!(e3m2_u8_2, U3, U2, FiniteOnly, [u8; 2], f6e3m2);
  check_storage!(e3m2_u16_1, U3, U2, FiniteOnly, [u16; 1], f6e3m2);
  check_storage!(e3m2_u64_1, U3, U2, FiniteOnly, [u64; 1], f6e3m2);
  check_storage!(e3m2_u128_1, U3, U2, FiniteOnly, [u128; 1], f6e3m2);

  check_storage!(e2m1_u8, U2, U1, FiniteOnly, u8, f4e2m1);
  check_storage!(e2m1_u32, U2, U1, FiniteOnly, u32, f4e2m1);
  check_storage!(e2m1_u8_1, U2, U1, FiniteOnly, [u8; 1], f4e2m1);
  check_storage!(e2m1_u8_2, U2, U1, FiniteOnly, [u8; 2], f4e2m1);
  check_storage!(e2m1_u16_1, U2, U1, FiniteOnly, [u16; 1], f4e2m1);
  check_storage!(e2m1_u64_1, U2, U1, FiniteOnly, [u64; 1], f4e2m1);
  check_storage!(e2m1_u128_1, U2, U1, FiniteOnly, [u128; 1], f4e2m1);

  check_storage!(f80_u128, U15, U64, X87, u128, f80);
  check_storage!(f80_u8_10, U15, U64, X87, [u8; 10], f80);
  check_storage!(f80_u16_5, U15, U64, X87, [u16; 5], f80);
  check_storage!(f80_u32_3, U15, U64, X87, [u32; 3], f80);
  check_storage!(f80_u64_2, U15, U64, X87, [u64; 2], f80);
  check_storage!(f80_u128_1, U15, U64, X87, [u128; 1], f80);
  check_storage!(f80_u64_3, U15, U64, X87, [u64; 3], f80);

  check_storage!(f128_u128, U15, U112, Ieee, u128, aliases::f128);
  check_storage!(f128_u8_16, U15, U112, Ieee, [u8; 16], aliases::f128);
  check_storage!(f128_u16_8, U15, U112, Ieee, [u16; 8], aliases::f128);
  check_storage!(f128_u32_4, U15, U112, Ieee, [u32; 4], aliases::f128);
  check_storage!(f128_u64_2, U15, U112, Ieee, [u64; 2], aliases::f128);
  check_storage!(f128_u128_1, U15, U112, Ieee, [u128; 1], aliases::f128);
  check_storage!(f128_u64_3, U15, U112, Ieee, [u64; 3], aliases::f128);
}

#[test]
fn binary_float_native_parse() {
  const EXTRA: [&str; 8] = [
    "0.5",
    "1e39",
    "1e-46",
    "3.4028235e38",
    "1e309",
    "1e-325",
    "1.7976931348623157e308",
    "1_0",
  ];
  for &text in STORAGE_TEXTS.iter().chain(EXTRA.iter()) {
    assert_eq!(
      <f32 as BinaryFloat>::parse(text).map(|v| u128::from(v.to_bits())),
      parse::rounded::<Binary32>(text, RoundingMode::HalfEven),
      "f32 BinaryFloat::parse {text:?}"
    );
    assert_eq!(
      <f32 as BinaryFloat>::exact_from_str(text).map(|v| u128::from(v.to_bits())),
      parse::exact::<Binary32>(text),
      "f32 BinaryFloat::exact_from_str {text:?}"
    );
    assert_eq!(
      <f64 as BinaryFloat>::parse(text).map(|v| u128::from(v.to_bits())),
      parse::rounded::<Binary64>(text, RoundingMode::HalfEven),
      "f64 BinaryFloat::parse {text:?}"
    );
    assert_eq!(
      <f64 as BinaryFloat>::exact_from_str(text).map(|v| u128::from(v.to_bits())),
      parse::exact::<Binary64>(text),
      "f64 BinaryFloat::exact_from_str {text:?}"
    );
    for mode in MODES {
      assert_eq!(
        <f32 as BinaryFloat>::round_from_str(text, mode).map(|v| u128::from(v.to_bits())),
        parse::rounded::<Binary32>(text, mode),
        "f32 round_from_str {text:?} {mode:?}"
      );
      assert_eq!(
        <f32 as BinaryFloat>::saturating_from_str(text, mode).map(|v| u128::from(v.to_bits())),
        parse::saturating::<Binary32>(text, mode),
        "f32 saturating_from_str {text:?} {mode:?}"
      );
      assert_eq!(
        <f32 as BinaryFloat>::checked_from_str(text, mode).map(|v| u128::from(v.to_bits())),
        parse::checked::<Binary32>(text, mode),
        "f32 checked_from_str {text:?} {mode:?}"
      );
      assert_eq!(
        <f64 as BinaryFloat>::round_from_str(text, mode).map(|v| u128::from(v.to_bits())),
        parse::rounded::<Binary64>(text, mode),
        "f64 round_from_str {text:?} {mode:?}"
      );
      assert_eq!(
        <f64 as BinaryFloat>::saturating_from_str(text, mode).map(|v| u128::from(v.to_bits())),
        parse::saturating::<Binary64>(text, mode),
        "f64 saturating_from_str {text:?} {mode:?}"
      );
      assert_eq!(
        <f64 as BinaryFloat>::checked_from_str(text, mode).map(|v| u128::from(v.to_bits())),
        parse::checked::<Binary64>(text, mode),
        "f64 checked_from_str {text:?} {mode:?}"
      );
    }
  }
}

#[test]
fn parse_float_error_contract() {
  fn assert_error<E: core::error::Error>(_: &E) {}

  let cases = [
    (
      ParseFloatErrorKind::Empty,
      "cannot parse float from empty string",
    ),
    (ParseFloatErrorKind::Invalid, "invalid float literal"),
    (
      ParseFloatErrorKind::Unrepresentable,
      "the target format has no such infinity or NaN",
    ),
    (
      ParseFloatErrorKind::Overflow,
      "float out of range of the target format",
    ),
    (
      ParseFloatErrorKind::Inexact,
      "float cannot be represented exactly in the target format",
    ),
    (ParseFloatErrorKind::UnsupportedRadix, "the radix is not 10"),
  ];

  for (idx, &(kind, message)) in cases.iter().enumerate() {
    let err = ParseFloatError::new(kind);
    assert_error(&err);
    assert_eq!(err.kind(), kind);
    assert_eq!(format!("{err}"), message);
    let flags = [
      kind.is_empty(),
      kind.is_invalid(),
      kind.is_unrepresentable(),
      kind.is_overflow(),
      kind.is_inexact(),
      kind.is_unsupported_radix(),
    ];
    for (j, &flag) in flags.iter().enumerate() {
      assert_eq!(flag, j == idx, "predicate {j} for {kind:?}");
    }
  }
}
