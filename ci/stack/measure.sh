#!/bin/bash

set -euo pipefail

usage() {
  echo "usage: ci/stack/measure.sh <target> <opt-level>" >&2
  echo "  targets: thumbv6m-none-eabi | thumbv7em-none-eabihf | riscv32imc-unknown-none-elf | x86_64-unknown-linux-gnu" >&2
  echo "  opt-levels: s | z | 0 | 1 | 2 | 3" >&2
  exit 2
}

[ "$#" -eq 2 ] || usage

target="$1"
opt="$2"

case "$target" in
  thumbv6m-none-eabi)
    arch="thumbv6m"
    extra_rustflags=""
    objdump_options=()
    ;;
  thumbv7em-none-eabihf)
    arch="thumbv7em"
    extra_rustflags=""
    objdump_options=()
    ;;
  riscv32imc-unknown-none-elf)
    arch="riscv32"
    extra_rustflags=""
    objdump_options=(--disassembler-options=no-aliases)
    ;;
  x86_64-unknown-linux-gnu)
    arch="x86_64"
    # Static code with PLT calls keeps external helpers (memcpy, memset, compiler_builtins)
    # direct instead of routing them through GOT loads into registers, where an indirect call
    # would hide the callee from the call-graph walk.
    extra_rustflags="-C relocation-model=static -Z plt=yes"
    objdump_options=()
    ;;
  *)
    usage
    ;;
esac

case "$opt" in
  s | z | 0 | 1 | 2 | 3) ;;
  *) usage ;;
esac

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
target_dir="${CARGO_TARGET_DIR:-$here/target}"
out_dir="$here/target/out"

rm -rf "$out_dir"
mkdir -p "$out_dir/inline" "$out_dir/heap"

toolchain="stable"
use_std_mem=1
use_lto=1
notes=()
inline_state="pending"
heap_state="pending"
inline_build_s=0
inline_tools_s=0
inline_analyze_s=0
heap_build_s=0
heap_tools_s=0
heap_analyze_s=0
cell_start="$SECONDS"
failed=0

add_note() {
  notes+=("$1")
}

