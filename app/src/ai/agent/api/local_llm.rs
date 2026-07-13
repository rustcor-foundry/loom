use std::{env, path::PathBuf, sync::Arc, time::Duration};

use anyhow::{anyhow, Context as _};
use futures_lite::Stream;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use url::Url;
use uuid::Uuid;
use warp_core::features::FeatureFlag;
use warp_multi_agent_api as api;

use crate::ai::{
    agent::{redaction, AIAgentAttachment, AIAgentContext, AIAgentInput},
    llms::provider_template_id_from_model_id,
    local_model_discovery::{self, normalize_openai_compatible_base_url},
    prompt_templates::{self, PromptTemplateContext, PromptTemplateRender},
};
#[cfg(feature = "private_orchestration")]
use crate::orchestration::conductor;

/// Returns Some(guidance) when the server name matches Conductor and
/// the private-orchestration feature is enabled. Returns None otherwise.
fn conductor_guidance_for(name: &str, id: &str) -> Option<String> {
    #[cfg(feature = "private_orchestration")]
    {
        return conductor::local_agent_usage_guidance(name, id);
    }
    #[cfg(not(feature = "private_orchestration"))]
    {
        let _ = (name, id);
        None
    }
}
use crate::repo_intelligence::gitnexus;
use crate::server::server_api::AIApiError;

use super::{Event, RequestParams};

const LOCAL_AI_ENABLED_ENV: &str = "LOOM_LOCAL_AI_ENABLED";
const LOCAL_AI_BASE_URL_ENV: &str = "LOOM_LOCAL_AI_BASE_URL";
const LOCAL_AI_MODEL_ENV: &str = "LOOM_LOCAL_AI_MODEL";
const LOCAL_AI_API_KEY_ENV: &str = "LOOM_LOCAL_AI_API_KEY";
const WSKY_DISTILLER_DIR_ENV: &str = "LOOM_WSKY_DISTILLER_DIR";
const LEGACY_LOCAL_AI_ENABLED_ENV: &str = "WARP_LOCAL_AI_ENABLED";
const LEGACY_LOCAL_AI_BASE_URL_ENV: &str = "WARP_LOCAL_AI_BASE_URL";
const LEGACY_LOCAL_AI_MODEL_ENV: &str = "WARP_LOCAL_AI_MODEL";
const LEGACY_LOCAL_AI_API_KEY_ENV: &str = "WARP_LOCAL_AI_API_KEY";
const LEGACY_WSKY_DISTILLER_DIR_ENV: &str = "WARP_WSKY_DISTILLER_DIR";

const DEFAULT_OLLAMA_BASE_URL: &str = "http://localhost:11434/v1";
const DEFAULT_LLAMA_CPP_BASE_URL: &str = "http://localhost:8080/v1";
const DEFAULT_HERMES_AGENT_BASE_URL: &str = "http://localhost:8642/v1";
const DEFAULT_OLLAMA_MODEL: &str = "qwen2.5-coder:7b";
const MAX_LOCAL_CONTEXT_CHARS: usize = 24_000;
const MAX_LOCAL_CONTEXT_ITEM_CHARS: usize = 8_000;
const LOCAL_AI_CHAT_TIMEOUT: Duration = Duration::from_secs(120);
const DISTILL_WEB_COMMANDS: &[&str] = &["wsky-distill", "distill"];
const RENDER_WEB_COMMANDS: &[&str] = &["wsky-render", "distill-render"];
const BUNDLED_WSKY_DISTILLER_DIR: &str = "wsky-distiller";
const LOCAL_AGENT_SYSTEM_PROMPT: &str =
    "You are Loom's local AI assistant running through a local OpenAI-compatible endpoint. \
Help with terminal and software development tasks. Loom will include local request \
context, attachments, files, project rules, terminal state, and MCP server metadata when \
available. When you need to inspect files, search the project, run shell commands, call \
MCP resources, or propose file edits, use the provided Loom tools. Loom will show and \
execute those tool calls through its normal local approval and safety flow.";

pub async fn try_generate_multi_agent_output(
    params: &RequestParams,
) -> Option<impl Stream<Item = Event> + Send + 'static> {
    let config = LocalLLMConfig::from_request(params)?;
    let events = match generate_events(params, &config).await {
        Ok(events) => events.into_iter().map(Ok).collect(),
        Err(error) => vec![Err(Arc::new(AIApiError::Other(error)))],
    };
    Some(futures_lite::stream::iter(events))
}

fn local_ai_chat_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(LOCAL_AI_CHAT_TIMEOUT)
        .build()
        .expect("local AI chat client should be constructible")
}

#[derive(Debug, Clone)]
struct LocalLLMConfig {
    base_url: String,
    model: String,
    api_key: Option<String>,
    uses_default_model: bool,
}

impl LocalLLMConfig {
    fn from_request(params: &RequestParams) -> Option<Self> {
        let selected_model = params.model.as_str();
        let prefixed_model = LocalModelSelection::from_model_id(selected_model);

        let env_enabled = env_var(LOCAL_AI_ENABLED_ENV, LEGACY_LOCAL_AI_ENABLED_ENV)
            .ok()
            .is_some_and(|value| matches!(value.as_str(), "1" | "true" | "TRUE" | "yes" | "on"));

        // A model id explicitly owned by another backend must never be hijacked
        // by the settings-based local-AI claim below. Without this guard,
        // enabling Local AI (which populates the Ollama endpoint by default)
        // makes `settings_enabled` true and causes this dispatcher — which runs
        // before the subprocess and BYOK/provider-template handlers — to claim
        // CLI-subscription (`claude-code`/`codex`/`gemini`) and BYOK (`byop:`)
        // models and silently reroute them to generic Ollama. Only a
        // local-prefixed (`ollama:`/`llama.cpp:`/`local:`/`hermes-agent:`) or an
        // unowned/`auto`-style model may be routed locally.
        if prefixed_model.is_none()
            && (super::subprocess_llm::is_subprocess_model_id(selected_model)
                || provider_template_id_from_model_id(&params.model).is_some())
        {
            return None;
        }

        // Settings-based enablement: non-empty endpoint means local AI is on in settings.
        let settings_enabled = !params.local_ai_endpoint.is_empty()
            || !params.local_ai_ollama_endpoint.is_empty()
            || !params.local_ai_llama_cpp_endpoint.is_empty()
            || !params.local_ai_hermes_agent_endpoint.is_empty();

        if !env_enabled && !settings_enabled && prefixed_model.is_none() {
            return None;
        }

        let default_base_url = prefixed_model
            .as_ref()
            .map(|selection| selection.provider.default_base_url())
            .unwrap_or(DEFAULT_OLLAMA_BASE_URL);
        let selected_provider = prefixed_model
            .as_ref()
            .map(|selection| selection.provider)
            .unwrap_or_else(|| {
                if non_empty_endpoint(&params.local_ai_endpoint).is_some() {
                    LocalProvider::Generic
                } else {
                    LocalProvider::Ollama
                }
            });

        let settings_base_url = prefixed_model
            .as_ref()
            .and_then(|selection| match selection.provider {
                LocalProvider::Generic => non_empty_endpoint(&params.local_ai_endpoint),
                LocalProvider::Ollama => non_empty_endpoint(&params.local_ai_ollama_endpoint)
                    .or_else(|| non_empty_endpoint(&params.local_ai_endpoint)),
                LocalProvider::LlamaCpp => non_empty_endpoint(&params.local_ai_llama_cpp_endpoint)
                    .or_else(|| non_empty_endpoint(&params.local_ai_endpoint)),
                LocalProvider::HermesAgent => {
                    non_empty_endpoint(&params.local_ai_hermes_agent_endpoint)
                }
            })
            .or_else(|| non_empty_endpoint(&params.local_ai_endpoint));

        // Env vars take priority over settings.
        let base_url = env_var(LOCAL_AI_BASE_URL_ENV, LEGACY_LOCAL_AI_BASE_URL_ENV)
            .ok()
            .or(settings_base_url)
            .unwrap_or_else(|| default_base_url.to_string());
        let base_url = normalize_openai_compatible_base_url(&base_url, default_base_url);

        let api_key = env_var(LOCAL_AI_API_KEY_ENV, LEGACY_LOCAL_AI_API_KEY_ENV)
            .ok()
            .or_else(|| match selected_provider {
                LocalProvider::Generic => params.local_ai_api_key.clone(),
                LocalProvider::HermesAgent => params.local_ai_hermes_agent_api_key.clone(),
                LocalProvider::Ollama => params.local_ai_ollama_api_key.clone(),
                LocalProvider::LlamaCpp => None,
            });

        let env_model = env_var(LOCAL_AI_MODEL_ENV, LEGACY_LOCAL_AI_MODEL_ENV).ok();
        let model = prefixed_model
            .map(|selection| selection.model)
            .or_else(|| env_model.clone())
            .unwrap_or_else(|| DEFAULT_OLLAMA_MODEL.to_string());

        Some(Self {
            base_url,
            model,
            api_key,
            uses_default_model: env_model.is_none()
                && LocalModelSelection::from_model_id(selected_model).is_none(),
        })
    }

    fn chat_completions_url(&self) -> String {
        format!("{}/chat/completions", self.base_url.trim_end_matches('/'))
    }
}

fn env_var(name: &str, legacy_name: &str) -> Result<String, env::VarError> {
    env::var(name).or_else(|_| env::var(legacy_name))
}

fn non_empty_endpoint(endpoint: &str) -> Option<String> {
    (!endpoint.trim().is_empty()).then(|| endpoint.to_string())
}

#[derive(Debug, Clone, Copy)]
enum LocalProvider {
    Generic,
    Ollama,
    LlamaCpp,
    HermesAgent,
}

impl LocalProvider {
    fn default_base_url(self) -> &'static str {
        match self {
            Self::Generic | Self::Ollama => DEFAULT_OLLAMA_BASE_URL,
            Self::LlamaCpp => DEFAULT_LLAMA_CPP_BASE_URL,
            Self::HermesAgent => DEFAULT_HERMES_AGENT_BASE_URL,
        }
    }
}

#[derive(Debug, Clone)]
struct LocalModelSelection {
    provider: LocalProvider,
    model: String,
}

impl LocalModelSelection {
    fn from_model_id(model_id: &str) -> Option<Self> {
        model_id
            .strip_prefix("local:")
            .map(|model| (LocalProvider::Generic, model))
            .or_else(|| {
                model_id
                    .strip_prefix("ollama:")
                    .map(|model| (LocalProvider::Ollama, model))
            })
            .or_else(|| {
                model_id
                    .strip_prefix("llama.cpp:")
                    .map(|model| (LocalProvider::LlamaCpp, model))
            })
            .or_else(|| {
                model_id
                    .strip_prefix("hermes-agent:")
                    .map(|model| (LocalProvider::HermesAgent, model))
            })
            .map(|(provider, model)| Self {
                provider,
                model: model.to_owned(),
            })
    }
}

async fn generate_events(
    params: &RequestParams,
    config: &LocalLLMConfig,
) -> anyhow::Result<Vec<api::ResponseEvent>> {
    let existing_task_id = params
        .tasks
        .first()
        .map(|task| task.id.clone())
        .filter(|id| !id.is_empty());
    let task_id = existing_task_id
        .clone()
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let mut prompt_params = params.clone();
    if prompt_params.should_redact_secrets {
        redaction::redact_inputs(&mut prompt_params.input);
    }

    let messages = build_chat_messages(&prompt_params)?;
    let completion =
        request_chat_completion(config, messages, LocalToolCapabilities::from_params(params))
            .await?;

    let conversation_id = params
        .conversation_token
        .as_ref()
        .map(|token| token.as_str().to_string())
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let request_id = Uuid::new_v4().to_string();
    let actions = build_response_actions(
        params,
        &task_id,
        existing_task_id.is_some(),
        &request_id,
        completion,
    );

    Ok(vec![
        api::ResponseEvent {
            r#type: Some(api::response_event::Type::Init(
                api::response_event::StreamInit {
                    conversation_id,
                    request_id: request_id.clone(),
                    run_id: String::new(),
                },
            )),
        },
        api::ResponseEvent {
            r#type: Some(api::response_event::Type::ClientActions(
                api::response_event::ClientActions { actions },
            )),
        },
        api::ResponseEvent {
            r#type: Some(api::response_event::Type::Finished(
                api::response_event::StreamFinished {
                    reason: Some(api::response_event::stream_finished::Reason::Done(
                        api::response_event::stream_finished::Done {},
                    )),
                    request_cost: Some(api::response_event::stream_finished::RequestCost {
                        exact: 0.,
                    }),
                    ..Default::default()
                },
            )),
        },
    ])
}

fn build_response_actions(
    params: &RequestParams,
    task_id: &str,
    task_exists: bool,
    request_id: &str,
    completion: LocalCompletion,
) -> Vec<api::ClientAction> {
    let response_messages = completion.into_messages(task_id, request_id);

    if task_exists {
        return vec![api::ClientAction {
            action: Some(api::client_action::Action::AddMessagesToTask(
                api::client_action::AddMessagesToTask {
                    task_id: task_id.to_string(),
                    messages: response_messages,
                },
            )),
        }];
    }

    let mut messages = Vec::new();
    if let Some(query) = latest_user_query(params) {
        messages.push(api::Message {
            id: Uuid::new_v4().to_string(),
            task_id: task_id.to_string(),
            request_id: request_id.to_string(),
            message: Some(api::message::Message::UserQuery(api::message::UserQuery {
                query,
                ..Default::default()
            })),
            ..Default::default()
        });
    }
    messages.extend(response_messages);

    vec![api::ClientAction {
        action: Some(api::client_action::Action::CreateTask(
            api::client_action::CreateTask {
                task: Some(api::Task {
                    id: task_id.to_string(),
                    description: latest_user_query(params)
                        .map(|query| task_description(&query))
                        .unwrap_or_else(|| "Local AI response".to_string()),
                    messages,
                    ..Default::default()
                }),
            },
        )),
    }]
}

pub(super) fn build_local_completion_response_events(
    params: &RequestParams,
    completion: LocalCompletion,
    fallback_description: &str,
) -> Vec<api::ResponseEvent> {
    let existing_task_id = params
        .tasks
        .first()
        .map(|task| task.id.clone())
        .filter(|id| !id.is_empty());
    let task_id = existing_task_id
        .clone()
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let conversation_id = params
        .conversation_token
        .as_ref()
        .map(|token| token.as_str().to_string())
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let request_id = Uuid::new_v4().to_string();
    let actions = build_response_actions(
        params,
        &task_id,
        existing_task_id.is_some(),
        &request_id,
        completion,
    );

    let mut events = vec![
        api::ResponseEvent {
            r#type: Some(api::response_event::Type::Init(
                api::response_event::StreamInit {
                    conversation_id,
                    request_id: request_id.clone(),
                    run_id: String::new(),
                },
            )),
        },
        api::ResponseEvent {
            r#type: Some(api::response_event::Type::ClientActions(
                api::response_event::ClientActions { actions },
            )),
        },
        api::ResponseEvent {
            r#type: Some(api::response_event::Type::Finished(
                api::response_event::StreamFinished {
                    reason: Some(api::response_event::stream_finished::Reason::Done(
                        api::response_event::stream_finished::Done {},
                    )),
                    request_cost: Some(api::response_event::stream_finished::RequestCost {
                        exact: 0.,
                    }),
                    ..Default::default()
                },
            )),
        },
    ];

    if params.tasks.is_empty() && latest_user_query(params).is_none() {
        if let Some(api::response_event::Type::ClientActions(client_actions)) =
            events.get_mut(1).and_then(|event| event.r#type.as_mut())
        {
            for action in &mut client_actions.actions {
                if let Some(api::client_action::Action::CreateTask(create_task)) =
                    action.action.as_mut()
                {
                    if let Some(task) = create_task.task.as_mut() {
                        task.description = fallback_description.to_string();
                    }
                }
            }
        }
    }

    events
}

#[derive(Debug, Clone, Default)]
pub(super) struct LocalCompletion {
    content: Option<String>,
    tool_calls: Vec<api::message::ToolCall>,
}

#[derive(Debug, Clone, Copy, Default)]
struct LocalToolCapabilities {
    computer_use: bool,
    read_skill: bool,
    ask_user_question: bool,
    fetch_conversation: bool,
    orchestration: bool,
    orchestration_v2: bool,
    wsky_distill: bool,
    wsky_render: bool,
    gitnexus_wrappers: bool,
}

impl LocalToolCapabilities {
    fn from_params(params: &RequestParams) -> Self {
        let gitnexus_wrappers = params.mcp_context.as_ref().is_some_and(|mcp_context| {
            mcp_context
                .servers
                .iter()
                .any(|server| gitnexus::is_gitnexus_server_name(&server.name))
        });

        Self {
            computer_use: FeatureFlag::AgentModeComputerUse.is_enabled()
                && params.computer_use_enabled,
            read_skill: FeatureFlag::ListSkills.is_enabled(),
            ask_user_question: FeatureFlag::AskUserQuestion.is_enabled()
                && params.ask_user_question_enabled,
            fetch_conversation: FeatureFlag::ConversationsAsContext.is_enabled(),
            orchestration: params.orchestration_enabled,
            orchestration_v2: FeatureFlag::OrchestrationV2.is_enabled(),
            wsky_distill: params.web_search_enabled
                && resolve_wsky_command(DISTILL_WEB_COMMANDS).is_some(),
            wsky_render: params.web_search_enabled
                && resolve_wsky_command(RENDER_WEB_COMMANDS).is_some(),
            gitnexus_wrappers,
        }
    }
}

impl LocalCompletion {
    pub(super) fn new(content: Option<String>, tool_calls: Vec<api::message::ToolCall>) -> Self {
        Self {
            content,
            tool_calls,
        }
    }

    #[cfg(test)]
    fn text(content: impl Into<String>) -> Self {
        Self {
            content: Some(content.into()),
            tool_calls: Vec::new(),
        }
    }

