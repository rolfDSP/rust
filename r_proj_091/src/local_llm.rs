//! A LangChain `LLM` backed by a model that lives on this machine.
//!
//! The model (SmolLM2-360M, a Llama-architecture model) is loaded from the local
//! Hugging Face cache and run in-process with `candle` – no server, no network, no API key.
//! Because it implements `langchain_rust::language_models::llm::LLM`, it can be dropped into
//! any LangChain chain exactly like `OpenAI`, `Claude` or `Ollama`.
use std::{path::Path, pin::Pin, sync::Arc};

use anyhow::{Context, Result};
use async_trait::async_trait;
use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::{
    generation::LogitsProcessor,
    models::llama::{Cache, Config, Llama, LlamaConfig},
};
use futures::Stream;
use langchain_rust::{
    language_models::{GenerateResult, LLMError, TokenUsage, llm::LLM, options::CallOptions},
    schemas::{Message, StreamData},
};
use tokenizers::Tokenizer;

/// Generation settings (can be overridden per chain through `CallOptions`).
#[derive(Clone, Debug)]
pub struct GenParams {
    pub max_tokens: usize,
    pub temperature: Option<f64>, // None = greedy (deterministic)
    pub stop: Vec<String>,
    pub seed: u64,
}

impl Default for GenParams {
    fn default() -> Self {
        Self { max_tokens: 64, temperature: None, stop: vec!["\n".into()], seed: 42 }
    }
}

/// The model weights are shared (`Arc`) so cloning the LLM – which LangChain does
/// for every chain – is cheap.
#[derive(Clone)]
pub struct LocalLlama {
    model: Arc<Llama>,
    config: Arc<Config>,
    tokenizer: Arc<Tokenizer>,
    device: Device,
    eos_token_id: u32,
    params: GenParams,
}

impl LocalLlama {
    /// Loads `config.json`, `tokenizer.json` and `model.safetensors` from `dir`.
    pub fn load(dir: &Path) -> Result<Self> {
        let device = Device::Cpu;
        let cfg: LlamaConfig = serde_json_from(&dir.join("config.json"))?;
        let eos_token_id = cfg.eos_token_id.as_ref().map_or(0, |e| match e {
            candle_transformers::models::llama::LlamaEosToks::Single(id) => *id,
            candle_transformers::models::llama::LlamaEosToks::Multiple(ids) => ids[0],
        });
        let config = cfg.into_config(false);
        let tokenizer = Tokenizer::from_file(dir.join("tokenizer.json"))
            .map_err(|e| anyhow::anyhow!("tokenizer: {e}"))?;
        let vb = unsafe {
            VarBuilder::from_mmaped_safetensors(&[dir.join("model.safetensors")], DType::F32, &device)?
        };
        let model = Llama::load(vb, &config)?;
        Ok(Self {
            model: Arc::new(model),
            config: Arc::new(config),
            tokenizer: Arc::new(tokenizer),
            device,
            eos_token_id,
            params: GenParams::default(),
        })
    }

    pub fn with_params(mut self, params: GenParams) -> Self {
        self.params = params;
        self
    }

    /// Plain autoregressive decoding with a KV cache. Blocking (CPU-bound).
    fn complete(&self, prompt: &str) -> Result<(String, TokenUsage)> {
        let p = &self.params;
        let prompt_ids = self
            .tokenizer
            .encode(prompt, false)
            .map_err(|e| anyhow::anyhow!("encode: {e}"))?
            .get_ids()
            .to_vec();
        let mut cache = Cache::new(true, DType::F32, &self.config, &self.device)?;
        let mut sampler = LogitsProcessor::new(p.seed, p.temperature, None);

        let mut generated: Vec<u32> = Vec::new();
        let mut text = String::new();
        let mut input = prompt_ids.clone();
        let mut pos = 0;

        for _ in 0..p.max_tokens {
            let x = Tensor::new(input.as_slice(), &self.device)?.unsqueeze(0)?;
            let logits = self.model.forward(&x, pos, &mut cache)?.squeeze(0)?;
            pos += input.len();

            let next = sampler.sample(&logits)?;
            if next == self.eos_token_id {
                break;
            }
            generated.push(next);
            input = vec![next];

            text = self
                .tokenizer
                .decode(&generated, true)
                .map_err(|e| anyhow::anyhow!("decode: {e}"))?;
            // Stop at the first stop sequence that follows some real output
            // (leading whitespace/newlines are skipped so "\n" doesn't stop at once).
            let lead = text.len() - text.trim_start().len();
            if let Some(cut) = p.stop.iter().filter_map(|s| text[lead..].find(s.as_str())).min() {
                text.truncate(lead + cut);
                break;
            }
        }

        let usage = TokenUsage::new(prompt_ids.len() as u32, generated.len() as u32);
        // Small models like to wrap answers in quotes; strip them.
        Ok((text.trim().trim_matches('"').trim().to_string(), usage))
    }
}

fn serde_json_from<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let raw = std::fs::read_to_string(path).with_context(|| format!("reading {path:?}"))?;
    Ok(serde_json::from_str(&raw)?)
}

#[async_trait]
impl LLM for LocalLlama {
    async fn generate(&self, messages: &[Message]) -> Result<GenerateResult, LLMError> {
        // SmolLM2-360M is a *base* (completion) model, so the messages are simply
        // concatenated into one text prompt that the model continues.
        let prompt = messages.iter().map(|m| m.content.as_str()).collect::<Vec<_>>().join("\n");
        let this = self.clone();
        let (generation, usage) = tokio::task::spawn_blocking(move || this.complete(&prompt))
            .await
            .map_err(|e| LLMError::OtherError(e.to_string()))?
            .map_err(|e| LLMError::OtherError(e.to_string()))?;
        Ok(GenerateResult { generation, tokens: Some(usage), ..Default::default() })
    }

    async fn stream(
        &self,
        _messages: &[Message],
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamData, LLMError>> + Send>>, LLMError> {
        Err(LLMError::OtherError("streaming not implemented for LocalLlama".into()))
    }

    /// Lets a chain override max tokens / temperature / stop words / seed.
    fn add_options(&mut self, options: CallOptions) {
        if let Some(n) = options.max_tokens {
            self.params.max_tokens = n as usize;
        }
        if let Some(t) = options.temperature {
            self.params.temperature = (t > 0.0).then_some(t as f64);
        }
        if let Some(stop) = options.stop_words {
            self.params.stop = stop;
        }
        if let Some(seed) = options.seed {
            self.params.seed = seed as u64;
        }
    }
}
