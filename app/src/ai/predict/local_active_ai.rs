use ::ai::api_keys::ApiKeyManager;
use anyhow::{anyhow, Context as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use settings::Setting;
use std::time::Duration;
use warpui::{AppContext, SingletonEntity};

use crate::{
    ai::{
        agent::api::subprocess_llm::{self, SubprocessHelperConfig},
        generate_block_title::api::{GenerateBlockTitleRequest, GenerateBlockTitleResponse},
        generate_code_review_content::api::{
            GenerateCodeReviewContentRequest, GenerateCodeReviewContentResponse, OutputType,
        },
        llms::LLMPreferences,
        local_model_discovery::normalize_openai_compatible_base_url,
        native_provider_router::{self, NativeProviderMessage, NativeProviderPrepareError},
        predict::generate_ai_input_suggestions::{
            GenerateAIInputSuggestionsRequest, GenerateAIInputSuggestionsResponseV2,
        },
        predict::generate_am_query_suggestions::{
            GenerateAMQuerySuggestionsRequest, GenerateAMQuerySuggestionsResponse, SimpleQuery,
            Suggestion,
        },
        predict::predict_am_queries::{PredictAMQueriesRequest, PredictAMQueriesResponse},
        prompt_templates::{self, PromptTemplateContext, PromptTemplateRender, PromptTemplateSlot},
        provider_templates::{self, ProviderTemplate},
    },
    ai_assistant::{
        execution_context::WarpAiExecutionContext, AIGeneratedCommand,
        GenerateCommandsFromNaturalLanguageError,
    },
    drive::workflows::ai_assist::{
        GeneratedArgument, GeneratedCommandMetadata, GeneratedCommandMetadataError,
    },
    server::server_api::AIApiError,
    settings::AISettings,
};
use uuid::Uuid;

const LOCAL_AI_ENABLED_ENV: &str = "LOOM_LOCAL_AI_ENABLED";
const LOCAL_AI_BASE_URL_ENV: &str = "LOOM_LOCAL_AI_BASE_URL";
const LOCAL_AI_MODEL_ENV: &str = "LOOM_LOCAL_AI_MODEL";
const LOCAL_AI_API_KEY_ENV: &str = "LOOM_LOCAL_AI_API_KEY";
const LEGACY_LOCAL_AI_ENABLED_ENV: &str = "WARP_LOCAL_AI_ENABLED";
const LEGACY_LOCAL_AI_BASE_URL_ENV: &str = "WARP_LOCAL_AI_BASE_URL";
const LEGACY_LOCAL_AI_MODEL_ENV: &str = "WARP_LOCAL_AI_MODEL";
const LEGACY_LOCAL_AI_API_KEY_ENV: &str = "WARP_LOCAL_AI_API_KEY";

const DEFAULT_OLLAMA_BASE_URL: &str = "http://localhost:11434/v1";
const DEFAULT_LLAMA_CPP_BASE_URL: &str = "http://localhost:8080/v1";
const DEFAULT_HERMES_AGENT_BASE_URL: &str = "http://localhost:8642/v1";
const DEFAULT_OLLAMA_MODEL: &str = "qwen2.5-coder:7b";
const LOCAL_ACTIVE_AI_CHAT_TIMEOUT: Duration = Duration::from_secs(120);

fn local_active_ai_chat_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(LOCAL_ACTIVE_AI_CHAT_TIMEOUT)
        .build()
        .expect("local active AI chat client should be constructible")
}

fn env_var(name: &str, legacy_name: &str) -> Result<String, std::env::VarError> {
    std::env::var(name).or_else(|_| std::env::var(legacy_name))
}

#[derive(Clone, Debug)]
pub struct LocalActiveAIConfig {
    backend: ActiveAIBackend,
    prompt_template: Option<String>,
    profile_name: String,
    role: LocalActiveAIRole,
}

#[derive(Clone, Debug)]
enum ActiveAIBackend {
    LocalOpenAICompatible {
        base_url: String,
        model: String,
        api_key: Option<String>,
    },
    NativeByok {
        template: ProviderTemplate,
        api_keys: Box<ai::api_keys::ApiKeys>,
    },
    SubprocessHelper {
        config: SubprocessHelperConfig,
    },
}

