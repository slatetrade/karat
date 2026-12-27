//! Fixed-width, big-endian byte sequences.

use pyo3::{
  prelude::*,
  types::{PyByteArray, PyBytes, PySlice, PyString},
};

use super::{Error, Value, codec, conversion, expected, length, text::render};
use crate::{
  BytesRepr, FitsBits, FitsBytes, FixedBits, FixedByteSeq, FixedBytes, FixedHash, IntegerBytes,
  TryFromSliceError, UintRepr, int::work::WorkBuf,
};

fn slice_error(e: TryFromSliceError) -> PyErr {
  match e {
    TryFromSliceError::Length => length(),
    TryFromSliceError::Overflow => Error::HighBits.into(),
  }
}

pub(super) fn check(bytes: &[u8], n: usize) -> PyResult<()> {
  if bytes.len() == n {
    Ok(())
  } else {
    Err(length())
  }
}

fn read<T>(
  obj: &Bound<'_, PyAny>,
  n: usize,
  parse: impl FnOnce(&[u8]) -> PyResult<T>,
) -> PyResult<T> {
  if let Ok(bytes) = obj.cast::<PyBytes>() {
    let src = bytes.as_bytes();
    check(src, n)?;
    return parse(src);
  }
  let array = obj
    .cast::<PyByteArray>()
    .map_err(|_| expected("expected bytes or bytearray"))?;
  if array.len() != n {
    return Err(length());
  }
  // A free-threaded writer can resize between the length check and the copy. A bounded
  // slice copies at most one excess byte, enough to detect growth without taking a prefix.
  let py = obj.py();
  let slice = py.get_type::<PySlice>().call1((n + 1,))?;
  let copy = py
    .get_type::<PyByteArray>()
    .call_method1("__getitem__", (array, slice))?;
  let copy = copy.cast_exact::<PyByteArray>().map_err(|_| conversion())?;
  if copy.len() != n {
    return Err(length());
  }
  parse(&WorkBuf::new(copy.to_vec()))
}

impl<B: FitsBytes<R>, R: BytesRepr> Value for FixedBytes<B, R> {
  type Target = PyBytes;

  fn read(obj: &Bound<'_, PyAny>) -> PyResult<Self> {
    read(obj, Self::BYTES, |src| {
      <Self as FixedByteSeq>::try_from_slice(src).map_err(slice_error)
    })
  }

  fn write<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyBytes>> {
    PyBytes::new_with(py, Self::BYTES, |dst| {
      self.try_copy_be_bytes_to(dst).map_err(slice_error)
    })
  }
}

impl<B: FitsBits<R>, R: UintRepr> Value for FixedBits<B, R> {
  type Target = PyBytes;

  fn read(obj: &Bound<'_, PyAny>) -> PyResult<Self> {
    read(obj, Self::BYTES, |src| {
      Self::checked_from_be_slice(src).ok_or_else(|| Error::HighBits.into())
    })
  }

  fn write<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyBytes>> {
    PyBytes::new_with(py, Self::BYTES, |dst| {
      self
        .as_uint()
        .checked_copy_be_bytes_to(dst)
        .ok_or_else(length)?;
      Ok(())
    })
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> Value for FixedHash<B, R> {
  type Target = PyString;

  fn read(obj: &Bound<'_, PyAny>) -> PyResult<Self> {
    if let Ok(bytes) = obj.cast::<PyBytes>() {
      return <Self as FixedByteSeq>::try_from_slice(bytes.as_bytes()).map_err(slice_error);
    }
    let text = obj
      .cast::<PyString>()
      .map_err(|_| expected("expected a str or bytes"))?;
    if text.code_point_len()? != 2 + 2 * Self::BYTES {
      return Err(length());
    }
    // Reject even unpaired surrogates as invalid hex before asking Python to encode them.
    let ascii = obj
      .py()
      .get_type::<PyString>()
      .call_method1("isascii", (text,))?;
    if !ascii.is_truthy()? {
      return Err(Error::Hex.into());
    }
    Ok(codec::hash(text.encode_utf8()?.as_bytes())?)
  }

  fn write<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyString>> {
    render(py, 2 + 2 * Self::BYTES, self)
  }
}
