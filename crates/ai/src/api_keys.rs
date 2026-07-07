use std::collections::HashMap;

pub use crate::aws_credentials::{AwsCredentials, AwsCredentialsState};
use serde::{Deserialize, Serialize};
use warp_multi_agent_api as api;
use warpui::{Entity, ModelContext, SingletonEntity};
use warpui_extras::secure_storage::{self, AppContextExt};

const SECURE_STORAGE_KEY: &str = "AiApiKeys";

/// Emitted when user-provided API keys are updated in-memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiKeyManagerEvent {
    KeysUpdated,
}

/// User-provided API keys for AI providers.
///
/// These are used for "Bring Your Own API Key" functionality, allowing
/// users to use their own API keys instead of Warp's.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiKeys {
    pub google: Option<String>,
    pub anthropic: Option<String>,
    pub openai: Option<String>,
    pub nvidia: Option<String>,
    pub ollama: Option<String>,
    pub open_router: Option<String>,
    pub deepseek: Option<String>,
    pub groq: Option<String>,
    pub together: Option<String>,
    pub qwen: Option<String>,
    pub xai: Option<String>,
    pub mistral: Option<String>,
    pub cohere: Option<String>,
    pub sakana: Option<String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub custom: HashMap<String, String>,
}

impl ApiKeys {
    pub fn has_any_key(&self) -> bool {
        [
            self.openai.as_deref(),
            self.nvidia.as_deref(),
            self.anthropic.as_deref(),
            self.google.as_deref(),
            self.ollama.as_deref(),
            self.open_router.as_deref(),
            self.deepseek.as_deref(),
            self.groq.as_deref(),
            self.together.as_deref(),
            self.qwen.as_deref(),
            self.xai.as_deref(),
            self.mistral.as_deref(),
            self.cohere.as_deref(),
            self.sakana.as_deref(),
        ]
        .into_iter()
        .flatten()
        .any(|key| !key.trim().is_empty())
            || self.custom.values().any(|key| !key.trim().is_empty())
    }

    pub fn custom_key(&self, provider_id: &str) -> Option<&str> {
        self.custom
            .get(provider_id)
            .map(String::as_str)
            .map(str::trim)
            .filter(|key| !key.is_empty())
    }
}

/// Controls how AWS credentials are refreshed by [`ApiKeyManager`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum AwsCredentialsRefreshStrategy {
    /// Load credentials from the local AWS credential chain (~/.aws). This is the default.
    #[default]
    LocalChain,
    /// Credentials are managed externally via OIDC/STS.
    /// The task ID is used to scope the STS AssumeRoleWithWebIdentity session.
    /// The role ARN is the IAM role to assume via STS.
    OidcManaged {
        task_id: Option<String>,
        role_arn: String,
    },
}

/// A structure that manages API keys for AI providers.
pub struct ApiKeyManager {
    keys: ApiKeys,
    pub(crate) aws_credentials_state: AwsCredentialsState,
    aws_credentials_refresh_strategy: AwsCredentialsRefreshStrategy,
}

impl ApiKeyManager {
    pub fn new(ctx: &mut ModelContext<Self>) -> Self {
        let keys = Self::load_keys_from_secure_storage(ctx);
        Self {
            keys,
            aws_credentials_state: AwsCredentialsState::Missing,
            aws_credentials_refresh_strategy: AwsCredentialsRefreshStrategy::default(),
        }
    }

    pub fn keys(&self) -> &ApiKeys {
        &self.keys
    }

    pub fn set_google_key(&mut self, key: Option<String>, ctx: &mut ModelContext<Self>) {
        self.keys.google = Self::normalize_key(key);
        ctx.emit(ApiKeyManagerEvent::KeysUpdated);
        self.write_keys_to_secure_storage(ctx);
    }

    pub fn set_anthropic_key(&mut self, key: Option<String>, ctx: &mut ModelContext<Self>) {
        self.keys.anthropic = Self::normalize_key(key);
        ctx.emit(ApiKeyManagerEvent::KeysUpdated);
        self.write_keys_to_secure_storage(ctx);
    }