    fn into_messages(self, task_id: &str, request_id: &str) -> Vec<api::Message> {
        let mut messages = Vec::new();

        if let Some(content) = self.content.filter(|content| !content.trim().is_empty()) {
            messages.push(api::Message {
                id: Uuid::new_v4().to_string(),
                task_id: task_id.to_string(),
                request_id: request_id.to_string(),
                message: Some(api::message::Message::AgentOutput(
                    api::message::AgentOutput { text: content },
                )),
                ..Default::default()
            });
        }

        for tool_call in self.tool_calls {
            messages.push(api::Message {
                id: Uuid::new_v4().to_string(),
                task_id: task_id.to_string(),
                request_id: request_id.to_string(),
                message: Some(api::message::Message::ToolCall(tool_call)),
                ..Default::default()
            });
        }

        messages
    }
}

pub(super) fn convert_named_tool_call(
    id: Option<String>,
    name: String,
    arguments: Value,
) -> anyhow::Result<api::message::ToolCall> {
    let arguments = match arguments {
        Value::String(arguments) => arguments,
        arguments => serde_json::to_string(&arguments)
            .context("encoding native provider tool call arguments")?,
    };

    convert_openai_tool_call(OpenAIResponseToolCall {
        id,
        function: OpenAIResponseFunction { name, arguments },
    })
}

fn latest_user_query(params: &RequestParams) -> Option<String> {
    for input in params.input.iter().rev() {
        if let Some(query) = input.user_query() {
            return Some(query);
        }
    }

    params.tasks.iter().rev().find_map(|task| {
        task.messages.iter().rev().find_map(|message| {
            if let Some(api::message::Message::UserQuery(user_query)) = message.message.as_ref() {
                Some(user_query.query.clone())
            } else {
                None
            }
        })
    })
}

fn task_description(query: &str) -> String {
    const MAX_DESCRIPTION_CHARS: usize = 80;
    let first_line = query.lines().next().unwrap_or("Local AI response").trim();
    let mut description = first_line
        .chars()
        .take(MAX_DESCRIPTION_CHARS)
        .collect::<String>();
    if first_line.chars().count() > MAX_DESCRIPTION_CHARS {
        description.push_str("...");
    }
    if description.is_empty() {
        "Local AI response".to_string()
    } else {
        description
    }
}

fn build_chat_messages(params: &RequestParams) -> anyhow::Result<Vec<ChatMessage>> {
    let mut messages = vec![ChatMessage::system(build_agent_system_prompt(params))];

    if let Some(context) = build_request_context(params) {
        messages.push(ChatMessage::system(context));
    }

    for task in &params.tasks {
        for message in &task.messages {
            match message.message.as_ref() {
                Some(api::message::Message::UserQuery(user_query)) => {
                    messages.push(ChatMessage::user(user_query.query.clone()));
                }
                Some(api::message::Message::AgentOutput(agent_output)) => {
                    messages.push(ChatMessage::assistant(agent_output.text.clone()));
                }
                Some(api::message::Message::Summarization(summarization)) => {
                    if let Some(api::message::summarization::SummaryType::ConversationSummary(
                        summary,
                    )) = summarization.summary_type.as_ref()
                    {
                        messages.push(ChatMessage::assistant(format!(
                            "Conversation summary: {}",
                            summary.summary
                        )));
                    }
                }
                Some(api::message::Message::ToolCall(tool_call)) => {
                    messages.push(ChatMessage::assistant(format!(
                        "Loom tool call requested:\n{}",
                        truncate_context_item(&format!("{tool_call:#?}"))
                    )));
                }
                Some(api::message::Message::ToolCallResult(tool_call_result)) => {
                    messages.push(ChatMessage::user(format!(
                        "Loom tool result:\n{}",
                        truncate_context_item(&format!("{tool_call_result:#?}"))
                    )));
                }
                _ => {}
            }
        }
    }

    for input in &params.input {
        if let Some(context) = build_input_context(input) {
            messages.push(ChatMessage::system(context));
        }

        if let Some(query) = input.user_query() {
            messages.push(ChatMessage::user(query));
        } else if let Some(input_update) = build_non_query_input(input) {
            messages.push(ChatMessage::user(input_update));
        }
    }

    if messages.iter().all(|message| message.role != "user") {
        return Err(anyhow!(
            "Local AI currently supports user-query turns only; falling back is disabled because local mode is active"
        ));
    }

    Ok(messages)
}

fn build_agent_system_prompt(params: &RequestParams) -> String {
    let context = PromptTemplateContext::new()
        .with_value("profile_name", params.active_profile_name.clone())
        .with_value("selected_model", params.model.as_str().to_string())
        .with_value("role", "agent")
        .with_optional_value(
            "cwd",
            params.session_context.current_working_directory().clone(),
        )
        .with_optional_value(
            "shell",
            params
                .session_context
                .shell()
                .as_ref()
                .map(|shell| format!("{shell:?}")),
        );

    match prompt_templates::render_prompt_template(
        params.agent_system_prompt_template.as_deref(),
        &context,
        LOCAL_AGENT_SYSTEM_PROMPT,
    ) {
        PromptTemplateRender::Custom { prompt } => {
            format!("{prompt}\n\nRequired Loom agent contract:\n{LOCAL_AGENT_SYSTEM_PROMPT}")
        }
        PromptTemplateRender::BuiltIn { prompt }
        | PromptTemplateRender::Fallback { prompt, .. } => prompt,
    }
}

fn build_request_context(params: &RequestParams) -> Option<String> {
    let mut sections = Vec::new();

    if let Some(cwd) = params.session_context.current_working_directory() {
        sections.push(format!("Current working directory: {cwd}"));
    }

    if let Some(shell) = params.session_context.shell() {
        sections.push(format!(
            "Shell: {}",
            truncate_context_item(&format!("{shell:?}"))
        ));
    }

    sections.push(format!(
        "Local settings: memory_enabled={}, warp_drive_context_enabled={}, web_search_enabled={}, \
        planning_enabled={}, autonomy_level={:?}, isolation_level={:?}",
        params.is_memory_enabled,
        params.warp_drive_context_enabled,
        params.web_search_enabled,
        params.planning_enabled,
        params.autonomy_level,
        params.isolation_level
    ));

    if let Some(mcp_context) = &params.mcp_context {
        let mut mcp_lines = Vec::new();

        #[allow(deprecated)]
        for resource in &mcp_context.resources {
            mcp_lines.push(format!(
                "Resource: {} ({})",
                resource.raw.name, resource.raw.uri
            ));
        }

        #[allow(deprecated)]
        for tool in &mcp_context.tools {
            mcp_lines.push(format!(
                "Tool: {} - {}",
                tool.name,
                tool.description.clone().unwrap_or_default()
            ));
        }

        for server in &mcp_context.servers {
            mcp_lines.push(format!(
                "Server: {} - {} ({} resources, {} tools)",
                server.name,
                server.description,
                server.resources.len(),
                server.tools.len()
            ));
            for resource in &server.resources {
                mcp_lines.push(format!(
                    "  Resource: {} ({})",
                    resource.raw.name, resource.raw.uri
                ));
            }
            for tool in &server.tools {
                mcp_lines.push(format!(
                    "  Tool: {} - {}",
                    tool.name,
                    tool.description.clone().unwrap_or_default()
                ));
            }
            if let Some(guidance) = gitnexus::local_agent_usage_guidance(&server.name, &server.id) {
                mcp_lines.push(format!("  Guidance: {guidance}"));
            }
            if let Some(guidance) = conductor_guidance_for(&server.name, &server.id) {
                mcp_lines.push(format!("  Guidance: {guidance}"));
            }
        }

        if !mcp_lines.is_empty() {
            sections.push(format!("Available MCP context:\n{}", mcp_lines.join("\n")));
        }
    }

    (!sections.is_empty()).then(|| {
        format!(
            "Loom request context for the local model:\n{}",
            truncate_context(&sections.join("\n\n"))
        )
    })
}

fn build_input_context(input: &AIAgentInput) -> Option<String> {
    let mut sections = Vec::new();

    if let Some(context) = input.context() {
        let context_sections = context
            .iter()
            .filter_map(format_agent_context)
            .collect::<Vec<_>>();
        if !context_sections.is_empty() {
            sections.push(format!(
                "Attached context:\n{}",
                context_sections.join("\n\n")
            ));
        }
    }

    if let Some(attachments) = input.attachments() {
        let attachment_sections = attachments
            .iter()
            .filter_map(format_attachment)
            .collect::<Vec<_>>();
        if !attachment_sections.is_empty() {
            sections.push(format!(
                "Referenced attachments:\n{}",
                attachment_sections.join("\n\n")
            ));
        }
    }

    (!sections.is_empty()).then(|| {
        format!(
            "Context for the next local AI input:\n{}",
            truncate_context(&sections.join("\n\n"))
        )
    })
}

fn build_non_query_input(input: &AIAgentInput) -> Option<String> {
    match input {
        AIAgentInput::ActionResult { result, .. } => Some(format!(
            "Loom tool result for this conversation:\n{}",
            truncate_context_item(&format!("{result:#?}"))
        )),
        AIAgentInput::MessagesReceivedFromAgents { messages } => Some(format!(
            "Messages received from other agents:\n{}",
            truncate_context_item(&format!("{messages:#?}"))
        )),
        AIAgentInput::EventsFromAgents { events } => Some(format!(
            "Events received from other agents:\n{}",
            truncate_context_item(&format!("{events:#?}"))
        )),
        AIAgentInput::ResumeConversation { .. } => {
            Some("Resume the conversation using the provided Loom context.".to_string())
        }
        AIAgentInput::SummarizeConversation { prompt } => Some(format!(
            "Summarize this conversation. {}",
            prompt.as_deref().unwrap_or_default()
        )),
        _ => None,
    }
}

fn format_agent_context(context: &AIAgentContext) -> Option<String> {
    match context {
        AIAgentContext::Directory {
            pwd,
            home_dir,
            are_file_symbols_indexed,
        } => Some(format!(
            "Directory: pwd={}, home={}, file_symbols_indexed={are_file_symbols_indexed}",
            pwd.as_deref().unwrap_or_default(),
            home_dir.as_deref().unwrap_or_default()
        )),
        AIAgentContext::SelectedText(text) => Some(format!(
            "Selected terminal text:\n{}",
            truncate_context_item(text)
        )),
        AIAgentContext::ExecutionEnvironment(execution_context) => Some(format!(
            "Execution environment:\n{}",
            serde_json::to_string_pretty(execution_context)
                .unwrap_or_else(|_| format!("{execution_context:?}"))
        )),
        AIAgentContext::CurrentTime { current_time } => {
            Some(format!("Current time: {}", current_time.to_rfc3339()))
        }
        AIAgentContext::Image(image) => Some(format!(
            "Image attachment: {} ({}, base64 omitted for local text model)",
            image.file_name, image.mime_type
        )),
        AIAgentContext::Codebase { path, name } => {
            Some(format!("Indexed codebase: {name} at {path}"))
        }
        AIAgentContext::ProjectRules {
            root_path,
            active_rules,
            additional_rule_paths,
        } => Some(format!(
            "Project rules for {root_path}:\nactive_rules={}\nadditional_rule_paths={}",
            truncate_context_item(&format!("{active_rules:#?}")),
            additional_rule_paths.join(", ")
        )),
        AIAgentContext::File(file) => Some(format!(
            "File context: {} {:?}\n{}",
            file.file_name,
            file.line_range,
            match &file.content {
                crate::ai::agent::AnyFileContent::StringContent(content) =>
                    truncate_context_item(content),
                crate::ai::agent::AnyFileContent::BinaryContent(content) =>
                    format!("[binary file content omitted, {} bytes]", content.len()),
            }
        )),
        AIAgentContext::Git { head, branch } => Some(format!(
            "Git context: head={head}, branch={}",
            branch.as_deref().unwrap_or_default()
        )),
        AIAgentContext::Skills { skills } => Some(format!(
            "Available skills:\n{}",
            truncate_context_item(&format!("{skills:#?}"))
        )),
        AIAgentContext::Block(block) => Some(format!(
            "Terminal block context:\n{}",
            truncate_context_item(&format!("{block:#?}"))
        )),
    }
}

fn format_attachment(attachment: &AIAgentAttachment) -> Option<String> {
    match attachment {
        AIAgentAttachment::PlainText(text) => Some(format!(
            "Plain text attachment:\n{}",
            truncate_context_item(text)
        )),
        AIAgentAttachment::DocumentContent {
            document_id,
            content,
            line_range,
            ..
        } => Some(format!(
            "Document attachment {document_id} {:?}:\n{}",
            line_range,
            truncate_context_item(content)
        )),
        AIAgentAttachment::DriveObject { uid, payload } => Some(format!(
            "Drive object {uid}:\n{}",
            truncate_context_item(&format!("{payload:#?}"))
        )),
        AIAgentAttachment::DiffHunk {
            file_path,
            line_range,
            diff_content,
            lines_added,
            lines_removed,
            ..
        } => Some(format!(
            "Diff hunk for {file_path} {:?} (+{lines_added}/-{lines_removed}):\n{}",
            line_range,
            truncate_context_item(diff_content)
        )),
        AIAgentAttachment::DiffSet { file_diffs, .. } => Some(format!(
            "Diff set attachment:\n{}",
            truncate_context_item(&format!("{file_diffs:#?}"))
        )),
        AIAgentAttachment::FilePathReference {
            file_name,
            file_path,
            ..
        } => Some(format!("File path reference: {file_name} at {file_path}")),
        AIAgentAttachment::Block(block) => Some(format!(
            "Terminal block attachment:\n{}",
            truncate_context_item(&format!("{block:#?}"))
        )),
    }
}

fn truncate_context(content: &str) -> String {
    truncate_to_chars(content, MAX_LOCAL_CONTEXT_CHARS)
}

fn truncate_context_item(content: &str) -> String {
    truncate_to_chars(content, MAX_LOCAL_CONTEXT_ITEM_CHARS)
}

fn truncate_to_chars(content: &str, max_chars: usize) -> String {
    if content.chars().count() <= max_chars {
        return content.to_string();
    }

    let mut truncated = content.chars().take(max_chars).collect::<String>();
    truncated.push_str("\n[truncated for local AI context]");
    truncated
}

fn resolve_wsky_command(commands: &'static [&'static str]) -> Option<String> {
    bundled_wsky_command(commands).or_else(|| {
        commands.iter().find_map(|command| {
            which::which(command)
                .ok()
                .map(|path| path.to_string_lossy().into_owned())
        })
    })
}

fn bundled_wsky_command(commands: &'static [&'static str]) -> Option<String> {
    let dirs = bundled_wsky_dirs();

    for dir in dirs {
        for command in commands {
            let path = dir.join(platform_binary_name(command));
            if path.is_file() {
                return Some(path.to_string_lossy().into_owned());
            }
        }
    }

    None
}

fn bundled_wsky_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if let Ok(dir) = env_var(WSKY_DISTILLER_DIR_ENV, LEGACY_WSKY_DISTILLER_DIR_ENV) {
        add_wsky_dir_candidates(&mut dirs, PathBuf::from(dir));
    }

    if let Ok(exe_path) = env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            add_wsky_dir_candidates(&mut dirs, exe_dir.join(BUNDLED_WSKY_DISTILLER_DIR));
            add_wsky_dir_candidates(
                &mut dirs,
                exe_dir
                    .join("assets")
                    .join("bundled")
                    .join(BUNDLED_WSKY_DISTILLER_DIR),
            );

            if let Some(app_contents_dir) = exe_dir.parent() {
                add_wsky_dir_candidates(
                    &mut dirs,
                    app_contents_dir
                        .join("Resources")
                        .join(BUNDLED_WSKY_DISTILLER_DIR),
                );
            }
        }
    }

    dirs
}

fn add_wsky_dir_candidates(dirs: &mut Vec<PathBuf>, root: PathBuf) {
    dirs.push(root.clone());
    dirs.push(root.join(platform_tool_dir()));
}

fn platform_tool_dir() -> &'static str {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        "windows-x64"
    } else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
        "windows-arm64"
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        "macos-x64"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "macos-arm64"
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        "linux-x64"
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        "linux-arm64"
    } else {
        "unknown"
    }
}

fn platform_binary_name(command: &str) -> String {
    if cfg!(windows) && !command.ends_with(".exe") {
        format!("{command}.exe")
    } else {
        command.to_string()
    }
}

fn default_wsky_command(commands: &'static [&'static str]) -> String {
    commands[0].to_string()
}

async fn request_chat_completion(
    config: &LocalLLMConfig,
    messages: Vec<ChatMessage>,
    capabilities: LocalToolCapabilities,
) -> anyhow::Result<LocalCompletion> {
    let client = local_ai_chat_client();
    let mut model = config.model.clone();
    let mut allow_missing_default_model_retry = config.uses_default_model;

    loop {
        let response =
            send_chat_completion_request(&client, config, &model, &messages, capabilities, true)
                .await
                .context("sending local AI chat completion request")?;
        let status = response.status();
        if status.is_success() {
            return decode_chat_completion_response(response).await;
        }

        let body = response.text().await.unwrap_or_default();
        if allow_missing_default_model_retry
            && status == reqwest::StatusCode::NOT_FOUND
            && body.to_lowercase().contains("model")
        {
            allow_missing_default_model_retry = false;
            if let Some(advertised_model) = first_advertised_model(config).await {
                if advertised_model != model {
                    model = advertised_model;
                    continue;
                }
            }
        }

        if status == reqwest::StatusCode::BAD_REQUEST && body.to_lowercase().contains("tool") {
            let response = send_chat_completion_request(
                &client,
                config,
                &model,
                &messages,
                capabilities,
                false,
            )
            .await
            .context("retrying local AI chat completion request without tools")?;
            let status = response.status();
            if !status.is_success() {
                let body = response.text().await.unwrap_or_default();
                return Err(local_ai_request_error(config, &model, status, &body).await);
            }

            return decode_chat_completion_response(response).await;
        }

        return Err(local_ai_request_error(config, &model, status, &body).await);
    }
}

