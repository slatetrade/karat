//! Public heap-storage results for [`FixedBytes`] and [`FixedHash`] against an independent
//! bit- and byte-level reference model, including spare leading words and physical staging edges.

#![cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]

#[cfg(any(feature = "std", feature = "alloc"))]
use std::rc::Rc;
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;

#[cfg(any(feature = "std", feature = "alloc"))]
use karat::{
  ByteWidthOf,
  typenum::{U1, U7, U8, U63, U64, U127, U128, U200, U512, U2048},
};
use karat::{
  FixedBytes, FixedHash, ParseBytesError, TryFromSliceError, Uint,
  traits::{FixedByteSeq, IntegerBytes},
  typenum::{U0, U12, U65, U160, U256, U4096},
};
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;

/// Independent bit-vector model (index `0` = LSB, index `bits - 1` = MSB).
fn model_from_be_bytes(bytes: &[u8], bits: u32) -> Vec<bool> {
  let mut out = Vec::with_capacity(bits as usize);
  let len = bytes.len();
  for idx in 0..bits {
    let from_lsb_byte = (idx / 8) as usize;
    let bit_off = idx % 8;
    let b = bytes[len - 1 - from_lsb_byte];
    out.push(((b >> bit_off) & 1) != 0);
  }
  out
}

fn model_to_be_bytes(bits_vec: &[bool]) -> Vec<u8> {
  let bytes_len = bits_vec.len().div_ceil(8);
  let mut out = vec![0u8; bytes_len];
  for (idx, &bit) in bits_vec.iter().enumerate() {
    if bit {
      let from_lsb_byte = idx / 8;
      let bit_off = idx % 8;
      out[bytes_len - 1 - from_lsb_byte] |= 1u8 << bit_off;
    }
  }
  out
}

fn model_hex(bytes: &[u8], prefix: &str, upper: bool) -> String {
  let digits = if upper {
    b"0123456789ABCDEF"
  } else {
    b"0123456789abcdef"
  };
  let mut out = String::with_capacity(prefix.len() + 2 * bytes.len());
  out.push_str(prefix);
  for &b in bytes {
    out.push(char::from(digits[usize::from(b >> 4)]));
    out.push(char::from(digits[usize::from(b & 0x0f)]));
  }
  out
}

fn model_shl(bits_vec: &[bool], shift: u32) -> Vec<bool> {
  let w = bits_vec.len();
  if shift >= w as u32 {
    return vec![false; w];
  }
  let s = shift as usize;
  (0..w).map(|i| i >= s && bits_vec[i - s]).collect()
}

fn model_shr(bits_vec: &[bool], shift: u32) -> Vec<bool> {
  let w = bits_vec.len();
  if shift >= w as u32 {
    return vec![false; w];
  }
  let s = shift as usize;
  (0..w).map(|i| i + s < w && bits_vec[i + s]).collect()
}

fn model_rotate_left(bits_vec: &[bool], n: u32) -> Vec<bool> {
  let w = bits_vec.len();
  if w == 0 {
    return Vec::new();
  }
  let k = (n % w as u32) as usize;
  (0..w).map(|i| bits_vec[(i + w - k) % w]).collect()
}

fn model_rotate_right(bits_vec: &[bool], n: u32) -> Vec<bool> {
  let w = bits_vec.len();
  if w == 0 {
    return Vec::new();
  }
  let k = (n % w as u32) as usize;
  (0..w).map(|i| bits_vec[(i + k) % w]).collect()
}

fn model_reverse_bits(bits_vec: &[bool]) -> Vec<bool> {
  bits_vec.iter().rev().copied().collect()
}

fn model_common_prefix_len(a: &[bool], b: &[bool]) -> u32 {
  let mut count = 0u32;
  for (&x, &y) in a.iter().rev().zip(b.iter().rev()) {
    if x != y {
      break;
    }
    count += 1;
  }
  count
}

fn mask_wire(bytes: &mut [u8], bits: u32) {
  if !bits.is_multiple_of(8) {
    bytes[0] &= (1u8 << (bits % 8)) - 1;
  }
}

