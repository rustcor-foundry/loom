use std::path::PathBuf;

use serde::Deserialize;

use crate::ai::mcp::MCPServerState;

pub const MCP_SERVER_NAME: &str = "Conductor";
pub const MCP_COMMAND: &str = "conductor mcp serve";

const CONFIG_RELATIVE_PATH: &[&str] = &["conductor", "config.toml"];
const DEFAULT_PROVIDER_BACKEND: &str = "local";
const DEFAULT_WSKY_URL: &str = "http://127.0.0.1:8787";
const DEFAULT_ORACLE_BACKEND: &str = "gitnexus";
const DEFAULT_ORACLE_URL: &str = "http://localhost:4747";
const DEFAULT_ORACLE_PORT: u16 = 4747;
const DEFAULT_INFERENCE_BACKEND: &str = "none";
const DEFAULT_INFERENCE_URL: &str = "http://127.0.0.1:4000";
const DEFAULT_INFERENCE_MODEL: &str = "qwen2.5-coder:14b";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConductorRuntimeStatus {
    pub command: ConductorCommandStatus,
    pub config: ConductorConfigStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConductorCommandStatus {
    Available { path: PathBuf },
    Missing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConductorConfigStatus {
    NoConfigDirectory,
    Missing {
        path: PathBuf,
    },
    Unreadable {
        path: PathBuf,
        message: String,
    },
    Invalid {
        path: PathBuf,
        message: String,
    },
    Loaded {
        path: PathBuf,
        summary: ConductorConfigSummary,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConductorConfigSummary {
    pub provider_backend: String,
    pub wsky_url: String,
    pub oracle_backend: String,
    pub oracle_url: String,
    pub oracle_port: u16,
    pub inference_backend: String,
    pub inference_url: String,
    pub inference_model: String,
    pub journal: ConductorJournalStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConductorJournalStatus {
    Memory,
    Directory(PathBuf),
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConductorMcpStatus {
    NotInstalled,
    InstalledStopped,
    Starting,
    RunningNoTools,
    Running { tool_count: usize },
    Error { message: Option<String> },
}

#[derive(Debug, Deserialize, Default)]
struct ConductorConfigToml {
    #[serde(default)]
    provider: ProviderConfigToml,
    #[serde(default)]
    oracle: OracleConfigToml,
    #[serde(default)]
    inference: InferenceConfigToml,
    #[serde(default)]
    journal: JournalConfigToml,
}

#[derive(Debug, Deserialize, Default)]
struct ProviderConfigToml {
    backend: Option<String>,
    wsky_url: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct OracleConfigToml {
    backend: Option<String>,
    url: Option<String>,
    port: Option<u16>,
}

#[derive(Debug, Deserialize, Default)]
struct InferenceConfigToml {
    backend: Option<String>,
    url: Option<String>,
    model: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct JournalConfigToml {
    dir: Option<String>,
}

impl ConductorRuntimeStatus {
    pub fn detect() -> Self {
        Self {
            command: ConductorCommandStatus::detect(),
            config: ConductorConfigStatus::detect(),
        }
    }

    pub fn is_ready_for_mcp_startup(&self) -> bool {
        self.command.is_available()
    }

    pub fn summary(&self) -> String {
        match self.command {
            ConductorCommandStatus::Available { .. } => {
                format!("Conductor binary is available for local MCP startup with `{MCP_COMMAND}`.")
            }
            ConductorCommandStatus::Missing => {
                "Conductor was not found on PATH. Install or build Conductor before starting its MCP server.".to_string()
            }
        }
    }

    pub fn detail(&self) -> String {
        format!(
            "Runtime: conductor {}, config {}",
            self.command.display_path_or_missing(),
            self.config.detail()
        )
    }
}

impl ConductorCommandStatus {
    fn detect() -> Self {
        match which::which("conductor") {
            Ok(path) => Self::Available { path },
            Err(_) => Self::Missing,
        }
    }

    pub fn is_available(&self) -> bool {
        matches!(self, Self::Available { .. })
    }

    fn display_path_or_missing(&self) -> String {
        match self {
            Self::Available { path } => path.display().to_string(),
            Self::Missing => "missing".to_string(),
        }
    }
}

impl ConductorConfigStatus {
    pub fn detect() -> Self {
        let Some(path) = config_path() else {
            return Self::NoConfigDirectory;
        };

        if !path.exists() {
            return Self::Missing { path };
        }

        let raw = match std::fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(err) => {
                return Self::Unreadable {
                    path,
                    message: err.to_string(),
                };
            }
        };

        match summary_from_config(&raw) {
            Ok(summary) => Self::Loaded { path, summary },
            Err(err) => Self::Invalid {
                path,
                message: err.to_string(),
            },
        }
    }

    pub fn summary(&self) -> String {
        match self {
            Self::NoConfigDirectory => {
                "Conductor config directory could not be resolved on this machine.".to_string()
            }
            Self::Missing { path } => format!(
                "No Conductor config was found at {}. Conductor can still run with defaults.",
                path.display()
            ),
            Self::Unreadable { path, message } => {
                format!("Conductor config at {} could not be read: {message}", path.display())
            }
            Self::Invalid { path, message } => {
                format!("Conductor config at {} could not be parsed: {message}", path.display())
            }
            Self::Loaded { path, summary } => format!(
                "Conductor config loaded from {}. Provider {}, oracle {}, inference {}, journal {}.",
                path.display(),
                summary.provider_backend,
                summary.oracle_backend,
                summary.inference_backend,
                summary.journal.display()
            ),
        }
    }

    pub fn detail(&self) -> String {
        match self {
            Self::NoConfigDirectory => "unresolved".to_string(),
            Self::Missing { path } => format!("missing ({})", path.display()),
            Self::Unreadable { path, .. } => format!("unreadable ({})", path.display()),
            Self::Invalid { path, .. } => format!("invalid ({})", path.display()),
            Self::Loaded { path, summary } => format!(
                "{}; provider={} wsky={}; oracle={} {}:{}; inference={} {} model={}; journal={}",
                path.display(),
                summary.provider_backend,
                summary.wsky_url,
                summary.oracle_backend,
                summary.oracle_url,
                summary.oracle_port,
                summary.inference_backend,
                summary.inference_url,
                summary.inference_model,
                summary.journal.display()
            ),
        }
    }
}

impl ConductorJournalStatus {
    fn display(&self) -> String {
        match self {
            Self::Memory => "memory".to_string(),
            Self::Directory(path) => path.display().to_string(),
            Self::Unknown => "unknown".to_string(),
        }
    }
}

impl ConductorMcpStatus {
    pub fn from_server_state(
        installed: bool,
        state: Option<MCPServerState>,
        tool_count: usize,
        error_message: Option<&str>,
    ) -> Self {
        if !installed {
            return Self::NotInstalled;
        }

        match state {
            Some(MCPServerState::Running) if tool_count > 0 => Self::Running { tool_count },
            Some(MCPServerState::Running) => Self::RunningNoTools,
            Some(MCPServerState::Starting)
            | Some(MCPServerState::Authenticating)
            | Some(MCPServerState::ShuttingDown) => Self::Starting,
            Some(MCPServerState::FailedToStart) => Self::Error {
                message: error_message.map(ToOwned::to_owned),
            },
            Some(MCPServerState::NotRunning) | None => Self::InstalledStopped,
        }
    }

    pub fn is_usable(&self) -> bool {
        matches!(self, Self::Running { tool_count } if *tool_count > 0)
    }

    pub fn summary(&self) -> String {
        match self {
            Self::NotInstalled => {
                "Conductor MCP preset is not installed yet. Install it from the Conductor card in MCP Servers.".to_string()
            }
            Self::InstalledStopped => {
                "Conductor MCP preset is installed but not running. Enable it before asking agents to coordinate through Conductor.".to_string()
            }
            Self::Starting => {
                "Conductor MCP server is starting. Tools will become available after startup completes.".to_string()
            }
            Self::RunningNoTools => {
                "Conductor MCP server is running, but Loom has not discovered any tools yet.".to_string()
            }
            Self::Running { tool_count } => {
                format!("Conductor MCP server is running with {tool_count} discovered tools. Agents can use it through `call_mcp_tool`.")
            }
            Self::Error { message } => {
                let message = message.as_deref().unwrap_or("startup failed");
                format!("Conductor MCP server failed to start: {message}")
            }
        }
    }

    pub fn detail(&self) -> String {
        match self {
            Self::NotInstalled => "MCP: not installed".to_string(),
            Self::InstalledStopped => "MCP: installed, stopped".to_string(),
            Self::Starting => "MCP: starting".to_string(),
            Self::RunningNoTools => "MCP: running, no tools discovered".to_string(),
            Self::Running { tool_count } => format!("MCP: running, {tool_count} tools"),
            Self::Error { .. } => "MCP: error".to_string(),
        }
    }
}

pub fn is_conductor_server_name(name: &str) -> bool {
    name.eq_ignore_ascii_case(MCP_SERVER_NAME) || name.eq_ignore_ascii_case("conductor_mcp")
}

pub fn mcp_server_description(description: &str) -> String {
    let guidance = "Use Conductor for multi-agent orchestration: repo cards, working context, task packs, live actors, claim leases, handoffs, review verdicts, and review requests. Keep direct file reads, edits, shell commands, and terminal execution in Loom's native tools. Conductor write actions such as enter, claim, release, handoff, request_review, and exit must still flow through normal MCP tool approval.";
    if description.trim().is_empty() {
        guidance.to_string()
    } else {
        format!("{} {}", description.trim(), guidance)
    }
}

pub fn local_agent_usage_guidance(server_name: &str, server_id: &str) -> Option<String> {
    is_conductor_server_name(server_name).then(|| {
        format!(
            "Conductor MCP usage: use `server_id` `{server_id}` with `call_mcp_tool`. Use `get_repo_card`, `get_working_context`, and `get_task_pack` for repo and task context; `actors`, `claims`, and `latest_handoff` for coordination state; `get_review_verdict`, `submit_handoff`, and `request_review` for review gates. Use `enter`, `claim`, `release`, `handoff`, and `exit` only when the user or task explicitly intends to update Conductor presence, leases, or journal state. Keep exact file reads, edits, grep/search, shell commands, and terminal actions in Loom native tools."
        )
    })
}

pub fn summary_from_config(raw: &str) -> Result<ConductorConfigSummary, toml::de::Error> {
    let parsed: ConductorConfigToml = toml::from_str(raw)?;
    Ok(ConductorConfigSummary {
        provider_backend: parsed
            .provider
            .backend
            .unwrap_or_else(|| DEFAULT_PROVIDER_BACKEND.to_string()),
        wsky_url: parsed
            .provider
            .wsky_url
            .unwrap_or_else(|| DEFAULT_WSKY_URL.to_string()),
        oracle_backend: parsed
            .oracle
            .backend
            .unwrap_or_else(|| DEFAULT_ORACLE_BACKEND.to_string()),
        oracle_url: parsed
            .oracle
            .url
            .unwrap_or_else(|| DEFAULT_ORACLE_URL.to_string()),
        oracle_port: parsed.oracle.port.unwrap_or(DEFAULT_ORACLE_PORT),
        inference_backend: parsed
            .inference
            .backend
            .unwrap_or_else(|| DEFAULT_INFERENCE_BACKEND.to_string()),
        inference_url: parsed
            .inference
            .url
            .unwrap_or_else(|| DEFAULT_INFERENCE_URL.to_string()),
        inference_model: parsed
            .inference
            .model
            .unwrap_or_else(|| DEFAULT_INFERENCE_MODEL.to_string()),
        journal: journal_status(parsed.journal.dir),
    })
}

fn config_path() -> Option<PathBuf> {
    let mut path = dirs::config_dir()?;
    for segment in CONFIG_RELATIVE_PATH {
        path.push(segment);
    }
    Some(path)
}

fn journal_status(configured_dir: Option<String>) -> ConductorJournalStatus {
    match configured_dir.as_deref() {
        Some("memory") => ConductorJournalStatus::Memory,
        Some(path) => ConductorJournalStatus::Directory(PathBuf::from(path)),
        None => dirs::home_dir()
            .map(|home| home.join(".conductor").join("journal"))
            .map(ConductorJournalStatus::Directory)
            .unwrap_or(ConductorJournalStatus::Unknown),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_conductor_server_names() {
        assert!(is_conductor_server_name("Conductor"));
        assert!(is_conductor_server_name("conductor_mcp"));
        assert!(!is_conductor_server_name("GitNexus"));
    }

    #[test]
    fn parses_conductor_config_summary_with_defaults() {
        let summary = summary_from_config(
            r#"
[provider]
backend = "wsky"

[oracle]
backend = "none"

[journal]
dir = "memory"
"#,
        )
        .expect("config should parse");

        assert_eq!(summary.provider_backend, "wsky");
        assert_eq!(summary.wsky_url, DEFAULT_WSKY_URL);
        assert_eq!(summary.oracle_backend, "none");
        assert_eq!(summary.oracle_port, DEFAULT_ORACLE_PORT);
        assert_eq!(summary.inference_backend, DEFAULT_INFERENCE_BACKEND);
        assert_eq!(summary.journal, ConductorJournalStatus::Memory);
    }

    #[test]
    fn maps_conductor_mcp_state() {
        assert_eq!(
            ConductorMcpStatus::from_server_state(true, Some(MCPServerState::Running), 16, None,),
            ConductorMcpStatus::Running { tool_count: 16 }
        );
        assert_eq!(
            ConductorMcpStatus::from_server_state(true, Some(MCPServerState::Running), 0, None,),
            ConductorMcpStatus::RunningNoTools
        );
    }

    #[test]
    fn local_agent_guidance_names_server_id_and_tool_boundary() {
        let guidance = local_agent_usage_guidance("Conductor", "server-123")
            .expect("Conductor guidance should be produced");

        assert!(guidance.contains("server-123"));
        assert!(guidance.contains("get_task_pack"));
        assert!(guidance.contains("claim"));
        assert!(guidance.contains("Loom native tools"));
    }
}