async fn send_chat_completion_request(
    client: &reqwest::Client,
    config: &LocalLLMConfig,
    model: &str,
    messages: &[ChatMessage],
    capabilities: LocalToolCapabilities,
    include_tools: bool,
) -> reqwest::Result<reqwest::Response> {
    let tool_enabled_payload = ChatCompletionRequest {
        model: model.to_string(),
        messages: messages.to_vec(),
        stream: false,
        tools: if include_tools {
            local_openai_tools(capabilities)
        } else {
            Vec::new()
        },
        tool_choice: include_tools.then_some("auto"),
    };
    let mut request = client
        .post(config.chat_completions_url())
        .json(&tool_enabled_payload);

    if let Some(api_key) = &config.api_key {
        request = request.bearer_auth(api_key);
    }

    request.send().await
}

async fn first_advertised_model(config: &LocalLLMConfig) -> Option<String> {
    local_model_discovery::discover(config.base_url.clone(), config.api_key.clone())
        .await
        .into_iter()
        .map(|model| model.base_model_name)
        .find(|model| !model.trim().is_empty())
}

async fn advertised_model_names(config: &LocalLLMConfig) -> Vec<String> {
    local_model_discovery::discover(config.base_url.clone(), config.api_key.clone())
        .await
        .into_iter()
        .map(|model| model.base_model_name)
        .filter(|model| !model.trim().is_empty())
        .collect()
}

async fn local_ai_request_error(
    config: &LocalLLMConfig,
    model: &str,
    status: reqwest::StatusCode,
    body: &str,
) -> anyhow::Error {
    if status == reqwest::StatusCode::NOT_FOUND && body.to_lowercase().contains("model") {
        let advertised_models = advertised_model_names(config).await;
        let available = if advertised_models.is_empty() {
            "The endpoint did not advertise any models from /models.".to_string()
        } else {
            format!("Available models: {}.", advertised_models.join(", "))
        };
        return anyhow!(
            "local AI model `{model}` was not found at {}. {available} Select one of the advertised local models or update the backend's default model setting.",
            config.base_url
        );
    }

    anyhow!("local AI request failed with {status}: {body}")
}

async fn decode_chat_completion_response(
    response: reqwest::Response,
) -> anyhow::Result<LocalCompletion> {
    let response: ChatCompletionResponse = response
        .json()
        .await
        .context("decoding local AI chat completion response")?;
    let message = response
        .choices
        .into_iter()
        .next()
        .map(|choice| choice.message)
        .ok_or_else(|| anyhow!("local AI response did not include a message"))?;

    let mut content = message.content;
    let mut tool_calls = message
        .tool_calls
        .into_iter()
        .map(convert_openai_tool_call)
        .collect::<anyhow::Result<Vec<_>>>()?;

    if tool_calls.is_empty() {
        if let Some(tool_call) = content
            .as_deref()
            .map(convert_json_content_tool_call)
            .transpose()?
            .flatten()
        {
            content = None;
            tool_calls.push(tool_call);
        }
    }

    if tool_calls.is_empty() {
        if let Some((remaining_content, hermes_tool_calls)) = content
            .as_deref()
            .map(convert_hermes_content_tool_calls)
            .transpose()?
            .flatten()
            .filter(|(_, tool_calls)| !tool_calls.is_empty())
        {
            content = remaining_content;
            tool_calls = hermes_tool_calls;
        }
    }

    if tool_calls.is_empty() {
        if let Some((remaining_content, markdown_tool_calls)) = content
            .as_deref()
            .map(convert_markdown_content_tool_calls)
            .transpose()?
            .flatten()
            .filter(|(_, tool_calls)| !tool_calls.is_empty())
        {
            content = remaining_content;
            tool_calls = markdown_tool_calls;
        }
    }

    let completion = LocalCompletion {
        content,
        tool_calls,
    };

    if completion
        .content
        .as_ref()
        .is_some_and(|content| !content.trim().is_empty())
        || !completion.tool_calls.is_empty()
    {
        Ok(completion)
    } else {
        Err(anyhow!(
            "local AI response did not include content or tool calls"
        ))
    }
}

