//! Tests for `Display`, `Debug`, `LowerExp` and `UpperExp` on [`Float`](crate::Float): layout and
//! flags against `core`, literal tables, FNV-1a digests, longest-text bounds, precision rejection,
//! and every storage of every format.

use core::fmt::{Debug, Display, LowerExp, UpperExp, Write as _};
use std::{format, string::String};
use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, Model, StoragePattern,
  shortest::{F80_GOLDEN, F128_GOLDEN},
  small_encodings,
};
use crate::{
  BinaryFloat, FiniteOnly, Float, FloatLayout, Ieee, NanOnly, X87,
  aliases::{self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80},
  bigint::tier,
};

macro_rules! assert_same_formats {
  ($x:expr, $y:expr, $bx:expr, $by:expr; $($fmt:literal),+ $(,)?) => {{
    $(
      $bx.clear();
      $by.clear();
      write!($bx, $fmt, $x).unwrap();
      write!($by, $fmt, $y).unwrap();
      assert_eq!($bx, $by, "format {}", $fmt);
    )+
  }};
}

#[inline(never)]
fn check_layout_against_core<T>(model: Model, max_exp_len: usize, from_bits: fn(u128) -> T)
where
  T: Copy + Display + Debug + LowerExp + UpperExp,
{
  let step = if tier().is_debug() && model.bits() == 16 {
    61
  } else {
    1
  };
  let encodings = small_encodings(model.bits());
  let mut bx = String::with_capacity(64);
  let mut by = String::with_capacity(64);
  let mut exp_buf = String::with_capacity(16);

  for &bits in encodings.iter().step_by(step) {
    let x = from_bits(bits);
    exp_buf.clear();
    write!(&mut exp_buf, "{x:e}").unwrap();
    assert!(
      exp_buf.len() <= max_exp_len,
      "{model:?} bits={bits:#x} {:e} len {} > {max_exp_len}",
      x,
      exp_buf.len()
    );

    let (class, neg) = model.decode(bits);
    let y: f64 = match class {
      Class::QuietNan | Class::SignalingNan | Class::Unsupported => f64::NAN,
      Class::Infinity => {
        if neg {
          f64::NEG_INFINITY
        } else {
          f64::INFINITY
        }
      }
      Class::Zero | Class::Subnormal | Class::Normal | Class::PseudoDenormal => {
        let parsed: f64 = exp_buf.parse().expect("valid f64 scientific text");
        assert_eq!(parsed.is_sign_negative(), neg);
        parsed
      }
    };

    assert_same_formats!(
      x, y, &mut bx, &mut by;
      "{}", "{:+}", "{:?}", "{:+?}", "{:e}", "{:+e}", "{:E}", "{:+E}",
      "{:12}", "{:<12}", "{:*^13}", "{:*^12}", "{:>12?}",
      "{:012}", "{:+012}", "{:*<012}", "{:012e}", "{:+014E}",
      "{:#}", "{:#?}", "{:3}", "{:50}",
    );
  }
}

#[test]
fn layout_matches_core_across_small_formats() {
  check_layout_against_core(F16, 10, |b| aliases::f16::from_bits(b as u16));
  check_layout_against_core(BF16, 10, |b| bf16::from_bits(b as u16));
  check_layout_against_core(F8E4M3, 7, |b| f8e4m3::from_bits(b as u8));
  check_layout_against_core(F8E5M2, 7, |b| f8e5m2::from_bits(b as u8));
  check_layout_against_core(F6E2M3, 6, |b| f6e2m3::from_bits(b as u8));
  check_layout_against_core(F6E3M2, 7, |b| f6e3m2::from_bits(b as u8));
  check_layout_against_core(F4E2M1, 6, |b| f4e2m1::from_bits(b as u8));
}

fn upper_of_lower(lower: &str) -> String {
  if lower == "inf" || lower == "-inf" || lower == "NaN" {
    String::from(lower)
  } else {
    lower.replace('e', "E")
  }
}

fn check_literal_row<T: Display + Debug + LowerExp + UpperExp>(
  value: T,
  display_expected: &str,
  debug_expected: &str,
  exp_expected: &str,
) {
  assert_eq!(format!("{value}"), display_expected);
  assert_eq!(format!("{value:?}"), debug_expected);
  assert_eq!(format!("{value:e}"), exp_expected);
  assert_eq!(format!("{value:E}"), upper_of_lower(exp_expected));
}

/// Expands a finite `{:e}` text (such as `"-4e-4951"` or `"1.189731495357231765e4932"`) into its
/// exact positional `{}` text independently of the library's layout.
fn positional_from_exp(exp_text: &str) -> String {
  let (sign, unsigned) = match exp_text.strip_prefix('-') {
    Some(rest) => ("-", rest),
    None => ("", exp_text),
  };
  let (mantissa, exp_part) = unsigned.split_once('e').expect("has exponent");
  let first: i32 = exp_part.parse().expect("valid exponent");
  let digits: String = mantissa.chars().filter(|&c| c != '.').collect();
  let point = first + 1;
  let exponent = first - (digits.len() as i32 - 1);

  let mut out = String::new();
  out.push_str(sign);
  if point <= 0 {
    out.push_str("0.");
    for _ in 0..(-point) {
      out.push('0');
    }
    out.push_str(&digits);
  } else if exponent >= 0 {
    out.push_str(&digits);
    for _ in 0..exponent {
      out.push('0');
    }
  } else {
    let split = point as usize;
    out.push_str(&digits[..split]);
    out.push('.');
    out.push_str(&digits[split..]);
  }
  out
}

