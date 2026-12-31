//! Tests of the generator, the chain and the table of rounding modes, and the helpers that the
//! tests of each feature share: a deterministic source, the tested types and the check of drawn
//! values.
//!
//! The generator is checked exhaustively: every path of choices through the edge branch for types
//! of every size, and every path through the digit-wise branch for types of up to four digits,
//! with the exact probability of each value. Values drawn from a seeded source check the larger
//! types, as the tests of each feature do with that feature's source.

use std::{
  collections::{BTreeMap, BTreeSet},
  string::ToString,
  vec,
  vec::Vec,
};

use num_bigint::{BigInt, Sign};

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
use super::{Chain, bytes_shrink_candidate};
use super::{MODES, Source, bytes, coefficient, generate};
use crate::{
  B8, B32, B160, B256, B520, B2048, BytesRepr, Decimal, FitsBytes, FixedByteSeq, FixedBytes,
  FixedHash, H1, H20, H160, H256, RoundingMode, bigint, i256, i512, i1024,
  integer::byte_count,
  layout::{InlineStorage, Layout, LayoutDigits, Storage, Token},
  u256, u512, u1024,
};

/// The number of values that each test draws for each type, which [`samples`] doubles for the
/// checks of [`check_values`] above 256 digits.
pub(crate) const SAMPLES: usize = 4096;

/// The number of values that a test draws for a type of `digits` digits to check them with
/// [`check_values`]: [`SAMPLES`], or twice as many above 256 digits. In [`SAMPLES`] values, a type
/// of 308 digits draws each number of digits about 12 times and misses one with a chance of about
/// `1e-3`; in twice as many, about `4e-9`.
pub(crate) const fn samples(digits: u32) -> usize {
  if digits > 256 { 2 * SAMPLES } else { SAMPLES }
}

/// Calls `$check!(Type)` for each decimal type that the tests of every feature draw: native and
/// wide storages, signed and unsigned, of 2, 18, 19, 38, 76, 77, 153, 154, 307 and 308 digits,
/// among them layouts with only fraction digits and with none.
macro_rules! for_each_type {
  ($check:ident) => {
    $check!($crate::Decimal<::typenum::U1, ::typenum::U1, i8>);
    $check!($crate::Decimal<::typenum::U0, ::typenum::U2, i8>);
    $check!($crate::Decimal<::typenum::U2, ::typenum::U0, i8>);
    $check!($crate::Decimal<::typenum::U1, ::typenum::U1, u8>);
    $check!($crate::Decimal<::typenum::U0, ::typenum::U2, u8>);
    $check!($crate::Decimal<::typenum::U2, ::typenum::U0, u8>);
    $check!($crate::Decimal<::typenum::U10, ::typenum::U8, i64>);
    $check!($crate::Decimal<::typenum::U10, ::typenum::U9, u64>);
    $check!($crate::Decimal<::typenum::U19, ::typenum::U19, i128>);
    $check!($crate::Decimal<::typenum::U38, ::typenum::U0, u128>);
    $check!($crate::Decimal<::typenum::U38, ::typenum::U38, $crate::i256>);
    $check!($crate::Decimal<::typenum::U59, ::typenum::U18, $crate::u256>);
    $check!($crate::Decimal<::typenum::U0, ::typenum::U153, $crate::i512>);
    $check!($crate::Decimal<::typenum::U154, ::typenum::U0, $crate::u512>);
    $check!($crate::Decimal<::typenum::U0, ::typenum::U307, $crate::i1024>);
    $check!($crate::Decimal<::typenum::U308, ::typenum::U0, $crate::u1024>);
  };
}

pub(crate) use for_each_type;

/// SplitMix64, a small deterministic source for the tests.
pub(crate) struct SplitMix(pub(crate) u64);

impl SplitMix {
  pub(crate) fn next_u64(&mut self) -> u64 {
    self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = self.0;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
  }
}

impl Source for SplitMix {
  fn below(&mut self, n: u32) -> u32 {
    // The top 32 bits scaled to `0..n`.
    (((self.next_u64() >> 32) * u64::from(n)) >> 32) as u32
  }

  fn below_wide(&mut self, n: u32) -> u32 {
    self.below(n)
  }
}

/// Answers `below` from a list, checking each answer against its bound.
struct Script<'a> {
  answers: &'a [u32],
  next: usize,
}

impl Source for Script<'_> {
  fn below(&mut self, n: u32) -> u32 {
    assert!(
      self.next < self.answers.len(),
      "an unexpected choice among {n}"
    );
    let answer = self.answers[self.next];
    assert!(
      answer < n,
      "answer {answer} at {} is not below {n}",
      self.next
    );
    self.next += 1;
    answer
  }

  fn below_wide(&mut self, n: u32) -> u32 {
    self.below(n)
  }
}

