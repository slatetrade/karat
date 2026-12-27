//! Exact big-integer oracle for binary floating-point rounding and encoding, independent of the
//! crate's float kernels.

use core::cmp::Ordering;

use num_bigint::{BigInt, Sign};
use std::{format, string::String, vec::Vec};

use super::{
  BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F80, F128, Kind, Model, formats,
  order::model_quiet,
};
use crate::{FromFloatError, RoundingMode, bigint::floats::Words};

/// An exact dyadic rational `(-1)^negative * significand * 2^exponent` with `significand >= 0`.
#[derive(Clone, Debug)]
pub(crate) struct Exact {
  pub(crate) negative: bool,
  pub(crate) significand: BigInt,
  pub(crate) exponent: i32,
}

/// The result of rounding a nonzero [`Exact`] value into a target format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rounding {
  pub(crate) bits: u128,
  pub(crate) overflow: bool,
  pub(crate) inexact: bool,
  pub(crate) underflow: bool,
}

/// A result and what it raises, in the letters `I`, `Z`, `O`, `U` and `X`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Judged {
  pub(super) bits: u128,
  pub(super) raised: Vec<char>,
}

fn judged(bits: u128, letters: &str) -> Judged {
  Judged {
    bits,
    raised: letters.chars().collect(),
  }
}

pub(super) fn from_rounding(r: Rounding) -> Judged {
  let mut raised = Vec::new();
  if r.overflow {
    raised.push('O');
  }
  if r.underflow {
    raised.push('U');
  }
  if r.inexact {
    raised.push('X');
  }
  Judged {
    bits: r.bits,
    raised,
  }
}

/// The result of converting any bit pattern of a source format into a target format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Conversion {
  pub(crate) round_bits: u128,
  pub(crate) saturating_bits: u128,
  pub(crate) checked_bits: Option<u128>,
  pub(crate) exact_bits: Result<u128, FromFloatError>,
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
pub(crate) fn round(model: Model, value: &Exact, mode: RoundingMode) -> Rounding {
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
      underflow: false,
    };
  }

  let underflow = if !inexact || top >= model.emin() {
    false
  } else {
    let unbounded_step = top - (p - 1);
    let k_unbounded = if value.exponent >= unbounded_step {
      &value.significand << ((value.exponent - unbounded_step) as usize)
    } else {
      let shift = (unbounded_step - value.exponent) as usize;
      let q = &value.significand >> shift;
      let rem = &value.significand - (&q << shift);
      if rem.sign() == Sign::NoSign {
        q
      } else {
        let half_step = BigInt::from(1u8) << (shift - 1);
        let half = rem.cmp(&half_step);
        let odd = (&q % 2u8).sign() != Sign::NoSign;
        let away = steps_away(mode, value.negative, half, odd);
        if away { q + 1u8 } else { q }
      }
    };
    unbounded_step + k_unbounded.bits() as i32 - 1 < model.emin()
  };

  Rounding {
    bits: encode(model, value.negative, &k, step),
    overflow: false,
    inexact,
    underflow,
  }
}

/// Parses a finite decimal text of digits, an optional point, and an optional exponent of at most
/// 6 digits into `(negative, digits, power)` such that the exact number is
/// `(-1)^negative * digits * 10^power`. Trailing decimal zeros are folded into `power`; zero
/// returns `(negative, BigInt::ZERO, 0)`.
pub(super) fn number(text: &str) -> (bool, BigInt, i64) {
  let (negative, rest) = if let Some(rest) = text.strip_prefix('-') {
    (true, rest)
  } else if let Some(rest) = text.strip_prefix('+') {
    (false, rest)
  } else {
    (false, text)
  };
  let (mantissa, exp) = match rest.split_once(['e', 'E']) {
    Some((m, e)) => (m, e.parse::<i64>().expect("valid exponent")),
    None => (rest, 0),
  };
  let (mut raw_digits, frac_len) = match mantissa.split_once('.') {
    Some((whole, frac)) => {
      let mut buf = Vec::with_capacity(whole.len() + frac.len());
      buf.extend_from_slice(whole.as_bytes());
      buf.extend_from_slice(frac.as_bytes());
      (buf, frac.len() as i64)
    }
    None => (mantissa.as_bytes().to_vec(), 0),
  };
  let first_nonzero = raw_digits.iter().position(|&b| b != b'0');
  let Some(start) = first_nonzero else {
    return (negative, BigInt::ZERO, 0);
  };
  let mut end = raw_digits.len();
  while end > start && raw_digits[end - 1] == b'0' {
    end -= 1;
  }
  let stripped_zeros = (raw_digits.len() - end) as i64;
  raw_digits.truncate(end);
  let digits = BigInt::parse_bytes(&raw_digits[start..], 10).expect("valid decimal digits");
  (negative, digits, exp - frac_len + stripped_zeros)
}

