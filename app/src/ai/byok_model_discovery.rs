use crate::ai::{
    provider_protocols::{known_provider_protocol, ProviderProtocol},
    provider_templates::{ProviderTemplate, ProviderTemplateCapabilities, ProviderTemplateKind},
};
use ai::api_keys::ApiKeys;
use serde::Deserialize;
use std::collections::HashSet;
use std::time::Duration;

const BYOK_DISCOVERY_TIMEOUT: Duration = Duration::from_secs(8);
const DEFAULT_MAX_DISCOVERED_MODELS_PER_PROVIDER: usize = 100;
const OLLAMA_CLOUD_API_ENDPOINT: &str = "https://ollama.com/api";
const OPENROUTER_MAX_DISCOVERED_MODELS: usize = 60;
const QWEN_CODING_PLAN_MODELS: &[&str] = &[
    "qwen3.5-plus",
    "qwen3.6-plus",
    "qwen3.7-plus",
    "qwen3-coder-plus",
    "qwen3-coder-next",
    "qwen3-max-2026-01-23",
    "glm-5",
    "glm-4.7",
    "kimi-k2.5",
    "MiniMax-M2.5",
];

#[derive(Clone)]
struct ProviderDiscoveryConfig {
    provider_id: &'static str,
    provider_name: &'static str,
    key: Option<String>,
    requires_key: bool,
    max_models: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DiscoveredModel {
    id: String,
    name: String,
    endpoint: Option<String>,
    protocol: Option<ProviderProtocol>,
}

#[derive(Deserialize)]
struct OpenAIModelList {
    data: Vec<OpenAIModel>,
}

#[derive(Deserialize)]
struct OpenAIModel {
    id: String,
}

#[derive(Deserialize)]
struct GeminiModelList {
    models: Vec<GeminiModel>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiModel {
    name: String,
    display_name: Option<String>,
}

#[derive(Deserialize)]
struct OllamaTagList {
    models: Vec<OllamaTagModel>,
}

#[derive(Deserialize)]
struct OllamaTagModel {
    name: String,
    model: Option<String>,
}

pub(crate) async fn discover_provider_templates(api_keys: ApiKeys) -> Vec<ProviderTemplate> {
    let Ok(client) = reqwest::Client::builder()
        .timeout(BYOK_DISCOVERY_TIMEOUT)
        .build()
    else {
        return Vec::new();
    };

    let mut templates = Vec::new();
    for config in provider_discovery_configs(api_keys) {
        let api_key = config
            .key
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(str::to_string);

        if config.requires_key && api_key.is_none() {
            continue;
        }

        match discover_provider_models(&client, &config, api_key.as_deref()).await {
            Ok(models) => templates.extend(
                models
                    .into_iter()
                    .take(config.max_models)
                    .map(|model| provider_template_from_discovered_model(&config, model)),
            ),
            Err(error) => {
                log::debug!(
                    "BYOK model discovery failed for {}: {error}",
                    config.provider_name
                );
            }
        }
    }

    dedupe_templates(templates)
}

fn provider_discovery_configs(api_keys: ApiKeys) -> Vec<ProviderDiscoveryConfig> {
    let qwen_is_coding_plan = api_keys
        .qwen
        .as_deref()
        .is_some_and(|key| key.trim().starts_with("sk-sp-"));
    vec![
        ProviderDiscoveryConfig {
            provider_id: "openai",
            provider_name: "OpenAI",
            key: api_keys.openai,
            requires_key: true,
            max_models: DEFAULT_MAX_DISCOVERED_MODELS_PER_PROVIDER,
        },
        ProviderDiscoveryConfig {
            provider_id: "nvidia",
            provider_name: "NVIDIA",
            key: api_keys.nvidia,
            requires_key: true,
            max_models: DEFAULT_MAX_DISCOVERED_MODELS_PER_PROVIDER,
        },
        ProviderDiscoveryConfig {
            provider_id: "ollama",
            provider_name: "Ollama",
            key: api_keys.ollama,
            requires_key: false,
            max_models: DEFAULT_MAX_DISCOVERED_MODELS_PER_PROVIDER,
        },
        ProviderDiscoveryConfig {
            provider_id: "anthropic",
            provider_name: "Anthropic",
            key: api_keys.anthropic,
            requires_key: true,
            max_models: DEFAULT_MAX_DISCOVERED_MODELS_PER_PROVIDER,
        },
        ProviderDiscoveryConfig {
            provider_id: "google",
            provider_name: "Google",
            key: api_keys.google,
            requires_key: true,
            max_models: DEFAULT_MAX_DISCOVERED_MODELS_PER_PROVIDER,
        },
        ProviderDiscoveryConfig {
            provider_id: "openrouter",
            provider_name: "OpenRouter",
            key: api_keys.open_router,
            requires_key: true,
            max_models: OPENROUTER_MAX_DISCOVERED_MODELS,
        },
        ProviderDiscoveryConfig {
            provider_id: "deepseek",
            provider_name: "DeepSeek",
            key: api_keys.deepseek,
            requires_key: true,
            max_models: DEFAULT_MAX_DISCOVERED_MODELS_PER_PROVIDER,
        },
        ProviderDiscoveryConfig {
            provider_id: "groq",
            provider_name: "Groq",
            key: api_keys.groq,
            requires_key: true,
            max_models: DEFAULT_MAX_DISCOVERED_MODELS_PER_PROVIDER,
        },
        ProviderDiscoveryConfig {
            provider_id: "together",
            provider_name: "Together",
            key: api_keys.together,
            requires_key: true,
            max_models: DEFAULT_MAX_DISCOVERED_MODELS_PER_PROVIDER,
        },
        ProviderDiscoveryConfig {
            provider_id: if qwen_is_coding_plan {
                "alibaba-coding-plan"
            } else {
                "qwen"
            },
            provider_name: if qwen_is_coding_plan {
                "Alibaba Coding Plan"
            } else {
                "Alibaba / Qwen"
            },
            key: api_keys.qwen,
            requires_key: true,
            max_models: DEFAULT_MAX_DISCOVERED_MODELS_PER_PROVIDER,
        },
        ProviderDiscoveryConfig {
            provider_id: "xai",
            provider_name: "xAI",
            key: api_keys.xai,
            requires_key: true,
            max_models: DEFAULT_MAX_DISCOVERED_MODELS_PER_PROVIDER,
        },
        ProviderDiscoveryConfig {
            provider_id: "mistral",
            provider_name: "Mistral",
            key: api_keys.mistral,
            requires_key: true,
            max_models: DEFAULT_MAX_DISCOVERED_MODELS_PER_PROVIDER,
        },
        ProviderDiscoveryConfig {
            provider_id: "cohere",
            provider_name: "Cohere",
            key: api_keys.cohere,
            requires_key: true,
            max_models: DEFAULT_MAX_DISCOVERED_MODELS_PER_PROVIDER,
        },
        ProviderDiscoveryConfig {
            provider_id: "sakana",
            provider_name: "Sakana",
            key: api_keys.sakana,
            requires_key: true,
            max_models: DEFAULT_MAX_DISCOVERED_MODELS_PER_PROVIDER,
        },
    ]
}

async fn discover_provider_models(
    client: &reqwest::Client,
    config: &ProviderDiscoveryConfig,
    api_key: Option<&str>,
) -> anyhow::Result<Vec<DiscoveredModel>> {
    // Coding Plan publishes a versioned model template rather than a model-list API.
    // Keep its picker usable without probing the incompatible standard DashScope endpoint.
    if config.provider_id == "alibaba-coding-plan" {
        return Ok(qwen_coding_plan_models());
    }

    if config.provider_id == "ollama" {
        if let Some(api_key) = api_key {
            match fetch_ollama_native_models(client, OLLAMA_CLOUD_API_ENDPOINT, api_key).await {
                Ok(models) => return Ok(models),
                Err(error) => {
                    log::debug!(
                        "Ollama Cloud model discovery failed; retrying local endpoint: {error}"
                    );
                }
            }
        }
    }

    let known = known_provider_protocol(config.provider_id)
        .ok_or_else(|| anyhow::anyhow!("provider protocol is not known"))?;
    let endpoint = known
        .default_endpoint
        .ok_or_else(|| anyhow::anyhow!("provider endpoint is not known"))?
        .trim_end_matches('/');

    match known.protocol {
        ProviderProtocol::GeminiGenerateContent => {
            let api_key = api_key.ok_or_else(|| anyhow::anyhow!("provider API key missing"))?;
            let response = client
                .get(format!("{endpoint}/models"))
                .header("x-goog-api-key", api_key)
                .send()
                .await?
                .error_for_status()?
                .json::<GeminiModelList>()
                .await?;
            Ok(response
                .models
                .into_iter()
                .map(|model| {
                    let name = model.display_name.unwrap_or_else(|| model.name.clone());
                    DiscoveredModel {
                        id: model.name,
                        name,
                        endpoint: None,
                        protocol: None,
                    }
                })
                .collect())
        }
        ProviderProtocol::AnthropicMessages => {
            let api_key = api_key.ok_or_else(|| anyhow::anyhow!("provider API key missing"))?;
            let response = client
                .get(format!("{endpoint}/models"))
                .header("x-api-key", api_key)
                .header("anthropic-version", "2023-06-01")
                .send()
                .await?
                .error_for_status()?
                .json::<OpenAIModelList>()
                .await?;
            Ok(openai_models(response))
        }
        ProviderProtocol::OpenAIChatCompletions
        | ProviderProtocol::OpenAIResponses
        | ProviderProtocol::DeepSeekChatCompletions
        | ProviderProtocol::OpenAICompatible => {
            fetch_openai_compatible_models(client, endpoint, api_key).await
        }
        ProviderProtocol::OllamaOpenAICompatible => {
            discover_ollama_models(client, endpoint, api_key).await
        }
        ProviderProtocol::OllamaNative => {
            let api_key = api_key.ok_or_else(|| anyhow::anyhow!("provider API key missing"))?;
            fetch_ollama_native_models(client, endpoint, api_key).await
        }
    }
}

fn qwen_coding_plan_models() -> Vec<DiscoveredModel> {
    QWEN_CODING_PLAN_MODELS
        .iter()
        .map(|model| DiscoveredModel {
            id: (*model).to_string(),
            name: (*model).to_string(),
            endpoint: None,
            protocol: None,
        })
        .collect()
}

async fn fetch_ollama_native_models(
    client: &reqwest::Client,
    endpoint: &str,
    api_key: &str,
) -> anyhow::Result<Vec<DiscoveredModel>> {
    let response = client
        .get(format!("{}/tags", endpoint.trim_end_matches('/')))
        .bearer_auth(api_key)
        .send()
        .await?
        .error_for_status()?
        .json::<OllamaTagList>()
        .await?;

    Ok(ollama_native_models(response, endpoint))
}

async fn discover_ollama_models(
    client: &reqwest::Client,
    endpoint: &str,
    api_key: Option<&str>,
) -> anyhow::Result<Vec<DiscoveredModel>> {
    if let Some(api_key) = api_key {
        match fetch_openai_compatible_models(client, endpoint, Some(api_key)).await {
            Ok(models) => Ok(models),
            Err(auth_error) => {
                log::debug!(
                    "Ollama model discovery with bearer auth failed; retrying without auth: {auth_error}"
                );
                fetch_openai_compatible_models(client, endpoint, None).await
            }
        }
    } else {
        fetch_openai_compatible_models(client, endpoint, None).await
    }
}

async fn fetch_openai_compatible_models(
    client: &reqwest::Client,
    endpoint: &str,
    api_key: Option<&str>,
) -> anyhow::Result<Vec<DiscoveredModel>> {
    let mut request = client.get(format!("{endpoint}/models"));
    if let Some(api_key) = api_key {
        request = request.bearer_auth(api_key);
    }

    let response = request
        .send()
        .await?
        .error_for_status()?
        .json::<OpenAIModelList>()
        .await?;
    Ok(openai_models(response))
}

fn openai_models(response: OpenAIModelList) -> Vec<DiscoveredModel> {
    response
        .data
        .into_iter()
        .map(|model| DiscoveredModel {
            name: model.id.clone(),
            id: model.id,
            endpoint: None,
            protocol: None,
        })
        .collect()
}

fn ollama_native_models(response: OllamaTagList, endpoint: &str) -> Vec<DiscoveredModel> {
    response
        .models
        .into_iter()
        .filter_map(|model| {
            let id = ollama_native_request_model_id(
                model.model.as_deref().unwrap_or(model.name.as_str()),
            );
            if id.trim().is_empty() {
                return None;
            }
            Some(DiscoveredModel {
                name: model.name,
                id,
                endpoint: Some(endpoint.trim_end_matches('/').to_string()),
                protocol: Some(ProviderProtocol::OllamaNative),
            })
        })
        .collect()
}

fn ollama_native_request_model_id(model_id: &str) -> String {
    model_id
        .trim()
        .strip_suffix("-cloud")
        .unwrap_or_else(|| model_id.trim())
        .to_string()
}

fn provider_template_from_discovered_model(
    config: &ProviderDiscoveryConfig,
    model: DiscoveredModel,
) -> ProviderTemplate {
    let known = known_provider_protocol(config.provider_id)
        .expect("provider discovery configs use known providers");
    let protocol = model.protocol.unwrap_or(known.protocol);
    ProviderTemplate {
        id: format!("api_key:{}:{}", known.provider_id, model.id),
        provider_id: known.provider_id,
        provider_name: config.provider_name.to_string(),
        model_id: model.id,
        model_name: model.name,
        kind: ProviderTemplateKind::ApiKey,
        endpoint: model.endpoint,
        docs_url: None,
        protocol: Some(protocol),
        capabilities: ProviderTemplateCapabilities::default(),
    }
}

fn dedupe_templates(templates: Vec<ProviderTemplate>) -> Vec<ProviderTemplate> {
    let mut seen = HashSet::new();
    templates
        .into_iter()
        .filter(|template| seen.insert(template.id.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn creates_provider_template_for_discovered_ollama_model() {
        let template = provider_template_from_discovered_model(
            &ProviderDiscoveryConfig {
                provider_id: "ollama",
                provider_name: "Ollama",
                key: Some("ollama-key".to_string()),
                requires_key: false,
                max_models: DEFAULT_MAX_DISCOVERED_MODELS_PER_PROVIDER,
            },
            DiscoveredModel {
                id: "qwen2.5-coder:7b".to_string(),
                name: "qwen2.5-coder:7b".to_string(),
                endpoint: None,
                protocol: None,
            },
        );

        assert_eq!(template.id, "api_key:ollama:qwen2.5-coder:7b");
        assert_eq!(template.provider_id, "ollama");
        assert_eq!(template.provider_name, "Ollama");
        assert_eq!(
            template.protocol,
            Some(ProviderProtocol::OllamaOpenAICompatible)
        );
        assert_eq!(template.kind, ProviderTemplateKind::ApiKey);
    }

    #[test]
    fn parses_openai_compatible_model_lists() {
        let response: OpenAIModelList = serde_json::from_str(
            r#"{
                "data": [
                    { "id": "gpt-5-mini" },
                    { "id": "qwen/qwen3-coder" }
                ]
            }"#,
        )
        .expect("model list");

        assert_eq!(
            openai_models(response),
            vec![
                DiscoveredModel {
                    id: "gpt-5-mini".to_string(),
                    name: "gpt-5-mini".to_string(),
                    endpoint: None,
                    protocol: None,
                },
                DiscoveredModel {
                    id: "qwen/qwen3-coder".to_string(),
                    name: "qwen/qwen3-coder".to_string(),
                    endpoint: None,
                    protocol: None,
                },
            ]
        );
    }

    #[test]
    fn parses_ollama_cloud_model_lists() {
        let response: OllamaTagList = serde_json::from_str(
            r#"{
                "models": [
                    { "name": "gpt-oss:120b-cloud", "model": "gpt-oss:120b-cloud" },
                    { "name": "qwen3-coder:480b-cloud" },
                    { "name": "glm-4.7", "model": "glm-4.7" }
                ]
            }"#,
        )
        .expect("model list");

        assert_eq!(
            ollama_native_models(response, "https://ollama.com/api/"),
            vec![
                DiscoveredModel {
                    id: "gpt-oss:120b".to_string(),
                    name: "gpt-oss:120b-cloud".to_string(),
                    endpoint: Some("https://ollama.com/api".to_string()),
                    protocol: Some(ProviderProtocol::OllamaNative),
                },
                DiscoveredModel {
                    id: "qwen3-coder:480b".to_string(),
                    name: "qwen3-coder:480b-cloud".to_string(),
                    endpoint: Some("https://ollama.com/api".to_string()),
                    protocol: Some(ProviderProtocol::OllamaNative),
                },
                DiscoveredModel {
                    id: "glm-4.7".to_string(),
                    name: "glm-4.7".to_string(),
                    endpoint: Some("https://ollama.com/api".to_string()),
                    protocol: Some(ProviderProtocol::OllamaNative),
                },
            ]
        );
    }

    #[test]
    fn creates_provider_template_for_discovered_ollama_cloud_model() {
        let template = provider_template_from_discovered_model(
            &ProviderDiscoveryConfig {
                provider_id: "ollama",
                provider_name: "Ollama",
                key: Some("ollama-key".to_string()),
                requires_key: false,
                max_models: DEFAULT_MAX_DISCOVERED_MODELS_PER_PROVIDER,
            },
            DiscoveredModel {
                id: "gpt-oss:120b-cloud".to_string(),
                name: "gpt-oss:120b-cloud".to_string(),
                endpoint: Some(OLLAMA_CLOUD_API_ENDPOINT.to_string()),
                protocol: Some(ProviderProtocol::OllamaNative),
            },
        );

        assert_eq!(template.id, "api_key:ollama:gpt-oss:120b-cloud");
        assert_eq!(
            template.endpoint.as_deref(),
            Some(OLLAMA_CLOUD_API_ENDPOINT)
        );
        assert_eq!(template.protocol, Some(ProviderProtocol::OllamaNative));
        assert!(template.requires_api_key());
    }

    #[test]
    fn dedupes_provider_templates_by_id() {
        let config = ProviderDiscoveryConfig {
            provider_id: "openai",
            provider_name: "OpenAI",
            key: Some("sk-test".to_string()),
            requires_key: true,
            max_models: DEFAULT_MAX_DISCOVERED_MODELS_PER_PROVIDER,
        };
        let template = provider_template_from_discovered_model(
            &config,
            DiscoveredModel {
                id: "gpt-5-mini".to_string(),
                name: "GPT-5 mini".to_string(),
                endpoint: None,
                protocol: None,
            },
        );

        assert_eq!(dedupe_templates(vec![template.clone(), template]).len(), 1);
    }

    #[tokio::test]
    async fn ollama_discovery_retries_without_auth() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind test server");
        let endpoint = format!("http://{}", listener.local_addr().expect("local addr"));

        std::thread::spawn(move || {
            for request_index in 0..2 {
                let (mut stream, _) = listener.accept().expect("accept request");
                let mut buffer = [0; 4096];
                let read = stream.read(&mut buffer).expect("read request");
                let request = String::from_utf8_lossy(&buffer[..read]);
                let request_lowercase = request.to_ascii_lowercase();
                if request_index == 0 {
                    assert!(request_lowercase.contains("authorization: bearer ollama-key"));
                    write_response(&mut stream, 401, r#"{"error":"auth unsupported"}"#);
                } else {
                    assert!(!request_lowercase.contains("authorization:"));
                    write_response(&mut stream, 200, r#"{"data":[{"id":"qwen2.5-coder:7b"}]}"#);
                }
            }
        });

        let models = discover_ollama_models(&reqwest::Client::new(), &endpoint, Some("ollama-key"))
            .await
            .expect("models");

        assert_eq!(
            models,
            vec![DiscoveredModel {
                id: "qwen2.5-coder:7b".to_string(),
                name: "qwen2.5-coder:7b".to_string(),
                endpoint: None,
                protocol: None,
            }]
        );
    }

    #[tokio::test]
    async fn ollama_discovery_can_run_without_key() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind test server");
        let endpoint = format!("http://{}", listener.local_addr().expect("local addr"));

        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept request");
            let mut buffer = [0; 4096];
            let read = stream.read(&mut buffer).expect("read request");
            let request = String::from_utf8_lossy(&buffer[..read]);
            assert!(!request.to_ascii_lowercase().contains("authorization:"));
            write_response(&mut stream, 200, r#"{"data":[{"id":"llama3.1:8b"}]}"#);
        });

        let models = discover_ollama_models(&reqwest::Client::new(), &endpoint, None)
            .await
            .expect("models");

        assert_eq!(
            models,
            vec![DiscoveredModel {
                id: "llama3.1:8b".to_string(),
                name: "llama3.1:8b".to_string(),
                endpoint: None,
                protocol: None,
            }]
        );
    }

