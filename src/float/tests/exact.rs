//! Exact big-integer oracle for binary floating-point rounding and encoding, independent of the
//! crate's float kernels.

use core::cmp::Ordering;

use num_bigint::{BigInt, Sign};

use super::{
  BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F80, F128, Kind, Model, formats,
  order::model_quiet,
};
use crate::{FromFloatError, RoundingMode};

/// An exact dyadic rational `(-1)^negative * significand * 2^exponent` with `significand >= 0`.
#[derive(Clone, Debug)]
pub(super) struct Exact {
  pub(super) negative: bool,
  pub(super) significand: BigInt,
  pub(super) exponent: i32,
}

/// The result of rounding a nonzero [`Exact`] value into a target format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rounding {
  pub(super) bits: u128,
  pub(super) overflow: bool,
  pub(super) inexact: bool,
}

/// The result of converting any bit pattern of a source format into a target format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Conversion {
  pub(super) round_bits: u128,
  pub(super) saturating_bits: u128,
  pub(super) checked_bits: Option<u128>,
  pub(super) exact_bits: Result<u128, FromFloatError>,
}

/// Rounds `value / divisor` to an integer in base 2 with `mode`, for `divisor > 0`.
///
/// Uses `crate::bigint::round` for seven modes and base-2 round-to-odd for [`RoundingMode::Up05`].
pub(super) fn round_binary(value: &BigInt, divisor: &BigInt, mode: RoundingMode) -> BigInt {
  match mode {
    RoundingMode::Up05 => {
      let quotient = value / divisor;
      let remainder = value % divisor;
      if remainder.sign() == Sign::NoSign {
        return quotient;
      }
      if (&quotient % 2u8).sign() == Sign::NoSign {
        if value.sign() == Sign::Minus {
          quotient - 1u8
        } else {
          quotient + 1u8
        }
      } else {
        quotient
      }
    }
    _ => crate::bigint::round(value, divisor, mode),
  }
}

/// Encodes `(-1)^negative * significand * 2^exponent` into its canonical bit pattern in `model`.
///
/// Panics if `model` cannot represent the value exactly.
pub(super) fn encode(model: Model, negative: bool, significand: &BigInt, exponent: i32) -> u128 {
  assert!(significand.sign() != Sign::Minus);
  let sign_bit = if negative {
    1u128 << (model.bits() - 1)
  } else {
    0
  };
  if significand.sign() == Sign::NoSign {
    return sign_bit;
  }
  let len = significand.bits() as i32;
  let e = exponent + len - 1;
  let p = model.precision() as i32;
  let mag = if e < model.emin() {
    let shift = exponent - model.quantum();
    let field = if shift >= 0 {
      significand << (shift as usize)
    } else {
      let s = (-shift) as usize;
      assert_eq!(
        significand & ((BigInt::from(1u8) << s) - 1u8),
        BigInt::ZERO,
        "subnormal encode lost bits"
      );
      significand >> s
    };
    let raw = u128::try_from(&field).expect("subnormal field fits u128");
    assert!(raw < (1u128 << (p - 1)), "subnormal overflow: {raw:#x}");
    raw
  } else {
    assert!(e <= model.emax(), "exponent {e} > emax {}", model.emax());
    let target_exp = e - (p - 1);
    let shift = exponent - target_exp;
    let aligned = if shift >= 0 {
      significand << (shift as usize)
    } else {
      let s = (-shift) as usize;
      assert_eq!(
        significand & ((BigInt::from(1u8) << s) - 1u8),
        BigInt::ZERO,
        "normal encode lost bits"
      );
      significand >> s
    };
    let full = u128::try_from(&aligned).expect("normal significand fits u128");
    assert!(
      full >= (1u128 << (p - 1)) && full < (1u128 << p),
      "aligned significand out of range: {full:#x}"
    );
    let biased = (e + model.bias()) as u128;
    let stored = match model.kind {
      Kind::X87 => full,
      Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => full & ((1u128 << model.sig_bits) - 1),
    };
    (biased << model.sig_bits) | stored
  };
  assert!(mag <= model.max_bits(), "encoded magnitude {mag:#x} > max");
  sign_bit | mag
}

