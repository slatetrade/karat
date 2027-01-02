//! Behavioural tests covering decimal predicates, multi-word arithmetic, rounding,
//! numeric conversions, and mathematical functions across fixed-point and variable-scale
//! decimal representations.

#[cfg(feature = "num-traits")]
mod predicates {
  use ::num_traits::One;
  use karat::{
    Decimal, HalfEven, Rounded,
    aliases::{D28, D307},
    i256,
    typenum::{U8, U10, U20},
  };

  #[test]
  fn is_one_across_scales_fixed_and_inline() {
    type Dec8 = Decimal<U10, U8>;
    type Dec20 = Decimal<U20, U20, i256>;
    type R8 = Rounded<Dec8, HalfEven>;
    type R20 = Rounded<Dec20, HalfEven>;

    assert!(One::is_one(&R8::new(Dec8::parse("1").unwrap())));
    assert!(One::is_one(&R8::new(Dec8::parse("1.00000000").unwrap())));
    assert!(!One::is_one(&R8::new(Dec8::parse("0").unwrap())));
    assert!(!One::is_one(&R8::new(Dec8::parse("-1").unwrap())));
    assert!(!One::is_one(&R8::new(Dec8::parse("1.00000001").unwrap())));
    assert!(!One::is_one(&R8::new(Dec8::parse("0.99999999").unwrap())));
    assert!(!One::is_one(&R8::new(Dec8::parse("10").unwrap())));

    assert!(One::is_one(&R20::new(
      Dec20::parse("1.00000000000000000000").unwrap()
    )));
    assert!(!One::is_one(&R20::new(
      Dec20::parse("1.00000000000000000001").unwrap()
    )));

    for text in [
      "1",
      "1.0",
      "1.00000000000000000000",
      "100e-2",
      "100000000000000000000e-20",
    ] {
      assert!(
        One::is_one(&D28::parse(text).unwrap()),
        "expected is_one for {text}"
      );
    }
    for text in [
      "0",
      "0.00000",
      "-1",
      "-1.000",
      "1.00000000000000000001",
      "0.99999999999999999999",
      "10",
      "10.00000",
      "0.1",
      "1e1",
      "1e-1",
    ] {
      assert!(
        !One::is_one(&D28::parse(text).unwrap()),
        "expected !is_one for {text}"
      );
    }

    let wide_one = format!("1.{}", "0".repeat(300));
    let wide_above = format!("1.{}1", "0".repeat(299));
    let wide_ten = format!("10.{}", "0".repeat(300));
    assert!(One::is_one(&D307::parse(&wide_one).unwrap()));
    assert!(!One::is_one(&D307::parse(&wide_above).unwrap()));
    assert!(!One::is_one(&D307::parse(&wide_ten).unwrap()));
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn is_one_wide_growable_thousand_zeros() {
    use karat::GrowableDecimal;

    for zeros in [0usize, 1, 100, 500, 1000] {
      let text = if zeros == 0 {
        String::from("1")
      } else {
        format!("1.{}", "0".repeat(zeros))
      };
      let v = <GrowableDecimal>::parse(&text).unwrap();
      assert!(One::is_one(&v), "expected is_one for 1 with {zeros} zeros");
    }

    let rescaled = <GrowableDecimal>::one().rescale_exact(1000).unwrap();
    assert!(One::is_one(&rescaled));

    let not_ones = [
      format!("0.{}", "0".repeat(1000)),
      format!("-1.{}", "0".repeat(1000)),
      format!("1.{}1", "0".repeat(999)),
      format!("0.{}", "9".repeat(1000)),
      format!("10.{}", "0".repeat(1000)),
      format!("0.1{}", "0".repeat(1000)),
      String::from("1e1000"),
      String::from("1e-1000"),
    ];
    for text in &not_ones {
      let v = <GrowableDecimal>::parse(text).unwrap();
      assert!(!One::is_one(&v), "expected !is_one for {text}");
    }
  }
}

mod add_sub {
  use core::num::NonZeroU32;

  use karat::{
    Decimal, RoundingMode,
    aliases::{D28, D38, D76, D100, D307},
    i256,
    typenum::{U18, U20, U28, U39},
  };

  const SEVEN_MODES: [RoundingMode; 7] = [
    RoundingMode::Up,
    RoundingMode::Down,
    RoundingMode::Ceiling,
    RoundingMode::Floor,
    RoundingMode::HalfUp,
    RoundingMode::HalfDown,
    RoundingMode::HalfEven,
  ];

  #[test]
  fn multi_word_subtraction_borrow_and_sign_flip() {
    // Larger higher-scale operand subtracted from smaller lower-scale operand.
    let small = D28::parse("100").unwrap();
    let larger = D28::parse("100.000000000000000000000001").unwrap();
    let diff = small - larger;
    assert_eq!(diff.to_string(), "-0.000000000000000000000001");
    assert_eq!((diff + larger).compare(&small), core::cmp::Ordering::Equal);
    assert_eq!(-(larger - small), diff);

    let a28 = D28::parse("12345678901234567890").unwrap();
    let b28 = D28::parse("12345678901234567890.00000001").unwrap();
    assert_eq!((a28 - b28).to_string(), "-0.00000001");

    let a38 = D38::parse("50").unwrap();
    let b38 = D38::parse("98765432109876543210.123456789012345678").unwrap();
    assert_eq!(
      (a38 - b38).to_string(),
      "-98765432109876543160.123456789012345678"
    );

    // Fixed-point multi-word subtraction across limb boundaries.
    type Fixed38 = Decimal<U20, U18, i128>;
    type Fixed67 = Decimal<U39, U28, i256>;
    let f_hi = Fixed38::parse("18446744073709551616").unwrap();
    let f_lo = Fixed38::parse("0.000000001").unwrap();
    assert_eq!(
      f_hi.checked_sub(&f_lo).unwrap(),
      Fixed38::parse("18446744073709551615.999999999").unwrap()
    );
    assert_eq!(
      f_lo.checked_sub(&f_hi).unwrap(),
      Fixed38::parse("-18446744073709551615.999999999").unwrap()
    );

    let big67 = Fixed67::parse("340282366920938463463374607431768211456").unwrap();
    let tiny67 = Fixed67::parse("0.000000000000000001").unwrap();
    assert_eq!(
      big67.checked_sub(&tiny67).unwrap(),
      Fixed67::parse("340282366920938463463374607431768211455.999999999999999999").unwrap()
    );

    // Multi-word borrow chains where upper limbs hold 0 or 1 (2^64, 2^128, 2^128 + 1, 2^192).
    let two64 = D38::from_le_words(&[0, 1], false, 0).unwrap();
    let frac9 = D38::from_le_words(&[1], false, 9).unwrap();
    assert_eq!(
      (two64 - frac9).to_string(),
      "18446744073709551615.999999999"
    );

    let two128 = D76::from_le_words(&[0, 0, 1], false, 0).unwrap();
    let frac18 = D76::from_le_words(&[1], false, 18).unwrap();
    assert_eq!(
      (two128 - frac18).to_string(),
      "340282366920938463463374607431768211455.999999999999999999"
    );

    let two128_plus_1 = D76::from_le_words(&[1, 0, 1], false, 0).unwrap();
    let frac20 = D76::from_le_words(&[1], false, 20).unwrap();
    assert_eq!(
      (two128_plus_1 - frac20).to_string(),
      "340282366920938463463374607431768211456.99999999999999999999"
    );

    let two192 = D100::from_le_words(&[0, 0, 0, 1], false, 0).unwrap();
    let frac25 = D100::from_le_words(&[1], false, 25).unwrap();
    assert_eq!(
      (two192 - frac25).to_string(),
      "6277101735386680763835789423207666416102355444464034512895.9999999999999999999999999"
    );

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use karat::GrowableDecimal;

      let g_small = <GrowableDecimal>::parse("100").unwrap();
      let g_larger = <GrowableDecimal>::parse("100.000000000000000000000001").unwrap();
      assert_eq!(
        (&g_small - &g_larger).to_string(),
        "-0.000000000000000000000001"
      );

      let g_two192 = <GrowableDecimal>::from_le_words(&[0, 0, 0, 1], false, 0).unwrap();
      let g_frac30 = <GrowableDecimal>::from_le_words(&[1], false, 30).unwrap();
      let g_diff = &g_two192 - &g_frac30;
      assert_eq!(
        g_diff.to_string(),
        "6277101735386680763835789423207666416102355444464034512895.999999999999999999999999999999"
      );
      assert_eq!(
        (&g_diff + &g_frac30).compare(&g_two192),
        core::cmp::Ordering::Equal
      );
    }
  }

  #[test]
  fn wide_scale_separation_add_sub_then_round_significant() {
    let check_cases = [
      // (a, b, is_add, sig_digits, [Up, Down, Ceiling, Floor, HalfUp, HalfDown, HalfEven])
      (
        "419753.25",
        "6.84e-12",
        true,
        6u32,
        [
          "419754", "419753", "419754", "419753", "419753", "419753", "419753",
        ],
      ),
      (
        "419753.25",
        "6.84e-12",
        true,
        8u32,
        [
          "419753.26",
          "419753.25",
          "419753.26",
          "419753.25",
          "419753.25",
          "419753.25",
          "419753.25",
        ],
      ),
      (
        "419753.25",
        "6.84e-12",
        true,
        17u32,
        [
          "419753.25000000001",
          "419753.25000000000",
          "419753.25000000001",
          "419753.25000000000",
          "419753.25000000001",
          "419753.25000000001",
          "419753.25000000001",
        ],
      ),
      (
        "419753.25",
        "6.84e-12",
        false,
        8u32,
        [
          "419753.25",
          "419753.24",
          "419753.25",
          "419753.24",
          "419753.25",
          "419753.25",
          "419753.25",
        ],
      ),
      (
        "419753.25",
        "6.84e-12",
        false,
        17u32,
        [
          "419753.25000000000",
          "419753.24999999999",
          "419753.25000000000",
          "419753.24999999999",
          "419753.24999999999",
          "419753.24999999999",
          "419753.24999999999",
        ],
      ),
      (
        "-419753.25",
        "6.84e-12",
        true,
        8u32,
        [
          "-419753.25",
          "-419753.24",
          "-419753.24",
          "-419753.25",
          "-419753.25",
          "-419753.25",
          "-419753.25",
        ],
      ),
      (
        "-419753.25",
        "6.84e-12",
        false,
        8u32,
        [
          "-419753.26",
          "-419753.25",
          "-419753.25",
          "-419753.26",
          "-419753.25",
          "-419753.25",
          "-419753.25",
        ],
      ),
    ];

    for (sa, sb, is_add, sig, expected) in check_cases {
      let p = NonZeroU32::new(sig).unwrap();
      let a = D38::parse(sa).unwrap();
      let b = D38::parse(sb).unwrap();
      let exact = if is_add { a + b } else { a - b };
      for (mode, exp) in SEVEN_MODES.into_iter().zip(expected) {
        let got = exact.round_significant(p, mode).unwrap();
        assert_eq!(
          got.to_string(),
          exp,
          "D38 ({sa}, {sb}, {is_add}, p={sig}, {mode})"
        );
      }

      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        use karat::GrowableDecimal;

        let ga = <GrowableDecimal>::parse(sa).unwrap();
        let gb = <GrowableDecimal>::parse(sb).unwrap();
        let gexact = if is_add { &ga + &gb } else { &ga - &gb };
        for (mode, exp) in SEVEN_MODES.into_iter().zip(expected) {
          let got = gexact.round_significant(p, mode).unwrap();
          assert_eq!(
            got.to_string(),
            exp,
            "Growable ({sa}, {sb}, {is_add}, p={sig}, {mode})"
          );
        }
      }
    }

