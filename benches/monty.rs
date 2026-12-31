//! Each chain has 64 dependent operations. Warm rows start and end in the indicated form.
//! Product and square baselines use the same ordinary values or their exact encodings.

use std::{hint::black_box, time::Duration};

use criterion::{Criterion, SamplingMode, criterion_group, criterion_main};
use karat::{
  MontyParams, Uint,
  typenum::{U64, U128},
  u256, u512, u1024, u2048, u4096,
};

const STEPS: usize = 64;

fn bytes<const N: usize>(mut state: u64, top: u8) -> [u8; N] {
  let mut result = [0; N];
  for byte in &mut result {
    state = state
      .wrapping_mul(6_364_136_223_846_793_005)
      .wrapping_add(1);
    *byte = (state >> 56) as u8;
  }
  result[0] |= 1;
  result[N - 1] = top;
  result
}

macro_rules! width {
  ($c:ident, $uint:ty, $bits:literal) => {{
    type U = $uint;
    let m = black_box(U::from_le_bytes(bytes::<{ $bits / 8 }>(3, 0xc7)));
    let x = U::from_le_bytes(bytes::<{ $bits / 8 }>(11, 0x65));
    let y = U::from_le_bytes(bytes::<{ $bits / 8 }>(22, 0x43));
    let e = U::from_le_bytes(bytes::<{ $bits / 8 }>(61, 0xe9));
    let params = MontyParams::<U>::new(m);
    let p = black_box(&params);
    let a = p.encode(&x);
    let b = p.encode(&y);
    let inv = m.inv_ring().unwrap().wrapping_neg().wrapping_cast::<u64>();
    let radix = U::MAX.reduce_mod(&m) + U::ONE;
    let xr = x.mul_mod(&radix, &m);
    let yr = y.mul_mod(&radix, &m);
    assert_eq!(xr.mul_redc(&U::ONE, &m, inv), x);
    assert_eq!((a * b).to_uint(), x.mul_mod(&y, &m));
    assert_eq!(a.square().to_uint(), x.mul_mod(&x, &m));
    assert_eq!(a.inv().unwrap().to_uint(), x.inv_mod(&m).unwrap());
    assert_eq!(a.pow(&e).to_uint(), x.pow_mod(&e, &m));

    let mut group = $c.benchmark_group(concat!("monty-", stringify!($bits)));
    group.sampling_mode(SamplingMode::Flat);
    group.bench_function("setup", |bencher| {
      bencher.iter(|| MontyParams::<U>::new(black_box(m)))
    });
    group.bench_function("encode", |bencher| bencher.iter(|| p.encode(black_box(&x))));
    group.bench_function("decode", |bencher| bencher.iter(|| black_box(&a).to_uint()));
    group.bench_function("roundtrip", |bencher| {
      bencher.iter(|| p.encode(black_box(&x)).to_uint())
    });

    group.bench_function("product", |bencher| {
      bencher.iter(|| {
        let mut z = black_box(a);
        let factor = black_box(b);
        for _ in 0..STEPS {
          z = z * factor;
        }
        z
      })
    });
    group.bench_function("product_roundtrip", |bencher| {
      bencher.iter(|| {
        let mut z = p.encode(black_box(&x));
        let factor = black_box(b);
        for _ in 0..STEPS {
          z = z * factor;
        }
        z.to_uint()
      })
    });
    group.bench_function("mul_mod", |bencher| {
      bencher.iter(|| {
        let mut z = black_box(x);
        let factor = black_box(y);
        let modulus = black_box(&m);
        for _ in 0..STEPS {
          z = z.mul_mod(&factor, modulus);
        }
        z
      })
    });
    group.bench_function("mul_redc", |bencher| {
      bencher.iter(|| {
        let mut z = black_box(xr);
        let factor = black_box(yr);
        let modulus = black_box(&m);
        let inverse = black_box(inv);
        for _ in 0..STEPS {
          z = z.mul_redc(&factor, modulus, inverse);
        }
        z
      })
    });
    group.bench_function("square", |bencher| {
      bencher.iter(|| {
        let mut z = black_box(a);
        for _ in 0..STEPS {
          z = z.square();
        }
        z
      })
    });
    group.bench_function("square_roundtrip", |bencher| {
      bencher.iter(|| {
        let mut z = p.encode(black_box(&x));
        for _ in 0..STEPS {
          z = z.square();
        }
        z.to_uint()
      })
    });
    group.bench_function("square_mul_mod", |bencher| {
      bencher.iter(|| {
        let mut z = black_box(x);
        let modulus = black_box(&m);
        for _ in 0..STEPS {
          z = z.mul_mod(&z, modulus);
        }
        z
      })
    });
    group.bench_function("square_mul_redc", |bencher| {
      bencher.iter(|| {
        let mut z = black_box(xr);
        let modulus = black_box(&m);
        let inverse = black_box(inv);
        for _ in 0..STEPS {
          z = z.mul_redc(&z, modulus, inverse);
        }
        z
      })
    });
    group.bench_function("square_redc", |bencher| {
      bencher.iter(|| {
        let mut z = black_box(xr);
        let modulus = black_box(&m);
        let inverse = black_box(inv);
        for _ in 0..STEPS {
          z = z.square_redc(modulus, inverse);
        }
        z
      })
    });

    group.bench_function("inv", |bencher| bencher.iter(|| black_box(&a).inv()));
    group.bench_function("inv_mod", |bencher| {
      bencher.iter(|| black_box(&x).inv_mod(black_box(&m)))
    });
    group.bench_function("pow", |bencher| {
      bencher.iter(|| black_box(&a).pow(black_box(&e)))
    });
    group.bench_function("pow_mod", |bencher| {
      bencher.iter(|| black_box(&x).pow_mod(black_box(&e), black_box(&m)))
    });
    group.finish();
  }};
}

fn monty(c: &mut Criterion) {
  width!(c, Uint<U64>, 64);
  width!(c, Uint<U128>, 128);
  width!(c, u256, 256);
  width!(c, u512, 512);
  width!(c, u1024, 1024);
  width!(c, u2048, 2048);
  width!(c, u4096, 4096);
}

criterion_group! {
  name = chains;
  config = Criterion::default()
    .without_plots()
    .sample_size(25)
    .warm_up_time(Duration::from_millis(150))
    .measurement_time(Duration::from_millis(650))
    .nresamples(2_000);
  targets = monty
}
criterion_main!(chains);