/// Returns `value` raised in magnitude by `2^(exponent - 20)`, modeling a set sticky bit.
pub(super) fn above(value: Exact) -> Exact {
  Exact {
    negative: value.negative,
    significand: (value.significand << 20usize) + 1u8,
    exponent: value.exponent - 20,
  }
}

/// The overflow result of `model` for a value of sign `negative` in `mode`.
pub(super) fn overflow_bits(model: Model, negative: bool, mode: RoundingMode) -> u128 {
  let away = match mode {
    RoundingMode::HalfEven | RoundingMode::HalfUp | RoundingMode::HalfDown | RoundingMode::Up => {
      true
    }
    RoundingMode::Ceiling => !negative,
    RoundingMode::Floor => negative,
    RoundingMode::Down | RoundingMode::Up05 => false,
  };
  let mag = if away {
    match model.kind {
      Kind::Ieee | Kind::X87 => model.infinity_bits().unwrap(),
      Kind::NanOnly => model.nan_bits().unwrap(),
      Kind::FiniteOnly => model.max_bits(),
    }
  } else {
    model.max_bits()
  };
  let sign_bit = if negative {
    1u128 << (model.bits() - 1)
  } else {
    0
  };
  sign_bit | mag
}

/// Whether an inexact value rounds one step away from zero in `mode`, given its sign, its
/// comparison against the midpoint between the two candidates (`half`), and whether the candidate
/// toward zero is odd.
pub(super) fn steps_away(mode: RoundingMode, negative: bool, half: Ordering, odd: bool) -> bool {
  match mode {
    RoundingMode::Up => true,
    RoundingMode::Down => false,
    RoundingMode::Ceiling => !negative,
    RoundingMode::Floor => negative,
    RoundingMode::HalfUp => !matches!(half, Ordering::Less),
    RoundingMode::HalfDown => matches!(half, Ordering::Greater),
    RoundingMode::HalfEven => {
      matches!(half, Ordering::Greater) || (matches!(half, Ordering::Equal) && odd)
    }
    RoundingMode::Up05 => !odd,
  }
}

/// Rounds a nonzero [`Exact`] value once into `model` with `mode`.
pub(super) fn round(model: Model, value: &Exact, mode: RoundingMode) -> Rounding {
  assert!(value.significand.sign() == Sign::Plus);
  let len = value.significand.bits() as i32;
  let top = value.exponent + len - 1;
  let p = model.precision() as i32;
  let step = top.max(model.emin()) - (p - 1);

  let (k, inexact) = if value.exponent >= step {
    (
      &value.significand << ((value.exponent - step) as usize),
      false,
    )
  } else {
    let shift = (step - value.exponent) as usize;
    if shift > len as usize {
      // Strictly in `(0, 1/2)` of one step: candidate toward zero is 0 (even).
      let away = steps_away(mode, value.negative, Ordering::Less, false);
      (BigInt::from(u8::from(away)), true)
    } else {
      let q = &value.significand >> shift;
      let rem = &value.significand - (&q << shift);
      if rem.sign() == Sign::NoSign {
        (q, false)
      } else {
        let half_step = BigInt::from(1u8) << (shift - 1);
        let half = rem.cmp(&half_step);
        let odd = (&q % 2u8).sign() != Sign::NoSign;
        let away = steps_away(mode, value.negative, half, odd);
        let k = if away { q + 1u8 } else { q };
        (k, true)
      }
    }
  };

  let exceeds_max = if k.sign() == Sign::NoSign {
    false
  } else {
    let k_top = step + k.bits() as i32 - 1;
    let max_top = model.emax();
    if k_top > max_top {
      true
    } else if k_top < max_top {
      false
    } else {
      let (max_sig, max_exp) = model.finite(model.max_bits());
      let max_sig_big = BigInt::from(max_sig);
      if step >= max_exp {
        (&k << ((step - max_exp) as usize)) > max_sig_big
      } else {
        k > (&max_sig_big << ((max_exp - step) as usize))
      }
    }
  };

  if exceeds_max {
    return Rounding {
      bits: overflow_bits(model, value.negative, mode),
      overflow: true,
      inexact: true,
    };
  }

  Rounding {
    bits: encode(model, value.negative, &k, step),
    overflow: false,
    inexact,
  }
}

