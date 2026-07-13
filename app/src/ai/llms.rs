use parking_lot::FairMutex;
use serde::{de, Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, OnceLock},
};
use warp_core::ui::icons::Icon;
use warp_core::user_preferences::GetUserPreferences;
use warpui::{AppContext, Entity, EntityId, ModelContext, SingletonEntity};

use crate::{
    ai::{
        local_model_discovery::{
            self, normalize_openai_compatible_base_url, LocalBackendConfig, LocalBackendKind,
            LocalBackendStatus, HERMES_AGENT_BASE_URL, LLAMA_CPP_BASE_URL, OLLAMA_BASE_URL,
        },
        provider_templates::{self, ProviderTemplate, ProviderTemplateKind},
    },
    auth::{
        auth_manager::{AuthManager, AuthManagerEvent},
        AuthStateProvider,
    },
    network::{NetworkStatus, NetworkStatusEvent, NetworkStatusKind},
    report_error,
    server::server_api::ServerApiProvider,
    settings::{AISettings, AISettingsChangedEvent},
    workspaces::user_workspaces::{UserWorkspaces, UserWorkspacesEvent},
};
use settings::Setting;

use super::execution_profiles::profiles::AIExecutionProfilesModel;

pub use ai::LLMId;

/// Checks if a user's' API key is being used for the given provider.
/// Returns `true` if BYO API key is enabled and a key exists for the provider.
pub fn is_using_api_key_for_provider(provider: &LLMProvider, app: &AppContext) -> bool {
    use ai::api_keys::ApiKeyManager;

    let api_keys = AISettings::as_ref(app)
        .are_api_keys_enabled()
        .then(|| ApiKeyManager::as_ref(app).keys().clone());

    match provider {
        LLMProvider::OpenAI => api_keys.is_some_and(|keys| keys.openai.is_some()),
        LLMProvider::Nvidia => api_keys.is_some_and(|keys| keys.nvidia.is_some()),
        LLMProvider::Anthropic => api_keys.is_some_and(|keys| keys.anthropic.is_some()),
        LLMProvider::Google => api_keys.is_some_and(|keys| keys.google.is_some()),
        LLMProvider::Unknown => false,
        _ => false,
    }
}

/// Key for cached LLM metadata in user preferences.
///
/// Note: this key used to store a single [`AvailableLLMs`]
/// but was migrated to store a full [`ModelsByFeature`].
pub const MODELS_BY_FEATURE_CACHE_KEY: &str = "AvailableLLMs";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LLMUsageMetadata {
    pub request_multiplier: usize,
    pub credit_multiplier: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DisableReason {
    AdminDisabled,
    OutOfRequests,
    ProviderOutage,
    RequiresUpgrade,
    ByokSetupIncomplete,
    CliSetupIncomplete,
    Unavailable,
}

impl DisableReason {
    /// Returns a user-facing tooltip explaining why the model is disabled.
    pub fn tooltip_text(&self) -> &'static str {
        match self {
            DisableReason::AdminDisabled => "This model has been disabled by your team admin.",
            DisableReason::OutOfRequests => {
                "Please upgrade your hosted plan to make more requests."
            }
            DisableReason::ProviderOutage => {
                "This model is temporarily unavailable due to a provider outage."
            }
            DisableReason::RequiresUpgrade => "This hosted model requires a plan upgrade.",
            DisableReason::ByokSetupIncomplete => {
                "Complete BYOK setup in AI settings to use this model."
            }
            DisableReason::CliSetupIncomplete => {
                "Install and authenticate the matching CLI in Local AI settings to use this subscription-backed model."
            }
            DisableReason::Unavailable => "This model is unavailable.",
        }
    }
}

/// Returns the disable reason that should be shown in model pickers for the current setup.
///
/// Hosted models that require a plan upgrade become selectable when the user has a local API key
/// for that provider, because the request can use BYOK instead of hosted credits.
pub fn effective_disable_reason_for_model(
    llm: &LLMInfo,
    app: &AppContext,
) -> Option<DisableReason> {
    if llm.disable_reason == Some(DisableReason::RequiresUpgrade)
        && is_using_api_key_for_provider(&llm.provider, app)
    {
        None
    } else {
        llm.disable_reason.clone()
    }
}

/// Returns concise status copy for disabled model picker rows.
pub fn model_disable_status_label(reason: &DisableReason) -> &'static str {
    match reason {
        DisableReason::RequiresUpgrade | DisableReason::OutOfRequests => "hosted plan",
        DisableReason::ByokSetupIncomplete => "setup needed",
        DisableReason::CliSetupIncomplete => "CLI setup",
        DisableReason::ProviderOutage => "provider outage",
        DisableReason::AdminDisabled | DisableReason::Unavailable => "disabled",
    }
}

pub fn model_disable_status_label_for_model(llm: &LLMInfo, reason: &DisableReason) -> &'static str {
    if reason == &DisableReason::ByokSetupIncomplete {
        let description = llm
            .description
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if description.contains("api keys disabled") {
            return "keys off";
        }
        if description.contains("api key missing") {
            return "key missing";
        }
        if description.contains("endpoint missing") {
            return "endpoint missing";
        }
        if description.contains("protocol missing") {
            return "refresh setup";
        }
    }

    model_disable_status_label(reason)
}

/// Returns the most specific tooltip available for a disabled model.
pub fn model_disable_tooltip(llm: &LLMInfo, app: &AppContext) -> Option<String> {
    let reason = effective_disable_reason_for_model(llm, app)?;
    if reason == DisableReason::ByokSetupIncomplete {
        llm.description
            .as_ref()
            .map(|description| format!("{description}. Open AI settings to finish setup."))
            .or_else(|| Some(reason.tooltip_text().to_string()))
    } else {
        Some(reason.tooltip_text().to_string())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LLMSpec {
    pub cost: f32,
    pub quality: f32,
    pub speed: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum LLMProvider {
    OpenAI,
    Nvidia,
    Anthropic,
    Google,
    Xai,
    Local,
    Unknown,
}

impl LLMProvider {
    /// Maps an LLMProvider to its corresponding icon.
    pub fn icon(&self) -> Option<Icon> {
        match self {
            LLMProvider::OpenAI => Some(Icon::OpenAILogo),
            LLMProvider::Nvidia => None,
            LLMProvider::Anthropic => Some(Icon::ClaudeLogo),
            LLMProvider::Google => Some(Icon::GeminiLogo),
            LLMProvider::Xai => None,
            LLMProvider::Local => Some(Icon::Dataflow),
            LLMProvider::Unknown => None,
        }
    }

    pub fn is_local(&self) -> bool {
        matches!(self, LLMProvider::Local)
    }

    /// Human-readable provider name for user-facing copy.
    pub fn display_name(&self) -> &'static str {
        match self {
            LLMProvider::OpenAI => "OpenAI",
            LLMProvider::Nvidia => "Nvidia",
            LLMProvider::Anthropic => "Anthropic",
            LLMProvider::Google => "Google",
            LLMProvider::Xai => "xAI",
            LLMProvider::Local => "your local provider",
            LLMProvider::Unknown => "this provider",
        }
    }
}

/// The host where an LLM can be routed to.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LLMModelHost {
    DirectApi,
    AwsBedrock,
    #[serde(other)]
    Unknown,
}

/// Configuration for routing an LLM to a specific host.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoutingHostConfig {
    pub enabled: bool,
    pub model_routing_host: LLMModelHost,
}

/// Metadata about an LLM.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LLMInfo {
    pub display_name: String,
    pub base_model_name: String,
    pub id: LLMId,
    pub reasoning_level: Option<String>,
    pub usage_metadata: LLMUsageMetadata,
    pub description: Option<String>,
    pub disable_reason: Option<DisableReason>,
    pub vision_supported: bool,
    pub spec: Option<LLMSpec>,
    pub provider: LLMProvider,
    pub host_configs: HashMap<LLMModelHost, RoutingHostConfig>,
    pub discount_percentage: Option<f32>,
}

