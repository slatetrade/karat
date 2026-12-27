# shellcheck shell=bash
# The sanitizer and coverage builds exhaust the runner's memory on later nightlies.
miri_setup() {
  local target=$1 model=$2 nightly
  nightly=$(<"$(dirname "${BASH_SOURCE[0]}")/nightly")
  case "$model" in
    tb | sb) ;;
    *) echo "Expected tb or sb, got '$model'" >&2; exit 2 ;;
  esac
  # The workflow's -Dwarnings is for stable. Keep rustup's default and directory overrides intact.
  unset RUSTFLAGS
  rustup toolchain install "$nightly" --profile minimal --component miri,rust-src --no-self-update
  export RUSTUP_TOOLCHAIN="$nightly"
  cargo miri setup --target "$target"
  export MIRIFLAGS="-Zmiri-strict-provenance -Zmiri-disable-isolation -Zmiri-symbolic-alignment-check"
  if [ "$model" = tb ]; then
    MIRIFLAGS="$MIRIFLAGS -Zmiri-tree-borrows"
  fi
}
