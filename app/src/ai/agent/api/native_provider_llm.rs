use std::{collections::HashMap, sync::Arc};

use anyhow::anyhow;
use futures_lite::Stream;
use serde_json::{json, Value};
use warp_multi_agent_api as api;

use crate::ai::{
    agent::{redaction, task::helper::ToolExt, AIAgentInput},
    llms::provider_template_id_from_model_id,
    native_provider_router::{
        self, NativeProviderExecuteError, NativeProviderMessage, NativeProviderPrepareError,
        NativeProviderPreparedRequest,
    },
    provider_protocols::ProviderProtocol,
};
use crate::server::server_api::AIApiError;

use super::{Event, RequestParams};

const NATIVE_BYOP_SYSTEM_PROMPT: &str =
    "You are Loom's BYOK AI assistant. Answer directly using the conversation and request \
context Loom provides. When the provider returns compatible tool calls, Loom routes them through \
the same local approval and safety flow used by Local AI.";

pub async fn try_generate_multi_agent_output(
    params: &RequestParams,
) -> Option<impl Stream<Item = Event> + Send + 'static> {
    let template_id = provider_template_id_from_model_id(&params.model)?;
    let template = params
        .provider_templates
        .iter()
        .find(|template| template.id == template_id)?;

    let events = match generate_events(params, template).await {
        Ok(events) => events.into_iter().map(Ok).collect(),
        Err(error) => vec![Err(Arc::new(AIApiError::Other(error)))],
    };
    Some(futures_lite::stream::iter(events))
}

async fn generate_events(
    params: &RequestParams,
    template: &crate::ai::provider_templates::ProviderTemplate,
) -> anyhow::Result<Vec<api::ResponseEvent>> {
    let mut prompt_params = params.clone();
    if prompt_params.should_redact_secrets {
        redaction::redact_inputs(&mut prompt_params.input);
    }

    let messages = build_native_provider_messages(&prompt_params)?;
    let tool_schemas = super::local_llm::native_provider_tool_schemas(params);
    let prepared = native_provider_router::prepare_native_provider_http_request_with_tools(
        template,
        &params.native_provider_api_keys,
        &messages,
        template
            .capabilities
            .output_limit
            .and_then(|limit| u32::try_from(limit).ok())
            .unwrap_or(4096),
        &tool_schemas,
    )
    .map_err(native_provider_prepare_error)?;
    let (text, tool_calls) = execute_prepared_request(&prepared).await?;

    Ok(super::local_llm::build_local_completion_response_events(
        params,
        super::local_llm::LocalCompletion::new(text, tool_calls),
        "BYOK response",
    ))
}

async fn execute_prepared_request(
    prepared: &NativeProviderPreparedRequest,
) -> anyhow::Result<(Option<String>, Vec<api::message::ToolCall>)> {
    let client = native_provider_router::native_provider_http_client();
    let body = native_provider_router::execute_native_provider_http_json(&client, prepared)
        .await
        .map_err(|error| native_provider_execute_error(prepared, error))?;
    let text = native_provider_router::parse_native_provider_response_text(&prepared.plan, &body)
        .ok()
        .filter(|text| !text.trim().is_empty());
    let tool_calls =
        native_provider_router::parse_native_provider_tool_calls(&prepared.plan, &body)
            .into_iter()
            .map(|tool_call| {
                super::local_llm::convert_named_tool_call(
                    tool_call.id,
                    tool_call.name,
                    tool_call.arguments,
                )
            })
            .collect::<anyhow::Result<Vec<_>>>()
            .map_err(|error| {
                anyhow!("native BYOK provider returned an unsupported tool call: {error}")
            })?;

    if text.is_none() && tool_calls.is_empty() {
        return Err(anyhow!(
            "native BYOK provider response did not include text or supported tool calls"
        ));
    }

    Ok((text, tool_calls))
}

fn native_provider_execute_error(
    prepared: &NativeProviderPreparedRequest,
    error: NativeProviderExecuteError,
) -> anyhow::Error {
    match (&prepared.plan.protocol, &error) {
        (
            ProviderProtocol::OllamaNative,
            NativeProviderExecuteError::HttpStatus {
                status: 401,
                body_preview,
            },
        ) => anyhow!(
            "Ollama Cloud rejected the saved Ollama API key (HTTP 401). The cloud model list can be visible even when the key is invalid or missing direct API access; create or refresh an Ollama API key at ollama.com and save it in Settings > AI > API Keys. Provider response: {body_preview}"
        ),
        _ => anyhow!("native BYOK provider request failed: {error:?}"),
    }
}