# shellcheck disable=SC2329 # invoked by the EXIT trap below
write_cell_outputs() {
  local total_s=$((SECONDS - cell_start))
  local rustc_vv=""
  if command -v rustc >/dev/null 2>&1; then
    rustc_vv="$(rustc +"$toolchain" -vV 2>/dev/null || true)"
  fi
  local notes_joined=""
  if [ "${#notes[@]}" -gt 0 ]; then
    notes_joined="$(printf '%s\n' "${notes[@]}")"
  fi

  CELL_OUT_DIR="$out_dir" \
  CELL_TARGET="$target" \
  CELL_OPT="$opt" \
  CELL_ARCH="$arch" \
  CELL_TOOLCHAIN="$toolchain" \
  CELL_RUSTC_VV="$rustc_vv" \
  CELL_NOTES="$notes_joined" \
  CELL_INLINE_STATE="$inline_state" \
  CELL_HEAP_STATE="$heap_state" \
  CELL_INLINE_BUILD_S="$inline_build_s" \
  CELL_INLINE_TOOLS_S="$inline_tools_s" \
  CELL_INLINE_ANALYZE_S="$inline_analyze_s" \
  CELL_HEAP_BUILD_S="$heap_build_s" \
  CELL_HEAP_TOOLS_S="$heap_tools_s" \
  CELL_HEAP_ANALYZE_S="$heap_analyze_s" \
  CELL_TOTAL_S="$total_s" \
  python3 - <<'PY'
import json
import os
from pathlib import Path

out_dir = Path(os.environ["CELL_OUT_DIR"])
notes = [line for line in os.environ["CELL_NOTES"].splitlines() if line]
rustc_vv = os.environ["CELL_RUSTC_VV"]
rustc_line = rustc_vv.splitlines()[0] if rustc_vv else "unknown"

cell = {
    "target": os.environ["CELL_TARGET"],
    "opt": os.environ["CELL_OPT"],
    "arch": os.environ["CELL_ARCH"],
    "toolchain": os.environ["CELL_TOOLCHAIN"],
    "rustc_version": rustc_line,
    "rustc_vv": rustc_vv,
    "notes": notes,
    "builds": {
        "inline": os.environ["CELL_INLINE_STATE"],
        "heap": os.environ["CELL_HEAP_STATE"],
    },
    "times_s": {
        "inline": {
            "build": int(os.environ["CELL_INLINE_BUILD_S"]),
            "tools": int(os.environ["CELL_INLINE_TOOLS_S"]),
            "analyze": int(os.environ["CELL_INLINE_ANALYZE_S"]),
        },
        "heap": {
            "build": int(os.environ["CELL_HEAP_BUILD_S"]),
            "tools": int(os.environ["CELL_HEAP_TOOLS_S"]),
            "analyze": int(os.environ["CELL_HEAP_ANALYZE_S"]),
        },
        "total": int(os.environ["CELL_TOTAL_S"]),
    },
}
(out_dir / "cell.json").write_text(json.dumps(cell, indent=2) + "\n", encoding="utf-8")

lines = [
    f"## Cell `{cell['target']}` (`opt-level = {cell['opt']}`)",
    "",
    f"- **Compiler:** `{rustc_line}` (toolchain `{cell['toolchain']}`)",
    f"- **States:** inline `{cell['builds']['inline']}`, heap `{cell['builds']['heap']}`",
    (
        "- **Times (s):** "
        f"inline build={cell['times_s']['inline']['build']} tools={cell['times_s']['inline']['tools']} "
        f"analyze={cell['times_s']['inline']['analyze']}; "
        f"heap build={cell['times_s']['heap']['build']} tools={cell['times_s']['heap']['tools']} "
        f"analyze={cell['times_s']['heap']['analyze']}; "
        f"total={cell['times_s']['total']}"
    ),
]
if notes:
    lines.append("- **Notes:** " + "; ".join(notes))
lines.append("")

for build in ("inline", "heap"):
    build_summary = out_dir / build / "summary.md"
    if build_summary.is_file():
        lines.append(build_summary.read_text(encoding="utf-8").rstrip())
        lines.append("")

summary_text = "\n".join(lines).rstrip() + "\n"
(out_dir / "summary.md").write_text(summary_text, encoding="utf-8")

step_summary = os.environ.get("GITHUB_STEP_SUMMARY", "")
if step_summary:
    with open(step_summary, "a", encoding="utf-8") as fh:
        fh.write(summary_text)
PY
}

trap write_cell_outputs EXIT

run_cargo_build() {
  local tc="$1"
  local std_mem="$2"
  local lto_flag="$3"
  local build="$4"
  local log_file="$5"

  local rustflags="-Z emit-stack-sizes -C symbol-mangling-version=v0"
  if [ -n "$extra_rustflags" ]; then
    rustflags="$rustflags $extra_rustflags"
  fi
  if [ -n "${STACK_RUSTFLAGS:-}" ]; then
    rustflags="$rustflags $STACK_RUSTFLAGS"
  fi

  local std_features=()
  if [ "$std_mem" -eq 1 ]; then
    std_features=(-Z build-std-features=compiler-builtins-mem)
  fi

  local features=()
  if [ "$build" = "heap" ]; then
    features=(--features alloc)
  fi

  local env_args=(
    "CARGO_TARGET_DIR=$target_dir"
    "RUSTC_BOOTSTRAP=1"
    "RUSTFLAGS=$rustflags"
    "CARGO_PROFILE_RELEASE_OPT_LEVEL=$opt"
  )
  if [ "$opt" = "0" ]; then
    env_args+=(
      "CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true"
      "CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true"
    )
  fi
  if [ "$lto_flag" -eq 0 ]; then
    env_args+=("CARGO_PROFILE_RELEASE_LTO=false")
  fi

  # Clear inherited cargo/rustflags settings so workflow env vars cannot leak into the probe build.
  env \
    -u RUSTFLAGS \
    -u CARGO_ENCODED_RUSTFLAGS \
    -u CARGO_PROFILE_RELEASE_OPT_LEVEL \
    -u CARGO_PROFILE_RELEASE_LTO \
    -u CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS \
    -u CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS \
    "${env_args[@]}" \
    cargo +"$tc" build --release --manifest-path "$here/Cargo.toml" --target "$target" \
    -Z build-std=core,alloc ${std_features[@]+"${std_features[@]}"} ${features[@]+"${features[@]}"} \
    >"$log_file" 2>&1
}

