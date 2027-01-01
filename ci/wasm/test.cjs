'use strict';

const assert = require('node:assert/strict');
const { once } = require('node:events');
const { resolve } = require('node:path');
const { performance } = require('node:perf_hooks');
const { runInNewContext } = require('node:vm');
const { Worker } = require('node:worker_threads');

const w = require(resolve(process.argv[2]));
const tier = process.argv[3];
assert.ok(['inline', 'alloc', 'std', 'extended'].includes(tier));
assert.equal(w.client_features(), {
  inline: '', alloc: 'alloc', std: 'std', extended: 'alloc,std,eip55,bs58,zeroize,triomphe',
}[tier]);

const errors = {
  bigint: 'expected a JavaScript BigInt',
  string: 'expected a JavaScript string',
  number: 'expected a JavaScript Number',
  bytes: 'expected a Uint8Array',
  width: 'the bit width exceeds the JavaScript limit',
  long: 'the string exceeds the limit for this type',
  surrogate: 'the string contains an unpaired UTF-16 surrogate',
  ascii: 'the string must contain only ASCII characters',
  decimal: 'invalid decimal syntax',
  finite: 'a decimal cannot hold infinity or NaN',
  negative: 'an unsigned value cannot be negative',
  range: 'the value is outside the range of the type',
  inexact: 'the type cannot hold the value exactly',
  zero: 'a nonzero integer is required',
  scale: 'the decimal scale is out of range',
  length: 'the length does not match the type',
  high: 'bits above the width must be zero',
  hex: 'invalid hexadecimal prefix, digits or case',
  base58: 'invalid character in a Base58 string',
  checksum: 'invalid EIP-55 address checksum',
  shared: 'a shared buffer cannot be read as a value',
  view: 'the byte view is detached or out of bounds',
  memory: "copy the view out of this module's memory first",
  nan: 'NaN requires the raw float bits',
  infinity: 'this float format has no infinity',
};

let cases = 0;
function equal(got, expected) {
  assert.deepEqual(got, expected);
  cases++;
}

function fails(call, kind) {
  assert.ok(Object.hasOwn(errors, kind));
  assert.throws(call, e =>
    Object.getPrototypeOf(e) === Error.prototype && e.message === errors[kind]);
  equal(w.wei(1n), 1n);
}

function kinds() {
  let calls = 0;
  function poison() {
    calls++;
    throw new Error('marker-808173');
  }
  const obj = { valueOf: poison, toString: poison, [Symbol.toPrimitive]: poison };
  const proxy = new Proxy(new Uint8Array(2), { get: poison, getPrototypeOf: poison });
  const revoked = Proxy.revocable({}, {});
  revoked.revoke();
  const objects = [
    null, true, false, Symbol('marker-808173'), {}, [], obj, proxy, revoked.proxy,
    Object(1), Object('1'), Object(1n), Object.create(Uint8Array.prototype), poison,
  ];
  const types = { bigint: 1n, string: '1', number: 1, bytes: new Uint8Array(2) };
  const readers = {
    bigint: [w.wei, w.change, w.payment, w.offset, w.counter, w.position, w.nested],
    string: [w.price, w.quote, w.tick, w.rounded_price, w.dyn_i64, w.dyn_u64, w.dyn_i256, w.address, w.hash],
    number: [w.half, w.brain, w.e4m3, w.e5m2, w.e2m3, w.e3m2, w.e2m1],
    bytes: [w.digest, w.flags, w.half_bits, w.extended, w.quad],
  };
  if (tier === 'extended') {
    readers.string.push(w.recipient, w.lenient, w.key_from_base58, w.signature_from_base58,
      w.bytes_from_base58, w.key_to_base58);
    readers.bytes.push(w.bytes_to_base58);
  }
  for (const [kind, functions] of Object.entries(readers)) {
    for (const read of functions) {
      fails(() => read(), kind);
      for (const obj of objects) fails(() => read(obj), kind);
      for (const [other, value] of Object.entries(types)) {
        if (kind !== other) fails(() => read(value), kind);
      }
    }
  }
  equal(calls, 0);
  for (const n of [0, -0, 1, -1, 0.5, 2 ** 53, Infinity, NaN]) {
    fails(() => w.wei(n), 'bigint');
    fails(() => w.price(n), 'string');
  }
}