impl<'de> Deserialize<'de> for LLMInfo {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: de::Deserializer<'de>,
    {
        /// Helper type that can deserialize host_configs from either:
        /// - A Vec (wire format from server)
        /// - A HashMap (cached format after commit a8a82421c3)
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum HostConfigsWire {
            Vec(Vec<RoutingHostConfig>),
            Map(HashMap<LLMModelHost, RoutingHostConfig>),
        }

        impl Default for HostConfigsWire {
            fn default() -> Self {
                HostConfigsWire::Vec(Vec::new())
            }
        }

        #[derive(Deserialize)]
        struct WireLLMInfo {
            display_name: String,
            #[serde(default)]
            base_model_name: Option<String>,
            id: LLMId,
            #[serde(default)]
            reasoning_level: Option<String>,
            usage_metadata: LLMUsageMetadata,
            #[serde(default)]
            description: Option<String>,
            #[serde(default)]
            disable_reason: Option<DisableReason>,
            #[serde(default)]
            vision_supported: bool,
            #[serde(default)]
            spec: Option<LLMSpec>,
            provider: LLMProvider,
            #[serde(default)]
            host_configs: HostConfigsWire,
            #[serde(default)]
            discount_percentage: Option<f32>,
        }

        let wire = WireLLMInfo::deserialize(deserializer)?;
        let host_configs = match wire.host_configs {
            HostConfigsWire::Map(map) => map,
            HostConfigsWire::Vec(vec) => {
                let mut map = HashMap::new();
                for config in vec {
                    let host = config.model_routing_host.clone();
                    if map.insert(host.clone(), config).is_some() {
                        log::warn!(
                            "Duplicate LLMModelHost entry for {:?}, using latest value",
                            host
                        );
                    }
                }
                map
            }
        };
        Ok(Self {
            base_model_name: wire
                .base_model_name
                .unwrap_or_else(|| wire.display_name.clone()),
            vision_supported: wire.vision_supported,
            provider: wire.provider,
            display_name: wire.display_name,
            id: wire.id,
            reasoning_level: wire.reasoning_level,
            usage_metadata: wire.usage_metadata,
            description: wire.description,
            disable_reason: wire.disable_reason,
            spec: wire.spec,
            host_configs,
            discount_percentage: wire.discount_percentage,
        })
    }
}

/// Deduplicates a list of LLMInfo choices by base_model_name and returns an alphabetically sorted
/// list of display names.
pub fn dedupe_model_display_names<'a>(
    choices: impl IntoIterator<Item = &'a LLMInfo>,
) -> Vec<String> {
    let names: HashSet<String> = choices
        .into_iter()
        .map(|choice| choice.base_model_name.clone())
        .collect();
    let mut sorted: Vec<String> = names.into_iter().collect();
    sorted.sort();
    sorted
}

impl LLMInfo {
    /// Returns the display name for the LLM, to be used in the LLM selector menu.
    pub fn menu_display_name(&self) -> String {
        // Base label includes optional description in parentheses
        match &self.description {
            // This is a temporary implementation that won't scale well for longer
            // descriptions. We should implement a better approach for displaying
            // model descriptions, maybe through subtext.
            Some(desc) => format!("{} ({})", self.display_name, desc),
            None => self.display_name.clone(),
        }
    }

    /// Returns the given model's base name.
    /// For non-reasoning models, this is the same as the display name.
    /// E.g. gpt-5.1 (low reasoning) -> gpt-5.1
    pub fn base_model_name(&self) -> &str {
        &self.base_model_name
    }

    /// Returns true if this model has a reasoning level configured.
    pub fn has_reasoning_level(&self) -> bool {
        self.reasoning_level.is_some()
    }

    /// Returns the reasoning level label formatted for display.
    pub fn reasoning_level(&self) -> Option<String> {
        self.reasoning_level.clone()
    }

    #[cfg(feature = "integration_tests")]
    fn new_for_test(llm_name: &str) -> Self {
        Self {
            display_name: llm_name.to_string(),
            base_model_name: llm_name.to_string(),
            id: llm_name.into(),
            reasoning_level: None,
            usage_metadata: LLMUsageMetadata {
                request_multiplier: 1,
                credit_multiplier: None,
            },
            description: None,
            disable_reason: None,
            vision_supported: false, // Default to false for tests
            spec: None,
            provider: LLMProvider::Unknown,
            host_configs: HashMap::new(),
            discount_percentage: None,
        }
    }
}

/// The set of LLMs available for a feature.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AvailableLLMs {
    /// The Warp "default" LLM.
    default_id: LLMId,
    choices: Vec<LLMInfo>,

    #[serde(default)]
    preferred_codex_model_id: Option<LLMId>,
}

impl AvailableLLMs {
    /// Constructs an `AvailableLLMs` instance from the given default ID and choices.
    ///
    /// If choices is empty, returns an error.
    ///
    /// If default_id is not a valid ID present in `choices`, takes the first choice in `choices
    /// and uses it as the default.
    pub fn new<T: Into<LLMInfo>>(
        mut default_id: LLMId,
        choices: impl IntoIterator<Item = T>,
        preferred_codex_model_id: Option<LLMId>,
    ) -> Result<Self, anyhow::Error> {
        let choices: Vec<LLMInfo> = choices.into_iter().map(Into::into).collect();
        if choices.is_empty() {
            return Err(anyhow::anyhow!(
                "Tried to create AvailableLLMs with empty`choices`.",
            ));
        } else if !choices.iter().any(|info| info.id == default_id) {
            let fallback_default = choices
                .first()
                .ok_or_else(|| anyhow::anyhow!("Choices should not be empty"))?;
            log::error!(
                "Default LLM ID {} not present in choices, falling back to first choice {}",
                default_id,
                fallback_default.display_name
            );
            default_id = fallback_default.id.clone();
        }

        Ok(Self {
            default_id,
            choices: choices.into_iter().collect(),
            preferred_codex_model_id,
        })
    }

    fn info_for_id(&self, id: &LLMId) -> Option<&LLMInfo> {
        self.choices.iter().find(|info| info.id == *id)
    }

    fn routable_info_for_id(&self, id: &LLMId, app: &AppContext) -> Option<&LLMInfo> {
        self.info_for_id(id)
            .filter(|info| effective_disable_reason_for_model(info, app).is_none())
    }

    fn routable_default_llm_info(&self, app: &AppContext) -> Option<&LLMInfo> {
        self.routable_info_for_id(&self.default_id, app)
            .or_else(|| {
                self.choices
                    .iter()
                    .find(|info| effective_disable_reason_for_model(info, app).is_none())
            })
    }

    fn default_llm_info(&self) -> &LLMInfo {
        if let Some(info) = self.info_for_id(&self.default_id) {
            return info;
        }

        // Construction enforces that the default is present, but cached or
        // server-provided JSON bypasses `new()`. Model discovery can also
        // replace local/provider choices after deserialization. Recover from
        // a stale default rather than crashing the model picker or router.
        let fallback = self
            .choices
            .first()
            .expect("AvailableLLMs must have at least one choice");
        log::error!(
            "Default LLM ID {} not present in choices, falling back to first choice {}",
            self.default_id,
            fallback.display_name
        );
        fallback
    }

    /// Replace the set of local-provider models in choices, preserving cloud models.
    pub fn set_local_models(&mut self, models: Vec<LLMInfo>) {
        self.choices.retain(|m| !is_local_model_id(&m.id));
        // Prepend local models so they appear at the top of the selector
        let mut updated = models;
        updated.append(&mut self.choices);
        self.choices = updated;
    }

    /// Replace saved provider-template models in choices, preserving cloud and local models.
    pub fn set_provider_template_models(&mut self, models: Vec<LLMInfo>) {
        self.choices
            .retain(|m| !is_provider_template_model_id(&m.id));
        let mut updated = models;
        updated.append(&mut self.choices);
        self.choices = updated;
    }