/// The coefficient that `answers` give for `digits` digits, `fraction` of them fraction digits.
/// Every answer must be drawn.
fn scripted<R: InlineStorage>(digits: u32, fraction: u32, answers: &[u32]) -> BigInt {
  let mut script = Script { answers, next: 0 };
  let coeff: R = generate(&mut script, digits, fraction);
  assert_eq!(script.next, answers.len(), "every answer is drawn");
  big(coeff)
}

/// Answers `below` along one path of choices, recording the bound of each choice, so that
/// `paths` can step to the next path.
pub(crate) struct Odometer<'p> {
  path: &'p mut Vec<(u32, u32)>,
  next: usize,
}

impl Source for Odometer<'_> {
  fn below(&mut self, n: u32) -> u32 {
    assert!((1..=512).contains(&n), "a choice among {n} values");
    let answer = match self.path.get_mut(self.next) {
      Some((answer, bound)) => {
        // The same answers lead to the same choices; a prefix records its bounds on the first
        // path.
        assert!(*bound == 0 || *bound == n);
        *bound = n;
        *answer
      }
      None => {
        self.path.push((0, n));
        0
      }
    };
    assert!(answer < n, "answer {answer} is not below {n}");
    self.next += 1;
    answer
  }
}

/// Calls `visit` with every path of choices that starts with the answers `prefix`, as
/// `(answer, bound)` pairs, and with what `draw` makes of it.
pub(crate) fn paths<T>(
  prefix: &[u32],
  mut draw: impl FnMut(&mut Odometer<'_>) -> T,
  mut visit: impl FnMut(&[(u32, u32)], T),
) {
  let mut path: Vec<(u32, u32)> = prefix.iter().map(|&answer| (answer, 0)).collect();
  loop {
    let mut source = Odometer {
      path: &mut path,
      next: 0,
    };
    let value = draw(&mut source);
    let drawn = source.next;
    assert_eq!(drawn, path.len(), "every recorded choice is drawn");
    visit(&path, value);
    // The last choice after the prefix that has another answer takes it, and the choices after
    // it are drawn again.
    loop {
      if path.len() <= prefix.len() {
        return;
      }
      let (answer, bound) = path.last_mut().expect("the path is longer than its prefix");
      if *answer + 1 < *bound {
        *answer += 1;
        break;
      }
      path.pop();
    }
  }
}

/// Calls `visit` with every path of choices, as `(answer, bound)` pairs, that starts with the
/// answers `prefix`, and with the coefficient that the path gives for `digits` digits, `fraction`
/// of them fraction digits.
fn leaves<R: InlineStorage>(
  digits: u32,
  fraction: u32,
  prefix: &[u32],
  visit: impl FnMut(&[(u32, u32)], R),
) {
  paths(prefix, |source| generate(source, digits, fraction), visit);
}

/// `coeff` as a big integer, read through the widest storage of its sign.
pub(crate) fn big<R: InlineStorage>(coeff: R) -> BigInt {
  if R::SIGNED {
    bigint::from_limbs(&coeff.convert::<i1024>(Token::new()).to_limbs(), true)
  } else {
    bigint::from_limbs(&coeff.convert::<u1024>(Token::new()).to_limbs(), false)
  }
}

/// The number of decimal digits of `|value|`, one for zero.
fn digits_of(value: &BigInt) -> u32 {
  value.magnitude().to_string().len() as u32
}

/// A decimal drawn from `source` by the generator.
fn draw<I, F, R>(source: &mut impl Source) -> Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  Decimal::from_coeff(R::from_twin(coefficient::<I, F, R>(source), Token::new()))
}

/// The magnitudes of each edge kind that applies to `digits` digits, `fraction` of them fraction
/// digits, in the order of the choice of kind: zero, one unit, one, the maximum, `10^k`,
/// `10^k - 1`, `5 * 10^k` and `15 * 10^k`, each with the values for every exponent.
fn edge_kinds(digits: u32, fraction: u32) -> Vec<Vec<BigInt>> {
  let pow10 = bigint::pow10;
  let mut kinds = vec![vec![BigInt::ZERO], vec![BigInt::from(1u8)]];
  if fraction < digits {
    kinds.push(vec![pow10(fraction)]);
  }
  kinds.push(vec![pow10(digits) - 1u8]);
  kinds.push((0..digits).map(pow10).collect());
  kinds.push((0..digits).map(|k| pow10(k) - 1u8).collect());
  kinds.push((0..digits).map(|k| pow10(k) * 5u8).collect());
  if digits >= 2 {
    kinds.push((0..digits - 1).map(|k| pow10(k) * 15u8).collect());
  }
  kinds
}

