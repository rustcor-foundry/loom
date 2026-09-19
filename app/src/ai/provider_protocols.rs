//! Explicit provider protocol metadata for native BYOP routing.
//!
//! This module is deliberately data-only for now. It records the wire protocol Loom should use
//! for saved provider templates while the request path keeps provider planning explicit.

use ai::api_keys::ApiKeys;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ProviderProtocol {
    OpenAIChatCompletions,
    OpenAIResponses,
    AnthropicMessages,
    GeminiGenerateContent,
    DeepSeekChatCompletions,
    OllamaNative,
    OllamaOpenAICompatible,
    OpenAICompatible,
}

impl ProviderProtocol {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::OpenAIChatCompletions => "OpenAI Chat",
            Self::OpenAIResponses => "OpenAI Responses",
            Self::AnthropicMessages => "Anthropic Messages",
            Self::GeminiGenerateContent => "Gemini native",
            Self::DeepSeekChatCompletions => "DeepSeek Chat",
            Self::OllamaNative => "Ollama Cloud",
            Self::OllamaOpenAICompatible => "Ollama OpenAI-compatible",
            Self::OpenAICompatible => "OpenAI-compatible",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KnownProviderProtocol {
    pub(crate) provider_id: String,
    pub(crate) protocol: ProviderProtocol,
    pub(crate) default_endpoint: Option<&'static str>,
    pub(crate) setup_kind: KnownProviderSetupKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KnownProviderSetupKind {
    LocalOpenAICompatible,
    ApiKey,
}

pub(crate) fn known_provider_protocol(provider_id: &str) -> Option<KnownProviderProtocol> {
    let normalized = normalize_provider_id(provider_id);
    Some(match normalized.as_str() {
        "openai" => KnownProviderProtocol {
            provider_id: "openai".to_string(),
            protocol: ProviderProtocol::OpenAIResponses,
            default_endpoint: Some("https://api.openai.com/v1"),
            setup_kind: KnownProviderSetupKind::ApiKey,
        },
        "nvidia" | "nim" | "nvidia-nim" => KnownProviderProtocol {
            provider_id: "nvidia".to_string(),
            protocol: ProviderProtocol::OpenAICompatible,
            default_endpoint: Some("https://integrate.api.nvidia.com/v1"),
            setup_kind: KnownProviderSetupKind::ApiKey,
        },
        "anthropic" => KnownProviderProtocol {
            provider_id: "anthropic".to_string(),
            protocol: ProviderProtocol::AnthropicMessages,
            default_endpoint: Some("https://api.anthropic.com/v1"),
            setup_kind: KnownProviderSetupKind::ApiKey,
        },
        "google" | "gemini" | "google-ai" | "google-ai-studio" => KnownProviderProtocol {
            provider_id: "google".to_string(),
            protocol: ProviderProtocol::GeminiGenerateContent,
            default_endpoint: Some("https://generativelanguage.googleapis.com/v1beta"),
            setup_kind: KnownProviderSetupKind::ApiKey,
        },
        "deepseek" => KnownProviderProtocol {
            provider_id: "deepseek".to_string(),
            protocol: ProviderProtocol::DeepSeekChatCompletions,
            default_endpoint: Some("https://api.deepseek.com"),
            setup_kind: KnownProviderSetupKind::ApiKey,
        },
        "ollama" => KnownProviderProtocol {
            provider_id: "ollama".to_string(),
            protocol: ProviderProtocol::OllamaOpenAICompatible,
            default_endpoint: Some("http://localhost:11434/v1"),
            setup_kind: KnownProviderSetupKind::LocalOpenAICompatible,
        },
        "llamacpp" | "llama-cpp" | "llama.cpp" => KnownProviderProtocol {
            provider_id: "llama.cpp".to_string(),
            protocol: ProviderProtocol::OpenAICompatible,
            default_endpoint: Some("http://localhost:8080/v1"),
            setup_kind: KnownProviderSetupKind::LocalOpenAICompatible,
        },
        "hermes" | "hermes-agent" | "nous-hermes-agent" => KnownProviderProtocol {
            provider_id: "hermes-agent".to_string(),
            protocol: ProviderProtocol::OpenAICompatible,
            default_endpoint: Some("http://localhost:8642/v1"),
            setup_kind: KnownProviderSetupKind::LocalOpenAICompatible,
        },
        "lmstudio" | "lm-studio" | "lm_studio" => KnownProviderProtocol {
            provider_id: "lmstudio".to_string(),
            protocol: ProviderProtocol::OpenAICompatible,
            default_endpoint: Some("http://localhost:1234/v1"),
            setup_kind: KnownProviderSetupKind::LocalOpenAICompatible,
        },
        "openrouter" => KnownProviderProtocol {
            provider_id: normalized,
            protocol: ProviderProtocol::OpenAICompatible,
            default_endpoint: Some("https://openrouter.ai/api/v1"),
            setup_kind: KnownProviderSetupKind::ApiKey,
        },
        "groq" => KnownProviderProtocol {
            provider_id: normalized,
            protocol: ProviderProtocol::OpenAICompatible,
            default_endpoint: Some("https://api.groq.com/openai/v1"),
            setup_kind: KnownProviderSetupKind::ApiKey,
        },
        "together" | "together-ai" | "togetherai" => KnownProviderProtocol {
            provider_id: normalized,
            protocol: ProviderProtocol::OpenAICompatible,
            default_endpoint: Some("https://api.together.xyz/v1"),
            setup_kind: KnownProviderSetupKind::ApiKey,
        },
        "qwen" | "dashscope" | "alibaba" => KnownProviderProtocol {
            provider_id: normalized,
            protocol: ProviderProtocol::OpenAICompatible,
            default_endpoint: Some("https://dashscope-intl.aliyuncs.com/compatible-mode/v1"),
            setup_kind: KnownProviderSetupKind::ApiKey,
        },
        "alibaba-cn" => KnownProviderProtocol {
            provider_id: normalized,
            protocol: ProviderProtocol::OpenAICompatible,
            default_endpoint: Some("https://dashscope.aliyuncs.com/compatible-mode/v1"),
            setup_kind: KnownProviderSetupKind::ApiKey,
        },
        "alibaba-coding-plan" => KnownProviderProtocol {
            provider_id: normalized,
            protocol: ProviderProtocol::OpenAICompatible,
            default_endpoint: Some("https://coding-intl.dashscope.aliyuncs.com/v1"),
            setup_kind: KnownProviderSetupKind::ApiKey,
        },
        "alibaba-coding-plan-cn" => KnownProviderProtocol {
            provider_id: normalized,
            protocol: ProviderProtocol::OpenAICompatible,
            default_endpoint: Some("https://coding.dashscope.aliyuncs.com/v1"),
            setup_kind: KnownProviderSetupKind::ApiKey,
        },
        "xai" => KnownProviderProtocol {
            provider_id: normalized,
            protocol: ProviderProtocol::OpenAICompatible,
            default_endpoint: Some("https://api.x.ai/v1"),
            setup_kind: KnownProviderSetupKind::ApiKey,
        },
        "mistral" => KnownProviderProtocol {
            provider_id: normalized,
            protocol: ProviderProtocol::OpenAICompatible,
            default_endpoint: Some("https://api.mistral.ai/v1"),
            setup_kind: KnownProviderSetupKind::ApiKey,
        },
        "cohere" => KnownProviderProtocol {
            provider_id: normalized,
            protocol: ProviderProtocol::OpenAICompatible,
            default_endpoint: Some("https://api.cohere.ai/compatibility/v1"),
            setup_kind: KnownProviderSetupKind::ApiKey,
        },
        "sakana" | "sakana-ai" | "fugu" => KnownProviderProtocol {
            provider_id: "sakana".to_string(),
            protocol: ProviderProtocol::OpenAICompatible,
            default_endpoint: Some("https://api.sakana.ai/v1"),
            setup_kind: KnownProviderSetupKind::ApiKey,
        },
        _ => return None,
    })
}

pub(crate) fn api_key_for_provider_id<'a>(
    api_keys: &'a ApiKeys,
    provider_id: &str,
) -> Option<&'a str> {
    let normalized = normalize_provider_id(provider_id);
    match normalized.as_str() {
        "openai" => api_keys.openai.as_deref(),
        "nvidia" | "nim" | "nvidia-nim" => api_keys.nvidia.as_deref(),
        "anthropic" | "claude" => api_keys.anthropic.as_deref(),
        "google" | "gemini" | "google-ai" | "google-ai-studio" => api_keys.google.as_deref(),
        "ollama" => api_keys.ollama.as_deref(),
        "openrouter" => api_keys.open_router.as_deref(),
        "deepseek" => api_keys.deepseek.as_deref(),
        "groq" => api_keys.groq.as_deref(),
        "together" | "together-ai" | "togetherai" => api_keys.together.as_deref(),
        "qwen"
        | "dashscope"
        | "alibaba"
        | "alibaba-cn"
        | "alibaba-coding-plan"
        | "alibaba-coding-plan-cn" => api_keys.qwen.as_deref(),
        "xai" | "x-ai" => api_keys.xai.as_deref(),
        "mistral" => api_keys.mistral.as_deref(),
        "cohere" => api_keys.cohere.as_deref(),
        "sakana" | "sakana-ai" | "fugu" => api_keys.sakana.as_deref(),
        _ => api_keys.custom_key(&normalized),
    }
    .map(str::trim)
    .filter(|key| !key.is_empty())
}