/// Converts an [`Exact`] number (zero or nonzero) into `dst` across all four conversion forms.
pub(super) fn convert_number(dst: Model, value: &Exact, mode: RoundingMode) -> Conversion {
  let dst_sign = if value.negative {
    1u128 << (dst.bits() - 1)
  } else {
    0
  };
  if value.significand.sign() == Sign::NoSign {
    return Conversion {
      round_bits: dst_sign,
      saturating_bits: dst_sign,
      checked_bits: Some(dst_sign),
      exact_bits: Ok(dst_sign),
    };
  }
  let r = round(dst, value, mode);
  let up = round(dst, value, RoundingMode::Up);
  let exact_bits = if up.overflow {
    Err(if value.negative {
      FromFloatError::NegOverflow
    } else {
      FromFloatError::PosOverflow
    })
  } else if up.inexact {
    Err(FromFloatError::Inexact)
  } else {
    Ok(up.bits)
  };
  Conversion {
    round_bits: r.bits,
    saturating_bits: if r.overflow {
      dst_sign | dst.max_bits()
    } else {
      r.bits
    },
    checked_bits: if r.overflow { None } else { Some(r.bits) },
    exact_bits,
  }
}

/// Converts any bit pattern of `src` into `dst` across all conversion forms using `exact::round`.
pub(super) fn convert_pattern(
  src: Model,
  dst: Model,
  bits: u128,
  mode: RoundingMode,
) -> Conversion {
  let (class, neg) = src.decode(bits);
  let dst_sign = if neg { 1u128 << (dst.bits() - 1) } else { 0 };
  match class {
    Class::Zero => Conversion {
      round_bits: dst_sign,
      saturating_bits: dst_sign,
      checked_bits: Some(dst_sign),
      exact_bits: Ok(dst_sign),
    },
    Class::Infinity => match dst.kind {
      Kind::Ieee | Kind::X87 => {
        let inf = dst_sign | dst.infinity_bits().unwrap();
        Conversion {
          round_bits: inf,
          saturating_bits: dst_sign | dst.max_bits(),
          checked_bits: Some(inf),
          exact_bits: Ok(inf),
        }
      }
      Kind::NanOnly => Conversion {
        round_bits: dst_sign | dst.nan_bits().unwrap(),
        saturating_bits: dst_sign | dst.max_bits(),
        checked_bits: None,
        exact_bits: Err(FromFloatError::Infinite),
      },
      Kind::FiniteOnly => Conversion {
        round_bits: dst_sign | dst.max_bits(),
        saturating_bits: dst_sign | dst.max_bits(),
        checked_bits: None,
        exact_bits: Err(FromFloatError::Infinite),
      },
    },
    Class::Unsupported => match dst.kind {
      Kind::Ieee | Kind::X87 | Kind::NanOnly => {
        let nan = dst.nan_bits().unwrap();
        Conversion {
          round_bits: nan,
          saturating_bits: nan,
          checked_bits: Some(nan),
          exact_bits: Ok(nan),
        }
      }
      Kind::FiniteOnly => Conversion {
        round_bits: 0,
        saturating_bits: 0,
        checked_bits: None,
        exact_bits: Err(FromFloatError::Nan),
      },
    },
    Class::QuietNan | Class::SignalingNan => {
      let top_payload = match src.kind {
        Kind::Ieee => {
          let q = src.sig_bits - 1;
          (bits & ((1u128 << q) - 1)) << (128 - q)
        }
        Kind::X87 => {
          let q = src.sig_bits - 2;
          (bits & ((1u128 << q) - 1)) << (128 - q)
        }
        Kind::NanOnly | Kind::FiniteOnly => 0,
      };
      match dst.kind {
        Kind::Ieee => {
          let q = dst.sig_bits - 1;
          let nan = dst_sign | dst.nan_bits().unwrap() | (top_payload >> (128 - q));
          Conversion {
            round_bits: nan,
            saturating_bits: nan,
            checked_bits: Some(nan),
            exact_bits: Ok(nan),
          }
        }
        Kind::X87 => {
          let q = dst.sig_bits - 2;
          let nan = dst_sign | dst.nan_bits().unwrap() | (top_payload >> (128 - q));
          Conversion {
            round_bits: nan,
            saturating_bits: nan,
            checked_bits: Some(nan),
            exact_bits: Ok(nan),
          }
        }
        Kind::NanOnly => {
          let nan = dst_sign | dst.nan_bits().unwrap();
          Conversion {
            round_bits: nan,
            saturating_bits: nan,
            checked_bits: Some(nan),
            exact_bits: Ok(nan),
          }
        }
        Kind::FiniteOnly => Conversion {
          round_bits: 0,
          saturating_bits: 0,
          checked_bits: None,
          exact_bits: Err(FromFloatError::Nan),
        },
      }
    }
    Class::Subnormal | Class::Normal | Class::PseudoDenormal => {
      let (sig, exp) = src.finite(bits);
      let exact = Exact {
        negative: neg,
        significand: BigInt::from(sig),
        exponent: exp,
      };
      convert_number(dst, &exact, mode)
    }
  }
}

