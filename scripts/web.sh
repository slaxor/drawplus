#!/usr/bin/env bash
# shellcheck shell=bash
# Builds the browser version of a wimp application into target/web: the
# wasm-bindgen output and web/index.html. Installs the wasm-bindgen that
# matches Cargo.lock into target/tools when it is missing.
#
#   web.sh <package> <binary>
set -euo pipefail

readonly out=target/web
readonly tools=target/tools
readonly bindgen="${tools}/bin/wasm-bindgen"

usage() {
  sed -n 's/^#   //p' "${BASH_SOURCE[0]}" >&2
  exit 2
}

bindgen_version() {
  awk -F'"' '/^name = "wasm-bindgen"$/ { getline; print $2; exit }' Cargo.lock
}

ensure_bindgen() {
  local version="$1"
  if [[ -x "${bindgen}" && "$("${bindgen}" --version)" == "wasm-bindgen ${version}" ]]; then
    return
  fi
  cargo install --quiet --locked --root "${tools}" --version "${version}" wasm-bindgen-cli
}

main() {
  [[ $# -eq 2 ]] || usage
  local package="$1" binary="$2" version
  version="$(bindgen_version)"
  [[ -n "${version}" ]] || { echo "${0##*/}: no wasm-bindgen in Cargo.lock" >&2; exit 1; }
  ensure_bindgen "${version}"
  CARGO_PROFILE_RELEASE_STRIP=false cargo build --release --locked \
    --target wasm32-unknown-unknown --package "${package}"
  rm -rf "${out}"
  "${bindgen}" --target web --no-typescript --out-dir "${out}" \
    "target/wasm32-unknown-unknown/release/${binary}.wasm"
  cp web/index.html "${out}/"
  echo "${out}: try it with python3 -m http.server --directory ${out}"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi
