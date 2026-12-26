use karat::{
  Decimal,
  typenum::{B0, B1, U2, UInt, UTerm},
};

type Zero1 = UInt<UTerm, B0>;
type One2 = UInt<UInt<UTerm, B0>, B1>;

fn main() {
  let _ = Decimal::<Zero1, U2>::ONE;
  let _ = Decimal::<Zero1, U2, i8>::ZERO;
  let _ = Decimal::<U2, Zero1, i8>::ZERO;
  let _ = Decimal::<One2, U2, i16>::ZERO;
}
