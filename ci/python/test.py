"""Check the two directions independently. Requires only CPython's standard library."""

import sys

mode = sys.argv[2]
force_python = "--python-decimal" in sys.argv
if force_python:
    # Select the fallback before either the script or the extension imports decimal.
    sys.modules.pop("decimal", None)
    sys.modules["_decimal"] = None

from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import decimal
from decimal import Decimal as D, localcontext
from importlib.util import module_from_spec, spec_from_file_location
import math
import operator
import random
import struct
import sysconfig
from threading import Barrier
from timeit import timeit
from types import FunctionType
import warnings


# Both implementations advertise decimal.Decimal for pickling.
if D is getattr(sys.modules.get("_decimal"), "Decimal", None):
    implementation = "_decimal"
else:
    import _pydecimal
    assert D is _pydecimal.Decimal
    implementation = "_pydecimal"
print(sys.version, mode, implementation, flush=True)
if mode in ("native", "abi3"):
    assert implementation == "_decimal", "this run requires the C decimal module"
if force_python:
    assert implementation == "_pydecimal"

spec = spec_from_file_location("karat_python", sys.argv[1])
k = module_from_spec(spec)
sys.modules[spec.name] = k
spec.loader.exec_module(k)
assert k.abi3 == (mode == "abi3")
assert bool(sysconfig.get_config_var("Py_GIL_DISABLED")) == (mode == "free")
if mode == "free":
    assert not sys._is_gil_enabled()

INTEGER = TypeError, "expected an int or an object with __index__"
AMOUNT = TypeError, "expected a decimal.Decimal or an int"
NUMBER = TypeError, "expected a float"
SEQUENCE = TypeError, "expected bytes or bytearray"
HASH = TypeError, "expected a str or bytes"
BYTES = TypeError, "expected bytes"
RANGE = OverflowError, "the value is outside the range of the type"
NEGATIVE = OverflowError, "an unsigned value cannot be negative"
SCALE = OverflowError, "the decimal scale exceeds 65535"
DYN_SCALE = OverflowError, "the decimal scale is outside i32"
INEXACT = ValueError, "the type cannot hold the value exactly"
NONFINITE = ValueError, "a decimal cannot hold infinity or NaN"
ZERO = ValueError, "a nonzero integer is required"
LENGTH = ValueError, "the length does not match the type"
HIGH = ValueError, "bits above the width must be zero"
HEX = ValueError, "invalid hexadecimal prefix or digits"
NAN = ValueError, "NaN requires the raw float bits"
INFINITY = ValueError, "this float format has no infinity"


def fails(error, fn, *args):
    kind, message = error
    try:
        fn(*args)
    except Exception as exc:
        assert type(exc) is kind and exc.args == (message,), (error, type(exc), exc.args)
    else:
        raise AssertionError(f"expected {kind.__name__} with {message!r}")


def pair(name):
    return getattr(k, "read_" + name), getattr(k, "write_" + name)


def same(got, expected):
    assert type(got) is type(expected)
    if type(expected) is D:
        assert got.as_tuple() == expected.as_tuple()
    elif type(expected) is float:
        assert struct.pack(">d", got) == struct.pack(">d", expected)
    else:
        assert got == expected


def writes(write, value, raw):
    same(write(raw), value)
    same(write(raw, "borrow"), value)


def directions(name, value, raw):
    read, write = pair(name)
    same(read(value), raw)
    writes(write, value, raw)


