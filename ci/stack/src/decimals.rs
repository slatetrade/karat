//! The probes of `Decimal` over every signed storage from 64 to 1024 bits: inline storages from
//! `i64` to `i1024` in the inline build, and `Box` storages from 192 to 1024 bits in the heap
//! build.

#[cfg(not(feature = "alloc"))]
mod inline {
  use core::fmt;

  use karat::{
    ConvertError, Decimal, DivideError, RoundingMode, i192, i256, i320, i384, i448, i512, i576,
    i640, i704, i768, i832, i896, i960, i1024,
    typenum::{
      U0, U1, U2, U9, U10, U18, U19, U20, U29, U39, U48, U49, U58, U67, U68, U77, U78, U87, U96,
      U97, U106, U116, U125, U126, U135, U144, U145, U155, U174, U193, U212, U232, U251, U270,
      U288, U289,
    },
  };

  /// The probes of one signed storage width, each type checked by its result annotation.
  macro_rules! storages {
    ($($bits:literal: $s:ty; $i:ty, $i1:ty, $i2:ty, $iq:ty;)+) => {$(
      probe!("decimal", "inherent", "add", $bits, l 1, p 1;
        fn(a: &Decimal<$i, U18, $s>, b: &Decimal<$i, U18, $s>) a.checked_add(b));
      probe!("decimal", "inherent", "parse", $bits, l 1, p 1;
        fn(text: &str) Decimal::<$i, U18, $s>::parse(text));
      probe!("decimal", "inherent", "to_f64", $bits, l 1, p 1;
        fn(a: &Decimal<$i, U18, $s>) a.to_f64());
      probe!("decimal", "inherent", "widening_mul", $bits, l 1, p 1;
        fn(a: &Decimal<$i1, U9>, b: &Decimal<$i2, U9>) {
          let product: Decimal<$i, U18, $s> = a.widening_mul(b);
          product
        });
      probe!("decimal", "inherent", "div_round", $bits, l 1, p 1;
        fn(a: &Decimal<$iq, U18, $s>, b: &Decimal<U1, U1>, mode: RoundingMode) {
          let quotient: Result<Decimal<$iq, U18, $s>, DivideError> = a.div_round(b, mode);
          quotient
        });
      probe!("decimal", "inherent", "round_to", $bits, l 1, p 1;
        fn(a: Decimal<$i, U18, $s>, mode: RoundingMode) {
          let rounded: Result<Decimal<$i, U2, $s>, ConvertError> = a.round_to(mode);
          rounded
        });
      probe!("decimal", "operators", "display", $bits, l 0, p 0;
        fn(a: &Decimal<$i, U18, $s>, f: &mut fmt::Formatter<'_>) fmt::Display::fmt(a, f));
    )+};
  }

  // Square root scales the coefficient to twice its width. A rational exponent can take the
  // integer root of the unscaled numerator.
  probe!("decimal", "inherent", "sqrt", 1024, l 1, p 1;
    fn(a: &Decimal<U289, U18, i1024>, mode: RoundingMode) a.try_sqrt(mode));
  probe!("decimal", "inherent", "powd", 1024, l 1, p 1;
    fn(a: &Decimal<U289, U18, i1024>, e: &Decimal<U1, U1>, mode: RoundingMode) a.try_powd(e, mode));

  storages! {
    64: i64; U0, U0, U0, U0;
    128: i128; U20, U10, U10, U20;
    192: i192; U39, U20, U19, U39;
    256: i256; U58, U29, U29, U58;
    320: i320; U78, U39, U39, U78;
    384: i384; U97, U49, U48, U97;
    448: i448; U116, U58, U58, U116;
    512: i512; U135, U68, U67, U135;
    576: i576; U155, U78, U77, U155;
    640: i640; U174, U87, U87, U174;
    704: i704; U193, U97, U96, U193;
    768: i768; U212, U106, U106, U212;
    832: i832; U232, U116, U116, U232;
    896: i896; U251, U126, U125, U251;
    960: i960; U270, U135, U135, U270;
    1024: i1024; U289, U145, U144, U288;
  }
}

#[cfg(feature = "alloc")]
mod heap {
  use core::{fmt, str::FromStr};
  use std::boxed::Box;

  use karat::{
    ConvertError, Decimal, DivideError, Int, RoundingMode, i192, i256, i320, i384, i448, i512,
    i576, i640, i704, i768, i832, i896, i960, i1024,
    traits::{DecimalFloat, FixedDecimal},
    typenum::{
      U1, U2, U9, U18, U19, U20, U29, U39, U48, U49, U58, U67, U68, U77, U78, U87, U96, U97, U106,
      U116, U125, U126, U135, U144, U145, U155, U174, U192, U193, U212, U232, U251, U256, U270,
      U288, U289, U320, U384, U448, U512, U576, U640, U704, U768, U832, U896, U960, U1024,
    },
  };

  type BoxedDecimal<I, F, W, const N: usize> = Decimal<I, F, Int<W, Box<[u64; N]>>>;

  /// The probes of one `Box` decimal storage from 192 to 1024 bits. `widening_mul` returns an inline
  /// decimal in the default storage `$s`, while every other operation returns a `Box` decimal.
  macro_rules! storages {
    ($($bits:literal: $s:ty, $w:ty, $limbs:literal; $i:ty, $i1:ty, $i2:ty, $iq:ty;)+) => {$(
      probe!("decimal", "box", "add", $bits, l 1, p 0;
        fn(
          a: &Decimal<$i, U18, Int<$w, Box<[u64; $limbs]>>>,
          b: &Decimal<$i, U18, Int<$w, Box<[u64; $limbs]>>>
        ) <Decimal<$i, U18, Int<$w, Box<[u64; $limbs]>>> as FixedDecimal>::checked_add(a, b));
      probe!("decimal", "box", "parse", $bits, l 1, p 0;
        fn(text: &str) <Decimal<$i, U18, Int<$w, Box<[u64; $limbs]>>> as FromStr>::from_str(text));
      probe!("decimal", "box", "to_f64", $bits, l 1, p 0;
        fn(
          a: &Decimal<$i, U18, Int<$w, Box<[u64; $limbs]>>>
        ) <Decimal<$i, U18, Int<$w, Box<[u64; $limbs]>>> as DecimalFloat>::to_f64(a));
      probe!("decimal", "box", "widening_mul", $bits, l 1, p 1;
        fn(
          a: &Decimal<$i1, U9, Int<$w, Box<[u64; $limbs]>>>,
          b: &Decimal<$i2, U9, Int<$w, Box<[u64; $limbs]>>>
        ) {
          let product: Decimal<$i, U18, $s> = a.widening_mul(b);
          product
        });
      probe!("decimal", "box", "div_round", $bits, l 1, p 0;
        fn(
          a: &Decimal<$iq, U18, Int<$w, Box<[u64; $limbs]>>>,
          b: &Decimal<U1, U1>,
          mode: RoundingMode
        ) {
          let quotient: Result<BoxedDecimal<$iq, U18, $w, $limbs>, DivideError> =
            a.div_round(b, mode);
          quotient
        });
      probe!("decimal", "box", "round_to", $bits, l 1, p 0;
        fn(a: Decimal<$i, U18, Int<$w, Box<[u64; $limbs]>>>, mode: RoundingMode) {
          let rounded: Result<BoxedDecimal<$i, U2, $w, $limbs>, ConvertError> =
            a.round_to(mode);
          rounded
        });
      probe!("decimal", "box", "display", $bits, l 0, p 0;
        fn(
          a: &Decimal<$i, U18, Int<$w, Box<[u64; $limbs]>>>,
          f: &mut fmt::Formatter<'_>
        ) fmt::Display::fmt(a, f));
    )+};
  }

  type Wide = Decimal<U289, U18, Int<U1024, Box<[u64; 16]>>>;
  probe!("decimal", "box", "sqrt", 1024, l 1, p 0;
    fn(a: &Wide, mode: RoundingMode) a.try_sqrt(mode));
  probe!("decimal", "box", "powd", 1024, l 1, p 0;
    fn(a: &Wide, e: &Decimal<U1, U1>, mode: RoundingMode) a.try_powd(e, mode));

  storages! {
    192: i192, U192, 3; U39, U20, U19, U39;
    256: i256, U256, 4; U58, U29, U29, U58;
    320: i320, U320, 5; U78, U39, U39, U78;
    384: i384, U384, 6; U97, U49, U48, U97;
    448: i448, U448, 7; U116, U58, U58, U116;
    512: i512, U512, 8; U135, U68, U67, U135;
    576: i576, U576, 9; U155, U78, U77, U155;
    640: i640, U640, 10; U174, U87, U87, U174;
    704: i704, U704, 11; U193, U97, U96, U193;
    768: i768, U768, 12; U212, U106, U106, U212;
    832: i832, U832, 13; U232, U116, U116, U232;
    896: i896, U896, 14; U251, U126, U125, U251;
    960: i960, U960, 15; U270, U135, U135, U270;
    1024: i1024, U1024, 16; U289, U145, U144, U288;
  }
}