/// Places the positive decimal `digits * 10^power` among the representable grid points of `model`:
/// returns `(k, step, half)` such that the value lies in `[k * 2^step, (k + 1) * 2^step)`, where
/// `step` is the format's binade step at that magnitude and `half` compares the remainder against
/// half of `2^step` (`None` if the value is exactly `k * 2^step`).
pub(super) fn place(model: &Model, digits: &BigInt, power: i64) -> (BigInt, i32, Option<Ordering>) {
  assert!(digits.sign() == Sign::Plus);
  let (num, den) = if power >= 0 {
    (
      digits * BigInt::from(5u8).pow(power as u32),
      BigInt::from(1u8),
    )
  } else {
    (digits.clone(), BigInt::from(5u8).pow((-power) as u32))
  };
  // Exact `floor(log2(num / den))` from bit lengths and one shifted comparison.
  let diff = num.bits() as i64 - den.bits() as i64;
  let less = if diff >= 0 {
    num < (&den << (diff as usize))
  } else {
    (&num << ((-diff) as usize)) < den
  };
  let top = power + if less { diff - 1 } else { diff };
  let quantum = model.quantum();
  if top < i64::from(quantum) - 1 {
    return (BigInt::ZERO, quantum, Some(Ordering::Less));
  }
  if top > i64::from(model.emax()) + 2 {
    return (BigInt::from(1u8), model.emax() + 2, None);
  }
  let p = model.precision() as i32;
  let step = (top as i32).max(model.emin()) - (p - 1);
  let shift = power - i64::from(step);
  let (n_scaled, d_scaled) = if shift >= 0 {
    (num << (shift as usize), den)
  } else {
    (num, den << ((-shift) as usize))
  };
  let (k, rem) = num_integer::Integer::div_rem(&n_scaled, &d_scaled);
  let half = if rem.sign() == Sign::NoSign {
    None
  } else {
    Some((&rem << 1usize).cmp(&d_scaled))
  };
  (k, step, half)
}

/// Spells `(-1)^negative * digits * 10^power` in a random valid decimal form (with optional sign,
/// leading and trailing zeros, decimal point placement, and `e`/`E` exponent).
pub(super) fn spell(negative: bool, digits: &BigInt, power: i64, words: &mut Words) -> String {
  assert!(digits.sign() != Sign::Minus);
  let raw = digits.to_str_radix(10);
  let mut out = String::with_capacity(raw.len() + 32);
  if negative {
    out.push('-');
  } else if (words.next() & 1) != 0 {
    out.push('+');
  }
  let lead_zeros = (words.next() % 4) as usize;
  let trail_zeros = (words.next() % 4) as usize;
  let exp_char = if (words.next() & 1) != 0 { 'E' } else { 'e' };
  let plus_exp = (words.next() & 1) != 0;
  let positional_ok = power.abs() <= 60;
  let form = words.next() % if positional_ok { 3 } else { 2 };

  let append_exp = |out: &mut String, exp: i64| {
    out.push(exp_char);
    if exp >= 0 && plus_exp {
      out.push('+');
    }
    out.push_str(&format!("{exp}"));
  };

  match form {
    0 => {
      for _ in 0..lead_zeros {
        out.push('0');
      }
      out.push_str(&raw);
      if (words.next() & 1) != 0 {
        out.push('.');
        for _ in 0..trail_zeros {
          out.push('0');
        }
      }
      append_exp(&mut out, power);
    }
    1 => {
      let split = (words.next() as usize) % (raw.len() + 1);
      if split == 0 {
        for _ in 0..lead_zeros {
          out.push('0');
        }
        out.push('.');
        out.push_str(&raw);
      } else if split == raw.len() {
        for _ in 0..lead_zeros {
          out.push('0');
        }
        out.push_str(&raw);
        out.push('.');
      } else {
        for _ in 0..lead_zeros {
          out.push('0');
        }
        out.push_str(&raw[..split]);
        out.push('.');
        out.push_str(&raw[split..]);
      }
      for _ in 0..trail_zeros {
        out.push('0');
      }
      let exp = power + (raw.len() - split) as i64;
      if exp != 0 || (words.next() & 1) != 0 {
        append_exp(&mut out, exp);
      }
    }
    _ => {
      if power >= 0 {
        for _ in 0..lead_zeros {
          out.push('0');
        }
        out.push_str(&raw);
        for _ in 0..(power as usize) {
          out.push('0');
        }
        if (words.next() & 1) != 0 {
          out.push('.');
          for _ in 0..trail_zeros {
            out.push('0');
          }
        }
      } else {
        let frac = (-power) as usize;
        if frac < raw.len() {
          for _ in 0..lead_zeros {
            out.push('0');
          }
          let split = raw.len() - frac;
          out.push_str(&raw[..split]);
          out.push('.');
          out.push_str(&raw[split..]);
        } else {
          for _ in 0..lead_zeros {
            out.push('0');
          }
          out.push('.');
          for _ in 0..(frac - raw.len()) {
            out.push('0');
          }
          out.push_str(&raw);
        }
        for _ in 0..trail_zeros {
          out.push('0');
        }
      }
    }
  }
  out
}

