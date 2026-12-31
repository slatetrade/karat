use crate::int::limb_layer::tests::{limb_layer_tests, native_oracle, other_limb_tests};

// The tests that every instance shares, with their helpers and the imports that the tests below
// use as well.
limb_layer_tests!(unsigned);

// The helpers of the tests below, which compare the layer with native integers and with the layer
// for `[u64; N]`.
other_limb_tests!(unsigned);

native_oracle!(unsigned one_limb_matches_u8, u8, 1);
native_oracle!(unsigned two_limbs_match_u16, u16, 2);
native_oracle!(unsigned four_limbs_match_u32, u32, 4);
native_oracle!(unsigned eight_limbs_match_u64, u64, 8);
native_oracle!(unsigned sixteen_limbs_match_u128, u128, 16);

/// The spare byte exposes missed padding writes. The oracle computes in i32
/// and takes its low three bytes, independently of the limb layer.
#[test]
fn linear_dirty_destinations() {
  fn bytes(value: i32) -> [u8; 3] {
    let [a, b, c, _] = value.to_le_bytes();
    [a, b, c]
  }

  let stride = if cfg!(miri) {
    65536
  } else if bigint::tier().is_full() {
    1
  } else {
    101
  };
  for bits in 0..=16u32 {
    let mask = (1i32 << bits) - 1;
    let sign = (mask + 1) / 2;
    let signed = |v: i32| ((v & mask) ^ sign) - sign;
    let fits = |v: i32| signed(v) == v;
    for a in (0..=mask).step_by(stride).chain([0, sign, mask]) {
      let b = (a * 173 + 19) & mask;
      let (x, y) = (signed(a), signed(b));
      let (ua, ub, sa, sb) = (bytes(a), bytes(b), bytes(x), bytes(y));
      let n = a as u32 % (bits + 1);
      let k = if n == bits { 0 } else { n };
      for dirty in [[0; 3], [255; 3], [0x55, 0xaa, 0x55]] {
        let mut out = dirty;
        let flag = add_sub_bits_into::<3, false, true>(&mut out, Some(&sa), &sb, true, bits);
        assert_eq!((out, flag), (bytes(signed(x + y + 1)), !fits(x + y + 1)));
        out = dirty;
        let flag = add_sub_bits_into::<3, true, false>(&mut out, Some(&ua), &ub, true, bits);
        assert_eq!((out, flag), (bytes((a - b - 1) & mask), a <= b));
        out = dirty;
        let flag = add_sub_bits_into::<3, true, true>(&mut out, None, &sa, false, bits);
        assert_eq!((out, flag), (bytes(signed(-x)), !fits(-x)));
        out = dirty;
        let flag = add_sub_bits_into::<3, true, false>(&mut out, None, &ua, false, bits);
        assert_eq!((out, flag), (bytes((-a) & mask), a != 0));
        out = dirty;
        let order = mixed_into::<3, false, false>(Some(&mut out), &ua, &sb, bits);
        assert_eq!(order, (a + y).cmp(&(a + y).clamp(0, mask)));
        assert_eq!(out, bytes((a + y) & mask));
        out = dirty;
        let order = mixed_into::<3, true, true>(Some(&mut out), &sa, &ub, bits);
        assert_eq!(order.is_eq(), fits(x - b));
        assert_eq!(out, bytes(signed(x - b)));
        out = dirty;
        assert_eq!(
          signed_diff_into(Some(&mut out), &ua, &ub, bits),
          fits(a - b)
        );
        assert_eq!(out, bytes(signed(a - b)));

        macro_rules! check {
          ($expected:expr, $write:expr) => {{
            out = dirty;
            $write;
            assert_eq!(out, bytes($expected), "{}", stringify!($write));
          }};
        }
        check!(
          (a + b).min(mask),
          saturating_into::<3, false, false>(&mut out, &ua, &ub, bits)
        );
        check!(x & y, and_into(&mut out, &sa, &sb));
        check!(x | y, or_into(&mut out, &sa, &sb));
        check!(x ^ y, xor_into(&mut out, &sa, &sb));
        check!(!a & mask, not_into(&mut out, &ua, bits, false));
        check!(signed(!x), not_into(&mut out, &sa, bits, true));
        check!((x + y) / 2, midpoint_into(&mut out, &sa, &sb, true));
        check!((a + b) / 2, midpoint_into(&mut out, &ua, &ub, false));
        check!((x - y).abs(), abs_diff_into(&mut out, &sa, &sb, true));
        check!(x.signum(), signum_into(&mut out, &sa));
        check!(x.abs(), magnitude_into(&mut out, &sa));
        check!(-sign, bound_into(&mut out, bits, true, false));
        check!(mask - sign, bound_into(&mut out, bits, true, true));
        check!(mask, bound_into(&mut out, bits, false, true));
        check!(x, extract_into(&mut out, (a as u128) << 7, 7, bits, true));
        check!(
          signed(a.isolate_lowest_one()),
          isolate_into(&mut out, (a != 0).then_some(a.trailing_zeros()), bits, true)
        );
        check!(x >> n, shift_into::<3, false>(&mut out, &sa, n, bits, true));
        check!(
          signed(x << k),
          wrapping_shift_into::<3, true>(&mut out, &sa, n, bits, true)
        );
        check!(
          signed((a << k) | (a >> (bits - k))),
          rotate_into::<3, true>(&mut out, &sa, n, bits, true)
        );
        check!(
          signed((a >> k) | (a << (bits - k))),
          rotate_into::<3, false>(&mut out, &sa, n, bits, true)
        );
        let reversed = (a as u32).reverse_bits().unbounded_shr(32 - bits) as i32;
        check!(
          signed(reversed),
          reverse_into::<3, false>(&mut out, &sa, bits, true)
        );
        if bits.is_multiple_of(8) {
          let swapped = (a as u32).swap_bytes().unbounded_shr(32 - bits) as i32;
          check!(
            signed(swapped),
            reverse_into::<3, true>(&mut out, &sa, bits, true)
          );
        }
      }
    }
  }
}