fn build_native_provider_messages(
    params: &RequestParams,
) -> anyhow::Result<Vec<NativeProviderMessage>> {
    let mut messages = vec![NativeProviderMessage::system(NATIVE_BYOP_SYSTEM_PROMPT)];
    let mut tool_call_names = HashMap::<String, String>::new();
    if let Some(template) = params.agent_system_prompt_template.as_deref() {
        let template = template.trim();
        if !template.is_empty() {
            messages.push(NativeProviderMessage::system(template.to_string()));
        }
    }

    for task in &params.tasks {
        for message in &task.messages {
            match message.message.as_ref() {
                Some(api::message::Message::UserQuery(user_query)) => {
                    messages.push(NativeProviderMessage::user(user_query.query.clone()));
                }
                Some(api::message::Message::AgentOutput(agent_output)) => {
                    messages.push(NativeProviderMessage::assistant(agent_output.text.clone()));
                }
                Some(api::message::Message::Summarization(summarization)) => {
                    if let Some(api::message::summarization::SummaryType::ConversationSummary(
                        summary,
                    )) = summarization.summary_type.as_ref()
                    {
                        messages.push(NativeProviderMessage::assistant(format!(
                            "Conversation summary: {}",
                            summary.summary
                        )));
                    }
                }
                Some(api::message::Message::ToolCall(tool_call)) => {
                    if let Some(tool) = tool_call.tool.as_ref() {
                        let tool_name = tool.name().to_string();
                        tool_call_names.insert(tool_call.tool_call_id.clone(), tool_name.clone());
                        messages.push(NativeProviderMessage::assistant_tool_call(
                            tool_call.tool_call_id.clone(),
                            tool_name,
                            native_provider_tool_arguments(tool),
                        ));
                    }
                }
                Some(api::message::Message::ToolCallResult(tool_call_result)) => {
                    messages.push(NativeProviderMessage::tool_result(
                        tool_call_result.tool_call_id.clone(),
                        tool_call_names.get(&tool_call_result.tool_call_id).cloned(),
                        native_provider_tool_result_content(tool_call_result),
                    ));
                }
                _ => {}
            }
        }
    }

    for input in &params.input {
        if let Some(query) = input.user_query() {
            messages.push(NativeProviderMessage::user(query));
        } else if let AIAgentInput::ActionResult { result, .. } = input {
            messages.push(NativeProviderMessage::tool_result(
                result.id.to_string(),
                None,
                format!("Loom action result:\n{result:#?}"),
            ));
        } else if let Some(update) = non_query_input_text(input) {
            messages.push(NativeProviderMessage::user(update));
        }
    }

    if messages
        .iter()
        .all(|message| message.role != native_provider_router::NativeProviderMessageRole::User)
    {
        return Err(anyhow!(
            "Native BYOK provider routing needs a user-query turn before it can run"
        ));
    }

    Ok(messages)
}

fn native_provider_tool_arguments(tool: &api::message::tool_call::Tool) -> Value {
    json!({
        "loom_tool": tool.name(),
        "arguments": format!("{tool:#?}"),
    })
}

fn native_provider_tool_result_content(tool_call_result: &api::message::ToolCallResult) -> String {
    format!("Loom tool result:\n{tool_call_result:#?}")
}

fn non_query_input_text(input: &AIAgentInput) -> Option<String> {
    match input {
        AIAgentInput::ActionResult { result, .. } => {
            Some(format!("Loom action result:\n{result:#?}"))
        }
        AIAgentInput::SummarizeConversation { prompt } => prompt
            .clone()
            .or_else(|| Some("Summarize the current conversation.".to_string())),
        AIAgentInput::MessagesReceivedFromAgents { messages } => {
            Some(format!("Messages received from agents:\n{messages:#?}"))
        }
        AIAgentInput::EventsFromAgents { events } => {
            Some(format!("Events received from agents:\n{events:#?}"))
        }
        _ => None,
    }
}

