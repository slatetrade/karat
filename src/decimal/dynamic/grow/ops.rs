//! Standard arithmetic operators (`+`, `-`, `*`, `%`, unary `-`, compound assignments, `Sum`)
//! and [`VariableScale`] trait forwarding for [`DynamicDecimal<D, Growing>`].
//!
//! Owned binary operators and compound assignments reuse an owned operand's guarded allocation
//! when its capacity suffices, without mutating assignment targets before validation succeeds.
//! Division (`/` and `/=`) is intentionally omitted.

use core::{
  borrow::Borrow,
  cmp::Ordering,
  iter::Sum,
  num::NonZeroU32,
  ops::{Add, AddAssign, Mul, MulAssign, Neg, Rem, RemAssign, Sub, SubAssign},
};

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growing,
  add::combine_growing,
  order::count_digits,
  words::{POW10_U64, cmp_mag, fits_decimal, room_u64, trimmed_len},
};
use crate::{
  BinaryFloat, Decimal, DecimalLimits, DynamicDecimal, DynamicDecimalError, RoundingMode, Scaled,
  VariableScale,
  decimal::dynamic::{
    ops::{BinaryOp, panic_op},
    traits::sealed,
  },
  int,
  integer::DecimalInteger,
  layout::{Layout, Storage},
  width::Canonical,
};

/// Maximum words staged on the stack to validate and commit owned operations without allocating
/// a fresh heap block when an existing [`Growing`] buffer already has sufficient capacity.
pub(super) const FAST_WORDS: usize = 16;

/// Words that a caller lends to a stage for a result that fits in them.
pub(super) type StagedWords = [u64; FAST_WORDS];

/// A validated result in the first words that the caller has lent.
pub(super) struct StagedHead {
  negative: bool,
  used: usize,
  scale: i32,
}

/// A validated owned growing coefficient for wide results above [`FAST_WORDS`] words.
pub(super) struct StagedOwned {
  coeff: Growing,
  scale: i32,
}

/// Validated binary operator result ready to commit into an owned [`Growing`] target.
pub(super) enum StagedResult {
  /// A result in the lent words, allowing zero-allocation commit into existing capacity.
  Words(StagedHead),
  /// Validated owned growing coefficient for wide results above [`FAST_WORDS`] words.
  Owned(StagedOwned),
}

/// Wipes a temporary stack word array when `zeroize` is enabled.
#[inline]
fn wipe_stack(words: &mut [u64; FAST_WORDS]) {
  #[cfg(feature = "zeroize")]
  ::zeroize::Zeroize::zeroize(&mut words[..]);
  #[cfg(not(feature = "zeroize"))]
  let _ = words;
}

/// Commits a validated [`StagedResult`] into `dst`, reusing `dst`'s guarded allocation whenever
/// its capacity holds the result.
pub(super) fn commit_staged<D>(
  dst: &mut DynamicDecimal<D, Growing>,
  words: &mut StagedWords,
  staged: StagedResult,
) {
  match staged {
    StagedResult::Words(head) => {
      dst
        .coefficient
        .store_live(head.negative, &words[..head.used])
        .expect("validated growing coefficient fits allocation limits");
      dst.scale = head.scale;
      wipe_stack(words);
    }
    StagedResult::Owned(owned) => {
      dst.coefficient.assign_from_owned(owned.coeff);
      dst.scale = owned.scale;
    }
  }
}

/// Adds unsigned `a` and `b` into `out` (`out.len() >= a.len().max(b.len()) + 1`) and returns
/// the trimmed used word count.
fn add_mag_into(a: &[u64], b: &[u64], out: &mut [u64]) -> usize {
  let max_len = a.len().max(b.len());
  let mut carry = false;
  for (i, slot) in out.iter_mut().enumerate().take(max_len) {
    let av = a.get(i).copied().unwrap_or(0);
    let bv = b.get(i).copied().unwrap_or(0);
    let (s1, c1) = av.overflowing_add(bv);
    let (s2, c2) = s1.overflowing_add(u64::from(carry));
    *slot = s2;
    carry = c1 || c2;
  }
  let limit = if carry {
    out[max_len] = 1;
    max_len + 1
  } else {
    max_len
  };
  trimmed_len(&out[..limit])
}