/// Converts an [`Exact`] number (zero or nonzero) into `dst` across all four conversion forms.
pub(crate) fn convert_number(dst: Model, value: &Exact, mode: RoundingMode) -> Conversion {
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

/// Converts an [`Exact`] number (zero or nonzero) into `dst` with `mode`, returning bits and
/// raised exception letters.
pub(super) fn convert_exact_judged(dst: Model, value: &Exact, mode: RoundingMode) -> Judged {
  let dst_sign = if value.negative {
    1u128 << (dst.bits() - 1)
  } else {
    0
  };
  if value.significand.sign() == Sign::NoSign {
    return judged(dst_sign, "");
  }
  from_rounding(round(dst, value, mode))
}

/// Converts any bit pattern of `src` into `dst` with `mode`, returning bits and raised exception
/// letters.
pub(super) fn convert_judged(src: Model, dst: Model, bits: u128, mode: RoundingMode) -> Judged {
  let (class, neg) = src.decode(bits);
  match class {
    Class::Subnormal | Class::Normal | Class::PseudoDenormal => {
      let (sig, exp) = src.finite(bits);
      let exact = Exact {
        negative: neg,
        significand: BigInt::from(sig),
        exponent: exp,
      };
      from_rounding(round(dst, &exact, mode))
    }
    _ => {
      let conv = convert_pattern(src, dst, bits, mode);
      let flags = match class {
        Class::Zero => "",
        Class::Infinity => match dst.kind {
          Kind::Ieee | Kind::X87 => "",
          Kind::NanOnly | Kind::FiniteOnly => "I",
        },
        Class::Unsupported | Class::SignalingNan => "I",
        Class::QuietNan => match dst.kind {
          Kind::FiniteOnly => "I",
          Kind::Ieee | Kind::X87 | Kind::NanOnly => "",
        },
        Class::Subnormal | Class::Normal | Class::PseudoDenormal => unreachable!(),
      };
      judged(conv.round_bits, flags)
    }
  }
}

/// Parses a finite decimal text with a short exponent into `dst` under `mode`, returning bits and
/// raised exception letters from exact big integers.
pub(super) fn parse_decimal_judged(dst: Model, text: &str, mode: RoundingMode) -> Judged {
  let (negative, digits, power) = number(text);
  let sign_bit = if negative {
    1u128 << (dst.bits() - 1)
  } else {
    0
  };
  if digits.sign() == Sign::NoSign {
    return judged(sign_bit, "");
  }
  let (num, den) = if power >= 0 {
    (
      digits * BigInt::from(5u8).pow(power as u32),
      BigInt::from(1u8),
    )
  } else {
    (digits, BigInt::from(5u8).pow((-power) as u32))
  };
  let diff = num.bits() as i64 - den.bits() as i64;
  let less = if diff >= 0 {
    num < (&den << (diff as usize))
  } else {
    (&num << ((-diff) as usize)) < den
  };
  let top = power + if less { diff - 1 } else { diff };
  let quantum = dst.quantum();
  if top < i64::from(quantum) - 1 {
    let away = steps_away(mode, negative, Ordering::Less, false);
    let bits = sign_bit | u128::from(away);
    return judged(bits, "UX");
  }
  if top > i64::from(dst.emax()) + 2 {
    return judged(overflow_bits(dst, negative, mode), "OX");
  }
  let p = dst.precision() as i32;
  let place_at = |s: i32| -> (BigInt, Option<Ordering>) {
    let shift = power - i64::from(s);
    let (n_scaled, d_scaled) = if shift >= 0 {
      (&num << (shift as usize), den.clone())
    } else {
      (num.clone(), &den << ((-shift) as usize))
    };
    let (k, rem) = num_integer::Integer::div_rem(&n_scaled, &d_scaled);
    let half = if rem.sign() == Sign::NoSign {
      None
    } else {
      Some((&rem << 1usize).cmp(&d_scaled))
    };
    (k, half)
  };
  let top32 = top as i32;
  let step = top32.max(dst.emin()) - (p - 1);
  let (k, half) = place_at(step);
  let (k_rounded, inexact) = match half {
    None => (k, false),
    Some(ord) => {
      let odd = (&k % 2u8).sign() != Sign::NoSign;
      let away = steps_away(mode, negative, ord, odd);
      (if away { k + 1u8 } else { k }, true)
    }
  };
  let exceeds_max = if k_rounded.sign() == Sign::NoSign {
    false
  } else {
    let k_top = step + k_rounded.bits() as i32 - 1;
    let max_top = dst.emax();
    if k_top > max_top {
      true
    } else if k_top < max_top {
      false
    } else {
      let (max_sig, max_exp) = dst.finite(dst.max_bits());
      let max_sig_big = BigInt::from(max_sig);
      if step >= max_exp {
        (&k_rounded << ((step - max_exp) as usize)) > max_sig_big
      } else {
        k_rounded > (&max_sig_big << ((max_exp - step) as usize))
      }
    }
  };
  if exceeds_max {
    return judged(overflow_bits(dst, negative, mode), "OX");
  }
  let underflow = if !inexact || top32 >= dst.emin() {
    false
  } else if top32 < dst.emin() - 1 {
    true
  } else {
    let unbounded_step = top32 - (p - 1);
    let (uk, uhalf) = place_at(unbounded_step);
    let uk = match uhalf {
      None => uk,
      Some(ord) => {
        let odd = (&uk % 2u8).sign() != Sign::NoSign;
        let away = steps_away(mode, negative, ord, odd);
        if away { uk + 1u8 } else { uk }
      }
    };
    uk < (BigInt::from(1u8) << (p as usize))
  };
  from_rounding(Rounding {
    bits: encode(dst, negative, &k_rounded, step),
    overflow: false,
    inexact,
    underflow,
  })
}

/// The NaN result of a binary operation on `a` and `b`, if either operand is unsupported or NaN.
fn model_propagate(model: Model, a: u128, b: u128) -> Option<Judged> {
  let (ca, _) = model.decode(a);
  let (cb, _) = model.decode(b);
  let bits = if ca.is_unsupported() || cb.is_unsupported() {
    model.nan_bits().expect("format has NaN")
  } else if matches!(ca, Class::QuietNan | Class::SignalingNan) {
    model_quiet(model, a)
  } else if matches!(cb, Class::QuietNan | Class::SignalingNan) {
    model_quiet(model, b)
  } else {
    return None;
  };
  let signaling = matches!(ca, Class::SignalingNan | Class::Unsupported)
    || matches!(cb, Class::SignalingNan | Class::Unsupported);
  Some(judged(bits, if signaling { "I" } else { "" }))
}

/// `(a + b) * 2^scale`, or `(a - b) * 2^scale` if `subtract`, from exact integers.
pub(super) fn sum(
  model: Model,
  a: u128,
  b: u128,
  subtract: bool,
  scale: i32,
  mode: RoundingMode,
) -> Judged {
  if let Some(nan) = model_propagate(model, a, b) {
    return nan;
  }
  let sign_bit = 1u128 << (model.bits() - 1);
  let b = if subtract { b ^ sign_bit } else { b };
  let (ca, a_neg) = model.decode(a);
  let (cb, b_neg) = model.decode(b);
  if matches!(ca, Class::Infinity) {
    return if matches!(cb, Class::Infinity) && a_neg != b_neg {
      judged(model.nan_bits().expect("format has NaN"), "I")
    } else {
      judged(a, "")
    };
  }
  if matches!(cb, Class::Infinity) {
    return judged(b, "");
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
    return judged(if neg { sign_bit } else { 0 }, "");
  }
  let exact = Exact {
    negative: total.sign() == Sign::Minus,
    significand: BigInt::from(total.magnitude().clone()),
    exponent: common + scale,
  };
  from_rounding(round(model, &exact, mode))
}

/// `a * b`, from exact integers.
pub(super) fn product(model: Model, a: u128, b: u128, mode: RoundingMode) -> Judged {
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
      judged(model.nan_bits().expect("format has NaN"), "I")
    } else {
      judged(
        sign | model.infinity_bits().expect("format has infinity"),
        "",
      )
    };
  }
  if ca.is_zero() || cb.is_zero() {
    return judged(sign, "");
  }
  let (sa, ea) = model.finite(a);
  let (sb, eb) = model.finite(b);
  let exact = Exact {
    negative: neg,
    significand: BigInt::from(sa) * BigInt::from(sb),
    exponent: ea + eb,
  };
  from_rounding(round(model, &exact, mode))
}

