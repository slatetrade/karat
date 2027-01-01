//! Standard arithmetic operators (`+`, `-`, `*`, `%`, unary `-`, compound assignments, `Sum`)
//! and [`VariableScale`] trait forwarding for [`DynamicDecimal<D, Growable>`].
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

#[cfg(feature = "num-traits")]
use super::words::is_pow10;
use super::{
  Growable,
  add::add_in_place,
  mul::{full_product, multiply},
  order::digits_exceed,
  rem::with_remainder,
  words::{
    FAST_BITS, FAST_WORDS, POW10_U64, bit_length, cmp_pow10, fits_decimal, mul_pow10_in_place,
    pow10_bits, scale_up, scaled_bits, trimmed_len, wipe_stack,
  },
};
use crate::{
  BinaryFloat, Decimal, DecimalLimits, DynamicDecimal, DynamicDecimalError, RoundingMode, Scaled,
  VariableScale,
  decimal::dynamic::{
    ops::{BinaryOp, panic_op},
    traits::sealed,
  },
  int::unsigned::b64,
  integer::DecimalInteger,
  layout::{Layout, Storage},
  width::Canonical,
};

/// Words that a caller lends to a stage for a result that fits in them.
pub(super) type StagedWords = [u64; FAST_WORDS];

/// A validated result in the first words that the caller has lent.
pub(super) struct StagedHead {
  negative: bool,
  used: usize,
  scale: i32,
}

/// A validated owned growable coefficient for wide results above [`FAST_WORDS`] words.
pub(super) struct StagedOwned {
  coeff: Growable,
  scale: i32,
}

/// Validated binary operator result ready to commit into an owned [`Growable`] target.
pub(super) enum StagedResult {
  /// A result in the lent words, allowing zero-allocation commit into existing capacity.
  Words(StagedHead),
  /// Validated owned growable coefficient for wide results above [`FAST_WORDS`] words.
  Owned(StagedOwned),
}

/// Commits a validated [`StagedResult`] into `dst`, reusing `dst`'s guarded allocation whenever
/// its capacity holds the result.
pub(super) fn commit_staged<D>(
  dst: &mut DynamicDecimal<D, Growable>,
  words: &mut StagedWords,
  staged: StagedResult,
) {
  match staged {
    StagedResult::Words(head) => {
      dst
        .coefficient
        .store_live(head.negative, &words[..head.used]);
      dst.scale = head.scale;
      wipe_stack(words);
    }
    StagedResult::Owned(owned) => {
      dst.coefficient.assign_from_owned(owned.coeff);
      dst.scale = owned.scale;
    }
  }
}

/// Returns the result of a stage as a value of its own.
pub(super) fn from_stage<D>(
  stage: impl FnOnce(&mut StagedWords) -> Result<StagedResult, DynamicDecimalError>,
) -> Result<DynamicDecimal<D, Growable>, DynamicDecimalError>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  let mut words = [0; FAST_WORDS];
  let staged = stage(&mut words)?;
  let mut value = DynamicDecimal::<D, Growable>::zero();
  commit_staged(&mut value, &mut words, staged);
  Ok(value)
}