    pub fn set_openai_key(&mut self, key: Option<String>, ctx: &mut ModelContext<Self>) {
        self.keys.openai = Self::normalize_key(key);
        ctx.emit(ApiKeyManagerEvent::KeysUpdated);
        self.write_keys_to_secure_storage(ctx);
    }

    pub fn set_nvidia_key(&mut self, key: Option<String>, ctx: &mut ModelContext<Self>) {
        self.keys.nvidia = Self::normalize_key(key);
        ctx.emit(ApiKeyManagerEvent::KeysUpdated);
        self.write_keys_to_secure_storage(ctx);
    }

    pub fn set_ollama_key(&mut self, key: Option<String>, ctx: &mut ModelContext<Self>) {
        self.keys.ollama = Self::normalize_key(key);
        ctx.emit(ApiKeyManagerEvent::KeysUpdated);
        self.write_keys_to_secure_storage(ctx);
    }

    pub fn set_open_router_key(&mut self, key: Option<String>, ctx: &mut ModelContext<Self>) {
        self.keys.open_router = Self::normalize_key(key);
        ctx.emit(ApiKeyManagerEvent::KeysUpdated);
        self.write_keys_to_secure_storage(ctx);
    }

    pub fn set_deepseek_key(&mut self, key: Option<String>, ctx: &mut ModelContext<Self>) {
        self.keys.deepseek = Self::normalize_key(key);
        ctx.emit(ApiKeyManagerEvent::KeysUpdated);
        self.write_keys_to_secure_storage(ctx);
    }

    pub fn set_groq_key(&mut self, key: Option<String>, ctx: &mut ModelContext<Self>) {
        self.keys.groq = Self::normalize_key(key);
        ctx.emit(ApiKeyManagerEvent::KeysUpdated);
        self.write_keys_to_secure_storage(ctx);
    }

    pub fn set_together_key(&mut self, key: Option<String>, ctx: &mut ModelContext<Self>) {
        self.keys.together = Self::normalize_key(key);
        ctx.emit(ApiKeyManagerEvent::KeysUpdated);
        self.write_keys_to_secure_storage(ctx);
    }

    pub fn set_qwen_key(&mut self, key: Option<String>, ctx: &mut ModelContext<Self>) {
        self.keys.qwen = Self::normalize_key(key);
        ctx.emit(ApiKeyManagerEvent::KeysUpdated);
        self.write_keys_to_secure_storage(ctx);
    }

    pub fn set_xai_key(&mut self, key: Option<String>, ctx: &mut ModelContext<Self>) {
        self.keys.xai = Self::normalize_key(key);
        ctx.emit(ApiKeyManagerEvent::KeysUpdated);
        self.write_keys_to_secure_storage(ctx);
    }

    pub fn set_mistral_key(&mut self, key: Option<String>, ctx: &mut ModelContext<Self>) {
        self.keys.mistral = Self::normalize_key(key);
        ctx.emit(ApiKeyManagerEvent::KeysUpdated);
        self.write_keys_to_secure_storage(ctx);
    }

    pub fn set_cohere_key(&mut self, key: Option<String>, ctx: &mut ModelContext<Self>) {
        self.keys.cohere = Self::normalize_key(key);
        ctx.emit(ApiKeyManagerEvent::KeysUpdated);
        self.write_keys_to_secure_storage(ctx);
    }

    pub fn set_sakana_key(&mut self, key: Option<String>, ctx: &mut ModelContext<Self>) {
        self.keys.sakana = Self::normalize_key(key);
        ctx.emit(ApiKeyManagerEvent::KeysUpdated);
        self.write_keys_to_secure_storage(ctx);
    }

