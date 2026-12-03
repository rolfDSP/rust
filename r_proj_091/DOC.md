# r_proj_091 — LangChain for Rust with a local LLM

This project shows how to use **LangChain for Rust** (`langchain-rust`) with a language model that
runs **on this machine**: no server, no network access, no API key.

The model is **SmolLM2-360M** (Hugging Face `HuggingFaceTB/SmolLM2-360M`). It is read from the local
Hugging Face cache and executed in-process on the CPU with **candle**, Hugging Face's
machine-learning framework for Rust. A small adapter, `LocalLlama`, implements LangChain's `LLM` trait, so
the local model plugs into chains exactly the way `OpenAI`, `Claude` or `Ollama` do.

---

## Contents

1. [Quick start](#1-quick-start)
2. [Project layout](#2-project-layout)
3. [Architecture](#3-architecture)
4. [The `LocalLlama` adapter (`src/local_llm.rs`)](#4-the-localllama-adapter-srclocal_llmrs)
5. [The demo program (`src/main.rs`)](#5-the-demo-program-srcmainrs)
6. [Prompting a base model](#6-prompting-a-base-model)
7. [Configuration](#7-configuration)
8. [Dependencies](#8-dependencies)
9. [Performance](#9-performance)
10. [Using another model](#10-using-another-model)
11. [Limitations](#11-limitations)
12. [Extending the project](#12-extending-the-project)
13. [Troubleshooting](#13-troubleshooting)

---

## 1. Quick start

Prerequisites:

* Rust (developed with cargo 1.99, edition 2024)
* The SmolLM2-360M files in the local Hugging Face cache (already present on this machine):
  `~/.cache/huggingface/hub/models--HuggingFaceTB--SmolLM2-360M/snapshots/<hash>/`
  holding `config.json`, `tokenizer.json` and `model.safetensors`

Build and run:

```bash
cargo run --release                 # default product for demo 3: "bicycles"
cargo run --release -- flowers      # pass your own product
LOCAL_MODEL_DIR=/path/to/model cargo run --release   # use another model folder
```

> Always use `--release`. A debug build of candle is many times slower.

Example output (from a real run):

```
Loading local model from /home/rolf/.cache/huggingface/hub/models--HuggingFaceTB--SmolLM2-360M/snapshots/f8027fd0...
Loaded in 965.8ms

=== 1. Direct invoke ===
The three primary colors are red, blue, and yellow. These colors are the basis of all other colors.

=== 2. LLMChain (few-shot template) ===
Germany  -> Berlin       (1.3s)
Italy    -> Rome         (1.3s)
Canada   -> Ottawa       (1.4s)

=== 3. SequentialChain ===
Product: flowers
Name:    The Garden of Eden
Slogan:  The Garden of Eden is a place where you can find the best of everything.
```

---

## 2. Project layout

```
r_proj_091/
├── Cargo.toml          # dependencies
├── DOC.md              # this document
└── src/
    ├── main.rs         # demo: direct call, LLMChain, SequentialChain
    └── local_llm.rs    # LocalLlama: LangChain `LLM` implementation backed by candle
```

---

## 3. Architecture

```
┌──────────────────────────── your program (tokio runtime) ───────────────────────────┐
│                                                                                     │
│   prompt_args!{ "country" => "Italy" }                                              │
│              │                                                                      │
│              ▼                                                                      │
│   ┌──────────────────────┐   formats template    ┌──────────────────────────────┐   │
│   │ LLMChain / Sequential│ ────────────────────▶ │ LocalLlama  (impl LLM)       │   │
│   │ Chain  (langchain)   │ ◀──────────────────── │  generate(&[Message])        │   │
│   └──────────────────────┘   GenerateResult      │   └─ spawn_blocking(complete)│   │
│                                                  └──────────────┬───────────────┘   │
│                                                                 │                   │
│                                      ┌──────────────────────────▼────────────────┐  │
│                                      │ candle (CPU)                              │  │
│                                      │  tokenizer → Llama forward + KV cache →   │  │
│                                      │  LogitsProcessor (greedy/temperature) →   │  │
│                                      │  decode, stop at stop sequence / EOS      │  │
│                                      └──────────────────────────┬────────────────┘  │
│                                                                 │                   │
└─────────────────────────────────────────────────────────────────┼───────────────────┘
                                                                  ▼
                              ~/.cache/huggingface/hub/.../SmolLM2-360M (memory-mapped)
```

The flow of one call:

1. A chain fills its prompt template with the input variables and produces a list of `Message`s.
2. The chain calls `LLM::generate(&messages)` on `LocalLlama`.
3. `LocalLlama` joins the message texts into one prompt string and moves the CPU-heavy work to a
   blocking thread (`tokio::task::spawn_blocking`) so the async runtime is not stalled.
4. `complete()` tokenizes the prompt, runs the transformer token by token with a KV cache, and
   stops at a stop sequence, at the end-of-sequence token, or after `max_tokens`.
5. The text and token counts come back as a `GenerateResult`, and the chain returns the text
   (or stores it under its `output_key`).

---

## 4. The `LocalLlama` adapter (`src/local_llm.rs`)

### 4.1 `GenParams`: generation settings

```rust
pub struct GenParams {
    pub max_tokens: usize,          // upper bound of generated tokens
    pub temperature: Option<f64>,   // None = greedy (deterministic), Some(t) = sampling
    pub stop: Vec<String>,          // stop sequences
    pub seed: u64,                  // RNG seed for sampling
}
```

| Field         | Default     | Meaning                                                     |
|---------------|-------------|-------------------------------------------------------------|
| `max_tokens`  | `64`        | Hard limit for the answer length                            |
| `temperature` | `None`      | Greedy decoding: the same prompt always gives the same answer |
| `stop`        | `["\n"]`    | Generation ends at the first newline after some real output |
| `seed`        | `42`        | Only matters when `temperature` is set                      |

### 4.2 `LocalLlama`: the model handle

```rust
#[derive(Clone)]
pub struct LocalLlama {
    model: Arc<Llama>,        // weights, shared
    config: Arc<Config>,
    tokenizer: Arc<Tokenizer>,
    device: Device,           // Device::Cpu
    eos_token_id: u32,
    params: GenParams,        // per clone, so each chain can have its own settings
}
```

LangChain clones the LLM for every chain (`llm.clone()`). The heavy parts (weights, tokenizer)
sit behind `Arc`, so a clone is cheap and all chains share one copy of the model in memory.
Only `params` is copied, which lets each chain use its own settings.

### 4.3 Loading: `LocalLlama::load(dir)`

1. Reads `config.json` into candle's `LlamaConfig` and takes the end-of-sequence token id from it.
2. Loads `tokenizer.json` with the `tokenizers` crate.
3. Memory-maps `model.safetensors` (`VarBuilder::from_mmaped_safetensors`) as `F32` on the CPU.
   Memory-mapping makes loading fast (about 1 s) because the OS pages weights in on demand.
4. Builds the network with `Llama::load`.

`with_params(GenParams)` replaces the default generation settings.

### 4.4 Text generation: `complete(prompt)`

This is plain autoregressive decoding:

```
ids  = tokenize(prompt)
cache = new KV cache
input = ids, pos = 0
repeat up to max_tokens:
    logits = model.forward(input, pos, cache)   # logits of the last position only
    pos   += len(input)
    next   = sampler.sample(logits)             # argmax, or temperature sampling
    if next == EOS: stop
    generated.push(next); input = [next]        # with the KV cache only the new token is fed
    text = decode(generated)
    if text (after leading whitespace) contains a stop sequence: cut there, stop
return trim(text) without surrounding quotes, TokenUsage(prompt, generated)
```

Details:

* **KV cache:** the first step processes the whole prompt; every later step feeds only the
  newest token, so each step costs about the same no matter how long the text is.
* **Leading whitespace:** with the default stop sequence `"\n"`, a model that begins its
  answer with a newline would otherwise stop at once. The check therefore starts after the
  leading whitespace.
* **Quote stripping:** small models often answer `"Bike Shop"` instead of `Bike Shop`, so
  surrounding `"` characters are removed.
* **Token usage:** a `TokenUsage` (prompt, completion, total) is returned and shows up in
  `GenerateResult::tokens`.

### 4.5 The `LLM` trait implementation

| Method           | Behavior                                                                                   |
|------------------|--------------------------------------------------------------------------------------------|
| `generate`       | Joins all message contents with `\n`, runs `complete` on a blocking thread, returns `GenerateResult` |
| `invoke`         | Provided by the trait: wraps the prompt in one human message and calls `generate`          |
| `stream`         | Not implemented; returns `LLMError::OtherError`                                            |
| `generate_stream`| Provided by the trait: calls `generate` and emits the full result as one chunk             |
| `add_options`    | Maps LangChain `CallOptions` onto `GenParams` (see below)                                  |

Message *roles* are ignored on purpose. SmolLM2-360M is a base model without a chat template,
so labels like `HumanMessage:` would only confuse it. The prompt is the bare text.

Errors from candle or the tokenizer are converted to `LLMError::OtherError(String)`.

### 4.6 How chain options reach the model

`LLMChainBuilder::options(ChainCallOptions)` is converted to `CallOptions` and passed to
`LLM::add_options` **when the chain is built**. `LocalLlama` maps them like this:

| `ChainCallOptions` / `CallOptions` | `GenParams` effect                          |
|------------------------------------|---------------------------------------------|
| `with_max_tokens(n)`               | `max_tokens = n`                            |
| `with_temperature(t)`              | `t > 0` → sampling with `t`; `t <= 0` → greedy |
| `with_stop_words(vec)`             | replaces the stop sequences                 |
| `with_seed(s)`                     | `seed = s`                                  |

Because each chain holds its own clone of the LLM, these options apply to that chain only.

---

## 5. The demo program (`src/main.rs`)

### Demo 1: direct call

```rust
let answer = llm.invoke("The three primary colors are").await?;
```

The base model simply continues the sentence until the first newline.

### Demo 2: `LLMChain` with a few-shot template

```rust
let capital_prompt = HumanMessagePromptTemplate::new(template_fstring!(
    "Country: France\nCapital: Paris\n\nCountry: Japan\nCapital: Tokyo\n\nCountry: {country}\nCapital:",
    "country"
));
let capital_chain = LLMChainBuilder::new()
    .prompt(capital_prompt)
    .llm(llm.clone())
    .options(ChainCallOptions::new().with_max_tokens(10))
    .build()?;

let out = capital_chain.invoke(prompt_args! { "country" => "Italy" }).await?;  // "Rome"
```

* `template_fstring!` declares a template with `{variable}` placeholders and lists the variables.
* `prompt_args!` supplies the values.
* `invoke` returns the generated text as a `String`.

### Demo 3: `SequentialChain`

```rust
let name_chain   = LLMChainBuilder::new() /* ... {product} ... */ .output_key("name")  .build()?;
let slogan_chain = LLMChainBuilder::new() /* ... {name}    ... */ .output_key("slogan").build()?;

let shop_chain = sequential_chain!(name_chain, slogan_chain);
let out = shop_chain.execute(prompt_args! { "product" => "flowers" }).await?;
println!("{}", out["name"].as_str().unwrap_or_default());
```

* `output_key("name")` stores the first chain's result under `name`, and the second chain's
  template uses `{name}`. That is how data flows from one chain to the next.
* `execute` returns a `HashMap<String, serde_json::Value>` with all outputs. Values are JSON, so use
  `.as_str()` to print them without quotes.

---

## 6. Prompting a base model

SmolLM2-360M is a **base** (pre-trained, not instruction-tuned) model. It does not follow
instructions such as "Give me a slogan for …". It only continues text. What works:

* **Few-shot patterns:** show 2–3 examples in a fixed format and end the prompt where the answer
  should start (`Capital:`). The model copies the pattern.
* **Stop at the line end:** the default stop sequence `"\n"` ends generation once the pattern's
  answer line is complete. Otherwise the model would keep inventing more examples.
* **Short outputs:** limit `max_tokens` per chain.
* **Greedy decoding** gives reproducible output. For more varied text (names, slogans), set a
  temperature, e.g. `ChainCallOptions::new().with_temperature(0.7)`.

Expect the limits of a 360M model: facts like capitals work well, while creative tasks are hit or
miss. For "bicycles" the model repeated "Bike Shop" as the slogan.

---

## 7. Configuration

| Setting               | How                                               | Default                               |
|-----------------------|---------------------------------------------------|---------------------------------------|
| Model folder          | env var `LOCAL_MODEL_DIR`                          | SmolLM2-360M snapshot in the HF cache  |
| Product for demo 3    | first command-line argument                        | `bicycles`                            |
| Generation (global)   | `LocalLlama::load(..)?.with_params(GenParams{..})` | see [4.1](#41-genparams-generation-settings) |
| Generation (per chain)| `LLMChainBuilder::options(ChainCallOptions..)`     | –                                     |

---

## 8. Dependencies

| Crate                 | Version | Purpose                                                      |
|-----------------------|---------|--------------------------------------------------------------|
| `langchain-rust`      | 8.0.0   | Chains, prompt templates, the `LLM` trait                    |
| `candle-core`         | 0.11    | Tensors and CPU compute                                      |
| `candle-nn`           | 0.11    | `VarBuilder` for loading weights                             |
| `candle-transformers` | 0.11    | Llama model implementation and `LogitsProcessor` (sampling)  |
| `tokenizers`          | 0.23    | Hugging Face tokenizer (`tokenizer.json`)                    |
| `tokio`               | 1.x     | Async runtime; `spawn_blocking` for inference                |
| `async-trait`         | 0.1     | Async methods in the `LLM` trait                             |
| `futures`             | 0.3     | `Stream` type in the `stream` signature                      |
| `serde`, `serde_json` | 1.x     | Reading `config.json`                                        |
| `anyhow`              | 1.x     | Error handling in the adapter and `main`                     |
| `openssl` (vendored)  | 0.10    | Builds OpenSSL from source for `langchain-rust`'s HTTP stack, so no system OpenSSL is needed |

---

## 9. Performance

Measured on this machine (WSL2, CPU only, release build):

| Step                         | Time        |
|------------------------------|-------------|
| Load model (memory-mapped)   | ~1 s        |
| Short answer (≈ 2–5 tokens)  | ~1.3 s      |
| Whole demo                   | ~14 s       |

Ways to make it faster:

* Load the weights as `DType::BF16` or `F16` instead of `F32` (both the `VarBuilder` and the
  `Cache` dtype). This halves memory use; speed on CPU depends on the hardware.
* Use a GPU: enable candle's `cuda` (NVIDIA) or `metal` (Apple) feature and use
  `Device::new_cuda(0)?` instead of `Device::Cpu`.
* Use a quantized GGUF model with `candle_transformers::models::quantized_llama`.

---

## 10. Using another model

`LocalLlama` works with folders that hold a **Llama-architecture** model
(`"architectures": ["LlamaForCausalLM"]` in `config.json`) with these files:

* `config.json`
* `tokenizer.json`
* a single `model.safetensors`

Point `LOCAL_MODEL_DIR` at the folder. Only SmolLM2-360M has been tested.

* **Sharded weights** (`model-00001-of-0000N.safetensors`): pass all shard paths to
  `VarBuilder::from_mmaped_safetensors`.
* **Instruction/chat models** (e.g. `SmolLM2-360M-Instruct`): they work better with their chat
  template. Format the messages in `generate` with the template (for SmolLM2:
  `<|im_start|>user\n…<|im_end|>\n<|im_start|>assistant\n`) and stop at `<|im_end|>`.
* **Other architectures** (GPT-2, Mistral, Phi, Qwen, …): candle has implementations in
  `candle_transformers::models::*`. Swap the model type in `LocalLlama`; the `LLM` trait code
  stays the same.

The fine-tuned GPT-2 model in `../r_proj_069/finetuned-model` is **not** a Llama model and would
need the GPT-2 variant.

---

## 11. Limitations

* **No streaming:** `stream()` returns an error. `generate_stream()` works but delivers the whole
  answer as one chunk.
* **No tool calling:** the model cannot produce structured tool calls, so it cannot drive
  `OpenAiToolAgentBuilder` agents like the Claude example in `../r_proj_090`.
* **Message roles are ignored:** system/human/AI messages are joined as plain text.
* **CPU only, `F32`:** simple and portable, but not the fastest option.
* **One request at a time per call:** concurrent calls each run their own decoding loop on a
  blocking thread; there is no batching.
* **Small base model:** good for patterns and short facts, weak at open-ended or creative tasks.

---

## 12. Extending the project

### Real streaming

Run `complete` on a blocking thread that sends each decoded text piece through a
`tokio::sync::mpsc` channel, and return the receiver wrapped as a `Stream` of `StreamData` from
`stream()`.

### Conversation memory

Chat memory needs an instruction model. Use `SmolLM2-360M-Instruct` with its chat template
(see [10](#10-using-another-model)), then use `ConversationalChainBuilder` with `SimpleMemory`.

### Retrieval (RAG)

Combine `LocalLlama` with a local embedding model and a vector store from `langchain-rust` to
answer questions about your own documents fully offline.

### Ollama instead of candle

If you install Ollama, `langchain-rust` can talk to it directly (feature `ollama`,
`langchain_rust::llm::ollama::client::Ollama`). That gives easy access to larger, chat-tuned
models, at the cost of running a separate server.

---

## 13. Troubleshooting

| Problem                                         | Cause / fix                                                          |
|-------------------------------------------------|----------------------------------------------------------------------|
| `reading ".../config.json"` error               | Wrong `LOCAL_MODEL_DIR`, or the snapshot hash differs; check the path |
| `tokenizer: ...` error                          | `tokenizer.json` missing in the model folder                         |
| `cannot find tensor ...`                        | Not a Llama model, or weights are sharded (see [10](#10-using-another-model)) |
| Very slow                                       | Running a debug build; use `cargo run --release`                     |
| Empty answer                                    | The model emitted EOS or a stop sequence right away; adjust the prompt or stop words |
| Model rambles or invents new examples           | Keep the `"\n"` stop sequence and lower `max_tokens`                 |
| Output printed with quotes (`"Rome"`)           | You printed a `serde_json::Value`; use `.as_str()`                   |
| Same answer on every run                        | Greedy decoding is deterministic; set a temperature                  |
