'use strict';

// Install the counters before loading the module, since its glue can cache intrinsics.
const assert = require('node:assert/strict');
const { resolve } = require('node:path');
const typed = Object.getPrototypeOf(Uint8Array.prototype);
const big = Object.getOwnPropertyDescriptor(BigInt.prototype, 'toString');
const code = Object.getOwnPropertyDescriptor(String.prototype, 'charCodeAt');
const set = Object.getOwnPropertyDescriptor(typed, 'set');

let watch;
let visits = 0;
let fail = false;
let cases = 0;
const marker = 'unexpected-808173';

function observe(value, call, expected) {
  watch = value;
  visits = 0;
  try {
    call(value);
    assert.equal(visits, expected);
    cases++;
  } finally {
    watch = undefined;
  }
}

function rejects(fn, reason) {
  return x => assert.throws(() => fn(x), error =>
    Object.getPrototypeOf(error) === Error.prototype && error.message === reason);
}

try {
  BigInt.prototype.toString = function (...args) {
    if (this === watch) {
      visits++;
      if (fail) throw new Error(marker);
    }
    return Reflect.apply(big.value, this, args);
  };
  String.prototype.charCodeAt = function (...args) {
    if (this === watch) {
      visits++;
      if (fail) return NaN;
    }
    return Reflect.apply(code.value, this, args);
  };
  typed.set = function (...args) {
    if (args[0] === watch) {
      visits++;
      if (fail) throw new Error(marker);
    }
    return Reflect.apply(set.value, this, args);
  };

  const w = require(resolve(process.argv[2]));
  observe(123n, x => assert.equal(w.wei(x), x), 1);
  observe(0n, x => assert.equal(w.int0(x), x), 0);
  observe(0n, rejects(w.payment, 'a nonzero integer is required'), 0);
  observe('87.25', x => assert.equal(w.price(x), x), 5);
  observe(Uint8Array.of(15, 170), x => assert.deepEqual(w.flags(x), x), 1);

  const huge = 10n ** 999999n;
  const range = 'the value is outside the range of the type';
  for (const read of [w.int7, w.int128, w.change, w.int131072]) {
    observe(huge, rejects(read, range), 0);
    observe(-huge, rejects(read, range), 0);
  }
  for (const read of [w.uint7, w.uint128, w.wei, w.uint131072]) {
    observe(huge, rejects(read, range), 0);
    observe(-huge, rejects(read, 'an unsigned value cannot be negative'), 0);
  }

  const long = '0'.repeat(8 * 1024 * 1024);
  const size = 'the length does not match the type';
  const shared = 'a shared buffer cannot be read as a value';
  const bytes = new Uint8Array(8 * 1024 * 1024);
  const common = new Uint8Array(new SharedArrayBuffer(2));
  for (const read of [w.price, w.quote, w.tick]) {
    observe(long, rejects(read, 'the string exceeds the limit for this type'), 0);
  }
  for (const read of [w.hash, w.address]) observe(long, rejects(read, size), 0);
  if (w.key_from_base58) {
    const tooLong = 'the string exceeds the limit for this type';
    for (const [read, bytes, cap] of [
      [w.key_from_base58, 32, 44],
      [w.bytes_from_base58, 32, 44],
      [w.signature_from_base58, 64, 88],
    ]) {
      observe('1'.repeat(bytes - 1), rejects(read, size), 0);
      observe('1'.repeat(bytes), read, bytes);
      observe('1'.repeat(cap), rejects(read, size), cap);
      observe('1'.repeat(cap + 1), rejects(read, tooLong), 0);
      observe(long, rejects(read, tooLong), 0);
    }
    observe('1', rejects(w.empty_from_base58, tooLong), 0);
    observe('5Q', rejects(w.bit_from_base58, tooLong), 0);
    observe('15Q', w.nine_from_base58, 3);
  }
  for (const read of [w.flags, w.flag_bytes]) {
    observe(bytes, rejects(read, size), 0);
    observe(common, rejects(read, shared), 0);
  }

  fail = true;
  const conversion = 'the JavaScript conversion failed';
  observe(123n, rejects(w.wei, conversion), 1);
  observe('87.25', rejects(w.price, conversion), 1);
  observe('7b', () => rejects(w.wei, conversion)(123n), 1);
  observe(Uint8Array.of(0, 1), rejects(w.flags, 'the byte view is detached or out of bounds'), 1);
  fail = false;
  assert.equal(w.wei(123n), 123n);
  assert.equal(w.price('87.25'), '87.25');
  assert.deepEqual(w.flags(Uint8Array.of(0, 1)), Uint8Array.of(0, 1));
  console.log(`${cases} conversion-order and exception checks passed`);
} finally {
  Object.defineProperty(BigInt.prototype, 'toString', big);
  Object.defineProperty(String.prototype, 'charCodeAt', code);
  Object.defineProperty(typed, 'set', set);
}
