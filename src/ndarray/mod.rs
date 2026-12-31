//! Scalar right operands for ndarray. Each operator still requires the element operation.

use ::ndarray::ScalarOperand;

use crate::{Decimal, DynamicDecimal, Float, Int, Rounded, Saturating, Scaled, Uint, Wrapping};

macro_rules! scalar {
  ($($name:ident<$($t:ident),+>),+ $(,)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(all(feature = "ndarray", target_has_atomic = "ptr"))))]
    impl<$($t),+> ScalarOperand for $name<$($t),+> where Self: Clone + 'static {}
  )+};
}

scalar!(
  Uint<B, R>, Int<B, R>, Decimal<I, F, R>, Scaled<D>, DynamicDecimal<D, R>, Rounded<D, P>,
  Wrapping<T>, Saturating<T>, Float<E, M, C, R>,
);

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests;