fn check_wide_length_row<T: Display + Debug + LowerExp + UpperExp>(
  value: T,
  exp_expected: &str,
  display_len: usize,
  debug_expected: &str,
) {
  let got_display = format!("{value}");
  assert_eq!(got_display.len(), display_len);
  assert_eq!(got_display, positional_from_exp(exp_expected));
  assert_eq!(format!("{value:?}"), debug_expected);
  assert_eq!(format!("{value:e}"), exp_expected);
  assert_eq!(format!("{value:E}"), upper_of_lower(exp_expected));
}

#[test]
fn literal_texts_and_flags() {
  // The four forms of the small formats: zeros, one, 0.1, `MAX`, the smallest subnormal numbers,
  // both thresholds of `{:?}`, ties, infinities and NaNs.
  check_literal_row(aliases::f16::from_bits(0x0000), "0", "0.0", "0e0");
  check_literal_row(aliases::f16::from_bits(0x8000), "-0", "-0.0", "-0e0");
  check_literal_row(aliases::f16::from_bits(0x3c00), "1", "1.0", "1e0");
  check_literal_row(aliases::f16::from_bits(0x2e66), "0.1", "0.1", "1e-1");
  check_literal_row(
    aliases::f16::from_bits(0x7bff),
    "65500",
    "65500.0",
    "6.55e4",
  );
  check_literal_row(
    aliases::f16::from_bits(0x0001),
    "0.00000006",
    "6e-8",
    "6e-8",
  );
  check_literal_row(
    aliases::f16::from_bits(0x8001),
    "-0.00000006",
    "-6e-8",
    "-6e-8",
  );
  check_literal_row(
    aliases::f16::from_bits(0x2000),
    "0.007813",
    "0.007813",
    "7.813e-3",
  );
  check_literal_row(aliases::f16::from_bits(0x068e), "0.0001", "0.0001", "1e-4");
  check_literal_row(
    aliases::f16::from_bits(0x068d),
    "0.00009996",
    "9.996e-5",
    "9.996e-5",
  );
  check_literal_row(aliases::f16::from_bits(0x7c00), "inf", "inf", "inf");
  check_literal_row(aliases::f16::from_bits(0xfc00), "-inf", "-inf", "-inf");
  check_literal_row(aliases::f16::from_bits(0xfe01), "NaN", "NaN", "NaN");

  check_literal_row(bf16::from_bits(0x3dcd), "0.1", "0.1", "1e-1");
  check_literal_row(bf16::from_bits(0x5a0e), "10000000000000000", "1e16", "1e16");
  check_literal_row(
    bf16::from_bits(0x5a0d),
    "9900000000000000",
    "9900000000000000.0",
    "9.9e15",
  );
  check_literal_row(
    bf16::from_bits(0x7f7f),
    "339000000000000000000000000000000000000",
    "3.39e38",
    "3.39e38",
  );
  check_literal_row(
    bf16::from_bits(0x0001),
    "0.00000000000000000000000000000000000000009",
    "9e-41",
    "9e-41",
  );

  check_literal_row(f8e4m3::from_bits(0x7e), "450", "450.0", "4.5e2");
  check_literal_row(f8e4m3::from_bits(0x3a), "1.3", "1.3", "1.3e0");
  check_literal_row(f8e4m3::from_bits(0x01), "0.002", "0.002", "2e-3");
  check_literal_row(f8e4m3::from_bits(0x7f), "NaN", "NaN", "NaN");
  check_literal_row(f8e4m3::from_bits(0xff), "NaN", "NaN", "NaN");

  check_literal_row(f8e5m2::from_bits(0x7b), "60000", "60000.0", "6e4");
  check_literal_row(f8e5m2::from_bits(0x2e), "0.09", "0.09", "9e-2");
  check_literal_row(f8e5m2::from_bits(0x01), "0.00002", "2e-5", "2e-5");
  check_literal_row(f8e5m2::from_bits(0x7c), "inf", "inf", "inf");

  check_literal_row(f6e2m3::from_bits(0x1f), "7.5", "7.5", "7.5e0");
  check_literal_row(f6e2m3::from_bits(0x02), "0.3", "0.3", "3e-1");

  check_literal_row(f6e3m2::from_bits(0x1f), "28", "28.0", "2.8e1");
  check_literal_row(f6e3m2::from_bits(0x21), "-0.06", "-0.06", "-6e-2");

  check_literal_row(f4e2m1::from_bits(0x7), "6", "6.0", "6e0");
  check_literal_row(f4e2m1::from_bits(0x9), "-0.5", "-0.5", "-5e-1");

  // The same for `f80` and `f128`, where a long `{}` is checked by its length and against `{:e}`.
  check_literal_row(
    f80::from_bits(0x3fff_8000_0000_0000_0000),
    "1",
    "1.0",
    "1e0",
  );
  check_literal_row(
    f80::from_bits(0x3ffb_cccc_cccc_cccc_cccd),
    "0.1",
    "0.1",
    "1e-1",
  );
  check_literal_row(
    f80::from_bits(0x4034_8e1b_c9bf_0400_0000),
    "10000000000000000",
    "1e16",
    "1e16",
  );
  check_literal_row(
    f80::from_bits(0x4034_8e1b_c9bf_03ff_ffff),
    "9999999999999999.999",
    "9999999999999999.999",
    "9.999999999999999999e15",
  );
  check_literal_row(
    f80::from_bits(0x3ff1_d1b7_1758_e219_652c),
    "0.0001",
    "0.0001",
    "1e-4",
  );
  check_literal_row(
    f80::from_bits(0x3ff1_d1b7_1758_e219_652b),
    "0.000099999999999999999995",
    "9.9999999999999999995e-5",
    "9.9999999999999999995e-5",
  );
  check_wide_length_row(
    f80::from_bits(0x7ffe_ffff_ffff_ffff_ffff),
    "1.189731495357231765e4932",
    4_933,
    "1.189731495357231765e4932",
  );
  check_wide_length_row(
    f80::from_bits(0x0001_8000_0000_0000_0000),
    "3.3621031431120935063e-4932",
    4_953,
    "3.3621031431120935063e-4932",
  );
  check_wide_length_row(
    f80::from_bits(0x0000_0000_0000_0000_0001),
    "4e-4951",
    4_953,
    "4e-4951",
  );
  check_wide_length_row(
    f80::from_bits(0x8000_0000_0000_0000_0001),
    "-4e-4951",
    4_954,
    "-4e-4951",
  );
  check_wide_length_row(
    f80::from_bits(0x0000_8000_0000_0000_0000),
    "3.3621031431120935063e-4932",
    4_953,
    "3.3621031431120935063e-4932",
  );
  check_literal_row(
    f80::from_bits(0x3fff_0000_0000_0000_0000),
    "NaN",
    "NaN",
    "NaN",
  );
  check_literal_row(
    f80::from_bits(0xffff_0000_0000_0000_0001),
    "NaN",
    "NaN",
    "NaN",
  );

  check_literal_row(
    aliases::f128::from_bits(0x3fff_0000_0000_0000_0000_0000_0000_0000),
    "1",
    "1.0",
    "1e0",
  );
  check_literal_row(
    aliases::f128::from_bits(0x3ffb_9999_9999_9999_9999_9999_9999_999a),
    "0.1",
    "0.1",
    "1e-1",
  );
  check_literal_row(
    aliases::f128::from_bits(0x4034_1c37_937e_0800_0000_0000_0000_0000),
    "10000000000000000",
    "1e16",
    "1e16",
  );
  check_literal_row(
    aliases::f128::from_bits(0x4034_1c37_937e_07ff_ffff_ffff_ffff_ffff),
    "9999999999999999.999999999999999998",
    "9999999999999999.999999999999999998",
    "9.999999999999999999999999999999998e15",
  );
  check_literal_row(
    aliases::f128::from_bits(0x3ff1_a36e_2eb1_c432_ca57_a786_c226_809d),
    "0.0001",
    "0.0001",
    "1e-4",
  );
  check_literal_row(
    aliases::f128::from_bits(0x3ff1_a36e_2eb1_c432_ca57_a786_c226_809c),
    "0.00009999999999999999999999999999999998",
    "9.999999999999999999999999999999998e-5",
    "9.999999999999999999999999999999998e-5",
  );
  check_wide_length_row(
    aliases::f128::from_bits(0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff),
    "1.189731495357231765085759326628007e4932",
    4_933,
    "1.189731495357231765085759326628007e4932",
  );
  check_wide_length_row(
    aliases::f128::from_bits(0x0001_0000_0000_0000_0000_0000_0000_0000),
    "3.3621031431120935062626778173217526e-4932",
    4_968,
    "3.3621031431120935062626778173217526e-4932",
  );
  check_wide_length_row(
    aliases::f128::from_bits(0x0000_0000_0000_0000_0000_0000_0000_0001),
    "6e-4966",
    4_968,
    "6e-4966",
  );
  check_wide_length_row(
    aliases::f128::from_bits(0x8000_0000_0000_0000_0000_0000_0000_0001),
    "-6e-4966",
    4_969,
    "-6e-4966",
  );

  // The width, the fill, the alignment, `+`, `0` and `#`, on `bf16`.
  assert_eq!(format!("{:8}", bf16::from_bits(0x3fc0)), "     1.5");
  assert_eq!(format!("{:<8}", bf16::from_bits(0x3fc0)), "1.5     ");
  assert_eq!(format!("{:*^8}", bf16::from_bits(0x3fc0)), "**1.5***");
  assert_eq!(format!("{:*^9}", bf16::from_bits(0x3fc0)), "***1.5***");
  assert_eq!(format!("{:+}", bf16::from_bits(0x3fc0)), "+1.5");
  assert_eq!(format!("{:+}", bf16::from_bits(0x8000)), "-0");
  assert_eq!(format!("{:08}", bf16::from_bits(0xbfc0)), "-00001.5");
  assert_eq!(format!("{:+08}", bf16::from_bits(0x3fc0)), "+00001.5");
  assert_eq!(format!("{:*<08}", bf16::from_bits(0xbfc0)), "-00001.5");
  assert_eq!(format!("{:#}", bf16::from_bits(0x3fc0)), "1.5");
  assert_eq!(format!("{:#?}", bf16::from_bits(0x3f80)), "1.0");
  assert_eq!(format!("{:10?}", bf16::from_bits(0x3f80)), "       1.0");
  assert_eq!(format!("{:010e}", bf16::from_bits(0xbfc0)), "-00001.5e0");
  assert_eq!(format!("{:+E}", bf16::from_bits(0x3fc0)), "+1.5E0");
  assert_eq!(format!("{:>+12e}", bf16::from_bits(0x3dcd)), "       +1e-1");
  assert_eq!(format!("{:8}", bf16::from_bits(0x7f80)), "     inf");
  assert_eq!(format!("{:+}", bf16::from_bits(0x7f80)), "+inf");
  assert_eq!(format!("{:08}", bf16::from_bits(0xff80)), "-0000inf");
  assert_eq!(format!("{:8}", bf16::from_bits(0x7fc0)), "     NaN");
  assert_eq!(format!("{:+}", bf16::from_bits(0x7fc0)), "NaN");
  assert_eq!(format!("{:08}", bf16::from_bits(0xffc0)), "00000NaN");
  assert_eq!(format!("{:e}", bf16::from_bits(0x7fc0)), "NaN");
  assert_eq!(format!("{:E}", bf16::from_bits(0xff80)), "-inf");
  assert_eq!(format!("{:?}", bf16::from_bits(0xffc0)), "NaN");
  assert_eq!(format!("{:3}", bf16::from_bits(0x3fc0)), "1.5");
}

