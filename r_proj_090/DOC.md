# r_proj_090 — An LLM Agent with LangChain for Rust

This is a small Rust program that shows how to build a **tool-using LLM agent** with
[`langchain-rust`](https://crates.io/crates/langchain-rust), the community Rust port of
LangChain. The agent gets a question in plain language. It decides which tools to call and
in what order, reads what they return, and writes a final answer. It also remembers earlier
turns of the conversation.

The LLM behind the agent is **Claude Opus 5.5** (`claude-opus-5-5`), called through the
model's built-in tool calling.

---

## Contents

1. [Quick start](#1-quick-start)
2. [Project layout](#2-project-layout)
3. [Dependencies](#3-dependencies)
4. [How the agent works](#4-how-the-agent-works)
5. [Code walkthrough](#5-code-walkthrough)
6. [The tools](#6-the-tools)
7. [Configuration](#7-configuration)
8. [Extending the project](#8-extending-the-project)
9. [Using a different LLM](#9-using-a-different-llm)
10. [Testing](#10-testing)
11. [Troubleshooting](#11-troubleshooting)
12. [Limitations](#12-limitations)
13. [Further reading](#13-further-reading)

---

## 1. Quick start

### Prerequisites

| Requirement | Notes |
|---|---|
| Rust toolchain | Edition 2024, so Rust 1.85 or newer. Developed with cargo 1.99. |
| C compiler, `make`, `perl` | Needed once, to build the bundled OpenSSL (see [§3](#3-dependencies)). |
| Anthropic API key | Create one at <https://console.anthropic.com>. |
| Linux or macOS | The `current_time` tool runs the `date` command. |

### Build and run

```bash
export ANTHROPIC_API_KEY=sk-ant-...

cargo run                                   # runs the built-in demo question
cargo run -- "What is (3.5 + 1.5) * 12?"    # asks your own question
cargo run --release -- "How many words are in 'hello big world'?"
```

The first build takes a few minutes because it compiles OpenSSL and many dependencies.
Later builds are fast.

### Example output

The exact wording depends on the model, but a run looks like this:

```text
User: What time is it? Also: how many words are in 'the quick brown fox jumps over the lazy dog', and what is that number times (17.5 + 4.5)?

  [tool] current_time()
  [tool] word_count("the quick brown fox jumps over the lazy dog")
  [tool] calculator(9 * (17.5 + 4.5))

Agent: It is currently Thu Dec  3 14:05:12 CET 2026. The sentence has 9 words, and 9 × 22 = 198.

User: Divide the last result by 3.

  [tool] calculator(198 / 3)

Agent: 198 divided by 3 is 66.
```

Each line starting with `[tool]` comes from inside a tool, so you can see what the agent
decided to do. The second question only makes sense because the agent remembers the first
one (see [Memory](#memory)).

---

## 2. Project layout

```text
r_proj_090/
├── Cargo.toml      # package manifest and dependencies
├── Cargo.lock      # pinned dependency versions
├── DOC.md          # this document
└── src/
    └── main.rs     # the whole program: tools, agent setup, and the main loop
```

`src/main.rs` is split into four sections:

| Section | What it holds |
|---|---|
| Module doc comment | A short summary and how to run the program |
| *Tool 1* | The `Calculator` struct, its `Tool` implementation, and a small expression parser (`eval`, `expr`, `term`, `factor`) |
| *Tool 2 + 3* | `build_tools()`, which creates `current_time` and `word_count` from closures and returns all three tools |
| *The agent* | `main()`: creates the LLM, the agent and the executor, then runs two conversation turns |
| `tests` module | Unit tests for the expression parser |

---

## 3. Dependencies

From `Cargo.toml`:

| Crate | Version | Why it is needed |
|---|---|---|
| `langchain-rust` | 8.0.0 | LLM clients, agents, the executor, memory and tool types |
| `tokio` | 1.x, `full` features | The async runtime (`#[tokio::main]`) |
| `async-trait` | 0.1 | Lets the `Tool` trait have an `async fn run` |
| `serde_json` | 1.x | Tool argument schemas and values (`json!`, `Value`) |
| `openssl` | 0.10, `vendored` feature | Builds OpenSSL from source (explained below) |

### Why `openssl` with `vendored`?

`langchain-rust` always uses `reqwest` with `native-tls`, and on Linux that needs the
OpenSSL development headers. If the headers are missing, the build fails in
`openssl-sys`. The `vendored` feature compiles OpenSSL from source, so no system package
is needed.

If you'd rather use your system's OpenSSL, install the headers and remove the dependency:

```bash
sudo apt install libssl-dev pkg-config     # Debian / Ubuntu / WSL
cargo remove openssl
```

---

## 4. How the agent works

An *agent* is an LLM run in a loop. On each step the model either asks for a tool to be
called or gives its final answer. The `AgentExecutor` runs that loop:

```text
            ┌───────────────────────────────────────────────┐
            │                 AgentExecutor                 │
 question ─►│                                               │
            │  ┌───────────┐  tool call   ┌──────────────┐  │
            │  │   Agent   │─────────────►│    Tools     │  │
            │  │ (LLM chain│              │ calculator   │  │
            │  │ + prompt) │◄─────────────│ current_time │  │
            │  └─────┬─────┘  observation │ word_count   │  │
            │        │                    └──────────────┘  │
            │        │ final answer                         │
            └────────┼──────────────────────────────────────┘
                     ▼                    ▲
                  answer                  │ chat history
                                     SimpleMemory
```

1. The executor adds the chat history from memory to the user's question and passes it to
   the agent.
2. The agent sends the prompt and the JSON schema of every tool to Claude.
3. Claude replies with either:
   - **one or more tool calls** (a tool name and JSON arguments). The executor runs those
     tools and gives the results back to the agent, then the loop goes on; or
   - **a final answer**. The loop stops.
4. The question and answer are saved to memory for the next turn.
5. The loop stops early with an error after `max_iterations` steps (8 here), so a confused
   model can't loop forever.

Because Claude calls tools natively, the arguments arrive as structured JSON that matches
each tool's schema. Nothing has to be parsed out of free text, unlike older ReAct-style
agents.

---

## 5. Code walkthrough

### 5.1 The LLM

```rust
let llm = Claude::default()
    .with_api_key(api_key)
    .with_model(ClaudeModel::ClaudeOpus5_5)
    .with_options(CallOptions::new().with_thinking(
        ThinkingConfig::enabled().with_effort(ThinkingEffort::Medium),
    ));
```

- `Claude` is the Anthropic Messages API client in `langchain-rust`.
- The API key is read from `ANTHROPIC_API_KEY`, or from `CLAUDE_API_KEY` if that is unset.
  If neither is set, the program stops with `set ANTHROPIC_API_KEY`.
- Claude Opus 5.5 always uses *adaptive thinking*: it decides for itself how much to reason
  before answering. **Effort** (`Low`, `Medium`, `High`, `XHigh`, `Max`) controls how much
  thinking and how many tokens it spends. `Medium` is the model's default, and it is set
  explicitly here so it's easy to find and change.

### 5.2 The agent

```rust
let agent = OpenAiToolAgentBuilder::new()
    .tools(&build_tools())
    .prefix("You are a helpful assistant. Use the tools for arithmetic, time and counting; never guess.")
    .options(ChainCallOptions::new().with_max_tokens(16_000))
    .build(llm)
    .expect("build agent");
```

- **`OpenAiToolAgentBuilder`** creates an agent that uses the model's built-in tool calling.
  The name is historical: it works with any LLM in `langchain-rust` that supports tool
  calling, Claude included.
- **`.tools(...)`** registers the tools. Each tool's name, description and JSON schema are
  sent to the model.
- **`.prefix(...)`** is the system instruction. It tells the model to use tools instead of
  guessing.
- **`.options(... with_max_tokens(16_000))`** raises the builder's default limit of 1000
  output tokens. Thinking counts toward this limit, so 1000 is too low for a model that
  reasons before it answers.

### 5.3 The executor

```rust
let executor = AgentExecutor::from_agent(agent)
    .with_memory(SimpleMemory::new().into())
    .with_max_iterations(8);
```

- **`AgentExecutor`** runs the loop described in [§4](#4-how-the-agent-works).
- **`with_max_iterations(8)`** sets the most LLM-and-tool steps one question may take.

#### Memory

`SimpleMemory` keeps the conversation in RAM for as long as the program runs. That is why
the follow-up *"Divide the last result by 3."* works. Memory is **not** saved anywhere and
is gone when the program exits. `langchain-rust` also has persistent memory backends (for
example Redis or MongoDB, behind crate features). See the crate's `examples/` folder.

### 5.4 Running a turn

```rust
match executor.invoke(prompt_args! { "input" => question }).await {
    Ok(answer) => println!("\nAgent: {answer}"),
    Err(e)     => eprintln!("Agent error: {e:?}"),
}
```

- `prompt_args!` builds the input map. The agent's prompt expects the key `"input"`.
- `invoke` returns the final answer as a `String`. If you also want the steps in between
  (each tool call and its result), use `executor.execute(...)` with
  `.with_return_intermediate_steps(true)`.
- Errors such as network failures, API errors or hitting the iteration limit are printed.
  They don't make the program panic.

`main()` runs two turns: your question (or the built-in demo question), then the fixed
follow-up that tests memory.

---

## 6. The tools

The program shows three different ways to define a tool.

### 6.1 `calculator`: implementing the `Tool` trait

Use this approach when a tool needs its own state or more logic than fits in a closure.

```rust
struct Calculator;

#[async_trait]
impl Tool for Calculator {
    fn name(&self) -> String { "calculator".into() }
    fn description(&self) -> String { "Evaluates an arithmetic expression ...".into() }
    fn parameters(&self) -> Value { json!({ /* JSON schema */ }) }
    async fn run(&self, input: Value) -> Result<String, Box<dyn Error>> { ... }
}
```

| Item | Value |
|---|---|
| Input | `{"expression": "<string>"}`. A bare JSON string is also accepted. |
| Output | The result as text, for example `"198"` |
| Supports | Decimal numbers, `+ - * /`, parentheses, unary minus |
| Errors | Malformed expressions return an error message, which the agent sees and can react to |

The parsing is done by a small *recursive-descent parser*. Each function handles one level
of operator precedence:

```text
expr   := term   (('+' | '-') term)*
term   := factor (('*' | '/') factor)*
factor := '-' factor | '(' expr ')' | number
```

Spaces are removed before parsing. Numbers are `f64`, so dividing by zero gives `inf`
instead of an error.

### 6.2 `current_time`: `FunctionTool::new`

Use this approach to turn an async closure with a typed or JSON input into a tool, without
writing a struct.

```rust
FunctionTool::new(
    "current_time",
    "Returns the current local date and time.",
    json!({ "type": "object", "properties": {} }),   // takes no arguments
    |_input: Value| async move { /* runs `date` */ },
)
```

It runs the system `date` command and returns what it prints. The closure returns
`Result<_, String>`, and the error type only needs to implement `Display`.

### 6.3 `word_count`: `FunctionTool::text`

Use this approach for a tool that takes **one string**. The schema is generated for you.

```rust
FunctionTool::text("word_count", "Counts the words in a text.",
    |text: String| async move { Ok::<_, String>(text.split_whitespace().count()) })
```

### Writing good tool descriptions

The model chooses tools **only** from their name, description and schema. Keep them:

- **specific**: say what the tool does and what input it expects, with an example;
- **distinct**: two tools with similar descriptions confuse the model;
- **honest about limits**: for example, "no exponents" or "integers only".

---

## 7. Configuration

Everything is set in code in `main()`. This table shows where:

| Setting | Where | Current value |
|---|---|---|
| API key | env `ANTHROPIC_API_KEY` (or `CLAUDE_API_KEY`) | — |
| Model | `.with_model(...)` | `ClaudeModel::ClaudeOpus5_5` |
| Effort | `ThinkingConfig::enabled().with_effort(...)` | `ThinkingEffort::Medium` |
| Max output tokens per LLM call | `ChainCallOptions::new().with_max_tokens(...)` | 16 000 |
| Max agent steps per question | `.with_max_iterations(...)` | 8 |
| System instruction | `.prefix(...)` | "You are a helpful assistant. ..." |
| Question | command-line arguments | demo question if none are given |

**Choosing effort.** `Low` is cheaper and faster and is usually enough for simple tool
routing like this. Use `High` or `XHigh` for questions that need multi-step planning.

**Note on sampling options.** Don't set `temperature`, `top_p` or `top_k` on Claude Opus 5.5.
The API rejects them on this model.

---

## 8. Extending the project

### Adding a tool

1. Write the tool, using any of the three approaches in [§6](#6-the-tools). For example,
   a tool that reads files:

   ```rust
   let read_file = FunctionTool::text(
       "read_file",
       "Returns the contents of a UTF-8 text file. Input: a relative path.",
       |path: String| async move {
           std::fs::read_to_string(&path).map_err(|e| e.to_string())
       },
   );
   ```

2. Add it to the vector returned by `build_tools()`:

   ```rust
   vec![Arc::new(Calculator), Arc::new(current_time), Arc::new(word_count), Arc::new(read_file)]
   ```

3. If needed, mention it in the `.prefix(...)` instruction.

> **Safety:** a tool can do anything your program can do. Check its input (paths, commands,
> URLs) before giving an LLM access to the filesystem, a shell or the network.
> `langchain-rust` has a ready-made `CommandExecutor` tool that runs shell commands. Use it
> only in a sandbox.

### Ready-made tools

`langchain-rust` also has built-in tools, some behind crate features, for example web
search (SerpAPI, DuckDuckGo), Wikipedia, Wolfram Alpha and shell commands. See
`langchain_rust::tools` and the crate's `examples/`.

### An interactive chat loop

To keep talking to the agent instead of running two fixed turns, replace the end of `main()`
with a loop that reads from stdin:

```rust
use std::io::{self, BufRead, Write};

let stdin = io::stdin();
loop {
    print!("You: ");
    io::stdout().flush().unwrap();
    let mut line = String::new();
    if stdin.lock().read_line(&mut line).unwrap() == 0 { break; }   // Ctrl-D quits
    let line = line.trim();
    if line.is_empty() { continue; }
    match executor.invoke(prompt_args! { "input" => line }).await {
        Ok(answer) => println!("Agent: {answer}\n"),
        Err(e) => eprintln!("Agent error: {e:?}\n"),
    }
}
```

### Streaming output

`ChainCallOptions::with_streaming_func(...)` takes a callback that receives the answer as it
is generated. The crate's `examples/streaming_agent.rs` shows a complete version.

---

## 9. Using a different LLM

The agent and tools work with any LLM type, so only the `llm` line changes.

**OpenAI** (reads `OPENAI_API_KEY`):

```rust
use langchain_rust::llm::openai::OpenAI;
let llm = OpenAI::default().with_model("gpt-4o");
```

**Local Ollama server** (through its OpenAI-compatible API; no API key or internet needed):

```rust
use langchain_rust::llm::{openai::OpenAI, OpenAIConfig};
let llm = OpenAI::default()
    .with_config(
        OpenAIConfig::default()
            .with_api_base("http://localhost:11434/v1")
            .with_api_key("ollama"),
    )
    .with_model("qwen3:14b");      // pick a model that supports tool calling
```

If you switch, remove the `ThinkingConfig` call or adjust it for the new provider.

For a model **without** built-in tool calling, use `ReActAgentBuilder` instead of
`OpenAiToolAgentBuilder`. The model then picks tools by writing `Action:` /
`Action Input:` lines, and the agent parses them out of the text. See the crate's
`examples/react_agent.rs`.

---

## 10. Testing

```bash
cargo test
```

The unit tests cover the calculator's parser: operator precedence, parentheses, unary minus,
division, and rejecting malformed input. They need **no** API key or network access.

Testing the agent itself means calling the real API, which costs money and gives answers
that vary from run to run. To test it end to end:

1. Run `cargo run` with a valid key.
2. Check that each expected `[tool] ...` line appears and that the final numbers are right
   (the demo question should give 9 words, 198, and then 66 after dividing by 3).

To unit-test tools without the LLM, call them directly:

```rust
let out = Calculator.call(r#"{"expression": "2 * (3 + 4)"}"#).await.unwrap();
assert_eq!(out, "14");
```

---

## 11. Troubleshooting

| Symptom | Cause and fix |
|---|---|
| `failed to run custom build command for openssl-sys` | No OpenSSL headers, and the `vendored` feature was removed. Put it back, or `sudo apt install libssl-dev pkg-config`. |
| Vendored OpenSSL fails to build | Install a C compiler, `make` and `perl` (`sudo apt install build-essential perl`). |
| Panic: `set ANTHROPIC_API_KEY` | Export `ANTHROPIC_API_KEY` (or `CLAUDE_API_KEY`) before running. |
| `Agent error: ... 401` / `authentication_error` | The key is wrong, expired, or from another account. Only API keys work here. Browser sign-ins such as `ant auth login` or Claude Code's `/login` are not used by this crate. |
| `Agent error: ... 400` mentioning `temperature` / `top_p` | Sampling options were added. Claude Opus 5.5 rejects them, so remove them. |
| `Agent error: ... 429` / rate limit | Too many requests or tokens per minute. Wait and try again, or lower the effort. |
| `Agent error: ... max iterations` | The agent needed more than 8 steps. Raise `with_max_iterations`, make the question simpler, or improve the tool descriptions. |
| Answer is cut off mid-sentence | `max_tokens` is too low for thinking plus the answer. Raise it in `ChainCallOptions`. |
| Agent guesses instead of calling a tool | Make the tool description and the `.prefix(...)` more explicit about when to use the tool. |
| `current_time` fails on Windows | It runs the Unix `date` command. Replace it with `chrono::Local::now()` (add the `chrono` crate). |

---

## 12. Limitations

- **Memory is lost when the program exits.** `SimpleMemory` keeps everything in RAM, and
  long conversations keep growing the prompt.
- **The calculator is basic.** It has no exponents, functions (`sqrt`, `sin`) or variables.
  Dividing by zero gives `inf`.
- **The tools run in your process with your permissions.** Treat what the model sends as
  untrusted input.
- **Costs.** Every agent step is a paid API call, and thinking tokens are billed as output
  tokens.
- **Third-party crate.** `langchain-rust` is a community project and not affiliated with
  LangChain Inc. Its API changes between major versions. This project is pinned to 8.0.0.

---

## 13. Further reading

- `langchain-rust` on crates.io: <https://crates.io/crates/langchain-rust>
- API docs: <https://docs.rs/langchain-rust>
- The crate's examples, after any build, are in
  `~/.cargo/registry/src/*/langchain-rust-8.0.0/examples/`. The most relevant ones are
  `function_tool.rs`, `react_agent.rs`, `streaming_agent.rs` and `llm_anthropic_claude.rs`.
- Anthropic API documentation: <https://docs.anthropic.com>
- LangChain concepts (Python, but the ideas are the same): <https://python.langchain.com>