#[derive(Debug, Serialize)]
struct ChatCompletionRequest {
    model: String,
    messages: Vec<ChatMessage>,
    stream: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<OpenAITool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_choice: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
struct ChatMessage {
    role: &'static str,
    content: String,
}

impl ChatMessage {
    fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system",
            content: content.into(),
        }
    }

    fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user",
            content: content.into(),
        }
    }

    fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant",
            content: content.into(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct ChatCompletionResponse {
    choices: Vec<ChatCompletionChoice>,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionChoice {
    message: ChatCompletionMessage,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionMessage {
    content: Option<String>,
    #[serde(default)]
    tool_calls: Vec<OpenAIResponseToolCall>,
}

#[derive(Debug, Clone, Serialize)]
struct OpenAITool {
    #[serde(rename = "type")]
    kind: &'static str,
    function: OpenAIToolFunction,
}

#[derive(Debug, Clone, Serialize)]
struct OpenAIToolFunction {
    name: &'static str,
    description: &'static str,
    parameters: Value,
}

#[derive(Debug, Deserialize)]
struct OpenAIResponseToolCall {
    id: Option<String>,
    function: OpenAIResponseFunction,
}

#[derive(Debug, Deserialize)]
struct OpenAIResponseFunction {
    name: String,
    arguments: String,
}

fn local_openai_tools(capabilities: LocalToolCapabilities) -> Vec<OpenAITool> {
    let mut tools = vec![
        openai_tool(
            "run_shell_command",
            "Run a shell command in the user's current Loom session. Prefer read-only commands when inspecting state.",
            json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" },
                    "is_read_only": { "type": "boolean", "default": true },
                    "is_risky": { "type": "boolean", "default": false },
                    "uses_pager": { "type": "boolean", "default": false },
                    "wait_until_complete": { "type": "boolean", "default": true }
                },
                "required": ["command"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "read_files",
            "Read one or more text files, optionally with inclusive line ranges.",
            json!({
                "type": "object",
                "properties": {
                    "files": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "name": { "type": "string" },
                                "line_ranges": {
                                    "type": "array",
                                    "items": {
                                        "type": "object",
                                        "properties": {
                                            "start": { "type": "integer", "minimum": 1 },
                                            "end": { "type": "integer", "minimum": 1 }
                                        },
                                        "required": ["start", "end"],
                                        "additionalProperties": false
                                    }
                                }
                            },
                            "required": ["name"],
                            "additionalProperties": false
                        }
                    }
                },
                "required": ["files"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "grep",
            "Search for literal or regex text patterns within the current project.",
            json!({
                "type": "object",
                "properties": {
                    "queries": {
                        "type": "array",
                        "items": { "type": "string" },
                        "minItems": 1
                    },
                    "path": { "type": "string", "default": "" }
                },
                "required": ["queries"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "file_glob",
            "Find files by filename glob patterns within a directory.",
            json!({
                "type": "object",
                "properties": {
                    "patterns": {
                        "type": "array",
                        "items": { "type": "string" },
                        "minItems": 1
                    },
                    "search_dir": { "type": "string", "default": "" },
                    "max_matches": { "type": "integer", "default": 100 },
                    "max_depth": { "type": "integer", "default": 0 },
                    "min_depth": { "type": "integer", "default": 0 }
                },
                "required": ["patterns"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "search_codebase",
            "Search the indexed codebase semantically using Loom's codebase context.",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "path_filters": {
                        "type": "array",
                        "items": { "type": "string" }
                    },
                    "codebase_path": { "type": "string", "default": "" }
                },
                "required": ["query"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "apply_file_diffs",
            "Propose file edits for Loom to apply through its normal approval flow.",
            json!({
                "type": "object",
                "properties": {
                    "summary": { "type": "string" },
                    "diffs": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "file_path": { "type": "string" },
                                "search": { "type": "string" },
                                "replace": { "type": "string" }
                            },
                            "required": ["file_path", "search", "replace"],
                            "additionalProperties": false
                        }
                    },
                    "new_files": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "file_path": { "type": "string" },
                                "content": { "type": "string" }
                            },
                            "required": ["file_path", "content"],
                            "additionalProperties": false
                        }
                    },
                    "deleted_files": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "file_path": { "type": "string" }
                            },
                            "required": ["file_path"],
                            "additionalProperties": false
                        }
                    }
                },
                "required": ["summary"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "read_mcp_resource",
            "Read an MCP resource available in Loom's MCP context.",
            json!({
                "type": "object",
                "properties": {
                    "uri": { "type": "string" },
                    "server_id": { "type": "string", "default": "" }
                },
                "required": ["uri"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "call_mcp_tool",
            "Call an MCP tool available in Loom's MCP context.",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "server_id": { "type": "string", "default": "" },
                    "args": { "type": "object" }
                },
                "required": ["name"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "read_shell_command_output",
            "Read output from a long-running shell command previously started by Loom.",
            json!({
                "type": "object",
                "properties": {
                    "command_id": { "type": "string" },
                    "delay_seconds": { "type": "integer", "minimum": 0 },
                    "on_completion": { "type": "boolean", "default": false }
                },
                "required": ["command_id"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "write_to_long_running_shell_command",
            "Write input to a long-running command, REPL, or TUI previously started by Loom.",
            json!({
                "type": "object",
                "properties": {
                    "command_id": { "type": "string" },
                    "input": { "type": "string" },
                    "mode": {
                        "type": "string",
                        "enum": ["raw", "line", "block"],
                        "default": "line"
                    }
                },
                "required": ["command_id", "input"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "transfer_shell_command_control_to_user",
            "Stop driving a long-running command and hand control back to the user.",
            json!({
                "type": "object",
                "properties": {
                    "reason": { "type": "string" }
                },
                "required": ["reason"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "suggest_prompt",
            "Suggest a follow-up prompt for the user to run.",
            json!({
                "type": "object",
                "properties": {
                    "prompt": { "type": "string" },
                    "label": { "type": "string" },
                    "title": { "type": "string" },
                    "description": { "type": "string" },
                    "display": {
                        "type": "string",
                        "enum": ["chip", "banner"],
                        "default": "chip"
                    },
                    "is_trigger_irrelevant": { "type": "boolean", "default": false }
                },
                "required": ["prompt"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "suggest_new_conversation",
            "Suggest branching a new conversation from a message.",
            json!({
                "type": "object",
                "properties": {
                    "message_id": { "type": "string" }
                },
                "required": ["message_id"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "open_code_review",
            "Open Loom's code review pane.",
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "init_project",
            "Open Loom's project initialization flow.",
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "read_documents",
            "Read one or more Loom documents, optionally with inclusive line ranges.",
            json!({
                "type": "object",
                "properties": {
                    "documents": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "document_id": { "type": "string" },
                                "line_ranges": {
                                    "type": "array",
                                    "items": {
                                        "type": "object",
                                        "properties": {
                                            "start": { "type": "integer", "minimum": 1 },
                                            "end": { "type": "integer", "minimum": 1 }
                                        },
                                        "required": ["start", "end"],
                                        "additionalProperties": false
                                    }
                                }
                            },
                            "required": ["document_id"],
                            "additionalProperties": false
                        }
                    }
                },
                "required": ["documents"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "edit_documents",
            "Propose edits to existing Loom documents.",
            json!({
                "type": "object",
                "properties": {
                    "diffs": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "document_id": { "type": "string" },
                                "search": { "type": "string" },
                                "replace": { "type": "string" }
                            },
                            "required": ["document_id", "search", "replace"],
                            "additionalProperties": false
                        }
                    }
                },
                "required": ["diffs"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "create_documents",
            "Create one or more new Loom documents.",
            json!({
                "type": "object",
                "properties": {
                    "new_documents": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "title": { "type": "string" },
                                "content": { "type": "string" }
                            },
                            "required": ["title", "content"],
                            "additionalProperties": false
                        }
                    }
                },
                "required": ["new_documents"],
                "additionalProperties": false
            }),
        ),
    ];

    if capabilities.read_skill {
        tools.push(openai_tool(
            "read_skill",
            "Read a Loom skill by bundled skill id or by an explicit SKILL.md path.",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "bundled_skill_id": { "type": "string" },
                    "skill_path": { "type": "string" }
                },
                "additionalProperties": false
            }),
        ));
    }

    if capabilities.ask_user_question {
        tools.push(openai_tool(
            "ask_user_question",
            "Ask the user one or more multiple-choice clarification questions.",
            json!({
                "type": "object",
                "properties": {
                    "questions": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "question_id": { "type": "string" },
                                "question": { "type": "string" },
                                "options": {
                                    "type": "array",
                                    "items": { "type": "string" },
                                    "minItems": 1
                                },
                                "recommended_option_index": { "type": "integer", "default": -1 },
                                "is_multiselect": { "type": "boolean", "default": false },
                                "supports_other": { "type": "boolean", "default": true }
                            },
                            "required": ["question", "options"],
                            "additionalProperties": false
                        }
                    }
                },
                "required": ["questions"],
                "additionalProperties": false
            }),
        ));
    }

    if capabilities.fetch_conversation {
        tools.push(openai_tool(
            "fetch_conversation",
            "Fetch tasks from another conversation by conversation id.",
            json!({
                "type": "object",
                "properties": {
                    "conversation_id": { "type": "string" }
                },
                "required": ["conversation_id"],
                "additionalProperties": false
            }),
        ));
    }

    if capabilities.wsky_distill {
        tools.push(openai_tool(
            "distill_web_page",
            "Fetch a URL with wsky-distill and convert it to Markdown for local AI research. The command output is returned through Loom's normal shell tool result flow.",
            json!({
                "type": "object",
                "properties": {
                    "url": {
                        "type": "string",
                        "description": "An http or https URL to fetch and distill."
                    },
                    "include_images": { "type": "boolean", "default": false },
                    "no_frontmatter": { "type": "boolean", "default": false }
                },
                "required": ["url"],
                "additionalProperties": false
            }),
        ));
    }

    if capabilities.wsky_render {
        tools.push(openai_tool(
            "render_web_page",
            "Render a JavaScript-heavy URL with wsky-render and convert it to Markdown for local AI research. Prefer this over distill_web_page when the page requires browser rendering.",
            json!({
                "type": "object",
                "properties": {
                    "url": {
                        "type": "string",
                        "description": "An http or https URL to render and distill."
                    },
                    "wait": {
                        "type": "string",
                        "enum": ["load", "domcontentloaded", "networkidle"],
                        "default": "networkidle"
                    },
                    "timeout_seconds": { "type": "integer", "minimum": 1, "default": 30 },
                    "include_images": { "type": "boolean", "default": false },
                    "no_frontmatter": { "type": "boolean", "default": false }
                },
                "required": ["url"],
                "additionalProperties": false
            }),
        ));
    }

    if capabilities.gitnexus_wrappers {
        tools.extend(gitnexus_wrapper_tools());
    }

    if capabilities.orchestration {
        tools.push(openai_tool(
            "start_agent",
            "Start a Loom-native local child agent for a bounded subtask. Child agents inherit the active Loom AI profile/model unless a supported local harness_type is provided.",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "prompt": { "type": "string" },
                    "lifecycle_event_types": {
                        "type": "array",
                        "items": {
                            "type": "string",
                            "enum": ["in_progress", "succeeded", "failed", "errored", "cancelled", "blocked", "started", "idle", "restarted"]
                        }
                    },
                    "harness_type": if capabilities.orchestration_v2 {
                        json!({
                            "type": "string",
                            "description": "Optional Loom local child harness id such as claude-code or codex. Omit to use Loom's native local child agent."
                        })
                    } else {
                        json!({
                            "type": "string",
                            "description": "Ignored unless Loom orchestration v2 is enabled."
                        })
                    }
                },
                "required": ["name", "prompt"],
                "additionalProperties": false
            }),
        ));
        tools.push(openai_tool(
            "send_message_to_agent",
            "Send a coordination message to one or more child agents previously started with start_agent.",
            json!({
                "type": "object",
                "properties": {
                    "addresses": {
                        "type": "array",
                        "items": { "type": "string" },
                        "minItems": 1
                    },
                    "subject": { "type": "string" },
                    "message": { "type": "string" }
                },
                "required": ["addresses", "subject", "message"],
                "additionalProperties": false
            }),
        ));
    }

    if capabilities.computer_use {
        tools.push(openai_tool(
            "request_computer_use",
            "Ask the user to approve computer use for a task before any computer actions are taken.",
            json!({
                "type": "object",
                "properties": {
                    "task_summary": { "type": "string" },
                    "max_long_edge_px": { "type": "integer" },
                    "max_total_px": { "type": "integer" },
                    "region": screenshot_region_schema()
                },
                "required": ["task_summary"],
                "additionalProperties": false
            }),
        ));
        tools.push(openai_tool(
            "use_computer",
            "Perform approved computer actions through Loom's computer-use executor. Use request_computer_use before this if approval has not already been granted.",
            json!({
                "type": "object",
                "properties": {
                    "action_summary": { "type": "string" },
                    "actions": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "type": {
                                    "type": "string",
                                    "enum": ["mouse_move", "mouse_down", "mouse_up", "mouse_wheel", "wait", "type_text", "key_down", "key_up"]
                                },
                                "x": { "type": "integer" },
                                "y": { "type": "integer" },
                                "button": {
                                    "type": "string",
                                    "enum": ["left", "right", "middle", "back", "forward"],
                                    "default": "left"
                                },
                                "direction": {
                                    "type": "string",
                                    "enum": ["up", "down", "left", "right"],
                                    "default": "down"
                                },
                                "pixels": { "type": "integer" },
                                "clicks": { "type": "integer" },
                                "seconds": { "type": "number" },
                                "text": { "type": "string" },
                                "key_char": { "type": "string" },
                                "keycode": { "type": "integer" }
                            },
                            "required": ["type"],
                            "additionalProperties": false
                        },
                        "minItems": 1
                    },
                    "post_actions_screenshot": { "type": "boolean", "default": true },
                    "max_long_edge_px": { "type": "integer" },
                    "max_total_px": { "type": "integer" },
                    "region": screenshot_region_schema()
                },
                "required": ["action_summary", "actions"],
                "additionalProperties": false
            }),
        ));
    }

    tools
}

fn gitnexus_wrapper_tools() -> Vec<OpenAITool> {
    let server_id = json!({
        "type": "string",
        "description": "The active GitNexus MCP server_id from Loom's MCP context."
    });
    let repo = json!({
        "type": "string",
        "description": "Optional indexed GitNexus repository name or path. Omit when only one repo is indexed."
    });

    vec![
        openai_tool(
            "list_indexed_repositories",
            "List repositories indexed by GitNexus through the active GitNexus MCP server.",
            json!({
                "type": "object",
                "properties": {
                    "server_id": server_id.clone()
                },
                "required": ["server_id"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "find_related_code",
            "Find related code, process groups, and repository graph context with GitNexus.",
            json!({
                "type": "object",
                "properties": {
                    "server_id": server_id.clone(),
                    "query": { "type": "string" },
                    "repo": repo.clone(),
                    "limit": { "type": "integer", "minimum": 1 }
                },
                "required": ["server_id", "query"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "get_symbol_context",
            "Get GitNexus context for a symbol, function, type, file, or component.",
            json!({
                "type": "object",
                "properties": {
                    "server_id": server_id.clone(),
                    "symbol": { "type": "string" },
                    "repo": repo.clone(),
                    "file": { "type": "string" }
                },
                "required": ["server_id", "symbol"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "analyze_code_impact",
            "Analyze GitNexus blast radius for a symbol, function, type, file, or planned change target.",
            json!({
                "type": "object",
                "properties": {
                    "server_id": server_id.clone(),
                    "symbol": { "type": "string" },
                    "repo": repo.clone(),
                    "depth": { "type": "integer", "minimum": 1 }
                },
                "required": ["server_id", "symbol"],
                "additionalProperties": false
            }),
        ),
        openai_tool(
            "detect_change_impact",
            "Use GitNexus to map the current git diff or branch changes to affected symbols and processes.",
            json!({
                "type": "object",
                "properties": {
                    "server_id": server_id,
                    "repo": repo,
                    "base_ref": { "type": "string" },
                    "head_ref": { "type": "string" }
                },
                "required": ["server_id"],
                "additionalProperties": false
            }),
        ),
    ]
}

fn openai_tool(name: &'static str, description: &'static str, parameters: Value) -> OpenAITool {
    OpenAITool {
        kind: "function",
        function: OpenAIToolFunction {
            name,
            description,
            parameters,
        },
    }
}

pub(super) fn native_provider_tool_schemas(params: &RequestParams) -> Vec<Value> {
    local_openai_tools(LocalToolCapabilities::from_params(params))
        .into_iter()
        .filter_map(|tool| serde_json::to_value(tool).ok())
        .collect()
}

fn screenshot_region_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "top_left": {
                "type": "object",
                "properties": {
                    "x": { "type": "integer" },
                    "y": { "type": "integer" }
                },
                "required": ["x", "y"],
                "additionalProperties": false
            },
            "bottom_right": {
                "type": "object",
                "properties": {
                    "x": { "type": "integer" },
                    "y": { "type": "integer" }
                },
                "required": ["x", "y"],
                "additionalProperties": false
            }
        },
        "required": ["top_left", "bottom_right"],
        "additionalProperties": false
    })
}

fn convert_openai_tool_call(
    tool_call: OpenAIResponseToolCall,
) -> anyhow::Result<api::message::ToolCall> {
    let args: Value = serde_json::from_str(&tool_call.function.arguments).with_context(|| {
        format!(
            "decoding arguments for local AI tool call {}",
            tool_call.function.name
        )
    })?;
    let tool = match tool_call.function.name.as_str() {
        "run_shell_command" => {
            api::message::tool_call::Tool::RunShellCommand(convert_run_shell_command_tool(&args)?)
        }
        "read_files" => api::message::tool_call::Tool::ReadFiles(convert_read_files_tool(&args)?),
        "grep" => api::message::tool_call::Tool::Grep(convert_grep_tool(&args)?),
        "file_glob" => api::message::tool_call::Tool::FileGlobV2(convert_file_glob_tool(&args)?),
        "search_codebase" => {
            api::message::tool_call::Tool::SearchCodebase(convert_search_codebase_tool(&args)?)
        }
        "apply_file_diffs" => {
            api::message::tool_call::Tool::ApplyFileDiffs(convert_apply_file_diffs_tool(&args)?)
        }
        "read_mcp_resource" => {
            api::message::tool_call::Tool::ReadMcpResource(convert_read_mcp_resource_tool(&args)?)
        }
        "call_mcp_tool" => {
            api::message::tool_call::Tool::CallMcpTool(convert_call_mcp_tool(&args)?)
        }
        "read_shell_command_output" => api::message::tool_call::Tool::ReadShellCommandOutput(
            convert_read_shell_command_output_tool(&args)?,
        ),
        "write_to_long_running_shell_command" => {
            api::message::tool_call::Tool::WriteToLongRunningShellCommand(
                convert_write_to_long_running_shell_command_tool(&args)?,
            )
        }
        "transfer_shell_command_control_to_user" => {
            api::message::tool_call::Tool::TransferShellCommandControlToUser(
                convert_transfer_shell_command_control_to_user_tool(&args)?,
            )
        }
        "read_skill" => api::message::tool_call::Tool::ReadSkill(convert_read_skill_tool(&args)?),
        "ask_user_question" => {
            api::message::tool_call::Tool::AskUserQuestion(convert_ask_user_question_tool(&args)?)
        }
        "fetch_conversation" => api::message::tool_call::Tool::FetchConversation(
            convert_fetch_conversation_tool(&args)?,
        ),
        "distill_web_page" => {
            api::message::tool_call::Tool::RunShellCommand(convert_distill_web_tool(
                &args,
                &resolve_wsky_command(DISTILL_WEB_COMMANDS)
                    .unwrap_or_else(|| default_wsky_command(DISTILL_WEB_COMMANDS)),
            )?)
        }
        "render_web_page" => {
            api::message::tool_call::Tool::RunShellCommand(convert_render_web_tool(
                &args,
                &resolve_wsky_command(RENDER_WEB_COMMANDS)
                    .unwrap_or_else(|| default_wsky_command(RENDER_WEB_COMMANDS)),
            )?)
        }
        "start_agent" => {
            convert_start_agent_tool(&args, FeatureFlag::OrchestrationV2.is_enabled())?
        }
        "send_message_to_agent" => api::message::tool_call::Tool::SendMessageToAgent(
            convert_send_message_to_agent_tool(&args)?,
        ),
        "suggest_prompt" => {
            api::message::tool_call::Tool::SuggestPrompt(convert_suggest_prompt_tool(&args)?)
        }
        "suggest_new_conversation" => api::message::tool_call::Tool::SuggestNewConversation(
            convert_suggest_new_conversation_tool(&args)?,
        ),
        "open_code_review" => api::message::tool_call::Tool::OpenCodeReview(
            api::message::tool_call::OpenCodeReview {},
        ),
        "init_project" => {
            api::message::tool_call::Tool::InitProject(api::message::tool_call::InitProject {})
        }
        "read_documents" => {
            api::message::tool_call::Tool::ReadDocuments(convert_read_documents_tool(&args)?)
        }
        "edit_documents" => {
            api::message::tool_call::Tool::EditDocuments(convert_edit_documents_tool(&args)?)
        }
        "create_documents" => {
            api::message::tool_call::Tool::CreateDocuments(convert_create_documents_tool(&args)?)
        }
        "use_computer" => {
            api::message::tool_call::Tool::UseComputer(convert_use_computer_tool(&args)?)
        }
        "request_computer_use" => api::message::tool_call::Tool::RequestComputerUse(
            convert_request_computer_use_tool(&args)?,
        ),
        name if gitnexus::mcp_tool_name_for_native_wrapper(name).is_some() => {
            api::message::tool_call::Tool::CallMcpTool(convert_gitnexus_wrapper_tool(name, &args)?)
        }
        unsupported => return Err(anyhow!("unsupported local AI tool call: {unsupported}")),
    };

    Ok(api::message::ToolCall {
        tool_call_id: tool_call
            .id
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| Uuid::new_v4().to_string()),
        tool: Some(tool),
    })
}

fn convert_json_content_tool_call(content: &str) -> anyhow::Result<Option<api::message::ToolCall>> {
    let Ok(value) = serde_json::from_str::<Value>(content.trim()) else {
        return Ok(None);
    };

    let Some(name) = value
        .get("name")
        .or_else(|| value.get("tool"))
        .and_then(Value::as_str)
    else {
        return Ok(None);
    };

    let arguments = value
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| Value::Object(Default::default()));
    let arguments = match arguments {
        Value::String(arguments) => arguments,
        arguments => serde_json::to_string(&arguments)
            .context("encoding JSON-content local tool call arguments")?,
    };

    convert_openai_tool_call(OpenAIResponseToolCall {
        id: value
            .get("id")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        function: OpenAIResponseFunction {
            name: name.to_string(),
            arguments,
        },
    })
    .map(Some)
}

fn convert_hermes_content_tool_calls(
    content: &str,
) -> anyhow::Result<Option<(Option<String>, Vec<api::message::ToolCall>)>> {
    let mut remaining = String::new();
    let mut tool_calls = Vec::new();
    let mut rest = content;

    loop {
        let Some(start) = rest.find("<tool_call>") else {
            remaining.push_str(rest);
            break;
        };
        let before = &rest[..start];
        remaining.push_str(before);
        let after_start = &rest[start + "<tool_call>".len()..];
        let Some(end) = after_start.find("</tool_call>") else {
            return Ok(None);
        };

        let raw_tool_call = after_start[..end].trim();
        let value = serde_json::from_str::<Value>(raw_tool_call)
            .with_context(|| "decoding Hermes local AI tool call JSON")?;
        tool_calls.extend(convert_hermes_tool_call_value(value)?);
        rest = &after_start[end + "</tool_call>".len()..];
    }

    if tool_calls.is_empty() {
        return Ok(None);
    }

    let remaining = remaining.trim().to_string();
    Ok(Some((
        (!remaining.is_empty()).then_some(remaining),
        tool_calls,
    )))
}

/// Parses tool calls that a model emitted as JSON inside Markdown fences instead of using the
/// OpenAI-compatible `tool_calls` response field. Some local model templates do this even when
/// the server advertises native function calling.
///
/// Only `json` (or unlabelled) fences whose entire payload has an explicit tool-call shape are
/// consumed. Other code examples remain ordinary assistant content.
fn convert_markdown_content_tool_calls(
    content: &str,
) -> anyhow::Result<Option<(Option<String>, Vec<api::message::ToolCall>)>> {
    let mut remaining = String::new();
    let mut tool_calls = Vec::new();
    let mut rest = content;

    while let Some(fence_start) = rest.find("```") {
        remaining.push_str(&rest[..fence_start]);

        let fenced = &rest[fence_start + 3..];
        let Some(header_end) = fenced.find('\n') else {
            remaining.push_str(&rest[fence_start..]);
            rest = "";
            break;
        };
        let language = fenced[..header_end].trim();
        let body = &fenced[header_end + 1..];
        let Some(fence_end) = body.find("```") else {
            remaining.push_str(&rest[fence_start..]);
            rest = "";
            break;
        };

        let complete_fence_end = fence_start + 3 + header_end + 1 + fence_end + 3;
        let raw_fence = &rest[fence_start..complete_fence_end];
        let payload = body[..fence_end].trim();
        let parsed_calls = if language.is_empty() || language.eq_ignore_ascii_case("json") {
            serde_json::from_str::<Value>(payload)
                .ok()
                .and_then(explicit_text_tool_call_values)
        } else {
            None
        };

        if let Some(values) = parsed_calls {
            for value in values {
                tool_calls.push(convert_text_tool_call_value(value)?);
            }
        } else {
            remaining.push_str(raw_fence);
        }

        rest = &rest[complete_fence_end..];
    }
    remaining.push_str(rest);

    if tool_calls.is_empty() {
        return Ok(None);
    }

    let remaining = remaining.trim().to_string();
    Ok(Some((
        (!remaining.is_empty()).then_some(remaining),
        tool_calls,
    )))
}

fn explicit_text_tool_call_values(value: Value) -> Option<Vec<Value>> {
    match value {
        Value::Array(values) if values.iter().all(is_explicit_text_tool_call) => Some(values),
        Value::Object(mut object) => {
            if let Some(Value::Array(values)) = object.remove("tool_calls") {
                values
                    .iter()
                    .all(is_explicit_text_tool_call)
                    .then_some(values)
            } else {
                let value = Value::Object(object);
                is_explicit_text_tool_call(&value).then_some(vec![value])
            }
        }
        _ => None,
    }
}

fn is_explicit_text_tool_call(value: &Value) -> bool {
    let name = value
        .get("function")
        .and_then(Value::as_object)
        .and_then(|function| function.get("name"))
        .and_then(Value::as_str)
        .or_else(|| {
            value
                .get("name")
                .or_else(|| value.get("tool"))
                .and_then(Value::as_str)
        });

    name.is_some_and(is_supported_local_tool_name)
}

fn is_supported_local_tool_name(name: &str) -> bool {
    matches!(
        name,
        "run_shell_command"
            | "read_files"
            | "grep"
            | "file_glob"
            | "search_codebase"
            | "apply_file_diffs"
            | "read_mcp_resource"
            | "call_mcp_tool"
            | "read_shell_command_output"
            | "write_to_long_running_shell_command"
            | "transfer_shell_command_control_to_user"
            | "read_skill"
            | "ask_user_question"
            | "fetch_conversation"
            | "distill_web_page"
            | "render_web_page"
            | "start_agent"
            | "send_message_to_agent"
            | "suggest_prompt"
            | "suggest_new_conversation"
            | "open_code_review"
            | "init_project"
            | "read_documents"
            | "edit_documents"
            | "create_documents"
            | "use_computer"
            | "request_computer_use"
    ) || gitnexus::mcp_tool_name_for_native_wrapper(name).is_some()
}

fn convert_text_tool_call_value(value: Value) -> anyhow::Result<api::message::ToolCall> {
    if let Some(function) = value.get("function").and_then(Value::as_object) {
        let name = function
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("text tool call function did not include a name"))?;
        let arguments = function
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| Value::Object(Default::default()));
        return convert_named_tool_call(
            value
                .get("id")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned),
            name.to_string(),
            arguments,
        );
    }

    convert_hermes_single_tool_call_value(value)
}

fn convert_hermes_tool_call_value(value: Value) -> anyhow::Result<Vec<api::message::ToolCall>> {
    match value {
        Value::Array(values) => values
            .into_iter()
            .map(convert_hermes_single_tool_call_value)
            .collect(),
        value => convert_hermes_single_tool_call_value(value).map(|tool_call| vec![tool_call]),
    }
}

fn convert_hermes_single_tool_call_value(value: Value) -> anyhow::Result<api::message::ToolCall> {
    let name = value
        .get("name")
        .or_else(|| value.get("tool"))
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("Hermes local AI tool call did not include a name"))?;

    let arguments = value
        .get("arguments")
        .or_else(|| value.get("parameters"))
        .cloned()
        .unwrap_or_else(|| Value::Object(Default::default()));
    let arguments = match arguments {
        Value::String(arguments) => arguments,
        arguments => serde_json::to_string(&arguments)
            .context("encoding Hermes local AI tool call arguments")?,
    };

    convert_openai_tool_call(OpenAIResponseToolCall {
        id: value
            .get("id")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        function: OpenAIResponseFunction {
            name: name.to_string(),
            arguments,
        },
    })
}

fn convert_run_shell_command_tool(
    args: &Value,
) -> anyhow::Result<api::message::tool_call::RunShellCommand> {
    let is_read_only = optional_bool_arg(args, "is_read_only").unwrap_or(true);
    let is_risky = optional_bool_arg(args, "is_risky").unwrap_or(false);
    let risk_category = if is_risky {
        api::RiskCategory::Risky
    } else if is_read_only {
        api::RiskCategory::ReadOnly
    } else {
        api::RiskCategory::NontrivialLocalChange
    };

    Ok(api::message::tool_call::RunShellCommand {
        command: required_string_arg(args, "command")?,
        is_read_only,
        uses_pager: optional_bool_arg(args, "uses_pager").unwrap_or(false),
        citations: Vec::new(),
        is_risky,
        risk_category: risk_category as i32,
        wait_until_complete_value: Some(
            api::message::tool_call::run_shell_command::WaitUntilCompleteValue::WaitUntilComplete(
                optional_bool_arg(args, "wait_until_complete").unwrap_or(true),
            ),
        ),
    })
}

fn convert_read_files_tool(args: &Value) -> anyhow::Result<api::message::tool_call::ReadFiles> {
    let files = required_array_arg(args, "files")?
        .iter()
        .map(|file| {
            let line_ranges = optional_array_arg(file, "line_ranges")
                .into_iter()
                .flatten()
                .map(|range| {
                    Ok(api::FileContentLineRange {
                        start: required_u32_arg(range, "start")?,
                        end: required_u32_arg(range, "end")?,
                    })
                })
                .collect::<anyhow::Result<Vec<_>>>()?;

            Ok(api::message::tool_call::read_files::File {
                name: required_string_arg(file, "name")?,
                line_ranges,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;

    Ok(api::message::tool_call::ReadFiles { files })
}

fn convert_grep_tool(args: &Value) -> anyhow::Result<api::message::tool_call::Grep> {
    Ok(api::message::tool_call::Grep {
        queries: required_string_vec_arg(args, "queries")?,
        path: optional_string_arg(args, "path").unwrap_or_default(),
    })
}

fn convert_file_glob_tool(args: &Value) -> anyhow::Result<api::message::tool_call::FileGlobV2> {
    Ok(api::message::tool_call::FileGlobV2 {
        patterns: required_string_vec_arg(args, "patterns")?,
        search_dir: optional_string_arg(args, "search_dir").unwrap_or_default(),
        max_matches: optional_i32_arg(args, "max_matches").unwrap_or(100),
        max_depth: optional_i32_arg(args, "max_depth").unwrap_or(0),
        min_depth: optional_i32_arg(args, "min_depth").unwrap_or(0),
    })
}

fn convert_search_codebase_tool(
    args: &Value,
) -> anyhow::Result<api::message::tool_call::SearchCodebase> {
    Ok(api::message::tool_call::SearchCodebase {
        query: required_string_arg(args, "query")?,
        path_filters: optional_string_vec_arg(args, "path_filters")?.unwrap_or_default(),
        codebase_path: optional_string_arg(args, "codebase_path").unwrap_or_default(),
    })
}

fn convert_apply_file_diffs_tool(
    args: &Value,
) -> anyhow::Result<api::message::tool_call::ApplyFileDiffs> {
    let diffs = optional_array_arg(args, "diffs")
        .into_iter()
        .flatten()
        .map(|diff| {
            Ok(api::message::tool_call::apply_file_diffs::FileDiff {
                file_path: required_string_arg(diff, "file_path")?,
                search: required_string_arg(diff, "search")?,
                replace: required_string_arg(diff, "replace")?,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;

    let new_files = optional_array_arg(args, "new_files")
        .into_iter()
        .flatten()
        .map(|new_file| {
            Ok(api::message::tool_call::apply_file_diffs::NewFile {
                file_path: required_string_arg(new_file, "file_path")?,
                content: required_string_arg(new_file, "content")?,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;

    let deleted_files = optional_array_arg(args, "deleted_files")
        .into_iter()
        .flatten()
        .map(|deleted_file| {
            Ok(api::message::tool_call::apply_file_diffs::DeleteFile {
                file_path: required_string_arg(deleted_file, "file_path")?,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;

    Ok(api::message::tool_call::ApplyFileDiffs {
        summary: required_string_arg(args, "summary")?,
        diffs,
        new_files,
        deleted_files,
        v4a_updates: Vec::new(),
    })
}

fn convert_read_mcp_resource_tool(
    args: &Value,
) -> anyhow::Result<api::message::tool_call::ReadMcpResource> {
    Ok(api::message::tool_call::ReadMcpResource {
        uri: required_string_arg(args, "uri")?,
        server_id: optional_string_arg(args, "server_id").unwrap_or_default(),
    })
}

fn convert_call_mcp_tool(args: &Value) -> anyhow::Result<api::message::tool_call::CallMcpTool> {
    let args_value = args
        .get("args")
        .cloned()
        .unwrap_or_else(|| Value::Object(Default::default()));

    Ok(api::message::tool_call::CallMcpTool {
        name: required_string_arg(args, "name")?,
        args: Some(serde_json_object_to_prost_struct(args_value)?),
        server_id: optional_string_arg(args, "server_id").unwrap_or_default(),
    })
}

fn convert_gitnexus_wrapper_tool(
    native_tool_name: &str,
    args: &Value,
) -> anyhow::Result<api::message::tool_call::CallMcpTool> {
    let mcp_tool_name = gitnexus::mcp_tool_name_for_native_wrapper(native_tool_name)
        .with_context(|| format!("unsupported GitNexus wrapper tool: {native_tool_name}"))?;
    let server_id = required_string_arg(args, "server_id")?;

    match native_tool_name {
        "list_indexed_repositories" | "detect_change_impact" => {}
        "find_related_code" => {
            required_string_arg(args, "query")?;
        }
        "get_symbol_context" | "analyze_code_impact" => {
            required_string_arg(args, "symbol")?;
        }
        _ => {}
    }

    let mut mcp_args = args
        .as_object()
        .cloned()
        .ok_or_else(|| anyhow!("GitNexus wrapper args must be a JSON object"))?;
    mcp_args.remove("server_id");
    mcp_args.retain(|_, value| !value.is_null());

    Ok(api::message::tool_call::CallMcpTool {
        name: mcp_tool_name.to_string(),
        args: Some(serde_json_object_to_prost_struct(Value::Object(mcp_args))?),
        server_id,
    })
}

fn convert_read_shell_command_output_tool(
    args: &Value,
) -> anyhow::Result<api::message::tool_call::ReadShellCommandOutput> {
    let delay = if optional_bool_arg(args, "on_completion").unwrap_or(false) {
        Some(api::message::tool_call::read_shell_command_output::Delay::OnCompletion(()))
    } else {
        optional_i64_arg(args, "delay_seconds").map(|seconds| {
            api::message::tool_call::read_shell_command_output::Delay::Duration(
                prost_types::Duration { seconds, nanos: 0 },
            )
        })
    };

    Ok(api::message::tool_call::ReadShellCommandOutput {
        command_id: required_string_arg(args, "command_id")?,
        delay,
    })
}

fn convert_write_to_long_running_shell_command_tool(
    args: &Value,
) -> anyhow::Result<api::message::tool_call::WriteToLongRunningShellCommand> {
    use api::message::tool_call::write_to_long_running_shell_command as write_tool;

    let mode = match optional_string_arg(args, "mode")
        .unwrap_or_else(|| "line".to_string())
        .as_str()
    {
        "raw" => write_tool::mode::Mode::Raw(()),
        "line" => write_tool::mode::Mode::Line(()),
        "block" => write_tool::mode::Mode::Block(()),
        unsupported => return Err(anyhow!("unsupported write mode: {unsupported}")),
    };

    Ok(api::message::tool_call::WriteToLongRunningShellCommand {
        input: required_string_arg(args, "input")?.into_bytes(),
        mode: Some(write_tool::Mode { mode: Some(mode) }),
        command_id: required_string_arg(args, "command_id")?,
    })
}

fn convert_transfer_shell_command_control_to_user_tool(
    args: &Value,
) -> anyhow::Result<api::message::tool_call::TransferShellCommandControlToUser> {
    Ok(api::message::tool_call::TransferShellCommandControlToUser {
        reason: required_string_arg(args, "reason")?,
    })
}

fn convert_read_skill_tool(args: &Value) -> anyhow::Result<api::message::tool_call::ReadSkill> {
    let skill_reference = if let Some(skill_path) = optional_string_arg(args, "skill_path") {
        Some(api::message::tool_call::read_skill::SkillReference::SkillPath(skill_path))
    } else {
        optional_string_arg(args, "bundled_skill_id")
            .map(api::message::tool_call::read_skill::SkillReference::BundledSkillId)
    };

    if skill_reference.is_none() {
        return Err(anyhow!(
            "read_skill requires either skill_path or bundled_skill_id"
        ));
    }

    Ok(api::message::tool_call::ReadSkill {
        name: optional_string_arg(args, "name").unwrap_or_default(),
        skill_reference,
    })
}

fn convert_ask_user_question_tool(args: &Value) -> anyhow::Result<api::AskUserQuestion> {
    let questions = required_array_arg(args, "questions")?
        .iter()
        .map(|question| {
            let options = required_string_vec_arg(question, "options")?
                .into_iter()
                .map(|label| api::ask_user_question::Option { label })
                .collect();

            Ok(api::ask_user_question::Question {
                question_id: optional_string_arg(question, "question_id")
                    .filter(|id| !id.is_empty())
                    .unwrap_or_else(|| Uuid::new_v4().to_string()),
                question: required_string_arg(question, "question")?,
                question_type: Some(
                    api::ask_user_question::question::QuestionType::MultipleChoice(
                        api::ask_user_question::MultipleChoice {
                            options,
                            recommended_option_index: optional_i32_arg(
                                question,
                                "recommended_option_index",
                            )
                            .unwrap_or(-1),
                            is_multiselect: optional_bool_arg(question, "is_multiselect")
                                .unwrap_or(false),
                            supports_other: optional_bool_arg(question, "supports_other")
                                .unwrap_or(true),
                        },
                    ),
                ),
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;

    Ok(api::AskUserQuestion { questions })
}

fn convert_fetch_conversation_tool(
    args: &Value,
) -> anyhow::Result<api::message::tool_call::FetchConversation> {
    Ok(api::message::tool_call::FetchConversation {
        conversation_id: required_string_arg(args, "conversation_id")?,
    })
}

fn convert_distill_web_tool(
    args: &Value,
    command: &str,
) -> anyhow::Result<api::message::tool_call::RunShellCommand> {
    let url = validate_web_url(&required_string_arg(args, "url")?)?;
    let mut command_parts = vec![shell_command_invocation(command), quote_shell_arg(&url)];
    append_distill_common_args(args, &mut command_parts);
    Ok(read_only_command(command_parts.join(" ")))
}

fn convert_render_web_tool(
    args: &Value,
    command: &str,
) -> anyhow::Result<api::message::tool_call::RunShellCommand> {
    let url = validate_web_url(&required_string_arg(args, "url")?)?;
    let mut command_parts = vec![shell_command_invocation(command), quote_shell_arg(&url)];

    let wait = optional_string_arg(args, "wait").unwrap_or_else(|| "networkidle".to_string());
    match wait.as_str() {
        "load" | "domcontentloaded" | "networkidle" => {
            command_parts.push("--wait".to_string());
            command_parts.push(wait);
        }
        unsupported => return Err(anyhow!("unsupported render wait strategy: {unsupported}")),
    }

    let timeout = optional_i32_arg(args, "timeout_seconds").unwrap_or(30);
    if timeout <= 0 {
        return Err(anyhow!("timeout_seconds must be greater than zero"));
    }
    command_parts.push("--timeout".to_string());
    command_parts.push(timeout.to_string());

    append_distill_common_args(args, &mut command_parts);
    Ok(read_only_command(command_parts.join(" ")))
}

fn append_distill_common_args(args: &Value, command_parts: &mut Vec<String>) {
    if optional_bool_arg(args, "include_images").unwrap_or(false) {
        command_parts.push("--include-images".to_string());
    }
    if optional_bool_arg(args, "no_frontmatter").unwrap_or(false) {
        command_parts.push("--no-frontmatter".to_string());
    }
}

fn read_only_command(command: String) -> api::message::tool_call::RunShellCommand {
    api::message::tool_call::RunShellCommand {
        command,
        is_read_only: true,
        uses_pager: false,
        citations: Vec::new(),
        is_risky: false,
        risk_category: api::RiskCategory::ReadOnly as i32,
        wait_until_complete_value: Some(
            api::message::tool_call::run_shell_command::WaitUntilCompleteValue::WaitUntilComplete(
                true,
            ),
        ),
    }
}

fn validate_web_url(url: &str) -> anyhow::Result<String> {
    let parsed = Url::parse(url).with_context(|| format!("invalid URL: {url}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(anyhow!(
            "web distillation only supports http and https URLs"
        ));
    }
    if url.chars().any(|ch| ch.is_control()) {
        return Err(anyhow!("URL contains unsupported control characters"));
    }
    // This URL is interpolated into a shell-command string that the user's shell
    // executes, and the model influences its value. Quoting alone cannot be made
    // safe across every shell (POSIX sh/bash/zsh treat `$` `` ` `` `\` specially
    // inside double quotes; PowerShell expands `$` and uses backtick as its
    // escape). Reject the characters that retain special meaning inside a quoted
    // string on those shells — command substitution, variable expansion, quote
    // and escape characters, and whitespace. A legitimate web address encodes
    // these as percent-escapes, so this closes the command-injection vector
    // without losing real functionality.
    const SHELL_UNSAFE: &[char] = &['$', '`', '\\', '"', '\'', ' ', '\t', '\n', '\r'];
    if let Some(bad) = url.chars().find(|ch| SHELL_UNSAFE.contains(ch)) {
        return Err(anyhow!(
            "URL contains a character that is not allowed in a web address ({bad:?}); \
             percent-encode it and try again"
        ));
    }
    Ok(url.to_string())
}

fn quote_shell_arg(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\\\""))
}

fn shell_command_invocation(command: &str) -> String {
    if command
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        command.to_string()
    } else {
        quote_shell_arg(command)
    }
}

fn convert_start_agent_tool(
    args: &Value,
    use_v2: bool,
) -> anyhow::Result<api::message::tool_call::Tool> {
    if use_v2 {
        Ok(api::message::tool_call::Tool::StartAgentV2(
            convert_start_agent_v2_tool(args)?,
        ))
    } else {
        Ok(api::message::tool_call::Tool::StartAgent(
            convert_start_agent_v1_tool(args)?,
        ))
    }
}

fn convert_start_agent_v1_tool(args: &Value) -> anyhow::Result<api::StartAgent> {
    Ok(api::StartAgent {
        name: required_string_arg(args, "name")?,
        prompt: required_string_arg(args, "prompt")?,
        lifecycle_subscription: lifecycle_event_types(args)?
            .map(|event_types| api::start_agent::LifecycleSubscription { event_types }),
        execution_mode: Some(api::start_agent::ExecutionMode {
            mode: Some(api::start_agent::execution_mode::Mode::Local(())),
        }),
    })
}

fn convert_start_agent_v2_tool(args: &Value) -> anyhow::Result<api::StartAgentV2> {
    let harness = optional_string_arg(args, "harness_type")
        .filter(|harness_type| !harness_type.trim().is_empty())
        .map(
            |harness_type| api::start_agent_v2::execution_mode::Harness {
                r#type: harness_type,
            },
        );

    Ok(api::StartAgentV2 {
        name: required_string_arg(args, "name")?,
        prompt: required_string_arg(args, "prompt")?,
        lifecycle_subscription: lifecycle_event_types(args)?
            .map(|event_types| api::start_agent_v2::LifecycleSubscription { event_types }),
        execution_mode: Some(api::start_agent_v2::ExecutionMode {
            mode: Some(api::start_agent_v2::execution_mode::Mode::Local(
                api::start_agent_v2::execution_mode::Local { harness },
            )),
        }),
    })
}

fn convert_send_message_to_agent_tool(args: &Value) -> anyhow::Result<api::SendMessageToAgent> {
    Ok(api::SendMessageToAgent {
        addresses: required_string_vec_arg(args, "addresses")?,
        subject: required_string_arg(args, "subject")?,
        message: required_string_arg(args, "message")?,
    })
}

fn lifecycle_event_types(args: &Value) -> anyhow::Result<Option<Vec<i32>>> {
    let Some(values) = optional_string_vec_arg(args, "lifecycle_event_types")? else {
        return Ok(None);
    };

    values
        .iter()
        .map(|value| lifecycle_event_type(value))
        .collect::<anyhow::Result<Vec<_>>>()
        .map(Some)
}

fn lifecycle_event_type(value: &str) -> anyhow::Result<i32> {
    let event_type = match value {
        "in_progress" => api::LifecycleEventType::InProgress,
        "succeeded" => api::LifecycleEventType::Succeeded,
        "failed" => api::LifecycleEventType::Failed,
        "errored" => api::LifecycleEventType::Errored,
        "cancelled" => api::LifecycleEventType::Cancelled,
        "blocked" => api::LifecycleEventType::Blocked,
        #[allow(deprecated)]
        "started" => api::LifecycleEventType::Started,
        #[allow(deprecated)]
        "idle" => api::LifecycleEventType::Idle,
        #[allow(deprecated)]
        "restarted" => api::LifecycleEventType::Restarted,
        unsupported => return Err(anyhow!("unsupported lifecycle event type: {unsupported}")),
    };

    Ok(event_type as i32)
}

fn convert_suggest_prompt_tool(
    args: &Value,
) -> anyhow::Result<api::message::tool_call::SuggestPrompt> {
    use api::message::tool_call::suggest_prompt as prompt;

    let prompt_text = required_string_arg(args, "prompt")?;
    let display_mode = match optional_string_arg(args, "display")
        .unwrap_or_else(|| "chip".to_string())
        .as_str()
    {
        "banner" => prompt::DisplayMode::InlineQueryBanner(prompt::InlineQueryBanner {
            title: optional_string_arg(args, "title").unwrap_or_default(),
            description: optional_string_arg(args, "description").unwrap_or_default(),
            query: prompt_text,
        }),
        "chip" => prompt::DisplayMode::PromptChip(prompt::PromptChip {
            prompt: prompt_text,
            label: optional_string_arg(args, "label").unwrap_or_default(),
        }),
        unsupported => return Err(anyhow!("unsupported suggest_prompt display: {unsupported}")),
    };

    Ok(api::message::tool_call::SuggestPrompt {
        is_trigger_irrelevant: optional_bool_arg(args, "is_trigger_irrelevant").unwrap_or(false),
        display_mode: Some(display_mode),
    })
}

fn convert_suggest_new_conversation_tool(
    args: &Value,
) -> anyhow::Result<api::message::tool_call::SuggestNewConversation> {
    Ok(api::message::tool_call::SuggestNewConversation {
        message_id: required_string_arg(args, "message_id")?,
    })
}

fn convert_read_documents_tool(
    args: &Value,
) -> anyhow::Result<api::message::tool_call::ReadDocuments> {
    let documents = required_array_arg(args, "documents")?
        .iter()
        .map(|document| {
            let line_ranges = optional_array_arg(document, "line_ranges")
                .into_iter()
                .flatten()
                .map(|range| {
                    Ok(api::FileContentLineRange {
                        start: required_u32_arg(range, "start")?,
                        end: required_u32_arg(range, "end")?,
                    })
                })
                .collect::<anyhow::Result<Vec<_>>>()?;

            Ok(api::message::tool_call::read_documents::Document {
                document_id: required_string_arg(document, "document_id")?,
                line_ranges,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;

    Ok(api::message::tool_call::ReadDocuments { documents })
}

fn convert_edit_documents_tool(
    args: &Value,
) -> anyhow::Result<api::message::tool_call::EditDocuments> {
    let diffs = required_array_arg(args, "diffs")?
        .iter()
        .map(|diff| {
            Ok(api::message::tool_call::edit_documents::DocumentDiff {
                document_id: required_string_arg(diff, "document_id")?,
                search: required_string_arg(diff, "search")?,
                replace: required_string_arg(diff, "replace")?,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;

    Ok(api::message::tool_call::EditDocuments { diffs })
}

fn convert_create_documents_tool(
    args: &Value,
) -> anyhow::Result<api::message::tool_call::CreateDocuments> {
    let new_documents = required_array_arg(args, "new_documents")?
        .iter()
        .map(|document| {
            Ok(api::message::tool_call::create_documents::NewDocument {
                content: required_string_arg(document, "content")?,
                title: required_string_arg(document, "title")?,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;

    Ok(api::message::tool_call::CreateDocuments { new_documents })
}

fn convert_use_computer_tool(args: &Value) -> anyhow::Result<api::message::tool_call::UseComputer> {
    let actions = required_array_arg(args, "actions")?
        .iter()
        .map(convert_computer_action)
        .collect::<anyhow::Result<Vec<_>>>()?;

    Ok(api::message::tool_call::UseComputer {
        actions,
        post_actions_screenshot_params: if optional_bool_arg(args, "post_actions_screenshot")
            .unwrap_or(true)
        {
            Some(screenshot_params_from_args(args)?)
        } else {
            None
        },
        action_summary: required_string_arg(args, "action_summary")?,
    })
}

fn convert_computer_action(
    args: &Value,
) -> anyhow::Result<api::message::tool_call::use_computer::Action> {
    use api::message::tool_call::use_computer;
    use use_computer::action;

    let action_type = match required_string_arg(args, "type")?.as_str() {
        "mouse_move" => action::Type::MouseMove(action::MouseMove {
            to: Some(required_coordinates_arg(args, "mouse_move")?),
        }),
        "mouse_down" => action::Type::MouseDown(action::MouseDown {
            button: computer_mouse_button(args)?,
            at: Some(required_coordinates_arg(args, "mouse_down")?),
        }),
        "mouse_up" => action::Type::MouseUp(action::MouseUp {
            button: computer_mouse_button(args)?,
        }),
        "mouse_wheel" => action::Type::MouseWheel(action::MouseWheel {
            at: Some(required_coordinates_arg(args, "mouse_wheel")?),
            direction: computer_wheel_direction(args)?,
            distance: Some(computer_wheel_distance(args)),
        }),
        "wait" => action::Type::Wait(action::Wait {
            duration: Some(duration_from_seconds(required_f64_arg(args, "seconds")?)?),
        }),
        "type_text" => action::Type::TypeText(action::TypeText {
            text: required_string_arg(args, "text")?,
        }),
        "key_down" => action::Type::KeyDown(action::KeyDown {
            key: Some(computer_key(args)?),
        }),
        "key_up" => action::Type::KeyUp(action::KeyUp {
            key: Some(computer_key(args)?),
        }),
        unsupported => return Err(anyhow!("unsupported computer action type: {unsupported}")),
    };

    Ok(use_computer::Action {
        r#type: Some(action_type),
    })
}

fn computer_mouse_button(args: &Value) -> anyhow::Result<i32> {
    use api::message::tool_call::use_computer::action::MouseButton;

    let button = match optional_string_arg(args, "button")
        .unwrap_or_else(|| "left".to_string())
        .as_str()
    {
        "left" => MouseButton::Left,
        "right" => MouseButton::Right,
        "middle" => MouseButton::Middle,
        "back" => MouseButton::Back,
        "forward" => MouseButton::Forward,
        unsupported => return Err(anyhow!("unsupported mouse button: {unsupported}")),
    };

    Ok(button as i32)
}

fn computer_wheel_direction(args: &Value) -> anyhow::Result<i32> {
    use api::message::tool_call::use_computer::action::mouse_wheel::Direction;

    let direction = match optional_string_arg(args, "direction")
        .unwrap_or_else(|| "down".to_string())
        .as_str()
    {
        "up" => Direction::Up,
        "down" => Direction::Down,
        "left" => Direction::Left,
        "right" => Direction::Right,
        unsupported => return Err(anyhow!("unsupported mouse wheel direction: {unsupported}")),
    };

    Ok(direction as i32)
}

fn computer_wheel_distance(
    args: &Value,
) -> api::message::tool_call::use_computer::action::mouse_wheel::Distance {
    use api::message::tool_call::use_computer::action::mouse_wheel::Distance;

    if let Some(pixels) = optional_i32_arg(args, "pixels") {
        Distance::Pixels(pixels)
    } else {
        Distance::Clicks(optional_i32_arg(args, "clicks").unwrap_or(1))
    }
}

fn computer_key(
    args: &Value,
) -> anyhow::Result<api::message::tool_call::use_computer::action::Key> {
    use api::message::tool_call::use_computer::action::{key, Key};

    let data = if let Some(key_char) =
        optional_string_arg(args, "key_char").or_else(|| optional_string_arg(args, "key"))
    {
        key::Data::Char(key_char)
    } else if let Some(keycode) = optional_i32_arg(args, "keycode") {
        key::Data::Keycode(keycode)
    } else {
        return Err(anyhow!(
            "key_down and key_up require either key_char or keycode"
        ));
    };

    Ok(Key { data: Some(data) })
}

fn duration_from_seconds(seconds: f64) -> anyhow::Result<prost_types::Duration> {
    if !seconds.is_finite() || seconds < 0. {
        return Err(anyhow!("seconds must be a non-negative finite number"));
    }

    let whole_seconds = seconds.trunc();
    if whole_seconds > i64::MAX as f64 {
        return Err(anyhow!("seconds is too large"));
    }

    let mut whole_seconds_i64 = whole_seconds as i64;
    let mut nanos = ((seconds - whole_seconds) * 1_000_000_000.).round() as i32;

    if nanos >= 1_000_000_000 {
        whole_seconds_i64 += 1;
        nanos -= 1_000_000_000;
    }

    Ok(prost_types::Duration {
        seconds: whole_seconds_i64,
        nanos,
    })
}

fn screenshot_params_from_args(
    args: &Value,
) -> anyhow::Result<api::message::tool_call::ScreenshotParams> {
    Ok(api::message::tool_call::ScreenshotParams {
        max_long_edge_px: optional_i32_arg(args, "max_long_edge_px").unwrap_or_default(),
        max_total_px: optional_i32_arg(args, "max_total_px").unwrap_or_default(),
        region: optional_screenshot_region_arg(args)?,
    })
}

fn optional_screenshot_region_arg(
    args: &Value,
) -> anyhow::Result<Option<api::message::tool_call::screenshot_params::Region>> {
    let Some(region) = args.get("region") else {
        return Ok(None);
    };

    Ok(Some(api::message::tool_call::screenshot_params::Region {
        top_left: Some(required_coordinates_field(region, "top_left")?),
        bottom_right: Some(required_coordinates_field(region, "bottom_right")?),
    }))
}

fn required_coordinates_arg(args: &Value, action_type: &str) -> anyhow::Result<api::Coordinates> {
    if let (Some(x), Some(y)) = (optional_i32_arg(args, "x"), optional_i32_arg(args, "y")) {
        return Ok(api::Coordinates { x, y });
    }

    if let Some(coordinates) = args
        .get("at")
        .or_else(|| args.get("to"))
        .map(coordinates_from_value)
        .transpose()?
    {
        return Ok(coordinates);
    }

    Err(anyhow!(
        "{action_type} requires x and y integer coordinates"
    ))
}

fn required_coordinates_field(args: &Value, name: &str) -> anyhow::Result<api::Coordinates> {
    let value = args
        .get(name)
        .ok_or_else(|| anyhow!("missing coordinate object: {name}"))?;
    coordinates_from_value(value)
}

fn coordinates_from_value(value: &Value) -> anyhow::Result<api::Coordinates> {
    Ok(api::Coordinates {
        x: optional_i32_arg(value, "x").ok_or_else(|| anyhow!("missing coordinate x"))?,
        y: optional_i32_arg(value, "y").ok_or_else(|| anyhow!("missing coordinate y"))?,
    })
}

fn convert_request_computer_use_tool(
    args: &Value,
) -> anyhow::Result<api::message::tool_call::RequestComputerUse> {
    let has_screenshot_params = optional_i32_arg(args, "max_long_edge_px").is_some()
        || optional_i32_arg(args, "max_total_px").is_some()
        || args.get("region").is_some();
    let screenshot_params = if has_screenshot_params {
        Some(screenshot_params_from_args(args)?)
    } else {
        None
    };

    Ok(api::message::tool_call::RequestComputerUse {
        task_summary: required_string_arg(args, "task_summary")?,
        screenshot_params,
    })
}

fn required_string_arg(args: &Value, name: &str) -> anyhow::Result<String> {
    optional_string_arg(args, name)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| anyhow!("missing string argument: {name}"))
}

fn optional_string_arg(args: &Value, name: &str) -> Option<String> {
    args.get(name)?.as_str().map(ToOwned::to_owned)
}

fn optional_bool_arg(args: &Value, name: &str) -> Option<bool> {
    args.get(name)?.as_bool()
}

fn required_u32_arg(args: &Value, name: &str) -> anyhow::Result<u32> {
    args.get(name)
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| anyhow!("missing integer argument: {name}"))
}

fn optional_i32_arg(args: &Value, name: &str) -> Option<i32> {
    args.get(name)
        .and_then(Value::as_i64)
        .and_then(|value| i32::try_from(value).ok())
}

fn optional_i64_arg(args: &Value, name: &str) -> Option<i64> {
    args.get(name).and_then(Value::as_i64)
}

fn required_f64_arg(args: &Value, name: &str) -> anyhow::Result<f64> {
    args.get(name)
        .and_then(Value::as_f64)
        .ok_or_else(|| anyhow!("missing number argument: {name}"))
}

fn required_array_arg<'a>(args: &'a Value, name: &str) -> anyhow::Result<&'a Vec<Value>> {
    optional_array_arg(args, name).ok_or_else(|| anyhow!("missing array argument: {name}"))
}

fn optional_array_arg<'a>(args: &'a Value, name: &str) -> Option<&'a Vec<Value>> {
    args.get(name)?.as_array()
}

fn required_string_vec_arg(args: &Value, name: &str) -> anyhow::Result<Vec<String>> {
    optional_string_vec_arg(args, name)?
        .filter(|values| !values.is_empty())
        .ok_or_else(|| anyhow!("missing string array argument: {name}"))
}

fn optional_string_vec_arg(args: &Value, name: &str) -> anyhow::Result<Option<Vec<String>>> {
    let Some(values) = optional_array_arg(args, name) else {
        return Ok(None);
    };

    values
        .iter()
        .map(|value| {
            value
                .as_str()
                .map(ToOwned::to_owned)
                .ok_or_else(|| anyhow!("argument {name} must contain strings"))
        })
        .collect::<anyhow::Result<Vec<_>>>()
        .map(Some)
}

fn serde_json_object_to_prost_struct(value: Value) -> anyhow::Result<prost_types::Struct> {
    match serde_json_to_prost(value)? {
        prost_types::Value {
            kind: Some(prost_types::value::Kind::StructValue(value)),
        } => Ok(value),
        _ => Err(anyhow!("MCP tool args must be a JSON object")),
    }
}

fn serde_json_to_prost(value: Value) -> anyhow::Result<prost_types::Value> {
    use prost_types::value::Kind;
    use std::collections::BTreeMap;

    let kind = match value {
        Value::Null => Kind::NullValue(0),
        Value::Bool(value) => Kind::BoolValue(value),
        Value::Number(value) => Kind::NumberValue(
            value
                .as_f64()
                .ok_or_else(|| anyhow!("JSON number is not representable as f64"))?,
        ),
        Value::String(value) => Kind::StringValue(value),
        Value::Array(values) => Kind::ListValue(prost_types::ListValue {
            values: values
                .into_iter()
                .map(serde_json_to_prost)
                .collect::<anyhow::Result<Vec<_>>>()?,
        }),
        Value::Object(values) => Kind::StructValue(prost_types::Struct {
            fields: values
                .into_iter()
                .map(|(key, value)| serde_json_to_prost(value).map(|value| (key, value)))
                .collect::<anyhow::Result<BTreeMap<_, _>>>()?,
        }),
    };

    Ok(prost_types::Value { kind: Some(kind) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::agent::{AIAgentAttachment, AIAgentContext, AIAgentInput};
    use std::net::TcpListener;
    use std::{
        io::{Read, Write},
        sync::Mutex,
    };

    #[test]
    fn local_model_prefix_enables_local_backend() {
        let params = request_params("ollama:qwen2.5-coder:7b");
        let config = LocalLLMConfig::from_request(&params).expect("config");
        assert_eq!(config.model, "qwen2.5-coder:7b");
        assert_eq!(
            config.chat_completions_url(),
            "http://localhost:11434/v1/chat/completions"
        );
    }

    #[test]
    fn llama_cpp_prefix_uses_llama_cpp_default_endpoint() {
        let params = request_params("llama.cpp:local-model");
        let config = LocalLLMConfig::from_request(&params).expect("config");
        assert_eq!(config.model, "local-model");
        assert_eq!(
            config.chat_completions_url(),
            "http://localhost:8080/v1/chat/completions"
        );
    }

    #[test]
    fn provider_prefix_uses_matching_provider_endpoint_before_generic_endpoint() {
        let mut params = request_params("ollama:qwen2.5-coder:7b");
        params.local_ai_endpoint = "http://localhost:8081/v1".to_string();
        params.local_ai_ollama_endpoint = "http://localhost:11434/v1".to_string();
        params.local_ai_api_key = Some("sk-custom".to_string());

        let config = LocalLLMConfig::from_request(&params).expect("config");

        assert_eq!(config.model, "qwen2.5-coder:7b");
        assert_eq!(config.api_key, None);
        assert_eq!(
            config.chat_completions_url(),
            "http://localhost:11434/v1/chat/completions"
        );
    }

    #[test]
    fn ollama_prefix_uses_configured_ollama_api_key() {
        let mut params = request_params("ollama:qwen2.5-coder:7b");
        params.local_ai_ollama_endpoint = "http://localhost:11434/v1".to_string();
        params.local_ai_ollama_api_key = Some("ollama-key".to_string());

        let config = LocalLLMConfig::from_request(&params).expect("config");

        assert_eq!(config.api_key.as_deref(), Some("ollama-key"));
        assert_eq!(
            config.chat_completions_url(),
            "http://localhost:11434/v1/chat/completions"
        );
    }

    #[test]
    fn llama_cpp_prefix_uses_configured_llama_cpp_endpoint() {
        let mut params = request_params("llama.cpp:qwen2.5-coder:7b");
        params.local_ai_endpoint = "http://localhost:11434/v1".to_string();
        params.local_ai_llama_cpp_endpoint = "http://localhost:8081/v1".to_string();

        let config = LocalLLMConfig::from_request(&params).expect("config");

        assert_eq!(config.model, "qwen2.5-coder:7b");
        assert_eq!(
            config.chat_completions_url(),
            "http://localhost:8081/v1/chat/completions"
        );
    }

    #[test]
    fn hermes_agent_prefix_uses_configured_endpoint_and_api_key() {
        let mut params = request_params("hermes-agent:assistant");
        params.local_ai_endpoint = "http://localhost:4000/v1".to_string();
        params.local_ai_api_key = Some("sk-custom".to_string());
        params.local_ai_hermes_agent_endpoint = "http://localhost:8642/v1".to_string();
        params.local_ai_hermes_agent_api_key = Some("sk-hermes".to_string());

        let config = LocalLLMConfig::from_request(&params).expect("config");

        assert_eq!(config.model, "assistant");
        assert_eq!(config.api_key.as_deref(), Some("sk-hermes"));
        assert_eq!(
            config.chat_completions_url(),
            "http://localhost:8642/v1/chat/completions"
        );
    }

    #[test]
    fn settings_endpoint_accepts_host_only_local_server() {
        let mut params = request_params("local:test-model");
        params.local_ai_endpoint = "localhost:11434".to_string();
        params.local_ai_api_key = Some("sk-local".to_string());
        let config = LocalLLMConfig::from_request(&params).expect("config");
        assert_eq!(config.api_key.as_deref(), Some("sk-local"));
        assert_eq!(
            config.chat_completions_url(),
            "http://localhost:11434/v1/chat/completions"
        );
    }

    #[test]
    fn settings_enabled_does_not_hijack_foreign_backend_models() {
        // Enabling Local AI populates the Ollama endpoint by default, making
        // `settings_enabled` true. This dispatcher runs before the subprocess
        // and BYOK/provider-template handlers, so it must NOT claim models owned
        // by those backends — otherwise selecting Claude Code, Codex, Gemini, or
        // a `byop:` model silently reroutes to generic Ollama (the regression
        // that broke BYOK-Ollama users).
        for model in [
            "claude-code",
            "claude-code:sonnet",
            "codex",
            "codex:gpt-5",
            "gemini",
            "gemini:2.5-pro",
            "byop:api_key:ollama:minimax-m3",
            "byop:api_key:openai:gpt-5-mini",
        ] {
            let mut params = request_params(model);
            // Simulate Local AI enabled (Ollama endpoint populated by default).
            params.local_ai_ollama_endpoint = "http://localhost:11434/v1".to_string();
            assert!(
                LocalLLMConfig::from_request(&params).is_none(),
                "local_llm must not claim foreign-backend model `{model}`",
            );
        }
    }

    #[test]
    fn settings_enabled_still_claims_unprefixed_and_local_models() {
        // Unprefixed/`auto`-style and explicitly local-prefixed models are still
        // routed locally when Local AI is enabled.
        for model in ["auto", "ollama:qwen2.5-coder:7b", "local:test-model"] {
            let mut params = request_params(model);
            params.local_ai_ollama_endpoint = "http://localhost:11434/v1".to_string();
            assert!(
                LocalLLMConfig::from_request(&params).is_some(),
                "local_llm should claim `{model}` when Local AI is enabled",
            );
        }
    }

    #[test]
    fn validate_web_url_allows_normal_urls_and_rejects_shell_metacharacters() {
        // Legitimate URLs (including percent-encoded reserved chars) pass.
        assert!(validate_web_url("https://example.com/page?a=1&b=2#frag").is_ok());
        assert!(validate_web_url("https://example.com/%24path%20here").is_ok());
        assert!(validate_web_url("http://localhost:8080/x").is_ok());

        // The URL is interpolated into a shell command; metacharacters that
        // survive quoting on common shells must be rejected.
        for bad in [
            "https://example.com/$(rm -rf ~)",
            "https://example.com/`id`",
            "https://example.com/a\\b",
            "https://example.com/\"x\"",
            "https://example.com/a b",
            "ftp://example.com/",
        ] {
            assert!(
                validate_web_url(bad).is_err(),
                "expected `{bad}` to be rejected",
            );
        }
    }

    #[tokio::test]
    async fn default_model_retry_uses_first_advertised_model_after_missing_model() {
        let (base_url, captured_requests) = spawn_default_model_retry_server();
        let config = LocalLLMConfig {
            base_url: format!("{base_url}/v1"),
            model: DEFAULT_OLLAMA_MODEL.to_string(),
            api_key: None,
            uses_default_model: true,
        };

        let completion = request_chat_completion(
            &config,
            vec![ChatMessage {
                role: "user",
                content: "hello".to_string(),
            }],
            LocalToolCapabilities::default(),
        )
        .await
        .expect("completion");

        assert_eq!(completion.content.as_deref(), Some("hello from phi"));
        let requests = captured_requests.lock().expect("captured requests");
        assert!(requests[0].contains(r#""model":"qwen2.5-coder:7b""#));
        assert!(requests[2].contains(r#""model":"phi4-mini:latest""#));
    }

    #[tokio::test]
    async fn explicit_missing_model_error_lists_advertised_models() {
        let (base_url, captured_requests) = spawn_default_model_retry_server();
        let config = LocalLLMConfig {
            base_url: format!("{base_url}/v1"),
            model: "missing-model".to_string(),
            api_key: None,
            uses_default_model: false,
        };

        let error = request_chat_completion(
            &config,
            vec![ChatMessage {
                role: "user",
                content: "hello".to_string(),
            }],
            LocalToolCapabilities::default(),
        )
        .await
        .expect_err("missing model should fail");

        let error = error.to_string();
        assert!(error.contains("missing-model"));
        assert!(error.contains("phi4-mini:latest"));
        assert!(error.contains(&config.base_url));

        let requests = captured_requests.lock().expect("captured requests");
        assert!(requests[0].contains(r#""model":"missing-model""#));
        assert!(requests[1].starts_with("GET /v1/models "));
    }

    #[test]
    fn response_actions_add_output_to_existing_task() {
        let params = request_params("local:test-model");
        let actions = build_response_actions(
            &params,
            "task",
            true,
            "request",
            LocalCompletion::text("hello from local"),
        );

        assert_eq!(actions.len(), 1);
        let Some(api::client_action::Action::AddMessagesToTask(add_messages)) =
            actions[0].action.as_ref()
        else {
            panic!("expected AddMessagesToTask");
        };
        assert_eq!(add_messages.task_id, "task");
        assert_eq!(add_messages.messages.len(), 1);
        assert!(matches!(
            add_messages.messages[0].message,
            Some(api::message::Message::AgentOutput(_))
        ));
    }

    #[test]
    fn response_actions_create_task_when_missing() {
        let mut params = request_params("local:test-model");
        params.tasks.clear();

        let actions = build_response_actions(
            &params,
            "generated-task",
            false,
            "request",
            LocalCompletion::text("hello from local"),
        );

        assert_eq!(actions.len(), 1);
        let Some(api::client_action::Action::CreateTask(create_task)) = actions[0].action.as_ref()
        else {
            panic!("expected CreateTask");
        };
        let task = create_task.task.as_ref().expect("task");
        assert_eq!(task.id, "generated-task");
        assert_eq!(task.description, "hello");
        assert_eq!(task.messages.len(), 2);
        assert!(matches!(
            task.messages[0].message,
            Some(api::message::Message::UserQuery(_))
        ));
        assert!(matches!(
            task.messages[1].message,
            Some(api::message::Message::AgentOutput(_))
        ));
    }

    #[test]
    fn response_actions_add_local_tool_call_to_existing_task() {
        let params = request_params("local:test-model");
        let actions = build_response_actions(
            &params,
            "task",
            true,
            "request",
            LocalCompletion {
                content: None,
                tool_calls: vec![run_shell_tool_call()],
            },
        );

        let Some(api::client_action::Action::AddMessagesToTask(add_messages)) =
            actions[0].action.as_ref()
        else {
            panic!("expected AddMessagesToTask");
        };
        assert_eq!(add_messages.messages.len(), 1);
        assert!(matches!(
            add_messages.messages[0].message,
            Some(api::message::Message::ToolCall(_))
        ));
    }

    #[test]
    fn openai_tool_call_maps_to_warp_tool_call() {
        let tool_call = convert_openai_tool_call(OpenAIResponseToolCall {
            id: Some("call-1".to_string()),
            function: OpenAIResponseFunction {
                name: "run_shell_command".to_string(),
                arguments: r#"{"command":"git status --short","is_read_only":true}"#.to_string(),
            },
        })
        .expect("tool call");

        assert_eq!(tool_call.tool_call_id, "call-1");
        let Some(api::message::tool_call::Tool::RunShellCommand(command)) = tool_call.tool else {
            panic!("expected RunShellCommand");
        };
        assert_eq!(command.command, "git status --short");
        assert_eq!(command.risk_category, api::RiskCategory::ReadOnly as i32);
    }

    #[test]
    fn json_content_tool_call_maps_to_warp_tool_call() {
        let tool_call = convert_json_content_tool_call(
            r#"{"name":"run_shell_command","arguments":{"command":"echo local-tool-bridge","is_read_only":true}}"#,
        )
        .expect("tool call")
        .expect("json content tool call");

        let Some(api::message::tool_call::Tool::RunShellCommand(command)) = tool_call.tool else {
            panic!("expected RunShellCommand");
        };
        assert_eq!(command.command, "echo local-tool-bridge");
        assert_eq!(command.risk_category, api::RiskCategory::ReadOnly as i32);
    }

    #[test]
    fn hermes_content_tool_call_maps_to_warp_tool_call() {
        let (remaining_content, tool_calls) = convert_hermes_content_tool_calls(
            r#"I'll inspect the workspace.
<tool_call>{"name":"run_shell_command","arguments":{"command":"git status --short","is_read_only":true}}</tool_call>
Then I will report back."#,
        )
        .expect("tool call")
        .expect("Hermes tool call");

        assert_eq!(tool_calls.len(), 1);
        assert_eq!(
            remaining_content.expect("remaining content"),
            "I'll inspect the workspace.\n\nThen I will report back."
        );
        let Some(api::message::tool_call::Tool::RunShellCommand(command)) =
            tool_calls[0].tool.as_ref()
        else {
            panic!("expected RunShellCommand");
        };
        assert_eq!(command.command, "git status --short");
        assert_eq!(command.risk_category, api::RiskCategory::ReadOnly as i32);
    }

    #[test]
    fn hermes_content_tool_call_accepts_tool_and_parameters_aliases() {
        let (remaining_content, tool_calls) = convert_hermes_content_tool_calls(
            r#"<tool_call>{"id":"call-hermes","tool":"run_shell_command","parameters":{"command":"pwd"}}</tool_call>"#,
        )
        .expect("tool call")
        .expect("Hermes tool call");

        assert!(remaining_content.is_none());
        assert_eq!(tool_calls[0].tool_call_id, "call-hermes");
        let Some(api::message::tool_call::Tool::RunShellCommand(command)) =
            tool_calls[0].tool.as_ref()
        else {
            panic!("expected RunShellCommand");
        };
        assert_eq!(command.command, "pwd");
    }

    #[test]
    fn markdown_json_tool_call_maps_to_warp_tool_call_and_preserves_prose() {
        let (remaining_content, tool_calls) = convert_markdown_content_tool_calls(
            r#"I'll inspect the workspace first:

```json
{"name":"run_shell_command","arguments":{"command":"Get-ChildItem -File","is_read_only":true}}
```

Once I have the result, I can summarize the repository."#,
        )
        .expect("tool call")
        .expect("Markdown tool call");

        assert_eq!(tool_calls.len(), 1);
        assert_eq!(
            remaining_content.expect("remaining content"),
            "I'll inspect the workspace first:\n\n\n\nOnce I have the result, I can summarize the repository."
        );
        let Some(api::message::tool_call::Tool::RunShellCommand(command)) =
            tool_calls[0].tool.as_ref()
        else {
            panic!("expected RunShellCommand");
        };
        assert_eq!(command.command, "Get-ChildItem -File");
        assert_eq!(command.risk_category, api::RiskCategory::ReadOnly as i32);
    }

    #[test]
    fn markdown_openai_function_wrapper_maps_to_warp_tool_call() {
        let (_, tool_calls) = convert_markdown_content_tool_calls(
            r#"```json
{"id":"call-qwen","type":"function","function":{"name":"read_files","arguments":{"files":[{"name":"README.md"}]}}}
```"#,
        )
        .expect("tool call")
        .expect("Markdown tool call");

        assert_eq!(tool_calls[0].tool_call_id, "call-qwen");
        let Some(api::message::tool_call::Tool::ReadFiles(read_files)) =
            tool_calls[0].tool.as_ref()
        else {
            panic!("expected ReadFiles");
        };
        assert_eq!(read_files.files[0].name, "README.md");
    }

    #[test]
    fn markdown_json_without_explicit_tool_shape_remains_content() {
        let parsed = convert_markdown_content_tool_calls(
            r#"Example configuration:
```json
{"name":"development","arguments":{"color":"blue"}}
```"#,
        )
        .expect("parser result");

        assert!(parsed.is_none());
    }

    #[test]
    fn non_json_markdown_fence_remains_content() {
        let parsed = convert_markdown_content_tool_calls(
            r#"Run this manually:
```powershell
Get-ChildItem -File
```"#,
        )
        .expect("parser result");

        assert!(parsed.is_none());
    }

    #[test]
    fn openai_read_shell_command_output_maps_to_warp_tool_call() {
        let tool_call = convert_openai_tool_call(OpenAIResponseToolCall {
            id: Some("call-3".to_string()),
            function: OpenAIResponseFunction {
                name: "read_shell_command_output".to_string(),
                arguments: r#"{"command_id":"cmd-1","delay_seconds":2}"#.to_string(),
            },
        })
        .expect("tool call");

        let Some(api::message::tool_call::Tool::ReadShellCommandOutput(command)) = tool_call.tool
        else {
            panic!("expected ReadShellCommandOutput");
        };
        assert_eq!(command.command_id, "cmd-1");
        assert!(matches!(
            command.delay,
            Some(api::message::tool_call::read_shell_command_output::Delay::Duration(_))
        ));
    }

    #[test]
    fn openai_write_to_long_running_shell_command_maps_to_warp_tool_call() {
        let tool_call = convert_openai_tool_call(OpenAIResponseToolCall {
            id: Some("call-4".to_string()),
            function: OpenAIResponseFunction {
                name: "write_to_long_running_shell_command".to_string(),
                arguments: r#"{"command_id":"cmd-1","input":"continue","mode":"line"}"#.to_string(),
            },
        })
        .expect("tool call");

        let Some(api::message::tool_call::Tool::WriteToLongRunningShellCommand(command)) =
            tool_call.tool
        else {
            panic!("expected WriteToLongRunningShellCommand");
        };
        assert_eq!(command.command_id, "cmd-1");
        assert_eq!(command.input, b"continue");
        assert!(matches!(
            command.mode.and_then(|mode| mode.mode),
            Some(api::message::tool_call::write_to_long_running_shell_command::mode::Mode::Line(_))
        ));
    }

    #[test]
    fn openai_ask_user_question_maps_to_warp_tool_call() {
        let tool_call = convert_openai_tool_call(OpenAIResponseToolCall {
            id: Some("call-5".to_string()),
            function: OpenAIResponseFunction {
                name: "ask_user_question".to_string(),
                arguments: r#"{"questions":[{"question_id":"q1","question":"Pick a path","options":["A","B"],"recommended_option_index":1}]}"#
                    .to_string(),
            },
        })
        .expect("tool call");

        let Some(api::message::tool_call::Tool::AskUserQuestion(ask)) = tool_call.tool else {
            panic!("expected AskUserQuestion");
        };
        assert_eq!(ask.questions.len(), 1);
        assert_eq!(ask.questions[0].question_id, "q1");
        let Some(api::ask_user_question::question::QuestionType::MultipleChoice(choice)) =
            ask.questions[0].question_type.as_ref()
        else {
            panic!("expected multiple choice");
        };
        assert_eq!(choice.options.len(), 2);
        assert_eq!(choice.recommended_option_index, 1);
    }

    #[test]
    fn openai_suggest_prompt_maps_to_warp_tool_call() {
        let tool_call = convert_openai_tool_call(OpenAIResponseToolCall {
            id: Some("call-6".to_string()),
            function: OpenAIResponseFunction {
                name: "suggest_prompt".to_string(),
                arguments: r#"{"prompt":"Run tests","label":"Tests","display":"chip"}"#.to_string(),
            },
        })
        .expect("tool call");

        let Some(api::message::tool_call::Tool::SuggestPrompt(suggest)) = tool_call.tool else {
            panic!("expected SuggestPrompt");
        };
        assert!(matches!(
            suggest.display_mode,
            Some(api::message::tool_call::suggest_prompt::DisplayMode::PromptChip(_))
        ));
    }

    #[test]
    fn openai_document_tools_map_to_warp_tool_calls() {
        let create = convert_openai_tool_call(OpenAIResponseToolCall {
            id: Some("call-7".to_string()),
            function: OpenAIResponseFunction {
                name: "create_documents".to_string(),
                arguments: r#"{"new_documents":[{"title":"Plan","content":"Do the thing"}]}"#
                    .to_string(),
            },
        })
        .expect("tool call");

        let Some(api::message::tool_call::Tool::CreateDocuments(create)) = create.tool else {
            panic!("expected CreateDocuments");
        };
        assert_eq!(create.new_documents.len(), 1);
        assert_eq!(create.new_documents[0].title, "Plan");

        let read = convert_openai_tool_call(OpenAIResponseToolCall {
            id: Some("call-8".to_string()),
            function: OpenAIResponseFunction {
                name: "read_documents".to_string(),
                arguments:
                    r#"{"documents":[{"document_id":"doc-1","line_ranges":[{"start":1,"end":2}]}]}"#
                        .to_string(),
            },
        })
        .expect("tool call");

        let Some(api::message::tool_call::Tool::ReadDocuments(read)) = read.tool else {
            panic!("expected ReadDocuments");
        };
        assert_eq!(read.documents[0].document_id, "doc-1");
        assert_eq!(read.documents[0].line_ranges[0].start, 1);
    }

    #[test]
    fn openai_request_computer_use_maps_to_warp_tool_call() {
        let tool_call = convert_openai_tool_call(OpenAIResponseToolCall {
            id: Some("call-9".to_string()),
            function: OpenAIResponseFunction {
                name: "request_computer_use".to_string(),
                arguments: r#"{"task_summary":"Inspect the browser","max_long_edge_px":1200,"region":{"top_left":{"x":0,"y":0},"bottom_right":{"x":640,"y":480}}}"#.to_string(),
            },
        })
        .expect("tool call");

        let Some(api::message::tool_call::Tool::RequestComputerUse(request)) = tool_call.tool
        else {
            panic!("expected RequestComputerUse");
        };
        assert_eq!(request.task_summary, "Inspect the browser");
        assert_eq!(
            request.screenshot_params.expect("params").max_long_edge_px,
            1200
        );
    }

    #[test]
    fn openai_use_computer_maps_to_warp_tool_call() {
        let tool_call = convert_openai_tool_call(OpenAIResponseToolCall {
            id: Some("call-10".to_string()),
            function: OpenAIResponseFunction {
                name: "use_computer".to_string(),
                arguments: r#"{"action_summary":"Click the browser search field","actions":[{"type":"mouse_move","x":100,"y":200},{"type":"mouse_down","button":"left","x":100,"y":200},{"type":"mouse_up","button":"left"},{"type":"type_text","text":"warp local ai"},{"type":"wait","seconds":0.25},{"type":"key_down","key_char":"\n"},{"type":"key_up","key_char":"\n"}],"max_long_edge_px":1200}"#.to_string(),
            },
        })
        .expect("tool call");

        let Some(api::message::tool_call::Tool::UseComputer(use_computer)) = tool_call.tool else {
            panic!("expected UseComputer");
        };
        assert_eq!(
            use_computer.action_summary,
            "Click the browser search field"
        );
        assert_eq!(use_computer.actions.len(), 7);
        assert_eq!(
            use_computer
                .post_actions_screenshot_params
                .expect("screenshot params")
                .max_long_edge_px,
            1200
        );

        let Some(api::message::tool_call::use_computer::action::Type::MouseMove(mouse_move)) =
            use_computer.actions[0].r#type.as_ref()
        else {
            panic!("expected mouse move");
        };
        assert_eq!(mouse_move.to.expect("coordinates").x, 100);

        let Some(api::message::tool_call::use_computer::action::Type::Wait(wait)) =
            use_computer.actions[4].r#type.as_ref()
        else {
            panic!("expected wait");
        };
        let duration = wait.duration.expect("duration");
        assert_eq!(duration.seconds, 0);
        assert_eq!(duration.nanos, 250_000_000);
    }

    #[test]
    fn openai_start_agent_v2_maps_to_native_warp_tool_call() {
        let tool = convert_start_agent_tool(
            &json!({
                "name": "Code scout",
                "prompt": "Inspect the parser tests and report the risk.",
                "harness_type": "codex",
                "lifecycle_event_types": ["in_progress", "succeeded", "failed"]
            }),
            true,
        )
        .expect("tool call");

        let api::message::tool_call::Tool::StartAgentV2(start_agent) = tool else {
            panic!("expected StartAgentV2");
        };
        assert_eq!(start_agent.name, "Code scout");
        assert_eq!(
            start_agent.prompt,
            "Inspect the parser tests and report the risk."
        );
        assert_eq!(
            start_agent
                .lifecycle_subscription
                .expect("subscription")
                .event_types,
            vec![
                api::LifecycleEventType::InProgress as i32,
                api::LifecycleEventType::Succeeded as i32,
                api::LifecycleEventType::Failed as i32
            ]
        );

        let Some(api::start_agent_v2::execution_mode::Mode::Local(local)) =
            start_agent.execution_mode.and_then(|mode| mode.mode)
        else {
            panic!("expected local execution mode");
        };
        assert_eq!(local.harness.expect("harness").r#type, "codex");
    }

    #[test]
    fn openai_start_agent_v1_maps_to_native_warp_tool_call() {
        let tool = convert_start_agent_tool(
            &json!({
                "name": "Reviewer",
                "prompt": "Review the staged diff.",
                "lifecycle_event_types": []
            }),
            false,
        )
        .expect("tool call");

        let api::message::tool_call::Tool::StartAgent(start_agent) = tool else {
            panic!("expected StartAgent");
        };
        assert_eq!(start_agent.name, "Reviewer");
        assert_eq!(start_agent.prompt, "Review the staged diff.");
        assert_eq!(
            start_agent
                .lifecycle_subscription
                .expect("subscription")
                .event_types,
            Vec::<i32>::new()
        );
        assert!(matches!(
            start_agent.execution_mode.and_then(|mode| mode.mode),
            Some(api::start_agent::execution_mode::Mode::Local(_))
        ));
    }

    #[test]
    fn openai_send_message_to_agent_maps_to_warp_tool_call() {
        let tool_call = convert_openai_tool_call(OpenAIResponseToolCall {
            id: Some("call-11".to_string()),
            function: OpenAIResponseFunction {
                name: "send_message_to_agent".to_string(),
                arguments:
                    r#"{"addresses":["agent-a","agent-b"],"subject":"Update","message":"Share findings."}"#
                        .to_string(),
            },
        })
        .expect("tool call");

        let Some(api::message::tool_call::Tool::SendMessageToAgent(message)) = tool_call.tool
        else {
            panic!("expected SendMessageToAgent");
        };
        assert_eq!(message.addresses, vec!["agent-a", "agent-b"]);
        assert_eq!(message.subject, "Update");
        assert_eq!(message.message, "Share findings.");
    }

    #[test]
    fn openai_distill_web_page_maps_to_read_only_command() {
        let tool_call = convert_openai_tool_call(OpenAIResponseToolCall {
            id: Some("call-12".to_string()),
            function: OpenAIResponseFunction {
                name: "distill_web_page".to_string(),
                arguments: r#"{"url":"https://example.com/docs?x=1&y=2"}"#.to_string(),
            },
        })
        .expect("tool call");

        let Some(api::message::tool_call::Tool::RunShellCommand(command)) = tool_call.tool else {
            panic!("expected RunShellCommand");
        };
        assert!(command.command.contains("distill"));
        assert!(command
            .command
            .ends_with(r#""https://example.com/docs?x=1&y=2""#));
        assert_eq!(command.risk_category, api::RiskCategory::ReadOnly as i32);
        assert!(command.is_read_only);
    }

    #[test]
    fn openai_render_web_page_maps_to_read_only_command() {
        let tool_call = convert_openai_tool_call(OpenAIResponseToolCall {
            id: Some("call-13".to_string()),
            function: OpenAIResponseFunction {
                name: "render_web_page".to_string(),
                arguments: r#"{"url":"https://example.com/app"}"#.to_string(),
            },
        })
        .expect("tool call");

        let Some(api::message::tool_call::Tool::RunShellCommand(command)) = tool_call.tool else {
            panic!("expected RunShellCommand");
        };
        assert!(command.command.contains("render"));
        assert!(command.command.contains(r#""https://example.com/app""#));
        assert!(command.command.ends_with("--wait networkidle --timeout 30"));
    }

    #[test]
    fn openai_distill_web_page_rejects_non_web_urls() {
        let error = convert_openai_tool_call(OpenAIResponseToolCall {
            id: Some("call-14".to_string()),
            function: OpenAIResponseFunction {
                name: "distill_web_page".to_string(),
                arguments: r#"{"url":"file:///C:/Users/example/secrets.txt"}"#.to_string(),
            },
        })
        .expect_err("file urls should be rejected");

        assert!(error.to_string().contains("http and https"));
    }

    #[test]
    fn bundled_wsky_command_paths_are_shell_quoted() {
        assert_eq!(shell_command_invocation("distill"), "distill");
        assert_eq!(
            shell_command_invocation(r#"C:\Program Files\Loom\distill.exe"#),
            r#""C:\Program Files\Loom\distill.exe""#
        );
    }

    #[test]
    fn local_openai_tools_respect_optional_capabilities() {
        let default_tools = local_openai_tools(LocalToolCapabilities::default());
        let default_names = tool_names(&default_tools);

        assert!(!default_names.contains(&"use_computer"));
        assert!(!default_names.contains(&"request_computer_use"));
        assert!(!default_names.contains(&"read_skill"));
        assert!(!default_names.contains(&"ask_user_question"));
        assert!(!default_names.contains(&"fetch_conversation"));
        assert!(!default_names.contains(&"start_agent"));
        assert!(!default_names.contains(&"send_message_to_agent"));
        assert!(!default_names.contains(&"distill_web_page"));
        assert!(!default_names.contains(&"render_web_page"));
        assert!(!default_names.contains(&"find_related_code"));

        let all_tools = local_openai_tools(LocalToolCapabilities {
            computer_use: true,
            read_skill: true,
            ask_user_question: true,
            fetch_conversation: true,
            orchestration: true,
            orchestration_v2: true,
            wsky_distill: true,
            wsky_render: true,
            gitnexus_wrappers: true,
        });
        let all_names = tool_names(&all_tools);

        assert!(all_names.contains(&"use_computer"));
        assert!(all_names.contains(&"request_computer_use"));
        assert!(all_names.contains(&"read_skill"));
        assert!(all_names.contains(&"ask_user_question"));
        assert!(all_names.contains(&"fetch_conversation"));
        assert!(all_names.contains(&"start_agent"));
        assert!(all_names.contains(&"send_message_to_agent"));
        assert!(all_names.contains(&"distill_web_page"));
        assert!(all_names.contains(&"render_web_page"));
        assert!(all_names.contains(&"list_indexed_repositories"));
        assert!(all_names.contains(&"find_related_code"));
        assert!(all_names.contains(&"get_symbol_context"));
        assert!(all_names.contains(&"analyze_code_impact"));
        assert!(all_names.contains(&"detect_change_impact"));
    }

    #[test]
    fn markdown_tool_call_detector_accepts_advertised_local_tool_names() {
        let all_tools = local_openai_tools(LocalToolCapabilities {
            computer_use: true,
            read_skill: true,
            ask_user_question: true,
            fetch_conversation: true,
            orchestration: true,
            orchestration_v2: true,
            wsky_distill: true,
            wsky_render: true,
            gitnexus_wrappers: true,
        });

        for name in tool_names(&all_tools) {
            assert!(
                is_supported_local_tool_name(name),
                "Markdown fenced tool-call fallback rejected advertised local tool `{name}`"
            );
        }
    }

    #[test]
    fn local_tool_capabilities_from_params_keep_tools_provider_neutral_and_gated() {
        let _computer_use = FeatureFlag::AgentModeComputerUse.override_enabled(true);
        let mut params = request_params("local:test-model");
        params.computer_use_enabled = true;
        params.orchestration_enabled = true;
        params.mcp_context = Some(crate::ai::agent::MCPContext {
            #[allow(deprecated)]
            resources: Vec::new(),
            #[allow(deprecated)]
            tools: Vec::new(),
            servers: vec![crate::ai::agent::MCPServer {
                id: "gitnexus-server".to_string(),
                name: "gitnexus".to_string(),
                description: "Repository graph".to_string(),
                resources: Vec::new(),
                tools: Vec::new(),
            }],
        });

        let capabilities = LocalToolCapabilities::from_params(&params);
        assert!(capabilities.computer_use);
        assert!(capabilities.orchestration);
        assert!(capabilities.gitnexus_wrappers);

        let tools = local_openai_tools(capabilities);
        let names = tool_names(&tools);

        assert!(names.contains(&"read_mcp_resource"));
        assert!(names.contains(&"call_mcp_tool"));
        assert!(names.contains(&"request_computer_use"));
        assert!(names.contains(&"use_computer"));
        assert!(names.contains(&"start_agent"));
        assert!(names.contains(&"send_message_to_agent"));
        assert!(names.contains(&"find_related_code"));
    }

    #[test]
    fn openai_mcp_tool_call_converts_json_args() {
        let tool_call = convert_openai_tool_call(OpenAIResponseToolCall {
            id: Some("call-2".to_string()),
            function: OpenAIResponseFunction {
                name: "call_mcp_tool".to_string(),
                arguments: r#"{"name":"lookup","server_id":"docs","args":{"query":"local ai"}}"#
                    .to_string(),
            },
        })
        .expect("tool call");

        let Some(api::message::tool_call::Tool::CallMcpTool(command)) = tool_call.tool else {
            panic!("expected CallMcpTool");
        };
        assert_eq!(command.name, "lookup");
        assert_eq!(command.server_id, "docs");
        assert!(command.args.expect("args").fields.contains_key("query"));
    }

    #[test]
    fn openai_gitnexus_wrapper_maps_to_mcp_tool_call() {
        let tool_call = convert_openai_tool_call(OpenAIResponseToolCall {
            id: Some("call-gitnexus".to_string()),
            function: OpenAIResponseFunction {
                name: "find_related_code".to_string(),
                arguments:
                    r#"{"server_id":"gitnexus-server","query":"auth flow","repo":"warp","limit":5}"#
                        .to_string(),
            },
        })
        .expect("tool call");

        let Some(api::message::tool_call::Tool::CallMcpTool(command)) = tool_call.tool else {
            panic!("expected CallMcpTool");
        };
        assert_eq!(command.name, "query");
        assert_eq!(command.server_id, "gitnexus-server");
        let args = command.args.expect("args");
        assert!(args.fields.contains_key("query"));
        assert!(args.fields.contains_key("repo"));
        assert!(args.fields.contains_key("limit"));
        assert!(!args.fields.contains_key("server_id"));
    }

    #[test]
    fn chat_messages_include_warp_context_and_attachments() {
        let mut params = request_params("local:test-model");
        params.input = vec![AIAgentInput::UserQuery {
            query: "what file am I in?".to_string(),
            context: Arc::from([
                AIAgentContext::Directory {
                    pwd: Some("C:\\repo".to_string()),
                    home_dir: Some("C:\\Users\\Example".to_string()),
                    are_file_symbols_indexed: true,
                },
                AIAgentContext::SelectedText("selected terminal output".to_string()),
            ]),
            static_query_type: None,
            referenced_attachments: [(
                "note".to_string(),
                AIAgentAttachment::PlainText("attached note".to_string()),
            )]
            .into_iter()
            .collect(),
            user_query_mode: crate::ai::agent::UserQueryMode::Normal,
            running_command: None,
            intended_agent: None,
        }];

        let messages = build_chat_messages(&params).expect("messages");
        let combined = messages
            .iter()
            .map(|message| message.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");

        assert!(combined.contains("Directory: pwd=C:\\repo"));
        assert!(combined.contains("selected terminal output"));
        assert!(combined.contains("attached note"));
        assert!(combined.contains("what file am I in?"));
    }

    #[test]
    fn local_context_is_truncated_before_sending_to_model() {
        let long_text = "x".repeat(MAX_LOCAL_CONTEXT_ITEM_CHARS + 100);
        let mut params = request_params("local:test-model");
        params.input = vec![AIAgentInput::UserQuery {
            query: "summarize".to_string(),
            context: Arc::from([AIAgentContext::SelectedText(long_text)]),
            static_query_type: None,
            referenced_attachments: Default::default(),
            user_query_mode: crate::ai::agent::UserQueryMode::Normal,
            running_command: None,
            intended_agent: None,
        }];

        let messages = build_chat_messages(&params).expect("messages");
        assert!(messages
            .iter()
            .any(|message| { message.content.contains("[truncated for local AI context]") }));
    }

    #[test]
    fn agent_system_template_appends_required_contract() {
        let mut params = request_params("local:test-model");
        params.agent_system_prompt_template =
            Some("Use profile {{profile_name}} on {{selected_model}}.".to_string());
        params.active_profile_name = "Local".to_string();

        let prompt = build_agent_system_prompt(&params);

        assert!(prompt.starts_with("Use profile Local on local:test-model."));
        assert!(prompt.contains("Required Loom agent contract:"));
        assert!(prompt.contains("use the provided Loom tools"));
    }

    #[test]
    fn invalid_agent_system_template_falls_back_to_builtin_contract() {
        let mut params = request_params("local:test-model");
        params.agent_system_prompt_template = Some("Leak {{api_key}}.".to_string());

        assert_eq!(
            build_agent_system_prompt(&params),
            LOCAL_AGENT_SYSTEM_PROMPT
        );
    }

    fn request_params(model: &str) -> RequestParams {
        RequestParams {
            input: vec![AIAgentInput::UserQuery {
                query: "hello".to_string(),
                context: Arc::from([]),
                static_query_type: None,
                referenced_attachments: Default::default(),
                user_query_mode: crate::ai::agent::UserQueryMode::Normal,
                running_command: None,
                intended_agent: None,
            }],
            conversation_token: None,
            forked_from_conversation_token: None,
            ambient_agent_task_id: None,
            tasks: vec![api::Task {
                id: "task".to_string(),
                ..Default::default()
            }],
            existing_suggestions: None,
            metadata: None,
            session_context: crate::ai::blocklist::SessionContext::new_for_test(),
            model: model.into(),
            coding_model: model.into(),
            cli_agent_model: model.into(),
            computer_use_model: model.into(),
            is_memory_enabled: false,
            warp_drive_context_enabled: false,
            mcp_context: None,
            planning_enabled: false,
            should_redact_secrets: false,
            api_keys: None,
            allow_use_of_warp_credits_with_byok: false,
            autonomy_level: api::AutonomyLevel::Supervised,
            isolation_level: api::IsolationLevel::None,
            web_search_enabled: false,
            computer_use_enabled: false,
            ask_user_question_enabled: false,
            research_agent_enabled: false,
            orchestration_enabled: false,
            supported_tools_override: None,
            parent_agent_id: None,
            agent_name: None,
            local_ai_endpoint: String::new(),
            local_ai_api_key: None,
            local_ai_ollama_endpoint: String::new(),
            local_ai_ollama_api_key: None,
            local_ai_llama_cpp_endpoint: String::new(),
            local_ai_hermes_agent_endpoint: String::new(),
            local_ai_hermes_agent_api_key: None,
            agent_system_prompt_template: None,
            active_profile_name: "Default".to_string(),
            provider_templates: Vec::new(),
            native_provider_api_keys: ai::api_keys::ApiKeys::default(),
        }
    }

    fn run_shell_tool_call() -> api::message::ToolCall {
        api::message::ToolCall {
            tool_call_id: "call-1".to_string(),
            tool: Some(api::message::tool_call::Tool::RunShellCommand(
                api::message::tool_call::RunShellCommand {
                    command: "git status --short".to_string(),
                    is_read_only: true,
                    uses_pager: false,
                    citations: Vec::new(),
                    is_risky: false,
                    risk_category: api::RiskCategory::ReadOnly as i32,
                    wait_until_complete_value: None,
                },
            )),
        }
    }

    fn tool_names(tools: &[OpenAITool]) -> Vec<&'static str> {
        tools.iter().map(|tool| tool.function.name).collect()
    }

    fn spawn_default_model_retry_server() -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind test listener");
        let base_url = format!("http://{}", listener.local_addr().expect("local addr"));
        let captured_requests = Arc::new(Mutex::new(Vec::new()));
        let captured_requests_clone = Arc::clone(&captured_requests);

        std::thread::spawn(move || {
            let responses = [
                (
                    404,
                    r#"{"error":{"message":"model 'qwen2.5-coder:7b' not found","type":"not_found_error"}}"#,
                ),
                (200, r#"{"data":[{"id":"phi4-mini:latest"}]}"#),
                (
                    200,
                    r#"{"choices":[{"message":{"content":"hello from phi"}}]}"#,
                ),
            ];

            for (status, body) in responses {
                let (mut stream, _) = listener.accept().expect("accept request");
                let request = read_http_request(&mut stream);
                captured_requests_clone
                    .lock()
                    .expect("captured requests lock")
                    .push(request);

                let status_text = if status == 200 { "OK" } else { "Not Found" };
                let response = format!(
                    "HTTP/1.1 {status} {status_text}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream
                    .write_all(response.as_bytes())
                    .expect("write response");
            }
        });

        (base_url, captured_requests)
    }

    fn read_http_request(stream: &mut std::net::TcpStream) -> String {
        let mut bytes = Vec::new();
        let mut buffer = [0; 1024];
        let mut content_length = None;
        loop {
            let bytes_read = stream.read(&mut buffer).expect("read request");
            if bytes_read == 0 {
                break;
            }
            bytes.extend_from_slice(&buffer[..bytes_read]);

            if content_length.is_none() {
                if let Some(header_end) = find_header_end(&bytes) {
                    let headers = String::from_utf8_lossy(&bytes[..header_end]);
                    content_length = headers.lines().find_map(|line| {
                        line.strip_prefix("content-length:")
                            .or_else(|| line.strip_prefix("Content-Length:"))
                            .and_then(|value| value.trim().parse::<usize>().ok())
                    });
                }
            }

            if let Some(header_end) = find_header_end(&bytes) {
                let body_start = header_end + 4;
                let expected_len = body_start + content_length.unwrap_or(0);
                if bytes.len() >= expected_len {
                    break;
                }
            }
        }

        String::from_utf8_lossy(&bytes).to_string()
    }

    fn find_header_end(bytes: &[u8]) -> Option<usize> {
        bytes.windows(4).position(|window| window == b"\r\n\r\n")
    }
}