/// `a * b + c`, from exact integers.
pub(super) fn fused(model: Model, a: u128, b: u128, c: u128, mode: RoundingMode) -> Judged {
  let (ca, a_neg) = model.decode(a);
  let (cb, b_neg) = model.decode(b);
  let (cc, c_neg) = model.decode(c);
  let nan = model.nan_bits().expect("format has NaN");
  let sign_bit = 1u128 << (model.bits() - 1);
  let signaling = matches!(ca, Class::SignalingNan | Class::Unsupported)
    || matches!(cb, Class::SignalingNan | Class::Unsupported)
    || matches!(cc, Class::SignalingNan | Class::Unsupported);

  if ca.is_unsupported() || cb.is_unsupported() || cc.is_unsupported() {
    return judged(nan, "I");
  }
  let prod_invalid = (ca.is_zero() && matches!(cb, Class::Infinity))
    || (matches!(ca, Class::Infinity) && cb.is_zero());
  if prod_invalid {
    return judged(nan, "I");
  }
  if matches!(ca, Class::QuietNan | Class::SignalingNan) {
    return judged(model_quiet(model, a), if signaling { "I" } else { "" });
  }
  if matches!(cb, Class::QuietNan | Class::SignalingNan) {
    return judged(model_quiet(model, b), if signaling { "I" } else { "" });
  }
  if matches!(cc, Class::QuietNan | Class::SignalingNan) {
    return judged(model_quiet(model, c), if signaling { "I" } else { "" });
  }

  let prod_neg = a_neg != b_neg;
  let prod_inf = matches!(ca, Class::Infinity) || matches!(cb, Class::Infinity);
  let c_inf = matches!(cc, Class::Infinity);
  if prod_inf && c_inf && prod_neg != c_neg {
    return judged(nan, "I");
  }
  if prod_inf {
    let inf = model.infinity_bits().expect("format has infinity");
    return judged(if prod_neg { sign_bit | inf } else { inf }, "");
  }
  if c_inf {
    return judged(c, "");
  }

  if ca.is_zero() || cb.is_zero() {
    if cc.is_zero() {
      let neg = if prod_neg == c_neg {
        prod_neg
      } else {
        matches!(mode, RoundingMode::Floor)
      };
      return judged(if neg { sign_bit } else { 0 }, "");
    }
    let (sc, ec) = model.finite(c);
    return judged(encode(model, c_neg, &BigInt::from(sc), ec), "");
  }

  let (sa, ea) = model.finite(a);
  let (sb, eb) = model.finite(b);
  let prod_sig = BigInt::from(sa) * BigInt::from(sb);
  let prod_exp = ea + eb;
  if cc.is_zero() {
    return from_rounding(round(
      model,
      &Exact {
        negative: prod_neg,
        significand: prod_sig,
        exponent: prod_exp,
      },
      mode,
    ));
  }

  let (sc, ec) = model.finite(c);
  let common = prod_exp.min(ec);
  let mut vp = prod_sig << ((prod_exp - common) as usize);
  if prod_neg {
    vp = -vp;
  }
  let mut vc = BigInt::from(sc) << ((ec - common) as usize);
  if c_neg {
    vc = -vc;
  }
  let total = vp + vc;
  if total.sign() == Sign::NoSign {
    return judged(
      if matches!(mode, RoundingMode::Floor) {
        sign_bit
      } else {
        0
      },
      "",
    );
  }
  from_rounding(round(
    model,
    &Exact {
      negative: total.sign() == Sign::Minus,
      significand: BigInt::from(total.magnitude().clone()),
      exponent: common,
    },
    mode,
  ))
}