#[test]
fn golden_wide_rows_and_longest_texts() {
  // First rows reach the promised maximum `{:e}` lengths of 29 (`f80`) and 44 (`f128`).
  assert_eq!(F80_GOLDEN[0].1.len(), 29);
  assert_eq!(F128_GOLDEN[0].1.len(), 44);

  for &(bits, expected) in &F80_GOLDEN {
    let val = f80::from_bits(bits);
    let got = format!("{val:e}");
    assert_eq!(got, expected, "f80 bits={bits:#022x}");
    assert!(got.len() <= 29);
  }
  for &(bits, expected) in &F128_GOLDEN {
    let val = aliases::f128::from_bits(bits);
    let got = format!("{val:e}");
    assert_eq!(got, expected, "f128 bits={bits:#034x}");
    assert!(got.len() <= 44);
  }
}

fn fnv1a_update(mut hash: u64, bytes: &[u8]) -> u64 {
  for &b in bytes {
    hash = (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
  }
  hash
}

#[inline(never)]
fn check_format_digests<T>(bits: u32, from_bits: fn(u32) -> T, expected: [u64; 4])
where
  T: Copy + Display + Debug + LowerExp + UpperExp,
{
  const INIT: u64 = 0xcbf2_9ce4_8422_2325;
  let mut hashes = [INIT; 4];
  let mut buf = String::with_capacity(64);

  for raw in 0..(1u32 << bits) {
    let val = from_bits(raw);

    buf.clear();
    write!(&mut buf, "{val}").unwrap();
    buf.push('\n');
    hashes[0] = fnv1a_update(hashes[0], buf.as_bytes());

    buf.clear();
    write!(&mut buf, "{val:?}").unwrap();
    buf.push('\n');
    hashes[1] = fnv1a_update(hashes[1], buf.as_bytes());

    buf.clear();
    write!(&mut buf, "{val:e}").unwrap();
    buf.push('\n');
    hashes[2] = fnv1a_update(hashes[2], buf.as_bytes());

    buf.clear();
    write!(&mut buf, "{val:E}").unwrap();
    buf.push('\n');
    hashes[3] = fnv1a_update(hashes[3], buf.as_bytes());
  }

  assert_eq!(
    hashes, expected,
    "FNV-1a digest mismatch for {bits}-bit format"
  );
}

#[test]
fn small_format_fnv1a_digests() {
  if tier().is_miri() {
    return;
  }

  check_format_digests(
    8,
    |b| f8e4m3::from_bits(b as u8),
    [
      0x4e2c_a58d_7df3_025c,
      0xe1d9_bed3_9f76_c3a0,
      0x5fbb_8e47_7d21_f458,
      0x75ea_38f3_3ae2_4198,
    ],
  );
  check_format_digests(
    8,
    |b| f8e5m2::from_bits(b as u8),
    [
      0x310a_37d3_a460_d69c,
      0x9f9d_8e0a_b5f7_bc60,
      0xe149_4a98_97e4_8b74,
      0x94cc_6b38_965c_e2f4,
    ],
  );
  check_format_digests(
    6,
    |b| f6e2m3::from_bits(b as u8),
    [
      0xb774_6f0e_41e7_1e9d,
      0xb128_8af2_6795_7939,
      0xda08_5c7d_15a7_4107,
      0x8312_89f2_10ab_e5c7,
    ],
  );
  check_format_digests(
    6,
    |b| f6e3m2::from_bits(b as u8),
    [
      0x76c3_4ec6_8e30_409f,
      0xb3c3_e139_f853_5bc3,
      0x5384_def8_98b8_fec1,
      0xea3f_12e9_faa8_f301,
    ],
  );
  check_format_digests(
    4,
    |b| f4e2m1::from_bits(b as u8),
    [
      0xe962_00d7_dce4_840f,
      0xf3f7_85d8_067c_4fd3,
      0xf202_cd5f_be6d_d381,
      0x2bd8_3b83_8063_d7c1,
    ],
  );

  if tier().is_full() {
    check_format_digests(
      16,
      |b| aliases::f16::from_bits(b as u16),
      [
        0xb094_e5ba_4fbc_98f4,
        0xf19b_62ee_3fb9_0b34,
        0xac32_1eed_ea0b_6858,
        0x9994_8fc4_3272_b4d8,
      ],
    );
    check_format_digests(
      16,
      |b| bf16::from_bits(b as u16),
      [
        0xaf62_d621_f4f4_e306,
        0xa2ad_8bd5_524c_39a4,
        0xb1f3_3a2d_7ea4_98b2,
        0x80c4_ba12_435a_bc32,
      ],
    );
  }
}

fn assert_precision_rejected<T: Copy + Display + Debug + LowerExp + UpperExp>(x: T) {
  let mut buf = String::new();
  assert!(write!(&mut buf, "{x:.2}").is_err());
  assert!(write!(&mut buf, "{x:.2?}").is_err());
  assert!(write!(&mut buf, "{x:.2e}").is_err());
  assert!(write!(&mut buf, "{x:.2E}").is_err());
}

fn assert_precision_special<T: Copy + Display + Debug + LowerExp + UpperExp>(x: T, expected: &str) {
  let mut buf = String::new();
  write!(&mut buf, "{x:.2}").unwrap();
  assert_eq!(buf, expected);
  buf.clear();
  write!(&mut buf, "{x:.2?}").unwrap();
  assert_eq!(buf, expected);
  buf.clear();
  write!(&mut buf, "{x:.2e}").unwrap();
  assert_eq!(buf, expected);
  buf.clear();
  write!(&mut buf, "{x:.2E}").unwrap();
  assert_eq!(buf, expected);
}

#[test]
fn precision_errors_on_numbers_and_is_ignored_on_specials() {
  macro_rules! check_finite_precision {
    ($($ty:ty),+ $(,)?) => {$(
      for x in [
        <$ty>::ZERO,
        <$ty>::NEG_ZERO,
        <$ty>::ONE,
        <$ty>::NEG_ONE,
        <$ty>::MAX,
        <$ty>::MIN_POSITIVE_SUBNORMAL,
      ] {
        assert_precision_rejected(x);
      }
    )+};
  }

  check_finite_precision!(
    aliases::f16,
    bf16,
    aliases::f128,
    f80,
    f8e4m3,
    f8e5m2,
    f6e2m3,
    f6e3m2,
    f4e2m1,
  );

  for (inf, neg_inf) in [
    (
      format!("{:.2}", aliases::f16::INFINITY),
      format!("{:.2}", aliases::f16::NEG_INFINITY),
    ),
    (
      format!("{:.2}", bf16::INFINITY),
      format!("{:.2}", bf16::NEG_INFINITY),
    ),
    (
      format!("{:.2}", aliases::f128::INFINITY),
      format!("{:.2}", aliases::f128::NEG_INFINITY),
    ),
    (
      format!("{:.2}", f80::INFINITY),
      format!("{:.2}", f80::NEG_INFINITY),
    ),
    (
      format!("{:.2}", f8e5m2::INFINITY),
      format!("{:.2}", f8e5m2::NEG_INFINITY),
    ),
  ] {
    assert_eq!(inf, "inf");
    assert_eq!(neg_inf, "-inf");
  }

  assert_precision_special(aliases::f16::INFINITY, "inf");
  assert_precision_special(aliases::f16::NEG_INFINITY, "-inf");
  assert_precision_special(aliases::f16::NAN, "NaN");
  assert_precision_special(bf16::NAN, "NaN");
  assert_precision_special(aliases::f128::NAN, "NaN");
  assert_precision_special(f80::NAN, "NaN");
  assert_precision_special(f80::from_bits(0x3fff_0000_0000_0000_0000), "NaN");
  assert_precision_special(f8e4m3::NAN, "NaN");
  assert_precision_special(f8e5m2::NAN, "NaN");
}

#[inline(never)]
fn check_storage_texts<E, M, C, R>(
  from_bits: fn(R) -> Float<E, M, C, R>,
  samples: &[u128; 16],
  expected: &[[String; 4]; 16],
) where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  for (i, &bits) in samples.iter().enumerate() {
    let val = from_bits(R::from_u128(bits));
    assert_eq!(format!("{val}"), expected[i][0]);
    assert_eq!(format!("{val:?}"), expected[i][1]);
    assert_eq!(format!("{val:e}"), expected[i][2]);
    assert_eq!(format!("{val:E}"), expected[i][3]);
  }
}