    // 120-digit separation hitting an exact halfway tie at p = 120 on D307 and GrowableDecimal.
    let big = D307::parse("1e80").unwrap();
    let tiny = D307::parse("5e-40").unwrap();
    let sum = big + tiny;
    let diff = big - tiny;
    let p120 = NonZeroU32::new(120).unwrap();
    let expected_sum_lo = format!("1{}.{}", "0".repeat(80), "0".repeat(39));
    let expected_sum_hi = format!("1{}.{}1", "0".repeat(80), "0".repeat(38));
    // Exact halfway tie with kept last digit 0 (even): HalfEven stays low, HalfUp goes high.
    assert_eq!(
      sum
        .round_significant(p120, RoundingMode::HalfEven)
        .unwrap()
        .to_string(),
      expected_sum_lo
    );
    assert_eq!(
      sum
        .round_significant(p120, RoundingMode::HalfUp)
        .unwrap()
        .to_string(),
      expected_sum_hi
    );
    assert_eq!(
      sum
        .round_significant(p120, RoundingMode::HalfDown)
        .unwrap()
        .to_string(),
      expected_sum_lo
    );
    // 10^80 - 5e-40 = 999...9.999...95 (80 nines, 39 nines, then 5 = 120 total digits):
    // rounding to p = 119 drops the exact halfway 5 with kept last digit 9 (odd), so
    // HalfEven rounds up to 10^80 (carrying through 119 nines!).
    let p119 = NonZeroU32::new(119).unwrap();
    let expected_diff_lo = format!("{}.{}", "9".repeat(80), "9".repeat(39));
    let expected_diff_hi = format!("1{}.{}", "0".repeat(80), "0".repeat(38));
    assert_eq!(
      diff
        .round_significant(p119, RoundingMode::HalfEven)
        .unwrap()
        .to_string(),
      expected_diff_hi
    );
    assert_eq!(
      diff
        .round_significant(p119, RoundingMode::Down)
        .unwrap()
        .to_string(),
      expected_diff_lo
    );
    assert_eq!(
      diff
        .round_significant(p119, RoundingMode::HalfDown)
        .unwrap()
        .to_string(),
      expected_diff_lo
    );

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use karat::GrowableDecimal;

      let g_sum =
        <GrowableDecimal>::parse("1e80").unwrap() + <GrowableDecimal>::parse("5e-40").unwrap();
      let g_diff =
        <GrowableDecimal>::parse("1e80").unwrap() - <GrowableDecimal>::parse("5e-40").unwrap();
      assert_eq!(
        g_sum
          .round_significant(p120, RoundingMode::HalfEven)
          .unwrap()
          .to_string(),
        expected_sum_lo
      );
      assert_eq!(
        g_sum
          .round_significant(p120, RoundingMode::HalfUp)
          .unwrap()
          .to_string(),
        expected_sum_hi
      );
      assert_eq!(
        g_diff
          .round_significant(p119, RoundingMode::HalfEven)
          .unwrap()
          .to_string(),
        expected_diff_hi
      );
    }
  }

  #[test]
  fn iterator_sum_exact_f32_dyadics() {
    let pair: [D76; 2] = [
      D76::exact_from_float(0.1_f32).unwrap(),
      D76::exact_from_float(0.2_f32).unwrap(),
    ];
    let sum_owned: D76 = pair.into_iter().sum();
    let sum_ref: D76 = pair.iter().sum();
    let sum_try = D76::try_sum(pair).unwrap();
    assert_eq!(sum_owned.to_string(), "0.300000004470348358154296875");
    assert_eq!(sum_ref, sum_owned);
    assert_eq!(sum_try, sum_owned);

    let four: [D76; 4] = [
      D76::exact_from_float(0.1_f32).unwrap(),
      D76::exact_from_float(0.2_f32).unwrap(),
      D76::exact_from_float(0.3_f32).unwrap(),
      D76::exact_from_float(-0.05_f32).unwrap(),
    ];
    let total: D76 = four.into_iter().sum();
    assert_eq!(total.to_string(), "0.5500000156462192535400390625");

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use karat::GrowableDecimal;

      let g_pair = [
        <GrowableDecimal>::exact_from_float(0.1_f32).unwrap(),
        <GrowableDecimal>::exact_from_float(0.2_f32).unwrap(),
      ];
      let g_sum_ref: GrowableDecimal = g_pair.iter().sum();
      let g_sum_owned: GrowableDecimal = g_pair.into_iter().sum();
      assert_eq!(g_sum_ref.to_string(), "0.300000004470348358154296875");
      assert_eq!(g_sum_owned, g_sum_ref);
    }
  }
}

mod mul {
  use core::{num::NonZeroU32, ops::Mul};

  use karat::{
    RoundingMode,
    aliases::{D38, D100, D307},
  };

  const SEVEN_MODES: [RoundingMode; 7] = [
    RoundingMode::Up,
    RoundingMode::Down,
    RoundingMode::Ceiling,
    RoundingMode::Floor,
    RoundingMode::HalfUp,
    RoundingMode::HalfDown,
    RoundingMode::HalfEven,
  ];

  #[test]
  fn exact_mul_operators_scales_signs_and_zeros() {
    // All four ownership combinations, *=, try_mul, and doubling.
    let a = D38::parse("-12.345").unwrap();
    let b = D38::parse("2.00").unwrap();
    assert_eq!((a * b).to_string(), "-24.69000");
    assert_eq!(Mul::mul(a, &b).scale(), 5);
    assert_eq!(Mul::mul(&a, b).to_string(), "-24.69000");
    assert_eq!(Mul::mul(&a, &b).to_string(), "-24.69000");
    assert_eq!(a.try_mul(&b).unwrap().to_string(), "-24.69000");

    let mut assigned = a;
    assigned *= b;
    assert_eq!(assigned.to_string(), "-24.69000");
    let mut assigned_ref = a;
    assigned_ref *= &b;
    assert_eq!(assigned_ref.to_string(), "-24.69000");

    let two = D38::parse("2").unwrap();
    assert_eq!((two * a).to_string(), "-24.690");
    assert_eq!((a * two).to_string(), "-24.690");

    // Negative scales add directly: s + t.
    let n1 = D38::parse("37e6").unwrap();
    let n2 = D38::parse("-19e4").unwrap();
    let n_prod = n1 * n2;
    assert_eq!(n_prod.scale(), -10);
    assert_eq!(n_prod.to_string(), "-703e10");

    // Opposite large exponents cancel cleanly without needing intermediate zeros.
    let tiny_exp = D38::parse("3e-450").unwrap();
    let huge_exp = D38::parse("7e500").unwrap();
    let canceled = tiny_exp * huge_exp;
    assert_eq!(canceled.scale(), -50);
    assert_eq!(canceled.to_string(), "21e50");

    let exact_cancel = D38::parse("-4e-1200").unwrap() * D38::parse("25e1200").unwrap();
    assert_eq!(exact_cancel.scale(), 0);
    assert_eq!(exact_cancel.to_string(), "-100");

    // Multi-limb exact product.
    let w1 = D100::parse("1234567890123456789012345678901234567890").unwrap();
    let w2 = D100::parse("-1000000000000000000000000000000000000001").unwrap();
    let w_prod = w1 * w2;
    assert_eq!(w_prod.scale(), 0);
    assert_eq!(
      w_prod.to_string(),
      "-1234567890123456789012345678901234567891234567890123456789012345678901234567890"
    );

    // Zero products are signless and preserve scale s + t.
    let neg_x = D38::parse("-45.670").unwrap();
    let zero_s2 = D38::parse("0.00").unwrap();
    let zp = neg_x * zero_s2;
    assert!(zp.is_zero());
    assert!(!zp.is_negative());
    assert_eq!(zp.scale(), 5);

    let neg_scale_zero = D38::parse("-9e50").unwrap() * D38::parse("0e-20").unwrap();
    assert!(neg_scale_zero.is_zero());
    assert!(!neg_scale_zero.is_negative());
    assert_eq!(neg_scale_zero.scale(), -30);

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use karat::GrowableDecimal;

      let g1 = <GrowableDecimal>::parse("1e-450").unwrap();
      let g2 = <GrowableDecimal>::parse("1e500").unwrap();
      let gp = &g1 * &g2;
      assert_eq!(gp.scale(), -50);
      assert_eq!(gp.to_string(), "1e50");

      let mut ga = <GrowableDecimal>::parse("-12.345").unwrap();
      let gb = <GrowableDecimal>::parse("2.00").unwrap();
      assert_eq!((ga.clone() * gb.clone()).to_string(), "-24.69000");
      assert_eq!((ga.clone() * &gb).to_string(), "-24.69000");
      assert_eq!((&ga * gb.clone()).to_string(), "-24.69000");
      assert_eq!((&ga * &gb).to_string(), "-24.69000");
      ga *= &gb;
      assert_eq!(ga.to_string(), "-24.69000");

      let gz =
        <GrowableDecimal>::parse("-45.670").unwrap() * <GrowableDecimal>::parse("0.00").unwrap();
      assert!(gz.is_zero());
      assert!(!gz.is_negative());
      assert_eq!(gz.scale(), 5);
    }
  }

  #[test]
  fn wide_mul_round_single_pass_all_modes_and_ties() {
    // a (106 digits, scale 100) * b (110 digits, scale 0) produces an exact 216-digit value
    // whose 100 dropped fractional digits form an exact halfway tie (5 * 10^99).
    let a_str = concat!(
      "126765.0600228229401496703205376000000000000000000000000000000000000000000000",
      "633825300114114700748351602688"
    );
    // Kept integer ends in 8 (even).
    let b_even_str = concat!(
      "788860905221011805411728565282786229676125220458340748450302326355608809049790",
      "86380990338511765003204345703125"
    );
    let q_even_lo = concat!(
      "1000000000000000000000000000000000000003700000000000000000000000000000000000",
      "5000000000000000000000000000000000000018"
    );
    let q_even_hi = concat!(
      "1000000000000000000000000000000000000003700000000000000000000000000000000000",
      "5000000000000000000000000000000000000019"
    );

    // Kept integer ends in 9 (odd).
    let b_odd_str = concat!(
      "788860905221011805411728565282786229676282992639384950811384672068665366295725",
      "50509692518971860408782958984375"
    );
    let q_odd_lo = concat!(
      "1000000000000000000000000000000000000003900000000000000000000000000000000000",
      "5000000000000000000000000000000000000019"
    );
    let q_odd_hi = concat!(
      "1000000000000000000000000000000000000003900000000000000000000000000000000000",
      "5000000000000000000000000000000000000020"
    );

    let a_pos = D307::parse(a_str).unwrap();
    let a_neg = -&a_pos;
    let b_even = D307::parse(b_even_str).unwrap();
    let b_odd = D307::parse(b_odd_str).unwrap();

    for (neg, a_val) in [(false, &a_pos), (true, &a_neg)] {
      let sign = if neg { "-" } else { "" };
      for (is_odd, b_val, lo, hi) in [
        (false, &b_even, q_even_lo, q_even_hi),
        (true, &b_odd, q_odd_lo, q_odd_hi),
      ] {
        for mode in SEVEN_MODES {
          let away = match mode {
            RoundingMode::Up | RoundingMode::HalfUp => true,
            RoundingMode::Down | RoundingMode::HalfDown => false,
            RoundingMode::Ceiling => !neg,
            RoundingMode::Floor => neg,
            RoundingMode::HalfEven => is_odd,
            RoundingMode::Up05 => unreachable!(),
          };
          let expected = format!("{sign}{}", if away { hi } else { lo });
          let got = a_val.mul_round(b_val, 0, mode).unwrap();
          assert_eq!(got.scale(), 0);
          assert_eq!(
            got.to_string(),
            expected,
            "D307 wide tie neg={neg} odd={is_odd} mode={mode}"
          );
        }
      }
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use karat::{DynamicDecimalError, GrowableDecimal, typenum::U150};

      // In GrowableDecimal<U150>, exact 216-digit product exceeds capacity, yet single-pass
      // mul_round to 116-digit scale 0 succeeds with exact halfway tie handling.
      type G150 = GrowableDecimal<U150>;
      let ga_pos = G150::parse(a_str).unwrap();
      let ga_neg = -&ga_pos;
      let gb_even = G150::parse(b_even_str).unwrap();
      let gb_odd = G150::parse(b_odd_str).unwrap();

      assert_eq!(
        ga_pos.try_mul(&gb_even),
        Err(DynamicDecimalError::OutOfRange)
      );

      for (neg, a_val) in [(false, &ga_pos), (true, &ga_neg)] {
        let sign = if neg { "-" } else { "" };
        for (is_odd, b_val, lo, hi) in [
          (false, &gb_even, q_even_lo, q_even_hi),
          (true, &gb_odd, q_odd_lo, q_odd_hi),
        ] {
          for mode in SEVEN_MODES {
            let away = match mode {
              RoundingMode::Up | RoundingMode::HalfUp => true,
              RoundingMode::Down | RoundingMode::HalfDown => false,
              RoundingMode::Ceiling => !neg,
              RoundingMode::Floor => neg,
              RoundingMode::HalfEven => is_odd,
              RoundingMode::Up05 => unreachable!(),
            };
            let expected = format!("{sign}{}", if away { hi } else { lo });
            let got = a_val.mul_round(b_val, 0, mode).unwrap();
            assert_eq!(got.scale(), 0);
            assert_eq!(
              got.to_string(),
              expected,
              "G150 wide tie neg={neg} odd={is_odd} mode={mode}"
            );
          }
        }
      }
    }
  }

  #[test]
  fn cascading_carry_through_multi_limb_nines() {
    // (1 - 10^-130) * (1 + 10^-130) = 1 - 10^-260 = 0.999...9 (260 consecutive nines).
    let a_str = format!("0.{}", "9".repeat(130));
    let b_str = format!("1.{}1", "0".repeat(129));
    let a = D307::parse(&a_str).unwrap();
    let a_neg = -&a;
    let b = D307::parse(&b_str).unwrap();

    for target_scale in [1i32, 50, 100, 150, 200, 259] {
      let carried = format!("1.{}", "0".repeat(target_scale as usize));
      let truncated = format!("0.{}", "9".repeat(target_scale as usize));

      for mode in SEVEN_MODES {
        let pos_carry = matches!(
          mode,
          RoundingMode::Up
            | RoundingMode::Ceiling
            | RoundingMode::HalfUp
            | RoundingMode::HalfDown
            | RoundingMode::HalfEven
        );
        let got_pos = a.mul_round(&b, target_scale, mode).unwrap();
        assert_eq!(
          got_pos.to_string().as_str(),
          if pos_carry {
            carried.as_str()
          } else {
            truncated.as_str()
          },
          "D307 pos carry scale={target_scale} mode={mode}"
        );

        let neg_carry = matches!(
          mode,
          RoundingMode::Up
            | RoundingMode::Floor
            | RoundingMode::HalfUp
            | RoundingMode::HalfDown
            | RoundingMode::HalfEven
        );
        let got_neg = a_neg.mul_round(&b, target_scale, mode).unwrap();
        let expected_neg = format!("-{}", if neg_carry { &carried } else { &truncated });
        assert_eq!(
          got_neg.to_string(),
          expected_neg,
          "D307 neg carry scale={target_scale} mode={mode}"
        );
      }
    }

    // Significant-digit rounding through a 260-digit run of nines decrements scale by 1 on carry.
    let nines = D307::parse(&"9".repeat(260)).unwrap();
    for p_val in [1u32, 20, 64, 130, 200, 259] {
      let p = NonZeroU32::new(p_val).unwrap();
      let up = nines.round_significant(p, RoundingMode::HalfEven).unwrap();
      let expected_scale = -(260 - p_val as i32) - 1;
      assert_eq!(up.scale(), expected_scale, "D307 carry scale for p={p_val}");
      assert_eq!(
        up.to_string(),
        format!("1{}e{}", "0".repeat(p_val as usize - 1), -expected_scale)
      );

      let down = nines.round_significant(p, RoundingMode::Down).unwrap();
      let expected_down_scale = -(260 - p_val as i32);
      assert_eq!(down.scale(), expected_down_scale);
      assert_eq!(
        down.to_string(),
        format!("{}e{}", "9".repeat(p_val as usize), -expected_down_scale)
      );
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use karat::GrowableDecimal;

      let ga = <GrowableDecimal>::parse(&a_str).unwrap();
      let gb = <GrowableDecimal>::parse(&b_str).unwrap();
      for target_scale in [50i32, 150, 259] {
        let carried = format!("1.{}", "0".repeat(target_scale as usize));
        let truncated = format!("0.{}", "9".repeat(target_scale as usize));
        assert_eq!(
          ga.mul_round(&gb, target_scale, RoundingMode::HalfEven)
            .unwrap()
            .to_string(),
          carried
        );
        assert_eq!(
          ga.mul_round(&gb, target_scale, RoundingMode::Down)
            .unwrap()
            .to_string(),
          truncated
        );
      }

      let g_nines = <GrowableDecimal>::parse(&"9".repeat(260)).unwrap();
      let p = NonZeroU32::new(130).unwrap();
      let g_up = g_nines
        .round_significant(p, RoundingMode::HalfEven)
        .unwrap();
      assert_eq!(g_up.scale(), -131);
      assert_eq!(g_up.to_string(), format!("1{}e131", "0".repeat(129)));
    }
  }
}

