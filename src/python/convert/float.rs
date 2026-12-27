//! Binary64 numbers for the small formats and uninterpreted bits for the two wide ones.

use pyo3::{
  prelude::*,
  types::{PyBytes, PyFloat},
};

use super::{Value, bytes, codec, expected};
use crate::{Float, FloatLayout, FloatRepr, layout::Token};

impl<E, M, C, R> Value for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  type Target = PyAny;

  fn read(obj: &Bound<'_, PyAny>) -> PyResult<Self> {
    if Self::BITS <= 16 {
      let n = obj
        .cast::<PyFloat>()
        .map_err(|_| expected("expected a float"))?;
      return Ok(codec::read_number(n.value())?);
    }

    let bytes = obj
      .cast::<PyBytes>()
      .map_err(|_| expected("expected bytes"))?;
    let src = bytes.as_bytes();
    bytes::check(src, Self::BITS.div_ceil(8) as usize)?;
    // The sealed wide formats are exactly 10 and 16 bytes.
    let mut raw = [0; 16];
    raw[16 - src.len()..].copy_from_slice(src);
    Ok(Self::wrap(R::from_word(
      u128::from_be_bytes(raw),
      Token::new(),
    )))
  }

  fn write<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
    if Self::BITS <= 16 {
      return Ok(PyFloat::new(py, codec::write_number(self)?).into_any());
    }

    let n = Self::BITS.div_ceil(8) as usize;
    let raw = self.repr.word(Token::new()).to_be_bytes();
    PyBytes::new_with(py, n, |dst| {
      dst.copy_from_slice(&raw[16 - n..]);
      Ok(())
    })
    .map(Bound::into_any)
  }
}