    /// Replace subscription-backed CLI models in choices, preserving cloud, local, and BYOK models.
    pub fn set_cli_subscription_models(&mut self, models: Vec<LLMInfo>) {
        self.choices
            .retain(|m| !is_cli_subscription_model_id(&m.id));
        let mut updated = models;
        updated.append(&mut self.choices);
        self.choices = updated;
    }

    #[cfg(feature = "integration_tests")]
    pub fn new_for_test(llm_name: &str) -> Self {
        Self {
            default_id: llm_name.into(),
            choices: vec![LLMInfo::new_for_test(llm_name)],
            preferred_codex_model_id: None,
        }
    }
}

/// The set of models available to the client, grouped by the feature they support.
/// This is fetched from the server and cached.
///
/// Currently, if a model is available for multiple features,
/// it will appear denormalized in each of the feature's
/// [`AvailableLLMs`]. While this denormalization doesn't add much value today,
/// it eventually lets us add feature-specific properties to an [`LLMInfo`].
///
/// NOTE: This used to include a `planning` field; this was removed after planning via subagent was
/// deprecated.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelsByFeature {
    pub agent_mode: AvailableLLMs,
    pub coding: AvailableLLMs,
    /// The set of LLMs available for CLI agent.
    /// This field is optional during deserialization, as older clients might not have this field.
    #[serde(default)]
    pub cli_agent: Option<AvailableLLMs>,
    /// The set of LLMs available for computer use agent.
    /// This field is optional during deserialization, as older clients might not have this field.
    #[serde(default)]
    pub computer_use: Option<AvailableLLMs>,
}

impl ModelsByFeature {
    /// Returns the info about the LLM identified by `id`, if we have it.
    ///
    /// For models that are available across multiple features,
    /// any one of the metadata will be returned.
    fn info_for_id(&self, id: &LLMId) -> Option<&LLMInfo> {
        self.agent_mode.info_for_id(id)
    }
}

/// Returns the default AvailableLLMs for computer use.
/// Used both in `ModelsByFeature::default()` and as a fallback in `get_computer_use_available()`.
fn default_computer_use_llms() -> AvailableLLMs {
    AvailableLLMs {
        default_id: "computer-use-agent-auto".to_owned().into(),
        choices: vec![LLMInfo {
            display_name: "auto".to_owned(),
            base_model_name: "auto".to_owned(),
            id: "computer-use-agent-auto".to_owned().into(),
            reasoning_level: None,
            usage_metadata: LLMUsageMetadata {
                request_multiplier: 1,
                credit_multiplier: None,
            },
            description: None,
            disable_reason: None,
            vision_supported: true,
            spec: None,
            provider: LLMProvider::Unknown,
            host_configs: HashMap::new(),
            discount_percentage: None,
        }],
        preferred_codex_model_id: None,
    }
}

impl Default for ModelsByFeature {
    fn default() -> Self {
        Self {
            agent_mode: AvailableLLMs {
                default_id: "auto".to_owned().into(),
                choices: vec![LLMInfo {
                    display_name: "auto (cost-efficient)".to_owned(),
                    base_model_name: "auto (cost-efficient)".to_owned(),
                    id: "auto".to_owned().into(),
                    reasoning_level: None,
                    usage_metadata: LLMUsageMetadata {
                        request_multiplier: 1,
                        credit_multiplier: None,
                    },
                    description: None,
                    disable_reason: None,
                    vision_supported: true,
                    spec: None,
                    provider: LLMProvider::Unknown,
                    host_configs: HashMap::new(),
                    discount_percentage: None,
                }],
                preferred_codex_model_id: None,
            },
            coding: AvailableLLMs {
                default_id: "auto".to_owned().into(),
                choices: vec![LLMInfo {
                    display_name: "auto (responsive)".to_owned(),
                    base_model_name: "auto (responsive)".to_owned(),
                    id: "auto".to_owned().into(),
                    reasoning_level: None,
                    usage_metadata: LLMUsageMetadata {
                        request_multiplier: 1,
                        credit_multiplier: None,
                    },
                    description: None,
                    disable_reason: None,
                    vision_supported: true,
                    spec: None,
                    provider: LLMProvider::Unknown,
                    host_configs: HashMap::new(),
                    discount_percentage: None,
                }],
                preferred_codex_model_id: None,
            },
            cli_agent: Some(AvailableLLMs {
                default_id: "cli-agent-auto".to_owned().into(),
                choices: vec![LLMInfo {
                    display_name: "auto".to_owned(),
                    base_model_name: "auto".to_owned(),
                    id: "cli-agent-auto".to_owned().into(),
                    reasoning_level: None,
                    usage_metadata: LLMUsageMetadata {
                        request_multiplier: 1,
                        credit_multiplier: None,
                    },
                    description: None,
                    disable_reason: None,
                    vision_supported: false,
                    spec: None,
                    provider: LLMProvider::Unknown,
                    host_configs: HashMap::new(),
                    discount_percentage: None,
                }],
                preferred_codex_model_id: None,
            }),
            computer_use: Some(default_computer_use_llms()),
        }
    }
}

enum UpdatePopupVisibilityState {
    WaitingToBeShown,
    Visible(EntityId),
    Hidden,
}

struct AvailableLLMsUpdate {
    new_choices: Vec<LLMInfo>,
    popup_visibility_state: Arc<FairMutex<UpdatePopupVisibilityState>>,
}

/// Singleton model holding user/workspace LLM preferences, including the set of LLMs available for
/// use as well as the user's preferred LLM for Agent Mode.
pub struct LLMPreferences {
    models_by_feature: ModelsByFeature,
    local_models: Vec<LLMInfo>,
    cli_subscription_models: Vec<LLMInfo>,
    provider_template_models: Vec<LLMInfo>,
    local_backend_statuses: Vec<LocalBackendStatus>,
    last_update: Option<AvailableLLMsUpdate>,
    // Stores temporary model overrides for a given terminal view.
    // NOTE: We only store an override if the model selected by the user is different
    // from the base LLM for the active profile. This means that if the user selects the
    // profile's default model and changes their profile, the model will update to that profile's default.
    base_llm_for_terminal_view: HashMap<EntityId, LLMId>,
}

impl LLMPreferences {
    pub fn new(ctx: &mut ModelContext<Self>) -> Self {
        let models_by_feature = get_cached_models(ctx).unwrap_or_default();

        ctx.subscribe_to_model(&NetworkStatus::handle(ctx), |me, event, ctx| {
            if let NetworkStatusEvent::NetworkStatusChanged {
                new_status: NetworkStatusKind::Online,
            } = event
            {
                me.refresh_authed_models(ctx);
            }
        });

        // TODO: Instead of querying this ad-hoc upon a successful log in, we should add the
        // available LLMs query to the general workspace metadata query which is polled
        // and hooked up to workspace changes. For that to work, each user would need to
        // have a personal workspace. This is a stop-gap.
        ctx.subscribe_to_model(&AuthManager::handle(ctx), |me, event, ctx| {
            if let AuthManagerEvent::AuthComplete = event {
                me.refresh_authed_models(ctx);
            }
        });

        ctx.subscribe_to_model(&UserWorkspaces::handle(ctx), |me, event, ctx| {
            if let UserWorkspacesEvent::TeamsChanged = event {
                me.refresh_authed_models(ctx);
            }
        });

        ctx.subscribe_to_model(
            &ai::api_keys::ApiKeyManager::handle(ctx),
            |me, _event, ctx| {
                me.refresh_byok_provider_templates(ctx);
                me.refresh_local_ai_choices(ctx);
            },
        );

        ctx.subscribe_to_model(&AISettings::handle(ctx), |me, event, ctx| {
            if let AISettingsChangedEvent::ApiKeysEnabled { .. } = event {
                me.refresh_byok_provider_templates(ctx);
            }

            if is_local_ai_settings_event(event) {
                me.refresh_local_ai_choices(ctx);
            }
        });

        let base_llm_for_terminal_view = HashMap::new();

        let mut me = Self {
            models_by_feature,
            local_models: Vec::new(),
            cli_subscription_models: cli_subscription_models(),
            provider_template_models: provider_template_models_from_templates_for_app(
                &provider_templates::load_provider_templates(ctx),
                ctx,
            ),
            local_backend_statuses: Vec::new(),
            last_update: None,
            base_llm_for_terminal_view,
        };
        me.apply_cli_subscription_models_to_model_pools();
        me.apply_provider_template_models_to_model_pools();
        me.refresh_local_ai_choices(ctx);
        me.refresh_byok_provider_templates(ctx);

        // In agent mode eval builds, eagerly kick off a fetch of the model list from the server
        // so that it's available by the time test steps like `set_preferred_agent_mode_llm` run.
        // In production, this is handled reactively (on auth complete, network online, etc.)
        // to avoid duplicate requests at startup.
        #[cfg(feature = "agent_mode_evals")]
        me.refresh_available_models(ctx);

        me
    }

