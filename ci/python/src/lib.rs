//! Python sees the Rust side of each conversion separately, as bytes, coefficients or bits.

use core::hint::black_box;

use karat::{
  Decimal, DynamicDecimal, FixedBits, FixedBytes, FixedHash, Float, HalfEven, Int, NonZeroInt,
  NonZeroUint, Rounded, Saturating, Scaled, Uint, Wrapping, X87, aliases, bf16, f4e2m1, f6e2m3,
  f6e3m2, f8e4m3, f8e5m2, f80,
  traits::{FixedByteSeq, IntegerBytes},
  typenum::{Diff, U, U0, U1, U2, U7, U8, U10, U15, U18, U64, U76, U128, U256, U308, U65536},
  u1024,
};
use pyo3::{
  IntoPyObjectExt,
  exceptions::PyValueError,
  prelude::*,
  types::{PyBytes, PyCFunction},
};

type Price = Decimal<U10, U8>;
type Quote = Scaled<Price>;
type Large = Decimal<U308, U0, u1024>;
type Wrapped<T> = Rounded<Wrapping<Saturating<T>>, HalfEven>;

// Each direction must follow from its own public bound, even if the other two are absent.
fn wrapper_bounds<'a, 'py, R, W, B: 'a>()
where
  R: FromPyObject<'a, 'py>,
  W: IntoPyObject<'py>,
  &'a B: IntoPyObject<'py>,
{
  fn read<'a, 'py, T, U>()
  where
    T: FromPyObject<'a, 'py>,
    U: FromPyObject<'a, 'py, Error = T::Error>,
  {
  }

  fn write<'py, T, U>()
  where
    T: IntoPyObject<'py>,
    U: IntoPyObject<'py, Target = T::Target, Output = T::Output, Error = T::Error>,
  {
  }

  read::<R, Wrapped<R>>();
  write::<W, Wrapped<W>>();
  write::<&'a B, &'a Wrapped<B>>();
}

fn bad_sample() -> PyErr {
  PyValueError::new_err("invalid reference value")
}