function integers() {
  for (const bits of [
    0, 1, 7, 8, 9, 12, 16, 31, 32, 33, 53, 63, 64, 65, 127, 128, 129, 255, 256,
    257, 4096, 65535, 65536, 65537, 131072,
  ]) {
    const u = bits === 256 ? w.wei : w['uint' + bits];
    const i = bits === 256 ? w.change : w['int' + bits];
    const end = 1n << BigInt(bits);
    const hi = bits ? end / 2n : 1n;
    const lo = bits ? -hi : 0n;
    equal(u(0n), 0n);
    equal(u(end - 1n), end - 1n);
    equal(i(lo), lo);
    equal(i(hi - 1n), hi - 1n);
    fails(() => u(-1n), 'negative');
    fails(() => u(end), 'range');
    fails(() => i(lo - 1n), 'range');
    fails(() => i(hi), 'range');
    for (const k of new Set([0, 4, 8, 16, 32, 53, 64, 128, 256, bits - 2, bits - 1])) {
      if (k < 0 || k >= bits) continue;
      const p = 1n << BigInt(k);
      for (const x of [p - 1n, p, p + 1n]) {
        if (x < end) equal(u(x), x);
        if (x < hi) equal(i(x), x);
        if (-x >= lo) equal(i(-x), -x);
      }
    }
  }
  for (const x of [-(1n << 255n), -1n, 0n, 9007199254740993n, (1n << 255n) - 1n]) {
    equal(w.integer_text(x), x.toString(10));
  }
  equal(w.minimum(), -(1n << 255n));
  equal(w.wei(9007199254740993n), 9007199254740993n);
  equal(w.padded(-64n), -64n);
  equal(w.padded(-1n), -1n);
  equal(w.payment((1n << 256n) - 1n), (1n << 256n) - 1n);
  equal(w.offset(-64n), -64n);
  equal(w.unit(-1n), -1n);
  equal(w.unsigned_unit(1n), 1n);
  for (const read of [w.payment, w.offset, w.unit, w.unsigned_unit, w.nested]) {
    fails(() => read(0n), 'zero');
  }
  fails(() => w.unit(1n), 'range');
  fails(() => w.offset(-65n), 'range');
  fails(() => w.payment(-1n), 'negative');
  fails(() => w.payment(1n << 256n), 'range');
  equal(w.nested(-17n), -17n);
  equal(w.counter(8n), 8n);
  equal(w.position(-9n), -9n);
  fails(() => w.counter(-1n), 'negative');
  fails(() => w.counter(1n << 256n), 'range');
  fails(() => w.position(1n << 255n), 'range');
  fails(() => w.nested(64n), 'range');
  fails(() => w.too_wide(0n), 'width');
  fails(() => w.too_wide_output(), 'width');
  fails(() => w.too_many_bits(new Uint8Array()), 'width');
  fails(() => w.too_many_bytes_output(), 'width');
  fails(() => w.too_long_hash('0x'), 'width');
  fails(() => w.too_long_hash_output(), 'width');
}