def threads():
    # Race the first lookups. Each worker has a different decimal context.
    start = Barrier(8)

    def worker(i):
        with localcontext() as ctx:
            ctx.prec = i + 1
            ctx.capitals = i % 2
            ctx.traps[decimal.Inexact] = True
            ctx.traps[decimal.Rounded] = True
            start.wait()
            same(k.read_u64(Index(i)), i.to_bytes(8, "big"))
            for j in range(200):
                directions("quote", D("1234567890.00000100"), (123456789000000100, 8))
                x = -(1 << (128 + i)) + j
                directions("i256", x, x.to_bytes(32, "big", signed=True))
                directions("hash12", "0x0abc", b"\x0a\xbc")
                fails(INEXACT, k.read_price, D("1.000000001"))

    with ThreadPoolExecutor(max_workers=8) as pool:
        list(pool.map(worker, range(8)))

    # Subsequent callers need no import permission.
    def call(read, obj):
        return read(obj)

    restricted = FunctionType(call.__code__, {"__builtins__": {}})
    same(restricted(k.read_u64, Index(5)), (5).to_bytes(8, "big"))
    same(restricted(k.read_price, D("1.5")), 150000000)

    # If a resize races a read, only the exact-length snapshot is admissible.
    array = bytearray(b"ab")
    ready = Barrier(2)

    def resize():
        ready.wait()
        for _ in range(5000):
            array[:] = b"xxx"
            array[:] = b"ab"

    with ThreadPoolExecutor(max_workers=1) as pool:
        future = pool.submit(resize)
        ready.wait()
        for _ in range(5000):
            try:
                same(k.read_bytes16(array), b"ab")
            except ValueError as exc:
                assert exc.args == (LENGTH[1],)
        future.result()


