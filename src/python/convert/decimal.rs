//! Decimal construction and conversion without a context operation.

use core::str::FromStr;

use pyo3::{
  prelude::*,
  sync::PyOnceLock,
  types::{PyBool, PyInt, PyString, PyType},
};

use super::{Value, codec, conversion, expected, integer, invalid, text::render};
use crate::{Decimal, FixedDecimal, Layout, ParseError, Scaled, Storage};

// A PyO3 extension can be loaded in just one interpreter. Its threads share the class.
static DECIMAL: PyOnceLock<Py<PyType>> = PyOnceLock::new();

fn class(py: Python<'_>) -> PyResult<&Bound<'_, PyType>> {
  DECIMAL.import(py, "decimal", "Decimal")
}

fn read<T: FromStr<Err = ParseError>>(obj: &Bound<'_, PyAny>, integral: u32) -> PyResult<T> {
  let decimal = class(obj.py())?;
  let amount;
  let value = if let Ok(n) = obj.cast::<PyInt>() {
    if n.is_instance_of::<PyBool>() {
      return Err(expected("expected a decimal.Decimal or an int"));
    }
    // Even at 1024 bits, the 309 digits that _pydecimal can format here are below
    // Python's smallest nonzero limit of 640.
    integer::check_size(n, codec::integer_bits(integral))?;
    amount = decimal.call1((integer::exact(n)?,))?;
    &amount
  } else if obj.get_type().is_subclass(decimal)? {
    obj
  } else {
    return Err(expected("expected a decimal.Decimal or an int"));
  };

  // Decimal.__str__ retains the coefficient's trailing zeros and switches to exponent
  // notation for a positive exponent or an adjusted exponent below -6. Both e and E parse.
  // encode_utf8 keeps the temporary in Python even with abi3-py39.
  let spelling = decimal.call_method1("__str__", (value,))?;
  let text = spelling.cast::<PyString>().map_err(|_| conversion())?;
  Ok(codec::decimal(text.encode_utf8()?.as_bytes())?)
}

impl<I, F, R> Value for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
  Self: FixedDecimal,
{
  type Target = PyAny;

  fn read(obj: &Bound<'_, PyAny>) -> PyResult<Self> {
    read(obj, Self::INTEGRAL)
  }

  fn write<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
    let cap = Self::INTEGRAL.max(1) + Self::FRACTION + 2;
    class(py)?.call1((render(py, cap as usize, self)?,))
  }
}

impl<I, F, R> Value for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R>: FixedDecimal,
  Self: FromStr<Err = ParseError>,
{
  type Target = PyAny;

  fn read(obj: &Bound<'_, PyAny>) -> PyResult<Self> {
    read(obj, Decimal::<I, F, R>::INTEGRAL)
  }

  fn write<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
    let scale = u32::from(self.scale());
    if self.value().fraction_digits() > scale {
      return Err(invalid("too few scale digits to preserve the value"));
    }
    let cap = Decimal::<I, F, R>::INTEGRAL.max(1) + scale + 2;
    class(py)?.call1((render(py, cap as usize, self)?,))
  }
}