// The reader returns a different representation from the one under test. The writer
// constructs its Rust input from that representation without calling the reader.
fn pair<T>(
  module: &Bound<'_, PyModule>,
  name: &str,
  inspect: fn(Python<'_>, T) -> PyResult<Py<PyAny>>,
  build: fn(&Bound<'_, PyAny>) -> PyResult<T>,
) -> PyResult<()>
where
  T: 'static + for<'a, 'py> FromPyObject<'a, 'py, Error = PyErr> + for<'py> IntoPyObject<'py>,
  for<'a, 'py> &'a T: IntoPyObject<'py>,
{
  let py = module.py();
  let read = PyCFunction::new_closure(py, None, None, move |args, _| {
    inspect(args.py(), args.get_item(0)?.extract::<T>()?)
  })?;
  let write = PyCFunction::new_closure(py, None, None, move |args, _| {
    let value = build(&args.get_item(0)?)?;
    if args.len() == 2 {
      (&value).into_py_any(args.py())
    } else {
      value.into_py_any(args.py())
    }
  })?;
  module.add(format!("read_{name}"), read)?;
  module.add(format!("write_{name}"), write)
}

fn integer<T: IntegerBytes>(py: Python<'_>, x: T) -> PyResult<Py<PyAny>> {
  let bytes = PyBytes::new_with(py, T::BYTES, |dst| {
    x.checked_copy_be_bytes_to(dst).ok_or_else(bad_sample)?;
    Ok(())
  })?;
  Ok(bytes.into_any().unbind())
}

fn from_bytes<T: IntegerBytes>(raw: &Bound<'_, PyAny>) -> PyResult<T> {
  T::checked_from_be_slice(raw.cast::<PyBytes>()?.as_bytes()).ok_or_else(bad_sample)
}

fn sequence<T: FixedByteSeq>(py: Python<'_>, x: T) -> PyResult<Py<PyAny>> {
  let bytes = PyBytes::new_with(py, T::BYTES, |dst| {
    x.try_copy_be_bytes_to(dst).map_err(|_| bad_sample())
  })?;
  Ok(bytes.into_any().unbind())
}

fn from_sequence<T: FixedByteSeq>(raw: &Bound<'_, PyAny>) -> PyResult<T> {
  T::try_from_slice(raw.cast::<PyBytes>()?.as_bytes()).map_err(|_| bad_sample())
}

fn integers(module: &Bound<'_, PyModule>) -> PyResult<()> {
  wrapper_bounds::<i64, i64, i64>();
  pair::<Wrapped<i64>>(
    module,
    "native",
    |py, x| x.into_inner().0.0.into_py_any(py),
    |raw| Ok(Rounded::new(Wrapping(Saturating(raw.extract()?)))),
  )?;
  macro_rules! widths {
    ($($n:literal),+) => {$(
      pair::<Uint<U<$n>>>(module, concat!("u", $n), integer, from_bytes)?;
      pair::<Int<U<$n>>>(module, concat!("i", $n), integer, from_bytes)?;
    )+};
  }
  widths!(
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 31, 32, 33, 53, 63, 64, 65, 127, 128,
    129, 255, 256, 257, 511, 512, 513, 1024, 4096, 65536
  );
  type Almost = Diff<U65536, U1>;
  pair::<Uint<Almost>>(module, "u65535", integer, from_bytes)?;
  pair::<Int<Almost>>(module, "i65535", integer, from_bytes)?;
  pair::<Int<U7, [u8; 16]>>(module, "padded", integer, from_bytes)?;

  macro_rules! nonzero {
    ($name:expr, $ty:ty) => {
      pair::<$ty>(
        module,
        $name,
        |py, x| integer(py, x.get()),
        |raw| <$ty>::new(from_bytes(raw)?).ok_or_else(bad_sample),
      )?;
    };
  }
  macro_rules! nonzero_widths {
    ($($n:literal),+) => {$(
      nonzero!(concat!("nzu", $n), NonZeroUint<U<$n>>);
      nonzero!(concat!("nzi", $n), NonZeroInt<U<$n>>);
    )+};
  }
  nonzero_widths!(
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 128, 129, 256, 65536
  );
  pair::<Wrapping<Uint<U256>>>(
    module,
    "wrapping",
    |py, x| integer(py, x.0),
    |raw| from_bytes(raw).map(Wrapping),
  )?;
  pair::<Saturating<Int<U7>>>(
    module,
    "saturating",
    |py, x| integer(py, x.0),
    |raw| from_bytes(raw).map(Saturating),
  )?;
  pair::<Wrapping<Saturating<NonZeroInt<U7>>>>(
    module,
    "nested",
    |py, x| integer(py, x.0.0.get()),
    |raw| {
      NonZeroInt::<U7>::new(from_bytes(raw)?)
        .map(|x| Wrapping(Saturating(x)))
        .ok_or_else(bad_sample)
    },
  )?;
  #[cfg(any(feature = "alloc", feature = "std"))]
  {
    use karat::traits::FixedNonZero;
    type Shared = NonZeroInt<U256, std::rc::Rc<[u64; 4]>>;
    pair::<Uint<U65536, Box<[u64; 1024]>>>(module, "boxed", integer, from_bytes)?;
    pair::<Shared>(
      module,
      "shared_nonzero",
      |py, x| integer(py, FixedNonZero::get(x)),
      |raw| <Shared as FixedNonZero>::new(from_bytes(raw)?).ok_or_else(bad_sample),
    )?;
  }
  Ok(())
}

fn sequences(module: &Bound<'_, PyModule>) -> PyResult<()> {
  macro_rules! widths {
    ($($n:literal),+) => {$(
      pair::<FixedBytes<U<$n>>>(module, concat!("bytes", $n), sequence, from_sequence)?;
      pair::<FixedHash<U<$n>>>(module, concat!("hash", $n), sequence, from_sequence)?;
      pair::<FixedBits<U<$n>>>(module, concat!("bits", $n),
        |py, x| integer(py, x.into_uint()), |raw| from_bytes(raw).map(FixedBits::from_uint))?;
    )+};
  }
  widths!(
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 160, 256, 65536
  );
  #[cfg(any(feature = "alloc", feature = "std"))]
  pair::<FixedHash<U256, std::sync::Arc<[u64; 4]>>>(module, "shared", sequence, from_sequence)?;
  Ok(())
}

fn quote(py: Python<'_>, x: Quote) -> PyResult<Py<PyAny>> {
  (x.value().into_repr(), x.scale()).into_py_any(py)
}

fn from_quote(raw: &Bound<'_, PyAny>) -> PyResult<Quote> {
  let (coefficient, scale) = raw.extract::<(i64, u16)>()?;
  Ok(Quote::new(
    Price::from_repr(coefficient).ok_or_else(bad_sample)?,
    scale,
  ))
}

fn decimals(module: &Bound<'_, PyModule>) -> PyResult<()> {
  macro_rules! amount {
    ($name:literal, $ty:ty) => {
      pair::<$ty>(
        module,
        $name,
        |py, x| x.into_repr().into_py_any(py),
        |raw| <$ty>::from_repr(raw.extract()?).ok_or_else(bad_sample),
      )?;
    };
  }
  amount!("price", Price);
  amount!("unsigned", Decimal<U10, U8, u64>);
  amount!("fraction", Decimal<U0, U2>);
  amount!("whole", Decimal<U2, U0>);
  pair::<Quote>(module, "quote", quote, from_quote)?;
  pair::<Rounded<Quote, HalfEven>>(
    module,
    "tick",
    |py, x| quote(py, x.into_inner()),
    |raw| from_quote(raw).map(Rounded::new),
  )?;
  pair::<Rounded<Price, HalfEven>>(
    module,
    "rounded",
    |py, x| x.into_inner().into_repr().into_py_any(py),
    |raw| {
      Price::from_repr(raw.extract()?)
        .map(Rounded::new)
        .ok_or_else(bad_sample)
    },
  )?;
  pair::<Scaled<Large>>(
    module,
    "large",
    |py, x| (integer(py, x.value().into_repr())?, x.scale()).into_py_any(py),
    |raw| {
      let (bytes, scale) = raw.extract::<(Bound<'_, PyBytes>, u16)>()?;
      let coeff = u1024::checked_from_be_slice(bytes.as_bytes()).ok_or_else(bad_sample)?;
      Ok(Scaled::new(
        Large::from_repr(coeff).ok_or_else(bad_sample)?,
        scale,
      ))
    },
  )?;
  #[cfg(any(feature = "alloc", feature = "std"))]
  {
    type Boxed = Decimal<U10, U8, Int<U256, Box<[u64; 4]>>>;
    type Inline = Decimal<U10, U8, Int<U256>>;
    pair::<Scaled<Boxed>>(
      module,
      "boxed_quote",
      |py, x| (integer(py, x.value().to_inline().into_repr())?, x.scale()).into_py_any(py),
      |raw| {
        let (bytes, scale) = raw.extract::<(Bound<'_, PyBytes>, u16)>()?;
        let coeff = Int::<U256>::checked_from_be_slice(bytes.as_bytes()).ok_or_else(bad_sample)?;
        let amount = Inline::from_repr(coeff).ok_or_else(bad_sample)?;
        Ok(Scaled::new(Boxed::from_inline(amount), scale))
      },
    )?;

    type DynBoxed = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
    type DynGrowable = karat::GrowableDecimal<karat::typenum::U4096>;
    pair::<DynBoxed>(
      module,
      "dyn_boxed",
      |py, x| {
        let (coeff, scale) = x.into_parts();
        (integer(py, coeff)?, scale).into_py_any(py)
      },
      |raw| {
        let (bytes, scale) = raw.extract::<(Bound<'_, PyBytes>, i32)>()?;
        let coeff = Int::<U256, Box<[u64; 4]>>::checked_from_be_slice(bytes.as_bytes())
          .ok_or_else(bad_sample)?;
        DynBoxed::from_parts(coeff, scale).map_err(|_| bad_sample())
      },
    )?;
    pair::<DynGrowable>(
      module,
      "dyn_growable",
      |py, x| (x.to_string(), x.scale()).into_py_any(py),
      |raw| {
        let (text, scale) = raw.extract::<(String, i32)>()?;
        let v = DynGrowable::parse(&text).map_err(|_| bad_sample())?;
        if v.scale() != scale {
          return Err(bad_sample());
        }
        Ok(v)
      },
    )?;
  }
  pair::<DynamicDecimal<U18, i64>>(
    module,
    "dyn_i64",
    |py, x| x.into_parts().into_py_any(py),
    |raw| {
      let (coeff, scale) = raw.extract::<(i64, i32)>()?;
      DynamicDecimal::<U18, i64>::from_parts(coeff, scale).map_err(|_| bad_sample())
    },
  )?;
  pair::<DynamicDecimal<U18, u64>>(
    module,
    "dyn_u64",
    |py, x| x.into_parts().into_py_any(py),
    |raw| {
      let (coeff, scale) = raw.extract::<(u64, i32)>()?;
      DynamicDecimal::<U18, u64>::from_parts(coeff, scale).map_err(|_| bad_sample())
    },
  )?;
  pair::<DynamicDecimal<U76, Int<U256>>>(
    module,
    "dyn_i256",
    |py, x| {
      let (coeff, scale) = x.into_parts();
      (integer(py, coeff)?, scale).into_py_any(py)
    },
    |raw| {
      let (bytes, scale) = raw.extract::<(Bound<'_, PyBytes>, i32)>()?;
      let coeff = Int::<U256>::checked_from_be_slice(bytes.as_bytes()).ok_or_else(bad_sample)?;
      DynamicDecimal::<U76, Int<U256>>::from_parts(coeff, scale).map_err(|_| bad_sample())
    },
  )?;
  Ok(())
}

fn floats(module: &Bound<'_, PyModule>) -> PyResult<()> {
  macro_rules! format {
    ($($name:literal => $ty:ty),+) => {$(
      pair::<$ty>(module, $name, |py, x| x.to_bits().into_py_any(py),
        |raw| <$ty>::try_from_bits(raw.extract()?).map_err(|_| bad_sample()))?;
    )+};
  }
  format!("e2m1" => f4e2m1, "e2m3" => f6e2m3, "e3m2" => f6e3m2,
          "e4m3" => f8e4m3, "e5m2" => f8e5m2, "bf16" => bf16, "half" => aliases::f16,
          "extended" => f80, "quad" => aliases::f128);
  type Packed = Float<U15, U64, X87, [u8; 10]>;
  pair::<Packed>(
    module,
    "packed",
    |py, x| Ok(PyBytes::new(py, &x.to_bits()).into_any().unbind()),
    |raw| {
      let bytes = raw
        .cast::<PyBytes>()?
        .as_bytes()
        .try_into()
        .map_err(|_| bad_sample())?;
      Ok(Packed::from_bits(bytes))
    },
  )?;
  Ok(())
}

// No conversion in the other direction with the same type is part of a timed call.
macro_rules! timed {
  ($($ty:ty => $read:ident, $write:ident);+ $(;)?) => {
    $(
      #[pyfunction]
      fn $read(value: $ty) -> bool {
        black_box(value) == <$ty>::MAX
      }

      #[pyfunction]
      fn $write() -> $ty {
        black_box(<$ty>::MAX)
      }
    )+

    fn timings(module: &Bound<'_, PyModule>) -> PyResult<()> {
      $(
        module.add_function(wrap_pyfunction!($read, module)?)?;
        module.add_function(wrap_pyfunction!($write, module)?)?;
      )+
      Ok(())
    }
  };
}

timed! {
  Uint<U64> => read64, write64;
  Uint<U128> => read128, write128;
  Uint<U256> => read256, write256;
  Price => read_price_max, write_price_max;
}

#[pymodule]
fn karat_python(module: &Bound<'_, PyModule>) -> PyResult<()> {
  integers(module)?;
  sequences(module)?;
  decimals(module)?;
  floats(module)?;
  timings(module)?;
  module.add("abi3", cfg!(feature = "abi3-py39"))?;
  module.add("heap", cfg!(any(feature = "alloc", feature = "std")))
}