/// Subtracts unsigned `smaller` from `larger` (`larger >= smaller`) into `out` and returns the
/// trimmed used word count.
fn sub_mag_into(larger: &[u64], smaller: &[u64], out: &mut [u64]) -> usize {
  let mut borrow = false;
  for (i, slot) in out.iter_mut().enumerate().take(larger.len()) {
    let av = larger[i];
    let bv = smaller.get(i).copied().unwrap_or(0);
    let (d1, b1) = av.overflowing_sub(bv);
    let (d2, b2) = d1.overflowing_sub(u64::from(borrow));
    *slot = d2;
    borrow = b1 || b2;
  }
  debug_assert!(!borrow);
  trimmed_len(&out[..larger.len()])
}

/// Multiplies `buf[..*used]` in place by `10^exp` inside a fixed-capacity stack buffer.
fn mul_pow10_stack(buf: &mut [u64; FAST_WORDS], used: &mut usize, mut exp: u32) -> bool {
  while exp > 0 {
    let step = exp.min(19);
    let carry = int::unsigned::b64::scale_assign(&mut buf[..*used], POW10_U64[step as usize]);
    if carry != 0 {
      if *used >= FAST_WORDS {
        return false;
      }
      buf[*used] = carry;
      *used += 1;
    }
    exp -= step;
  }
  true
}

/// Validates and stages exact `lhs + rhs` (or `lhs - rhs` when `subtract` is `true`) without
/// mutating any operand.
pub(super) fn stage_add_sub<D>(
  lhs: &DynamicDecimal<D, Growing>,
  rhs: &DynamicDecimal<D, Growing>,
  subtract: bool,
  words: &mut StagedWords,
) -> Result<StagedResult, DynamicDecimalError>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  let a = lhs.coefficient.live();
  let b = rhs.coefficient.live();
  let a_neg = lhs.coefficient.is_negative();
  let b_neg = if subtract {
    !rhs.coefficient.is_negative()
  } else {
    rhs.coefficient.is_negative()
  };
  let target = lhs.scale.max(rhs.scale);

  if a.is_empty() && b.is_empty() {
    return Ok(StagedResult::Words(StagedHead {
      negative: false,
      used: 0,
      scale: target,
    }));
  }

  // Zero + nonzero (or nonzero + zero) at equal scale needs no scaling and fits the stack fast
  // path whenever the live slice is at most FAST_WORDS words.
  if a.is_empty() && rhs.scale == target && b.len() <= FAST_WORDS {
    words[..b.len()].copy_from_slice(b);
    return Ok(StagedResult::Words(StagedHead {
      negative: b_neg,
      used: b.len(),
      scale: target,
    }));
  }
  if b.is_empty() && lhs.scale == target && a.len() <= FAST_WORDS {
    words[..a.len()].copy_from_slice(a);
    return Ok(StagedResult::Words(StagedHead {
      negative: a_neg,
      used: a.len(),
      scale: target,
    }));
  }

  if !a.is_empty() && !b.is_empty() {
    let (coarse_neg, coarse, coarse_scale, fine_neg, fine, fine_scale) = if lhs.scale <= rhs.scale {
      (a_neg, a, lhs.scale, b_neg, b, rhs.scale)
    } else {
      (b_neg, b, rhs.scale, a_neg, a, lhs.scale)
    };
    let gap = (i64::from(fine_scale) - i64::from(coarse_scale)) as u64;
    let same_sign = coarse_neg == fine_neg;

    if gap == 0 {
      if coarse.len().max(fine.len()) < FAST_WORDS {
        return finish_aligned_stack(coarse_neg, coarse, fine_neg, fine, target, D::U32, words);
      }
    } else {
      let coarse_len = count_digits(coarse)?;
      let max_aligned = if same_sign {
        u64::from(D::U32)
      } else {
        u64::from(D::U32) + 1
      };
      if u64::from(coarse_len) + gap > max_aligned {
        return Err(DynamicDecimalError::OutOfRange);
      }
      let scaled_cap = room_u64(u64::from(coarse_len) + gap)?.max(coarse.len());
      if scaled_cap < FAST_WORDS && fine.len() < FAST_WORDS {
        let mut scaled = [0_u64; FAST_WORDS];
        scaled[..coarse.len()].copy_from_slice(coarse);
        let mut scaled_used = coarse.len();
        if mul_pow10_stack(&mut scaled, &mut scaled_used, gap as u32)
          && scaled_used.max(fine.len()) < FAST_WORDS
        {
          let res = finish_aligned_stack(
            coarse_neg,
            &scaled[..scaled_used],
            fine_neg,
            fine,
            target,
            D::U32,
            words,
          );
          wipe_stack(&mut scaled);
          return res;
        }
        wipe_stack(&mut scaled);
      }
    }
  }

  let (coeff, scale) = combine_growing(
    (
      lhs.coefficient.is_negative(),
      lhs.coefficient.live(),
      lhs.scale,
    ),
    (
      rhs.coefficient.is_negative(),
      rhs.coefficient.live(),
      rhs.scale,
    ),
    subtract,
    D::U32,
  )?;
  Ok(StagedResult::Owned(StagedOwned { coeff, scale }))
}

