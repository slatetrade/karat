//! `Pow<u32>` for [`Rounded`]: the exact power, rounded once by the maths functions.

use ::num_traits::Pow;

use crate::{
  Decimal, DecimalMaths, Rounded, RoundingPolicy, Scaled,
  decimal::{decimal_fraction_scale, overflow},
  layout::{Layout, Storage, Token},
};

/// The exact power of `base` by `exp`, rounded once under `P::MODE`. Panics where it is outside the
/// range of the type, as the operators of [`Rounded`] do.
#[inline]
#[track_caller]
fn rounded_power<D, P>(base: &D, exp: u32) -> D
where
  D: DecimalMaths,
  P: RoundingPolicy,
{
  match DecimalMaths::try_powu(base, u64::from(exp), P::MODE) {
    Ok(power) => power,
    Err(_) => overflow::mul(),
  }
}

/// The scale of the power of a value with the scale `scale` by `exp`: scale 0 for one, the scale of
/// the value for the value itself, and the fraction digits of the decimal for a rounded power.
#[inline]
fn power_scale<I, F, R>(scale: u16, exp: u32) -> u16
where
  (I, F): Layout<R>,
{
  match exp {
    0 => 0,
    1 => scale,
    _ => decimal_fraction_scale::<I, F, R>(),
  }
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "maths", feature = "num-traits"))))]
impl<I, F, R, P> Pow<u32> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: DecimalMaths,
  P: RoundingPolicy,
{
  type Output = Self;

  /// Raises `self` to the power `rhs`: the exact power, rounded once under `P::MODE`, as
  /// [`try_powu`](Rounded::try_powu) gives it. The power with the exponent zero is one, `0^0` too.
  ///
  /// # Panics
  ///
  /// Panics if the rounded power is outside the range of the type, in every build, as one is where
  /// the type has no integral digits. [`checked_powu`](Rounded::checked_powu) returns `None`
  /// instead.
  #[inline]
  #[track_caller]
  fn pow(mut self, rhs: u32) -> Self {
    let power = rounded_power::<_, P>(&self.as_inner().to_inline(), rhs);
    self.as_inner_mut().repr.set_twin(power.repr, Token::new());
    self
  }
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "maths", feature = "num-traits"))))]
impl<I, F, R, P> Pow<u32> for &Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: DecimalMaths,
  P: RoundingPolicy,
{
  type Output = Rounded<Decimal<I, F, R>, P>;

  /// Raises `self` to the power `rhs`: the exact power, rounded once under `P::MODE`, as
  /// [`try_powu`](Rounded::try_powu) gives it. The power with the exponent zero is one, `0^0` too.
  ///
  /// # Panics
  ///
  /// Panics if the rounded power is outside the range of the type, in every build, as one is where
  /// the type has no integral digits. [`checked_powu`](Rounded::checked_powu) returns `None`
  /// instead.
  #[inline]
  #[track_caller]
  fn pow(self, rhs: u32) -> Self::Output {
    let power = rounded_power::<_, P>(&self.as_inner().to_inline(), rhs);
    Rounded::new(Decimal::from_inline(power))
  }
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "maths", feature = "num-traits"))))]
impl<I, F, R, P> Pow<u32> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R::Inline>: DecimalMaths,
  P: RoundingPolicy,
{
  type Output = Self;

  /// Raises `self` to the power `rhs`: the exact power, rounded once under `P::MODE`. The power
  /// takes the fraction digits of the decimal as its scale, but for the exponent one, which keeps
  /// the value and its scale, and the exponent zero, whose power is one with scale 0, `0^0` too.
  /// [`try_powu`](Rounded::try_powu) gives these two the fraction digits of the decimal as well.
  ///
  /// # Panics
  ///
  /// Panics if the rounded power is outside the range of the decimal, in every build, as one is
  /// where the decimal has no integral digits. [`checked_powu`](Rounded::checked_powu) returns
  /// `None` instead.
  #[inline]
  #[track_caller]
  fn pow(mut self, rhs: u32) -> Self {
    let power = rounded_power::<_, P>(&self.as_inner().value().to_inline(), rhs);
    let scale = power_scale::<I, F, R>(self.as_inner().scale(), rhs);
    self
      .as_inner_mut()
      .value_mut()
      .repr
      .set_twin(power.repr, Token::new());
    self.as_inner_mut().set_scale(scale);
    self
  }
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "maths", feature = "num-traits"))))]
impl<I, F, R, P> Pow<u32> for &Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R::Inline>: DecimalMaths,
  P: RoundingPolicy,
{
  type Output = Rounded<Scaled<Decimal<I, F, R>>, P>;

  /// Raises `self` to the power `rhs`: the exact power, rounded once under `P::MODE`. The power
  /// takes the fraction digits of the decimal as its scale, but for the exponent one, which keeps
  /// the value and its scale, and the exponent zero, whose power is one with scale 0, `0^0` too.
  /// [`try_powu`](Rounded::try_powu) gives these two the fraction digits of the decimal as well.
  ///
  /// # Panics
  ///
  /// Panics if the rounded power is outside the range of the decimal, in every build, as one is
  /// where the decimal has no integral digits. [`checked_powu`](Rounded::checked_powu) returns
  /// `None` instead.
  #[inline]
  #[track_caller]
  fn pow(self, rhs: u32) -> Self::Output {
    let power = rounded_power::<_, P>(&self.as_inner().value().to_inline(), rhs);
    let scale = power_scale::<I, F, R>(self.as_inner().scale(), rhs);
    Rounded::new(Scaled::new(Decimal::from_inline(power), scale))
  }
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "maths", feature = "num-traits"))))]
impl<D, P> Pow<&u32> for Rounded<D, P>
where
  Self: Pow<u32, Output = Self>,
{
  type Output = Self;

  /// Raises `self` to the power `rhs`, as the power by a value does.
  ///
  /// # Panics
  ///
  /// Panics where the power by a value does: if the rounded power is outside the range of the type.
  #[inline]
  #[track_caller]
  fn pow(self, rhs: &u32) -> Self {
    Pow::pow(self, *rhs)
  }
}

#[cfg_attr(docsrs, doc(cfg(all(feature = "maths", feature = "num-traits"))))]
impl<D, P> Pow<&u32> for &Rounded<D, P>
where
  Self: Pow<u32, Output = Rounded<D, P>>,
{
  type Output = Rounded<D, P>;

  /// Raises `self` to the power `rhs`, as the power by a value does.
  ///
  /// # Panics
  ///
  /// Panics where the power by a value does: if the rounded power is outside the range of the type.
  #[inline]
  #[track_caller]
  fn pow(self, rhs: &u32) -> Self::Output {
    Pow::pow(self, *rhs)
  }
}