function amounts() {
  equal(w.price('12.3400'), '12.34');
  equal(w.quote('12.3400'), '12.3400');
  equal(w.tick('123400e-4'), '12.3400');
  equal(w.rounded_price('-12.3400'), '-12.34');
  equal(w.quote_parts('12.3400'), '1234000000@4');
  equal(w.quote_parts('-.00000001'), '-1@8');
  equal(w.quote_parts('1.000000000'), '100000000@9');
  equal(w.quote_parts('-0.00'), '0@2');
  equal(w.price('+1_23.4_5'), '123.45');
  equal(w.fraction('.01'), '0.01');
  equal(w.whole('99.0'), '99');
  equal(w.unsigned_price('9999999999.99999999'), '9999999999.99999999');
  fails(() => w.unsigned_price('-0.0'), 'negative');
  fails(() => w.fraction('1'), 'range');
  fails(() => w.whole('1.1'), 'inexact');
  for (const read of [w.price, w.quote, w.tick, w.rounded_price]) {
    for (const s of ['', '1..2', 'marker-808173', '1\u0000', ' 1', '1e']) {
      fails(() => read(s), 'decimal');
    }
    for (const s of ['NaN', '-inf', 'Infinity']) fails(() => read(s), 'finite');
    for (const s of ['1.000000001', '1.000000005', '1e-999999999999999999999']) {
      fails(() => read(s), 'inexact');
    }
    fails(() => read('10000000000'), 'range');
    fails(() => read('1e9999999999999999999999'), 'range');
    for (const s of ['\ud800', '1\udfff', '\ud8000', '\udc00\ud800', 'é\ud800']) {
      fails(() => read(s), 'surrogate');
    }
    for (const s of ['é', '1\ud83d\ude80', '\ufffd']) fails(() => read(s), 'ascii');
  }
  equal(w.price('0'.repeat(27)), '0');
  fails(() => w.price('0'.repeat(28)), 'long');
  fails(() => w.price('0'.repeat(27) + '\ud800'), 'long');
  equal(w.quote('0'.repeat(65554)), '0');
  fails(() => w.quote('0'.repeat(65555)), 'long');
  equal(w.quote('0e-65535'), '0.' + '0'.repeat(65535));
  fails(() => w.quote('0e-65536'), 'scale');
  equal(w.price('0e-65536'), '0');
  const quote = w.hidden_scale();
  equal(quote, '1.25');
  equal(w.quote_parts(quote), '125000000@2');
  const largest = '9'.repeat(308) + '.' + '0'.repeat(65535);
  equal(w.large_quote(largest), largest);
  equal(w.large_quote('0'.repeat(65852)), '0');
  fails(() => w.large_quote('0'.repeat(65853)), 'long');

  // DynamicDecimal: exact string round-trip preserving trailing zeros and negative scale.
  equal(w.dyn_i64('12.3400'), '12.3400');
  equal(w.dyn_i64('0.00'), '0.00');
  equal(w.dyn_i64('-5.000'), '-5.000');
  equal(w.dyn_i64('1E+3'), '1e3');
  equal(w.dyn_u64('12.3400'), '12.3400');
  equal(w.dyn_i256('1' + '0'.repeat(70) + '.00'), '1' + '0'.repeat(70) + '.00');
  fails(() => w.dyn_u64('-0.0'), 'negative');
  fails(() => w.dyn_i64('1' + '0'.repeat(18)), 'range');
  fails(() => w.dyn_i64('1e2147483649'), 'scale');
  for (const read of [w.dyn_i64, w.dyn_u64, w.dyn_i256]) {
    for (const s of ['', '1..2', ' 1', '1e']) fails(() => read(s), 'decimal');
    for (const s of ['NaN', '-inf', 'Infinity']) fails(() => read(s), 'finite');
    for (const s of ['\ud800', '1\udfff']) fails(() => read(s), 'surrogate');
    for (const s of ['é', '1\ud83d\ude80']) fails(() => read(s), 'ascii');
  }
  fails(() => w.dyn_i64('0'.repeat(4097)), 'long');
}

const checked = '0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed';
const lower = checked.toLowerCase();
const mixed = lower.slice(0, -1) + 'D';
const hex = s => Uint8Array.from(Buffer.from(s, 'hex'));

function hashes() {
  const raw = Uint8Array.from({ length: 32 }, (_, i) => i);
  const text = '0x' + Buffer.from(raw).toString('hex');
  equal(w.hash(text.toUpperCase()), text);
  equal(w.hash_text(raw), text);
  equal(w.hash_bytes(text), raw);
  equal(w.empty_hash('0X'), '0x');
  fails(() => w.empty_hash(''), 'length');
  equal(w.short_hash('0X0aBc'), '0x0abc');
  fails(() => w.short_hash('0x1000'), 'high');
  fails(() => w.short_hash('0x0ab'), 'length');
  fails(() => w.short_hash('0x0abg'), 'hex');
  fails(() => w.short_hash('xx0abc'), 'hex');
  fails(() => w.short_hash('0x0ab\udfff'), 'surrogate');
  equal(w.address(checked), lower);
  equal(w.address(mixed), lower);
  equal(w.address(checked.toUpperCase()), lower);
  fails(() => w.address(lower.slice(2)), 'length');
  const long = '0x' + 'a5'.repeat(16384);
  equal(w.large_hash(long), long);
  if (tier === 'extended') {
    for (const s of [
      checked, '0x52908400098527886E0F7030069857D2E4169EE7',
      '0xde709f2102306220921060314715629080e2fb77',
    ]) {
      equal(w.recipient(s), s);
      equal(w.lenient(s), s);
      equal(w.lenient(s.toUpperCase()), s);
    }
    equal(w.lenient(lower), checked);
    fails(() => w.recipient(lower), 'checksum');
    fails(() => w.recipient(mixed), 'checksum');
    fails(() => w.lenient(mixed), 'checksum');
    fails(() => w.recipient(checked.toUpperCase()), 'hex');
    fails(() => w.recipient(lower.slice(0, -1) + 'g'), 'hex');
    fails(() => w.lenient(lower.slice(2)), 'length');
  } else {
    equal(w.recipient, undefined);
    equal(w.lenient, undefined);
  }
}