/// Source overwrite kernels overwrite every limb, including spare limbs and partial-width padding,
/// regardless of prior dirty contents, and every returning form matches its `*_into` counterpart
/// across all five limb widths, short/full/overlong slices, LE/BE byte chunks, bounds, and
/// short (`<= 1024`-bit) vs wide (`> 1024`-bit) floats.
#[test]
fn sources_dirty_destinations() {
  use crate::int::signed::b8 as signed;

  let dirty_patterns = [[0u8; 3], [0xff; 3], [0x55, 0xaa, 0x55]];
  let slices: &[&[u8]] = &[
    &[],
    &[0],
    &[1],
    &[0x7f],
    &[0x80],
    &[0xff],
    &[0x55, 0xaa],
    &[0x00, 0x80],
    &[0xff, 0x7f],
    &[0x12, 0x34, 0x56],
    &[0xff, 0xff, 0xff],
    &[0x01, 0x00, 0x00, 0x00],
    &[0xfe, 0xff, 0xff, 0xff],
    &[0x00, 0x00, 0x00, 0x80],
  ];
  let rounded_cases: &[Rounded] = &[
    Rounded {
      negative: false,
      significand: 0,
      shift: 0,
    },
    Rounded {
      negative: true,
      significand: 0,
      shift: 40,
    },
    Rounded {
      negative: false,
      significand: 1,
      shift: 0,
    },
    Rounded {
      negative: true,
      significand: 1,
      shift: 0,
    },
    Rounded {
      negative: false,
      significand: 0x5a,
      shift: 3,
    },
    Rounded {
      negative: true,
      significand: 0x5a,
      shift: 3,
    },
    Rounded {
      negative: false,
      significand: 0x7f,
      shift: 0,
    },
    Rounded {
      negative: true,
      significand: 0x80,
      shift: 0,
    },
    Rounded {
      negative: false,
      significand: 0x100,
      shift: 7,
    },
    Rounded {
      negative: true,
      significand: 0x100,
      shift: 7,
    },
    Rounded {
      negative: false,
      significand: 0x5a3c,
      shift: 0,
    },
    Rounded {
      negative: true,
      significand: 0x5a3c,
      shift: 0,
    },
    Rounded {
      negative: false,
      significand: 1,
      shift: 16,
    },
    Rounded {
      negative: true,
      significand: 1,
      shift: 16,
    },
    Rounded {
      negative: false,
      significand: 0xffff,
      shift: 8,
    },
  ];
  let widths: &[u32] = if cfg!(miri) {
    &[0, 1, 7, 8, 12, 16, 24]
  } else {
    &[0, 1, 2, 7, 8, 9, 12, 15, 16, 23, 24]
  };

  for &bits in widths {
    for &dirty in &dirty_patterns {
      for is_signed in [false, true] {
        for max in [false, true] {
          let mut out = dirty;
          bound_into::<3>(&mut out, bits, is_signed, max);
          assert_eq!(out, bound_of_bits::<3>(bits, is_signed, max));
        }
      }
      assert_eq!(
        max_of_bits::<3>(bits),
        bound_of_bits::<3>(bits, false, true)
      );
      assert_eq!(
        signed::max_of_bits::<3>(bits),
        bound_of_bits::<3>(bits, true, true)
      );
      assert_eq!(
        signed::min_of_bits::<3>(bits),
        bound_of_bits::<3>(bits, true, false)
      );

      for &bytes in slices {
        for be in [false, true] {
          for fill in [0u8, 0xff] {
            let mut out = dirty;
            read_bytes_into::<3>(&mut out, bytes, be, fill);
            assert_eq!(out, read_bytes::<3>(bytes, be, fill));
          }
          let mut out = dirty;
          read_bytes_into::<3>(&mut out, bytes, be, 0);
          extend_assign(&mut out, bits, false);
          assert_eq!(out, wrapping_read_bytes::<3>(bytes, be, bits));

          let mut out = dirty;
          read_bytes_into::<3>(&mut out, bytes, be, slice::fill(bytes, be, true));
          extend_assign(&mut out, bits, true);
          assert_eq!(out, signed::wrapping_read_bytes::<3>(bytes, be, bits));

          let mut out = dirty;
          if slice::fits_bits(bytes, be, bits, false) {
            read_bytes_into::<3>(&mut out, bytes, be, 0);
            assert_eq!(checked_read_bytes::<3>(bytes, be, bits), Some(out));
          } else {
            assert_eq!(checked_read_bytes::<3>(bytes, be, bits), None);
            bound_into::<3>(&mut out, bits, false, true);
          }
          assert_eq!(out, saturating_read_bytes::<3>(bytes, be, bits));

          let mut out = dirty;
          let sfill = slice::fill(bytes, be, true);
          if slice::fits_bits(bytes, be, bits, true) {
            read_bytes_into::<3>(&mut out, bytes, be, sfill);
            assert_eq!(signed::checked_read_bytes::<3>(bytes, be, bits), Some(out));
          } else {
            assert_eq!(signed::checked_read_bytes::<3>(bytes, be, bits), None);
            bound_into::<3>(&mut out, bits, true, sfill == 0);
          }
          assert_eq!(out, signed::saturating_read_bytes::<3>(bytes, be, bits));
        }

        for fill in [0u8, 0xff] {
          let mut out = dirty;
          read_limbs_into::<3>(&mut out, bytes, fill);
          assert_eq!(out, read_limbs::<3>(bytes, fill));
        }
        let mut out = dirty;
        read_limbs_into::<3>(&mut out, bytes, 0);
        extend_assign(&mut out, bits, false);
        assert_eq!(out, wrapping_read_limbs::<3>(bytes, bits));

        let mut out = dirty;
        read_limbs_into::<3>(&mut out, bytes, limbs_fill(bytes, true));
        extend_assign(&mut out, bits, true);
        assert_eq!(out, signed::wrapping_read_limbs::<3>(bytes, bits));

        let mut out = dirty;
        if limbs_fit_bits(bytes, bits, false) {
          read_limbs_into::<3>(&mut out, bytes, 0);
          assert_eq!(checked_read_limbs::<3>(bytes, bits), Some(out));
        } else {
          assert_eq!(checked_read_limbs::<3>(bytes, bits), None);
          bound_into::<3>(&mut out, bits, false, true);
        }
        assert_eq!(out, saturating_read_limbs::<3>(bytes, bits));

        let mut out = dirty;
        let sfill = limbs_fill(bytes, true);
        if limbs_fit_bits(bytes, bits, true) {
          read_limbs_into::<3>(&mut out, bytes, sfill);
          assert_eq!(signed::checked_read_limbs::<3>(bytes, bits), Some(out));
        } else {
          assert_eq!(signed::checked_read_limbs::<3>(bytes, bits), None);
          bound_into::<3>(&mut out, bits, true, sfill == 0);
        }
        assert_eq!(out, signed::saturating_read_limbs::<3>(bytes, bits));
      }

      for &rounded in rounded_cases {
        for is_signed in [false, true] {
          let expected = if is_signed {
            signed::place_magnitude::<3>(rounded, bits)
          } else {
            place_magnitude::<3>(rounded, bits)
          };
          match crate::int::float::check_range(rounded, bits, is_signed) {
            Ok(()) => {
              let mut out = dirty;
              place_u64_into::<3>(&mut out, rounded, is_signed);
              assert_eq!(expected, Ok(out));
            }
            Err(err) => {
              assert_eq!(expected, Err(err));
            }
          }
        }
      }
    }
  }

  let wide_unsigned: &[Rounded<u128>] = &[
    Rounded {
      negative: false,
      significand: 0,
      shift: 0,
    },
    Rounded {
      negative: false,
      significand: 0,
      shift: 100,
    },
    Rounded {
      negative: false,
      significand: 1,
      shift: 0,
    },
    Rounded {
      negative: false,
      significand: 0x55aa33,
      shift: 0,
    },
    Rounded {
      negative: false,
      significand: 0xffffff,
      shift: 0,
    },
    Rounded {
      negative: false,
      significand: 1,
      shift: 23,
    },
    Rounded {
      negative: false,
      significand: 0x100,
      shift: 15,
    },
    Rounded {
      negative: false,
      significand: 0x5a,
      shift: 11,
    },
    Rounded {
      negative: false,
      significand: 0x1234,
      shift: 5,
    },
  ];
  let wide_signed: &[Rounded<u128>] = &[
    Rounded {
      negative: false,
      significand: 0,
      shift: 0,
    },
    Rounded {
      negative: true,
      significand: 0,
      shift: 100,
    },
    Rounded {
      negative: false,
      significand: 0x7fffff,
      shift: 0,
    },
    Rounded {
      negative: true,
      significand: 1,
      shift: 0,
    },
    Rounded {
      negative: true,
      significand: 0x100,
      shift: 7,
    },
    Rounded {
      negative: true,
      significand: 0x100,
      shift: 8,
    },
    Rounded {
      negative: true,
      significand: 0x100,
      shift: 15,
    },
    Rounded {
      negative: true,
      significand: 1,
      shift: 23,
    },
    Rounded {
      negative: true,
      significand: 0x5a,
      shift: 11,
    },
    Rounded {
      negative: true,
      significand: 0x55aa33,
      shift: 0,
    },
  ];
  for &dirty in &dirty_patterns {
    for &wide in wide_unsigned {
      let mut out = dirty;
      place_wide_into::<3>(&mut out, wide, false);
      assert_eq!(out, place_wide::<3>(wide));
    }
    for &wide in wide_signed {
      let mut out = dirty;
      place_wide_into::<3>(&mut out, wide, true);
      assert_eq!(out, signed::place_wide::<3>(wide));
    }
  }

  // Exercise every limb width (b8..b128): whole-limb vs partial-limb LE/BE chunks, `< N` / `== N`
  // / `> N` limb slices, zero-limb `N = 0` storage, bounds, and 64-bit / 128-bit float placement.
  macro_rules! check_limb_width {
    ($mod_name:ident, $limb:ident) => {{
      const LIMB_BYTES: usize = size_of::<$limb>();
      const LIMB_BITS: u32 = <$limb>::BITS;

      let ref_read_bytes = |bytes: &[u8], be: bool, fill: u8| -> [$limb; 3] {
        let mut expected = [0 as $limb; 3];
        for (i, slot) in expected.iter_mut().enumerate() {
          let mut word = 0 as $limb;
          for j in 0..LIMB_BYTES {
            let b = slice::byte(bytes, LIMB_BYTES * i + j, be, fill) as $limb;
            word |= b << (8 * j) as u32;
          }
          *slot = word;
        }
        expected
      };

      // `N = 0` empty storage: every source kernel handles zero limbs safely.
      for bytes in [&[][..], &[0], &[1], &[0xff]] {
        for be in [false, true] {
          for fill in [0u8, 0xff] {
            let mut out = [0 as $limb; 0];
            crate::int::unsigned::$mod_name::read_bytes_into::<0>(&mut out, bytes, be, fill);
            assert_eq!(
              out,
              crate::int::unsigned::$mod_name::read_bytes::<0>(bytes, be, fill)
            );
          }
          let empty = [0 as $limb; 0];
          assert_eq!(
            crate::int::unsigned::$mod_name::wrapping_read_bytes::<0>(bytes, be, 0),
            empty
          );
          assert_eq!(
            crate::int::signed::$mod_name::wrapping_read_bytes::<0>(bytes, be, 0),
            empty
          );
          assert_eq!(
            crate::int::unsigned::$mod_name::saturating_read_bytes::<0>(bytes, be, 0),
            empty
          );
          assert_eq!(
            crate::int::signed::$mod_name::saturating_read_bytes::<0>(bytes, be, 0),
            empty
          );
        }
      }
      for limbs in [&[][..], &[0 as $limb], &[1], &[<$limb>::MAX]] {
        let empty = [0 as $limb; 0];
        let mut out = empty;
        crate::int::unsigned::$mod_name::read_limbs_into::<0>(&mut out, limbs, 0);
        assert_eq!(
          out,
          crate::int::unsigned::$mod_name::read_limbs::<0>(limbs, 0)
        );
        assert_eq!(
          crate::int::unsigned::$mod_name::saturating_read_limbs::<0>(limbs, 0),
          empty
        );
        assert_eq!(
          crate::int::signed::$mod_name::saturating_read_limbs::<0>(limbs, 0),
          empty
        );
      }
      for is_signed in [false, true] {
        for max in [false, true] {
          let mut out = [0 as $limb; 0];
          crate::int::unsigned::$mod_name::bound_into::<0>(&mut out, 0, is_signed, max);
          assert_eq!(
            out,
            crate::int::unsigned::$mod_name::bound_of_bits::<0>(0, is_signed, max)
          );
        }
        let z64 = Rounded {
          negative: is_signed,
          significand: 0,
          shift: 17,
        };
        let mut out = [0 as $limb; 0];
        crate::int::unsigned::$mod_name::place_u64_into::<0>(&mut out, z64, is_signed);
        assert_eq!(
          if is_signed {
            crate::int::signed::$mod_name::place_magnitude::<0>(z64, 0)
          } else {
            crate::int::unsigned::$mod_name::place_magnitude::<0>(z64, 0)
          },
          Ok(out)
        );
        let z128 = Rounded {
          negative: is_signed,
          significand: 0u128,
          shift: 17,
        };
        crate::int::unsigned::$mod_name::place_wide_into::<0>(&mut out, z128, is_signed);
        assert_eq!(
          if is_signed {
            crate::int::signed::$mod_name::place_wide::<0>(z128)
          } else {
            crate::int::unsigned::$mod_name::place_wide::<0>(z128)
          },
          out
        );
      }

      // `N = 3`: dirty patterns, byte slices covering empty, partial-limb, whole-limb `< N`,
      // `== N`, and `> N`, plus limb slices covering `< N`, `== N`, and `> N`.
      let alt = [
        <$limb>::from_le_bytes([0x55; LIMB_BYTES]),
        <$limb>::from_le_bytes([0xaa; LIMB_BYTES]),
        <$limb>::from_le_bytes([0x55; LIMB_BYTES]),
      ];
      let dirties = [[0 as $limb; 3], [<$limb>::MAX; 3], alt];

      let mut lengths = vec![0, 1, LIMB_BYTES, 3 * LIMB_BYTES, 3 * LIMB_BYTES + 1];
      if LIMB_BYTES > 1 {
        lengths.extend([LIMB_BYTES + 1, 3 * LIMB_BYTES - 1]);
      }
      if !cfg!(miri) {
        lengths.extend([2 * LIMB_BYTES, 4 * LIMB_BYTES]);
        if LIMB_BYTES > 1 {
          lengths.extend([LIMB_BYTES - 1, 2 * LIMB_BYTES - 1]);
        }
      }
      let check_widths: &[u32] = if cfg!(miri) {
        &[0, 1, LIMB_BITS, 3 * LIMB_BITS - 1, 3 * LIMB_BITS]
      } else {
        &[
          0,
          1,
          LIMB_BITS - 1,
          LIMB_BITS,
          LIMB_BITS + 3,
          2 * LIMB_BITS,
          3 * LIMB_BITS - 1,
          3 * LIMB_BITS,
        ]
      };

      for &len in &lengths {
        for neg_top in [false, true] {
          let mut buf: Vec<u8> = (0..len).map(|k| ((k * 37 + 13) & 0x7f) as u8).collect();
          if let Some(first) = buf.first_mut()
            && neg_top
          {
            *first |= 0x80;
          }
          if let Some(last) = buf.last_mut()
            && neg_top
          {
            *last |= 0x80;
          }
          for &dirty in &dirties {
            for be in [false, true] {
              for fill in [0u8, 0xff] {
                let mut out = dirty;
                crate::int::unsigned::$mod_name::read_bytes_into::<3>(&mut out, &buf, be, fill);
                let ret = crate::int::unsigned::$mod_name::read_bytes::<3>(&buf, be, fill);
                let oracle = ref_read_bytes(&buf, be, fill);
                assert_eq!(out, oracle);
                assert_eq!(ret, oracle);
              }
              for &bits in check_widths {
                let mut out = dirty;
                crate::int::unsigned::$mod_name::read_bytes_into::<3>(&mut out, &buf, be, 0);
                crate::int::unsigned::$mod_name::extend_assign(&mut out, bits, false);
                assert_eq!(
                  out,
                  crate::int::unsigned::$mod_name::wrapping_read_bytes::<3>(&buf, be, bits)
                );

                let sfill = slice::fill(&buf, be, true);
                let mut out = dirty;
                crate::int::unsigned::$mod_name::read_bytes_into::<3>(&mut out, &buf, be, sfill);
                crate::int::unsigned::$mod_name::extend_assign(&mut out, bits, true);
                assert_eq!(
                  out,
                  crate::int::signed::$mod_name::wrapping_read_bytes::<3>(&buf, be, bits)
                );

                let mut out = dirty;
                if slice::fits_bits(&buf, be, bits, false) {
                  crate::int::unsigned::$mod_name::read_bytes_into::<3>(&mut out, &buf, be, 0);
                  assert_eq!(
                    crate::int::unsigned::$mod_name::checked_read_bytes::<3>(&buf, be, bits),
                    Some(out)
                  );
                } else {
                  assert_eq!(
                    crate::int::unsigned::$mod_name::checked_read_bytes::<3>(&buf, be, bits),
                    None
                  );
                  crate::int::unsigned::$mod_name::bound_into::<3>(&mut out, bits, false, true);
                }
                assert_eq!(
                  out,
                  crate::int::unsigned::$mod_name::saturating_read_bytes::<3>(&buf, be, bits)
                );

                let mut out = dirty;
                if slice::fits_bits(&buf, be, bits, true) {
                  crate::int::unsigned::$mod_name::read_bytes_into::<3>(&mut out, &buf, be, sfill);
                  assert_eq!(
                    crate::int::signed::$mod_name::checked_read_bytes::<3>(&buf, be, bits),
                    Some(out)
                  );
                } else {
                  assert_eq!(
                    crate::int::signed::$mod_name::checked_read_bytes::<3>(&buf, be, bits),
                    None
                  );
                  crate::int::unsigned::$mod_name::bound_into::<3>(
                    &mut out,
                    bits,
                    true,
                    sfill == 0,
                  );
                }
                assert_eq!(
                  out,
                  crate::int::signed::$mod_name::saturating_read_bytes::<3>(&buf, be, bits)
                );
              }
            }
          }
        }
      }

      for &len in &[0usize, 1, 2, 3, 4, 5] {
        for neg_top in [false, true] {
          let mut lbuf: Vec<$limb> = (0..len)
            .map(|k| {
              let byte = ((k * 29 + 7) & 0x7f) as u8;
              <$limb>::from_le_bytes([byte; LIMB_BYTES])
            })
            .collect();
          if let Some(last) = lbuf.last_mut()
            && neg_top
          {
            *last |= (1 as $limb) << (LIMB_BITS - 1);
          }
          for &dirty in &dirties {
            for fill in [0 as $limb, <$limb>::MAX] {
              let mut out = dirty;
              crate::int::unsigned::$mod_name::read_limbs_into::<3>(&mut out, &lbuf, fill);
              assert_eq!(
                out,
                crate::int::unsigned::$mod_name::read_limbs::<3>(&lbuf, fill)
              );
            }
            for &bits in check_widths {
              let mut out = dirty;
              crate::int::unsigned::$mod_name::read_limbs_into::<3>(&mut out, &lbuf, 0);
              crate::int::unsigned::$mod_name::extend_assign(&mut out, bits, false);
              assert_eq!(
                out,
                crate::int::unsigned::$mod_name::wrapping_read_limbs::<3>(&lbuf, bits)
              );

              let sfill = crate::int::unsigned::$mod_name::limbs_fill(&lbuf, true);
              let mut out = dirty;
              crate::int::unsigned::$mod_name::read_limbs_into::<3>(&mut out, &lbuf, sfill);
              crate::int::unsigned::$mod_name::extend_assign(&mut out, bits, true);
              assert_eq!(
                out,
                crate::int::signed::$mod_name::wrapping_read_limbs::<3>(&lbuf, bits)
              );

              let mut out = dirty;
              if crate::int::unsigned::$mod_name::limbs_fit_bits(&lbuf, bits, false) {
                crate::int::unsigned::$mod_name::read_limbs_into::<3>(&mut out, &lbuf, 0);
                assert_eq!(
                  crate::int::unsigned::$mod_name::checked_read_limbs::<3>(&lbuf, bits),
                  Some(out)
                );
              } else {
                assert_eq!(
                  crate::int::unsigned::$mod_name::checked_read_limbs::<3>(&lbuf, bits),
                  None
                );
                crate::int::unsigned::$mod_name::bound_into::<3>(&mut out, bits, false, true);
              }
              assert_eq!(
                out,
                crate::int::unsigned::$mod_name::saturating_read_limbs::<3>(&lbuf, bits)
              );

              let mut out = dirty;
              if crate::int::unsigned::$mod_name::limbs_fit_bits(&lbuf, bits, true) {
                crate::int::unsigned::$mod_name::read_limbs_into::<3>(&mut out, &lbuf, sfill);
                assert_eq!(
                  crate::int::signed::$mod_name::checked_read_limbs::<3>(&lbuf, bits),
                  Some(out)
                );
              } else {
                assert_eq!(
                  crate::int::signed::$mod_name::checked_read_limbs::<3>(&lbuf, bits),
                  None
                );
                crate::int::unsigned::$mod_name::bound_into::<3>(&mut out, bits, true, sfill == 0);
              }
              assert_eq!(
                out,
                crate::int::signed::$mod_name::saturating_read_limbs::<3>(&lbuf, bits)
              );
            }
          }
        }
      }

      // Bounds across all widths for `N = 3`.
      for &bits in check_widths {
        for &dirty in &dirties {
          for is_signed in [false, true] {
            for max in [false, true] {
              let mut out = dirty;
              crate::int::unsigned::$mod_name::bound_into::<3>(&mut out, bits, is_signed, max);
              assert_eq!(
                out,
                crate::int::unsigned::$mod_name::bound_of_bits::<3>(bits, is_signed, max)
              );
            }
          }
        }
      }

      // Floats (`place_u64_into` vs `place_magnitude`, `place_wide_into` vs `place_wide`) on `N = 3`.
      let full_bits = 3 * LIMB_BITS;
      let float_cases = [
        Rounded {
          negative: false,
          significand: 0,
          shift: 0,
        },
        Rounded {
          negative: true,
          significand: 0,
          shift: full_bits + 7,
        },
        Rounded {
          negative: false,
          significand: 1,
          shift: 0,
        },
        Rounded {
          negative: true,
          significand: 1,
          shift: 0,
        },
        Rounded {
          negative: false,
          significand: 0x55,
          shift: LIMB_BITS.saturating_sub(3),
        },
        Rounded {
          negative: true,
          significand: 0x55,
          shift: LIMB_BITS.saturating_sub(3),
        },
        Rounded {
          negative: true,
          significand: 1,
          shift: full_bits - 1,
        },
        Rounded {
          negative: false,
          significand: 1,
          shift: full_bits - 1,
        },
      ];
      for &dirty in &dirties {
        for &r in &float_cases {
          for is_signed in [false, true] {
            if crate::int::float::check_range(r, full_bits, is_signed).is_ok() {
              let mut out = dirty;
              crate::int::unsigned::$mod_name::place_u64_into::<3>(&mut out, r, is_signed);
              let ret = if is_signed {
                crate::int::signed::$mod_name::place_magnitude::<3>(r, full_bits)
              } else {
                crate::int::unsigned::$mod_name::place_magnitude::<3>(r, full_bits)
              };
              assert_eq!(ret, Ok(out));

              let w = Rounded {
                negative: r.negative,
                significand: u128::from(r.significand),
                shift: r.shift,
              };
              let mut wout = dirty;
              crate::int::unsigned::$mod_name::place_wide_into::<3>(&mut wout, w, is_signed);
              let wret = if is_signed {
                crate::int::signed::$mod_name::place_wide::<3>(w)
              } else {
                crate::int::unsigned::$mod_name::place_wide::<3>(w)
              };
              assert_eq!(wret, wout);
              assert_eq!(wout, out);
            }
          }
        }
      }
    }};
  }

  check_limb_width!(b8, u8);
  check_limb_width!(b16, u16);
  check_limb_width!(b32, u32);
  check_limb_width!(b64, u64);
  check_limb_width!(b128, u128);

  // Short (`<= 1024`-bit) vs wide (`> 1024`-bit) boundary coverage for `u64`, `u128`, and `u8`
  // floats, plus `N = 32` (2048-bit) limb slices and `N = 17` (1088-bit) bounds/bytes.
  macro_rules! check_u64_width {
    ($n:literal) => {{
      const BITS: u32 = ($n as u32) * 64;
      let mut alt = [0u64; $n];
      for (i, slot) in alt.iter_mut().enumerate() {
        *slot = if i.is_multiple_of(2) {
          0x5555_5555_5555_5555
        } else {
          0xaaaa_aaaa_aaaa_aaaa
        };
      }
      let dirties = [[0u64; $n], [u64::MAX; $n], alt];
      let cases = [
        Rounded {
          negative: false,
          significand: 0,
          shift: 0,
        },
        Rounded {
          negative: true,
          significand: 0,
          shift: 900,
        },
        Rounded {
          negative: false,
          significand: 1,
          shift: 0,
        },
        Rounded {
          negative: true,
          significand: 1,
          shift: 0,
        },
        // `sig << offset == 0` in the low limb, with `high == 1` in the next limb.
        Rounded {
          negative: false,
          significand: 1u64 << 52,
          shift: 12,
        },
        Rounded {
          negative: true,
          significand: 1u64 << 52,
          shift: 12,
        },
        // Unaligned 64-bit significand crossing two 64-bit limbs.
        Rounded {
          negative: false,
          significand: 0x1234_5678_9abc_def1,
          shift: 63,
        },
        Rounded {
          negative: true,
          significand: 0x1234_5678_9abc_def1,
          shift: 63,
        },
        // Top-limb `INT_MIN = -2^(BITS - 1)` where `offset != 0` and `high == 0` at `start == N - 1`.
        Rounded {
          negative: true,
          significand: 1u64 << 52,
          shift: BITS - 53,
        },
        Rounded {
          negative: false,
          significand: 1u64 << 52,
          shift: BITS - 53,
        },
        Rounded {
          negative: false,
          significand: u64::MAX,
          shift: BITS - 64,
        },
      ];
      for &dirty in &dirties {
        for &r in &cases {
          for is_signed in [false, true] {
            let expected = if is_signed {
              crate::int::signed::b64::place_magnitude::<$n>(r, BITS)
            } else {
              crate::int::unsigned::b64::place_magnitude::<$n>(r, BITS)
            };
            match crate::int::float::check_range(r, BITS, is_signed) {
              Ok(()) => {
                let mut out = dirty;
                crate::int::unsigned::b64::place_u64_into::<$n>(&mut out, r, is_signed);
                assert_eq!(expected, Ok(out));

                let w = Rounded {
                  negative: r.negative,
                  significand: u128::from(r.significand),
                  shift: r.shift,
                };
                let mut wout = dirty;
                crate::int::unsigned::b64::place_wide_into::<$n>(&mut wout, w, is_signed);
                let wret = if is_signed {
                  crate::int::signed::b64::place_wide::<$n>(w)
                } else {
                  crate::int::unsigned::b64::place_wide::<$n>(w)
                };
                assert_eq!(wret, wout);
                assert_eq!(wout, out);
              }
              Err(err) => assert_eq!(expected, Err(err)),
            }
          }
        }
        // Full 113-bit significand via `place_wide` / `place_wide_into`.
        let wide113 = (1u128 << 112) | 0xdead_beef_cafe_babe;
        for negative in [false, true] {
          for shift in [0u32, 13, 64, BITS - 114] {
            let w = Rounded {
              negative,
              significand: wide113,
              shift,
            };
            for is_signed in [false, true] {
              if negative && !is_signed {
                continue;
              }
              let mut out = dirty;
              crate::int::unsigned::b64::place_wide_into::<$n>(&mut out, w, is_signed);
              let ret = if is_signed {
                crate::int::signed::b64::place_wide::<$n>(w)
              } else {
                crate::int::unsigned::b64::place_wide::<$n>(w)
              };
              assert_eq!(ret, out);
            }
          }
        }
        // Bounds at full and partial widths.
        for &bits in &[0u32, 1, BITS - 7, BITS] {
          for is_signed in [false, true] {
            for max in [false, true] {
              let mut out = dirty;
              crate::int::unsigned::b64::bound_into::<$n>(&mut out, bits, is_signed, max);
              assert_eq!(
                out,
                crate::int::unsigned::b64::bound_of_bits::<$n>(bits, is_signed, max)
              );
            }
          }
        }
      }
    }};
  }

  check_u64_width!(4);
  check_u64_width!(16);
  check_u64_width!(17);

  // `N = 32` (2048 bits): `< N`, `== N`, and `> N` limb slices on dirty destinations.
  {
    let mut alt = [0u64; 32];
    for (i, slot) in alt.iter_mut().enumerate() {
      *slot = if i.is_multiple_of(2) {
        0x5555_5555_5555_5555
      } else {
        0xaaaa_aaaa_aaaa_aaaa
      };
    }
    let dirties = [[0u64; 32], [u64::MAX; 32], alt];
    for &len in &[0usize, 17, 32, 33] {
      let src: Vec<u64> = (0..len)
        .map(|k| 0x0102_0304_0506_0700u64.wrapping_add(k as u64))
        .collect();
      for &dirty in &dirties {
        for fill in [0u64, u64::MAX] {
          let mut out = dirty;
          crate::int::unsigned::b64::read_limbs_into::<32>(&mut out, &src, fill);
          assert_eq!(out, crate::int::unsigned::b64::read_limbs::<32>(&src, fill));
        }
        let mut out = dirty;
        crate::int::unsigned::b64::read_limbs_into::<32>(&mut out, &src, 0);
        crate::int::unsigned::b64::extend_assign(&mut out, 2048, false);
        assert_eq!(
          out,
          crate::int::unsigned::b64::wrapping_read_limbs::<32>(&src, 2048)
        );
      }
    }
  }

  // `u128` across `N = 8` (1024-bit small boundary) and `N = 9` (1152-bit wide path).
  macro_rules! check_u128_width {
    ($n:literal) => {{
      const BITS: u32 = ($n as u32) * 128;
      let dirties = [
        [0u128; $n],
        [u128::MAX; $n],
        [0x5555_aaaa_5555_aaaa_u128; $n],
      ];
      let cases = [
        Rounded {
          negative: false,
          significand: 0,
          shift: 0,
        },
        Rounded {
          negative: true,
          significand: 0,
          shift: 500,
        },
        Rounded {
          negative: true,
          significand: u64::MAX,
          shift: 64,
        },
        Rounded {
          negative: true,
          significand: u64::MAX,
          shift: 65,
        },
        Rounded {
          negative: false,
          significand: u64::MAX,
          shift: 127,
        },
        Rounded {
          negative: true,
          significand: 1u64 << 63,
          shift: BITS - 64,
        },
      ];
      for &dirty in &dirties {
        for &r in &cases {
          for is_signed in [false, true] {
            if crate::int::float::check_range(r, BITS, is_signed).is_ok() {
              let mut out = dirty;
              crate::int::unsigned::b128::place_u64_into::<$n>(&mut out, r, is_signed);
              let ret = if is_signed {
                crate::int::signed::b128::place_magnitude::<$n>(r, BITS)
              } else {
                crate::int::unsigned::b128::place_magnitude::<$n>(r, BITS)
              };
              assert_eq!(ret, Ok(out));

              let w = Rounded {
                negative: r.negative,
                significand: u128::from(r.significand),
                shift: r.shift,
              };
              let mut wout = dirty;
              crate::int::unsigned::b128::place_wide_into::<$n>(&mut wout, w, is_signed);
              let wret = if is_signed {
                crate::int::signed::b128::place_wide::<$n>(w)
              } else {
                crate::int::unsigned::b128::place_wide::<$n>(w)
              };
              assert_eq!(wret, wout);
              assert_eq!(wout, out);
            }
          }
        }
      }
    }};
  }
  check_u128_width!(8);
  check_u128_width!(9);

  // `u8` at `N = 129` (1032 bits > 1024 bits) exercises the `Limb::BITS < 64` wide float path.
  {
    const BITS: u32 = 129 * 8;
    let dirties = [[0u8; 129], [0xff; 129], [0x5a; 129]];
    let cases = [
      Rounded {
        negative: false,
        significand: 0,
        shift: 0,
      },
      Rounded {
        negative: true,
        significand: 0,
        shift: 400,
      },
      Rounded {
        negative: false,
        significand: 0x1234_5678_9abc_def1,
        shift: 3,
      },
      Rounded {
        negative: true,
        significand: 0x1234_5678_9abc_def1,
        shift: 3,
      },
      Rounded {
        negative: true,
        significand: 1u64 << 52,
        shift: BITS - 53,
      },
    ];
    for &dirty in &dirties {
      for &r in &cases {
        for is_signed in [false, true] {
          if crate::int::float::check_range(r, BITS, is_signed).is_ok() {
            let mut out = dirty;
            place_u64_into::<129>(&mut out, r, is_signed);
            let ret = if is_signed {
              signed::place_magnitude::<129>(r, BITS)
            } else {
              place_magnitude::<129>(r, BITS)
            };
            assert_eq!(ret, Ok(out));

            let w = Rounded {
              negative: r.negative,
              significand: u128::from(r.significand),
              shift: r.shift,
            };
            let mut wout = dirty;
            place_wide_into::<129>(&mut wout, w, is_signed);
            let wret = if is_signed {
              signed::place_wide::<129>(w)
            } else {
              place_wide::<129>(w)
            };
            assert_eq!(wret, wout);
            assert_eq!(wout, out);
          }
        }
      }
    }
  }
}