fn sample_wires(bits: u32, slim: bool) -> Vec<Vec<u8>> {
  let len = (bits as usize).div_ceil(8);
  let mut out = Vec::new();

  // Zero.
  out.push(vec![0u8; len]);

  // One (LSB set).
  if bits >= 1 {
    let mut one = vec![0u8; len];
    one[len - 1] = 1;
    out.push(one);
  }

  // All ones (canonical).
  if bits >= 1 {
    let mut ones = vec![0xffu8; len];
    mask_wire(&mut ones, bits);
    out.push(ones);
  }

  // Alternating patterns.
  if bits >= 1 {
    let mut alt55 = vec![0x55u8; len];
    mask_wire(&mut alt55, bits);
    out.push(alt55);
    if !slim {
      let mut altaa = vec![0xaau8; len];
      mask_wire(&mut altaa, bits);
      out.push(altaa);
    }
  }

  // Deterministic pseudo-random values.
  if bits >= 1 {
    let mut seed = 0x517c_c1b7_2722_0a95_u64 ^ u64::from(bits);
    let count = if slim || cfg!(miri) { 1 } else { 2 };
    for _ in 0..count {
      let mut raw = vec![0u8; len];
      for slot in &mut raw {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        *slot = seed as u8;
      }
      mask_wire(&mut raw, bits);
      out.push(raw);
    }
  }

  out
}

fn words_to_full_be<L: Copy + Into<u128>, const N: usize>(words: &[L; N]) -> Vec<u8> {
  let width = size_of::<L>();
  let mut out = Vec::with_capacity(N * width);
  for &w in words {
    let raw: u128 = w.into();
    let be = raw.to_be_bytes();
    out.extend_from_slice(&be[16 - width..]);
  }
  out
}

/// Checks every word in the heap storage: all leading padding bytes (including spare words and
/// unused top bits) are strictly zero, and the trailing wire bytes match the independent oracle.
fn assert_words<L: Copy + Into<u128>, const N: usize>(
  words: &[L; N],
  bits: u32,
  expected_wire: &[u8],
  what: &str,
) {
  let full = words_to_full_be(words);
  let wire_len = (bits as usize).div_ceil(8);
  assert_eq!(expected_wire.len(), wire_len, "{what}: oracle wire length");
  let pad = full.len() - wire_len;
  assert!(
    full[..pad].iter().all(|&b| b == 0),
    "{what}: non-zero leading padding bytes {:?}",
    &full[..pad],
  );
  assert_eq!(&full[pad..], expected_wire, "{what}: wire bytes mismatch");
}

fn shift_amounts(bits: u32, limb_bits: u32) -> Vec<u32> {
  let mut out = vec![
    0,
    1,
    limb_bits.saturating_sub(1),
    limb_bits,
    limb_bits.saturating_add(1),
    bits.saturating_sub(1),
    bits,
    bits.saturating_add(1),
    u32::MAX,
  ];
  out.sort_unstable();
  out.dedup();
  out
}

