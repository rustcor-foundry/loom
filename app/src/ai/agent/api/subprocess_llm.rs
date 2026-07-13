use std::{sync::Arc, time::Duration};

use anyhow::{anyhow, Context as _};
use futures_lite::Stream;
use serde::Deserialize;
use warp_multi_agent_api as api;

use crate::server::server_api::AIApiError;

use super::{Event, RequestParams};

pub async fn try_generate_multi_agent_output(
    params: &RequestParams,
) -> Option<impl Stream<Item = Event> + Send + 'static> {
    let config = SubprocessConfig::from_request(params)?;
    let events = match run_subprocess(params, &config).await {
        Ok(events) => events.into_iter().map(Ok).collect(),
        Err(error) => vec![Err(Arc::new(AIApiError::Other(error)))],
    };
    Some(futures_lite::stream::iter(events))
}

#[derive(Debug, Clone, Copy)]
enum SubprocessProvider {
    ClaudeCode,
    Codex,
    Gemini,
}

#[derive(Debug, Clone)]
struct SubprocessConfig {
    provider: SubprocessProvider,
    model_override: Option<String>,
}

/// Returns `true` if `model_id` names a CLI-subprocess backend
/// (`claude-code`, `codex`, or `gemini`, each optionally `:<model>`).
///
/// Used by the local-LLM dispatcher so it does not hijack a model id that is
/// explicitly owned by a subprocess backend.
pub(crate) fn is_subprocess_model_id(model_id: &str) -> bool {
    SubprocessConfig::from_model_id(model_id).is_some()
}

impl SubprocessConfig {
    fn from_request(params: &RequestParams) -> Option<Self> {
        Self::from_model_id(params.model.as_str())
    }

    fn from_model_id(model_id: &str) -> Option<Self> {
        // Match the bare prefix (e.g. `codex`) or the prefix followed by an
        // explicit `:<model>` override. We must NOT match `strip_prefix`
        // alone, or a hosted model id that merely starts with the prefix
        // (e.g. `gemini-2.5-pro`, `codex-mini`) would be misrouted to a CLI
        // subprocess. The documented contract is exactly `<prefix>[:<model>]`.
        fn parse(
            model_id: &str,
            prefix: &str,
            provider: SubprocessProvider,
        ) -> Option<SubprocessConfig> {
            let rest = model_id.strip_prefix(prefix)?;
            if rest.is_empty() {
                Some(SubprocessConfig {
                    provider,
                    model_override: None,
                })
            } else {
                rest.strip_prefix(':').map(|model| SubprocessConfig {
                    provider,
                    model_override: Some(model.to_owned()),
                })
            }
        }

        parse(model_id, "claude-code", SubprocessProvider::ClaudeCode)
            .or_else(|| parse(model_id, "codex", SubprocessProvider::Codex))
            .or_else(|| parse(model_id, "gemini", SubprocessProvider::Gemini))
    }