/// Steps whose window has the divisor's top limb on top, where the quotient of the window's top two
/// limbs by that limb, `2^8` or `2^8 + 1`, does not fit a limb, and the three-by-two step divides
/// the window as any other.
#[test]
fn division_estimates_reach_two_pow_8() {
  division_with_equal_top_limbs();
}

#[test]
fn groups_of_eight_limbs_match_the_u64_layer() {
  matches_the_u64_layer::<8, 1>();
  matches_the_u64_layer::<16, 2>();
  matches_the_u64_layer::<24, 3>();
  matches_the_u64_layer::<32, 4>();
  matches_the_u64_layer::<64, 8>();
}

/// Every pair of one-limb values against `u8`, and every value against `u8` and the native lower
/// layer for `u8`, or under Miri, which runs them slowly, every 61st pair and every 7th value, with
/// the limits and the values next to them, which a stride may skip, and their pairs.
#[test]
fn every_one_limb_value_matches_u8() {
  let (pair_step, value_step) = if cfg!(miri) { (61, 7) } else { (1, 1) };
  let ends = [0, 1, u8::MAX - 1, u8::MAX];
  let end_pairs = ends
    .iter()
    .flat_map(|&a| ends.iter().map(move |&b| u16::from_le_bytes([a, b])));
  for pair in bigint::with_ends((0..=u16::MAX).step_by(pair_step), end_pairs) {
    let [a, b] = pair.to_le_bytes();
    assert_eq!(cmp(&[a], &[b]), a.cmp(&b));
    assert_eq!(le(&[a], &[b]), a <= b);
    let (sum, carry) = a.overflowing_add(b);
    assert_eq!(overflowing_add(&[a], &[b]), ([sum], carry));
    let (difference, borrow) = a.overflowing_sub(b);
    assert_eq!(overflowing_sub(&[a], &[b]), ([difference], borrow));
    assert_eq!(checked_add(&[a], &[b]), a.checked_add(b).map(|sum| [sum]));
    assert_eq!(
      checked_sub(&[a], &[b]),
      a.checked_sub(b).map(|difference| [difference])
    );
    if let Some(product) = a.checked_mul(b) {
      assert_eq!(mul(&[a], &[b]), [product]);
    }
    if b != 0 {
      assert_eq!(div_rem(&[a], &[b]), ([a / b], [a % b]), "{a} / {b}");
      for mode in bigint::MODES {
        let (rounded, remainder, away) = crate::int::u8::round_div(a, b, mode);
        assert_eq!(
          round_div(&[a], &[b], mode),
          ([rounded], [remainder], away),
          "{a} / {b}, {mode:?}"
        );
      }
    }
  }
  for a in bigint::with_ends((0..=u8::MAX).step_by(value_step), ends) {
    assert_eq!(is_zero(&[a]), a == 0);
    assert_eq!(is_positive(&[a]), a > 0);
    // Up to two exponents beyond the largest power of ten that a `u8` holds, `10^2`.
    for exp in 0..=4 {
      let power = 10u32.pow(exp);
      let product = u8::try_from(u32::from(a) * power).ok();
      assert_eq!(
        checked_mul_pow10(&[a], exp),
        product.map(|product| [product])
      );
      if let Some(product) = product {
        assert_eq!(mul_pow10(&[a], exp), [product]);
      }
      let (quotient, remainder) = (u32::from(a) / power, u32::from(a) % power);
      assert_eq!(
        div_rem_pow10(&[a], exp),
        ([quotient as u8], [remainder as u8])
      );
    }
    let mut buf = [0xff; DIGITS_PER_LIMB];
    let start = write_digits_into(&[a], &mut buf);
    assert_eq!(&buf[start..], a.to_string().as_bytes());
    assert_eq!(push_digits(&[0], &buf, start, buf.len()), [a]);
    // Every width from zero bits to one bit more than the limb.
    for bits in 0..=9 {
      assert_eq!(
        fits_bits(&[a], bits),
        u32::from(a) < 1 << bits,
        "{a} in {bits} bits"
      );
    }
  }
  for bits in 0..=8 {
    assert_eq!(max_of_bits::<1>(bits), [((1u32 << bits) - 1) as u8]);
  }
}

