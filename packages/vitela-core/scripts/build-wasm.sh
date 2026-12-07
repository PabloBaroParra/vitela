#!/usr/bin/env bash
# Builds the two WASM modules the engine worker loads into
# packages/vitela-core/src/generated/:
#   src/generated/engine/  core/pdf-wasm, via wasm-bindgen --target web (an
#                          ES module the worker imports), then wasm-opt
#                          (Binaryen, sha256-pinned by fetch-binaryen.sh)
#   src/generated/pdfium/  bblanchon's Emscripten pdfium, sha256-pinned by
#                          core/pdf-wasm/scripts/fetch-pdfium.sh
#   src/generated/integrity.{js,d.ts}  sha256 of the assets above, checked by
#                          the worker when they come from an assetBaseUrl
# `npm run build` copies both into dist/generated/.
#
# Needs: rustup target wasm32-unknown-unknown, wasm-bindgen-cli matching
# core/pdf-wasm/Cargo.toml's wasm-bindgen pin, curl, sha256sum, tar. wasm-opt and
# pdfium are fetched (and cached) by the scripts above.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=../..

WASM_BINDGEN_VERSION="0.2.130"
if [ "$(wasm-bindgen --version 2>/dev/null)" != "wasm-bindgen $WASM_BINDGEN_VERSION" ]; then
  echo "error: need wasm-bindgen-cli $WASM_BINDGEN_VERSION" >&2
  echo "  cargo install wasm-bindgen-cli --version $WASM_BINDGEN_VERSION --locked" >&2
  exit 1
fi

# The root workspace's `wasm-release` profile: release + LTO + 1 CGU.
cargo build --locked --profile wasm-release --target wasm32-unknown-unknown \
  --manifest-path "$ROOT/Cargo.toml" -p pdf-wasm
rm -rf src/generated/engine
wasm-bindgen --target web \
  --remove-name-section --remove-producers-section --out-dir src/generated/engine \
  "$ROOT/target/wasm32-unknown-unknown/wasm-release/pdf_wasm.wasm"

# Binaryen over the bindgen output (T-278), before write-integrity.mjs hashes
# it. Measured on the T-278 build: -Oz cuts the module ~15% raw and ~2%
# gzipped (brotli is within 1%), with editing, rendering and compression
# timings unchanged; -O2/-O3/-Os shrink it less and run no faster. No
# --enable-* flags: wasm-opt reads the features rustc used from the module's
# target_features section, which wasm-bindgen keeps, and a feature it was not
# told about fails validation rather than passing silently. The section is
# stripped from the output, which nothing reads at run time.
wasm_opt=$(scripts/fetch-binaryen.sh "$ROOT/target/binaryen")
"$wasm_opt" -Oz --strip-debug --strip-producers --strip-target-features \
  src/generated/engine/pdf_wasm_bg.wasm -o src/generated/engine/pdf_wasm_bg.wasm

"$ROOT/core/pdf-wasm/scripts/fetch-pdfium.sh" src/generated/pdfium

node scripts/write-integrity.mjs
