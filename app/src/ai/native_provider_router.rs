//! Native provider request planning and execution helpers for BYOK adapters.
//!
//! This module turns explicit provider-template protocol metadata into deterministic request plans,
//! request bodies, redacted request shapes, and response text parsing. The execution helper is kept
//! standalone so routing stays explicit and never guesses protocol from model names.

use crate::ai::provider_protocols::{known_provider_protocol, ProviderProtocol};
use crate::ai::provider_templates::ProviderTemplate;
use ai::api_keys::ApiKeys;
use serde_json::{json, Value};
use std::{fmt, time::Duration};

const NATIVE_PROVIDER_HTTP_TIMEOUT: Duration = Duration::from_secs(120);

pub(crate) fn native_provider_http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(NATIVE_PROVIDER_HTTP_TIMEOUT)
        .build()
        .expect("native provider HTTP client should be constructible")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NativeProviderRequestPlan {
    pub(crate) protocol: ProviderProtocol,
    pub(crate) url: String,
    pub(crate) auth: NativeProviderAuth,
    pub(crate) body: NativeProviderBody,
    pub(crate) model: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NativeProviderAuth {
    Bearer,
    OptionalBearer,
    AnthropicApiKey { version: &'static str },
    GoogleApiKeyHeader,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NativeProviderBody {
    OpenAIResponses,
    OpenAIChatCompletions,
    AnthropicMessages,
    GeminiGenerateContent,
    OllamaChat,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NativeProviderPlanError {
    MissingProtocol,
    MissingEndpoint,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NativeProviderResponseParseError {
    MissingText,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NativeProviderToolCall {
    pub(crate) id: Option<String>,
    pub(crate) name: String,
    pub(crate) arguments: Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NativeProviderToolResult {
    pub(crate) tool_call_id: String,
    pub(crate) tool_name: Option<String>,
    pub(crate) content: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NativeProviderHttpRequestError {
    MissingApiKey,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NativeProviderPrepareError {
    Plan(NativeProviderPlanError),
    MissingApiKey,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NativeProviderExecuteError {
    Transport(String),
    HttpStatus {
        status: u16,
        body_preview: String,
    },
    DecodeJson(String),
    #[cfg(test)]
    ParseResponse(NativeProviderResponseParseError),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NativeProviderPreparedRequest {
    pub(crate) plan: NativeProviderRequestPlan,
    pub(crate) request: NativeProviderHttpRequest,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct NativeProviderHttpHeader {
    pub(crate) name: String,
    pub(crate) value: String,
}

impl NativeProviderHttpHeader {
    fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }
}

impl fmt::Debug for NativeProviderHttpHeader {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let redacted_value = if is_sensitive_header(&self.name) {
            "<redacted>"
        } else {
            self.value.as_str()
        };
        formatter
            .debug_struct("NativeProviderHttpHeader")
            .field("name", &self.name)
            .field("value", &redacted_value)
            .finish()
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct NativeProviderHttpRequest {
    pub(crate) url: String,
    pub(crate) headers: Vec<NativeProviderHttpHeader>,
    pub(crate) body: Value,
}

impl fmt::Debug for NativeProviderHttpRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("NativeProviderHttpRequest")
            .field("url", &self.url)
            .field("headers", &self.headers)
            .field("body", &self.body)
            .finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NativeProviderMessageRole {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NativeProviderMessage {
    pub(crate) role: NativeProviderMessageRole,
    pub(crate) content: String,
    pub(crate) tool_calls: Vec<NativeProviderToolCall>,
    pub(crate) tool_result: Option<NativeProviderToolResult>,
}

impl NativeProviderMessage {
    pub(crate) fn system(content: impl Into<String>) -> Self {
        Self {
            role: NativeProviderMessageRole::System,
            content: content.into(),
            tool_calls: Vec::new(),
            tool_result: None,
        }
    }

    pub(crate) fn user(content: impl Into<String>) -> Self {
        Self {
            role: NativeProviderMessageRole::User,
            content: content.into(),
            tool_calls: Vec::new(),
            tool_result: None,
        }
    }

    pub(crate) fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: NativeProviderMessageRole::Assistant,
            content: content.into(),
            tool_calls: Vec::new(),
            tool_result: None,
        }
    }

    pub(crate) fn assistant_tool_call(
        tool_call_id: impl Into<String>,
        name: impl Into<String>,
        arguments: Value,
    ) -> Self {
        Self {
            role: NativeProviderMessageRole::Assistant,
            content: String::new(),
            tool_calls: vec![NativeProviderToolCall {
                id: Some(tool_call_id.into()),
                name: name.into(),
                arguments,
            }],
            tool_result: None,
        }
    }

    pub(crate) fn tool_result(
        tool_call_id: impl Into<String>,
        tool_name: Option<String>,
        content: impl Into<String>,
    ) -> Self {
        Self {
            role: NativeProviderMessageRole::Tool,
            content: String::new(),
            tool_calls: Vec::new(),
            tool_result: Some(NativeProviderToolResult {
                tool_call_id: tool_call_id.into(),
                tool_name,
                content: content.into(),
            }),
        }
    }
}

pub(crate) fn plan_native_provider_request(
    template: &ProviderTemplate,
) -> Result<NativeProviderRequestPlan, NativeProviderPlanError> {
    let protocol = template
        .protocol
        .ok_or(NativeProviderPlanError::MissingProtocol)?;
    let base_url = template
        .endpoint
        .clone()
        .or_else(|| {
            known_provider_protocol(&template.provider_id)
                .filter(|known| known.protocol == protocol)
                .and_then(|known| known.default_endpoint.map(str::to_string))
        })
        .ok_or(NativeProviderPlanError::MissingEndpoint)?;

    Ok(match protocol {
        ProviderProtocol::OpenAIResponses => NativeProviderRequestPlan {
            protocol,
            url: append_path(&base_url, "responses"),
            auth: NativeProviderAuth::Bearer,
            body: NativeProviderBody::OpenAIResponses,
            model: template.model_id.clone(),
        },
        ProviderProtocol::OpenAIChatCompletions
        | ProviderProtocol::DeepSeekChatCompletions
        | ProviderProtocol::OpenAICompatible => NativeProviderRequestPlan {
            protocol,
            url: append_path(&base_url, "chat/completions"),
            auth: NativeProviderAuth::Bearer,
            body: NativeProviderBody::OpenAIChatCompletions,
            model: template.model_id.clone(),
        },
        ProviderProtocol::OllamaOpenAICompatible => NativeProviderRequestPlan {
            protocol,
            url: append_path(&base_url, "chat/completions"),
            auth: NativeProviderAuth::OptionalBearer,
            body: NativeProviderBody::OpenAIChatCompletions,
            model: template.model_id.clone(),
        },
        ProviderProtocol::OllamaNative => NativeProviderRequestPlan {
            protocol,
            url: append_path(&base_url, "chat"),
            auth: NativeProviderAuth::Bearer,
            body: NativeProviderBody::OllamaChat,
            model: ollama_native_request_model_id(&template.model_id),
        },
        ProviderProtocol::AnthropicMessages => NativeProviderRequestPlan {
            protocol,
            url: append_path(&base_url, "messages"),
            auth: NativeProviderAuth::AnthropicApiKey {
                version: "2023-06-01",
            },
            body: NativeProviderBody::AnthropicMessages,
            model: template.model_id.clone(),
        },
        ProviderProtocol::GeminiGenerateContent => NativeProviderRequestPlan {
            protocol,
            url: append_path(
                &base_url,
                &format!(
                    "models/{}:generateContent",
                    template.model_id.trim_start_matches("models/")
                ),
            ),
            auth: NativeProviderAuth::GoogleApiKeyHeader,
            body: NativeProviderBody::GeminiGenerateContent,
            model: template.model_id.clone(),
        },
    })
}

pub(crate) fn build_native_provider_request_body_with_tools(
    plan: &NativeProviderRequestPlan,
    messages: &[NativeProviderMessage],
    max_output_tokens: u32,
    tools: &[Value],
) -> Value {
    let system_text = system_text(messages);
    match plan.body {
        NativeProviderBody::OpenAIResponses => {
            let mut body = json!({
                "model": plan.model,
                "input": openai_input_messages(messages),
                "max_output_tokens": max_output_tokens,
                "stream": false,
            });
            if !system_text.is_empty() {
                body["instructions"] = json!(system_text);
            }
            let tools = openai_responses_tools(tools);
            if !tools.is_empty() {
                body["tools"] = json!(tools);
            }
            body
        }
        NativeProviderBody::OpenAIChatCompletions => {
            let mut body = json!({
                "model": plan.model,
                "messages": openai_chat_messages(messages),
                "max_tokens": max_output_tokens,
                "stream": false,
            });
            if !tools.is_empty() {
                body["tools"] = json!(tools);
                body["tool_choice"] = json!("auto");
            }
            body
        }
        NativeProviderBody::AnthropicMessages => {
            let mut body = json!({
                "model": plan.model,
                "max_tokens": max_output_tokens,
                "messages": anthropic_messages(messages),
            });
            if !system_text.is_empty() {
                body["system"] = json!(system_text);
            }
            let tools = anthropic_tools(tools);
            if !tools.is_empty() {
                body["tools"] = json!(tools);
            }
            body
        }
        NativeProviderBody::GeminiGenerateContent => {
            let mut body = json!({
                "contents": gemini_contents(messages),
                "generationConfig": {
                    "maxOutputTokens": max_output_tokens,
                },
            });
            if !system_text.is_empty() {
                body["system_instruction"] = json!({
                    "parts": [{
                        "text": system_text,
                    }]
                });
            }
            let tools = gemini_tools(tools);
            if !tools.is_empty() {
                body["tools"] = json!(tools);
            }
            body
        }
        NativeProviderBody::OllamaChat => {
            let mut body = json!({
                "model": plan.model,
                "messages": ollama_messages(messages),
                "stream": false,
                "options": {
                    "num_predict": max_output_tokens,
                },
            });
            if !tools.is_empty() {
                body["tools"] = json!(tools);
            }
            body
        }
    }
}

#[cfg(test)]
fn build_native_provider_request_body(
    plan: &NativeProviderRequestPlan,
    messages: &[NativeProviderMessage],
    max_output_tokens: u32,
) -> Value {
    build_native_provider_request_body_with_tools(plan, messages, max_output_tokens, &[])
}

pub(crate) fn parse_native_provider_response_text(
    plan: &NativeProviderRequestPlan,
    body: &Value,
) -> Result<String, NativeProviderResponseParseError> {
    let text_parts = match plan.body {
        NativeProviderBody::OpenAIResponses => openai_responses_text(body),
        NativeProviderBody::OpenAIChatCompletions => openai_chat_text(body),
        NativeProviderBody::AnthropicMessages => anthropic_text(body),
        NativeProviderBody::GeminiGenerateContent => gemini_text(body),
        NativeProviderBody::OllamaChat => ollama_chat_text(body),
    };
    join_text_parts(text_parts).ok_or(NativeProviderResponseParseError::MissingText)
}

pub(crate) fn parse_native_provider_tool_calls(
    plan: &NativeProviderRequestPlan,
    body: &Value,
) -> Vec<NativeProviderToolCall> {
    match plan.body {
        NativeProviderBody::OpenAIResponses => openai_responses_tool_calls(body),
        NativeProviderBody::OpenAIChatCompletions => openai_chat_tool_calls(body),
        NativeProviderBody::AnthropicMessages => anthropic_tool_calls(body),
        NativeProviderBody::GeminiGenerateContent => gemini_tool_calls(body),
        NativeProviderBody::OllamaChat => ollama_chat_tool_calls(body),
    }
}

pub(crate) fn build_native_provider_http_request_with_tools(
    plan: &NativeProviderRequestPlan,
    api_key: &str,
    messages: &[NativeProviderMessage],
    max_output_tokens: u32,
    tools: &[Value],
) -> Result<NativeProviderHttpRequest, NativeProviderHttpRequestError> {
    let api_key = api_key.trim();
    if api_key.is_empty() && native_provider_auth_requires_key(plan.auth) {
        return Err(NativeProviderHttpRequestError::MissingApiKey);
    }

    let mut headers = vec![NativeProviderHttpHeader::new(
        "content-type",
        "application/json",
    )];
    headers.extend(auth_headers(plan.auth, api_key));

    Ok(NativeProviderHttpRequest {
        url: plan.url.clone(),
        headers,
        body: build_native_provider_request_body_with_tools(
            plan,
            messages,
            max_output_tokens,
            tools,
        ),
    })
}

#[cfg(test)]
fn build_native_provider_http_request(
    plan: &NativeProviderRequestPlan,
    api_key: &str,
    messages: &[NativeProviderMessage],
    max_output_tokens: u32,
) -> Result<NativeProviderHttpRequest, NativeProviderHttpRequestError> {
    build_native_provider_http_request_with_tools(plan, api_key, messages, max_output_tokens, &[])
}

pub(crate) fn prepare_native_provider_http_request_with_tools(
    template: &ProviderTemplate,
    api_keys: &ApiKeys,
    messages: &[NativeProviderMessage],
    max_output_tokens: u32,
    tools: &[Value],
) -> Result<NativeProviderPreparedRequest, NativeProviderPrepareError> {
    let plan = plan_native_provider_request(template).map_err(NativeProviderPrepareError::Plan)?;
    let api_key = api_key_for_provider_template(api_keys, template)
        .map(|key| native_provider_api_key_value(template, key))
        .unwrap_or_default();
    let request = build_native_provider_http_request_with_tools(
        &plan,
        &api_key,
        messages,
        max_output_tokens,
        tools,
    )
    .map_err(|error| match error {
        NativeProviderHttpRequestError::MissingApiKey => NativeProviderPrepareError::MissingApiKey,
    })?;

    Ok(NativeProviderPreparedRequest { plan, request })
}

#[cfg(test)]
fn prepare_native_provider_http_request(
    template: &ProviderTemplate,
    api_keys: &ApiKeys,
    messages: &[NativeProviderMessage],
    max_output_tokens: u32,
) -> Result<NativeProviderPreparedRequest, NativeProviderPrepareError> {
    prepare_native_provider_http_request_with_tools(
        template,
        api_keys,
        messages,
        max_output_tokens,
        &[],
    )
}

#[cfg(test)]
async fn execute_native_provider_http_request(
    client: &reqwest::Client,
    prepared: &NativeProviderPreparedRequest,
) -> Result<String, NativeProviderExecuteError> {
    let body = execute_native_provider_http_json(client, prepared).await?;
    parse_native_provider_response_text(&prepared.plan, &body)
        .map_err(NativeProviderExecuteError::ParseResponse)
}

pub(crate) async fn execute_native_provider_http_json(
    client: &reqwest::Client,
    prepared: &NativeProviderPreparedRequest,
) -> Result<Value, NativeProviderExecuteError> {
    // Serialize the body and attach it as raw bytes rather than using reqwest's
    // `.json()`. `.json()` appends its own `Content-Type: application/json`
    // header, which would duplicate the explicit `content-type` header already
    // present in `prepared.request.headers`. Strict provider gateways (notably
    // Sakana/Fugu) reject a request with two Content-Type headers as a generic
    // `422 Validation Error`; lenient ones (e.g. Ollama Cloud) tolerate it,
    // which is why this only surfaced on some providers. Setting the body bytes
    // directly lets the single explicit `content-type` header below stand.
    let body_bytes = serde_json::to_vec(&prepared.request.body)
        .map_err(|error| NativeProviderExecuteError::Transport(error.to_string()))?;
    let mut request = client.post(&prepared.request.url).body(body_bytes);
    for header in &prepared.request.headers {
        request = request.header(header.name.as_str(), header.value.as_str());
    }

    let response = request
        .send()
        .await
        .map_err(|error| NativeProviderExecuteError::Transport(error.to_string()))?;
    let status = response.status();
    let response_text = response
        .text()
        .await
        .map_err(|error| NativeProviderExecuteError::Transport(error.to_string()))?;

    if !status.is_success() {
        return Err(NativeProviderExecuteError::HttpStatus {
            status: status.as_u16(),
            body_preview: redacted_body_preview(&response_text, &prepared.request.headers),
        });
    }

    let body: Value = serde_json::from_str(&response_text)
        .map_err(|error| NativeProviderExecuteError::DecodeJson(error.to_string()))?;
    Ok(body)
}

pub(crate) fn api_key_for_provider_template<'a>(
    api_keys: &'a ApiKeys,
    template: &ProviderTemplate,
) -> Option<&'a str> {
    template.api_key(api_keys)
}

fn native_provider_api_key_value(template: &ProviderTemplate, api_key: &str) -> String {
    if template.provider_id.trim().eq_ignore_ascii_case("ollama")
        && template.protocol == Some(ProviderProtocol::OllamaNative)
    {
        return normalize_ollama_cloud_api_key(api_key);
    }

    api_key.trim().to_string()
}

fn normalize_ollama_cloud_api_key(api_key: &str) -> String {
    let mut value = strip_wrapping_quotes(api_key.trim());

    if let Some((name, key)) = value.split_once('=') {
        let normalized_name = name
            .trim()
            .trim_start_matches("export")
            .trim()
            .trim_start_matches("$env:")
            .trim()
            .to_ascii_uppercase();
        if normalized_name == "OLLAMA_API_KEY" {
            value = strip_wrapping_quotes(key.trim());
        }
    }

    if let Some((name, key)) = value.split_once(':') {
        if name.trim().eq_ignore_ascii_case("authorization") {
            value = strip_wrapping_quotes(key.trim());
        }
    }

    value
        .strip_prefix("Bearer ")
        .or_else(|| value.strip_prefix("bearer "))
        .unwrap_or(value)
        .trim()
        .to_string()
}

fn strip_wrapping_quotes(value: &str) -> &str {
    value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .or_else(|| {
            value
                .strip_prefix('\'')
                .and_then(|value| value.strip_suffix('\''))
        })
        .unwrap_or(value)
}

fn system_text(messages: &[NativeProviderMessage]) -> String {
    messages
        .iter()
        .filter(|message| message.role == NativeProviderMessageRole::System)
        .map(|message| message.content.trim())
        .filter(|content| !content.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn openai_input_messages(messages: &[NativeProviderMessage]) -> Vec<Value> {
    let mut input = Vec::new();

    for message in messages
        .iter()
        .filter(|message| message.role != NativeProviderMessageRole::System)
    {
        if let Some(tool_result) = &message.tool_result {
            input.push(json!({
                "type": "function_call_output",
                "call_id": tool_result.tool_call_id,
                "output": tool_result.content,
            }));
            continue;
        }

        if !message.tool_calls.is_empty() {
            input.extend(message.tool_calls.iter().map(|tool_call| {
                json!({
                    "type": "function_call",
                    "call_id": tool_call.id.clone().unwrap_or_else(|| tool_call.name.clone()),
                    "name": tool_call.name,
                    "arguments": tool_arguments_string(&tool_call.arguments),
                })
            }));
            continue;
        }

        input.push(json!({
            "role": openai_role(message.role),
            "content": message.content,
        }));
    }

    input
}

fn openai_chat_messages(messages: &[NativeProviderMessage]) -> Vec<Value> {
    messages.iter().map(openai_chat_message).collect()
}

fn anthropic_messages(messages: &[NativeProviderMessage]) -> Vec<Value> {
    messages
        .iter()
        .filter(|message| message.role != NativeProviderMessageRole::System)
        .map(anthropic_message)
        .collect()
}

fn gemini_contents(messages: &[NativeProviderMessage]) -> Vec<Value> {
    messages
        .iter()
        .filter(|message| message.role != NativeProviderMessageRole::System)
        .map(gemini_content)
        .collect()
}

fn ollama_messages(messages: &[NativeProviderMessage]) -> Vec<Value> {
    messages.iter().map(ollama_message).collect()
}

fn openai_chat_message(message: &NativeProviderMessage) -> Value {
    if let Some(tool_result) = &message.tool_result {
        return json!({
            "role": "tool",
            "tool_call_id": tool_result.tool_call_id,
            "content": tool_result.content,
        });
    }

    if !message.tool_calls.is_empty() {
        let mut value = json!({
            "role": "assistant",
            "content": if message.content.trim().is_empty() {
                Value::Null
            } else {
                json!(message.content)
            },
            "tool_calls": message.tool_calls.iter().map(|tool_call| {
                json!({
                    "id": tool_call.id.clone().unwrap_or_else(|| tool_call.name.clone()),
                    "type": "function",
                    "function": {
                        "name": tool_call.name,
                        "arguments": tool_arguments_string(&tool_call.arguments),
                    },
                })
            }).collect::<Vec<_>>(),
        });
        if message.content.trim().is_empty() {
            value["content"] = Value::Null;
        }
        return value;
    }

    json!({
        "role": openai_role(message.role),
        "content": message.content,
    })
}

fn anthropic_message(message: &NativeProviderMessage) -> Value {
    if let Some(tool_result) = &message.tool_result {
        return json!({
            "role": "user",
            "content": [{
                "type": "tool_result",
                "tool_use_id": tool_result.tool_call_id,
                "content": tool_result.content,
            }],
        });
    }

    if !message.tool_calls.is_empty() {
        let mut content = Vec::new();
        if !message.content.trim().is_empty() {
            content.push(json!({
                "type": "text",
                "text": message.content,
            }));
        }
        content.extend(message.tool_calls.iter().map(|tool_call| {
            json!({
                "type": "tool_use",
                "id": tool_call.id.clone().unwrap_or_else(|| tool_call.name.clone()),
                "name": tool_call.name,
                "input": tool_arguments_object(&tool_call.arguments),
            })
        }));
        return json!({
            "role": "assistant",
            "content": content,
        });
    }

    json!({
        "role": match message.role {
            NativeProviderMessageRole::Assistant => "assistant",
            NativeProviderMessageRole::System
            | NativeProviderMessageRole::User
            | NativeProviderMessageRole::Tool => "user",
        },
        "content": message.content,
    })
}

fn gemini_content(message: &NativeProviderMessage) -> Value {
    if let Some(tool_result) = &message.tool_result {
        if let Some(tool_name) = &tool_result.tool_name {
            return json!({
                "role": "user",
                "parts": [{
                    "functionResponse": {
                        "name": tool_name,
                        "response": {
                            "content": tool_result.content,
                        },
                    },
                }],
            });
        }

        return json!({
            "role": "user",
            "parts": [{
                "text": format!("Loom tool result for {}:\n{}", tool_result.tool_call_id, tool_result.content),
            }],
        });
    }

    if !message.tool_calls.is_empty() {
        let mut parts = Vec::new();
        if !message.content.trim().is_empty() {
            parts.push(json!({ "text": message.content }));
        }
        parts.extend(message.tool_calls.iter().map(|tool_call| {
            json!({
                "functionCall": {
                    "name": tool_call.name,
                    "args": tool_arguments_object(&tool_call.arguments),
                },
            })
        }));
        return json!({
            "role": "model",
            "parts": parts,
        });
    }

    json!({
        "role": match message.role {
            NativeProviderMessageRole::Assistant => "model",
            NativeProviderMessageRole::System
            | NativeProviderMessageRole::User
            | NativeProviderMessageRole::Tool => "user",
        },
        "parts": [{
            "text": message.content,
        }],
    })
}

fn ollama_message(message: &NativeProviderMessage) -> Value {
    if let Some(tool_result) = &message.tool_result {
        return json!({
            "role": "tool",
            "content": tool_result.content,
        });
    }

    if !message.tool_calls.is_empty() {
        let mut value = json!({
            "role": "assistant",
            "content": message.content,
            "tool_calls": message.tool_calls.iter().map(|tool_call| {
                json!({
                    "function": {
                        "name": tool_call.name,
                        "arguments": tool_arguments_object(&tool_call.arguments),
                    },
                })
            }).collect::<Vec<_>>(),
        });
        if message.content.trim().is_empty() {
            value["content"] = Value::Null;
        }
        return value;
    }

    json!({
        "role": openai_role(message.role),
        "content": message.content,
    })
}

fn openai_responses_tools(tools: &[Value]) -> Vec<Value> {
    tools
        .iter()
        .filter_map(function_tool_definition)
        .map(|definition| {
            json!({
                "type": "function",
                "name": definition.name,
                "description": definition.description,
                "parameters": definition.parameters,
            })
        })
        .collect()
}

fn anthropic_tools(tools: &[Value]) -> Vec<Value> {
    tools
        .iter()
        .filter_map(function_tool_definition)
        .map(|definition| {
            json!({
                "name": definition.name,
                "description": definition.description,
                "input_schema": definition.parameters,
            })
        })
        .collect()
}

fn gemini_tools(tools: &[Value]) -> Vec<Value> {
    let declarations = tools
        .iter()
        .filter_map(function_tool_definition)
        .map(|definition| {
            json!({
                "name": definition.name,
                "description": definition.description,
                "parameters": definition.parameters,
            })
        })
        .collect::<Vec<_>>();

    if declarations.is_empty() {
        Vec::new()
    } else {
        vec![json!({ "functionDeclarations": declarations })]
    }
}

struct NativeProviderToolDefinition {
    name: String,
    description: String,
    parameters: Value,
}

fn function_tool_definition(tool: &Value) -> Option<NativeProviderToolDefinition> {
    let function = tool.get("function")?;
    Some(NativeProviderToolDefinition {
        name: function.get("name")?.as_str()?.to_string(),
        description: function
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        parameters: function
            .get("parameters")
            .cloned()
            .unwrap_or_else(|| json!({ "type": "object", "properties": {} })),
    })
}

fn openai_role(role: NativeProviderMessageRole) -> &'static str {
    match role {
        NativeProviderMessageRole::System => "system",
        NativeProviderMessageRole::User => "user",
        NativeProviderMessageRole::Assistant => "assistant",
        NativeProviderMessageRole::Tool => "tool",
    }
}

fn tool_arguments_string(arguments: &Value) -> String {
    match arguments {
        Value::String(arguments) => arguments.clone(),
        arguments => serde_json::to_string(arguments).unwrap_or_else(|_| "{}".to_string()),
    }
}

fn tool_arguments_object(arguments: &Value) -> Value {
    match arguments {
        Value::Object(_) => arguments.clone(),
        Value::Null => json!({}),
        arguments => json!({ "value": arguments }),
    }
}

fn auth_headers(auth: NativeProviderAuth, api_key: &str) -> Vec<NativeProviderHttpHeader> {
    match auth {
        NativeProviderAuth::Bearer => vec![NativeProviderHttpHeader::new(
            "authorization",
            format!("Bearer {api_key}"),
        )],
        NativeProviderAuth::OptionalBearer if api_key.trim().is_empty() => Vec::new(),
        NativeProviderAuth::OptionalBearer => vec![NativeProviderHttpHeader::new(
            "authorization",
            format!("Bearer {api_key}"),
        )],
        NativeProviderAuth::AnthropicApiKey { version } => vec![
            NativeProviderHttpHeader::new("x-api-key", api_key),
            NativeProviderHttpHeader::new("anthropic-version", version),
        ],
        NativeProviderAuth::GoogleApiKeyHeader => {
            vec![NativeProviderHttpHeader::new("x-goog-api-key", api_key)]
        }
    }
}

fn native_provider_auth_requires_key(auth: NativeProviderAuth) -> bool {
    !matches!(auth, NativeProviderAuth::OptionalBearer)
}

fn is_sensitive_header(name: &str) -> bool {
    name.eq_ignore_ascii_case("authorization")
        || name.eq_ignore_ascii_case("x-api-key")
        || name.eq_ignore_ascii_case("x-goog-api-key")
}

fn redacted_body_preview(body: &str, headers: &[NativeProviderHttpHeader]) -> String {
    const MAX_PREVIEW_CHARS: usize = 2000;

    let mut preview = body.chars().take(MAX_PREVIEW_CHARS).collect::<String>();
    if body.chars().count() > MAX_PREVIEW_CHARS {
        preview.push_str("...");
    }

    for header in headers {
        if !is_sensitive_header(&header.name) {
            continue;
        }
        let value = header.value.trim();
        if value.is_empty() {
            continue;
        }
        preview = preview.replace(value, "<redacted>");
        if let Some(token) = value.strip_prefix("Bearer ") {
            preview = preview.replace(token, "<redacted>");
        }
    }
    preview
}

fn openai_responses_text(body: &Value) -> Vec<&str> {
    let mut text_parts = Vec::new();
    if let Some(output_text) = body.get("output_text").and_then(Value::as_str) {
        if !output_text.trim().is_empty() {
            return vec![output_text];
        }
    }
    if let Some(output) = body.get("output").and_then(Value::as_array) {
        for output_item in output {
            if let Some(content) = output_item.get("content").and_then(Value::as_array) {
                for part in content {
                    if matches!(
                        part.get("type").and_then(Value::as_str),
                        Some("output_text" | "text")
                    ) {
                        if let Some(text) = part.get("text").and_then(Value::as_str) {
                            text_parts.push(text);
                        }
                    }
                }
            }
        }
    }
    text_parts
}

fn openai_chat_text(body: &Value) -> Vec<&str> {
    body.get("choices")
        .and_then(Value::as_array)
        .map(|choices| {
            choices
                .iter()
                .filter_map(|choice| {
                    choice
                        .get("message")
                        .and_then(|message| message.get("content"))
                        .and_then(Value::as_str)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn anthropic_text(body: &Value) -> Vec<&str> {
    body.get("content")
        .and_then(Value::as_array)
        .map(|content| {
            content
                .iter()
                .filter(|part| {
                    matches!(
                        part.get("type").and_then(Value::as_str),
                        Some("text") | None
                    )
                })
                .filter_map(|part| part.get("text").and_then(Value::as_str))
                .collect()
        })
        .unwrap_or_default()
}

fn gemini_text(body: &Value) -> Vec<&str> {
    let mut text_parts = Vec::new();
    if let Some(candidates) = body.get("candidates").and_then(Value::as_array) {
        for candidate in candidates {
            if let Some(parts) = candidate
                .get("content")
                .and_then(|content| content.get("parts"))
                .and_then(Value::as_array)
            {
                for part in parts {
                    if let Some(text) = part.get("text").and_then(Value::as_str) {
                        text_parts.push(text);
                    }
                }
            }
        }
    }
    text_parts
}

fn ollama_chat_text(body: &Value) -> Vec<&str> {
    body.get("message")
        .and_then(|message| message.get("content"))
        .and_then(Value::as_str)
        .map(|text| vec![text])
        .unwrap_or_default()
}

fn openai_responses_tool_calls(body: &Value) -> Vec<NativeProviderToolCall> {
    body.get("output")
        .and_then(Value::as_array)
        .map(|output| {
            output
                .iter()
                .filter(|item| {
                    matches!(
                        item.get("type").and_then(Value::as_str),
                        Some("function_call")
                    )
                })
                .filter_map(|item| {
                    let name = item.get("name").and_then(Value::as_str)?;
                    Some(NativeProviderToolCall {
                        id: item
                            .get("call_id")
                            .or_else(|| item.get("id"))
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        name: name.to_string(),
                        arguments: parse_tool_arguments(item.get("arguments")),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn openai_chat_tool_calls(body: &Value) -> Vec<NativeProviderToolCall> {
    body.get("choices")
        .and_then(Value::as_array)
        .map(|choices| {
            choices
                .iter()
                .flat_map(|choice| {
                    choice
                        .get("message")
                        .and_then(|message| message.get("tool_calls"))
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                })
                .filter_map(|tool_call| {
                    let function = tool_call.get("function")?;
                    let name = function.get("name").and_then(Value::as_str)?;
                    Some(NativeProviderToolCall {
                        id: tool_call
                            .get("id")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        name: name.to_string(),
                        arguments: parse_tool_arguments(function.get("arguments")),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn anthropic_tool_calls(body: &Value) -> Vec<NativeProviderToolCall> {
    body.get("content")
        .and_then(Value::as_array)
        .map(|content| {
            content
                .iter()
                .filter(|part| matches!(part.get("type").and_then(Value::as_str), Some("tool_use")))
                .filter_map(|part| {
                    let name = part.get("name").and_then(Value::as_str)?;
                    Some(NativeProviderToolCall {
                        id: part.get("id").and_then(Value::as_str).map(str::to_string),
                        name: name.to_string(),
                        arguments: part.get("input").cloned().unwrap_or(Value::Null),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn gemini_tool_calls(body: &Value) -> Vec<NativeProviderToolCall> {
    let mut tool_calls = Vec::new();
    if let Some(candidates) = body.get("candidates").and_then(Value::as_array) {
        for candidate in candidates {
            if let Some(parts) = candidate
                .get("content")
                .and_then(|content| content.get("parts"))
                .and_then(Value::as_array)
            {
                for part in parts {
                    let Some(function_call) = part.get("functionCall") else {
                        continue;
                    };
                    let Some(name) = function_call.get("name").and_then(Value::as_str) else {
                        continue;
                    };
                    tool_calls.push(NativeProviderToolCall {
                        id: function_call
                            .get("id")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        name: name.to_string(),
                        arguments: function_call.get("args").cloned().unwrap_or(Value::Null),
                    });
                }
            }
        }
    }
    tool_calls
}

fn ollama_chat_tool_calls(body: &Value) -> Vec<NativeProviderToolCall> {
    body.get("message")
        .and_then(|message| message.get("tool_calls"))
        .and_then(Value::as_array)
        .map(|tool_calls| {
            tool_calls
                .iter()
                .filter_map(|tool_call| {
                    let function = tool_call.get("function")?;
                    let name = function.get("name").and_then(Value::as_str)?;
                    Some(NativeProviderToolCall {
                        id: tool_call
                            .get("id")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        name: name.to_string(),
                        arguments: parse_tool_arguments(function.get("arguments")),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_tool_arguments(arguments: Option<&Value>) -> Value {
    match arguments {
        Some(Value::String(arguments)) => {
            serde_json::from_str(arguments).unwrap_or_else(|_| Value::String(arguments.clone()))
        }
        Some(arguments) => arguments.clone(),
        None => Value::Null,
    }
}

fn join_text_parts(text_parts: Vec<&str>) -> Option<String> {
    let text = text_parts
        .into_iter()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn append_path(base_url: &str, path: &str) -> String {
    let base_url = base_url.trim_end_matches('/');
    let path = path.trim_start_matches('/');
    if base_url.ends_with(path) {
        base_url.to_string()
    } else {
        format!("{base_url}/{path}")
    }
}

fn ollama_native_request_model_id(model_id: &str) -> String {
    model_id
        .trim()
        .strip_suffix("-cloud")
        .unwrap_or_else(|| model_id.trim())
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::provider_templates::{
        ProviderTemplate, ProviderTemplateCapabilities, ProviderTemplateKind,
    };
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    #[tokio::test]
    async fn execute_sends_exactly_one_content_type_header() {
        // Regression: the executor must not duplicate the Content-Type header.
        // Using reqwest `.json()` *in addition to* the explicit `content-type`
        // header sent two Content-Type headers, which strict provider gateways
        // (notably Sakana/Fugu) reject with a generic 422 "Validation Error".
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 8192];
            let n = stream.read(&mut buf).unwrap();
            let request = String::from_utf8_lossy(&buf[..n]).into_owned();
            let body = r#"{"choices":[{"message":{"role":"assistant","content":"ok"}}]}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).unwrap();
            stream.flush().ok();
            request
        });

        let url = format!("http://{addr}/chat/completions");
        let prepared = NativeProviderPreparedRequest {
            plan: NativeProviderRequestPlan {
                protocol: ProviderProtocol::OpenAICompatible,
                url: url.clone(),
                auth: NativeProviderAuth::Bearer,
                body: NativeProviderBody::OpenAIChatCompletions,
                model: "fugu".to_string(),
            },
            request: NativeProviderHttpRequest {
                url,
                headers: vec![
                    NativeProviderHttpHeader::new("content-type", "application/json"),
                    NativeProviderHttpHeader::new("authorization", "Bearer test-key"),
                ],
                body: serde_json::json!({"model": "fugu", "messages": [], "stream": false}),
            },
        };

        let client = native_provider_http_client();
        let _ = execute_native_provider_http_json(&client, &prepared).await;

        let request = server.join().unwrap();
        let content_type_headers = request
            .to_ascii_lowercase()
            .matches("content-type:")
            .count();
        assert_eq!(
            content_type_headers, 1,
            "exactly one Content-Type header must be sent, got {content_type_headers}:\n{request}"
        );
    }

    fn template(
        provider_id: &str,
        model_id: &str,
        protocol: Option<ProviderProtocol>,
    ) -> ProviderTemplate {
        ProviderTemplate {
            id: format!("api_key:{provider_id}:{model_id}"),
            provider_id: provider_id.to_string(),
            provider_name: provider_id.to_string(),
            model_id: model_id.to_string(),
            model_name: model_id.to_string(),
            kind: ProviderTemplateKind::ApiKey,
            endpoint: None,
            docs_url: None,
            protocol,
            capabilities: ProviderTemplateCapabilities::default(),
        }
    }

    fn response_plan(body: NativeProviderBody) -> NativeProviderRequestPlan {
        NativeProviderRequestPlan {
            protocol: match body {
                NativeProviderBody::OpenAIResponses => ProviderProtocol::OpenAIResponses,
                NativeProviderBody::OpenAIChatCompletions => {
                    ProviderProtocol::OpenAIChatCompletions
                }
                NativeProviderBody::AnthropicMessages => ProviderProtocol::AnthropicMessages,
                NativeProviderBody::GeminiGenerateContent => {
                    ProviderProtocol::GeminiGenerateContent
                }
                NativeProviderBody::OllamaChat => ProviderProtocol::OllamaNative,
            },
            url: "https://example.com".to_string(),
            auth: match body {
                NativeProviderBody::AnthropicMessages => NativeProviderAuth::AnthropicApiKey {
                    version: "2023-06-01",
                },
                NativeProviderBody::GeminiGenerateContent => NativeProviderAuth::GoogleApiKeyHeader,
                NativeProviderBody::OllamaChat => NativeProviderAuth::Bearer,
                NativeProviderBody::OpenAIResponses | NativeProviderBody::OpenAIChatCompletions => {
                    NativeProviderAuth::Bearer
                }
            },
            body,
            model: "test-model".to_string(),
        }
    }

    fn sample_parameters() -> Value {
        json!({
            "type": "object",
            "properties": {
                "command": { "type": "string" }
            },
            "required": ["command"],
        })
    }

    fn sample_chat_tool() -> Value {
        json!({
            "type": "function",
            "function": {
                "name": "run_shell_command",
                "description": "Run a command",
                "parameters": sample_parameters(),
            }
        })
    }

    fn spawn_http_response(status: &str, body: &str) -> (String, Arc<Mutex<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind test server");
        let url = format!("http://{}", listener.local_addr().expect("local addr"));
        let captured_request = Arc::new(Mutex::new(String::new()));
        let captured_request_for_thread = captured_request.clone();
        let status = status.to_string();
        let body = body.to_string();

        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept request");
            let mut buffer = [0; 8192];
            let bytes_read = stream.read(&mut buffer).expect("read request");
            *captured_request_for_thread
                .lock()
                .expect("captured request") =
                String::from_utf8_lossy(&buffer[..bytes_read]).to_string();

            let response = format!(
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            stream
                .write_all(response.as_bytes())
                .expect("write response");
        });

        (url, captured_request)
    }

    fn prepared_request(
        body: NativeProviderBody,
        url: String,
        api_key: &str,
    ) -> NativeProviderPreparedRequest {
        let mut plan = response_plan(body);
        plan.url = url;
        let request = build_native_provider_http_request(
            &plan,
            api_key,
            &[NativeProviderMessage::user("Hello")],
            128,
        )
        .expect("request");

        NativeProviderPreparedRequest { plan, request }
    }

    #[test]
    fn plans_anthropic_messages_from_explicit_protocol() {
        let template = template(
            "anthropic",
            "claude-sonnet-4-5",
            Some(ProviderProtocol::AnthropicMessages),
        );

        let plan = plan_native_provider_request(&template).expect("plan");

        assert_eq!(plan.url, "https://api.anthropic.com/v1/messages");
        assert_eq!(
            plan.auth,
            NativeProviderAuth::AnthropicApiKey {
                version: "2023-06-01"
            }
        );
        assert_eq!(plan.body, NativeProviderBody::AnthropicMessages);
    }

    #[test]
    fn plans_gemini_generate_content_from_explicit_protocol() {
        let template = template(
            "google",
            "gemini-2.5-flash",
            Some(ProviderProtocol::GeminiGenerateContent),
        );

        let plan = plan_native_provider_request(&template).expect("plan");

        assert_eq!(
            plan.url,
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent"
        );
        assert_eq!(plan.auth, NativeProviderAuth::GoogleApiKeyHeader);
        assert_eq!(plan.body, NativeProviderBody::GeminiGenerateContent);
    }

    #[test]
    fn plans_deepseek_chat_without_adding_openai_v1() {
        let template = template(
            "deepseek",
            "deepseek-chat",
            Some(ProviderProtocol::DeepSeekChatCompletions),
        );

        let plan = plan_native_provider_request(&template).expect("plan");

        assert_eq!(plan.url, "https://api.deepseek.com/chat/completions");
        assert_eq!(plan.auth, NativeProviderAuth::Bearer);
        assert_eq!(plan.body, NativeProviderBody::OpenAIChatCompletions);
    }

    #[test]
    fn plans_known_openai_compatible_provider_default_endpoint() {
        let template = template(
            "openrouter",
            "anthropic/claude-sonnet-4-5",
            Some(ProviderProtocol::OpenAICompatible),
        );

        let plan = plan_native_provider_request(&template).expect("plan");

        assert_eq!(plan.url, "https://openrouter.ai/api/v1/chat/completions");
        assert_eq!(plan.auth, NativeProviderAuth::Bearer);
        assert_eq!(plan.body, NativeProviderBody::OpenAIChatCompletions);
    }

    #[test]
    fn plans_ollama_with_optional_bearer_auth() {
        let template = template(
            "ollama",
            "qwen2.5-coder:7b",
            Some(ProviderProtocol::OllamaOpenAICompatible),
        );

        let plan = plan_native_provider_request(&template).expect("plan");

        assert_eq!(plan.url, "http://localhost:11434/v1/chat/completions");
        assert_eq!(plan.auth, NativeProviderAuth::OptionalBearer);
        assert_eq!(plan.body, NativeProviderBody::OpenAIChatCompletions);
    }

    #[test]
    fn plans_ollama_cloud_native_chat_from_discovered_endpoint() {
        let mut template = template(
            "ollama",
            "gpt-oss:120b-cloud",
            Some(ProviderProtocol::OllamaNative),
        );
        template.endpoint = Some("https://ollama.com/api".to_string());

        let plan = plan_native_provider_request(&template).expect("plan");

        assert_eq!(plan.url, "https://ollama.com/api/chat");
        assert_eq!(plan.auth, NativeProviderAuth::Bearer);
        assert_eq!(plan.body, NativeProviderBody::OllamaChat);
        assert_eq!(plan.model, "gpt-oss:120b");
    }

    #[test]
    fn does_not_guess_protocol_when_template_lacks_metadata() {
        let template = template("anthropic", "claude-sonnet-4-5", None);

        assert_eq!(
            plan_native_provider_request(&template),
            Err(NativeProviderPlanError::MissingProtocol)
        );
    }

    #[test]
    fn openai_compatible_provider_without_endpoint_is_not_planned() {
        let template = template(
            "custom-openai-compatible",
            "custom-model",
            Some(ProviderProtocol::OpenAICompatible),
        );

        assert_eq!(
            plan_native_provider_request(&template),
            Err(NativeProviderPlanError::MissingEndpoint)
        );
    }

    #[test]
    fn builds_openai_chat_body_with_system_messages_inline() {
        let plan = NativeProviderRequestPlan {
            protocol: ProviderProtocol::DeepSeekChatCompletions,
            url: "https://api.deepseek.com/chat/completions".to_string(),
            auth: NativeProviderAuth::Bearer,
            body: NativeProviderBody::OpenAIChatCompletions,
            model: "deepseek-chat".to_string(),
        };

        let body = build_native_provider_request_body(
            &plan,
            &[
                NativeProviderMessage::system("Be terse."),
                NativeProviderMessage::user("Explain status."),
            ],
            512,
        );

        assert_eq!(
            body,
            json!({
                "model": "deepseek-chat",
                "messages": [
                    {"role": "system", "content": "Be terse."},
                    {"role": "user", "content": "Explain status."},
                ],
                "max_tokens": 512,
                "stream": false,
            })
        );
    }

    #[test]
    fn builds_openai_responses_body_with_separate_instructions() {
        let plan = NativeProviderRequestPlan {
            protocol: ProviderProtocol::OpenAIResponses,
            url: "https://api.openai.com/v1/responses".to_string(),
            auth: NativeProviderAuth::Bearer,
            body: NativeProviderBody::OpenAIResponses,
            model: "gpt-5-mini".to_string(),
        };

        let body = build_native_provider_request_body(
            &plan,
            &[
                NativeProviderMessage::system("Use Loom tools carefully."),
                NativeProviderMessage::assistant("Previous answer."),
                NativeProviderMessage::user("Continue."),
            ],
            1024,
        );

        assert_eq!(
            body,
            json!({
                "model": "gpt-5-mini",
                "instructions": "Use Loom tools carefully.",
                "input": [
                    {"role": "assistant", "content": "Previous answer."},
                    {"role": "user", "content": "Continue."},
                ],
                "max_output_tokens": 1024,
                "stream": false,
            })
        );
    }

    #[test]
    fn builds_anthropic_body_with_system_field() {
        let plan = NativeProviderRequestPlan {
            protocol: ProviderProtocol::AnthropicMessages,
            url: "https://api.anthropic.com/v1/messages".to_string(),
            auth: NativeProviderAuth::AnthropicApiKey {
                version: "2023-06-01",
            },
            body: NativeProviderBody::AnthropicMessages,
            model: "claude-sonnet-4-5".to_string(),
        };

        let body = build_native_provider_request_body(
            &plan,
            &[
                NativeProviderMessage::system("First rule."),
                NativeProviderMessage::system("Second rule."),
                NativeProviderMessage::user("Draft a plan."),
                NativeProviderMessage::assistant("Plan drafted."),
            ],
            2048,
        );

        assert_eq!(
            body,
            json!({
                "model": "claude-sonnet-4-5",
                "max_tokens": 2048,
                "system": "First rule.\n\nSecond rule.",
                "messages": [
                    {"role": "user", "content": "Draft a plan."},
                    {"role": "assistant", "content": "Plan drafted."},
                ],
            })
        );
    }

    #[test]
    fn builds_gemini_body_with_model_role_and_system_instruction() {
        let plan = NativeProviderRequestPlan {
            protocol: ProviderProtocol::GeminiGenerateContent,
            url: "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent"
                .to_string(),
            auth: NativeProviderAuth::GoogleApiKeyHeader,
            body: NativeProviderBody::GeminiGenerateContent,
            model: "gemini-2.5-flash".to_string(),
        };

        let body = build_native_provider_request_body(
            &plan,
            &[
                NativeProviderMessage::system("Prefer concise output."),
                NativeProviderMessage::user("Summarize."),
                NativeProviderMessage::assistant("Summary."),
            ],
            256,
        );

        assert_eq!(
            body,
            json!({
                "system_instruction": {
                    "parts": [{"text": "Prefer concise output."}]
                },
                "contents": [
                    {"role": "user", "parts": [{"text": "Summarize."}]},
                    {"role": "model", "parts": [{"text": "Summary."}]},
                ],
                "generationConfig": {
                    "maxOutputTokens": 256,
                },
            })
        );
    }

    #[test]
    fn builds_ollama_native_chat_body() {
        let plan = NativeProviderRequestPlan {
            protocol: ProviderProtocol::OllamaNative,
            url: "https://ollama.com/api/chat".to_string(),
            auth: NativeProviderAuth::Bearer,
            body: NativeProviderBody::OllamaChat,
            model: "gpt-oss:120b-cloud".to_string(),
        };

        let body = build_native_provider_request_body(
            &plan,
            &[
                NativeProviderMessage::system("Be terse."),
                NativeProviderMessage::user("Say hello."),
            ],
            512,
        );

        assert_eq!(
            body,
            json!({
                "model": "gpt-oss:120b-cloud",
                "messages": [
                    {"role": "system", "content": "Be terse."},
                    {"role": "user", "content": "Say hello."},
                ],
                "stream": false,
                "options": {
                    "num_predict": 512,
                },
            })
        );
    }

    #[test]
    fn omits_empty_provider_specific_system_fields() {
        let anthropic_plan = NativeProviderRequestPlan {
            protocol: ProviderProtocol::AnthropicMessages,
            url: "https://api.anthropic.com/v1/messages".to_string(),
            auth: NativeProviderAuth::AnthropicApiKey {
                version: "2023-06-01",
            },
            body: NativeProviderBody::AnthropicMessages,
            model: "claude-sonnet-4-5".to_string(),
        };
        let gemini_plan = NativeProviderRequestPlan {
            protocol: ProviderProtocol::GeminiGenerateContent,
            url: "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent"
                .to_string(),
            auth: NativeProviderAuth::GoogleApiKeyHeader,
            body: NativeProviderBody::GeminiGenerateContent,
            model: "gemini-2.5-flash".to_string(),
        };

        let messages = [NativeProviderMessage::user("Hello")];

        assert_eq!(
            build_native_provider_request_body(&anthropic_plan, &messages, 128).get("system"),
            None
        );
        assert_eq!(
            build_native_provider_request_body(&gemini_plan, &messages, 128)
                .get("system_instruction"),
            None
        );
    }

    #[test]
    fn adds_openai_responses_tool_schema() {
        let plan = response_plan(NativeProviderBody::OpenAIResponses);
        let body = build_native_provider_request_body_with_tools(
            &plan,
            &[NativeProviderMessage::user("Hello")],
            128,
            &[sample_chat_tool()],
        );

        assert_eq!(
            body["tools"],
            json!([{
                "type": "function",
                "name": "run_shell_command",
                "description": "Run a command",
                "parameters": sample_parameters(),
            }])
        );
    }

    #[test]
    fn adds_openai_chat_tool_schema() {
        let plan = response_plan(NativeProviderBody::OpenAIChatCompletions);
        let tool = sample_chat_tool();
        let body = build_native_provider_request_body_with_tools(
            &plan,
            &[NativeProviderMessage::user("Hello")],
            128,
            std::slice::from_ref(&tool),
        );

        assert_eq!(body["tools"], json!([tool]));
        assert_eq!(body["tool_choice"], json!("auto"));
    }

    #[test]
    fn adds_anthropic_tool_schema() {
        let plan = response_plan(NativeProviderBody::AnthropicMessages);
        let body = build_native_provider_request_body_with_tools(
            &plan,
            &[NativeProviderMessage::user("Hello")],
            128,
            &[sample_chat_tool()],
        );

        assert_eq!(
            body["tools"],
            json!([{
                "name": "run_shell_command",
                "description": "Run a command",
                "input_schema": sample_parameters(),
            }])
        );
    }

    #[test]
    fn adds_gemini_tool_schema() {
        let plan = response_plan(NativeProviderBody::GeminiGenerateContent);
        let body = build_native_provider_request_body_with_tools(
            &plan,
            &[NativeProviderMessage::user("Hello")],
            128,
            &[sample_chat_tool()],
        );

        assert_eq!(
            body["tools"],
            json!([{
                "functionDeclarations": [{
                    "name": "run_shell_command",
                    "description": "Run a command",
                    "parameters": sample_parameters(),
                }]
            }])
        );
    }

    #[test]
    fn builds_openai_responses_tool_continuation_items() {
        let plan = response_plan(NativeProviderBody::OpenAIResponses);
        let body = build_native_provider_request_body(
            &plan,
            &[
                NativeProviderMessage::assistant_tool_call(
                    "call-1",
                    "run_shell_command",
                    json!({"command": "git status"}),
                ),
                NativeProviderMessage::tool_result(
                    "call-1",
                    Some("run_shell_command".to_string()),
                    "clean",
                ),
            ],
            128,
        );

        assert_eq!(
            body["input"],
            json!([
                {
                    "type": "function_call",
                    "call_id": "call-1",
                    "name": "run_shell_command",
                    "arguments": "{\"command\":\"git status\"}",
                },
                {
                    "type": "function_call_output",
                    "call_id": "call-1",
                    "output": "clean",
                },
            ])
        );
    }

    #[test]
    fn builds_openai_chat_tool_continuation_messages() {
        let plan = response_plan(NativeProviderBody::OpenAIChatCompletions);
        let body = build_native_provider_request_body(
            &plan,
            &[
                NativeProviderMessage::assistant_tool_call(
                    "call-2",
                    "grep",
                    json!({"pattern": "TODO"}),
                ),
                NativeProviderMessage::tool_result("call-2", Some("grep".to_string()), "2 hits"),
            ],
            128,
        );

        assert_eq!(
            body["messages"],
            json!([
                {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{
                        "id": "call-2",
                        "type": "function",
                        "function": {
                            "name": "grep",
                            "arguments": "{\"pattern\":\"TODO\"}",
                        },
                    }],
                },
                {
                    "role": "tool",
                    "tool_call_id": "call-2",
                    "content": "2 hits",
                },
            ])
        );
    }

    #[test]
    fn builds_anthropic_tool_continuation_messages() {
        let plan = response_plan(NativeProviderBody::AnthropicMessages);
        let body = build_native_provider_request_body(
            &plan,
            &[
                NativeProviderMessage::assistant_tool_call(
                    "toolu_1",
                    "read_files",
                    json!({"files": ["README.md"]}),
                ),
                NativeProviderMessage::tool_result(
                    "toolu_1",
                    Some("read_files".to_string()),
                    "README content",
                ),
            ],
            128,
        );

        assert_eq!(
            body["messages"],
            json!([
                {
                    "role": "assistant",
                    "content": [{
                        "type": "tool_use",
                        "id": "toolu_1",
                        "name": "read_files",
                        "input": {"files": ["README.md"]},
                    }],
                },
                {
                    "role": "user",
                    "content": [{
                        "type": "tool_result",
                        "tool_use_id": "toolu_1",
                        "content": "README content",
                    }],
                },
            ])
        );
    }

    #[test]
    fn builds_gemini_tool_continuation_contents() {
        let plan = response_plan(NativeProviderBody::GeminiGenerateContent);
        let body = build_native_provider_request_body(
            &plan,
            &[
                NativeProviderMessage::assistant_tool_call(
                    "gemini-call",
                    "file_glob",
                    json!({"patterns": ["*.rs"]}),
                ),
                NativeProviderMessage::tool_result(
                    "gemini-call",
                    Some("file_glob".to_string()),
                    "main.rs",
                ),
            ],
            128,
        );

        assert_eq!(
            body["contents"],
            json!([
                {
                    "role": "model",
                    "parts": [{
                        "functionCall": {
                            "name": "file_glob",
                            "args": {"patterns": ["*.rs"]},
                        },
                    }],
                },
                {
                    "role": "user",
                    "parts": [{
                        "functionResponse": {
                            "name": "file_glob",
                            "response": {
                                "content": "main.rs",
                            },
                        },
                    }],
                },
            ])
        );
    }

    #[test]
    fn parses_openai_responses_output_text() {
        let body = json!({
            "output_text": "Direct output.",
            "output": [{
                "type": "message",
                "content": [{"type": "output_text", "text": "Duplicate path."}]
            }]
        });

        assert_eq!(
            parse_native_provider_response_text(
                &response_plan(NativeProviderBody::OpenAIResponses),
                &body,
            ),
            Ok("Direct output.".to_string())
        );
    }

    #[test]
    fn parses_openai_responses_output_parts_when_no_convenience_text() {
        let body = json!({
            "output": [{
                "type": "message",
                "content": [
                    {"type": "output_text", "text": "First."},
                    {"type": "output_text", "text": "Second."}
                ]
            }]
        });

        assert_eq!(
            parse_native_provider_response_text(
                &response_plan(NativeProviderBody::OpenAIResponses),
                &body,
            ),
            Ok("First.\nSecond.".to_string())
        );
    }

    #[test]
    fn parses_openai_chat_response_text() {
        let body = json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": "Chat text."
                }
            }]
        });

        assert_eq!(
            parse_native_provider_response_text(
                &response_plan(NativeProviderBody::OpenAIChatCompletions),
                &body,
            ),
            Ok("Chat text.".to_string())
        );
    }

    #[test]
    fn parses_anthropic_response_text_blocks() {
        let body = json!({
            "type": "message",
            "content": [
                {"type": "text", "text": "One."},
                {"type": "text", "text": "Two."}
            ]
        });

        assert_eq!(
            parse_native_provider_response_text(
                &response_plan(NativeProviderBody::AnthropicMessages),
                &body,
            ),
            Ok("One.\nTwo.".to_string())
        );
    }

    #[test]
    fn parses_gemini_response_text_parts() {
        let body = json!({
            "candidates": [{
                "content": {
                    "parts": [
                        {"text": "Gemini"},
                        {"text": "text."}
                    ]
                }
            }]
        });

        assert_eq!(
            parse_native_provider_response_text(
                &response_plan(NativeProviderBody::GeminiGenerateContent),
                &body,
            ),
            Ok("Gemini\ntext.".to_string())
        );
    }

    #[test]
    fn parses_ollama_native_response_text() {
        let body = json!({
            "model": "gpt-oss:120b-cloud",
            "message": {
                "role": "assistant",
                "content": "Hello from Ollama Cloud."
            },
            "done": true
        });

        assert_eq!(
            parse_native_provider_response_text(
                &response_plan(NativeProviderBody::OllamaChat),
                &body,
            ),
            Ok("Hello from Ollama Cloud.".to_string())
        );
    }

    #[test]
    fn response_parser_reports_missing_text() {
        assert_eq!(
            parse_native_provider_response_text(
                &response_plan(NativeProviderBody::OpenAIChatCompletions),
                &json!({"choices": []}),
            ),
            Err(NativeProviderResponseParseError::MissingText)
        );
    }

    #[test]
    fn parses_openai_responses_function_calls() {
        let body = json!({
            "output": [{
                "type": "function_call",
                "call_id": "call-1",
                "name": "run_shell_command",
                "arguments": "{\"command\":\"git status\",\"is_read_only\":true}"
            }]
        });

        assert_eq!(
            parse_native_provider_tool_calls(
                &response_plan(NativeProviderBody::OpenAIResponses),
                &body,
            ),
            vec![NativeProviderToolCall {
                id: Some("call-1".to_string()),
                name: "run_shell_command".to_string(),
                arguments: json!({"command": "git status", "is_read_only": true}),
            }]
        );
    }

    #[test]
    fn parses_openai_chat_tool_calls() {
        let body = json!({
            "choices": [{
                "message": {
                    "tool_calls": [{
                        "id": "call-2",
                        "type": "function",
                        "function": {
                            "name": "grep",
                            "arguments": "{\"queries\":[{\"pattern\":\"TODO\"}]}"
                        }
                    }]
                }
            }]
        });

        assert_eq!(
            parse_native_provider_tool_calls(
                &response_plan(NativeProviderBody::OpenAIChatCompletions),
                &body,
            ),
            vec![NativeProviderToolCall {
                id: Some("call-2".to_string()),
                name: "grep".to_string(),
                arguments: json!({"queries": [{"pattern": "TODO"}]}),
            }]
        );
    }

    #[test]
    fn parses_anthropic_tool_use_blocks() {
        let body = json!({
            "content": [{
                "type": "tool_use",
                "id": "toolu_1",
                "name": "read_files",
                "input": {"files": [{"path": "README.md"}]}
            }]
        });

        assert_eq!(
            parse_native_provider_tool_calls(
                &response_plan(NativeProviderBody::AnthropicMessages),
                &body,
            ),
            vec![NativeProviderToolCall {
                id: Some("toolu_1".to_string()),
                name: "read_files".to_string(),
                arguments: json!({"files": [{"path": "README.md"}]}),
            }]
        );
    }

    #[test]
    fn parses_gemini_function_call_parts() {
        let body = json!({
            "candidates": [{
                "content": {
                    "parts": [{
                        "functionCall": {
                            "id": "gemini-call-1",
                            "name": "file_glob",
                            "args": {"patterns": ["*.rs"]}
                        }
                    }]
                }
            }]
        });

        assert_eq!(
            parse_native_provider_tool_calls(
                &response_plan(NativeProviderBody::GeminiGenerateContent),
                &body,
            ),
            vec![NativeProviderToolCall {
                id: Some("gemini-call-1".to_string()),
                name: "file_glob".to_string(),
                arguments: json!({"patterns": ["*.rs"]}),
            }]
        );
    }

    #[test]
    fn parses_ollama_native_tool_calls() {
        let body = json!({
            "message": {
                "tool_calls": [{
                    "function": {
                        "name": "grep",
                        "arguments": {"pattern": "TODO"}
                    }
                }]
            }
        });

        assert_eq!(
            parse_native_provider_tool_calls(&response_plan(NativeProviderBody::OllamaChat), &body,),
            vec![NativeProviderToolCall {
                id: None,
                name: "grep".to_string(),
                arguments: json!({"pattern": "TODO"}),
            }]
        );
    }

    #[test]
    fn tool_argument_parser_preserves_non_json_strings() {
        let body = json!({
            "output": [{
                "type": "function_call",
                "call_id": "call-raw",
                "name": "raw_tool",
                "arguments": "not-json"
            }]
        });

        assert_eq!(
            parse_native_provider_tool_calls(
                &response_plan(NativeProviderBody::OpenAIResponses),
                &body,
            )[0]
            .arguments,
            json!("not-json")
        );
    }

    #[test]
    fn builds_bearer_http_request_without_streaming() {
        let plan = response_plan(NativeProviderBody::OpenAIChatCompletions);

        let request = build_native_provider_http_request(
            &plan,
            " sk-test ",
            &[NativeProviderMessage::user("Hello")],
            128,
        )
        .expect("request");

        assert_eq!(request.url, "https://example.com");
        assert_eq!(
            request.headers,
            vec![
                NativeProviderHttpHeader::new("content-type", "application/json"),
                NativeProviderHttpHeader::new("authorization", "Bearer sk-test"),
            ]
        );
        assert_eq!(request.body["stream"], json!(false));
    }

    #[test]
    fn builds_anthropic_http_request_headers() {
        let plan = response_plan(NativeProviderBody::AnthropicMessages);

        let request = build_native_provider_http_request(
            &plan,
            "sk-ant-test",
            &[NativeProviderMessage::user("Hello")],
            128,
        )
        .expect("request");

        assert_eq!(
            request.headers,
            vec![
                NativeProviderHttpHeader::new("content-type", "application/json"),
                NativeProviderHttpHeader::new("x-api-key", "sk-ant-test"),
                NativeProviderHttpHeader::new("anthropic-version", "2023-06-01"),
            ]
        );
    }

    #[test]
    fn builds_gemini_http_request_headers() {
        let plan = response_plan(NativeProviderBody::GeminiGenerateContent);

        let request = build_native_provider_http_request(
            &plan,
            "google-test",
            &[NativeProviderMessage::user("Hello")],
            128,
        )
        .expect("request");

        assert_eq!(
            request.headers,
            vec![
                NativeProviderHttpHeader::new("content-type", "application/json"),
                NativeProviderHttpHeader::new("x-goog-api-key", "google-test"),
            ]
        );
    }

    #[test]
    fn http_request_requires_non_empty_api_key() {
        assert_eq!(
            build_native_provider_http_request(
                &response_plan(NativeProviderBody::OpenAIResponses),
                "  ",
                &[NativeProviderMessage::user("Hello")],
                128,
            ),
            Err(NativeProviderHttpRequestError::MissingApiKey)
        );
    }

    #[test]
    fn http_request_debug_redacts_sensitive_headers() {
        let request = build_native_provider_http_request(
            &response_plan(NativeProviderBody::AnthropicMessages),
            "sk-ant-secret",
            &[NativeProviderMessage::user("Hello")],
            128,
        )
        .expect("request");

        let debug = format!("{request:?}");

        assert!(debug.contains("<redacted>"));
        assert!(!debug.contains("sk-ant-secret"));
    }

    #[test]
    fn selects_existing_secure_key_for_supported_provider_template() {
        let keys = ApiKeys {
            openai: Some(" sk-openai ".to_string()),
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
            custom: HashMap::from([("custom-provider".to_string(), "custom-key".to_string())]),
        };

        assert_eq!(
            api_key_for_provider_template(
                &keys,
                &template(
                    "openai",
                    "gpt-5-mini",
                    Some(ProviderProtocol::OpenAIResponses)
                ),
            ),
            Some("sk-openai")
        );
        assert_eq!(
            api_key_for_provider_template(
                &keys,
                &template(
                    "anthropic",
                    "claude-sonnet-4-5",
                    Some(ProviderProtocol::AnthropicMessages),
                ),
            ),
            Some("sk-ant")
        );
        assert_eq!(
            api_key_for_provider_template(
                &keys,
                &template("nvidia", "NVIDIA", Some(ProviderProtocol::OpenAICompatible),)
            ),
            Some("nvidia-key")
        );
        assert_eq!(
            api_key_for_provider_template(
                &keys,
                &template(
                    "google",
                    "gemini-2.5-flash",
                    Some(ProviderProtocol::GeminiGenerateContent),
                ),
            ),
            Some("google-key")
        );
        assert_eq!(
            api_key_for_provider_template(
                &keys,
                &template(
                    "ollama",
                    "qwen2.5-coder:7b",
                    Some(ProviderProtocol::OllamaOpenAICompatible),
                ),
            ),
            Some("ollama-key")
        );
        let mut custom_template = template(
            "Custom Provider",
            "Custom Provider",
            Some(ProviderProtocol::OpenAICompatible),
        );
        custom_template.endpoint = Some("https://custom.example.com/v1".to_string());
        assert_eq!(
            api_key_for_provider_template(&keys, &custom_template),
            Some("custom-key")
        );

        assert_eq!(
            api_key_for_provider_template(
                &keys,
                &template(
                    "openrouter",
                    "anthropic/claude-sonnet-4-5",
                    Some(ProviderProtocol::OpenAICompatible),
                ),
            ),
            Some("openrouter-key")
        );
        assert_eq!(
            api_key_for_provider_template(
                &keys,
                &template(
                    "deepseek",
                    "deepseek-chat",
                    Some(ProviderProtocol::DeepSeekChatCompletions),
                ),
            ),
            Some("deepseek-key")
        );
        assert_eq!(
            api_key_for_provider_template(
                &keys,
                &template(
                    "groq",
                    "openai/gpt-oss-120b",
                    Some(ProviderProtocol::OpenAICompatible)
                ),
            ),
            Some("groq-key")
        );
        assert_eq!(
            api_key_for_provider_template(
                &keys,
                &template(
                    "togetherai",
                    "Qwen/Qwen3-Coder",
                    Some(ProviderProtocol::OpenAICompatible),
                ),
            ),
            Some("together-key")
        );
        assert_eq!(
            api_key_for_provider_template(
                &keys,
                &template(
                    "alibaba",
                    "qwen3-coder",
                    Some(ProviderProtocol::OpenAICompatible)
                ),
            ),
            Some("qwen-key")
        );
        assert_eq!(
            api_key_for_provider_template(
                &keys,
                &template(
                    "x-ai",
                    "grok-code-fast",
                    Some(ProviderProtocol::OpenAICompatible)
                ),
            ),
            Some("xai-key")
        );
        assert_eq!(
            api_key_for_provider_template(
                &keys,
                &template(
                    "mistral",
                    "codestral",
                    Some(ProviderProtocol::OpenAICompatible)
                ),
            ),
            Some("mistral-key")
        );
        assert_eq!(
            api_key_for_provider_template(
                &keys,
                &template(
                    "cohere",
                    "command-a",
                    Some(ProviderProtocol::OpenAICompatible)
                ),
            ),
            Some("cohere-key")
        );
    }

    #[test]
    fn provider_key_selection_does_not_guess_unstored_providers() {
        let keys = ApiKeys {
            openai: Some("sk-openai".to_string()),
            anthropic: None,
            google: None,
            open_router: None,
            ..ApiKeys::default()
        };

        assert_eq!(
            api_key_for_provider_template(
                &keys,
                &template(
                    "unknown-provider",
                    "some-model",
                    Some(ProviderProtocol::OpenAICompatible),
                ),
            ),
            None
        );
    }

    #[test]
    fn prepares_provider_http_request_from_template_and_secure_keys() {
        let keys = ApiKeys {
            openai: Some("sk-openai".to_string()),
            ..ApiKeys::default()
        };
        let template = template(
            "openai",
            "gpt-5-mini",
            Some(ProviderProtocol::OpenAIResponses),
        );

        let prepared = prepare_native_provider_http_request(
            &template,
            &keys,
            &[NativeProviderMessage::user("Hello")],
            128,
        )
        .expect("prepared request");

        assert_eq!(prepared.plan.url, "https://api.openai.com/v1/responses");
        assert_eq!(
            prepared.request.headers,
            vec![
                NativeProviderHttpHeader::new("content-type", "application/json"),
                NativeProviderHttpHeader::new("authorization", "Bearer sk-openai"),
            ]
        );
        assert_eq!(prepared.request.body["model"], json!("gpt-5-mini"));
    }

    #[test]
    fn prepares_ollama_provider_http_request_without_key() {
        let keys = ApiKeys::default();
        let template = template(
            "ollama",
            "qwen2.5-coder:7b",
            Some(ProviderProtocol::OllamaOpenAICompatible),
        );

        let prepared = prepare_native_provider_http_request(
            &template,
            &keys,
            &[NativeProviderMessage::user("Hello")],
            128,
        )
        .expect("prepared request");

        assert_eq!(
            prepared.request.headers,
            vec![NativeProviderHttpHeader::new(
                "content-type",
                "application/json"
            )]
        );
        assert_eq!(prepared.request.body["model"], json!("qwen2.5-coder:7b"));
    }

    #[test]
    fn prepares_ollama_provider_http_request_with_optional_key() {
        let keys = ApiKeys {
            ollama: Some("ollama-key".to_string()),
            ..ApiKeys::default()
        };
        let template = template(
            "ollama",
            "qwen2.5-coder:7b",
            Some(ProviderProtocol::OllamaOpenAICompatible),
        );

        let prepared = prepare_native_provider_http_request(
            &template,
            &keys,
            &[NativeProviderMessage::user("Hello")],
            128,
        )
        .expect("prepared request");

        assert_eq!(
            prepared.request.headers,
            vec![
                NativeProviderHttpHeader::new("content-type", "application/json"),
                NativeProviderHttpHeader::new("authorization", "Bearer ollama-key"),
            ]
        );
    }

    #[test]
    fn prepares_ollama_cloud_request_with_normalized_key() {
        let pasted_keys = [
            "Bearer ollama-key",
            "Authorization: Bearer ollama-key",
            "OLLAMA_API_KEY=ollama-key",
            "export OLLAMA_API_KEY=\"ollama-key\"",
            "$env:OLLAMA_API_KEY='ollama-key'",
        ];

        for pasted_key in pasted_keys {
            let keys = ApiKeys {
                ollama: Some(pasted_key.to_string()),
                ..ApiKeys::default()
            };
            let mut template = template(
                "ollama",
                "gpt-oss:120b-cloud",
                Some(ProviderProtocol::OllamaNative),
            );
            template.endpoint = Some("https://ollama.com/api".to_string());

            let prepared = prepare_native_provider_http_request(
                &template,
                &keys,
                &[NativeProviderMessage::user("Hello")],
                128,
            )
            .expect("prepared request");

            assert_eq!(
                prepared.request.headers,
                vec![
                    NativeProviderHttpHeader::new("content-type", "application/json"),
                    NativeProviderHttpHeader::new("authorization", "Bearer ollama-key"),
                ],
                "failed to normalize {pasted_key:?}",
            );
            assert_eq!(prepared.request.body["model"], json!("gpt-oss:120b"));
        }
    }

    #[test]
    fn prepare_provider_http_request_surfaces_planning_error() {
        let keys = ApiKeys {
            openai: Some("sk-openai".to_string()),
            ..ApiKeys::default()
        };
        let template = template("openai", "gpt-5-mini", None);

        assert_eq!(
            prepare_native_provider_http_request(
                &template,
                &keys,
                &[NativeProviderMessage::user("Hello")],
                128,
            ),
            Err(NativeProviderPrepareError::Plan(
                NativeProviderPlanError::MissingProtocol
            ))
        );
    }

    #[test]
    fn prepare_provider_http_request_surfaces_missing_key() {
        let keys = ApiKeys::default();
        let template = template(
            "anthropic",
            "claude-sonnet-4-5",
            Some(ProviderProtocol::AnthropicMessages),
        );

        assert_eq!(
            prepare_native_provider_http_request(
                &template,
                &keys,
                &[NativeProviderMessage::user("Hello")],
                128,
            ),
            Err(NativeProviderPrepareError::MissingApiKey)
        );
    }

    #[tokio::test]
    async fn executes_prepared_provider_http_request_and_parses_text() {
        let (url, captured_request) = spawn_http_response(
            "200 OK",
            r#"{"choices":[{"message":{"role":"assistant","content":"Provider text."}}]}"#,
        );
        let prepared = prepared_request(NativeProviderBody::OpenAIChatCompletions, url, "sk-test");

        let text = execute_native_provider_http_request(&reqwest::Client::new(), &prepared)
            .await
            .expect("execute request");

        assert_eq!(text, "Provider text.");
        assert!(captured_request
            .lock()
            .expect("captured request")
            .contains("Bearer sk-test"));
    }

    #[tokio::test]
    async fn execute_reports_http_status_with_redacted_body_preview() {
        let (url, _) = spawn_http_response(
            "401 Unauthorized",
            r#"{"error":"bad key sk-test in Bearer sk-test"}"#,
        );
        let prepared = prepared_request(NativeProviderBody::OpenAIChatCompletions, url, "sk-test");

        let error = execute_native_provider_http_request(&reqwest::Client::new(), &prepared)
            .await
            .expect_err("status error");

        assert_eq!(
            error,
            NativeProviderExecuteError::HttpStatus {
                status: 401,
                body_preview: r#"{"error":"bad key <redacted> in <redacted>"}"#.to_string(),
            }
        );
    }

    #[tokio::test]
    async fn execute_reports_invalid_json() {
        let (url, _) = spawn_http_response("200 OK", "not-json");
        let prepared = prepared_request(NativeProviderBody::OpenAIChatCompletions, url, "sk-test");

        let error = execute_native_provider_http_request(&reqwest::Client::new(), &prepared)
            .await
            .expect_err("decode error");

        assert!(matches!(error, NativeProviderExecuteError::DecodeJson(_)));
    }
}