/// The two-by-one step at every divisor whose top bit is set and every low limb, with the high
/// limbs 0, 1, half the divisor and one below it, against `u16`: 131,072 steps.
#[test]
fn two_by_one_steps_match_u16() {
  for d in 128..=u8::MAX {
    let v = reciprocal(d);
    for u1 in [0, 1, d / 2, d - 1] {
      for u0 in 0..=u8::MAX {
        let dividend = u16::from(u1) << 8 | u16::from(u0);
        let divisor = u16::from(d);
        assert_eq!(
          div_2by1(u1, u0, d, v),
          ((dividend / divisor) as u8, (dividend % divisor) as u8),
          "{dividend} / {d}"
        );
      }
    }
  }
}

/// `div_rem_limb` of three limbs, which divides by the reciprocal, against `u32`: every low limb
/// under a top limb of 1, 128 or 255 and a middle limb of 0, 1, 128 or 255, by every divisor,
/// 783,360 divisions, or under Miri every 7th low limb and every 61st divisor, with the ends that a
/// stride may skip.
#[test]
fn three_limbs_by_every_divisor_match_u32() {
  let (low_step, divisor_step) = if cfg!(miri) { (7, 61) } else { (1, 1) };
  let lows = bigint::with_ends((0..=u8::MAX).step_by(low_step), [0, u8::MAX]);
  let divisors = bigint::with_ends((1..=u8::MAX).step_by(divisor_step), [1, 128, u8::MAX]);
  for top in [1, 128, u8::MAX] {
    for middle in [0, 1, 128, u8::MAX] {
      for &low in &lows {
        let value = u32::from_le_bytes([low, middle, top, 0]);
        for &divisor in &divisors {
          let [q0, q1, q2, _] = (value / u32::from(divisor)).to_le_bytes();
          assert_eq!(
            div_rem_limb(&[low, middle, top], divisor),
            ([q0, q1, q2], (value % u32::from(divisor)) as u8),
            "{value} / {divisor}"
          );
        }
      }
    }
  }
}