run_llvm_tools() {
  local build="$1"
  local build_dir="$out_dir/$build"
  local host
  host="$(rustc +"$toolchain" -vV | sed -n 's/^host: //p')"
  local tools
  tools="$(rustc +"$toolchain" --print sysroot)/lib/rustlib/$host/bin"

  (
    cd "$build_dir"
    local a="libkarat_stack_probes.a"
    "$tools/llvm-readobj" --stack-sizes --elf-output-style=JSON "$a" > frames.json 2> readobj.err
    "$tools/llvm-readobj" --symbols --elf-output-style=JSON "$a" > symbols.json
    "$tools/llvm-readobj" --symbols --demangle --elf-output-style=JSON "$a" > symbols-demangled.json
    "$tools/llvm-objdump" --disassemble --reloc --no-show-raw-insn ${objdump_options[@]+"${objdump_options[@]}"} "$a" > disassembly.txt
  )
}

build_first_with_fallbacks() {
  local log_file="$out_dir/inline/build.log"
  if run_cargo_build "stable" 1 "$use_lto" "inline" "$log_file"; then
    toolchain="stable"
    use_std_mem=1
    return 0
  fi

  if run_cargo_build "stable" 0 "$use_lto" "inline" "$log_file"; then
    toolchain="stable"
    use_std_mem=0
    add_note "built without compiler-builtins-mem on stable"
    return 0
  fi

  local nightly
  nightly=$(<"$here/../nightly")
  rustup toolchain install "$nightly" --profile minimal --component rust-src,llvm-tools --no-self-update \
    >>"$log_file" 2>&1 || true

  if run_cargo_build "$nightly" 1 "$use_lto" "inline" "$log_file"; then
    toolchain="$nightly"
    use_std_mem=1
    add_note "fell back to nightly toolchain"
    return 0
  fi

  if run_cargo_build "$nightly" 0 "$use_lto" "inline" "$log_file"; then
    toolchain="$nightly"
    use_std_mem=0
    add_note "fell back to nightly toolchain without compiler-builtins-mem"
    return 0
  fi

  echo "::error::all four build fallbacks failed for $target (opt=$opt)" >&2
  tail -n 100 "$log_file" >&2 || true
  return 1
}