function base58() {
  if (tier !== 'extended') {
    equal(Object.getOwnPropertyNames(w).filter(name => name.includes('base58')), []);
    return;
  }

  const system = '1'.repeat(32);
  const token = 'TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA';
  const tokenHex = '06ddf6e1d765a193d9cbe146ceeb79ac1cb485ed5f5b37913a8cf5857eff00a9';
  const signature =
    '5VERv8NMvzbJMEkV8xnrLkEaWRtSz9CosKDYjCJjBRnbJLgp8uirBgmQpjKhoR4tjF3ZpRzrFmBV6UjKdiSZkQUW';
  const signatureHex = 'e069ef2fbe487298f22ffecbed57a45de555160d7152f1f9c3269cde05e428fc' +
    'aa5e622f727c45cbd5446af507ae6394cab8e3a4e0787289698822583b479c0f';
  for (const [text, raw] of [[system, '00'.repeat(32)], [token, tokenHex]]) {
    equal(w.key_from_base58(text), '0x' + raw);
    equal(w.key_to_base58('0x' + raw), text);
    equal(w.bytes_from_base58(text), hex(raw));
    equal(w.bytes_to_base58(hex(raw)), text);
  }
  equal(w.signature_from_base58(signature), '0x' + signatureHex);
  equal(w.signature_to_base58('0x' + signatureHex), signature);
  fails(() => w.hash(token), 'length');
  fails(() => w.digest(token), 'bytes');

  const alphabet = '123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz';
  for (const [size, cap, decode, encode] of [
    [32, 44, w.key_from_base58, w.key_to_base58],
    [64, 88, w.signature_from_base58, w.signature_to_base58],
  ]) {
    const lengths = new Set();
    for (let zeros = 0; zeros <= size; zeros++) {
      const raw = '0x' + '00'.repeat(zeros) + 'ff'.repeat(size - zeros);
      let value = BigInt(raw);
      let digits = '';
      for (let i = 0; i < cap && value !== 0n; i++) {
        digits = alphabet[Number(value % 58n)] + digits;
        value /= 58n;
      }
      equal(value, 0n);
      const text = '1'.repeat(zeros) + digits;
      lengths.add(text.length);
      equal(decode(text), raw);
      equal(encode(raw), text);
    }
    for (let n = 0; n <= cap + 2; n++) {
      equal(lengths.has(n), size <= n && n <= cap);
      if (n !== size) fails(() => decode('1'.repeat(n)), n > cap ? 'long' : 'length');
    }
    fails(() => decode('z'.repeat(cap)), 'length');
    for (const c of ['0', 'O', 'I', 'l', ' ', '\0']) {
      fails(() => decode('1'.repeat(size - 1) + c), 'base58');
    }
    for (const c of ['é', '\ud83d\ude80']) {
      fails(() => decode('1'.repeat(size - 1) + c), 'ascii');
    }
    for (const c of ['\ud800', '\udfff']) {
      fails(() => decode('1'.repeat(cap - 1) + c), 'surrogate');
      fails(() => decode('1'.repeat(cap) + c), 'long');
    }
  }
  equal(w.empty_from_base58(''), new Uint8Array());
  equal(w.empty_to_base58(new Uint8Array()), '');
  fails(() => w.empty_from_base58('1'), 'long');
  equal(w.bit_from_base58('2'), '0x01');
  equal(w.bit_to_base58('0x01'), '2');
  fails(() => w.bit_from_base58('3'), 'high');
  fails(() => w.bit_from_base58('5Q'), 'long');
  equal(w.nine_from_base58('15Q'), '0x00ff');
  equal(w.nine_to_base58('0x00ff'), '15Q');
  equal(w.twelve_from_base58('2Dc'), hex('0fff'));
  equal(w.twelve_to_base58(hex('0fff')), '2Dc');
  fails(() => w.twelve_from_base58('2Dd'), 'high');
  const wide = new Uint8Array(16384);
  equal(w.wide_from_base58('1'.repeat(wide.length)), wide);
  equal(w.wide_to_base58(wide), '1'.repeat(wide.length));
  fails(() => w.wide_from_base58('1'.repeat(22376)), 'long');
  fails(() => w.oversized_from_base58(''), 'width');
  fails(() => w.oversized_to_base58(), 'width');
}

