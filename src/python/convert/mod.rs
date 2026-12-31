//! PyO3 entry points for karat values and transparent arithmetic wrappers.

use pyo3::{
  PyTypeCheck,
  exceptions::{PyOverflowError, PyTypeError, PyValueError},
  prelude::*,
  sync::PyOnceLock,
  types::{PyBytes, PyInt, PyString},
};

use super::codec::{self, Error};
use crate::{
  BytesRepr, Decimal, DynamicDecimal, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedDecimal,
  FixedHash, Float, FloatLayout, FloatRepr, Int, IntRepr, Layout, NonZeroInt, NonZeroIntRepr,
  NonZeroUint, NonZeroUintRepr, Rounded, Saturating, Scaled, Storage, Uint, UintRepr,
  VariableScale, Wrapping,
};

mod bytes;
mod decimal;
mod float;
mod integer;
mod text;

// Import hooks can re-enter a conversion. Run them before entering the once-cell,
// so even concurrent or nested first lookups only publish a finished object.
fn cached_import<'py, T: PyTypeCheck>(
  py: Python<'py>,
  cache: &'py PyOnceLock<Py<T>>,
  module: &str,
  name: &str,
) -> PyResult<&'py Bound<'py, T>> {
  if let Some(value) = cache.get(py) {
    return Ok(value.bind(py));
  }
  let value = py.import(module)?.getattr(name)?.cast_into::<T>()?.unbind();
  Ok(cache.get_or_init(py, || value).bind(py))
}

fn expected(message: &'static str) -> PyErr {
  PyTypeError::new_err(message)
}

fn invalid(message: &'static str) -> PyErr {
  PyValueError::new_err(message)
}

fn range() -> PyErr {
  PyOverflowError::new_err("the value is outside the range of the type")
}

fn length() -> PyErr {
  invalid("the length does not match the type")
}

fn conversion() -> PyErr {
  invalid("the Python conversion failed")
}

impl From<Error> for PyErr {
  fn from(error: Error) -> Self {
    match error {
      Error::Range => range(),
      Error::Negative => PyOverflowError::new_err("an unsigned value cannot be negative"),
      Error::Inexact => invalid("the type cannot hold the value exactly"),
      Error::NonFinite => invalid("a decimal cannot hold infinity or NaN"),
      Error::Scale => PyOverflowError::new_err("the decimal scale exceeds 65535"),
      Error::Nan => invalid("NaN requires the raw float bits"),
      Error::Infinity => invalid("this float format has no infinity"),
      Error::Hex => invalid("invalid hexadecimal prefix or digits"),
      Error::HighBits => invalid("bits above the width must be zero"),
      Error::Invalid => conversion(),
    }
  }
}

trait Value: Sized {
  type Target;

  fn read(obj: &Bound<'_, PyAny>) -> PyResult<Self>;
  fn write<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, Self::Target>>;
}

macro_rules! conversions {
  ($([$($param:ident),+] $ty:ty => $target:ty where [$($bounds:tt)+]),+ $(,)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "pyo3")))]
    impl<$($param),+> FromPyObject<'_, '_> for $ty where $($bounds)+ {
      type Error = PyErr;

      fn extract(obj: Borrowed<'_, '_, PyAny>) -> PyResult<Self> {
        Self::read(&obj)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "pyo3")))]
    impl<'py, $($param),+> IntoPyObject<'py> for $ty where $($bounds)+ {
      type Target = $target;
      type Output = Bound<'py, $target>;
      type Error = PyErr;

      fn into_pyobject(self, py: Python<'py>) -> PyResult<Self::Output> {
        self.write(py)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "pyo3")))]
    impl<'py, $($param),+> IntoPyObject<'py> for &$ty where $($bounds)+ {
      type Target = $target;
      type Output = Bound<'py, $target>;
      type Error = PyErr;

      fn into_pyobject(self, py: Python<'py>) -> PyResult<Self::Output> {
        self.write(py)
      }
    }
  )+};
}

conversions!(
  [B, R] Uint<B, R> => PyInt where [B: FitsBits<R>, R: UintRepr],
  [B, R] Int<B, R> => PyInt where [B: FitsBits<R>, R: IntRepr],
  [B, R] NonZeroUint<B, R> => PyInt where [B: FitsBits<R::Integer>, R: NonZeroUintRepr],
  [B, R] NonZeroInt<B, R> => PyInt where [B: FitsBits<R::Integer>, R: NonZeroIntRepr],
  [B, R] FixedBits<B, R> => PyBytes where [B: FitsBits<R>, R: UintRepr],
  [B, R] FixedBytes<B, R> => PyBytes where [B: FitsBytes<R>, R: BytesRepr],
  [B, R] FixedHash<B, R> => PyString where [B: FitsBytes<R>, R: BytesRepr],
  [E, M, C, R] Float<E, M, C, R> => PyAny where [(E, M, C): FloatLayout<R>, R: FloatRepr],
  [I, F, R] Decimal<I, F, R> => PyAny where [
    R: Storage, (I, F): Layout<R>, Decimal<I, F, R>: FixedDecimal
  ],
  [I, F, R] Scaled<Decimal<I, F, R>> => PyAny where [
    R: Storage, (I, F): Layout<R>, Decimal<I, F, R>: FixedDecimal,
    Scaled<Decimal<I, F, R>>: core::str::FromStr<Err = crate::ParseError>
  ],
  [D, R] DynamicDecimal<D, R> => PyAny where [
    DynamicDecimal<D, R>: VariableScale
  ],
);

macro_rules! transparent {
  ($ty:ty, [$($param:ident),*], $new:expr, $this:ident => $owned:expr, $borrowed:expr) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "pyo3")))]
    impl<'a, 'py, T: FromPyObject<'a, 'py>, $($param),*> FromPyObject<'a, 'py> for $ty {
      type Error = T::Error;

      fn extract(obj: Borrowed<'a, 'py, PyAny>) -> Result<Self, Self::Error> {
        T::extract(obj).map($new)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "pyo3")))]
    impl<'py, T: IntoPyObject<'py>, $($param),*> IntoPyObject<'py> for $ty {
      type Target = T::Target;
      type Output = T::Output;
      type Error = T::Error;

      fn into_pyobject(self, py: Python<'py>) -> Result<Self::Output, Self::Error> {
        let $this = self;
        IntoPyObject::into_pyobject($owned, py)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "pyo3")))]
    impl<'a, 'py, T, $($param),*> IntoPyObject<'py> for &'a $ty
    where
      &'a T: IntoPyObject<'py>,
    {
      type Target = <&'a T as IntoPyObject<'py>>::Target;
      type Output = <&'a T as IntoPyObject<'py>>::Output;
      type Error = <&'a T as IntoPyObject<'py>>::Error;

      fn into_pyobject(self, py: Python<'py>) -> Result<Self::Output, Self::Error> {
        let $this = self;
        IntoPyObject::into_pyobject($borrowed, py)
      }
    }
  };
}

transparent!(Rounded<T, P>, [P], Rounded::new, this => this.into_inner(), this.as_inner());
transparent!(Wrapping<T>, [], Wrapping, this => this.0, &this.0);
transparent!(Saturating<T>, [], Saturating, this => this.0, &this.0);