    /// Returns the `LLMInfo` for the base LLM to be used for an Agent Mode request.
    pub fn get_active_base_model<'a>(
        &'a self,
        app: &'a AppContext,
        terminal_view_id: Option<EntityId>,
    ) -> &'a LLMInfo {
        self.get_preferred_base_model(app, terminal_view_id)
    }

    /// Returns `LLMInfo` for the currently selected LLM to be used for Agent Mode.
    fn get_preferred_base_model(
        &self,
        app: &AppContext,
        terminal_view_id: Option<EntityId>,
    ) -> &LLMInfo {
        if let Some(terminal_view_id) = terminal_view_id {
            let raw_override = self.base_llm_for_terminal_view.get(&terminal_view_id);
            if let Some(llm_id) = raw_override {
                if let Some(llm_info) = self
                    .models_by_feature
                    .agent_mode
                    .routable_info_for_id(llm_id, app)
                {
                    return llm_info;
                }
            }
        }

        let profile = AIExecutionProfilesModel::as_ref(app).active_profile(terminal_view_id, app);

        profile
            .data()
            .base_model
            .clone()
            .and_then(|id| {
                self.models_by_feature
                    .agent_mode
                    .routable_info_for_id(&id, app)
            })
            .unwrap_or_else(|| self.fallback_llm_info(&self.models_by_feature.agent_mode, app))
    }

    pub fn get_active_coding_model<'a>(
        &'a self,
        app: &'a AppContext,
        terminal_view_id: Option<EntityId>,
    ) -> &'a LLMInfo {
        self.get_preferred_coding_model(app, terminal_view_id)
    }

    /// Returns `LLMInfo` for user's preferred coding model.
    fn get_preferred_coding_model(
        &self,
        app: &AppContext,
        terminal_view_id: Option<EntityId>,
    ) -> &LLMInfo {
        let profile = AIExecutionProfilesModel::as_ref(app).active_profile(terminal_view_id, app);

        profile
            .data()
            .coding_model
            .clone()
            .and_then(|id| self.models_by_feature.coding.routable_info_for_id(&id, app))
            .unwrap_or_else(|| self.fallback_llm_info(&self.models_by_feature.coding, app))
    }

    /// Returns the set of LLMs available for Agent Mode use.
    pub fn get_base_llm_choices_for_agent_mode(&self) -> impl Iterator<Item = &LLMInfo> {
        // Don't show admin-disabled models in the dropdown
        self.models_by_feature
            .agent_mode
            .choices
            .iter()
            .filter(|llm| !matches!(llm.disable_reason, Some(DisableReason::AdminDisabled)))
    }

    /// Returns the set of LLMs available for coding.
    pub fn get_coding_llm_choices(&self) -> impl Iterator<Item = &LLMInfo> {
        // Don't show admin-disabled models in the dropdown
        self.models_by_feature
            .coding
            .choices
            .iter()
            .filter(|llm| !matches!(llm.disable_reason, Some(DisableReason::AdminDisabled)))
    }

    /// Returns the set of LLMs available for CLI agent.
    pub fn get_cli_agent_llm_choices(&self) -> impl Iterator<Item = &LLMInfo> {
        self.get_cli_agent_available().choices.iter()
    }

    /// Returns the `LLMInfo` for the CLI agent model.
    pub fn get_active_cli_agent_model<'a>(
        &'a self,
        app: &'a AppContext,
        terminal_view_id: Option<EntityId>,
    ) -> &'a LLMInfo {
        let profile = AIExecutionProfilesModel::as_ref(app).active_profile(terminal_view_id, app);

        let available = self.get_cli_agent_available();
        profile
            .data()
            .cli_agent_model
            .clone()
            .and_then(|id| available.routable_info_for_id(&id, app))
            .unwrap_or_else(|| self.fallback_llm_info(available, app))
    }

    /// Returns the default CLI agent model as a fallback.
    pub fn get_default_cli_agent_model(&self) -> &LLMInfo {
        self.get_cli_agent_available().default_llm_info()
    }

    /// Helper to get the AvailableLLMs for cli_agent, falling back to agent_mode.
    fn get_cli_agent_available(&self) -> &AvailableLLMs {
        self.models_by_feature
            .cli_agent
            .as_ref()
            .unwrap_or(&self.models_by_feature.agent_mode)
    }

    /// Returns the set of LLMs available for computer use agent.
    pub fn get_computer_use_llm_choices(&self) -> impl Iterator<Item = &LLMInfo> {
        self.get_computer_use_available().choices.iter()
    }

    /// Returns the `LLMInfo` for the computer use agent model.
    pub fn get_active_computer_use_model<'a>(
        &'a self,
        app: &'a AppContext,
        terminal_view_id: Option<EntityId>,
    ) -> &'a LLMInfo {
        let profile = AIExecutionProfilesModel::as_ref(app).active_profile(terminal_view_id, app);

        let available = self.get_computer_use_available();
        profile
            .data()
            .computer_use_model
            .clone()
            .and_then(|id| available.routable_info_for_id(&id, app))
            .unwrap_or_else(|| self.fallback_llm_info(available, app))
    }

    /// Returns the default computer use model as a fallback.
    pub fn get_default_computer_use_model(&self) -> &LLMInfo {
        self.get_computer_use_available().default_llm_info()
    }

    /// Helper to get the AvailableLLMs for computer_use.
    /// Falls back to a computer-use-specific default if None.
    fn get_computer_use_available(&self) -> &AvailableLLMs {
        static DEFAULT: OnceLock<AvailableLLMs> = OnceLock::new();
        self.models_by_feature
            .computer_use
            .as_ref()
            .unwrap_or_else(|| DEFAULT.get_or_init(default_computer_use_llms))
    }

    /// Returns metadata about an LLM, if the client knows about it.
    pub fn get_llm_info(&self, id: &LLMId) -> Option<&LLMInfo> {
        self.models_by_feature.info_for_id(id)
    }

    /// Resolves a provider-neutral fallback for request routing. Loom injects
    /// ready local, subscription CLI, and BYOK models into each feature's
    /// choices ahead of hosted choices, so the first routable entry naturally
    /// preserves local-first ordering. The raw catalog default is retained only
    /// when every choice is disabled, allowing the caller to surface the
    /// original setup error instead of inventing a model id.
    fn fallback_llm_info<'a>(
        &'a self,
        available: &'a AvailableLLMs,
        app: &AppContext,
    ) -> &'a LLMInfo {
        available
            .routable_default_llm_info(app)
            .unwrap_or_else(|| available.default_llm_info())
    }

    /// Returns the default base model as a fallback.
    pub fn get_default_base_model(&self) -> &LLMInfo {
        self.models_by_feature.agent_mode.default_llm_info()
    }

    /// Returns the model used for short active-AI helper requests.
    ///
    /// Profile-specific `active_ai_model` falls back to the effective base model.
    pub fn get_active_ai_model<'a>(
        &'a self,
        app: &'a AppContext,
        terminal_view_id: Option<EntityId>,
    ) -> &'a LLMInfo {
        let profile = AIExecutionProfilesModel::as_ref(app).active_profile(terminal_view_id, app);

        if let Some(id) = profile.data().active_ai_model.clone() {
            if let Some(info) = self
                .models_by_feature
                .agent_mode
                .routable_info_for_id(&id, app)
            {
                return info;
            }
        }

        self.get_preferred_base_model(app, terminal_view_id)
    }

    /// Returns the model used for Next Command inline completion and zero-state suggestions.
    ///
    /// Profile-specific `next_command_model` falls back to the effective base model.
    pub fn get_active_next_command_model<'a>(
        &'a self,
        app: &'a AppContext,
        terminal_view_id: Option<EntityId>,
    ) -> &'a LLMInfo {
        let profile = AIExecutionProfilesModel::as_ref(app).active_profile(terminal_view_id, app);

        if let Some(id) = profile.data().next_command_model.clone() {
            if let Some(info) = self
                .models_by_feature
                .agent_mode
                .routable_info_for_id(&id, app)
            {
                return info;
            }
        }

        self.get_preferred_base_model(app, terminal_view_id)
    }

    /// Returns the default coding model as a fallback.
    pub fn get_default_coding_model(&self) -> &LLMInfo {
        self.models_by_feature.coding.default_llm_info()
    }

    /// Returns the preferred Codex model, if set by the server.
    pub fn get_preferred_codex_model(&self) -> Option<&LLMInfo> {
        self.models_by_feature
            .agent_mode
            .preferred_codex_model_id
            .as_ref()
            .and_then(|id| self.models_by_feature.agent_mode.info_for_id(id))
    }

    #[cfg(feature = "integration_tests")]
    pub fn is_available_agent_mode_llm(&self, id: &LLMId) -> bool {
        self.models_by_feature.agent_mode.info_for_id(id).is_some()
    }

    /// Creates a pane-level override for the Agent Mode LLM.
    pub fn update_preferred_agent_mode_llm(
        &mut self,
        preferred_llm_id: &LLMId,
        terminal_view_id: EntityId,
        ctx: &mut ModelContext<Self>,
    ) {
        let profile =
            AIExecutionProfilesModel::as_ref(ctx).active_profile(Some(terminal_view_id), ctx);

        let profile_default_model_id = profile
            .data()
            .base_model
            .as_ref()
            .and_then(|id| {
                self.models_by_feature
                    .agent_mode
                    .routable_info_for_id(id, ctx)
            })
            .unwrap_or_else(|| self.fallback_llm_info(&self.models_by_feature.agent_mode, ctx))
            .id
            .clone();

        // Only remove override if we're setting to the profile's default.
        // Otherwise, always set the override explicitly.
        let changed = if preferred_llm_id == &profile_default_model_id {
            self.base_llm_for_terminal_view
                .remove(&terminal_view_id)
                .is_some()
        } else {
            self.base_llm_for_terminal_view
                .insert(terminal_view_id, preferred_llm_id.clone());
            true
        };

        if changed {
            self.trigger_snapshot_save(ctx);
            ctx.emit(LLMPreferencesEvent::UpdatedActiveAgentModeLLM);
        }
    }

    /// Triggers a snapshot save to persist LLM override changes.
    fn trigger_snapshot_save(&self, ctx: &mut ModelContext<Self>) {
        ctx.dispatch_global_action("workspace:save_app", ());
    }

    pub fn update_preferred_coding_llm(
        &self,
        preferred_llm_id: &LLMId,
        terminal_view_id: Option<EntityId>,
        ctx: &mut ModelContext<Self>,
    ) {
        let new_value = if preferred_llm_id == &self.models_by_feature.coding.default_id {
            None
        } else {
            Some(preferred_llm_id.clone())
        };

        let mut changed = false;
        AIExecutionProfilesModel::handle(ctx).update(ctx, |profiles, ctx| {
            let profile = profiles.active_profile(terminal_view_id, ctx);

            if profile.data().coding_model != new_value {
                profiles.set_coding_model(*profile.id(), new_value, ctx);
                changed = true;
            }
        });

        if changed {
            ctx.emit(LLMPreferencesEvent::UpdatedActiveCodingLLM);
        }
    }

    pub fn new_choices_since_last_update(&self) -> Option<Vec<LLMInfo>> {
        self.last_update.as_ref().map(|update| {
            // We don't want to display new choices if they are warp branded.
            let filter_choices: Vec<LLMInfo> = update
                .new_choices
                .clone()
                .into_iter()
                .filter(|choice| !choice.display_name.starts_with("lite"))
                .collect();

            filter_choices
        })
    }

    pub fn should_show_new_choices_popup(&self, view_id: EntityId) -> bool {
        self.last_update.as_ref().is_some_and(|update| {
            let popup_state = &*update.popup_visibility_state.lock();
            matches!(popup_state, UpdatePopupVisibilityState::WaitingToBeShown)
                || matches!(
                popup_state,
                UpdatePopupVisibilityState::Visible(id) if *id == view_id)
        })
    }

    pub fn mark_new_choices_popup_as_shown(&self, view_id: EntityId) {
        if let Some(update) = self.last_update.as_ref() {
            if matches!(
                &*update.popup_visibility_state.lock(),
                UpdatePopupVisibilityState::WaitingToBeShown
            ) {
                *update.popup_visibility_state.lock() =
                    UpdatePopupVisibilityState::Visible(view_id);
            }
        }
    }

    pub fn hide_llm_popup(&self, view_id: EntityId) {
        if !self.should_show_new_choices_popup(view_id) {
            return;
        }
        let Some(last_update) = self.last_update.as_ref() else {
            return;
        };
        *last_update.popup_visibility_state.lock() = UpdatePopupVisibilityState::Hidden;
    }

    /// Fetches the latest set of models from the server for the currently logged in user, and updates the model.
    pub fn refresh_authed_models(&self, ctx: &mut ModelContext<Self>) {
        // Don't try to fetch auth'd models if the user is not logged in yet.
        if !AuthStateProvider::as_ref(ctx).get().is_logged_in() {
            return;
        }

        let ai_api_client = ServerApiProvider::as_ref(ctx).get_ai_client();
        ctx.spawn(
            async move { ai_api_client.get_feature_model_choices().await },
            |me, result, ctx| match result {
                Ok(update) => {
                    if update != me.models_by_feature {
                        me.on_server_update(update, ctx);
                    }
                }
                Err(e) => {
                    report_error!(e.context("Failed to fetch LLMs from server"));
                }
            },
        );
    }

    /// No auth required (i.e. to populate the pre-login onboarding picker).
    fn refresh_public_models(&self, ctx: &mut ModelContext<Self>) {
        let ai_api_client = ServerApiProvider::as_ref(ctx).get_ai_client();
        ctx.spawn(
            async move { ai_api_client.get_free_available_models(None).await },
            |me, result, ctx| match result {
                Ok(update) => {
                    if update != me.models_by_feature {
                        me.on_server_update(update, ctx);
                    }
                }
                Err(e) => {
                    report_error!(e.context("Failed to fetch free-tier LLMs from server"));
                }
            },
        );
    }

    pub fn refresh_available_models(&self, ctx: &mut ModelContext<Self>) {
        if AuthStateProvider::as_ref(ctx).get().is_logged_in() {
            self.refresh_authed_models(ctx);
        } else {
            self.refresh_public_models(ctx);
        }
        self.refresh_local_ai_choices(ctx);
    }

    fn refresh_local_ai_choices(&self, ctx: &mut ModelContext<Self>) {
        self.refresh_local_models(ctx);
        self.refresh_local_backend_statuses(ctx);
    }

    /// Queries the configured local AI endpoint for available models and injects them
    /// into the agent_mode choices. No-ops if local AI is disabled in settings.
    pub fn refresh_local_models(&self, ctx: &mut ModelContext<Self>) {
        let enabled = *AISettings::as_ref(ctx).local_ai_enabled.value();
        let endpoint = AISettings::as_ref(ctx).local_ai_endpoint.value().clone();
        let api_key = {
            let k = AISettings::as_ref(ctx).local_ai_api_key.value().clone();
            if k.is_empty() {
                None
            } else {
                Some(k)
            }
        };
        let backend_configs = local_backend_configs_from_settings(ctx);

        ctx.spawn(
            async move {
                if !enabled {
                    return vec![];
                }
                let mut models =
                    local_model_discovery::discover_backend_models(backend_configs.clone()).await;

                let custom_endpoint_configured = !endpoint.trim().is_empty();
                let normalized_endpoint = custom_endpoint_configured
                    .then(|| normalize_openai_compatible_base_url(&endpoint, OLLAMA_BASE_URL));
                let duplicates_backend_endpoint = normalized_endpoint.as_ref().is_some_and(|url| {
                    backend_configs.iter().any(|config| {
                        config.enabled
                            && normalize_openai_compatible_base_url(
                                &config.base_url,
                                config.kind_default_base_url(),
                            ) == *url
                    })
                });

                if custom_endpoint_configured && !duplicates_backend_endpoint {
                    models.extend(local_model_discovery::discover(endpoint, api_key).await);
                }

                models
            },
            |me, models, ctx| {
                let local_models_changed = me.local_models != models;
                me.local_models = models;
                me.apply_local_models_to_model_pools();
                ctx.emit(LLMPreferencesEvent::UpdatedAvailableLLMs);
                if local_models_changed {
                    ctx.emit(LLMPreferencesEvent::UpdatedActiveAgentModeLLM);
                }
            },
        );
    }

    pub fn refresh_local_backend_statuses(&self, ctx: &mut ModelContext<Self>) {
        let backend_configs = local_backend_configs_from_settings(ctx);
        ctx.spawn(
            async move { local_model_discovery::discover_known_backends(backend_configs).await },
            |me, statuses, ctx| {
                me.local_backend_statuses = statuses;
                ctx.emit(LLMPreferencesEvent::UpdatedLocalBackendStatuses);
            },
        );
    }

    pub fn local_backend_statuses(&self) -> &[LocalBackendStatus] {
        &self.local_backend_statuses
    }

    pub fn refresh_cli_subscription_models(&mut self, ctx: &mut ModelContext<Self>) {
        let models = cli_subscription_models();
        if self.cli_subscription_models != models {
            self.cli_subscription_models = models;
            self.apply_cli_subscription_models_to_model_pools();
            ctx.emit(LLMPreferencesEvent::UpdatedAvailableLLMs);
        }
    }

    /// Reloads saved provider templates and injects them into model pickers.
    pub fn refresh_provider_template_models(&mut self, ctx: &mut ModelContext<Self>) {
        self.provider_template_models = provider_template_models_from_templates_for_app(
            &provider_templates::load_provider_templates(ctx),
            ctx,
        );
        self.apply_provider_template_models_to_model_pools();
        ctx.emit(LLMPreferencesEvent::UpdatedAvailableLLMs);
    }

    pub fn refresh_byok_provider_templates(&mut self, ctx: &mut ModelContext<Self>) {
        self.refresh_provider_template_models(ctx);

        if !AISettings::as_ref(ctx).are_api_keys_enabled() {
            return;
        }

        let api_keys = ai::api_keys::ApiKeyManager::as_ref(ctx).keys().clone();

        ctx.spawn(
            crate::ai::byok_model_discovery::discover_provider_templates(api_keys),
            |me, templates, ctx| {
                let changed =
                    match provider_templates::replace_discovered_provider_templates(ctx, templates)
                    {
                        Ok(changed) => changed,
                        Err(error) => {
                            log::warn!(
                                "Failed to save discovered BYOK provider templates: {error}"
                            );
                            false
                        }
                    };

                if changed {
                    me.refresh_provider_template_models(ctx);
                }
            },
        );
    }

    pub fn update_feature_model_choices(
        &mut self,
        choices_result: Result<ModelsByFeature, anyhow::Error>,
        ctx: &mut ModelContext<Self>,
    ) {
        if let Ok(choices) = choices_result {
            self.on_server_update(choices, ctx);
        }
    }

    fn on_server_update(&mut self, update: ModelsByFeature, ctx: &mut ModelContext<Self>) {
        let has_existing_persisted_config = get_cached_models(ctx).is_some();

        let old = std::mem::replace(&mut self.models_by_feature, update);

        match serde_json::to_string(&self.models_by_feature) {
            Ok(serialized_update) => {
                if let Err(e) = ctx
                    .private_user_preferences()
                    .write_value(MODELS_BY_FEATURE_CACHE_KEY, serialized_update)
                {
                    log::error!("Failed to cache LLMs: {e}");
                }
            }
            Err(e) => {
                log::error!("Failed to serialize LLMs for cache: {e}");
            }
        }

        self.apply_local_models_to_model_pools();
        self.apply_cli_subscription_models_to_model_pools();
        self.apply_provider_template_models_to_model_pools();

        // Clear any model selections where the model is no longer supported.
        let profiles_model = AIExecutionProfilesModel::handle(ctx);
        profiles_model.update(ctx, |profiles, ctx| {
            for profile_id in profiles.get_all_profile_ids() {
                if let Some(profile) = profiles.get_profile_by_id(profile_id, ctx) {
                    if let Some(preferred_llm_id) = &profile.data().base_model {
                        if self
                            .models_by_feature
                            .agent_mode
                            .info_for_id(preferred_llm_id)
                            .is_none()
                        {
                            profiles.set_base_model(profile_id, None, ctx);
                        }
                    }
                    if let Some(preferred_llm_id) = &profile.data().coding_model {
                        if self
                            .models_by_feature
                            .coding
                            .info_for_id(preferred_llm_id)
                            .is_none()
                        {
                            profiles.set_coding_model(profile_id, None, ctx);
                        }
                    }
                    if let Some(preferred_llm_id) = &profile.data().cli_agent_model {
                        if self
                            .get_cli_agent_available()
                            .info_for_id(preferred_llm_id)
                            .is_none()
                        {
                            profiles.set_cli_agent_model(profile_id, None, ctx);
                        }
                    }
                    if let Some(preferred_llm_id) = &profile.data().computer_use_model {
                        if self
                            .get_computer_use_available()
                            .info_for_id(preferred_llm_id)
                            .is_none()
                        {
                            profiles.set_computer_use_model(profile_id, None, ctx);
                        }
                    }
                    if let Some(preferred_llm_id) = &profile.data().active_ai_model {
                        if self
                            .models_by_feature
                            .agent_mode
                            .info_for_id(preferred_llm_id)
                            .is_none()
                        {
                            profiles.set_active_ai_model(profile_id, None, ctx);
                        }
                    }
                    if let Some(preferred_llm_id) = &profile.data().next_command_model {
                        if self
                            .models_by_feature
                            .agent_mode
                            .info_for_id(preferred_llm_id)
                            .is_none()
                        {
                            profiles.set_next_command_model(profile_id, None, ctx);
                        }
                    }
                }
            }
        });

        let new_choices =
            get_new_agent_mode_choices(&old.agent_mode, &self.models_by_feature.agent_mode);
        if !new_choices.is_empty() {
            self.last_update = Some(AvailableLLMsUpdate {
                new_choices,
                // We shouldn't show the update for the initial LLM config creation.
                popup_visibility_state: Arc::new(FairMutex::new(
                    if has_existing_persisted_config {
                        UpdatePopupVisibilityState::WaitingToBeShown
                    } else {
                        UpdatePopupVisibilityState::Hidden
                    },
                )),
            });
        }

        ctx.emit(LLMPreferencesEvent::UpdatedAvailableLLMs);
    }

    fn apply_local_models_to_model_pools(&mut self) {
        self.models_by_feature
            .agent_mode
            .set_local_models(self.local_models.clone());

        if let Some(cli_agent) = &mut self.models_by_feature.cli_agent {
            cli_agent.set_local_models(self.local_models.clone());
        }
    }

    fn apply_provider_template_models_to_model_pools(&mut self) {
        self.models_by_feature
            .agent_mode
            .set_provider_template_models(self.provider_template_models.clone());

        if let Some(cli_agent) = &mut self.models_by_feature.cli_agent {
            cli_agent.set_provider_template_models(self.provider_template_models.clone());
        }
    }

    fn apply_cli_subscription_models_to_model_pools(&mut self) {
        self.models_by_feature
            .agent_mode
            .set_cli_subscription_models(self.cli_subscription_models.clone());
        self.models_by_feature
            .coding
            .set_cli_subscription_models(self.cli_subscription_models.clone());

        if let Some(cli_agent) = &mut self.models_by_feature.cli_agent {
            cli_agent.set_cli_subscription_models(self.cli_subscription_models.clone());
        }
    }

    pub fn vision_supported(&self, app: &AppContext, terminal_view_id: Option<EntityId>) -> bool {
        self.get_active_base_model(app, terminal_view_id)
            .vision_supported
    }

    pub fn get_base_llm_override(&self, terminal_view_id: EntityId) -> Option<String> {
        if let Some(override_str) = self
            .base_llm_for_terminal_view
            .get(&terminal_view_id)
            .and_then(|llm_id| serde_json::to_string(llm_id).ok())
        {
            return Some(override_str);
        }

        log::debug!("LLM override not found in memory for terminal view: {terminal_view_id:?}");
        None
    }

    /// Removes the LLM override for a terminal view.
    /// This ensures that the new profile's default model is used.
    pub fn remove_llm_override(
        &mut self,
        terminal_view_id: EntityId,
        ctx: &mut ModelContext<Self>,
    ) {
        let old = self.base_llm_for_terminal_view.remove(&terminal_view_id);
        if old.is_some() {
            self.trigger_snapshot_save(ctx);
            ctx.emit(LLMPreferencesEvent::UpdatedActiveAgentModeLLM);
        }
    }
}