/// Rounds the positive magnitude between `k * 2^step` and `(k + 1) * 2^step`, `step` being the
/// step of the format there. `half` is its order against the middle of the two, or `None` if it is
/// `k * 2^step`. `unbounded` gives the integer and half comparison at the unbounded step
/// `top - (p - 1)` for deciding underflow after rounding.
pub(super) fn settle(
  model: Model,
  negative: bool,
  k: BigInt,
  step: i32,
  half: Option<Ordering>,
  unbounded: (BigInt, Option<Ordering>),
  mode: RoundingMode,
) -> Rounding {
  assert!(k.sign() != Sign::Minus);
  let p = model.precision() as usize;
  let below_emin = step == model.quantum() && k < (BigInt::from(1u8) << (p - 1));
  let below_half_emin = step == model.quantum() && k < (BigInt::from(1u8) << (p - 2));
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
      underflow: false,
    };
  }

  let underflow = if !inexact || !below_emin {
    false
  } else if below_half_emin {
    true
  } else {
    let (uk, uhalf) = unbounded;
    let uk = match uhalf {
      None => uk,
      Some(ord) => {
        let odd = (&uk % 2u8).sign() != Sign::NoSign;
        let away = steps_away(mode, negative, ord, odd);
        if away { uk + 1u8 } else { uk }
      }
    };
    uk < (BigInt::from(1u8) << p)
  };

  Rounding {
    bits: encode(model, negative, &k, step),
    overflow: false,
    inexact,
    underflow,
  }
}

