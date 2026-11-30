#!/usr/bin/env python3
"""
Patches decoder_with_past_model.onnx from optimum/m2m100_418M to fix a
rust-bert 0.23.0 incompatibility. See DOC.md ("Known remaining issue") for
the full root-cause writeup. Short version:

- decoder_with_past_model.onnx correctly omits present.N.encoder.{key,value}
  outputs (cross-attention K/V are identical across decoding steps, so
  there's no need to recompute/re-emit them every call).
- rust-bert's ONNXLayerCache::from_ort_output (src/pipelines/onnx/models.rs)
  replaces the entire KV cache with each call's outputs instead of merging,
  so those entries get dropped after the first cached decoding step, and the
  next step panics looking them up.

Fix: add 24 Identity passthrough nodes (one per layer per key/value) that
echo each past_key_values.N.encoder.{key,value} *input* straight back out as
a present.N.encoder.{key,value} *output* -- which is semantically correct,
since that value never changes -- so rust-bert's cache keeps it around.

Requires: pip install onnx
"""
import os
import urllib.request

import onnx
from onnx import helper

HERE = os.path.dirname(os.path.abspath(__file__))
RAW_URL = "https://huggingface.co/optimum/m2m100_418M/resolve/main/decoder_with_past_model.onnx"
RAW_PATH = os.path.join(HERE, ".deps", "decoder_with_past_model.raw.onnx")
PATCHED_PATH = os.path.join(HERE, ".deps", "decoder_with_past_model.patched.onnx")


def main() -> None:
    os.makedirs(os.path.dirname(RAW_PATH), exist_ok=True)
    if not os.path.exists(RAW_PATH):
        print(f"downloading {RAW_URL} ...")
        urllib.request.urlretrieve(RAW_URL, RAW_PATH)

    m = onnx.load(RAW_PATH, load_external_data=True)
    input_by_name = {i.name: i for i in m.graph.input}
    existing_outputs = {o.name for o in m.graph.output}

    added = 0
    for i in range(12):
        for kind in ("key", "value"):
            in_name = f"past_key_values.{i}.encoder.{kind}"
            out_name = f"present.{i}.encoder.{kind}"
            if out_name in existing_outputs:
                continue
            assert in_name in input_by_name, f"missing expected input {in_name}"
            m.graph.node.append(
                helper.make_node(
                    "Identity", inputs=[in_name], outputs=[out_name], name=f"identity_{out_name}"
                )
            )
            in_vi = input_by_name[in_name]
            m.graph.output.append(
                helper.make_tensor_value_info(
                    out_name,
                    in_vi.type.tensor_type.elem_type,
                    [
                        d.dim_param if d.dim_param else d.dim_value
                        for d in in_vi.type.tensor_type.shape.dim
                    ],
                )
            )
            added += 1

    print(f"added {added} identity pass-through outputs")
    onnx.checker.check_model(m, full_check=True)
    print("checker passed")
    onnx.save(m, PATCHED_PATH, save_as_external_data=False)
    print(f"saved to {PATCHED_PATH}")


if __name__ == "__main__":
    main()
