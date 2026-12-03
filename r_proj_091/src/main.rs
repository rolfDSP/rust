//! LangChain for Rust (`langchain-rust`) with a **local** LLM.
//!
//! The model is SmolLM2-360M from the local Hugging Face cache, executed in-process with
//! `candle` (see `local_llm.rs`). Nothing leaves this machine.
//!
//! Demonstrates:
//!   1. calling the LLM directly            (`llm.invoke`)
//!   2. an `LLMChain` with a prompt template (few-shot prompt)
//!   3. a `SequentialChain`: output of chain A becomes input of chain B
//!
//! Run:  cargo run --release
//! Other model dir:  LOCAL_MODEL_DIR=/path/to/model cargo run --release
mod local_llm;

use std::{path::PathBuf, time::Instant};

use langchain_rust::{
    chain::{Chain, LLMChainBuilder, options::ChainCallOptions},
    language_models::llm::LLM,
    prompt::HumanMessagePromptTemplate,
    prompt_args, sequential_chain, template_fstring,
};
use local_llm::{GenParams, LocalLlama};

const DEFAULT_MODEL_DIR: &str = "/home/rolf/.cache/huggingface/hub/models--HuggingFaceTB--SmolLM2-360M/snapshots/f8027fd0eaeea54caa13c31d31b9fdc459c38b49";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let dir = PathBuf::from(std::env::var("LOCAL_MODEL_DIR").unwrap_or(DEFAULT_MODEL_DIR.into()));
    println!("Loading local model from {}", dir.display());
    let t = Instant::now();
    let llm = LocalLlama::load(&dir)?.with_params(GenParams::default());
    println!("Loaded in {:.1?}\n", t.elapsed());

    // ------------------------------------------------------------------
    // 1. Direct call – the model just continues the text.
    // ------------------------------------------------------------------
    println!("=== 1. Direct invoke ===");
    let prompt = "The three primary colors are";
    let answer = llm.invoke(prompt).await?;
    println!("{prompt} {answer}\n");

    // ------------------------------------------------------------------
    // 2. LLMChain with a few-shot prompt template.
    //    SmolLM2-360M is a base model (no chat tuning), so a few examples
    //    show it the pattern; it stops at the end of the line.
    // ------------------------------------------------------------------
    println!("=== 2. LLMChain (few-shot template) ===");
    let capital_prompt = HumanMessagePromptTemplate::new(template_fstring!(
        "Country: France\nCapital: Paris\n\nCountry: Japan\nCapital: Tokyo\n\nCountry: {country}\nCapital:",
        "country"
    ));
    let capital_chain = LLMChainBuilder::new()
        .prompt(capital_prompt)
        .llm(llm.clone())
        .options(ChainCallOptions::new().with_max_tokens(10))
        .build()?;

    for country in ["Germany", "Italy", "Canada"] {
        let t = Instant::now();
        let out = capital_chain.invoke(prompt_args! { "country" => country }).await?;
        println!("{country:<8} -> {out:<12} ({:.1?})", t.elapsed());
    }
    println!();

    // ------------------------------------------------------------------
    // 3. SequentialChain: product -> shop name -> slogan.
    // ------------------------------------------------------------------
    println!("=== 3. SequentialChain ===");
    let name_chain = LLMChainBuilder::new()
        .prompt(HumanMessagePromptTemplate::new(template_fstring!(
            "Product: coffee\nShop name: The Daily Grind\n\nProduct: books\nShop name: Chapter One\n\nProduct: {product}\nShop name:",
            "product"
        )))
        .llm(llm.clone())
        .output_key("name")
        .options(ChainCallOptions::new().with_max_tokens(12))
        .build()?;

    let slogan_chain = LLMChainBuilder::new()
        .prompt(HumanMessagePromptTemplate::new(template_fstring!(
            "Shop: The Daily Grind\nSlogan: Your daily dose of happiness.\n\nShop: Chapter One\nSlogan: Every story starts here.\n\nShop: {name}\nSlogan:",
            "name"
        )))
        .llm(llm.clone())
        .output_key("slogan")
        .options(ChainCallOptions::new().with_max_tokens(20))
        .build()?;

    let shop_chain = sequential_chain!(name_chain, slogan_chain);
    let product = std::env::args().nth(1).unwrap_or("bicycles".into());
    let out = shop_chain.execute(prompt_args! { "product" => product.clone() }).await?;
    println!("Product: {product}");
    println!("Name:    {}", out["name"].as_str().unwrap_or_default());
    println!("Slogan:  {}", out["slogan"].as_str().unwrap_or_default());
    Ok(())
}
