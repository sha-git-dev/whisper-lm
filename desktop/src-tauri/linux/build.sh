#!/bin/bash
# Builds the text engine that ships inside the Linux app.
# usage: linux/build.sh x86_64-unknown-linux-gnu
set -euo pipefail
cd "$(dirname "$0")"
target=$1
out=../binaries; mkdir -p "$out"; out=$(cd "$out" && pwd)
[ -x "$out/llama-server-$target" ] && exit 0
llama=b12374
work=${TMPDIR:-/tmp}/llama-$llama
rm -rf "$work"
git clone --quiet --depth 1 --branch "$llama" https://github.com/ggml-org/llama.cpp "$work"
cmake -S "$work" -B "$work/build" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF -DGGML_NATIVE=OFF \
  -DGGML_AVX=ON -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_BMI2=ON -DGGML_OPENMP=OFF \
  -DCMAKE_EXE_LINKER_FLAGS="-static-libstdc++ -static-libgcc" -DLLAMA_CURL=OFF -DLLAMA_OPENSSL=OFF \
  -DLLAMA_BUILD_UI=OFF -DLLAMA_USE_PREBUILT_UI=OFF -DLLAMA_BUILD_APP=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF
cmake --build "$work/build" --config Release --target llama-server -j "$(nproc)"
cp "$work/build/bin/llama-server" "$out/llama-server-$target"
strip "$out/llama-server-$target"
ls -la "$out"; ldd "$out/llama-server-$target"
