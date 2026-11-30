# M2M100 ONNX translator (Rust, rust-bert + ort + tch)

A CLI that translates text using Facebook's M2M100 model, loaded from ONNX
files via `rust-bert`'s `onnx` feature, on an aarch64 Linux machine with an
NVIDIA GB10 (Blackwell) GPU.

**Current status: fully working.** Builds, links, downloads the model, and
produces correct translations, e.g.:

```
$ cargo run -- "Hello, how are you?" en fr
 Bonjour, comment vous êtes-vous?
$ cargo run -- "The weather is nice today." en de
 Das Wetter ist heute schön.
```

Getting there required ten separate fixes, all in "Why this took so much
environment work" below: nine environment/build issues (1-9), and one
genuine `rust-bert` bug that needed a patched ONNX file (10).

## Why ort + tch, not just tch

The original request was "use `tch` and `rust_bert` to load ONNX files."
That combination doesn't exist: `tch` only loads libtorch-native weights
(`.ot`/traced `.pt` files). Loading ONNX files is a *separate* `rust-bert`
feature (`onnx`), which swaps the inference backend to the `ort` crate
(ONNX Runtime bindings) instead. `tch` is still pulled in regardless -
`rust-bert`'s `Cargo.toml` depends on it unconditionally, and the public API
(`TranslationConfig::new(..., Device::cuda_if_available())`) still takes a
`tch::Device` as a plain enum for CPU/GPU selection - but `tch` does none of
the actual tensor computation when the `onnx` feature is used. `ort` does.

So the dependency set is: `rust-bert` (feature `onnx`) + `ort` + `tch`
(present but inert for computation).

## Why this took so much environment work

This machine is aarch64 Linux with a Blackwell GPU and CUDA 13. Almost none
of the crates involved ship prebuilt binaries for that combination, and one
upstream crate version is flat-out unavailable. Each problem below was hit
and fixed in order; skipping any one of them reproduces the listed error.

1. **`ort 1.16.3` is yanked from crates.io.** `rust-bert` 0.23.0 pins
   `ort = "1.16.3"` exactly (both the crates.io release and the current git
   `main`), but every `ort` 1.x version has been pulled from crates.io
   (use-after-free bugs fixed in the 2.x rewrite). A fresh `cargo build`
   fails resolution outright: `version 1.16.3 is yanked`.
   **Fix:** the `v1.16.3` git tag still exists upstream, so `Cargo.toml`
   patches the dependency to pull from git instead of crates.io:
   ```toml
   [patch.crates-io]
   ort = { git = "https://github.com/pykeio/ort", tag = "v1.16.3" }
   ```
   Caveat worth knowing: this is the exact version that got yanked for
   memory-safety bugs. It's a stopgap until `rust-bert` migrates to `ort` 2.x.

2. **`cached-path` (a `rust-bert` dependency) pulls in an incompatible
   `console` version.** `cached-path 0.6.2` depends on `indicatif = "0.16"`,
   whose `Cargo.toml` declares `console = ">=0.9.1, <1.0.0"` -- a range wide
   open enough that a fresh resolve picks the newest `console` (0.16.6).
   `console` 0.16 gated several APIs (`Term`, `Style`,
   `measure_text_width`, ...) behind a `std` feature that `indicatif 0.16.2`
   never requested, so compiling `indicatif` fails with `unresolved import`
   errors.
   **Fix:** pin `console` back to a pre-breaking-change release:
   `cargo update -p console --precise 0.15.11` (recorded in `Cargo.lock`).

3. **No official aarch64 Linux libtorch build.** `torch-sys 0.17.0` expects
   libtorch 2.4.0 exactly (hardcoded `TORCH_VERSION` in its `build.rs`).
   PyTorch publishes official **C++ libtorch zip** downloads for x86_64 (and
   macOS arm64), but not for Linux aarch64 -- so `tch`'s `download-libtorch`
   feature has nothing to fetch on this machine.
   **Fix:** use the pip **Python wheel** instead, which does exist for
   aarch64 (`torch==2.4.0` from `download.pytorch.org/whl/cpu`), and point
   `LIBTORCH` at its `torch/` directory inside the venv. (See `setup-deps.sh`.)