function views() {
  const want = Uint8Array.of(15, 170);
  equal(w.flag_value(want), 0x0faa);
  equal(w.flag_pattern(), want);
  for (const reader of [w.flags, w.flag_bytes]) {
    const raw = Uint8Array.of(1, 15, 170, 2);
    const view = raw.subarray(1, 3);
    const result = reader(view);
    equal(result, want);
    view[0] = 0;
    equal(result, want);
    result[1] = 0;
    equal(view[1], 170);
    equal(reader(Buffer.from(want)), want);
    const foreign = runInNewContext('Uint8Array.of(0x0f, 0xaa)');
    for (const key of [
      'length', 'buffer', 'byteOffset', 'byteLength', 'constructor', Symbol.toStringTag,
      Symbol.iterator,
    ]) {
      Object.defineProperty(foreign, key, { get() { throw Error('shadow'); } });
    }
    equal(reader(foreign), want);
    const fake = new Uint8ClampedArray(2);
    Object.defineProperty(fake, Symbol.toStringTag, { value: 'Uint8Array' });
    for (const bad of [
      fake, new Int8Array(2), new Uint16Array(1), new DataView(raw.buffer),
      [15, 170], new Proxy(want, {}), { length: 2, 0: 15, 1: 170 },
    ]) {
      fails(() => reader(bad), 'bytes');
    }
    fails(() => reader(Uint8Array.of(16, 0)), 'high');
    for (const n of [0, 1, 3, 8 * 1024 * 1024]) {
      const wrong = new Uint8Array(n);
      Object.defineProperty(wrong, 'length', { value: 2 });
      fails(() => reader(wrong), 'length');
    }
    const rab = new ArrayBuffer(2, { maxByteLength: 16 });
    const tracking = new Uint8Array(rab);
    tracking.set(want);
    equal(reader(tracking), want);
    rab.resize(3);
    fails(() => reader(tracking), 'length');
    const alias = new Uint8Array(w.client_memory().buffer, 0, 2);
    fails(() => reader(alias), 'memory');
  }
  const memory = w.client_memory();
  const alias = new Uint8Array(memory.buffer, 0, 2);
  const proto = Object.getPrototypeOf(memory);
  // Keep the glue's static strings readable even if it consults the shadow.
  const decoy = memory.buffer.slice(0);
  fails(() => {
    Object.defineProperty(memory, 'buffer', { configurable: true, value: decoy });
    try {
      return w.flags(alias);
    } finally {
      delete memory.buffer;
    }
  }, 'memory');
  fails(() => {
    const shadow = Object.create(proto, { buffer: { get() { return decoy; } } });
    Object.setPrototypeOf(memory, shadow);
    try {
      return w.flag_bytes(alias);
    } finally {
      Object.setPrototypeOf(memory, proto);
    }
  }, 'memory');
  const emptyAlias = new Uint8Array(memory.buffer, 0, 0);
  const saved = w.flags(want);
  memory.grow(1);
  equal(w.flags(saved), want);
  fails(() => w.flags(alias), 'length');
  fails(() => w.empty_bytes(emptyAlias), 'view');
  fails(() => w.flags(new Uint8Array(memory.buffer, 0, 2)), 'memory');
  equal(w.digest(new Uint8Array(32)), new Uint8Array(32));
  const large = new Uint8Array(16384).fill(0xc3);
  equal(w.large_bytes(large), large);
  for (const reader of [w.empty_bytes, w.empty_bits]) {
    equal(reader(new Uint8Array()), new Uint8Array());
    fails(() => reader(new Uint8Array(1)), 'length');
    const detached = new Uint8Array();
    structuredClone(detached.buffer, { transfer: [detached.buffer] });
    fails(() => reader(detached), 'view');
    const rab = new ArrayBuffer(2, { maxByteLength: 8 });
    const past = new Uint8Array(rab, 2, 0);
    rab.resize(0);
    fails(() => reader(past), 'view');
    fails(() => reader(new Uint8Array(new SharedArrayBuffer(0))), 'shared');
  }
  const shared = new Uint8Array(new SharedArrayBuffer(2));
  Object.defineProperty(shared, 'buffer', { value: new ArrayBuffer(2) });
  fails(() => w.flags(shared), 'shared');
  const growable = new Uint8Array(new SharedArrayBuffer(2, { maxByteLength: 8 }));
  fails(() => w.flags(growable), 'shared');
  const foreign = runInNewContext('new Uint8Array(new SharedArrayBuffer(2))');
  fails(() => w.flags(foreign), 'shared');
}