    fn binary_name(&self) -> &'static str {
        match self.provider {
            SubprocessProvider::ClaudeCode => "claude",
            SubprocessProvider::Codex => "codex",
            SubprocessProvider::Gemini => "gemini",
        }
    }

    fn request_timeout(&self) -> Duration {
        match self.provider {
            SubprocessProvider::ClaudeCode => Duration::from_secs(90),
            SubprocessProvider::Codex => Duration::from_secs(120),
            SubprocessProvider::Gemini => Duration::from_secs(45),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct SubprocessHelperConfig {
    config: SubprocessConfig,
}

impl SubprocessHelperConfig {
    pub(crate) fn from_model_id(model_id: &str) -> Option<Self> {
        let config = SubprocessConfig::from_model_id(model_id)?;
        Some(Self { config })
    }

    pub(crate) fn selected_model(&self) -> &str {
        self.config
            .model_override
            .as_deref()
            .unwrap_or(match self.config.provider {
                SubprocessProvider::ClaudeCode => "claude-code",
                SubprocessProvider::Codex => "codex",
                SubprocessProvider::Gemini => "gemini",
            })
    }
}

pub(crate) async fn invoke_text_only_helper(
    config: &SubprocessHelperConfig,
    prompt: &str,
) -> anyhow::Result<String> {
    match config.config.provider {
        SubprocessProvider::ClaudeCode => {
            invoke_claude_code_text_only_helper(&config.config, prompt).await
        }
        SubprocessProvider::Codex => invoke_codex_read_only_helper(&config.config, prompt).await,
        SubprocessProvider::Gemini => invoke_gemini_plan_helper(&config.config, prompt).await,
    }
}

async fn run_subprocess(
    params: &RequestParams,
    config: &SubprocessConfig,
) -> anyhow::Result<Vec<api::ResponseEvent>> {
    let prompt =
        extract_prompt(params).ok_or_else(|| anyhow!("no user query found for subprocess AI"))?;

    let text = invoke_cli(config, &prompt).await?;

    Ok(super::local_llm::build_local_completion_response_events(
        params,
        super::local_llm::LocalCompletion::new(Some(text), Vec::new()),
        "Subscription CLI response",
    ))
}

fn extract_prompt(params: &RequestParams) -> Option<String> {
    // Prefer the most recent input item.
    for input in params.input.iter().rev() {
        if let Some(query) = input.user_query() {
            return Some(query);
        }
    }

    // Fall back to the last user message in the task history.
    for task in params.tasks.iter().rev() {
        for msg in task.messages.iter().rev() {
            if let Some(api::message::Message::UserQuery(q)) = msg.message.as_ref() {
                if !q.query.is_empty() {
                    return Some(q.query.clone());
                }
            }
        }
    }

    None
}

async fn invoke_cli(config: &SubprocessConfig, prompt: &str) -> anyhow::Result<String> {
    let binary = config.binary_name();

    // Resolve binary from PATH — fail early with a clear message if missing.
    let binary_path = which::which(binary).with_context(|| {
        format!("`{binary}` not found in PATH — install it to use this backend")
    })?;

    let mut cmd = crate::util::background_tokio_command(&binary_path);
    cmd.kill_on_drop(true);
    cmd.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .stdin(std::process::Stdio::null());

    match config.provider {
        SubprocessProvider::ClaudeCode => {
            cmd.args([
                "--output-format",
                "stream-json",
                "--verbose",
                "--print",
                prompt,
            ]);
            if let Some(model) = &config.model_override {
                cmd.args(["--model", model]);
            }
        }
        SubprocessProvider::Codex => {
            cmd.args(codex_agent_args(config, prompt));
        }
        SubprocessProvider::Gemini => {
            cmd.args(gemini_headless_plan_args(config, prompt));
        }
    }

    let timeout = config.request_timeout();
    let output = tokio::time::timeout(timeout, cmd.output())
        .await
        .map_err(|_| anyhow!("`{binary}` timed out after {} seconds", timeout.as_secs()))?
        .with_context(|| format!("failed to spawn `{binary}`"))?;

    if !output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let details = match config.provider {
            SubprocessProvider::Gemini => gemini_cli_failure_details(&stdout, &stderr),
            _ => stderr.trim().to_string(),
        };
        return Err(anyhow!(
            "`{binary}` exited with {}: {details}",
            output.status
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);

    match config.provider {
        SubprocessProvider::ClaudeCode => parse_claude_code_output(&stdout),
        SubprocessProvider::Codex => parse_codex_output(&stdout),
        SubprocessProvider::Gemini => parse_gemini_output(&stdout),
    }
}

fn gemini_headless_plan_args(config: &SubprocessConfig, prompt: &str) -> Vec<String> {
    let mut args = vec![
        "--prompt".to_string(),
        prompt.to_string(),
        "--output-format".to_string(),
        "json".to_string(),
        "--skip-trust".to_string(),
        "--approval-mode".to_string(),
        "plan".to_string(),
    ];
    if let Some(model) = &config.model_override {
        args.extend(["--model".to_string(), model.clone()]);
    }
    args
}

fn codex_agent_args(config: &SubprocessConfig, prompt: &str) -> Vec<String> {
    let mut args = vec![
        "--ask-for-approval".to_string(),
        "never".to_string(),
        "exec".to_string(),
        "--json".to_string(),
        "--color".to_string(),
        "never".to_string(),
        "--sandbox".to_string(),
        "workspace-write".to_string(),
        "--skip-git-repo-check".to_string(),
    ];
    if let Some(model) = &config.model_override {
        args.extend(["--model".to_string(), model.clone()]);
    }
    args.push(prompt.to_string());
    args
}

async fn invoke_codex_read_only_helper(
    config: &SubprocessConfig,
    prompt: &str,
) -> anyhow::Result<String> {
    let binary = config.binary_name();
    let binary_path = which::which(binary).with_context(|| {
        format!("`{binary}` not found in PATH - install it to use this backend")
    })?;

    let mut cmd = crate::util::background_tokio_command(&binary_path);
    cmd.kill_on_drop(true);
    cmd.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .stdin(std::process::Stdio::null())
        .args(codex_read_only_helper_args(config, prompt));

    let output = tokio::time::timeout(Duration::from_secs(120), cmd.output())
        .await
        .map_err(|_| anyhow!("`{binary}` read-only helper timed out after 120 seconds"))?
        .with_context(|| format!("failed to spawn `{binary}` read-only helper"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow!(
            "`{binary}` read-only helper exited with {}: {stderr}",
            output.status
        ));
    }

    parse_codex_output(&String::from_utf8_lossy(&output.stdout))
}

fn codex_read_only_helper_args(config: &SubprocessConfig, prompt: &str) -> Vec<String> {
    let mut args = vec![
        "--ask-for-approval".to_string(),
        "never".to_string(),
        "exec".to_string(),
        "--json".to_string(),
        "--ephemeral".to_string(),
        "--ignore-rules".to_string(),
        "--color".to_string(),
        "never".to_string(),
        "--sandbox".to_string(),
        "read-only".to_string(),
        "--skip-git-repo-check".to_string(),
    ];
    if let Some(model) = &config.model_override {
        args.extend(["--model".to_string(), model.clone()]);
    }
    args.push(prompt.to_string());
    args
}

async fn invoke_gemini_plan_helper(
    config: &SubprocessConfig,
    prompt: &str,
) -> anyhow::Result<String> {
    let binary = config.binary_name();
    let binary_path = which::which(binary).with_context(|| {
        format!("`{binary}` not found in PATH - install it to use this backend")
    })?;

    let mut cmd = crate::util::background_tokio_command(&binary_path);
    cmd.kill_on_drop(true);
    cmd.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .stdin(std::process::Stdio::null())
        .args(gemini_headless_plan_args(config, prompt));

    let output = tokio::time::timeout(Duration::from_secs(120), cmd.output())
        .await
        .map_err(|_| anyhow!("`{binary}` plan helper timed out after 120 seconds"))?
        .with_context(|| format!("failed to spawn `{binary}` plan helper"))?;

    if !output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow!(
            "`{binary}` plan helper exited with {}: {}",
            output.status,
            gemini_cli_failure_details(&stdout, &stderr)
        ));
    }

    parse_gemini_output(&String::from_utf8_lossy(&output.stdout))
}

async fn invoke_claude_code_text_only_helper(
    config: &SubprocessConfig,
    prompt: &str,
) -> anyhow::Result<String> {
    let binary = config.binary_name();
    let binary_path = which::which(binary).with_context(|| {
        format!("`{binary}` not found in PATH - install it to use this backend")
    })?;

    let mut cmd = crate::util::background_tokio_command(&binary_path);
    cmd.kill_on_drop(true);
    cmd.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .stdin(std::process::Stdio::null())
        .args(claude_code_text_only_helper_args(config, prompt));

    let output = tokio::time::timeout(Duration::from_secs(90), cmd.output())
        .await
        .map_err(|_| anyhow!("`{binary}` text-only helper timed out after 90 seconds"))?
        .with_context(|| format!("failed to spawn `{binary}` text-only helper"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow!(
            "`{binary}` text-only helper exited with {}: {stderr}",
            output.status
        ));
    }

    parse_claude_code_output(&String::from_utf8_lossy(&output.stdout))
}

fn claude_code_text_only_helper_args(config: &SubprocessConfig, prompt: &str) -> Vec<String> {
    let mut args = vec![
        "--print".to_string(),
        "--output-format".to_string(),
        "stream-json".to_string(),
        "--verbose".to_string(),
        "--no-session-persistence".to_string(),
        "--disable-slash-commands".to_string(),
        "--tools".to_string(),
        String::new(),
    ];
    if let Some(model) = &config.model_override {
        args.extend(["--model".to_string(), model.clone()]);
    }
    args.push(prompt.to_string());
    args
}

// ── Claude Code stream-json parsing ─────────────────────────────────────────

#[derive(Deserialize)]
struct ClaudeStreamLine {
    #[serde(rename = "type")]
    event_type: String,
    // For type="result"
    result: Option<String>,
    // For type="assistant"
    message: Option<ClaudeMessage>,
}

#[derive(Deserialize)]
struct ClaudeMessage {
    content: Vec<ClaudeContentBlock>,
}

#[derive(Deserialize)]
struct ClaudeContentBlock {
    #[serde(rename = "type")]
    block_type: String,
    text: Option<String>,
}

fn parse_claude_code_output(stdout: &str) -> anyhow::Result<String> {
    // Prefer the top-level "result" field on the result event — it contains
    // the full formatted response text without tool-use noise.
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(event) = serde_json::from_str::<ClaudeStreamLine>(line) else {
            continue;
        };
        if event.event_type == "result" {
            if let Some(text) = event.result.filter(|s| !s.trim().is_empty()) {
                return Ok(text);
            }
        }
    }

    // Fallback: collect text blocks from assistant messages.
    let mut parts = Vec::new();
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(event) = serde_json::from_str::<ClaudeStreamLine>(line) else {
            continue;
        };
        if event.event_type == "assistant" {
            if let Some(msg) = event.message {
                for block in msg.content {
                    if block.block_type == "text" {
                        if let Some(text) = block.text {
                            parts.push(text);
                        }
                    }
                }
            }
        }
    }

    if parts.is_empty() {
        Err(anyhow!("claude CLI produced no text output"))
    } else {
        Ok(parts.join("\n"))
    }
}

