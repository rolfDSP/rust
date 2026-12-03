# LangChain – Feature Overview

LangChain is an open-source framework for building applications on top of
large language models (LLMs). It provides standard interfaces and ready-made
building blocks so that models, data sources, tools and memory can be combined
into chatbots, RAG systems and agents without writing all the glue code by hand.

The reference implementations are **Python** (`langchain`) and
**JavaScript/TypeScript** (`langchainjs`). For Rust there is the community crate
**`langchain-rust`**, which ports a large part of the concepts (see the last
section).

---

## 1. Model Integrations

- **Chat models and LLMs** behind one common interface: Anthropic (Claude),
  OpenAI, Google Gemini, Mistral, Cohere, AWS Bedrock, Azure, and local models
  via Ollama, llama.cpp, Hugging Face and others.
- Switching providers usually means changing only the model object, not the
  application logic.
- Common features across providers: streaming, async calls, batching,
  retries/fallbacks, token usage reporting, and multimodal input (images, etc.)
  where the model supports it.
- **Structured output**: ask the model to return data matching a schema
  (e.g. a Pydantic model or JSON Schema) instead of free text.
- **Tool calling**: bind functions/tools to a model so it can request their
  execution with typed arguments.

## 2. Prompts

- **Prompt templates** with variables (`PromptTemplate`, `ChatPromptTemplate`).
- Message-based templates (system / human / AI messages, placeholders for chat
  history).
- **Few-shot prompting** with example selectors (e.g. pick the most similar
  examples for the current input).
- Prompts can be versioned and shared via LangSmith's prompt hub.

## 3. Output Parsers

Turn raw model text into usable data:

- String, JSON, XML, CSV/list parsers
- Pydantic / schema-based parsers
- Auto-fixing and retry parsers that ask the model to correct malformed output

## 4. LCEL – LangChain Expression Language / Runnables

- Every component (prompt, model, parser, retriever, …) is a **Runnable** with
  the same interface: `invoke`, `batch`, `stream` and their async variants.
- Components are composed with the pipe operator:
  `chain = prompt | model | parser`
- Built-in support for parallel branches, routing/branching, fallbacks,
  retries, and passing extra values through a chain.
- Streaming and async work automatically through the whole chain.

## 5. Retrieval-Augmented Generation (RAG)

LangChain covers the full RAG pipeline:

| Step | Components |
|------|------------|
| Load data | **Document loaders** for PDFs, web pages, Markdown, CSV, Notion, Google Drive, databases, Git repos, and hundreds more |
| Split | **Text splitters** (recursive character, token-based, Markdown/HTML/code-aware, semantic) |
| Embed | **Embedding models** (OpenAI, Cohere, Hugging Face, Ollama, …) |
| Store | **Vector stores** (FAISS, Chroma, Qdrant, Pinecone, Weaviate, pgvector, Milvus, Elasticsearch, …) |
| Retrieve | **Retrievers**: similarity / MMR search, multi-query, parent-document, self-query, contextual compression, ensemble/hybrid (BM25 + vector), re-ranking |

Indexing helpers avoid re-embedding unchanged documents.

## 6. Tools and Toolkits

- Simple way to turn any function into a tool (`@tool` decorator / `StructuredTool`).
- Many prebuilt integrations: web search (Tavily, DuckDuckGo, SerpAPI…),
  Wikipedia, Python/shell execution, SQL databases, file system, APIs, browsers.
- **Toolkits** bundle related tools (e.g. SQL toolkit, GitHub toolkit).
- Support for **MCP** (Model Context Protocol) tools via adapters.

## 7. Agents

- Agents let the LLM decide which tools to call, in what order, until a task is
  done (the ReAct / tool-calling loop).
- Modern LangChain provides a high-level `create_agent` style API built on
  **LangGraph**, with middleware for things such as summarisation of long
  histories, human approval of tool calls, and guardrails.
- Older APIs (`AgentExecutor`, ReAct agents, OpenAI-functions agents) are
  considered legacy.

## 8. Memory and Conversation State

- Keep chat history between turns (in-memory, Redis, Postgres, SQLite, etc.).
- Strategies such as windowed history, trimming by token count, and summarising
  older messages.
- In LangGraph, state is persisted with **checkpointers**, enabling long-running
  conversations, resuming, and "time-travel" debugging.
- Long-term memory stores for facts that should survive across sessions.

## 9. LangGraph – Stateful Workflows and Multi-Agent Systems

