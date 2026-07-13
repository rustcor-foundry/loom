//! Profile-scoped prompt template foundations for Loom.
//!
//! Local Agent, Active AI, and Next Command helper calls can render these templates today. Loom
//! appends the app-owned tool and output contracts after custom prompt text.
//! Template data is local-only and non-secret.

use crate::ai::execution_profiles::profiles::AIExecutionProfileInfo;
use anyhow::{Context as _, Result};
use handlebars::{get_arguments, render_template};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use warp_core::user_preferences::GetUserPreferences;
use warpui::AppContext;

const PROMPT_TEMPLATES_PREF_KEY: &str = "OpenModelPromptTemplates";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PromptTemplateSlot {
    AgentSystem,
    ActiveAI,
    NextCommand,
}

pub(crate) fn profile_key_for_info(profile: &AIExecutionProfileInfo) -> String {
    if let Some(sync_id) = profile.sync_id() {
        return format!("sync:{}", sync_id.uid());
    }

    if profile.data().is_default_profile {
        return "default".to_string();
    }

    format!("client:{}", profile.id())
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PromptTemplateSet {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) agent_system: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) active_ai: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) next_command: Option<String>,
}

impl PromptTemplateSet {
    pub(crate) fn template(&self, slot: PromptTemplateSlot) -> Option<&str> {
        match slot {
            PromptTemplateSlot::AgentSystem => self.agent_system.as_deref(),
            PromptTemplateSlot::ActiveAI => self.active_ai.as_deref(),
            PromptTemplateSlot::NextCommand => self.next_command.as_deref(),
        }
    }

    pub(crate) fn set_template(&mut self, slot: PromptTemplateSlot, template: Option<String>) {
        let template = template.and_then(|template| {
            let trimmed = template.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        });

        match slot {
            PromptTemplateSlot::AgentSystem => self.agent_system = template,
            PromptTemplateSlot::ActiveAI => self.active_ai = template,
            PromptTemplateSlot::NextCommand => self.next_command = template,
        }
    }

