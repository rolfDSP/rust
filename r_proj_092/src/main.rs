//! Weather agent: LangChain for Rust + a local LLM (Ollama) + live weather data from the web.
//!
//! You type a city, the agent calls the `weather_forecast` tool (Open-Meteo / DWD data)
//! and the local model turns the numbers into a short 3-day forecast.
//!
//! Prerequisite: Ollama running locally with a tool-capable model, e.g.
//!   ollama pull qwen2.5:3b
//!
//! Run:
//!   cargo run --release                     # interactive: asks for a city
//!   cargo run --release -- Stuttgart        # one city, then exit
//!   cargo run --release -- --raw Stuttgart  # only the tool, no LLM (test the web part)
//!
//! Environment:
//!   OLLAMA_MODEL  model name          (default: qwen2.5:3b)
//!   OLLAMA_HOST   Ollama server URL   (default: http://localhost:11434)
mod weather_tool;

use std::{
    io::{self, BufRead, Write},
    sync::Arc,
};

use anyhow::{Context, Result};
use langchain_rust::{
    agent::{AgentExecutor, OpenAiToolAgent, OpenAiToolAgentBuilder},
    chain::{Chain, options::ChainCallOptions},
    llm::ollama::client::{GenerationOptions, Ollama, OllamaClient},
    prompt_args,
    tools::Tool,
};
use weather_tool::WeatherForecast;

const DEFAULT_MODEL: &str = "qwen2.5:3b";
const DEFAULT_HOST: &str = "http://localhost:11434";

const SYSTEM_PROMPT: &str = "You are a precise weather assistant. \
For every request call the tool `weather_forecast` with the city name. \
Never invent weather data: use only the numbers the tool returns. \
Then answer with exactly three short lines, one per day, in this form:\n\
<Weekday> <date>: <conditions>, <min>–<max> °C, rain <mm> mm (<probability> %), wind up to <km/h> km/h\n\
Add one short final sentence with a practical tip (umbrella, warm jacket, …) only if useful.";

#[tokio::main]
async fn main() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let raw = args.first().is_some_and(|a| a == "--raw");
    if raw {
        args.remove(0);
    }
    let city_arg = (!args.is_empty()).then(|| args.join(" "));

    // --raw: test the web data source without any LLM.
    if raw {
        let city = city_arg.context("usage: --raw <city>")?;
        let text = WeatherForecast::new()
            .forecast(&city)
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        println!("{text}");
        return Ok(());
    }

    let executor = build_agent()?;

    match city_arg {
        Some(city) => ask(&executor, &city).await,
        None => {
            println!("Weather agent – enter a city (empty line to quit).");
            let stdin = io::stdin();
            loop {
                print!("\nCity> ");
                io::stdout().flush()?;
                let mut line = String::new();
                if stdin.lock().read_line(&mut line)? == 0 || line.trim().is_empty() {
                    break;
                }
                if let Err(e) = ask(&executor, line.trim()).await {
                    eprintln!("Error: {e:#}");
                }
            }
            Ok(())
        }
    }
}

fn build_agent() -> Result<AgentExecutor<OpenAiToolAgent>> {
    let model = std::env::var("OLLAMA_MODEL").unwrap_or(DEFAULT_MODEL.into());
    let host = std::env::var("OLLAMA_HOST").unwrap_or(DEFAULT_HOST.into());
    let client = OllamaClient::try_new(host.as_str())
        .with_context(|| format!("invalid OLLAMA_HOST '{host}'"))?;

    // Low temperature: we want facts, not creativity.
    let options = GenerationOptions::default().temperature(0.1);
    let llm = Ollama::new(Arc::new(client), model.clone(), Some(options));
    println!("Using local model '{model}' via Ollama at {host}");

    let tools: Vec<Arc<dyn Tool>> = vec![Arc::new(WeatherForecast::new())];
    let agent = OpenAiToolAgentBuilder::new()
        .prefix(SYSTEM_PROMPT)
        .tools(&tools)
        .options(ChainCallOptions::new().with_max_tokens(400))
        .build(llm)?;

    // 1 tool call + 1 answer is the normal case; a few extra steps allow a retry.
    Ok(AgentExecutor::from_agent(agent).with_max_iterations(4))
}

async fn ask(executor: &AgentExecutor<OpenAiToolAgent>, city: &str) -> Result<()> {
    let input = prompt_args! {
        "input" => format!("Give me the weather forecast for the next three days for {city}."),
    };
    let answer = executor
        .invoke(input)
        .await
        .map_err(|e| anyhow::anyhow!("agent failed: {e} (is Ollama running and the model pulled?)"))?;
    println!("\n{answer}");
    Ok(())
}
