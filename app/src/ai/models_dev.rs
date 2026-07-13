//! models.dev catalog support for provider/model quick-add.
//!
//! This is intentionally a small data layer. Settings UI can build on top of it without tying
//! catalog parsing directly to provider dispatch or secret storage.

use anyhow::{Context as _, Result};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};

const MODELS_DEV_URL: &str = "https://models.dev/api.json";
const CACHE_FILENAME: &str = "models-dev.json";
const MODELS_DEV_FETCH_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, Deserialize)]
pub struct ModelsDevCatalog {
    #[serde(flatten)]
    providers: BTreeMap<String, ModelsDevProvider>,
}

impl ModelsDevCatalog {
    pub fn providers(&self) -> impl Iterator<Item = &ModelsDevProvider> {
        self.providers.values()
    }

    #[cfg(test)]
    fn provider(&self, provider_id: &str) -> Option<&ModelsDevProvider> {
        self.providers.get(provider_id)
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<ModelsDevSearchResult<'_>> {
        let tokens = search_tokens(query);
        if tokens.is_empty() || limit == 0 {
            return Vec::new();
        }

        let mut results = self
            .providers()
            .flat_map(|provider| {
                provider.models.values().filter_map({
                    let tokens = tokens.clone();
                    move |model| {
                        let score = score_model(provider, model, &tokens);
                        (score > 0).then_some(ModelsDevSearchResult {
                            provider,
                            model,
                            score,
                        })
                    }
                })
            })
            .collect::<Vec<_>>();

        results.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.provider.name.cmp(&b.provider.name))
                .then_with(|| a.model.name.cmp(&b.model.name))
        });
        results.truncate(limit);
        results
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct ModelsDevProvider {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub doc: Option<String>,
    #[serde(default)]
    models: BTreeMap<String, ModelsDevModel>,
}

