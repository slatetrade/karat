//! Integers use native PyO3 conversions through 128 bits and one byte string above that.

use pyo3::{
  PyTypeInfo,
  exceptions::{PyOverflowError, PyTypeError},
  prelude::*,
  sync::PyOnceLock,
  types::{PyBool, PyBytes, PyDict, PyFloat, PyInt, PyString},
};

use super::{Value, cached_import, codec, conversion, expected, invalid, range};
use crate::{
  FitsBits, FixedNonZero, Int, IntRepr, IntegerBytes, NonZeroInt, NonZeroIntRepr, NonZeroUint,
  NonZeroUintRepr, Uint, UintRepr, integer::Parts,
};

static INDEX: PyOnceLock<Py<PyAny>> = PyOnceLock::new();

fn wrong_type() -> PyErr {
  expected("expected an int or an object with __index__")
}

// A refusal from a CPython intrinsic has no Python frame at this boundary. In particular,
// a Python __index__ can itself raise TypeError. Keep its exception and traceback intact.
fn translate<E: PyTypeInfo>(
  py: Python<'_>,
  replacement: fn() -> PyErr,
) -> impl FnOnce(PyErr) -> PyErr {
  move |error: PyErr| {
    if error.value(py).is_exact_instance_of::<E>() && error.traceback(py).is_none() {
      replacement()
    } else {
      error
    }
  }
}

fn integer<'py>(obj: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyInt>> {
  if obj.is_instance_of::<PyBool>() {
    return Err(wrong_type());
  }
  if let Ok(n) = obj.cast::<PyInt>() {
    return Ok(n.clone());
  }
  if obj.is_instance_of::<PyFloat>() || obj.is_instance_of::<PyString>() {
    return Err(wrong_type());
  }
  // The index protocol looks up the special method on the type, bypassing instance
  // attributes. Never retry it after an exception or a bad result.
  let py = obj.py();
  let result = cached_import(py, &INDEX, "_operator", "index")?
    .call1((obj,))
    .map_err(translate::<PyTypeError>(py, wrong_type))?;
  if result.is_instance_of::<PyBool>() {
    return Err(wrong_type());
  }
  result.cast_into::<PyInt>().map_err(|_| wrong_type())
}

pub(super) fn check_size(n: &Bound<'_, PyInt>, bits: u32) -> PyResult<()> {
  let size = n
    .py()
    .get_type::<PyInt>()
    .call_method1("bit_length", (n,))?;
  let size = size
    .extract::<u64>()
    .map_err(translate::<PyOverflowError>(n.py(), range))?;
  if size > u64::from(bits) {
    return Err(range());
  }
  Ok(())
}

// Only after the size check may we copy a subclass. The limited API implementation of
// PyO3's 128-bit extraction shifts its argument, which a subclass can override.
pub(super) fn exact<'py>(n: &Bound<'py, PyInt>) -> PyResult<Bound<'py, PyInt>> {
  if n.is_exact_instance_of::<PyInt>() {
    return Ok(n.clone());
  }
  n.py()
    .get_type::<PyInt>()
    .call_method1("__int__", (n,))?
    .cast_into_exact::<PyInt>()
    .map_err(|_| conversion())
}

fn signed_arg(py: Python<'_>, signed: bool) -> PyResult<Bound<'_, PyDict>> {
  let kwargs = PyDict::new(py);
  kwargs.set_item("signed", signed)?;
  Ok(kwargs)
}

fn read<T: IntegerBytes>(obj: &Bound<'_, PyAny>, bits: u32, signed: bool) -> PyResult<T> {
  let py = obj.py();
  let n = integer(obj)?;
  check_size(&n, bits)?;
  if bits <= 128 {
    let n = exact(&n)?;
    macro_rules! native {
      ($ty:ty) => {{
        let value = n
          .extract::<$ty>()
          .map_err(translate::<PyOverflowError>(py, range))?;
        T::checked_from_le_slice(&value.to_le_bytes())
      }};
    }
    return match (bits <= 64, signed) {
      (true, false) => native!(u64),
      (true, true) => native!(i64),
      // Some PyO3 paths report a negative u128 as ValueError. Check the exact int's
      // sign first, without calling a subclass's comparison or catching ValueError.
      (false, false) if n.lt(0)? => None,
      (false, false) => native!(u128),
      (false, true) => native!(i128),
    }
    .ok_or_else(range);
  }

  let bytes = py
    .get_type::<PyInt>()
    .call_method(
      "to_bytes",
      (&n, T::BYTES, "little"),
      Some(&signed_arg(py, signed)?),
    )
    .map_err(translate::<PyOverflowError>(py, range))?;
  let bytes = bytes.cast::<PyBytes>().map_err(|_| conversion())?;
  // to_bytes checks the rounded byte width. Check the declared width as well.
  T::checked_from_le_slice(bytes.as_bytes()).ok_or_else(range)
}

fn write<'py, T: IntegerBytes>(
  py: Python<'py>,
  value: &T,
  bits: u32,
  signed: bool,
) -> PyResult<Bound<'py, PyInt>> {
  if bits <= 128 {
    return Ok(match (bits <= 64, signed) {
      (true, false) => PyInt::new(py, codec::native::<u64>(value)?),
      (true, true) => PyInt::new(py, codec::native::<i64>(value)?),
      (false, false) => PyInt::new(py, codec::native::<u128>(value)?),
      (false, true) => PyInt::new(py, codec::native::<i128>(value)?),
    });
  }

  let bytes = PyBytes::new_with(py, T::BYTES, |dst| {
    value.checked_copy_le_bytes_to(dst).ok_or_else(conversion)?;
    Ok(())
  })?;
  py.get_type::<PyInt>()
    .call_method(
      "from_bytes",
      (bytes, "little"),
      Some(&signed_arg(py, signed)?),
    )?
    .cast_into::<PyInt>()
    .map_err(|_| conversion())
}

macro_rules! integers {
  ($ty:ident, $repr:ident, $nz:ident, $nz_repr:ident, $signed:literal) => {
    impl<B: FitsBits<R>, R: $repr> Value for $ty<B, R> {
      type Target = PyInt;

      fn read(obj: &Bound<'_, PyAny>) -> PyResult<Self> {
        read(obj, B::U32, $signed)
      }

      fn write<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyInt>> {
        write(py, self, B::U32, $signed)
      }
    }

    impl<B: FitsBits<R::Integer>, R: $nz_repr> Value for $nz<B, R> {
      type Target = PyInt;

      fn read(obj: &Bound<'_, PyAny>) -> PyResult<Self> {
        let n = read::<$ty<B, R::Integer>>(obj, B::U32, $signed)?;
        <Self as FixedNonZero>::new(n).ok_or_else(|| invalid("a nonzero integer is required"))
      }

      fn write<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyInt>> {
        write(py, &*self.integer(), B::U32, $signed)
      }
    }
  };
}

integers!(Uint, UintRepr, NonZeroUint, NonZeroUintRepr, false);
integers!(Int, IntRepr, NonZeroInt, NonZeroIntRepr, true);
