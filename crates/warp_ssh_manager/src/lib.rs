//! SSH 管理器数据层 — 持久化的服务器 / 文件夹树 + OS keychain 凭据存储 +
//! 命令拼装。UI 与 PTY 注入逻辑放在 `app/src/ssh_manager/` 与 `secret_injector`
//! 模块,这里保持纯 Rust、无 warpui 依赖、可单独 `cargo test` 跑。

pub mod db;
pub mod host_metrics;
pub mod repository;
pub mod secrets;
pub mod ssh_command;
pub mod ssh_config_parser;
pub mod types;

pub use db::{set_database_path, with_conn};
pub use host_metrics::{
    REMOTE_METRICS_PROBE_MARKER, RemoteHostMetrics, RemoteMetricSource,
    build_remote_metrics_probe_command, parse_remote_metrics_probe_output,
};
pub use repository::{SshRepository, SshRepositoryError};
pub use secrets::{KeychainSecretStore, SecretKind, SshSecretStore, SshSecretStoreError};
pub use ssh_command::{
    ConnectionTestResult, build_ssh_args, build_ssh_args_with_proxy_jump, build_ssh_command_line,
    build_ssh_command_line_with_proxy_jump, test_connection,
};
pub use ssh_config_parser::{
    LoadOutcome, LoadResult, SshConfigCandidate, default_ssh_config_path, load_candidates,
    load_candidates_from, parse_ssh_config,
};
pub use types::ConnectionStatus;
pub use types::{
    AuthType, NodeKind, SshJumpHop, SshJumpHopRole, SshJumpRoute, SshJumpRouteError, SshNode,
    SshServerInfo,
};
