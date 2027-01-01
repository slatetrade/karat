//! Exact decimal and hexadecimal output.

extern crate alloc;

use core::fmt;

use pyo3::{exceptions::PyMemoryError, prelude::*, types::PyString};

use self::alloc::vec::Vec;
use super::codec;
use crate::int::work::WorkBuf;

pub(super) fn render<'py>(
  py: Python<'py>,
  cap: usize,
  value: &impl fmt::Display,
) -> PyResult<Bound<'py, PyString>> {
  // Room for 320 digits, a sign and an exponent: a run-time decimal of sixteen words, and every
  // unscaled decimal.
  let mut local = [0; 336];
  let mut work;
  let dst = if let Some(buf) = local.get_mut(..cap) {
    buf
  } else {
    let mut buf = Vec::new();
    buf
      .try_reserve_exact(cap)
      .map_err(|_| PyMemoryError::new_err("cannot reserve conversion space"))?;
    buf.resize(cap, 0);
    work = WorkBuf::new(buf);
    &mut work[..]
  };
  PyString::from_bytes(py, codec::format(dst, value)?)
}
