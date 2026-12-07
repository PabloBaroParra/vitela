#!/usr/bin/env bash
# Fetches Binaryen's wasm-opt, sha256-pinned, into the directory given as $1
# and prints the path of the binary. build-wasm.sh runs it over
# pdf_wasm_bg.wasm; CI and local builds use the same release, so the same
# input gives the same bytes (and the same integrity digest) everywhere.
#
# A prebuilt release rather than the `binaryen` npm package: that package is
# Binaryen compiled to JS/WASM (~110 MB unpacked) and would land in every
# `npm ci`, the example consumer's included, for a step only this script runs.
#
# Re-fetches only when the cached copy is from another release or hash ($1/PIN
# records both). Needs: curl, sha256sum, tar.
set -euo pipefail

dest="${1:?usage: fetch-binaryen.sh <dest-dir>}"

BINARYEN_VERSION="version_134.a"

# sha256 of each release asset, as GitHub reports it (`gh release view
# version_134.a -R WebAssembly/binaryen --json assets`). A release asset can be
# replaced under the same tag; this refuses it if so.
os=$(uname -s)
arch=$(uname -m)
exe=""
case "$os/$arch" in
  Linux/x86_64)
    platform="x86_64-linux"
    sha256="1d36402f83ccef82f7d53ed5cc4a1f55b73b4e9e141e469397cdcdc33d46f6dd" ;;
  Linux/aarch64 | Linux/arm64)
    platform="aarch64-linux"
    sha256="9dee1c7735f4aaff2a18bd62b6087147f49dff66e709de436ffa7560a208c4df" ;;
  Darwin/x86_64)
    platform="x86_64-macos"
    sha256="d79456af91d338282f04bce729445c84da569442b91fb1f0eab2c94175ed99ac" ;;
  Darwin/arm64)
    platform="arm64-macos"
    sha256="59b85a599916ea2956cf2cd83d7daf26911b3aa695c2102bb1daf39b818d732c" ;;
  MINGW*/x86_64 | MSYS*/x86_64 | CYGWIN*/x86_64)
    platform="x86_64-windows" exe=".exe"
    sha256="ef0abc38c2ff255e767709ee8796597bfb728f3eb5715eed9041b6398ac7ed16" ;;
  MINGW*/aarch64 | MINGW*/arm64 | MSYS*/aarch64 | MSYS*/arm64)
    platform="arm64-windows" exe=".exe"
    sha256="f623aa770cf721a94c1894ba1f856585551a3187425151ffbefd4faea9e0d5f1" ;;
  *)
    echo "error: no pinned Binaryen $BINARYEN_VERSION build for $os/$arch" >&2
    exit 1 ;;
esac

asset="binaryen-$BINARYEN_VERSION-$platform.tar.gz"
url="https://github.com/WebAssembly/binaryen/releases/download/$BINARYEN_VERSION/$asset"
wasm_opt="$dest/bin/wasm-opt$exe"

pin="$BINARYEN_VERSION $platform $sha256"
if [ "$(cat "$dest/PIN" 2>/dev/null)" = "$pin" ] && [ -x "$wasm_opt" ]; then
  echo "$wasm_opt"
  exit 0
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
curl -fsSL --retry 3 -o "$tmp/$asset" "$url"
echo "$sha256  $tmp/$asset" | sha256sum -c - >&2
# Only wasm-opt (and, on macOS, the shared library it links): the Linux and
# Windows archives carry every Binaryen tool statically linked, ~120 MB.
members=("binaryen-$BINARYEN_VERSION/bin/wasm-opt$exe")
case "$platform" in
  *-macos) members+=("binaryen-$BINARYEN_VERSION/lib/libbinaryen.dylib") ;;
esac
# From inside $tmp: GNU tar reads a `C:/...` archive path (Git Bash on
# Windows) as a remote host.
(cd "$tmp" && tar xzf "$asset" "${members[@]}")
rm -rf "$dest" && mkdir -p "$dest"
cp -R "$tmp/binaryen-$BINARYEN_VERSION/." "$dest/"
echo "$pin" > "$dest/PIN"
echo "$wasm_opt"
