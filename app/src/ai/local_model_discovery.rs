use std::collections::HashMap;
use std::time::Duration;

use serde::Deserialize;

use crate::ai::llms::{LLMInfo, LLMProvider, LLMUsageMetadata};

pub const OLLAMA_BASE_URL: &str = "http://localhost:11434/v1";
pub const LLAMA_CPP_BASE_URL: &str = "http://localhost:8080/v1";
pub const HERMES_AGENT_BASE_URL: &str = "http://localhost:8642/v1";
const LOCAL_BACKEND_PROBE_TIMEOUT: Duration = Duration::from_millis(1200);

fn local_backend_probe_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(LOCAL_BACKEND_PROBE_TIMEOUT)
        .build()
        .expect("local backend probe client should be constructible")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalBackendKind {
    Ollama,
    LlamaCpp,
    HermesAgent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalBackendStatus {
    pub kind: LocalBackendKind,
    pub display_name: &'static str,
    pub base_url: String,
    pub model_id_hint: &'static str,
    pub setup_hint: &'static str,
    pub enabled: bool,
    pub reachable: bool,
    pub models: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalBackendConfig {
    pub kind: LocalBackendKind,
    pub base_url: String,
    pub api_key: Option<String>,
    pub enabled: bool,
}

struct KnownLocalBackend {
    kind: LocalBackendKind,
    display_name: &'static str,
    base_url: &'static str,
    model_id_hint: &'static str,
    setup_hint: &'static str,
}

const KNOWN_LOCAL_BACKENDS: [KnownLocalBackend; 3] = [
    KnownLocalBackend {
        kind: LocalBackendKind::Ollama,
        display_name: "Ollama",
        base_url: OLLAMA_BASE_URL,
        model_id_hint: "ollama:<model>",
        setup_hint: "Install Ollama, then run `ollama pull qwen2.5-coder:7b` and `ollama serve`.",
    },
    KnownLocalBackend {
        kind: LocalBackendKind::LlamaCpp,
        display_name: "llama.cpp",
        base_url: LLAMA_CPP_BASE_URL,
        model_id_hint: "llama.cpp:<model>",
        setup_hint: "Install llama-server, download a GGUF model, then run `llama-server -m <model.gguf> --port 8080`.",
    },
    KnownLocalBackend {
        kind: LocalBackendKind::HermesAgent,
        display_name: "Hermes Agent",
        base_url: HERMES_AGENT_BASE_URL,
        model_id_hint: "hermes-agent:<profile>",
        setup_hint: "Install Hermes Agent, set API_SERVER_ENABLED=true, then run `hermes gateway`.",
    },
];

impl LocalBackendKind {
    fn known(self) -> &'static KnownLocalBackend {
        KNOWN_LOCAL_BACKENDS
            .iter()
            .find(|backend| backend.kind == self)
            .expect("known local backend kind")
    }

    fn model_id_prefix(self) -> &'static str {
        match self {
            Self::Ollama => "ollama:",
            Self::LlamaCpp => "llama.cpp:",
            Self::HermesAgent => "hermes-agent:",
        }
    }
}

#[derive(Deserialize)]
struct ModelList {
    data: Vec<ModelObject>,
}

#[derive(Deserialize)]
struct ModelObject {
    id: String,
}

/// Queries the local AI endpoint for available models and returns them as `LLMInfo` instances.
/// Returns an empty Vec on any error; the local server may simply not be running.
pub async fn discover(base_url: String, api_key: Option<String>) -> Vec<LLMInfo> {
    let client = local_backend_probe_client();
    let base_url = normalize_openai_compatible_base_url(&base_url, OLLAMA_BASE_URL);
    let model_ids = match fetch_model_ids(&client, &base_url, api_key.as_deref()).await {
        Ok(model_ids) => model_ids,
        Err(e) => {
            log::debug!("Local AI endpoint unreachable at {base_url}: {e}");
            return vec![];
        }
    };

    model_ids.into_iter().map(local_llm_info).collect()
}

/// Queries enabled first-class local backends and returns provider-prefixed models.
pub async fn discover_backend_models(configs: Vec<LocalBackendConfig>) -> Vec<LLMInfo> {
    let client = local_backend_probe_client();
    let mut models = Vec::new();

    for config in configs.into_iter().filter(|config| config.enabled) {
        let known = config.kind.known();
        let base_url = normalize_openai_compatible_base_url(&config.base_url, known.base_url);
        let model_ids = match fetch_model_ids(&client, &base_url, config.api_key.as_deref()).await {
            Ok(model_ids) => model_ids,
            Err(e) => {
                log::debug!(
                    "{} local AI model discovery failed at {base_url}: {e}",
                    known.display_name
                );
                continue;
            }
        };

        models.extend(
            model_ids
                .into_iter()
                .map(|model_id| backend_llm_info(config.kind, model_id)),
        );
    }

    models
}