def integer_samples(bits, signed):
    hi = 1 << max(0, bits - signed)
    lo = -hi if signed and bits else 0
    if bits <= 16:
        return range(lo, hi)
    cases = {lo, lo + 1, -1 if signed else 0, 0, 1, hi - 2, hi - 1}
    for power in {0, 7, 8, 15, 16, 30, 31, 32, 52, 53, 63, 64, 65, 127, 128,
                  129, 255, 256, 511, 1023, 4095, bits // 2, bits - 2, bits - 1}:
        for n in range((1 << power) - 1, (1 << power) + 2):
            for value in (n, -n):
                if lo <= value < hi:
                    cases.add(value)
    rng = random.Random(bits + signed)
    for _ in range(16):
        cases.add(rng.randrange(lo, hi))
        start = rng.randrange(bits)
        run = ((1 << rng.randint(1, bits - start)) - 1) << start
        for value in (run, -run, hi - 1 - run):
            if lo <= value < hi:
                cases.add(value)
    return cases


def integers():
    if hasattr(sys, "get_int_max_str_digits"):
        assert sys.get_int_max_str_digits() == 640
    for n in (-2**63, -1, 0, 1, 2**63 - 1):
        directions("native", n, n)
    # PyO3 accepts bool for a native i64, even inside all three wrappers.
    same(k.read_native(True), 1)
    same(k.read_native(False), 0)
    for bits in (*range(17), 31, 32, 33, 53, 63, 64, 65, 127, 128, 129, 255, 256,
                 257, 511, 512, 513, 1024, 4096, 65535, 65536):
        for signed in (False, True):
            name = ("i" if signed else "u") + str(bits)
            read, write = pair(name)
            hi = 1 << max(0, bits - signed)
            lo = -hi if signed and bits else 0
            fails(RANGE, read, hi)
            fails(RANGE, read, lo - 1)
            nonzero = bits <= 16 or bits in (128, 129, 256, 65536)
            if nonzero:
                nz_read, nz_write = pair("nz" + name)
                fails(ZERO, nz_read, 0)
                fails(RANGE, nz_read, hi)
                fails(RANGE, nz_read, lo - 1)
            for x in integer_samples(bits, signed):
                raw = x.to_bytes((bits + 7) // 8, "big", signed=signed)
                same(read(x), raw)
                same(write(raw), x)
                if x in (lo, hi - 1):
                    same(write(raw, "borrow"), x)
                if nonzero and x != 0:
                    same(nz_read(x), raw)
                    same(nz_write(raw), x)
                    if x in (lo, hi - 1):
                        same(nz_write(raw, "borrow"), x)
    # Cross each 64-bit limb boundary without retaining a collection of wide values.
    for shift in range(64, 65536, 64):
        for x in ((1 << shift) - 1, 1 << shift, (1 << shift) + 1):
            raw = x.to_bytes(8192, "big")
            same(k.read_u65536(x), raw)
            same(k.write_u65536(raw), x)
            negative = (-x).to_bytes(8192, "big", signed=True)
            same(k.read_i65536(-x), negative)
            same(k.write_i65536(negative), -x)
    for name in ("padded", "saturating", "nested"):
        for x in range(-64, 64):
            if name == "nested" and x == 0:
                fails(ZERO, k.read_nested, 0)
            else:
                directions(name, x, x.to_bytes(1, "big", signed=True))
        fails(RANGE, pair(name)[0], -65)
        fails(RANGE, pair(name)[0], 64)
    directions("wrapping", (1 << 256) - 1, b"\xff" * 32)
    fails(RANGE, k.read_wrapping, -1)
    fails(RANGE, k.read_wrapping, 1 << 256)
    if k.heap:
        directions("boxed", 1 << 65535, b"\x80" + bytes(8191))
        directions("shared_nonzero", -(1 << 255), b"\x80" + bytes(31))
        fails(ZERO, k.read_shared_nonzero, 0)

    # Much larger than the widest target. Construct it without using the digit parser.
    million = 10 ** 999999
    for read in (k.read_u64, k.read_i128, k.read_u256, k.read_i65536, k.read_price,
                 k.read_large):
        fails(RANGE, read, million)
        fails(RANGE, read, -million)


def sequences():
    for bits in (*range(17), 160, 256, 65536):
        n = (bits + 7) // 8
        rb, wb = pair("bytes" + str(bits))
        rf, wf = pair("bits" + str(bits))
        rh, wh = pair("hash" + str(bits))
        for x in integer_samples(bits, False):
            raw = x.to_bytes(n, "big")
            text = "0x" + raw.hex()
            for read, write in ((rb, wb), (rf, wf)):
                same(read(raw), raw)
                same(read(bytearray(raw)), raw)
                same(write(raw), raw)
            same(rh(raw), raw)
            same(rh(text), raw)
            same(rh(text.upper()), raw)
            same(wh(raw), text)
        for bad in {n + 1, n - 1}:
            if bad < 0:
                continue
            for read in (rb, rf, rh):
                fails(LENGTH, read, bytes(bad))
            for read in (rb, rf):
                fails(LENGTH, read, bytearray(bad))
            fails(LENGTH, rh, "0x" + "00" * bad)
        if bits % 8:
            for high in range(bits, n * 8):
                raw = (1 << high).to_bytes(n, "big")
                for read in (rb, rf, rh):
                    fails(HIGH, read, raw)
                fails(HIGH, rh, "0x" + raw.hex())
    for name in ("bytes256", "bits256", "hash256"):
        raw = bytes(range(32))
        directions(name, "0x" + raw.hex() if name == "hash256" else raw, raw)
    if k.heap:
        directions("shared", "0x" + raw.hex(), raw)
    # One EIP-55 address and the same digits with a checksum error.
    address = "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed"
    raw = bytes.fromhex(address[2:])
    for text in (address, "0x5A" + address[4:], "0X" + address[2:]):
        same(k.read_hash160(text), raw)
        same(k.write_hash160(raw), address.lower())
    for text in ("0X0abc", "0x0Abc", "0x0ABC"):
        same(k.read_hash12(text), b"\x0a\xbc")
    for text in ("0y0000", "0x000g", "0X0ABG", "0x0_00",
                 "0x0\x0000", "0x0é00", "0x0\ud80000", "0x0\U0001f60000"):
        fails(HEX, k.read_hash12, text)
    fails(LENGTH, k.read_hash12, "0x0ab")
    fails(LENGTH, k.read_hash12, "f" * 1000000)
    for read in (k.read_bits12, k.read_bytes12, k.read_hash12, k.read_extended):
        fails(LENGTH, read, bytes(1000000))
    fails(LENGTH, k.read_bytes12, bytearray(1000000))


@contextmanager
def long_construction():
    # _pydecimal parses coefficient text through int. Leave the limit in force for reads.
    if implementation == "_decimal" or not hasattr(sys, "set_int_max_str_digits"):
        yield
        return
    limit = sys.get_int_max_str_digits()
    try:
        sys.set_int_max_str_digits(0)
        yield
    finally:
        sys.set_int_max_str_digits(limit)


def long_decimals():
    coefficient = (10**308 - 1).to_bytes(128, "big")
    with long_construction():
        exact = D("1." + "0" * 100000)
        inexact = D("1." + "0" * 100000 + "1")
        quote = D("1." + "0" * 65535)
        large = D("9" * 308 + "." + "0" * 65535)
        for write in (k.write_quote, k.write_tick):
            writes(write, quote, (100000000, 65535))
        writes(k.write_large, large, (coefficient, 65535))

    if hasattr(sys, "get_int_max_str_digits"):
        assert sys.get_int_max_str_digits() == 640
    for read in (k.read_price, k.read_rounded, k.read_unsigned):
        same(read(exact), 100000000)
        fails(INEXACT, read, inexact)
    for read in (k.read_quote, k.read_tick):
        same(read(quote), (100000000, 65535))
    same(k.read_large(large), (coefficient, 65535))

    # One integral digit and 639 or 640 fractional digits straddle the limit.
    same(k.write_quote((100000000, 639)), D("1." + "0" * 639))
    if implementation == "_pydecimal" and hasattr(sys, "get_int_max_str_digits"):
        try:
            D("1." + "0" * 640)
        except ValueError as exc:
            fails((ValueError, str(exc)), k.write_quote, (100000000, 640))
        else:
            raise AssertionError("expected the Python integer digit limit on construction")
    else:
        same(k.write_quote((100000000, 640)), D("1." + "0" * 640))


def decimals():
    # Only exact construction and tuple comparison, including when all traps are on.
    for name in ("price", "rounded", "unsigned"):
        directions(name, D("0"), 0)
        directions(name, D("9999999999.99999999"), 10**18 - 1)
        directions(name, D("0.00000001"), 1)
        read, write = pair(name)
        same(read(12), 1200000000)
        same(read(D("1.23000000000")), 123000000)
        same(read(D("123E+2")), 1230000000000)
        same(read(D("0E-999999")), 0)
        same(write(123000000), D("1.23"))
        if name != "unsigned":
            directions(name, D("-9999999999.99999999"), 1 - 10**18)
            same(read(D("-0.00")), 0)
            same(read(-9), -900000000)
    for name in ("quote", "tick"):
        read, write = pair(name)
        directions(name, D("12.3400"), (1234000000, 4))
        directions(name, D("-0.0000000100"), (-1, 10))
        directions(name, D("0.00"), (0, 2))
        same(read(D("-0.00")), (0, 2))
        same(read(D("123.400E+1")), (123400000000, 2))
        same(read(D("1E+4")), (10**12, 0))
        same(read(D("0E+999999")), (0, 0))
        same(read(1), (100000000, 0))
        fails(SCALE, read, D("0E-65536"))
        fails(SCALE, read, D("0E-999999"))
        writes(write, D("1.25"), (125000000, 1))
        writes(write, D("0.00000001"), (1, 7))
        writes(write, D("-9999999999.99999999"), (1 - 10**18, 0))
        same(read(write((125000000, 1))), (125000000, 2))
    for name in ("price", "unsigned", "quote", "rounded", "tick"):
        read, _ = pair(name)
        for x in ("NaN", "-sNaN", "sNaN123", "Infinity", "-Infinity"):
            fails(NONFINITE, read, D(x))
        for x in ("1E-999999", "1.000000001", "1.000000005", "0.000000009"):
            fails(INEXACT, read, D(x))
        for x in (10**10, D("10000000000"), D("1E+999999")):
            fails(RANGE, read, x)
    for x in (-1, D("-1"), D("-0.00"), D("-0E+999999")):
        fails(NEGATIVE, k.read_unsigned, x)
    same(k.read_fraction(0), 0)
    fails(RANGE, k.read_fraction, 1)
    fails(RANGE, k.read_fraction, D("1"))
    fails(INEXACT, k.read_whole, D("0.1"))
    for i in range(-99, 100):
        directions("whole", D(i), i)
        text = f"{'-' if i < 0 else ''}0.{abs(i):02d}"
        directions("fraction", D(text.rstrip("0").rstrip(".")), i)
    limit = 10**308
    for power in range(308):
        for n in (10**power - 1, 10**power, 10**power + 1):
            raw = n.to_bytes(128, "big")
            same(k.read_large(n), (raw, 0))
            same(k.write_large((raw, 0)), D(n))
    coeff = (limit - 1).to_bytes(128, "big")
    same(k.read_large(limit - 1), (coeff, 0))
    fails(RANGE, k.read_large, limit)
    long_decimals()
    if k.heap:
        raw = (-123000000).to_bytes(32, "big", signed=True)
        directions("boxed_quote", D("-1.2300"), (raw, 4))
        fails(INEXACT, k.read_boxed_quote, D("1E-9"))
        writes(k.write_boxed_quote, D("-1.23"), (raw, 1))
    dynamic_decimals()


def dynamic_decimals():
    directions("dyn_i64", D("0"), (0, 0))
    directions("dyn_i64", D("12.3400"), (123400, 4))
    directions("dyn_i64", D("0.00"), (0, 2))
    directions("dyn_i64", D("-5.000"), (-5000, 3))
    directions("dyn_i64", D("1E+3"), (1, -3))
    # The scale is the negated exponent, so the two ends of `i32` differ.
    directions("dyn_i64", D("1E+2147483648"), (1, -2147483648))
    fails(DYN_SCALE, k.read_dyn_i64, D("1E-2147483648"))
    same(k.read_dyn_i64(42), (42, 0))
    same(k.read_dyn_i64(-999), (-999, 0))

    directions("dyn_u64", D("12.3400"), (123400, 4))
    directions("dyn_u64", D("1E+3"), (1, -3))
    same(k.read_dyn_u64(42), (42, 0))
    for x in (-1, D("-1"), D("-0.00")):
        fails(NEGATIVE, k.read_dyn_u64, x)

    big_coeff = 10**70 + 12345
    big_raw = big_coeff.to_bytes(32, "big", signed=True)
    directions("dyn_i256", D(f"{big_coeff}E-10"), (big_raw, 10))
    neg_raw = (-123400).to_bytes(32, "big", signed=True)
    directions("dyn_i256", D("-12.3400"), (neg_raw, 4))

    for name in ("dyn_i64", "dyn_u64", "dyn_i256"):
        read, _ = pair(name)
        for x in ("NaN", "-sNaN", "sNaN123", "Infinity", "-Infinity"):
            fails(NONFINITE, read, D(x))
        fails(DYN_SCALE, read, D("1E+2147483649"))
        fails(DYN_SCALE, read, D("1E-2147483649"))
    fails(RANGE, k.read_dyn_i64, D("1" + "0" * 18))
    fails(RANGE, k.read_dyn_i64, 10**18)
    fails(RANGE, k.read_dyn_i64, 10**1000)
    fails(RANGE, k.read_dyn_u64, D("1" + "0" * 18))
    with long_construction():
        oversized = D("1" + "0" * 5000)
    fails(RANGE, k.read_dyn_i64, oversized)

    # A 3-digit local context must never round a 15-digit value in either direction.
    with localcontext() as ctx:
        ctx.prec = 3
        ctx.traps[decimal.Inexact] = True
        ctx.traps[decimal.Rounded] = True
        directions("dyn_i64", D("1234567890.12345"), (123456789012345, 5))

    if k.heap:
        directions("dyn_boxed", D("-12.3400"), (neg_raw, 4))
        directions("dyn_boxed", D("1E+3"), ((1).to_bytes(32, "big", signed=True), -3))
        directions("dyn_growable", D("12.3400"), ("12.3400", 4))
        directions("dyn_growable", D("1E+3"), ("1e3", -3))
        long_text = "9" * 350 + "." + "0" * 50
        with long_construction():
            long_val = D(long_text)
        same(k.read_dyn_growable(long_val), (long_text, 50))
        writes(k.write_dyn_growable, long_val, (long_text, 50))
        # The longest texts of sixteen words and of seventeen.
        for digits in (str(2**1024 - 1), "9" * 309):
            text = f"-{digits}e-2147483647"
            directions("dyn_growable", D(text), (text, 2147483647))
        fails(NONFINITE, k.read_dyn_growable, D("NaN"))
        # The payload makes the text longer than any number that the reader accepts.
        with long_construction():
            nan, snan = D("NaN" + "1" * 5000), D("-sNaN" + "1" * 5000)
        fails(NONFINITE, k.read_dyn_growable, nan)
        fails(NONFINITE, k.read_dyn_growable, snan)
        fails(NONFINITE, k.read_dyn_i64, nan)
        fails(DYN_SCALE, k.read_dyn_growable, D("1E+2147483649"))
        fails(RANGE, k.read_dyn_growable, 10**5000)


def contexts():
    for capitals in (0, 1):
        with localcontext() as ctx:
            ctx.prec = 1
            ctx.capitals = capitals
            ctx.Emin, ctx.Emax = -2, 2
            ctx.clear_flags()
            for signal in ctx.traps:
                ctx.traps[signal] = True
            decimals()
            assert not any(ctx.flags.values())
    # The class has already been looked up. Replacing the module attribute cannot redirect it.
    try:
        decimal.Decimal = None
        directions("price", D("1.5"), 150000000)
    finally:
        decimal.Decimal = D


class Index:
    def __init__(self, value):
        self.value = value
        self.calls = 0

    def __index__(self):
        self.calls += 1
        return self.value


def index_errors(integer_names):
    class UserFailure(Exception):
        pass

    class UserTypeError(TypeError):
        pass

    class RaisingIndex(Index):
        def __index__(self):
            self.calls += 1
            try:
                if isinstance(self.value, Warning):
                    warnings.warn(self.value)
                    return 1
                raise self.value
            except BaseException as exc:
                self.original = exc.__traceback__
                raise

    class SubInt(int):
        pass

    with warnings.catch_warnings():
        warnings.simplefilter("error")
        # Some CPython versions warn after __index__ returns an int subclass. Others
        # reject that result or accept it without warning. Use the interpreter as oracle.
        try:
            result = operator.index(Index(SubInt(7)))
        except Warning as exc:
            refusal = type(exc), str(exc)
        except TypeError:
            refusal = INTEGER
        else:
            refusal = None

        for read in (k.read_u64, k.read_i128, k.read_u256, k.read_nested):
            index = Index(SubInt(7))
            if refusal is None:
                same(read(index), read(result))
            else:
                fails(refusal, read, index)
            assert index.calls == 1

        # Also exercise argument extraction by a typed PyO3 function.
        for read in (k.read64, *(pair(name)[0] for name in integer_names)):
            for kind in (KeyboardInterrupt, SystemExit, MemoryError, UserFailure, TypeError,
                         UserTypeError, ValueError, OverflowError, UserWarning):
                error = kind("from __index__")
                index = RaisingIndex(error)
                try:
                    read(index)
                except kind as exc:
                    assert exc is error
                    assert index.original.tb_frame.f_code is RaisingIndex.__index__.__code__
                    assert exc.__traceback__.tb_next is index.original
                else:
                    raise AssertionError(f"lost {kind.__name__} from __index__")
                assert index.calls == 1


def refusals():
    class NoConversions:
        calls = 0

        def unexpected(self, *args):
            NoConversions.calls += 1
            raise AssertionError("unexpected coercion")

        __int__ = __float__ = __bytes__ = __str__ = __repr__ = unexpected
        __len__ = __iter__ = __getattribute__ = unexpected

    class Fake:
        pass

    instance = Fake()
    instance.__index__ = lambda: 5
    wrong = [True, False, None, object(), NoConversions(), instance, [1], (1,), {},
             complex(1), memoryview(b"12")]
    integer_names = ("u0", "i1", "u64", "i128", "u129", "i256", "u65536", "nzi1",
                     "nzu16", "nzi256", "wrapping", "saturating", "nested")
    index_errors(integer_names)
    amount_names = ("price", "unsigned", "fraction", "whole", "tick", "quote", "rounded", "large",
                    "dyn_i64", "dyn_u64", "dyn_i256")
    sequences = ("bits12", "bytes12", "bytes0", "bits65536")
    small = ("e2m1", "e2m3", "e3m2", "e4m3", "e5m2", "bf16", "half")
    wide = ("extended", "packed", "quad")
    groups = (
        (integer_names, INTEGER, [1.0, "1", D(1), b"1", bytearray(b"1")]),
        (amount_names, AMOUNT, [1.0, "1", b"1", bytearray(b"1")]),
        (sequences, SEQUENCE, [1, 1.0, "12", D(1)]),
        (("hash12", "hash256"), HASH, [1, 1.0, D(1), bytearray(2)]),
        (small, NUMBER, [1, "1", D(1), b"1", bytearray(1)]),
        (wide, BYTES, [1, 1.0, "1", D(1), bytearray(10)]),
    )
    for names, error, extras in groups:
        for name in names:
            read, _ = pair(name)
            for arg in wrong + extras:
                fails(error, read, arg)
            if error != INTEGER:
                index = Index(1)
                fails(error, read, index)
                assert index.calls == 0
            else:
                for value in (1.25, "1", None):
                    index = Index(value)
                    fails(INTEGER, read, index)
                    assert index.calls == 1

    for name, n in (("u64", 7), ("i128", -2**127), ("u129", 2**128), ("i256", -2**199),
                    ("nzu16", 12), ("nested", -7), ("u65536", 1 << 65535)):
        read, _ = pair(name)
        index = Index(n)
        same(read(index), read(n))
        assert index.calls == 1
    for read, value, error in ((k.read_nzi1, 0, ZERO), (k.read_u256, -1, RANGE),
                               (k.read_i128, 1 << 127, RANGE)):
        index = Index(value)
        fails(error, read, index)
        assert index.calls == 1
    assert NoConversions.calls == 0


def subclasses():
    calls = []

    def lie(*args, **kwargs):
        calls.append("called")
        raise AssertionError("overridden method ran")

    class Integer(int):
        __str__ = __repr__ = __int__ = __index__ = __bytes__ = lie
        __rshift__ = __lt__ = __abs__ = to_bytes = bit_length = lie

    class Amount(D):
        __str__ = __repr__ = __int__ = as_tuple = is_finite = lie

    class Number(float):
        __float__ = __index__ = lie

    class Text(str):
        __len__ = __str__ = __index__ = encode = isascii = __getitem__ = lie

    class Bytes(bytes):
        __len__ = __bytes__ = __iter__ = __getitem__ = lie

    class Array(bytearray):
        __len__ = __bytes__ = __iter__ = __getitem__ = lie

    for n in (-1, 0, 1, -(1 << 127), (1 << 127) - 1):
        same(k.read_i128(Integer(n)), n.to_bytes(16, "big", signed=True))
    same(k.read_u64(Integer(42)), b"\0" * 7 + b"*")
    same(k.read_u128(Integer(2**128 - 1)), b"\xff" * 16)
    fails(RANGE, k.read_u128, Integer(-1))
    same(k.read_i256(Integer(-(1 << 255))), b"\x80" + bytes(31))
    same(k.read_price(Integer(-5)), -500000000)
    fails(RANGE, k.read_u256, Integer(1 << 500000))
    fails(RANGE, k.read_i64, Integer(1 << 64))
    fails(RANGE, k.read_price, Integer(1 << 500000))
    same(k.read_quote(Amount("1.2300")), (123000000, 4))
    same(k.read_dyn_i64(Amount("1.2300")), (12300, 4))
    same(k.read_dyn_i64(Integer(-5)), (-5, 0))
    fails(NONFINITE, k.read_dyn_i64, Amount("sNaN"))
    fails(NEGATIVE, k.read_dyn_u64, Amount("-0.000"))
    fails(NONFINITE, k.read_quote, Amount("sNaN"))
    fails(NEGATIVE, k.read_unsigned, Amount("-0.000"))
    fails(RANGE, k.read_price, Amount("1E+999999"))
    fails(INEXACT, k.read_price, Amount("1E-999999"))
    same(k.read_half(Number(-0.0)), 0x8000)
    fails(INTEGER, k.read_u64, Number(1))
    fails(INTEGER, k.read_i256, Text("1"))
    same(k.read_hash12(Text("0x0abc")), b"\x0a\xbc")
    fails(HEX, k.read_hash12, Text("0x0\ud80000"))
    fails(LENGTH, k.read_hash12, Text("0x0abc" + "a" * 1000000))
    for cls in (Bytes, Array):
        for read in (k.read_bytes12, k.read_bits12):
            same(read(cls(b"\x0a\xbc")), b"\x0a\xbc")
            fails(LENGTH, read, cls(bytes(3)))
    same(k.read_hash12(Bytes(b"\x0a\xbc")), b"\x0a\xbc")
    same(k.read_extended(Bytes(b"\xff" * 10)), 2**80 - 1)
    assert not calls


def float_value(raw, e, m, encoding):
    sign = -1.0 if raw >> (e + m) else 1.0
    high = (1 << e) - 1
    exponent = (raw >> m) & high
    significand = raw & ((1 << m) - 1)
    if exponent == high:
        if encoding == "ieee":
            return math.nan if significand else sign * math.inf
        if encoding == "nan" and significand == (1 << m) - 1:
            return math.nan
    if exponent:
        significand += 1 << m
    return math.ldexp(sign * significand, max(1, exponent) - high // 2 - m)


def floats():
    formats = (("e2m1", 2, 1, "finite"), ("e2m3", 2, 3, "finite"),
               ("e3m2", 3, 2, "finite"), ("e4m3", 4, 3, "nan"),
               ("e5m2", 5, 2, "ieee"), ("bf16", 8, 7, "ieee"), ("half", 5, 10, "ieee"))
    for name, e, m, encoding in formats:
        read, write = pair(name)
        top = 1 << (e + m)
        last = top - 1 - {"finite": 0, "nan": 1, "ieee": 1 << m}[encoding]
        limit = float_value(last, e, m, encoding)
        for raw in range(top * 2):
            n = float_value(raw, e, m, encoding)
            if math.isnan(n):
                fails(NAN, write, raw)
                continue
            same(write(raw), n)
            same(read(n), raw)
            if raw in (0, 1, last, top, top + last):
                same(write(raw, "borrow"), n)
            if math.isfinite(n):
                for toward in (math.inf, -math.inf):
                    neighbor = math.nextafter(n, toward)
                    fails(RANGE if abs(neighbor) > limit else INEXACT, read, neighbor)
        fails(NAN, read, math.nan)
        fails(INEXACT, read, 0.1)
        if encoding != "ieee":
            fails(INFINITY, read, math.inf)
            fails(INFINITY, read, -math.inf)
    for name, bits in (("extended", 80), ("quad", 128)):
        read, _ = pair(name)
        n = bits // 8
        rng = random.Random(bits)
        for pattern in [0, 1, 1 << (bits - 1), (1 << bits) - 1, 1 << 63, 1 << 64,
                        (0x7fff << (bits - 16)) + 1, 0x7fff8000000000000001,
                        *[rng.getrandbits(bits) for _ in range(500)]]:
            raw = pattern.to_bytes(n, "big")
            directions(name, raw, pattern)
            if bits == 80:
                directions("packed", raw, raw[::-1])
        for bad in (n - 1, n + 1):
            fails(LENGTH, read, bytes(bad))
        fails(BYTES, read, bytearray(n))


def timings():
    for label, read, write, value in (
        ("u64", k.read64, k.write64, 2**64 - 1),
        ("u128", k.read128, k.write128, 2**128 - 1),
        ("u256", k.read256, k.write256, 2**256 - 1),
        ("price", k.read_price_max, k.write_price_max, D("9999999999.99999999")),
    ):
        assert read(value) is True
        same(write(), value)
        elapsed_read = timeit(lambda: read(value), number=10000)
        elapsed_write = timeit(write, number=10000)
        print(f"{label}  10000 reads {elapsed_read:.6f}s  10000 writes {elapsed_write:.6f}s")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("assertions are required")
    if hasattr(sys, "set_int_max_str_digits"):
        sys.set_int_max_str_digits(640)
    threads()
    refusals()
    subclasses()
    if not force_python:
        integers()
        sequences()
    decimals()
    contexts()
    if not force_python:
        floats()
        timings()
    if mode == "free" and implementation == "_decimal":
        # A runner with libmpdec still needs a fresh interpreter for the fallback class.
        import subprocess
        subprocess.run([sys.executable, "-I", __file__, sys.argv[1], mode, "--python-decimal"],
                       check=True)
    print("Python conversions passed", mode, implementation)