macro_rules! check_storage {
  (@whole true, $fb:ty, $fh:ty, $bits:expr, $bytes:expr, $samples:expr, $shared:literal) => {{
    // `repeat_byte` on FixedBytes and FixedHash.
    for byte in [0x00u8, 0x55, 0xaa, 0xff] {
      let expected = vec![byte; $bytes];
      let fb = <$fb>::repeat_byte(byte);
      assert_words(fb.as_words(), $bits, &expected, "FixedBytes::repeat_byte");
      let fh = <$fh>::repeat_byte(byte);
      assert_words(fh.as_words(), $bits, &expected, "FixedHash::repeat_byte");
    }

    // `left_padding_from` and `right_padding_from`, valid and too long.
    let src_full = $samples.last().unwrap();
    for &len in &[0, $bytes.min(1), $bytes / 2, $bytes] {
      let slice = &src_full[$bytes - len..];
      let mut left = vec![0u8; $bytes - len];
      left.extend_from_slice(slice);
      let mut right = slice.to_vec();
      right.resize($bytes, 0);

      let fb_l = <$fb as FixedByteSeq>::left_padding_from(slice).unwrap();
      assert_words(fb_l.as_words(), $bits, &left, "FixedBytes::left_padding_from");
      let fb_r = <$fb as FixedByteSeq>::right_padding_from(slice).unwrap();
      assert_words(fb_r.as_words(), $bits, &right, "FixedBytes::right_padding_from");

      let fh_l = <$fh as FixedByteSeq>::left_padding_from(slice).unwrap();
      assert_words(fh_l.as_words(), $bits, &left, "FixedHash::left_padding_from");
      let fh_r = <$fh as FixedByteSeq>::right_padding_from(slice).unwrap();
      assert_words(fh_r.as_words(), $bits, &right, "FixedHash::right_padding_from");
    }
    let too_long = vec![0u8; $bytes + 1];
    assert!(<$fb as FixedByteSeq>::left_padding_from(&too_long).is_none());
    assert!(<$fb as FixedByteSeq>::right_padding_from(&too_long).is_none());
    assert!(<$fh as FixedByteSeq>::left_padding_from(&too_long).is_none());
    assert!(<$fh as FixedByteSeq>::right_padding_from(&too_long).is_none());

    // `swap_bytes`.
    for raw in $samples {
      let shared: bool = $shared;
      let fb = <$fb as FixedByteSeq>::try_from_slice(raw).unwrap();
      let witness = shared.then(|| (fb.clone(), core::ptr::from_ref(fb.as_words()), raw.clone()));
      let swapped_bytes: Vec<u8> = raw.iter().rev().copied().collect();
      let swapped = fb.swap_bytes();
      assert_words(swapped.as_words(), $bits, &swapped_bytes, "FixedBytes::swap_bytes");
      if let Some((kept, addr, before)) = witness {
        assert_eq!(core::ptr::from_ref(kept.as_words()), addr);
        assert_words(kept.as_words(), $bits, &before, "shared witness after swap_bytes");
        if size_of_val(swapped.as_words()) > 0 {
          assert_ne!(core::ptr::from_ref(swapped.as_words()), addr);
        }
      }

      let fh = <$fh as FixedByteSeq>::try_from_slice(raw).unwrap();
      let fh_swapped = fh.swap_bytes();
      assert_words(fh_swapped.as_words(), $bits, &swapped_bytes, "FixedHash::swap_bytes");
    }
  }};
  (@whole false, $fb:ty, $fh:ty, $bits:expr, $bytes:expr, $samples:expr, $shared:literal) => {};
  ($bits:ty, $pointer:ident, $limb:ty, $n:literal, $whole:ident, $shared:literal, $slim:expr) => {{
    type Fb = FixedBytes<$bits, $pointer<[$limb; $n]>>;
    type Fh = FixedHash<$bits, $pointer<[$limb; $n]>>;

    let shared: bool = $shared;
    let bits = Fb::BITS;
    let bytes = Fb::BYTES;
    let limb_bits = <$limb>::BITS;
    let samples = sample_wires(bits, $slim);
    let shifts = shift_amounts(bits, limb_bits);

    // Zero.
    let zero_wire = vec![0u8; bytes];
    assert_words(Fb::zero().as_words(), bits, &zero_wire, "FixedBytes::zero");
    assert_words(Fh::zero().as_words(), bits, &zero_wire, "FixedHash::zero");

    // Whole-byte operations.
    check_storage!(@whole $whole, Fb, Fh, bits, bytes, &samples, $shared);

    // Error paths on slice and hex inputs.
    if bytes > 0 {
      assert_eq!(
        <Fb as FixedByteSeq>::try_from_slice(&zero_wire[..bytes - 1]),
        Err(TryFromSliceError::Length),
      );
    }
    let mut long_slice = zero_wire.clone();
    long_slice.push(0);
    assert_eq!(
      <Fb as FixedByteSeq>::try_from_slice(&long_slice),
      Err(TryFromSliceError::Length),
    );
    let bad_len_hex = if bytes == 1 { "0x0000" } else { "0x00" };
    assert_eq!(Fb::try_from_hex_str(bad_len_hex), Err(ParseBytesError::Length));
    assert_eq!(bad_len_hex.parse::<Fb>(), Err(ParseBytesError::Length));
    assert_eq!(Fh::try_from_hex_str(bad_len_hex), Err(ParseBytesError::Length));
    assert_eq!(bad_len_hex.parse::<Fh>(), Err(ParseBytesError::Length));

    let bare_zero = model_hex(&zero_wire, "", false);
    assert_eq!(bare_zero.parse::<Fb>(), Err(ParseBytesError::Prefix));
    assert_eq!(bare_zero.parse::<Fh>(), Err(ParseBytesError::Prefix));

    if bytes > 0 {
      let mut bad_digit = model_hex(&zero_wire, "0x", false);
      bad_digit.pop();
      bad_digit.push('g');
      assert_eq!(Fb::try_from_hex_str(&bad_digit), Err(ParseBytesError::InvalidDigit));
      assert_eq!(bad_digit.parse::<Fb>(), Err(ParseBytesError::InvalidDigit));
      assert_eq!(Fh::try_from_hex_str(&bad_digit), Err(ParseBytesError::InvalidDigit));
      assert_eq!(bad_digit.parse::<Fh>(), Err(ParseBytesError::InvalidDigit));
    }

    if !bits.is_multiple_of(8) {
      let mut overflow = zero_wire.clone();
      overflow[0] = 1u8 << (bits % 8);
      assert_eq!(
        <Fb as FixedByteSeq>::try_from_slice(&overflow),
        Err(TryFromSliceError::Overflow),
      );
      assert_eq!(
        <Fh as FixedByteSeq>::try_from_slice(&overflow),
        Err(TryFromSliceError::Overflow),
      );
      let over_hex = model_hex(&overflow, "0x", false);
      assert_eq!(Fb::try_from_hex_str(&over_hex), Err(ParseBytesError::Overflow));
      assert_eq!(over_hex.parse::<Fb>(), Err(ParseBytesError::Overflow));
      assert_eq!(Fh::try_from_hex_str(&over_hex), Err(ParseBytesError::Overflow));
      assert_eq!(over_hex.parse::<Fh>(), Err(ParseBytesError::Overflow));
    }

    // Build all sample values and verify constructors, unary ops, shifts, rotations, reversals.
    let mut built_fb = Vec::with_capacity(samples.len());
    let mut built_fh = Vec::with_capacity(samples.len());
    let mut bit_models = Vec::with_capacity(samples.len());

    for raw in &samples {
      let model = model_from_be_bytes(raw, bits);
      assert_eq!(model_to_be_bytes(&model), *raw);

      let fb = <Fb as FixedByteSeq>::try_from_slice(raw).unwrap();
      assert_words(fb.as_words(), bits, raw, "FixedBytes::try_from_slice");

      let fh = <Fh as FixedByteSeq>::try_from_slice(raw).unwrap();
      assert_words(fh.as_words(), bits, raw, "FixedHash::try_from_slice");

      // Hex constructors (`0x`, `0X`, bare) and `FromStr`.
      let hex_lo = model_hex(raw, "0x", false);
      let hex_up = model_hex(raw, "0X", true);
      let hex_bare = model_hex(raw, "", false);
      assert_words(
        Fb::try_from_hex_str(&hex_lo).unwrap().as_words(),
        bits,
        raw,
        "FixedBytes::try_from_hex_str(0x)",
      );
      assert_words(
        Fb::try_from_hex_str(&hex_up).unwrap().as_words(),
        bits,
        raw,
        "FixedBytes::try_from_hex_str(0X)",
      );
      assert_words(
        Fb::try_from_hex_str(&hex_bare).unwrap().as_words(),
        bits,
        raw,
        "FixedBytes::try_from_hex_str(bare)",
      );
      assert_words(
        hex_lo.parse::<Fb>().unwrap().as_words(),
        bits,
        raw,
        "FixedBytes::from_str(0x)",
      );
      assert_words(
        hex_up.parse::<Fb>().unwrap().as_words(),
        bits,
        raw,
        "FixedBytes::from_str(0X)",
      );
      assert_words(
        Fh::try_from_hex_str(&hex_bare).unwrap().as_words(),
        bits,
        raw,
        "FixedHash::try_from_hex_str",
      );
      assert_words(
        hex_lo.parse::<Fh>().unwrap().as_words(),
        bits,
        raw,
        "FixedHash::from_str",
      );

      // `from_uint_be` exercises `from_le_words`.
      let uint = <Uint<$bits> as IntegerBytes>::checked_from_be_slice(raw).unwrap();
      assert_words(
        Fb::from_uint_be(uint).as_words(),
        bits,
        raw,
        "FixedBytes::from_uint_be",
      );
      assert_words(
        Fh::from_uint_be(uint).as_words(),
        bits,
        raw,
        "FixedHash::from_uint_be",
      );

      // Witness for shared pointers.
      let witness = shared.then(|| (fb.clone(), core::ptr::from_ref(fb.as_words())));

      // Bitwise NOT.
      let not_bits: Vec<bool> = model.iter().map(|&b| !b).collect();
      let not_wire = model_to_be_bytes(&not_bits);
      let not_fb = !&fb;
      assert_words(not_fb.as_words(), bits, &not_wire, "!&FixedBytes");
      assert_words((!&fh).as_words(), bits, &not_wire, "!&FixedHash");

      // Bit reversal.
      let rev_wire = model_to_be_bytes(&model_reverse_bits(&model));
      let rev_fb = fb.reverse_bits();
      assert_words(rev_fb.as_words(), bits, &rev_wire, "FixedBytes::reverse_bits");
      assert_words(fh.reverse_bits().as_words(), bits, &rev_wire, "FixedHash::reverse_bits");

      // Shifts and rotations across all boundary counts.
      for &n in &shifts {
        let shl_wire = model_to_be_bytes(&model_shl(&model, n));
        let shr_wire = model_to_be_bytes(&model_shr(&model, n));
        let rol_wire = model_to_be_bytes(&model_rotate_left(&model, n));
        let ror_wire = model_to_be_bytes(&model_rotate_right(&model, n));

        assert_words((&fb << n).as_words(), bits, &shl_wire, "&FixedBytes << n");
        assert_words((&fb >> n).as_words(), bits, &shr_wire, "&FixedBytes >> n");
        assert_words(fb.rotate_left(n).as_words(), bits, &rol_wire, "FixedBytes::rotate_left");
        assert_words(fb.rotate_right(n).as_words(), bits, &ror_wire, "FixedBytes::rotate_right");

        assert_words((&fh << n).as_words(), bits, &shl_wire, "&FixedHash << n");
        assert_words((&fh >> n).as_words(), bits, &shr_wire, "&FixedHash >> n");
        assert_words(fh.rotate_left(n).as_words(), bits, &rol_wire, "FixedHash::rotate_left");
        assert_words(fh.rotate_right(n).as_words(), bits, &ror_wire, "FixedHash::rotate_right");
      }

      if let Some((kept, addr)) = witness {
        assert_eq!(core::ptr::from_ref(kept.as_words()), addr);
        assert_words(kept.as_words(), bits, raw, "shared witness after unary/shift/rot");
        if size_of_val(not_fb.as_words()) > 0 {
          assert_ne!(core::ptr::from_ref(not_fb.as_words()), addr);
          assert_ne!(core::ptr::from_ref(rev_fb.as_words()), addr);
        }
      }

      built_fb.push(fb);
      built_fh.push(fh);
      bit_models.push(model);
    }

    // Binary bitwise ops, `xor_distance`, and `common_prefix_len`.
    for (i, ((fb_a, fh_a), bits_a)) in built_fb
      .iter()
      .zip(&built_fh)
      .zip(&bit_models)
      .enumerate()
    {
      for (j, ((fb_b, fh_b), bits_b)) in built_fb
        .iter()
        .zip(&built_fh)
        .zip(&bit_models)
        .enumerate()
      {
        if $slim && i != j && !(i + j).is_multiple_of(2) {
          continue;
        }
        let and_wire = model_to_be_bytes(
          &bits_a.iter().zip(bits_b).map(|(&x, &y)| x & y).collect::<Vec<_>>(),
        );
        let or_wire = model_to_be_bytes(
          &bits_a.iter().zip(bits_b).map(|(&x, &y)| x | y).collect::<Vec<_>>(),
        );
        let xor_wire = model_to_be_bytes(
          &bits_a.iter().zip(bits_b).map(|(&x, &y)| x ^ y).collect::<Vec<_>>(),
        );

        let fb_and = fb_a & fb_b;
        let fb_or = fb_a | fb_b;
        let fb_xor = fb_a ^ fb_b;
        assert_words(fb_and.as_words(), bits, &and_wire, "&FixedBytes & &FixedBytes");
        assert_words(fb_or.as_words(), bits, &or_wire, "&FixedBytes | &FixedBytes");
        assert_words(fb_xor.as_words(), bits, &xor_wire, "&FixedBytes ^ &FixedBytes");

        assert_words((fh_a & fh_b).as_words(), bits, &and_wire, "&FixedHash & &FixedHash");
        assert_words((fh_a | fh_b).as_words(), bits, &or_wire, "&FixedHash | &FixedHash");
        assert_words((fh_a ^ fh_b).as_words(), bits, &xor_wire, "&FixedHash ^ &FixedHash");
        assert_words(
          fh_a.xor_distance(fh_b).as_words(),
          bits,
          &xor_wire,
          "FixedHash::xor_distance",
        );
        assert_eq!(
          fh_a.common_prefix_len(fh_b),
          model_common_prefix_len(bits_a, bits_b),
          "FixedHash::common_prefix_len",
        );

        if shared && size_of::<[$limb; $n]>() > 0 {
          assert_ne!(
            core::ptr::from_ref(fb_and.as_words()),
            core::ptr::from_ref(fb_a.as_words()),
          );
          assert_ne!(
            core::ptr::from_ref(fb_or.as_words()),
            core::ptr::from_ref(fb_b.as_words()),
          );
        }
      }
    }
  }};
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn boxed_widths_limbs_and_spare_words() {
  // Representative Miri-safe core covering every limb width, spare words, and partial widths.
  check_storage!(U0, Box, u8, 0, true, false, cfg!(miri));
  check_storage!(U0, Box, u64, 2, true, false, cfg!(miri));
  check_storage!(U1, Box, u8, 2, false, false, cfg!(miri));
  check_storage!(U7, Box, u16, 2, false, false, cfg!(miri));
  check_storage!(U12, Box, u32, 2, false, false, cfg!(miri));
  check_storage!(U65, Box, u64, 2, false, false, cfg!(miri));
  check_storage!(U160, Box, u128, 2, true, false, cfg!(miri));
  check_storage!(U256, Box, u64, 5, true, false, cfg!(miri));

  if !cfg!(miri) {
    check_storage!(U1, Box, u128, 2, false, false, false);
    check_storage!(U7, Box, u8, 1, false, false, false);
    check_storage!(U8, Box, u8, 3, true, false, false);
    check_storage!(U8, Box, u16, 2, true, false, false);
    check_storage!(U12, Box, u8, 3, false, false, false);
    check_storage!(U12, Box, u16, 2, false, false, false);
    check_storage!(U63, Box, u8, 9, false, false, false);
    check_storage!(U63, Box, u32, 3, false, false, false);
    check_storage!(U63, Box, u64, 2, false, false, false);
    check_storage!(U64, Box, u8, 8, true, false, false);
    check_storage!(U64, Box, u16, 5, true, false, false);
    check_storage!(U64, Box, u32, 2, true, false, false);
    check_storage!(U64, Box, u64, 1, true, false, false);
    check_storage!(U64, Box, u128, 2, true, false, false);
    check_storage!(U65, Box, u8, 10, false, false, false);
    check_storage!(U65, Box, u16, 6, false, false, false);
    check_storage!(U65, Box, u32, 4, false, false, false);
    check_storage!(U65, Box, u128, 2, false, false, false);
    check_storage!(U127, Box, u8, 17, false, false, false);
    check_storage!(U127, Box, u64, 3, false, false, false);
    check_storage!(U127, Box, u128, 2, false, false, false);
    check_storage!(U128, Box, u16, 9, true, false, false);
    check_storage!(U128, Box, u64, 2, true, false, false);
    check_storage!(U128, Box, u128, 1, true, false, false);
    check_storage!(U160, Box, u8, 20, true, false, false);
    check_storage!(U160, Box, u8, 24, true, false, false);
    check_storage!(U160, Box, u32, 6, true, false, false);
    check_storage!(U160, Box, u64, 3, true, false, false);
    check_storage!(U200, Box, u8, 25, true, false, false);
    check_storage!(U200, Box, u16, 14, true, false, false);
    check_storage!(U200, Box, u64, 4, true, false, false);
    check_storage!(U256, Box, u8, 32, true, false, false);
    check_storage!(U256, Box, u32, 9, true, false, false);
    check_storage!(U256, Box, u64, 4, true, false, false);
    check_storage!(U256, Box, u128, 3, true, false, false);
    check_storage!(U512, Box, u8, 64, true, false, false);
    check_storage!(U512, Box, u64, 8, true, false, false);
    check_storage!(U512, Box, u64, 9, true, false, false);
    check_storage!(U512, Box, u128, 5, true, false, false);
    check_storage!(ByteWidthOf<255>, Box, u64, 33, true, false, true);
    check_storage!(U2048, Box, u64, 32, true, false, true);
    check_storage!(U2048, Box, u128, 17, true, false, true);
    check_storage!(U4096, Box, u64, 64, true, false, true);
    check_storage!(U4096, Box, u64, 65, true, false, true);
    check_storage!(U4096, Box, u128, 33, true, false, true);
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn boxed_physical_staging_boundaries() {
  // Physical payload sizes 255, 256, 257 and 511, 512, 513 bytes across the box staging edges.
  check_storage!(ByteWidthOf<255>, Box, u8, 255, true, false, true);
  check_storage!(U2048, Box, u8, 256, true, false, true);
  check_storage!(U2048, Box, u8, 257, true, false, true);
  check_storage!(U4096, Box, u8, 513, true, false, true);

  if !cfg!(miri) {
    check_storage!(ByteWidthOf<257>, Box, u8, 257, true, false, true);
    check_storage!(ByteWidthOf<511>, Box, u8, 511, true, false, true);
    check_storage!(U4096, Box, u8, 512, true, false, true);
    check_storage!(ByteWidthOf<513>, Box, u8, 513, true, false, true);
  }

  // Zero-copy `Box<[u8; N]> -> Vec<u8>` when wire bytes fill the array, and copy when padded.
  let filled = FixedBytes::<U2048, Box<[u8; 256]>>::repeat_byte(0x3c);
  let ptr = filled.as_slice().as_ptr();
  let vec = Vec::<u8>::from(filled);
  assert_eq!(vec.as_ptr(), ptr);
  assert_eq!(vec, vec![0x3c; 256]);

  let padded = FixedBytes::<U2048, Box<[u8; 257]>>::repeat_byte(0x7e);
  let vec = Vec::<u8>::from(padded);
  assert_eq!(vec, vec![0x7e; 256]);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn shared_rc_and_arc_direct_results() {
  check_storage!(U12, Rc, u8, 3, false, true, cfg!(miri));
  check_storage!(U65, Rc, u64, 2, false, true, cfg!(miri));
  check_storage!(U256, Rc, u64, 5, true, true, cfg!(miri));
  if !cfg!(miri) {
    check_storage!(U0, Rc, u8, 0, true, true, false);
    check_storage!(U160, Rc, u16, 11, true, true, false);
    check_storage!(U4096, Rc, u64, 65, true, true, true);
  }

  #[cfg(target_has_atomic = "ptr")]
  {
    check_storage!(U65, Arc, u32, 3, false, true, cfg!(miri));
    check_storage!(U160, Arc, u8, 24, true, true, cfg!(miri));
    if !cfg!(miri) {
      check_storage!(U12, Arc, u128, 2, false, true, false);
      check_storage!(U512, Arc, u64, 9, true, true, false);
      check_storage!(U4096, Arc, u8, 513, true, true, true);
    }
  }
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_direct_results() {
  check_storage!(U12, TriompheArc, u16, 2, false, true, cfg!(miri));
  check_storage!(U65, TriompheArc, u64, 2, false, true, cfg!(miri));
  check_storage!(U160, TriompheArc, u8, 24, true, true, cfg!(miri));
  if !cfg!(miri) {
    check_storage!(U0, TriompheArc, u8, 0, true, true, false);
    check_storage!(U256, TriompheArc, u128, 3, true, true, false);
    check_storage!(U4096, TriompheArc, u64, 65, true, true, true);
  }
}