/// `a / b`, by products of integers.
pub(super) fn quotient(model: Model, a: u128, b: u128, mode: RoundingMode) -> Judged {
  if let Some(nan) = model_propagate(model, a, b) {
    return nan;
  }
  let sign_bit = 1u128 << (model.bits() - 1);
  let (ca, a_neg) = model.decode(a);
  let (cb, b_neg) = model.decode(b);
  let neg = a_neg != b_neg;
  let sign = if neg { sign_bit } else { 0 };
  if matches!(ca, Class::Infinity) || cb.is_zero() {
    let both = if matches!(ca, Class::Infinity) {
      matches!(cb, Class::Infinity)
    } else {
      ca.is_zero()
    };
    return if both {
      judged(model.nan_bits().expect("format has NaN"), "I")
    } else {
      judged(
        overflow_bits(model, neg, RoundingMode::Up),
        if matches!(ca, Class::Infinity) {
          ""
        } else {
          "Z"
        },
      )
    };
  }
  if ca.is_zero() || matches!(cb, Class::Infinity) {
    return judged(sign, "");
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
  let divide_at = |s: i32| -> (BigInt, Option<Ordering>) {
    let shift = e - f - s;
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
    (k, half)
  };
  let (k, half) = divide_at(step);
  let unbounded = divide_at(top - (p - 1));
  from_rounding(settle(model, neg, k, step, half, unbounded, mode))
}

/// A result before its rounding.
#[cfg(feature = "maths")]
pub(super) enum Unrounded {
  /// What special operands give, in every mode.
  Settled(Judged),
  /// A number that is not zero.
  Number(Exact),
}

#[cfg(feature = "maths")]
impl Unrounded {
  /// The result in `mode`.
  pub(super) fn round(&self, model: Model, mode: RoundingMode) -> Judged {
    match self {
      Self::Settled(judged) => judged.clone(),
      Self::Number(value) => from_rounding(round(model, value, mode)),
    }
  }
}

/// `root * 2^exponent`, or a little more if `more`.
#[cfg(feature = "maths")]
fn near(root: BigInt, exponent: i32, more: bool) -> Unrounded {
  let value = Exact {
    negative: false,
    significand: root,
    exponent,
  };
  Unrounded::Number(if more { above(value) } else { value })
}

/// `sqrt(a^2 + b^2)`, by the integer root of a sum of squares.
#[cfg(feature = "maths")]
pub(super) fn hypot(model: Model, a: u128, b: u128) -> Unrounded {
  let classes = [model.decode(a).0, model.decode(b).0];
  let signaling = |class: &Class| matches!(class, Class::SignalingNan | Class::Unsupported);
  if classes.contains(&Class::Infinity) && !classes.iter().any(signaling) {
    let infinity = model.infinity_bits().expect("an operand is infinite");
    return Unrounded::Settled(judged(infinity, ""));
  }
  if let Some(nan) = model_propagate(model, a, b) {
    return Unrounded::Settled(nan);
  }
  let (x, e) = model.finite(a);
  let (y, f) = model.finite(b);
  let low = e.min(f);
  let square = |significand: u128, exponent: i32| {
    let side = BigInt::from(significand);
    (&side * &side) << (2 * (exponent - low) as usize)
  };
  let sum = square(x, e) + square(y, f);
  if sum.sign() == Sign::NoSign {
    return Unrounded::Settled(judged(0, ""));
  }
  // The root of the integer part of `sum / 4^cut`, of two bits more than a breakpoint, is the
  // integer part of the root over `2^cut`.
  let cut = (sum.bits() as i32 - 2 * (model.precision() as i32 + 3)).div_euclid(2);
  let shift = 2 * cut.unsigned_abs() as usize;
  let (part, whole) = if cut < 0 {
    (sum << shift, true)
  } else {
    let part = &sum >> shift;
    let whole = &part << shift == sum;
    (part, whole)
  };
  let root = part.sqrt();
  let exact = whole && &root * &root == part;
  near(root, low + cut, !exact)
}

/// `1 / sqrt(a)`, by the integer root of a power of two over `a`.
#[cfg(feature = "maths")]
pub(super) fn recip_sqrt(model: Model, a: u128) -> Unrounded {
  if let Some(nan) = model_propagate(model, a, a) {
    return Unrounded::Settled(nan);
  }
  let (class, negative) = model.decode(a);
  if class.is_zero() {
    let bits = overflow_bits(model, negative, RoundingMode::Up);
    return Unrounded::Settled(judged(bits, "Z"));
  }
  if negative {
    let nan = model.nan_bits().expect("format has NaN");
    return Unrounded::Settled(judged(nan, "I"));
  }
  if matches!(class, Class::Infinity) {
    return Unrounded::Settled(judged(0, ""));
  }
  // `1 / (x * 2^e)` is `(2^t / x) * 2^-(e + t)`, and `e + t` is even.
  let (x, e) = model.finite(a);
  let t = 2 * (model.precision() as i32 + 3) + (u128::BITS - x.leading_zeros()) as i32;
  let t = t + (e + t).rem_euclid(2);
  let (x, power) = (BigInt::from(x), BigInt::from(1u8) << (t as usize));
  let root = (&power / &x).sqrt();
  let rest = &root * &root * &x != power;
  near(root, -(e + t) / 2, rest)
}

/// `base^(times / degree)` for a positive number, by the integer root of a power of its
/// significand, to some bits more than a breakpoint has.
#[cfg(feature = "maths")]
pub(super) fn power(model: Model, base: &Exact, times: i32, degree: u32) -> Exact {
  let significand = base.significand.pow(times.unsigned_abs());
  let exponent = base.exponent * times;
  let bits = significand.bits() as i32;
  // The power is `part * 2^(exponent - shift)`, or a little more, with an integer `part` of at
  // least `degree` times the bits of the root, and with an exponent that `degree` divides.
  let wanted = degree as i32 * (model.precision() as i32 + 3);
  let shift = if times < 0 {
    wanted + bits
  } else {
    (wanted - bits).max(0)
  };
  let shift = shift + (exponent - shift).rem_euclid(degree as i32);
  let one = BigInt::from(1u8) << (shift as usize);
  let (part, whole) = if times < 0 {
    let part = &one / &significand;
    let whole = &part * &significand == one;
    (part, whole)
  } else {
    (significand * one, true)
  };
  let root = part.nth_root(degree);
  let exact = whole && root.pow(degree) == part;
  let value = Exact {
    negative: false,
    significand: root,
    exponent: (exponent - shift) / degree as i32,
  };
  if exact { value } else { above(value) }
}

/// The square root of `a`, by squares of integers.
pub(super) fn root(model: Model, a: u128, mode: RoundingMode) -> Judged {
  let (ca, neg) = model.decode(a);
  if ca.is_unsupported() {
    return judged(model.nan_bits().expect("format has NaN"), "I");
  }
  if matches!(ca, Class::SignalingNan) {
    return judged(model_quiet(model, a), "I");
  }
  if matches!(ca, Class::QuietNan) {
    return judged(model_quiet(model, a), "");
  }
  if ca.is_zero() {
    return judged(a, "");
  }
  if neg {
    return judged(model.nan_bits().expect("format has NaN"), "I");
  }
  if matches!(ca, Class::Infinity) {
    return judged(a, "");
  }
  let (x, e) = model.finite(a);
  let lx = (u128::BITS - x.leading_zeros()) as i32;
  let top = (e + lx - 1).div_euclid(2);
  let p = model.precision() as i32;
  let step = top.max(model.emin()) - (p - 1);
  let root_at = |s: i32| -> (BigInt, Option<Ordering>) {
    let shift = e - 2 * s;
    if shift >= 0 {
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
    }
  };
  let (k, half) = root_at(step);
  let unbounded = root_at(top - (p - 1));
  from_rounding(settle(model, false, k, step, half, unbounded, mode))
}

/// `rem` and `remainder`, by the division of integers.
pub(super) fn residue(model: Model, a: u128, b: u128, nearest: bool) -> Judged {
  if let Some(nan) = model_propagate(model, a, b) {
    return nan;
  }
  let (ca, a_neg) = model.decode(a);
  let (cb, _) = model.decode(b);
  if matches!(ca, Class::Infinity) || cb.is_zero() {
    return judged(model.nan_bits().expect("format has NaN"), "I");
  }
  let sign_bit = 1u128 << (model.bits() - 1);
  if matches!(cb, Class::Infinity) {
    if ca.is_zero() {
      return judged(a, "");
    }
    let (x, e) = model.finite(a);
    return judged(encode(model, a_neg, &BigInt::from(x), e), "");
  }
  if ca.is_zero() {
    return judged(a, "");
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
    return judged(if a_neg { sign_bit } else { 0 }, "");
  }
  judged(encode(model, neg, &mag, common), "")
}

/// `div_euclid` and `rem_euclid`.
pub(super) fn euclid(model: Model, a: u128, b: u128) -> (u128, u128) {
  if let Some(nan) = model_propagate(model, a, b) {
    return (nan.bits, nan.bits);
  }
  let (ca, a_neg) = model.decode(a);
  let (cb, b_neg) = model.decode(b);
  let sign_bit = 1u128 << (model.bits() - 1);
  let q_neg = a_neg != b_neg;
  let q_sign = if q_neg { sign_bit } else { 0 };
  if matches!(ca, Class::Infinity) || cb.is_zero() {
    return (
      quotient(model, a, b, RoundingMode::HalfEven).bits,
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
pub(super) fn scaled(model: Model, a: u128, n: i32, mode: RoundingMode) -> Judged {
  let (ca, neg) = model.decode(a);
  if ca.is_unsupported() {
    return judged(model.nan_bits().expect("format has NaN"), "I");
  }
  if matches!(ca, Class::SignalingNan) {
    return judged(model_quiet(model, a), "I");
  }
  if matches!(ca, Class::QuietNan) {
    return judged(model_quiet(model, a), "");
  }
  if ca.is_zero() || matches!(ca, Class::Infinity) {
    return judged(a, "");
  }
  let (x, e) = model.finite(a);
  let n = n.clamp(-70_000, 70_000);
  from_rounding(round(
    model,
    &Exact {
      negative: neg,
      significand: BigInt::from(x),
      exponent: e + n,
    },
    mode,
  ))
}

/// `a` rounded to an integer with `mode`.
pub(super) fn integral(model: Model, a: u128, mode: RoundingMode) -> Judged {
  let (ca, neg) = model.decode(a);
  let sign_bit = 1u128 << (model.bits() - 1);
  if ca.is_unsupported() {
    return judged(model.nan_bits().expect("format has NaN"), "I");
  }
  if matches!(ca, Class::SignalingNan) {
    return judged(model_quiet(model, a), "I");
  }
  if matches!(ca, Class::QuietNan) {
    return judged(model_quiet(model, a), "");
  }
  if ca.is_zero() || matches!(ca, Class::Infinity) {
    return judged(a, "");
  }
  let (sig, exp) = model.finite(a);
  if exp >= 0 {
    return judged(a, "");
  }
  let shift = exp.unsigned_abs() as usize;
  let len = (u128::BITS - sig.leading_zeros()) as usize;
  let (integer, inexact) = if shift > len {
    let away = steps_away(mode, neg, Ordering::Less, false);
    (BigInt::from(u8::from(away)), true)
  } else {
    let sig_big = BigInt::from(sig);
    let q = &sig_big >> shift;
    let rem = &sig_big - (&q << shift);
    if rem.sign() == Sign::NoSign {
      (q, false)
    } else {
      let half_step = BigInt::from(1u8) << (shift - 1);
      let half = rem.cmp(&half_step);
      let odd = (&q % 2u8).sign() != Sign::NoSign;
      let away = steps_away(mode, neg, half, odd);
      (if away { q + 1u8 } else { q }, true)
    }
  };
  if integer.sign() == Sign::NoSign {
    return judged(
      if neg { sign_bit } else { 0 },
      if inexact { "X" } else { "" },
    );
  }
  let r = round(
    model,
    &Exact {
      negative: neg,
      significand: integer,
      exponent: 0,
    },
    mode,
  );
  from_rounding(Rounding {
    bits: r.bits,
    overflow: r.overflow,
    inexact: inexact || r.inexact,
    underflow: false,
  })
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
      (scaled(model, a, -exp, RoundingMode::HalfEven).bits, exp)
    }
    None => (scaled(model, a, 0, RoundingMode::HalfEven).bits, 0),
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

#[test]
fn spell_roundtrips_through_number() {
  let mut words = Words::new(0x59e1_1000);
  for i in 0..1_000usize {
    let negative = (words.next() & 1) != 0;
    let digits = if i.is_multiple_of(50) {
      BigInt::ZERO
    } else {
      let mut s = String::new();
      let len = 1 + (words.next() as usize % 45);
      for j in 0..len {
        let d = if j == 0 || j + 1 == len {
          b'1' + (words.next() % 9) as u8
        } else {
          b'0' + (words.next() % 10) as u8
        };
        s.push(d as char);
      }
      BigInt::parse_bytes(s.as_bytes(), 10).unwrap()
    };
    let power = if i.is_multiple_of(3) {
      (words.next() % 121) as i64 - 60
    } else {
      (words.next() % 10_001) as i64 - 5_000
    };
    let text = spell(negative, &digits, power, &mut words);
    let (got_neg, got_digits, got_power) = number(&text);
    assert_eq!(got_neg, negative, "sign for {text}");
    assert_eq!(got_digits, digits, "digits for {text}");
    if digits.sign() == Sign::NoSign {
      assert_eq!(got_power, 0, "zero power for {text}");
    } else {
      assert_eq!(got_power, power, "power for {text}");
    }
  }
}
