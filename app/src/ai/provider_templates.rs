//! Local provider setup templates for the open model catalog.
//!
//! Templates are non-secret setup records. They remember the provider/model metadata a user picked
//! from the catalog so the UI can build on that choice later without storing API keys or changing
//! request routing.

use crate::ai::models_dev::{ModelsDevModel, ModelsDevProvider};
use crate::ai::provider_protocols::{
    api_key_for_provider_id, known_provider_protocol, ProviderProtocol,
};
use ai::api_keys::ApiKeys;
use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use warp_core::user_preferences::GetUserPreferences;
use warpui::AppContext;

const PROVIDER_TEMPLATES_PREF_KEY: &str = "OpenModelProviderTemplates";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ProviderTemplateKind {
    LocalOpenAICompatible,
    ApiKey,
}

impl ProviderTemplateKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::LocalOpenAICompatible => "local OpenAI-compatible",
            Self::ApiKey => "API key",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ProviderTemplateCapabilities {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) tool_call: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) reasoning: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) context_limit: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) output_limit: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) image_input: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ProviderTemplate {
    pub(crate) id: String,
    pub(crate) provider_id: String,
    pub(crate) provider_name: String,
    pub(crate) model_id: String,
    pub(crate) model_name: String,
    pub(crate) kind: ProviderTemplateKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) docs_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) protocol: Option<ProviderProtocol>,
    #[serde(default)]
    pub(crate) capabilities: ProviderTemplateCapabilities,
}

impl ProviderTemplate {
    pub(crate) fn from_models_dev(
        provider: &ModelsDevProvider,
        model: &ModelsDevModel,
        kind: ProviderTemplateKind,
        endpoint: Option<String>,
        protocol: Option<ProviderProtocol>,
    ) -> Self {
        let id = template_id(kind, &provider.id, &model.id);
        let image_input = model
            .modalities
            .as_ref()
            .map(|modalities| modalities.input.iter().any(|modality| modality == "image"));

        Self {
            id,
            provider_id: provider.id.clone(),
            provider_name: provider.name.clone(),
            model_id: model.id.clone(),
            model_name: model.name.clone(),
            kind,
            endpoint,
            docs_url: provider.doc.clone(),
            protocol,
            capabilities: ProviderTemplateCapabilities {
                tool_call: model.tool_call,
                reasoning: model.reasoning,
                context_limit: model.limit.as_ref().and_then(|limit| limit.context),
                output_limit: model.limit.as_ref().and_then(|limit| limit.output),
                image_input,
            },
        }
    }

    pub(crate) fn has_plannable_endpoint(&self) -> bool {
        if self
            .endpoint
            .as_deref()
            .is_some_and(|endpoint| !endpoint.trim().is_empty())
        {
            return true;
        }

        self.protocol.is_some_and(|protocol| {
            known_provider_protocol(&self.provider_id).is_some_and(|known| {
                known.protocol == protocol
                    && known
                        .default_endpoint
                        .is_some_and(|endpoint| !endpoint.trim().is_empty())
            })
        })
    }