/// Checks the values drawn for `Decimal<I, F, R>`: each is in range and a valid coefficient,
/// every number of digits from one to `Integral + Fraction` occurs, negative values occur exactly
/// for a signed storage, and every kind of edge value occurs, with every exponent for up to nine
/// digits. Their number is [`samples`] for the digits of the type.
pub(crate) fn check_values<I, F, R>(
  name: &str,
  values: &[Decimal<I, F, R>],
  repr: fn(Decimal<I, F, R>) -> R,
  from_repr: fn(R) -> Option<Decimal<I, F, R>>,
) where
  R: InlineStorage,
  (I, F): Layout<R>,
{
  let digits = <(I, F) as LayoutDigits<R>>::DIGITS;
  let fraction = <(I, F) as LayoutDigits<R>>::FRACTION;
  assert_eq!(values.len(), samples(digits), "{name}");
  let limit = bigint::pow10(digits);
  let mut lengths = vec![0usize; digits as usize + 1];
  let mut seen = BTreeSet::new();
  let (mut negative, mut positive) = (false, false);
  for &value in values {
    let stored = repr(value);
    let coeff = big(stored);
    assert!(
      coeff.magnitude() < limit.magnitude(),
      "{name}: {value:?} is out of range"
    );
    assert_eq!(from_repr(stored), Some(value), "{name}");
    negative |= coeff.sign() == Sign::Minus;
    positive |= coeff.sign() == Sign::Plus;
    lengths[digits_of(&coeff) as usize] += 1;
    seen.insert(coeff);
  }
  assert!(
    lengths[1..].iter().all(|&count| count > 0),
    "{name}: values by number of digits {lengths:?}"
  );
  assert!(positive, "{name}: no positive value");
  assert_eq!(negative, R::SIGNED, "{name}: negative values");
  let occurs = |magnitude: &BigInt| seen.contains(magnitude) || seen.contains(&-magnitude);
  for (kind, magnitudes) in edge_kinds(digits, fraction).iter().enumerate() {
    if digits <= 9 {
      for magnitude in magnitudes {
        assert!(occurs(magnitude), "{name}: edge kind {kind}, {magnitude}");
      }
    } else {
      assert!(magnitudes.iter().any(occurs), "{name}: edge kind {kind}");
    }
  }
}

/// The candidates for `value` from their definition: zero, then `|value|` if `value` is negative,
/// then `value` truncated toward zero to `1, 2, ..., d - 1` of its `d` digits.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
pub(crate) fn candidates(value: &BigInt) -> Vec<BigInt> {
  if value.sign() == Sign::NoSign {
    return Vec::new();
  }
  let mut candidates = vec![BigInt::ZERO];
  if value.sign() == Sign::Minus {
    candidates.push(-value);
  }
  let digits = digits_of(value);
  candidates.extend((1..digits).rev().map(|k| value / bigint::pow10(k)));
  candidates
}

/// `(nonzero, negative, digits)`, by which every candidate is simpler than its value.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
pub(crate) fn simplicity(value: &BigInt) -> (bool, bool, u32) {
  (
    value.sign() != Sign::NoSign,
    value.sign() == Sign::Minus,
    digits_of(value),
  )
}

/// The most choices among two or more values on any path for `digits` digits: the branch, the
/// number of digits, the digits, whether to zero trailing digits, how many, and the sign of a
/// signed storage. For a type of at most 256 digits, that is the number of bytes that `arbitrary`
/// reads at most; above, the two choices among the digits take a byte more each.
fn longest_path(digits: u32, signed: bool) -> usize {
  let several = usize::from(digits >= 2);
  1 + several + digits as usize + 1 + several + usize::from(signed)
}

/// Visits every path through the edge branch. Each gives a value of the kind it chose, the kinds
/// that apply are equally likely, and so are the magnitudes of a kind; every edge value, with
/// either sign for a signed storage, is reached. Returns the most choices among two or more
/// values on a path.
fn check_edges<R: InlineStorage>(digits: u32, fraction: u32) -> usize {
  let kinds = edge_kinds(digits, fraction);
  // A multiple of the product of the bounds on every path after the branch: the kind, an
  // exponent below `digits` or `digits - 1`, and a sign.
  let scale = kinds.len() as u128 * u128::from(digits) * u128::from(digits.max(2) - 1) * 2;
  let mut reached = vec![BTreeSet::new(); kinds.len()];
  let mut mass: Vec<BTreeMap<BigInt, u128>> = vec![BTreeMap::new(); kinds.len()];
  let mut longest = 0;
  leaves::<R>(digits, fraction, &[0], |path, coeff| {
    let (kind, count) = path[1];
    assert_eq!(count as usize, kinds.len(), "the kinds that apply");
    let value = big(coeff);
    let magnitude = BigInt::from(value.magnitude().clone());
    assert!(
      kinds[kind as usize].contains(&magnitude),
      "kind {kind} gave {value}"
    );
    let product: u128 = path[1..]
      .iter()
      .map(|&(_, bound)| u128::from(bound))
      .product();
    assert_eq!(scale % product, 0);
    *mass[kind as usize].entry(magnitude).or_default() += scale / product;
    reached[kind as usize].insert(value);
    longest = longest.max(path.iter().filter(|&&(_, bound)| bound >= 2).count());
  });
  for (kind, magnitudes) in kinds.iter().enumerate() {
    let mut expected = BTreeSet::new();
    for magnitude in magnitudes {
      if R::SIGNED && magnitude.sign() != Sign::NoSign {
        expected.insert(-magnitude);
      }
      expected.insert(magnitude.clone());
    }
    assert_eq!(reached[kind], expected, "kind {kind}");
    let per_magnitude = scale / kinds.len() as u128 / mass[kind].len() as u128;
    assert!(
      mass[kind].values().all(|&each| each == per_magnitude),
      "kind {kind} is chosen with probability 1/{}, its magnitudes uniformly: {:?}",
      kinds.len(),
      mass[kind]
    );
  }
  longest
}

