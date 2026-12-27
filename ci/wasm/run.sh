#!/bin/bash
set -euo pipefail

prefix="$RUNNER_TEMP/karat-bindgen"
wb="$prefix/bin/wasm-bindgen"
if [[ ! -x "$wb" ]]; then
  RUSTFLAGS='' cargo install wasm-bindgen-cli --locked --bin wasm-bindgen \
    --root "$prefix" --version "=$WB_VERSION"
fi
actual=$("$wb" --version)
echo "$actual"
if [[ "$actual" != "wasm-bindgen $WB_VERSION" ]]; then
  echo "::error::expected wasm-bindgen $WB_VERSION"
  exit 1
fi

manifest=ci/wasm/Cargo.toml
target=wasm32-unknown-unknown
export CARGO_TARGET_DIR="$RUNNER_TEMP/karat-client-target"
for tier in inline alloc std extended; do
  args=()
  case "$tier" in
    inline) ;;
    alloc) args=(--features alloc) ;;
    std) args=(--features std) ;;
    extended) args=(--features alloc,std,eip55,bs58,zeroize,triomphe) ;;
  esac
  echo "Building $tier"
  cargo clippy --manifest-path "$manifest" --locked --target "$target" \
    --no-default-features "${args[@]}" -- -D warnings
  cargo build --manifest-path "$manifest" --locked --target "$target" \
    --release --no-default-features "${args[@]}"
  out="$RUNNER_TEMP/karat-node-$tier"
  "$wb" "$CARGO_TARGET_DIR/$target/release/karat_wasm_client.wasm" \
    --target nodejs --out-name bridge --out-dir "$out"
  wc -c "$out/bridge_bg.wasm" "$out/bridge.js"
  gzip -c -9 "$out/bridge_bg.wasm" | wc -c
  node ci/wasm/guards.cjs "$out/bridge.js"
  time node ci/wasm/test.cjs "$out/bridge.js" "$tier"
done

# Size the same toolchain and glue with an identity export and a small wallet.
cargo build --manifest-path "$manifest" --locked --target "$target" \
  --release --examples --no-default-features --features std
for name in identity wallet; do
  out="$RUNNER_TEMP/karat-node-$name"
  "$wb" "$CARGO_TARGET_DIR/$target/release/examples/$name.wasm" \
    --target nodejs --out-name bridge --out-dir "$out"
  wc -c "$out/bridge_bg.wasm" "$out/bridge.js"
  gzip -c -9 "$out/bridge_bg.wasm" | wc -c
done
