pub(crate) mod convert_conversation;
mod convert_from;
mod convert_to;
mod r#impl;
mod local_llm;
mod native_provider_llm;
pub(crate) mod subprocess_llm;

pub use ai::agent::convert::ConvertToAPITypeError;
use ai::api_keys::ApiKeyManager;
pub use convert_from::{
    user_inputs_from_messages, ConversionParams, ConvertAPIMessageToClientOutputMessage,
    MaybeAIAgentOutputMessage, MessageToAIAgentOutputMessageError,
};

pub use r#impl::generate_multi_agent_output;

use futures_lite::Stream;
use serde::Serialize;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use warp_core::channel::ChannelState;
use warp_core::execution_mode::AppExecutionMode;
use warp_core::features::FeatureFlag;

use crate::ai::agent::conversation::AIConversationId;
use crate::ai::ambient_agents::AmbientAgentTaskId;
use crate::{
    ai::{blocklist::SessionContext, llms::LLMId},
    server::server_api::AIApiError,
};

use super::{AIAgentInput, MCPContext, MCPServer, RequestMetadata, Suggestions};
use crate::ai::blocklist::{BlocklistAIPermissions, RequestInput};
use crate::ai::execution_profiles::profiles::AIExecutionProfilesModel;
use crate::ai::mcp::templatable_manager::TemplatableMCPServerInfo;
use crate::ai::mcp::TemplatableMCPServerManager;
use crate::ai::prompt_templates::{self, PromptTemplateSlot};
use crate::ai::provider_templates::{self, ProviderTemplate};
#[cfg(feature = "private_orchestration")]
use crate::orchestration::conductor;

/// Returns Some(description) when the server name matches Conductor and
/// the private-orchestration feature is enabled. Returns None otherwise.
fn resolve_conductor_description(name: &str, raw: &str) -> Option<String> {
    #[cfg(feature = "private_orchestration")]
    {
        if conductor::is_conductor_server_name(name) {
            return Some(conductor::mcp_server_description(raw));
        }
    }
    let _ = (name, raw);
    None
}
use crate::repo_intelligence::gitnexus;
use crate::settings::AISettings;
use crate::terminal::safe_mode_settings::get_secret_obfuscation_mode;
use crate::workspaces::user_workspaces::UserWorkspaces;
use settings::Setting;
use warp_core::user_preferences::GetUserPreferences;
use warpui::{AppContext, EntityId, SingletonEntity as _};

/// Unique, server-generated conversation-scoped token to be roundtripped to the API when sending
/// requests that follow-up within a given conversation.
#[derive(Serialize, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ServerConversationToken(String);

impl ServerConversationToken {
    pub fn new(id: String) -> Self {
        Self(id)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn debug_link(&self) -> String {
        format!(
            "{}/debug/maa/{}",
            ChannelState::server_root_url(),
            self.as_str()
        )
    }

    pub fn conversation_link(&self) -> String {
        format!(
            "{}/conversation/{}",
            ChannelState::server_root_url(),
            self.as_str()
        )
    }
}

impl From<ServerConversationToken> for String {
    fn from(value: ServerConversationToken) -> Self {
        value.0
    }
}

// Conversions between AI ServerConversationToken and protocol ServerConversationToken
impl From<session_sharing_protocol::common::ServerConversationToken> for ServerConversationToken {
    fn from(token: session_sharing_protocol::common::ServerConversationToken) -> Self {
        Self(token.to_string())
    }
}

impl TryFrom<ServerConversationToken>
    for session_sharing_protocol::common::ServerConversationToken
{
    type Error = uuid::Error;

    fn try_from(token: ServerConversationToken) -> Result<Self, Self::Error> {
        token.as_str().parse()
    }
}

#[derive(Debug, Clone)]
pub struct RequestParams {
    pub input: Vec<AIAgentInput>,
    pub conversation_token: Option<ServerConversationToken>,
    pub forked_from_conversation_token: Option<ServerConversationToken>,
    pub ambient_agent_task_id: Option<AmbientAgentTaskId>,
    pub tasks: Vec<warp_multi_agent_api::Task>,
    pub existing_suggestions: Option<Suggestions>,
    pub metadata: Option<RequestMetadata>,
    pub session_context: SessionContext,
    pub model: LLMId,
    #[allow(unused)]
    pub coding_model: LLMId,
    pub cli_agent_model: LLMId,
    pub computer_use_model: LLMId,
    pub is_memory_enabled: bool,
    pub warp_drive_context_enabled: bool,
    pub mcp_context: Option<MCPContext>,
    pub planning_enabled: bool,
    should_redact_secrets: bool,