pub(crate) fn normalize_provider_id(provider_id: &str) -> String {
    provider_id
        .trim()
        .to_ascii_lowercase()
        .replace(['_', ' '], "-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_native_provider_protocols_explicitly() {
        assert_eq!(
            known_provider_protocol("anthropic").map(|provider| provider.protocol),
            Some(ProviderProtocol::AnthropicMessages)
        );
        assert_eq!(
            known_provider_protocol("google").map(|provider| provider.protocol),
            Some(ProviderProtocol::GeminiGenerateContent)
        );
        assert_eq!(
            known_provider_protocol("deepseek").map(|provider| provider.protocol),
            Some(ProviderProtocol::DeepSeekChatCompletions)
        );
        assert_eq!(ProviderProtocol::OllamaNative.label(), "Ollama Cloud");
    }

    #[test]
    fn unknown_provider_does_not_guess_protocol() {
        assert!(known_provider_protocol("some-model-lab").is_none());
    }

    #[test]
    fn classifies_known_provider_setup_kind() {
        assert_eq!(
            known_provider_protocol("ollama").map(|provider| provider.setup_kind),
            Some(KnownProviderSetupKind::LocalOpenAICompatible)
        );
        assert_eq!(
            known_provider_protocol("hermes").map(|provider| provider.setup_kind),
            Some(KnownProviderSetupKind::LocalOpenAICompatible)
        );
        assert_eq!(
            known_provider_protocol("openai").map(|provider| provider.setup_kind),
            Some(KnownProviderSetupKind::ApiKey)
        );
        assert_eq!(
            known_provider_protocol("togetherai").map(|provider| provider.setup_kind),
            Some(KnownProviderSetupKind::ApiKey)
        );
    }

    #[test]
    fn native_provider_defaults_match_request_planner_bases() {
        assert_eq!(
            known_provider_protocol("nvidia").and_then(|provider| provider.default_endpoint),
            Some("https://integrate.api.nvidia.com/v1")
        );
        assert_eq!(
            known_provider_protocol("anthropic").and_then(|provider| provider.default_endpoint),
            Some("https://api.anthropic.com/v1")
        );
        assert_eq!(
            known_provider_protocol("google").and_then(|provider| provider.default_endpoint),
            Some("https://generativelanguage.googleapis.com/v1beta")
        );
        assert_eq!(
            known_provider_protocol("deepseek").and_then(|provider| provider.default_endpoint),
            Some("https://api.deepseek.com")
        );
        assert_eq!(
            known_provider_protocol("openrouter").and_then(|provider| provider.default_endpoint),
            Some("https://openrouter.ai/api/v1")
        );
        assert_eq!(
            known_provider_protocol("groq").and_then(|provider| provider.default_endpoint),
            Some("https://api.groq.com/openai/v1")
        );
        assert_eq!(
            known_provider_protocol("togetherai").and_then(|provider| provider.default_endpoint),
            Some("https://api.together.xyz/v1")
        );
        assert_eq!(
            known_provider_protocol("alibaba").and_then(|provider| provider.default_endpoint),
            Some("https://dashscope-intl.aliyuncs.com/compatible-mode/v1")
        );
        assert_eq!(
            known_provider_protocol("alibaba-cn").and_then(|provider| provider.default_endpoint),
            Some("https://dashscope.aliyuncs.com/compatible-mode/v1")
        );
        assert_eq!(
            known_provider_protocol("alibaba-coding-plan")
                .and_then(|provider| provider.default_endpoint),
            Some("https://coding-intl.dashscope.aliyuncs.com/v1")
        );
        assert_eq!(
            known_provider_protocol("alibaba-coding-plan-cn")
                .and_then(|provider| provider.default_endpoint),
            Some("https://coding.dashscope.aliyuncs.com/v1")
        );
        assert_eq!(
            known_provider_protocol("xai").and_then(|provider| provider.default_endpoint),
            Some("https://api.x.ai/v1")
        );
        assert_eq!(
            known_provider_protocol("mistral").and_then(|provider| provider.default_endpoint),
            Some("https://api.mistral.ai/v1")
        );
        assert_eq!(
            known_provider_protocol("cohere").and_then(|provider| provider.default_endpoint),
            Some("https://api.cohere.ai/compatibility/v1")
        );
        assert_eq!(
            known_provider_protocol("sakana").and_then(|provider| provider.default_endpoint),
            Some("https://api.sakana.ai/v1")
        );
        assert_eq!(
            known_provider_protocol("fugu").and_then(|provider| provider.default_endpoint),
            Some("https://api.sakana.ai/v1")
        );
        assert_eq!(
            known_provider_protocol("hermes-agent").and_then(|provider| provider.default_endpoint),
            Some("http://localhost:8642/v1")
        );
    }

    #[test]
    fn selects_api_keys_for_known_provider_aliases() {
        let keys = ApiKeys {
            openai: Some("sk-openai".to_string()),
            nvidia: Some("nvidia-key".to_string()),
            anthropic: Some("sk-ant".to_string()),
            google: Some("google-key".to_string()),
            ollama: Some("ollama-key".to_string()),
            open_router: Some("openrouter-key".to_string()),
            deepseek: Some("deepseek-key".to_string()),
            groq: Some("groq-key".to_string()),
            together: Some("together-key".to_string()),
            qwen: Some("qwen-key".to_string()),
            xai: Some("xai-key".to_string()),
            mistral: Some("mistral-key".to_string()),
            cohere: Some("cohere-key".to_string()),
            sakana: Some("sakana-key".to_string()),
            ..ApiKeys::default()
        };

        assert_eq!(api_key_for_provider_id(&keys, "openai"), Some("sk-openai"));
        assert_eq!(api_key_for_provider_id(&keys, "nvidia"), Some("nvidia-key"));
        assert_eq!(api_key_for_provider_id(&keys, "claude"), Some("sk-ant"));
        assert_eq!(
            api_key_for_provider_id(&keys, "google-ai"),
            Some("google-key")
        );
        assert_eq!(api_key_for_provider_id(&keys, "ollama"), Some("ollama-key"));
        assert_eq!(
            api_key_for_provider_id(&keys, "openrouter"),
            Some("openrouter-key")
        );
        assert_eq!(
            api_key_for_provider_id(&keys, "deepseek"),
            Some("deepseek-key")
        );
        assert_eq!(api_key_for_provider_id(&keys, "groq"), Some("groq-key"));
        assert_eq!(
            api_key_for_provider_id(&keys, "togetherai"),
            Some("together-key")
        );
        assert_eq!(
            api_key_for_provider_id(&keys, "alibaba-cn"),
            Some("qwen-key")
        );
        assert_eq!(api_key_for_provider_id(&keys, "x-ai"), Some("xai-key"));
        assert_eq!(
            api_key_for_provider_id(&keys, "mistral"),
            Some("mistral-key")
        );
        assert_eq!(api_key_for_provider_id(&keys, "cohere"), Some("cohere-key"));
        assert_eq!(api_key_for_provider_id(&keys, "sakana"), Some("sakana-key"));
        assert_eq!(api_key_for_provider_id(&keys, "fugu"), Some("sakana-key"));
        assert_eq!(api_key_for_provider_id(&keys, "unknown"), None);
    }

    #[test]
    fn selects_custom_api_keys_for_normalized_provider_ids() {
        let mut keys = ApiKeys::default();
        keys.custom
            .insert("custom-provider".to_string(), "custom-key".to_string());

        assert_eq!(
            api_key_for_provider_id(&keys, "Custom Provider"),
            Some("custom-key")
        );
    }
}
