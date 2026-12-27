use super::*;

#[test]
fn limb_input_decimal_lanes() {
  for i in 0..8 {
    for b in 0..=u8::MAX {
      let mut a = *b"71925403";
      a[i] = b;
      let expected = a.iter().try_fold(0u64, |v, &c| {
        c.is_ascii_digit().then(|| v * 10 + u64::from(c - b'0'))
      });
      assert_eq!(decimal_eight(u64::from_le_bytes(a)), expected, "{i}, {b}");
      let src = Input::text(&a, 10, false);
      let mut pos = 0;
      let (value, count) = src.group::<true>(&mut pos, 8, 19);
      assert_eq!(pos, if expected.is_some() { 8 } else { i });
      assert_eq!(count as usize, pos);
      assert_eq!(
        value,
        a[..pos]
          .iter()
          .fold(0u64, |v, &d| v * 10 + u64::from(d - b'0'))
      );
    }
  }
}

#[test]
fn limb_input_raw_decimal_lanes() {
  for i in 0..19 {
    let mut raw = [9, 1, 8, 2, 7, 3, 6, 4, 5, 0, 9, 1, 8, 2, 7, 3, 6, 4, 5];
    for byte in 0..=u8::MAX {
      raw[i] = byte;
      let expected = raw
        .iter()
        .try_fold(0u64, |n, &d| (d < 10).then(|| n * 10 + u64::from(d)));
      assert_eq!(raw_decimal_group(&raw), expected, "lane {i}, byte {byte}");
    }
  }
  assert_eq!(raw_decimal_group(&[0; 19]), Some(0));
  assert_eq!(raw_decimal_group(&[9; 19]), Some(10u64.pow(19) - 1));
}

#[test]
fn limb_input_ascii_digits() {
  for b in 0..=u8::MAX {
    let d = match b {
      b'0'..=b'9' => b - b'0',
      b'a'..=b'z' => b - b'a' + 10,
      b'A'..=b'Z' => b - b'A' + 10,
      _ => u8::MAX,
    };
    assert_eq!(ASCII_DIGIT[b as usize], d);
  }
}

#[test]
fn limb_input_hex_lanes() {
  for i in 0..8 {
    for b in 0..=u8::MAX {
      let mut bytes = *b"aB04Fe91";
      bytes[i] = b;
      let expected = bytes.iter().try_fold(0u32, |n, &d| {
        char::from(d).to_digit(16).map(|digit| 16 * n + digit)
      });
      assert_eq!(hex_eight(u64::from_be_bytes(bytes)), expected, "{i}, {b}");
    }
  }
}

#[test]
fn limb_input_fixed_group_widths() {
  for b in 2..=256u64 {
    let (power, s) = crate::int::output::chunk_of(b);
    assert_eq!(s, u32::from(crate::int::output::RADIX_WIDTH[b as usize]));
    assert_eq!(Some(power), b.checked_pow(s));
    assert!(b.checked_pow(s + 1).is_none());
  }
}

#[test]
fn limb_input_scan_ends_before_junk() {
  for radix in 2..=36 {
    for bad in 0..=u8::MAX {
      let bytes = [b'0', b'1', b'0', bad, b'!'];
      let scan = Input::text(&bytes, radix, false).scan::<false>(2);
      assert_eq!(scan.start, 1);
      let valid = char::from(bad).is_digit(radix);
      assert_eq!(scan.count, if valid { 3 } else { 2 });
      assert_eq!(scan.end, if valid { 4 } else { 3 });
    }
  }
  for endian in [true, false] {
    let mut raw = [0, 255, 0, 1];
    if !endian {
      raw.reverse();
    }
    let s = Input::raw(&raw, 256, endian).scan::<false>(3);
    assert_eq!((s.start, s.end, s.count), (1, 4, 3));
    assert!(s.fits_binary(8, Limit::new(24, false, false)));
    assert!(!s.fits_binary(8, Limit::new(23, false, false)));
  }
}

#[test]
fn limb_input_plain_start_preserves_the_first_group() {
  for (src, start) in [
    (Input::text(b"01234567890123456789", 10, false), 1),
    (Input::text(b"0__00__1_0", 10, true), 7),
    (Input::text(b"0__00__1_0", 10, false), 1),
    (Input::text(b"000_", 10, true), 4),
    (Input::raw(&[0, 0, 1, 0], 10, true), 2),
    (Input::raw(&[0, 1, 0, 0], 10, false), 2),
    (Input::raw(&[0, 0, 10, 1], 10, true), 2),
    (Input::raw(&[1, 10, 0, 0], 10, false), 2),
  ] {
    let scan = src.scan::<false>(95);
    assert_eq!(src.plain_start(None), start);
    assert_eq!(src.plain_start(Some(scan)), start);
  }
}

#[test]
fn limb_input_long_padding_and_cap() {
  if !crate::bigint::tier().is_full() {
    return;
  }
  use crate::int::unsigned::b64;
  use std::vec;
  let mut data = vec![b'0'; 1_000_000];
  data.extend_from_slice(b"123456789012345678901");
  let src = Input::text(&data, 10, false);
  let scan = src.scan::<true>(95);
  assert_eq!(
    (scan.start, scan.end, scan.count),
    (1_000_000, data.len(), 21)
  );
  assert_eq!(scan.scalar, Some(123456789012345678901u128));
  let mut pos = src.plain_start(None);
  assert_eq!(pos, scan.start);
  let mut groups = 0;
  while pos < scan.end {
    let (_, count) = src.group::<true>(&mut pos, scan.end, 19);
    assert_ne!(count, 0);
    groups += 1;
  }
  assert_eq!((pos, groups), (scan.end, 2));
  let expected = b64::from_str_radix_bits::<4>(&data[scan.start..], 10, 256);
  assert_eq!(b64::from_str_radix_bits::<4>(&data, 10, 256), expected);
  data[..1_000_000].fill(b'_');
  assert_eq!(
    b64::parse_magnitude::<4, true>(&data, 10, 256, false, false),
    expected
  );
  data.fill(b'9');
  data.push(b'!');
  let scan = Input::text(&data, 10, false).scan::<false>(95);
  assert_eq!((scan.count, scan.end), (96, 96));
  assert_eq!(
    b64::from_str_radix_bits::<4>(&data, 10, 256),
    Err(parse_errors::POS_OVERFLOW)
  );
}
