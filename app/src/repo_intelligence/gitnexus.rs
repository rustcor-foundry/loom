use std::{
    path::{Path, PathBuf},
    process::Stdio,
};

use anyhow::Context as _;
use instant::{Duration, Instant};
use serde_json::Value;

use crate::ai::mcp::MCPServerState;
use warp_core::features::FeatureFlag;

const REGISTRY_RELATIVE_PATH: &[&str] = &[".gitnexus", "registry.json"];
pub const ANALYZE_COMMAND: &str = "npx gitnexus analyze";
pub const ANALYZE_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const GIT_DIR_NAME: &str = ".git";

const GITNEXUS_WRAPPER_TOOLS: &[GitNexusWrapperTool] = &[
    GitNexusWrapperTool {
        native_name: "list_indexed_repositories",
        mcp_name: "list_repos",
        description: "List repositories indexed in GitNexus. Use this first when the current repo is ambiguous.",
    },
    GitNexusWrapperTool {
        native_name: "find_related_code",
        mcp_name: "query",
        description: "Search GitNexus for related code, process groups, and graph-backed repository context.",
    },
    GitNexusWrapperTool {
        native_name: "get_symbol_context",
        mcp_name: "context",
        description: "Get GitNexus symbol/process context for a function, type, file, or component.",
    },
    GitNexusWrapperTool {
        native_name: "analyze_code_impact",
        mcp_name: "impact",
        description: "Analyze GitNexus blast radius and likely affected flows for a symbol or change target.",
    },
    GitNexusWrapperTool {
        native_name: "detect_change_impact",
        mcp_name: "detect_changes",
        description: "Ask GitNexus to map the current git diff or branch changes to affected symbols and processes.",
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GitNexusWrapperTool {
    pub native_name: &'static str,
    pub mcp_name: &'static str,
    pub description: &'static str,
}

pub fn format_command_duration(duration: Duration) -> String {
    let total_seconds = duration.as_secs();
    let minutes = total_seconds / 60;
    let seconds = total_seconds % 60;

    if minutes > 0 {
        format!("{minutes}m {seconds:02}s")
    } else {
        format!("{seconds}s")
    }
}

pub fn mcp_tool_name_for_native_wrapper(native_tool_name: &str) -> Option<&'static str> {
    GITNEXUS_WRAPPER_TOOLS
        .iter()
        .find(|tool| tool.native_name == native_tool_name)
        .map(|tool| tool.mcp_name)
}

pub fn native_wrapper_tool_guidance() -> String {
    let tools = GITNEXUS_WRAPPER_TOOLS
        .iter()
        .map(|tool| format!("`{}` -> GitNexus `{}`", tool.native_name, tool.mcp_name))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "Loom exposes GitNexus wrapper tools when this MCP server is active: {tools}. These wrappers still execute through Loom's MCP tool path and normal approvals."
    )
}

pub fn in_app_mutating_actions_enabled() -> bool {
    FeatureFlag::GitNexusMutatingActions.is_enabled()
}

