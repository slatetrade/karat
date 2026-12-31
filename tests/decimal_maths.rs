//! Integration tests for the pure `no_std` `maths` feature on `Decimal` and `Scaled`.
#![cfg(feature = "maths")]

use karat::{
  Decimal, MathsError, RoundingMode, Scaled, dec, i192, i256, i384, i512, i1024,
  traits::DecimalMaths,
  typenum::{
    U0, U1, U2, U3, U4, U6, U8, U10, U16, U18, U20, U21, U28, U50, U51, U53, U56, U67, U68, U71,
    U77, U100, U101, U201, U207, U208, U301, U304, U305, U306, U307, U308,
  },
  u1024,
};

#[path = "decimal_maths/golden.rs"]
mod golden;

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
fn wide_integer_roots_preserve_the_decimal_rounding_boundary() {
  use num_bigint::BigInt;

  type Whole = Decimal<U307, U0, i1024>;
  type Exponent = Decimal<U1, U1>;
  let decimal = |n: BigInt| n.to_string().parse::<Whole>().unwrap();
  let r = BigInt::from(10u8).pow(48) + 5u8;
  let root = decimal(r.clone());
  let previous = decimal(&r - 1u8);
  let next = decimal(&r + 1u8);
  let square = decimal(r.pow(2));
  let below = decimal(r.pow(2) - 1u8);
  let above = decimal(r.pow(2) + 1u8);
  let fifth = decimal(r.pow(5));
  for mode in ALL_MODES {
    assert_eq!(square.try_sqrt(mode), Ok(root));
    assert_eq!(fifth.try_powd(&dec!(0.2 as Exponent), mode), Ok(root));
    // The floors end in 4 below the exact square and in 5 above it.
    let down = matches!(
      mode,
      RoundingMode::Down | RoundingMode::Floor | RoundingMode::Up05
    );
    let up = matches!(
      mode,
      RoundingMode::Up | RoundingMode::Ceiling | RoundingMode::Up05
    );
    assert_eq!(below.try_sqrt(mode), Ok(if down { previous } else { root }));
    assert_eq!(above.try_sqrt(mode), Ok(if up { next } else { root }));
  }
}

