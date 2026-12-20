#!/bin/bash
# Builds the two programs that ship inside the Mac app: Apple-framework helper and the text engine.
# usage: macos/build.sh <aarch64|x86_64>-apple-darwin
set -euo pipefail
cd "$(dirname "$0")"
target=$1
arch=${target%%-*}; [ "$arch" = aarch64 ] && arch=arm64
out=../binaries; mkdir -p "$out"
swiftc -O -swift-version 5 -target "$arch-apple-macos13.0" helper.swift -o "$out/whisperlm-mac-$target"

llama=b12374
work=${TMPDIR:-/tmp}/llama-$llama-$arch
if [ ! -x "$out/llama-server-$target" ]; then
  rm -rf "$work"
  git clone --quiet --depth 1 --branch "$llama" https://github.com/ggml-org/llama.cpp "$work"
  metal=ON; extra=()
  if [ "$arch" = x86_64 ]; then
    # Every Intel Mac that runs macOS 13 has these.
    metal=OFF; extra=(-DGGML_AVX=ON -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_BMI2=ON)
  fi
  cmake -S "$work" -B "$work/build" -DCMAKE_BUILD_TYPE=Release -DCMAKE_OSX_ARCHITECTURES="$arch" \
    -DCMAKE_OSX_DEPLOYMENT_TARGET=13.0 -DBUILD_SHARED_LIBS=OFF -DGGML_NATIVE=OFF -DGGML_METAL=$metal \
    -DGGML_METAL_EMBED_LIBRARY=ON -DGGML_OPENMP=OFF -DLLAMA_CURL=OFF -DLLAMA_OPENSSL=OFF -DLLAMA_BUILD_UI=OFF -DLLAMA_USE_PREBUILT_UI=OFF -DLLAMA_BUILD_APP=OFF -DLLAMA_BUILD_TESTS=OFF \
    -DLLAMA_BUILD_EXAMPLES=OFF ${extra[@]+"${extra[@]}"}
  cmake --build "$work/build" --config Release --target llama-server -j "$(sysctl -n hw.ncpu)"
  cp "$work/build/bin/llama-server" "$out/llama-server-$target"
  strip "$out/llama-server-$target"
fi
ls -la "$out"; otool -L "$out/llama-server-$target"