fn gcd(a: u128, b: u128) -> u128 {
  if b == 0 { a } else { gcd(b, a % b) }
}

/// Visits every path through the digit-wise branch, for up to four digits, and checks the
/// probability of each value given the branch against the design: the number of digits `d` is
/// uniform in `1..=digits`, the magnitude uniform among the numbers of `d` digits, then with
/// probability 1/4 its last `t` digits are zeroed for `t` uniform in `0..d`, and a nonzero value
/// takes either sign for a signed storage. Every value in range is reached. Returns the most
/// choices among two or more values on a path.
fn check_digit_wise<R: InlineStorage>(digits: u32, fraction: u32) -> usize {
  // A multiple of the product of the bounds on every path after the branch: the number of digits,
  // the first digit among 9 or 10, the other digits, whether to zero trailing digits, how many,
  // and the sign.
  let lcm = (1..=u128::from(digits)).fold(1, |lcm, d| lcm / gcd(lcm, d) * d);
  let scale = u128::from(digits) * 90 * 10u128.pow(digits - 1) * 4 * lcm * 2;
  let mut mass: BTreeMap<BigInt, u128> = BTreeMap::new();
  let mut longest = 0;
  leaves::<R>(digits, fraction, &[1], |path, coeff| {
    let product: u128 = path[1..]
      .iter()
      .map(|&(_, bound)| u128::from(bound))
      .product();
    assert_eq!(scale % product, 0);
    *mass.entry(big(coeff)).or_default() += scale / product;
    longest = longest.max(path.iter().filter(|&&(_, bound)| bound >= 2).count());
  });
  assert_eq!(mass.values().sum::<u128>(), scale);
  let max = 10i128.pow(digits) - 1;
  let min = if R::SIGNED { -max } else { 0 };
  assert_eq!(mass.len() as i128, max - min + 1, "every value in range");
  for (value, &got) in &mass {
    let magnitude = u128::try_from(value.magnitude()).expect("at most four digits");
    let d = digits_of(value);
    let numbers = if d == 1 { 10 } else { 9 * 10u128.pow(d - 1) };
    // P = (1/digits) (1/numbers) (3/4 + 1/(4d) * the sum of 10^t over `t < d` with 10^t | m): an
    // untouched number, or one of the 10^t numbers whose last `t` digits were zeroed to `m`.
    let zeroed: u128 = (0..d)
      .map(|t| 10u128.pow(t))
      .filter(|&power| magnitude % power == 0)
      .sum();
    let numerator = 3 * u128::from(d) + zeroed;
    let mut denominator = u128::from(digits) * numbers * 4 * u128::from(d);
    if R::SIGNED && magnitude != 0 {
      denominator *= 2;
    }
    assert_eq!(
      got * denominator,
      numerator * scale,
      "the probability of {value} with {digits} digits"
    );
  }
  longest
}

#[test]
fn every_edge_path_gives_an_edge_value_of_its_kind() {
  let edges = [
    check_edges::<i8>(1, 0),
    check_edges::<i8>(1, 1),
    check_edges::<i8>(2, 0),
    check_edges::<i8>(2, 1),
    check_edges::<i8>(2, 2),
    check_edges::<u8>(1, 0),
    check_edges::<u8>(2, 2),
    check_edges::<i64>(18, 8),
    check_edges::<u64>(19, 9),
    check_edges::<u64>(19, 19),
    check_edges::<i128>(38, 0),
    check_edges::<u128>(38, 38),
    check_edges::<i256>(76, 38),
    check_edges::<u256>(77, 18),
    check_edges::<i512>(153, 153),
    check_edges::<u512>(154, 0),
    check_edges::<i1024>(307, 307),
    check_edges::<u1024>(308, 0),
  ];
  // The branch, the kind, an exponent and a sign at most: never the longest path.
  assert!(edges.iter().all(|&longest| longest <= 4));
}