#[test]
fn sqrt_exact_all_eight_modes() {
  type D8 = Decimal<U10, U8>;
  let sqrt2_expected = [
    (RoundingMode::Up, "1.41421357"),
    (RoundingMode::Down, "1.41421356"),
    (RoundingMode::Ceiling, "1.41421357"),
    (RoundingMode::Floor, "1.41421356"),
    (RoundingMode::HalfUp, "1.41421356"),
    (RoundingMode::HalfDown, "1.41421356"),
    (RoundingMode::HalfEven, "1.41421356"),
    (RoundingMode::Up05, "1.41421356"),
  ];
  for (mode, expected) in sqrt2_expected {
    assert_eq!(
      dec!(2 as D8).try_sqrt(mode).unwrap().to_string(),
      expected,
      "sqrt(2) mode={mode}"
    );
  }

  let sqrt3_expected = [
    (RoundingMode::Up, "1.73205081"),
    (RoundingMode::Down, "1.7320508"),
    (RoundingMode::Ceiling, "1.73205081"),
    (RoundingMode::Floor, "1.7320508"),
    (RoundingMode::HalfUp, "1.73205081"),
    (RoundingMode::HalfDown, "1.73205081"),
    (RoundingMode::HalfEven, "1.73205081"),
    (RoundingMode::Up05, "1.73205081"),
  ];
  for (mode, expected) in sqrt3_expected {
    assert_eq!(
      dec!(3 as D8).try_sqrt(mode).unwrap().to_string(),
      expected,
      "sqrt(3) mode={mode}"
    );
  }

  // Up05 boundary: truncated last digit 3 (stays down), 0 (rounds up), and 5 (rounds up).
  type D2 = Decimal<U4, U2>;
  assert_eq!(
    dec!(5 as D2)
      .try_sqrt(RoundingMode::Up05)
      .unwrap()
      .to_string(),
    "2.23"
  );
  assert_eq!(
    dec!(2.26 as D2)
      .try_sqrt(RoundingMode::Up05)
      .unwrap()
      .to_string(),
    "1.51"
  );
  assert_eq!(
    dec!(1.57 as D2)
      .try_sqrt(RoundingMode::Up05)
      .unwrap()
      .to_string(),
    "1.26"
  );

  // Exact squares and zero across all modes.
  for mode in ALL_MODES {
    assert_eq!(D8::ZERO.try_sqrt(mode).unwrap(), D8::ZERO);
    assert_eq!(D8::ONE.try_sqrt(mode).unwrap(), D8::ONE);
    assert_eq!(dec!(4 as D8).try_sqrt(mode).unwrap(), dec!(2));
    assert_eq!(dec!(0.25 as D8).try_sqrt(mode).unwrap(), dec!(0.5));
    assert_eq!(dec!(100 as D8).try_sqrt(mode).unwrap(), dec!(10));
    assert_eq!(dec!(-1 as D8).try_sqrt(mode), Err(MathsError::Domain));
    assert_eq!(dec!(-1 as D8).checked_sqrt(mode), None);
  }

  // Zero-integral overflow under directed rounding: sqrt(0.99) = 0.99498...
  type FracOnly = Decimal<U0, U2>;
  assert_eq!(
    dec!(0.99 as FracOnly)
      .try_sqrt(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0.99"
  );
  assert_eq!(
    dec!(0.99 as FracOnly).try_sqrt(RoundingMode::Up),
    Err(MathsError::Overflow)
  );
  assert_eq!(
    dec!(0.99 as FracOnly).try_sqrt(RoundingMode::Ceiling),
    Err(MathsError::Overflow)
  );
}

#[test]
fn sqrt_wide_precision_up_to_308_digits() {
  type D28 = Decimal<U10, U28>;
  assert_eq!(
    dec!(2 as D28)
      .try_sqrt(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1.4142135623730950488016887242"
  );

  type D56 = Decimal<U20, U56, i256>;
  assert_eq!(
    "2"
      .parse::<D56>()
      .unwrap()
      .try_sqrt(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1.41421356237309504880168872420969807856967187537694807318"
  );

  type D100 = Decimal<U53, U100, i512>;
  assert_eq!(
    "2"
      .parse::<D100>()
      .unwrap()
      .try_sqrt(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "\
1.41421356237309504880168872420969807856967187537694807317667973\
79907324784621070388503875343276415727"
  );

  type D207 = Decimal<U100, U207, i1024>;
  assert_eq!(
    "2"
      .parse::<D207>()
      .unwrap()
      .try_sqrt(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "\
1.4142135623730950488016887242096980785696718753769480731766797379\
9073247846210703885038753432764157273501384623091229702492483605\
5850737212644121497099935831413222665927505592755799950501152782\
06057147010956"
  );

  type D308 = Decimal<U100, U208, u1024>;
  assert_eq!(
    "4"
      .parse::<D308>()
      .unwrap()
      .try_sqrt(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "2"
  );
}

#[test]
fn exp_and_exp_m1_precision_and_cutoffs() {
  type D8 = Decimal<U10, U8>;
  assert_eq!(D8::ZERO.try_exp(RoundingMode::HalfEven).unwrap(), D8::ONE);
  assert_eq!(
    D8::ZERO.try_exp_m1(RoundingMode::HalfEven).unwrap(),
    D8::ZERO
  );
  assert_eq!(
    dec!(1 as D8)
      .try_exp(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "2.71828183"
  );
  assert_eq!(
    dec!(1 as D8)
      .try_exp_m1(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1.71828183"
  );
  assert_eq!(
    dec!(-1 as D8)
      .try_exp(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0.36787944"
  );
  assert_eq!(
    dec!(-1 as D8)
      .try_exp_m1(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "-0.63212056"
  );
  assert_eq!(
    dec!(10 as D8)
      .try_exp(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "22026.46579481"
  );

  // Zero-cancellation exp_m1 at 28 fraction digits.
  type D28 = Decimal<U10, U28>;
  assert_eq!(
    dec!(1 as D28)
      .try_exp(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "2.7182818284590452353602874714"
  );
  assert_eq!(
    dec!(-1 as D28)
      .try_exp_m1(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "-0.6321205588285576784044762298"
  );
  assert_eq!(
    "1e-25"
      .parse::<D28>()
      .unwrap()
      .try_exp_m1(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0.0000000000000000000000001"
  );
  assert_eq!(
    "-1e-25"
      .parse::<D28>()
      .unwrap()
      .try_exp_m1(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "-0.0000000000000000000000001"
  );

  // Extreme 307-digit exp(700) and exp(-690).
  type BigPos = Decimal<U305, U2, i1024>;
  assert_eq!(
    "700"
      .parse::<BigPos>()
      .unwrap()
      .try_exp(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "\
1014232054735004509455329595231267615204679572243073348780536281\
2493517025075236830454816031618297136953899163768858065865979600\
3958887856782822430088874025999989886783896566236936195016681178\
8936650523283913335079114617973413573867485706779762337988490148\
9612849999201100199130430066930357357609994944589.35"
  );

  type BigNeg = Decimal<U3, U304, i1024>;
  let neg690: BigNeg = "-690".parse().unwrap();
  assert_eq!(
    neg690.try_exp(RoundingMode::HalfEven).unwrap().to_string(),
    "\
0.00000000000000000000000000000000000000000000000000000000000000\
0000000000000000000000000000000000000000000000000000000000000000\
0000000000000000000000000000000000000000000000000000000000000000\
0000000000000000000000000000000000000000000000000000000000000000\
00000000000000000000000000000000000000000000021717"
  );
  assert_eq!(
    neg690
      .try_exp_m1(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "\
-0.9999999999999999999999999999999999999999999999999999999999999\
9999999999999999999999999999999999999999999999999999999999999999\
9999999999999999999999999999999999999999999999999999999999999999\
9999999999999999999999999999999999999999999999999999999999999999\
999999999999999999999999999999999999999999999978283"
  );

  // Underflow cutoff exp(-1000) and exp_m1(-1000) across all 8 rounding modes.
  type D4x2 = Decimal<U4, U2>;
  let neg1000: D4x2 = dec!(-1000);
  assert_eq!(
    dec!(1000 as D4x2).try_exp(RoundingMode::HalfEven),
    Err(MathsError::Overflow)
  );
  assert_eq!(
    dec!(1000 as D4x2).try_exp_m1(RoundingMode::HalfEven),
    Err(MathsError::Overflow)
  );

  for (mode, exp_s, em1_s) in [
    (RoundingMode::Up, "0.01", "-1"),
    (RoundingMode::Down, "0", "-0.99"),
    (RoundingMode::Ceiling, "0.01", "-0.99"),
    (RoundingMode::Floor, "0", "-1"),
    (RoundingMode::HalfUp, "0", "-1"),
    (RoundingMode::HalfDown, "0", "-1"),
    (RoundingMode::HalfEven, "0", "-1"),
    (RoundingMode::Up05, "0.01", "-0.99"),
  ] {
    assert_eq!(
      neg1000.try_exp(mode).unwrap().to_string(),
      exp_s,
      "exp(-1000) {mode}"
    );
    assert_eq!(
      neg1000.try_exp_m1(mode).unwrap().to_string(),
      em1_s,
      "exp_m1(-1000) {mode}"
    );
  }

  // Tiny directed rounding: exp(0.01) = 1.0100501..., exp_m1(-0.01) = -0.0099501...
  assert_eq!(
    dec!(0.01 as D4x2)
      .try_exp(RoundingMode::Up)
      .unwrap()
      .to_string(),
    "1.02"
  );
  assert_eq!(
    dec!(0.01 as D4x2)
      .try_exp(RoundingMode::Down)
      .unwrap()
      .to_string(),
    "1.01"
  );
  assert_eq!(
    dec!(0.01 as D4x2)
      .try_exp_m1(RoundingMode::Up)
      .unwrap()
      .to_string(),
    "0.02"
  );
  assert_eq!(
    dec!(-0.01 as D4x2)
      .try_exp_m1(RoundingMode::Down)
      .unwrap()
      .to_string(),
    "0"
  );
  assert_eq!(
    dec!(-0.01 as D4x2)
      .try_exp_m1(RoundingMode::Up)
      .unwrap()
      .to_string(),
    "-0.01"
  );
}

#[test]
fn ln_log10_log2_exact_and_high_precision() {
  type D8 = Decimal<U10, U8>;
  for mode in ALL_MODES {
    assert_eq!(D8::ZERO.try_ln(mode), Err(MathsError::Domain));
    assert_eq!(dec!(-1 as D8).try_ln(mode), Err(MathsError::Domain));
    assert_eq!(D8::ZERO.try_log10(mode), Err(MathsError::Domain));
    assert_eq!(D8::ZERO.try_log2(mode), Err(MathsError::Domain));
    assert_eq!(D8::ONE.try_ln(mode).unwrap(), D8::ZERO);
    assert_eq!(dec!(100 as D8).try_log10(mode).unwrap(), dec!(2));
    assert_eq!(dec!(0.001 as D8).try_log10(mode).unwrap(), dec!(-3));
    assert_eq!(dec!(8 as D8).try_log2(mode).unwrap(), dec!(3));
    assert_eq!(dec!(0.25 as D8).try_log2(mode).unwrap(), dec!(-2));
    assert_eq!(dec!(0.125 as D8).try_log2(mode).unwrap(), dec!(-3));
  }

  type D28 = Decimal<U10, U28>;
  assert_eq!(
    dec!(3 as D28)
      .try_ln(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1.0986122886681096913952452369"
  );
  assert_eq!(
    dec!(3 as D28)
      .try_log10(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0.4771212547196624372950279033"
  );
  assert_eq!(
    dec!(3 as D28)
      .try_log2(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1.5849625007211561814537389439"
  );
  assert_eq!(
    dec!(1.00000001 as D28)
      .try_ln(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0.0000000099999999500000003333"
  );

  // Near-1 at 306 fraction digits (zero cancellation).
  type Near1 = Decimal<U1, U306, i1024>;
  let x: Near1 = format!("1.{}1", "0".repeat(199)).parse().unwrap();
  assert_eq!(
    x.try_ln(RoundingMode::HalfEven).unwrap().to_string(),
    format!("0.{}1", "0".repeat(199))
  );
  assert_eq!(
    x.try_log10(RoundingMode::HalfEven).unwrap().to_string(),
    format!(
      "0.{}\
4342944819032518276511289189166050822943970058036665661144537831\
658646492088707747292249493384317483187061",
      "0".repeat(200)
    )
  );

  // Huge value log at 301 digits.
  type BigLog = Decimal<U201, U100, i1024>;
  let big: BigLog = format!("1{}", "0".repeat(200)).parse().unwrap();
  assert_eq!(
    big.try_ln(RoundingMode::HalfEven).unwrap().to_string(),
    "\
460.517018598809136803598290936872841520220297725754595206665580\
1935145219354704960471994410179196596684"
  );
  assert_eq!(
    big.try_log10(RoundingMode::HalfEven).unwrap().to_string(),
    "200"
  );
  assert_eq!(
    big.try_log2(RoundingMode::HalfEven).unwrap().to_string(),
    "\
664.385618977472469574063885897878035172966278604916122410951279\
1631869553217250431700279486718740310199"
  );
}

#[test]
fn pow_all_variants_and_edge_cases() {
  type D28 = Decimal<U10, U28>;

  // Zero exponent and zero base rules.
  assert_eq!(
    D28::ZERO.try_powu(0, RoundingMode::HalfEven).unwrap(),
    D28::ONE
  );
  assert_eq!(
    D28::ZERO.try_powi(0, RoundingMode::HalfEven).unwrap(),
    D28::ONE
  );
  assert_eq!(
    D28::ZERO
      .try_powd(&D28::ZERO, RoundingMode::HalfEven)
      .unwrap(),
    D28::ONE
  );
  assert_eq!(
    D28::ZERO.try_powf(0.0, RoundingMode::HalfEven).unwrap(),
    D28::ONE
  );
  assert_eq!(
    D28::ZERO.try_powi(-1, RoundingMode::HalfEven),
    Err(MathsError::Domain)
  );
  assert_eq!(
    D28::ZERO.try_powd(&dec!(-0.5 as D28), RoundingMode::HalfEven),
    Err(MathsError::Domain)
  );
  assert_eq!(
    D28::ZERO.try_powf(-2.0, RoundingMode::HalfEven),
    Err(MathsError::Domain)
  );

  // Negative base with non-integer exponent -> Domain; non-finite f64 -> NonFiniteExponent.
  assert_eq!(
    dec!(-2 as D28).try_powd(&dec!(0.5 as D28), RoundingMode::HalfEven),
    Err(MathsError::Domain)
  );
  assert_eq!(
    dec!(-2 as D28).try_powf(0.5, RoundingMode::HalfEven),
    Err(MathsError::Domain)
  );
  assert_eq!(
    dec!(2 as D28).try_powf(f64::NAN, RoundingMode::HalfEven),
    Err(MathsError::NonFiniteExponent)
  );
  assert_eq!(
    dec!(2 as D28).try_powf(f64::INFINITY, RoundingMode::HalfEven),
    Err(MathsError::NonFiniteExponent)
  );
  assert_eq!(
    dec!(2 as D28).try_powf(f64::NEG_INFINITY, RoundingMode::HalfEven),
    Err(MathsError::NonFiniteExponent)
  );

  // Zero-integral overflow for x^0 = 1.
  assert_eq!(
    Decimal::<U0, U2>::ZERO.try_powu(0, RoundingMode::HalfEven),
    Err(MathsError::Overflow)
  );

  // Exact integer powers including negative base parity and i64::MIN.
  assert_eq!(
    dec!(1.2 as D28)
      .try_powu(3, RoundingMode::HalfEven)
      .unwrap(),
    dec!(1.728)
  );
  assert_eq!(
    dec!(2 as D28).try_powi(-3, RoundingMode::HalfEven).unwrap(),
    dec!(0.125)
  );
  assert_eq!(
    dec!(-2 as D28).try_powi(3, RoundingMode::HalfEven).unwrap(),
    dec!(-8)
  );
  assert_eq!(
    dec!(-2 as D28).try_powi(4, RoundingMode::HalfEven).unwrap(),
    dec!(16)
  );
  assert_eq!(
    dec!(-2 as D28)
      .try_powi(-2, RoundingMode::HalfEven)
      .unwrap(),
    dec!(0.25)
  );
  assert_eq!(
    dec!(10 as D28)
      .try_powi(-5, RoundingMode::HalfEven)
      .unwrap(),
    dec!(0.00001)
  );
  assert_eq!(
    dec!(0.1 as D28)
      .try_powu(5, RoundingMode::HalfEven)
      .unwrap(),
    dec!(0.00001)
  );
  assert_eq!(
    dec!(2 as D28)
      .try_powi(i64::MIN, RoundingMode::Down)
      .unwrap(),
    D28::ZERO
  );
  assert_eq!(
    dec!(-1 as D28)
      .try_powi(i64::MIN, RoundingMode::HalfEven)
      .unwrap(),
    D28::ONE
  );

  // Large integer exponent via BigFloat fallback.
  assert_eq!(
    dec!(1.0001 as D28)
      .try_powu(10_000, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "2.7181459268252248640376646749"
  );
  assert_eq!(
    dec!(0.9999 as D28)
      .try_powu(10_000, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0.3678610464329299241113356722"
  );

  // Fractional powd and powf, including exact 0.5 / -0.5.
  assert_eq!(
    dec!(4 as D28)
      .try_powd(&dec!(-0.5 as D28), RoundingMode::HalfEven)
      .unwrap(),
    dec!(0.5)
  );
  assert_eq!(
    dec!(0.25 as D28)
      .try_powf(-0.5, RoundingMode::HalfEven)
      .unwrap(),
    dec!(2)
  );
  assert_eq!(
    dec!(2 as D28)
      .try_powd(&dec!(1.5 as D28), RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "2.8284271247461900976033774484"
  );
  assert_eq!(
    dec!(3.5 as D28)
      .try_powd(&dec!(2.25 as D28), RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "16.7553343983754108060189284262"
  );
  assert_eq!(
    dec!(2 as D28)
      .try_powd(&dec!(-1.25 as D28), RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0.4204482076268572715155627381"
  );
  assert_eq!(
    dec!(2 as D28)
      .try_powf(1.5, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "2.8284271247461900976033774484"
  );
  assert_eq!(
    dec!(-2 as D28)
      .try_powd(&dec!(3 as D28), RoundingMode::HalfEven)
      .unwrap(),
    dec!(-8)
  );
  assert_eq!(
    dec!(-2 as D28)
      .try_powf(3.0, RoundingMode::HalfEven)
      .unwrap(),
    dec!(-8)
  );
  assert_eq!(
    dec!(1 as D28)
      .try_powf(1e25, RoundingMode::HalfEven)
      .unwrap(),
    D28::ONE
  );

  // Huge integer exponent > u64::MAX: (1 + 10^-50)^(10^50) ~= e * (1 - 0.5e-50).
  type D101 = Decimal<U51, U50, i384>;
  let base: D101 = format!("1.{}1", "0".repeat(49)).parse().unwrap();
  let exp: D101 = format!("1{}", "0".repeat(50)).parse().unwrap();
  assert_eq!(
    base
      .try_powd(&exp, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "2.71828182845904523536028747135266249775724709369995"
  );
}

#[test]
fn trig_sin_cos_tan_and_payne_hanek() {
  type D8 = Decimal<U10, U8>;
  assert_eq!(D8::ZERO.try_sin(RoundingMode::HalfEven).unwrap(), D8::ZERO);
  assert_eq!(D8::ZERO.try_cos(RoundingMode::HalfEven).unwrap(), D8::ONE);
  assert_eq!(D8::ZERO.try_tan(RoundingMode::HalfEven).unwrap(), D8::ZERO);
  assert_eq!(
    D8::ZERO.try_sin_cos(RoundingMode::HalfEven).unwrap(),
    (D8::ZERO, D8::ONE)
  );

  // Zero-integral overflow for cos(0) = 1.
  assert_eq!(
    Decimal::<U0, U2>::ZERO.try_cos(RoundingMode::HalfEven),
    Err(MathsError::Overflow)
  );
  assert_eq!(
    Decimal::<U0, U2>::ZERO.try_sin_cos(RoundingMode::HalfEven),
    Err(MathsError::Overflow)
  );

  let (s, c) = dec!(0.5 as D8).try_sin_cos(RoundingMode::HalfEven).unwrap();
  assert_eq!(s.to_string(), "0.47942554");
  assert_eq!(c.to_string(), "0.87758256");
  assert_eq!(
    dec!(0.5 as D8)
      .try_tan(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0.54630249"
  );
  assert_eq!(
    dec!(-1.23456789 as D8)
      .try_sin(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "-0.94400573"
  );
  assert_eq!(
    dec!(-1.23456789 as D8)
      .try_cos(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0.32992907"
  );
  assert_eq!(
    dec!(-1.23456789 as D8)
      .try_tan(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "-2.8612384"
  );

  // Near pi/2: tan overflow in Decimal<U1, U8>.
  type Narrow = Decimal<U1, U8>;
  assert_eq!(
    dec!(1.57079633 as Narrow).try_tan(RoundingMode::HalfEven),
    Err(MathsError::Overflow)
  );

  // Tiny angle directed rounding.
  type D2 = Decimal<U2, U2>;
  assert_eq!(
    dec!(0.01 as D2)
      .try_sin(RoundingMode::Down)
      .unwrap()
      .to_string(),
    "0"
  );
  assert_eq!(
    dec!(0.01 as D2)
      .try_sin(RoundingMode::Up)
      .unwrap()
      .to_string(),
    "0.01"
  );
  assert_eq!(
    dec!(0.01 as D2)
      .try_cos(RoundingMode::Down)
      .unwrap()
      .to_string(),
    "0.99"
  );
  assert_eq!(
    dec!(0.01 as D2)
      .try_cos(RoundingMode::Up)
      .unwrap()
      .to_string(),
    "1"
  );
  assert_eq!(
    dec!(0.01 as D2)
      .try_tan(RoundingMode::Up)
      .unwrap()
      .to_string(),
    "0.02"
  );
  assert_eq!(
    dec!(0.01 as D2)
      .try_tan(RoundingMode::Down)
      .unwrap()
      .to_string(),
    "0.01"
  );

  // Payne-Hanek range reduction across 10^9, 10^20, 10^50, 10^100, 10^200, and 10^300!
  let (s9, c9) = dec!(1_000_000_000 as D8)
    .try_sin_cos(RoundingMode::HalfEven)
    .unwrap();
  assert_eq!(s9.to_string(), "0.54584345");
  assert_eq!(c9.to_string(), "0.83788718");

  type D20 = Decimal<U21, U18, i192>;
  let x20: D20 = "100000000000000000000".parse().unwrap();
  let (s20, c20) = x20.try_sin_cos(RoundingMode::HalfEven).unwrap();
  assert_eq!(s20.to_string(), "-0.645251285265780844");
  assert_eq!(c20.to_string(), "0.7639704044417283");
  assert_eq!(
    x20.try_tan(RoundingMode::HalfEven).unwrap().to_string(),
    "-0.844602463019884254"
  );

  type D50 = Decimal<U51, U20, i256>;
  let x50: D50 = format!("1{}", "0".repeat(50)).parse().unwrap();
  let (s50, c50) = x50.try_sin_cos(RoundingMode::HalfEven).unwrap();
  assert_eq!(s50.to_string(), "-0.78967249342931008271");
  assert_eq!(c50.to_string(), "-0.61352860823366356226");
  assert_eq!(
    x50.try_tan(RoundingMode::HalfEven).unwrap().to_string(),
    "1.2870997095029703645"
  );

  type D100 = Decimal<U101, U50, i512>;
  let x100: D100 = format!("1{}", "0".repeat(100)).parse().unwrap();
  let (s100, c100) = x100.try_sin_cos(RoundingMode::HalfEven).unwrap();
  assert_eq!(
    s100.to_string(),
    "-0.37237612366127668826208669555316429571966788356743"
  );
  assert_eq!(
    c100.to_string(),
    "-0.92808190507465534345619464377695592818318207643905"
  );
  assert_eq!(
    x100.try_tan(RoundingMode::HalfEven).unwrap().to_string(),
    "0.40123196199081435418575434365329495832387026112924"
  );

  type D200 = Decimal<U201, U100, i1024>;
  let x200: D200 = format!("1{}", "0".repeat(200)).parse().unwrap();
  let (s200, c200) = x200.try_sin_cos(RoundingMode::HalfEven).unwrap();
  assert_eq!(
    s200.to_string(),
    "\
0.96917148107026295906613534948015047781479833481459460084231065\
52865274372486991058132893822866552991"
  );
  assert_eq!(
    c200.to_string(),
    "\
-0.2463871755592667343321467305440442677542222783534439334111695\
279003911141412032547752120229260065345"
  );

  type D300 = Decimal<U301, U6, i1024>;
  let x300: D300 = format!("1{}", "0".repeat(300)).parse().unwrap();
  let (s300, c300) = x300.try_sin_cos(RoundingMode::HalfEven).unwrap();
  assert_eq!(s300.to_string(), "-0.98575");
  assert_eq!(c300.to_string(), "-0.168214");
  assert_eq!(
    x300.try_tan(RoundingMode::HalfEven).unwrap().to_string(),
    "5.860082"
  );
}

#[test]
fn constants_all_layouts_and_modes() {
  type IntOnly = Decimal<U1, U0, i8>;
  assert_eq!(
    IntOnly::checked_pi(RoundingMode::Down).unwrap().to_string(),
    "3"
  );
  assert_eq!(
    IntOnly::checked_pi(RoundingMode::Up).unwrap().to_string(),
    "4"
  );
  assert_eq!(
    IntOnly::checked_tau(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "6"
  );
  assert_eq!(
    IntOnly::checked_e(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "3"
  );
  assert_eq!(
    IntOnly::checked_e(RoundingMode::Down).unwrap().to_string(),
    "2"
  );
  assert_eq!(
    IntOnly::checked_ln2(RoundingMode::Down)
      .unwrap()
      .to_string(),
    "0"
  );
  assert_eq!(
    IntOnly::checked_ln2(RoundingMode::Up).unwrap().to_string(),
    "1"
  );
  assert_eq!(
    IntOnly::checked_ln10(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "2"
  );
  assert_eq!(
    IntOnly::checked_sqrt2(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1"
  );

  type FracOnly = Decimal<U0, U4>;
  assert_eq!(FracOnly::checked_pi(RoundingMode::HalfEven), None);
  assert_eq!(FracOnly::checked_tau(RoundingMode::HalfEven), None);
  assert_eq!(FracOnly::checked_e(RoundingMode::HalfEven), None);
  assert_eq!(FracOnly::checked_ln10(RoundingMode::HalfEven), None);
  assert_eq!(FracOnly::checked_sqrt2(RoundingMode::HalfEven), None);
  assert_eq!(
    FracOnly::checked_ln2(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0.6931"
  );

  type D28 = Decimal<U10, U28>;
  assert_eq!(
    D28::checked_pi(RoundingMode::HalfEven).unwrap().to_string(),
    "3.1415926535897932384626433833"
  );
  assert_eq!(
    D28::checked_tau(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "6.2831853071795864769252867666"
  );
  assert_eq!(
    D28::checked_e(RoundingMode::HalfEven).unwrap().to_string(),
    "2.7182818284590452353602874714"
  );
  assert_eq!(
    D28::checked_ln2(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0.6931471805599453094172321215"
  );
  assert_eq!(
    D28::checked_ln10(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "2.3025850929940456840179914547"
  );
  assert_eq!(
    D28::checked_sqrt2(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1.4142135623730950488016887242"
  );

  // Full 306-digit pi and 308-digit ln2!
  type Pi306 = Decimal<U1, U306, i1024>;
  assert_eq!(
    Pi306::checked_pi(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "\
3.14159265358979323846264338327950288419716939937510582097494459\
2307816406286208998628034825342117067982148086513282306647093844\
6095505822317253594081284811174502841027019385211055596446229489\
5493038196442881097566593344612847564823378678316527120190914564\
8566923460348610454326648213393607260249141273724587"
  );

  type Ln2Max = Decimal<U0, U308, u1024>;
  assert_eq!(
    Ln2Max::checked_ln2(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "\
0.69314718055994530941723212145817656807550013436025525412068000\
9493393621969694715605863326996418687542001481020570685733685520\
2357581305570326707516350759619307275708283714351903070386238916\
7347112335011536449795523912047517268157493206515552473413952588\
29504530070953263666426541042391578149520437404303855"
  );
}

#[test]
fn scaled_unsigned_and_trait_dispatch() {
  fn exp_of_ln<T: DecimalMaths>(x: &T) -> T {
    x.try_ln(RoundingMode::HalfEven)
      .unwrap()
      .try_exp(RoundingMode::HalfEven)
      .unwrap()
  }

  type D8 = Decimal<U10, U8>;
  assert_eq!(exp_of_ln(&dec!(2 as D8)).to_string(), "2");

  // Scaled keeps Fraction scale on maths outputs and constants.
  type SD8 = Scaled<D8>;
  let x: SD8 = "2.0".parse().unwrap();
  assert_eq!(x.scale(), 1);
  let r = x.try_sqrt(RoundingMode::HalfEven).unwrap();
  assert_eq!(r.to_string(), "1.41421356");
  assert_eq!(r.scale(), 8);
  let pi = SD8::checked_pi(RoundingMode::HalfEven).unwrap();
  assert_eq!(pi.to_string(), "3.14159265");
  assert_eq!(pi.scale(), 8);
  assert_eq!(exp_of_ln(&x).scale(), 8);

  // Unsigned storage rejects negative outputs with Overflow.
  type U8D = Decimal<U10, U8, u64>;
  assert_eq!(
    dec!(0.5 as U8D).try_ln(RoundingMode::HalfEven),
    Err(MathsError::Overflow)
  );
  assert_eq!(
    dec!(4 as U8D).try_sin(RoundingMode::HalfEven),
    Err(MathsError::Overflow)
  );
  assert_eq!(
    dec!(2 as U8D)
      .try_sqrt(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1.41421356"
  );

  // Error `Display` and the `is_*` predicates.
  assert!(MathsError::Domain.is_domain());
  assert!(MathsError::Overflow.is_overflow());
  assert!(MathsError::NonFiniteExponent.is_non_finite_exponent());
  assert!(!MathsError::Domain.to_string().is_empty());
  assert!(!MathsError::Overflow.to_string().is_empty());
  assert!(!MathsError::NonFiniteExponent.to_string().is_empty());
}

#[test]
fn exact_representable_powers_all_modes() {
  type D8 = Decimal<U10, U8>;

  let powd_cases = [
    ("4", "1.5", "8"),
    ("9", "1.5", "27"),
    ("32", "0.2", "2"),
    ("81", "0.75", "27"),
    ("2.25", "1.5", "3.375"),
    ("0.0625", "0.25", "0.5"),
    ("625", "0.25", "5"),
    ("1024", "0.1", "2"),
    ("0.25", "-1.5", "8"),
    ("0.0625", "-0.75", "8"),
  ];
  for (base_s, exp_s, expected) in powd_cases {
    let base: D8 = base_s.parse().unwrap();
    let exp: D8 = exp_s.parse().unwrap();
    for mode in ALL_MODES {
      assert_eq!(
        base.try_powd(&exp, mode).unwrap().to_string(),
        expected,
        "{base_s}^{exp_s} mode={mode}"
      );
    }
  }

  let powf_cases = [
    ("4", 1.5_f64, "8"),
    ("9", 1.5_f64, "27"),
    ("2.25", 1.5_f64, "3.375"),
    ("0.0625", 0.25_f64, "0.5"),
    ("0.25", -1.5_f64, "8"),
  ];
  for (base_s, exp_f, expected) in powf_cases {
    let base: D8 = base_s.parse().unwrap();
    for mode in ALL_MODES {
      assert_eq!(
        base.try_powf(exp_f, mode).unwrap().to_string(),
        expected,
        "{base_s}^{exp_f} mode={mode}"
      );
    }
  }

  // Exact negative power of a base whose reduced mantissa is 5: 0.50^-1000 == 2^1000.
  type D305 = Decimal<U305, U2, i1024>;
  let half: D305 = "0.50".parse().unwrap();
  let pow2_1000 = "\
10715086071862673209484250490600018105614048117055336074437503883703510511249361\
22493198378815695858127594672917553146825187145285692314043598457757469857480393\
45677748242309854210746050623711418779541821530464749835819412673987675591655439\
46077062914571196477686542167660429831652624386837205668069376";
  for mode in ALL_MODES {
    assert_eq!(
      half.try_powi(-1000, mode).unwrap().to_string(),
      pow2_1000,
      "0.50^-1000 mode={mode}"
    );
  }

  // Exact negative power of a base whose reduced mantissa is 2: 0.2^-439 == 5^439.
  type D307 = Decimal<U307, U1, u1024>;
  let fifth: D307 = "0.2".parse().unwrap();
  let pow5_439 = "\
70442036573682676549979635333990733626164350281192871361559135791038285753487543\
20407683252191444984251679748026716820348830581495335264327008768397087534125607\
70096255606550173694274849035492314362157712176657223641317643810720045951941052\
4798611893137624690778533960433538396728181396611034870147705078125";
  for mode in ALL_MODES {
    assert_eq!(
      fifth.try_powi(-439, mode).unwrap().to_string(),
      pow5_439,
      "0.2^-439 mode={mode}"
    );
  }
}

#[test]
fn cross_layout_powd() {
  use karat::traits::FixedDecimal;

  fn pow_generic<T: DecimalMaths, E: FixedDecimal>(x: &T, exp: &E, mode: RoundingMode) -> T {
    x.try_powd(exp, mode).unwrap()
  }

  // Unsigned base raised to a negative signed exponent.
  type UnsignedD = Decimal<U10, U8, u64>;
  type SignedIntExp = Decimal<U2, U0>;
  for mode in ALL_MODES {
    assert_eq!(
      dec!(2 as UnsignedD)
        .try_powd(&dec!(-3 as SignedIntExp), mode)
        .unwrap()
        .to_string(),
      "0.125"
    );
  }
  assert_eq!(
    pow_generic(
      &dec!(2 as UnsignedD),
      &dec!(-3 as SignedIntExp),
      RoundingMode::HalfEven
    )
    .to_string(),
    "0.125"
  );

  // Pure-fraction base (INTEGRAL == 0) raised to an exponent >= 1.
  type Discount = Decimal<U0, U8>;
  type Years = Decimal<U4, U1>;
  assert_eq!(
    dec!(0.95 as Discount)
      .try_powd(&dec!(12.5 as Years), RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0.52667786"
  );

  // Pure-integer base (FRACTION == 0) raised to fractional exponents.
  type IntD = Decimal<U10, U0>;
  type FracExp = Decimal<U2, U1>;
  for mode in ALL_MODES {
    assert_eq!(
      dec!(4 as IntD)
        .try_powd(&dec!(0.5 as FracExp), mode)
        .unwrap()
        .to_string(),
      "2"
    );
    assert_eq!(
      dec!(4 as IntD)
        .try_powd(&dec!(1.5 as FracExp), mode)
        .unwrap()
        .to_string(),
      "8"
    );
  }
  let half_tie_expected = [
    (RoundingMode::Up, "1"),
    (RoundingMode::Down, "0"),
    (RoundingMode::Ceiling, "1"),
    (RoundingMode::Floor, "0"),
    (RoundingMode::HalfUp, "1"),
    (RoundingMode::HalfDown, "0"),
    (RoundingMode::HalfEven, "0"),
    (RoundingMode::Up05, "1"),
  ];
  for (mode, expected) in half_tie_expected {
    assert_eq!(
      dec!(4 as IntD)
        .try_powd(&dec!(-0.5 as FracExp), mode)
        .unwrap()
        .to_string(),
      expected,
      "4^-0.5 on IntD mode={mode}"
    );
  }

  // Scaled cross-layout powd with both bare Decimal and Scaled exponents.
  type SUnsigned = Scaled<UnsignedD>;
  let sb: SUnsigned = "2.0".parse().unwrap();
  let r1 = sb
    .try_powd(&dec!(-3 as SignedIntExp), RoundingMode::HalfEven)
    .unwrap();
  assert_eq!(r1.to_string(), "0.12500000");
  assert_eq!(r1.scale(), 8);
  let se: Scaled<SignedIntExp> = "-3".parse().unwrap();
  let r2 = sb.try_powd(&se, RoundingMode::HalfEven).unwrap();
  assert_eq!(r2.to_string(), "0.12500000");
  assert_eq!(r2.scale(), 8);
}

#[test]
fn tan_convergents_near_pi_over_2() {
  use karat::{
    i576,
    typenum::{U7, U150, U300},
  };

  type D150 = Decimal<U150, U10, i576>;
  let x150: D150 = "\
560219497580947057306773633539996755265808961197716652143547400795416199119304\
244301217303604639042434558619309009200178983897773604265856872012543833"
    .parse()
    .unwrap();
  assert_eq!(
    x150.try_tan(RoundingMode::HalfEven).unwrap().to_string(),
    "\
-946868119415161689720259272044113678988391503851784812235062518363973115825679\
366799744734078870066785725279707314417546168197067580816218220039741997.0414018593"
  );

  type D300 = Decimal<U300, U7, i1024>;
  let x300: D300 = "\
219447912624940484398761823140896675503531936692212883190492145302809473295183\
278827692883602268851497005685565410108046733653940445218472946432586924572909\
932047904306028850762089979592367259028683904661530649454960148191802406089151\
60275700679157944912620668398103078409210240256854194720076369274"
    .parse()
    .unwrap();
  assert_eq!(
    x300.try_tan(RoundingMode::HalfEven).unwrap().to_string(),
    "\
406208524478409897633292836974554746046526855485458532546913334968990987769520\
391333426195496774829226380530703537226008169254190247264042263970932663697092\
131693548982316421250564971156495363632440782682345901212909158772187979271634\
88769637291472899319249945040285170411666790079379961004801725003.2778745"
  );
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_storages_maths() {
  use karat::{Int, typenum::U256};
  use std::{boxed::Box, rc::Rc};

  type BoxD = Decimal<U20, U56, Int<U256, Box<[u64; 4]>>>;
  type RcD = Decimal<U20, U56, Int<U256, Rc<[u64; 4]>>>;

  let b: BoxD = "2".parse().unwrap();
  assert_eq!(
    b.try_sqrt(RoundingMode::HalfEven).unwrap().to_string(),
    "1.41421356237309504880168872420969807856967187537694807318"
  );
  let r: RcD = "1".parse().unwrap();
  assert_eq!(
    r.try_exp(RoundingMode::HalfEven).unwrap().to_string(),
    "2.71828182845904523536028747135266249775724709369995957497"
  );
  #[cfg(target_has_atomic = "ptr")]
  {
    use std::sync::Arc;
    type ArcD = Decimal<U20, U56, Int<U256, Arc<[u64; 4]>>>;
    let a: ArcD = "2".parse().unwrap();
    assert_eq!(
      a.try_ln(RoundingMode::HalfEven).unwrap().to_string(),
      "0.69314718055994530941723212145817656807550013436025525412"
    );
  }
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_storage_maths() {
  use karat::{Int, typenum::U256};
  type TriD = Decimal<U20, U56, Int<U256, triomphe::Arc<[u64; 4]>>>;
  let t: TriD = "2".parse().unwrap();
  assert_eq!(
    t.try_sqrt(RoundingMode::HalfEven).unwrap().to_string(),
    "1.41421356237309504880168872420969807856967187537694807318"
  );
}

/// `1` and one unit more, and `1` and one unit less, of a type with fraction digits.
fn neighbours_of_one<D: DecimalMaths>() -> (String, String) {
  let fraction = D::FRACTION as usize;
  (
    format!("1.{}1", "0".repeat(fraction - 1)),
    format!("0.{}", "9".repeat(fraction)),
  )
}

/// `e^x - 1` where `e^x` is less than half a unit is `-1` and a little less in magnitude, however
/// small `e^x` is: a mode toward zero or up never gives `-1`.
#[test]
fn exp_m1_of_large_negative_operands() {
  #[inline(never)]
  fn check<D: DecimalMaths>(operands: core::ops::RangeInclusive<u32>) {
    let above = if D::FRACTION == 0 {
      "0".to_string()
    } else {
      format!("-{}", neighbours_of_one::<D>().1)
    };
    for operand in operands {
      let x: D = format!("-{operand}").parse().unwrap();
      for mode in ALL_MODES {
        let expected = match mode {
          RoundingMode::Down | RoundingMode::Ceiling => above.as_str(),
          // `0` ends in 0, and `0.99` in 9.
          RoundingMode::Up05 if D::FRACTION > 0 => above.as_str(),
          _ => "-1",
        };
        assert_eq!(
          x.try_exp_m1(mode).unwrap().to_string(),
          expected,
          "exp_m1(-{operand}) {mode}, {} fraction digits",
          D::FRACTION
        );
      }
    }
  }

  // From the first operand below `-(F * ln(10) + ln(2))` on.
  check::<Decimal<U3, U0>>(1..=999);
  check::<Decimal<U16, U2>>(6..=1100);
  check::<Decimal<U10, U8>>(20..=1100);
  check::<Decimal<U20, U18>>(43..=1100);
  check::<Decimal<U10, U28>>(66..=1100);
  check::<Decimal<U20, U56, i256>>(130..=1100);
}

/// Powers whose logarithm is far below half a unit are one and a little more or less, which no
/// precision tells from one, and a directed mode takes the neighbour of one.
#[test]
fn powers_with_tiny_exponents() {
  /// `value` is above one, or below it.
  fn expected<D: DecimalMaths>(above: bool, mode: RoundingMode) -> String {
    let (next, previous) = neighbours_of_one::<D>();
    match mode {
      RoundingMode::Up | RoundingMode::Ceiling | RoundingMode::Up05 if above => next,
      RoundingMode::Down | RoundingMode::Floor | RoundingMode::Up05 if !above => previous,
      _ => "1".to_string(),
    }
  }

  #[inline(never)]
  fn check<D: DecimalMaths>() {
    for (base, base_above) in [("2", true), ("0.5", false)] {
      let x: D = base.parse().unwrap();
      for exponent in [1e-30, 1e-60, 1e-110, 1e-116, 1e-300, 5e-324] {
        for mode in ALL_MODES {
          for (y, above) in [(exponent, base_above), (-exponent, !base_above)] {
            assert_eq!(
              x.try_powf(y, mode).unwrap().to_string(),
              expected::<D>(above, mode),
              "{base}^{y:e} {mode}, {} fraction digits",
              D::FRACTION
            );
          }
        }
      }
    }
  }

  check::<Decimal<U16, U2>>();
  check::<Decimal<U10, U8>>();
  check::<Decimal<U10, U28>>();

  // The longest types: `(1 + 10^-307)^(10^-308)` and `(1 - 10^-307)^(10^-308)`.
  type Longest = Decimal<U1, U307, u1024>;
  let (next, previous) = neighbours_of_one::<Longest>();
  let exponent: Decimal<U0, U308, u1024> = "1e-308".parse().unwrap();
  for (base, above) in [(next, true), (previous, false)] {
    let x: Longest = base.parse().unwrap();
    for mode in ALL_MODES {
      assert_eq!(
        x.try_powd(&exponent, mode).unwrap().to_string(),
        expected::<Longest>(above, mode),
        "{base}^1e-308 {mode}"
      );
    }
  }
}

/// The cosine of an angle within a few units of `pi` or `2 * pi` is never `-1` or `1` itself.
#[test]
fn cosines_near_minus_one_and_one() {
  #[inline(never)]
  fn check<D: DecimalMaths>() {
    let previous = neighbours_of_one::<D>().1;
    for rounding in [RoundingMode::Down, RoundingMode::Up] {
      let pi = D::checked_pi(rounding).unwrap();
      let tau = D::checked_tau(rounding).unwrap();
      for mode in ALL_MODES {
        let minus_one = match mode {
          RoundingMode::Down | RoundingMode::Ceiling | RoundingMode::Up05 => format!("-{previous}"),
          _ => "-1".to_string(),
        };
        let one = match mode {
          RoundingMode::Down | RoundingMode::Floor | RoundingMode::Up05 => previous.clone(),
          _ => "1".to_string(),
        };
        for (x, expected) in [(&pi, &minus_one), (&tau, &one)] {
          assert_eq!(
            &x.try_cos(mode).unwrap().to_string(),
            expected,
            "cos({x}) {mode}"
          );
          let (_, cos) = x.try_sin_cos(mode).unwrap();
          assert_eq!(&cos.to_string(), expected, "sin_cos({x}) {mode}");
        }
      }
    }
  }

  check::<Decimal<U1, U1>>();
  check::<Decimal<U1, U8>>();
  check::<Decimal<U1, U67>>();
  check::<Decimal<U1, U68>>();
  check::<Decimal<U1, U71>>();
  check::<Decimal<U1, U77>>();
  check::<Decimal<U1, U100>>();
  check::<Decimal<U1, U306>>();
}

/// Results just below one in a type without integral digits: one is out of range, and every result
/// that rounds below it fits.
#[test]
fn pure_fractions_just_below_one() {
  type Pure = Decimal<U0, U307>;
  let nines = "9".repeat(306);
  let largest: Pure = format!("0.{nines}9").parse().unwrap();

  // Less than half a unit below one.
  let exponent: Decimal<U0, U308, u1024> = "1e-308".parse().unwrap();
  let half: Pure = "0.5".parse().unwrap();
  let tiny: Pure = "1e-200".parse().unwrap();
  for mode in ALL_MODES {
    let expected = match mode {
      RoundingMode::Down | RoundingMode::Floor | RoundingMode::Up05 => Ok(largest),
      _ => Err(MathsError::Overflow),
    };
    assert_eq!(largest.try_powf(1e-110, mode), expected, "{mode}");
    assert_eq!(half.try_powf(5e-324, mode), expected, "{mode}");
    assert_eq!(largest.try_powd(&exponent, mode), expected, "{mode}");
    assert_eq!(tiny.try_cos(mode), expected, "{mode}");
  }

  // `(1 - e)^1.5 = 1 - 1.5 e + 0.375 e^2 + ...`, just above a tie of the two largest values.
  let second: Pure = format!("0.{nines}8").parse().unwrap();
  let three_halves: Decimal<U1, U1> = "1.5".parse().unwrap();
  for mode in ALL_MODES {
    let expected = match mode {
      RoundingMode::Down | RoundingMode::Floor | RoundingMode::Up05 => Ok(second),
      _ => Ok(largest),
    };
    assert_eq!(largest.try_powf(1.5, mode), expected, "{mode}");
    assert_eq!(largest.try_powd(&three_halves, mode), expected, "{mode}");
  }
}

/// The precision of a power follows its exponent where that has more digits than the base, also
/// from a base of the small capacity to an exponent of the large one, and the longest types take
/// every step up to the highest precision.
#[test]
fn powers_of_the_longest_operands() {
  type Longest = Decimal<U1, U307, u1024>;

  // `2^(1/3) = 1.2599...`, from the 18 digits of the base and the 308 of the exponent.
  let base: Decimal<U16, U2> = "2".parse().unwrap();
  let third: Decimal<U0, U308, u1024> = format!("0.{}", "3".repeat(308)).parse().unwrap();
  for mode in ALL_MODES {
    let expected = match mode {
      RoundingMode::Down | RoundingMode::Floor => "1.25",
      _ => "1.26",
    };
    assert_eq!(
      base.try_powd(&third, mode).unwrap().to_string(),
      expected,
      "{mode}"
    );
  }

  // `(1 - e)^(2 + e) = 1 - 2 e + 1.5 e^3 + ...`, just above two units below one.
  let nines = "9".repeat(306);
  let base: Longest = format!("0.{nines}9").parse().unwrap();
  let exponent: Longest = format!("2.{}1", "0".repeat(306)).parse().unwrap();
  let expected: Longest = format!("0.{nines}8").parse().unwrap();
  for mode in ALL_MODES {
    let expected = match mode {
      RoundingMode::Up | RoundingMode::Ceiling => base,
      _ => expected,
    };
    assert_eq!(base.try_powd(&exponent, mode).unwrap(), expected, "{mode}");
  }
}

/// `0^0` is one, and one overflows a type without integral digits.
#[test]
fn zeroth_powers() {
  type Whole = Decimal<U2, U2>;
  type Pure = Decimal<U0, U2>;
  for mode in ALL_MODES {
    assert_eq!(Whole::ZERO.try_powi(0, mode), Ok(Whole::ONE));
    assert_eq!(Whole::ZERO.try_powu(0, mode), Ok(Whole::ONE));
    assert_eq!(Whole::ZERO.try_powd(&Pure::ZERO, mode), Ok(Whole::ONE));
    assert_eq!(Whole::ZERO.try_powf(-0.0, mode), Ok(Whole::ONE));
    for x in [Pure::ZERO, "0.5".parse().unwrap()] {
      assert_eq!(x.try_powi(0, mode), Err(MathsError::Overflow));
      assert_eq!(x.try_powu(0, mode), Err(MathsError::Overflow));
      assert_eq!(x.try_powd(&Whole::ZERO, mode), Err(MathsError::Overflow));
      assert_eq!(x.try_powf(0.0, mode), Err(MathsError::Overflow));
    }
  }
}

/// One of the `is_*` predicates of an error enum.
type Predicate<T> = fn(&T) -> bool;

#[test]
fn each_maths_error_answers_its_own_predicate_alone() {
  let cases: [(MathsError, Predicate<MathsError>); 3] = [
    (MathsError::Domain, MathsError::is_domain),
    (MathsError::Overflow, MathsError::is_overflow),
    (
      MathsError::NonFiniteExponent,
      MathsError::is_non_finite_exponent,
    ),
  ];
  for (i, (value, _)) in cases.iter().enumerate() {
    for (j, (_, predicate)) in cases.iter().enumerate() {
      assert_eq!(predicate(value), i == j, "{value:?}, predicate {j}");
    }
  }
}