impl ActiveAIBackend {
    fn selected_model(&self) -> &str {
        match self {
            Self::LocalOpenAICompatible { model, .. } => model,
            Self::NativeByok { template, .. } => &template.model_id,
            Self::SubprocessHelper { config } => config.selected_model(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalActiveAIRole {
    ActiveAI,
    NextCommand,
}

impl LocalActiveAIConfig {
    pub fn from_app(app: &AppContext) -> Option<Self> {
        Self::from_app_for_role(app, LocalActiveAIRole::ActiveAI)
    }

    pub fn from_app_for_role(app: &AppContext, role: LocalActiveAIRole) -> Option<Self> {
        let llm_preferences = LLMPreferences::as_ref(app);
        let active_model_id = match role {
            LocalActiveAIRole::ActiveAI => llm_preferences.get_active_ai_model(app, None),
            LocalActiveAIRole::NextCommand => {
                llm_preferences.get_active_next_command_model(app, None)
            }
        }
        .id
        .as_str()
        .to_string();
        if let Some(config) = SubprocessHelperConfig::from_model_id(&active_model_id) {
            return Some(Self {
                backend: ActiveAIBackend::SubprocessHelper { config },
                prompt_template: None,
                profile_name: "Default".to_string(),
                role,
            });
        }

        let active_llm_id: crate::ai::llms::LLMId = active_model_id.clone().into();
        if let Some(template_id) =
            crate::ai::llms::provider_template_id_from_model_id(&active_llm_id)
        {
            let template = provider_templates::load_provider_templates(app)
                .into_iter()
                .find(|template| template.id == template_id)?;
            return Some(Self {
                backend: ActiveAIBackend::NativeByok {
                    template,
                    api_keys: Box::new(ai::api_keys::ApiKeyManager::as_ref(app).keys().clone()),
                },
                prompt_template: None,
                profile_name: "Default".to_string(),
                role,
            });
        }

        let prefixed = LocalModelSelection::from_model_id(&active_model_id);
        let settings = AISettings::as_ref(app);
        let settings_enabled = *settings.local_ai_enabled.value();
        let env_enabled = env_var(LOCAL_AI_ENABLED_ENV, LEGACY_LOCAL_AI_ENABLED_ENV)
            .ok()
            .is_some_and(|value| matches!(value.as_str(), "1" | "true" | "TRUE" | "yes" | "on"));

        if !settings_enabled && !env_enabled && prefixed.is_none() {
            return None;
        }

        let default_base_url = prefixed
            .as_ref()
            .map(|selection| selection.default_base_url)
            .unwrap_or(DEFAULT_OLLAMA_BASE_URL);
        let selected_provider = prefixed
            .as_ref()
            .map(|selection| selection.provider)
            .unwrap_or_else(|| {
                if non_empty_endpoint(settings.local_ai_endpoint.value()).is_some() {
                    LocalProvider::Generic
                } else {
                    LocalProvider::Ollama
                }
            });
        let settings_base_url = prefixed
            .as_ref()
            .and_then(|selection| match selection.provider {
                LocalProvider::Generic => non_empty_endpoint(settings.local_ai_endpoint.value()),
                LocalProvider::Ollama => {
                    non_empty_endpoint(settings.local_ai_ollama_endpoint.value())
                        .or_else(|| non_empty_endpoint(settings.local_ai_endpoint.value()))
                }
                LocalProvider::LlamaCpp => {
                    non_empty_endpoint(settings.local_ai_llama_cpp_endpoint.value())
                        .or_else(|| non_empty_endpoint(settings.local_ai_endpoint.value()))
                }
                LocalProvider::HermesAgent => {
                    non_empty_endpoint(settings.local_ai_hermes_agent_endpoint.value())
                }
            })
            .or_else(|| settings_enabled.then(|| settings.local_ai_endpoint.value().clone()));
        let base_url = env_var(LOCAL_AI_BASE_URL_ENV, LEGACY_LOCAL_AI_BASE_URL_ENV)
            .ok()
            .or(settings_base_url)
            .unwrap_or_else(|| default_base_url.to_string());
        let base_url = normalize_openai_compatible_base_url(&base_url, default_base_url);

        let api_key = env_var(LOCAL_AI_API_KEY_ENV, LEGACY_LOCAL_AI_API_KEY_ENV)
            .ok()
            .or_else(|| {
                if matches!(selected_provider, LocalProvider::Generic) {
                    let key = settings.local_ai_api_key.value().clone();
                    (!key.trim().is_empty()).then_some(key)
                } else if matches!(selected_provider, LocalProvider::Ollama)
                    && settings.are_api_keys_enabled()
                {
                    ApiKeyManager::as_ref(app)
                        .keys()
                        .ollama
                        .clone()
                        .filter(|key| !key.trim().is_empty())
                } else if matches!(selected_provider, LocalProvider::HermesAgent) {
                    let key = settings.local_ai_hermes_agent_api_key.value().clone();
                    (!key.trim().is_empty()).then_some(key)
                } else {
                    None
                }
            });

        let model = prefixed
            .map(|selection| selection.model)
            .or_else(|| env_var(LOCAL_AI_MODEL_ENV, LEGACY_LOCAL_AI_MODEL_ENV).ok())
            .unwrap_or_else(|| DEFAULT_OLLAMA_MODEL.to_string());

        Some(Self {
            backend: ActiveAIBackend::LocalOpenAICompatible {
                base_url,
                model,
                api_key,
            },
            prompt_template: None,
            profile_name: "Default".to_string(),
            role,
        })
    }

    pub fn from_app_with_prompt_template(app: &mut AppContext) -> Option<Self> {
        Self::from_app_for_role_with_prompt_template(app, LocalActiveAIRole::ActiveAI)
    }

    pub fn from_app_for_role_with_prompt_template(
        app: &mut AppContext,
        role: LocalActiveAIRole,
    ) -> Option<Self> {
        let profile =
            crate::ai::execution_profiles::profiles::AIExecutionProfilesModel::as_ref(app)
                .active_profile(None, app);
        let profile_name = if profile.data().is_default_profile {
            "Default".to_string()
        } else {
            profile.data().name.clone()
        };
        let profile_key = prompt_templates::profile_key_for_info(&profile);
        let prompt_template = prompt_templates::load_prompt_template_store(app)
            .template_set(&profile_key)
            .and_then(|templates| {
                templates
                    .template(match role {
                        LocalActiveAIRole::ActiveAI => PromptTemplateSlot::ActiveAI,
                        LocalActiveAIRole::NextCommand => PromptTemplateSlot::NextCommand,
                    })
                    .map(str::to_string)
            });

        let mut config = Self::from_app_for_role(app, role)?;
        config.prompt_template = prompt_template;
        config.profile_name = profile_name;
        Some(config)
    }

    fn base_template_context(&self) -> PromptTemplateContext {
        PromptTemplateContext::new()
            .with_value("profile_name", self.profile_name.clone())
            .with_value("selected_model", self.backend.selected_model().to_string())
            .with_value(
                "role",
                match self.role {
                    LocalActiveAIRole::ActiveAI => "active_ai",
                    LocalActiveAIRole::NextCommand => "next_command",
                },
            )
    }

    fn render_helper_system_prompt(
        &self,
        context: PromptTemplateContext,
        built_in_prompt: String,
    ) -> String {
        match prompt_templates::render_prompt_template(
            self.prompt_template.as_deref(),
            &context,
            &built_in_prompt,
        ) {
            PromptTemplateRender::Custom { prompt } => {
                format!("{prompt}\n\nRequired response contract:\n{built_in_prompt}")
            }
            PromptTemplateRender::BuiltIn { prompt }
            | PromptTemplateRender::Fallback { prompt, .. } => prompt,
        }
    }
}

fn non_empty_endpoint(endpoint: &str) -> Option<String> {
    (!endpoint.trim().is_empty()).then(|| endpoint.to_string())
}

#[derive(Debug)]
struct LocalModelSelection {
    provider: LocalProvider,
    default_base_url: &'static str,
    model: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LocalProvider {
    Generic,
    Ollama,
    LlamaCpp,
    HermesAgent,
}

impl LocalModelSelection {
    fn from_model_id(model_id: &str) -> Option<Self> {
        model_id
            .strip_prefix("local:")
            .map(|model| (LocalProvider::Generic, DEFAULT_OLLAMA_BASE_URL, model))
            .or_else(|| {
                model_id
                    .strip_prefix("ollama:")
                    .map(|model| (LocalProvider::Ollama, DEFAULT_OLLAMA_BASE_URL, model))
            })
            .or_else(|| {
                model_id
                    .strip_prefix("llama.cpp:")
                    .map(|model| (LocalProvider::LlamaCpp, DEFAULT_LLAMA_CPP_BASE_URL, model))
            })
            .or_else(|| {
                model_id.strip_prefix("hermes-agent:").map(|model| {
                    (
                        LocalProvider::HermesAgent,
                        DEFAULT_HERMES_AGENT_BASE_URL,
                        model,
                    )
                })
            })
            .and_then(|(provider, default_base_url, model)| {
                (!model.trim().is_empty()).then(|| Self {
                    provider,
                    default_base_url,
                    model: model.to_string(),
                })
            })
    }
}

#[derive(Serialize)]
struct LocalChatRequest {
    model: String,
    messages: Vec<LocalChatMessage>,
    temperature: f32,
    max_tokens: u16,
}

#[derive(Serialize)]
struct LocalChatMessage {
    role: &'static str,
    content: String,
}

#[derive(Deserialize)]
struct LocalChatResponse {
    choices: Vec<LocalChatChoice>,
}

#[derive(Deserialize)]
struct LocalChatChoice {
    message: LocalChatResponseMessage,
}

#[derive(Deserialize)]
struct LocalChatResponseMessage {
    content: Option<String>,
}

pub async fn generate_next_command_suggestion(
    config: &LocalActiveAIConfig,
    request: &GenerateAIInputSuggestionsRequest,
) -> Result<GenerateAIInputSuggestionsResponseV2, AIApiError> {
    let system_prompt = config.render_helper_system_prompt(
        config
            .base_template_context()
            .with_optional_value("system_context", request.system_context.clone())
            .with_optional_value("prefix", request.prefix.clone()),
        next_command_system_prompt(request.prefix.as_deref()),
    );
    let content = send_local_chat(
        config,
        vec![
            LocalChatMessage {
                role: "system",
                content: system_prompt,
            },
            LocalChatMessage {
                role: "user",
                content: next_command_user_prompt(request),
            },
        ],
        96,
    )
    .await?;
    let command = parse_next_command_response(&content).with_context(|| {
        format!("Active AI next-command response was not parseable: {content:?}")
    })?;

    if let Some(prefix) = &request.prefix {
        if !command.starts_with(prefix) {
            return Err(anyhow!(
                "Active AI next-command suggestion `{command}` did not start with prefix `{prefix}`"
            )
            .into());
        }
    }

    Ok(GenerateAIInputSuggestionsResponseV2 {
        commands: vec![command.clone()],
        ai_queries: vec![],
        most_likely_action: command,
    })
}

pub async fn generate_prompt_suggestion(
    config: &LocalActiveAIConfig,
    request: &GenerateAMQuerySuggestionsRequest,
) -> Result<GenerateAMQuerySuggestionsResponse, AIApiError> {
    let system_prompt = config.render_helper_system_prompt(
        config
            .base_template_context()
            .with_optional_value("system_context", request.system_context.clone())
            .with_value("exit_code", request.exit_code.to_string()),
        prompt_suggestion_system_prompt(),
    );
    let content = send_local_chat(
        config,
        vec![
            LocalChatMessage {
                role: "system",
                content: system_prompt,
            },
            LocalChatMessage {
                role: "user",
                content: prompt_suggestion_user_prompt(request),
            },
        ],
        160,
    )
    .await?;
    let query = parse_prompt_suggestion_response(&content).with_context(|| {
        format!("Active AI prompt-suggestion response was not parseable: {content:?}")
    })?;

    Ok(GenerateAMQuerySuggestionsResponse {
        id: format!("local-prompt-{}", Uuid::new_v4()),
        suggestion: Some(Suggestion::Simple(SimpleQuery {
            query,
            should_plan_task: false,
        })),
    })
}

pub async fn generate_code_review_content(
    config: &LocalActiveAIConfig,
    request: &GenerateCodeReviewContentRequest,
) -> anyhow::Result<GenerateCodeReviewContentResponse> {
    let max_tokens = match &request.output_type {
        OutputType::CommitMessage | OutputType::PrTitle => 180,
        OutputType::PrDescription => 1200,
    };
    let output_type = match &request.output_type {
        OutputType::CommitMessage => "commit_message",
        OutputType::PrTitle => "pr_title",
        OutputType::PrDescription => "pr_description",
    };
    let system_prompt = config.render_helper_system_prompt(
        config
            .base_template_context()
            .with_value("output_type", output_type),
        code_review_content_system_prompt(&request.output_type),
    );
    let content = send_local_chat(
        config,
        vec![
            LocalChatMessage {
                role: "system",
                content: system_prompt,
            },
            LocalChatMessage {
                role: "user",
                content: code_review_content_user_prompt(request),
            },
        ],
        max_tokens,
    )
    .await
    .map_err(|error| anyhow!("{error}"))?;
    let content = parse_code_review_content_response(&content).with_context(|| {
        format!("Active AI code-review content response was not parseable: {content:?}")
    })?;

    Ok(GenerateCodeReviewContentResponse { content })
}

pub async fn generate_shared_block_title(
    config: &LocalActiveAIConfig,
    request: &GenerateBlockTitleRequest,
) -> anyhow::Result<GenerateBlockTitleResponse> {
    let system_prompt = config.render_helper_system_prompt(
        config
            .base_template_context()
            .with_value("command", request.command.clone())
            .with_value(
                "output",
                truncate_for_prompt(&request.output, 12_000, "output truncated"),
            ),
        shared_block_title_system_prompt(),
    );
    let content = send_local_chat(
        config,
        vec![
            LocalChatMessage {
                role: "system",
                content: system_prompt,
            },
            LocalChatMessage {
                role: "user",
                content: shared_block_title_user_prompt(request),
            },
        ],
        80,
    )
    .await
    .map_err(|error| anyhow!("{error}"))?;
    let title = parse_shared_block_title_response(&content).with_context(|| {
        format!("Active AI shared-block title response was not parseable: {content:?}")
    })?;

    Ok(GenerateBlockTitleResponse { title })
}

pub async fn generate_commands_from_natural_language(
    config: &LocalActiveAIConfig,
    prompt: String,
    ai_execution_context: Option<WarpAiExecutionContext>,
) -> Result<Vec<AIGeneratedCommand>, GenerateCommandsFromNaturalLanguageError> {
    let system_prompt = config.render_helper_system_prompt(
        config
            .base_template_context()
            .with_value("prompt", prompt.clone())
            .with_optional_value(
                "system_context",
                ai_execution_context
                    .as_ref()
                    .and_then(WarpAiExecutionContext::to_json_string),
            ),
        natural_language_command_system_prompt(),
    );
    let content = send_local_chat(
        config,
        vec![
            LocalChatMessage {
                role: "system",
                content: system_prompt,
            },
            LocalChatMessage {
                role: "user",
                content: natural_language_command_user_prompt(prompt, ai_execution_context),
            },
        ],
        240,
    )
    .await
    .map_err(|_| GenerateCommandsFromNaturalLanguageError::Other)?;

    parse_natural_language_command_response(&content)
        .map_err(|_| GenerateCommandsFromNaturalLanguageError::Other)
}

pub async fn generate_metadata_for_command(
    config: &LocalActiveAIConfig,
    command: String,
) -> Result<GeneratedCommandMetadata, GeneratedCommandMetadataError> {
    let system_prompt = config.render_helper_system_prompt(
        config
            .base_template_context()
            .with_value("command", command.clone()),
        command_metadata_system_prompt(),
    );
    let content = send_local_chat(
        config,
        vec![
            LocalChatMessage {
                role: "system",
                content: system_prompt,
            },
            LocalChatMessage {
                role: "user",
                content: command_metadata_user_prompt(command),
            },
        ],
        360,
    )
    .await
    .map_err(|_| GeneratedCommandMetadataError::Other)?;

    parse_command_metadata_response(&content).map_err(|_| GeneratedCommandMetadataError::Other)
}

pub async fn predict_am_query(
    config: &LocalActiveAIConfig,
    request: &PredictAMQueriesRequest,
) -> Result<PredictAMQueriesResponse, AIApiError> {
    let system_prompt = config.render_helper_system_prompt(
        config
            .base_template_context()
            .with_optional_value("system_context", request.system_context.clone())
            .with_value("partial_query", request.partial_query.clone()),
        am_query_prediction_system_prompt(),
    );
    let content = send_local_chat(
        config,
        vec![
            LocalChatMessage {
                role: "system",
                content: system_prompt,
            },
            LocalChatMessage {
                role: "user",
                content: am_query_prediction_user_prompt(request),
            },
        ],
        160,
    )
    .await?;
    let suggestion = parse_am_query_prediction_response(&content, &request.partial_query)
        .with_context(|| format!("Active AI AM-query prediction was not parseable: {content:?}"))?;

    Ok(PredictAMQueriesResponse { suggestion })
}

async fn send_local_chat(
    config: &LocalActiveAIConfig,
    messages: Vec<LocalChatMessage>,
    max_tokens: u16,
) -> Result<String, AIApiError> {
    match &config.backend {
        ActiveAIBackend::LocalOpenAICompatible {
            base_url,
            model,
            api_key,
        } => {
            send_openai_compatible_chat(base_url, model, api_key.as_deref(), messages, max_tokens)
                .await
        }
        ActiveAIBackend::NativeByok { template, api_keys } => {
            send_native_byok_chat(template, api_keys, messages, max_tokens).await
        }
        ActiveAIBackend::SubprocessHelper { config } => {
            let prompt = messages_to_text_only_helper_prompt(messages, max_tokens);
            subprocess_llm::invoke_text_only_helper(config, &prompt)
                .await
                .map_err(|error| {
                    anyhow!("CLI Active AI helper failed before cloud fallback: {error:?}").into()
                })
        }
    }
}

fn messages_to_text_only_helper_prompt(messages: Vec<LocalChatMessage>, max_tokens: u16) -> String {
    let mut prompt = format!(
        "You are answering a short Loom helper request. Reply with only the requested result. \
Do not inspect files, run shell commands, use tools, edit files, or include markdown unless the \
response contract explicitly asks for it. Keep the answer under roughly {max_tokens} tokens.\n"
    );
    for message in messages {
        prompt.push_str("\n[");
        prompt.push_str(message.role);
        prompt.push_str("]\n");
        prompt.push_str(&message.content);
        prompt.push('\n');
    }
    prompt
}

async fn send_openai_compatible_chat(
    base_url: &str,
    model: &str,
    api_key: Option<&str>,
    messages: Vec<LocalChatMessage>,
    max_tokens: u16,
) -> Result<String, AIApiError> {
    let client = local_active_ai_chat_client();
    let mut req = client.post(format!(
        "{}/chat/completions",
        base_url.trim_end_matches('/')
    ));
    if let Some(api_key) = api_key {
        req = req.bearer_auth(api_key);
    }

    let response = req
        .json(&LocalChatRequest {
            model: model.to_string(),
            messages,
            temperature: 0.0,
            max_tokens,
        })
        .send()
        .await?
        .error_for_status()?
        .json::<LocalChatResponse>()
        .await?;

    response
        .choices
        .into_iter()
        .find_map(|choice| choice.message.content)
        .ok_or_else(|| anyhow!("local active-AI response did not include content").into())
}

async fn send_native_byok_chat(
    template: &ProviderTemplate,
    api_keys: &ai::api_keys::ApiKeys,
    messages: Vec<LocalChatMessage>,
    max_tokens: u16,
) -> Result<String, AIApiError> {
    let native_messages = messages
        .into_iter()
        .map(|message| match message.role {
            "system" => NativeProviderMessage::system(message.content),
            "assistant" => NativeProviderMessage::assistant(message.content),
            _ => NativeProviderMessage::user(message.content),
        })
        .collect::<Vec<_>>();
    let prepared = native_provider_router::prepare_native_provider_http_request_with_tools(
        template,
        api_keys,
        &native_messages,
        u32::from(max_tokens),
        &[],
    )
    .map_err(native_byok_prepare_error)?;
    let client = native_provider_router::native_provider_http_client();
    let body = native_provider_router::execute_native_provider_http_json(&client, &prepared)
        .await
        .map_err(|error| {
            anyhow!("BYOK Active AI provider request failed before cloud fallback: {error:?}")
        })?;

    native_provider_router::parse_native_provider_response_text(&prepared.plan, &body)
        .map_err(|error| {
            anyhow!("BYOK Active AI provider response did not include text: {error:?}")
        })
        .map_err(Into::into)
}

fn native_byok_prepare_error(error: NativeProviderPrepareError) -> AIApiError {
    match error {
        NativeProviderPrepareError::Plan(error) => anyhow!(
            "BYOK Active AI provider template is not ready before cloud fallback: {error:?}"
        )
        .into(),
        NativeProviderPrepareError::MissingApiKey => {
            anyhow!("BYOK Active AI provider is missing an API key in Loom settings").into()
        }
    }
}

fn next_command_system_prompt(prefix: Option<&str>) -> String {
    let prefix_rule = prefix
        .map(|prefix| format!(" The command must start exactly with `{prefix}`."))
        .unwrap_or_default();
    format!(
        "You predict the next shell command for a terminal session. Reply with JSON only: \
         {{\"command\":\"...\"}}. Return one executable shell command, no markdown, no prose.{prefix_rule}"
    )
}

fn next_command_user_prompt(request: &GenerateAIInputSuggestionsRequest) -> String {
    json!({
        "system_context": request.system_context,
        "recent_terminal_blocks": request.context_messages,
        "history_context": request.history_context,
        "prefix": request.prefix,
        "previous_result": request.previous_result,
        "block_context": request.block_context,
    })
    .to_string()
}

fn prompt_suggestion_system_prompt() -> String {
    "You suggest one concise follow-up prompt the user could ask an AI terminal agent after a shell command completes. Reply with JSON only: {\"query\":\"...\"}. The query should be useful, specific, and phrased as an instruction to the agent. Do not include markdown or prose.".to_string()
}

fn prompt_suggestion_user_prompt(request: &GenerateAMQuerySuggestionsRequest) -> String {
    json!({
        "system_context": request.system_context,
        "recent_terminal_blocks": request.context_messages,
        "exit_code": request.exit_code,
    })
    .to_string()
}

fn code_review_content_system_prompt(output_type: &OutputType) -> String {
    match output_type {
        OutputType::CommitMessage => {
            "You write high-quality git commit messages from diffs. Reply with JSON only: {\"content\":\"...\"}. Use a concise imperative subject line. Add a short body only when the diff needs context. Do not include markdown fences.".to_string()
        }
        OutputType::PrTitle => {
            "You write pull request titles from git diffs and commit history. Reply with JSON only: {\"content\":\"...\"}. Return one concise title, no markdown, no quotes around the title outside JSON.".to_string()
        }
        OutputType::PrDescription => {
            "You write pull request descriptions from git diffs and commit history. Reply with JSON only: {\"content\":\"...\"}. Include a brief summary and useful testing notes when they can be inferred. Do not invent test results.".to_string()
        }
    }
}

fn code_review_content_user_prompt(request: &GenerateCodeReviewContentRequest) -> String {
    json!({
        "branch_name": request.branch_name,
        "commit_messages": request.commit_messages,
        "diff": truncate_for_prompt(&request.diff, 60_000, "diff truncated"),
    })
    .to_string()
}

fn shared_block_title_system_prompt() -> String {
    "You write concise titles for shared terminal blocks. Reply with JSON only: {\"title\":\"...\"}. Use at most 8 words, capture the command outcome when possible, and do not include markdown, quotes outside JSON, or trailing punctuation.".to_string()
}

fn shared_block_title_user_prompt(request: &GenerateBlockTitleRequest) -> String {
    json!({
        "command": request.command,
        "output": truncate_for_prompt(&request.output, 12_000, "output truncated"),
    })
    .to_string()
}

fn natural_language_command_system_prompt() -> String {
    "You translate natural language into likely shell commands for the current terminal. Reply with JSON only: {\"commands\":[{\"command\":\"...\",\"description\":\"...\"}]}. Return one to three safe, executable commands. Do not include markdown, prose, or destructive commands unless the user explicitly asked for them.".to_string()
}

fn natural_language_command_user_prompt(
    prompt: String,
    ai_execution_context: Option<WarpAiExecutionContext>,
) -> String {
    json!({
        "prompt": prompt,
        "execution_context": ai_execution_context,
    })
    .to_string()
}

fn command_metadata_system_prompt() -> String {
    "You generate workflow metadata for a shell command. Reply with JSON only: {\"command\":\"parameterized command\",\"title\":\"short workflow title\",\"description\":\"one sentence\",\"arguments\":[{\"name\":\"arg_name\",\"description\":\"what it controls\",\"default_value\":\"example\"}]}. Keep the command executable and preserve literal commands when no arguments are needed. Do not include markdown or prose.".to_string()
}

fn command_metadata_user_prompt(command: String) -> String {
    json!({
        "command": command,
    })
    .to_string()
}

fn am_query_prediction_system_prompt() -> String {
    "You complete an AI terminal-agent prompt the user is typing after a shell command. Reply with JSON only: {\"suggestion\":\"...\"}. Return only the ghost-text suffix to append after partial_query, not the full prompt. The suffix should be concise, natural, and directly useful. Do not include markdown or prose.".to_string()
}

fn am_query_prediction_user_prompt(request: &PredictAMQueriesRequest) -> String {
    json!({
        "system_context": request.system_context,
        "recent_terminal_blocks": request.context_messages,
        "partial_query": request.partial_query,
    })
    .to_string()
}

fn parse_next_command_response(content: &str) -> anyhow::Result<String> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("empty response"));
    }

    let without_fence = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .unwrap_or(trimmed)
        .trim()
        .trim_end_matches("```")
        .trim();

    if let Ok(value) = serde_json::from_str::<Value>(without_fence) {
        if let Some(command) = value.get("command").and_then(Value::as_str) {
            return sanitize_command(command);
        }
        if let Some(command) = value.get("most_likely_action").and_then(Value::as_str) {
            return sanitize_command(command);
        }
        if let Some(command) = value
            .get("commands")
            .and_then(Value::as_array)
            .and_then(|commands| commands.first())
            .and_then(Value::as_str)
        {
            return sanitize_command(command);
        }
    }

    sanitize_command(without_fence.lines().next().unwrap_or_default())
}

fn parse_prompt_suggestion_response(content: &str) -> anyhow::Result<String> {
    let trimmed = strip_optional_json_fence(content);
    if trimmed.is_empty() {
        return Err(anyhow!("empty response"));
    }

    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        if let Some(query) = value.get("query").and_then(Value::as_str) {
            return sanitize_query(query);
        }
        if let Some(query) = value
            .get("suggestion")
            .and_then(|suggestion| suggestion.get("query"))
            .and_then(Value::as_str)
        {
            return sanitize_query(query);
        }
    }

    sanitize_query(trimmed.lines().next().unwrap_or_default())
}

fn parse_code_review_content_response(content: &str) -> anyhow::Result<String> {
    let trimmed = strip_optional_json_fence(content);
    if trimmed.is_empty() {
        return Err(anyhow!("empty response"));
    }

    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        if let Some(content) = value.as_str() {
            return sanitize_content(content);
        }
        for key in ["content", "message", "title", "description", "body"] {
            if let Some(content) = value.get(key).and_then(Value::as_str) {
                return sanitize_content(content);
            }
        }
    }