/// `reciprocal_pair` and `quotient_limb` at every pair whose top bit is set, against `u32`: the
/// windows whose top two limbs are `(0, 0)`, `(0, MAX)`, `(d1 - 1, MAX)`, and when `d0 > 0`
/// `(d1, 0)` and `(d1, d0 - 1)`, over the low limbs 0, 1 and `MAX`, 490,752 steps, or under Miri
/// every 61st pair.
#[test]
fn quotient_limb_at_every_u8_pair() {
  let step = if cfg!(miri) { 61 } else { 1 };
  for pair in (0x8000..=u16::MAX).step_by(step) {
    let [d0, d1] = pair.to_le_bytes();
    let divisor = u32::from(pair);
    let v = reciprocal_pair(d1, d0);
    assert_eq!(
      u32::from(v),
      ((1 << 24) - 1) / divisor - (1 << 8),
      "{pair:#x}"
    );
    let mut tops = vec![(0, 0), (0, u8::MAX), (d1 - 1, u8::MAX)];
    if d0 > 0 {
      tops.extend([(d1, 0), (d1, d0 - 1)]);
    }
    for (u2, u1) in tops {
      for u0 in [0, 1, u8::MAX] {
        let window = u32::from_le_bytes([u0, u1, u2, 0]);
        let remainder = window % divisor;
        assert_eq!(
          quotient_limb(u2, u1, u0, d1, d0, v),
          (
            (window / divisor) as u8,
            (remainder >> 8) as u8,
            remainder as u8
          ),
          "{window:#x} / {pair:#x}"
        );
      }
    }
  }
}