/// The NaN result of a binary operation on `a` and `b`, if either operand is unsupported or NaN.
fn model_propagate(model: Model, a: u128, b: u128) -> Option<u128> {
  let (ca, _) = model.decode(a);
  let (cb, _) = model.decode(b);
  if ca.is_unsupported() || cb.is_unsupported() {
    Some(model.nan_bits().expect("format has NaN"))
  } else if matches!(ca, Class::QuietNan | Class::SignalingNan) {
    Some(model_quiet(model, a))
  } else if matches!(cb, Class::QuietNan | Class::SignalingNan) {
    Some(model_quiet(model, b))
  } else {
    None
  }
}

/// `(a + b) * 2^scale`, or `(a - b) * 2^scale` if `subtract`, from exact integers.
pub(super) fn sum(
  model: Model,
  a: u128,
  b: u128,
  subtract: bool,
  scale: i32,
  mode: RoundingMode,
) -> u128 {
  if let Some(nan) = model_propagate(model, a, b) {
    return nan;
  }
  let sign_bit = 1u128 << (model.bits() - 1);
  let b = if subtract { b ^ sign_bit } else { b };
  let (ca, a_neg) = model.decode(a);
  let (cb, b_neg) = model.decode(b);
  if matches!(ca, Class::Infinity) {
    return if matches!(cb, Class::Infinity) && a_neg != b_neg {
      model.nan_bits().expect("format has NaN")
    } else {
      a
    };
  }
  if matches!(cb, Class::Infinity) {
    return b;
  }
  let (sa, ea) = model.finite(a);
  let (sb, eb) = model.finite(b);
  let (total, common) = if sa == 0 && sb == 0 {
    (BigInt::ZERO, 0)
  } else if sa == 0 {
    let mut vb = BigInt::from(sb);
    if b_neg {
      vb = -vb;
    }
    (vb, eb)
  } else if sb == 0 {
    let mut va = BigInt::from(sa);
    if a_neg {
      va = -va;
    }
    (va, ea)
  } else {
    let common = ea.min(eb);
    let mut va = BigInt::from(sa) << ((ea - common) as usize);
    if a_neg {
      va = -va;
    }
    let mut vb = BigInt::from(sb) << ((eb - common) as usize);
    if b_neg {
      vb = -vb;
    }
    (va + vb, common)
  };
  if total.sign() == Sign::NoSign {
    let neg = if a_neg == b_neg {
      a_neg
    } else {
      matches!(mode, RoundingMode::Floor)
    };
    return if neg { sign_bit } else { 0 };
  }
  let exact = Exact {
    negative: total.sign() == Sign::Minus,
    significand: BigInt::from(total.magnitude().clone()),
    exponent: common + scale,
  };
  round(model, &exact, mode).bits
}

/// `a * b`, from exact integers.
pub(super) fn product(model: Model, a: u128, b: u128, mode: RoundingMode) -> u128 {
  if let Some(nan) = model_propagate(model, a, b) {
    return nan;
  }
  let sign_bit = 1u128 << (model.bits() - 1);
  let (ca, a_neg) = model.decode(a);
  let (cb, b_neg) = model.decode(b);
  let neg = a_neg != b_neg;
  let sign = if neg { sign_bit } else { 0 };
  if matches!(ca, Class::Infinity) || matches!(cb, Class::Infinity) {
    return if ca.is_zero() || cb.is_zero() {
      model.nan_bits().expect("format has NaN")
    } else {
      sign | model.infinity_bits().expect("format has infinity")
    };
  }
  if ca.is_zero() || cb.is_zero() {
    return sign;
  }
  let (sa, ea) = model.finite(a);
  let (sb, eb) = model.finite(b);
  let exact = Exact {
    negative: neg,
    significand: BigInt::from(sa) * BigInt::from(sb),
    exponent: ea + eb,
  };
  round(model, &exact, mode).bits
}

