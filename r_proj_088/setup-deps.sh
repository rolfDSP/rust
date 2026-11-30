#!/usr/bin/env bash
# Regenerates .deps/ (gitignored, ~2.5GB): a CPU-only libtorch 2.4.0 install and
# a linux-aarch64 libonnxruntime.so 1.16.3 (neither available as an official
# prebuilt download for this platform), plus a patched decoder_with_past_model.onnx
# that fixes a rust-bert cross-attention KV-cache bug. See DOC.md for why.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

rm -rf .deps
mkdir -p .deps

echo "== torch 2.4.0 CPU wheel (aarch64) =="
python3 -m venv .deps/torch24-venv
.deps/torch24-venv/bin/pip install --quiet torch==2.4.0 --index-url https://download.pytorch.org/whl/cpu

echo "== onnxruntime-cpp 1.16.3 (linux-aarch64, from conda-forge) =="
tmp=$(mktemp -d)
curl -sL -o "$tmp/ort.conda" \
  "https://conda.anaconda.org/conda-forge/linux-aarch64/onnxruntime-cpp-1.16.3-hf2f9ffb_4_cpu.conda"
( cd "$tmp" && unzip -oq ort.conda && unzstd -q pkg-*.tar.zst -o pkg.tar && tar -xf pkg.tar )
mkdir -p .deps/onnxruntime-sys
cp -r "$tmp/lib" "$tmp/include" .deps/onnxruntime-sys/
rm -rf "$tmp"

echo "== patched decoder_with_past_model.onnx (fixes rust-bert cross-attention cache bug) =="
python3 -m venv .deps/patch-venv
.deps/patch-venv/bin/pip install --quiet onnx
.deps/patch-venv/bin/python3 patch_onnx.py

echo "done. See DOC.md for how .cargo/config.toml wires these into the build."