    /// User-provided API keys for AI providers (BYO API Key).
    pub api_keys: Option<warp_multi_agent_api::request::settings::ApiKeys>,
    pub allow_use_of_warp_credits_with_byok: bool,
    pub autonomy_level: warp_multi_agent_api::AutonomyLevel,
    pub isolation_level: warp_multi_agent_api::IsolationLevel,
    pub web_search_enabled: bool,
    pub computer_use_enabled: bool,
    pub ask_user_question_enabled: bool,
    pub research_agent_enabled: bool,
    pub orchestration_enabled: bool,
    pub supported_tools_override: Option<Vec<warp_multi_agent_api::ToolType>>,
    /// The conversation ID of the parent agent that spawned this child agent, if any.
    pub parent_agent_id: Option<String>,
    /// The display name for this agent (e.g. "Agent 1"), assigned by the orchestrator.
    pub agent_name: Option<String>,
    /// Local AI endpoint from settings (populated at request construction time).
    /// Empty string means not configured via settings.
    pub local_ai_endpoint: String,
    /// Local AI API key from settings, if set.
    pub local_ai_api_key: Option<String>,
    /// Ollama endpoint from settings when Ollama routing is enabled.
    pub local_ai_ollama_endpoint: String,
    /// Ollama API key from API key settings, if enabled and set.
    pub local_ai_ollama_api_key: Option<String>,
    /// llama.cpp endpoint from settings when llama.cpp routing is enabled.
    pub local_ai_llama_cpp_endpoint: String,
    /// Hermes Agent endpoint from settings when Hermes Agent routing is enabled.
    pub local_ai_hermes_agent_endpoint: String,
    /// Hermes Agent API key from settings, if set.
    pub local_ai_hermes_agent_api_key: Option<String>,
    /// Local-only Agent system prompt template text for the active execution profile.
    pub agent_system_prompt_template: Option<String>,
    /// Display name for the active execution profile used by local prompt templates.
    pub active_profile_name: String,
    /// Saved non-secret provider templates for native BYOK routing.
    pub(crate) provider_templates: Vec<ProviderTemplate>,
    /// Existing secure-store API keys used by native BYOK routing.
    pub native_provider_api_keys: ai::api_keys::ApiKeys,
}

pub type Event = Result<warp_multi_agent_api::ResponseEvent, Arc<AIApiError>>;

#[cfg(not(target_family = "wasm"))]
pub type ResponseStream = Pin<Box<dyn Stream<Item = Event> + Send + 'static>>;

// The WASM version of this type has no bound on `Send`, which is an unnecessary bound when
// targeting wasm because the browser is single-threaded (and we don't leverage WebWorkers for async
// execution in WoW).
#[cfg(target_family = "wasm")]
pub type ResponseStream = Pin<Box<dyn Stream<Item = Event>>>;

#[derive(Debug, Clone)]
pub struct ConversationData {
    pub id: AIConversationId,
    pub tasks: Vec<warp_multi_agent_api::Task>,
    pub server_conversation_token: Option<ServerConversationToken>,
    pub forked_from_conversation_token: Option<ServerConversationToken>,
    pub ambient_agent_task_id: Option<AmbientAgentTaskId>,
    pub existing_suggestions: Option<Suggestions>,
}

impl RequestParams {
    pub fn new(
        terminal_view_id: Option<EntityId>,
        session_context: SessionContext,
        request_input: &RequestInput,
        conversation: ConversationData,
        metadata: Option<RequestMetadata>,
        app: &AppContext,
    ) -> Self {
        let ai_settings = AISettings::as_ref(app);
        let is_memory_enabled = ai_settings.is_memory_enabled(app);
        let warp_drive_context_enabled = ai_settings.is_warp_drive_context_enabled(app);

        // Build MCP context - either grouped by server or flat lists based on feature flag
        let mcp_context = if FeatureFlag::MCPGroupedServerContext.is_enabled() {
            // Group MCP tools and resources by server
            let templatable_manager = TemplatableMCPServerManager::as_ref(app);

            let mut active_servers: Vec<&TemplatableMCPServerInfo> = templatable_manager
                .get_active_templatable_servers()
                .values()
                .copied()
                .collect();

            // If file-based MCP servers are enabled, add active servers in scope of
            // the user's current working directory
            if let Some(cwd) = session_context.current_working_directory() {
                active_servers.extend(
                    templatable_manager
                        .get_active_file_based_servers(Path::new(cwd), app)
                        .values(),
                );
            }

            // Include any ephemeral MCP servers started via the Oz CLI.
            active_servers.extend(
                templatable_manager
                    .get_active_cli_spawned_servers()
                    .values(),
            );

            let servers: Vec<MCPServer> = active_servers
                .into_iter()
                .map(|server| MCPServer {
                    name: server.name().to_string(),
                    description: if gitnexus::is_gitnexus_server_name(server.name()) {
                        gitnexus::mcp_server_description(server.description().unwrap_or_default())
                    } else if let Some(desc) = resolve_conductor_description(
                        server.name(),
                        server.description().unwrap_or_default(),
                    ) {
                        desc
                    } else {
                        server.description().unwrap_or_default().to_string()
                    },
                    id: server.installation_id().to_string(),
                    resources: server.resources().to_vec(),
                    tools: server.tools().to_vec(),
                })
                .collect();

            if servers.is_empty() {
                None
            } else {
                #[allow(deprecated)]
                Some(MCPContext {
                    resources: vec![],
                    tools: vec![],
                    servers,
                })
            }
        } else {
            // Flat lists of resources and tools
            let templatable_mcp_manager = TemplatableMCPServerManager::as_ref(app);
            let resources = templatable_mcp_manager
                .resources()
                .cloned()
                .collect::<Vec<_>>();
            let tools = templatable_mcp_manager.tools().cloned().collect::<Vec<_>>();

            #[allow(deprecated)]
            (!resources.is_empty() || !tools.is_empty()).then_some(MCPContext {
                resources,
                tools,
                servers: vec![],
            })
        };

        let should_redact_secrets = get_secret_obfuscation_mode(app).should_redact_secret();

        let user_workspaces = UserWorkspaces::as_ref(app);
        let ai_settings = AISettings::as_ref(app);
        let api_keys = ApiKeyManager::as_ref(app).api_keys_for_request(
            ai_settings.are_api_keys_enabled(),
            user_workspaces.is_aws_bedrock_credentials_enabled(app),
        );
        let native_provider_api_keys = if ai_settings.are_api_keys_enabled() {
            ApiKeyManager::as_ref(app).keys().clone()
        } else {
            ai::api_keys::ApiKeys::default()
        };
        let app_execution_mode = AppExecutionMode::as_ref(app);
        let autonomy_level = if app_execution_mode.is_autonomous() {
            warp_multi_agent_api::AutonomyLevel::Unsupervised
        } else {
            warp_multi_agent_api::AutonomyLevel::Supervised
        };

        let isolation_level = if app_execution_mode.is_sandboxed() {
            warp_multi_agent_api::IsolationLevel::Sandbox
        } else {
            warp_multi_agent_api::IsolationLevel::None
        };

        let web_search_enabled =
            BlocklistAIPermissions::as_ref(app).get_web_search_enabled(app, terminal_view_id);
        let research_agent_enabled = app
            .private_user_preferences()
            .read_value("ResearchAgentEnabled")
            .ok()
            .flatten()
            .and_then(|s| s.parse().ok())
            .unwrap_or_default();
        let is_ambient_agent = conversation.ambient_agent_task_id.is_some();
        let computer_use_enabled = FeatureFlag::AgentModeComputerUse.is_enabled()
            && BlocklistAIPermissions::as_ref(app)
                .get_computer_use_setting(app, terminal_view_id)
                .is_enabled()
            && computer_use::is_supported_on_current_platform()
            && (FeatureFlag::LocalComputerUse.is_enabled() || is_ambient_agent);
        let ask_user_question_enabled = BlocklistAIPermissions::as_ref(app)
            .get_ask_user_question_setting(app, terminal_view_id)
            != crate::ai::execution_profiles::AskUserQuestionPermission::Never;

        let orchestration_enabled = ai_settings.is_orchestration_enabled(app)
            && session_context
                .session_type()
                .as_ref()
                .is_none_or(|t| matches!(t, crate::terminal::model::session::SessionType::Local));

        let local_ai_endpoint = if *ai_settings.local_ai_enabled.value() {
            ai_settings.local_ai_endpoint.value().clone()
        } else {
            String::new()
        };
        let local_ai_api_key = {
            let k = ai_settings.local_ai_api_key.value().clone();
            if k.is_empty() {
                None
            } else {
                Some(k)
            }
        };
        let local_ai_ollama_endpoint = if *ai_settings.local_ai_enabled.value()
            && *ai_settings.local_ai_ollama_enabled.value()
        {
            ai_settings.local_ai_ollama_endpoint.value().clone()
        } else {
            String::new()
        };
        let local_ai_ollama_api_key = if *ai_settings.local_ai_enabled.value()
            && *ai_settings.local_ai_ollama_enabled.value()
        {
            native_provider_api_keys
                .ollama
                .clone()
                .filter(|key| !key.trim().is_empty())
        } else {
            None
        };
        let local_ai_llama_cpp_endpoint = if *ai_settings.local_ai_enabled.value()
            && *ai_settings.local_ai_llama_cpp_enabled.value()
        {
            ai_settings.local_ai_llama_cpp_endpoint.value().clone()
        } else {
            String::new()
        };
        let local_ai_hermes_agent_endpoint = if *ai_settings.local_ai_enabled.value()
            && *ai_settings.local_ai_hermes_agent_enabled.value()
        {
            ai_settings.local_ai_hermes_agent_endpoint.value().clone()
        } else {
            String::new()
        };
        let local_ai_hermes_agent_api_key = if *ai_settings.local_ai_enabled.value()
            && *ai_settings.local_ai_hermes_agent_enabled.value()
        {
            let key = ai_settings.local_ai_hermes_agent_api_key.value().clone();
            (!key.trim().is_empty()).then_some(key)
        } else {
            None
        };
        let active_profile =
            AIExecutionProfilesModel::as_ref(app).active_profile(terminal_view_id, app);
        let active_profile_name = if active_profile.data().is_default_profile {
            "Default".to_string()
        } else {
            active_profile.data().name.clone()
        };
        // This gates hosted fallback for BYOK/provider failures only. An explicitly
        // selected hosted model still routes through the hosted provider path.
        let allow_use_of_warp_credits_with_byok = active_profile
            .data()
            .resolved_cloud_escalation_enabled(*ai_settings.can_use_warp_credits_with_byok);
        let agent_system_prompt_template = prompt_templates::load_prompt_template_store(app)
            .template_set(&prompt_templates::profile_key_for_info(&active_profile))
            .and_then(|templates| {
                templates
                    .template(PromptTemplateSlot::AgentSystem)
                    .map(str::to_string)
            });

        Self {
            input: request_input.all_inputs().cloned().collect(),
            conversation_token: conversation.server_conversation_token,
            forked_from_conversation_token: conversation.forked_from_conversation_token,
            ambient_agent_task_id: conversation.ambient_agent_task_id,
            tasks: conversation.tasks,
            existing_suggestions: conversation.existing_suggestions,
            metadata,
            session_context,
            model: request_input.model_id.clone(),
            coding_model: request_input.coding_model_id.clone(),
            cli_agent_model: request_input.cli_agent_model_id.clone(),
            computer_use_model: request_input.computer_use_model_id.clone(),
            is_memory_enabled,
            warp_drive_context_enabled,
            mcp_context,
            planning_enabled: true,
            should_redact_secrets,
            api_keys,
            allow_use_of_warp_credits_with_byok,
            autonomy_level,
            isolation_level,
            web_search_enabled,
            computer_use_enabled,
            ask_user_question_enabled,
            research_agent_enabled,
            orchestration_enabled,
            supported_tools_override: request_input.supported_tools_override.clone(),
            parent_agent_id: None,
            agent_name: None,
            local_ai_endpoint,
            local_ai_api_key,
            local_ai_ollama_endpoint,
            local_ai_ollama_api_key,
            local_ai_llama_cpp_endpoint,
            local_ai_hermes_agent_endpoint,
            local_ai_hermes_agent_api_key,
            agent_system_prompt_template,
            active_profile_name,
            provider_templates: provider_templates::load_provider_templates(app),
            native_provider_api_keys,
        }
    }
}