#[test]
fn digit_wise_paths_have_the_designed_distribution() {
  for (digits, fraction) in [(1, 0), (1, 1), (2, 1), (2, 2), (3, 0), (4, 2)] {
    assert_eq!(
      check_digit_wise::<i16>(digits, fraction),
      longest_path(digits, true)
    );
    assert_eq!(
      check_digit_wise::<u16>(digits, fraction),
      longest_path(digits, false)
    );
  }
}

/// The longest paths of the widest types: all the digits, nines, then whether to zero trailing
/// digits, none of them, and a sign for a signed storage.
#[test]
fn widest_longest_paths() {
  let nines = |digits: u32, signed: bool| {
    let mut answers = vec![1, digits - 1, 8];
    answers.extend(core::iter::repeat_n(9, digits as usize - 1));
    answers.extend([0, 0]);
    if signed {
      answers.push(1);
    }
    assert_eq!(answers.len(), longest_path(digits, signed));
    answers
  };
  let max = |digits| bigint::pow10(digits) - 1u8;
  assert_eq!(scripted::<u512>(154, 0, &nines(154, false)), max(154));
  assert_eq!(scripted::<i512>(153, 9, &nines(153, true)), -max(153));
  assert_eq!(scripted::<u256>(77, 77, &nines(77, false)), max(77));
  assert_eq!(scripted::<i256>(76, 0, &nines(76, true)), -max(76));
  assert_eq!(scripted::<u1024>(308, 0, &nines(308, false)), max(308));
  assert_eq!(scripted::<i1024>(307, 307, &nines(307, true)), -max(307));
}

/// Every number of digits of the widest types is drawn, from one to all of them: the digit-wise
/// branch, a length chosen among more than 256, a first digit `1` and then zeros, no zeroing, and
/// the plus sign of a signed storage.
#[test]
fn every_length_of_the_widest_types() {
  for (digits, fraction, signed) in [(308, 0, false), (307, 307, true)] {
    for len in 1..=digits {
      // The first digit is one of `1..=9` for several digits, and of `0..=9` for one.
      let mut answers = vec![1, len - 1, u32::from(len == 1)];
      answers.extend(core::iter::repeat_n(0, len as usize - 1));
      answers.push(1);
      if signed {
        answers.push(0);
      }
      let coeff = if signed {
        scripted::<i1024>(digits, fraction, &answers)
      } else {
        scripted::<u1024>(digits, fraction, &answers)
      };
      assert_eq!(coeff, bigint::pow10(len - 1), "{len} of {digits} digits");
    }
  }
}

/// Trailing zeros keep the first digit, and with it the number of digits.
#[test]
fn trailing_zeros_keep_the_number_of_digits() {
  let mut answers = vec![1, 153, 0];
  answers.extend(core::iter::repeat_n(9, 153));
  answers.extend([0, 153]);
  assert_eq!(scripted::<u512>(154, 0, &answers), bigint::pow10(153));

  // At 308 digits, the number of zeros is a choice among more than 256.
  let mut answers = vec![1, 307, 0];
  answers.extend(core::iter::repeat_n(9, 307));
  answers.extend([0, 307]);
  assert_eq!(scripted::<u1024>(308, 0, &answers), bigint::pow10(307));

  let mut answers = vec![1, 17, 4];
  answers.extend(core::iter::repeat_n(3, 17));
  answers.extend([0, 5, 1]);
  assert_eq!(
    scripted::<i64>(18, 8, &answers),
    BigInt::from(-533_333_333_333_300_000i64)
  );

  // Any answer but 0 leaves the digits as drawn.
  let mut answers = vec![1, 17, 4];
  answers.extend(core::iter::repeat_n(3, 17));
  answers.extend([3, 0]);
  assert_eq!(
    scripted::<i64>(18, 8, &answers),
    BigInt::from(533_333_333_333_333_333i64)
  );
}

macro_rules! check_draws {
  ($t:ty) => {{
    let mut source = SplitMix(0x5eed_0001);
    let values: Vec<$t> = (0..samples(<$t>::DIGITS))
      .map(|_| draw(&mut source))
      .collect();
    check_values(stringify!($t), &values, <$t>::into_repr, <$t>::from_repr);
  }};
}