fn local_backend_configs_from_settings(ctx: &AppContext) -> Vec<LocalBackendConfig> {
    let settings = AISettings::as_ref(ctx);
    vec![
        LocalBackendConfig {
            kind: LocalBackendKind::Ollama,
            base_url: settings.local_ai_ollama_endpoint.value().clone(),
            api_key: if settings.are_api_keys_enabled() {
                ai::api_keys::ApiKeyManager::as_ref(ctx)
                    .keys()
                    .ollama
                    .clone()
                    .filter(|key| !key.trim().is_empty())
            } else {
                None
            },
            enabled: *settings.local_ai_ollama_enabled.value(),
        },
        LocalBackendConfig {
            kind: LocalBackendKind::LlamaCpp,
            base_url: settings.local_ai_llama_cpp_endpoint.value().clone(),
            api_key: None,
            enabled: *settings.local_ai_llama_cpp_enabled.value(),
        },
        LocalBackendConfig {
            kind: LocalBackendKind::HermesAgent,
            base_url: settings.local_ai_hermes_agent_endpoint.value().clone(),
            api_key: {
                let key = settings.local_ai_hermes_agent_api_key.value().clone();
                (!key.trim().is_empty()).then_some(key)
            },
            enabled: *settings.local_ai_hermes_agent_enabled.value(),
        },
    ]
}