/// Combines two already-aligned nonzero magnitudes into a [`StagedResult::Words`] after checking
/// `fits_decimal`.
fn finish_aligned_stack(
  a_neg: bool,
  a: &[u64],
  b_neg: bool,
  b: &[u64],
  scale: i32,
  max_digits: u32,
  out: &mut StagedWords,
) -> Result<StagedResult, DynamicDecimalError> {
  let (res_neg, used) = if a_neg == b_neg {
    (a_neg, add_mag_into(a, b, out))
  } else {
    match cmp_mag(a, b) {
      Ordering::Equal => (false, 0),
      Ordering::Greater => (a_neg, sub_mag_into(a, b, out)),
      Ordering::Less => (b_neg, sub_mag_into(b, a, out)),
    }
  };
  if !fits_decimal(&out[..used], max_digits)? {
    wipe_stack(out);
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok(StagedResult::Words(StagedHead {
    negative: res_neg,
    used,
    scale,
  }))
}

/// Validates and stages exact `lhs * rhs` without mutating any operand.
fn stage_mul<D>(
  lhs: &DynamicDecimal<D, Growing>,
  rhs: &DynamicDecimal<D, Growing>,
  words: &mut StagedWords,
) -> Result<StagedResult, DynamicDecimalError>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  let scale = i32::try_from(i64::from(lhs.scale) + i64::from(rhs.scale))
    .map_err(|_| DynamicDecimalError::ScaleOutOfRange)?;
  let a = lhs.coefficient.live();
  let b = rhs.coefficient.live();
  if a.is_empty() || b.is_empty() {
    return Ok(StagedResult::Words(StagedHead {
      negative: false,
      used: 0,
      scale,
    }));
  }
  let prod_len = a.len() + b.len();
  if prod_len <= FAST_WORDS {
    let (ap, bp) = if a.len() >= b.len() { (a, b) } else { (b, a) };
    int::unsigned::b64::multiply_basecase(&mut words[..prod_len], ap, bp);
    let used = trimmed_len(&words[..prod_len]);
    if !fits_decimal(&words[..used], D::U32)? {
      wipe_stack(words);
      return Err(DynamicDecimalError::OutOfRange);
    }
    let neg = lhs.coefficient.is_negative() ^ rhs.coefficient.is_negative();
    return Ok(StagedResult::Words(StagedHead {
      negative: neg,
      used,
      scale,
    }));
  }
  let res = lhs.try_mul(rhs)?;
  Ok(StagedResult::Owned(StagedOwned {
    coeff: res.coefficient,
    scale: res.scale,
  }))
}