    pub(crate) fn api_key<'a>(&self, api_keys: &'a ApiKeys) -> Option<&'a str> {
        api_key_for_provider_id(api_keys, &self.provider_id)
    }

    pub(crate) fn requires_api_key(&self) -> bool {
        self.kind == ProviderTemplateKind::ApiKey
            && self.protocol != Some(ProviderProtocol::OllamaOpenAICompatible)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ProviderTemplateStore {
    #[serde(default)]
    pub(crate) templates: Vec<ProviderTemplate>,
}

impl ProviderTemplateStore {
    pub(crate) fn upsert(&mut self, template: ProviderTemplate) -> ProviderTemplateUpsert {
        if let Some(existing) = self
            .templates
            .iter_mut()
            .find(|existing| existing.id == template.id)
        {
            *existing = template;
            ProviderTemplateUpsert::Updated
        } else {
            self.templates.push(template);
            self.templates.sort_by(|a, b| {
                a.provider_name
                    .cmp(&b.provider_name)
                    .then_with(|| a.model_name.cmp(&b.model_name))
            });
            ProviderTemplateUpsert::Added
        }
    }

    pub(crate) fn remove(&mut self, template_id: &str) -> bool {
        let original_len = self.templates.len();
        self.templates.retain(|template| template.id != template_id);
        self.templates.len() != original_len
    }

    pub(crate) fn replace_discovered(&mut self, templates: Vec<ProviderTemplate>) -> bool {
        let replaced_provider_ids = templates
            .iter()
            .filter(|template| template.kind == ProviderTemplateKind::ApiKey)
            .map(|template| template.provider_id.clone())
            .collect::<HashSet<_>>();
        let replacement_template_ids = templates
            .iter()
            .map(|template| template.id.clone())
            .collect::<HashSet<_>>();

        let original_templates = self.templates.clone();
        self.templates.retain(|template| {
            template.kind != ProviderTemplateKind::ApiKey
                || !replaced_provider_ids.contains(&template.provider_id)
                || replacement_template_ids.contains(&template.id)
        });

        let mut changed = false;
        for template in templates {
            if matches!(
                self.upsert(template),
                ProviderTemplateUpsert::Added | ProviderTemplateUpsert::Updated
            ) {
                changed = true;
            }
        }

        changed || self.templates != original_templates
    }

    fn from_json(raw: &str) -> Result<Self> {
        serde_json::from_str(raw).context("Failed to parse provider templates")
    }

    fn to_json(&self) -> Result<String> {
        serde_json::to_string_pretty(self).context("Failed to serialize provider templates")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProviderTemplateUpsert {
    Added,
    Updated,
}

pub(crate) fn load_provider_templates(app: &AppContext) -> Vec<ProviderTemplate> {
    match app
        .private_user_preferences()
        .read_value(PROVIDER_TEMPLATES_PREF_KEY)
        .unwrap_or_default()
    {
        Some(raw) => match ProviderTemplateStore::from_json(&raw) {
            Ok(store) => store.templates,
            Err(error) => {
                log::warn!("Failed to load provider templates: {error}");
                Vec::new()
            }
        },
        None => Vec::new(),
    }
}

pub(crate) fn upsert_provider_template(
    app: &mut AppContext,
    template: ProviderTemplate,
) -> Result<ProviderTemplateUpsert> {
    let mut store = match app
        .private_user_preferences()
        .read_value(PROVIDER_TEMPLATES_PREF_KEY)
        .unwrap_or_default()
    {
        Some(raw) => ProviderTemplateStore::from_json(&raw).unwrap_or_else(|error| {
            log::warn!("Replacing unreadable provider templates: {error}");
            ProviderTemplateStore::default()
        }),
        None => ProviderTemplateStore::default(),
    };

    let result = store.upsert(template);
    app.private_user_preferences()
        .write_value(PROVIDER_TEMPLATES_PREF_KEY, store.to_json()?)
        .context("Failed to persist provider templates")?;
    Ok(result)
}

pub(crate) fn replace_discovered_provider_templates(
    app: &mut AppContext,
    templates: impl IntoIterator<Item = ProviderTemplate>,
) -> Result<bool> {
    let templates = templates.into_iter().collect::<Vec<_>>();
    let mut store = match app
        .private_user_preferences()
        .read_value(PROVIDER_TEMPLATES_PREF_KEY)
        .unwrap_or_default()
    {
        Some(raw) => ProviderTemplateStore::from_json(&raw).unwrap_or_else(|error| {
            log::warn!("Replacing unreadable provider templates: {error}");
            ProviderTemplateStore::default()
        }),
        None => ProviderTemplateStore::default(),
    };

    let changed = store.replace_discovered(templates);
    if changed {
        app.private_user_preferences()
            .write_value(PROVIDER_TEMPLATES_PREF_KEY, store.to_json()?)
            .context("Failed to persist provider templates")?;
    }

    Ok(changed)
}

pub(crate) fn remove_provider_template(app: &mut AppContext, template_id: &str) -> Result<bool> {
    let mut store = match app
        .private_user_preferences()
        .read_value(PROVIDER_TEMPLATES_PREF_KEY)
        .unwrap_or_default()
    {
        Some(raw) => ProviderTemplateStore::from_json(&raw).unwrap_or_else(|error| {
            log::warn!("Replacing unreadable provider templates: {error}");
            ProviderTemplateStore::default()
        }),
        None => ProviderTemplateStore::default(),
    };

    let removed = store.remove(template_id);
    if removed {
        app.private_user_preferences()
            .write_value(PROVIDER_TEMPLATES_PREF_KEY, store.to_json()?)
            .context("Failed to persist provider templates")?;
    }
    Ok(removed)
}

fn template_id(kind: ProviderTemplateKind, provider_id: &str, model_id: &str) -> String {
    format!(
        "{}:{}:{}",
        match kind {
            ProviderTemplateKind::LocalOpenAICompatible => "local",
            ProviderTemplateKind::ApiKey => "api_key",
        },
        provider_id,
        model_id
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn template(provider_name: &str, model_name: &str) -> ProviderTemplate {
        ProviderTemplate {
            id: template_id(ProviderTemplateKind::ApiKey, provider_name, model_name),
            provider_id: provider_name.to_ascii_lowercase(),
            provider_name: provider_name.to_string(),
            model_id: model_name.to_ascii_lowercase(),
            model_name: model_name.to_string(),
            kind: ProviderTemplateKind::ApiKey,
            endpoint: None,
            docs_url: None,
            protocol: None,
            capabilities: ProviderTemplateCapabilities::default(),
        }
    }

    #[test]
    fn upsert_adds_and_replaces_templates() {
        let mut store = ProviderTemplateStore::default();
        assert_eq!(
            store.upsert(template("OpenAI", "GPT-5 mini")),
            ProviderTemplateUpsert::Added
        );

        let mut replacement = template("OpenAI", "GPT-5 mini");
        replacement.docs_url = Some("https://example.com".to_string());
        assert_eq!(store.upsert(replacement), ProviderTemplateUpsert::Updated);

        assert_eq!(store.templates.len(), 1);
        assert_eq!(
            store.templates[0].docs_url.as_deref(),
            Some("https://example.com")
        );
    }

    #[test]
    fn replace_discovered_prunes_previous_templates_for_same_api_key_provider() {
        let mut store = ProviderTemplateStore::default();
        store.upsert(template("OpenRouter", "Model A"));
        store.upsert(template("OpenRouter", "Model B"));
        store.upsert(template("OpenAI", "GPT-5 mini"));

        let changed = store.replace_discovered(vec![template("OpenRouter", "Model C")]);

        assert!(changed);
        assert_eq!(store.templates.len(), 2);
        assert!(store
            .templates
            .iter()
            .any(|template| template.provider_name == "OpenRouter"
                && template.model_name == "Model C"));
        assert!(store
            .templates
            .iter()
            .all(|template| template.provider_name != "OpenRouter"
                || template.model_name == "Model C"));
        assert!(store
            .templates
            .iter()
            .any(|template| template.provider_name == "OpenAI"));
    }

    #[test]
    fn store_json_round_trips() {
        let mut store = ProviderTemplateStore::default();
        let mut local = template("Ollama", "Qwen Coder");
        local.kind = ProviderTemplateKind::LocalOpenAICompatible;
        local.endpoint = Some("http://localhost:11434/v1".to_string());
        local.protocol = Some(ProviderProtocol::OllamaOpenAICompatible);
        store.upsert(local);

        let raw = store.to_json().expect("store should serialize");
        let parsed = ProviderTemplateStore::from_json(&raw).expect("store should parse");

        assert_eq!(parsed, store);
    }

    #[test]
    fn protocol_metadata_is_optional_and_persisted() {
        let mut store = ProviderTemplateStore::default();
        let mut anthropic = template("Anthropic", "Claude");
        anthropic.protocol = Some(ProviderProtocol::AnthropicMessages);
        store.upsert(anthropic);

        let raw = store.to_json().expect("store should serialize");
        let parsed = ProviderTemplateStore::from_json(&raw).expect("store should parse");

        assert_eq!(
            parsed.templates[0].protocol,
            Some(ProviderProtocol::AnthropicMessages)
        );
    }

    #[test]
    fn plannable_endpoint_uses_known_provider_defaults() {
        let mut openrouter = template("OpenRouter", "Claude");
        openrouter.protocol = Some(ProviderProtocol::OpenAICompatible);

        assert!(openrouter.has_plannable_endpoint());

        let mut unknown = template("Unknown", "Model");
        unknown.protocol = Some(ProviderProtocol::OpenAICompatible);

        assert!(!unknown.has_plannable_endpoint());

        unknown.endpoint = Some("https://example.com/v1".to_string());

        assert!(unknown.has_plannable_endpoint());
    }

    #[test]
    fn plannable_endpoint_rejects_mismatched_known_protocol() {
        let mut openrouter = template("OpenRouter", "Claude");
        openrouter.protocol = Some(ProviderProtocol::AnthropicMessages);

        assert!(!openrouter.has_plannable_endpoint());
    }

    #[test]
    fn api_key_uses_known_provider_aliases() {
        let api_keys = ApiKeys {
            ollama: Some("ollama-key".to_string()),
            together: Some("together-key".to_string()),
            qwen: Some("qwen-key".to_string()),
            ..Default::default()
        };
        let ollama = template("Ollama", "Qwen");
        let together = template("TogetherAI", "Qwen");
        let mut alibaba_cn = template("Alibaba", "Qwen");
        alibaba_cn.provider_id = "alibaba-cn".to_string();

        assert_eq!(ollama.api_key(&api_keys), Some("ollama-key"));
        assert_eq!(together.api_key(&api_keys), Some("together-key"));
        assert_eq!(alibaba_cn.api_key(&api_keys), Some("qwen-key"));
    }

    #[test]
    fn ollama_provider_template_does_not_require_api_key() {
        let mut ollama = template("Ollama", "Qwen");
        ollama.protocol = Some(ProviderProtocol::OllamaOpenAICompatible);
        let mut ollama_cloud = template("Ollama", "GPT OSS");
        ollama_cloud.protocol = Some(ProviderProtocol::OllamaNative);
        let mut openrouter = template("OpenRouter", "Claude");
        openrouter.protocol = Some(ProviderProtocol::OpenAICompatible);

        assert!(!ollama.requires_api_key());
        assert!(ollama_cloud.requires_api_key());
        assert!(openrouter.requires_api_key());
    }

    #[test]
    fn remove_deletes_matching_template() {
        let mut store = ProviderTemplateStore::default();
        store.upsert(template("OpenAI", "GPT-5 mini"));
        store.upsert(template("Anthropic", "Claude"));
        let template_id = store.templates[1].id.clone();

        assert!(store.remove(&template_id));
        assert_eq!(store.templates.len(), 1);
        assert_eq!(store.templates[0].provider_name, "Anthropic");
        assert!(!store.remove("missing"));
    }
}
