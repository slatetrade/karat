#!/usr/bin/env python3
"""Static stack-usage analysis for karat's CI Stack workflow.

Reads LLVM ELF stack-size metadata, symbol tables, and disassembly from the
probe crate's static archives, builds the call graph, computes the deepest
call-chain stack for every probe, checks the built-in canaries, and renders
per-build summaries and cross-cell Markdown tables.
"""

from __future__ import annotations

import argparse
from collections import defaultdict, deque
from datetime import datetime, timezone
import json
import math
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys
import tempfile
import unittest
import unittest.mock
from typing import Any, NamedTuple

# Canonical probe and canary symbol formats.
PROBE_RE = re.compile(
    r"^karat_probe__(?P<family>[a-z]+)__(?P<path>[a-z]+)__(?P<op>[a-z0-9_]+?)__"
    r"(?P<bits>\d+)__l(?P<l>\d+)__p(?P<p>\d+)$"
)
CANARY_RE = re.compile(r"^karat_probe__canary__(?P<name>[a-z0-9_]+)$")

# Disassembly line forms emitted by llvm-objdump --disassemble --reloc --no-show-raw-insn.
MEMBER_HEADER_RE = re.compile(
    r"^(?P<file>[^\t]*?)(?:\((?P<member>[^()]*)\))?:\s+file format (?P<format>\S+)\s*$"
)
SECTION_HEADER_RE = re.compile(r"^Disassembly of section (?P<section>\S+):\s*$")
LABEL_RE = re.compile(r"^(?P<address>[0-9a-f]+) <(?P<symbol>[^>]+)>:\s*$")
RELOC_RE = re.compile(r"^\t+(?P<offset>[0-9a-f]+):\s+(?P<type>R_\S+)\t(?P<symbol>\S+)\s*$")
SKIPPED_ZEROS_RE = re.compile(r"^\t+\.\.\.\s*$")
# llvm-objdump writes a second comment of an instruction on a line of its own: with an immediate
# and a PC-relative address, `# imm = ...` follows the operands and the address is below.
SECOND_COMMENT_RE = re.compile(r"^\s+# 0x[0-9a-f]+ <[^>]+>\s*$")
INSN_LINE_RE = re.compile(
    r"^\s*(?P<offset>[0-9a-f]+):(?P<raw>[^\t]*)\t(?P<mnemonic>[^\t]+)(?:\t(?P<operands>.*))?$"
)
DATA_MNEMONICS = frozenset({".word", ".short", ".byte", ".long", ".quad"})
RAW_BYTES_RE = re.compile(r"^\s*(?:[0-9a-f]{2}\s+)*[0-9a-f]{2}\s*$")
RELOC_ADDEND_RE = re.compile(r"^(?P<base>.+?)(?P<sign>[+-])0x(?P<val>[0-9a-fA-F]+)$")
ANGLE_TARGET_RE = re.compile(r"<([^>]+)>")

# ARM Thumb branch / jump mnemonics and relocation sets.
THUMB_BRANCH_RE = re.compile(
    r"^b(?:\.w|(?:eq|ne|cs|hs|cc|lo|mi|pl|vs|vc|hi|ls|ge|lt|gt|le|al)(?:\.w)?)$"
)
THUMB_CALL_RELOCS = frozenset({"R_ARM_THM_CALL"})
THUMB_TAIL_RELOCS = frozenset(
    {"R_ARM_THM_JUMP24", "R_ARM_THM_JUMP19", "R_ARM_THM_JUMP11", "R_ARM_THM_JUMP8"}
)
THUMB_ADDR_RELOCS = frozenset(
    {"R_ARM_ABS32", "R_ARM_THM_MOVW_ABS_NC", "R_ARM_THM_MOVT_ABS"}
)

# RISC-V relocation and branch sets (with --disassembler-options=no-aliases).
RISCV_AUIPC_CALL_RELOCS = frozenset({"R_RISCV_CALL_PLT", "R_RISCV_CALL"})
RISCV_JAL_RELOCS = frozenset({"R_RISCV_JAL", "R_RISCV_RVC_JUMP"})
RISCV_BRANCH_RELOCS = frozenset({"R_RISCV_BRANCH", "R_RISCV_RVC_BRANCH"})
RISCV_ADDR_RELOCS = frozenset(
    {
        "R_RISCV_PCREL_HI20",
        "R_RISCV_PCREL_LO12_I",
        "R_RISCV_PCREL_LO12_S",
        "R_RISCV_HI20",
        "R_RISCV_LO12_I",
        "R_RISCV_LO12_S",
        "R_RISCV_GOT_HI20",
        "R_RISCV_RELAX",
    }
)
RISCV_BRANCH_MNEMONICS = frozenset(
    {"beq", "bne", "blt", "bge", "bltu", "bgeu", "c.beqz", "c.bnez"}
)

# x86-64 relocation and jump sets.
X86_CALL_RELOCS = frozenset(
    {
        "R_X86_64_PLT32",
        "R_X86_64_PC32",
        "R_X86_64_GOTPCREL",
        "R_X86_64_GOTPCRELX",
        "R_X86_64_REX_GOTPCRELX",
    }
)
X86_TABLE_RELOCS = frozenset({"R_X86_64_32", "R_X86_64_32S", "R_X86_64_64"})
X86_JCC_RE = re.compile(
    r"^j(?:a|ae|b|be|c|cxz|e|ecxz|g|ge|l|le|na|nae|nb|nbe|nc|ne|ng|nge|nl|nle|"
    r"no|np|ns|nz|o|p|pe|po|rcxz|s|z)$"
)

# Canonical ordering and display labels for report tables.
BUILDS = ("inline", "heap", "small-stack")
SHORT_CUBE_PROBE = ("uint", "inherent", "cube_root", 65536)
INT_WIDTHS = [64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536]
DEC_WIDTHS = [64, 128, 192, 256, 320, 384, 448, 512, 576, 640, 704, 768, 832, 896, 960, 1024]

LINEAR_OPS = [
    ("wrapping_add", "wrapping_add"),
    ("saturating_sub", "saturating_sub"),
    ("overflowing_neg", "overflowing_neg"),
    ("mask", "isolate_highest_one"),
    ("not", "!"),
    ("xor", "^"),
    ("shr", "unbounded_shr"),
    ("rotate", "rotate_left"),
    ("reverse", "reverse_bits"),
    ("swap_bytes", "swap_bytes"),
    ("midpoint", "midpoint"),
    ("abs_diff", "abs_diff"),
]
UINT_LINEAR = LINEAR_OPS + [
    ("carrying_add", "carrying_add"),
    ("add_signed", "overflowing_add_signed"),
]
INT_LINEAR = LINEAR_OPS + [
    ("borrowing_sub", "borrowing_sub"),
    ("sub_unsigned", "checked_sub_unsigned"),
    ("unsigned_abs", "unsigned_abs"),
    ("signum", "signum"),
    ("bound", "min_value"),
]

ASSIGN_OPS = [
    ("add_assign", "+="),
    ("sub_assign", "-="),
    ("rsub_owned", "&a - b"),
    ("xor_assign", "^="),
    ("shl_assign", "<<="),
    ("mul_assign", "*="),
    ("div_assign", "/="),
    ("rem_assign", "%="),
]
UINT_ASSIGN = ASSIGN_OPS
INT_ASSIGN = ASSIGN_OPS + [("neg_owned", "-a")]

FOLD_OPS = [
    ("sum_owned", "sum(T)"),
    ("sum_borrowed", "sum(&T)"),
    ("product_owned", "product(T)"),
    ("product_borrowed", "product(&T)"),
    ("wrapping_sum", "Wrapping sum"),
]

PRODUCT_OPS = [
    ("wrapping_mul", "wrapping_mul"),
    ("saturating_mul", "saturating_mul"),
    ("pow", "wrapping_pow"),
]
UINT_PRODUCTS = PRODUCT_OPS + [
    ("carrying_mul", "carrying_mul"),
    ("next_power", "checked_next_power_of_two"),
]
INT_PRODUCTS = PRODUCT_OPS + [
    ("carrying_mul_add", "carrying_mul_add"),
    ("saturating_pow", "saturating_pow"),
]

DIVISION_OPS = [
    ("div", "/"),
    ("rem", "%"),
    ("div_pair", "div_rem_euclid"),
    ("div_exact", "checked_div_exact"),
]
UINT_DIVISIONS = DIVISION_OPS + [("multiple", "is_multiple_of")]
INT_DIVISIONS = DIVISION_OPS + [
    ("floor", "div_floor"),
    ("ceil", "div_ceil"),
    ("rem_euclid", "rem_euclid"),
    ("next_multiple", "checked_next_multiple_of"),
]
GCD_OPS = [
    ("gcd", "gcd"),
    ("extended_gcd", "extended_gcd"),
]
INT_MODULAR = [
    ("add_mod", "add_mod"),
    ("sub_mod", "sub_mod"),
    ("neg_mod", "neg_mod"),
    ("mul_mod", "mul_mod"),
    ("pow_mod", "pow_mod"),
]
UINT_MODULAR = [
    ("inv_ring", "inv_ring"),
    ("mul_redc", "mul_redc"),
    ("square_redc", "square_redc"),
    *INT_MODULAR,
]

UINT_OPS = [
    *UINT_LINEAR,
    *UINT_ASSIGN,
    *FOLD_OPS,
    ("add", "+"),
    ("mul", "*"),
    *UINT_DIVISIONS,
    *GCD_OPS,
    *UINT_MODULAR,
    *UINT_PRODUCTS,
    ("widening_mul", "widening_mul"),
    ("isqrt", "isqrt"),
    ("nth_root", "nth_root"),
    ("cube_root", "nth_root(3)"),
    ("large_degree", "nth_root(bits/2)"),
    ("ilog10", "ilog10"),
    ("ilog", "ilog"),
    ("ilog_wide", "ilog (half-width base)"),
    ("display", "Display"),
    ("lower_exp", "LowerExp"),
    ("text_3", "to_str_radix(3)"),
    ("text_16", "to_str_radix(16)"),
    ("to_radix_be", "to_radix_be"),
    ("to_radix_le", "to_radix_le"),
    ("base_cursor", "to_base_le construction"),
    ("to_base_be", "to_base_be"),
    ("from_str_radix", "from_str_radix"),
    ("from_str", "FromStr"),
    ("parse_radix", "from_str_radix (runtime radix)"),
    ("parse_binary", "from_str_radix (binary)"),
    ("parse_nonzero", "nonzero FromStr"),
    ("from_radix_le", "checked_from_radix_le"),
    ("from_base_be", "checked_from_base_be"),
    ("from_base_le", "checked_from_base_le"),
    ("to_base_le", "to_base_le"),
    ("from_radix_be", "checked_from_radix_be"),
]
INT_OPS = [
    *INT_LINEAR,
    *INT_ASSIGN,
    *FOLD_OPS,
    *INT_PRODUCTS,
    ("widening_mul", "widening_mul"),
    ("from_str_radix", "from_str_radix"),
    ("from_str", "FromStr"),
    ("parse_nonzero", "nonzero FromStr"),
    ("display", "Display"),
    ("lower_exp", "LowerExp"),
    ("lower_hex", "LowerHex"),
    ("text_3", "to_str_radix(3)"),
    ("text_16", "to_str_radix(16)"),
    ("mul", "*"),
    *INT_DIVISIONS,
    *GCD_OPS,
    *INT_MODULAR,
    ("isqrt", "isqrt"),
    ("nth_root", "nth_root"),
    ("cube_root", "nth_root(3)"),
    ("ilog10", "ilog10"),
    ("ilog", "ilog"),
    ("ilog_wide", "ilog (half-width base)"),
]
DEC_OPS = [
    ("add", "checked_add"),
    ("parse", "parse"),
    ("to_f64", "to_f64"),
    ("widening_mul", "widening_mul"),
    ("div_round", "div_round"),
    ("round_to", "round_to"),
    ("sqrt", "try_sqrt"),
    ("powd", "try_powd"),
    ("display", "Display"),
]
# The main integer operations, which `stack.md` lists in the crate docs; `stack-full.md` has them all.
DOC_UINT_OPS = (
    "add",
    "mul",
    "div",
    "rem",
    "pow",
    "div_exact",
    "widening_mul",
    "isqrt",
    "nth_root",
    "gcd",
    "mul_mod",
    "pow_mod",
    "display",
    "from_str_radix",
    "to_base_le",
    "from_radix_be",
)
DOC_INT_OPS = ("mul", "div", "rem")
FLOAT_WIDTHS = [16, 80, 128]
FLOAT_OPS = [
    ("display", "Display"),
    ("parse", "parse"),
    ("exp", "exp"),
    ("exp10_m1", "exp10_m1"),
    ("log2", "log2"),
    ("log", "log"),
    ("powf", "powf"),
    ("compound", "compound"),
    ("tan", "tan"),
    ("sin_cos", "sin_cos"),
    ("acos", "acos"),
    ("atan2", "atan2"),
    ("asinh", "asinh"),
    ("hypot", "hypot"),
    ("recip_sqrt", "recip_sqrt"),
]

BARE_METAL_TARGETS = [
    "thumbv6m-none-eabi",
    "thumbv7em-none-eabihf",
    "riscv32imc-unknown-none-elf",
]


class MethodBrokenError(Exception):
    """Raised when the measurement pipeline itself violates an invariant (exit 1)."""


class NoFramesError(Exception):
    """Raised when no probe in the build has a stack-size frame (exit 3, LTO fallback)."""


NodeKey = tuple[str, ...]


def extract_member_name(file_str: str) -> str:
    """Extracts the bare member or object filename with no directory component."""
    s = file_str.strip()
    if s.endswith(")") and "(" in s:
        inner = s[s.rfind("(") + 1 : -1]
        return PurePosixPath(inner.replace("\\", "/")).name
    return PurePosixPath(s.replace("\\", "/")).name


def is_thumb(arch: str) -> bool:
    return arch in ("thumbv6m", "thumbv7em")


def call_push_bytes(arch: str) -> int:
    return 8 if arch == "x86_64" else 0


def is_outlined_name(name: str) -> bool:
    return name.startswith("OUTLINED_FUNCTION_")


def outlined_overhead(arch: str, name: str) -> int:
    return 8 if is_thumb(arch) and is_outlined_name(name) else 0


def format_kib(nbytes: int) -> str:
    val = math.ceil(nbytes * 10 / 1024) / 10.0
    return f"{val:.1f}"


