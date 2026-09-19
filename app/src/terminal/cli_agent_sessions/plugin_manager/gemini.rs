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

const EXTENSION_NAME: &str = "gemini-warp";

const MINIMUM_PLUGIN_VERSION: &str = "1.0.0";

pub(super) struct GeminiPluginManager;

impl GeminiPluginManager {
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
impl CliAgentPluginManager for GeminiPluginManager {
    fn minimum_plugin_version(&self) -> &'static str {
        MINIMUM_PLUGIN_VERSION
    }

    fn can_auto_install(&self) -> bool {
        false
    }

    fn is_installed(&self) -> bool {
        let Ok(extensions_dir) = gemini_extensions_dir() else {
            return false;
        };
        check_installed(&extensions_dir)
    }

    fn needs_update(&self) -> bool {
        let Ok(extensions_dir) = gemini_extensions_dir() else {
            return false;
        };
        match installed_version(&extensions_dir) {
            Some(v) => compare_versions(&v, MINIMUM_PLUGIN_VERSION).is_lt(),
            // No version field means very old or malformed extension.
            None => check_installed(&extensions_dir),
        }
    }

    async fn install(&self) -> Result<(), PluginInstallError> {
        Err(PluginInstallError {
            message:
                "Gemini CLI plugin auto-install is gated until a Loom-owned extension is published"
                    .to_owned(),
            log: String::new(),
        })
    }

    async fn update(&self) -> Result<(), PluginInstallError> {
        Err(PluginInstallError {
            message:
                "Gemini CLI plugin auto-update is gated until a Loom-owned extension is published"
                    .to_owned(),
            log: String::new(),
        })
    }

    fn install_success_message(&self) -> &'static str {
        "Loom plugin installed. Please restart Gemini CLI to activate."
    }

    fn update_success_message(&self) -> &'static str {
        "Loom plugin updated. Please restart Gemini CLI to activate."
    }

    fn install_instructions(&self) -> &'static PluginInstructions {
        &INSTALL_INSTRUCTIONS
    }

    fn supports_update(&self) -> bool {
        false
    }

    fn update_instructions(&self) -> &'static PluginInstructions {
        &UPDATE_INSTRUCTIONS
    }
}

static INSTALL_INSTRUCTIONS: LazyLock<PluginInstructions> = LazyLock::new(|| {
    PluginInstructions {
    title: "Install Loom Plugin for Gemini CLI",
    subtitle: "Loom-owned Gemini CLI plugin distribution is not available in this build.",
    steps: &[PluginInstructionStep {
        description: "Use local AI, BYOK providers, or CLI backends without installing a hosted notification plugin. Loom will enable this install path once a Loom-owned extension is published.",
        command: "",
        executable: false,
        link: None,
    }],
    post_install_notes: &[],
}
});

static UPDATE_INSTRUCTIONS: LazyLock<PluginInstructions> = LazyLock::new(|| {
    PluginInstructions {
    title: "Update Loom Plugin for Gemini CLI",
    subtitle: "Loom-owned Gemini CLI plugin updates are not available in this build.",
    steps: &[PluginInstructionStep {
        description: "Existing Warp-owned Gemini plugin installs are not updated by Loom. Revisit this once a Loom-owned extension is published.",
        command: "",
        executable: false,
        link: None,
    }],
    post_install_notes: &[],
}
});

fn check_installed(extensions_dir: &Path) -> bool {
    let manifest_path = extensions_dir
        .join(EXTENSION_NAME)
        .join("gemini-extension.json");
    let Ok(contents) = fs::read_to_string(manifest_path) else {
        return false;
    };
    serde_json::from_str::<Value>(&contents).is_ok()
}

/// Reads the installed version string for the legacy Gemini extension, if present.
fn installed_version(extensions_dir: &Path) -> Option<String> {
    let manifest_path = extensions_dir
        .join(EXTENSION_NAME)
        .join("gemini-extension.json");
    let contents = fs::read_to_string(manifest_path).ok()?;
    let parsed: Value = serde_json::from_str(&contents).ok()?;
    parsed.get("version")?.as_str().map(|s| s.to_owned())
}

/// Returns the path to `~/.gemini/extensions`.
fn gemini_extensions_dir() -> io::Result<PathBuf> {
    dirs::home_dir()
        .map(|home| home.join(".gemini").join("extensions"))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "could not determine home directory",
            )
        })
}

#[cfg(test)]
#[path = "gemini_tests.rs"]
mod tests;