/// Rounds the positive magnitude between `k * 2^step` and `(k + 1) * 2^step`, `step` being the
/// step of the format there. `half` is its order against the middle of the two, or `None` if it is
/// `k * 2^step`.
pub(super) fn settle(
  model: Model,
  negative: bool,
  k: BigInt,
  step: i32,
  half: Option<Ordering>,
  mode: RoundingMode,
) -> Rounding {
  assert!(k.sign() != Sign::Minus);
  let (k, inexact) = match half {
    None => (k, false),
    Some(ord) => {
      let odd = (&k % 2u8).sign() != Sign::NoSign;
      let away = steps_away(mode, negative, ord, odd);
      (if away { k + 1u8 } else { k }, true)
    }
  };

  let exceeds_max = if k.sign() == Sign::NoSign {
    false
  } else {
    let k_top = step + k.bits() as i32 - 1;
    let max_top = model.emax();
    if k_top > max_top {
      true
    } else if k_top < max_top {
      false
    } else {
      let (max_sig, max_exp) = model.finite(model.max_bits());
      let max_sig_big = BigInt::from(max_sig);
      if step >= max_exp {
        (&k << ((step - max_exp) as usize)) > max_sig_big
      } else {
        k > (&max_sig_big << ((max_exp - step) as usize))
      }
    }
  };

  if exceeds_max {
    return Rounding {
      bits: overflow_bits(model, negative, mode),
      overflow: true,
      inexact: true,
    };
  }

  Rounding {
    bits: encode(model, negative, &k, step),
    overflow: false,
    inexact,
  }
}

/// `a / b`, by products of integers.
pub(super) fn quotient(model: Model, a: u128, b: u128, mode: RoundingMode) -> u128 {
  if let Some(nan) = model_propagate(model, a, b) {
    return nan;
  }
  let sign_bit = 1u128 << (model.bits() - 1);
  let (ca, a_neg) = model.decode(a);
  let (cb, b_neg) = model.decode(b);
  let neg = a_neg != b_neg;
  let sign = if neg { sign_bit } else { 0 };
  if matches!(ca, Class::Infinity) || cb.is_zero() {
    let invalid = if matches!(ca, Class::Infinity) {
      matches!(cb, Class::Infinity)
    } else {
      ca.is_zero()
    };
    return if invalid {
      model.nan_bits().expect("format has NaN")
    } else {
      overflow_bits(model, neg, RoundingMode::Up)
    };
  }
  if ca.is_zero() || matches!(cb, Class::Infinity) {
    return sign;
  }
  let (x, e) = model.finite(a);
  let (y, f) = model.finite(b);
  let lx = (u128::BITS - x.leading_zeros()) as i32;
  let ly = (u128::BITS - y.leading_zeros()) as i32;
  let below = if lx <= ly {
    (x << (ly - lx) as u32) < y
  } else {
    x < (y << (lx - ly) as u32)
  };
  let top = e - f + lx - ly - i32::from(below);
  let p = model.precision() as i32;
  let step = top.max(model.emin()) - (p - 1);
  let shift = e - f - step;
  let (n, d) = if shift >= 0 {
    (BigInt::from(x) << (shift as usize), BigInt::from(y))
  } else {
    (BigInt::from(x), BigInt::from(y) << ((-shift) as usize))
  };
  let k = &n / &d;
  let prod = &k * &d;
  assert!(prod <= n && n < &prod + &d);
  let half = if prod == n {
    None
  } else {
    Some((&n << 1usize).cmp(&(((&k << 1usize) + 1u8) * &d)))
  };
  settle(model, neg, k, step, half, mode).bits
}