    sanitize_content(trimmed)
}

fn parse_shared_block_title_response(content: &str) -> anyhow::Result<String> {
    let trimmed = strip_optional_json_fence(content);
    if trimmed.is_empty() {
        return Err(anyhow!("empty response"));
    }

    let raw_title = if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        value
            .get("title")
            .or_else(|| value.get("name"))
            .and_then(Value::as_str)
            .unwrap_or(trimmed)
            .to_string()
    } else {
        trimmed.lines().next().unwrap_or_default().to_string()
    };

    sanitize_shared_block_title(&raw_title)
}

fn parse_natural_language_command_response(
    content: &str,
) -> anyhow::Result<Vec<AIGeneratedCommand>> {
    let trimmed = strip_optional_json_fence(content);
    if trimmed.is_empty() {
        return Err(anyhow!("empty response"));
    }

    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        if let Some(commands) = value.get("commands").and_then(Value::as_array) {
            let commands = commands
                .iter()
                .filter_map(|command| {
                    let shell_command = command.get("command").and_then(Value::as_str)?;
                    let description = command
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or(shell_command);
                    Some((shell_command, description))
                })
                .filter_map(|(shell_command, description)| {
                    sanitize_command(shell_command).ok().map(|shell_command| {
                        AIGeneratedCommand::new(
                            shell_command,
                            sanitize_content(description)
                                .unwrap_or_else(|_| "AI generated command".to_string()),
                        )
                    })
                })
                .collect::<Vec<_>>();
            if !commands.is_empty() {
                return Ok(commands);
            }
        }

        if let Some(shell_command) = value.get("command").and_then(Value::as_str) {
            return Ok(vec![AIGeneratedCommand::new(
                sanitize_command(shell_command)?,
                value
                    .get("description")
                    .and_then(Value::as_str)
                    .and_then(|description| sanitize_content(description).ok())
                    .unwrap_or_else(|| "AI generated command".to_string()),
            )]);
        }
    }

    Ok(vec![AIGeneratedCommand::new(
        sanitize_command(trimmed.lines().next().unwrap_or_default())?,
        "AI generated command".to_string(),
    )])
}