// ── Codex output parsing ─────────────────────────────────────────────────────

#[derive(Deserialize)]
struct CodexOutputLine {
    #[serde(rename = "type")]
    event_type: String,
    content: Option<String>,
    item: Option<CodexOutputItem>,
}

#[derive(Deserialize)]
struct CodexOutputItem {
    #[serde(rename = "type")]
    item_type: String,
    text: Option<String>,
}

fn parse_codex_output(stdout: &str) -> anyhow::Result<String> {
    // Collect assistant message content lines.
    let mut parts = Vec::new();
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if is_windows_process_cleanup_line(line) {
            continue;
        }
        // Codex may emit plain text or JSON depending on flags.
        let Ok(event) = serde_json::from_str::<CodexOutputLine>(line) else {
            // Non-JSON line — treat as plain text output.
            parts.push(line.to_owned());
            continue;
        };
        if event.event_type == "message" {
            if let Some(content) = event.content.filter(|s| !s.trim().is_empty()) {
                parts.push(content);
            }
        } else if event.event_type == "item.completed" {
            if let Some(item) = event.item {
                if item.item_type == "agent_message" {
                    if let Some(text) = item.text.filter(|s| !s.trim().is_empty()) {
                        parts.push(text);
                    }
                }
            }
        }
    }

    if parts.is_empty() {
        // If no structured output was found, return stdout as-is.
        let text = stdout.trim().to_owned();
        if text.is_empty() {
            return Err(anyhow!("codex CLI produced no output"));
        }
        Ok(text)
    } else {
        Ok(parts.join("\n"))
    }
}