#[test]
fn drawn_values_cover_digits_signs_and_edges() {
  for_each_type!(check_draws);
}

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
fn check_chain<I, F, R>(coeff: R, repr: fn(Decimal<I, F, R>) -> R)
where
  R: InlineStorage,
{
  let value = big(coeff);
  let chain = Chain::<I, F, R, R>::new(coeff);
  let indexed: Vec<BigInt> = (0..).map_while(|index| chain.get(index)).map(big).collect();
  assert_eq!(indexed, candidates(&value), "the candidates for {value}");
  let iterated: Vec<BigInt> = chain.map(|candidate| big(repr(candidate))).collect();
  assert_eq!(iterated, indexed);
  assert!(indexed.len() <= digits_of(&value) as usize + 1);
  for candidate in &indexed {
    assert!(
      simplicity(candidate) < simplicity(&value),
      "{candidate} is not simpler than {value}"
    );
  }
  assert_eq!(
    indexed.iter().collect::<BTreeSet<_>>().len(),
    indexed.len(),
    "the candidates for {value} are distinct"
  );
}

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
macro_rules! check_chains {
  ($t:ty) => {{
    let mut source = SplitMix(0x5eed_0002);
    for _ in 0..SAMPLES {
      let value: $t = draw(&mut source);
      check_chain(value.into_repr(), <$t>::into_repr);
    }
    check_chain(<$t>::ZERO.into_repr(), <$t>::into_repr);
    check_chain(<$t>::MAX.into_repr(), <$t>::into_repr);
    check_chain(<$t>::MIN.into_repr(), <$t>::into_repr);
  }};
}

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
#[test]
fn chains_hold_simpler_candidates_in_order() {
  for_each_type!(check_chains);
}

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
#[test]
fn chain_examples() {
  use typenum::{U0, U18};

  let chain = |coeff: i64| -> Vec<i64> {
    let chain = Chain::<U18, U0, i64, i64>::new(coeff);
    (0..).map_while(|index| chain.get(index)).collect()
  };
  assert_eq!(chain(-123), [0, 123, -1, -12]);
  assert_eq!(
    chain(123_456_789),
    [0, 1, 12, 123, 1_234, 12_345, 123_456, 1_234_567, 12_345_678]
  );
  assert_eq!(chain(-90), [0, 90, -9]);
  assert_eq!(chain(7), [0]);
  assert_eq!(chain(-7), [0, 7]);
  assert!(chain(0).is_empty());
}

/// `MODES` lists every mode once, `Down` first; a new variant fails to compile here.
#[test]
fn modes_list_every_mode_down_first() {
  let position = |mode| match mode {
    RoundingMode::Down => 0,
    RoundingMode::Up => 1,
    RoundingMode::Ceiling => 2,
    RoundingMode::Floor => 3,
    RoundingMode::HalfUp => 4,
    RoundingMode::HalfDown => 5,
    RoundingMode::HalfEven => 6,
    RoundingMode::Up05 => 7,
  };
  for (index, &mode) in MODES.iter().enumerate() {
    assert_eq!(position(mode), index, "{mode:?}");
  }
  assert_eq!(MODES[0], RoundingMode::Down);
}

#[cfg(any(feature = "arbitrary", feature = "quickcheck"))]
#[test]
fn a_mode_is_one_choice_among_eight() {
  for (index, &mode) in MODES.iter().enumerate() {
    let mut script = Script {
      answers: &[index as u32],
      next: 0,
    };
    assert_eq!(super::mode(&mut script), mode);
    assert_eq!(script.next, 1);
  }
}

/// Checks canonical high-bit invariant and structured boundary coverage across drawn
/// `FixedBytes` / `FixedHash` values.
pub(crate) fn check_bytes_values<T: FixedByteSeq>(name: &str, values: &[T]) {
  assert!(!values.is_empty(), "{name}");
  let bits = T::BITS;
  let byte_len = T::BYTES;
  let zero = T::zero();
  let all_ones = !T::zero();
  let alt55 = T::try_from_slice(&masked_repeat(bits, 0x55)).unwrap();
  let altaa = T::try_from_slice(&masked_repeat(bits, 0xaa)).unwrap();

  let mut saw_zero = false;
  let mut saw_all_ones = false;
  let mut saw_single_bit = false;
  let mut saw_alt55 = false;
  let mut saw_altaa = false;
  let mut saw_leading_zero_byte = false;
  let mut saw_trailing_zero_byte = false;
  let mut saw_general = false;

  let mut buf = vec![0u8; byte_len];
  for value in values {
    value.copy_be_bytes_to(&mut buf);
    // Canonical invariant: round-tripping through `try_from_slice` succeeds identically and
    // unused top bits above `BITS` are zero.
    assert_eq!(
      T::try_from_slice(&buf).as_ref(),
      Ok(value),
      "{name}: non-canonical bytes {buf:?}"
    );
    if let Some(&first) = buf.first() {
      let rem = bits % 8;
      if rem != 0 {
        assert_eq!(first >> rem, 0, "{name}: high bits set in {first:#04x}");
      }
    }
    saw_zero |= *value == zero;
    saw_all_ones |= *value == all_ones;
    saw_single_bit |= value.count_ones() == 1;
    saw_alt55 |= *value == alt55;
    saw_altaa |= *value == altaa;
    if byte_len >= 2 && !value.is_zero() {
      saw_leading_zero_byte |= buf[0] == 0;
      saw_trailing_zero_byte |= buf[byte_len - 1] == 0;
      saw_general |= buf[0] != 0
        && buf[byte_len - 1] != 0
        && *value != all_ones
        && *value != alt55
        && *value != altaa
        && value.count_ones() > 1;
    }
  }

  assert!(saw_zero, "{name}: missing ZERO");
  if bits > 0 {
    assert!(saw_all_ones, "{name}: missing !ZERO");
    assert!(saw_single_bit, "{name}: missing single-bit value");
    assert!(saw_alt55, "{name}: missing 0x55.. pattern");
    assert!(saw_altaa, "{name}: missing 0xaa.. pattern");
  }
  if byte_len >= 2 {
    assert!(saw_leading_zero_byte, "{name}: missing leading-zero-byte");
    assert!(saw_trailing_zero_byte, "{name}: missing trailing-zero-byte");
    assert!(saw_general, "{name}: missing uniform values");
  }
}