async function changingBytes() {
  const data = new Uint8Array(new SharedArrayBuffer(2));
  const state = new Int32Array(new SharedArrayBuffer(8));
  const worker = new Worker(resolve(__dirname, 'writer.cjs'), { workerData: { data, state } });
  const done = once(worker, 'exit', { signal: AbortSignal.timeout(10000) });
  try {
    const result = Atomics.wait(state, 0, 0, 5000);
    assert.notEqual(result, 'timed-out');
    assert.ok(Atomics.load(state, 0) > 0);
    for (let i = 0; i < 100; i++) fails(() => w.flags(data), 'shared');
  } finally {
    Atomics.store(state, 1, 1);
    try {
      const [status] = await done;
      equal(status, 0);
    } finally {
      await worker.terminate();
    }
  }
}

function storage() {
  if (tier === 'inline') {
    equal(w.boxed, undefined);
    return;
  }
  const full = (1n << 65536n) - 1n;
  equal(w.boxed(full), full);
  equal(w.shared(-1n << 255n), -1n << 255n);
  fails(() => w.shared(0n), 'zero');
  equal(w.boxed_quote('18.44674407370955162100'), '18.44674407370955162100');
  equal(w.dyn_boxed('-12.3400'), '-12.3400');
  equal(w.dyn_boxed('1E+3'), '1e3');
  equal(w.dyn_growable('12.3400'), '12.3400');
  equal(w.dyn_growable('1E+3'), '1e3');
  const wideDyn = '9'.repeat(350) + '.' + '0'.repeat(50);
  equal(w.dyn_growable(wideDyn), wideDyn);
  // The longest texts of sixteen words and of seventeen.
  for (const digits of [((1n << 1024n) - 1n).toString(), '9'.repeat(309)]) {
    const text = `-${digits}e-2147483647`;
    equal(w.dyn_growable(text), text);
  }
  const longDyn = '9'.repeat(70000) + '.5';
  equal(w.dyn_long(longDyn), longDyn);
  fails(() => w.dyn_long('0'.repeat(131105)), 'long');
  fails(() => w.dyn_growable('NaN'), 'finite');
  fails(() => w.dyn_growable('1e2147483649'), 'scale');
  equal(w.boxed_address(mixed), lower);
  equal(w.rc_flags(hex('0faa')), hex('0faa'));
  if (w.atomic_pointers()) {
    equal(w.arc_bytes(new Uint8Array(32).fill(7)), new Uint8Array(32).fill(7));
    if (tier === 'extended') equal(w.triomphe_int(-19n), -19n);
  }
}

// Evaluate the format fields directly. Each integer significand and its scaled
// value are exactly representable by a JavaScript number.
function number(raw, e, m, specials) {
  const sign = raw >> (e + m) ? -1 : 1;
  const last = (1 << e) - 1;
  const exponent = (raw >> m) & last;
  const bit = 1 << m;
  const tail = raw & (bit - 1);
  if (exponent === last) {
    if (specials === 'ieee') return tail ? NaN : sign * Infinity;
    if (specials === 'nan' && tail === bit - 1) return NaN;
  }
  const bias = (1 << (e - 1)) - 1;
  const significand = exponent ? bit + tail : tail;
  return sign * significand * 2 ** (Math.max(exponent, 1) - bias - m);
}