fn is_windows_process_cleanup_line(line: &str) -> bool {
    line.starts_with("SUCCESS: The process with PID ") && line.contains(" has been terminated.")
}

// ── Gemini output parsing ───────────────────────────────────────────────────

#[derive(Deserialize)]
struct GeminiJsonOutput {
    response: Option<String>,
    error: Option<GeminiJsonError>,
}

#[derive(Deserialize)]
struct GeminiJsonError {
    #[serde(rename = "type")]
    error_type: Option<String>,
    message: Option<String>,
    code: Option<i64>,
}

fn parse_gemini_output(stdout: &str) -> anyhow::Result<String> {
    let text = stdout.trim();
    if text.is_empty() {
        return Err(anyhow!("gemini CLI produced no output"));
    }

    if let Ok(output) = serde_json::from_str::<GeminiJsonOutput>(text) {
        if let Some(error) = output.error {
            let mut details = Vec::new();
            if let Some(error_type) = error.error_type.filter(|value| !value.trim().is_empty()) {
                details.push(error_type);
            }
            if let Some(message) = error.message.filter(|value| !value.trim().is_empty()) {
                details.push(message);
            }
            if let Some(code) = error.code {
                details.push(format!("code {code}"));
            }
            return Err(anyhow!(
                "gemini CLI returned an error{}",
                details
                    .is_empty()
                    .then(String::new)
                    .unwrap_or_else(|| format!(": {}", details.join(" - ")))
            ));
        }

        if let Some(response) = output.response.filter(|value| !value.trim().is_empty()) {
            return Ok(response);
        }
    }

    Ok(text.to_string())
}