fn parse_command_metadata_response(content: &str) -> anyhow::Result<GeneratedCommandMetadata> {
    let trimmed = strip_optional_json_fence(content);
    if trimmed.is_empty() {
        return Err(anyhow!("empty response"));
    }

    let value = serde_json::from_str::<Value>(trimmed)
        .with_context(|| "command metadata response was not JSON")?;
    let command = value
        .get("command")
        .or_else(|| value.get("parameterized_command"))
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("missing command"))?;
    let title = value
        .get("title")
        .or_else(|| value.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("Generated workflow");
    let description = value
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("AI generated workflow metadata");
    let arguments = value
        .get("arguments")
        .or_else(|| value.get("parameters"))
        .and_then(Value::as_array)
        .map(|arguments| {
            arguments
                .iter()
                .filter_map(|argument| {
                    let name = argument
                        .get("name")
                        .or_else(|| argument.get("id"))
                        .and_then(Value::as_str)?
                        .trim();
                    if name.is_empty() {
                        return None;
                    }
                    Some(GeneratedArgument {
                        name: name.to_string(),
                        description: argument
                            .get("description")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .trim()
                            .to_string(),
                        default_value: argument
                            .get("default_value")
                            .or_else(|| argument.get("value"))
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .trim()
                            .to_string(),
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    Ok(GeneratedCommandMetadata {
        command: sanitize_command(command)?,
        title: sanitize_content(title)?,
        description: sanitize_content(description)?,
        arguments,
    })
}

fn parse_am_query_prediction_response(
    content: &str,
    partial_query: &str,
) -> anyhow::Result<String> {
    let trimmed = strip_optional_json_fence(content);
    if trimmed.is_empty() {
        return Err(anyhow!("empty response"));
    }

    let raw_suggestion = if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        value
            .get("suggestion")
            .or_else(|| value.get("completion"))
            .or_else(|| value.get("query"))
            .and_then(Value::as_str)
            .unwrap_or(trimmed)
            .to_string()
    } else {
        trimmed.lines().next().unwrap_or_default().to_string()
    };

    sanitize_am_query_prediction(&raw_suggestion, partial_query)
}

fn strip_optional_json_fence(content: &str) -> &str {
    let trimmed = content.trim();
    trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .unwrap_or(trimmed)
        .trim()
        .trim_end_matches("```")
        .trim()
}

fn sanitize_command(command: &str) -> anyhow::Result<String> {
    let command = command.trim().trim_start_matches('$').trim();
    if command.is_empty() || command.starts_with('{') {
        return Err(anyhow!("invalid command"));
    }
    Ok(command.to_string())
}

fn sanitize_query(query: &str) -> anyhow::Result<String> {
    let query = query.trim();
    if query.is_empty() || query.starts_with('{') {
        return Err(anyhow!("invalid query"));
    }
    Ok(query.to_string())
}

fn sanitize_content(content: &str) -> anyhow::Result<String> {
    let content = content.trim();
    if content.is_empty() || content.starts_with('{') {
        return Err(anyhow!("invalid content"));
    }
    Ok(content.to_string())
}

fn sanitize_shared_block_title(title: &str) -> anyhow::Result<String> {
    let title = title
        .trim()
        .trim_matches('"')
        .trim()
        .trim_end_matches(['.', '!', ':'])
        .trim();
    if title.is_empty() || title.starts_with('{') {
        return Err(anyhow!("invalid shared-block title"));
    }
    Ok(title.to_string())
}

fn sanitize_am_query_prediction(suggestion: &str, partial_query: &str) -> anyhow::Result<String> {
    let suggestion = suggestion.trim();
    if suggestion.is_empty() || suggestion.starts_with('{') {
        return Err(anyhow!("invalid AM-query prediction"));
    }

    let suggestion = if !partial_query.is_empty()
        && suggestion.len() >= partial_query.len()
        && suggestion.is_char_boundary(partial_query.len())
        && suggestion[..partial_query.len()].eq_ignore_ascii_case(partial_query)
    {
        &suggestion[partial_query.len()..]
    } else {
        suggestion
    }
    .trim_start();
    if suggestion.is_empty() {
        return Err(anyhow!("empty AM-query prediction"));
    }

    Ok(suggestion.to_string())
}

fn truncate_for_prompt(content: &str, max_chars: usize, marker: &str) -> String {
    if content.chars().count() <= max_chars {
        return content.to_string();
    }

    let truncated = content.chars().take(max_chars).collect::<String>();
    format!("{truncated}\n\n[{marker}]")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    fn test_config(role: LocalActiveAIRole, prompt_template: Option<&str>) -> LocalActiveAIConfig {
        LocalActiveAIConfig {
            backend: ActiveAIBackend::LocalOpenAICompatible {
                base_url: DEFAULT_OLLAMA_BASE_URL.to_string(),
                model: "qwen2.5-coder:7b".to_string(),
                api_key: None,
            },
            prompt_template: prompt_template.map(str::to_string),
            profile_name: "Local".to_string(),
            role,
        }
    }

    fn byok_config(endpoint: String, api_key: Option<String>) -> LocalActiveAIConfig {
        LocalActiveAIConfig {
            backend: ActiveAIBackend::NativeByok {
                template: ProviderTemplate {
                    id: "api_key:openai:gpt-5-mini".to_string(),
                    provider_id: "openai".to_string(),
                    provider_name: "OpenAI".to_string(),
                    model_id: "gpt-5-mini".to_string(),
                    model_name: "GPT-5 mini".to_string(),
                    kind: provider_templates::ProviderTemplateKind::ApiKey,
                    endpoint: Some(endpoint),
                    docs_url: None,
                    protocol: Some(
                        crate::ai::provider_protocols::ProviderProtocol::OpenAIChatCompletions,
                    ),
                    capabilities: provider_templates::ProviderTemplateCapabilities::default(),
                },
                api_keys: Box::new(ai::api_keys::ApiKeys {
                    openai: api_key,
                    ..Default::default()
                }),
            },
            prompt_template: None,
            profile_name: "BYOK".to_string(),
            role: LocalActiveAIRole::NextCommand,
        }
    }

    #[test]
    fn parses_json_command() {
        assert_eq!(
            parse_next_command_response(r#"{"command":"cargo test -p warp"}"#).unwrap(),
            "cargo test -p warp"
        );
    }

    #[test]
    fn parses_plain_command() {
        assert_eq!(
            parse_next_command_response("$ git status --short").unwrap(),
            "git status --short"
        );
    }

    #[test]
    fn parses_json_prompt_suggestion() {
        assert_eq!(
            parse_prompt_suggestion_response(
                r#"{"query":"Explain why this command failed and suggest a fix."}"#
            )
            .unwrap(),
            "Explain why this command failed and suggest a fix."
        );
    }

    #[test]
    fn parses_json_code_review_content() {
        assert_eq!(
            parse_code_review_content_response(r#"{"content":"Add Local AI git summaries"}"#)
                .unwrap(),
            "Add Local AI git summaries"
        );
    }

    #[test]
    fn parses_plain_code_review_content() {
        assert_eq!(
            parse_code_review_content_response("Improve Local AI parity").unwrap(),
            "Improve Local AI parity"
        );
    }

    #[test]
    fn parses_shared_block_title_json_and_plain_text() {
        assert_eq!(
            parse_shared_block_title_response(r#"{"title":"Cargo Check Passes."}"#).unwrap(),
            "Cargo Check Passes"
        );
        assert_eq!(
            parse_shared_block_title_response("Tests fail on clippy!").unwrap(),
            "Tests fail on clippy"
        );
    }

    #[test]
    fn parses_natural_language_command_results() {
        let commands = parse_natural_language_command_response(
            r#"{"commands":[{"command":"git status --short","description":"Show changed files"}]}"#,
        )
        .expect("command results");

        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].command(), "git status --short");
        assert_eq!(commands[0].description(), "Show changed files");
    }

    #[test]
    fn parses_command_metadata() {
        let metadata = parse_command_metadata_response(
            r#"{"command":"git log --oneline {{count}}","title":"Show git history","description":"Show recent commits.","arguments":[{"name":"count","description":"Number of commits","default_value":"10"}]}"#,
        )
        .expect("metadata");

        assert_eq!(metadata.command, "git log --oneline {{count}}");
        assert_eq!(metadata.title, "Show git history");
        assert_eq!(metadata.description, "Show recent commits.");
        assert_eq!(metadata.arguments.len(), 1);
        assert_eq!(metadata.arguments[0].name, "count");
        assert_eq!(metadata.arguments[0].default_value, "10");
    }

    #[test]
    fn command_metadata_skips_blank_argument_names() {
        let metadata = parse_command_metadata_response(
            r#"{"command":"git log --oneline {{count}}","arguments":[{"name":" ","description":"Blank names should not render"},{"name":"count","description":"Number of commits"}]}"#,
        )
        .expect("metadata");

        assert_eq!(metadata.arguments.len(), 1);
        assert_eq!(metadata.arguments[0].name, "count");
    }

    #[test]
    fn prompt_truncation_markers_match_prompt_content() {
        let diff_prompt = code_review_content_user_prompt(&GenerateCodeReviewContentRequest {
            output_type: OutputType::CommitMessage,
            diff: "d".repeat(60_001),
            branch_name: String::new(),
            commit_messages: Vec::new(),
        });
        assert!(diff_prompt.contains("[diff truncated]"));
        assert!(!diff_prompt.contains("[output truncated]"));

        let block_prompt = shared_block_title_user_prompt(&GenerateBlockTitleRequest {
            command: "cargo check -p warp".to_string(),
            output: "o".repeat(12_001),
        });
        assert!(block_prompt.contains("[output truncated]"));
        assert!(!block_prompt.contains("[diff truncated]"));
    }

    #[test]
    fn parses_am_query_suffix() {
        assert_eq!(
            parse_am_query_prediction_response(
                r#"{"suggestion":"explain why this failed"}"#,
                "explain",
            )
            .unwrap(),
            "why this failed"
        );
    }

    #[test]
    fn parses_am_query_suffix_case_insensitively() {
        assert_eq!(
            parse_am_query_prediction_response(
                r#"{"suggestion":"Explain why this failed"}"#,
                "explain"
            )
            .unwrap(),
            "why this failed"
        );
    }

    #[test]
    fn next_command_template_appends_required_contract() {
        let config = test_config(
            LocalActiveAIRole::NextCommand,
            Some("Prefer cargo commands for {{profile_name}} using {{selected_model}}."),
        );

        let prompt = config.render_helper_system_prompt(
            config
                .base_template_context()
                .with_optional_value("prefix", Some("cargo")),
            next_command_system_prompt(Some("cargo")),
        );

        assert!(prompt.starts_with("Prefer cargo commands for Local using qwen2.5-coder:7b."));
        assert!(prompt.contains("Required response contract:"));
        assert!(prompt.contains(r#"{"command":"..."}"#));
    }

    #[test]
    fn disallowed_template_variable_falls_back_to_builtin_contract() {
        let config = test_config(LocalActiveAIRole::ActiveAI, Some("Use {{api_key}}."));

        let built_in = prompt_suggestion_system_prompt();
        let prompt = config.render_helper_system_prompt(config.base_template_context(), built_in);

        assert_eq!(prompt, prompt_suggestion_system_prompt());
    }

    #[test]
    fn local_model_selection_maps_supported_prefixes() {
        let local =
            LocalModelSelection::from_model_id("local:qwen2.5-coder:7b").expect("local model");
        assert_eq!(local.provider, LocalProvider::Generic);
        assert_eq!(local.default_base_url, DEFAULT_OLLAMA_BASE_URL);
        assert_eq!(local.model, "qwen2.5-coder:7b");

        let ollama = LocalModelSelection::from_model_id("ollama:phi4-mini").expect("ollama model");
        assert_eq!(ollama.provider, LocalProvider::Ollama);
        assert_eq!(ollama.default_base_url, DEFAULT_OLLAMA_BASE_URL);
        assert_eq!(ollama.model, "phi4-mini");

        let llama_cpp = LocalModelSelection::from_model_id("llama.cpp:deepseek-coder")
            .expect("llama.cpp model");
        assert_eq!(llama_cpp.provider, LocalProvider::LlamaCpp);
        assert_eq!(llama_cpp.default_base_url, DEFAULT_LLAMA_CPP_BASE_URL);
        assert_eq!(llama_cpp.model, "deepseek-coder");

        let hermes_agent =
            LocalModelSelection::from_model_id("hermes-agent:assistant").expect("Hermes model");
        assert_eq!(hermes_agent.provider, LocalProvider::HermesAgent);
        assert_eq!(hermes_agent.default_base_url, DEFAULT_HERMES_AGENT_BASE_URL);
        assert_eq!(hermes_agent.model, "assistant");
    }

    #[test]
    fn local_model_selection_rejects_empty_or_unknown_prefixes() {
        assert!(LocalModelSelection::from_model_id("local:").is_none());
        assert!(LocalModelSelection::from_model_id("ollama:   ").is_none());
        assert!(LocalModelSelection::from_model_id("gpt-5").is_none());
    }

    #[test]
    fn text_only_cli_helper_prompt_disables_tools_and_keeps_contract() {
        let prompt = messages_to_text_only_helper_prompt(
            vec![
                LocalChatMessage {
                    role: "system",
                    content: "Return JSON only.".to_string(),
                },
                LocalChatMessage {
                    role: "user",
                    content: "Suggest the next command.".to_string(),
                },
            ],
            120,
        );

        assert!(prompt.contains("Do not inspect files, run shell commands, use tools, edit files"));
        assert!(prompt.contains("under roughly 120 tokens"));
        assert!(prompt.contains("[system]\nReturn JSON only."));
        assert!(prompt.contains("[user]\nSuggest the next command."));
    }

    #[tokio::test]
    async fn next_command_request_uses_openai_compatible_chat_endpoint() {
        let (base_url, captured_request) = spawn_chat_response(
            r#"{"choices":[{"message":{"content":"{\"command\":\"cargo test -p warp\"}"}}]}"#,
        );
        let mut config = test_config(
            LocalActiveAIRole::NextCommand,
            Some("Prefer cargo commands for {{profile_name}}."),
        );
        config.backend = ActiveAIBackend::LocalOpenAICompatible {
            base_url: format!("{base_url}/v1"),
            model: "qwen2.5-coder:7b".to_string(),
            api_key: Some("sk-local".to_string()),
        };

        let response = generate_next_command_suggestion(
            &config,
            &GenerateAIInputSuggestionsRequest {
                prefix: Some("cargo".to_string()),
                system_context: Some("Windows PowerShell".to_string()),
                ..Default::default()
            },
        )
        .await
        .expect("local next-command response");

        assert_eq!(response.commands, vec!["cargo test -p warp"]);
        assert_eq!(response.most_likely_action, "cargo test -p warp");

        let request = captured_request.lock().expect("captured request");
        assert!(request.starts_with("POST /v1/chat/completions "));
        assert!(request
            .to_ascii_lowercase()
            .contains("authorization: bearer sk-local"));

        let body = captured_json_body(&request);
        assert_eq!(body["model"], "qwen2.5-coder:7b");
        assert_eq!(body["temperature"], 0.0);
        assert_eq!(body["max_tokens"], 96);
        assert_eq!(body["messages"][0]["role"], "system");
        let system_prompt = body["messages"][0]["content"]
            .as_str()
            .expect("system prompt");
        assert!(system_prompt.contains("Prefer cargo commands for Local."));
        assert!(system_prompt.contains("Required response contract:"));
        assert!(system_prompt.contains(r#"{"command":"..."}"#));
        assert_eq!(body["messages"][1]["role"], "user");
    }

    #[tokio::test]
    async fn next_command_request_uses_native_byok_before_cloud_fallback() {
        let (base_url, captured_request) = spawn_chat_response(
            r#"{"choices":[{"message":{"content":"{\"command\":\"cargo check -p warp\"}"}}]}"#,
        );
        let config = byok_config(base_url, Some("sk-byok".to_string()));

        let response = generate_next_command_suggestion(
            &config,
            &GenerateAIInputSuggestionsRequest {
                prefix: Some("cargo".to_string()),
                ..Default::default()
            },
        )
        .await
        .expect("byok next-command response");

        assert_eq!(response.commands, vec!["cargo check -p warp"]);

        let request = captured_request.lock().expect("captured request");
        assert!(request.starts_with("POST /chat/completions "));
        assert!(request
            .to_ascii_lowercase()
            .contains("authorization: bearer sk-byok"));
        let body = captured_json_body(&request);
        assert_eq!(body["model"], "gpt-5-mini");
        assert_eq!(body["max_tokens"], 96);
        assert_eq!(body["messages"][0]["role"], "system");
        assert!(body["messages"][0]["content"]
            .as_str()
            .expect("system content")
            .contains(r#"{"command":"..."}"#));
    }

    #[tokio::test]
    async fn shared_block_title_uses_active_ai_backend() {
        let (base_url, captured_request) = spawn_chat_response(
            r#"{"choices":[{"message":{"content":"{\"title\":\"Cargo Check Passes\"}"}}]}"#,
        );
        let mut config = test_config(
            LocalActiveAIRole::ActiveAI,
            Some("Title blocks for {{profile_name}} with {{selected_model}}."),
        );
        config.backend = ActiveAIBackend::LocalOpenAICompatible {
            base_url: format!("{base_url}/v1"),
            model: "qwen2.5-coder:7b".to_string(),
            api_key: None,
        };

        let response = generate_shared_block_title(
            &config,
            &GenerateBlockTitleRequest {
                command: "cargo check -p warp".to_string(),
                output: "Finished dev profile".to_string(),
            },
        )
        .await
        .expect("local shared-block title response");

        assert_eq!(response.title, "Cargo Check Passes");

        let request = captured_request.lock().expect("captured request");
        assert!(request.starts_with("POST /v1/chat/completions "));
        let body = captured_json_body(&request);
        assert_eq!(body["model"], "qwen2.5-coder:7b");
        assert_eq!(body["max_tokens"], 80);
        let system_prompt = body["messages"][0]["content"]
            .as_str()
            .expect("system prompt");
        assert!(system_prompt.contains("Title blocks for Local with qwen2.5-coder:7b."));
        assert!(system_prompt.contains(r#"{"title":"..."}"#));
        assert!(body["messages"][1]["content"]
            .as_str()
            .expect("user prompt")
            .contains("cargo check -p warp"));
    }

    #[tokio::test]
    async fn prompt_suggestion_uses_active_ai_backend() {
        let (base_url, captured_request) = spawn_chat_response(
            r#"{"choices":[{"message":{"content":"{\"query\":\"Explain the failed cargo check and suggest a fix.\"}"}}]}"#,
        );
        let mut config = test_config(
            LocalActiveAIRole::ActiveAI,
            Some("Suggest prompts for {{profile_name}} on {{selected_model}}."),
        );
        config.backend = ActiveAIBackend::LocalOpenAICompatible {
            base_url: format!("{base_url}/v1"),
            model: "qwen2.5-coder:7b".to_string(),
            api_key: None,
        };

        let response = generate_prompt_suggestion(
            &config,
            &GenerateAMQuerySuggestionsRequest {
                context_messages: vec!["cargo check failed".to_string()],
                system_context: Some("Windows PowerShell".to_string()),
                exit_code: 101,
            },
        )
        .await
        .expect("local prompt-suggestion response");

        let Some(Suggestion::Simple(SimpleQuery { query, .. })) = response.suggestion else {
            panic!("expected simple prompt suggestion");
        };
        assert_eq!(query, "Explain the failed cargo check and suggest a fix.");

        let request = captured_request.lock().expect("captured request");
        assert!(request.starts_with("POST /v1/chat/completions "));
        let body = captured_json_body(&request);
        assert_eq!(body["model"], "qwen2.5-coder:7b");
        assert_eq!(body["max_tokens"], 160);
        let system_prompt = body["messages"][0]["content"]
            .as_str()
            .expect("system prompt");
        assert!(system_prompt.contains("Suggest prompts for Local on qwen2.5-coder:7b."));
        assert!(system_prompt.contains(r#"{"query":"..."}"#));
        assert!(body["messages"][1]["content"]
            .as_str()
            .expect("user prompt")
            .contains("cargo check failed"));
    }

    #[tokio::test]
    async fn code_review_content_uses_active_ai_backend() {
        let (base_url, captured_request) = spawn_chat_response(
            r#"{"choices":[{"message":{"content":"{\"content\":\"Add local-first helper coverage\"}"}}]}"#,
        );
        let mut config = test_config(
            LocalActiveAIRole::ActiveAI,
            Some("Draft {{output_type}} content for {{profile_name}}."),
        );
        config.backend = ActiveAIBackend::LocalOpenAICompatible {
            base_url: format!("{base_url}/v1"),
            model: "qwen2.5-coder:7b".to_string(),
            api_key: None,
        };

        let response = generate_code_review_content(
            &config,
            &GenerateCodeReviewContentRequest {
                output_type: OutputType::CommitMessage,
                diff: "diff --git a/app/src/ai/predict/local_active_ai.rs".to_string(),
                branch_name: "local-first-phase-3".to_string(),
                commit_messages: Vec::new(),
            },
        )
        .await
        .expect("local code-review content response");

        assert_eq!(response.content, "Add local-first helper coverage");

        let request = captured_request.lock().expect("captured request");
        assert!(request.starts_with("POST /v1/chat/completions "));
        let body = captured_json_body(&request);
        assert_eq!(body["model"], "qwen2.5-coder:7b");
        assert_eq!(body["max_tokens"], 180);
        let system_prompt = body["messages"][0]["content"]
            .as_str()
            .expect("system prompt");
        assert!(system_prompt.contains("Draft commit_message content for Local."));
        assert!(system_prompt.contains(r#"{"content":"..."}"#));
        assert!(body["messages"][1]["content"]
            .as_str()
            .expect("user prompt")
            .contains("local_active_ai.rs"));
    }

    #[tokio::test]
    async fn am_query_prediction_uses_active_ai_backend() {
        let (base_url, captured_request) = spawn_chat_response(
            r#"{"choices":[{"message":{"content":"{\"suggestion\":\"explain why cargo check failed\"}"}}]}"#,
        );
        let mut config = test_config(
            LocalActiveAIRole::ActiveAI,
            Some("Complete agent queries for {{profile_name}}."),
        );
        config.backend = ActiveAIBackend::LocalOpenAICompatible {
            base_url: format!("{base_url}/v1"),
            model: "qwen2.5-coder:7b".to_string(),
            api_key: None,
        };

        let response = predict_am_query(
            &config,
            &PredictAMQueriesRequest {
                context_messages: vec!["cargo check failed".to_string()],
                partial_query: "explain".to_string(),
                system_context: Some("Windows PowerShell".to_string()),
            },
        )
        .await
        .expect("local AM query prediction response");

        assert_eq!(response.suggestion, "why cargo check failed");

        let request = captured_request.lock().expect("captured request");
        assert!(request.starts_with("POST /v1/chat/completions "));
        let body = captured_json_body(&request);
        assert_eq!(body["model"], "qwen2.5-coder:7b");
        assert_eq!(body["max_tokens"], 160);
        let system_prompt = body["messages"][0]["content"]
            .as_str()
            .expect("system prompt");
        assert!(system_prompt.contains("Complete agent queries for Local."));
        assert!(system_prompt.contains(r#"{"suggestion":"..."}"#));
        assert!(body["messages"][1]["content"]
            .as_str()
            .expect("user prompt")
            .contains("cargo check failed"));
    }

    #[tokio::test]
    async fn natural_language_command_search_uses_active_ai_backend() {
        let (base_url, captured_request) = spawn_chat_response(
            r#"{"choices":[{"message":{"content":"{\"commands\":[{\"command\":\"git status --short\",\"description\":\"Show changed files\"}]}"}}]}"#,
        );
        let mut config = test_config(
            LocalActiveAIRole::ActiveAI,
            Some("Translate commands for {{profile_name}} on {{selected_model}}."),
        );
        config.backend = ActiveAIBackend::LocalOpenAICompatible {
            base_url: format!("{base_url}/v1"),
            model: "qwen2.5-coder:7b".to_string(),
            api_key: None,
        };

        let commands = generate_commands_from_natural_language(
            &config,
            "show changed git files".to_string(),
            None,
        )
        .await
        .expect("local command search response");

        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].command(), "git status --short");
        assert_eq!(commands[0].description(), "Show changed files");

        let request = captured_request.lock().expect("captured request");
        assert!(request.starts_with("POST /v1/chat/completions "));
        let body = captured_json_body(&request);
        assert_eq!(body["model"], "qwen2.5-coder:7b");
        assert_eq!(body["max_tokens"], 240);
        let system_prompt = body["messages"][0]["content"]
            .as_str()
            .expect("system prompt");
        assert!(system_prompt.contains("Translate commands for Local on qwen2.5-coder:7b."));
        assert!(system_prompt.contains(r#"{"commands":[{"command":"...""#));
        assert!(body["messages"][1]["content"]
            .as_str()
            .expect("user prompt")
            .contains("show changed git files"));
    }

    #[tokio::test]
    async fn command_metadata_uses_active_ai_backend() {
        let (base_url, captured_request) = spawn_chat_response(
            r#"{"choices":[{"message":{"content":"{\"command\":\"git log --oneline {{count}}\",\"title\":\"Show git history\",\"description\":\"Show recent commits\",\"arguments\":[{\"name\":\"count\",\"description\":\"Number of commits\",\"default_value\":\"10\"}]}"}}]}"#,
        );
        let mut config = test_config(
            LocalActiveAIRole::ActiveAI,
            Some("Create workflow metadata for {{profile_name}}."),
        );
        config.backend = ActiveAIBackend::LocalOpenAICompatible {
            base_url: format!("{base_url}/v1"),
            model: "qwen2.5-coder:7b".to_string(),
            api_key: None,
        };

        let metadata = generate_metadata_for_command(&config, "git log --oneline -10".to_string())
            .await
            .expect("metadata");

        assert_eq!(metadata.command, "git log --oneline {{count}}");
        assert_eq!(metadata.title, "Show git history");
        assert_eq!(metadata.arguments[0].name, "count");

        let request = captured_request.lock().expect("captured request");
        assert!(request.starts_with("POST /v1/chat/completions "));
        let body = captured_json_body(&request);
        assert_eq!(body["model"], "qwen2.5-coder:7b");
        assert_eq!(body["max_tokens"], 360);
        let system_prompt = body["messages"][0]["content"]
            .as_str()
            .expect("system prompt");
        assert!(system_prompt.contains("Create workflow metadata for Local."));
        assert!(system_prompt.contains(r#"{"command":"parameterized command""#));
        assert!(body["messages"][1]["content"]
            .as_str()
            .expect("user prompt")
            .contains("git log --oneline -10"));
    }

    #[tokio::test]
    async fn native_byok_missing_key_fails_without_cloud_fallback() {
        let config = byok_config("https://example.test/v1".to_string(), None);

        let error = generate_next_command_suggestion(
            &config,
            &GenerateAIInputSuggestionsRequest {
                prefix: Some("cargo".to_string()),
                ..Default::default()
            },
        )
        .await
        .expect_err("missing BYOK key should fail locally");

        assert!(format!("{error:?}").contains("missing an API key"));
    }

    fn spawn_chat_response(body: &'static str) -> (String, Arc<Mutex<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind test listener");
        let base_url = format!("http://{}", listener.local_addr().expect("local addr"));
        let captured_request = Arc::new(Mutex::new(String::new()));
        let captured_request_clone = Arc::clone(&captured_request);

        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept request");
            let mut buffer = [0; 8192];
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

    fn captured_json_body(request: &str) -> Value {
        let body = request
            .split_once("\r\n\r\n")
            .map(|(_, body)| body)
            .expect("request body");
        serde_json::from_str(body).expect("json request body")
    }
}