impl ModelsDevProvider {
    #[cfg(test)]
    fn models(&self) -> impl Iterator<Item = &ModelsDevModel> {
        self.models.values()
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct ModelsDevModel {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub family: Option<String>,
    #[serde(default)]
    pub reasoning: Option<bool>,
    #[serde(default)]
    pub tool_call: Option<bool>,
    #[serde(default)]
    pub open_weights: Option<bool>,
    #[serde(default)]
    pub cost: Option<ModelsDevCost>,
    #[serde(default)]
    pub limit: Option<ModelsDevLimit>,
    #[serde(default)]
    pub modalities: Option<ModelsDevModalities>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ModelsDevCost {
    #[serde(default)]
    pub input: Option<f64>,
    #[serde(default)]
    pub output: Option<f64>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ModelsDevLimit {
    #[serde(default)]
    pub context: Option<u64>,
    #[serde(default)]
    pub output: Option<u64>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ModelsDevModalities {
    #[serde(default)]
    pub input: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ModelsDevSearchResult<'a> {
    pub provider: &'a ModelsDevProvider,
    pub model: &'a ModelsDevModel,
    score: i64,
}

pub async fn fetch_and_cache_catalog(cache_root: &Path) -> Result<ModelsDevCatalog> {
    let body = reqwest::Client::builder()
        .timeout(MODELS_DEV_FETCH_TIMEOUT)
        .build()
        .context("Failed to build models.dev HTTP client")?
        .get(MODELS_DEV_URL)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    write_cached_catalog(cache_root, &body).await?;
    parse_catalog(&body)
}

pub async fn read_cached_catalog(cache_root: &Path) -> Result<Option<ModelsDevCatalog>> {
    let path = catalog_cache_path(cache_root);
    if !path.exists() {
        return Ok(None);
    }

    let body = tokio::fs::read_to_string(&path)
        .await
        .with_context(|| format!("Failed to read models.dev cache at {}", path.display()))?;
    parse_catalog(&body).map(Some)
}

pub async fn write_cached_catalog(cache_root: &Path, body: &str) -> Result<()> {
    let path = catalog_cache_path(cache_root);
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await.with_context(|| {
            format!(
                "Failed to create models.dev cache directory at {}",
                parent.display()
            )
        })?;
    }
    tokio::fs::write(&path, body)
        .await
        .with_context(|| format!("Failed to write models.dev cache at {}", path.display()))
}

pub fn default_cache_root() -> PathBuf {
    warp_core::paths::cache_dir().join("models-dev")
}

fn catalog_cache_path(cache_root: &Path) -> PathBuf {
    cache_root.join(CACHE_FILENAME)
}

fn parse_catalog(body: &str) -> Result<ModelsDevCatalog> {
    serde_json::from_str(body).context("Failed to parse models.dev catalog")
}

fn search_tokens(query: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    for token in query
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|token| token.len() >= 2)
        .map(str::to_ascii_lowercase)
    {
        if !tokens.contains(&token) {
            tokens.push(token);
        }
    }
    tokens
}

fn score_model(provider: &ModelsDevProvider, model: &ModelsDevModel, tokens: &[String]) -> i64 {
    let provider_id = provider.id.to_ascii_lowercase();
    let provider_name = provider.name.to_ascii_lowercase();
    let model_id = model.id.to_ascii_lowercase();
    let model_name = model.name.to_ascii_lowercase();
    let family = model
        .family
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase();

    tokens
        .iter()
        .map(|token| {
            let mut score = 0;
            if model_id == *token || provider_id == *token {
                score += 40;
            }
            if model_id.contains(token) {
                score += 18;
            }
            if model_name.contains(token) {
                score += 16;
            }
            if provider_id.contains(token) {
                score += 12;
            }
            if provider_name.contains(token) {
                score += 10;
            }
            if family.contains(token) {
                score += 6;
            }
            score
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
    {
      "openai": {
        "id": "openai",
        "name": "OpenAI",
        "env": ["OPENAI_API_KEY"],
        "doc": "https://platform.openai.com/docs/models",
        "models": {
          "gpt-5-mini": {
            "id": "gpt-5-mini",
            "name": "GPT-5 mini",
            "family": "gpt-5",
            "reasoning": true,
            "tool_call": true,
            "cost": {"input": 0.25, "output": 2.0},
            "limit": {"context": 400000, "output": 128000},
            "modalities": {"input": ["text", "image"], "output": ["text"]},
            "last_updated": "2026-01-01"
          }
        }
      },
      "ollama": {
        "id": "ollama",
        "name": "Ollama",
        "models": {
          "qwen2.5-coder:7b": {
            "id": "qwen2.5-coder:7b",
            "name": "Qwen2.5 Coder 7B",
            "tool_call": true,
            "open_weights": true
          }
        }
      }
    }
    "#;

    #[test]
    fn parses_models_dev_catalog() {
        let catalog = parse_catalog(SAMPLE).expect("catalog should parse");
        let openai = catalog.provider("openai").expect("openai provider");
        let model = openai.models().next().expect("openai model");

        assert_eq!(openai.name, "OpenAI");
        assert_eq!(model.id, "gpt-5-mini");
        assert_eq!(model.reasoning, Some(true));
        assert_eq!(model.tool_call, Some(true));
        assert_eq!(
            model.limit.as_ref().and_then(|limit| limit.context),
            Some(400000)
        );
    }

    #[test]
    fn searches_by_provider_and_model_metadata() {
        let catalog = parse_catalog(SAMPLE).expect("catalog should parse");
        let results = catalog.search("ollama qwen coder", 5);

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].provider.id, "ollama");
        assert_eq!(results[0].model.id, "qwen2.5-coder:7b");
    }

    #[test]
    fn empty_search_returns_no_results() {
        let catalog = parse_catalog(SAMPLE).expect("catalog should parse");

        assert!(catalog.search("", 5).is_empty());
        assert!(catalog.search("openai", 0).is_empty());
    }

    #[tokio::test]
    async fn cached_catalog_round_trips() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        write_cached_catalog(temp_dir.path(), SAMPLE)
            .await
            .expect("cache write should succeed");

        let catalog = read_cached_catalog(temp_dir.path())
            .await
            .expect("cache read should succeed")
            .expect("cache should exist");

        assert_eq!(
            catalog
                .provider("openai")
                .and_then(|provider| provider.models().next())
                .map(|model| model.id.as_str()),
            Some("gpt-5-mini")
        );
    }

    #[tokio::test]
    async fn missing_cached_catalog_returns_none() {
        let temp_dir = tempfile::tempdir().expect("temp dir");

        let catalog = read_cached_catalog(temp_dir.path())
            .await
            .expect("missing cache should not error");

        assert!(catalog.is_none());
    }
}
