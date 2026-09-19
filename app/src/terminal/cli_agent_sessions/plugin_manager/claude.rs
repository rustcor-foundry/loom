use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use async_trait::async_trait;
use serde_json::Value;

use super::{
    compare_versions, CliAgentPluginManager, PluginInstallError, PluginInstructionStep,
    PluginInstructions,
};
use crate::terminal::shell::ShellType;

const PLUGIN_KEY: &str = "warp@claude-code-warp";
const MINIMUM_PLUGIN_VERSION: &str = "2.1.0";

pub(super) struct ClaudeCodePluginManager;

impl ClaudeCodePluginManager {
    pub(super) fn new(
        shell_path: Option<PathBuf>,
        shell_type: Option<ShellType>,
        path_env_var: Option<String>,
    ) -> Self {
        let _ = (shell_path, shell_type, path_env_var);
        Self
    }
}

#[async_trait]
impl CliAgentPluginManager for ClaudeCodePluginManager {
    fn minimum_plugin_version(&self) -> &'static str {
        MINIMUM_PLUGIN_VERSION
    }

    fn can_auto_install(&self) -> bool {
        false
    }

    fn is_installed(&self) -> bool {
        let Ok(claude_dir) = claude_home_dir() else {
            return false;
        };
        check_installed(&claude_dir)
    }

    async fn install(&self) -> Result<(), PluginInstallError> {
        Err(PluginInstallError {
            message:
                "Claude Code plugin auto-install is gated until a Loom-owned plugin is published"
                    .to_owned(),
            log: String::new(),
        })
    }

    async fn update(&self) -> Result<(), PluginInstallError> {
        Err(PluginInstallError {
            message:
                "Claude Code plugin auto-update is gated until a Loom-owned plugin is published"
                    .to_owned(),
            log: String::new(),
        })
    }

    fn install_success_message(&self) -> &'static str {
        "Loom plugin installed. Please run /reload-plugins to activate."
    }

    fn update_success_message(&self) -> &'static str {
        "Loom plugin updated. Please run /reload-plugins to activate."
    }

    fn install_instructions(&self) -> &'static PluginInstructions {
        &INSTALL_INSTRUCTIONS
    }

    fn update_instructions(&self) -> &'static PluginInstructions {
        &UPDATE_INSTRUCTIONS
    }

    fn supports_update(&self) -> bool {
        false
    }

    fn needs_update(&self) -> bool {
        let Ok(claude_dir) = claude_home_dir() else {
            return false;
        };
        match installed_version(&claude_dir) {
            Some(v) => compare_versions(&v, MINIMUM_PLUGIN_VERSION).is_lt(),
            // No version field means very old plugin.
            None => check_installed(&claude_dir),
        }
    }

    async fn install_platform_plugin(&self) -> Result<(), PluginInstallError> {
        Ok(())
    }
}

static INSTALL_INSTRUCTIONS: LazyLock<PluginInstructions> = LazyLock::new(|| {
    PluginInstructions {
        title: "Install Loom Plugin for Claude Code",
        subtitle: "Loom-owned Claude Code plugin distribution is not available in this build.",
        steps: &[
            PluginInstructionStep {
                description: "Use local AI, BYOK providers, or CLI backends without installing a hosted notification plugin. Loom will enable this install path once a Loom-owned plugin is published.",
                command: "",
                executable: false,
                link: None,
            },
        ],
        post_install_notes: &[],
    }
});

static UPDATE_INSTRUCTIONS: LazyLock<PluginInstructions> = LazyLock::new(|| {
    PluginInstructions {
    title: "Update Loom Plugin for Claude Code",
    subtitle: "Loom-owned Claude Code plugin updates are not available in this build.",
    steps: &[
        PluginInstructionStep {
            description: "Existing Warp-owned Claude Code plugin installs are not updated by Loom. Revisit this once a Loom-owned plugin is published.",
            command: "",
            executable: false,
            link: None,
        },
    ],
    post_install_notes: &[],
}
});

fn check_installed(claude_dir: &Path) -> bool {
    let plugins_path = claude_dir.join("plugins").join("installed_plugins.json");
    let Ok(contents) = fs::read_to_string(plugins_path) else {
        return false;
    };
    let Ok(parsed) = serde_json::from_str::<Value>(&contents) else {
        return false;
    };
    parsed
        .get("plugins")
        .and_then(|p| p.get(PLUGIN_KEY))
        .and_then(|v| v.as_array())
        .map(|arr| !arr.is_empty())
        .unwrap_or(false)
}

/// Reads the installed version string for the legacy Claude Code plugin, if present.
fn installed_version(claude_dir: &Path) -> Option<String> {
    let plugins_path = claude_dir.join("plugins").join("installed_plugins.json");
    let contents = fs::read_to_string(plugins_path).ok()?;
    let parsed: Value = serde_json::from_str(&contents).ok()?;
    parsed
        .get("plugins")?
        .get(PLUGIN_KEY)?
        .as_array()?
        .first()?
        .get("version")?
        .as_str()
        .map(|s| s.to_owned())
}

/// Checks `CLAUDE_HOME` env var first, falls back to `~/.claude`.
fn claude_home_dir() -> io::Result<PathBuf> {
    if let Ok(claude_home) = env::var("CLAUDE_HOME") {
        return Ok(PathBuf::from(claude_home));
    }
    dirs::home_dir()
        .map(|home| home.join(".claude"))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "could not determine home directory",
            )
        })
}

#[cfg(test)]
#[path = "claude_tests.rs"]
mod tests;
