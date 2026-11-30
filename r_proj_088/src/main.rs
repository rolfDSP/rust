use anyhow::{bail, Context, Result};
use rust_bert::m2m_100::{M2M100SourceLanguages, M2M100TargetLanguages};
use rust_bert::pipelines::common::{ModelResource, ModelType, ONNXModelResources};
use rust_bert::pipelines::translation::{Language, TranslationConfig, TranslationModel};
use rust_bert::resources::{LocalResource, RemoteResource};
use tch::Device;

/// Subset of M2M100's 100 supported languages, keyed by ISO 639-1 code.
/// Extend this list if you need a language that isn't here.
fn language_from_code(code: &str) -> Option<Language> {
    use Language::*;
    Some(match code {
        "en" => English,
        "fr" => French,
        "es" => Spanish,
        "de" => German,
        "it" => Italian,
        "pt" => Portuguese,
        "nl" => Dutch,
        "ru" => Russian,
        "zh" => Chinese,
        "ja" => Japanese,
        "ko" => Korean,
        "ar" => Arabic,
        "hi" => Hindi,
        "pl" => Polish,
        "tr" => Turkish,
        "vi" => Vietnamese,
        "sv" => Swedish,
        "da" => Danish,
        "fi" => Finnish,
        "el" => Greek,
        "cs" => Czech,
        "ro" => Romanian,
        "hu" => Hungarian,
        "uk" => Ukrainian,
        "th" => Thai,
        _ => return None,
    })
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let [_, text, src_code, tgt_code] = args.as_slice() else {
        bail!(
            "usage: {} <text> <src-lang-code> <tgt-lang-code>\n       e.g. {} \"Hello, how are you?\" en fr",
            args.first().map(String::as_str).unwrap_or("r_proj_088"),
            args.first().map(String::as_str).unwrap_or("r_proj_088"),
        );
    };

    let src_lang = language_from_code(src_code)
        .with_context(|| format!("unsupported or unknown source language code '{src_code}'"))?;
    let tgt_lang = language_from_code(tgt_code)
        .with_context(|| format!("unsupported or unknown target language code '{tgt_code}'"))?;

    let translation_model = TranslationModel::new(TranslationConfig::new(
        ModelType::M2M100,
        ModelResource::ONNX(ONNXModelResources {
            encoder_resource: Some(Box::new(RemoteResource::new(
                "https://huggingface.co/optimum/m2m100_418M/resolve/main/encoder_model.onnx",
                "onnx-m2m100_418M",
            ))),
            decoder_resource: Some(Box::new(RemoteResource::new(
                "https://huggingface.co/optimum/m2m100_418M/resolve/main/decoder_model.onnx",
                "onnx-m2m100_418M",
            ))),
            // The upstream decoder_with_past_model.onnx omits present.*.encoder.*
            // outputs (cross-attention K/V don't change between decoding steps,
            // so it doesn't re-emit them) -- but rust-bert 0.23.0's ONNXLayerCache
            // replaces its whole cache with each call's outputs instead of merging,
            // so those entries get silently dropped after the first cached step.
            // This is a locally patched copy with 24 Identity passthrough nodes
            // added (past_key_values.N.encoder.{key,value} -> present.N.encoder.{key,value})
            // so the (unchanging) cross-attention cache keeps surviving. See DOC.md.
            decoder_with_past_resource: Some(Box::new(LocalResource {
                local_path: concat!(env!("CARGO_MANIFEST_DIR"), "/.deps/decoder_with_past_model.patched.onnx").into(),
            })),
        }),
        RemoteResource::new(
            "https://huggingface.co/optimum/m2m100_418M/resolve/main/config.json",
            "onnx-m2m100_418M",
        ),
        RemoteResource::new(
            "https://huggingface.co/optimum/m2m100_418M/resolve/main/vocab.json",
            "onnx-m2m100_418M",
        ),
        Some(RemoteResource::new(
            "https://huggingface.co/optimum/m2m100_418M/resolve/main/sentencepiece.bpe.model",
            "onnx-m2m100_418M",
        )),
        M2M100SourceLanguages::M2M100_418M,
        M2M100TargetLanguages::M2M100_418M,
        Device::cuda_if_available(),
    ))?;

    let output = translation_model.translate(&[text.as_str()], src_lang, tgt_lang)?;
    for line in output {
        println!("{line}");
    }
    Ok(())
}