pub fn in_app_mutating_actions_detail() -> &'static str {
    if in_app_mutating_actions_enabled() {
        "In-app GitNexus mutating actions are feature-gated on. Any setup, indexing, or refactor action must still show the repository path, explain file side effects, and require confirmation before running."
    } else {
        "In-app GitNexus mutating actions are disabled. Copy the command and run it deliberately from a terminal when you want GitNexus to index this repository."
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitNexusCommandOutputStream {
    Stdout,
    Stderr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitNexusCommandOutputLine {
    pub stream: GitNexusCommandOutputStream,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitNexusCommandResult {
    pub repo_path: PathBuf,
    pub exit_code: Option<i32>,
    pub duration: Duration,
    pub cancelled: bool,
    pub timed_out: bool,
}

impl GitNexusCommandResult {
    pub fn succeeded(&self) -> bool {
        !self.cancelled && !self.timed_out && self.exit_code == Some(0)
    }

    pub fn cancelled(repo_path: PathBuf, duration: Duration) -> Self {
        Self {
            repo_path,
            exit_code: None,
            duration,
            cancelled: true,
            timed_out: false,
        }
    }

    pub fn timed_out(repo_path: PathBuf, duration: Duration) -> Self {
        Self {
            repo_path,
            exit_code: None,
            duration,
            cancelled: false,
            timed_out: true,
        }
    }
}

pub fn nearest_git_root(path: &Path) -> Option<PathBuf> {
    let start = if path.is_file() { path.parent()? } else { path };

    start
        .ancestors()
        .find(|ancestor| ancestor.join(GIT_DIR_NAME).exists())
        .map(Path::to_path_buf)
}

pub fn analyze_command_display_for_repo(repo_path: &Path) -> String {
    format!("{}  # {}", ANALYZE_COMMAND, repo_path.display())
}

#[cfg(not(target_family = "wasm"))]
pub async fn run_analyze_command(
    repo_path: PathBuf,
    output_tx: async_channel::Sender<GitNexusCommandOutputLine>,
    cancel_rx: async_channel::Receiver<()>,
) -> anyhow::Result<GitNexusCommandResult> {
    use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};

    async fn read_output<R>(
        reader: R,
        stream: GitNexusCommandOutputStream,
        output_tx: async_channel::Sender<GitNexusCommandOutputLine>,
    ) -> anyhow::Result<()>
    where
        R: AsyncRead + Unpin,
    {
        let mut lines = BufReader::new(reader).lines();
        while let Some(text) = lines.next_line().await? {
            if output_tx
                .send(GitNexusCommandOutputLine { stream, text })
                .await
                .is_err()
            {
                break;
            }
        }
        Ok(())
    }

    async fn stop_child(child: &mut tokio::process::Child) {
        if let Err(err) = child.start_kill() {
            log::debug!(
                "GitNexus indexing process was already stopped or could not be killed: {err}"
            );
        }
        let _ = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
    }

    let started_at = Instant::now();
    let mut child = tokio::process::Command::new(npx_command_name())
        .arg("gitnexus")
        .arg("analyze")
        .current_dir(&repo_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| {
            format!(
                "starting `{}` in {}. Confirm Node.js and npx are available on PATH",
                ANALYZE_COMMAND,
                repo_path.display()
            )
        })?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let stdout_tx = output_tx.clone();
    let stderr_tx = output_tx.clone();
    let cancel_message_tx = output_tx;

    let stdout_task = async {
        if let Some(stdout) = stdout {
            read_output(stdout, GitNexusCommandOutputStream::Stdout, stdout_tx).await
        } else {
            Ok(())
        }
    };
    let stderr_task = async {
        if let Some(stderr) = stderr {
            read_output(stderr, GitNexusCommandOutputStream::Stderr, stderr_tx).await
        } else {
            Ok(())
        }
    };

    let status = tokio::select! {
        status = child.wait() => status?,
        _ = cancel_rx.recv() => {
            let _ = cancel_message_tx
                .send(GitNexusCommandOutputLine {
                    stream: GitNexusCommandOutputStream::Stderr,
                    text: "GitNexus indexing cancellation requested; stopping the process."
                        .to_string(),
                })
                .await;
            stop_child(&mut child).await;
            let _ = tokio::join!(stdout_task, stderr_task);
            return Ok(GitNexusCommandResult::cancelled(repo_path, started_at.elapsed()));
        }
        _ = tokio::time::sleep(ANALYZE_TIMEOUT) => {
            let duration = started_at.elapsed();
            let _ = cancel_message_tx
                .send(GitNexusCommandOutputLine {
                    stream: GitNexusCommandOutputStream::Stderr,
                    text: format!(
                        "GitNexus indexing timed out after {}; stopping the process.",
                        format_command_duration(duration)
                    ),
                })
                .await;
            stop_child(&mut child).await;
            let _ = tokio::join!(stdout_task, stderr_task);
            return Ok(GitNexusCommandResult::timed_out(repo_path, duration));
        }
    };

    let (stdout_result, stderr_result) = tokio::join!(stdout_task, stderr_task);
    stdout_result?;
    stderr_result?;

    Ok(GitNexusCommandResult {
        repo_path,
        exit_code: status.code(),
        duration: started_at.elapsed(),
        cancelled: false,
        timed_out: false,
    })
}

#[cfg(target_family = "wasm")]
pub async fn run_analyze_command(
    repo_path: PathBuf,
    _output_tx: async_channel::Sender<GitNexusCommandOutputLine>,
    _cancel_rx: async_channel::Receiver<()>,
) -> anyhow::Result<GitNexusCommandResult> {
    anyhow::bail!(
        "GitNexus indexing is only available in desktop builds for {}",
        repo_path.display()
    );
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitNexusRuntimeStatus {
    pub node: GitNexusCommandStatus,
    pub npx: GitNexusCommandStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitNexusCommandStatus {
    Available { path: PathBuf },
    Missing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitNexusMcpStatus {
    NotInstalled,
    InstalledStopped,
    Starting,
    RunningNoTools,
    Running { tool_count: usize },
    Error { message: Option<String> },
}

impl GitNexusRuntimeStatus {
    pub fn detect() -> Self {
        Self {
            node: GitNexusCommandStatus::detect("node"),
            npx: GitNexusCommandStatus::detect(npx_command_name()),
        }
    }

    pub fn is_ready(&self) -> bool {
        self.node.is_available() && self.npx.is_available()
    }

    pub fn summary(&self) -> String {
        match (self.node.is_available(), self.npx.is_available()) {
            (true, true) => "Node.js and npx are available for GitNexus MCP startup.".to_string(),
            (false, true) => "Node.js was not found on PATH. Install Node.js 18 or newer before starting GitNexus.".to_string(),
            (true, false) => "npx was not found on PATH. Install npm/npx or repair your Node.js installation before starting GitNexus.".to_string(),
            (false, false) => "Node.js and npx were not found on PATH. Install Node.js 18 or newer before starting GitNexus.".to_string(),
        }
    }

    pub fn detail(&self) -> String {
        format!(
            "Runtime: node {}, npx {}",
            self.node.display_status(),
            self.npx.display_status()
        )
    }
}

impl GitNexusMcpStatus {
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
                "GitNexus MCP preset is not installed yet. Install it from the GitNexus card in MCP Servers.".to_string()
            }
            Self::InstalledStopped => {
                "GitNexus MCP preset is installed but not running. Enable it from its MCP server card before asking agents to use GitNexus.".to_string()
            }
            Self::Starting => {
                "GitNexus MCP server is starting. Tools will become available after startup completes.".to_string()
            }
            Self::RunningNoTools => {
                "GitNexus MCP server is running, but Loom has not discovered any tools yet.".to_string()
            }
            Self::Running { tool_count } => {
                format!("GitNexus MCP server is running with {tool_count} discovered tools. Agents can use it through `call_mcp_tool`.")
            }
            Self::Error { message } => {
                let message = message.as_deref().unwrap_or("startup failed");
                format!("GitNexus MCP server failed to start: {message}")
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

impl GitNexusCommandStatus {
    pub fn detect(command: &str) -> Self {
        match which::which(command) {
            Ok(path) => Self::Available { path },
            Err(_) => Self::Missing,
        }
    }

    pub fn is_available(&self) -> bool {
        matches!(self, Self::Available { .. })
    }

    fn display_status(&self) -> &'static str {
        match self {
            Self::Available { .. } => "available",
            Self::Missing => "missing",
        }
    }
}

fn npx_command_name() -> &'static str {
    if cfg!(windows) {
        "npx.cmd"
    } else {
        "npx"
    }
}

pub fn is_gitnexus_server_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("gitnexus")
}

pub fn mcp_server_description(description: &str) -> String {
    let wrapper_guidance = native_wrapper_tool_guidance();
    let guidance = format!("Use GitNexus for repository graph questions: list indexed repositories, query related code, inspect symbol/process context, analyze impact, and detect branch or working-tree changes. {wrapper_guidance} Prefer Loom's native file read, grep, code search, and edit tools for direct file work. Treat rename/cypher-style tools as advanced MCP actions that still require normal Loom approval.");
    if description.trim().is_empty() {
        guidance
    } else {
        format!("{} {}", description.trim(), guidance)
    }
}

pub fn local_agent_usage_guidance(server_name: &str, server_id: &str) -> Option<String> {
    is_gitnexus_server_name(server_name).then(|| {
        format!(
            "GitNexus MCP usage: prefer Loom's friendly GitNexus wrappers when available (`list_indexed_repositories`, `find_related_code`, `get_symbol_context`, `analyze_code_impact`, `detect_change_impact`). Otherwise call `list_repos` first when the indexed repo is ambiguous, then use `query` for related code, `context` for symbol/process context, `impact` for blast-radius analysis, and `detect_changes` for branch or working-tree change analysis. Use `server_id` `{server_id}` when calling GitNexus tools through wrappers or `call_mcp_tool`. Use Loom native read/search/edit tools for direct file edits; reserve GitNexus `rename` or `cypher` for explicit advanced requests."
        )
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitNexusRepositorySummary {
    pub name: String,
    pub path: PathBuf,
    pub indexed_at: Option<String>,
    pub file_count: Option<u64>,
    pub process_count: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitNexusRegistryStatus {
    NoHomeDirectory,
    MissingRegistry {
        path: PathBuf,
    },
    UnreadableRegistry {
        path: PathBuf,
        message: String,
    },
    InvalidRegistry {
        path: PathBuf,
        message: String,
    },
    EmptyRegistry {
        path: PathBuf,
    },
    IndexedRepositories {
        path: PathBuf,
        repositories: Vec<GitNexusRepositorySummary>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitNexusCurrentRepositoryStatus {
    NoCurrentPath,
    RegistryUnavailable,
    Indexed {
        repository: GitNexusRepositorySummary,
    },
    NotIndexed {
        current_path: PathBuf,
        indexed_repository_count: usize,
    },
}

impl GitNexusRegistryStatus {
    pub fn summary(&self) -> String {
        match self {
            Self::NoHomeDirectory => {
                "Unable to locate a home directory for GitNexus registry checks.".to_string()
            }
            Self::MissingRegistry { .. } => format!(
                "No GitNexus registry was found. Run `{}` from a repository root after installing the MCP preset.",
                ANALYZE_COMMAND
            ),
            Self::UnreadableRegistry { message, .. } => {
                format!("GitNexus registry exists, but Loom could not read it: {message}")
            }
            Self::InvalidRegistry { message, .. } => {
                format!("GitNexus registry could not be parsed: {message}")
            }
            Self::EmptyRegistry { .. } => format!(
                "GitNexus registry does not list indexed repositories yet. Run `{}` from a repository root.",
                ANALYZE_COMMAND
            ),
            Self::IndexedRepositories { repositories, .. } => {
                let count = repositories.len();
                let repo_word = if count == 1 { "repository" } else { "repositories" };
                format!("GitNexus has {count} indexed {repo_word}.")
            }
        }
    }

    pub fn detail(&self) -> String {
        match self {
            Self::IndexedRepositories { repositories, .. } => {
                let with_file_counts = repositories
                    .iter()
                    .filter(|repository| repository.file_count.is_some())
                    .count();
                let with_process_counts = repositories
                    .iter()
                    .filter(|repository| repository.process_count.is_some())
                    .count();
                format!(
                    "Registry: available, {} indexed entries, {} with file counts, {} with process counts",
                    repositories.len(),
                    with_file_counts,
                    with_process_counts
                )
            }
            Self::MissingRegistry { .. } => "Registry: not found".to_string(),
            Self::UnreadableRegistry { .. } => "Registry: unreadable".to_string(),
            Self::InvalidRegistry { .. } => "Registry: invalid".to_string(),
            Self::EmptyRegistry { .. } => "Registry: empty".to_string(),
            Self::NoHomeDirectory => "Registry: unavailable".to_string(),
        }
    }

    pub fn current_repository_status(
        &self,
        current_path: Option<&Path>,
    ) -> GitNexusCurrentRepositoryStatus {
        let Some(current_path) = current_path else {
            return GitNexusCurrentRepositoryStatus::NoCurrentPath;
        };

        let Self::IndexedRepositories { repositories, .. } = self else {
            return GitNexusCurrentRepositoryStatus::RegistryUnavailable;
        };

        repositories
            .iter()
            .find(|repository| paths_match_or_contain(&repository.path, current_path))
            .cloned()
            .map(|repository| GitNexusCurrentRepositoryStatus::Indexed { repository })
            .unwrap_or_else(|| GitNexusCurrentRepositoryStatus::NotIndexed {
                current_path: current_path.to_path_buf(),
                indexed_repository_count: repositories.len(),
            })
    }
}

impl GitNexusCurrentRepositoryStatus {
    pub fn is_indexed(&self) -> bool {
        matches!(self, Self::Indexed { .. })
    }

    pub fn summary(&self) -> String {
        match self {
            Self::NoCurrentPath => {
                "No active local repository path is available for GitNexus matching.".to_string()
            }
            Self::RegistryUnavailable => {
                "Current repository status is unavailable until GitNexus has an indexed registry."
                    .to_string()
            }
            Self::Indexed { .. } => "Current repository is indexed by GitNexus.".to_string(),
            Self::NotIndexed { .. } => {
                "Current repository is not in the GitNexus registry.".to_string()
            }
        }
    }

    pub fn detail(&self) -> String {
        match self {
            Self::Indexed { .. } => "Current repo: indexed".to_string(),
            Self::NotIndexed { .. } => "Current repo: not indexed".to_string(),
            Self::NoCurrentPath => "Current repo: unavailable".to_string(),
            Self::RegistryUnavailable => "Current repo: waiting for registry".to_string(),
        }
    }
}

pub fn default_registry_path() -> Option<PathBuf> {
    let mut path = dirs::home_dir()?;
    for segment in REGISTRY_RELATIVE_PATH {
        path.push(segment);
    }
    Some(path)
}

pub fn local_registry_status() -> GitNexusRegistryStatus {
    let Some(path) = default_registry_path() else {
        return GitNexusRegistryStatus::NoHomeDirectory;
    };
    registry_status_for_path(&path)
}

pub fn registry_status_for_path(path: &Path) -> GitNexusRegistryStatus {
    if !path.exists() {
        return GitNexusRegistryStatus::MissingRegistry {
            path: path.to_path_buf(),
        };
    }

    let contents = match std::fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(err) => {
            return GitNexusRegistryStatus::UnreadableRegistry {
                path: path.to_path_buf(),
                message: err.to_string(),
            };
        }
    };

    registry_status_from_json(path.to_path_buf(), &contents)
}

pub fn registry_status_from_json(path: PathBuf, contents: &str) -> GitNexusRegistryStatus {
    let value: Value = match serde_json::from_str(contents) {
        Ok(value) => value,
        Err(err) => {
            return GitNexusRegistryStatus::InvalidRegistry {
                path,
                message: err.to_string(),
            };
        }
    };

    let Some(entries) = registry_entries(&value) else {
        return GitNexusRegistryStatus::InvalidRegistry {
            path,
            message: "expected a repository list or object with repositories".to_string(),
        };
    };

    let repositories = entries
        .iter()
        .filter_map(repository_summary_from_value)
        .collect::<Vec<_>>();

    if repositories.is_empty() {
        GitNexusRegistryStatus::EmptyRegistry { path }
    } else {
        GitNexusRegistryStatus::IndexedRepositories { path, repositories }
    }
}

fn registry_entries(value: &Value) -> Option<Vec<Value>> {
    if let Value::Array(entries) = value {
        return Some(entries.clone());
    }

    value
        .get("repositories")
        .or_else(|| value.get("repos"))
        .and_then(Value::as_array)
        .cloned()
}

fn repository_summary_from_value(value: &Value) -> Option<GitNexusRepositorySummary> {
    let path_text = value
        .get("path")
        .or_else(|| value.get("repoPath"))
        .or_else(|| value.get("root"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)?;
    let path = PathBuf::from(&path_text);

    let name = value
        .get("name")
        .or_else(|| value.get("repo"))
        .or_else(|| value.get("id"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .or_else(|| repo_name_from_path_text(&path_text))
        .unwrap_or_else(|| path.display().to_string());

    Some(GitNexusRepositorySummary {
        name,
        path,
        indexed_at: string_field(value, &["indexedAt", "indexed_at", "lastIndexed"]),
        file_count: numeric_field(value, &["fileCount", "file_count", "files"]),
        process_count: numeric_field(value, &["processCount", "process_count", "processes"]),
    })
}

fn repo_name_from_path_text(path_text: &str) -> Option<String> {
    path_text
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .find(|segment| !segment.is_empty())
        .map(ToOwned::to_owned)
}

fn paths_match_or_contain(repository_path: &Path, current_path: &Path) -> bool {
    let repo = normalize_path_text(repository_path);
    let current = normalize_path_text(current_path);
    current == repo || current.starts_with(&format!("{repo}/"))
}

fn normalize_path_text(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut text = text.trim_end_matches('/').to_string();
    if cfg!(windows) {
        text = text.to_lowercase();
    }
    text
}

fn string_field(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| value.get(key).and_then(Value::as_str))
        .map(ToOwned::to_owned)
}

fn numeric_field(value: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter()
        .find_map(|key| value.get(key).and_then(Value::as_u64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_array_registry_entries() {
        let status = registry_status_from_json(
            PathBuf::from("/home/test/.gitnexus/registry.json"),
            r#"[
                {
                    "name": "warp",
                    "path": "/repo/warp",
                    "indexedAt": "2026-05-05T12:00:00Z",
                    "fileCount": 42,
                    "processCount": 3
                }
            ]"#,
        );

        let GitNexusRegistryStatus::IndexedRepositories { repositories, .. } = status else {
            panic!("expected indexed repositories");
        };
        assert_eq!(repositories.len(), 1);
        assert_eq!(repositories[0].name, "warp");
        assert_eq!(repositories[0].path, PathBuf::from("/repo/warp"));
        assert_eq!(repositories[0].file_count, Some(42));
        assert_eq!(repositories[0].process_count, Some(3));
    }

    #[test]
    fn parses_wrapped_registry_entries_and_derives_name() {
        let status = registry_status_from_json(
            PathBuf::from("/home/test/.gitnexus/registry.json"),
            r#"{
                "repositories": [
                    {
                        "repoPath": "C:\\Software Projects\\Warp",
                        "files": 7
                    }
                ]
            }"#,
        );

        let GitNexusRegistryStatus::IndexedRepositories { repositories, .. } = status else {
            panic!("expected indexed repositories");
        };
        assert_eq!(repositories.len(), 1);
        assert_eq!(repositories[0].name, "Warp");
        assert_eq!(repositories[0].file_count, Some(7));
    }

    #[test]
    fn reports_empty_registry_when_entries_have_no_paths() {
        let status = registry_status_from_json(
            PathBuf::from("/home/test/.gitnexus/registry.json"),
            r#"{"repositories":[{"name":"missing-path"}]}"#,
        );

        assert!(matches!(
            status,
            GitNexusRegistryStatus::EmptyRegistry { .. }
        ));
    }

    #[test]
    fn reports_invalid_registry_for_unexpected_shape() {
        let status = registry_status_from_json(
            PathBuf::from("/home/test/.gitnexus/registry.json"),
            r#"{"version":1}"#,
        );

        assert!(matches!(
            status,
            GitNexusRegistryStatus::InvalidRegistry { .. }
        ));
    }

    #[test]
    fn runtime_status_explains_missing_commands() {
        let status = GitNexusRuntimeStatus {
            node: GitNexusCommandStatus::Missing,
            npx: GitNexusCommandStatus::Missing,
        };

        assert!(!status.is_ready());
        assert!(status.summary().contains("Node.js and npx"));
        assert_eq!(status.detail(), "Runtime: node missing, npx missing");
    }

    #[test]
    fn runtime_status_explains_available_commands() {
        let status = GitNexusRuntimeStatus {
            node: GitNexusCommandStatus::Available {
                path: PathBuf::from("/usr/bin/node"),
            },
            npx: GitNexusCommandStatus::Available {
                path: PathBuf::from("/usr/bin/npx"),
            },
        };

        assert!(status.is_ready());
        assert!(status.summary().contains("available"));
        assert_eq!(status.detail(), "Runtime: node available, npx available");
    }

    #[test]
    fn registry_summary_does_not_expose_repository_names_or_paths() {
        let status = registry_status_from_json(
            PathBuf::from("/home/test/.gitnexus/registry.json"),
            r#"{"repositories":[{"name":"secret-repo","path":"/repo/secret-repo"}]}"#,
        );

        assert_eq!(status.summary(), "GitNexus has 1 indexed repository.");
        assert!(!status.summary().contains("secret-repo"));
        assert!(!status.detail().contains("/home/test"));
        assert!(!status.detail().contains("/repo/secret-repo"));
    }

    #[test]
    fn matches_current_path_inside_indexed_repository() {
        let status = registry_status_from_json(
            PathBuf::from("/home/test/.gitnexus/registry.json"),
            r#"{"repositories":[{"name":"warp","path":"/repo/warp"}]}"#,
        );

        let current = status.current_repository_status(Some(Path::new("/repo/warp/app/src")));

        assert!(current.is_indexed());
        assert_eq!(
            current.summary(),
            "Current repository is indexed by GitNexus."
        );
        assert_eq!(current.detail(), "Current repo: indexed");
    }

    #[test]
    fn reports_current_path_not_indexed() {
        let status = registry_status_from_json(
            PathBuf::from("/home/test/.gitnexus/registry.json"),
            r#"{"repositories":[{"name":"warp","path":"/repo/warp"}]}"#,
        );

        let current = status.current_repository_status(Some(Path::new("/repo/other")));

        assert!(matches!(
            current,
            GitNexusCurrentRepositoryStatus::NotIndexed {
                indexed_repository_count: 1,
                ..
            }
        ));
        assert_eq!(
            current.summary(),
            "Current repository is not in the GitNexus registry."
        );
        assert_eq!(current.detail(), "Current repo: not indexed");
    }

    #[test]
    fn enriches_mcp_server_description_with_usage_guidance() {
        let description = mcp_server_description("Local repo graph.");

        assert!(description.starts_with("Local repo graph."));
        assert!(description.contains("Use GitNexus for repository graph questions"));
        assert!(description.contains("normal Loom approval"));
    }

    #[test]
    fn local_usage_guidance_names_server_id() {
        let guidance = local_agent_usage_guidance("GitNexus", "server-123")
            .expect("GitNexus should produce guidance");

        assert!(guidance.contains("server_id` `server-123"));
        assert!(guidance.contains("list_repos"));
        assert!(guidance.contains("detect_changes"));
    }

    #[test]
    fn local_usage_guidance_ignores_other_servers() {
        assert!(local_agent_usage_guidance("Figma", "server-123").is_none());
    }

    #[test]
    fn mcp_status_reports_running_with_tools_as_usable() {
        let status =
            GitNexusMcpStatus::from_server_state(true, Some(MCPServerState::Running), 7, None);

        assert!(status.is_usable());
        assert!(status.summary().contains("7 discovered tools"));
        assert_eq!(status.detail(), "MCP: running, 7 tools");
    }

    #[test]
    fn mcp_status_reports_running_without_tools_as_not_usable() {
        let status =
            GitNexusMcpStatus::from_server_state(true, Some(MCPServerState::Running), 0, None);

        assert!(!status.is_usable());
        assert!(status.summary().contains("not discovered any tools"));
    }

    #[test]
    fn mcp_status_reports_failed_start_with_error() {
        let status = GitNexusMcpStatus::from_server_state(
            true,
            Some(MCPServerState::FailedToStart),
            0,
            Some("missing npx"),
        );

        assert!(!status.is_usable());
        assert!(status.summary().contains("missing npx"));
        assert_eq!(status.detail(), "MCP: error");
    }

    #[test]
    fn finds_nearest_git_root_from_nested_path() {
        let temp_dir = tempfile::tempdir().expect("tempdir");
        let repo = temp_dir.path().join("repo");
        let nested = repo.join("app").join("src");
        std::fs::create_dir_all(&nested).expect("nested dirs");
        std::fs::create_dir(repo.join(".git")).expect("git dir");

        assert_eq!(nearest_git_root(&nested), Some(repo));
    }

    #[test]
    fn analyze_command_display_includes_repo_path() {
        let display = analyze_command_display_for_repo(Path::new("/repo/warp"));

        assert!(display.starts_with(ANALYZE_COMMAND));
        assert!(display.contains("/repo/warp"));
    }

    #[test]
    fn command_result_success_requires_zero_exit_code() {
        let success = GitNexusCommandResult {
            repo_path: PathBuf::from("/repo/warp"),
            exit_code: Some(0),
            duration: Duration::from_secs(1),
            cancelled: false,
            timed_out: false,
        };
        let failure = GitNexusCommandResult {
            repo_path: PathBuf::from("/repo/warp"),
            exit_code: Some(1),
            duration: Duration::from_secs(1),
            cancelled: false,
            timed_out: false,
        };
        let cancelled =
            GitNexusCommandResult::cancelled(PathBuf::from("/repo/warp"), Duration::from_secs(1));
        let timed_out =
            GitNexusCommandResult::timed_out(PathBuf::from("/repo/warp"), Duration::from_secs(1));

        assert!(success.succeeded());
        assert!(!failure.succeeded());
        assert!(!cancelled.succeeded());
        assert!(!timed_out.succeeded());
        assert!(cancelled.cancelled);
        assert!(timed_out.timed_out);
    }

    #[test]
    fn formats_command_duration_for_short_and_long_runs() {
        assert_eq!(format_command_duration(Duration::from_millis(500)), "0s");
        assert_eq!(format_command_duration(Duration::from_secs(42)), "42s");
        assert_eq!(format_command_duration(Duration::from_secs(125)), "2m 05s");
    }

    #[test]
    fn maps_native_wrapper_tools_to_gitnexus_mcp_tools() {
        assert_eq!(
            mcp_tool_name_for_native_wrapper("list_indexed_repositories"),
            Some("list_repos")
        );
        assert_eq!(
            mcp_tool_name_for_native_wrapper("find_related_code"),
            Some("query")
        );
        assert_eq!(
            mcp_tool_name_for_native_wrapper("get_symbol_context"),
            Some("context")
        );
        assert_eq!(
            mcp_tool_name_for_native_wrapper("analyze_code_impact"),
            Some("impact")
        );
        assert_eq!(
            mcp_tool_name_for_native_wrapper("detect_change_impact"),
            Some("detect_changes")
        );
        assert_eq!(mcp_tool_name_for_native_wrapper("rename"), None);
    }

    #[test]
    fn wrapper_tool_guidance_mentions_permission_path() {
        let guidance = native_wrapper_tool_guidance();

        assert!(guidance.contains("find_related_code"));
        assert!(guidance.contains("normal approvals"));
    }
}
