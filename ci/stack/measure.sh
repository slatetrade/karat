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
mkdir -p "$out_dir/inline" "$out_dir/heap" "$out_dir/small-stack"

toolchain="stable"
use_std_mem=1
use_lto=1
notes=()
builds=(inline heap small-stack)
state=(pending pending pending)
build_s=(0 0 0)
tools_s=(0 0 0)
analyze_s=(0 0 0)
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
  CELL_INLINE_STATE="${state[0]}" \
  CELL_INLINE_BUILD_S="${build_s[0]}" \
  CELL_INLINE_TOOLS_S="${tools_s[0]}" \
  CELL_INLINE_ANALYZE_S="${analyze_s[0]}" \
  CELL_HEAP_STATE="${state[1]}" \
  CELL_HEAP_BUILD_S="${build_s[1]}" \
  CELL_HEAP_TOOLS_S="${tools_s[1]}" \
  CELL_HEAP_ANALYZE_S="${analyze_s[1]}" \
  CELL_SMALL_STACK_STATE="${state[2]}" \
  CELL_SMALL_STACK_BUILD_S="${build_s[2]}" \
  CELL_SMALL_STACK_TOOLS_S="${tools_s[2]}" \
  CELL_SMALL_STACK_ANALYZE_S="${analyze_s[2]}" \
  CELL_TOTAL_S="$total_s" \
  python3 - <<'PY'
import json
import os
from pathlib import Path

out_dir = Path(os.environ["CELL_OUT_DIR"])
notes = [line for line in os.environ["CELL_NOTES"].splitlines() if line]
rustc_vv = os.environ["CELL_RUSTC_VV"]
rustc_line = rustc_vv.splitlines()[0] if rustc_vv else "unknown"

builds = ("inline", "heap", "small-stack")
cell = {
    "target": os.environ["CELL_TARGET"],
    "opt": os.environ["CELL_OPT"],
    "arch": os.environ["CELL_ARCH"],
    "toolchain": os.environ["CELL_TOOLCHAIN"],
    "rustc_version": rustc_line,
    "rustc_vv": rustc_vv,
    "notes": notes,
    "builds": {
        b: os.environ[f"CELL_{b.upper().replace('-', '_')}_STATE"] for b in builds
    },
    "times_s": {
        **{
            b: {
                step: int(os.environ[f"CELL_{b.upper().replace('-', '_')}_{step.upper()}_S"])
                for step in ("build", "tools", "analyze")
            }
            for b in builds
        },
        "total": int(os.environ["CELL_TOTAL_S"]),
    },
}
(out_dir / "cell.json").write_text(json.dumps(cell, indent=2) + "\n", encoding="utf-8")

lines = [
    f"## Cell `{cell['target']}` (`opt-level = {cell['opt']}`)",
    "",
    f"- **Compiler:** `{rustc_line}` (toolchain `{cell['toolchain']}`)",
    "- **States:** " + ", ".join(f"{b} `{cell['builds'][b]}`" for b in builds),
    f"- **Total time:** {cell['times_s']['total']}s",
    *(f"- {b}: " + ", ".join(f"{k}={v}s" for k, v in cell["times_s"][b].items()) for b in builds),
]
if notes:
    lines.append("- **Notes:** " + "; ".join(notes))
lines.append("")

for build in builds:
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
  elif [ "$build" = "small-stack" ]; then
    features=(--features small-stack)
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
  local tools="$2"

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
  local slot="$1"
  local build="${builds[slot]}"
  local build_dir="$out_dir/$build"
  local log_file="$build_dir/build.log"
  local t0 rc host tools
  local retry=""

  while true; do
    t0="$SECONDS"
    if [ "$build" = inline ] && [ -z "$retry" ]; then
      if ! build_first_with_fallbacks; then
        build_s[slot]=$((SECONDS - t0))
        state[slot]="broken: build"
        return 1
      fi
    elif ! run_cargo_build "$toolchain" "$use_std_mem" "$use_lto" "$build" "$log_file"; then
      build_s[slot]=$((build_s[slot] + SECONDS - t0))
      state[slot]="broken: build$retry"
      echo "::error::$build build failed for $target (opt=$opt)" >&2
      tail -n 100 "$log_file" >&2 || true
      return 1
    fi
    build_s[slot]=$((build_s[slot] + SECONDS - t0))
    if ! cp "$target_dir/$target/release/libkarat_stack_probes.a" "$build_dir/"; then
      state[slot]="broken: archive$retry"
      return 1
    fi

    t0="$SECONDS"
    host="$(rustc +"$toolchain" -vV | sed -n 's/^host: //p')"
    tools="$(rustc +"$toolchain" --print sysroot)/lib/rustlib/$host/bin"
    if ! run_llvm_tools "$build" "$tools"; then
      tools_s[slot]=$((tools_s[slot] + SECONDS - t0))
      state[slot]="broken: tools$retry"
      return 1
    fi
    tools_s[slot]=$((tools_s[slot] + SECONDS - t0))

    t0="$SECONDS"
    rc=0
    python3 "$here/stack.py" analyze \
      --arch "$arch" \
      --target "$target" \
      --opt "$opt" \
      --build "$build" \
      --objdump "$tools/llvm-objdump" \
      --dir "$build_dir" || rc=$?
    analyze_s[slot]=$((analyze_s[slot] + SECONDS - t0))
    if [ "$rc" -eq 0 ]; then
      state[slot]="measured"
      return 0
    fi
    if [ "$rc" -ne 3 ] || [ "$use_lto" -ne 1 ]; then
      state[slot]="broken: analyze (exit $rc)"
      return 1
    fi
    use_lto=0
    retry=" (no-lto)"
    add_note "fat LTO dropped stack-sizes sections; rebuilt with CARGO_PROFILE_RELEASE_LTO=false"
  done
}

measure_build 0 || failed=1
for slot in 1 2; do
  if [ "${state[0]}" = "broken: build" ]; then
    state[slot]="broken: skipped after inline build failure"
  else
    measure_build "$slot" || failed=1
  fi
done

exit "$failed"