/// `value`, below `2^16`, in two limbs, least significant first.
fn two_limbs(value: u32) -> [u8; 2] {
  (value as u16).to_le_bytes()
}

/// `exact` modulo `2^bits`, and whether it is outside the range of `bits` bits.
fn wrapped(exact: i64, bits: u32) -> (u32, bool) {
  let modulus = 1 << bits;
  (
    exact.rem_euclid(modulus) as u32,
    !(0..modulus).contains(&exact),
  )
}

/// Checks the arithmetic of `bits` bits, at most 16, on `a` and `b` against `i64`: in one limb
/// when `bits` is at most 8, and in two limbs.
fn check_arithmetic_bits(a: u32, b: u32, bits: u32) {
  type One = fn(&[u8; 1], &[u8; 1], u32) -> ([u8; 1], bool);
  type Two = fn(&[u8; 2], &[u8; 2], u32) -> ([u8; 2], bool);
  let (wide_a, wide_b) = (i64::from(a), i64::from(b));
  let operations: [(i64, char, One, Two); 3] = [
    (
      wide_a + wide_b,
      '+',
      overflowing_add_bits,
      overflowing_add_bits,
    ),
    (
      wide_a - wide_b,
      '-',
      overflowing_sub_bits,
      overflowing_sub_bits,
    ),
    (
      wide_a * wide_b,
      '*',
      overflowing_mul_bits,
      overflowing_mul_bits,
    ),
  ];
  for (exact, op, one, two) in operations {
    let (result, overflow) = wrapped(exact, bits);
    if bits <= 8 {
      assert_eq!(
        one(&[a as u8], &[b as u8], bits),
        ([result as u8], overflow),
        "{a} {op} {b} in {bits} bits"
      );
    }
    assert_eq!(
      two(&two_limbs(a), &two_limbs(b), bits),
      (two_limbs(result), overflow),
      "{a} {op} {b} in {bits} bits"
    );
  }
}

