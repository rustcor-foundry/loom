//! Tips for cloud mode loading screen.

use crate::ai::agent_tips::AITip;
use warpui::keymap::Keystroke;
use warpui::AppContext;

/// A cloud mode tip with text and optional link.
#[derive(Clone, Debug)]
pub struct CloudModeTip {
    text: String,
    link: Option<String>,
}

impl CloudModeTip {
    pub fn new(text: impl Into<String>, link: Option<impl Into<String>>) -> Self {
        Self {
            text: text.into(),
            link: link.map(|l| l.into()),
        }
    }
}

impl AITip for CloudModeTip {
    fn keystroke(&self, _app: &AppContext) -> Option<Keystroke> {
        None
    }

    fn link(&self) -> Option<String> {
        self.link.clone()
    }

    fn description(&self) -> &str {
        &self.text
    }

    // Uses the default implementation which adds "Tip: " prefix and parses backticks as inline code
}

/// Returns a collection of tips for the cloud mode loading screen.
pub fn get_cloud_mode_tips() -> Vec<CloudModeTip> {
    vec![
        CloudModeTip::new(
            "Use hosted cloud agents when you want work to keep running after you close Loom.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Local agent sessions can continue the same task once a hosted run is finished.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Agent profiles let you choose different models and permission defaults per workflow.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Local AI, BYOK providers, and CLI-backed models stay available independently of hosted credits.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Use MCP servers to give agents explicit access to project tools and data sources.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Keep MCP allowlists tight so agents only call the tools intended for the current profile.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Index the repo with `/init` so local and hosted agents can use project-specific guidance.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Attach files, blocks, URLs, and Loom Drive objects with `@` when an agent needs more context.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Use the code review panel to inspect agent-generated diffs before applying or committing them.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Use reusable prompts for repeatable maintenance tasks such as triage, summaries, or cleanup.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Create reusable environments with Docker images when a hosted agent needs consistent tooling.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Hosted sessions are useful for long-running jobs, while local sessions are best for tight feedback loops.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Shared session links help teammates inspect the same agent run when hosted collaboration is enabled.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Fork a completed hosted session into Loom to review, refine, or continue the work locally.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Internal tools can call agents through explicit integrations without changing local AI defaults.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Scheduled agents are best for bounded, auditable tasks such as stale flag cleanup.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Remote dev boxes and CI runners can use CLI-backed providers without taking over local settings.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "File-based MCP configs stay behind explicit settings so checked-in config cannot silently run tools.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Use personal secrets for credentials that should only be available to your own agent runs.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
        CloudModeTip::new(
            "Team secrets should be limited to shared infrastructure credentials that agents genuinely need.",
            Some("https://github.com/rustcor-foundry/loom"),
        ),
    ]
}