trait LocalBackendConfigExt {
    fn kind_default_base_url(&self) -> &'static str;
}

impl LocalBackendConfigExt for LocalBackendConfig {
    fn kind_default_base_url(&self) -> &'static str {
        match self.kind {
            LocalBackendKind::Ollama => OLLAMA_BASE_URL,
            LocalBackendKind::LlamaCpp => LLAMA_CPP_BASE_URL,
            LocalBackendKind::HermesAgent => HERMES_AGENT_BASE_URL,
        }
    }
}

#[derive(Clone, Debug)]
pub enum LLMPreferencesEvent {
    UpdatedAvailableLLMs,
    UpdatedLocalBackendStatuses,
    UpdatedActiveAgentModeLLM,
    UpdatedActiveCodingLLM,
}

impl Entity for LLMPreferences {
    type Event = LLMPreferencesEvent;
}

impl SingletonEntity for LLMPreferences {}

fn is_local_ai_settings_event(event: &AISettingsChangedEvent) -> bool {
    matches!(
        event,
        AISettingsChangedEvent::LocalAIEnabled { .. }
            | AISettingsChangedEvent::LocalAIEndpoint { .. }
            | AISettingsChangedEvent::LocalAIApiKey { .. }
            | AISettingsChangedEvent::LocalAIOllamaEnabled { .. }
            | AISettingsChangedEvent::LocalAIOllamaEndpoint { .. }
            | AISettingsChangedEvent::LocalAILlamaCppEnabled { .. }
            | AISettingsChangedEvent::LocalAILlamaCppEndpoint { .. }
            | AISettingsChangedEvent::LocalAIHermesAgentEnabled { .. }
            | AISettingsChangedEvent::LocalAIHermesAgentEndpoint { .. }
            | AISettingsChangedEvent::LocalAIHermesAgentApiKey { .. }
    )
}