/// Builds `[byte; ceil(bits / 8)]` with unused bits above `bits` masked to `0`.
pub(crate) fn masked_repeat(bits: u32, byte: u8) -> Vec<u8> {
  let len = byte_count(bits);
  let mut out = vec![byte; len];
  if let Some(first) = out.first_mut() {
    let rem = bits % 8;
    if rem != 0 {
      *first &= (1u8 << rem) - 1;
    }
  }
  out
}

/// Reference shrinking candidates of a canonical big-endian byte vector for `bits` active bits.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
pub(crate) fn bytes_candidates(bytes: &[u8]) -> Vec<Vec<u8>> {
  let Some(last_nz) = bytes.iter().rposition(|&b| b != 0) else {
    return Vec::new();
  };
  let mut out = vec![vec![0u8; bytes.len()]];
  for i in 0..last_nz {
    if bytes[i] != 0 {
      let mut cand = vec![0u8; bytes.len()];
      cand[..=i].copy_from_slice(&bytes[..=i]);
      out.push(cand);
    }
  }
  let last_byte = bytes[last_nz];
  let ones = last_byte.count_ones() as usize;
  for keep_ones in 1..ones {
    let mut rem = last_byte;
    let mut kept = 0u8;
    for _ in 0..keep_ones {
      let bit = 0x80u8 >> rem.leading_zeros();
      kept |= bit;
      rem &= !bit;
    }
    let mut cand = bytes.to_vec();
    cand[last_nz] = kept;
    out.push(cand);
  }
  out
}

/// Simplicity measure `(nonzero, last_nz, popcount(bytes[last_nz]))` strictly decreasing on shrink.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
pub(crate) fn bytes_simplicity(bytes: &[u8]) -> (bool, usize, u32) {
  match bytes.iter().rposition(|&b| b != 0) {
    None => (false, 0, 0),
    Some(last_nz) => (true, last_nz, bytes[last_nz].count_ones()),
  }
}

fn draw_bytes<B: FitsBytes<R>, R: BytesRepr>(source: &mut impl Source) -> FixedBytes<B, R> {
  FixedBytes::wrap(R::from_inline(&bytes::<B, R>(source), Token::new()))
}

#[test]
fn bytes_generator_covers_boundaries_and_invariants() {
  use typenum::{U0, U1, U7, U12};

  macro_rules! check {
    ($t:ty) => {{
      let mut source = SplitMix(0x5eed_b701);
      let values: Vec<$t> = (0..SAMPLES)
        .map(|_| draw_bytes::<<$t as FixedByteSeq>::Bits, <$t as FixedByteSeq>::Repr>(&mut source))
        .collect();
      check_bytes_values(stringify!($t), &values);
    }};
  }

  check!(FixedBytes<U0>);
  check!(FixedBytes<U1>);
  check!(FixedBytes<U7>);
  check!(B8);
  check!(FixedBytes<U12>);
  check!(B32);
  check!(B160);
  check!(B256);
  check!(B520);
  check!(B2048);

  // Also verify `FixedHash` widths directly via `bytes_generate`.
  let mut source = SplitMix(0x5eed_b702);
  let hashes: Vec<H20> = (0..SAMPLES)
    .map(|_| {
      FixedHash::from_fixed_bytes(draw_bytes::<
        <H20 as FixedByteSeq>::Bits,
        <H20 as FixedByteSeq>::Repr,
      >(&mut source))
    })
    .collect();
  check_bytes_values("H20", &hashes);
  let hashes1: Vec<H1> = (0..SAMPLES)
    .map(|_| {
      FixedHash::from_fixed_bytes(draw_bytes::<
        <H1 as FixedByteSeq>::Bits,
        <H1 as FixedByteSeq>::Repr,
      >(&mut source))
    })
    .collect();
  check_bytes_values("H1", &hashes1);
  let hashes160: Vec<H160> = (0..SAMPLES)
    .map(|_| {
      FixedHash::from_fixed_bytes(draw_bytes::<
        <H160 as FixedByteSeq>::Bits,
        <H160 as FixedByteSeq>::Repr,
      >(&mut source))
    })
    .collect();
  check_bytes_values("H160", &hashes160);
  let hashes256: Vec<H256> = (0..SAMPLES)
    .map(|_| {
      FixedHash::from_fixed_bytes(draw_bytes::<
        <H256 as FixedByteSeq>::Bits,
        <H256 as FixedByteSeq>::Repr,
      >(&mut source))
    })
    .collect();
  check_bytes_values("H256", &hashes256);
}