function floats() {
  for (const [name, e, m, specials] of [
    ['half', 5, 10, 'ieee'], ['brain', 8, 7, 'ieee'], ['e4m3', 4, 3, 'nan'],
    ['e5m2', 5, 2, 'ieee'], ['e2m3', 2, 3], ['e3m2', 3, 2], ['e2m1', 2, 1],
  ]) {
    const echo = w[name];
    const encode = w['encode_' + name];
    const decode = w['decode_' + name];
    const count = 1 << (1 + e + m);
    for (let raw = 0; raw < count; raw++) {
      const n = number(raw, e, m, specials);
      const wire = count > 256 ? Uint8Array.of(raw >> 8, raw & 255) : Uint8Array.of(raw);
      if (Number.isNaN(n)) {
        fails(() => decode(wire), 'nan');
      } else {
        equal(decode(wire), n);
        equal(encode(n), wire);
        equal(echo(n), n);
      }
    }
    fails(() => echo(NaN), 'nan');
    fails(() => echo(0.1), 'inexact');
    fails(() => echo(Number.MIN_VALUE), 'inexact');
    fails(() => echo(Number.MAX_VALUE), 'range');
    fails(() => echo(-Number.MAX_VALUE), 'range');
    if (specials !== 'ieee') {
      fails(() => echo(Infinity), 'infinity');
      fails(() => echo(-Infinity), 'infinity');
    }
    if (count < 256) fails(() => decode(Uint8Array.of(count)), 'high');
  }
  equal(Object.is(w.half(-0), -0), true);
  equal(w.half_bits(hex('7c01')), hex('7c01'));
  fails(() => w.half(1 + 2 ** -11), 'inexact');
  fails(() => w.extended(new Uint8Array(9)), 'length');
  fails(() => w.quad(new Uint8Array(17)), 'length');
  for (const pattern of [
    '00000000000000000000', '80000000000000000000', '00000000000000000001',
    '00008000000000000000', '00010000000000000001', '3fff8000000000000000',
    '3fff8000000000000001', '7ffeffffffffffffffff', '7fff8000000000000000',
    'ffff8000000000000001', '7fff0000000000000000', 'ffffffffffffffffffff',
  ]) {
    equal(w.extended(hex(pattern)), hex(pattern));
    equal(w.packed(hex(pattern)), hex(pattern));
  }
  equal(w.extended_one(), hex('3fff8000000000000001'));
  for (const pattern of [
    '00000000000000000000000000000000', '80000000000000000000000000000000',
    '00000000000000000000000000000001', '3fff0000000000000000000000000000',
    '3fff0000000000000000000000000001', '7ffeffffffffffffffffffffffffffff',
    '7fff0000000000000000000000000000', 'ffff0000000000000000000000000001',
    '7fff8000000000000000000000000001',
  ]) {
    equal(w.quad_pattern(hex(pattern)), pattern);
    equal(w.quad(hex(pattern)), hex(pattern));
  }
}

function timings() {
  for (const [label, read, write, x] of [
    ['64 bits', w.read64, w.write64, (1n << 64n) - 1n],
    ['128 bits', w.read128, w.write128, (1n << 128n) - 1n],
    ['256 bits', w.read256, w.write256, (1n << 256n) - 1n],
    ['price', w.read_price, w.write_price, '9999999999.99999999'],
  ]) {
    equal(read(x), true);
    equal(write(), x);
    const start = performance.now();
    let ok = true;
    for (let i = 0; i < 10000; i++) ok = read(x) && ok;
    const middle = performance.now();
    let value;
    for (let i = 0; i < 10000; i++) value = write();
    const end = performance.now();
    equal(ok, true);
    equal(value, x);
    console.log(`${tier} ${label}, 10,000 reads ${(middle - start).toFixed(2)} ms, ` +
      `10,000 writes ${(end - middle).toFixed(2)} ms`);
  }
}

async function main() {
  kinds();
  integers();
  amounts();
  hashes();
  base58();
  views();
  await changingBytes();
  storage();
  floats();
  timings();
  assert.ok(cases > 300000);
  console.log(`${tier} passed ${cases} checks`);
}

main().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