mod div {
  use core::num::NonZeroU32;

  use karat::{
    Decimal, RoundingMode,
    aliases::{D18, D38, D76, D100, D307},
    i256,
    typenum::{U10, U28, U38},
  };

  const SEVEN_MODES: [RoundingMode; 7] = [
    RoundingMode::Up,
    RoundingMode::Down,
    RoundingMode::Ceiling,
    RoundingMode::Floor,
    RoundingMode::HalfUp,
    RoundingMode::HalfDown,
    RoundingMode::HalfEven,
  ];

  #[test]
  fn multi_word_division_wide_intermediate_remainder() {
    // Fixed-point 128-bit and 256-bit divisions whose scaled intermediate exceeds 96/128 bits.
    type Fixed38 = Decimal<U10, U28, i128>;
    type Fixed66 = Decimal<U38, U28, i256>;

    let f_num = Fixed38::parse("9876543210.9876543210987654321098765432").unwrap();
    let f_den = Fixed38::parse("1.0000000000000000000000000001").unwrap();
    let f_q: Fixed38 = f_num.div_round(&f_den, RoundingMode::HalfEven).unwrap();
    assert_eq!(
      f_q,
      Fixed38::parse("9876543210.9876543210987654311222222221").unwrap()
    );
    let f_q_up: Fixed38 = f_num.div_round(&f_den, RoundingMode::Up).unwrap();
    assert_eq!(
      f_q_up,
      Fixed38::parse("9876543210.9876543210987654311222222222").unwrap()
    );

    let f66_num = Fixed66::parse("79228162514264337593543950335").unwrap(); // 2^96 - 1
    let f66_den = Fixed66::parse("18446744073709551619").unwrap(); // 2^64 + 3
    let f66_q: Fixed66 = f66_num.div_round(&f66_den, RoundingMode::HalfEven).unwrap();
    assert_eq!(
      f66_q,
      Fixed66::parse("4294967295.9999999993015080689841810048").unwrap()
    );

    // Variable-scale multi-word divisions near 2^96 and 2^127.
    let cases: [(&str, &str, i32, &str, &str, &str); 4] = [
      (
        "79228162514264337593543950335",
        "18446744073709551619",
        28,
        "4294967295.9999999993015080689841810048",
        "4294967295.9999999993015080689841810047",
        "4294967295.9999999993015080689841810048",
      ),
      (
        "170141183460469231731687303715884105709", // 2^127 - 19
        "79228162514264337593543950343",           // 2^96 + 7
        28,
        "2147483647.9999999999999999998102646196",
        "2147483647.9999999999999999998102646195",
        "2147483647.9999999999999999998102646196",
      ),
      (
        "10000000000000000001234567890123456789",
        "10000000000000000009876543210987654321",
        28,
        "0.9999999999999999991358024679",
        "0.9999999999999999991358024679",
        "0.9999999999999999991358024680",
      ),
      (
        "10000000000000000001234567890123456789",
        "10000000000000000009876543210987654321",
        38,
        "0.99999999999999999913580246791358024765",
        "0.99999999999999999913580246791358024765",
        "0.99999999999999999913580246791358024766",
      ),
    ];

    for (num, den, scale, exp_he, exp_dn, exp_up) in cases {
      let a = D76::parse(num).unwrap();
      let b = D76::parse(den).unwrap();
      assert_eq!(
        a.div_round(&b, scale, RoundingMode::HalfEven)
          .unwrap()
          .to_string(),
        exp_he
      );
      assert_eq!(
        a.div_round(&b, scale, RoundingMode::Down)
          .unwrap()
          .to_string(),
        exp_dn
      );
      assert_eq!(
        a.div_round(&b, scale, RoundingMode::Up)
          .unwrap()
          .to_string(),
        exp_up
      );

      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        use karat::GrowableDecimal;

        let ga = <GrowableDecimal>::parse(num).unwrap();
        let gb = <GrowableDecimal>::parse(den).unwrap();
        assert_eq!(
          ga.div_round(&gb, scale, RoundingMode::HalfEven)
            .unwrap()
            .to_string(),
          exp_he
        );
        assert_eq!(
          ga.div_round(&gb, scale, RoundingMode::Down)
            .unwrap()
            .to_string(),
          exp_dn
        );
        assert_eq!(
          ga.div_round(&gb, scale, RoundingMode::Up)
            .unwrap()
            .to_string(),
          exp_up
        );
      }
    }
  }

  #[test]
  fn exact_halving_minimal_extra_scale() {
    let two_18 = D18::parse("2").unwrap();
    let two_76 = D76::parse("2").unwrap();

    let cases: [(&str, &str, i32); 10] = [
      ("0", "0", 0),
      ("2", "1", 0),
      ("84", "42", 0),
      ("-1000", "-500", 0),
      ("1", "0.5", 1),
      ("7", "3.5", 1),
      ("-135", "-67.5", 1),
      ("6.283185306", "3.141592653", 9),
      ("2.718281828459045", "1.3591409142295225", 16),
      ("-0.000125", "-0.0000625", 7),
    ];

    for (input, expected, exp_scale) in cases {
      let x18 = D18::parse(input).unwrap();
      let h18 = x18.div_exact(&two_18).unwrap();
      assert_eq!(h18.to_string(), expected, "D18 halve {input}");
      assert_eq!(h18.scale(), exp_scale, "D18 halve scale {input}");

      let x76 = D76::parse(input).unwrap();
      let h76 = x76.div_exact(&two_76).unwrap();
      assert_eq!(h76.to_string(), expected, "D76 halve {input}");
      assert_eq!(h76.scale(), exp_scale, "D76 halve scale {input}");

      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        use karat::GrowableDecimal;

        let gx = <GrowableDecimal>::parse(input).unwrap();
        let gtwo = <GrowableDecimal>::parse("2").unwrap();
        let gh = gx.div_exact(&gtwo).unwrap();
        assert_eq!(gh.to_string(), expected, "Growable halve {input}");
        assert_eq!(gh.scale(), exp_scale, "Growable halve scale {input}");
      }
    }

    // Wide odd integer: (10^30 + 1) / 2 = 5*10^29 + 0.5 at scale 1.
    let wide_odd = D76::parse("1000000000000000000000000000001").unwrap();
    let wide_half = wide_odd.div_exact(&two_76).unwrap();
    assert_eq!(wide_half.scale(), 1);
    assert_eq!(wide_half.to_string(), "500000000000000000000000000000.5");
  }

  #[test]
  fn div_significant_non_terminating_100_digits() {
    let p100 = NonZeroU32::new(100).unwrap();
    let cases: [(&str, &str, i32, &str); 7] = [
      (
        "1",
        "3",
        100,
        "0.3333333333333333333333333333333333333333333333333333333333333333333333333333333333333333333333333333",
      ),
      (
        "-5",
        "-6",
        100,
        "0.8333333333333333333333333333333333333333333333333333333333333333333333333333333333333333333333333333",
      ),
      (
        "-47.89",
        "3.141",
        98,
        "-15.24673670805475963069086278255332696593441579114931550461636421521808341292581980261063355619229545",
      ),
      (
        "789012",
        "613.4579",
        96,
        "1286.171390082351209430997628362109282478879153728397661844439528776139324312230717054911184614298716",
      ),
      (
        "355",
        "113",
        99,
        "3.141592920353982300884955752212389380530973451327433628318584070796460176991150442477876106194690265",
      ),
      (
        "1",
        "98765432109876543210987654321098765431",
        137,
        "1012499999886093750001423828124982202159815691220595876125510272520109025081480523316670144660019132e-137",
      ),
      (
        "-17",
        "19",
        100,
        "-0.8947368421052631578947368421052631578947368421052631578947368421052631578947368421052631578947368421",
      ),
    ];

    for (sa, sb, exp_scale, expected) in cases {
      let a = D100::parse(sa).unwrap();
      let b = D100::parse(sb).unwrap();
      let q = a.div_significant(&b, p100, RoundingMode::HalfEven).unwrap();
      assert_eq!(q.scale(), exp_scale, "D100 scale {sa}/{sb}");
      assert_eq!(q.to_string(), expected, "D100 value {sa}/{sb}");

      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        use karat::GrowableDecimal;

        let ga = <GrowableDecimal>::parse(sa).unwrap();
        let gb = <GrowableDecimal>::parse(sb).unwrap();
        let gq = ga
          .div_significant(&gb, p100, RoundingMode::HalfEven)
          .unwrap();
        assert_eq!(gq.scale(), exp_scale, "Growable scale {sa}/{sb}");
        assert_eq!(gq.to_string(), expected, "Growable value {sa}/{sb}");
      }
    }
  }

  #[test]
  fn div_significant_reciprocal_powers_of_ten() {
    let cases: [(&str, u32, i32, &str); 6] = [
      ("1", 5, 4, "1.0000"),
      ("-1.00", 6, 5, "-1.00000"),
      ("10", 5, 5, "0.10000"),
      ("1000e-8", 4, -2, "1000e2"),
      ("1e-5", 3, -3, "100e3"),
      ("-100", 8, 9, "-0.010000000"),
    ];

    let one38 = D38::ONE;
    for (divisor, digits, exp_scale, expected) in cases {
      let p = NonZeroU32::new(digits).unwrap();
      let d = D38::parse(divisor).unwrap();
      for mode in SEVEN_MODES {
        let inv = one38.div_significant(&d, p, mode).unwrap();
        assert_eq!(
          inv.coefficient_digits(),
          digits,
          "D38 coeff digits for 1/{divisor}"
        );
        assert_eq!(
          inv.scale(),
          exp_scale,
          "D38 scale for 1/{divisor} mode={mode}"
        );
        assert_eq!(inv.to_string(), expected, "D38 1/{divisor} mode={mode}");
      }

      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        use karat::GrowableDecimal;

        let g_one = <GrowableDecimal>::one();
        let gd = <GrowableDecimal>::parse(divisor).unwrap();
        for mode in SEVEN_MODES {
          let g_inv = g_one.div_significant(&gd, p, mode).unwrap();
          assert_eq!(g_inv.coefficient_digits(), digits);
          assert_eq!(g_inv.scale(), exp_scale);
          assert_eq!(g_inv.to_string(), expected);
        }
      }
    }
  }

  #[test]
  fn div_significant_reciprocal_accuracy_and_extreme_scales() {
    let one = D307::ONE;
    let divisors = [
      "7",
      "-13",
      "0.00029",
      "-9876543210987654321",
      "3.1415926535897932384626433832795",
      "7e-100000",
      "-19e100000",
      "37e-1000000",
      "-41e1000000",
    ];

    for p_val in [20u32, 50, 100] {
      let p = NonZeroU32::new(p_val).unwrap();
      let bound = D307::from_le_words(&[1], false, (p_val - 1) as i32).unwrap();

      for s in divisors {
        let x = D307::parse(s).unwrap();
        for mode in SEVEN_MODES {
          let inv = one.div_significant(&x, p, mode).unwrap();
          assert_eq!(inv.coefficient_digits(), p_val);
          let product = x.try_mul(&inv).unwrap();
          let err = (one - product).abs();
          assert!(
            err < bound,
            "D307 residual too large for 1/{s} p={p_val} mode={mode}: err={err} >= {bound}"
          );
        }
      }
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use karat::GrowableDecimal;

      let g_one = <GrowableDecimal>::one();
      for p_val in [20u32, 100] {
        let p = NonZeroU32::new(p_val).unwrap();
        let g_bound = <GrowableDecimal>::from_le_words(&[1], false, (p_val - 1) as i32).unwrap();
        for s in ["7", "-13", "37e-1000000", "-41e1000000"] {
          let gx = <GrowableDecimal>::parse(s).unwrap();
          for mode in SEVEN_MODES {
            let g_inv = g_one.div_significant(&gx, p, mode).unwrap();
            assert_eq!(g_inv.coefficient_digits(), p_val);
            let g_err = (&g_one - &gx.try_mul(&g_inv).unwrap()).abs();
            assert!(
              g_err < g_bound,
              "Growable residual too large for 1/{s} p={p_val} mode={mode}"
            );
          }
        }
      }
    }
  }
}