    #[test]
    fn openrouter_discovery_is_capped() {
        let keys = ApiKeys {
            open_router: Some("sk-or-test".to_string()),
            ..Default::default()
        };
        let config = provider_discovery_configs(keys)
            .into_iter()
            .find(|config| config.provider_id == "openrouter")
            .expect("openrouter config");

        assert_eq!(config.max_models, OPENROUTER_MAX_DISCOVERED_MODELS);
    }

    #[test]
    fn coding_plan_key_uses_plan_provider_and_models() {
        let keys = ApiKeys {
            qwen: Some(" sk-sp-test ".to_string()),
            ..Default::default()
        };
        let config = provider_discovery_configs(keys)
            .into_iter()
            .find(|config| config.provider_id == "alibaba-coding-plan")
            .expect("coding plan config");

        assert_eq!(config.provider_name, "Alibaba Coding Plan");
        assert!(qwen_coding_plan_models()
            .iter()
            .any(|model| model.id == "qwen3-coder-plus"));
    }

    #[test]
    fn standard_qwen_key_keeps_standard_provider() {
        let keys = ApiKeys {
            qwen: Some("sk-standard-test".to_string()),
            ..Default::default()
        };
        let config = provider_discovery_configs(keys)
            .into_iter()
            .find(|config| config.provider_id == "qwen")
            .expect("standard Qwen config");

        assert_eq!(config.provider_name, "Alibaba / Qwen");
    }

    fn write_response(stream: &mut std::net::TcpStream, status: u16, body: &str) {
        let reason = if status == 200 { "OK" } else { "Unauthorized" };
        let response = format!(
            "HTTP/1.1 {status} {reason}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        stream
            .write_all(response.as_bytes())
            .expect("write response");
    }
}
