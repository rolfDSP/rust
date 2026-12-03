//! A small LLM-based agent built with LangChain for Rust (`langchain-rust`).
//!
//! The agent gets three tools and decides by itself which ones to call:
//!   * `calculator`   – evaluates arithmetic (a struct implementing the `Tool` trait)
//!   * `current_time` – returns the local date/time (a `FunctionTool` from a closure)
//!   * `word_count`   – counts words in a text (a `FunctionTool::text` one-liner)
//!
//! The LLM is Claude (native tool calling). Run with:
//!   ANTHROPIC_API_KEY=sk-ant-... cargo run -- "your question"
use std::{error::Error, sync::Arc};

use async_trait::async_trait;
use langchain_rust::{
    agent::{AgentExecutor, OpenAiToolAgentBuilder},
    chain::{options::ChainCallOptions, Chain},
    language_models::{options::CallOptions, ThinkingConfig, ThinkingEffort},
    llm::{Claude, ClaudeModel},
    memory::SimpleMemory,
    prompt_args,
    tools::{FunctionTool, Tool},
};
use serde_json::{json, Value};

// ---------------------------------------------------------------------------
// Tool 1: a hand-written tool via the `Tool` trait
// ---------------------------------------------------------------------------
struct Calculator;

#[async_trait]
impl Tool for Calculator {
    fn name(&self) -> String {
        "calculator".into()
    }

    fn description(&self) -> String {
        "Evaluates an arithmetic expression with + - * / and parentheses, e.g. `(12.5 + 3) * 4`."
            .into()
    }

    // JSON schema of the arguments the model must send.
    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "expression": { "type": "string", "description": "The expression to evaluate" }
            },
            "required": ["expression"]
        })
    }

    async fn run(&self, input: Value) -> Result<String, Box<dyn Error>> {
        let expr = input["expression"]
            .as_str()
            .or_else(|| input.as_str())
            .ok_or("missing `expression`")?;
        println!("  [tool] calculator({expr})");
        Ok(eval(expr)?.to_string())
    }
}

/// Tiny recursive-descent evaluator: expr = term (('+'|'-') term)*, term = factor (('*'|'/') factor)*
fn eval(src: &str) -> Result<f64, String> {
    let chars: Vec<char> = src.chars().filter(|c| !c.is_whitespace()).collect();
    let mut pos = 0;
    let v = expr(&chars, &mut pos)?;
    if pos != chars.len() {
        return Err(format!("unexpected `{}` at {pos}", chars[pos]));
    }
    Ok(v)
}
fn expr(c: &[char], p: &mut usize) -> Result<f64, String> {
    let mut v = term(c, p)?;
    while *p < c.len() && (c[*p] == '+' || c[*p] == '-') {
        let op = c[*p];
        *p += 1;
        let r = term(c, p)?;
        v = if op == '+' { v + r } else { v - r };
    }
    Ok(v)
}
fn term(c: &[char], p: &mut usize) -> Result<f64, String> {
    let mut v = factor(c, p)?;
    while *p < c.len() && (c[*p] == '*' || c[*p] == '/') {
        let op = c[*p];
        *p += 1;
        let r = factor(c, p)?;
        v = if op == '*' { v * r } else { v / r };
    }
    Ok(v)
}
fn factor(c: &[char], p: &mut usize) -> Result<f64, String> {
    match c.get(*p) {
        Some('-') => {
            *p += 1;
            Ok(-factor(c, p)?)
        }
        Some('(') => {
            *p += 1;
            let v = expr(c, p)?;
            if c.get(*p) != Some(&')') {
                return Err("missing `)`".into());
            }
            *p += 1;
            Ok(v)
        }
        _ => {
            let start = *p;
            while *p < c.len() && (c[*p].is_ascii_digit() || c[*p] == '.') {
                *p += 1;
            }
            c[start..*p]
                .iter()
                .collect::<String>()
                .parse()
                .map_err(|_| format!("expected a number at {start}"))
        }
    }
}

// ---------------------------------------------------------------------------
// Tool 2 + 3: tools from plain async closures via `FunctionTool`
// ---------------------------------------------------------------------------
fn build_tools() -> Vec<Arc<dyn Tool>> {
    let current_time = FunctionTool::new(
        "current_time",
        "Returns the current local date and time.",
        json!({ "type": "object", "properties": {} }),
        |_input: Value| async move {
            println!("  [tool] current_time()");
            let out = std::process::Command::new("date")
                .output()
                .map_err(|e| e.to_string())?;
            Ok::<_, String>(String::from_utf8_lossy(&out.stdout).trim().to_string())
        },
    );

    let word_count = FunctionTool::text(
        "word_count",
        "Counts the words in a text.",
        |text: String| async move {
            println!("  [tool] word_count({text:?})");
            Ok::<_, String>(text.split_whitespace().count())
        },
    );

    vec![Arc::new(Calculator), Arc::new(current_time), Arc::new(word_count)]
}

// ---------------------------------------------------------------------------
// The agent
// ---------------------------------------------------------------------------
#[tokio::main]
async fn main() {
    let api_key = std::env::var("ANTHROPIC_API_KEY")
        .or_else(|_| std::env::var("CLAUDE_API_KEY"))
        .expect("set ANTHROPIC_API_KEY");

    // 1. The LLM. Claude Opus 5.5 always thinks (adaptive); effort controls how much.
    let llm = Claude::default()
        .with_api_key(api_key)
        .with_model(ClaudeModel::ClaudeOpus5_5)
        .with_options(CallOptions::new().with_thinking(
            ThinkingConfig::enabled().with_effort(ThinkingEffort::Medium),
        ));

    // 2. The agent: an LLM chain that knows the tools' schemas and uses native tool calling.
    let agent = OpenAiToolAgentBuilder::new() // name is historical; works with any tool-calling LLM
        .tools(&build_tools())
        .prefix("You are a helpful assistant. Use the tools for arithmetic, time and counting; never guess.")
        .options(ChainCallOptions::new().with_max_tokens(16_000))
        .build(llm)
        .expect("build agent");

    // 3. The executor runs the loop: LLM -> tool call -> observation -> LLM ... -> final answer.
    let executor = AgentExecutor::from_agent(agent)
        .with_memory(SimpleMemory::new().into()) // keeps chat history between invokes
        .with_max_iterations(8);

    let question = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let question = if question.is_empty() {
        "What time is it? Also: how many words are in 'the quick brown fox jumps over the lazy dog', \
         and what is that number times (17.5 + 4.5)?"
            .to_string()
    } else {
        question
    };

    println!("User: {question}\n");
    match executor.invoke(prompt_args! { "input" => question }).await {
        Ok(answer) => println!("\nAgent: {answer}"),
        Err(e) => eprintln!("Agent error: {e:?}"),
    }

    // A follow-up that relies on the memory of the first turn.
    let follow_up = "Divide the last result by 3.";
    println!("\nUser: {follow_up}\n");
    match executor.invoke(prompt_args! { "input" => follow_up }).await {
        Ok(answer) => println!("\nAgent: {answer}"),
        Err(e) => eprintln!("Agent error: {e:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::eval;

    #[test]
    fn evaluates_expressions() {
        assert_eq!(eval("(12.5 + 3) * 4").unwrap(), 62.0);
        assert_eq!(eval("9 * (17.5 + 4.5)").unwrap(), 198.0);
        assert_eq!(eval("-2 + 10 / 4").unwrap(), 0.5);
        assert!(eval("2 +").is_err());
    }
}