/// The square root of `a`, by squares of integers.
pub(super) fn root(model: Model, a: u128, mode: RoundingMode) -> u128 {
  let (ca, neg) = model.decode(a);
  if ca.is_unsupported() {
    return model.nan_bits().expect("format has NaN");
  }
  if matches!(ca, Class::QuietNan | Class::SignalingNan) {
    return model_quiet(model, a);
  }
  if ca.is_zero() {
    return a;
  }
  if neg {
    return model.nan_bits().expect("format has NaN");
  }
  if matches!(ca, Class::Infinity) {
    return a;
  }
  let (x, e) = model.finite(a);
  let lx = (u128::BITS - x.leading_zeros()) as i32;
  let top = (e + lx - 1).div_euclid(2);
  let p = model.precision() as i32;
  let step = top.max(model.emin()) - (p - 1);
  let shift = e - 2 * step;
  let (k, half) = if shift >= 0 {
    let n = BigInt::from(x) << (shift as usize);
    let k = n.sqrt();
    let k2 = &k * &k;
    let kp1 = &k + 1u8;
    assert!(k2 <= n && n < &kp1 * &kp1);
    let half = if k2 == n {
      None
    } else {
      let two_k1 = (&k << 1usize) + 1u8;
      Some((&n << 2usize).cmp(&(&two_k1 * &two_k1)))
    };
    (k, half)
  } else {
    let s = (-shift) as usize;
    let x_big = BigInt::from(x);
    let k = (&x_big >> s).sqrt();
    let k2 = (&k * &k) << s;
    let kp1 = &k + 1u8;
    assert!(k2 <= x_big && x_big < ((&kp1 * &kp1) << s));
    let half = if k2 == x_big {
      None
    } else {
      let two_k1 = (&k << 1usize) + 1u8;
      Some((&x_big << 2usize).cmp(&((&two_k1 * &two_k1) << s)))
    };
    (k, half)
  };
  settle(model, false, k, step, half, mode).bits
}

/// `rem` and `remainder`, by the division of integers.
pub(super) fn residue(model: Model, a: u128, b: u128, nearest: bool) -> u128 {
  if let Some(nan) = model_propagate(model, a, b) {
    return nan;
  }
  let (ca, a_neg) = model.decode(a);
  let (cb, _) = model.decode(b);
  if matches!(ca, Class::Infinity) || cb.is_zero() {
    return model.nan_bits().expect("format has NaN");
  }
  let sign_bit = 1u128 << (model.bits() - 1);
  if matches!(cb, Class::Infinity) {
    if ca.is_zero() {
      return a;
    }
    let (x, e) = model.finite(a);
    return encode(model, a_neg, &BigInt::from(x), e);
  }
  if ca.is_zero() {
    return a;
  }
  let (x, e) = model.finite(a);
  let (y, f) = model.finite(b);
  let common = e.min(f);
  let big_x = BigInt::from(x) << ((e - common) as usize);
  let big_y = BigInt::from(y) << ((f - common) as usize);
  let n = &big_x / &big_y;
  let r = &big_x - &n * &big_y;
  assert!(r.sign() != Sign::Minus && r < big_y);
  let (neg, mag) = if nearest {
    let twice = &r << 1usize;
    let odd = (&n % 2u8).sign() != Sign::NoSign;
    if twice > big_y || (twice == big_y && odd) {
      (!a_neg, &big_y - &r)
    } else {
      (a_neg, r)
    }
  } else {
    (a_neg, r)
  };
  if mag.sign() == Sign::NoSign {
    return if a_neg { sign_bit } else { 0 };
  }
  encode(model, neg, &mag, common)
}