def recursion_depth(bits: int | None) -> int:
    if bits is None:
        return 1
    units = max(1, (bits + 63) // 64)
    return 1 + (units - 1).bit_length()


TEXT_LIMBS = {"display_l16": 16, "display_l32": 32, "display_l128": 128}
TREE_OPS = {"display", "lower_exp", "text_3", "text_16", "to_radix_be", "to_radix_le", "to_base_be", *TEXT_LIMBS}
TEXT_OPS = TREE_OPS | {"lower_hex", "base_cursor", "to_base_le"}
INPUT_LIMBS = {"parse_l16": 16, "parse_l32": 32, "parse_l128": 128}
INPUT_TREE_OPS = {"from_str_radix", "from_str", "parse_radix", "parse_binary",
                  "parse_nonzero", "from_radix_be", "from_radix_le", *INPUT_LIMBS}
ADD_LIMBS = {"add_l16": 16, "add_l32": 32, "add_l128": 128}
STORAGE_LIMBS = {**TEXT_LIMBS, **INPUT_LIMBS, **ADD_LIMBS}
DIRECT_OPS = {
    op for op, _ in (
        UINT_LINEAR + INT_LINEAR + UINT_ASSIGN + INT_ASSIGN + FOLD_OPS + UINT_PRODUCTS + INT_PRODUCTS
        + UINT_DIVISIONS + INT_DIVISIONS + GCD_OPS + UINT_MODULAR
    )
} | set(ADD_LIMBS) | INPUT_TREE_OPS | {
    "add", "mul", "from_base_be", "from_base_le",
    "isqrt", "nth_root", "cube_root", "large_degree",
}


def short_integer_chain(op: str, bits: int, results: int, chain: int) -> bool:
    # A sink, a heap cursor or a direct heap result can keep no whole array.
    if results == 0 and (op in TEXT_OPS or op in DIRECT_OPS):
        return False
    return bits >= 256 and chain < bits // 8


def chunk_depth(slots: int, leaf: int = 16) -> int:
    depth = 1
    while slots > leaf:
        low = 1 << ((2 * slots // 3).bit_length() - 1)
        slots = max(low, slots - low)
        depth += 1
    return depth


class RootDepths(NamedTuple):
    kernels: int
    square: int
    lift: int
    chunks: int = 1


def probe_depths(bits: int, op: str) -> int | RootDepths:
    if op in INPUT_TREE_OPS:
        limb = INPUT_LIMBS.get(op, 64)
        if (bits + limb - 1) // limb < (375 if limb == 128 else 750):
            return 1
        # Even a rejected last group can use the entire count cap.
        word = max(64, limb)
        slots = (bits + word - 9) // (word - 8)
        units = max(slots, (bits + 63) // 64)
        return RootDepths(2 * (units - 1).bit_length() + 2, 1, 1, chunk_depth(slots, 32))
    if op in ("from_base_be", "from_base_le"):
        return 1
    if op in TREE_OPS:
        word = max(64, TEXT_LIMBS.get(op, 64))
        if bits < 32 * word:
            return 1
        # The slot bound uses the least possible log2 of a full group.
        # Count a pieces call before each balanced split, including u64 halves.
        slots = (bits + word - 9) // (word - 8)
        units = max(2, (bits + 63) // 64)
        return RootDepths(2 * (units - 1).bit_length() + 2, 1, 1, chunk_depth(slots))
    if op not in ("isqrt", "sqrt", "nth_root", "cube_root", "large_degree", "powd"):
        return recursion_depth(bits)
    # Decimal square root scales into 32 limbs. The exact rational-power numerator has 16.
    m = {"sqrt": 2048, "powd": 1024}.get(op, bits)
    kernels = recursion_depth(m)
    h = max(1, (m + 127) // 128)
    square = 1 + (h - 1).bit_length()
    # For r = ceil(m/k) and c = ceil(log2(k-1)), a lift needs p = r-c >= 4
    # and omits at least floor(p/2) bits. The child's p is at most ceil(p/2).
    lift = 1
    if m > 128 and op in ("nth_root", "cube_root", "powd"):
        for k in range(3, m):
            c = (k - 2).bit_length()
            p = (m + k - 1) // k - c
            levels = 1
            while p >= 4 and (p + c) * k > 128:
                p = (p + 1) // 2
                levels += 1
            lift = max(lift, levels)
            # Once even p=4 exceeds the scalar cutoff in this bound, only p
            # limits the depth. Its initial value cannot grow with the degree.
            if op == "cube_root" or (4 + c) * k > 128:
                break
    return RootDepths(kernels, square, lift)


def cycle_depth(names: list[str], depths: int | RootDepths) -> int:
    if isinstance(depths, int):
        return depths
    # A nested division or product is a separate cycle, with its own length bound.
    return max(
        depths.square if "sqrtrem" in name else
        depths.chunks if "emit_chunks_in" in name or "read_chunks_in" in name else
        depths.lift if "root_lift" in name else depths.kernels
        for name in names
    )


def strip_crate_hashes(name: str) -> str:
    """Removes Rust v0 crate disambiguators such as `[1a2b3c4d]`."""
    return re.sub(r"\[[0-9a-f]+\]", "", name)


def strip_generics(name: str) -> str:
    """Drops balanced `<...>` generic arguments and `[hex]` disambiguators."""
    s = strip_crate_hashes(name)
    out: list[str] = []
    i = 0
    n = len(s)
    while i < n:
        ch = s[i]
        if ch == "<":
            # A `<` following an identifier char or `::` starts generic arguments; a leading
            # `<` (such as `<karat::Uint as core::ops::Add>::add`) starts a qualified path.
            prev_is_ident = bool(out) and (out[-1].isalnum() or out[-1] == "_")
            prev_is_turbo = len(out) >= 2 and out[-2] == ":" and out[-1] == ":"
            if prev_is_ident or prev_is_turbo:
                if prev_is_turbo:
                    out.pop()
                    out.pop()
                depth = 1
                i += 1
                while i < n and depth > 0:
                    if s[i] == "<":
                        depth += 1
                    elif s[i] == ">":
                        depth -= 1
                    i += 1
                continue
        out.append(ch)
        i += 1
    return "".join(out)


def parse_reloc_symbol(symbol: str) -> tuple[str, int]:
    m = RELOC_ADDEND_RE.match(symbol)
    if m:
        val = int(m.group("val"), 16)
        return m.group("base"), val if m.group("sign") == "+" else -val
    return symbol, 0


def parse_probe_name(name: str) -> dict[str, Any] | None:
    m = PROBE_RE.match(name)
    if m:
        return {
            "kind": "probe",
            "name": name,
            "family": m.group("family"),
            "path": m.group("path"),
            "op": m.group("op"),
            "bits": int(m.group("bits")),
            "l": int(m.group("l")),
            "p": int(m.group("p")),
        }
    mc = CANARY_RE.match(name)
    if mc:
        return {
            "kind": "canary",
            "name": name,
            "canary": mc.group("name"),
            "family": "canary",
            "path": "canary",
            "op": mc.group("name"),
            "bits": None,
            "l": 0,
            "p": 0,
        }
    return None


def is_mapping_or_local_label(name: str) -> bool:
    if not name:
        return True
    if name.startswith(".L"):
        return True
    if name in ("$t", "$d", "$x", "$a"):
        return True
    if len(name) >= 3 and name[0] == "$" and name[1] in "tdxa" and name[2] == ".":
        return True
    return False


class SymbolTable:
    """Parsed symbol metadata across every member of an archive or lone object."""

    def __init__(self) -> None:
        self.raw_members: list[dict[str, Any]] = []
        self.dem_members: list[dict[str, Any]] = []
        self.member_names: list[str] = []
        # Canonical node key -> metadata dict.
        self.nodes: dict[NodeKey, dict[str, Any]] = {}
        # Any function key (including aliases) -> canonical node key.
        self.alias_to_canon: dict[NodeKey, NodeKey] = {}
        # (member, section, addr) -> canonical node key.
        self.addr_to_canon: dict[tuple[str, str, int], NodeKey] = {}
        # (member, section, addr) -> set of raw function symbol names at that address.
        self.addr_names: dict[tuple[str, str, int], set[str]] = defaultdict(set)
        # member -> set of section names that have a Section symbol in that member.
        self.section_symbols: dict[str, set[str]] = defaultdict(set)
        # Duplicate global/weak definitions across archive members are flagged.
        self.duplicate_globals: list[dict[str, str]] = []
        # Mapping from probe/canary raw symbol name -> canonical node key.
        self.probes: dict[str, NodeKey] = {}

    def display_name(self, key: NodeKey) -> str:
        if key in self.nodes:
            return self.nodes[key]["demangled"]
        return key[-1]

    def raw_name(self, key: NodeKey) -> str:
        if key in self.nodes:
            return self.nodes[key]["raw_name"]
        return key[-1]


def parse_symbols(symbols_path: Path, demangled_path: Path, arch: str) -> SymbolTable:
    raw_list = json.loads(symbols_path.read_text(encoding="utf-8"))
    dem_list = json.loads(demangled_path.read_text(encoding="utf-8"))
    if not isinstance(raw_list, list) or not isinstance(dem_list, list):
        raise MethodBrokenError("symbols JSON top-level value is not a list")
    if len(raw_list) != len(dem_list):
        raise MethodBrokenError(
            f"symbols.json has {len(raw_list)} members, symbols-demangled.json has {len(dem_list)}"
        )

    table = SymbolTable()
    table.raw_members = raw_list
    table.dem_members = dem_list

    # First pass: validate pairing and group functions by (member, section, addr).
    groups: dict[tuple[str, str, int], list[dict[str, Any]]] = defaultdict(list)
    seen_globals: dict[str, str] = {}

    for m_idx, (raw_m, dem_m) in enumerate(zip(raw_list, dem_list)):
        raw_file = raw_m.get("FileSummary", {}).get("File", "")
        dem_file = dem_m.get("FileSummary", {}).get("File", "")
        member = extract_member_name(raw_file)
        if member != extract_member_name(dem_file):
            raise MethodBrokenError(
                f"member {m_idx} differs between symbol listings: {raw_file!r} vs {dem_file!r}"
            )
        table.member_names.append(member)

        raw_syms = raw_m.get("Symbols", [])
        dem_syms = dem_m.get("Symbols", [])
        if len(raw_syms) != len(dem_syms):
            raise MethodBrokenError(
                f"member {member}: symbols.json has {len(raw_syms)} symbols, "
                f"symbols-demangled.json has {len(dem_syms)}"
            )

        for s_idx, (r_item, d_item) in enumerate(zip(raw_syms, dem_syms)):
            rs = r_item.get("Symbol", {})
            ds = d_item.get("Symbol", {})
            if rs.get("Value") != ds.get("Value") or rs.get("Section") != ds.get("Section"):
                raise MethodBrokenError(
                    f"member {member} symbol {s_idx}: Value or Section differs between symbol listings"
                )

            sym_type = rs.get("Type", {}).get("Name", "")
            sec_obj = rs.get("Section", {})
            sec_name = sec_obj.get("Name", "")
            sec_val = sec_obj.get("Value", 0)
            raw_name = rs.get("Name", {}).get("Name", "")
            dem_name = ds.get("Name", {}).get("Name", "") or raw_name

            if sym_type == "Section":
                if sec_name:
                    table.section_symbols[member].add(sec_name)
                if raw_name:
                    table.section_symbols[member].add(raw_name)
                continue

            if sym_type != "Function":
                continue
            if sec_name in ("Undefined", "Absolute", "Common", "") or sec_val == 0:
                continue
            if is_mapping_or_local_label(raw_name):
                continue

            val = int(rs.get("Value", 0))
            addr = (val & ~1) if is_thumb(arch) else val
            binding = rs.get("Binding", {}).get("Name", "Local")
            is_local = binding == "Local"
            key: NodeKey = ("L", member, raw_name) if is_local else ("G", raw_name)

            if not is_local:
                if raw_name in seen_globals:
                    table.duplicate_globals.append(
                        {
                            "symbol": raw_name,
                            "kept_member": seen_globals[raw_name],
                            "duplicate_member": member,
                        }
                    )
                    continue
                seen_globals[raw_name] = member

            groups[(member, sec_name, addr)].append(
                {
                    "key": key,
                    "raw_name": raw_name,
                    "demangled": dem_name,
                    "binding": binding,
                    "member": member,
                    "section": sec_name,
                    "addr": addr,
                    "size": int(rs.get("Size", 0)),
                    "sym_index": s_idx,
                }
            )

    # Second pass: select one canonical node per (member, section, addr).
    def canonical_priority(entry: dict[str, Any]) -> tuple[int, int, int]:
        is_probe = 0 if entry["raw_name"].startswith("karat_probe__") else 1
        is_global = 0 if entry["binding"] != "Local" else 1
        return (is_probe, is_global, entry["sym_index"])

    for loc, entries in groups.items():
        entries_sorted = sorted(entries, key=canonical_priority)
        canon_entry = entries_sorted[0]
        canon_key: NodeKey = canon_entry["key"]

        all_raw = [e["raw_name"] for e in entries_sorted]
        all_dem = [e["demangled"] for e in entries_sorted]
        table.nodes[canon_key] = {
            "key": canon_key,
            "raw_name": canon_entry["raw_name"],
            "demangled": canon_entry["demangled"],
            "aliases": all_raw,
            "demangled_aliases": all_dem,
            "binding": canon_entry["binding"],
            "member": canon_entry["member"],
            "section": canon_entry["section"],
            "addr": canon_entry["addr"],
            "size": canon_entry["size"],
        }
        table.addr_to_canon[loc] = canon_key
        table.addr_names[loc].update(all_raw)
        for e in entries_sorted:
            table.alias_to_canon[e["key"]] = canon_key
            if parse_probe_name(e["raw_name"]) is not None:
                table.probes[e["raw_name"]] = canon_key

    return table


def parse_frames(
    frames_path: Path, readobj_err_path: Path | None, sym_table: SymbolTable
) -> tuple[dict[NodeKey, int], list[str], list[dict[str, Any]]]:
    raw_list = json.loads(frames_path.read_text(encoding="utf-8"))
    if not isinstance(raw_list, list):
        raise MethodBrokenError("frames.json top-level value is not a list")

    frames: dict[NodeKey, int] = {}
    for elem in raw_list:
        member = extract_member_name(elem.get("FileSummary", {}).get("File", ""))
        for item in elem.get("StackSizes", []):
            entry = item.get("Entry", {})
            funcs = entry.get("Functions", [])
            if not funcs or "?" in funcs:
                raise MethodBrokenError(
                    f"unattributed stack-size entry in {member}: {entry}"
                )
            size = int(entry["Size"])
            for fn_name in funcs:
                local_key: NodeKey = ("L", member, fn_name)
                global_key: NodeKey = ("G", fn_name)
                if local_key in sym_table.alias_to_canon:
                    canon = sym_table.alias_to_canon[local_key]
                elif global_key in sym_table.alias_to_canon:
                    canon = sym_table.alias_to_canon[global_key]
                else:
                    canon = global_key
                if canon in frames:
                    frames[canon] = max(frames[canon], size)
                else:
                    frames[canon] = size

    warnings: list[str] = []
    if readobj_err_path is not None and readobj_err_path.is_file():
        for line in readobj_err_path.read_text(encoding="utf-8", errors="replace").splitlines():
            stripped = line.strip()
            if stripped:
                warnings.append(stripped)

    return frames, warnings, raw_list


class DisasmItem:
    __slots__ = ("offset", "is_data", "mnemonic", "operands", "relocs", "raw_lines")

    def __init__(
        self, offset: int, is_data: bool, mnemonic: str, operands: str, line: str
    ) -> None:
        self.offset = offset
        self.is_data = is_data
        self.mnemonic = mnemonic
        self.operands = operands
        self.relocs: list[tuple[int, str, str, int]] = []
        self.raw_lines: list[str] = [line]


class ParsedDisassembly:
    def __init__(self) -> None:
        self.calls: dict[NodeKey, set[NodeKey]] = defaultdict(set)
        self.tail_calls: dict[NodeKey, set[NodeKey]] = defaultdict(set)
        self.indirect_calls: dict[NodeKey, list[str]] = defaultdict(list)
        self.indirect_jumps: dict[NodeKey, list[str]] = defaultdict(list)
        self.total_calls: int = 0
        # For excerpting: member -> format string, and per-function raw blocks and referenced
        # section symbols.
        self.member_formats: dict[str, str] = {}
        self.func_blocks: dict[NodeKey, list[tuple[str, str, list[str]]]] = defaultdict(list)
        self.func_section_refs: dict[NodeKey, set[str]] = defaultdict(set)


def resolve_reloc_target(
    member: str,
    reloc_type: str,
    base_sym: str,
    addend: int,
    arch: str,
    sym_table: SymbolTable,
) -> tuple[NodeKey | None, bool]:
    """Resolves a relocation target to a canonical node key.

    Returns (node_key, is_section_symbol). When a section symbol does not land on
    the start of any defined function, returns (None, True).
    """
    if base_sym in sym_table.section_symbols.get(member, set()):
        if arch == "x86_64" and reloc_type in X86_CALL_RELOCS:
            target_off = addend + 4
        else:
            target_off = 0
        canon = sym_table.addr_to_canon.get((member, base_sym, target_off))
        return canon, True

    local_key: NodeKey = ("L", member, base_sym)
    if local_key in sym_table.alias_to_canon:
        return sym_table.alias_to_canon[local_key], False
    global_key: NodeKey = ("G", base_sym)
    if global_key in sym_table.alias_to_canon:
        return sym_table.alias_to_canon[global_key], False
    return global_key, False


def parse_disassembly(
    disasm_path: Path, arch: str, sym_table: SymbolTable
) -> ParsedDisassembly:
    result = ParsedDisassembly()

    # Stage 1: parse lines strictly and group instructions by function block.
    blocks: list[tuple[str, str, NodeKey, list[str], list[DisasmItem]]] = []
    current_member: str | None = None
    current_section: str | None = None
    current_func: NodeKey | None = None
    current_label_lines: list[str] = []
    current_items: list[DisasmItem] = []

    def flush_block() -> None:
        nonlocal current_func, current_label_lines, current_items
        if current_func is not None and current_member is not None and current_section is not None:
            blocks.append(
                (
                    current_member,
                    current_section,
                    current_func,
                    current_label_lines,
                    current_items,
                )
            )
            raw_block = list(current_label_lines)
            for item in current_items:
                raw_block.extend(item.raw_lines)
            result.func_blocks[current_func].append(
                (current_member, current_section, raw_block)
            )
        current_func = None
        current_label_lines = []
        current_items = []

    with disasm_path.open("r", encoding="utf-8", errors="replace") as fh:
        for lineno, raw_line in enumerate(fh, start=1):
            line = raw_line.rstrip("\r\n")
            if not line.strip():
                continue

            if SKIPPED_ZEROS_RE.match(line):
                if current_func is not None:
                    if current_items:
                        current_items[-1].raw_lines.append(line)
                    else:
                        current_label_lines.append(line)
                continue

            m_rel = RELOC_RE.match(line)
            if m_rel:
                if current_items:
                    r_off = int(m_rel.group("offset"), 16)
                    r_type = m_rel.group("type")
                    r_base, r_add = parse_reloc_symbol(m_rel.group("symbol"))
                    current_items[-1].relocs.append((r_off, r_type, r_base, r_add))
                    current_items[-1].raw_lines.append(line)
                continue

            m_mem = MEMBER_HEADER_RE.match(line)
            if m_mem:
                flush_block()
                if m_mem.group("member") is not None:
                    current_member = extract_member_name(m_mem.group("member"))
                else:
                    current_member = extract_member_name(m_mem.group("file"))
                result.member_formats[current_member] = m_mem.group("format")
                current_section = None
                continue

            m_sec = SECTION_HEADER_RE.match(line)
            if m_sec:
                flush_block()
                current_section = m_sec.group("section")
                continue

            m_lbl = LABEL_RE.match(line)
            if m_lbl:
                addr = int(m_lbl.group("address"), 16)
                sym = m_lbl.group("symbol")
                loc = (current_member or "", current_section or "", addr)
                if loc in sym_table.addr_to_canon and sym in sym_table.addr_names[loc]:
                    canon = sym_table.addr_to_canon[loc]
                    if canon == current_func and not current_items:
                        current_label_lines.append(line)
                    else:
                        flush_block()
                        current_func = canon
                        current_label_lines = [line]
                        current_items = []
                else:
                    # Internal label inside the current function (for example `.Lpcrel_hi0`).
                    if current_func is not None:
                        if current_items:
                            current_items[-1].raw_lines.append(line)
                        else:
                            current_label_lines.append(line)
                continue

            if SECOND_COMMENT_RE.match(line) and current_items:
                # Below a call or a jump it could name a target that the analysis has to follow.
                if not current_items[-1].mnemonic.startswith(("call", "j")):
                    current_items[-1].raw_lines.append(line)
                    continue

            m_ins = INSN_LINE_RE.match(line)
            if m_ins:
                raw_part = m_ins.group("raw")
                mnem = m_ins.group("mnemonic").strip()
                operands = (m_ins.group("operands") or "").strip()
                is_data = mnem in DATA_MNEMONICS
                if raw_part.strip():
                    if not (is_data and RAW_BYTES_RE.match(raw_part)):
                        raise MethodBrokenError(
                            f"disassembly line {lineno} has unexpected raw bytes: {line!r}"
                        )
                if current_func is not None:
                    item = DisasmItem(
                        int(m_ins.group("offset"), 16), is_data, mnem, operands, line
                    )
                    current_items.append(item)
                continue

            raise MethodBrokenError(f"unrecognized disassembly line {lineno}: {line!r}")

    flush_block()

    # Stage 2: classify instructions per function block.
    for member, _section, func_key, _labels, items in blocks:
        func_aliases = set(sym_table.nodes[func_key]["aliases"])
        func_raw = sym_table.raw_name(func_key)
        classify_block(
            arch=arch,
            member=member,
            func_key=func_key,
            func_raw=func_raw,
            func_aliases=func_aliases,
            items=items,
            sym_table=sym_table,
            result=result,
        )

    return result


def is_self_target(operands: str, func_aliases: set[str]) -> bool:
    for m in ANGLE_TARGET_RE.finditer(operands):
        target = m.group(1)
        if "+" not in target and "-" not in target and target in func_aliases:
            return True
    return False


def strip_comment(operands: str) -> str:
    for marker in ("#", "@", "//", ";"):
        idx = operands.find(marker)
        if idx != -1:
            operands = operands[:idx]
    idx = operands.find("<")
    if idx != -1:
        operands = operands[:idx]
    return operands.strip()


def classify_block(
    arch: str,
    member: str,
    func_key: NodeKey,
    func_raw: str,
    func_aliases: set[str],
    items: list[DisasmItem],
    sym_table: SymbolTable,
    result: ParsedDisassembly,
) -> None:
    # Record every section symbol referenced anywhere in this function for excerpting.
    sec_syms = sym_table.section_symbols.get(member, set())
    for item in items:
        for _off, _rt, base, _add in item.relocs:
            if base in sec_syms:
                result.func_section_refs[func_key].add(base)

    def add_resolved_edge(
        edge_kind: str, reloc_type: str, base_sym: str, addend: int, insn_desc: str
    ) -> None:
        target, is_sec = resolve_reloc_target(
            member, reloc_type, base_sym, addend, arch, sym_table
        )
        if target is None:
            result.indirect_calls[func_key].append(
                f"unresolved section relocation {reloc_type} {base_sym}{addend:+#x} on {insn_desc}"
            )
            return
        if is_sec:
            result.func_section_refs[func_key].add(base_sym)
        if edge_kind == "call":
            result.calls[func_key].add(target)
            result.total_calls += 1
        else:
            result.tail_calls[func_key].add(target)
            result.total_calls += 1

    if is_thumb(arch):
        for item in items:
            if item.is_data:
                continue
            mnem = item.mnemonic.lower()
            ops_clean = strip_comment(item.operands)
            insn_desc = f"{mnem} {ops_clean}".strip()
            call_rels = [r for r in item.relocs if r[1] in THUMB_CALL_RELOCS]
            tail_rels = [r for r in item.relocs if r[1] in THUMB_TAIL_RELOCS]

            if mnem in ("bl", "bl.w"):
                if call_rels:
                    for _off, rt, base, add in call_rels:
                        add_resolved_edge("call", rt, base, add, insn_desc)
                elif not item.relocs and is_self_target(item.operands, func_aliases):
                    result.calls[func_key].add(func_key)
                    result.total_calls += 1
                continue

            if mnem == "blx":
                if call_rels:
                    for _off, rt, base, add in call_rels:
                        add_resolved_edge("call", rt, base, add, insn_desc)
                else:
                    result.indirect_calls[func_key].append(insn_desc)
                continue

            if THUMB_BRANCH_RE.match(mnem):
                if tail_rels:
                    for _off, rt, base, add in tail_rels:
                        add_resolved_edge("tail", rt, base, add, insn_desc)
                continue

            if mnem == "bx":
                if ops_clean.lower() != "lr":
                    result.indirect_jumps[func_key].append(insn_desc)
                continue

            if mnem in ("pop", "pop.w"):
                # `pop {..., pc}` is a return, never an indirect jump.
                continue

            if mnem in ("tbb", "tbh"):
                result.indirect_jumps[func_key].append(insn_desc)
                continue

            if mnem in ("mov", "movs", "add", "adds"):
                parts = [p.strip().lower() for p in ops_clean.split(",")]
                if parts and parts[0] == "pc":
                    result.indirect_jumps[func_key].append(insn_desc)
                continue

            if mnem in ("ldr", "ldr.w"):
                parts = [p.strip().lower() for p in ops_clean.split(",", 1)]
                if len(parts) == 2 and parts[0] == "pc":
                    rhs_norm = re.sub(r"\s+", "", parts[1])
                    if rhs_norm != "[sp],#4":
                        result.indirect_jumps[func_key].append(insn_desc)
                continue
        return

    if arch == "riscv32":
        i = 0
        n = len(items)
        while i < n:
            item = items[i]
            if item.is_data:
                i += 1
                continue
            mnem = item.mnemonic.lower()
            ops_clean = strip_comment(item.operands)
            insn_desc = f"{mnem} {ops_clean}".strip()

            # Check `auipc rX` + `jalr rd, off(rX)` pair.
            if mnem == "auipc" and i + 1 < n and not items[i + 1].is_data:
                nxt = items[i + 1]
                nxt_mnem = nxt.mnemonic.lower()
                if nxt_mnem == "jalr":
                    auipc_parts = [p.strip().lower() for p in ops_clean.split(",")]
                    auipc_rd = auipc_parts[0] if auipc_parts else ""
                    nxt_ops_clean = strip_comment(nxt.operands)
                    m_jalr = re.match(
                        r"^(?P<rd>[a-z0-9]+)\s*,\s*[^()]+\((?P<rs>[a-z0-9]+)\)$",
                        nxt_ops_clean.lower(),
                    )
                    if m_jalr and m_jalr.group("rs") == auipc_rd:
                        jalr_rd = m_jalr.group("rd")
                        auipc_call_rels = [
                            r for r in item.relocs if r[1] in RISCV_AUIPC_CALL_RELOCS
                        ]
                        if auipc_call_rels:
                            edge_kind = "tail" if jalr_rd == "zero" else "call"
                            for _off, rt, base, add in auipc_call_rels:
                                add_resolved_edge(
                                    edge_kind,
                                    rt,
                                    base,
                                    add,
                                    f"{insn_desc}; {nxt_mnem} {nxt_ops_clean}",
                                )
                            i += 2
                            continue
                        non_relax_rels = [
                            r for r in item.relocs if r[1] not in RISCV_ADDR_RELOCS
                        ]
                        if (
                            not non_relax_rels
                            and not nxt.relocs
                            and auipc_rd == "ra"
                            and jalr_rd == "ra"
                            and is_self_target(nxt.operands, func_aliases)
                        ):
                            result.calls[func_key].add(func_key)
                            result.total_calls += 1
                            i += 2
                            continue

            if mnem == "jal":
                parts = [p.strip().lower() for p in ops_clean.split(",")]
                rd = parts[0] if parts else ""
                jal_rels = [r for r in item.relocs if r[1] in RISCV_JAL_RELOCS]
                if jal_rels:
                    edge_kind = "tail" if rd == "zero" else "call"
                    for _off, rt, base, add in jal_rels:
                        add_resolved_edge(edge_kind, rt, base, add, insn_desc)
                elif not item.relocs and rd == "ra" and is_self_target(item.operands, func_aliases):
                    result.calls[func_key].add(func_key)
                    result.total_calls += 1
                i += 1
                continue

            if mnem == "c.jal":
                jal_rels = [r for r in item.relocs if r[1] in RISCV_JAL_RELOCS]
                if jal_rels:
                    for _off, rt, base, add in jal_rels:
                        add_resolved_edge("call", rt, base, add, insn_desc)
                elif not item.relocs and is_self_target(item.operands, func_aliases):
                    result.calls[func_key].add(func_key)
                    result.total_calls += 1
                i += 1
                continue

            if mnem == "c.j":
                jal_rels = [r for r in item.relocs if r[1] in RISCV_JAL_RELOCS]
                if jal_rels:
                    for _off, rt, base, add in jal_rels:
                        add_resolved_edge("tail", rt, base, add, insn_desc)
                i += 1
                continue

            if mnem in RISCV_BRANCH_MNEMONICS:
                br_rels = [r for r in item.relocs if r[1] in RISCV_BRANCH_RELOCS]
                for _off, rt, base, add in br_rels:
                    target, is_sec = resolve_reloc_target(
                        member, rt, base, add, arch, sym_table
                    )
                    if target is None:
                        result.indirect_calls[func_key].append(
                            f"unresolved section relocation {rt} {base}{add:+#x} on {insn_desc}"
                        )
                    elif target != func_key:
                        if is_sec:
                            result.func_section_refs[func_key].add(base)
                        result.tail_calls[func_key].add(target)
                        result.total_calls += 1
                i += 1
                continue

            if mnem == "jalr":
                m_jalr = re.match(
                    r"^(?P<rd>[a-z0-9]+)\s*,\s*[^()]+\((?P<rs>[a-z0-9]+)\)$",
                    ops_clean.lower(),
                )
                if m_jalr:
                    rd = m_jalr.group("rd")
                    rs = m_jalr.group("rs")
                    if rd != "zero":
                        result.indirect_calls[func_key].append(insn_desc)
                    else:
                        if rs == "ra":
                            pass
                        elif rs == "t0" and is_outlined_name(func_raw):
                            pass
                        else:
                            result.indirect_jumps[func_key].append(insn_desc)
                else:
                    # Fallback if operands did not match standard rd, off(rs) shape.
                    result.indirect_calls[func_key].append(insn_desc)
                i += 1
                continue

            if mnem == "c.jalr":
                result.indirect_calls[func_key].append(insn_desc)
                i += 1
                continue

            if mnem == "c.jr":
                rs = ops_clean.lower()
                if rs == "ra":
                    pass
                elif rs == "t0" and is_outlined_name(func_raw):
                    pass
                else:
                    result.indirect_jumps[func_key].append(insn_desc)
                i += 1
                continue

            i += 1
        return

    if arch == "x86_64":
        for item in items:
            if item.is_data:
                continue
            mnem = item.mnemonic.lower()
            ops_clean = strip_comment(item.operands)
            insn_desc = f"{mnem} {ops_clean}".strip()
            call_rels = [r for r in item.relocs if r[1] in X86_CALL_RELOCS]

            if mnem in ("call", "callq"):
                if call_rels:
                    for _off, rt, base, add in call_rels:
                        add_resolved_edge("call", rt, base, add, insn_desc)
                elif ops_clean.startswith("*"):
                    result.indirect_calls[func_key].append(insn_desc)
                elif not item.relocs and is_self_target(item.operands, func_aliases):
                    result.calls[func_key].add(func_key)
                    result.total_calls += 1
                continue

            if mnem in ("jmp", "jmpq") or X86_JCC_RE.match(mnem):
                if call_rels:
                    for _off, rt, base, add in call_rels:
                        add_resolved_edge("tail", rt, base, add, insn_desc)
                elif mnem in ("jmp", "jmpq") and ops_clean.startswith("*"):
                    # Indirect jump or jump table (with no relocation or R_X86_64_32/32S/64).
                    result.indirect_jumps[func_key].append(insn_desc)
                continue

        return

    raise MethodBrokenError(f"unsupported architecture: {arch!r}")


def iterative_tarjan_scc(
    nodes: set[NodeKey], adj: dict[NodeKey, set[NodeKey]]
) -> list[list[NodeKey]]:
    """Computes strongly connected components iteratively in reverse topological order."""
    index_counter = 0
    indices: dict[NodeKey, int] = {}
    lowlink: dict[NodeKey, int] = {}
    on_stack: set[NodeKey] = set()
    tarjan_stack: list[NodeKey] = []
    sccs: list[list[NodeKey]] = []

    for start in sorted(nodes):
        if start in indices:
            continue
        indices[start] = lowlink[start] = index_counter
        index_counter += 1
        tarjan_stack.append(start)
        on_stack.add(start)

        work_stack: list[tuple[NodeKey, list[NodeKey], int]] = [
            (start, sorted(adj.get(start, set())), 0)
        ]
        while work_stack:
            v, neighbors, idx = work_stack[-1]
            if idx < len(neighbors):
                work_stack[-1] = (v, neighbors, idx + 1)
                w = neighbors[idx]
                if w not in indices:
                    indices[w] = lowlink[w] = index_counter
                    index_counter += 1
                    tarjan_stack.append(w)
                    on_stack.add(w)
                    work_stack.append((w, sorted(adj.get(w, set())), 0))
                elif w in on_stack:
                    if indices[w] < lowlink[v]:
                        lowlink[v] = indices[w]
            else:
                work_stack.pop()
                if work_stack:
                    parent = work_stack[-1][0]
                    if lowlink[v] < lowlink[parent]:
                        lowlink[parent] = lowlink[v]
                if lowlink[v] == indices[v]:
                    comp: list[NodeKey] = []
                    while True:
                        w = tarjan_stack.pop()
                        on_stack.remove(w)
                        comp.append(w)
                        if w == v:
                            break
                    sccs.append(comp)
    return sccs


class CallGraphEvaluator:
    """Computes deepest call chains and reachability over an archive's call graph."""

    def __init__(
        self,
        arch: str,
        frames: dict[NodeKey, int],
        calls: dict[NodeKey, set[NodeKey]],
        tail_calls: dict[NodeKey, set[NodeKey]],
        indirect_calls: dict[NodeKey, list[str]],
        indirect_jumps: dict[NodeKey, list[str]],
        display_names: dict[NodeKey, str],
        raw_names: dict[NodeKey, str],
    ) -> None:
        self.arch = arch
        self.c = call_push_bytes(arch)
        self.frames = frames
        self.calls = calls
        self.tail_calls = tail_calls
        self.indirect_calls = indirect_calls
        self.indirect_jumps = indirect_jumps
        self.display_names = display_names
        self.raw_names = raw_names

        all_nodes: set[NodeKey] = set(frames.keys()) | set(display_names.keys())
        adj: dict[NodeKey, set[NodeKey]] = defaultdict(set)
        for u, ws in calls.items():
            all_nodes.add(u)
            for w in ws:
                all_nodes.add(w)
                adj[u].add(w)
        for u, ws in tail_calls.items():
            all_nodes.add(u)
            for w in ws:
                all_nodes.add(w)
                adj[u].add(w)
        for u in indirect_calls:
            all_nodes.add(u)
        for u in indirect_jumps:
            all_nodes.add(u)

        self.all_nodes = all_nodes
        self.adj = adj
        self.sccs = iterative_tarjan_scc(all_nodes, adj)
        self.node_to_scc: dict[NodeKey, int] = {}
        self.scc_is_cycle: list[bool] = []
        for scc_id, comp in enumerate(self.sccs):
            for u in comp:
                self.node_to_scc[u] = scc_id
            if len(comp) >= 2:
                self.scc_is_cycle.append(True)
            else:
                u = comp[0]
                self.scc_is_cycle.append(u in adj.get(u, set()))

        self._dp_cache: dict[int | RootDepths, tuple[list[int], list[tuple[Any, ...]]]] = {}

    def frame_of(self, u: NodeKey) -> int:
        return self.frames.get(u, 0)

    def leaf_of(self, u: NodeKey) -> int:
        if self.arch != "x86_64":
            return 0
        if self.calls.get(u) or self.indirect_calls.get(u):
            return 0
        return 128

    def raw_of(self, u: NodeKey) -> str:
        return self.raw_names.get(u, u[-1])

    def display_of(self, u: NodeKey) -> str:
        return self.display_names.get(u, u[-1])

    def _eval_k(self, k: int | RootDepths) -> tuple[list[int], list[tuple[Any, ...]]]:
        if k in self._dp_cache:
            return self._dp_cache[k]

        d_scc: list[int] = [0] * len(self.sccs)
        witness: list[tuple[Any, ...]] = [("self",)] * len(self.sccs)

        for scc_id, comp in enumerate(self.sccs):
            if not self.scc_is_cycle[scc_id]:
                v = comp[0]
                fv = self.frame_of(v)
                best = fv + self.leaf_of(v)
                best_w: tuple[Any, ...] = ("self",)

                if self.indirect_calls.get(v):
                    cand = fv + self.c
                    if cand > best:
                        best = cand
                        best_w = ("indirect",)

                for w in sorted(self.calls.get(v, set())):
                    w_scc = self.node_to_scc[w]
                    cand = fv + d_scc[w_scc] + self.c + outlined_overhead(self.arch, self.raw_of(w))
                    if cand > best:
                        best = cand
                        best_w = ("call", w)

                for w in sorted(self.tail_calls.get(v, set())):
                    w_scc = self.node_to_scc[w]
                    cand = d_scc[w_scc]
                    if cand > best:
                        best = cand
                        best_w = ("tail", w)

                d_scc[scc_id] = best
                witness[scc_id] = best_w
            else:
                comp_set = set(comp)
                one_level = sum(self.frame_of(u) + self.c for u in comp)
                best_exit = 0
                best_exit_w: tuple[Any, ...] = ("none",)

                for u in sorted(comp):
                    if self.indirect_calls.get(u):
                        if self.c > best_exit:
                            best_exit = self.c
                            best_exit_w = ("indirect", u)
                    for w in sorted(self.calls.get(u, set())):
                        if w in comp_set:
                            continue
                        w_scc = self.node_to_scc[w]
                        cand = d_scc[w_scc] + self.c + outlined_overhead(self.arch, self.raw_of(w))
                        if cand > best_exit:
                            best_exit = cand
                            best_exit_w = ("call", u, w)
                    for w in sorted(self.tail_calls.get(u, set())):
                        if w in comp_set:
                            continue
                        w_scc = self.node_to_scc[w]
                        cand = d_scc[w_scc]
                        if cand > best_exit:
                            best_exit = cand
                            best_exit_w = ("tail", u, w)

                depth = cycle_depth([self.display_of(u) for u in comp], k)
                d_scc[scc_id] = depth * one_level + best_exit
                witness[scc_id] = ("cycle", depth, one_level, best_exit_w)

        self._dp_cache[k] = (d_scc, witness)
        return d_scc, witness

    def chain_bytes(self, root: NodeKey, k: int | RootDepths) -> int:
        d_scc, _ = self._eval_k(k)
        return d_scc[self.node_to_scc[root]]

    def short_cube_root_bytes(self, root: NodeKey) -> int:
        """Estimate the inherent cube root of a 200-bit value in Uint<U65536>."""
        # Four significant u64 limbs need 3*4+2 limbs in the local buffer. A
        # constant input alone cannot prune the other arm of an out-of-line
        # call. Drop only the separate array frame. Arrays inlined into a
        # shared caller still count, as do the full-width result frames.
        nodes = {
            u for u in self.reachable(root)
            if "root_arrays_into" not in self.display_of(u)
        }
        short = CallGraphEvaluator(
            self.arch,
            {u: self.frames[u] for u in nodes if u in self.frames},
            {u: self.calls[u] & nodes for u in nodes if u in self.calls},
            {u: self.tail_calls[u] & nodes for u in nodes if u in self.tail_calls},
            {u: self.indirect_calls[u] for u in nodes if u in self.indirect_calls},
            {u: self.indirect_jumps[u] for u in nodes if u in self.indirect_jumps},
            {u: self.display_of(u) for u in nodes},
            {u: self.raw_of(u) for u in nodes},
        )
        return short.chain_bytes(root, probe_depths(200, "cube_root"))

    def deepest_path(self, root: NodeKey, k: int | RootDepths) -> list[dict[str, Any]]:
        _, witness = self._eval_k(k)
        path: list[dict[str, Any]] = []
        visited_sccs: set[int] = set()
        curr: NodeKey | None = root

        while curr is not None:
            scc_id = self.node_to_scc[curr]
            if scc_id in visited_sccs:
                break
            visited_sccs.add(scc_id)
            w = witness[scc_id]
            if w[0] == "cycle":
                comp = sorted(self.sccs[scc_id])
                _, cyc_k, one_level, exit_w = w
                path.append(
                    {
                        "cycle": [self.display_of(u) for u in comp],
                        "depth": cyc_k,
                        "level_bytes": one_level,
                        "frame": cyc_k * one_level,
                    }
                )
                if exit_w[0] in ("call", "tail"):
                    curr = exit_w[2]
                else:
                    curr = None
            else:
                path.append(
                    {
                        "name": self.display_of(curr),
                        "raw_name": self.raw_of(curr),
                        "frame": self.frame_of(curr),
                        "edge": w[0],
                    }
                )
                if w[0] in ("call", "tail"):
                    curr = w[1]
                else:
                    curr = None
        return path

    def reachable(self, root: NodeKey) -> set[NodeKey]:
        seen: set[NodeKey] = {root}
        q: deque[NodeKey] = deque([root])
        while q:
            u = q.popleft()
            for w in self.adj.get(u, set()):
                if w not in seen:
                    seen.add(w)
                    q.append(w)
        return seen


def evaluate_canaries(
    arch: str,
    opt: str,
    sym_table: SymbolTable,
    evaluator: CallGraphEvaluator,
) -> tuple[dict[str, Any], list[str]]:
    """Checks the six built-in canaries. Returns (results, errors)."""
    required = ["outer", "inner", "recursive", "mutual", "indirect", "tail"]
    results: dict[str, Any] = {}
    errors: list[str] = []

    keys: dict[str, NodeKey] = {}
    for cname in required:
        full = f"karat_probe__canary__{cname}"
        if full not in sym_table.probes:
            errors.append(f"missing canary probe {full}")
        else:
            keys[cname] = sym_table.probes[full]

    if errors:
        return results, errors

    c = call_push_bytes(arch)

    # inner
    k_inner = keys["inner"]
    own_inner = evaluator.frame_of(k_inner)
    leaf_inner = evaluator.leaf_of(k_inner)
    chain_inner = evaluator.chain_bytes(k_inner, 1)
    inner_callees = set(evaluator.calls.get(k_inner, set())) | set(
        evaluator.tail_calls.get(k_inner, set())
    )
    bad_inner_callees: list[str] = []
    for w in sorted(inner_callees):
        raw_w = evaluator.raw_of(w)
        dem_w = strip_crate_hashes(evaluator.display_of(w))
        if is_outlined_name(raw_w):
            continue
        if opt == "0" and dem_w.startswith("core::hint::black_box"):
            continue
        bad_inner_callees.append(evaluator.display_of(w))
    inner_ok = (
        own_inner + leaf_inner >= 1024
        and not bad_inner_callees
        and not evaluator.indirect_calls.get(k_inner)
    )
    results["inner"] = {
        "ok": inner_ok,
        "own": own_inner,
        "leaf": leaf_inner,
        "chain": chain_inner,
        "unexpected_callees": bad_inner_callees,
    }
    if not inner_ok:
        errors.append(
            f"canary inner failed: own={own_inner}, leaf={leaf_inner}, "
            f"unexpected_callees={bad_inner_callees}"
        )

    # outer
    k_outer = keys["outer"]
    own_outer = evaluator.frame_of(k_outer)
    chain_outer = evaluator.chain_bytes(k_outer, 1)
    calls_inner = k_inner in evaluator.calls.get(k_outer, set())
    outer_ok = (
        own_outer >= 2048
        and calls_inner
        and chain_outer >= own_outer + chain_inner + c
    )
    results["outer"] = {
        "ok": outer_ok,
        "own": own_outer,
        "chain": chain_outer,
        "calls_inner": calls_inner,
    }
    if not outer_ok:
        errors.append(
            f"canary outer failed: own={own_outer}, chain={chain_outer}, "
            f"calls_inner={calls_inner}, chain_inner={chain_inner}, c={c}"
        )

    # recursive
    k_rec = keys["recursive"]
    rec_tree = evaluator.reachable(k_rec)
    self_loops = [
        u
        for u in sorted(rec_tree)
        if u in evaluator.adj.get(u, set()) and evaluator.frame_of(u) >= 64
    ]
    rec_ok = bool(self_loops)
    results["recursive"] = {
        "ok": rec_ok,
        "own": evaluator.frame_of(k_rec),
        "chain": evaluator.chain_bytes(k_rec, 1),
        "self_loops": [
            {"name": evaluator.display_of(u), "frame": evaluator.frame_of(u)}
            for u in self_loops
        ],
    }
    if not rec_ok:
        errors.append("canary recursive failed: no reachable self-loop with frame >= 64")

    # mutual
    k_mut = keys["mutual"]
    mut_tree = evaluator.reachable(k_mut)
    mut_sccs = []
    seen_scc_ids: set[int] = set()
    for u in sorted(mut_tree):
        sid = evaluator.node_to_scc[u]
        if sid not in seen_scc_ids and len(evaluator.sccs[sid]) >= 2:
            seen_scc_ids.add(sid)
            mut_sccs.append([evaluator.display_of(x) for x in sorted(evaluator.sccs[sid])])
    mut_ok = any(len(comp) == 2 for comp in mut_sccs)
    results["mutual"] = {
        "ok": mut_ok,
        "own": evaluator.frame_of(k_mut),
        "chain": evaluator.chain_bytes(k_mut, 1),
        "components": mut_sccs,
    }
    if not mut_ok:
        errors.append(
            f"canary mutual failed: expected a 2-function SCC, found {mut_sccs}"
        )

    # indirect
    k_ind = keys["indirect"]
    ind_calls = list(evaluator.indirect_calls.get(k_ind, []))
    ind_ok = bool(ind_calls)
    results["indirect"] = {
        "ok": ind_ok,
        "own": evaluator.frame_of(k_ind),
        "chain": evaluator.chain_bytes(k_ind, 1),
        "indirect_calls": ind_calls,
    }
    if not ind_ok:
        errors.append("canary indirect failed: no indirect call recorded on canary")

    # tail
    k_tail = keys["tail"]
    tail_tree = evaluator.reachable(k_tail)
    tail_targets = [
        u
        for u in sorted(tail_tree)
        if u != k_tail and evaluator.frame_of(u) + evaluator.leaf_of(u) >= 1536
    ]
    tail_ok = False
    tail_call_made = False
    tail_target_info: dict[str, Any] | None = None
    own_tail = evaluator.frame_of(k_tail)
    leaf_tail = evaluator.leaf_of(k_tail)
    chain_tail = evaluator.chain_bytes(k_tail, 1)

    if tail_targets:
        # Prefer direct callee (tail or call) if multiple match.
        direct_t = [
            u
            for u in tail_targets
            if u in evaluator.tail_calls.get(k_tail, set())
            or u in evaluator.calls.get(k_tail, set())
        ]
        target = direct_t[0] if direct_t else tail_targets[0]
        chain_target = evaluator.chain_bytes(target, 1)
        is_tail_edge = target in evaluator.tail_calls.get(k_tail, set())
        tail_call_made = is_tail_edge
        if is_tail_edge and not evaluator.calls.get(k_tail, set()):
            tail_ok = chain_tail == max(own_tail + leaf_tail, chain_target)
        elif is_tail_edge:
            # At opt=0, tail may also call black_box alongside a tail jump; check upper bound.
            tail_ok = chain_tail >= max(own_tail + leaf_tail, chain_target)
        else:
            tail_ok = chain_tail >= own_tail + chain_target + c
        tail_target_info = {
            "name": evaluator.display_of(target),
            "frame": evaluator.frame_of(target),
            "chain": chain_target,
        }

    results["tail"] = {
        "ok": tail_ok,
        "own": own_tail,
        "leaf": leaf_tail,
        "chain": chain_tail,
        "tail_call": tail_call_made,
        "target": tail_target_info,
    }
    if not tail_ok:
        errors.append(
            f"canary tail failed: own={own_tail}, chain={chain_tail}, "
            f"tail_call={tail_call_made}, target={tail_target_info}"
        )

    return results, errors


def work_stack_location(table: SymbolTable) -> tuple[str, str, int]:
    """Locate the retained object, excluding undefined references and section symbols."""
    found = []
    for member, listing in zip(table.member_names, table.dem_members):
        for item in listing.get("Symbols", []):
            sym = item["Symbol"]
            if sym["Type"]["Name"] != "Object" or not sym["Section"]["Value"]:
                continue
            if "KARAT_PROBE_WORK_STACK" in sym["Name"]["Name"]:
                if sym["Size"] != 8:
                    raise MethodBrokenError("WORK_STACK must have eight bytes")
                found.append((member, sym["Section"]["Name"], sym["Value"]))
    if len(found) != 1:
        raise MethodBrokenError(f"expected one WORK_STACK object, found {len(found)}")
    return found[0]


def decode_work_stack(dump: str, member: str, section: str, offset: int) -> int:
    """Read eight little-endian bytes, possibly crossing two llvm-objdump lines."""
    selected = active = False
    data = bytearray()
    for line in dump.splitlines():
        header = MEMBER_HEADER_RE.match(line)
        if header:
            selected = extract_member_name(header["member"] or header["file"]) == member
            active = False
        elif line.startswith("Contents of section "):
            active = selected and line == f"Contents of section {section}:"
        elif active:
            # The four groups of four bytes precede a printable rendering.
            row = re.match(r"^\s*([0-9a-fA-F]+)\s+(.+)", line)
            if row:
                start = int(row[1], 16)
                try:
                    raw = bytes.fromhex(row[2][:35])
                except ValueError as exc:
                    raise MethodBrokenError(f"invalid WORK_STACK section line: {line}") from exc
                pos = offset + len(data) - start
                if 0 <= pos < len(raw):
                    data.extend(raw[pos:pos + 8 - len(data)])
                    if len(data) == 8:
                        return int.from_bytes(data, "little")
    raise MethodBrokenError(f"missing WORK_STACK bytes in {member}:{section}+{offset}")


def read_work_stack(objdump: str, directory: Path, table: SymbolTable) -> int:
    member, section, offset = work_stack_location(table)
    result = subprocess.run(
        [objdump, "--full-contents", f"--section={section}", directory / "libkarat_stack_probes.a"],
        capture_output=True, text=True,
    )
    if result.returncode:
        raise MethodBrokenError(f"could not dump WORK_STACK: {result.stderr}")
    return decode_work_stack(result.stdout, member, section, offset)


def analyze_directory(
    arch: str, target: str, opt: str, build: str, directory: Path, objdump: str
) -> tuple[dict[str, Any], str]:
    symbols_path = directory / "symbols.json"
    demangled_path = directory / "symbols-demangled.json"
    frames_path = directory / "frames.json"
    disasm_path = directory / "disassembly.txt"
    err_path = directory / "readobj.err"

    sym_table = parse_symbols(symbols_path, demangled_path, arch)
    frames, readobj_warnings, _ = parse_frames(frames_path, err_path, sym_table)
    disasm = parse_disassembly(disasm_path, arch, sym_table)

    if disasm.total_calls == 0:
        raise MethodBrokenError("disassembly yielded no call or tail-call edges at all")

    # Check that every probe has a reported stack-size frame.
    probe_keys = sym_table.probes
    if probe_keys:
        with_frame = [name for name, k in probe_keys.items() if k in frames]
        without_frame = [name for name, k in probe_keys.items() if k not in frames]
        if not with_frame:
            raise NoFramesError("no probe in the build has a stack-size frame")
        if without_frame:
            sample = ", ".join(sorted(without_frame)[:10])
            raise MethodBrokenError(
                f"{len(without_frame)} of {len(probe_keys)} probes lack a stack-size frame "
                f"(first: {sample})"
            )

    display_names = {k: info["demangled"] for k, info in sym_table.nodes.items()}
    raw_names = {k: info["raw_name"] for k, info in sym_table.nodes.items()}
    evaluator = CallGraphEvaluator(
        arch=arch,
        frames=frames,
        calls=disasm.calls,
        tail_calls=disasm.tail_calls,
        indirect_calls=disasm.indirect_calls,
        indirect_jumps=disasm.indirect_jumps,
        display_names=display_names,
        raw_names=raw_names,
    )

    canaries, canary_errors = evaluate_canaries(arch, opt, sym_table, evaluator)

    # Collect per-probe measurements and global flags.
    probes_out: list[dict[str, Any]] = []
    flag_missing: dict[str, list[str]] = defaultdict(list)
    flag_indirect_calls: dict[str, list[str]] = defaultdict(list)
    flag_indirect_jumps: dict[str, list[str]] = defaultdict(list)
    flag_cycles: dict[str, list[str]] = defaultdict(list)
    flag_outlined: dict[str, list[str]] = defaultdict(list)
    flag_folded: list[dict[str, Any]] = []

    for raw_probe_name in sorted(sym_table.probes.keys()):
        meta = parse_probe_name(raw_probe_name)
        if meta is None or meta["kind"] != "probe":
            continue
        root = sym_table.probes[raw_probe_name]
        bits = meta["bits"]
        integer = meta["family"] in ("uint", "int")
        op = meta["op"]
        depths = recursion_depth(bits) if not integer and op in TEXT_OPS else probe_depths(bits, op)
        own = evaluator.frame_of(root)
        chain = evaluator.chain_bytes(root, depths)
        path = evaluator.deepest_path(root, depths)
        tree_nodes = sorted(evaluator.reachable(root))

        array_bytes = bits // 8
        r_count = meta["l"] + meta["p"]
        arrays_val: float | None = None
        if meta["family"] in ("uint", "int") and bits >= 1024:
            arrays_val = round((chain - r_count * array_bytes) / array_bytes, 1)

        folded = integer and short_integer_chain(op, bits, r_count, chain)
        if folded:
            flag_folded.append(
                {
                    "probe": raw_probe_name,
                    "chain": chain,
                    "array_bytes": array_bytes,
                }
            )

        p_missing: list[str] = []
        p_ind_calls: list[dict[str, Any]] = []
        p_ind_jumps: list[dict[str, Any]] = []
        p_cycles: list[dict[str, Any]] = []
        p_outlined: list[str] = []
        seen_cyc_sccs: set[int] = set()

        for u in tree_nodes:
            u_name = evaluator.display_of(u)
            u_raw = evaluator.raw_of(u)
            if u not in frames:
                p_missing.append(u_name)
                flag_missing[u_name].append(raw_probe_name)
            if disasm.indirect_calls.get(u):
                p_ind_calls.append({"function": u_name, "insns": disasm.indirect_calls[u]})
                flag_indirect_calls[u_name].append(raw_probe_name)
            if disasm.indirect_jumps.get(u):
                p_ind_jumps.append({"function": u_name, "insns": disasm.indirect_jumps[u]})
                flag_indirect_jumps[u_name].append(raw_probe_name)
            if is_outlined_name(u_raw):
                p_outlined.append(u_name)
                flag_outlined[u_name].append(raw_probe_name)
            sid = evaluator.node_to_scc[u]
            if evaluator.scc_is_cycle[sid] and sid not in seen_cyc_sccs:
                seen_cyc_sccs.add(sid)
                comp = sorted(evaluator.sccs[sid])
                comp_names = [evaluator.display_of(x) for x in comp]
                k = cycle_depth(comp_names, depths)
                one_level = sum(evaluator.frame_of(x) + evaluator.c for x in comp)
                p_cycles.append(
                    {
                        "functions": comp_names,
                        "depth": k,
                        "level_bytes": one_level,
                        "bound_bytes": k * one_level,
                    }
                )
                label = " <-> ".join(comp_names) + f" (depth={k}, level={one_level}B)"
                flag_cycles[label].append(raw_probe_name)

        probes_out.append(
            {
                "name": raw_probe_name,
                "family": meta["family"],
                "path_kind": meta["path"],
                "op": meta["op"],
                "bits": bits,
                "l": meta["l"],
                "p": meta["p"],
                "array_bytes": array_bytes,
                "limb_bits": STORAGE_LIMBS.get(op, 64) if integer and bits > 128 else None,
                "chunk_depth": depths.chunks if isinstance(depths, RootDepths) else 1,
                "recursion_depth": max(depths) if isinstance(depths, RootDepths) else depths,
                "own": own,
                "chain": chain,
                "kib": float(format_kib(chain)),
                "arrays": arrays_val,
                "folded": folded,
                "path": path,
                "tree": [evaluator.display_of(u) for u in tree_nodes],
                "missing": p_missing,
                "indirect_calls": p_ind_calls,
                "indirect_jumps": p_ind_jumps,
                "cycles": p_cycles,
                "outlined": p_outlined,
            }
        )
        if (meta["family"], meta["path"], meta["op"], bits) == SHORT_CUBE_PROBE:
            probes_out[-1]["short_chain"] = evaluator.short_cube_root_bytes(root)

    flags_out = {
        "missing_frames": {k: sorted(set(v)) for k, v in sorted(flag_missing.items())},
        "indirect_calls": {k: sorted(set(v)) for k, v in sorted(flag_indirect_calls.items())},
        "indirect_jumps": {k: sorted(set(v)) for k, v in sorted(flag_indirect_jumps.items())},
        "cycles": {k: sorted(set(v)) for k, v in sorted(flag_cycles.items())},
        "outlined_calls": {k: sorted(set(v)) for k, v in sorted(flag_outlined.items())},
        "folded_probes": flag_folded,
        "duplicate_globals": sym_table.duplicate_globals,
        "readobj_warnings": readobj_warnings,
        "no_probes": len(probes_out) == 0,
    }

    data = {
        "target": target,
        "opt": opt,
        "build": build,
        "work_stack": read_work_stack(objdump, directory, sym_table),
        "arch": arch,
        "probe_count": len(probes_out),
        "canaries": canaries,
        "canary_errors": canary_errors,
        "probes": probes_out,
        "flags": flags_out,
    }

    summary = render_build_summary(data)
    if canary_errors:
        # Write diagnostics before failing so the artifact captures them.
        (directory / "stack.json").write_text(
            json.dumps(data, indent=2) + "\n", encoding="utf-8"
        )
        (directory / "summary.md").write_text(summary, encoding="utf-8")
        raise MethodBrokenError("; ".join(canary_errors))

    return data, summary


def render_build_summary(data: dict[str, Any]) -> str:
    flags = data["flags"]
    lines: list[str] = [
        f"### Build `{data['build']}` (`{data['target']}`, `opt-level = {data['opt']}`)",
        "",
        f"- `WORK_STACK`: {data['work_stack']} bytes",
        (
            f"- **Counts:** probes={data['probe_count']}, "
            f"missing frames={len(flags['missing_frames'])}, "
            f"indirect calls={len(flags['indirect_calls'])}, "
            f"indirect jumps={len(flags['indirect_jumps'])}, "
            f"cycles={len(flags['cycles'])}, "
            f"outlined={len(flags['outlined_calls'])}, "
            f"folded={len(flags['folded_probes'])}"
        ),
    ]
    lines.append("- Integer conversions follow the larger child of the 2/3 split to 16 slots "
                 "on output and 32 on input. "
                 "Nested arithmetic cycles allow a pieces call per halving and two extra levels.")
    if flags["no_probes"]:
        lines.append("- **Warning:** build contained no operation probes.")
    if flags["readobj_warnings"]:
        lines.append("- **llvm-readobj warnings:**")
        for w in flags["readobj_warnings"]:
            lines.append(f"  - `{w}`")

    lines.extend(["", "#### Canaries", "", "| Canary | Status | Own (B) | Chain (B) | Notes |", "|---|---|---|---|---|"])
    for cname in ("outer", "inner", "recursive", "mutual", "indirect", "tail"):
        c = data["canaries"].get(cname)
        if not c:
            lines.append(f"| `{cname}` | missing | — | — | not found |")
            continue
        status = "pass" if c["ok"] else "FAIL"
        extra = ""
        if cname == "tail":
            extra = "tail call" if c.get("tail_call") else "regular call"
        elif cname == "indirect":
            extra = f"{len(c.get('indirect_calls', []))} indirect"
        elif cname == "mutual":
            extra = f"{len(c.get('components', []))} SCC(s)"
        elif cname == "recursive":
            extra = f"{len(c.get('self_loops', []))} self-loop(s)"
        lines.append(
            f"| `{cname}` | {status} | {c.get('own', '—')} | {c.get('chain', '—')} | {extra} |"
        )

    # Index probes for compact tables.
    idx: dict[tuple[str, str, str, int], dict[str, Any]] = {}
    for p in data["probes"]:
        idx[(p["family"], p["path_kind"], p["op"], p["bits"])] = p

    # Integer chains in KiB by family, path, op, width.
    int_paths = sorted(
        {
            (p["family"], p["path_kind"])
            for p in data["probes"]
            if p["family"] in ("uint", "int")
        }
    )
    if int_paths:
        lines.extend(["", "#### Integers (chain in KiB)", ""])
        header = "| Family / Path / Op | " + " | ".join(str(w) for w in INT_WIDTHS) + " |"
        sep = "|---|" + "|".join("---:" for _ in INT_WIDTHS) + "|"
        lines.extend([header, sep])
        for fam, path_kind in int_paths:
            op_list = UINT_OPS if fam == "uint" else INT_OPS
            for op, label in op_list:
                row_vals = []
                any_val = False
                for w in INT_WIDTHS:
                    rec = idx.get((fam, path_kind, op, w))
                    if rec is not None:
                        any_val = True
                        row_vals.append(format_kib(rec["chain"]))
                    else:
                        row_vals.append("—")
                if any_val:
                    lines.append(
                        f"| `{fam}` `{path_kind}` `{label}` | " + " | ".join(row_vals) + " |"
                    )

        # Arrays at 4096, 16384, 65536 bits.
        lines.extend(
            [
                "",
                "#### Integer working-space arrays (`(chain - R*A) / A`)",
                "",
                "| Family / Path / Op | 4096 | 16384 | 65536 |",
                "|---|---:|---:|---:|",
            ]
        )
        for fam, path_kind in int_paths:
            op_list = UINT_OPS if fam == "uint" else INT_OPS
            for op, label in op_list:
                vals = []
                any_val = False
                for w in (4096, 16384, 65536):
                    rec = idx.get((fam, path_kind, op, w))
                    if rec is not None and rec["arrays"] is not None:
                        any_val = True
                        vals.append(f"{rec['arrays']:.1f}")
                    else:
                        vals.append("—")
                if any_val:
                    lines.append(
                        f"| `{fam}` `{path_kind}` `{label}` | " + " | ".join(vals) + " |"
                    )

    # Decimals by storage width.
    dec_paths = sorted(
        {p["path_kind"] for p in data["probes"] if p["family"] == "decimal"}
    )
    if dec_paths:
        lines.extend(["", "#### Decimals (chain in KiB)", ""])
        header = "| Path / Op | " + " | ".join(str(w) for w in DEC_WIDTHS) + " |"
        sep = "|---|" + "|".join("---:" for _ in DEC_WIDTHS) + "|"
        lines.extend([header, sep])
        for path_kind in dec_paths:
            for op, label in DEC_OPS:
                vals = []
                any_val = False
                for w in DEC_WIDTHS:
                    rec = idx.get(("decimal", path_kind, op, w))
                    if rec is not None:
                        any_val = True
                        vals.append(format_kib(rec["chain"]))
                    else:
                        vals.append("—")
                if any_val:
                    lines.append(f"| `{path_kind}` `{label}` | " + " | ".join(vals) + " |")

    # Floats by the width of the format.
    float_paths = sorted(
        {p["path_kind"] for p in data["probes"] if p["family"] == "float"}
    )
    if float_paths:
        lines.extend(["", "#### Floats (chain in KiB)", ""])
        lines.append("| Path / Op | " + " | ".join(str(w) for w in FLOAT_WIDTHS) + " |")
        lines.append("|---|" + "|".join("---:" for _ in FLOAT_WIDTHS) + "|")
        for path_kind in float_paths:
            for op, label in FLOAT_OPS:
                recs = [idx.get(("float", path_kind, op, w)) for w in FLOAT_WIDTHS]
                vals = ["—" if rec is None else format_kib(rec["chain"]) for rec in recs]
                if any(rec is not None for rec in recs):
                    lines.append(f"| `{path_kind}` `{label}` | " + " | ".join(vals) + " |")

    # Flags detail (functions the walk could not follow or measure).
    def emit_flag_section(title: str, mapping: dict[str, list[str]]) -> None:
        if not mapping:
            return
        lines.extend(["", f"#### {title}", ""])
        for name, probes in mapping.items():
            sample = ", ".join(probes[:5])
            more = f" (+{len(probes) - 5} more)" if len(probes) > 5 else ""
            lines.append(f"- `{name}` — {len(probes)} probe(s): {sample}{more}")

    emit_flag_section("Missing frames", flags["missing_frames"])
    emit_flag_section("Indirect calls", flags["indirect_calls"])
    emit_flag_section("Indirect jumps", flags["indirect_jumps"])
    emit_flag_section("Cycles", flags["cycles"])
    emit_flag_section("Outlined calls", flags["outlined_calls"])
    if flags["folded_probes"]:
        lines.extend(["", "#### Folded probes", ""])
        for fp in flags["folded_probes"]:
            lines.append(
                f"- `{fp['probe']}`: chain={fp['chain']} B < array={fp['array_bytes']} B"
            )
    if flags["duplicate_globals"]:
        lines.extend(["", "#### Duplicate global definitions", ""])
        for dg in flags["duplicate_globals"]:
            lines.append(
                f"- `{dg['symbol']}` kept `{dg['kept_member']}`, skipped `{dg['duplicate_member']}`"
            )

    lines.append("")
    return "\n".join(lines)


def short_rustc_version(rustc_version_line: str) -> str:
    """Extracts `rustc X.Y.Z` (or nightly header) from the first line of `rustc -vV`."""
    parts = rustc_version_line.strip().split()
    if len(parts) >= 2 and parts[0] == "rustc":
        return f"rustc {parts[1]}"
    return rustc_version_line.strip() or "unknown compiler"


def load_cells(report_dir: Path) -> list[dict[str, Any]]:
    cells: list[dict[str, Any]] = []
    if not report_dir.is_dir():
        return cells
    for child in sorted(report_dir.iterdir()):
        if not child.is_dir() or not child.name.startswith("stack-cell-"):
            continue
        cell_json_path = child / "cell.json"
        if cell_json_path.is_file():
            meta = json.loads(cell_json_path.read_text(encoding="utf-8"))
        else:
            # Recover target/opt from directory name `stack-cell-<target>-<opt>`.
            rest = child.name[len("stack-cell-") :]
            target_guess, _, opt_guess = rest.rpartition("-")
            meta = {
                "target": target_guess or rest,
                "opt": opt_guess or "?",
                "arch": "?",
                "toolchain": "?",
                "rustc_version": "unknown",
                "notes": ["missing cell.json"],
                "builds": {b: "broken: missing cell.json" for b in BUILDS},
                "times_s": {},
            }

        builds_data: dict[str, dict[str, Any] | None] = {}
        for b in BUILDS:
            s_path = child / b / "stack.json"
            if s_path.is_file():
                builds_data[b] = json.loads(s_path.read_text(encoding="utf-8"))
            else:
                builds_data[b] = None

        cells.append({"dir": child.name, "meta": meta, "data": builds_data})
    return cells


def probe_lookup(build_data: dict[str, Any] | None) -> dict[tuple[str, str, str, int], dict[str, Any]]:
    out: dict[tuple[str, str, str, int], dict[str, Any]] = {}
    if build_data is None:
        return out
    for p in build_data.get("probes", []):
        out[(p["family"], p["path_kind"], p["op"], p["bits"])] = p
    return out


def generate_report(report_dir: Path) -> str:
    cells = load_cells(report_dir)
    today_utc = datetime.now(timezone.utc).strftime("%Y-%m-%d")

    if not cells:
        empty_msg = "No cell of the Stack workflow produced measurements.\n"
        (report_dir / "stack.md").write_text(empty_msg, encoding="utf-8")
        (report_dir / "stack-full.md").write_text(empty_msg, encoding="utf-8")
        return empty_msg

    # Index cells by (target, opt).
    by_key: dict[tuple[str, str], dict[str, Any]] = {}
    for cell in cells:
        by_key[(cell["meta"]["target"], str(cell["meta"]["opt"]))] = cell

    # ---- Build step summary ----
    summary: list[str] = ["# Stack workflow report", "", "## Cells", ""]
    summary.extend(
        [
            "| Target | Opt | Compiler | Inline | Heap | Small-stack | Total (s) | Notes |",
            "|---|---|---|---|---|---|---:|---|",
        ]
    )
    for cell in cells:
        m = cell["meta"]
        comp = short_rustc_version(m.get("rustc_version", "unknown"))
        states = " | ".join(m.get("builds", {}).get(b, "missing") for b in BUILDS)
        tot = m.get("times_s", {}).get("total", "—")
        notes = "; ".join(m.get("notes", [])) or "—"
        summary.append(
            f"| `{m['target']}` | `{m['opt']}` | `{comp}` | {states} | {tot} | {notes} |"
        )

    supplemental = [
        (build, p)
        for c in cells for build in BUILDS for p in (c["data"].get(build) or {}).get("probes", [])
        if p["op"] in STORAGE_LIMBS
    ]
    if supplemental:
        summary.extend(["", "## Integer operations by storage limb width", "",
                        "| Build | Operation | Bits | Limb bits | Maximum chain (KiB) |",
                        "|---|---|---:|---:|---:|"])
        for build, op, bits, limb in sorted({(b, p["op"], p["bits"], p["limb_bits"]) for b, p in supplemental}):
            maximum = max(p["chain"] for b, p in supplemental
                          if b == build and p["op"] == op and p["bits"] == bits and p["limb_bits"] == limb)
            summary.append(f"| {build} | {op} | {bits} | {limb} | {format_kib(maximum)} |")

    cube_rows = [
        "", "## `Uint<U65536>::nth_root(3)` (inherent, chain in KiB)", "",
        "| Target | Opt | 200-bit value (estimated) | Longest chain |",
        "|---|---|---:|---:|",
    ]
    for cell in cells:
        m = cell["meta"]
        rec = probe_lookup(cell["data"].get("inline")).get(SHORT_CUBE_PROBE)
        short = format_kib(rec["short_chain"]) if rec and "short_chain" in rec else "—"
        longest = format_kib(rec["chain"]) if rec else "—"
        cube_rows.append(f"| `{m['target']}` | `{m['opt']}` | {short} | {longest} |")
    summary.extend(cube_rows)

    # Bare-metal table at opt-level = s (max over the three bare-metal targets).
    bm_s_cells = [by_key.get((t, "s")) for t in BARE_METAL_TARGETS]
    summary.extend(["", '## Bare metal at `opt-level = "s"` (max of 3 targets, KiB)', ""])
    if any(c is not None for c in bm_s_cells):
        summary.append(
            "| Family / Path / Op | " + " | ".join(str(w) for w in INT_WIDTHS) + " |"
        )
        summary.append("|---|" + "|".join("---:" for _ in INT_WIDTHS) + "|")
        for build, paths in (
            ("inline", [("uint", "inherent"), ("uint", "operators"), ("int", "inherent"), ("int", "operators")]),
            ("heap", [("uint", "box"), ("int", "box")]),
            ("small-stack", [("uint", "operators"), ("int", "operators")]),
        ):
            lookups = [
                probe_lookup(c["data"][build])
                for c in bm_s_cells
                if c is not None and c["data"].get(build) is not None
            ]
            for fam, pkind in paths:
                ops = UINT_OPS if fam == "uint" else INT_OPS
                for op, label in ops:
                    row = []
                    any_v = False
                    for w in INT_WIDTHS:
                        vals = [lk[(fam, pkind, op, w)]["chain"] for lk in lookups if (fam, pkind, op, w) in lk]
                        if vals:
                            any_v = True
                            row.append(format_kib(max(vals)))
                        else:
                            row.append("—")
                    if any_v:
                        summary.append(
                            f"| `{build}` `{fam}` `{pkind}` `{label}` | " + " | ".join(row) + " |"
                        )

    # Working-space array counts: optimized (s, z, 3) vs unoptimized (0), widths >= 4096.
    def emit_array_counts(title: str, opt_filter: set[str]) -> None:
        summary.extend(["", f"## {title}", ""])
        summary.extend(
            [
                "| Family | Operation | Path | Max arrays | Rounded up | Worst cell | Width |",
                "|---|---|---|---:|---:|---|---:|",
            ]
        )
        rows_written = 0
        for fam, ops in (("uint", UINT_OPS), ("int", INT_OPS)):
            for op, label in ops:
                # Use inherent path where available, otherwise operators.
                best_val: float | None = None
                best_info: tuple[str, str, int] | None = None
                for cell in cells:
                    m = cell["meta"]
                    if str(m["opt"]) not in opt_filter:
                        continue
                    bd = cell["data"].get("inline")
                    if bd is None:
                        continue
                    lk = probe_lookup(bd)
                    has_inh = any((fam, "inherent", op, w) in lk for w in INT_WIDTHS if w >= 4096)
                    chosen_path = "inherent" if has_inh else "operators"
                    for w in INT_WIDTHS:
                        if w < 4096:
                            continue
                        rec = lk.get((fam, chosen_path, op, w))
                        if rec is None or rec["arrays"] is None:
                            continue
                        if best_val is None or rec["arrays"] > best_val:
                            best_val = rec["arrays"]
                            best_info = (chosen_path, f"{m['target']} (opt={m['opt']})", w)
                if best_val is not None and best_info is not None:
                    rows_written += 1
                    pkind, where, w = best_info
                    summary.append(
                        f"| `{fam}` | `{label}` | `{pkind}` | {best_val:.1f} | "
                        f"{math.ceil(best_val)} | `{where}` | {w} |"
                    )
        if rows_written == 0:
            summary.append("| — | no matching optimized cells | — | — | — | — | — |")

    emit_array_counts(
        "Working-space array counts (optimized cells `s`, `z`, `3`, widths >= 4096)",
        {"s", "z", "3"},
    )
    emit_array_counts(
        "Working-space array counts (unoptimized cells `opt-level = 0`, widths >= 4096)",
        {"0"},
    )

    # Fit of each width against 2 KiB (bare metal at s) and 512 KiB (x86-64 at 3 and 0).
    summary.extend(["", "## Fit by width", ""])
    fit_specs = [
        ("thumbv6m-none-eabi", "s", 2048, "2 KiB"),
        ("thumbv7em-none-eabihf", "s", 2048, "2 KiB"),
        ("riscv32imc-unknown-none-elf", "s", 2048, "2 KiB"),
        ("x86_64-unknown-linux-gnu", "3", 512 * 1024, "512 KiB"),
        ("x86_64-unknown-linux-gnu", "0", 512 * 1024, "512 KiB"),
    ]
    summary.extend(
        [
            "| Target | Opt | Build | Budget | Widest all-fit width | Probes > budget at 2048b | Max per width (64..65536, KiB) |",
            "|---|---|---|---|---:|---|---|",
        ]
    )
    for tgt, opt_l, budget_bytes, budget_label in fit_specs:
        cell = by_key.get((tgt, opt_l))
        if cell is None:
            continue
        for build in BUILDS:
            bd = cell["data"].get(build)
            if bd is None:
                summary.append(
                    f"| `{tgt}` | `{opt_l}` | `{build}` | {budget_label} | broken | — | — |"
                )
                continue
            by_w: dict[int, list[dict[str, Any]]] = defaultdict(list)
            for p in bd.get("probes", []):
                by_w[p["bits"]].append(p)
            widest_fit = "none"
            per_w_summary = []
            for w in INT_WIDTHS:
                plist = by_w.get(w, [])
                if not plist:
                    continue
                mx = max(p["chain"] for p in plist)
                per_w_summary.append(f"{w}:{format_kib(mx)}")
                if mx <= budget_bytes:
                    widest_fit = str(w)
            over_2048 = [
                f"{p['family']}.{p['path_kind']}.{p['op']}({format_kib(p['chain'])})"
                for p in sorted(by_w.get(2048, []), key=lambda x: -x["chain"])
                if p["chain"] > budget_bytes
            ]
            over_str = ", ".join(over_2048[:6])
            if len(over_2048) > 6:
                over_str += f" (+{len(over_2048) - 6} more)"
            if not over_str:
                over_str = "none"
            summary.append(
                f"| `{tgt}` | `{opt_l}` | `{build}` | {budget_label} | {widest_fit} | "
                f"{over_str} | {' '.join(per_w_summary)} |"
            )

    # Flags across every cell.
    summary.extend(["", "## Flags across cells", ""])
    any_flags = False
    for cell in cells:
        m = cell["meta"]
        for build in BUILDS:
            bd = cell["data"].get(build)
            if bd is None:
                any_flags = True
                summary.append(
                    f"- `{m['target']}` (`opt={m['opt']}`, `{build}`): missing `stack.json`"
                )
                continue
            fl = bd.get("flags", {})
            parts = []
            for key, label in (
                ("missing_frames", "missing frames"),
                ("indirect_calls", "indirect calls"),
                ("indirect_jumps", "indirect jumps"),
                ("cycles", "cycles"),
                ("outlined_calls", "outlined calls"),
                ("folded_probes", "folded probes"),
                ("duplicate_globals", "duplicate globals"),
                ("readobj_warnings", "readobj warnings"),
            ):
                val = fl.get(key)
                if val:
                    if isinstance(val, dict):
                        names = ", ".join(f"`{k}`" for k in list(val.keys())[:5])
                        extra = f" (+{len(val) - 5} more)" if len(val) > 5 else ""
                        parts.append(f"{label} ({len(val)}): {names}{extra}")
                    else:
                        parts.append(f"{label} ({len(val)})")
            if parts:
                any_flags = True
                summary.append(
                    f"- `{m['target']}` (`opt={m['opt']}`, `{build}`): " + "; ".join(parts)
                )
    if not any_flags:
        summary.append("No flags reported in any cell.")

    summary_text = "\n".join(summary).rstrip() + "\n"

    # ---- Build stack-full.md (every cell + first-width table) ----
    full_lines: list[str] = ["# Full stack measurements", *cube_rows, ""]
    for cell in cells:
        m = cell["meta"]
        full_lines.append(f"## Cell `{m['target']}` (`opt-level = {m['opt']}`)")
        full_lines.append("")
        full_lines.append(f"- Compiler: `{m.get('rustc_version', 'unknown')}`")
        if m.get("notes"):
            full_lines.append("- Notes: " + "; ".join(m["notes"]))
        full_lines.append("")
        for build in BUILDS:
            bd = cell["data"].get(build)
            if bd is None:
                full_lines.append(f"### Build `{build}`: missing or broken")
                full_lines.append("")
            else:
                full_lines.append(render_build_summary(bd).rstrip())
                full_lines.append("")

    # First-width table: for each (family, path, op),
    # narrowest width reaching each stripped function.
    full_lines.extend(["## First-width table (algorithms ladder)", ""])
    first_width: dict[tuple[str, str, str, str], dict[str, int]] = defaultdict(dict)
    for cell in cells:
        if str(cell["meta"]["opt"]) not in ("s", "3"):
            continue
        for build in BUILDS:
            bd = cell["data"].get(build)
            if bd is None:
                continue
            for p in bd.get("probes", []):
                key = (build, p["family"], p["path_kind"], p["op"])
                w = p["bits"]
                fw_map = first_width[key]
                for fn in p.get("tree", []):
                    stripped = strip_generics(fn)
                    if stripped not in fw_map or w < fw_map[stripped]:
                        fw_map[stripped] = w

    for key in sorted(first_width.keys()):
        build, fam, pkind, op = key
        full_lines.extend(
            [
                f"### `{build}` / `{fam}` / `{pkind}` / `{op}`",
                "",
                "| Function | Narrowest width |",
                "|---|---:|",
            ]
        )
        for fn, w in sorted(first_width[key].items(), key=lambda item: (item[1], item[0])):
            full_lines.append(f"| `{fn}` | {w} |")
        full_lines.append("")

    (report_dir / "stack-full.md").write_text(
        "\n".join(full_lines).rstrip() + "\n", encoding="utf-8"
    )

    # ---- Build stack.md (the crate-docs include file, no # heading, no fenced code blocks) ----
    compilers_seen = {
        short_rustc_version(c["meta"].get("rustc_version", "unknown"))
        for c in cells
        if c["meta"].get("rustc_version")
    }
    primary_compiler = (
        next(iter(compilers_seen))
        if len(compilers_seen) == 1
        else sorted(compilers_seen)[0] if compilers_seen else "unknown compiler"
    )

    doc_lines: list[str] = [
        (
            "The figures are the deepest stack, in KiB rounded up to a tenth, that one call can take, from\n"
            "the frame that makes the call and holds its result: the sum of the frames along the deepest\n"
            "chain of calls, as the compiler reports each frame. They were measured with "
            f"{primary_compiler} on\n"
            f"{today_utc}, in a release build with `lto = \"fat\"`, one codegen unit and `panic = \"abort\"`, at the\n"
            "optimization level that each table names, in a build without `std` and `alloc` for the inline\n"
            "storages and with `alloc` for the heap storages. They leave out the frames of the caller, of\n"
            "interrupts, of the global allocator and of the sink that `Display` writes to. They change with\n"
            "the compiler, the target, the profile and the version of this crate: they are a reference for\n"
            "sizing a stack, not a guarantee."
        ),
        "",
    ]

    def section_compiler_note(sec_cells: list[dict[str, Any] | None]) -> str:
        cs = {
            short_rustc_version(c["meta"].get("rustc_version", "unknown"))
            for c in sec_cells
            if c is not None and c["meta"].get("rustc_version")
        }
        if len(cs) == 1 and next(iter(cs)) != primary_compiler:
            return f" ({next(iter(cs))})"
        if len(cs) > 1:
            return " (" + ", ".join(sorted(cs)) + ")"
        return ""

    uint_labels = dict(UINT_OPS)
    int_labels = dict(INT_OPS)

    def emit_doc_section(heading: str, sec_cells: list[dict[str, Any] | None]) -> None:
        doc_lines.append(f"## {heading}{section_compiler_note(sec_cells)}")
        doc_lines.append("")

        inline_ok = [
            c["data"]["inline"]
            for c in sec_cells
            if c is not None
            and c["meta"].get("builds", {}).get("inline") == "measured"
            and c["data"].get("inline") is not None
        ]
        heap_ok = [
            c["data"]["heap"]
            for c in sec_cells
            if c is not None
            and c["meta"].get("builds", {}).get("heap") == "measured"
            and c["data"].get("heap") is not None
        ]
        missing_inline = len(inline_ok) < len(sec_cells)
        missing_heap = len(heap_ok) < len(sec_cells)

        inline_lookups = [probe_lookup(d) for d in inline_ok]
        heap_lookups = [probe_lookup(d) for d in heap_ok]

        def cell_str_int(
            lookups: list[dict[tuple[str, str, str, int], dict[str, Any]]],
            missing: bool,
            fam: str,
            paths: list[str],
            op: str,
            width: int,
        ) -> str:
            if missing:
                return "missing"
            vals = []
            for lk in lookups:
                per_cell = [
                    lk[(fam, p, op, width)]["chain"]
                    for p in paths
                    if (fam, p, op, width) in lk
                ]
                if per_cell:
                    vals.append(max(per_cell))
            if not vals:
                return "—"
            return format_kib(max(vals))

        # 1. Uint and Int, inline
        doc_lines.append("### `Uint` and `Int`, inline")
        doc_lines.append("")
        doc_lines.append("| Operation | " + " | ".join(str(w) for w in INT_WIDTHS) + " |")
        doc_lines.append("|---|" + "|".join("---:" for _ in INT_WIDTHS) + "|")
        for op in DOC_UINT_OPS:
            label = uint_labels[op]
            vals = [
                cell_str_int(inline_lookups, missing_inline, "uint", ["inherent", "operators"], op, w)
                for w in INT_WIDTHS
            ]
            doc_lines.append(f"| `Uint` `{label}` | " + " | ".join(vals) + " |")
        for op in DOC_INT_OPS:
            label = int_labels[op]
            vals = [
                cell_str_int(inline_lookups, missing_inline, "int", ["inherent", "operators"], op, w)
                for w in INT_WIDTHS
            ]
            doc_lines.append(f"| `Int` `{label}` | " + " | ".join(vals) + " |")
        doc_lines.append("")

        # 2. Uint and Int, Box
        doc_lines.append("### `Uint` and `Int`, `Box`")
        doc_lines.append("")
        doc_lines.append("| Operation | " + " | ".join(str(w) for w in INT_WIDTHS) + " |")
        doc_lines.append("|---|" + "|".join("---:" for _ in INT_WIDTHS) + "|")
        for op in DOC_UINT_OPS:
            label = uint_labels[op]
            vals = []
            for w in INT_WIDTHS:
                if w < 256 or (op == "widening_mul" and w == 65536):
                    vals.append("—")
                else:
                    vals.append(cell_str_int(heap_lookups, missing_heap, "uint", ["box"], op, w))
            doc_lines.append(f"| `Uint` `{label}` | " + " | ".join(vals) + " |")
        for op in DOC_INT_OPS:
            label = int_labels[op]
            vals = []
            for w in INT_WIDTHS:
                if w < 256 or (op == "widening_mul" and w == 65536):
                    vals.append("—")
                else:
                    vals.append(cell_str_int(heap_lookups, missing_heap, "int", ["box"], op, w))
            doc_lines.append(f"| `Int` `{label}` | " + " | ".join(vals) + " |")
        doc_lines.append("")

        # 3. Decimals (inline and Box)
        doc_lines.append("### `Decimal`, inline")
        doc_lines.append("")
        doc_lines.append("| Operation | " + " | ".join(str(w) for w in DEC_WIDTHS) + " |")
        doc_lines.append("|---|" + "|".join("---:" for _ in DEC_WIDTHS) + "|")
        for op, label in DEC_OPS:
            vals = [
                cell_str_int(
                    inline_lookups, missing_inline, "decimal", ["inherent", "operators"], op, w
                )
                for w in DEC_WIDTHS
            ]
            doc_lines.append(f"| `{label}` | " + " | ".join(vals) + " |")
        doc_lines.append("")

        doc_lines.append("### `Decimal`, `Box`")
        doc_lines.append("")
        doc_lines.append("| Operation | " + " | ".join(str(w) for w in DEC_WIDTHS) + " |")
        doc_lines.append("|---|" + "|".join("---:" for _ in DEC_WIDTHS) + "|")
        for op, label in DEC_OPS:
            vals = []
            for w in DEC_WIDTHS:
                if w < 192:
                    vals.append("—")
                else:
                    vals.append(cell_str_int(heap_lookups, missing_heap, "decimal", ["box"], op, w))
            doc_lines.append(f"| `{label}` | " + " | ".join(vals) + " |")
        doc_lines.append("")

    emit_doc_section('Bare metal, `opt-level = "s"`', [by_key.get((t, "s")) for t in BARE_METAL_TARGETS])
    emit_doc_section("x86-64, `opt-level = 3`", [by_key.get(("x86_64-unknown-linux-gnu", "3"))])
    emit_doc_section("x86-64, unoptimized", [by_key.get(("x86_64-unknown-linux-gnu", "0"))])

    (report_dir / "stack.md").write_text("\n".join(doc_lines).rstrip() + "\n", encoding="utf-8")
    return summary_text


def excerpt_canaries(src_dir: Path, fixture_dir: Path, arch: str | None = None) -> None:
    """Extracts a minimal canary fixture from one build's four tool outputs."""
    symbols_path = src_dir / "symbols.json"
    demangled_path = src_dir / "symbols-demangled.json"
    frames_path = src_dir / "frames.json"
    disasm_path = src_dir / "disassembly.txt"

    if arch is None:
        # Infer architecture from FileSummary.Format / Arch.
        raw_syms = json.loads(symbols_path.read_text(encoding="utf-8"))
        arch = infer_arch_from_readobj(raw_syms)

    sym_table = parse_symbols(symbols_path, demangled_path, arch)
    frames, _, raw_frames = parse_frames(frames_path, None, sym_table)
    disasm = parse_disassembly(disasm_path, arch, sym_table)

    display_names = {k: info["demangled"] for k, info in sym_table.nodes.items()}
    raw_names = {k: info["raw_name"] for k, info in sym_table.nodes.items()}
    evaluator = CallGraphEvaluator(
        arch=arch,
        frames=frames,
        calls=disasm.calls,
        tail_calls=disasm.tail_calls,
        indirect_calls=disasm.indirect_calls,
        indirect_jumps=disasm.indirect_jumps,
        display_names=display_names,
        raw_names=raw_names,
    )

    kept_nodes: set[NodeKey] = set()
    for name, key in sym_table.probes.items():
        if CANARY_RE.match(name):
            kept_nodes.update(evaluator.reachable(key))

    kept_members: set[str] = set()
    kept_func_names_by_member: dict[str, set[str]] = defaultdict(set)
    kept_sec_syms_by_member: dict[str, set[str]] = defaultdict(set)

    for k in kept_nodes:
        info = sym_table.nodes.get(k)
        if info is None:
            continue
        m = info["member"]
        kept_members.add(m)
        kept_func_names_by_member[m].update(info["aliases"])
        for blk_m, _sec, _lines in disasm.func_blocks.get(k, []):
            kept_members.add(blk_m)
        kept_sec_syms_by_member[m].update(disasm.func_section_refs.get(k, set()))

    fixture_dir.mkdir(parents=True, exist_ok=True)

    # Filter symbols.json and symbols-demangled.json in lockstep.
    out_raw_syms = []
    out_dem_syms = []
    for raw_m, dem_m in zip(sym_table.raw_members, sym_table.dem_members):
        m = extract_member_name(raw_m.get("FileSummary", {}).get("File", ""))
        if m not in kept_members:
            continue
        wanted_funcs = kept_func_names_by_member[m]
        wanted_secs = kept_sec_syms_by_member[m]
        f_raw = []
        f_dem = []
        for r_item, d_item in zip(raw_m.get("Symbols", []), dem_m.get("Symbols", [])):
            rs = r_item.get("Symbol", {})
            st = rs.get("Type", {}).get("Name", "")
            rn = rs.get("Name", {}).get("Name", "")
            sn = rs.get("Section", {}).get("Name", "")
            keep = False
            if st == "Function" and rn in wanted_funcs:
                keep = True
            elif st == "Section" and (sn in wanted_secs or rn in wanted_secs):
                keep = True
            if keep:
                f_raw.append(r_item)
                f_dem.append(d_item)

        rm_copy = dict(raw_m)
        rm_fs = dict(raw_m["FileSummary"])
        rm_fs["File"] = m
        rm_copy["FileSummary"] = rm_fs
        rm_copy["Symbols"] = f_raw
        out_raw_syms.append(rm_copy)

        dm_copy = dict(dem_m)
        dm_fs = dict(dem_m["FileSummary"])
        dm_fs["File"] = m
        dm_copy["FileSummary"] = dm_fs
        dm_copy["Symbols"] = f_dem
        out_dem_syms.append(dm_copy)

    # Filter frames.json.
    out_frames = []
    for elem in raw_frames:
        m = extract_member_name(elem.get("FileSummary", {}).get("File", ""))
        if m not in kept_members:
            continue
        wanted_funcs = kept_func_names_by_member[m]
        kept_entries = []
        for item in elem.get("StackSizes", []):
            entry = item.get("Entry", {})
            funcs = [f for f in entry.get("Functions", []) if f in wanted_funcs]
            if funcs:
                e_copy = {"Functions": funcs, "Size": entry["Size"]}
                kept_entries.append({"Entry": e_copy})
        el_copy = dict(elem)
        el_fs = dict(elem["FileSummary"])
        el_fs["File"] = m
        el_copy["FileSummary"] = el_fs
        el_copy["StackSizes"] = kept_entries
        out_frames.append(el_copy)

    # Filter disassembly.txt grouped by member and section.
    dis_lines: list[str] = []
    blocks_by_member: dict[str, dict[str, list[list[str]]]] = defaultdict(
        lambda: defaultdict(list)
    )
    for k in sorted(kept_nodes):
        for blk_m, blk_sec, blk_lines in disasm.func_blocks.get(k, []):
            blocks_by_member[blk_m][blk_sec].append(blk_lines)

    for m in sorted(blocks_by_member.keys()):
        fmt = disasm.member_formats.get(m, "elf")
        dis_lines.append("")
        dis_lines.append(f"{m}:\tfile format {fmt}")
        for sec in sorted(blocks_by_member[m].keys()):
            dis_lines.append("")
            dis_lines.append(f"Disassembly of section {sec}:")
            for blk_lines in blocks_by_member[m][sec]:
                dis_lines.append("")
                dis_lines.extend(blk_lines)

    (fixture_dir / "symbols.json").write_text(
        json.dumps(out_raw_syms, indent=2) + "\n", encoding="utf-8"
    )
    (fixture_dir / "symbols-demangled.json").write_text(
        json.dumps(out_dem_syms, indent=2) + "\n", encoding="utf-8"
    )
    (fixture_dir / "frames.json").write_text(
        json.dumps(out_frames, indent=2) + "\n", encoding="utf-8"
    )
    (fixture_dir / "disassembly.txt").write_text(
        "\n".join(dis_lines).lstrip("\n") + "\n", encoding="utf-8"
    )


def infer_arch_from_readobj(raw_list: list[dict[str, Any]]) -> str:
    for elem in raw_list:
        fs = elem.get("FileSummary", {})
        fmt = fs.get("Format", "").lower()
        arch = fs.get("Arch", "").lower()
        if "x86-64" in fmt or "x86_64" in arch:
            return "x86_64"
        if "riscv32" in fmt or "riscv32" in arch:
            return "riscv32"
        if "arm" in fmt or arch in ("arm", "thumb"):
            return "thumbv7em"
    raise MethodBrokenError("could not infer architecture from symbols.json")


class StackSelfTests(unittest.TestCase):
    """Unit tests of the call-graph walk, helper functions, and real-object fixtures."""

    def _make_eval(
        self,
        arch: str,
        frames: dict[str, int],
        calls: dict[str, list[str]] | None = None,
        tail_calls: dict[str, list[str]] | None = None,
        indirect_calls: dict[str, list[str]] | None = None,
    ) -> CallGraphEvaluator:
        k_frames = {("G", name): sz for name, sz in frames.items()}
        k_calls = defaultdict(set)
        for u, ws in (calls or {}).items():
            for w in ws:
                k_calls[("G", u)].add(("G", w))
        k_tails = defaultdict(set)
        for u, ws in (tail_calls or {}).items():
            for w in ws:
                k_tails[("G", u)].add(("G", w))
        k_ind = defaultdict(list)
        for u, insns in (indirect_calls or {}).items():
            k_ind[("G", u)].extend(insns)
        all_names = set(frames.keys())
        for d in (calls or {}, tail_calls or {}, indirect_calls or {}):
            all_names.update(d.keys())
        for d in (calls or {}, tail_calls or {}):
            for ws in d.values():
                all_names.update(ws)
        disp = {("G", n): n for n in all_names}
        return CallGraphEvaluator(
            arch=arch,
            frames=k_frames,
            calls=k_calls,
            tail_calls=k_tails,
            indirect_calls=k_ind,
            indirect_jumps=defaultdict(list),
            display_names=disp,
            raw_names=disp,
        )

    def test_tail_call_thumb(self) -> None:
        ev1 = self._make_eval("thumbv7em", {"a": 100, "b": 50}, tail_calls={"a": ["b"]})
        self.assertEqual(ev1.chain_bytes(("G", "a"), 1), 100)
        ev2 = self._make_eval("thumbv7em", {"a": 100, "b": 300}, tail_calls={"a": ["b"]})
        self.assertEqual(ev2.chain_bytes(("G", "a"), 1), 300)

    def test_x86_64_call_and_red_zone(self) -> None:
        ev = self._make_eval("x86_64", {"a": 40, "b": 200}, calls={"a": ["b"]})
        self.assertEqual(ev.chain_bytes(("G", "b"), 1), 328)
        self.assertEqual(ev.chain_bytes(("G", "a"), 1), 376)

    def test_self_cycle_with_exit(self) -> None:
        ev = self._make_eval("thumbv6m", {"r": 64, "e": 10}, calls={"r": ["r", "e"]})
        k = recursion_depth(1024)
        self.assertEqual(k, 5)
        self.assertEqual(ev.chain_bytes(("G", "r"), k), 330)

    def test_root_depths(self) -> None:
        self.assertEqual(probe_depths(0, "isqrt"), RootDepths(1, 1, 1))
        self.assertEqual(probe_depths(257, "isqrt"), RootDepths(4, 3, 1))
        self.assertEqual(probe_depths(1024, "sqrt"), RootDepths(6, 5, 1))
        self.assertEqual(probe_depths(65536, "large_degree"), RootDepths(11, 10, 1))
        self.assertEqual(probe_depths(65536, "cube_root"), RootDepths(11, 10, 11))
        self.assertEqual(probe_depths(65536, "nth_root"), RootDepths(11, 10, 12))
        self.assertEqual(probe_depths(65536, "powd"), probe_depths(1024, "nth_root"))
        lift = "karat::int::unsigned::b64::root_lift"
        ev = self._make_eval("thumbv6m", {lift: 16, "div": 32},
                             calls={lift: [lift, "div"], "div": ["div"]})
        for bits in (129, 256, 257, 512, 1024, 4096, 65536):
            k = probe_depths(bits, "nth_root")
            self.assertEqual(ev.chain_bytes(("G", lift), k), k.lift * 16 + k.kernels * 32)
            self.assertEqual(cycle_depth(["b64::sqrtrem"], k), k.square)
            for degree in (3, 5, 16, 17, 18, 19, 257):
                m = bits
                levels = 1
                c = (degree - 2).bit_length()
                while m > 128:
                    r = (m + degree - 1) // degree
                    if r < c + 4:
                        break
                    one = (r - c) // 2
                    two = 3 * (m - 1 - (c - 1) * degree) // (4 * degree)
                    e = two if m - one * degree > 128 >= m - two * degree else one
                    m -= degree * e
                    levels += 1
                self.assertGreaterEqual(k.lift, levels)
                if degree == 3:
                    self.assertGreaterEqual(probe_depths(bits, "cube_root").lift, levels)

    def test_input_depths(self) -> None:
        exact = [1] * 33
        for k in range(33, 1200):
            j = 1
            while 3 * j <= k:
                j *= 2
            exact.append(1 + max(exact[j], exact[k - j]))
            self.assertEqual(chunk_depth(k, 32), exact[k])
            self.assertGreaterEqual(exact[k], exact[k - 1])
        for op in INPUT_TREE_OPS:
            limb = INPUT_LIMBS.get(op, 64)
            first = (375 if limb == 128 else 750) * limb
            self.assertEqual(probe_depths(first - limb, op), 1)
            for bits in (first, 65536):
                d = probe_depths(bits, op)
                count = math.ceil(bits / (max(64, limb) - 8))
                self.assertEqual(cycle_depth(["b64::read_chunks_in"], d), exact[count])
                self.assertEqual(cycle_depth(["read_chunks_in", "multiply"], d), max(d.chunks, d.kernels))
            self.assertIsNotNone(parse_probe_name(f"karat_probe__uint__box__{op}__65536__l0__p0"))
        for op in ("from_base_be", "from_base_le"):
            self.assertEqual(probe_depths(65536, op), 1)

    def test_output_depths(self) -> None:
        exact = [1] * 17
        for k in range(17, 1200):
            low = 1
            while 6 * low <= 2 * k:
                low *= 2
            exact.append(1 + max(exact[low], exact[k - low]))
            self.assertEqual(chunk_depth(k), exact[k])
            self.assertGreaterEqual(exact[k], exact[k - 1])
        self.assertEqual(probe_depths(1024, "display"), 1)
        self.assertEqual(probe_depths(2048, "display_l128"), 1)
        for op in TREE_OPS:
            d = probe_depths(65536, op)
            word = max(64, TEXT_LIMBS.get(op, 64))
            self.assertEqual(cycle_depth(["b64::emit_chunks_in"], d), exact[math.ceil(65536 / (word - 8))])
            self.assertEqual(cycle_depth(["square", "emit_chunks_in"], d), max(d.chunks, d.kernels))
        for op in TEXT_OPS:
            self.assertIsNotNone(parse_probe_name(f"karat_probe__uint__box__{op}__4096__l0__p0"))
        self.assertFalse(short_integer_chain("to_base_le", 65536, 0, 256))
        self.assertTrue(short_integer_chain("to_base_le", 65536, 1, 256))
        self.assertFalse(short_integer_chain("display", 65536, 0, 256))
        self.assertFalse(short_integer_chain("mul", 65536, 0, 256))
        self.assertTrue(short_integer_chain("mul", 65536, 1, 256))

    def test_direct_results(self) -> None:
        for op in DIRECT_OPS:
            self.assertFalse(short_integer_chain(op, 65536, 0, 256))
            self.assertTrue(short_integer_chain(op, 65536, 2, 256))
        self.assertTrue(short_integer_chain("add", 65536, 1, 256))
        for op, width in ADD_LIMBS.items():
            self.assertEqual(STORAGE_LIMBS[op], width)

    def test_short_cube_root(self) -> None:
        local = "b64::root_local::<false>"
        arrays = "b64::root_arrays_into::<1024, false, 6>"
        lift = "b64::root_lift"
        root = ("G", "probe")
        frames = {"probe": 8192, "dispatch": 64, local: 1024, arrays: 49152, lift: 32}
        calls = {"probe": ["dispatch"], "dispatch": [local], local: [lift], lift: [lift]}
        short = 8192 + 64 + 1024 + 2 * 32
        direct = self._make_eval("thumbv7em", frames, {**calls, "dispatch": [local, arrays]})
        self.assertEqual(direct.short_cube_root_bytes(root), short)
        ev = self._make_eval("thumbv7em", frames, calls, {"dispatch": [arrays]})
        self.assertEqual(ev.short_cube_root_bytes(root), short)
        self.assertEqual(ev.chain_bytes(root, probe_depths(65536, "cube_root")), 8192 + 49152)
        # Merging the arrays into the caller must raise the short row too.
        frames["dispatch"] += frames.pop(arrays)
        merged = self._make_eval("thumbv7em", frames, calls)
        self.assertEqual(merged.short_cube_root_bytes(root), short + 49152)

    def test_log_depths(self) -> None:
        # Only the multiplication and square kernels inside the power recurse.
        for op in ("ilog10", "ilog", "ilog_wide"):
            for width in INT_WIDTHS:
                self.assertEqual(probe_depths(width, op), recursion_depth(width))
                self.assertIn(op, dict(UINT_OPS))
                self.assertIn(op, dict(INT_OPS))

    def test_work_stack_object(self) -> None:
        table = SymbolTable()
        table.member_names = ["p.o"]
        sym = {"Name": {"Name": "karat_stack_probes::KARAT_PROBE_WORK_STACK"},
               "Type": {"Name": "Object"}, "Size": 8, "Value": 12,
               "Section": {"Name": ".rodata", "Value": 7}}
        table.dem_members = [{"Symbols": [{"Symbol": sym}]}]
        loc = work_stack_location(table)
        self.assertEqual(loc, ("p.o", ".rodata", 12))
        dump = (
            "lib.a(q.o):\tfile format elf32-littlearm\nContents of section .rodata:\n"
            " 0000 00000000 00000000 00000000 ffffffff  ................\n"
            "lib.a(p.o):\tfile format elf32-littlearm\nContents of section .rodata:\n"
            " 0000 00000000 00000000 00000000 00040000  ................\n"
            " 0010 00000000                             ....\n"
        )
        self.assertEqual(decode_work_stack(dump, *loc), 1024)
        for limit in (0, 256, 65536, 2**32 - 1, 2**64 - 1):
            raw = limit.to_bytes(8, "little").hex()
            line = f" 0000 {raw[:8]} {raw[8:]}                    ........"
            standalone = f"p.o:\tfile format elf64-x86-64\nContents of section .rodata:\n{line}"
            self.assertEqual(decode_work_stack(standalone, "p.o", ".rodata", 0), limit)
        with self.assertRaises(MethodBrokenError):
            decode_work_stack(dump.split(" 0010")[0], *loc)
        with self.assertRaises(MethodBrokenError):
            work_stack_location(SymbolTable())
        sym["Size"] = 4
        with self.assertRaises(MethodBrokenError):
            work_stack_location(table)
        sym["Size"] = 8
        table.dem_members[0]["Symbols"] *= 2
        with self.assertRaises(MethodBrokenError):
            work_stack_location(table)

    def test_second_comment_line(self) -> None:
        key = ("G", "f")
        loc = ("p.o", ".text.f", 0)
        table = SymbolTable()
        table.addr_to_canon[loc] = key
        table.addr_names[loc] = {"f"}
        table.nodes[key] = {"aliases": ["f"], "raw_name": "f", "demangled": "f"}
        head = (
            "p.o:\tfile format elf64-x86-64\nDisassembly of section .text.f:\n"
            "0000000000000000 <f>:\n"
        )
        compare = "       0:      \tcmpq\t$0x0, (%rip)            # imm = 0x0"
        call = "       0:      \tcallq\t0x5 <f+0x5>"
        comment = "                                                # 0x742 <f+0x742>"
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "disassembly.txt"
            path.write_text(f"{head}{compare}\n{comment}\n       b:      \tretq\n")
            module = sys.modules[__name__]
            with unittest.mock.patch.object(module, "classify_block", wraps=classify_block) as spy:
                parse_disassembly(path, "x86_64", table)
            items = spy.call_args.kwargs["items"]
            self.assertEqual([item.mnemonic for item in items], ["cmpq", "retq"])
            self.assertEqual(items[0].raw_lines, [compare, comment])
            for above in (call, call.replace("callq", "jmp"), ""):
                path.write_text(f"{head}{above}\n{comment}\n")
                with self.assertRaisesRegex(MethodBrokenError, "unrecognized disassembly line"):
                    parse_disassembly(path, "x86_64", table)

    def test_small_stack_cell(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            cell = Path(tmp) / "stack-cell-x86_64-unknown-linux-gnu-3"
            arm = cell / "small-stack"
            arm.mkdir(parents=True)
            (arm / "stack.json").write_text('{"work_stack": 512}', encoding="utf-8")
            loaded, = load_cells(Path(tmp))
            self.assertEqual(loaded["data"]["small-stack"]["work_stack"], 512)
            self.assertIsNone(loaded["data"]["inline"])
            self.assertIsNone(loaded["data"]["heap"])

    def test_mutual_component_no_exit(self) -> None:
        ev = self._make_eval(
            "thumbv6m", {"p": 32, "q": 48}, calls={"p": ["q"], "q": ["p"]}
        )
        self.assertEqual(ev.chain_bytes(("G", "p"), 1), 80)

    def test_outlined_call_on_thumb(self) -> None:
        ev = self._make_eval(
            "thumbv7em",
            {"a": 16, "OUTLINED_FUNCTION_0": 0},
            calls={"a": ["OUTLINED_FUNCTION_0"]},
        )
        self.assertEqual(ev.chain_bytes(("G", "a"), 1), 24)
        ev_rv = self._make_eval(
            "riscv32",
            {"a": 16, "OUTLINED_FUNCTION_0": 0},
            calls={"a": ["OUTLINED_FUNCTION_0"]},
        )
        self.assertEqual(ev_rv.chain_bytes(("G", "a"), 1), 16)

    def test_missing_frame_and_indirect_call(self) -> None:
        ev = self._make_eval(
            "x86_64",
            {"a": 32},
            calls={"a": ["ext_asm"]},
            indirect_calls={"a": ["callq *%rax"]},
        )
        # ext_asm has missing frame (0) + x86_64 leaf red zone (128) + call push (8) + a (32) = 168.
        self.assertEqual(ev.frame_of(("G", "ext_asm")), 0)
        self.assertNotIn(("G", "ext_asm"), ev.frames)
        self.assertEqual(ev.chain_bytes(("G", "a"), 1), 168)
        self.assertEqual(ev.indirect_calls[("G", "a")], ["callq *%rax"])

        ev_ind = self._make_eval(
            "x86_64", {"a": 32}, indirect_calls={"a": ["callq *%rax"]}
        )
        self.assertEqual(ev_ind.chain_bytes(("G", "a"), 1), 40)

    def test_deep_chain_5000_iterative(self) -> None:
        n = 5000
        frames = {f"f{i}": 8 for i in range(n)}
        calls = {f"f{i}": [f"f{i + 1}"] for i in range(n - 1)}
        ev = self._make_eval("thumbv6m", frames, calls=calls)
        self.assertEqual(ev.chain_bytes(("G", "f0"), 1), 8 * n)
        self.assertEqual(len(ev.reachable(("G", "f0"))), n)

    def test_strip_generics(self) -> None:
        self.assertEqual(
            strip_generics("karat::int::limb_layer::div_rem_on::<64, 3>"),
            "karat::int::limb_layer::div_rem_on",
        )
        self.assertEqual(
            strip_generics("<karat::Uint<U4096, [u64; 64]> as core::ops::Add>::add"),
            "<karat::Uint as core::ops::Add>::add",
        )
        self.assertEqual(
            strip_generics("karat[9f12ab34]::foo::<bar::Baz<1, 2>>::qux"),
            "karat::foo::qux",
        )

    def test_empty_report(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            text = generate_report(p)
            self.assertIn("No cell", text)
            self.assertTrue((p / "stack.md").is_file())
            self.assertTrue((p / "stack-full.md").is_file())

    def test_documented_operations(self) -> None:
        for op in DOC_UINT_OPS:
            self.assertIn(op, dict(UINT_OPS))
        for op in DOC_INT_OPS:
            self.assertIn(op, dict(INT_OPS))
        rows = [f"`Uint` `{dict(UINT_OPS)[op]}`" for op in DOC_UINT_OPS]
        rows += [f"`Int` `{dict(INT_OPS)[op]}`" for op in DOC_INT_OPS]
        with tempfile.TemporaryDirectory() as tmp:
            # A cell without a measured build still gets every row of the documented tables.
            (Path(tmp) / "stack-cell-x86_64-unknown-linux-gnu-3").mkdir()
            generate_report(Path(tmp))
            text = (Path(tmp) / "stack.md").read_text(encoding="utf-8")
        tables = [t for t in text.split("\n### ")[1:] if t.startswith("`Uint` and `Int`")]
        self.assertEqual(len(tables), 6)
        for table in tables:
            got = [line.split(" | ")[0][2:] for line in table.splitlines() if line.startswith("| `")]
            self.assertEqual(got, rows)

    def test_canary_fixtures(self) -> None:
        base = Path(__file__).resolve().parent / "selftest"
        for arch in ("thumbv6m", "thumbv7em", "riscv32", "x86_64"):
            fdir = base / arch
            self.assertTrue(fdir.is_dir(), f"missing fixture directory {fdir}")
            expected = json.loads((fdir / "expected.json").read_text(encoding="utf-8"))

            sym_table = parse_symbols(
                fdir / "symbols.json", fdir / "symbols-demangled.json", arch
            )
            frames, _, _ = parse_frames(fdir / "frames.json", None, sym_table)
            disasm = parse_disassembly(fdir / "disassembly.txt", arch, sym_table)
            display_names = {k: info["demangled"] for k, info in sym_table.nodes.items()}
            raw_names = {k: info["raw_name"] for k, info in sym_table.nodes.items()}
            ev = CallGraphEvaluator(
                arch=arch,
                frames=frames,
                calls=disasm.calls,
                tail_calls=disasm.tail_calls,
                indirect_calls=disasm.indirect_calls,
                indirect_jumps=disasm.indirect_jumps,
                display_names=display_names,
                raw_names=raw_names,
            )

            canaries, errs = evaluate_canaries(arch, expected.get("opt", "s"), sym_table, ev)
            self.assertEqual(errs, [], f"{arch}: canary errors: {errs}")

            # Verify every expected function entry (frame, calls, tail_calls, indirect_calls).
            for fn_name, exp_fn in expected["functions"].items():
                key = sym_table.alias_to_canon.get(("G", fn_name))
                if key is None:
                    # Try local symbol by raw or demangled name suffix.
                    matches = [
                        k
                        for k, info in sym_table.nodes.items()
                        if info["raw_name"] == fn_name
                        or strip_generics(info["demangled"]).endswith(f"::{fn_name}")
                        or info["demangled"] == fn_name
                    ]
                    self.assertEqual(
                        len(matches),
                        1,
                        f"{arch}: expected unique match for {fn_name}, got {matches}",
                    )
                    key = matches[0]
                self.assertEqual(
                    ev.frame_of(key),
                    exp_fn["frame"],
                    f"{arch} {fn_name}: frame mismatch",
                )
                got_calls = sorted(
                    short_fn_label(ev.raw_of(w), ev.display_of(w))
                    for w in disasm.calls.get(key, set())
                )
                got_tails = sorted(
                    short_fn_label(ev.raw_of(w), ev.display_of(w))
                    for w in disasm.tail_calls.get(key, set())
                )
                self.assertEqual(
                    got_calls,
                    sorted(exp_fn["calls"]),
                    f"{arch} {fn_name}: calls mismatch",
                )
                self.assertEqual(
                    got_tails,
                    sorted(exp_fn["tail_calls"]),
                    f"{arch} {fn_name}: tail_calls mismatch",
                )
                self.assertEqual(
                    len(disasm.indirect_calls.get(key, [])),
                    exp_fn["indirect_calls"],
                    f"{arch} {fn_name}: indirect_calls mismatch",
                )

            # Verify cycles and computed chains for every canary.
            for cname, exp_chain in expected["chains"].items():
                self.assertEqual(
                    canaries[cname]["chain"],
                    exp_chain,
                    f"{arch} canary {cname}: chain mismatch",
                )
            exp_cycles = sorted(sorted(c) for c in expected["cycles"])
            got_cycles = sorted(
                sorted(short_fn_label(ev.raw_of(u), ev.display_of(u)) for u in comp)
                for sid, comp in enumerate(ev.sccs)
                if ev.scc_is_cycle[sid]
            )
            self.assertEqual(got_cycles, exp_cycles, f"{arch}: cycles mismatch")


def short_fn_label(raw_name: str, demangled: str) -> str:
    """Normalizes internal canary helper names for fixture expectations."""
    if raw_name.startswith("karat_probe__"):
        return raw_name
    stripped = strip_generics(demangled)
    if "::" in stripped:
        return stripped.rsplit("::", 1)[-1]
    return stripped


def cmd_selftest(_args: argparse.Namespace) -> int:
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(StackSelfTests)
    runner = unittest.TextTestRunner(verbosity=2)
    res = runner.run(suite)
    return 0 if res.wasSuccessful() else 1


def cmd_analyze(args: argparse.Namespace) -> int:
    directory = Path(args.dir)
    try:
        data, summary = analyze_directory(
            arch=args.arch,
            target=args.target,
            opt=args.opt,
            build=args.build,
            directory=directory,
            objdump=args.objdump,
        )
    except NoFramesError as exc:
        print(f"stack.py analyze: {exc}", file=sys.stderr)
        return 3
    except MethodBrokenError as exc:
        print(f"stack.py analyze: method broken: {exc}", file=sys.stderr)
        return 1

    (directory / "stack.json").write_text(
        json.dumps(data, indent=2) + "\n", encoding="utf-8"
    )
    (directory / "summary.md").write_text(summary, encoding="utf-8")
    return 0


def cmd_report(args: argparse.Namespace) -> int:
    report_dir = Path(args.dir)
    report_dir.mkdir(parents=True, exist_ok=True)
    summary = generate_report(report_dir)
    step_summary = os.environ.get("GITHUB_STEP_SUMMARY", "")
    if step_summary:
        with open(step_summary, "a", encoding="utf-8") as fh:
            fh.write(summary)
    else:
        sys.stdout.write(summary)
    return 0


def cmd_excerpt(args: argparse.Namespace) -> int:
    excerpt_canaries(Path(args.src_dir), Path(args.fixture_dir), args.arch)
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Static stack-usage analysis for karat.")
    sub = parser.add_subparsers(dest="command", required=True)

    p_self = sub.add_parser("selftest", help="Run the unit tests and fixture tests.")
    p_self.set_defaults(func=cmd_selftest)

    p_an = sub.add_parser("analyze", help="Analyse one build directory.")
    p_an.add_argument("--arch", required=True, choices=["thumbv6m", "thumbv7em", "riscv32", "x86_64"])
    p_an.add_argument("--target", required=True)
    p_an.add_argument("--opt", required=True)
    p_an.add_argument("--build", required=True, choices=BUILDS)
    p_an.add_argument("--objdump", required=True)
    p_an.add_argument("--dir", required=True)
    p_an.set_defaults(func=cmd_analyze)

    p_rep = sub.add_parser("report", help="Aggregate cell artifacts into reports and stack.md.")
    p_rep.add_argument("dir", help="Directory containing stack-cell-* directories.")
    p_rep.set_defaults(func=cmd_report)

    p_ex = sub.add_parser("excerpt", help="Extract canary fixtures from one build directory.")
    p_ex.add_argument("src_dir", help="Build directory containing LLVM tool outputs.")
    p_ex.add_argument("fixture_dir", help="Destination fixture directory.")
    p_ex.add_argument("--arch", choices=["thumbv6m", "thumbv7em", "riscv32", "x86_64"])
    p_ex.set_defaults(func=cmd_excerpt)

    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