mod rounding {
  use core::num::NonZeroU32;

  use karat::{
    RoundingMode,
    aliases::{D18, D28, D38, D100, D307},
  };

  const SEVEN_MODES: [RoundingMode; 7] = [
    RoundingMode::Up,
    RoundingMode::Down,
    RoundingMode::Ceiling,
    RoundingMode::Floor,
    RoundingMode::HalfUp,
    RoundingMode::HalfDown,
    RoundingMode::HalfEven,
  ];

  #[test]
  fn rescale_half_even_ties_and_wide_products() {
    let cases: [(&str, i32, &str); 21] = [
      // Positive scales
      ("1.45", 1, "1.4"),
      ("1.55", 1, "1.6"),
      ("2.25", 1, "2.2"),
      ("2.35", 1, "2.4"),
      ("-2.25", 1, "-2.2"),
      ("-2.35", 1, "-2.4"),
      ("0.005", 2, "0.00"),
      ("0.015", 2, "0.02"),
      // Zero scale
      ("4.5", 0, "4"),
      ("5.5", 0, "6"),
      ("0.5", 0, "0"),
      ("-0.5", 0, "0"),
      ("-1.5", 0, "-2"),
      ("-2.5", 0, "-2"),
      ("6.5000000001", 0, "7"),
      ("-6.5000000001", 0, "-7"),
      // Negative scales
      ("5", -1, "0e1"),
      ("5.5", -1, "1e1"),
      ("-5.5", -1, "-1e1"),
      ("250", -2, "2e2"),
      ("350", -2, "4e2"),
    ];

    for (input, scale, expected) in cases {
      let v = D18::parse(input).unwrap();
      let r = v.rescale(scale, RoundingMode::HalfEven).unwrap();
      assert_eq!(r.scale(), scale, "D18 rescale({input}, {scale}) scale");
      assert_eq!(r.to_string(), expected, "D18 rescale({input}, {scale})");

      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        use karat::GrowableDecimal;

        let gv = <GrowableDecimal>::parse(input).unwrap();
        let gr = gv.rescale(scale, RoundingMode::HalfEven).unwrap();
        assert_eq!(gr.scale(), scale);
        assert_eq!(gr.to_string(), expected);
      }
    }

    // 73-digit exact product with an exact halfway tie at scale 0 (kept digit 6, even).
    let a = D100::parse("687194767360000000000000034359738368e-36").unwrap();
    let b = D100::parse("1455191523025860078632831573486328125").unwrap();
    let prod = a * b;
    assert_eq!(prod.coefficient_digits(), 73);
    assert_eq!(prod.scale(), 36);
    let rounded = prod.rescale(0, RoundingMode::HalfEven).unwrap();
    assert_eq!(rounded.to_string(), "1000000000130000000000000050000000006");
    let neg_rounded = (-prod).rescale(0, RoundingMode::HalfEven).unwrap();
    assert_eq!(
      neg_rounded.to_string(),
      "-1000000000130000000000000050000000006"
    );

    // Nudging by +1e-36 breaks the tie upward.
    let nudged = prod + D100::parse("1e-36").unwrap();
    assert_eq!(
      nudged
        .rescale(0, RoundingMode::HalfEven)
        .unwrap()
        .to_string(),
      "1000000000130000000000000050000000007"
    );

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use karat::GrowableDecimal;

      let ga = <GrowableDecimal>::parse("687194767360000000000000034359738368e-36").unwrap();
      let gb = <GrowableDecimal>::parse("1455191523025860078632831573486328125").unwrap();
      let gprod = &ga * &gb;
      assert_eq!(
        gprod
          .rescale(0, RoundingMode::HalfEven)
          .unwrap()
          .to_string(),
        "1000000000130000000000000050000000006"
      );
    }
  }

  #[test]
  fn round_significant_all_modes_carry_and_wide_inputs() {
    // Values with <= p digits stay unchanged (preserving exact scale and coefficient).
    let short = D28::parse("123.45").unwrap();
    for p_val in [5u32, 8] {
      let p = NonZeroU32::new(p_val).unwrap();
      for mode in SEVEN_MODES {
        let r = short.round_significant(p, mode).unwrap();
        assert_eq!(r.as_parts(), short.as_parts());
      }
    }
    let small_frac = D28::parse("0.0042").unwrap();
    assert_eq!(
      small_frac
        .round_significant(NonZeroU32::new(2).unwrap(), RoundingMode::HalfEven)
        .unwrap()
        .as_parts(),
      small_frac.as_parts()
    );
    let scaled_zero = D28::parse("0.000").unwrap();
    assert_eq!(
      scaled_zero
        .round_significant(NonZeroU32::new(2).unwrap(), RoundingMode::HalfEven)
        .unwrap()
        .as_parts(),
      scaled_zero.as_parts()
    );

    // Integer rounding shifts scale negatively, and carry through leading 9s decrements scale.
    let int_cases: [(&str, u32, [&str; 7]); 3] = [
      (
        "1234567",
        3,
        [
          "124e4", "123e4", "124e4", "123e4", "123e4", "123e4", "123e4",
        ],
      ),
      (
        "99950",
        3,
        [
          "100e3", "999e2", "100e3", "999e2", "100e3", "999e2", "100e3",
        ],
      ),
      (
        "-99950",
        3,
        [
          "-100e3", "-999e2", "-999e2", "-100e3", "-100e3", "-999e2", "-100e3",
        ],
      ),
    ];

    for (input, p_val, expected) in int_cases {
      let p = NonZeroU32::new(p_val).unwrap();
      let v = D28::parse(input).unwrap();
      for (mode, exp) in SEVEN_MODES.into_iter().zip(expected) {
        assert_eq!(
          v.round_significant(p, mode).unwrap().to_string(),
          exp,
          "D28 round_significant({input}, {p_val}, {mode})"
        );
      }

      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        use karat::GrowableDecimal;

        let gv = <GrowableDecimal>::parse(input).unwrap();
        for (mode, exp) in SEVEN_MODES.into_iter().zip(expected) {
          assert_eq!(
            gv.round_significant(p, mode).unwrap().to_string(),
            exp,
            "Growable round_significant({input}, {p_val}, {mode})"
          );
        }
      }
    }

    // >200-digit fractional value with exact halfway tie at p = 110 (even vs odd kept digit).
    let tie_even_str = format!("0.{}{}5{}", "1".repeat(109), "4", "0".repeat(110));
    let tie_odd_str = format!("0.{}{}5{}", "1".repeat(109), "5", "0".repeat(110));
    let p110 = NonZeroU32::new(110).unwrap();

    let v_even = D307::parse(&tie_even_str).unwrap();
    let v_odd = D307::parse(&tie_odd_str).unwrap();
    assert_eq!(
      v_even
        .round_significant(p110, RoundingMode::HalfEven)
        .unwrap()
        .to_string(),
      format!("0.{}4", "1".repeat(109))
    );
    assert_eq!(
      v_even
        .round_significant(p110, RoundingMode::HalfUp)
        .unwrap()
        .to_string(),
      format!("0.{}5", "1".repeat(109))
    );
    assert_eq!(
      v_odd
        .round_significant(p110, RoundingMode::HalfEven)
        .unwrap()
        .to_string(),
      format!("0.{}6", "1".repeat(109))
    );
    assert_eq!(
      v_odd
        .round_significant(p110, RoundingMode::HalfDown)
        .unwrap()
        .to_string(),
      format!("0.{}5", "1".repeat(109))
    );

    // 220-digit fractional run of nines carrying into the integer part.
    let frac_nines = D307::parse(&format!("0.{}", "9".repeat(220))).unwrap();
    let carried = frac_nines
      .round_significant(p110, RoundingMode::HalfEven)
      .unwrap();
    assert_eq!(carried.scale(), 109);
    assert_eq!(carried.to_string(), format!("1.{}", "0".repeat(109)));

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use karat::GrowableDecimal;

      let gv_even = <GrowableDecimal>::parse(&tie_even_str).unwrap();
      let gv_odd = <GrowableDecimal>::parse(&tie_odd_str).unwrap();
      let g_nines = <GrowableDecimal>::parse(&format!("0.{}", "9".repeat(220))).unwrap();
      assert_eq!(
        gv_even
          .round_significant(p110, RoundingMode::HalfEven)
          .unwrap()
          .to_string(),
        format!("0.{}4", "1".repeat(109))
      );
      assert_eq!(
        gv_odd
          .round_significant(p110, RoundingMode::HalfEven)
          .unwrap()
          .to_string(),
        format!("0.{}6", "1".repeat(109))
      );
      assert_eq!(
        g_nines
          .round_significant(p110, RoundingMode::HalfEven)
          .unwrap()
          .to_string(),
        format!("1.{}", "0".repeat(109))
      );
    }
  }

  #[test]
  fn round_dp_down_truncates_long_tails_toward_zero() {
    let cases: [(&str, u32, &str); 10] = [
      ("12.3459999999999999999999999", 2, "12.34"),
      ("12.3459999999999999999999999", 0, "12"),
      ("12.3459999999999999999999999", 10, "12.3459999999"),
      ("-12.3499999999999999999999999", 2, "-12.34"),
      ("-12.3499999999999999999999999", 0, "-12"),
      ("0.9999999999999999999999999", 0, "0"),
      ("-0.9999999999999999999999999", 0, "0"),
      ("0.9999999999999999999999999", 5, "0.99999"),
      ("-0.9999999999999999999999999", 5, "-0.99999"),
      ("7.25", 10, "7.25"),
    ];

    for (input, places, expected) in cases {
      let v = D38::parse(input).unwrap();
      let r = v.round_dp(places, RoundingMode::Down).unwrap();
      assert_eq!(r.to_string(), expected, "D38 round_dp({input}, {places})");

      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        use karat::GrowableDecimal;

        let gv = <GrowableDecimal>::parse(input).unwrap();
        let gr = gv.round_dp(places, RoundingMode::Down).unwrap();
        assert_eq!(
          gr.to_string(),
          expected,
          "Growable round_dp({input}, {places})"
        );
      }
    }
  }
}