/// Checks the negation of `bits` bits, at most 16, of `a` against `i64`, as
/// [`check_arithmetic_bits`] does.
fn check_negation_bits(a: u32, bits: u32) {
  let (result, overflow) = wrapped(-i64::from(a), bits);
  if bits <= 8 {
    assert_eq!(
      overflowing_neg_bits(&[a as u8], bits),
      ([result as u8], overflow),
      "-{a} in {bits} bits"
    );
  }
  assert_eq!(
    overflowing_neg_bits(&two_limbs(a), bits),
    (two_limbs(result), overflow),
    "-{a} in {bits} bits"
  );
}

/// The values of `bits` bits, at most 16, that a stride may skip: the limits and the values next
/// to them.
fn ends_of(bits: u32) -> Vec<u32> {
  let max: u32 = (1 << bits) - 1;
  [0, 1, max.saturating_sub(1), max]
    .into_iter()
    .filter(|&value| value <= max)
    .collect()
}

/// Every pair of values of each width from zero to 8 bits, in one and in two limbs, against `i64`,
/// or under Miri every 61st pair and the pairs of the ends.
#[test]
fn arithmetic_of_every_pair_up_to_8_bits() {
  let step = if cfg!(miri) { 61 } else { 1 };
  for bits in 0..=8 {
    let count = 1 << bits;
    for a in 0..count {
      check_negation_bits(a, bits);
    }
    let ends = ends_of(bits);
    let end_pairs = ends
      .iter()
      .flat_map(|&a| ends.iter().map(move |&b| a * count + b));
    for pair in bigint::with_ends((0..count * count).step_by(step), end_pairs) {
      check_arithmetic_bits(pair / count, pair % count, bits);
    }
  }
}