fn reference_texts<T: Copy + Display + Debug + LowerExp + UpperExp>(
  samples: &[u128; 16],
  from_bits: fn(u128) -> T,
) -> [[String; 4]; 16] {
  core::array::from_fn(|i| {
    let x = from_bits(samples[i]);
    [
      format!("{x}"),
      format!("{x:?}"),
      format!("{x:e}"),
      format!("{x:E}"),
    ]
  })
}

macro_rules! check_storage {
  ($fn_name:ident, $e:ty, $m:ty, $c:ty, $r:ty, $samples:expr, $expected:expr) => {
    #[inline(never)]
    fn $fn_name(samples: &[u128; 16], expected: &[[String; 4]; 16]) {
      type F = Float<$e, $m, $c, $r>;
      check_storage_texts::<$e, $m, $c, $r>(F::from_bits, samples, expected);
    }
    $fn_name($samples, $expected);
  };
}

#[test]
fn storages_write_identical_texts() {
  // `f16`
  let f16_samples: [u128; 16] = [
    0x0000, 0x8000, 0x0001, 0x8001, 0x03ff, 0x0400, 0x2000, 0x2e66, 0x3c00, 0xbc00, 0x7bff, 0xfbff,
    0x7c00, 0xfc00, 0x7e00, 0xfe01,
  ];
  let f16_ref = reference_texts(&f16_samples, |b| aliases::f16::from_bits(b as u16));
  check_storage!(f16_u16, U5, U10, Ieee, u16, &f16_samples, &f16_ref);
  check_storage!(f16_u32, U5, U10, Ieee, u32, &f16_samples, &f16_ref);
  check_storage!(f16_u128, U5, U10, Ieee, u128, &f16_samples, &f16_ref);
  check_storage!(f16_u8_2, U5, U10, Ieee, [u8; 2], &f16_samples, &f16_ref);
  check_storage!(f16_u8_3, U5, U10, Ieee, [u8; 3], &f16_samples, &f16_ref);
  check_storage!(f16_u16_1, U5, U10, Ieee, [u16; 1], &f16_samples, &f16_ref);
  check_storage!(f16_u64_1, U5, U10, Ieee, [u64; 1], &f16_samples, &f16_ref);
  check_storage!(f16_u128_1, U5, U10, Ieee, [u128; 1], &f16_samples, &f16_ref);

  // `bf16`
  let bf16_samples: [u128; 16] = [
    0x0000, 0x8000, 0x0001, 0x8001, 0x007f, 0x0080, 0x3dcd, 0x3f80, 0xbf80, 0x5a0d, 0x5a0e, 0x7f7f,
    0x7f80, 0xff80, 0x7fc0, 0xffc1,
  ];
  let bf16_ref = reference_texts(&bf16_samples, |b| bf16::from_bits(b as u16));
  check_storage!(bf16_u16, U8, U7, Ieee, u16, &bf16_samples, &bf16_ref);
  check_storage!(bf16_u32, U8, U7, Ieee, u32, &bf16_samples, &bf16_ref);
  check_storage!(bf16_u8_2, U8, U7, Ieee, [u8; 2], &bf16_samples, &bf16_ref);
  check_storage!(bf16_u8_3, U8, U7, Ieee, [u8; 3], &bf16_samples, &bf16_ref);
  check_storage!(bf16_u16_1, U8, U7, Ieee, [u16; 1], &bf16_samples, &bf16_ref);
  check_storage!(bf16_u64_1, U8, U7, Ieee, [u64; 1], &bf16_samples, &bf16_ref);
  check_storage!(
    bf16_u128_1,
    U8,
    U7,
    Ieee,
    [u128; 1],
    &bf16_samples,
    &bf16_ref
  );

  // `f8e4m3`
  let e4m3_samples: [u128; 16] = [
    0x00, 0x80, 0x01, 0x81, 0x07, 0x08, 0x20, 0x38, 0x3a, 0xb8, 0x58, 0x7d, 0x7e, 0xfe, 0x7f, 0xff,
  ];
  let e4m3_ref = reference_texts(&e4m3_samples, |b| f8e4m3::from_bits(b as u8));
  check_storage!(e4m3_u8, U4, U3, NanOnly, u8, &e4m3_samples, &e4m3_ref);
  check_storage!(e4m3_u32, U4, U3, NanOnly, u32, &e4m3_samples, &e4m3_ref);
  check_storage!(
    e4m3_u8_1,
    U4,
    U3,
    NanOnly,
    [u8; 1],
    &e4m3_samples,
    &e4m3_ref
  );
  check_storage!(
    e4m3_u8_2,
    U4,
    U3,
    NanOnly,
    [u8; 2],
    &e4m3_samples,
    &e4m3_ref
  );
  check_storage!(
    e4m3_u16_1,
    U4,
    U3,
    NanOnly,
    [u16; 1],
    &e4m3_samples,
    &e4m3_ref
  );
  check_storage!(
    e4m3_u64_1,
    U4,
    U3,
    NanOnly,
    [u64; 1],
    &e4m3_samples,
    &e4m3_ref
  );
  check_storage!(
    e4m3_u128_1,
    U4,
    U3,
    NanOnly,
    [u128; 1],
    &e4m3_samples,
    &e4m3_ref
  );

  // `f8e5m2`
  let e5m2_samples: [u128; 16] = [
    0x00, 0x80, 0x01, 0x81, 0x03, 0x04, 0x2e, 0x3c, 0xbc, 0x7a, 0x7b, 0xfb, 0x7c, 0xfc, 0x7e, 0xff,
  ];
  let e5m2_ref = reference_texts(&e5m2_samples, |b| f8e5m2::from_bits(b as u8));
  check_storage!(e5m2_u8, U5, U2, Ieee, u8, &e5m2_samples, &e5m2_ref);
  check_storage!(e5m2_u32, U5, U2, Ieee, u32, &e5m2_samples, &e5m2_ref);
  check_storage!(e5m2_u8_1, U5, U2, Ieee, [u8; 1], &e5m2_samples, &e5m2_ref);
  check_storage!(e5m2_u8_2, U5, U2, Ieee, [u8; 2], &e5m2_samples, &e5m2_ref);
  check_storage!(e5m2_u16_1, U5, U2, Ieee, [u16; 1], &e5m2_samples, &e5m2_ref);
  check_storage!(e5m2_u64_1, U5, U2, Ieee, [u64; 1], &e5m2_samples, &e5m2_ref);
  check_storage!(
    e5m2_u128_1,
    U5,
    U2,
    Ieee,
    [u128; 1],
    &e5m2_samples,
    &e5m2_ref
  );

  // `f6e2m3`
  let f6e2m3_samples: [u128; 16] = [
    0x00, 0x20, 0x01, 0x21, 0x02, 0x07, 0x08, 0x0c, 0x10, 0x18, 0x1e, 0x1f, 0x28, 0x30, 0x3e, 0x3f,
  ];
  let f6e2m3_ref = reference_texts(&f6e2m3_samples, |b| f6e2m3::from_bits(b as u8));
  check_storage!(
    f6e2m3_u8,
    U2,
    U3,
    FiniteOnly,
    u8,
    &f6e2m3_samples,
    &f6e2m3_ref
  );
  check_storage!(
    f6e2m3_u32,
    U2,
    U3,
    FiniteOnly,
    u32,
    &f6e2m3_samples,
    &f6e2m3_ref
  );
  check_storage!(
    f6e2m3_u8_1,
    U2,
    U3,
    FiniteOnly,
    [u8; 1],
    &f6e2m3_samples,
    &f6e2m3_ref
  );
  check_storage!(
    f6e2m3_u8_2,
    U2,
    U3,
    FiniteOnly,
    [u8; 2],
    &f6e2m3_samples,
    &f6e2m3_ref
  );
  check_storage!(
    f6e2m3_u16_1,
    U2,
    U3,
    FiniteOnly,
    [u16; 1],
    &f6e2m3_samples,
    &f6e2m3_ref
  );
  check_storage!(
    f6e2m3_u64_1,
    U2,
    U3,
    FiniteOnly,
    [u64; 1],
    &f6e2m3_samples,
    &f6e2m3_ref
  );
  check_storage!(
    f6e2m3_u128_1,
    U2,
    U3,
    FiniteOnly,
    [u128; 1],
    &f6e2m3_samples,
    &f6e2m3_ref
  );

  // `f6e3m2`
  let f6e3m2_samples: [u128; 16] = [
    0x00, 0x20, 0x01, 0x21, 0x03, 0x04, 0x0c, 0x10, 0x14, 0x1c, 0x1e, 0x1f, 0x2c, 0x34, 0x3e, 0x3f,
  ];
  let f6e3m2_ref = reference_texts(&f6e3m2_samples, |b| f6e3m2::from_bits(b as u8));
  check_storage!(
    f6e3m2_u8,
    U3,
    U2,
    FiniteOnly,
    u8,
    &f6e3m2_samples,
    &f6e3m2_ref
  );
  check_storage!(
    f6e3m2_u32,
    U3,
    U2,
    FiniteOnly,
    u32,
    &f6e3m2_samples,
    &f6e3m2_ref
  );
  check_storage!(
    f6e3m2_u8_1,
    U3,
    U2,
    FiniteOnly,
    [u8; 1],
    &f6e3m2_samples,
    &f6e3m2_ref
  );
  check_storage!(
    f6e3m2_u8_2,
    U3,
    U2,
    FiniteOnly,
    [u8; 2],
    &f6e3m2_samples,
    &f6e3m2_ref
  );
  check_storage!(
    f6e3m2_u16_1,
    U3,
    U2,
    FiniteOnly,
    [u16; 1],
    &f6e3m2_samples,
    &f6e3m2_ref
  );
  check_storage!(
    f6e3m2_u64_1,
    U3,
    U2,
    FiniteOnly,
    [u64; 1],
    &f6e3m2_samples,
    &f6e3m2_ref
  );
  check_storage!(
    f6e3m2_u128_1,
    U3,
    U2,
    FiniteOnly,
    [u128; 1],
    &f6e3m2_samples,
    &f6e3m2_ref
  );

  // `f4e2m1` (all 16 encodings)
  let f4e2m1_samples: [u128; 16] = core::array::from_fn(|i| i as u128);
  let f4e2m1_ref = reference_texts(&f4e2m1_samples, |b| f4e2m1::from_bits(b as u8));
  check_storage!(
    f4e2m1_u8,
    U2,
    U1,
    FiniteOnly,
    u8,
    &f4e2m1_samples,
    &f4e2m1_ref
  );
  check_storage!(
    f4e2m1_u32,
    U2,
    U1,
    FiniteOnly,
    u32,
    &f4e2m1_samples,
    &f4e2m1_ref
  );
  check_storage!(
    f4e2m1_u8_1,
    U2,
    U1,
    FiniteOnly,
    [u8; 1],
    &f4e2m1_samples,
    &f4e2m1_ref
  );
  check_storage!(
    f4e2m1_u8_2,
    U2,
    U1,
    FiniteOnly,
    [u8; 2],
    &f4e2m1_samples,
    &f4e2m1_ref
  );
  check_storage!(
    f4e2m1_u16_1,
    U2,
    U1,
    FiniteOnly,
    [u16; 1],
    &f4e2m1_samples,
    &f4e2m1_ref
  );
  check_storage!(
    f4e2m1_u64_1,
    U2,
    U1,
    FiniteOnly,
    [u64; 1],
    &f4e2m1_samples,
    &f4e2m1_ref
  );
  check_storage!(
    f4e2m1_u128_1,
    U2,
    U1,
    FiniteOnly,
    [u128; 1],
    &f4e2m1_samples,
    &f4e2m1_ref
  );

  // `f80`
  let f80_samples: [u128; 16] = [
    0x0000_0000_0000_0000_0000,
    0x8000_0000_0000_0000_0000,
    0x0000_0000_0000_0000_0001,
    0x8000_0000_0000_0000_0001,
    0x0000_8000_0000_0000_0000,
    0x0001_8000_0000_0000_0000,
    0x3ffb_cccc_cccc_cccc_cccd,
    0x3fff_8000_0000_0000_0000,
    0xbfff_8000_0000_0000_0000,
    0x4034_8e1b_c9bf_0400_0000,
    0x7ffe_ffff_ffff_ffff_ffff,
    0x7fff_8000_0000_0000_0000,
    0xffff_8000_0000_0000_0000,
    0x7fff_c000_0000_0000_0000,
    0x3fff_0000_0000_0000_0000,
    0xffff_c000_0000_0000_0042,
  ];
  let f80_ref = reference_texts(&f80_samples, f80::from_bits);
  check_storage!(f80_u128, U15, U64, X87, u128, &f80_samples, &f80_ref);
  check_storage!(f80_u8_10, U15, U64, X87, [u8; 10], &f80_samples, &f80_ref);
  check_storage!(f80_u16_5, U15, U64, X87, [u16; 5], &f80_samples, &f80_ref);
  check_storage!(f80_u32_3, U15, U64, X87, [u32; 3], &f80_samples, &f80_ref);
  check_storage!(f80_u64_2, U15, U64, X87, [u64; 2], &f80_samples, &f80_ref);
  check_storage!(f80_u128_1, U15, U64, X87, [u128; 1], &f80_samples, &f80_ref);
  check_storage!(f80_u64_3, U15, U64, X87, [u64; 3], &f80_samples, &f80_ref);

  // `f128`
  let f128_samples: [u128; 16] = [
    0x0000_0000_0000_0000_0000_0000_0000_0000,
    0x8000_0000_0000_0000_0000_0000_0000_0000,
    0x0000_0000_0000_0000_0000_0000_0000_0001,
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    0x0001_0000_0000_0000_0000_0000_0000_0000,
    0x3ff1_a36e_2eb1_c432_ca57_a786_c226_809d,
    0x3ffb_9999_9999_9999_9999_9999_9999_999a,
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0xbfff_0000_0000_0000_0000_0000_0000_0000,
    0x4034_1c37_937e_0800_0000_0000_0000_0000,
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0xfbfe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0x7fff_0000_0000_0000_0000_0000_0000_0000,
    0xffff_0000_0000_0000_0000_0000_0000_0000,
    0x7fff_8000_0000_0000_0000_0000_0000_0000,
    0xffff_8000_0000_0000_0000_0000_0000_0042,
  ];
  let f128_ref = reference_texts(&f128_samples, aliases::f128::from_bits);
  check_storage!(f128_u128, U15, U112, Ieee, u128, &f128_samples, &f128_ref);
  check_storage!(
    f128_u8_16,
    U15,
    U112,
    Ieee,
    [u8; 16],
    &f128_samples,
    &f128_ref
  );
  check_storage!(
    f128_u16_8,
    U15,
    U112,
    Ieee,
    [u16; 8],
    &f128_samples,
    &f128_ref
  );
  check_storage!(
    f128_u32_4,
    U15,
    U112,
    Ieee,
    [u32; 4],
    &f128_samples,
    &f128_ref
  );
  check_storage!(
    f128_u64_2,
    U15,
    U112,
    Ieee,
    [u64; 2],
    &f128_samples,
    &f128_ref
  );
  check_storage!(
    f128_u128_1,
    U15,
    U112,
    Ieee,
    [u128; 1],
    &f128_samples,
    &f128_ref
  );
  check_storage!(
    f128_u64_3,
    U15,
    U112,
    Ieee,
    [u64; 3],
    &f128_samples,
    &f128_ref
  );
}

#[inline(never)]
fn texts<T: BinaryFloat>(x: &T) -> [String; 4] {
  [
    format!("{x}"),
    format!("{x:?}"),
    format!("{x:e}"),
    format!("{x:E}"),
  ]
}

#[test]
fn binary_float_writes_all_four_forms() {
  assert_eq!(texts(&1.5_f32), ["1.5", "1.5", "1.5e0", "1.5E0"]);
  assert_eq!(texts(&10.0_f64), ["10", "10.0", "1e1", "1E1"]);
  assert_eq!(
    texts(&aliases::f16::from_f64(0.1)),
    ["0.1", "0.1", "1e-1", "1E-1"]
  );
  assert_eq!(
    texts(&aliases::f128::MIN_POSITIVE_SUBNORMAL),
    [
      "0."
        .chars()
        .chain(core::iter::repeat_n('0', 4965))
        .chain(['6'])
        .collect::<String>(),
      String::from("6e-4966"),
      String::from("6e-4966"),
      String::from("6E-4966")
    ]
  );
}