pub(crate) const PROVIDER_TEMPLATE_MODEL_PREFIX: &str = "byop:";
const MAX_PROVIDER_TEMPLATE_MODELS_PER_PROVIDER: usize = 100;

pub(crate) fn provider_template_model_id(template: &ProviderTemplate) -> LLMId {
    format!("{PROVIDER_TEMPLATE_MODEL_PREFIX}{}", template.id).into()
}

pub(crate) fn provider_template_id_from_model_id(id: &LLMId) -> Option<String> {
    id.to_string()
        .strip_prefix(PROVIDER_TEMPLATE_MODEL_PREFIX)
        .map(str::to_string)
        .filter(|id| !id.is_empty())
}

fn is_provider_template_model_id(id: &LLMId) -> bool {
    provider_template_id_from_model_id(id).is_some()
}

fn is_local_model_id(id: &LLMId) -> bool {
    matches!(
        id.as_str(),
        local_model_id if local_model_id.starts_with("local:")
            || local_model_id.starts_with("ollama:")
            || local_model_id.starts_with("llama.cpp:")
            || local_model_id.starts_with("hermes-agent:")
    )
}

fn is_cli_subscription_model_id(id: &LLMId) -> bool {
    matches!(id.as_str(), "claude-code" | "codex" | "gemini")
}

struct CliSubscriptionModel {
    id: &'static str,
    display_name: &'static str,
    provider: LLMProvider,
    binary: &'static str,
    description: &'static str,
}

fn cli_subscription_models() -> Vec<LLMInfo> {
    [
        CliSubscriptionModel {
            id: "claude-code",
            display_name: "Claude Code",
            provider: LLMProvider::Anthropic,
            binary: "claude",
            description: "Subscription-backed via the authenticated Claude Code CLI.",
        },
        CliSubscriptionModel {
            id: "codex",
            display_name: "ChatGPT / Codex",
            provider: LLMProvider::OpenAI,
            binary: "codex",
            description: "Subscription-backed via the authenticated Codex CLI.",
        },
        CliSubscriptionModel {
            id: "gemini",
            display_name: "Gemini CLI",
            provider: LLMProvider::Google,
            binary: "gemini",
            description: "Account-backed via the authenticated Gemini CLI.",
        },
    ]
    .into_iter()
    .map(cli_subscription_llm_info)
    .collect()
}