fn gemini_cli_failure_details(stdout: &str, stderr: &str) -> String {
    let stdout = stdout.trim();
    let stderr = stderr.trim();
    let details = match (stderr.is_empty(), stdout.is_empty()) {
        (false, false) => format!("{stderr}\n{stdout}"),
        (false, true) => stderr.to_string(),
        (true, false) => stdout.to_string(),
        (true, true) => "no error output".to_string(),
    };

    if details.contains("Please set an Auth method")
        || details.contains("GEMINI_API_KEY")
        || details.contains("GOOGLE_GENAI_USE_VERTEXAI")
    {
        return "Gemini CLI is installed but not authenticated for headless use. In Settings > AI > Local AI, click Setup for Gemini CLI and choose Login with Google for a Google AI Pro/Ultra account, or configure GEMINI_API_KEY/Vertex AI environment variables, then click Validate again.".to_string();
    }

    details
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_claude_result_event() {
        let output = r#"
{"type":"system","subtype":"init","session_id":"abc"}
{"type":"assistant","message":{"content":[{"type":"text","text":"Hello"}]}}
{"type":"result","subtype":"success","result":"Hello from Claude","is_error":false}
"#;
        assert_eq!(
            parse_claude_code_output(output).unwrap(),
            "Hello from Claude"
        );
    }

    #[test]
    fn parse_claude_assistant_fallback() {
        let output = r#"
{"type":"assistant","message":{"content":[{"type":"text","text":"Hi there"}]}}
"#;
        assert_eq!(parse_claude_code_output(output).unwrap(), "Hi there");
    }

    #[test]
    fn parse_codex_message_event() {
        let output = r#"{"type":"message","content":"Hello from Codex"}"#;
        assert_eq!(parse_codex_output(output).unwrap(), "Hello from Codex");
    }

    #[test]
    fn parse_codex_item_completed_agent_message_event() {
        let output = r#"
{"type":"thread.started","thread_id":"abc"}
{"type":"item.completed","item":{"id":"item_0","type":"agent_message","text":"Hello from Codex JSON"}}
{"type":"turn.completed"}
"#;
        assert_eq!(parse_codex_output(output).unwrap(), "Hello from Codex JSON");
    }

    #[test]
    fn parse_codex_ignores_windows_process_cleanup_lines() {
        let output = r#"
{"type":"item.completed","item":{"id":"item_0","type":"agent_message","text":"Hello from Codex JSON"}}
SUCCESS: The process with PID 53192 (child process of PID 44444) has been terminated.
SUCCESS: The process with PID 44444 (child process of PID 56716) has been terminated.
"#;
        assert_eq!(parse_codex_output(output).unwrap(), "Hello from Codex JSON");
    }

    #[test]
    fn parse_codex_plain_text() {
        let output = "Here is the answer to your question.";
        assert_eq!(parse_codex_output(output).unwrap(), output);
    }

    #[test]
    fn parse_gemini_json_response() {
        let output = r#"{"response":"Hello from Gemini","stats":{"tools":{"totalCalls":0}}}"#;
        assert_eq!(parse_gemini_output(output).unwrap(), "Hello from Gemini");
    }

    #[test]
    fn parse_gemini_json_error() {
        let output = r#"{"error":{"type":"AuthError","message":"Login required","code":401}}"#;
        let error = parse_gemini_output(output).expect_err("gemini error");
        assert!(error.to_string().contains("AuthError"));
        assert!(error.to_string().contains("Login required"));
    }

    #[test]
    fn parse_gemini_plain_text_fallback() {
        let output = "Plain Gemini response.";
        assert_eq!(parse_gemini_output(output).unwrap(), output);
    }

    #[test]
    fn claude_code_prefix_no_model() {
        let params = minimal_params("claude-code");
        let config = SubprocessConfig::from_request(&params).expect("config");
        assert!(matches!(config.provider, SubprocessProvider::ClaudeCode));
        assert_eq!(config.model_override, None);
    }

    #[test]
    fn claude_code_prefix_with_model() {
        let params = minimal_params("claude-code:claude-opus-4-5");
        let config = SubprocessConfig::from_request(&params).expect("config");
        assert_eq!(config.model_override.as_deref(), Some("claude-opus-4-5"));
    }

    #[test]
    fn codex_prefix_with_model() {
        let params = minimal_params("codex:gpt-4.1");
        let config = SubprocessConfig::from_request(&params).expect("config");
        assert!(matches!(config.provider, SubprocessProvider::Codex));
        assert_eq!(config.model_override.as_deref(), Some("gpt-4.1"));
    }

    #[test]
    fn gemini_prefix_with_model() {
        let params = minimal_params("gemini:flash");
        let config = SubprocessConfig::from_request(&params).expect("config");
        assert!(matches!(config.provider, SubprocessProvider::Gemini));
        assert_eq!(config.model_override.as_deref(), Some("flash"));
    }

    #[test]
    fn gemini_agent_uses_headless_json_plan_mode() {
        let config = SubprocessConfig::from_model_id("gemini:gemini-2.5-flash").expect("config");
        let args = gemini_headless_plan_args(&config, "summarize");

        assert!(args
            .windows(2)
            .any(|window| window == ["--prompt", "summarize"]));
        assert!(args
            .windows(2)
            .any(|window| window == ["--output-format", "json"]));
        assert!(args.contains(&"--skip-trust".to_string()));
        assert!(args
            .windows(2)
            .any(|window| window == ["--approval-mode", "plan"]));
        assert!(args
            .windows(2)
            .any(|window| window == ["--model", "gemini-2.5-flash"]));
    }

    #[test]
    fn codex_agent_uses_non_interactive_exec() {
        let config = SubprocessConfig::from_model_id("codex:gpt-5.4").expect("config");
        let args = codex_agent_args(&config, "fix the test");

        assert_eq!(args.first().map(String::as_str), Some("--ask-for-approval"));
        assert!(args.windows(2).any(|window| window == ["exec", "--json"]));
        assert!(args
            .windows(2)
            .any(|window| window == ["--sandbox", "workspace-write"]));
        assert!(args
            .windows(2)
            .any(|window| window == ["--ask-for-approval", "never"]));
        assert!(args.contains(&"--skip-git-repo-check".to_string()));
        assert!(args
            .windows(2)
            .any(|window| window == ["--model", "gpt-5.4"]));
        assert_eq!(args.last().map(String::as_str), Some("fix the test"));
    }

    #[test]
    fn unknown_prefix_returns_none() {
        let params = minimal_params("ollama:llama3.2");
        assert!(SubprocessConfig::from_request(&params).is_none());
    }

    #[test]
    fn claude_code_helper_prefix_is_text_only() {
        let config = SubprocessHelperConfig::from_model_id("claude-code:sonnet").expect("config");
        assert_eq!(config.selected_model(), "sonnet");

        let args = claude_code_text_only_helper_args(&config.config, "summarize");

        assert!(!args.contains(&"--bare".to_string()));
        assert!(args.contains(&"--verbose".to_string()));
        assert!(args.contains(&"--disable-slash-commands".to_string()));
        let tools_index = args.iter().position(|arg| arg == "--tools").expect("tools");
        assert_eq!(args.get(tools_index + 1).map(String::as_str), Some(""));
        assert!(args
            .windows(2)
            .any(|window| window == ["--model", "sonnet"]));
        assert_eq!(args.last().map(String::as_str), Some("summarize"));
    }

    #[test]
    fn codex_helper_prefix_uses_read_only_ephemeral_exec() {
        let config = SubprocessHelperConfig::from_model_id("codex:gpt-5.4").expect("config");
        assert_eq!(config.selected_model(), "gpt-5.4");

        let args = codex_read_only_helper_args(&config.config, "summarize");

        assert_eq!(args.first().map(String::as_str), Some("--ask-for-approval"));
        assert!(args.windows(2).any(|window| window == ["exec", "--json"]));
        assert!(args.contains(&"--ephemeral".to_string()));
        assert!(args.contains(&"--ignore-rules".to_string()));
        assert!(args
            .windows(2)
            .any(|window| window == ["--sandbox", "read-only"]));
        assert!(args
            .windows(2)
            .any(|window| window == ["--ask-for-approval", "never"]));
        assert!(args.contains(&"--skip-git-repo-check".to_string()));
        assert!(args
            .windows(2)
            .any(|window| window == ["--model", "gpt-5.4"]));
        assert_eq!(args.last().map(String::as_str), Some("summarize"));
    }

    #[test]
    fn gemini_helper_prefix_uses_headless_json_plan_mode() {
        let config = SubprocessHelperConfig::from_model_id("gemini:flash").expect("config");
        assert_eq!(config.selected_model(), "flash");

        let args = gemini_headless_plan_args(&config.config, "suggest a command");

        assert!(args
            .windows(2)
            .any(|window| window == ["--prompt", "suggest a command"]));
        assert!(args
            .windows(2)
            .any(|window| window == ["--output-format", "json"]));
        assert!(args.contains(&"--skip-trust".to_string()));
        assert!(args
            .windows(2)
            .any(|window| window == ["--approval-mode", "plan"]));
        assert!(args.windows(2).any(|window| window == ["--model", "flash"]));
    }

    fn minimal_params(model: &str) -> RequestParams {
        use crate::ai::agent::AIAgentInput;
        use std::sync::Arc;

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
            tasks: vec![warp_multi_agent_api::Task {
                id: "task".to_string(),
                ..Default::default()
            }],
            model: model.into(),
            conversation_token: None,
            forked_from_conversation_token: None,
            ambient_agent_task_id: None,
            existing_suggestions: None,
            metadata: None,
            session_context: crate::ai::blocklist::SessionContext::new_for_test(),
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
            provider_templates: Vec::new(),
            native_provider_api_keys: ai::api_keys::ApiKeys::default(),
        }
    }
}
