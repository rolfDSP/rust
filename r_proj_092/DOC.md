# r_proj_092 — Weather agent with LangChain for Rust and a local LLM

You enter a city. The agent gets live forecast data from the web and a **local** LLM writes a
short, precise forecast for **today and the next two days**.

```
City> Stuttgart

Thursday 2026-12-03: fog, -1–5 °C, rain 0.0 mm (3 %), wind up to 4 km/h
Friday 2026-12-04: overcast, 0–4 °C, rain 0.0 mm (0 %), wind up to 5 km/h
Saturday 2026-12-05: overcast, -1–3 °C, rain 0.0 mm (0 %), wind up to 7 km/h
Frost at night – a warm jacket is a good idea.
```

(Illustrative: the exact wording depends on the model.)

## Architecture

```
 you ──city──▶ AgentExecutor (langchain-rust)
                  │
                  ├─▶ OpenAiToolAgent ──▶ Ollama (local LLM, e.g. qwen2.5:3b)
                  │        ▲                  │ "call weather_forecast{city}"
                  │        └──── observation ─┘
                  │
                  └─▶ Tool `weather_forecast` (src/weather_tool.rs)
                           ├─ Open-Meteo Geocoding API: city → lat/lon (prefers matches in Germany)
                           └─ Open-Meteo Forecast API:  3 daily values (DWD ICON models for Germany)
```

* The **LLM runs locally** in Ollama. Only the city name and coordinates go to the internet
  (to Open-Meteo).
* The **numbers come from the tool**, not from the model. The system prompt forbids
  inventing data, and the tool already supplies weekdays and readable weather descriptions
  (from WMO codes), so even a small model has very little to work out itself.
* The agent uses **native tool calling** (Ollama's `tools` API) through `OpenAiToolAgent`.
  This works much more reliably with small models than text-based ReAct parsing.

### Why Open-Meteo instead of a general web search?

A search engine (e.g. the `DuckDuckGoSearchResults` tool in langchain-rust) returns HTML snippets
from weather sites. Their numbers are incomplete, sometimes out of date, and a small model would
have to extract them, so the result is neither precise nor reliable. DuckDuckGo also often blocks
automated requests. Open-Meteo is a free web API without a key that returns structured forecast
data; for Germany it uses the high-resolution ICON models of the Deutscher Wetterdienst.

## Setup

1. Install Ollama (Linux/WSL): `curl -fsSL https://ollama.com/install.sh | sh`
   (or install Ollama for Windows; WSL can reach it at `http://localhost:11434`)
2. Pull a model that supports tool calling:
   ```bash
   ollama pull qwen2.5:3b      # default, ~2 GB, runs fine on CPU
   ```
   Alternatives: `llama3.2:3b`, `qwen2.5:7b` / `llama3.1:8b` (better wording, slower).
3. Build and run:
   ```bash
   cargo run --release                      # interactive
   cargo run --release -- Freiburg          # one city
   cargo run --release -- --raw Freiburg    # tool only, no LLM – checks the web part
   OLLAMA_MODEL=llama3.1:8b cargo run --release
   OLLAMA_HOST=http://192.168.1.10:11434 cargo run --release
   ```

## Files

| File | Content |
|------|---------|
| `src/main.rs` | Ollama LLM, agent and executor setup, system prompt, CLI loop |
| `src/weather_tool.rs` | LangChain `Tool` implementation: geocoding, forecast request, formatting |

## Notes and pitfalls

* **`ollama-rs` is pinned to `=0.3.6`.** langchain-rust 8.0.0 does not compile with
  ollama-rs 0.3.7 (missing `id`/`index` fields: a breaking change in a patch release).
* Use **tool-capable** models only. Models without tool support (e.g. `gemma2`) will answer
  without calling the tool. The SmolLM2-360M from `r_proj_091` is far too small for agents.
* Ambiguous city names: the tool prefers German results (`Frankfurt` → Frankfurt am Main).
  For other places write e.g. `Frankfurt (Oder)` or a more specific name.
* Answers in German: change `SYSTEM_PROMPT` in `src/main.rs` (e.g. "Antworte auf Deutsch").
* `with_max_iterations(4)` stops the agent if the model loops on tool calls.