/// Validates and stages exact `lhs % rhs` without mutating any operand.
fn stage_rem<D>(
  lhs: &DynamicDecimal<D, Growing>,
  rhs: &DynamicDecimal<D, Growing>,
  words: &mut StagedWords,
) -> Result<StagedResult, DynamicDecimalError>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  if rhs.is_zero() {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  let a = lhs.coefficient.live();
  let b = rhs.coefficient.live();
  let target = lhs.scale.max(rhs.scale);
  if a.is_empty() {
    return Ok(StagedResult::Words(StagedHead {
      negative: false,
      used: 0,
      scale: target,
    }));
  }
  if lhs.scale == rhs.scale && a.len() <= FAST_WORDS && b.len() == 1 {
    let mut scratch = [0_u64; FAST_WORDS];
    scratch[..a.len()].copy_from_slice(a);
    let (_, rem) = int::unsigned::b64::div_rem_chunk_assign(&mut scratch, a.len(), b[0]);
    wipe_stack(&mut scratch);
    let (neg, used) = if rem == 0 {
      (false, 0)
    } else {
      words[0] = rem;
      (lhs.coefficient.is_negative(), 1)
    };
    return Ok(StagedResult::Words(StagedHead {
      negative: neg,
      used,
      scale: target,
    }));
  }
  let res = lhs.try_rem(rhs)?;
  Ok(StagedResult::Owned(StagedOwned {
    coeff: res.coefficient,
    scale: res.scale,
  }))
}

macro_rules! impl_growing_binary {
  (
    $trait:ident, $method:ident, $assign_trait:ident, $assign_method:ident,
    $stage:ident, $try_method:ident, $op:expr, $doc:literal $(, $flag:expr)?
  ) => {
    #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
    impl<D> $trait for DynamicDecimal<D, Growing>
    where
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
    {
      type Output = Self;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(mut self, mut rhs: Self) -> Self {
        let mut words = [0; FAST_WORDS];
        let staged = match $stage(&self, &rhs $(, $flag)?, &mut words) {
          Ok(staged) => staged,
          Err(err) => panic_op($op, err),
        };
        if self.coefficient.capacity() >= rhs.coefficient.capacity() {
          commit_staged(&mut self, &mut words, staged);
          self
        } else {
          commit_staged(&mut rhs, &mut words, staged);
          rhs
        }
      }
    }

    #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
    impl<D> $trait<&DynamicDecimal<D, Growing>> for DynamicDecimal<D, Growing>
    where
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
    {
      type Output = Self;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(mut self, rhs: &Self) -> Self {
        let mut words = [0; FAST_WORDS];
        let staged = match $stage(&self, rhs $(, $flag)?, &mut words) {
          Ok(staged) => staged,
          Err(err) => panic_op($op, err),
        };
        commit_staged(&mut self, &mut words, staged);
        self
      }
    }

    #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
    impl<D> $trait<DynamicDecimal<D, Growing>> for &DynamicDecimal<D, Growing>
    where
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
    {
      type Output = DynamicDecimal<D, Growing>;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, mut rhs: DynamicDecimal<D, Growing>) -> Self::Output {
        // Compute in exact (self, rhs) operand order before reusing rhs's storage.
        let mut words = [0; FAST_WORDS];
        let staged = match $stage(self, &rhs $(, $flag)?, &mut words) {
          Ok(staged) => staged,
          Err(err) => panic_op($op, err),
        };
        commit_staged(&mut rhs, &mut words, staged);
        rhs
      }
    }

    #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
    impl<D> $trait<&DynamicDecimal<D, Growing>> for &DynamicDecimal<D, Growing>
    where
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
    {
      type Output = DynamicDecimal<D, Growing>;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: &DynamicDecimal<D, Growing>) -> Self::Output {
        match self.$try_method(rhs) {
          Ok(value) => value,
          Err(err) => panic_op($op, err),
        }
      }
    }

    #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
    impl<D> $assign_trait for DynamicDecimal<D, Growing>
    where
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
    {
      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $assign_method(&mut self, rhs: Self) {
        let mut words = [0; FAST_WORDS];
        let staged = match $stage(self, &rhs $(, $flag)?, &mut words) {
          Ok(staged) => staged,
          Err(err) => panic_op($op, err),
        };
        commit_staged(self, &mut words, staged);
      }
    }

    #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
    impl<D> $assign_trait<&DynamicDecimal<D, Growing>> for DynamicDecimal<D, Growing>
    where
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
    {
      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $assign_method(&mut self, rhs: &Self) {
        let mut words = [0; FAST_WORDS];
        let staged = match $stage(self, rhs $(, $flag)?, &mut words) {
          Ok(staged) => staged,
          Err(err) => panic_op($op, err),
        };
        commit_staged(self, &mut words, staged);
      }
    }
  };
}