fn cli_subscription_llm_info(model: CliSubscriptionModel) -> LLMInfo {
    let binary_detected = which::which(model.binary).is_ok();
    let description = if binary_detected {
        model.description.to_string()
    } else {
        format!(
            "{} Install `{}` and authenticate it from Local AI settings.",
            model.description, model.binary
        )
    };

    LLMInfo {
        display_name: model.display_name.to_string(),
        base_model_name: model.id.to_string(),
        id: model.id.into(),
        reasoning_level: None,
        usage_metadata: LLMUsageMetadata {
            request_multiplier: 1,
            credit_multiplier: None,
        },
        description: Some(description),
        disable_reason: (!binary_detected).then_some(DisableReason::CliSetupIncomplete),
        vision_supported: false,
        spec: Some(LLMSpec {
            cost: 0.,
            quality: 0.,
            speed: 0.,
        }),
        provider: model.provider,
        host_configs: HashMap::new(),
        discount_percentage: None,
    }
}

#[cfg(test)]
fn provider_template_models_from_templates(templates: &[ProviderTemplate]) -> Vec<LLMInfo> {
    provider_template_models_from_templates_with_readiness(templates, None)
}

fn provider_template_models_from_templates_for_app(
    templates: &[ProviderTemplate],
    app: &AppContext,
) -> Vec<LLMInfo> {
    use ai::api_keys::ApiKeyManager;

    let readiness = ProviderTemplateModelReadiness {
        api_keys_enabled: AISettings::as_ref(app).are_api_keys_enabled(),
        api_keys: ApiKeyManager::as_ref(app).keys().clone(),
    };
    provider_template_models_from_templates_with_readiness(templates, Some(&readiness))
}

fn provider_template_models_from_templates_with_readiness(
    templates: &[ProviderTemplate],
    readiness: Option<&ProviderTemplateModelReadiness>,
) -> Vec<LLMInfo> {
    let mut provider_counts = HashMap::new();
    templates
        .iter()
        .filter(|template| {
            template.kind == ProviderTemplateKind::ApiKey && template.protocol.is_some()
        })
        .filter(|template| {
            let count = provider_counts
                .entry(template.provider_id.clone())
                .or_insert(0usize);
            if *count >= MAX_PROVIDER_TEMPLATE_MODELS_PER_PROVIDER {
                return false;
            }
            *count += 1;
            true
        })
        .map(|template| provider_template_llm_info_with_readiness(template, readiness))
        .collect()
}

#[cfg(test)]
fn provider_template_llm_info(template: &ProviderTemplate) -> LLMInfo {
    provider_template_llm_info_with_readiness(template, None)
}

struct ProviderTemplateModelReadiness {
    api_keys_enabled: bool,
    api_keys: ai::api_keys::ApiKeys,
}

fn provider_template_llm_info_with_readiness(
    template: &ProviderTemplate,
    readiness: Option<&ProviderTemplateModelReadiness>,
) -> LLMInfo {
    let protocol = template
        .protocol
        .map(|protocol| protocol.label())
        .unwrap_or("BYOK");
    let readiness_message =
        readiness.and_then(|readiness| provider_template_unavailable_reason(template, readiness));
    LLMInfo {
        display_name: format!("{} - {}", template.provider_name, template.model_name),
        base_model_name: template.model_name.clone(),
        id: provider_template_model_id(template),
        reasoning_level: None,
        usage_metadata: LLMUsageMetadata {
            request_multiplier: 1,
            credit_multiplier: None,
        },
        description: Some(match readiness_message {
            Some(reason) => format!("BYOK via {protocol} - {reason}"),
            None => format!("BYOK via {protocol}"),
        }),
        disable_reason: readiness_message.map(|_| DisableReason::ByokSetupIncomplete),
        vision_supported: template.capabilities.image_input.unwrap_or(false),
        spec: Some(LLMSpec {
            cost: 0.,
            quality: 0.,
            speed: 0.,
        }),
        provider: provider_template_llm_provider(template),
        host_configs: HashMap::new(),
        discount_percentage: None,
    }
}

fn provider_template_unavailable_reason(
    template: &ProviderTemplate,
    readiness: &ProviderTemplateModelReadiness,
) -> Option<&'static str> {
    if template.protocol.is_none() {
        return Some("provider protocol missing; quick-add this model again from the catalog");
    }
    if !provider_template_has_endpoint(template) {
        return Some("provider endpoint missing; add a base URL in AI settings");
    }
    if !readiness.api_keys_enabled {
        return Some("API keys disabled in AI settings");
    }
    if template.requires_api_key() && template.api_key(&readiness.api_keys).is_none() {
        return Some("provider API key missing in AI settings");
    }
    None
}

fn provider_template_has_endpoint(template: &ProviderTemplate) -> bool {
    template.has_plannable_endpoint()
}

fn provider_template_llm_provider(template: &ProviderTemplate) -> LLMProvider {
    match template.provider_id.trim().to_ascii_lowercase().as_str() {
        "openai" => LLMProvider::OpenAI,
        "nvidia" | "nim" | "nvidia-nim" => LLMProvider::Nvidia,
        "anthropic" | "claude" => LLMProvider::Anthropic,
        "google" | "gemini" => LLMProvider::Google,
        "ollama" => LLMProvider::Local,
        "xai" | "x-ai" => LLMProvider::Xai,
        _ => LLMProvider::Unknown,
    }
}

/// True when `id` is a provider-template (`byop:`) model whose saved template is
/// fully configured (endpoint present, API keys enabled, and a key present when
/// the protocol requires one).
///
/// A custom BYOK provider maps to [`LLMProvider::Unknown`], for which
/// [`is_using_api_key_for_provider`] always returns `false`. Without this check,
/// a custom default would never count as "covered" and the default-model switch
/// prompt would keep nagging the user to abandon the very model they chose.
pub(crate) fn provider_template_model_is_ready(id: &LLMId, app: &AppContext) -> bool {
    if provider_template_id_from_model_id(id).is_none() {
        return false;
    }
    let readiness = ProviderTemplateModelReadiness {
        api_keys_enabled: AISettings::as_ref(app).are_api_keys_enabled(),
        api_keys: ai::api_keys::ApiKeyManager::as_ref(app).keys().clone(),
    };
    provider_templates::load_provider_templates(app)
        .iter()
        .find(|template| &provider_template_model_id(template) == id)
        .is_some_and(|template| {
            provider_template_unavailable_reason(template, &readiness).is_none()
        })
}

fn get_new_agent_mode_choices(
    old_config: &AvailableLLMs,
    new_config: &AvailableLLMs,
) -> Vec<LLMInfo> {
    let old_ids: HashSet<_> = old_config.choices.iter().map(|info| &info.id).collect();
    new_config
        .choices
        .iter()
        .filter(|info| !old_ids.contains(&info.id))
        .cloned()
        .collect()
}

/// Gets the last cached LLM metadata.
fn get_cached_models(app: &mut AppContext) -> Option<ModelsByFeature> {
    let value = app
        .private_user_preferences()
        .read_value(MODELS_BY_FEATURE_CACHE_KEY)
        .ok()
        .flatten()?;

    // Try to deserialize to the [`ModelsByFeature`] type.
    match serde_json::from_str::<ModelsByFeature>(value.as_str()) {
        Ok(config) => Some(config),
        Err(e1) => {
            // If that fails, try to deserialize directly to [`AvailableLLMs`].
            // Before we had model choice by feature, all available LLMs were solely
            // for Agent Mode.
            match serde_json::from_str::<AvailableLLMs>(value.as_str()) {
                Ok(config) => Some(ModelsByFeature {
                    agent_mode: config,
                    ..Default::default()
                }),
                Err(e2) => {
                    log::warn!("Failed to deserialize cached LLMs: {e1}\n{e2}");
                    None
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "llms_tests.rs"]
mod tests;