/// Every value of each width from 9 to 16 bits, in two limbs, against the structured operands of
/// that width, against `i64`, or under Miri every 61st value and the ends at 9 and 16 bits.
#[test]
fn arithmetic_of_9_to_16_bits_against_structured_operands() {
  let (widths, step) = if cfg!(miri) {
    (vec![9, 16], 61)
  } else {
    ((9..=16).collect(), 1)
  };
  for bits in widths {
    let operands = bigint::structured_patterns(bits);
    for a in bigint::with_ends((0..1 << bits).step_by(step), ends_of(bits)) {
      check_negation_bits(a, bits);
      for &b in &operands {
        check_arithmetic_bits(a, b as u32, bits);
      }
    }
  }
}

/// `is_one` of every value of one and of two limbs, or under Miri of every 7th and of the ends.
#[test]
fn one_of_every_value() {
  let step = if cfg!(miri) { 7 } else { 1 };
  let ends = ends_of(16).into_iter().map(|value| value as u16);
  for value in bigint::with_ends((0..=u16::MAX).step_by(step), ends) {
    assert_eq!(is_one(&value.to_le_bytes()), value == 1, "{value}");
    if let Ok(limb) = u8::try_from(value) {
      assert_eq!(is_one(&[limb]), value == 1, "{value}");
    }
  }
  assert!(!is_one::<0>(&[]));
}

/// `multiply` of one limb by one limb of `u8` for all 65,536 pairs, against `u16`.
#[test]
fn one_limb_multiply_matches_u16() {
  for a in 0..=u8::MAX {
    for b in 0..=u8::MAX {
      let mut product = [0; 2];
      multiply(&mut product, &[a], &[b], &mut [], THRESHOLDS);
      assert_eq!(
        u16::from_le_bytes(product),
        u16::from(a) * u16::from(b),
        "{a} * {b}"
      );
    }
  }
}

/// A spare byte tracks stale padding. Every operation starts dirty, including
/// both outputs of the same carry and the zero or saturated alternatives.
#[test]
fn product_dirty_destinations() {
  fn bytes(x: i64) -> [u8; 3] {
    let b = x.to_le_bytes();
    [b[0], b[1], b[2]]
  }

  fn check<const SIGNED: bool>(bits: u32, a: i64, b: i64) {
    let mask = (1i64 << bits) - 1;
    let sign = if SIGNED { (mask + 1) / 2 } else { 0 };
    let wrap = |v: i64| ((v & mask) ^ sign) - sign;
    let (x, y) = (wrap(a), wrap(b));
    let (u, v) = (bytes(x), bytes(y));
    let mut out = [0xa5; 3];
    for sat in [false, true] {
      let expected = |z: i64| {
        bytes(if sat {
          z.clamp(-sign, mask - sign)
        } else {
          wrap(z)
        })
      };
      out.fill(0xa5);
      let flag = product_into_at::<3, SIGNED>(&mut out, &u, &v, bits, sat, Work::Stack);
      assert_eq!((out, flag), (expected(x * y), wrap(x * y) != x * y));
      for exp in [0, 1, 2, 3] {
        let z = x.pow(exp);
        out.fill(0xa5);
        let flag = power_into_at::<3, SIGNED>(&mut out, &u, exp, bits, sat, Work::Stack);
        assert_eq!((out, flag), (expected(z), wrap(z) != z));
      }
    }
    for add in [None, Some(&v)] {
      let mut high = [0x5a; 3];
      out.fill(0xa5);
      carry_into_at::<3, SIGNED>(&mut out, &mut high, &u, &v, (&u, add), bits, Work::Stack);
      let z = x * y + x + if add.is_some() { y } else { 0 };
      assert_eq!((out, high), (bytes(z & mask), bytes(z >> bits)));
    }
  }

  let stride = if cfg!(miri) {
    65536
  } else if bigint::tier().is_full() {
    1
  } else {
    101
  };
  for bits in 0..=16 {
    let mask = (1i64 << bits) - 1;
    for a in (0..=mask).step_by(stride).chain([mask, (mask + 1) / 2]) {
      let b = (a * 173 + 19) & mask;
      check::<false>(bits, a, b);
      check::<true>(bits, a, b);
    }
  }
}

/// A wide product with a high half never overflows, even when operand lengths sum to `N + 2`.
#[test]
fn magnitude_rows_with_high_half_does_not_overflow() {
  let a = operand_view(&[1, 1, 1], false);
  let b = operand_view(&[1, 1, 0], false);
  let (mut low, mut high) = ([0; 3], [0; 3]);
  let overflow = magnitude_rows(&mut low, Some(&mut high), a, b);
  assert_eq!((low, high, overflow), ([1, 2, 2], [1, 0, 0], false));
}

/// Every pattern has a permuted partner. A third physical limb exposes
/// stale padding in either destination independently.
#[test]
fn division_dirty_destinations() {
  fn words(n: i64) -> [u8; 3] {
    let [a, b, c, ..] = n.to_le_bytes();
    [a, b, c]
  }

  fn check<const SIGNED: bool>(x: i64, y: i64, bits: u32) {
    let (a, b) = (words(x), words(y));
    let plan = division_plan::<3, SIGNED>(&a, &b, bits);
    if y == 0 {
      assert!(matches!(plan, Err(DivError::Zero)));
      return;
    }
    if SIGNED && y == -1 && x == -(1i64 << (bits - 1)) {
      assert!(matches!(plan, Err(DivError::Overflow)));
      return;
    }
    let plan = plan.unwrap();
    let exact = x % y == 0;
    for (rule, q, r) in [
      (DivMode::Truncate, x / y, x % y),
      (DivMode::Euclid, x.div_euclid(y), x.rem_euclid(y)),
    ] {
      let (mut quo, mut rem) = ([0xa5; 3], [0x5a; 3]);
      let flags =
        division_into::<3, SIGNED, false>(Some(&mut quo), Some(&mut rem), &a, &b, plan, rule);
      assert_eq!((quo, rem, flags.exact), (words(q), words(r), exact));
      quo.fill(0xa5);
      rem.fill(0x5a);
      let q_only =
        division_into_at::<3, SIGNED, false>(Some(&mut quo), None, &a, &b, plan, rule, Work::Stack);
      let r_only =
        division_into_at::<3, SIGNED, false>(None, Some(&mut rem), &a, &b, plan, rule, Work::Heap);
      assert_eq!((quo, q_only.exact), (words(q), exact));
      assert_eq!((rem, r_only.exact), (words(r), exact));
    }
    let test = division_into::<3, SIGNED, false>(None, None, &a, &b, plan, DivMode::Truncate);
    assert_eq!(test.exact, exact);
  }

  let stride = if cfg!(miri) {
    65536
  } else if bigint::tier().is_full() {
    1
  } else {
    107
  };
  for bits in 0..=16 {
    let mask = (1i64 << bits) - 1;
    let sign = (mask + 1) / 2;
    let signed = |raw| (raw ^ sign) - sign;
    for x in (0..=mask).step_by(stride).chain([0, sign, mask]) {
      let y = (x * 173 + 19) & mask;
      check::<false>(x, y, bits);
      check::<true>(signed(x), signed(y), bits);
    }
    check::<true>(signed(sign), signed(mask), bits);
  }
  // The top-limb estimate is three but the exact quotient is two.
  check::<false>(3 * 257 - 1, 257, 16);
  check::<true>(1, -2, 2);
  check::<true>(-1, -2, 2);
}