fn native_provider_prepare_error(error: NativeProviderPrepareError) -> anyhow::Error {
    match error {
        NativeProviderPrepareError::Plan(error) => {
            anyhow!("native BYOK provider template is not ready: {error:?}")
        }
        NativeProviderPrepareError::MissingApiKey => {
            anyhow!("native BYOK provider is missing an API key in Loom settings")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::agent::UserQueryMode;
    use crate::ai::provider_protocols::ProviderProtocol;
    use crate::ai::provider_templates::{
        ProviderTemplate, ProviderTemplateCapabilities, ProviderTemplateKind,
    };
    use crate::ai::{agent::api::RequestParams, blocklist::SessionContext, llms::LLMId};
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn spawn_http_response(body: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind test server");
        let url = format!("http://{}", listener.local_addr().expect("local addr"));
        let body = body.to_string();

        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept request");
            let mut buffer = [0; 4096];
            let _ = stream.read(&mut buffer).expect("read request");
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            stream
                .write_all(response.as_bytes())
                .expect("write response");
        });

        url
    }

    fn template() -> ProviderTemplate {
        ProviderTemplate {
            id: "api_key:openai:gpt-5-mini".to_string(),
            provider_id: "openai".to_string(),
            provider_name: "OpenAI".to_string(),
            model_id: "gpt-5-mini".to_string(),
            model_name: "GPT-5 mini".to_string(),
            kind: ProviderTemplateKind::ApiKey,
            endpoint: None,
            docs_url: None,
            protocol: Some(ProviderProtocol::OpenAIResponses),
            capabilities: ProviderTemplateCapabilities::default(),
        }
    }

    fn params_with_input(input: Vec<AIAgentInput>) -> RequestParams {
        RequestParams {
            input,
            conversation_token: None,
            forked_from_conversation_token: None,
            ambient_agent_task_id: None,
            tasks: Vec::new(),
            existing_suggestions: None,
            metadata: None,
            session_context: SessionContext::new_for_test(),
            model: LLMId::from("byop:api_key:openai:gpt-5-mini"),
            coding_model: LLMId::from("auto"),
            cli_agent_model: LLMId::from("auto"),
            computer_use_model: LLMId::from("computer-use-agent-auto"),
            is_memory_enabled: false,
            warp_drive_context_enabled: false,
            mcp_context: None,
            planning_enabled: false,
            should_redact_secrets: false,
            api_keys: None,
            allow_use_of_warp_credits_with_byok: false,
            autonomy_level: warp_multi_agent_api::AutonomyLevel::Supervised,
            isolation_level: warp_multi_agent_api::IsolationLevel::None,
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
            provider_templates: vec![template()],
            native_provider_api_keys: ai::api_keys::ApiKeys::default(),
        }
    }

    #[test]
    fn byop_model_id_matches_saved_template() {
        let params = params_with_input(Vec::new());

        assert_eq!(
            provider_template_id_from_model_id(&params.model),
            Some("api_key:openai:gpt-5-mini".to_string())
        );
        assert!(params
            .provider_templates
            .iter()
            .any(|template| template.id == "api_key:openai:gpt-5-mini"));
    }

    #[test]
    fn builds_native_provider_messages_from_user_query() {
        let params = params_with_input(vec![AIAgentInput::UserQuery {
            query: "Explain this project.".to_string(),
            context: Arc::from([]),
            static_query_type: None,
            referenced_attachments: Default::default(),
            user_query_mode: UserQueryMode::Normal,
            running_command: None,
            intended_agent: None,
        }]);

        let messages = build_native_provider_messages(&params).expect("messages");

        assert_eq!(messages[0].content, NATIVE_BYOP_SYSTEM_PROMPT);
        assert!(messages
            .iter()
            .any(|message| message.content == "Explain this project."));
    }

    #[test]
    fn builds_native_provider_tool_continuation_messages_from_task_history() {
        let mut params = params_with_input(Vec::new());
        params.tasks = vec![api::Task {
            id: "task".to_string(),
            messages: vec![
                api::Message {
                    id: "msg-user".to_string(),
                    message: Some(api::message::Message::UserQuery(api::message::UserQuery {
                        query: "Check git status.".to_string(),
                        ..Default::default()
                    })),
                    ..Default::default()
                },
                api::Message {
                    id: "msg-tool-call".to_string(),
                    message: Some(api::message::Message::ToolCall(api::message::ToolCall {
                        tool_call_id: "call-1".to_string(),
                        tool: Some(api::message::tool_call::Tool::RunShellCommand(
                            api::message::tool_call::RunShellCommand {
                                command: "git status --short".to_string(),
                                is_read_only: true,
                                ..Default::default()
                            },
                        )),
                    })),
                    ..Default::default()
                },
                api::Message {
                    id: "msg-tool-result".to_string(),
                    message: Some(api::message::Message::ToolCallResult(
                        api::message::ToolCallResult {
                            tool_call_id: "call-1".to_string(),
                            result: Some(api::message::tool_call_result::Result::RunShellCommand(
                                api::RunShellCommandResult {
                                    command: "git status --short".to_string(),
                                    result: Some(
                                        api::run_shell_command_result::Result::CommandFinished(
                                            api::ShellCommandFinished {
                                                output: "clean".to_string(),
                                                exit_code: 0,
                                                command_id: "cmd-1".to_string(),
                                            },
                                        ),
                                    ),
                                    ..Default::default()
                                },
                            )),
                            ..Default::default()
                        },
                    )),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }];

        let messages = build_native_provider_messages(&params).expect("messages");
        let tool_call = messages
            .iter()
            .find(|message| !message.tool_calls.is_empty())
            .expect("tool call message");
        let tool_result = messages
            .iter()
            .find_map(|message| message.tool_result.as_ref())
            .expect("tool result message");

        assert_eq!(tool_call.tool_calls[0].id.as_deref(), Some("call-1"));
        assert_eq!(tool_call.tool_calls[0].name, "run_shell_command");
        assert_eq!(tool_result.tool_call_id, "call-1");
        assert_eq!(tool_result.tool_name.as_deref(), Some("run_shell_command"));
        assert!(tool_result.content.contains("clean"));
    }

    #[tokio::test]
    async fn executes_native_provider_tool_call_through_local_bridge() {
        let url = spawn_http_response(
            r#"{"output":[{"type":"function_call","call_id":"call-1","name":"run_shell_command","arguments":"{\"command\":\"git status --short\",\"is_read_only\":true}"}]}"#,
        );
        let prepared = NativeProviderPreparedRequest {
            plan: native_provider_router::NativeProviderRequestPlan {
                protocol: ProviderProtocol::OpenAIResponses,
                url: url.clone(),
                auth: native_provider_router::NativeProviderAuth::Bearer,
                body: native_provider_router::NativeProviderBody::OpenAIResponses,
                model: "gpt-5-mini".to_string(),
            },
            request: native_provider_router::NativeProviderHttpRequest {
                url,
                headers: vec![
                    native_provider_router::NativeProviderHttpHeader {
                        name: "content-type".to_string(),
                        value: "application/json".to_string(),
                    },
                    native_provider_router::NativeProviderHttpHeader {
                        name: "authorization".to_string(),
                        value: "Bearer sk-test".to_string(),
                    },
                ],
                body: serde_json::json!({"model": "gpt-5-mini"}),
            },
        };

        let (text, tool_calls) = execute_prepared_request(&prepared)
            .await
            .expect("tool call response");

        assert_eq!(text, None);
        assert_eq!(tool_calls.len(), 1);
        let Some(api::message::tool_call::Tool::RunShellCommand(command)) =
            tool_calls[0].tool.as_ref()
        else {
            panic!("expected run shell command");
        };
        assert_eq!(command.command, "git status --short");
        assert!(command.is_read_only);
    }

    #[test]
    fn ollama_cloud_unauthorized_error_explains_key_validation() {
        let prepared = NativeProviderPreparedRequest {
            plan: native_provider_router::NativeProviderRequestPlan {
                protocol: ProviderProtocol::OllamaNative,
                url: "https://ollama.com/api/chat".to_string(),
                auth: native_provider_router::NativeProviderAuth::Bearer,
                body: native_provider_router::NativeProviderBody::OllamaChat,
                model: "gpt-oss:120b".to_string(),
            },
            request: native_provider_router::NativeProviderHttpRequest {
                url: "https://ollama.com/api/chat".to_string(),
                headers: Vec::new(),
                body: serde_json::json!({}),
            },
        };

        let error = native_provider_execute_error(
            &prepared,
            NativeProviderExecuteError::HttpStatus {
                status: 401,
                body_preview: "{\"error\":\"Unauthorized\"}".to_string(),
            },
        )
        .to_string();

        assert!(error.contains("Ollama Cloud rejected the saved Ollama API key"));
        assert!(error.contains("model list can be visible"));
    }
}