4. **ABI mismatch between that wheel and `torch-sys`'s defaults.** Once
   `LIBTORCH` pointed at the venv, linking failed with pages of
   `undefined reference to c10::detail::torchInternalAssertFail(...,
   std::__cxx11::basic_string<...> const&)` (and similarly for
   `torch::jit::load`). The symbols *exist* in `libc10.so`, but mangled for
   the **old** libstdc++ ABI (`std::string` as `Ss`), because this pip wheel
   was built with `_GLIBCXX_USE_CXX11_ABI=0` (manylinux compatibility).
   `torch-sys`'s `build.rs` only auto-detects the wheel's ABI flag when you
   set `LIBTORCH_USE_PYTORCH=1`; when you set `LIBTORCH` directly (as
   required by step 3), it silently *defaults* to the new ABI.
   **Fix:** explicitly set `LIBTORCH_CXX11_ABI=0`.

   (A detour before finding this: torch **2.15.0** -- already installed
   system-wide in another venv on this machine, with CUDA 13.2 support --
   was tried first. It hit a *different*, unrelated problem: its headers
   don't compile cleanly against GCC 13 (`ambiguous overload for
   'operator!='` between `c10::List::iterator` and several unrelated
   `std::operator!=` overloads). `torch-sys 0.17.0`'s C++ shim predates
   whatever changed in torch's headers between 2.4.0 and 2.15.0. Pinning to
   exactly 2.4.0, as `torch-sys` expects, sidesteps this entirely.)

5. **No official linux-aarch64 onnxruntime release.** `ort`'s `download`
   build strategy fetches a prebuilt onnxruntime tarball from
   `github.com/microsoft/onnxruntime/releases` -- but Microsoft doesn't
   publish a `onnxruntime-linux-aarch64-*.tgz` asset for version 1.16.0
   (or seemingly any version), so the build script 404s.
   **Fix:** source a standalone `libonnxruntime.so` some other way and use
   `ort`'s `system` strategy instead. The PyPI `onnxruntime` wheel doesn't
   work for this -- it bundles the C API symbols *inside* its Python
   extension module (`onnxruntime_pybind11_state*.so`), which doesn't export
   the `OrtGetApiBase` entry point `ort` needs. **conda-forge's
   `onnxruntime-cpp` package does** ship a real standalone
   `libonnxruntime.so` with headers, built for linux-aarch64, at the exact
   version (`1.16.3`) `ort` expects -- fetched directly as a `.conda`
   archive (no actual conda/mamba install needed, see `setup-deps.sh`):
   ```
   ORT_STRATEGY=system
   ORT_LIB_LOCATION=<path to the extracted lib/+include/>
   ```

6. **`libopenblas` (bundled with the torch wheel) can't find `libgfortran`
   at link time.** The torch wheel ships `libopenblasp-*.so` in a *sibling*
   `torch.libs/` directory (pip's auditwheel convention), which in turn
   needs `libgfortran`, also in `torch.libs/`. `tch`'s build script does
   pass `-Wl,--copy-dt-needed-entries` precisely to propagate this kind of
   transitive need, and it does walk from `libtorch.so` -> `libtorch_cpu.so`
   -> `libopenblasp*.so` correctly -- but the linker still can't *locate*
   `libgfortran` because `torch.libs/` was never added to its search path.
   A plain `-L <dir>` doesn't fix this: `-L` only widens the search for
   `-l<name>`-style flags, not for resolving another library's indirect
   `DT_NEEDED` entries. That specifically requires `-rpath-link`.
   **Fix:** add `-Wl,-rpath-link,<torch.libs dir>` as a linker arg.

7. **The project's own `LIBTORCH` (etc.) got shadowed by a global shell
   env var.** This machine already exports `LIBTORCH` (and friends) in the
   shell profile, pointing at a *different* torch install for another
   project. Cargo's `.cargo/config.toml` `[env]` table does not override an
   already-set environment variable by default.
   **Fix:** `force = true` on every `[env]` entry here.

8. **`cargo run`'s own `LD_LIBRARY_PATH` handling clobbers `[env]`.** Even
   with `force = true`, setting `LD_LIBRARY_PATH` via `[env]` had no visible
   effect on the binary `cargo run` executes: Cargo manages
   `LD_LIBRARY_PATH` itself to help the spawned binary find the Rust
   toolchain's own dynamic libraries (prepending `target/debug` and the
   rustup toolchain lib dir), and this appears to take priority over -- or
   simply replace -- whatever `[env]` configures for that specific variable.
   **Fix:** don't rely on `LD_LIBRARY_PATH` at all. Bake the required
   library directories into the binary itself as `RPATH` via
   `-C link-arg=-Wl,-rpath,<dir>` in `rustflags`.

9. **Baked-in RPATH still lost to an ambient `LD_LIBRARY_PATH`.** After
   fixing problem 8, running via `cargo run` (and even running the binary
   directly) failed with:
   ```
   symbol lookup error: target/debug/r_proj_088: undefined symbol: _ZN3c106ivalue14ConstantString6createESs
   ```
   (`c10::ivalue::ConstantString::create(std::string)`, mangled with the
   *old* ABI's short-string encoding -- a sign something loaded the wrong
   torch libraries again, the same symptom as problem 4.) The cause: `-Wl,
   -rpath` by default makes the linker emit the *modern* `DT_RUNPATH` ELF
   tag, and `DT_RUNPATH` is searched **after** `LD_LIBRARY_PATH` by the
   dynamic loader -- whereas the older `DT_RPATH` tag is searched **before**
   it. This machine's shell profile exports a global `LD_LIBRARY_PATH`
   pointing at the *other*, new-ABI torch install used by a different
   project (the same one that shadows `LIBTORCH` in problem 7). With
   `DT_RUNPATH`, the loader finds that install's `libtorch_cpu.so`/`libc10.so`
   first and dies looking for an old-ABI symbol that only exists in our
   intended (old-ABI) torch 2.4.0 build.
   **Fix:** add `-Wl,--disable-new-dtags` alongside the `-rpath` flags, so
   the linker emits `DT_RPATH` instead of `DT_RUNPATH`. This makes the
   binary's baked-in paths win regardless of whatever `LD_LIBRARY_PATH`
   happens to contain in the ambient shell -- confirmed by checking
   `readelf -d` for `RPATH` (not `RUNPATH`) and by running `cargo run`
   in a completely unmodified shell. This is what actually makes the binary
   self-contained; problem 8's fix alone was necessary but not sufficient.

10. **`rust-bert` 0.23.0's ONNX KV-cache doesn't merge across calls, which
   breaks cross-attention caching.** Translation got all the way through
   model download and the first decoding step, then panicked:
   ```
   OrtError("past_key_values.0.encoder.key not found in cache ([\"present.0.decoder.key\", ...]).")
   ```
   This turned out to be a genuine `rust-bert` bug, not an environment or
   export problem -- confirmed by inspecting the actual ONNX graphs with
   Python's `onnx` package and reading `rust-bert`'s source directly:

   - `decoder_model.onnx` (the no-past, first-step graph) takes no past state
     as input and outputs **both** `present.N.decoder.*` (self-attention) and
     `present.N.encoder.*` (cross-attention) for all 12 layers -- correct and
     complete.
   - `decoder_with_past_model.onnx` (every step after) takes *all* of
     `past_key_values.N.{decoder,encoder}.{key,value}` as input, but its own
     outputs are *only* `present.N.decoder.*`. This is correct and
     intentional: cross-attention K/V are a deterministic function of the
     encoder's output, so they're identical on every decoding step -- there's
     no reason to recompute or re-emit them after the first step.
   - `ONNXLayerCache::from_ort_output` (`rust-bert`'s
     `src/pipelines/onnx/models.rs:1113`) builds a brand new cache from
     *only* the current call's outputs, with no awareness of the previous
     cache's contents:
     ```rust
     pub fn from_ort_output(
         ort_output: &[Value],
         key_value_names: &HashMap<String, usize>,
     ) -> Result<ONNXLayerCache, RustBertError> {
         let values = key_value_names.iter()
             .filter(|(name, _)| name.contains("key") | name.contains("value"))
             .map(|(name, pos)| Ok((name.to_string(), conversion::ort_tensor_to_tch(&ort_output[*pos])?)))
             .collect::<Result<HashMap<String, Tensor>, RustBertError>>()?;
         Ok(ONNXLayerCache { values })
     }
     ```
     and `generation_utils.rs` *replaces* the whole cache each step
     (`past = temp.cache;`). So: step 0 populates a full cache (24 decoder +
     24 encoder entries). Step 1 calls `decoder_with_past_model.onnx`, which
     succeeds (the cache still has everything step 0 put there) but returns
     only 24 decoder entries, and that *replaces* the cache -- silently
     dropping all 24 encoder entries. Step 2 then looks for
     `past_key_values.0.encoder.key`, finds a cache containing only
     `present.*.decoder.*` names, and panics. This is a real, reproducible
     bug (not specific to this model or machine) in how `rust-bert` 0.23.0
     consumes any ONNX export that follows the standard,
     efficient convention of omitting cross-attention outputs from the
     with-past decoder graph.

   **Fix applied** (surgical patch to the ONNX file, not to `rust-bert`'s
   source -- see `patch_onnx.py`): add 24 `Identity` nodes to
   `decoder_with_past_model.onnx`, each wiring an existing
   `past_key_values.N.encoder.{key,value}` *input* straight through to a new
   `present.N.encoder.{key,value}` *output*. This is semantically exactly
   correct (the value truly doesn't change), and it's enough for
   `rust-bert`'s generic, name-pattern-based cache code
   (`src/pipelines/onnx/common.rs`'s `get_input_output_mapping`, which just
   filters output names containing `.key`/`.value`) to keep those entries
   alive across every subsequent step with no further changes needed.
   `src/main.rs` points `decoder_with_past_resource` at this patched file via
   `LocalResource` instead of the original `RemoteResource`.

   A re-export via current Optimum tooling was considered instead (and was
   the initially chosen approach) but would not help: any correctly
   optimized with-past export will omit cross-attention outputs for the same
   efficiency reason this one does, so re-exporting would reproduce the exact
   same bug. The bug is in `rust-bert`'s cache-merging logic, not in this
   particular export.

## Final layout

```
Cargo.toml             -- deps + the ort git patch (problem 1)
Cargo.lock              -- includes the console downgrade (problem 2)
.cargo/config.toml      -- env vars (problems 3-5, 7) + rpath/dtags linker args (problems 6, 8, 9)
patch_onnx.py           -- fixes the cross-attention cache bug (problem 10)
setup-deps.sh           -- regenerates .deps/ from scratch, including the patched model
.deps/                  -- gitignored, ~2.5GB; regenerate with setup-deps.sh
  torch24-venv/         -- pip-installed torch==2.4.0 CPU wheel (problems 3-4)
  onnxruntime-sys/      -- libonnxruntime.so 1.16.3 + headers, from conda-forge (problem 5)
  decoder_with_past_model.raw.onnx      -- unpatched download, cached by patch_onnx.py
  decoder_with_past_model.patched.onnx  -- what src/main.rs actually loads (problem 10)
src/main.rs             -- the CLI
```

## How to run it

```bash
./setup-deps.sh          # once; downloads/builds everything in .deps/ (~2.5GB)
cargo build
cargo run -- "Hello, how are you?" en fr
```

No manual environment variables are needed -- `.cargo/config.toml` and the
binary's baked-in RPATH handle everything, including on a bare
`./target/debug/r_proj_088 ...` invocation outside of Cargo.

The CLI takes three positional args: text, source language code, target
language code (both ISO 639-1, e.g. `en`, `fr`, `de`, `ja`, `zh` --
see `language_from_code` in `src/main.rs` for the full supported subset;
M2M100 itself supports 100 languages, this CLI maps a practical subset).

First run downloads the M2M100 ONNX model (~3.7GB across encoder, decoder,
and decoder-with-past) to `~/.cache/.rustbert/onnx-m2m100_418M/` and takes
several minutes; subsequent runs reuse the cache and start in under a second.

## GPU note

Everything above runs CPU-only. `tch` does no computation in this pipeline
(ONNX inference does), and `ort`'s CUDA execution provider was not wired up
-- `ORT_STRATEGY=system` here points at a CPU-only `libonnxruntime.so`.
conda-forge does publish `cuda134`-tagged `onnxruntime-cpp` builds for
linux-aarch64 that could plug into the same `ORT_LIB_LOCATION` mechanism if
GPU inference becomes a priority; this hasn't been tried.