measure_build() {
  local build="$1"
  local build_dir="$out_dir/$build"
  local log_file="$build_dir/build.log"
  local t0

  t0="$SECONDS"
  if [ "$build" = "inline" ]; then
    if ! build_first_with_fallbacks; then
      inline_build_s=$((SECONDS - t0))
      inline_state="broken: build"
      failed=1
      return 1
    fi
    inline_build_s=$((SECONDS - t0))
  else
    if ! run_cargo_build "$toolchain" "$use_std_mem" "$use_lto" "heap" "$log_file"; then
      heap_build_s=$((SECONDS - t0))
      heap_state="broken: build"
      echo "::error::heap build failed for $target (opt=$opt)" >&2
      tail -n 100 "$log_file" >&2 || true
      failed=1
      return 1
    fi
    heap_build_s=$((SECONDS - t0))
  fi

  cp "$target_dir/$target/release/libkarat_stack_probes.a" "$build_dir/libkarat_stack_probes.a"

  t0="$SECONDS"
  if ! run_llvm_tools "$build"; then
    if [ "$build" = "inline" ]; then
      inline_tools_s=$((SECONDS - t0))
      inline_state="broken: tools"
    else
      heap_tools_s=$((SECONDS - t0))
      heap_state="broken: tools"
    fi
    failed=1
    return 1
  fi
  if [ "$build" = "inline" ]; then
    inline_tools_s=$((SECONDS - t0))
  else
    heap_tools_s=$((SECONDS - t0))
  fi

  t0="$SECONDS"
  local rc=0
  python3 "$here/stack.py" analyze \
    --arch "$arch" \
    --target "$target" \
    --opt "$opt" \
    --build "$build" \
    --dir "$build_dir" || rc=$?

  if [ "$rc" -eq 3 ] && [ "$use_lto" -eq 1 ]; then
    use_lto=0
    add_note "fat LTO dropped stack-sizes sections; rebuilt with CARGO_PROFILE_RELEASE_LTO=false"
    local rb_t0="$SECONDS"
    if ! run_cargo_build "$toolchain" "$use_std_mem" 0 "$build" "$log_file"; then
      if [ "$build" = "inline" ]; then
        inline_build_s=$((inline_build_s + SECONDS - rb_t0))
        inline_state="broken: build (no-lto)"
      else
        heap_build_s=$((heap_build_s + SECONDS - rb_t0))
        heap_state="broken: build (no-lto)"
      fi
      tail -n 100 "$log_file" >&2 || true
      failed=1
      return 1
    fi
    if [ "$build" = "inline" ]; then
      inline_build_s=$((inline_build_s + SECONDS - rb_t0))
    else
      heap_build_s=$((heap_build_s + SECONDS - rb_t0))
    fi
    cp "$target_dir/$target/release/libkarat_stack_probes.a" "$build_dir/libkarat_stack_probes.a"

    local rt_t0="$SECONDS"
    if ! run_llvm_tools "$build"; then
      if [ "$build" = "inline" ]; then
        inline_tools_s=$((inline_tools_s + SECONDS - rt_t0))
        inline_state="broken: tools (no-lto)"
      else
        heap_tools_s=$((heap_tools_s + SECONDS - rt_t0))
        heap_state="broken: tools (no-lto)"
      fi
      failed=1
      return 1
    fi
    if [ "$build" = "inline" ]; then
      inline_tools_s=$((inline_tools_s + SECONDS - rt_t0))
    else
      heap_tools_s=$((heap_tools_s + SECONDS - rt_t0))
    fi

    local ra_t0="$SECONDS"
    rc=0
    python3 "$here/stack.py" analyze \
      --arch "$arch" \
      --target "$target" \
      --opt "$opt" \
      --build "$build" \
      --dir "$build_dir" || rc=$?
    if [ "$build" = "inline" ]; then
      inline_analyze_s=$((SECONDS - ra_t0))
    else
      heap_analyze_s=$((SECONDS - ra_t0))
    fi
  else
    if [ "$build" = "inline" ]; then
      inline_analyze_s=$((SECONDS - t0))
    else
      heap_analyze_s=$((SECONDS - t0))
    fi
  fi

  if [ "$rc" -eq 0 ]; then
    if [ "$build" = "inline" ]; then
      inline_state="measured"
    else
      heap_state="measured"
    fi
    return 0
  fi

  if [ "$build" = "inline" ]; then
    inline_state="broken: analyze (exit $rc)"
  else
    heap_state="broken: analyze (exit $rc)"
  fi
  failed=1
  return 1
}

measure_build "inline" || true
# Skip heap only if every inline build fallback failed; otherwise keep going so both builds report.
if [ "$inline_state" != "broken: build" ]; then
  measure_build "heap" || true
else
  heap_state="broken: skipped after inline build failure"
  failed=1
fi

exit "$failed"