/// Stages a sum for [`stage_add_sub`] that can be longer than the lent words: that of `coarse` with
/// `gap` zeros and of `fine`, which `bits` bits hold.
///
/// It is not inlined, so that a short sum does not pay for the frame of a long one.
#[inline(never)]
fn add_long(
  (coarse_neg, coarse): (bool, &[u64]),
  (fine_neg, fine): (bool, &[u64]),
  gap: u32,
  bits: u64,
  scale: i32,
  max_digits: u32,
) -> Result<StagedResult, DynamicDecimalError> {
  let opposed = coarse_neg != fine_neg && !fine.is_empty();
  if gap == 0 && opposed && coarse == fine {
    return Ok(StagedResult::Words(StagedHead {
      negative: false,
      used: 0,
      scale,
    }));
  }
  // At one scale a difference of two values is a value, and so is a sum with a zero.
  let mut fits = gap == 0 && (opposed || coarse.is_empty() || fine.is_empty());
  // `coarse` gets `gap` zeros. A `fine` below `10^gap` is less than one unit of it, so that
  // `coarse` alone tells whether the result fits. A longer `fine` that adds to it can only make
  // the result longer.
  let within = bit_length(fine) < pow10_bits(gap);
  if gap != 0 && (within || !opposed) {
    let order = match max_digits.checked_sub(gap) {
      Some(digits) => cmp_pow10(coarse, digits)?,
      None => Ordering::Greater,
    };
    // Where `coarse` is the power itself, only a difference fits.
    if order.is_gt() || (order.is_eq() && !opposed) {
      return Err(DynamicDecimalError::OutOfRange);
    }
    fits = within;
  }
  let (mut sum, _) = scale_up(coarse, gap, bits)?;
  let negative = add_in_place(coarse_neg, &mut sum, fine_neg, fine);
  let used = trimmed_len(&sum);
  let coeff = Growable::from_parts_raw(negative, used, sum);
  if !fits && !fits_decimal(coeff.live(), max_digits)? {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok(StagedResult::Owned(StagedOwned { coeff, scale }))
}

/// Validates and stages exact `lhs + rhs` (or `lhs - rhs` when `subtract` is `true`) without
/// mutating any operand.
pub(super) fn stage_add_sub<D>(
  lhs: &DynamicDecimal<D, Growable>,
  rhs: &DynamicDecimal<D, Growable>,
  subtract: bool,
  words: &mut StagedWords,
) -> Result<StagedResult, DynamicDecimalError>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  let a = (lhs.coefficient.is_negative(), lhs.coefficient.live());
  let b = (
    rhs.coefficient.is_negative() != subtract,
    rhs.coefficient.live(),
  );
  let ((coarse_neg, coarse), (fine_neg, fine)) = if lhs.scale <= rhs.scale {
    (a, b)
  } else {
    (b, a)
  };
  let scale = lhs.scale.max(rhs.scale);
  // A zero has the same digits at every scale.
  let gap = if coarse.is_empty() {
    0
  } else {
    lhs.scale.abs_diff(rhs.scale)
  };
  // One bit more than the longer operand holds the sum.
  let bits = scaled_bits(coarse, gap).max(bit_length(fine)) + 1;
  let most = pow10_bits(D::U32);
  // With more bits the scaled operand is above `2 * 10^D`, and the other one is below `10^D`.
  if bits > most + 3 {
    return Err(DynamicDecimalError::OutOfRange);
  }
  if bits > FAST_BITS {
    return add_long(
      (coarse_neg, coarse),
      (fine_neg, fine),
      gap,
      bits,
      scale,
      D::U32,
    );
  }
  let sum = &mut words[..bits.div_ceil(64) as usize];
  // The lent words can hold an earlier sum.
  let (low, high) = sum.split_at_mut(coarse.len());
  low.copy_from_slice(coarse);
  high.fill(0);
  mul_pow10_in_place(sum, coarse.len(), gap);
  let negative = add_in_place(coarse_neg, sum, fine_neg, fine);
  let used = trimmed_len(sum);
  // A sum of fewer bits than the limit fits.
  if bits >= most && !fits_decimal(&sum[..used], D::U32)? {
    wipe_stack(words);
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok(StagedResult::Words(StagedHead {
    negative,
    used,
    scale,
  }))
}

/// Validates and stages exact `lhs * rhs` without mutating any operand.
pub(super) fn stage_mul<D>(
  lhs: &DynamicDecimal<D, Growable>,
  rhs: &DynamicDecimal<D, Growable>,
  words: &mut StagedWords,
) -> Result<StagedResult, DynamicDecimalError>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  let scale = i32::try_from(i64::from(lhs.scale) + i64::from(rhs.scale))
    .map_err(|_| DynamicDecimalError::ScaleOutOfRange)?;
  let (a, b) = (lhs.coefficient.live(), rhs.coefficient.live());
  if a.is_empty() || b.is_empty() {
    return Ok(StagedResult::Words(StagedHead {
      negative: false,
      used: 0,
      scale,
    }));
  }
  // A product has as many bits as its factors have together, or one less.
  let (bits, most) = (bit_length(a) + bit_length(b), pow10_bits(D::U32));
  if bits > most + 1 {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let negative = lhs.coefficient.is_negative() != rhs.coefficient.is_negative();
  if let Some(product) = words.get_mut(..a.len() + b.len()) {
    let used = multiply(product, a, b);
    if bits >= most && !fits_decimal(&product[..used], D::U32)? {
      wipe_stack(words);
      return Err(DynamicDecimalError::OutOfRange);
    }
    return Ok(StagedResult::Words(StagedHead {
      negative,
      used,
      scale,
    }));
  }
  // A product has as many digits as its factors have together, or one less. Counting theirs first
  // pays for a long product alone.
  if bits >= most && digits_exceed(a, b, i64::from(D::U32) + 1)? {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let (product, used) = full_product(a, b)?;
  let coeff = Growable::from_parts_raw(negative, used, product);
  if !fits_decimal(coeff.live(), D::U32)? {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok(StagedResult::Owned(StagedOwned { coeff, scale }))
}

/// Validates and stages exact `lhs % rhs` without mutating any operand.
pub(super) fn stage_rem<D>(
  lhs: &DynamicDecimal<D, Growable>,
  rhs: &DynamicDecimal<D, Growable>,
  words: &mut StagedWords,
) -> Result<StagedResult, DynamicDecimalError>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  if rhs.is_zero() {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  let (negative, scale) = (lhs.coefficient.is_negative(), lhs.scale.max(rhs.scale));
  let (a, b) = (lhs.coefficient.live(), rhs.coefficient.live());
  // A divisor that is one word with its zeros, as a tick is, needs no working space.
  if let &[word] = b
    && let Some(gap) = lhs.scale.checked_sub(rhs.scale)
    && let Some(power) = usize::try_from(gap).ok().and_then(|gap| POW10_U64.get(gap))
    && let Some(divisor) = word.checked_mul(*power)
    && let Some(num) = words.get_mut(..a.len())
  {
    num.copy_from_slice(a);
    words[0] = b64::div_rem_chunk_assign(words, a.len(), divisor).1;
    return Ok(StagedResult::Words(StagedHead {
      negative,
      used: 1,
      scale,
    }));
  }
  with_remainder((a, lhs.scale), (b, rhs.scale), |rem| {
    let Some(head) = words.get_mut(..rem.len()) else {
      let coeff = Growable::from_words(negative, rem);
      return StagedResult::Owned(StagedOwned { coeff, scale });
    };
    head.copy_from_slice(rem);
    StagedResult::Words(StagedHead {
      negative,
      used: rem.len(),
      scale,
    })
  })
}

macro_rules! impl_growable_binary {
  (
    $trait:ident, $method:ident, $assign_trait:ident, $assign_method:ident,
    $stage:ident, $try_method:ident, $op:expr, $doc:literal $(, $flag:expr)?
  ) => {
    #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
    impl<D> $trait for DynamicDecimal<D, Growable>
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
    impl<D> $trait<&DynamicDecimal<D, Growable>> for DynamicDecimal<D, Growable>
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
    impl<D> $trait<DynamicDecimal<D, Growable>> for &DynamicDecimal<D, Growable>
    where
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
    {
      type Output = DynamicDecimal<D, Growable>;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, mut rhs: DynamicDecimal<D, Growable>) -> Self::Output {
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
    impl<D> $trait<&DynamicDecimal<D, Growable>> for &DynamicDecimal<D, Growable>
    where
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
    {
      type Output = DynamicDecimal<D, Growable>;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: &DynamicDecimal<D, Growable>) -> Self::Output {
        match self.$try_method(rhs) {
          Ok(value) => value,
          Err(err) => panic_op($op, err),
        }
      }
    }

    #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
    impl<D> $assign_trait for DynamicDecimal<D, Growable>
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
    impl<D> $assign_trait<&DynamicDecimal<D, Growable>> for DynamicDecimal<D, Growable>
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

impl_growable_binary!(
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
impl_growable_binary!(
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
impl_growable_binary!(
  Mul,
  mul,
  MulAssign,
  mul_assign,
  stage_mul,
  try_mul,
  BinaryOp::Mul,
  "Computes the exact product `self * rhs` at `self.scale() + rhs.scale()`, reusing an owned guarded buffer when sufficient.\n\n# Panics\n\nPanics in every build if `self.scale() + rhs.scale()` overflows `i32` or the exact product exceeds `DIGITS` coefficient digits, without mutating the target."
);
impl_growable_binary!(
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
impl<D> Neg for DynamicDecimal<D, Growable>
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
impl<D> Neg for &DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  type Output = DynamicDecimal<D, Growable>;

  /// Reverses the sign while preserving `self.scale()` into independent guarded storage.
  #[inline]
  fn neg(self) -> Self::Output {
    self
      .try_neg()
      .expect("signed growable negation never fails on valid storage")
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> Sum for DynamicDecimal<D, Growable>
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
impl<'a, D> Sum<&'a DynamicDecimal<D, Growable>> for DynamicDecimal<D, Growable>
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

impl<D> sealed::Sealed for DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  #[cfg(any(feature = "arbitrary", feature = "proptest", feature = "quickcheck"))]
  const IS_GROWABLE: bool = true;

  #[cfg(feature = "num-traits")]
  fn is_one_row(&self) -> bool {
    // `1` at the scale `s` has the coefficient `10^s`, of `s + 1` digits.
    match u32::try_from(self.scale) {
      Ok(scale) if scale < D::U32 && !self.coefficient.is_negative() => {
        is_pow10(self.coefficient.live(), scale).expect("a power that the type holds fits memory")
      }
      _ => false,
    }
  }

  #[inline]
  fn from_growable(
    coefficient: Growable,
    scale: i32,
    _: crate::layout::Token,
  ) -> Result<Self, DynamicDecimalError> {
    Ok(Self::from_valid_parts(coefficient, scale))
  }

  #[cfg(feature = "borsh")]
  #[inline]
  fn borsh_serialize_row<W: ::borsh::io::Write>(&self, writer: &mut W) -> ::borsh::io::Result<()> {
    crate::borsh::dynamic::serialize_growable(self, writer)
  }

  #[cfg(feature = "borsh")]
  #[inline]
  fn borsh_deserialize_row<Rd: ::borsh::io::Read>(reader: &mut Rd) -> ::borsh::io::Result<Self> {
    crate::borsh::dynamic::deserialize_growable(reader)
  }

  #[cfg(feature = "parity-scale-codec")]
  #[inline]
  fn scale_fixed_size() -> Option<usize> {
    None
  }

  #[cfg(feature = "parity-scale-codec")]
  #[inline]
  fn scale_encoded_size(&self) -> usize {
    crate::scale::dynamic::encoded_size_growable(self)
  }

  #[cfg(feature = "parity-scale-codec")]
  #[inline]
  fn scale_encode_to<O: ::parity_scale_codec::Output + ?Sized>(&self, out: &mut O) {
    crate::scale::dynamic::encode_to_growable(self, out);
  }

  #[cfg(feature = "parity-scale-codec")]
  #[inline]
  fn scale_using_encoded<T, F: FnOnce(&[u8]) -> T>(&self, f: F) -> T {
    crate::scale::dynamic::using_encoded_growable(self, f)
  }

  #[cfg(feature = "parity-scale-codec")]
  #[inline]
  fn scale_decode_row<I: ::parity_scale_codec::Input>(
    input: &mut I,
  ) -> Result<Self, ::parity_scale_codec::Error> {
    crate::scale::dynamic::decode_growable(input)
  }

  #[cfg(feature = "rand")]
  #[inline]
  fn rand_bounds(
    low: &Self,
    high: &Self,
    inclusive: bool,
  ) -> Result<(Self, Self, u32), ::rand::distr::uniform::Error> {
    crate::rand::dynamic::bounds_growable(low, high, inclusive)
  }

  #[cfg(feature = "rand")]
  #[inline]
  fn rand_sample<RngT: ::rand::Rng + ?Sized>(
    low: &Self,
    high: &Self,
    span_bits: u32,
    rng: &mut RngT,
    _: crate::layout::Token,
  ) -> Self {
    crate::rand::dynamic::sample_growable(low, high, span_bits, rng)
  }

  #[cfg(feature = "rand")]
  #[inline]
  fn rand_sample_single<RngT: ::rand::Rng + ?Sized>(
    low: &Self,
    high: &Self,
    inclusive: bool,
    rng: &mut RngT,
  ) -> Result<Self, ::rand::distr::uniform::Error> {
    crate::rand::dynamic::sample_single_growable(low, high, inclusive, rng)
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> VariableScale for DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  const DIGITS: u32 = Self::DIGITS;
  const SIGNED: bool = Self::SIGNED;
  type Repr = Growable;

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