mod conversions {
  use karat::{
    Decimal, DynamicDecimalError, RoundingMode,
    aliases::{D28, D38, D76, D307},
    i256,
    typenum::{U1, U10, U27, U28, U55},
  };

  #[test]
  fn truncating_to_integer_dynamic_full_128bit_bounds() {
    let check_i64 = [
      ("0.999999999999", 0i64),
      ("-0.999999999999", 0i64),
      ("42.987654321", 42i64),
      ("-42.987654321", -42i64),
      ("9223372036854775807.999999999", i64::MAX),
      ("-9223372036854775808.999999999", i64::MIN),
    ];
    for (s, expected) in check_i64 {
      let d = D76::parse(s).unwrap();
      assert_eq!(
        d.round_integer(RoundingMode::Down)
          .unwrap()
          .to_integer::<i64>()
          .unwrap(),
        expected,
        "D76 -> i64 {s}"
      );
    }

    let i128_max_frac = D76::parse("170141183460469231731687303715884105727.999999999999").unwrap();
    let i128_min_frac =
      D76::parse("-170141183460469231731687303715884105728.999999999999").unwrap();
    let u128_max_frac = D76::parse("340282366920938463463374607431768211455.999999999999").unwrap();

    assert_eq!(
      i128_max_frac
        .round_integer(RoundingMode::Down)
        .unwrap()
        .to_integer::<i128>()
        .unwrap(),
      i128::MAX
    );
    assert_eq!(
      i128_min_frac
        .round_integer(RoundingMode::Down)
        .unwrap()
        .to_integer::<i128>()
        .unwrap(),
      i128::MIN
    );
    assert_eq!(
      u128_max_frac
        .round_integer(RoundingMode::Down)
        .unwrap()
        .to_integer::<u128>()
        .unwrap(),
      u128::MAX
    );

    // Out-of-range and negative rejections.
    assert_eq!(
      D76::parse("170141183460469231731687303715884105728")
        .unwrap()
        .round_integer(RoundingMode::Down)
        .unwrap()
        .to_integer::<i128>(),
      Err(DynamicDecimalError::OutOfRange)
    );
    assert_eq!(
      D76::parse("-170141183460469231731687303715884105729")
        .unwrap()
        .round_integer(RoundingMode::Down)
        .unwrap()
        .to_integer::<i128>(),
      Err(DynamicDecimalError::OutOfRange)
    );
    assert_eq!(
      D76::parse("340282366920938463463374607431768211456")
        .unwrap()
        .round_integer(RoundingMode::Down)
        .unwrap()
        .to_integer::<u128>(),
      Err(DynamicDecimalError::OutOfRange)
    );
    assert_eq!(
      D76::parse("-1.0")
        .unwrap()
        .round_integer(RoundingMode::Down)
        .unwrap()
        .to_integer::<u128>(),
      Err(DynamicDecimalError::Negative)
    );
    assert_eq!(
      D76::parse("-0.999")
        .unwrap()
        .round_integer(RoundingMode::Down)
        .unwrap()
        .to_integer::<u128>(),
      Ok(0u128)
    );

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use karat::GrowableDecimal;

      let g_max =
        <GrowableDecimal>::parse("170141183460469231731687303715884105727.999999999999").unwrap();
      let g_min =
        <GrowableDecimal>::parse("-170141183460469231731687303715884105728.999999999999").unwrap();
      let g_umax =
        <GrowableDecimal>::parse("340282366920938463463374607431768211455.999999999999").unwrap();
      assert_eq!(
        g_max
          .round_integer(RoundingMode::Down)
          .unwrap()
          .to_integer::<i128>()
          .unwrap(),
        i128::MAX
      );
      assert_eq!(
        g_min
          .round_integer(RoundingMode::Down)
          .unwrap()
          .to_integer::<i128>()
          .unwrap(),
        i128::MIN
      );
      assert_eq!(
        g_umax
          .round_integer(RoundingMode::Down)
          .unwrap()
          .to_integer::<u128>()
          .unwrap(),
        u128::MAX
      );
    }
  }

  #[cfg(feature = "num-traits")]
  #[test]
  fn truncating_to_integer_decimal_to_primitive() {
    use ::num_traits::ToPrimitive;
    use karat::{i192, typenum::U40};

    type WideDec = Decimal<U40, U10, i192>;

    assert_eq!(WideDec::parse("0.9999999999").unwrap().to_i64(), Some(0));
    assert_eq!(WideDec::parse("-0.9999999999").unwrap().to_i64(), Some(0));
    assert_eq!(
      WideDec::parse("9223372036854775807.9999999999")
        .unwrap()
        .to_i64(),
      Some(i64::MAX)
    );
    assert_eq!(
      WideDec::parse("-9223372036854775808.9999999999")
        .unwrap()
        .to_i64(),
      Some(i64::MIN)
    );
    assert_eq!(
      WideDec::parse("9223372036854775808").unwrap().to_i64(),
      None
    );

    assert_eq!(
      WideDec::parse("170141183460469231731687303715884105727.9999999999")
        .unwrap()
        .to_i128(),
      Some(i128::MAX)
    );
    assert_eq!(
      WideDec::parse("-170141183460469231731687303715884105728.9999999999")
        .unwrap()
        .to_i128(),
      Some(i128::MIN)
    );
    assert_eq!(
      WideDec::parse("170141183460469231731687303715884105728")
        .unwrap()
        .to_i128(),
      None
    );
    assert_eq!(
      WideDec::parse("340282366920938463463374607431768211455.9999999999")
        .unwrap()
        .to_u128(),
      Some(u128::MAX)
    );
    assert_eq!(
      WideDec::parse("340282366920938463463374607431768211456")
        .unwrap()
        .to_u128(),
      None
    );
    assert_eq!(WideDec::parse("-1.0").unwrap().to_u128(), None);
  }

  #[test]
  fn to_f64_trailing_zeros_and_28_digit_fractions() {
    // Exact integers with long runs of trailing fractional zeros must not lose precision.
    let trailing_zero_cases: [(&str, f64); 5] = [
      ("100000.000000000000000000", 100_000.0),
      ("-100000.000000000000000000", -100_000.0),
      (
        "9007199254740991.00000000000000000000",
        9_007_199_254_740_991.0,
      ),
      ("-42.0000000000000000000000000000", -42.0),
      ("0.0000000000000000000000000000", 0.0),
    ];

    for (s, expected) in trailing_zero_cases {
      let d38 = D38::parse(s).unwrap();
      assert_eq!(
        d38.round_to_f64(RoundingMode::HalfEven).unwrap().to_bits(),
        expected.to_bits(),
        "D38 trailing zeros {s}"
      );
      let d76 = D76::parse(s).unwrap();
      assert_eq!(
        d76.round_to_f64(RoundingMode::HalfEven).unwrap().to_bits(),
        expected.to_bits(),
        "D76 trailing zeros {s}"
      );

      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        use karat::GrowableDecimal;

        let g = <GrowableDecimal>::parse(s).unwrap();
        assert_eq!(
          g.round_to_f64(RoundingMode::HalfEven).unwrap().to_bits(),
          expected.to_bits(),
          "Growable trailing zeros {s}"
        );
      }
    }

    // 28-digit fractions on Decimal<U10, U28, i128>, D28, and D38 (including midpoint tie).
    type Dec28 = Decimal<U10, U28, i128>;
    let d28_cases: [(&str, u64); 2] = [
      ("0.1234567890123456789012345678", 0x3fbf_9add_3746_f65f),
      ("-3.141592653589793238462643383", 0xc009_21fb_5444_2d18),
    ];
    for (s, expected_bits) in d28_cases {
      let fixed = Dec28::parse(s).unwrap();
      assert_eq!(fixed.to_f64().to_bits(), expected_bits, "Dec28 to_f64 {s}");
      let dyn28 = D28::parse(s).unwrap();
      assert_eq!(
        dyn28
          .round_to_f64(RoundingMode::HalfEven)
          .unwrap()
          .to_bits(),
        expected_bits,
        "D28 round_to_f64 {s}"
      );
    }

    let frac28_cases: [(&str, u64); 3] = [
      ("-3.1415926535897932384626433833", 0xc009_21fb_5444_2d18),
      ("1.0000000000000001110223024625", 0x3ff0_0000_0000_0000),
      ("1.0000000000000001110223024626", 0x3ff0_0000_0000_0001),
    ];
    for (s, expected_bits) in frac28_cases {
      let fixed = Dec28::parse(s).unwrap();
      assert_eq!(fixed.to_f64().to_bits(), expected_bits, "Dec28 to_f64 {s}");
      let dyn38 = D38::parse(s).unwrap();
      assert_eq!(
        dyn38
          .round_to_f64(RoundingMode::HalfEven)
          .unwrap()
          .to_bits(),
        expected_bits,
        "D38 round_to_f64 {s}"
      );
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use karat::GrowableDecimal;

      let padded = <GrowableDecimal>::parse(&format!("100000.{}", "0".repeat(200))).unwrap();
      assert_eq!(
        padded
          .round_to_f64(RoundingMode::HalfEven)
          .unwrap()
          .to_bits(),
        100_000.0_f64.to_bits()
      );
    }
  }

  #[test]
  fn round_to_f64_normals_extremes_subnormals_and_underflow() {
    let normal_and_subnormal: [(&str, u64); 12] = [
      (
        "3.1415926535897932384626433832795",
        core::f64::consts::PI.to_bits(),
      ),
      (
        "-2.7182818284590452353602874713527",
        (-core::f64::consts::E).to_bits(),
      ),
      ("2.2250738585072014e-308", f64::MIN_POSITIVE.to_bits()),
      ("2.220446049250313e-16", f64::EPSILON.to_bits()),
      ("3e-310", 0x0000_3739_a252_b281),
      ("2.224e-320", 0x0000_0000_0000_1195),
      ("-2.224e-320", 0x8000_0000_0000_1195),
      ("-1e-320", 0x8000_0000_0000_07e8),
      ("5e-324", 0x0000_0000_0000_0001),
      ("-5e-324", 0x8000_0000_0000_0001),
      ("2.4703282292062328e-324", 0x0000_0000_0000_0001),
      ("2.4703282292062327e-324", 0x0000_0000_0000_0000),
    ];

    for (s, expected_bits) in normal_and_subnormal {
      let d = D307::parse(s).unwrap();
      assert_eq!(
        d.round_to_f64(RoundingMode::HalfEven).unwrap().to_bits(),
        expected_bits,
        "D307 round_to_f64 {s}"
      );

      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        use karat::GrowableDecimal;

        let g = <GrowableDecimal>::parse(s).unwrap();
        assert_eq!(
          g.round_to_f64(RoundingMode::HalfEven).unwrap().to_bits(),
          expected_bits,
          "Growable round_to_f64 {s}"
        );
      }
    }

    // Tiny positive values underflow to +0.0.
    for tiny in ["1e-500", "1.0001e-920", "9e-10000"] {
      let d = D307::parse(tiny).unwrap();
      assert_eq!(
        d.round_to_f64(RoundingMode::HalfEven).unwrap().to_bits(),
        0.0_f64.to_bits(),
        "D307 underflow {tiny}"
      );
      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        use karat::GrowableDecimal;

        let g = <GrowableDecimal>::parse(tiny).unwrap();
        assert_eq!(
          g.round_to_f64(RoundingMode::HalfEven).unwrap().to_bits(),
          0.0_f64.to_bits(),
          "Growable underflow {tiny}"
        );
      }
    }

    // f64::MAX and f64::MIN (309-digit integers) round-trip cleanly on GrowableDecimal.
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use karat::GrowableDecimal;

      let g_max = <GrowableDecimal>::parse("1.7976931348623157e308").unwrap();
      let g_min = <GrowableDecimal>::parse("-1.7976931348623157e308").unwrap();
      assert_eq!(
        g_max
          .round_to_f64(RoundingMode::HalfEven)
          .unwrap()
          .to_bits(),
        f64::MAX.to_bits()
      );
      assert_eq!(
        g_min
          .round_to_f64(RoundingMode::HalfEven)
          .unwrap()
          .to_bits(),
        f64::MIN.to_bits()
      );
    }
  }

  #[test]
  fn exact_binary_dyadic_import_f32_and_f64() {
    type DecF32 = Decimal<U1, U27, i128>;
    type DecF64 = Decimal<U1, U55, i256>;

    let f32_01 = DecF32::round_from_f32(0.1_f32, RoundingMode::HalfEven).unwrap();
    assert_eq!(f32_01.to_string(), "0.100000001490116119384765625");

    let f64_01 = DecF64::round_from_f64(0.1_f64, RoundingMode::HalfEven).unwrap();
    assert_eq!(
      f64_01.to_string(),
      "0.1000000000000000055511151231257827021181583404541015625"
    );

    let f64_cases: [(f64, &str); 5] = [
      (
        0.1_f64,
        "0.1000000000000000055511151231257827021181583404541015625",
      ),
      (
        0.3_f64,
        "0.299999999999999988897769753748434595763683319091796875",
      ),
      (
        -0.7_f64,
        "-0.6999999999999999555910790149937383830547332763671875",
      ),
      (
        1.0_f64 / 3.0_f64,
        "0.333333333333333314829616256247390992939472198486328125",
      ),
      (f64::EPSILON, "2220446049250313080847263336181640625e-52"),
    ];

    for (val, expected) in f64_cases {
      let d = D76::exact_from_f64(val).unwrap();
      assert_eq!(d.to_string(), expected, "D76 exact_from_f64({val})");
      assert_eq!(d.exact_to_f64().unwrap().to_bits(), val.to_bits());

      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        use karat::GrowableDecimal;

        let g = <GrowableDecimal>::exact_from_f64(val).unwrap();
        assert_eq!(g.to_string(), expected, "Growable exact_from_f64({val})");
        assert_eq!(g.exact_to_f64().unwrap().to_bits(), val.to_bits());
      }
    }

    let d_f32_eps = D76::exact_from_float(f32::EPSILON).unwrap();
    assert_eq!(d_f32_eps.to_string(), "0.00000011920928955078125");
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn growable_exact_from_float_extreme_boundaries() {
    use karat::GrowableDecimal;

    let f64_max_exact = concat!(
      "1797693134862315708145274237317043567980705675258449965989174768031572607800285387",
      "6058955863276687817154045895351438246423432132688946418276846754670353751698604991",
      "0576551282076245490090389328944075868508455133942304583236903222948165808559332123",
      "348274797826204144723168738177180919299881250404026184124858368"
    );
    let g_max = <GrowableDecimal>::exact_from_f64(f64::MAX).unwrap();
    assert_eq!(g_max.scale(), 0);
    assert_eq!(g_max.coefficient_digits(), 309);
    assert_eq!(g_max.to_string(), f64_max_exact);
    assert_eq!(g_max.exact_to_f64().unwrap().to_bits(), f64::MAX.to_bits());

    let g_min = <GrowableDecimal>::exact_from_f64(f64::MIN).unwrap();
    assert_eq!(g_min.to_string(), format!("-{f64_max_exact}"));
    assert_eq!(g_min.exact_to_f64().unwrap().to_bits(), f64::MIN.to_bits());

    let g_eps = <GrowableDecimal>::exact_from_f64(f64::EPSILON).unwrap();
    assert_eq!(
      g_eps.to_string(),
      "2220446049250313080847263336181640625e-52"
    );

    let g_pi = <GrowableDecimal>::exact_from_f64(core::f64::consts::PI).unwrap();
    assert_eq!(
      g_pi.to_string(),
      "3.141592653589793115997963468544185161590576171875"
    );

    let g_f32_min = <GrowableDecimal>::exact_from_float(f32::MIN).unwrap();
    assert_eq!(
      g_f32_min.to_string(),
      "-340282346638528859811704183484516925440"
    );
    assert_eq!(
      g_f32_min.exact_to_float::<f32>().unwrap().to_bits(),
      f32::MIN.to_bits()
    );

    let g_f32_eps = <GrowableDecimal>::exact_from_float(f32::EPSILON).unwrap();
    assert_eq!(g_f32_eps.to_string(), "0.00000011920928955078125");

    let g_f32_neg_pi = <GrowableDecimal>::exact_from_float(-core::f32::consts::PI).unwrap();
    assert_eq!(g_f32_neg_pi.to_string(), "-3.1415927410125732421875");

    // Negative subnormals: -2^-1074 (f64) and -2^-149 (f32).
    let neg_sub_f64 = -f64::from_bits(1);
    let g_sub_f64 = <GrowableDecimal>::exact_from_f64(neg_sub_f64).unwrap();
    assert!(g_sub_f64.is_negative());
    assert_eq!(g_sub_f64.scale(), 1074);
    assert_eq!(g_sub_f64.coefficient_digits(), 751);
    assert_eq!(
      g_sub_f64.exact_to_f64().unwrap().to_bits(),
      neg_sub_f64.to_bits()
    );

    let neg_sub_f32 = -f32::from_bits(1);
    let g_sub_f32 = <GrowableDecimal>::exact_from_float(neg_sub_f32).unwrap();
    assert!(g_sub_f32.is_negative());
    assert_eq!(g_sub_f32.scale(), 149);
    assert_eq!(
      g_sub_f32.exact_to_float::<f32>().unwrap().to_bits(),
      neg_sub_f32.to_bits()
    );

    assert_eq!(
      <GrowableDecimal>::exact_from_f64(f64::NAN),
      Err(DynamicDecimalError::NotFinite)
    );
    assert_eq!(
      <GrowableDecimal>::exact_from_f64(f64::INFINITY),
      Err(DynamicDecimalError::NotFinite)
    );
  }
}