/// Checks well-known local AI servers so settings can guide first-time setup.
pub async fn discover_known_backends(configs: Vec<LocalBackendConfig>) -> Vec<LocalBackendStatus> {
    let client = local_backend_probe_client();

    let mut statuses = Vec::with_capacity(configs.len());
    for config in configs {
        let backend = config.kind.known();
        let base_url = normalize_openai_compatible_base_url(&config.base_url, backend.base_url);

        if !config.enabled {
            statuses.push(LocalBackendStatus {
                kind: backend.kind,
                display_name: backend.display_name,
                base_url,
                model_id_hint: backend.model_id_hint,
                setup_hint: backend.setup_hint,
                enabled: false,
                reachable: false,
                models: vec![],
            });
            continue;
        }

        let model_ids = fetch_model_ids(&client, &base_url, config.api_key.as_deref()).await;
        match model_ids {
            Ok(models) => statuses.push(LocalBackendStatus {
                kind: backend.kind,
                display_name: backend.display_name,
                base_url,
                model_id_hint: backend.model_id_hint,
                setup_hint: backend.setup_hint,
                enabled: true,
                reachable: true,
                models,
            }),
            Err(error) => {
                log::debug!(
                    "{} local AI probe failed at {}: {error}",
                    backend.display_name,
                    backend.base_url
                );
                statuses.push(LocalBackendStatus {
                    kind: backend.kind,
                    display_name: backend.display_name,
                    base_url,
                    model_id_hint: backend.model_id_hint,
                    setup_hint: backend.setup_hint,
                    enabled: true,
                    reachable: false,
                    models: vec![],
                });
            }
        }
    }
    statuses
}

/// Normalizes a user-provided OpenAI-compatible base URL for local model endpoints.
///
/// Users often paste host-only values such as `localhost:11434` or
/// `http://localhost:11434`. Local OpenAI-compatible servers expect the versioned
/// base path, so host-only entries inherit the path from `default_base_url`.
pub fn normalize_openai_compatible_base_url(base_url: &str, default_base_url: &str) -> String {
    let trimmed = base_url.trim();
    if trimmed.is_empty() {
        return default_base_url.trim_end_matches('/').to_string();
    }

    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    };

    let Ok(parsed) = url::Url::parse(&with_scheme) else {
        return with_scheme.trim_end_matches('/').to_string();
    };

    if parsed.path().is_empty() || parsed.path() == "/" {
        let default_path = url::Url::parse(default_base_url)
            .ok()
            .map(|url| url.path().trim_end_matches('/').to_string())
            .filter(|path| !path.is_empty())
            .unwrap_or_else(|| "/v1".to_string());
        return format!("{}{}", with_scheme.trim_end_matches('/'), default_path);
    }

    with_scheme.trim_end_matches('/').to_string()
}

async fn fetch_model_ids(
    client: &reqwest::Client,
    base_url: &str,
    api_key: Option<&str>,
) -> anyhow::Result<Vec<String>> {
    let url = format!("{}/models", base_url.trim_end_matches('/'));
    let mut req = client.get(&url);

    if let Some(key) = api_key {
        req = req.bearer_auth(key);
    }

    let response = req.send().await?;

    if !response.status().is_success() {
        anyhow::bail!("local AI endpoint returned {} for {url}", response.status());
    }

    let model_list: ModelList = response.json().await?;

    Ok(model_list.data.into_iter().map(|model| model.id).collect())
}

fn local_llm_info(model_id: String) -> LLMInfo {
    let display_name = format!("{model_id} (Local)");
    let id = format!("local:{model_id}").into();

    LLMInfo {
        display_name,
        base_model_name: model_id,
        id,
        reasoning_level: None,
        usage_metadata: LLMUsageMetadata {
            request_multiplier: 1,
            credit_multiplier: None,
        },
        description: Some("Local model via OpenAI-compatible endpoint".to_string()),
        disable_reason: None,
        vision_supported: false,
        spec: None,
        provider: LLMProvider::Local,
        host_configs: HashMap::new(),
        discount_percentage: None,
    }
}