/// `div_euclid` and `rem_euclid`.
pub(super) fn euclid(model: Model, a: u128, b: u128) -> (u128, u128) {
  if let Some(nan) = model_propagate(model, a, b) {
    return (nan, nan);
  }
  let (ca, a_neg) = model.decode(a);
  let (cb, b_neg) = model.decode(b);
  let sign_bit = 1u128 << (model.bits() - 1);
  let q_neg = a_neg != b_neg;
  let q_sign = if q_neg { sign_bit } else { 0 };
  if matches!(ca, Class::Infinity) || cb.is_zero() {
    return (
      quotient(model, a, b, RoundingMode::HalfEven),
      model.nan_bits().expect("format has NaN"),
    );
  }
  if ca.is_zero() {
    return (q_sign, a);
  }
  if matches!(cb, Class::Infinity) {
    let div_bits = if a_neg {
      q_sign | encode(model, false, &BigInt::from(1u8), 0)
    } else {
      q_sign
    };
    let rem_bits = if a_neg {
      model.infinity_bits().expect("format has infinity")
    } else {
      let (x, e) = model.finite(a);
      encode(model, false, &BigInt::from(x), e)
    };
    return (div_bits, rem_bits);
  }
  let (x, e) = model.finite(a);
  let (y, f) = model.finite(b);
  let common = e.min(f);
  let big_x = BigInt::from(x) << ((e - common) as usize);
  let big_y = BigInt::from(y) << ((f - common) as usize);
  let q_trunc = &big_x / &big_y;
  let rem_trunc = &big_x - &q_trunc * &big_y;
  assert!(rem_trunc.sign() != Sign::Minus && rem_trunc < big_y);
  let (n_mag, r_mag) = if a_neg && rem_trunc.sign() != Sign::NoSign {
    (q_trunc + 1u8, &big_y - &rem_trunc)
  } else {
    (q_trunc, rem_trunc)
  };
  let div_bits = if n_mag.sign() == Sign::NoSign {
    q_sign
  } else {
    round(
      model,
      &Exact {
        negative: q_neg,
        significand: n_mag,
        exponent: 0,
      },
      RoundingMode::HalfEven,
    )
    .bits
  };
  let rem_bits = if r_mag.sign() == Sign::NoSign {
    if a_neg { sign_bit } else { 0 }
  } else {
    round(
      model,
      &Exact {
        negative: false,
        significand: r_mag,
        exponent: common,
      },
      RoundingMode::HalfEven,
    )
    .bits
  };
  (div_bits, rem_bits)
}

/// `a * 2^n`.
pub(super) fn scaled(model: Model, a: u128, n: i32, mode: RoundingMode) -> u128 {
  let (ca, neg) = model.decode(a);
  if ca.is_unsupported() {
    return model.nan_bits().expect("format has NaN");
  }
  if matches!(ca, Class::QuietNan | Class::SignalingNan) {
    return model_quiet(model, a);
  }
  if ca.is_zero() || matches!(ca, Class::Infinity) {
    return a;
  }
  let (x, e) = model.finite(a);
  let n = n.clamp(-70_000, 70_000);
  round(
    model,
    &Exact {
      negative: neg,
      significand: BigInt::from(x),
      exponent: e + n,
    },
    mode,
  )
  .bits
}

/// The exponent of the leading bit of `a`, or `None` for zero, infinity and NaN.
pub(super) fn ilogb(model: Model, a: u128) -> Option<i32> {
  let (ca, _) = model.decode(a);
  if !matches!(ca, Class::Subnormal | Class::Normal | Class::PseudoDenormal) {
    return None;
  }
  let (sig, exp) = model.finite(a);
  Some(exp + (u128::BITS - 1 - sig.leading_zeros()) as i32)
}

/// `(m, e)` with `a = m * 2^e` and `0.5 <= |m| < 1`, or `(scalbn(a, 0), 0)` for zero, infinity
/// and NaN.
pub(super) fn frexp(model: Model, a: u128) -> (u128, i32) {
  match ilogb(model, a) {
    Some(e) => {
      let exp = e + 1;
      (scaled(model, a, -exp, RoundingMode::HalfEven), exp)
    }
    None => (scaled(model, a, 0, RoundingMode::HalfEven), 0),
  }
}

#[test]
fn model_special_patterns_match_formats() {
  let cases = [
    (F16, &formats::F16_VALUES),
    (BF16, &formats::BF16_VALUES),
    (F128, &formats::F128_VALUES),
    (F80, &formats::F80_VALUES),
    (F8E4M3, &formats::F8E4M3_VALUES),
    (F8E5M2, &formats::F8E5M2_VALUES),
    (F6E2M3, &formats::F6E2M3_VALUES),
    (F6E3M2, &formats::F6E3M2_VALUES),
    (F4E2M1, &formats::F4E2M1_VALUES),
  ];
  for (model, values) in cases {
    assert_eq!(model.max_bits(), values.max, "{model:?} max");
    assert_eq!(model.infinity_bits(), values.infinity, "{model:?} inf");
    assert_eq!(model.nan_bits(), values.nan, "{model:?} nan");
  }
}