#[cfg(feature = "maths")]
mod maths {
  use karat::{
    Decimal, MathsError, RoundingMode, Scaled, i256, i384, i512, i1024,
    typenum::{
      U0, U2, U4, U6, U8, U10, U18, U20, U28, U30, U38, U80, U100, U150, U200, U206, U240,
    },
  };

  const SEVEN_MODES: [RoundingMode; 7] = [
    RoundingMode::Up,
    RoundingMode::Down,
    RoundingMode::Ceiling,
    RoundingMode::Floor,
    RoundingMode::HalfUp,
    RoundingMode::HalfDown,
    RoundingMode::HalfEven,
  ];

  const ALL_MODES: [RoundingMode; 8] = [
    RoundingMode::Up,
    RoundingMode::Down,
    RoundingMode::Ceiling,
    RoundingMode::Floor,
    RoundingMode::HalfUp,
    RoundingMode::HalfDown,
    RoundingMode::HalfEven,
    RoundingMode::Up05,
  ];

  #[test]
  fn unsigned_integer_power_identities_underflow_and_overflow() {
    type D18 = Decimal<U10, U18, i128>;
    type D38Int = Decimal<U38, U0, i128>;
    type D28Frac = Decimal<U28, U10, i128>;

    let zero = D18::parse("0").unwrap();
    let one = D18::parse("1").unwrap();
    let base = D18::parse("1.25").unwrap();
    let neg_half = D18::parse("-0.5").unwrap();

    // Identities x^0 = 1 (including 0^0) and x^1 = x.
    assert_eq!(zero.try_powu(0, RoundingMode::HalfEven), Ok(one));
    assert_eq!(base.try_powu(0, RoundingMode::HalfEven), Ok(one));
    assert_eq!(neg_half.try_powu(0, RoundingMode::HalfEven), Ok(one));
    assert_eq!(base.try_powu(1, RoundingMode::HalfEven), Ok(base));
    assert_eq!(neg_half.try_powu(1, RoundingMode::HalfEven), Ok(neg_half));

    // Fractional bases.
    assert_eq!(
      base.try_powu(4, RoundingMode::HalfEven),
      Ok(D18::parse("2.44140625").unwrap())
    );
    assert_eq!(
      neg_half.try_powu(5, RoundingMode::HalfEven),
      Ok(D18::parse("-0.03125").unwrap())
    );
    assert_eq!(
      D18::parse("0.3")
        .unwrap()
        .try_powu(7, RoundingMode::HalfEven),
      Ok(D18::parse("0.0002187").unwrap())
    );

    // Huge exponent underflowing to 0 (and 1 ulp under Up / Ceiling).
    let near_one = D18::parse("0.99999999999999").unwrap();
    let huge_exp = 0x8000_8000_0000_0000_u64;
    assert_eq!(
      near_one.try_powu(huge_exp, RoundingMode::HalfEven),
      Ok(zero)
    );
    assert_eq!(
      near_one.checked_powu(u64::MAX, RoundingMode::Down),
      Some(zero)
    );
    assert_eq!(
      near_one.try_powu(huge_exp, RoundingMode::Up),
      Ok(D18::parse("0.000000000000000001").unwrap())
    );

    // Overflow on 2^128 in 128-bit integer decimal and 2^96 in 28-integral-digit decimal.
    let two_int = D38Int::parse("2").unwrap();
    assert_eq!(
      two_int.try_powu(128, RoundingMode::HalfEven),
      Err(MathsError::Overflow)
    );
    assert_eq!(two_int.checked_powu(128, RoundingMode::HalfEven), None);

    let two_28 = D28Frac::parse("2").unwrap();
    assert_eq!(
      two_28.try_powu(96, RoundingMode::HalfEven),
      Err(MathsError::Overflow)
    );

    #[cfg(feature = "num-traits")]
    {
      use ::num_traits::Pow;
      use karat::{HalfEven, Rounded};

      type Dec8 = Decimal<U10, U8, i128>;
      type R8 = Rounded<Dec8, HalfEven>;
      let r_base = R8::new(Dec8::parse("1.07").unwrap());
      assert_eq!(Pow::pow(r_base, 0u32), R8::new(Dec8::parse("1").unwrap()));
      assert_eq!(Pow::pow(r_base, 1u32), r_base);
      assert_eq!(
        Pow::pow(r_base, 40u32),
        R8::new(Dec8::parse("14.97445784").unwrap())
      );
    }
  }