    fn is_empty(&self) -> bool {
        self.agent_system.is_none() && self.active_ai.is_none() && self.next_command.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PromptTemplateStore {
    #[serde(default)]
    profiles: BTreeMap<String, PromptTemplateSet>,
}

impl PromptTemplateStore {
    pub(crate) fn template_set(&self, profile_key: &str) -> Option<&PromptTemplateSet> {
        self.profiles.get(profile_key)
    }

    pub(crate) fn set_template(
        &mut self,
        profile_key: impl Into<String>,
        slot: PromptTemplateSlot,
        template: Option<String>,
    ) {
        let profile_key = profile_key.into();
        let mut set = self.profiles.remove(&profile_key).unwrap_or_default();
        set.set_template(slot, template);
        if !set.is_empty() {
            self.profiles.insert(profile_key, set);
        }
    }

    fn from_json(raw: &str) -> Result<Self> {
        serde_json::from_str(raw).context("Failed to parse prompt templates")
    }

    fn to_json(&self) -> Result<String> {
        serde_json::to_string_pretty(self).context("Failed to serialize prompt templates")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PromptTemplateContext {
    values: BTreeMap<String, String>,
}

impl PromptTemplateContext {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn with_value(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.values.insert(key.into(), value.into());
        self
    }

    pub(crate) fn with_optional_value(
        self,
        key: impl Into<String>,
        value: Option<impl Into<String>>,
    ) -> Self {
        if let Some(value) = value {
            self.with_value(key, value)
        } else {
            self
        }
    }

    fn allowed_keys(&self) -> BTreeSet<String> {
        self.values.keys().cloned().collect()
    }

    fn as_render_map(&self) -> HashMap<String, String> {
        self.values
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PromptTemplateRender {
    BuiltIn {
        prompt: String,
    },
    Custom {
        prompt: String,
    },
    Fallback {
        prompt: String,
        reason: PromptTemplateRenderError,
    },
}

impl PromptTemplateRender {
    #[cfg(test)]
    pub(crate) fn prompt(&self) -> &str {
        match self {
            Self::BuiltIn { prompt } | Self::Custom { prompt } | Self::Fallback { prompt, .. } => {
                prompt
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PromptTemplateRenderError {
    DisallowedVariables(Vec<String>),
    EmptyRenderedPrompt,
}

pub(crate) fn render_prompt_template(
    template: Option<&str>,
    context: &PromptTemplateContext,
    built_in_prompt: &str,
) -> PromptTemplateRender {
    let Some(template) = template
        .map(str::trim)
        .filter(|template| !template.is_empty())
    else {
        return PromptTemplateRender::BuiltIn {
            prompt: built_in_prompt.to_string(),
        };
    };

    let allowed = context.allowed_keys();
    let mut disallowed = get_arguments(template)
        .into_iter()
        .filter(|argument| !allowed.contains(argument))
        .collect::<Vec<_>>();
    disallowed.sort();
    disallowed.dedup();

    if !disallowed.is_empty() {
        return PromptTemplateRender::Fallback {
            prompt: built_in_prompt.to_string(),
            reason: PromptTemplateRenderError::DisallowedVariables(disallowed),
        };
    }

    let rendered = render_template(template, &context.as_render_map());
    if rendered.trim().is_empty() {
        return PromptTemplateRender::Fallback {
            prompt: built_in_prompt.to_string(),
            reason: PromptTemplateRenderError::EmptyRenderedPrompt,
        };
    }

    PromptTemplateRender::Custom { prompt: rendered }
}

pub(crate) fn load_prompt_template_store(app: &AppContext) -> PromptTemplateStore {
    match app
        .private_user_preferences()
        .read_value(PROMPT_TEMPLATES_PREF_KEY)
        .unwrap_or_default()
    {
        Some(raw) => PromptTemplateStore::from_json(&raw).unwrap_or_else(|error| {
            log::warn!("Failed to load prompt templates: {error}");
            PromptTemplateStore::default()
        }),
        None => PromptTemplateStore::default(),
    }
}

pub(crate) fn save_prompt_template_store(
    app: &mut AppContext,
    store: &PromptTemplateStore,
) -> Result<()> {
    app.private_user_preferences()
        .write_value(PROMPT_TEMPLATES_PREF_KEY, store.to_json()?)
        .context("Failed to persist prompt templates")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> PromptTemplateContext {
        PromptTemplateContext::new()
            .with_value("profile_name", "Local")
            .with_value("base_model", "ollama:qwen2.5-coder:7b")
            .with_value("cwd", "C:/repo")
    }

    #[test]
    fn renders_allowlisted_variables() {
        let result = render_prompt_template(
            Some("Use {{base_model}} for {{profile_name}} in {{cwd}}."),
            &context(),
            "built in",
        );

        assert_eq!(
            result,
            PromptTemplateRender::Custom {
                prompt: "Use ollama:qwen2.5-coder:7b for Local in C:/repo.".to_string()
            }
        );
    }

    #[test]
    fn disallowed_variables_fall_back_to_builtin() {
        let result =
            render_prompt_template(Some("Use {{api_key}}."), &context(), "built in prompt");

        assert_eq!(result.prompt(), "built in prompt");
        assert_eq!(
            result,
            PromptTemplateRender::Fallback {
                prompt: "built in prompt".to_string(),
                reason: PromptTemplateRenderError::DisallowedVariables(vec!["api_key".to_string()])
            }
        );
    }

    #[test]
    fn blank_templates_use_builtin_prompt() {
        let result = render_prompt_template(Some("  "), &context(), "built in prompt");

        assert_eq!(
            result,
            PromptTemplateRender::BuiltIn {
                prompt: "built in prompt".to_string()
            }
        );
    }

    #[test]
    fn store_clears_empty_profile_sets() {
        let mut store = PromptTemplateStore::default();
        store.set_template(
            "default",
            PromptTemplateSlot::AgentSystem,
            Some("Be concise.".to_string()),
        );
        assert!(store.template_set("default").is_some());

        store.set_template("default", PromptTemplateSlot::AgentSystem, None);
        assert!(store.template_set("default").is_none());
    }

    #[test]
    fn store_json_round_trips() {
        let mut store = PromptTemplateStore::default();
        store.set_template(
            "default",
            PromptTemplateSlot::NextCommand,
            Some("Suggest a command for {{cwd}}.".to_string()),
        );

        let raw = store.to_json().expect("store should serialize");
        let parsed = PromptTemplateStore::from_json(&raw).expect("store should parse");

        assert_eq!(parsed, store);
    }
}