#[test]
fn bytes_scripted_edge_paths() {
  use typenum::U20;

  // `U20`: 3 bytes, 7 edge kinds (`Zero`, `AllOnes`, `SingleBit`, `Alt55`, `AltAa`,
  // `LeadingZeroBytes`, `TrailingZeroBytes`).
  let run = |answers: &[u32]| -> [u8; 3] {
    let mut script = Script { answers, next: 0 };
    let val = draw_bytes::<U20, u32>(&mut script);
    assert_eq!(script.next, answers.len());
    val.to_be_bytes()
  };

  assert_eq!(run(&[0, 0]), [0x00, 0x00, 0x00]);
  assert_eq!(run(&[0, 1]), [0x0f, 0xff, 0xff]);
  assert_eq!(run(&[0, 2, 19]), [0x08, 0x00, 0x00]);
  assert_eq!(run(&[0, 2, 0]), [0x00, 0x00, 0x01]);
  assert_eq!(run(&[0, 3]), [0x05, 0x55, 0x55]);
  assert_eq!(run(&[0, 4]), [0x0a, 0xaa, 0xaa]);
  // LeadingZeroBytes: `zeros = 1 + 0 = 1`, byte[1] = 1 + 0x41 = 0x42, byte[2] = 0x99.
  assert_eq!(run(&[0, 5, 0, 0x41, 0x99]), [0x00, 0x42, 0x99]);
  // TrailingZeroBytes: `zeros = 1 + 1 = 2`, `keep = 1`, rem = 4 -> byte[0] = 1 + 9 = 10 = 0x0a.
  assert_eq!(run(&[0, 6, 1, 9]), [0x0a, 0x00, 0x00]);
  // Uniform branch (`below(8) == 1`): byte[0] masked to 4 bits (`0xff -> 0x0f`).
  assert_eq!(run(&[1, 0xff, 0x12, 0x34]), [0x0f, 0x12, 0x34]);
}

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
#[test]
fn bytes_shrink_candidates_are_strictly_simpler_and_match_reference() {
  use typenum::{U0, U1, U12, U20, U256};

  fn check_one<B: FitsBytes<R>, R: BytesRepr>(value: &FixedBytes<B, R>) {
    let mut raw = vec![0u8; FixedBytes::<B, R>::BYTES];
    value.copy_be_bytes_to(&mut raw);
    let expected = bytes_candidates(&raw);
    let actual: Vec<Vec<u8>> = (0..)
      .map_while(|i| bytes_shrink_candidate(value.repr.inline(Token::new()), B::U32, i))
      .map(|inline| {
        let fb = FixedBytes::<B, R>::wrap(R::from_inline(&inline, Token::new()));
        let mut buf = vec![0u8; FixedBytes::<B, R>::BYTES];
        fb.copy_be_bytes_to(&mut buf);
        buf
      })
      .collect();
    assert_eq!(actual, expected, "{value}");
    let orig = bytes_simplicity(&raw);
    let mut prev = None;
    for cand in &actual {
      let s = bytes_simplicity(cand);
      assert!(s < orig, "{cand:?} not simpler than {raw:?}");
      if let Some(p) = prev {
        assert!(p < s, "candidates not strictly ordered");
      }
      prev = Some(s);
    }
  }

  check_one(&FixedBytes::<U0>::ZERO);
  check_one(&FixedBytes::<U1>::ZERO);
  check_one(&FixedBytes::<U1>::try_from_slice(&[1]).unwrap());
  check_one(&FixedBytes::<U12>::try_from_slice(&[0x0f, 0xf3]).unwrap());
  check_one(&FixedBytes::<U20>::try_from_slice(&[0x00, 0x56, 0x00]).unwrap());
  check_one(&B32::from_be_bytes([0x00, 0x12, 0x00, 0x56]));
  check_one(&B256::repeat_byte(0xff));

  let mut source = SplitMix(0x5eed_b703);
  for _ in 0..256 {
    let v = draw_bytes::<U256, [u64; 4]>(&mut source);
    check_one(&v);
  }
}