  #[test]
  fn signed_integer_power_all_modes_and_wide_fixed() {
    type D10 = Decimal<U6, U10>;
    type D4 = Decimal<U4, U4>;

    // Zero base: 0^0 = 1, 0^1 = 0, negative exponent -> Domain error.
    let zero = D10::parse("0").unwrap();
    let one = D10::parse("1").unwrap();
    for mode in SEVEN_MODES {
      assert_eq!(zero.try_powi(0, mode), Ok(one));
      assert_eq!(zero.try_powi(1, mode), Ok(zero));
      assert_eq!(zero.try_powi(5, mode), Ok(zero));
      assert_eq!(zero.try_powi(-1, mode), Err(MathsError::Domain));
      assert_eq!(zero.checked_powi(-1, mode), None);
      assert_eq!(zero.try_powi(i64::MIN, mode), Err(MathsError::Domain));
    }

    // Repeating reciprocals and negative bases across all 7 rounding modes.
    let cases_10: [(&str, i64, [&str; 7]); 4] = [
      (
        "3",
        -3,
        [
          "0.0370370371",
          "0.0370370370",
          "0.0370370371",
          "0.0370370370",
          "0.0370370370",
          "0.0370370370",
          "0.0370370370",
        ],
      ),
      (
        "-3",
        -3,
        [
          "-0.0370370371",
          "-0.0370370370",
          "-0.0370370370",
          "-0.0370370371",
          "-0.0370370370",
          "-0.0370370370",
          "-0.0370370370",
        ],
      ),
      (
        "-3",
        -4,
        [
          "0.0123456791",
          "0.0123456790",
          "0.0123456791",
          "0.0123456790",
          "0.0123456790",
          "0.0123456790",
          "0.0123456790",
        ],
      ),
      (
        "-7",
        -2,
        [
          "0.0204081633",
          "0.0204081632",
          "0.0204081633",
          "0.0204081632",
          "0.0204081633",
          "0.0204081633",
          "0.0204081633",
        ],
      ),
    ];

    for (base, exp, expected) in cases_10 {
      let b = D10::parse(base).unwrap();
      for (mode, exp_s) in SEVEN_MODES.into_iter().zip(expected) {
        assert_eq!(
          b.try_powi(exp, mode).unwrap(),
          D10::parse(exp_s).unwrap(),
          "{base}^{exp} mode={mode}"
        );
      }
    }

    // Exact halfway ties at 4 decimal places: (+/-2)^-5 = +/-0.03125.
    let tie_cases: [(&str, [&str; 7]); 2] = [
      (
        "2",
        [
          "0.0313", "0.0312", "0.0313", "0.0312", "0.0313", "0.0312", "0.0312",
        ],
      ),
      (
        "-2",
        [
          "-0.0313", "-0.0312", "-0.0312", "-0.0313", "-0.0313", "-0.0312", "-0.0312",
        ],
      ),
    ];
    for (base, expected) in tie_cases {
      let b = D4::parse(base).unwrap();
      for (mode, exp_s) in SEVEN_MODES.into_iter().zip(expected) {
        assert_eq!(
          b.try_powi(-5, mode).unwrap(),
          D4::parse(exp_s).unwrap(),
          "{base}^-5 mode={mode}"
        );
      }
    }

    // Wide 300-digit fixed decimal: 7^-50 to 200 decimal places.
    type Wide300 = Decimal<U100, U200, i1024>;
    let seven = Wide300::parse("7").unwrap();
    let exp_he = Wide300::parse(concat!(
      "0.000000000000000000000000000000000000000000556029712163857344780872595659666894910213808789",
      "62432403103948240501404007611563854414626197054514527744402708315371323869649908820145092650",
      "061851474666067831"
    ))
    .unwrap();
    let exp_dn = Wide300::parse(concat!(
      "0.000000000000000000000000000000000000000000556029712163857344780872595659666894910213808789",
      "62432403103948240501404007611563854414626197054514527744402708315371323869649908820145092650",
      "061851474666067830"
    ))
    .unwrap();
    assert_eq!(seven.try_powi(-50, RoundingMode::HalfEven), Ok(exp_he));
    assert_eq!(seven.try_powi(-50, RoundingMode::Up), Ok(exp_he));
    assert_eq!(seven.try_powi(-50, RoundingMode::Down), Ok(exp_dn));
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn growable_wide_nonnegative_power_up_to_2_pow_3000() {
    use core::num::NonZeroU32;

    use karat::GrowableDecimal;

    let two = <GrowableDecimal>::parse("2").unwrap();
    let p3000 = two.try_pow(3000).unwrap();
    assert_eq!(p3000.scale(), 0);
    assert_eq!(p3000.coefficient_digits(), 904);
    let text = p3000.to_string();
    assert!(text.starts_with("1230231922161117176931558813276752514640"));
    assert!(text.ends_with("72178519018229989376"));

    let p30 = NonZeroU32::new(30).unwrap();
    let expected_modes = [
      (RoundingMode::Up, "123023192216111717693155881328e874"),
      (RoundingMode::Down, "123023192216111717693155881327e874"),
      (RoundingMode::Ceiling, "123023192216111717693155881328e874"),
      (RoundingMode::Floor, "123023192216111717693155881327e874"),
      (RoundingMode::HalfUp, "123023192216111717693155881328e874"),
      (RoundingMode::HalfDown, "123023192216111717693155881328e874"),
      (RoundingMode::HalfEven, "123023192216111717693155881328e874"),
    ];
    for (mode, exp) in expected_modes {
      assert_eq!(
        p3000.round_significant(p30, mode).unwrap().to_string(),
        exp,
        "2^3000 round_significant mode={mode}"
      );
    }

    assert_eq!(
      <GrowableDecimal>::zero().try_pow(0).unwrap().to_string(),
      "1"
    );
    assert_eq!(
      <GrowableDecimal>::zero().try_pow(7).unwrap().to_string(),
      "0"
    );
    assert!(
      <GrowableDecimal>::parse("-3")
        .unwrap()
        .try_pow(999)
        .unwrap()
        .is_negative()
    );
    assert!(
      <GrowableDecimal>::parse("-3")
        .unwrap()
        .try_pow(1000)
        .unwrap()
        .is_positive()
    );
  }

  #[test]
  fn sqrt_exact_perfect_squares_and_large_powers_of_ten() {
    type Small = Decimal<U10, U8>;
    type TinyWide = Decimal<U10, U240, i1024>;
    type Pow70 = Decimal<U80, U10, i384>;
    type Pow180 = Decimal<U200, U20, i1024>;

    for (sq, root) in [
      ("0", "0"),
      ("1", "1"),
      ("4", "2"),
      ("0.0001", "0.01"),
      ("1.21", "1.1"),
      ("152.2756", "12.34"),
    ] {
      let s = Small::parse(sq).unwrap();
      let r = Small::parse(root).unwrap();
      for mode in SEVEN_MODES {
        assert_eq!(s.try_sqrt(mode), Ok(r), "sqrt({sq}) mode={mode}");
      }
    }

    // 10^-232 -> exact 10^-116 with zero drift across all modes.
    let sq_neg232 = TinyWide::parse(&format!("0.{}1", "0".repeat(231))).unwrap();
    let rt_neg116 = TinyWide::parse(&format!("0.{}1", "0".repeat(115))).unwrap();
    for mode in SEVEN_MODES {
      assert_eq!(
        sq_neg232.try_sqrt(mode),
        Ok(rt_neg116),
        "sqrt(1e-232) mode={mode}"
      );
    }

    // 10^70 -> exact 10^35 across all modes.
    let sq_70 = Pow70::parse(&format!("1{}", "0".repeat(70))).unwrap();
    let rt_35 = Pow70::parse(&format!("1{}", "0".repeat(35))).unwrap();
    for mode in SEVEN_MODES {
      assert_eq!(sq_70.try_sqrt(mode), Ok(rt_35), "sqrt(10^70) mode={mode}");
    }

    // 10^180 -> exact 10^90 across all modes.
    let sq_180 = Pow180::parse(&format!("1{}", "0".repeat(180))).unwrap();
    let rt_90 = Pow180::parse(&format!("1{}", "0".repeat(90))).unwrap();
    for mode in SEVEN_MODES {
      assert_eq!(sq_180.try_sqrt(mode), Ok(rt_90), "sqrt(10^180) mode={mode}");
    }
  }

  #[test]
  fn sqrt_irrational_ties_extreme_magnitudes_and_domain() {
    type D100 = Decimal<U4, U100, i512>;
    type D28 = Decimal<U2, U28, i128>;
    type HugeSqrt = Decimal<U206, U100, i1024>;

    // Negative inputs return Err(Domain) / None.
    for neg in ["-1", "-0.0001", "-0.0000000000000000000000000001"] {
      let v = D28::parse(neg).unwrap();
      for mode in SEVEN_MODES {
        assert_eq!(v.try_sqrt(mode), Err(MathsError::Domain));
        assert_eq!(v.checked_sqrt(mode), None);
      }
    }

    // Exact-half ties after exact square root (sqrt(2.25) = 1.5, sqrt(6.25) = 2.5 -> round to U0).
    type TieIn = Decimal<U4, U2, i32>;
    type TieOut = Decimal<U4, U0, i32>;
    let r15 = TieIn::parse("2.25")
      .unwrap()
      .try_sqrt(RoundingMode::HalfEven)
      .unwrap();
    let r25 = TieIn::parse("6.25")
      .unwrap()
      .try_sqrt(RoundingMode::HalfEven)
      .unwrap();
    assert_eq!(r15, TieIn::parse("1.50").unwrap());
    assert_eq!(r25, TieIn::parse("2.50").unwrap());
    assert_eq!(
      r15.round_to::<U4, U0, i32>(RoundingMode::HalfEven).unwrap(),
      TieOut::parse("2").unwrap()
    );
    assert_eq!(
      r25.round_to::<U4, U0, i32>(RoundingMode::HalfEven).unwrap(),
      TieOut::parse("2").unwrap()
    );
    assert_eq!(
      r25.round_to::<U4, U0, i32>(RoundingMode::HalfUp).unwrap(),
      TieOut::parse("3").unwrap()
    );

    // 100-digit irrational square roots across all 8 rounding modes (including Up05).
    let sqrt2_lo = D100::parse(
      "1.4142135623730950488016887242096980785696718753769480731766797379907324784621070388503875343276415727",
    )
    .unwrap();
    let sqrt2_hi = D100::parse(
      "1.4142135623730950488016887242096980785696718753769480731766797379907324784621070388503875343276415728",
    )
    .unwrap();
    let two_100 = D100::parse("2").unwrap();
    for mode in ALL_MODES {
      let up = matches!(mode, RoundingMode::Up | RoundingMode::Ceiling);
      assert_eq!(
        two_100.try_sqrt(mode),
        Ok(if up { sqrt2_hi } else { sqrt2_lo }),
        "sqrt(2) 100dp mode={mode}"
      );
    }

    let sqrt3_lo = D100::parse(
      "1.7320508075688772935274463415058723669428052538103806280558069794519330169088000370811461867572485756",
    )
    .unwrap();
    let sqrt3_hi = D100::parse(
      "1.7320508075688772935274463415058723669428052538103806280558069794519330169088000370811461867572485757",
    )
    .unwrap();
    let three_100 = D100::parse("3").unwrap();
    for mode in ALL_MODES {
      let down = matches!(
        mode,
        RoundingMode::Down | RoundingMode::Floor | RoundingMode::Up05
      );
      assert_eq!(
        three_100.try_sqrt(mode),
        Ok(if down { sqrt3_lo } else { sqrt3_hi }),
        "sqrt(3) 100dp mode={mode}"
      );
    }

    // sqrt(14) at 100dp has floor ending in 5 with remainder < 0.5, so Up05 rounds up while
    // Down, Floor, HalfUp, HalfDown, and HalfEven stay at the floor.
    let sqrt14_lo = D100::parse(
      "3.7416573867739413855837487323165493017560198077787269463037454673200351563069390279768098951943795715",
    )
    .unwrap();
    let sqrt14_hi = D100::parse(
      "3.7416573867739413855837487323165493017560198077787269463037454673200351563069390279768098951943795716",
    )
    .unwrap();
    let fourteen_100 = D100::parse("14").unwrap();
    for mode in ALL_MODES {
      let up = matches!(
        mode,
        RoundingMode::Up | RoundingMode::Ceiling | RoundingMode::Up05
      );
      assert_eq!(
        fourteen_100.try_sqrt(mode),
        Ok(if up { sqrt14_hi } else { sqrt14_lo }),
        "sqrt(14) 100dp mode={mode}"
      );
    }

    // Tiny: 1e-28 -> 1e-14 exact, and 2e-28 rounded across all 8 modes.
    let tiny1 = D28::parse("0.0000000000000000000000000001").unwrap();
    let tiny1_root = D28::parse("0.00000000000001").unwrap();
    for mode in ALL_MODES {
      assert_eq!(tiny1.try_sqrt(mode), Ok(tiny1_root));
    }

    let tiny2 = D28::parse("0.0000000000000000000000000002").unwrap();
    let tiny2_lo = D28::parse("0.0000000000000141421356237309").unwrap();
    let tiny2_hi = D28::parse("0.0000000000000141421356237310").unwrap();
    for mode in ALL_MODES {
      let down = matches!(
        mode,
        RoundingMode::Down | RoundingMode::Floor | RoundingMode::Up05
      );
      assert_eq!(
        tiny2.try_sqrt(mode),
        Ok(if down { tiny2_lo } else { tiny2_hi }),
        "sqrt(2e-28) mode={mode}"
      );
    }

    // Large (~10^204): sqrt(3 * 10^204) to 100 fractional digits (~203 total digits).
    let huge_in = HugeSqrt::parse(&format!("3{}", "0".repeat(204))).unwrap();
    let huge_lo = HugeSqrt::parse(concat!(
      "1732050807568877293527446341505872366942805253810380628055806979451933016908800037081146186757248575675.",
      "6261414154067030299699450949989524788116555120943736485280932319023055820679748201010846749232650153"
    ))
    .unwrap();
    let huge_hi = HugeSqrt::parse(concat!(
      "1732050807568877293527446341505872366942805253810380628055806979451933016908800037081146186757248575675.",
      "6261414154067030299699450949989524788116555120943736485280932319023055820679748201010846749232650154"
    ))
    .unwrap();
    for mode in ALL_MODES {
      let up = matches!(mode, RoundingMode::Up | RoundingMode::Ceiling);
      assert_eq!(
        huge_in.try_sqrt(mode),
        Ok(if up { huge_hi } else { huge_lo }),
        "sqrt(3e204) mode={mode}"
      );
    }
  }

  #[test]
  fn exp_large_negative_100_significant_digits() {
    // 150 fractional digits preserve >105 significant digits even at exp(-98.76) ~ 1.28e-43,
    // checked across all 8 rounding modes (including Up05 on exp(-13) whose floor ends in 0).
    type Exp150 = Decimal<U4, U150, i1024>;

    // (x, lo, hi, half_rounds_up, up05_rounds_up)
    let cases: [(&str, &str, &str, bool, bool); 6] = [
      (
        "-12.34",
        "0.000004373268009850433663783205482145625070138486773044119357880923705157042018671626581013946003567995000935980342817618784751644691768639848342393284",
        "0.000004373268009850433663783205482145625070138486773044119357880923705157042018671626581013946003567995000935980342817618784751644691768639848342393285",
        true,
        false,
      ),
      (
        "-13",
        "0.000002260329406981054325785277290538689469353142422703218644035360191906397334561518397775287463186942580136805823201226081839423110758893504469450970",
        "0.000002260329406981054325785277290538689469353142422703218644035360191906397334561518397775287463186942580136805823201226081839423110758893504469450971",
        false,
        true,
      ),
      (
        "-23.45",
        "0.000000000065432633417271999901461270054155566332987300755148488595884672433412646127563915034370287677546237836893189383957777322833327945946439684128",
        "0.000000000065432633417271999901461270054155566332987300755148488595884672433412646127563915034370287677546237836893189383957777322833327945946439684129",
        true,
        false,
      ),
      (
        "-30",
        "0.000000000000093576229688401746049158322233787067449583226889358804164133186199608428337676168736656394761987016169307236622105530476941498175070710099",
        "0.000000000000093576229688401746049158322233787067449583226889358804164133186199608428337676168736656394761987016169307236622105530476941498175070710100",
        false,
        false,
      ),
      (
        "-55",
        "0.000000000000000000000001299581425007503073600713406071485530284876939994987408094002696384162758511268747700518639349890753874676133940057045227827093",
        "0.000000000000000000000001299581425007503073600713406071485530284876939994987408094002696384162758511268747700518639349890753874676133940057045227827094",
        false,
        false,
      ),
      (
        "-98.76",
        "0.000000000000000000000000000000000000000000128551446326777530679703888532137018864353989276437175872706355699796676927615558455575031757668359381719859",
        "0.000000000000000000000000000000000000000000128551446326777530679703888532137018864353989276437175872706355699796676927615558455575031757668359381719860",
        true,
        false,
      ),
    ];

    for (x, lo, hi, half_up, up05_up) in cases {
      let v = Exp150::parse(x).unwrap();
      let d_lo = Exp150::parse(lo).unwrap();
      let d_hi = Exp150::parse(hi).unwrap();
      for mode in ALL_MODES {
        let up = match mode {
          RoundingMode::Up | RoundingMode::Ceiling => true,
          RoundingMode::Down | RoundingMode::Floor => false,
          RoundingMode::HalfUp | RoundingMode::HalfDown | RoundingMode::HalfEven => half_up,
          RoundingMode::Up05 => up05_up,
        };
        assert_eq!(
          v.try_exp(mode),
          Ok(if up { d_hi } else { d_lo }),
          "exp({x}) mode={mode}"
        );
      }
    }
  }

  #[test]
  fn ln_positive_tiny_and_domain_errors() {
    type Dec28 = Decimal<U10, U28, i128>;

    // ln(1) = 0 exact across all modes.
    let one = Dec28::parse("1").unwrap();
    let zero = Dec28::parse("0").unwrap();
    for mode in SEVEN_MODES {
      assert_eq!(one.try_ln(mode), Ok(zero));
    }

    // Positive fractions, integers, and tiny inputs down to 1e-28.
    let cases: [(&str, &str, &str, &str); 6] = [
      (
        "0.37",
        "-0.9942522733438669236678872383",
        "-0.9942522733438669236678872383",
        "-0.9942522733438669236678872384",
      ),
      (
        "0.005",
        "-5.2983173665480366774532150308",
        "-5.2983173665480366774532150308",
        "-5.2983173665480366774532150309",
      ),
      (
        "2.5",
        "0.9162907318741550651835272118",
        "0.9162907318741550651835272117",
        "0.9162907318741550651835272118",
      ),
      (
        "1000",
        "6.9077552789821370520539743641",
        "6.9077552789821370520539743640",
        "6.9077552789821370520539743641",
      ),
      (
        "0.0000000000000000000000000001",
        "-64.4723826038332791525037607312",
        "-64.4723826038332791525037607311",
        "-64.4723826038332791525037607312",
      ),
      (
        "0.0000000000000000000000000007",
        "-62.5264724547779658473984079877",
        "-62.5264724547779658473984079877",
        "-62.5264724547779658473984079878",
      ),
    ];

    for (x, he, dn, up) in cases {
      let v = Dec28::parse(x).unwrap();
      assert_eq!(
        v.try_ln(RoundingMode::HalfEven),
        Ok(Dec28::parse(he).unwrap())
      );
      assert_eq!(
        v.checked_ln(RoundingMode::Down),
        Some(Dec28::parse(dn).unwrap())
      );
      assert_eq!(v.try_ln(RoundingMode::Up), Ok(Dec28::parse(up).unwrap()));
    }

    // Domain errors on zero and negative inputs.
    for bad in ["0", "-0.0000000000000000000000000001", "-1", "-42.5"] {
      let v = Dec28::parse(bad).unwrap();
      assert_eq!(v.try_ln(RoundingMode::HalfEven), Err(MathsError::Domain));
      assert_eq!(v.checked_ln(RoundingMode::HalfEven), None);
    }
  }

  #[test]
  fn log10_exact_powers_non_powers_and_domain_errors() {
    type Dec28 = Decimal<U10, U28, i128>;

    // Exact integer answers for positive, zero, and negative powers of 10 across all modes.
    let exact_powers = [
      ("1", "0"),
      ("10", "1"),
      ("1000000", "6"),
      ("1000000000", "9"),
      ("0.1", "-1"),
      ("0.0001", "-4"),
      ("0.000000000000000001", "-18"),
      ("0.0000000000000000000000000001", "-28"),
    ];
    for (x, expected) in exact_powers {
      let v = Dec28::parse(x).unwrap();
      let exp = Dec28::parse(expected).unwrap();
      for mode in SEVEN_MODES {
        assert_eq!(v.try_log10(mode), Ok(exp), "log10({x}) mode={mode}");
      }
    }

    // Scaled forms of powers of 10 also yield exact integer logarithms.
    let sc_pos = Scaled::new(Dec28::parse("100.0000").unwrap(), 4);
    let sc_neg = Scaled::new(Dec28::parse("0.0100").unwrap(), 4);
    assert_eq!(
      sc_pos
        .try_log10(RoundingMode::HalfEven)
        .unwrap()
        .into_value(),
      Dec28::parse("2").unwrap()
    );
    assert_eq!(
      sc_neg
        .try_log10(RoundingMode::HalfEven)
        .unwrap()
        .into_value(),
      Dec28::parse("-2").unwrap()
    );

    // Non-powers of 10.
    let cases: [(&str, &str, &str, &str); 5] = [
      (
        "2",
        "0.3010299956639811952137388947",
        "0.3010299956639811952137388947",
        "0.3010299956639811952137388948",
      ),
      (
        "3",
        "0.4771212547196624372950279033",
        "0.4771212547196624372950279032",
        "0.4771212547196624372950279033",
      ),
      (
        "0.5",
        "-0.3010299956639811952137388947",
        "-0.3010299956639811952137388947",
        "-0.3010299956639811952137388948",
      ),
      (
        "42.75",
        "1.6309361190641914456989114928",
        "1.6309361190641914456989114928",
        "1.6309361190641914456989114929",
      ),
      (
        "0.0000000000000000000000000007",
        "-27.1549019599857431692877837414",
        "-27.1549019599857431692877837414",
        "-27.1549019599857431692877837415",
      ),
    ];
    for (x, he, dn, up) in cases {
      let v = Dec28::parse(x).unwrap();
      assert_eq!(
        v.try_log10(RoundingMode::HalfEven),
        Ok(Dec28::parse(he).unwrap())
      );
      assert_eq!(
        v.checked_log10(RoundingMode::Down),
        Some(Dec28::parse(dn).unwrap())
      );
      assert_eq!(v.try_log10(RoundingMode::Up), Ok(Dec28::parse(up).unwrap()));
    }

    // Domain errors on zero and negative inputs.
    for bad in ["0", "-1", "-0.001"] {
      let v = Dec28::parse(bad).unwrap();
      assert_eq!(v.try_log10(RoundingMode::HalfEven), Err(MathsError::Domain));
      assert_eq!(v.checked_log10(RoundingMode::HalfEven), None);
    }
  }

  #[test]
  fn trig_identities_large_angles_and_tan_overflow() {
    type Dec28 = Decimal<U10, U28, i128>;
    type WideAngle = Decimal<U30, U28, i256>;

    // Exact identities at 0 across all modes.
    let zero = Dec28::parse("0").unwrap();
    let one = Dec28::parse("1").unwrap();
    for mode in SEVEN_MODES {
      assert_eq!(zero.try_sin(mode), Ok(zero));
      assert_eq!(zero.try_cos(mode), Ok(one));
      assert_eq!(zero.try_tan(mode), Ok(zero));
    }

    // Multiples of pi/2, moderate angles, and large angles via range reduction.
    let cases_28: [(&str, &str, &str, Option<&str>); 10] = [
      (
        "0.75",
        "0.6816387600233341667332419528",
        "0.7316888688738208863118387530",
        Some("0.9315964599440724611652027566"),
      ),
      (
        "-1.25",
        "-0.9489846193555862143484908470",
        "0.3153223623952686654475385524",
        Some("-3.0095696738628312881575638944"),
      ),
      (
        "2.3",
        "0.7457052121767201773854062116",
        "-0.6662760212798241933178805712",
        Some("-1.1192136417341321712323566941"),
      ),
      (
        "-4.1",
        "0.8182771110644105042650370244",
        "-0.5748239465332689115350286797",
        Some("-1.4235264831943658903011153087"),
      ),
      ("3.1415926535897932384626433833", "0", "-1", Some("0")),
      ("1.5707963267948966192313216916", "1", "0", None),
      (
        "1000000",
        "-0.3499935021712929521176524868",
        "0.9367521275331447869385325351",
        Some("-0.3736244539875990291734970886"),
      ),
      (
        "-1000000",
        "0.3499935021712929521176524868",
        "0.9367521275331447869385325351",
        Some("0.3736244539875990291734970886"),
      ),
      (
        "987654321.123456789",
        "0.9896949600432377473183557530",
        "-0.1431917807173793016541767490",
        Some("-6.9116743648619049095740466469"),
      ),
      (
        "-1234567890.5",
        "-0.7878048503168495282437214247",
        "-0.6159249287187898110544700531",
        Some("1.2790598554853008586008784646"),
      ),
    ];

    for (angle, exp_sin, exp_cos, exp_tan) in cases_28 {
      let x = Dec28::parse(angle).unwrap();
      assert_eq!(
        x.try_sin(RoundingMode::HalfEven),
        Ok(Dec28::parse(exp_sin).unwrap()),
        "sin({angle})"
      );
      assert_eq!(
        x.try_cos(RoundingMode::HalfEven),
        Ok(Dec28::parse(exp_cos).unwrap()),
        "cos({angle})"
      );
      match exp_tan {
        Some(t) => assert_eq!(
          x.try_tan(RoundingMode::HalfEven),
          Ok(Dec28::parse(t).unwrap()),
          "tan({angle})"
        ),
        None => {
          assert_eq!(x.try_tan(RoundingMode::HalfEven), Err(MathsError::Overflow));
          assert_eq!(x.checked_tan(RoundingMode::HalfEven), None);
        }
      }
    }

    // Odd multiples of pi/2 overflow tan: -pi/2 and 3*pi/2.
    for pole in [
      "-1.5707963267948966192313216916",
      "4.7123889803846898576939650749",
    ] {
      let x = Dec28::parse(pole).unwrap();
      assert_eq!(x.try_tan(RoundingMode::HalfEven), Err(MathsError::Overflow));
      assert_eq!(x.checked_tan(RoundingMode::HalfEven), None);
    }

    // Very large angles (+/-10^25) exercising Payne-Hanek range reduction.
    let pos_big = WideAngle::parse("10000000000000000000000000").unwrap();
    let neg_big = WideAngle::parse("-10000000000000000000000000").unwrap();
    assert_eq!(
      pos_big.try_sin(RoundingMode::HalfEven),
      Ok(WideAngle::parse("-0.7447898487448297999022969598").unwrap())
    );
    assert_eq!(
      pos_big.try_cos(RoundingMode::HalfEven),
      Ok(WideAngle::parse("-0.6672990942648233120970585698").unwrap())
    );
    assert_eq!(
      pos_big.try_tan(RoundingMode::HalfEven),
      Ok(WideAngle::parse("1.1161259698177465588730736225").unwrap())
    );
    assert_eq!(
      neg_big.try_sin(RoundingMode::HalfEven),
      Ok(WideAngle::parse("0.7447898487448297999022969598").unwrap())
    );
    assert_eq!(
      neg_big.try_cos(RoundingMode::HalfEven),
      Ok(WideAngle::parse("-0.6672990942648233120970585698").unwrap())
    );
    assert_eq!(
      neg_big.try_tan(RoundingMode::HalfEven),
      Ok(WideAngle::parse("-1.1161259698177465588730736225").unwrap())
    );
  }
}
