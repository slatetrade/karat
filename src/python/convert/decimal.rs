//! Decimal construction and conversion without a context operation.

use core::str::FromStr;

use pyo3::{
  exceptions::PyOverflowError,
  prelude::*,
  sync::PyOnceLock,
  types::{PyBool, PyInt, PyString, PyType},
};

use super::{
  Value, cached_import, codec, conversion, expected, integer, invalid, range, text::render,
};
use crate::{
  Decimal, DynamicDecimal, DynamicDecimalError, FixedDecimal, Layout, ParseError, Scaled, Storage,
  VariableScale, decimal::text_room,
};

// A PyO3 extension can be loaded in just one interpreter. Its threads share the class.
static DECIMAL: PyOnceLock<Py<PyType>> = PyOnceLock::new();
#[cfg(target_pointer_width = "32")]
static INVALID_OPERATION: PyOnceLock<Py<PyType>> = PyOnceLock::new();

fn class(py: Python<'_>) -> PyResult<&Bound<'_, PyType>> {
  cached_import(py, &DECIMAL, "decimal", "Decimal")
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
    let scale = u32::from(self.scale()).max(self.value().fraction_digits());
    let cap = Decimal::<I, F, R>::INTEGRAL.max(1) + scale + 2;
    class(py)?.call1((render(py, cap as usize, self)?,))
  }
}

fn map_dynamic_err(err: DynamicDecimalError) -> PyErr {
  match err {
    DynamicDecimalError::OutOfRange | DynamicDecimalError::LimitExceeded => range(),
    DynamicDecimalError::ScaleOutOfRange => {
      PyOverflowError::new_err("the decimal scale is outside i32")
    }
    DynamicDecimalError::NotFinite => invalid("a decimal cannot hold infinity or NaN"),
    DynamicDecimalError::Negative => {
      PyOverflowError::new_err("an unsigned value cannot be negative")
    }
    DynamicDecimalError::Inexact => invalid("the type cannot hold the value exactly"),
    _ => conversion(),
  }
}

impl<D, R> Value for DynamicDecimal<D, R>
where
  Self: VariableScale,
{
  type Target = PyAny;

  fn read(obj: &Bound<'_, PyAny>) -> PyResult<Self> {
    let decimal = class(obj.py())?;
    let amount;
    let value = if let Ok(n) = obj.cast::<PyInt>() {
      if n.is_instance_of::<PyBool>() {
        return Err(expected("expected a decimal.Decimal or an int"));
      }
      let bits = ((u64::from(Self::DIGITS) * 3322).div_ceil(1000)).min(u64::from(u32::MAX)) as u32;
      integer::check_size(n, bits)?;
      amount = decimal.call1((integer::exact(n)?,))?;
      &amount
    } else if obj.get_type().is_subclass(decimal)? {
      obj
    } else {
      return Err(expected("expected a decimal.Decimal or an int"));
    };

    let spelling = decimal.call_method1("__str__", (value,))?;
    let text = spelling.cast::<PyString>().map_err(|_| conversion())?;
    let utf8 = text.encode_utf8()?;
    let s = core::str::from_utf8(utf8.as_bytes()).map_err(|_| conversion())?;
    // The payload of a NaN can be longer than any number that the parser accepts.
    if matches!(
      s.trim_start_matches('-').as_bytes(),
      [b'N' | b's' | b'I', ..]
    ) {
      return Err(map_dynamic_err(DynamicDecimalError::NotFinite));
    }
    Self::parse(s).map_err(map_dynamic_err)
  }

  fn write<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
    // Constructing `decimal.Decimal` from text never invokes context rounding.
    let cap = text_room(self);
    let decimal = class(py)?;
    let rendered = render(py, cap, self)?;
    #[cfg(target_pointer_width = "32")]
    {
      let value = match decimal.call1((rendered,)) {
        Ok(value) => value,
        Err(err) => {
          let invalid_op = cached_import(py, &INVALID_OPERATION, "decimal", "InvalidOperation")?;
          if err.value(py).get_type().is_subclass(invalid_op)? {
            return Err(range());
          }
          return Err(err);
        }
      };
      if !decimal
        .call_method1("is_finite", (&value,))?
        .extract::<bool>()?
      {
        return Err(range());
      }
      Ok(value)
    }
    #[cfg(not(target_pointer_width = "32"))]
    {
      decimal.call1((rendered,))
    }
  }
}