impl_growing_binary!(
  Add,
  add,
  AddAssign,
  add_assign,
  stage_add_sub,
  try_add,
  BinaryOp::Add,
  "Computes the exact sum `self + rhs` at `max(self.scale(), rhs.scale())`, reusing an owned guarded buffer when sufficient.\n\n# Panics\n\nPanics in every build if the exact aligned sum exceeds `DIGITS` coefficient digits, without mutating the target.",
  false
);
impl_growing_binary!(
  Sub,
  sub,
  SubAssign,
  sub_assign,
  stage_add_sub,
  try_sub,
  BinaryOp::Sub,
  "Computes the exact difference `self - rhs` at `max(self.scale(), rhs.scale())`, reusing an owned guarded buffer when sufficient.\n\n# Panics\n\nPanics in every build if the exact aligned difference exceeds `DIGITS` coefficient digits, without mutating the target.",
  true
);
impl_growing_binary!(
  Mul,
  mul,
  MulAssign,
  mul_assign,
  stage_mul,
  try_mul,
  BinaryOp::Mul,
  "Computes the exact product `self * rhs` at `self.scale() + rhs.scale()`, reusing an owned guarded buffer when sufficient.\n\n# Panics\n\nPanics in every build if `self.scale() + rhs.scale()` overflows `i32` or the exact product exceeds `DIGITS` coefficient digits, without mutating the target."
);
impl_growing_binary!(
  Rem,
  rem,
  RemAssign,
  rem_assign,
  stage_rem,
  try_rem,
  BinaryOp::Rem,
  "Computes the exact truncating remainder `self % rhs` at `max(self.scale(), rhs.scale())`, reusing an owned guarded buffer when sufficient.\n\n# Panics\n\nPanics in every build if `rhs` is zero, without mutating the target."
);

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> Neg for DynamicDecimal<D, Growing>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  type Output = Self;

  /// Reverses the sign in place while preserving `self.scale()` and reusing storage.
  #[inline]
  fn neg(mut self) -> Self {
    self.coefficient.negate_in_place();
    self
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> Neg for &DynamicDecimal<D, Growing>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  type Output = DynamicDecimal<D, Growing>;

  /// Reverses the sign while preserving `self.scale()` into independent guarded storage.
  #[inline]
  fn neg(self) -> Self::Output {
    self
      .try_neg()
      .expect("signed growing negation never fails on valid storage")
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> Sum for DynamicDecimal<D, Growing>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Sums an iterator of owned values left to right, reusing the accumulator's guarded buffer when
  /// sufficient and returning `0` at scale `0` for an empty iterator.
  ///
  /// # Panics
  ///
  /// Panics in every build on the first prefix whose exact aligned sum exceeds `DIGITS`
  /// coefficient digits.
  #[inline]
  #[track_caller]
  fn sum<I: Iterator<Item = Self>>(mut iter: I) -> Self {
    let Some(mut acc) = iter.next() else {
      return Self::zero();
    };
    for item in iter {
      acc += &item;
    }
    acc
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<'a, D> Sum<&'a DynamicDecimal<D, Growing>> for DynamicDecimal<D, Growing>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Sums an iterator of references left to right, returning `0` at scale `0` for an empty
  /// iterator.
  ///
  /// # Panics
  ///
  /// Panics in every build on the first prefix whose exact aligned sum exceeds `DIGITS`
  /// coefficient digits.
  #[inline]
  #[track_caller]
  fn sum<I: Iterator<Item = &'a Self>>(mut iter: I) -> Self {
    let Some(first) = iter.next() else {
      return Self::zero();
    };
    let mut acc = first.clone();
    for item in iter {
      acc += item;
    }
    acc
  }
}

impl<D> sealed::Sealed for DynamicDecimal<D, Growing>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  #[cfg(all(feature = "schemars", target_has_atomic = "ptr"))]
  const IS_GROWING: bool = true;

  #[cfg(feature = "borsh")]
  #[inline]
  fn borsh_serialize_row<W: ::borsh::io::Write>(&self, writer: &mut W) -> ::borsh::io::Result<()> {
    crate::borsh::dynamic::serialize_growing(self, writer)
  }

  #[cfg(feature = "borsh")]
  #[inline]
  fn borsh_deserialize_row<Rd: ::borsh::io::Read>(reader: &mut Rd) -> ::borsh::io::Result<Self> {
    crate::borsh::dynamic::deserialize_growing(reader)
  }

  #[cfg(feature = "parity-scale-codec")]
  #[inline]
  fn scale_fixed_size() -> Option<usize> {
    None
  }

  #[cfg(feature = "parity-scale-codec")]
  #[inline]
  fn scale_encoded_size(&self) -> usize {
    crate::scale::dynamic::encoded_size_growing(self)
  }

  #[cfg(feature = "parity-scale-codec")]
  #[inline]
  fn scale_encode_to<O: ::parity_scale_codec::Output + ?Sized>(&self, out: &mut O) {
    crate::scale::dynamic::encode_to_growing(self, out);
  }

  #[cfg(feature = "parity-scale-codec")]
  #[inline]
  fn scale_using_encoded<T, F: FnOnce(&[u8]) -> T>(&self, f: F) -> T {
    crate::scale::dynamic::using_encoded_growing(self, f)
  }

  #[cfg(feature = "parity-scale-codec")]
  #[inline]
  fn scale_decode_row<I: ::parity_scale_codec::Input>(
    input: &mut I,
  ) -> Result<Self, ::parity_scale_codec::Error> {
    crate::scale::dynamic::decode_growing(input)
  }

  #[cfg(feature = "rand")]
  #[inline]
  fn rand_span(
    low: &Self,
    high: &Self,
    inclusive: bool,
  ) -> Result<(Self, Growing, u32), ::rand::distr::uniform::Error> {
    crate::rand::dynamic::span_growing(low, high, inclusive)
  }

  #[cfg(feature = "rand")]
  #[inline]
  fn rand_sample<RngT: ::rand::Rng + ?Sized>(
    low: &Self,
    span: &Growing,
    span_bits: u32,
    rng: &mut RngT,
  ) -> Self {
    crate::rand::dynamic::sample_growing(low, span, span_bits, rng)
  }

  #[cfg(feature = "rand")]
  #[inline]
  fn rand_sample_single<RngT: ::rand::Rng + ?Sized>(
    low: &Self,
    high: &Self,
    inclusive: bool,
    rng: &mut RngT,
  ) -> Result<Self, ::rand::distr::uniform::Error> {
    crate::rand::dynamic::sample_single_growing(low, high, inclusive, rng)
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> VariableScale for DynamicDecimal<D, Growing>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  const DIGITS: u32 = Self::DIGITS;
  const SIGNED: bool = Self::SIGNED;
  type Repr = Growing;

  #[inline]
  fn zero() -> Self {
    Self::zero()
  }

  #[inline]
  fn one() -> Self {
    Self::one()
  }

  #[inline]
  fn from_parts(coefficient: Self::Repr, scale: i32) -> Result<Self, DynamicDecimalError> {
    Self::from_parts(coefficient, scale)
  }

  #[inline]
  fn parse(text: &str) -> Result<Self, DynamicDecimalError> {
    Self::parse(text)
  }

  #[inline]
  fn parse_with_limits(text: &str, limits: DecimalLimits) -> Result<Self, DynamicDecimalError> {
    Self::parse_with_limits(text, limits)
  }

  #[inline]
  fn as_repr(&self) -> &Self::Repr {
    self.as_repr()
  }

  #[inline]
  fn as_parts(&self) -> (&Self::Repr, i32) {
    self.as_parts()
  }

  #[inline]
  fn into_parts(self) -> (Self::Repr, i32) {
    self.into_parts()
  }

  #[inline]
  fn scale(&self) -> i32 {
    self.scale()
  }

  #[inline]
  fn is_zero(&self) -> bool {
    self.is_zero()
  }

  #[inline]
  fn is_negative(&self) -> bool {
    self.is_negative()
  }

  #[inline]
  fn is_positive(&self) -> bool {
    self.is_positive()
  }

  #[inline]
  fn is_integer(&self) -> bool {
    self.is_integer()
  }

  #[inline]
  fn coefficient_digits(&self) -> u32 {
    self.coefficient_digits()
  }

  #[inline]
  fn significant_digits(&self) -> u32 {
    self.significant_digits()
  }

  #[inline]
  fn normalize(&self) -> Self {
    self.normalize()
  }

  #[inline]
  fn compare(&self, rhs: &Self) -> Ordering {
    self.compare(rhs)
  }

  #[inline]
  fn min_ref<'a>(&'a self, rhs: &'a Self) -> &'a Self {
    self.min_ref(rhs)
  }

  #[inline]
  fn max_ref<'a>(&'a self, rhs: &'a Self) -> &'a Self {
    self.max_ref(rhs)
  }

  #[inline]
  fn rescale_exact(&self, scale: i32) -> Result<Self, DynamicDecimalError> {
    self.rescale_exact(scale)
  }

  #[inline]
  fn rescale(&self, scale: i32, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
    self.rescale(scale, mode)
  }

  #[inline]
  fn round_integer(&self, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
    self.round_integer(mode)
  }

  #[inline]
  fn round_dp(&self, places: u32, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
    self.round_dp(places, mode)
  }

  #[inline]
  fn round_significant(
    &self,
    digits: NonZeroU32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError> {
    self.round_significant(digits, mode)
  }

  #[inline]
  fn try_add(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
    self.try_add(rhs)
  }

  #[inline]
  fn checked_add(&self, rhs: &Self) -> Option<Self> {
    self.checked_add(rhs)
  }

  #[inline]
  fn try_sub(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
    self.try_sub(rhs)
  }

  #[inline]
  fn checked_sub(&self, rhs: &Self) -> Option<Self> {
    self.checked_sub(rhs)
  }

  #[inline]
  fn try_neg(&self) -> Result<Self, DynamicDecimalError> {
    self.try_neg()
  }

  #[inline]
  fn checked_neg(&self) -> Option<Self> {
    self.checked_neg()
  }

  #[inline]
  fn abs(&self) -> Self {
    self.abs()
  }

  #[inline]
  fn try_sum<I: IntoIterator>(iter: I) -> Result<Self, DynamicDecimalError>
  where
    I::Item: Borrow<Self>,
  {
    Self::try_sum(iter)
  }

  #[inline]
  fn checked_sum<I: IntoIterator>(iter: I) -> Option<Self>
  where
    I::Item: Borrow<Self>,
  {
    Self::checked_sum(iter)
  }

  #[inline]
  fn try_mul(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
    self.try_mul(rhs)
  }

  #[inline]
  fn checked_mul(&self, rhs: &Self) -> Option<Self> {
    self.checked_mul(rhs)
  }

  #[inline]
  fn mul_round(
    &self,
    rhs: &Self,
    scale: i32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError> {
    self.mul_round(rhs, scale, mode)
  }

  #[inline]
  fn try_pow(&self, exponent: u32) -> Result<Self, DynamicDecimalError> {
    self.try_pow(exponent)
  }

  #[inline]
  fn checked_pow(&self, exponent: u32) -> Option<Self> {
    self.checked_pow(exponent)
  }

  #[inline]
  fn div_round(
    &self,
    rhs: &Self,
    scale: i32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError> {
    self.div_round(rhs, scale, mode)
  }

  #[inline]
  fn checked_div_round(&self, rhs: &Self, scale: i32, mode: RoundingMode) -> Option<Self> {
    self.checked_div_round(rhs, scale, mode)
  }

  #[inline]
  fn div_exact_at(&self, rhs: &Self, scale: i32) -> Result<Self, DynamicDecimalError> {
    self.div_exact_at(rhs, scale)
  }

  #[inline]
  fn div_exact(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
    self.div_exact(rhs)
  }

  #[inline]
  fn checked_div_exact(&self, rhs: &Self) -> Option<Self> {
    self.checked_div_exact(rhs)
  }

  #[inline]
  fn div_significant(
    &self,
    rhs: &Self,
    digits: NonZeroU32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError> {
    self.div_significant(rhs, digits, mode)
  }

  #[inline]
  fn try_rem(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
    self.try_rem(rhs)
  }

  #[inline]
  fn checked_rem(&self, rhs: &Self) -> Option<Self> {
    self.checked_rem(rhs)
  }

  #[inline]
  fn quantize(&self, step: &Self, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
    self.quantize(step, mode)
  }

  #[inline]
  fn is_multiple_of(&self, step: &Self) -> bool {
    self.is_multiple_of(step)
  }

  #[inline]
  fn from_le_words(
    magnitude: &[u64],
    negative: bool,
    scale: i32,
  ) -> Result<Self, DynamicDecimalError> {
    Self::from_le_words(magnitude, negative, scale)
  }

  #[inline]
  fn magnitude_len(&self) -> usize {
    self.magnitude_len()
  }

  #[inline]
  fn copy_magnitude_to(&self, words: &mut [u64]) -> Result<usize, DynamicDecimalError> {
    self.copy_magnitude_to(words)
  }

  #[inline]
  fn to_precision<U: VariableScale>(&self) -> Result<U, DynamicDecimalError> {
    self.to_precision()
  }

  #[inline]
  fn from_decimal<I, F, S>(x: &Decimal<I, F, S>) -> Result<Self, DynamicDecimalError>
  where
    S: Storage,
    (I, F): Layout<S>,
  {
    Self::from_decimal(x)
  }

  #[inline]
  fn to_decimal<I, F, S>(&self) -> Result<Decimal<I, F, S>, DynamicDecimalError>
  where
    S: Storage,
    (I, F): Layout<S>,
  {
    self.to_decimal()
  }

  #[inline]
  fn from_scaled<I, F, S>(x: &Scaled<Decimal<I, F, S>>) -> Result<Self, DynamicDecimalError>
  where
    S: Storage,
    (I, F): Layout<S>,
  {
    Self::from_scaled(x)
  }

  #[inline]
  fn to_scaled<I, F, S>(&self) -> Result<Scaled<Decimal<I, F, S>>, DynamicDecimalError>
  where
    S: Storage,
    (I, F): Layout<S>,
  {
    self.to_scaled()
  }

  #[inline]
  fn from_integer<U: DecimalInteger>(x: &U) -> Result<Self, DynamicDecimalError> {
    Self::from_integer(x)
  }

  #[inline]
  fn to_integer<U: DecimalInteger>(&self) -> Result<U, DynamicDecimalError> {
    self.to_integer()
  }

  #[inline]
  fn exact_from_float<B: BinaryFloat>(x: B) -> Result<Self, DynamicDecimalError> {
    Self::exact_from_float(x)
  }

  #[inline]
  fn shortest_from_float<B: BinaryFloat>(x: B) -> Result<Self, DynamicDecimalError> {
    Self::shortest_from_float(x)
  }

  #[inline]
  fn round_from_float<B: BinaryFloat>(
    x: B,
    scale: i32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError> {
    Self::round_from_float(x, scale, mode)
  }

  #[inline]
  fn exact_from_f64(x: f64) -> Result<Self, DynamicDecimalError> {
    Self::exact_from_f64(x)
  }

  #[inline]
  fn shortest_from_f64(x: f64) -> Result<Self, DynamicDecimalError> {
    Self::shortest_from_f64(x)
  }

  #[inline]
  fn round_from_f64(x: f64, scale: i32, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
    Self::round_from_f64(x, scale, mode)
  }

  #[inline]
  fn exact_to_float<B: BinaryFloat>(&self) -> Result<B, DynamicDecimalError> {
    self.exact_to_float()
  }

  #[inline]
  fn shortest_to_float<B: BinaryFloat>(&self) -> Result<B, DynamicDecimalError> {
    self.shortest_to_float()
  }

  #[inline]
  fn round_to_float<B: BinaryFloat>(&self, mode: RoundingMode) -> Result<B, DynamicDecimalError> {
    self.round_to_float(mode)
  }

  #[inline]
  fn exact_to_f64(&self) -> Result<f64, DynamicDecimalError> {
    self.exact_to_f64()
  }

  #[inline]
  fn shortest_to_f64(&self) -> Result<f64, DynamicDecimalError> {
    self.shortest_to_f64()
  }

  #[inline]
  fn round_to_f64(&self, mode: RoundingMode) -> Result<f64, DynamicDecimalError> {
    self.round_to_f64(mode)
  }
}