fn backend_llm_info(kind: LocalBackendKind, model_id: String) -> LLMInfo {
    let known = kind.known();
    let display_name = format!("{} ({})", model_id, known.display_name);
    let id = format!("{}{}", kind.model_id_prefix(), model_id).into();

    LLMInfo {
        display_name,
        base_model_name: model_id,
        id,
        reasoning_level: None,
        usage_metadata: LLMUsageMetadata {
            request_multiplier: 1,
            credit_multiplier: None,
        },
        description: Some(format!("Local model via {}", known.display_name)),
        disable_reason: None,
        vision_supported: false,
        spec: None,
        provider: LLMProvider::Local,
        host_configs: HashMap::new(),
        discount_percentage: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    #[test]
    fn normalize_openai_base_url_preserves_complete_url() {
        assert_eq!(
            normalize_openai_compatible_base_url(
                "https://example.test/openai/v1/",
                OLLAMA_BASE_URL
            ),
            "https://example.test/openai/v1"
        );
    }

    #[test]
    fn normalize_openai_base_url_adds_scheme_and_version_path() {
        assert_eq!(
            normalize_openai_compatible_base_url("localhost:11434", OLLAMA_BASE_URL),
            "http://localhost:11434/v1"
        );
    }

    #[test]
    fn normalize_openai_base_url_adds_version_path_to_host_only_url() {
        assert_eq!(
            normalize_openai_compatible_base_url("http://localhost:8080", LLAMA_CPP_BASE_URL),
            "http://localhost:8080/v1"
        );
    }

    #[tokio::test]
    async fn discover_normalizes_endpoint_and_returns_local_model_entries() {
        let (base_url, captured_request) =
            spawn_models_response(r#"{"data":[{"id":"qwen2.5-coder:7b"},{"id":"phi4-mini"}]}"#);

        let models = discover(base_url, Some("sk-local".to_string())).await;

        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id.as_str(), "local:qwen2.5-coder:7b");
        assert_eq!(models[0].provider, LLMProvider::Local);
        assert_eq!(models[0].base_model_name, "qwen2.5-coder:7b");
        assert_eq!(
            models[0].description.as_deref(),
            Some("Local model via OpenAI-compatible endpoint")
        );

        let request = captured_request.lock().expect("captured request");
        assert!(request.starts_with("GET /v1/models "));
        assert!(request
            .to_ascii_lowercase()
            .contains("authorization: bearer sk-local"));
    }

    #[tokio::test]
    async fn discover_backend_models_uses_provider_prefixed_ids() {
        let (base_url, _captured_request) =
            spawn_models_response(r#"{"data":[{"id":"qwen2.5-coder:7b"}]}"#);

        let models = discover_backend_models(vec![LocalBackendConfig {
            kind: LocalBackendKind::Ollama,
            base_url,
            api_key: None,
            enabled: true,
        }])
        .await;

        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id.as_str(), "ollama:qwen2.5-coder:7b");
        assert_eq!(models[0].base_model_name, "qwen2.5-coder:7b");
        assert_eq!(
            models[0].description.as_deref(),
            Some("Local model via Ollama")
        );
    }

    #[tokio::test]
    async fn discover_backend_models_supports_hermes_agent_auth() {
        let (base_url, captured_request) =
            spawn_models_response(r#"{"data":[{"id":"assistant"}]}"#);

        let models = discover_backend_models(vec![LocalBackendConfig {
            kind: LocalBackendKind::HermesAgent,
            base_url,
            api_key: Some("sk-hermes".to_string()),
            enabled: true,
        }])
        .await;

        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id.as_str(), "hermes-agent:assistant");
        assert_eq!(
            models[0].description.as_deref(),
            Some("Local model via Hermes Agent")
        );

        let request = captured_request.lock().expect("captured request");
        assert!(request
            .to_ascii_lowercase()
            .contains("authorization: bearer sk-hermes"));
    }

    #[tokio::test]
    async fn discover_known_backends_reports_disabled_backend_without_probe() {
        let statuses = discover_known_backends(vec![LocalBackendConfig {
            kind: LocalBackendKind::LlamaCpp,
            base_url: "http://127.0.0.1:1/v1".to_string(),
            api_key: None,
            enabled: false,
        }])
        .await;

        assert_eq!(statuses.len(), 1);
        assert_eq!(statuses[0].kind, LocalBackendKind::LlamaCpp);
        assert!(!statuses[0].enabled);
        assert!(!statuses[0].reachable);
    }

    fn spawn_models_response(body: &'static str) -> (String, Arc<Mutex<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind test listener");
        let base_url = format!("http://{}", listener.local_addr().expect("local addr"));
        let captured_request = Arc::new(Mutex::new(String::new()));
        let captured_request_clone = Arc::clone(&captured_request);

        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept request");
            let mut buffer = [0; 4096];
            let bytes_read = stream.read(&mut buffer).expect("read request");
            *captured_request_clone
                .lock()
                .expect("captured request lock") =
                String::from_utf8_lossy(&buffer[..bytes_read]).to_string();

            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream
                .write_all(response.as_bytes())
                .expect("write response");
        });

        (base_url, captured_request)
    }
}
