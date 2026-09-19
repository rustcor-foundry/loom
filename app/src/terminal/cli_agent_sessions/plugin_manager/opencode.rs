use std::sync::LazyLock;

use async_trait::async_trait;

use super::{CliAgentPluginManager, PluginInstructionStep, PluginInstructions};

const MINIMUM_PLUGIN_VERSION: &str = "0.1.5";

pub(super) struct OpenCodePluginManager;

#[async_trait]
impl CliAgentPluginManager for OpenCodePluginManager {
    fn minimum_plugin_version(&self) -> &'static str {
        MINIMUM_PLUGIN_VERSION
    }

    fn can_auto_install(&self) -> bool {
        false
    }

    fn supports_update(&self) -> bool {
        false
    }

    fn install_instructions(&self) -> &'static PluginInstructions {
        &INSTALL_INSTRUCTIONS
    }

    fn update_instructions(&self) -> &'static PluginInstructions {
        &UPDATE_INSTRUCTIONS
    }
}

static INSTALL_INSTRUCTIONS: LazyLock<PluginInstructions> = LazyLock::new(|| {
    PluginInstructions {
        title: "Install Loom Plugin for OpenCode",
        subtitle: "Loom-owned OpenCode plugin distribution is not available in this build.",
        steps: &[
            PluginInstructionStep {
                description: "Open or create your opencode.json. This can be in your project root, or the global config path:",
                command: "~/.config/opencode/opencode.json",
                executable: false,
                link: None,
            },
            PluginInstructionStep {
                description: "Do not add the inherited Warp-owned plugin package. Loom will enable this path once a Loom-owned OpenCode plugin is published.",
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
        title: "Update Loom Plugin for OpenCode",
        subtitle: "Loom-owned OpenCode plugin updates are not available in this build.",
        steps: &[
            PluginInstructionStep {
                description: "Open or create your opencode.json. This can be in your project root, or the global config path:",
                command: "~/.config/opencode/opencode.json",
                executable: false,
                link: None,
            },
            PluginInstructionStep {
                description: "Existing Warp-owned OpenCode plugin installs are not updated by Loom. Revisit this once a Loom-owned plugin is published.",
                command: "",
                executable: false,
                link: None,
            },
        ],
        post_install_notes: &[],
    }
});

#[cfg(test)]
#[path = "opencode_tests.rs"]
mod tests;