A companion library for more control than simple chains:

- Applications are modelled as **graphs** of nodes (steps) and edges
  (transitions), including cycles/loops.
- Explicit shared state, conditional routing, parallel execution.
- **Human-in-the-loop**: pause, inspect, edit and resume execution.
- Durable execution with persistence and fault tolerance.
- Patterns for multi-agent systems (supervisor, hierarchical, swarm).
- Token-level and step-level streaming.

## 10. Observability, Evaluation and Deployment

- **LangSmith**: tracing of every chain/agent step, debugging, datasets,
  automated and LLM-as-judge evaluations, prompt management, monitoring of
  latency, cost and errors. Works with or without LangChain.
- **Callbacks** for custom logging, metrics and streaming handlers.
- **Caching** of model responses (in-memory, SQLite, Redis, semantic cache) to
  save cost and time.
- **Deployment**: LangGraph Platform / LangServe-style APIs to expose chains and
  agents as REST services.

## 11. Package Structure (Python)

| Package | Purpose |
|---------|---------|
| `langchain-core` | Base abstractions (Runnables, messages, prompts, interfaces) |
| `langchain` | Chains, agents, high-level APIs |
| `langchain-<provider>` | Official integrations, e.g. `langchain-anthropic`, `langchain-openai`, `langchain-ollama` |
| `langchain-community` | Community-maintained integrations |
| `langgraph` | Stateful, graph-based agent orchestration |
| `langsmith` | Tracing and evaluation SDK |

---

## 12. LangChain in Rust: `langchain-rust`

[`langchain-rust`](https://crates.io/crates/langchain-rust) is a community
crate (not maintained by LangChain Inc.) that brings the main concepts to Rust.
Its feature set is smaller than the Python version, but it covers:

- **LLMs**: OpenAI and Azure OpenAI, Anthropic Claude, Ollama (local models,
  e.g. Llama), Mistral, and others; Qwen/DeepSeek through OpenAI-compatible APIs.
- **Embeddings**: OpenAI, Azure, Ollama, local FastEmbed, Mistral.
- **Vector stores**: OpenSearch, Postgres (pgvector), Qdrant, SQLite (sqlite-vss /
  sqlite-vec), SurrealDB.
- **Chains**: LLM chain, conversational chain, conversational retriever chain,
  sequential chain, Q&A chain, SQL chain.
- **Agents**: chat / tool-calling agents with an executor.
- **Tools**: web search (SerpAPI, DuckDuckGo), Wolfram Alpha, command line,
  text-to-speech, and custom tools via the `Tool` trait.
- **Document loaders**: PDF, HTML, CSV, Pandoc, Git commits, source code.
- **Text splitters** and **semantic routing**.
- **Prompt templates** with the `message_formatter!`, `fmt_message!` and
  `fmt_template!` macros.
- Async throughout (built on `tokio`), with streaming support.

Optional backends are enabled with Cargo features, e.g.:

```toml
[dependencies]
langchain-rust = { version = "4", features = ["ollama"] }
tokio = { version = "1", features = ["full"] }
```

Minimal example (local model via Ollama):

```rust
use langchain_rust::{
    chain::{Chain, LLMChainBuilder},
    fmt_message, fmt_template, message_formatter,
    llm::ollama::client::Ollama,
    prompt::HumanMessagePromptTemplate,
    prompt_args, schemas::messages::Message, template_fstring,
};

#[tokio::main]
async fn main() {
    let llm = Ollama::default().with_model("llama3.2");

    let prompt = message_formatter![
        fmt_message!(Message::new_system_message("You are a helpful assistant.")),
        fmt_template!(HumanMessagePromptTemplate::new(template_fstring!(
            "{input}", "input"
        )))
    ];

    let chain = LLMChainBuilder::new()
        .prompt(prompt)
        .llm(llm)
        .build()
        .unwrap();

    let answer = chain
        .invoke(prompt_args! { "input" => "What is LangChain?" })
        .await
        .unwrap();

    println!("{answer}");
}
```

> Note: crate APIs change between versions; check the
> [crate docs](https://docs.rs/langchain-rust) for the version you use.

---

## Further Reading

- LangChain docs: <https://docs.langchain.com>
- LangGraph: <https://github.com/langchain-ai/langgraph>
- LangSmith: <https://smith.langchain.com>
- langchain-rust: <https://github.com/Abraxas-365/langchain-rust>