    pub fn set_custom_key(
        &mut self,
        provider_id: String,
        key: Option<String>,
        ctx: &mut ModelContext<Self>,
    ) {
        let provider_id = provider_id.trim().to_ascii_lowercase();
        if provider_id.is_empty() {
            return;
        }

        match key
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
        {
            Some(value) => {
                self.keys.custom.insert(provider_id, value);
            }
            None => {
                self.keys.custom.remove(&provider_id);
            }
        }

        ctx.emit(ApiKeyManagerEvent::KeysUpdated);
        self.write_keys_to_secure_storage(ctx);
    }

    pub fn set_aws_credentials_state(
        &mut self,
        state: AwsCredentialsState,
        ctx: &mut ModelContext<Self>,
    ) {
        self.aws_credentials_state = state;
        ctx.emit(ApiKeyManagerEvent::KeysUpdated);
    }

    pub fn aws_credentials_state(&self) -> &AwsCredentialsState {
        &self.aws_credentials_state
    }

    pub fn aws_credentials_refresh_strategy(&self) -> AwsCredentialsRefreshStrategy {
        self.aws_credentials_refresh_strategy.clone()
    }

    pub fn set_aws_credentials_refresh_strategy(
        &mut self,
        strategy: AwsCredentialsRefreshStrategy,
    ) {
        self.aws_credentials_refresh_strategy = strategy;
    }

    pub fn api_keys_for_request(
        &self,
        include_byo_keys: bool,
        include_aws_bedrock_credentials: bool,
    ) -> Option<api::request::settings::ApiKeys> {
        let anthropic = include_byo_keys
            .then(|| Self::normalize_key(self.keys.anthropic.clone()))
            .flatten()
            .unwrap_or_default();
        let openai = include_byo_keys
            .then(|| Self::normalize_key(self.keys.openai.clone()))
            .flatten()
            .unwrap_or_default();
        let google = include_byo_keys
            .then(|| Self::normalize_key(self.keys.google.clone()))
            .flatten()
            .unwrap_or_default();
        let open_router = include_byo_keys
            .then(|| Self::normalize_key(self.keys.open_router.clone()))
            .flatten()
            .unwrap_or_default();
        // Also include credentials when running with OIDC-managed Bedrock inference, regardless
        // of the per-user setting flag (which only applies to the local credential chain path).
        let include_aws = include_aws_bedrock_credentials
            || matches!(
                self.aws_credentials_refresh_strategy,
                AwsCredentialsRefreshStrategy::OidcManaged { .. }
            );
        let aws_credentials = include_aws
            .then(|| match self.aws_credentials_state {
                AwsCredentialsState::Loaded {
                    ref credentials, ..
                } => Some(credentials.clone().into()),
                _ => None,
            })
            .flatten();

        if anthropic.is_empty()
            && openai.is_empty()
            && google.is_empty()
            && open_router.is_empty()
            && aws_credentials.is_none()
        {
            None
        } else {
            Some(api::request::settings::ApiKeys {
                anthropic,
                openai,
                google,
                open_router,
                allow_use_of_warp_credits: false,
                aws_credentials,
            })
        }
    }

    fn normalize_key(key: Option<String>) -> Option<String> {
        key.map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    }

    fn load_keys_from_secure_storage(ctx: &mut ModelContext<Self>) -> ApiKeys {
        let key_json = match ctx.secure_storage().read_value(SECURE_STORAGE_KEY) {
            Ok(json) => json,
            Err(e) => {
                if !matches!(e, secure_storage::Error::NotFound) {
                    log::error!("Failed to read API keys from secure storage: {e:#}");
                }
                return ApiKeys::default();
            }
        };

        let keys = match serde_json::from_str(&key_json) {
            Ok(keys) => keys,
            Err(e) => {
                log::error!("Failed to deserialize API keys: {e:#}");
                ApiKeys::default()
            }
        };

        keys
    }

    fn write_keys_to_secure_storage(&mut self, ctx: &mut ModelContext<Self>) {
        let keys = self.keys.clone();

        let json = match serde_json::to_string(&keys) {
            Ok(json) => json,
            Err(e) => {
                log::error!("Failed to serialize API keys: {e:#}");
                return;
            }
        };

        if let Err(e) = ctx.secure_storage().write_value(SECURE_STORAGE_KEY, &json) {
            log::error!("Failed to write API keys to secure storage: {e:#}");
        }
    }
}

impl Entity for ApiKeyManager {
    type Event = ApiKeyManagerEvent;
}

impl SingletonEntity for ApiKeyManager {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_keys_deserialize_existing_secure_storage_without_new_provider_fields() {
        let keys: ApiKeys = serde_json::from_str(
            r#"{
                "openai": "sk-openai",
                "anthropic": "sk-ant",
                "google": null,
                "open_router": "sk-or"
            }"#,
        )
        .expect("legacy key JSON should deserialize");

        assert_eq!(keys.openai.as_deref(), Some("sk-openai"));
        assert_eq!(keys.anthropic.as_deref(), Some("sk-ant"));
        assert_eq!(keys.open_router.as_deref(), Some("sk-or"));
        assert_eq!(keys.nvidia, None);
        assert_eq!(keys.ollama, None);
        assert_eq!(keys.deepseek, None);
        assert_eq!(keys.groq, None);
        assert_eq!(keys.together, None);
        assert_eq!(keys.qwen, None);
        assert_eq!(keys.xai, None);
        assert_eq!(keys.mistral, None);
        assert_eq!(keys.cohere, None);
        assert_eq!(keys.sakana, None);
        assert!(keys.custom.is_empty());
    }

    #[test]
    fn api_keys_has_any_key_includes_native_byok_providers() {
        assert!(ApiKeys {
            deepseek: Some("deepseek-key".to_string()),
            ..ApiKeys::default()
        }
        .has_any_key());

        assert!(ApiKeys {
            cohere: Some("cohere-key".to_string()),
            ..ApiKeys::default()
        }
        .has_any_key());

        assert!(ApiKeys {
            nvidia: Some("nvidia-key".to_string()),
            ..ApiKeys::default()
        }
        .has_any_key());

        assert!(ApiKeys {
            ollama: Some("ollama-key".to_string()),
            ..ApiKeys::default()
        }
        .has_any_key());

        let mut keys = ApiKeys::default();
        keys.custom
            .insert("custom-provider".to_string(), "custom-key".to_string());
        assert!(keys.has_any_key());
        assert_eq!(keys.custom_key("custom-provider"), Some("custom-key"));
    }

    #[test]
    fn api_keys_has_any_key_ignores_blank_values() {
        let mut keys = ApiKeys {
            openai: Some("   ".to_string()),
            custom: HashMap::from([("custom-provider".to_string(), "\t".to_string())]),
            ..ApiKeys::default()
        };

        assert!(!keys.has_any_key());

        keys.custom
            .insert("custom-provider".to_string(), "custom-key".to_string());
        assert!(keys.has_any_key());
    }

    #[test]
    fn normalize_key_trims_and_clears_blank_values() {
        assert_eq!(
            ApiKeyManager::normalize_key(Some("  sk-test  ".to_string())),
            Some("sk-test".to_string())
        );
        assert_eq!(
            ApiKeyManager::normalize_key(Some(" \n\t ".to_string())),
            None
        );
        assert_eq!(ApiKeyManager::normalize_key(None), None);
    }

    #[test]
    fn api_keys_for_request_trims_legacy_named_keys() {
        let manager = ApiKeyManager {
            keys: ApiKeys {
                openai: Some("  sk-openai  ".to_string()),
                anthropic: Some(" ".to_string()),
                open_router: Some("\tsk-or\n".to_string()),
                ..ApiKeys::default()
            },
            aws_credentials_state: AwsCredentialsState::Missing,
            aws_credentials_refresh_strategy: AwsCredentialsRefreshStrategy::default(),
        };

        let request_keys = manager
            .api_keys_for_request(true, false)
            .expect("non-empty keys");

        assert_eq!(request_keys.openai, "sk-openai");
        assert_eq!(request_keys.anthropic, "");
        assert_eq!(request_keys.open_router, "sk-or");
    }
}
