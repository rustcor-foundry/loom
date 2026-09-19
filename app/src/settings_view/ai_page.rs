#[cfg(not(target_family = "wasm"))]
use crate::ai::aws_credentials::refresh_aws_credentials;
use crate::ai::blocklist::agent_view::agent_input_footer::editor::{
    AgentToolbarEditorMode, AgentToolbarInlineEditor,
};
use crate::ai::blocklist::BlocklistAIPermissions;
use crate::ai::execution_profiles::model_menu_items::available_model_menu_items;
use crate::ai::execution_profiles::profiles::{
    AIExecutionProfilesModel, AIExecutionProfilesModelEvent, ClientProfileId,
};
use crate::ai::execution_profiles::{ActionPermission, WriteToPtyPermission};
use crate::ai::llms::{
    is_using_api_key_for_provider, provider_template_model_id, provider_template_model_is_ready,
    DisableReason, LLMId, LLMPreferences, LLMPreferencesEvent, LLMProvider,
    PROVIDER_TEMPLATE_MODEL_PREFIX,
};
use crate::ai::local_model_discovery::{
    normalize_openai_compatible_base_url, LocalBackendKind, LocalBackendStatus,
};
use crate::ai::mcp::TemplatableMCPServerManager;
use crate::ai::models_dev::{self, ModelsDevCatalog, ModelsDevModel, ModelsDevProvider};
use crate::ai::paths::host_native_absolute_path;
use crate::ai::provider_protocols::{
    known_provider_protocol, normalize_provider_id, KnownProviderSetupKind, ProviderProtocol,
};
use crate::ai::provider_templates::{
    self, remove_provider_template, ProviderTemplate, ProviderTemplateKind, ProviderTemplateUpsert,
};
use crate::auth::auth_manager::{AuthManager, LoginGatedFeature};
use crate::auth::auth_view_modal::AuthViewVariant;
use crate::auth::{hosted_account_support_enabled, AuthStateProvider};
use crate::cloud_object::model::persistence::{CloudModel, CloudModelEvent};
use crate::cloud_object::GenericStringObjectFormat::Json;
use crate::cloud_object::JsonObjectType;
use crate::cloud_object::ObjectType;
use crate::modal::{Modal, ModalEvent, ModalViewState};

use crate::editor::{EditorOptions, InteractionState, SingleLineEditorOptions, TextColors};
use crate::settings::InputSettings;
use crate::settings::{
    AIAutoDetectionEnabled, AICommandDenylist, AISettingsChangedEvent,
    AgentModeCodingPermissionsType, AgentModeCommandExecutionDenylist,
    AgentModeCommandExecutionPredicate, AgentModeQuerySuggestionsEnabled, ApiKeysEnabled,
    AwsBedrockAutoLogin, AwsBedrockCredentialsEnabled, CanUseWarpCreditsWithByok, CodeSettings,
    CodebaseContextEnabled, FileBasedMcpEnabled, GitOperationsAutogenEnabled,
    IncludeAgentCommandsInHistory, IntelligentAutosuggestionsEnabled, LocalAIEnabled,
    LocalAIHermesAgentEnabled, LocalAILlamaCppEnabled, LocalAIOllamaEnabled, MemoryEnabled,
    NLDInTerminalEnabled, NaturalLanguageAutosuggestionsEnabled, OrchestrationEnabled,
    RuleSuggestionsEnabled, SharedBlockTitleGenerationEnabled, ShouldRenderCLIAgentToolbar,
    ShouldRenderUseAgentToolbarForUserCommands, ShouldShowOzUpdatesInZeroState, ShowAgentTips,
    ShowConversationHistory, ShowHintText, ThinkingDisplayMode, VoiceInputEnabled,
    WarpDriveContextEnabled,
};
use crate::terminal::session_settings::{SessionSettings, SessionSettingsChangedEvent};
use crate::terminal::CLIAgent;
use crate::view_components::{
    action_button::{ActionButton, ButtonSize, PrimaryTheme, SecondaryTheme},
    FilterableDropdown, SubmittableTextInput, SubmittableTextInputEvent,
};
use crate::workspaces::user_workspaces::UserWorkspacesEvent;
use ::ai::api_keys::{ApiKeyManager, ApiKeys};
use enum_iterator::all;
use itertools::Itertools;
use regex::Regex;
use settings::{Setting, ToggleableSetting};
use strum::IntoEnumIterator;
use warp_core::channel::ChannelState;
use warp_core::context_flag::ContextFlag;
use warp_core::features::FeatureFlag;
use warp_core::ui::theme::color::internal_colors;
use warpui::clipboard::ClipboardContent;
use warpui::elements::{
    Border, ChildView, ConstrainedBox, CornerRadius, CrossAxisAlignment, Expanded, Fill,
    HyperlinkLens, MainAxisAlignment, MainAxisSize, MouseStateHandle, Radius, Shrinkable, Text,
};
use warpui::fonts::{Properties, Weight};
use warpui::id;
use warpui::keymap::ContextPredicate;
use warpui::{
    elements::{
        Container, Flex, FormattedTextElement, HighlightedHyperlink, HyperlinkUrl, ParentElement,
    },
    ui_components::{
        components::{Coords, UiComponent, UiComponentStyles},
        switch::{SwitchStateHandle, TooltipConfig},
    },
    Action, AppContext, Element, Entity, SingletonEntity, TypedActionView, View, ViewContext,
    ViewHandle,
};

use super::execution_profile_view::{ExecutionProfileView, ExecutionProfileViewEvent};
use super::set_default_model_modal::{SetDefaultModelModalBody, SetDefaultModelModalBodyEvent};
use super::settings_page::{render_custom_size_header, render_settings_info_banner};
use super::{
    flags,
    settings_page::{
        build_sub_header, build_toggle_element, render_body_item_label,
        render_body_item_label_with_icon, render_dropdown_item, render_dropdown_item_label,
        render_full_pane_width_ai_button, render_input_list, render_separator, InputListItem,
        LocalOnlyIconState, MatchData, PageType, SettingsPageMeta, SettingsPageViewHandle,
        SettingsWidget, ToggleState, HEADER_PADDING, TOGGLE_BUTTON_RIGHT_PADDING,
    },
    SettingActionPairContexts, SettingActionPairDescriptions, SettingsAction, SettingsSection,
    ToggleSettingActionPair,
};

/// Identifies which subpage of the AI settings the user is viewing.
/// When `None`, the page shows all widgets (legacy/full view).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AISubpage {
    /// The main Loom Agent page: global AI toggle + Active AI + Input + Other sections.
    WarpAgent,
    /// Local model/server setup: Ollama, llama.cpp, Hermes Agent, and local OpenAI-compatible endpoints.
    LocalAI,
    /// Hosted and BYOK provider setup: model catalog, provider API keys, Bedrock, and cloud controls.
    CloudAI,
    /// Agent profiles and permissions.
    Profiles,
    /// Knowledge / Rules settings.
    Knowledge,
    /// Third-party CLI agent settings.
    ThirdPartyCLIAgents,
}

impl AISubpage {
    pub fn from_section(section: SettingsSection) -> Option<Self> {
        match section {
            SettingsSection::WarpAgent => Some(Self::WarpAgent),
            SettingsSection::LocalAI => Some(Self::LocalAI),
            SettingsSection::CloudAI => Some(Self::CloudAI),
            SettingsSection::AgentProfiles => Some(Self::Profiles),
            SettingsSection::Knowledge => Some(Self::Knowledge),
            SettingsSection::ThirdPartyCLIAgents => Some(Self::ThirdPartyCLIAgents),
            // AgentMCPServers renders the standalone MCPServers page, not an AI subpage.
            _ => None,
        }
    }
}
use crate::ai::{AIRequestUsageModel, AIRequestUsageModelEvent};
use crate::menu::{MenuItem, MenuItemFields};
use crate::server::telemetry::{
    AgentModeAutoDetectionSettingOrigin, AutonomySettingToggleSource,
    ToggleCodeSuggestionsSettingSource,
};
use crate::ui_components::icons::Icon;
use crate::view_components::dropdown::DropdownAction;
#[cfg(feature = "loom_browser_shell")]
use crate::workspace::view::browser_shell::{
    BrowserShellStatusItem, BrowserShellStatusSeverity, LoomResource, LoomResourceKind,
};
use crate::workspaces::workspace::{AdminEnablementSetting, CustomerType};
use crate::{
    appearance::Appearance,
    editor::Event as EditorEvent,
    editor::{EditorView, TextOptions},
    settings::{AISettings, VoiceInputToggleKey},
    ui_components::blended_colors,
    util::bindings,
    view_components::{Dropdown, DropdownItem},
};
use crate::{report_error, report_if_error, send_telemetry_from_ctx};
use crate::{TelemetryEvent, UserWorkspaces};
use markdown_parser::{FormattedText, FormattedTextFragment, FormattedTextLine};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Not;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

const CONTENT_FONT_SIZE: f32 = 12.;
const PRIMARY_HEADER_FONT_SIZE: f32 = 24.;

const AI_SETTINGS_DROPDOWN_WIDTH: f32 = 250.;
const AI_SETTINGS_DROPDOWN_MAX_HEIGHT: f32 = 250.;
const NEXT_COMMAND_DESCRIPTION: &str = "Let AI suggest the next command to run based on your command history, outputs, and common workflows.";
const PROMPT_SUGGESTIONS_DESCRIPTION: &str = "Let AI suggest natural language prompts, as inline banners in the input, based on recent commands and their outputs.";
const SUGGESTED_CODE_BANNERS_DESCRIPTION: &str = "Let AI suggest code diffs and queries as inline banners in the blocklist, based on recent commands and their outputs.";
const NATURAL_LANGUAGE_AUTOSUGGESTIONS: &str =
    "Let AI suggest natural language autosuggestions, based on recent commands and their outputs.";
const SHARED_BLOCK_TITLE_GENERATION_DESCRIPTION: &str =
    "Let AI generate a title for your shared block based on the command and output.";
const GIT_OPERATIONS_AUTOGEN_DESCRIPTION: &str =
    "Let AI generate commit messages and pull request titles and descriptions.";
const WISPR_FLOW_URL: &str = "https://wisprflow.ai/";

pub fn init_actions_from_parent_view<T: Action + Clone>(
    app: &mut AppContext,
    context: &ContextPredicate,
    builder: fn(SettingsAction) -> T,
) {
    ToggleSettingActionPair::add_toggle_setting_action_pairs_as_bindings(
        vec![ToggleSettingActionPair::new(
            "AI",
            builder(SettingsAction::AI(AISettingsPageAction::ToggleGlobalAI)),
            context,
            flags::IS_ANY_AI_ENABLED,
        )
        .with_group(bindings::BindingGroup::WarpAi)],
        app,
    );

    ToggleSettingActionPair::add_toggle_setting_action_pairs_as_bindings(
        vec![ToggleSettingActionPair::new(
            "Active AI",
            builder(SettingsAction::AI(AISettingsPageAction::ToggleActiveAI)),
            &(context.clone() & id!(flags::IS_ANY_AI_ENABLED)),
            flags::IS_ACTIVE_AI_ENABLED,
        )
        .with_group(bindings::BindingGroup::WarpAi)],
        app,
    );

    ToggleSettingActionPair::add_toggle_setting_action_pairs_as_bindings(
        vec![ToggleSettingActionPair::new(
            if FeatureFlag::AgentView.is_enabled() {
                "terminal command autodetection in agent input"
            } else {
                "natural language detection"
            },
            builder(SettingsAction::AI(
                AISettingsPageAction::ToggleAIInputAutoDetection,
            )),
            &(context.clone() & id!(flags::IS_ANY_AI_ENABLED)),
            flags::AI_INPUT_AUTODETECTION_FLAG,
        )
        .with_group(bindings::BindingGroup::WarpAi)
        .with_enabled(|| FeatureFlag::AgentMode.is_enabled())],
        app,
    );
    ToggleSettingActionPair::add_toggle_setting_action_pairs_as_bindings(
        vec![ToggleSettingActionPair::new(
            "agent prompt autodetection in terminal input",
            builder(SettingsAction::AI(
                AISettingsPageAction::ToggleNLDInTerminal,
            )),
            &(context.clone() & id!(flags::IS_ANY_AI_ENABLED)),
            flags::NLD_IN_TERMINAL_FLAG,
        )
        .with_group(bindings::BindingGroup::WarpAi)
        .with_enabled(|| FeatureFlag::AgentView.is_enabled())],
        app,
    );
    ToggleSettingActionPair::add_toggle_setting_action_pairs_as_bindings(
        vec![ToggleSettingActionPair::new(
            "Next Command",
            builder(SettingsAction::AI(
                AISettingsPageAction::ToggleIntelligentAutosuggestions,
            )),
            &(context.clone() & id!(flags::IS_ACTIVE_AI_ENABLED)),
            flags::INTELLIGENT_AUTOSUGGESTIONS_FLAG,
        )
        .with_group(bindings::BindingGroup::WarpAi)],
        app,
    );
    ToggleSettingActionPair::add_toggle_setting_action_pairs_as_bindings(
        vec![ToggleSettingActionPair::new(
            "prompt suggestions",
            builder(SettingsAction::AI(
                AISettingsPageAction::TogglePromptSuggestions,
            )),
            &(context.clone() & id!(flags::IS_ACTIVE_AI_ENABLED)),
            flags::PROMPT_SUGGESTIONS_FLAG,
        )
        .with_group(bindings::BindingGroup::WarpAi)],
        app,
    );
    ToggleSettingActionPair::add_toggle_setting_action_pairs_as_bindings(
        vec![ToggleSettingActionPair::new(
            "code suggestions",
            builder(SettingsAction::AI(
                AISettingsPageAction::ToggleCodeSuggestions,
            )),
            &(context.clone()
                & id!(flags::IS_ACTIVE_AI_ENABLED)
                & id!(flags::PROMPT_SUGGESTIONS_FLAG)),
            flags::CODE_SUGGESTIONS_FLAG,
        )
        .with_group(bindings::BindingGroup::WarpAi)],
        app,
    );
    ToggleSettingActionPair::add_toggle_setting_action_pairs_as_bindings(
        vec![ToggleSettingActionPair::custom(
            SettingActionPairDescriptions::new("Show agent tips", "Hide agent tips"),
            builder(SettingsAction::AI(
                AISettingsPageAction::ToggleShowAgentTips,
            )),
            SettingActionPairContexts::new(
                context.clone() & id!(flags::IS_ANY_AI_ENABLED) & !id!(flags::SHOW_AGENT_TIPS_FLAG),
                context.clone() & id!(flags::IS_ANY_AI_ENABLED) & id!(flags::SHOW_AGENT_TIPS_FLAG),
            ),
            None,
        )
        .with_group(bindings::BindingGroup::WarpAi)
        .with_enabled(|| FeatureFlag::AgentTips.is_enabled())],
        app,
    );
    ToggleSettingActionPair::add_toggle_setting_action_pairs_as_bindings(
        vec![ToggleSettingActionPair::custom(
            SettingActionPairDescriptions::new(
                "Show Oz changelog in new agent conversation view",
                "Hide Oz changelog in new agent conversation view",
            ),
            builder(SettingsAction::AI(
                AISettingsPageAction::ToggleShowOzUpdatesInZeroState,
            )),
            SettingActionPairContexts::new(
                context.clone()
                    & id!(flags::IS_ANY_AI_ENABLED)
                    & !id!(flags::SHOW_OZ_UPDATES_IN_ZERO_STATE_FLAG),
                context.clone()
                    & id!(flags::IS_ANY_AI_ENABLED)
                    & id!(flags::SHOW_OZ_UPDATES_IN_ZERO_STATE_FLAG),
            ),
            None,
        )
        .with_group(bindings::BindingGroup::WarpAi)
        .with_enabled(|| FeatureFlag::AgentView.is_enabled())],
        app,
    );
    {
        use crate::settings::ThinkingDisplayMode;
        use warpui::keymap::FixedBinding;

        let ai_context = context.clone() & id!(flags::IS_ANY_AI_ENABLED);
        let mode_bindings: Vec<FixedBinding> = ThinkingDisplayMode::iter()
            .map(|mode| {
                let context_flag = match mode {
                    ThinkingDisplayMode::ShowAndCollapse => {
                        flags::THINKING_DISPLAY_SHOW_AND_COLLAPSE
                    }
                    ThinkingDisplayMode::AlwaysShow => flags::THINKING_DISPLAY_ALWAYS_SHOW,
                    ThinkingDisplayMode::NeverShow => flags::THINKING_DISPLAY_NEVER_SHOW,
                };
                FixedBinding::empty(
                    mode.command_palette_description(),
                    builder(SettingsAction::AI(
                        AISettingsPageAction::SetThinkingDisplayMode(mode),
                    )),
                    ai_context.clone() & !id!(context_flag),
                )
                .with_group(bindings::BindingGroup::WarpAi.as_str())
            })
            .collect();
        app.register_fixed_bindings(mode_bindings);
    }
    ToggleSettingActionPair::add_toggle_setting_action_pairs_as_bindings(
        vec![ToggleSettingActionPair::new(
            "natural language autosuggestions",
            builder(SettingsAction::AI(
                AISettingsPageAction::ToggleNaturalLanguageAutosuggestions,
            )),
            &(context.clone() & id!(flags::IS_ACTIVE_AI_ENABLED)),
            flags::NATURAL_LANGUAGE_AUTOSUGGESTIONS_FLAG,
        )
        .with_group(bindings::BindingGroup::WarpAi)
        .with_enabled(|| FeatureFlag::PredictAMQueries.is_enabled())],
        app,
    );
    ToggleSettingActionPair::add_toggle_setting_action_pairs_as_bindings(
        vec![ToggleSettingActionPair::new(
            "shared block title generation",
            builder(SettingsAction::AI(
                AISettingsPageAction::ToggleSharedTitleGeneration,
            )),
            &(context.clone() & id!(flags::IS_ACTIVE_AI_ENABLED)),
            flags::SHARED_BLOCK_TITLE_GENERATION_FLAG,
        )
        .with_group(bindings::BindingGroup::WarpAi)
        .with_enabled(|| FeatureFlag::SharedBlockTitleGeneration.is_enabled())],
        app,
    );
    ToggleSettingActionPair::add_toggle_setting_action_pairs_as_bindings(
        vec![ToggleSettingActionPair::new(
            "voice input",
            builder(SettingsAction::AI(AISettingsPageAction::ToggleVoiceInput)),
            &(context.clone() & id!(flags::IS_ANY_AI_ENABLED)),
            flags::IS_VOICE_INPUT_ENABLED,
        )
        .with_group(bindings::BindingGroup::WarpAi)
        .with_enabled(|| cfg!(feature = "voice_input"))],
        app,
    );
    ToggleSettingActionPair::add_toggle_setting_action_pairs_as_bindings(
        vec![ToggleSettingActionPair::custom(
            SettingActionPairDescriptions::new(
                "Show \"Use Agent\" footer",
                "Hide \"Use Agent\" footer",
            ),
            builder(SettingsAction::AI(
                AISettingsPageAction::ToggleUseAgentToolbar,
            )),
            SettingActionPairContexts::new(
                context.clone()
                    & id!(flags::IS_ANY_AI_ENABLED)
                    & !id!(flags::USE_AGENT_FOOTER_FLAG),
                context.clone() & id!(flags::IS_ANY_AI_ENABLED) & id!(flags::USE_AGENT_FOOTER_FLAG),
            ),
            None,
        )
        .with_group(bindings::BindingGroup::WarpAi)],
        app,
    );
    if !FeatureFlag::FullSourceCodeEmbedding.is_enabled() {
        ToggleSettingActionPair::add_toggle_setting_action_pairs_as_bindings(
            vec![ToggleSettingActionPair::new(
                "codebase index",
                builder(SettingsAction::AI(
                    AISettingsPageAction::ToggleCodebaseContext,
                )),
                &(context.clone() & id!(flags::IS_ANY_AI_ENABLED)),
                flags::IS_CODEBASE_INDEXING_ENABLED,
            )],
            app,
        );
    }
}

pub struct AISettingsPageView {
    page: PageType<Self>,
    active_subpage: Option<AISubpage>,
    voice_input_toggle_key_dropdown: ViewHandle<Dropdown<AISettingsPageAction>>,
    local_only_icon_tooltip_states: RefCell<HashMap<String, MouseStateHandle>>,
    autodetection_denylist_editor: ViewHandle<EditorView>,
    autonomy_dropdown_menu: ViewHandle<Dropdown<AISettingsPageAction>>,

    code_read_autonomy_dropdown_menu: ViewHandle<Dropdown<AISettingsPageAction>>,

    code_read_allowlist_editor: ViewHandle<SubmittableTextInput>,
    code_read_allowlist_mouse_state_handles: Vec<MouseStateHandle>,

    command_execution_allowlist_editor: ViewHandle<SubmittableTextInput>,
    command_execution_allowlist_mouse_state_handles: Vec<MouseStateHandle>,
    command_execution_denylist_editor: ViewHandle<SubmittableTextInput>,
    command_execution_denylist_mouse_state_handles: Vec<MouseStateHandle>,
    cli_agent_footer_command_editor: ViewHandle<SubmittableTextInput>,
    cli_agent_footer_command_mouse_state_handles: Vec<MouseStateHandle>,
    cli_agent_footer_command_agent_dropdowns: Vec<ViewHandle<Dropdown<AISettingsPageAction>>>,
    agent_toolbar_inline_editor: ViewHandle<AgentToolbarInlineEditor>,
    cli_agent_toolbar_inline_editor: ViewHandle<AgentToolbarInlineEditor>,

    apply_code_diffs_dropdown_menu: ViewHandle<Dropdown<AISettingsPageAction>>,
    read_files_dropdown_menu: ViewHandle<Dropdown<AISettingsPageAction>>,
    execute_commands_dropdown_menu: ViewHandle<Dropdown<AISettingsPageAction>>,
    write_to_pty_autonomy_dropdown_menu: ViewHandle<Dropdown<AISettingsPageAction>>,
    mcp_permissions_dropdown_menu: ViewHandle<Dropdown<AISettingsPageAction>>,

    // Allowlisting directories (default profile)
    directory_allowlist_mouse_state_handles: Vec<MouseStateHandle>,
    directory_allowlist_editor: ViewHandle<SubmittableTextInput>,

    // Allowlisting commands (default profile)
    command_allowlist_mouse_state_handles: Vec<MouseStateHandle>,
    command_allowlist_editor: ViewHandle<SubmittableTextInput>,

    // Denylisting commands (default profile)
    command_denylist_mouse_state_handles: Vec<MouseStateHandle>,
    command_denylist_editor: ViewHandle<SubmittableTextInput>,

    mcp_allowlist_mouse_state_handles: Vec<MouseStateHandle>,
    mcp_allowlist_dropdown: ViewHandle<FilterableDropdown<AISettingsPageAction>>,

    mcp_denylist_mouse_state_handles: Vec<MouseStateHandle>,
    mcp_denylist_dropdown: ViewHandle<FilterableDropdown<AISettingsPageAction>>,

    base_model_dropdown: ViewHandle<Dropdown<AISettingsPageAction>>,
    coding_model_dropdown: ViewHandle<Dropdown<AISettingsPageAction>>,

    thinking_display_mode_dropdown: ViewHandle<Dropdown<AISettingsPageAction>>,
    #[cfg(feature = "local_fs")]
    conversation_layout_dropdown: ViewHandle<Dropdown<AISettingsPageAction>>,

    // Profile views
    profile_views: Vec<ViewHandle<ExecutionProfileView>>,
    add_profile_button: ViewHandle<ActionButton>,
    operation_feedback: HashMap<AISettingsOperation, AISettingsOperationFeedback>,

    // Prompt offering to switch the default Agent Mode model after a BYO key is
    // saved while the current default isn't backed by a credential the user has.
    set_default_model_modal: ModalViewState<Modal<SetDefaultModelModalBody>>,
    // Snapshot of the provider keys from the last ApiKeyManager update, used to
    // detect a newly added key and prompt the user to switch their default model.
    last_seen_provider_keys: ApiKeys,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
enum AISettingsOperation {
    LocalModelRefresh,
    ByokModelRefresh,
    SubscriptionCLISetup(String),
    SubscriptionCLIValidation(String),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AISettingsOperationState {
    Running,
    Succeeded,
    Failed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct AISettingsOperationFeedback {
    state: AISettingsOperationState,
    message: String,
}

impl AISettingsPageView {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        let is_any_ai_enabled = AISettings::as_ref(ctx).is_any_ai_enabled(ctx);

        let workspace = UserWorkspaces::handle(ctx);
        let ai_autonomy_settings = workspace.as_ref(ctx).ai_autonomy_settings();
        ctx.subscribe_to_model(&workspace, |me, workspace, event, ctx| {
            if let UserWorkspacesEvent::TeamsChanged = event {
                me.refresh_all_execution_profile_ui(ctx);
                me.reset_execution_profile_mouse_state_handles(ctx);

                let is_any_ai_enabled = AISettings::as_ref(ctx).is_any_ai_enabled(ctx);
                let ai_autonomy_settings = workspace.as_ref(ctx).ai_autonomy_settings();

                Self::update_editor_interaction_state(
                    me.command_denylist_editor.as_ref(ctx).editor().clone(),
                    is_any_ai_enabled
                        && !ai_autonomy_settings.has_override_for_execute_commands_denylist(),
                    ctx,
                );

                Self::update_editor_interaction_state(
                    me.command_allowlist_editor.as_ref(ctx).editor().clone(),
                    is_any_ai_enabled
                        && !ai_autonomy_settings.has_override_for_execute_commands_allowlist(),
                    ctx,
                );

                Self::update_editor_interaction_state(
                    me.directory_allowlist_editor.as_ref(ctx).editor().clone(),
                    is_any_ai_enabled
                        && !ai_autonomy_settings.has_override_for_read_files_allowlist(),
                    ctx,
                );

                ctx.notify();
            }
        });

        let voice_input_toggle_key_dropdown = ctx.add_typed_action_view(|ctx| {
            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_top_bar_max_width(AI_SETTINGS_DROPDOWN_WIDTH);
            if !AISettings::as_ref(ctx).is_voice_input_enabled(ctx) {
                dropdown.set_disabled(ctx);
            }

            let values = VoiceInputToggleKey::all_possible_values();
            let current_value = AISettings::as_ref(ctx).voice_input_toggle_key.value();
            let selected_index = values
                .iter()
                .position(|val| val == current_value)
                .unwrap_or_else(|| {
                    log::warn!(
                        "Could not find current VoiceInputToggleKey value in dropdown option list"
                    );
                    0
                });

            dropdown.add_items(
                values
                    .into_iter()
                    .map(|val| {
                        DropdownItem::new(
                            val.display_name(),
                            AISettingsPageAction::SetVoiceInputToggleKey(val),
                        )
                    })
                    .collect(),
                ctx,
            );
            dropdown.set_selected_by_index(selected_index, ctx);

            dropdown
        });

        let coding_model_dropdown = ctx.add_typed_action_view(|ctx| {
            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_top_bar_max_width(AI_SETTINGS_DROPDOWN_WIDTH);
            dropdown.set_menu_width(AI_SETTINGS_DROPDOWN_WIDTH, ctx);
            dropdown.set_menu_max_height(AI_SETTINGS_DROPDOWN_MAX_HEIGHT, ctx);
            dropdown
        });
        Self::refresh_coding_model_menu(&coding_model_dropdown, ctx);

        let base_model_dropdown = ctx.add_typed_action_view(|ctx| {
            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_top_bar_max_width(AI_SETTINGS_DROPDOWN_WIDTH);
            dropdown.set_menu_width(AI_SETTINGS_DROPDOWN_WIDTH, ctx);
            dropdown.set_menu_max_height(AI_SETTINGS_DROPDOWN_MAX_HEIGHT, ctx);

            dropdown
        });
        Self::refresh_base_model_menu(&base_model_dropdown, ctx);

        let thinking_display_mode_dropdown =
            OtherAIWidget::create_thinking_display_mode_dropdown(ctx);
        // Set initial selection based on current setting value.
        {
            let current_mode = AISettings::as_ref(ctx).thinking_display_mode;
            thinking_display_mode_dropdown.update(ctx, |dropdown, ctx| {
                dropdown.set_selected_by_action(
                    AISettingsPageAction::SetThinkingDisplayMode(current_mode),
                    ctx,
                );
            });
        }

        let autonomy_dropdown_menu = ctx.add_typed_action_view(|ctx| {
            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_top_bar_max_width(AI_SETTINGS_DROPDOWN_WIDTH);
            dropdown.set_menu_width(AI_SETTINGS_DROPDOWN_WIDTH, ctx);
            dropdown
        });
        Self::refresh_autonomy_dropdown_menu(&autonomy_dropdown_menu, ctx);

        let code_read_autonomy_dropdown_menu = ctx.add_typed_action_view(|ctx| {
            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_top_bar_max_width(AI_SETTINGS_DROPDOWN_WIDTH);
            dropdown.set_menu_width(AI_SETTINGS_DROPDOWN_WIDTH, ctx);
            dropdown
        });
        Self::refresh_code_read_autonomy_dropdown_menu(&code_read_autonomy_dropdown_menu, ctx);

        // While the data model supports arbitrary files in the allowlist,
        // it's most intuitive to allowlist whole directories.
        let code_read_allowlist_editor = ctx.add_typed_action_view(|ctx| {
            let mut input = SubmittableTextInput::new(ctx).validate_on_submit(|s| {
                let expanded = host_native_absolute_path(s, &None, &None);
                Path::new(&expanded).is_dir()
            });
            input.set_placeholder_text("e.g. ~/code-repos/repo", ctx);
            input
        });
        Self::update_editor_interaction_state(
            code_read_allowlist_editor.as_ref(ctx).editor().clone(),
            is_any_ai_enabled,
            ctx,
        );

        ctx.subscribe_to_view(&code_read_allowlist_editor, |_, _, event, ctx| {
            if let SubmittableTextInputEvent::Submit(s) = event {
                let expanded = host_native_absolute_path(s, &None, &None);
                BlocklistAIPermissions::handle(ctx).update(ctx, |model, ctx| {
                    report_if_error!(
                        model.add_filepath_to_code_read_allowlist(PathBuf::from(expanded), ctx)
                    );
                });
            }
        });

        let autodetection_denylist_editor = ctx.add_typed_action_view(|ctx| {
            let appearance = Appearance::as_ref(ctx);
            let options = EditorOptions {
                autogrow: true,
                soft_wrap: true,
                text: TextOptions {
                    font_size_override: Some(appearance.ui_font_size()),
                    font_family_override: Some(appearance.monospace_font_family()),
                    text_colors_override: Some(TextColors {
                        default_color: appearance.theme().active_ui_text_color(),
                        disabled_color: appearance.theme().disabled_ui_text_color(),
                        hint_color: appearance.theme().disabled_ui_text_color(),
                    }),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut editor = EditorView::new(options, ctx);

            editor.set_placeholder_text("Commands, comma separated", ctx);

            let current_value = AISettings::as_ref(ctx)
                .autodetection_command_denylist
                .value()
                .clone();
            editor.set_buffer_text(current_value.as_str(), ctx);
            editor
        });
        Self::update_editor_interaction_state(
            autodetection_denylist_editor.clone(),
            is_any_ai_enabled,
            ctx,
        );

        ctx.subscribe_to_view(&autodetection_denylist_editor, move |me, _, event, ctx| {
            me.handle_detection_denylist_editor_event(event, ctx);
        });

        let command_execution_allowlist_editor = ctx.add_typed_action_view(|ctx| {
            let mut input =
                SubmittableTextInput::new(ctx).validate_on_edit(|s| Regex::new(s).is_ok());
            input.set_placeholder_text("e.g. ls .*", ctx);
            input
        });
        Self::update_editor_interaction_state(
            command_execution_allowlist_editor
                .as_ref(ctx)
                .editor()
                .clone(),
            is_any_ai_enabled,
            ctx,
        );

        ctx.subscribe_to_view(&command_execution_allowlist_editor, |_, _, event, ctx| {
            if let SubmittableTextInputEvent::Submit(s) = event {
                let predicate = match AgentModeCommandExecutionPredicate::new_regex(s) {
                    Ok(regex) => regex,
                    Err(e) => {
                        log::warn!(
                            "Failed to convert string to regex for cmd execution allowlist: {e}"
                        );
                        return;
                    }
                };
                BlocklistAIPermissions::handle(ctx).update(ctx, |model, ctx| {
                    report_if_error!(model.add_command_to_autoexecution_allowlist(predicate, ctx));
                })
            }
        });

        let command_execution_denylist_editor = ctx.add_typed_action_view(|ctx| {
            let mut input =
                SubmittableTextInput::new(ctx).validate_on_edit(|s| Regex::new(s).is_ok());
            input.set_placeholder_text("e.g. rm .*", ctx);
            input
        });
        Self::update_editor_interaction_state(
            command_execution_denylist_editor
                .as_ref(ctx)
                .editor()
                .clone(),
            is_any_ai_enabled,
            ctx,
        );

        ctx.subscribe_to_view(&command_execution_denylist_editor, |_, _, event, ctx| {
            if let SubmittableTextInputEvent::Submit(s) = event {
                let predicate = match AgentModeCommandExecutionPredicate::new_regex(s) {
                    Ok(regex) => regex,
                    Err(e) => {
                        log::warn!(
                            "Failed to convert string to regex for cmd execution denylist: {e}"
                        );
                        return;
                    }
                };
                BlocklistAIPermissions::handle(ctx).update(ctx, |model, ctx| {
                    report_if_error!(model.add_command_to_autoexecution_denylist(predicate, ctx));
                })
            }
        });

        let cli_agent_footer_command_editor = ctx.add_typed_action_view(|ctx| {
            let mut input =
                SubmittableTextInput::new(ctx).validate_on_edit(|s| Regex::new(s).is_ok());
            input.set_placeholder_text("command (supports regex)", ctx);
            input
        });
        // The coding agent footer command editor is always enabled,
        // independent of the global AI toggle, because it controls
        // third-party coding agents rather than Warp's own AI.
        Self::update_editor_interaction_state(
            cli_agent_footer_command_editor.as_ref(ctx).editor().clone(),
            true,
            ctx,
        );
        ctx.subscribe_to_view(
            &cli_agent_footer_command_editor,
            |_, _, event, ctx| match event {
                SubmittableTextInputEvent::Submit(command) => {
                    AISettings::handle(ctx).update(ctx, |settings, ctx| {
                        settings.add_cli_agent_footer_enabled_command(command, ctx);
                    });
                }
                SubmittableTextInputEvent::Escape => ctx.emit(AISettingsPageEvent::FocusModal),
            },
        );

        let request_usage_model = AIRequestUsageModel::handle(ctx);
        ctx.subscribe_to_model(&request_usage_model, |_, _, _, ctx| {
            // The only event is RequestUsageUpdated
            ctx.notify();
        });

        ctx.subscribe_to_model(&UserWorkspaces::handle(ctx), |me, _handle, _event, ctx| {
            // Re-render if teams-related data changed that may affect whether features such as voice input are enabled.
            Self::refresh_base_model_menu(&me.base_model_dropdown, ctx);
            Self::refresh_coding_model_menu(&me.coding_model_dropdown, ctx);
            ctx.notify();
        });

        ctx.subscribe_to_model(
            &AIExecutionProfilesModel::handle(ctx),
            |me, _, event, ctx| {
                match event {
                    AIExecutionProfilesModelEvent::ProfileCreated
                    | AIExecutionProfilesModelEvent::ProfileDeleted => {
                        me.refresh_profile_views(ctx);
                    }
                    AIExecutionProfilesModelEvent::ProfileUpdated(_) => {
                        me.refresh_all_execution_profile_ui(ctx);
                        me.reset_execution_profile_mouse_state_handles(ctx);
                    }
                    AIExecutionProfilesModelEvent::UpdatedActiveProfile { .. } => (),
                }
                ctx.notify();
            },
        );

        let cloud_model = CloudModel::handle(ctx);
        ctx.subscribe_to_model(&cloud_model, |me, _, event, ctx| {
            let added_or_deleted_mcp_servers = matches!(
                event,
                CloudModelEvent::ObjectCreated { type_and_id } | CloudModelEvent::ObjectDeleted { type_and_id, .. }
                if matches!(
                    type_and_id.object_type(),
                    ObjectType::GenericStringObject(Json(JsonObjectType::MCPServer))
                )
            );

            if added_or_deleted_mcp_servers {
                Self::refresh_mcp_allowlist_dropdown(&me.mcp_allowlist_dropdown, ctx);
                Self::refresh_mcp_denylist_dropdown(&me.mcp_denylist_dropdown, ctx);
                ctx.notify();
            }
        });

        let templatable_manager = TemplatableMCPServerManager::handle(ctx);
        ctx.subscribe_to_model(&templatable_manager, |me, _, _event, ctx| {
            Self::refresh_mcp_allowlist_dropdown(&me.mcp_allowlist_dropdown, ctx);
            Self::refresh_mcp_denylist_dropdown(&me.mcp_denylist_dropdown, ctx);
            ctx.notify();
        });

        ctx.subscribe_to_model(
            &LLMPreferences::handle(ctx),
            |me, _, event, ctx| match event {
                LLMPreferencesEvent::UpdatedAvailableLLMs => {
                    Self::refresh_base_model_menu(&me.base_model_dropdown, ctx);
                    Self::refresh_coding_model_menu(&me.coding_model_dropdown, ctx);
                    me.mark_model_refreshes_complete(ctx);
                    ctx.notify();
                }
                LLMPreferencesEvent::UpdatedLocalBackendStatuses => {
                    ctx.notify();
                }
                LLMPreferencesEvent::UpdatedActiveAgentModeLLM => {
                    Self::refresh_base_model_menu(&me.base_model_dropdown, ctx);
                }
                LLMPreferencesEvent::UpdatedActiveCodingLLM => {
                    Self::refresh_coding_model_menu(&me.coding_model_dropdown, ctx);
                }
            },
        );

        // Refresh model dropdowns when BYO API keys update so key icons reflect latest state.
        ctx.subscribe_to_model(&ApiKeyManager::handle(ctx), |me, _model, _event, ctx| {
            Self::refresh_base_model_menu(&me.base_model_dropdown, ctx);
            Self::refresh_coding_model_menu(&me.coding_model_dropdown, ctx);
            // Driving the prompt off the key-store update (rather than the
            // editor's blur/Enter) means it fires reliably however the key was
            // committed — clicking outside the field, pressing Enter, or tabbing.
            me.maybe_prompt_for_newly_added_provider_key(ctx);
            ctx.notify();
        });

        ctx.subscribe_to_model(&AISettings::handle(ctx), |me, _, event, ctx| {
            match event {
                AISettingsChangedEvent::AICommandDenylist { .. } => {
                    me.autodetection_denylist_editor.update(ctx, |editor, ctx| {
                        let denylist_value = &AISettings::as_ref(ctx)
                            .autodetection_command_denylist
                            .value()
                            .clone();
                        editor.set_buffer_text(denylist_value, ctx);
                    });
                }
                AISettingsChangedEvent::IsAnyAIEnabled { .. } => {
                    let is_enabled = AISettings::as_ref(ctx).is_any_ai_enabled(ctx);
                    let ai_autonomy_settings = UserWorkspaces::as_ref(ctx).ai_autonomy_settings();

                    Self::update_editor_interaction_state(
                        me.autodetection_denylist_editor.clone(),
                        is_enabled,
                        ctx,
                    );
                    Self::update_editor_interaction_state(
                        me.command_execution_allowlist_editor
                            .as_ref(ctx)
                            .editor()
                            .clone(),
                        is_enabled,
                        ctx,
                    );
                    Self::update_editor_interaction_state(
                        me.command_execution_denylist_editor
                            .as_ref(ctx)
                            .editor()
                            .clone(),
                        is_enabled,
                        ctx,
                    );
                    Self::update_editor_interaction_state(
                        me.code_read_allowlist_editor.as_ref(ctx).editor().clone(),
                        is_enabled,
                        ctx,
                    );

                    Self::update_editor_interaction_state(
                        me.directory_allowlist_editor.as_ref(ctx).editor().clone(),
                        is_enabled && !ai_autonomy_settings.has_override_for_read_files_allowlist(),
                        ctx,
                    );

                    Self::update_editor_interaction_state(
                        me.command_denylist_editor.as_ref(ctx).editor().clone(),
                        is_enabled
                            && !ai_autonomy_settings.has_override_for_execute_commands_denylist(),
                        ctx,
                    );

                    Self::update_editor_interaction_state(
                        me.command_allowlist_editor.as_ref(ctx).editor().clone(),
                        is_enabled
                            && !ai_autonomy_settings.has_override_for_execute_commands_allowlist(),
                        ctx,
                    );

                    me.update_voice_input_dropdown_enablement(ctx);
                    Self::refresh_autonomy_dropdown_menu(&me.autonomy_dropdown_menu, ctx);

                    me.refresh_all_execution_profile_ui(ctx);

                    Self::refresh_code_read_autonomy_dropdown_menu(
                        &me.code_read_autonomy_dropdown_menu,
                        ctx,
                    );
                    Self::refresh_base_model_menu(&me.base_model_dropdown, ctx);
                    Self::refresh_coding_model_menu(&me.coding_model_dropdown, ctx);
                    Self::refresh_mcp_allowlist_dropdown(&me.mcp_allowlist_dropdown, ctx);
                    Self::refresh_mcp_denylist_dropdown(&me.mcp_denylist_dropdown, ctx);
                }
                AISettingsChangedEvent::VoiceInputEnabled { .. } => {
                    me.update_voice_input_dropdown_enablement(ctx);
                }
                AISettingsChangedEvent::ApiKeysEnabled { .. } => {
                    Self::refresh_base_model_menu(&me.base_model_dropdown, ctx);
                    Self::refresh_coding_model_menu(&me.coding_model_dropdown, ctx);
                }
                AISettingsChangedEvent::AgentModeExecuteReadonlyCommands { .. } => {
                    Self::refresh_autonomy_dropdown_menu(&me.autonomy_dropdown_menu, ctx);
                    Self::refresh_code_read_autonomy_dropdown_menu(
                        &me.code_read_autonomy_dropdown_menu,
                        ctx,
                    );
                }
                AISettingsChangedEvent::AgentModeCodingPermissions { .. } => {
                    Self::refresh_code_read_autonomy_dropdown_menu(
                        &me.code_read_autonomy_dropdown_menu,
                        ctx,
                    );
                }
                AISettingsChangedEvent::VoiceInputToggleKey { .. } => {
                    let current_value = AISettings::as_ref(ctx)
                        .voice_input_toggle_key
                        .value()
                        .display_name();
                    me.voice_input_toggle_key_dropdown
                        .update(ctx, |dropdown, ctx| {
                            dropdown.set_selected_by_name(current_value, ctx)
                        });
                }
                AISettingsChangedEvent::AgentModeCommandExecutionAllowlist { .. } => {
                    me.command_execution_allowlist_mouse_state_handles = AISettings::as_ref(ctx)
                        .agent_mode_command_execution_allowlist
                        .value()
                        .iter()
                        .map(|_| Default::default())
                        .collect();
                }
                AISettingsChangedEvent::AgentModeCommandExecutionDenylist { .. } => {
                    me.command_execution_denylist_mouse_state_handles = AISettings::as_ref(ctx)
                        .agent_mode_command_execution_denylist
                        .value()
                        .iter()
                        .map(|_| Default::default())
                        .collect();
                }
                AISettingsChangedEvent::AgentModeCodingFileReadAllowlist { .. } => {
                    me.code_read_allowlist_mouse_state_handles = AISettings::as_ref(ctx)
                        .agent_mode_coding_file_read_allowlist
                        .value()
                        .iter()
                        .map(|_| Default::default())
                        .collect();
                }
                AISettingsChangedEvent::CLIAgentToolbarEnabledCommands { .. } => {
                    me.cli_agent_footer_command_mouse_state_handles = AISettings::as_ref(ctx)
                        .cli_agent_footer_enabled_commands
                        .value()
                        .keys()
                        .map(|_| Default::default())
                        .collect();
                    me.cli_agent_footer_command_agent_dropdowns =
                        Self::create_cli_agent_dropdowns(ctx);
                }
                AISettingsChangedEvent::ThinkingDisplayMode { .. } => {
                    let current_mode = *AISettings::as_ref(ctx).thinking_display_mode.value();
                    me.thinking_display_mode_dropdown
                        .update(ctx, |dropdown, ctx| {
                            dropdown.set_selected_by_action(
                                AISettingsPageAction::SetThinkingDisplayMode(current_mode),
                                ctx,
                            );
                        });
                }
                _ => (),
            }
            ctx.notify();
        });

        ctx.subscribe_to_model(&SessionSettings::handle(ctx), |_, _, event, ctx| {
            if let SessionSettingsChangedEvent::ShowModelSelectorsInPrompt { .. } = event {
                ctx.notify();
            }
        });

        ctx.subscribe_to_model(&InputSettings::handle(ctx), |_, _, _, ctx| {
            ctx.notify();
        });

        let current_permission =
            BlocklistAIPermissions::as_ref(ctx).active_permissions_profile(ctx, None);

        let apply_code_diffs_dropdown_menu = ctx.add_typed_action_view(|ctx| {
            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_top_bar_max_width(AI_SETTINGS_DROPDOWN_WIDTH);
            dropdown.set_menu_width(AI_SETTINGS_DROPDOWN_WIDTH, ctx);

            dropdown.set_items(
                vec![
                    DropdownItem::new(
                        "Agent decides",
                        AISettingsPageAction::SetApplyCodeDiffs(ActionPermission::AgentDecides),
                    ),
                    DropdownItem::new(
                        "Always allow",
                        AISettingsPageAction::SetApplyCodeDiffs(ActionPermission::AlwaysAllow),
                    ),
                    DropdownItem::new(
                        "Always ask",
                        AISettingsPageAction::SetApplyCodeDiffs(ActionPermission::AlwaysAsk),
                    ),
                ],
                ctx,
            );
            dropdown
        });
        Self::refresh_execution_profile_dropdown_menu(
            &apply_code_diffs_dropdown_menu,
            current_permission.apply_code_diffs,
            !AISettings::as_ref(ctx).is_code_diffs_permissions_editable(ctx),
            ctx,
        );

        let read_files_dropdown_menu = ctx.add_typed_action_view(|ctx| {
            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_top_bar_max_width(AI_SETTINGS_DROPDOWN_WIDTH);
            dropdown.set_menu_width(AI_SETTINGS_DROPDOWN_WIDTH, ctx);
            dropdown.set_items(
                vec![
                    DropdownItem::new(
                        "Agent decides",
                        AISettingsPageAction::SetReadFiles(ActionPermission::AgentDecides),
                    ),
                    DropdownItem::new(
                        "Always allow",
                        AISettingsPageAction::SetReadFiles(ActionPermission::AlwaysAllow),
                    ),
                    DropdownItem::new(
                        "Always ask",
                        AISettingsPageAction::SetReadFiles(ActionPermission::AlwaysAsk),
                    ),
                ],
                ctx,
            );
            dropdown
        });
        Self::refresh_execution_profile_dropdown_menu(
            &read_files_dropdown_menu,
            current_permission.read_files,
            !AISettings::as_ref(ctx).is_read_files_permissions_editable(ctx),
            ctx,
        );

        let execute_commands_dropdown_menu = ctx.add_typed_action_view(|ctx| {
            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_top_bar_max_width(AI_SETTINGS_DROPDOWN_WIDTH);
            dropdown.set_menu_width(AI_SETTINGS_DROPDOWN_WIDTH, ctx);
            dropdown.set_items(
                vec![
                    DropdownItem::new(
                        "Agent decides",
                        AISettingsPageAction::SetExecuteCommands(ActionPermission::AgentDecides),
                    ),
                    DropdownItem::new(
                        "Always allow",
                        AISettingsPageAction::SetExecuteCommands(ActionPermission::AlwaysAllow),
                    ),
                    DropdownItem::new(
                        "Always ask",
                        AISettingsPageAction::SetExecuteCommands(ActionPermission::AlwaysAsk),
                    ),
                ],
                ctx,
            );
            dropdown
        });
        Self::refresh_execution_profile_dropdown_menu(
            &execute_commands_dropdown_menu,
            current_permission.execute_commands,
            !AISettings::as_ref(ctx).is_execute_commands_permissions_editable(ctx),
            ctx,
        );

        let write_to_pty_autonomy_dropdown_menu = ctx.add_typed_action_view(|ctx| {
            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_top_bar_max_width(AI_SETTINGS_DROPDOWN_WIDTH);
            dropdown.set_menu_width(AI_SETTINGS_DROPDOWN_WIDTH, ctx);
            dropdown.set_items(
                vec![
                    DropdownItem::new(
                        "Always allow",
                        AISettingsPageAction::SetWriteToPty(WriteToPtyPermission::AlwaysAllow),
                    ),
                    DropdownItem::new(
                        "Always ask",
                        AISettingsPageAction::SetWriteToPty(WriteToPtyPermission::AlwaysAsk),
                    ),
                    DropdownItem::new(
                        "Ask on first write",
                        AISettingsPageAction::SetWriteToPty(WriteToPtyPermission::AskOnFirstWrite),
                    ),
                ],
                ctx,
            );
            dropdown
        });
        Self::refresh_write_to_pty_dropdown_menu(
            &write_to_pty_autonomy_dropdown_menu,
            current_permission.write_to_pty,
            !AISettings::as_ref(ctx).is_write_to_pty_permissions_editable(ctx),
            ctx,
        );

        let mcp_permissions_dropdown_menu = ctx.add_typed_action_view(|ctx| {
            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_top_bar_max_width(AI_SETTINGS_DROPDOWN_WIDTH);
            dropdown.set_menu_width(AI_SETTINGS_DROPDOWN_WIDTH, ctx);
            dropdown.set_items(
                vec![
                    DropdownItem::new(
                        "Agent decides",
                        AISettingsPageAction::SetMCPPermissions(ActionPermission::AgentDecides),
                    ),
                    DropdownItem::new(
                        "Always allow",
                        AISettingsPageAction::SetMCPPermissions(ActionPermission::AlwaysAllow),
                    ),
                    DropdownItem::new(
                        "Always ask",
                        AISettingsPageAction::SetMCPPermissions(ActionPermission::AlwaysAsk),
                    ),
                ],
                ctx,
            );
            dropdown
        });
        Self::refresh_execution_profile_dropdown_menu(
            &mcp_permissions_dropdown_menu,
            current_permission.mcp_permissions,
            !AISettings::as_ref(ctx).is_mcp_permission_editable(ctx),
            ctx,
        );

        let mcp_allowlist_dropdown = ctx.add_typed_action_view(|ctx| {
            let mut dropdown = FilterableDropdown::new(ctx);
            dropdown.set_top_bar_max_width(AI_SETTINGS_DROPDOWN_WIDTH);
            dropdown.set_menu_width(AI_SETTINGS_DROPDOWN_WIDTH, ctx);
            dropdown.set_menu_header_to_static("Select MCP servers");
            dropdown
        });
        Self::refresh_mcp_allowlist_dropdown(&mcp_allowlist_dropdown, ctx);
        let mcp_allowlist_mouse_state_handles = BlocklistAIPermissions::as_ref(ctx)
            .get_mcp_allowlist(ctx, None)
            .iter()
            .map(|_| Default::default())
            .collect();

        let mcp_denylist_dropdown = ctx.add_typed_action_view(|ctx| {
            let mut dropdown = FilterableDropdown::new(ctx);
            dropdown.set_top_bar_max_width(AI_SETTINGS_DROPDOWN_WIDTH);
            dropdown.set_menu_width(AI_SETTINGS_DROPDOWN_WIDTH, ctx);
            dropdown.set_menu_header_to_static("Select MCP servers");
            dropdown
        });
        Self::refresh_mcp_denylist_dropdown(&mcp_denylist_dropdown, ctx);
        let mcp_denylist_mouse_state_handles = BlocklistAIPermissions::as_ref(ctx)
            .get_mcp_denylist(ctx, None)
            .iter()
            .map(|_| Default::default())
            .collect();

        let command_execution_allowlist_mouse_state_handles = AISettings::as_ref(ctx)
            .agent_mode_command_execution_allowlist
            .value()
            .iter()
            .map(|_| Default::default())
            .collect();

        let command_execution_denylist_mouse_state_handles = AISettings::as_ref(ctx)
            .agent_mode_command_execution_denylist
            .value()
            .iter()
            .map(|_| Default::default())
            .collect();
        let cli_agent_footer_command_mouse_state_handles = AISettings::as_ref(ctx)
            .cli_agent_footer_enabled_commands
            .value()
            .keys()
            .map(|_| Default::default())
            .collect();

        let code_read_allowlist_mouse_state_handles = AISettings::as_ref(ctx)
            .agent_mode_coding_file_read_allowlist
            .value()
            .iter()
            .map(|_| Default::default())
            .collect();

        let directory_allowlist_mouse_state_handles = current_permission
            .directory_allowlist
            .iter()
            .map(|_| Default::default())
            .collect();

        let directory_allowlist_editor = ctx.add_typed_action_view(|ctx| {
            let mut input = SubmittableTextInput::new(ctx).validate_on_submit(|s| {
                let expanded = host_native_absolute_path(s, &None, &None);
                Path::new(&expanded).is_dir()
            });
            input.set_placeholder_text("e.g. ~/code-repos/repo", ctx);
            input
        });

        Self::update_editor_interaction_state(
            directory_allowlist_editor.as_ref(ctx).editor().clone(),
            is_any_ai_enabled,
            ctx,
        );

        ctx.subscribe_to_view(&directory_allowlist_editor, |_, _, event, ctx| {
            if let SubmittableTextInputEvent::Submit(s) = event {
                let expanded = host_native_absolute_path(s, &None, &None);
                AIExecutionProfilesModel::handle(ctx).update(ctx, |model, ctx| {
                    let profile = model.default_profile(ctx);
                    let profile_id = profile.id();

                    model.add_to_directory_allowlist(*profile_id, &PathBuf::from(expanded), ctx);
                });
                ctx.notify();
            }
        });

        let command_denylist_mouse_state_handles = current_permission
            .command_denylist
            .iter()
            .map(|_| Default::default())
            .collect();

        let command_denylist_editor = ctx.add_typed_action_view(|ctx| {
            let mut input =
                SubmittableTextInput::new(ctx).validate_on_edit(|s| Regex::new(s).is_ok());
            input.set_placeholder_text("e.g. rm .*", ctx);
            input
        });
        Self::update_editor_interaction_state(
            command_denylist_editor.as_ref(ctx).editor().clone(),
            is_any_ai_enabled && !ai_autonomy_settings.has_override_for_execute_commands_denylist(),
            ctx,
        );

        ctx.subscribe_to_view(&command_denylist_editor, |_, _, event, ctx| {
            if let SubmittableTextInputEvent::Submit(s) = event {
                let predicate = match AgentModeCommandExecutionPredicate::new_regex(s) {
                    Ok(regex) => regex,
                    Err(e) => {
                        log::warn!(
                            "Failed to convert string to regex for cmd execution denylist: {e}"
                        );
                        return;
                    }
                };
                AIExecutionProfilesModel::handle(ctx).update(ctx, |model, ctx| {
                    let profile = model.default_profile(ctx);
                    let profile_id = profile.id();
                    model.add_to_command_denylist(*profile_id, &predicate, ctx);
                });
                ctx.notify();
            }
        });

        let command_allowlist_mouse_state_handles = current_permission
            .command_allowlist
            .iter()
            .map(|_| Default::default())
            .collect();

        let command_allowlist_editor = ctx.add_typed_action_view(|ctx| {
            let mut input =
                SubmittableTextInput::new(ctx).validate_on_edit(|s| Regex::new(s).is_ok());
            input.set_placeholder_text("e.g. ls .*", ctx);
            input
        });
        Self::update_editor_interaction_state(
            command_allowlist_editor.as_ref(ctx).editor().clone(),
            is_any_ai_enabled
                && !ai_autonomy_settings.has_override_for_execute_commands_allowlist(),
            ctx,
        );

        ctx.subscribe_to_view(&command_allowlist_editor, |_, _, event, ctx| {
            if let SubmittableTextInputEvent::Submit(s) = event {
                let predicate = match AgentModeCommandExecutionPredicate::new_regex(s) {
                    Ok(regex) => regex,
                    Err(e) => {
                        log::warn!(
                            "Failed to convert string to regex for cmd execution allowlist: {e}"
                        );
                        return;
                    }
                };
                AIExecutionProfilesModel::handle(ctx).update(ctx, |model, ctx| {
                    let profile = model.default_profile(ctx);
                    let profile_id = profile.id();
                    model.add_to_command_allowlist(*profile_id, &predicate, ctx);
                });
                ctx.notify();
            }
        });

        let ai_request_model = AIRequestUsageModel::handle(ctx);
        ctx.subscribe_to_model(&ai_request_model, |me, _, event, ctx| {
            match event {
                AIRequestUsageModelEvent::RequestUsageUpdated => ctx.notify(),
                AIRequestUsageModelEvent::RequestBonusRefunded { .. } => ctx.notify(),
            }
            Self::refresh_base_model_menu(&me.base_model_dropdown, ctx);
            Self::refresh_coding_model_menu(&me.coding_model_dropdown, ctx);
        });

        let profile_views = Self::create_profile_views(ctx);

        let add_profile_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Add Profile", SecondaryTheme)
                .with_icon(Icon::Plus)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(AISettingsPageAction::CreateProfile);
                })
        });

        add_profile_button.update(ctx, |button, ctx| {
            button.set_disabled(!is_any_ai_enabled, ctx);
        });
        let agent_toolbar_inline_editor = ctx.add_typed_action_view(|ctx| {
            AgentToolbarInlineEditor::new(AgentToolbarEditorMode::AgentView, ctx)
        });
        let cli_agent_toolbar_inline_editor = ctx.add_typed_action_view(|ctx| {
            AgentToolbarInlineEditor::new(AgentToolbarEditorMode::CLIAgent, ctx)
        });

        #[cfg(feature = "local_fs")]
        let conversation_layout_dropdown = ctx.add_typed_action_view(|ctx| {
            use crate::util::file::external_editor::settings::OpenConversationPreference;

            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_top_bar_max_width(AI_SETTINGS_DROPDOWN_WIDTH);
            dropdown.set_menu_width(AI_SETTINGS_DROPDOWN_WIDTH, ctx);

            let items = vec![
                DropdownItem::new(
                    "New Tab",
                    AISettingsPageAction::SetConversationLayout(OpenConversationPreference::NewTab),
                ),
                DropdownItem::new(
                    "Split Pane",
                    AISettingsPageAction::SetConversationLayout(
                        OpenConversationPreference::SplitPane,
                    ),
                ),
            ];
            dropdown.set_items(items, ctx);

            let current = *crate::util::file::external_editor::EditorSettings::as_ref(ctx)
                .open_conversation_layout_preference;
            match current {
                OpenConversationPreference::NewTab => dropdown.set_selected_by_name("New Tab", ctx),
                OpenConversationPreference::SplitPane => {
                    dropdown.set_selected_by_name("Split Pane", ctx)
                }
            };
            dropdown
        });

        let set_default_model_modal_body = ctx.add_typed_action_view(SetDefaultModelModalBody::new);
        ctx.subscribe_to_view(&set_default_model_modal_body, |me, _, event, ctx| {
            me.handle_set_default_model_modal_event(event, ctx);
        });
        let set_default_model_modal_view = ctx.add_typed_action_view(|ctx| {
            Modal::new(
                Some("Change your default model?".to_string()),
                set_default_model_modal_body.clone(),
                ctx,
            )
            .with_modal_style(UiComponentStyles {
                width: Some(480.),
                height: Some(380.),
                ..Default::default()
            })
            .with_body_style(UiComponentStyles {
                height: Some(300.),
                ..Default::default()
            })
            .with_background_opacity(100)
            .with_dismiss_on_click()
        });
        ctx.subscribe_to_view(
            &set_default_model_modal_view,
            |me, _, event, ctx| match event {
                ModalEvent::Close => me.hide_set_default_model_modal(ctx),
            },
        );
        let set_default_model_modal = ModalViewState::new(set_default_model_modal_view);
        let last_seen_provider_keys = ApiKeyManager::as_ref(ctx).keys().clone();

        Self {
            page: Self::build_page(None, ctx),
            active_subpage: None,
            voice_input_toggle_key_dropdown,
            autodetection_denylist_editor,
            local_only_icon_tooltip_states: Default::default(),
            command_execution_allowlist_editor,
            command_execution_denylist_editor,
            command_execution_allowlist_mouse_state_handles,
            command_execution_denylist_mouse_state_handles,
            cli_agent_footer_command_editor,
            cli_agent_footer_command_mouse_state_handles,
            cli_agent_footer_command_agent_dropdowns: Self::create_cli_agent_dropdowns(ctx),
            agent_toolbar_inline_editor,
            cli_agent_toolbar_inline_editor,
            base_model_dropdown,
            coding_model_dropdown,
            autonomy_dropdown_menu,
            code_read_allowlist_editor,
            code_read_autonomy_dropdown_menu,
            code_read_allowlist_mouse_state_handles,
            apply_code_diffs_dropdown_menu,
            read_files_dropdown_menu,
            execute_commands_dropdown_menu,
            write_to_pty_autonomy_dropdown_menu,
            mcp_permissions_dropdown_menu,
            directory_allowlist_mouse_state_handles,
            directory_allowlist_editor,
            command_denylist_mouse_state_handles,
            command_denylist_editor,
            command_allowlist_mouse_state_handles,
            command_allowlist_editor,
            mcp_allowlist_dropdown,
            mcp_allowlist_mouse_state_handles,
            mcp_denylist_dropdown,
            mcp_denylist_mouse_state_handles,
            thinking_display_mode_dropdown,
            #[cfg(feature = "local_fs")]
            conversation_layout_dropdown,
            profile_views,
            add_profile_button,
            operation_feedback: HashMap::new(),
            set_default_model_modal,
            last_seen_provider_keys,
        }
    }

    pub fn get_modal_content(&self, _app: &AppContext) -> Option<Box<dyn Element>> {
        if self.set_default_model_modal.is_open() {
            Some(self.set_default_model_modal.render())
        } else {
            None
        }
    }

    fn handle_set_default_model_modal_event(
        &mut self,
        event: &SetDefaultModelModalBodyEvent,
        ctx: &mut ViewContext<Self>,
    ) {
        match event {
            SetDefaultModelModalBodyEvent::Close => self.hide_set_default_model_modal(ctx),
            SetDefaultModelModalBodyEvent::SetDefault(id) => {
                // Mirror AISettingsPageAction::SetBaseModel: set the default
                // profile's base model via the same path the model picker uses.
                AIExecutionProfilesModel::handle(ctx).update(ctx, |profiles_model, ctx| {
                    let profile = profiles_model.default_profile(ctx);
                    profiles_model.set_base_model(*profile.id(), Some(id.clone()), ctx);
                });
                self.hide_set_default_model_modal(ctx);

                let window_id = ctx.window_id();
                crate::ToastStack::handle(ctx).update(ctx, |toast_stack, ctx| {
                    let toast = crate::view_components::DismissibleToast::success(
                        "Default model updated".to_string(),
                    );
                    toast_stack.add_ephemeral_toast(toast, window_id, ctx);
                });
                ctx.notify();
            }
        }
    }

    fn hide_set_default_model_modal(&mut self, ctx: &mut ViewContext<Self>) {
        self.set_default_model_modal.close();
        ctx.emit(AISettingsPageEvent::HideModal);
        ctx.notify();
    }

    fn show_set_default_model_modal(
        &mut self,
        description: String,
        choices: Vec<(LLMId, String)>,
        ctx: &mut ViewContext<Self>,
    ) {
        self.set_default_model_modal.view.update(ctx, |modal, ctx| {
            modal.body().update(ctx, |body, ctx| {
                body.set_choices(description, choices, ctx);
            });
        });
        self.set_default_model_modal.open();
        // Focus the modal so Escape closes it (the body owns the escape binding).
        ctx.focus(&self.set_default_model_modal.view);
        ctx.emit(AISettingsPageEvent::ShowModal);
        ctx.notify();
    }

    /// True when the active Agent Mode default model is already served by a
    /// credential the user has: a local model (Ollama / llama.cpp / custom
    /// OpenAI-compatible endpoint, which need no account or credits), or a
    /// provider the user has a BYO key for. Hosted / `auto` models report false.
    fn active_base_model_is_covered(ctx: &AppContext) -> bool {
        let active = LLMPreferences::as_ref(ctx).get_active_base_model(ctx, None);
        if active.provider.is_local() {
            return true;
        }
        // A custom BYOK provider template maps to `LLMProvider::Unknown`, so the
        // provider-key check below can't see its stored key. Treat a fully
        // configured provider-template default as covered so we don't prompt the
        // user to switch away from a model they deliberately chose.
        if provider_template_model_is_ready(&active.id, ctx) {
            return true;
        }
        is_using_api_key_for_provider(&active.provider, ctx)
    }

    /// Display name of the current default Agent Mode model, used in prompt copy.
    fn active_base_model_display_name(ctx: &AppContext) -> String {
        LLMPreferences::as_ref(ctx)
            .get_active_base_model(ctx, None)
            .display_name
            .clone()
    }

    /// Detects a provider key that was just added (absent -> present) by diffing
    /// against the last-seen keys, then offers to switch the default model. Run
    /// from the `ApiKeyManager` subscription so it fires however the key was
    /// committed (blur, Enter, or programmatically).
    fn maybe_prompt_for_newly_added_provider_key(&mut self, ctx: &mut ViewContext<Self>) {
        let current = ApiKeyManager::as_ref(ctx).keys().clone();
        let newly_added = [
            (
                LLMProvider::OpenAI,
                &self.last_seen_provider_keys.openai,
                &current.openai,
            ),
            (
                LLMProvider::Anthropic,
                &self.last_seen_provider_keys.anthropic,
                &current.anthropic,
            ),
            (
                LLMProvider::Google,
                &self.last_seen_provider_keys.google,
                &current.google,
            ),
            (
                LLMProvider::Nvidia,
                &self.last_seen_provider_keys.nvidia,
                &current.nvidia,
            ),
        ]
        .into_iter()
        .find_map(|(provider, previous_key, current_key)| {
            let was_present = previous_key
                .as_deref()
                .is_some_and(|key| !key.trim().is_empty());
            let now_present = current_key
                .as_deref()
                .is_some_and(|key| !key.trim().is_empty());
            (!was_present && now_present).then_some(provider)
        });
        self.last_seen_provider_keys = current;
        if let Some(provider) = newly_added {
            self.maybe_prompt_set_default_model_for_provider(provider, ctx);
        }
    }

    /// After a BYO provider key is added, offer to switch the default Agent Mode
    /// model to one from that provider — but only when the current default isn't
    /// already served by a credential the user has.
    fn maybe_prompt_set_default_model_for_provider(
        &mut self,
        provider: LLMProvider,
        ctx: &mut ViewContext<Self>,
    ) {
        if !is_using_api_key_for_provider(&provider, ctx) {
            return;
        }
        if Self::active_base_model_is_covered(ctx) {
            return;
        }
        let choices: Vec<(LLMId, String)> = LLMPreferences::as_ref(ctx)
            .get_base_llm_choices_for_agent_mode()
            .filter(|llm| llm.provider == provider)
            .map(|llm| (llm.id.clone(), llm.menu_display_name()))
            .collect();
        if choices.is_empty() {
            return;
        }
        let provider_name = provider.display_name();
        let current_default = Self::active_base_model_display_name(ctx);
        let description = format!(
            "You added your own {provider_name} API key, but your default model is currently set \
             to {current_default}, which isn't backed by a credential you've added. Would you like \
             to switch to a model your {provider_name} key can serve?"
        );
        self.show_set_default_model_modal(description, choices, ctx);
    }

    /// After a custom BYOK provider + model is added (Loom's analogue of an
    /// upstream custom endpoint), offer to switch the default Agent Mode model to
    /// that new model when the current default isn't already served by a
    /// credential the user has.
    fn maybe_prompt_set_default_model_for_new_model(
        &mut self,
        new_model_id: LLMId,
        ctx: &mut ViewContext<Self>,
    ) {
        if Self::active_base_model_is_covered(ctx) {
            return;
        }
        let Some(label) = LLMPreferences::as_ref(ctx)
            .get_base_llm_choices_for_agent_mode()
            .find(|llm| llm.id == new_model_id)
            .map(|llm| llm.menu_display_name())
        else {
            return;
        };
        let current_default = Self::active_base_model_display_name(ctx);
        let description = format!(
            "You added the custom model {label}, but your default model is currently set to \
             {current_default}, which isn't backed by a credential you've added. Would you like \
             to switch your default to {label}?"
        );
        self.show_set_default_model_modal(description, vec![(new_model_id, label)], ctx);
    }

    fn update_voice_input_dropdown_enablement(&mut self, ctx: &mut ViewContext<Self>) {
        let is_voice_enabled = AISettings::as_ref(ctx).is_voice_input_enabled(ctx);
        self.voice_input_toggle_key_dropdown
            .update(ctx, |dropdown, ctx| {
                if is_voice_enabled {
                    dropdown.set_enabled(ctx);
                } else {
                    dropdown.set_disabled(ctx);
                }
            });
        ctx.notify();
    }

    fn mark_operation_running(
        &mut self,
        operation: AISettingsOperation,
        message: impl Into<String>,
        ctx: &mut ViewContext<Self>,
    ) {
        self.operation_feedback.insert(
            operation,
            AISettingsOperationFeedback {
                state: AISettingsOperationState::Running,
                message: message.into(),
            },
        );
        ctx.notify();
    }

    fn mark_operation_succeeded(
        &mut self,
        operation: AISettingsOperation,
        message: impl Into<String>,
        ctx: &mut ViewContext<Self>,
    ) {
        self.operation_feedback.insert(
            operation,
            AISettingsOperationFeedback {
                state: AISettingsOperationState::Succeeded,
                message: message.into(),
            },
        );
        ctx.notify();
    }

    fn mark_operation_failed(
        &mut self,
        operation: AISettingsOperation,
        message: impl Into<String>,
        ctx: &mut ViewContext<Self>,
    ) {
        self.operation_feedback.insert(
            operation,
            AISettingsOperationFeedback {
                state: AISettingsOperationState::Failed,
                message: message.into(),
            },
        );
        ctx.notify();
    }

    fn mark_model_refreshes_complete(&mut self, ctx: &mut ViewContext<Self>) {
        if matches!(
            self.operation_feedback
                .get(&AISettingsOperation::LocalModelRefresh)
                .map(|feedback| feedback.state),
            Some(AISettingsOperationState::Running)
        ) {
            self.mark_operation_succeeded(
                AISettingsOperation::LocalModelRefresh,
                "Local model discovery refreshed.",
                ctx,
            );
        }

        if matches!(
            self.operation_feedback
                .get(&AISettingsOperation::ByokModelRefresh)
                .map(|feedback| feedback.state),
            Some(AISettingsOperationState::Running)
        ) {
            self.mark_operation_succeeded(
                AISettingsOperation::ByokModelRefresh,
                "BYOK model discovery refreshed.",
                ctx,
            );
        }
    }

    fn render_operation_feedback(
        &self,
        operation: &AISettingsOperation,
        appearance: &Appearance,
    ) -> Option<Box<dyn Element>> {
        let feedback = self.operation_feedback.get(operation)?;
        Some(render_operation_feedback(feedback, appearance))
    }

    /// Set the active subpage and rebuild the widget list to show only relevant widgets.
    pub fn set_active_subpage(&mut self, subpage: Option<AISubpage>, ctx: &mut ViewContext<Self>) {
        if self.active_subpage != subpage {
            self.active_subpage = subpage;
            self.page = Self::build_page(subpage, ctx);
            ctx.notify();
        }
    }

    fn build_page(subpage: Option<AISubpage>, ctx: &mut ViewContext<Self>) -> PageType<Self> {
        let ai_settings = AISettings::as_ref(ctx);

        let mut widgets: Vec<Box<dyn SettingsWidget<View = AISettingsPageView>>> = Vec::new();

        // When viewing a specific subpage, only include its widgets.
        // When subpage is None (legacy/backward-compat), show all widgets.
        match subpage {
            None => {
                // Full page: all widgets (legacy behavior)
                widgets.push(Box::new(GlobalAIWidget::default()));
                if !FeatureFlag::UsageBasedPricing.is_enabled() {
                    widgets.push(Box::new(UsageWidget::default()));
                }
                if ai_settings
                    .intelligent_autosuggestions_enabled_internal
                    .is_supported_on_current_platform()
                    || ai_settings
                        .prompt_suggestions_enabled_internal
                        .is_supported_on_current_platform()
                    || (FeatureFlag::PredictAMQueries.is_enabled()
                        && ai_settings
                            .natural_language_autosuggestions_enabled_internal
                            .is_supported_on_current_platform())
                    || (FeatureFlag::SharedBlockTitleGeneration.is_enabled()
                        && ai_settings
                            .shared_block_title_generation_enabled_internal
                            .is_supported_on_current_platform())
                    || (FeatureFlag::GitOperationsInCodeReview.is_enabled()
                        && ai_settings
                            .git_operations_autogen_enabled_internal
                            .is_supported_on_current_platform())
                {
                    widgets.push(Box::new(ActiveAIWidget::default()));
                }
                widgets.push(Box::new(AgentsWidget::default()));
                widgets.push(Box::new(AIInputWidget::default()));
                if MCPServersWidget::should_show_mcp() {
                    widgets.push(Box::new(MCPServersWidget::default()));
                }
                if FeatureFlag::AIRules.is_enabled() {
                    widgets.push(Box::new(AIFactWidget::default()));
                }
                if cfg!(feature = "voice_input")
                    && ai_settings
                        .voice_input_enabled_internal
                        .is_supported_on_current_platform()
                {
                    widgets.push(Box::new(VoiceWidget::default()));
                }
                widgets.push(Box::new(CLIAgentWidget::default()));
                widgets.push(Box::new(ProviderReadinessWidget));
                #[cfg(feature = "loom_browser_shell")]
                widgets.push(Box::new(BrowserShellProviderStatusWidget::default()));
                widgets.push(Box::new(ModelCatalogWidget::new(ctx)));
                widgets.push(Box::new(ApiKeysWidget::new(ctx)));
                widgets.push(Box::new(AwsBedrockWidget::new(ctx)));
                widgets.push(Box::new(LocalAIWidget::new(ctx)));
                widgets.push(Box::new(AgentAttributionWidget::default()));
                widgets.push(Box::new(OtherAIWidget::default()));
                if FeatureFlag::AgentModeComputerUse.is_enabled() {
                    widgets.push(Box::new(CloudAgentComputerUseWidget::default()));
                }
            }
            Some(AISubpage::WarpAgent) => {
                // Loom Agent page: global toggle + Active AI + Input + Other.
                widgets.push(Box::new(GlobalAIWidget::default()));
                if ai_settings
                    .intelligent_autosuggestions_enabled_internal
                    .is_supported_on_current_platform()
                    || ai_settings
                        .prompt_suggestions_enabled_internal
                        .is_supported_on_current_platform()
                    || (FeatureFlag::PredictAMQueries.is_enabled()
                        && ai_settings
                            .natural_language_autosuggestions_enabled_internal
                            .is_supported_on_current_platform())
                    || (FeatureFlag::SharedBlockTitleGeneration.is_enabled()
                        && ai_settings
                            .shared_block_title_generation_enabled_internal
                            .is_supported_on_current_platform())
                    || (FeatureFlag::GitOperationsInCodeReview.is_enabled()
                        && ai_settings
                            .git_operations_autogen_enabled_internal
                            .is_supported_on_current_platform())
                {
                    widgets.push(Box::new(ActiveAIWidget::default()));
                }
                widgets.push(Box::new(AIInputWidget::default()));
                let voice_supported = cfg!(feature = "voice_input")
                    && ai_settings
                        .voice_input_enabled_internal
                        .is_supported_on_current_platform();
                if voice_supported {
                    widgets.push(Box::new(VoiceWidget::default()));
                }
                widgets.push(Box::new(AgentAttributionWidget::default()));
                widgets.push(Box::new(OtherAIWidget::default()));
            }
            Some(AISubpage::LocalAI) => {
                #[cfg(feature = "loom_browser_shell")]
                widgets.push(Box::new(BrowserShellProviderStatusWidget::default()));
                widgets.push(Box::new(LocalAIWidget::new(ctx)));
            }
            Some(AISubpage::CloudAI) => {
                widgets.push(Box::new(ProviderReadinessWidget));
                #[cfg(feature = "loom_browser_shell")]
                widgets.push(Box::new(BrowserShellProviderStatusWidget::default()));
                widgets.push(Box::new(ModelCatalogWidget::new(ctx)));
                widgets.push(Box::new(ApiKeysWidget::new(ctx)));
                widgets.push(Box::new(AwsBedrockWidget::new(ctx)));
                if FeatureFlag::AgentModeComputerUse.is_enabled() {
                    widgets.push(Box::new(CloudAgentComputerUseWidget::default()));
                }
            }
            Some(AISubpage::Profiles) => {
                if !FeatureFlag::UsageBasedPricing.is_enabled() {
                    widgets.push(Box::new(UsageWidget::default()));
                }
                widgets.push(Box::new(AgentsWidget::default()));
            }
            Some(AISubpage::Knowledge) => {
                if FeatureFlag::AIRules.is_enabled() {
                    widgets.push(Box::new(AIFactWidget::default()));
                }
            }
            Some(AISubpage::ThirdPartyCLIAgents) => {
                widgets.push(Box::new(CLIAgentWidget::default()));
            }
        }

        // Subpage widgets render their own subheader-sized titles internally,
        // so we don't pass a page-level title to PageType.
        let title: Option<&str> = None;
        PageType::new_uncategorized(widgets, title)
    }

    fn handle_detection_denylist_editor_event(
        &mut self,
        event: &EditorEvent,
        ctx: &mut ViewContext<Self>,
    ) {
        match event {
            EditorEvent::Blurred | EditorEvent::Enter => {
                let buffer_text = self
                    .autodetection_denylist_editor
                    .as_ref(ctx)
                    .buffer_text(ctx);
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    if let Err(e) = settings
                        .autodetection_command_denylist
                        .set_value(buffer_text, ctx)
                    {
                        log::warn!("Failed to set AI autodetection blacklist commands: {e:?}");
                    }
                })
            }
            EditorEvent::Escape => ctx.emit(AISettingsPageEvent::FocusModal),
            _ => {}
        }
    }

    fn update_editor_interaction_state(
        editor: ViewHandle<EditorView>,
        is_enabled: bool,
        ctx: &mut ViewContext<Self>,
    ) {
        editor.update(ctx, |editor, ctx| {
            let interaction_state = if is_enabled {
                InteractionState::Editable
            } else {
                InteractionState::Disabled
            };
            editor.set_interaction_state(interaction_state, ctx);
            ctx.notify();
        })
    }

    pub fn refresh_base_model_menu(
        menu: &ViewHandle<Dropdown<AISettingsPageAction>>,
        ctx: &mut ViewContext<Self>,
    ) {
        menu.update(ctx, |menu, ctx| {
            let disabled_by_ai_toggle = !AISettings::as_ref(ctx).is_any_ai_enabled(ctx);

            if disabled_by_ai_toggle {
                menu.set_disabled(ctx);
            } else {
                menu.set_enabled(ctx);
            }

            let choices = LLMPreferences::as_ref(ctx)
                .get_base_llm_choices_for_agent_mode()
                .collect_vec();

            let items = available_model_menu_items(
                choices,
                |llm| AISettingsPageAction::SetBaseModel(llm.id.clone()).into(),
                None,
                None,
                false,
                false,
                ctx,
            );
            menu.set_rich_items(items, ctx);

            let active = LLMPreferences::as_ref(ctx).get_active_base_model(ctx, None);
            menu.set_selected_by_action(AISettingsPageAction::SetBaseModel(active.id.clone()), ctx);
            ctx.notify();
        });
        ctx.notify();
    }

    pub fn refresh_coding_model_menu(
        menu: &ViewHandle<Dropdown<AISettingsPageAction>>,
        ctx: &mut ViewContext<Self>,
    ) {
        menu.update(ctx, |menu, ctx| {
            let disabled_by_ai_toggle = !AISettings::as_ref(ctx).is_any_ai_enabled(ctx);

            if disabled_by_ai_toggle {
                menu.set_disabled(ctx);
            } else {
                menu.set_enabled(ctx);
            }

            let choices = LLMPreferences::as_ref(ctx)
                .get_coding_llm_choices()
                .collect_vec();

            let items = available_model_menu_items(
                choices,
                |llm| AISettingsPageAction::SetCodingModel(llm.id.clone()).into(),
                None,
                None,
                false,
                false,
                ctx,
            );
            menu.set_rich_items(items, ctx);
            let active = LLMPreferences::as_ref(ctx).get_active_coding_model(ctx, None);

            menu.set_selected_by_action(
                AISettingsPageAction::SetCodingModel(active.id.clone()),
                ctx,
            );
            ctx.notify();
        });
        ctx.notify();
    }

    fn refresh_autonomy_dropdown_menu(
        menu: &ViewHandle<Dropdown<AISettingsPageAction>>,
        ctx: &mut ViewContext<Self>,
    ) {
        menu.update(ctx, |menu, ctx| {
            if AISettings::as_ref(ctx).is_any_ai_enabled(ctx) {
                menu.set_enabled(ctx);
            } else {
                menu.set_disabled(ctx);
            }

            menu.set_items(
                vec![
                    DropdownItem::new(
                        "Read only",
                        AISettingsPageAction::SetAutonomyReadonlyCommandsSetting,
                    ),
                    DropdownItem::new(
                        "Supervised",
                        AISettingsPageAction::SetAutonomySupervisedSetting,
                    ),
                ],
                ctx,
            );
            let active = if *AISettings::as_ref(ctx).agent_mode_execute_read_only_commands {
                0
            } else {
                1
            };
            menu.set_selected_by_index(active, ctx);
            ctx.notify();
        });
        ctx.notify();
    }

    fn refresh_all_execution_profile_ui(&self, ctx: &mut ViewContext<Self>) {
        let permissions = BlocklistAIPermissions::handle(ctx);

        let apply_code_diffs_setting = permissions
            .as_ref(ctx)
            .get_apply_code_diffs_setting(ctx, None);
        Self::refresh_execution_profile_dropdown_menu(
            &self.apply_code_diffs_dropdown_menu,
            apply_code_diffs_setting,
            !AISettings::as_ref(ctx).is_code_diffs_permissions_editable(ctx),
            ctx,
        );

        let read_files_setting = permissions.as_ref(ctx).get_read_files_setting(ctx, None);
        Self::refresh_execution_profile_dropdown_menu(
            &self.read_files_dropdown_menu,
            read_files_setting,
            !AISettings::as_ref(ctx).is_read_files_permissions_editable(ctx),
            ctx,
        );

        let execute_commands_setting: ActionPermission = permissions
            .as_ref(ctx)
            .get_execute_commands_setting(ctx, None);
        Self::refresh_execution_profile_dropdown_menu(
            &self.execute_commands_dropdown_menu,
            execute_commands_setting,
            !AISettings::as_ref(ctx).is_execute_commands_permissions_editable(ctx),
            ctx,
        );

        let write_to_pty_setting: WriteToPtyPermission =
            permissions.as_ref(ctx).get_write_to_pty_setting(ctx, None);
        Self::refresh_write_to_pty_dropdown_menu(
            &self.write_to_pty_autonomy_dropdown_menu,
            write_to_pty_setting,
            !AISettings::as_ref(ctx).is_write_to_pty_permissions_editable(ctx),
            ctx,
        );

        let mcp_permissions_setting = permissions
            .as_ref(ctx)
            .get_mcp_permissions_setting(ctx, None);
        Self::refresh_execution_profile_dropdown_menu(
            &self.mcp_permissions_dropdown_menu,
            mcp_permissions_setting,
            !AISettings::as_ref(ctx).is_mcp_permission_editable(ctx),
            ctx,
        );
        Self::refresh_mcp_allowlist_dropdown(&self.mcp_allowlist_dropdown, ctx);
        Self::refresh_mcp_denylist_dropdown(&self.mcp_denylist_dropdown, ctx);

        let is_any_ai_enabled = AISettings::as_ref(ctx).is_any_ai_enabled(ctx);
        self.add_profile_button.update(ctx, |button, ctx| {
            button.set_disabled(!is_any_ai_enabled, ctx);
        });
    }

    fn reset_execution_profile_mouse_state_handles(&mut self, ctx: &mut ViewContext<Self>) {
        let blocklist_permissions = BlocklistAIPermissions::as_ref(ctx);

        self.directory_allowlist_mouse_state_handles = blocklist_permissions
            .get_read_files_allowlist(ctx, None)
            .iter()
            .map(|_| Default::default())
            .collect();

        self.command_denylist_mouse_state_handles = blocklist_permissions
            .get_execute_commands_denylist(ctx, None)
            .iter()
            .map(|_| Default::default())
            .collect();

        self.command_allowlist_mouse_state_handles = blocklist_permissions
            .get_execute_commands_allowlist(ctx, None)
            .iter()
            .map(|_| Default::default())
            .collect();

        self.mcp_allowlist_mouse_state_handles = blocklist_permissions
            .get_mcp_allowlist(ctx, None)
            .iter()
            .map(|_| Default::default())
            .collect();

        self.mcp_denylist_mouse_state_handles = blocklist_permissions
            .get_mcp_denylist(ctx, None)
            .iter()
            .map(|_| Default::default())
            .collect();
    }

    fn refresh_execution_profile_dropdown_menu(
        menu: &ViewHandle<Dropdown<AISettingsPageAction>>,
        current_permission: ActionPermission,
        disabled: bool,
        ctx: &mut ViewContext<Self>,
    ) {
        menu.update(ctx, |menu, ctx| {
            if !disabled {
                menu.set_enabled(ctx);
            } else {
                menu.set_disabled(ctx);
            }

            let active = match current_permission {
                ActionPermission::AgentDecides | ActionPermission::Unknown => 0,
                ActionPermission::AlwaysAllow => 1,
                ActionPermission::AlwaysAsk => 2,
            };

            menu.set_selected_by_index(active, ctx);
            ctx.notify();
        });
        ctx.notify();
    }

    fn refresh_write_to_pty_dropdown_menu(
        menu: &ViewHandle<Dropdown<AISettingsPageAction>>,
        current_permission: WriteToPtyPermission,
        disabled: bool,
        ctx: &mut ViewContext<Self>,
    ) {
        menu.update(ctx, |menu, ctx| {
            if !disabled {
                menu.set_enabled(ctx);
            } else {
                menu.set_disabled(ctx);
            }

            let active = match current_permission {
                WriteToPtyPermission::AlwaysAllow => 0,
                WriteToPtyPermission::AlwaysAsk | WriteToPtyPermission::Unknown => 1,
                WriteToPtyPermission::AskOnFirstWrite => 2,
            };

            menu.set_selected_by_index(active, ctx);
            ctx.notify();
        });
        ctx.notify();
    }

    /// Currently, the coding permissions only support "read" access.
    fn refresh_code_read_autonomy_dropdown_menu(
        menu: &ViewHandle<Dropdown<AISettingsPageAction>>,
        ctx: &mut ViewContext<Self>,
    ) {
        menu.update(ctx, |menu, ctx| {
            if AISettings::as_ref(ctx).is_any_ai_enabled(ctx) {
                menu.set_enabled(ctx);
            } else {
                menu.set_disabled(ctx);
            }

            menu.set_items(
                AgentModeCodingPermissionsType::iter()
                    .map(|t| {
                        let display = match t {
                            AgentModeCodingPermissionsType::AlwaysAskBeforeReading => "Always ask",
                            AgentModeCodingPermissionsType::AlwaysAllowReading => "Always allow",
                            AgentModeCodingPermissionsType::AllowReadingSpecificFiles => {
                                "Allow in specific directories"
                            }
                        };
                        DropdownItem::new(display, AISettingsPageAction::SetCodingPermission(t))
                    })
                    .collect(),
                ctx,
            );
            let ai_settings = AISettings::as_ref(ctx);

            let active = if *ai_settings.agent_mode_execute_read_only_commands {
                menu.set_disabled(ctx);
                AgentModeCodingPermissionsType::AlwaysAllowReading
            } else {
                *ai_settings.agent_mode_coding_permissions
            };
            menu.set_selected_by_action(AISettingsPageAction::SetCodingPermission(active), ctx);
            ctx.notify();
        });
        ctx.notify();
    }

    fn get_non_allowlisted_or_denylisted_mcp_servers(
        ctx: &mut ViewContext<Self>,
    ) -> Vec<(uuid::Uuid, String)> {
        let all_mcp_servers = TemplatableMCPServerManager::get_all_cloud_synced_mcp_servers(ctx);
        let already_allowlisted_mcp_servers =
            BlocklistAIPermissions::as_ref(ctx).get_mcp_allowlist(ctx, None);
        let already_denylisted_mcp_servers =
            BlocklistAIPermissions::as_ref(ctx).get_mcp_denylist(ctx, None);

        all_mcp_servers
            .into_iter()
            .filter(|(uuid, _)| {
                let is_allowlisted = already_allowlisted_mcp_servers.contains(uuid);
                let is_denylisted = already_denylisted_mcp_servers.contains(uuid);
                !is_allowlisted && !is_denylisted
            })
            .collect()
    }

    fn refresh_menu_dropdown<F>(
        menu: &ViewHandle<FilterableDropdown<AISettingsPageAction>>,
        action_fn: F,
        ctx: &mut ViewContext<Self>,
    ) where
        F: Fn(uuid::Uuid) -> AISettingsPageAction,
    {
        let mcps_in_dropdown = Self::get_non_allowlisted_or_denylisted_mcp_servers(ctx);
        menu.update(ctx, |menu, ctx| {
            if AISettings::as_ref(ctx).is_any_ai_enabled(ctx) {
                menu.set_enabled(ctx);
            } else {
                menu.set_disabled(ctx);
            }

            let items: Vec<DropdownItem<AISettingsPageAction>> = mcps_in_dropdown
                .iter()
                .map(|(uuid, server_name)| DropdownItem::new(server_name, action_fn(*uuid)))
                .collect();

            menu.set_items(items, ctx);
            ctx.notify()
        });
        ctx.notify();
    }

    fn refresh_mcp_allowlist_dropdown(
        menu: &ViewHandle<FilterableDropdown<AISettingsPageAction>>,
        ctx: &mut ViewContext<Self>,
    ) {
        Self::refresh_menu_dropdown(menu, AISettingsPageAction::AddToMCPAllowlist, ctx);
    }

    fn create_profile_views(ctx: &mut ViewContext<Self>) -> Vec<ViewHandle<ExecutionProfileView>> {
        let profiles_model = AIExecutionProfilesModel::as_ref(ctx);
        let profile_ids = profiles_model.get_all_profile_ids();

        profile_ids
            .iter()
            .map(|&profile_id| {
                let profile_view =
                    ctx.add_typed_action_view(|ctx| ExecutionProfileView::new(profile_id, ctx));

                ctx.subscribe_to_view(&profile_view, move |_me, _, event, ctx| match event {
                    ExecutionProfileViewEvent::EditProfile => {
                        ctx.emit(AISettingsPageEvent::OpenExecutionProfileEditor(profile_id));
                    }
                });

                profile_view
            })
            .collect()
    }

    fn refresh_profile_views(&mut self, ctx: &mut ViewContext<Self>) {
        let new_profile_views = Self::create_profile_views(ctx);
        self.profile_views = new_profile_views;
    }

    fn refresh_mcp_denylist_dropdown(
        menu: &ViewHandle<FilterableDropdown<AISettingsPageAction>>,
        ctx: &mut ViewContext<Self>,
    ) {
        Self::refresh_menu_dropdown(menu, AISettingsPageAction::AddToMCPDenylist, ctx);
    }

    fn create_cli_agent_dropdowns(
        ctx: &mut ViewContext<Self>,
    ) -> Vec<ViewHandle<Dropdown<AISettingsPageAction>>> {
        let entries: Vec<(String, CLIAgent)> = AISettings::as_ref(ctx)
            .cli_agent_footer_enabled_commands
            .value()
            .iter()
            .map(|(pattern, agent_value)| {
                (pattern.clone(), CLIAgent::from_serialized_name(agent_value))
            })
            .collect();

        entries
            .into_iter()
            .map(|(pattern_clone, current_agent)| {
                ctx.add_typed_action_view(move |ctx| {
                    let mut dropdown = Dropdown::new(ctx);
                    dropdown.set_top_bar_max_width(160.);
                    dropdown.set_menu_width(180., ctx);
                    dropdown.set_main_axis_size(MainAxisSize::Min, ctx);

                    let mut items: Vec<MenuItem<DropdownAction<AISettingsPageAction>>> = Vec::new();

                    for agent in all::<CLIAgent>() {
                        if matches!(agent, CLIAgent::Unknown) {
                            continue;
                        }
                        let icon = agent.icon();
                        let mut fields = MenuItemFields::new(agent.display_name())
                            .with_on_select_action(DropdownAction::SelectActionAndClose(
                                AISettingsPageAction::SetCLIAgentForCommand {
                                    pattern: pattern_clone.clone(),
                                    agent: Some(agent),
                                },
                            ));
                        if let Some(icon) = icon {
                            fields = fields.with_icon(icon);
                        }
                        items.push(fields.into_item());
                    }

                    items.push(
                        MenuItemFields::new("Other")
                            .with_on_select_action(DropdownAction::SelectActionAndClose(
                                AISettingsPageAction::SetCLIAgentForCommand {
                                    pattern: pattern_clone.clone(),
                                    agent: None,
                                },
                            ))
                            .into_item(),
                    );

                    dropdown.set_rich_items(items, ctx);

                    dropdown.set_menu_header_text_override(|label| {
                        if label == "Other" {
                            "Select coding agent".to_string()
                        } else {
                            label.to_string()
                        }
                    });

                    let selected_name = if matches!(current_agent, CLIAgent::Unknown) {
                        "Other"
                    } else {
                        current_agent.display_name()
                    };
                    dropdown.set_selected_by_name(selected_name, ctx);

                    dropdown
                })
            })
            .collect()
    }
}

impl View for AISettingsPageView {
    fn ui_name() -> &'static str {
        "AISettingsPage"
    }

    fn render(&self, app: &warpui::AppContext) -> Box<dyn warpui::Element> {
        self.page.render(self, app)
    }
}

pub enum AISettingsPageEvent {
    FocusModal,
    OpenAIFactCollection,
    OpenMCPServerCollection,
    OpenExecutionProfileEditor(ClientProfileId),
    SignupAnonymousUser,
    /// Emitted when the "change your default model?" prompt opens, so the
    /// settings container re-renders and picks it up via get_modal_content.
    ShowModal,
    /// Emitted when that prompt closes.
    HideModal,
}

impl Entity for AISettingsPageView {
    type Event = AISettingsPageEvent;
}

#[derive(Debug, Clone, PartialEq)]
pub enum AISettingsPageAction {
    OpenUrl(String),
    SetVoiceInputToggleKey(VoiceInputToggleKey),
    ToggleGlobalAI,
    ToggleActiveAI,
    ToggleIntelligentAutosuggestions,
    TogglePromptSuggestions,
    ToggleCodeSuggestions,
    ToggleNaturalLanguageAutosuggestions,
    ToggleSharedTitleGeneration,
    ToggleGitOperationsAutogen,
    ToggleAIInputAutoDetection,
    ToggleNLDInTerminal,
    ToggleCLIAgentToolbar,
    ToggleUseAgentToolbar,
    ToggleVoiceInput,
    ToggleApiKeysEnabled,
    ToggleCanUseWarpCreditsWithByok,
    RefreshByokModels,
    HyperlinkClick(HyperlinkUrl),
    ToggleCodebaseContext,
    ToggleShowInputHintText,
    ToggleShowAgentTips,
    ToggleShowOzUpdatesInZeroState,
    SetThinkingDisplayMode(ThinkingDisplayMode),
    AttemptLoginGatedUpgrade,
    RemoveCLIAgentToolbarEnabledCommand(String),
    RemoveFromCommandExecutionAllowlist(AgentModeCommandExecutionPredicate),
    RemoveFromCommandExecutionDenylist(AgentModeCommandExecutionPredicate),
    OpenAIFactCollection,
    OpenMCPServerCollection,
    OpenExecutionProfileEditor(ClientProfileId),
    SetBaseModel(LLMId),
    SetCodingModel(LLMId),
    SetAutonomyReadonlyCommandsSetting,
    SetAutonomySupervisedSetting,
    SetCodingPermission(AgentModeCodingPermissionsType),
    RemoveDirectoryFromCodeReadAllowlist(PathBuf),
    ToggleRules,
    ToggleRuleSuggestions,
    ToggleWarpDriveContext,
    SetApplyCodeDiffs(ActionPermission),
    SetReadFiles(ActionPermission),
    SetExecuteCommands(ActionPermission),
    SetWriteToPty(WriteToPtyPermission),
    SetMCPPermissions(ActionPermission),
    RemoveFromProfileDirectoryAllowlist(PathBuf),
    RemoveFromProfileCommandDenylist(AgentModeCommandExecutionPredicate),
    RemoveFromProfileCommandAllowlist(AgentModeCommandExecutionPredicate),
    ToggleShowBaseModelPickerInPrompt,
    AddToMCPAllowlist(uuid::Uuid),
    RemoveFromMCPAllowlist(uuid::Uuid),
    AddToMCPDenylist(uuid::Uuid),
    RemoveFromMCPDenylist(uuid::Uuid),
    CreateProfile,
    SignupAnonymousUser,
    ToggleAwsBedrockAutoLogin,
    ToggleAwsBedrockCredentialsEnabled,
    RefreshAwsBedrockCredentials,
    ToggleLocalAIEnabled,
    ToggleLocalAIOllamaEnabled,
    ToggleLocalAILlamaCppEnabled,
    ToggleLocalAIHermesAgentEnabled,
    RefreshLocalModels,
    UseLocalAIEndpoint(LocalBackendKind, String),
    CopyHermesAgentSetupCommand,
    CopyHermesAgentVerificationCommand,
    RunSubscriptionCLISetup(String),
    ValidateSubscriptionCLI(String),
    ToggleCloudAgentComputerUse,
    ToggleFileBasedMcp,
    ToggleIncludeAgentCommandsInHistory,
    ToggleAgentAttribution,
    #[cfg(feature = "local_fs")]
    SetConversationLayout(crate::util::file::external_editor::settings::OpenConversationPreference),
    ToggleOrchestration,
    ToggleShowConversationHistory,
    ToggleAutoToggleRichInput,
    ToggleAutoOpenRichInputOnCLIAgentStart,
    ToggleAutoDismissRichInputAfterSubmit,
    SetCLIAgentForCommand {
        pattern: String,
        agent: Option<CLIAgent>,
    },
}

impl From<&AISettingsPageAction> for LoginGatedFeature {
    fn from(val: &AISettingsPageAction) -> LoginGatedFeature {
        use AISettingsPageAction::*;
        match val {
            AttemptLoginGatedUpgrade => "Upgrade AI Usage",
            _ => "Unknown reason",
        }
    }
}

impl TypedActionView for AISettingsPageView {
    type Action = AISettingsPageAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            AISettingsPageAction::OpenUrl(url) => {
                ctx.open_url(url.as_str());
            }
            AISettingsPageAction::SetVoiceInputToggleKey(key) => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings.voice_input_toggle_key.set_value(*key, ctx));
                    report_if_error!(settings
                        .explicitly_interacted_with_voice
                        .set_value(true, ctx));
                });
                ctx.notify();
            }
            AISettingsPageAction::ToggleGlobalAI => {
                match AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    settings.is_any_ai_enabled.toggle_and_save_value(ctx)
                }) {
                    Ok(new_value) => {
                        send_telemetry_from_ctx!(
                            TelemetryEvent::ToggleGlobalAI {
                                is_ai_enabled: new_value,
                            },
                            ctx
                        );
                    }
                    Err(e) => {
                        log::warn!("Failed to set value for Global AI setting: {e:?}");
                    }
                }
                ctx.notify();
            }
            AISettingsPageAction::ToggleActiveAI => {
                match AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    settings
                        .is_active_ai_enabled_internal
                        .toggle_and_save_value(ctx)
                }) {
                    Ok(new_value) => {
                        send_telemetry_from_ctx!(
                            TelemetryEvent::ToggleActiveAI {
                                is_active_ai_enabled: new_value,
                            },
                            ctx
                        );
                    }
                    Err(e) => {
                        log::warn!("Failed to set value for Active AI setting: {e:?}");
                    }
                }
                ctx.notify();
            }
            AISettingsPageAction::ToggleIntelligentAutosuggestions => {
                match AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    settings
                        .intelligent_autosuggestions_enabled_internal
                        .toggle_and_save_value(ctx)
                }) {
                    Ok(new_value) => {
                        send_telemetry_from_ctx!(
                            TelemetryEvent::ToggleIntelligentAutosuggestionsSetting {
                                is_intelligent_autosuggestions_enabled: new_value,
                            },
                            ctx
                        );
                    }
                    Err(e) => {
                        log::warn!("Failed to set value for Next Command setting: {e:?}");
                    }
                }
                ctx.notify();
            }
            AISettingsPageAction::TogglePromptSuggestions => {
                if !UserWorkspaces::as_ref(ctx).is_prompt_suggestions_toggleable() {
                    return;
                }
                match AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    settings
                        .prompt_suggestions_enabled_internal
                        .toggle_and_save_value(ctx)
                }) {
                    Ok(new_value) => {
                        send_telemetry_from_ctx!(
                            TelemetryEvent::TogglePromptSuggestionsSetting {
                                is_prompt_suggestions_enabled: new_value,
                            },
                            ctx
                        );
                    }
                    Err(e) => {
                        log::warn!("Failed to set value for Prompt Suggestions setting: {e:?}");
                    }
                }
                ctx.notify();
            }
            AISettingsPageAction::ToggleCodeSuggestions => {
                match AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    settings
                        .code_suggestions_enabled_internal
                        .toggle_and_save_value(ctx)
                }) {
                    Ok(new_value) => {
                        send_telemetry_from_ctx!(
                            TelemetryEvent::ToggleCodeSuggestionsSetting {
                                source: ToggleCodeSuggestionsSettingSource::Settings,
                                is_code_suggestions_enabled: new_value,
                            },
                            ctx
                        );
                    }
                    Err(e) => {
                        log::warn!("Failed to set value for Code Suggestions setting: {e:?}");
                    }
                }
                ctx.notify();
            }
            AISettingsPageAction::ToggleNaturalLanguageAutosuggestions => {
                match AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    settings
                        .natural_language_autosuggestions_enabled_internal
                        .toggle_and_save_value(ctx)
                }) {
                    Ok(new_value) => {
                        send_telemetry_from_ctx!(
                            TelemetryEvent::ToggleNaturalLanguageAutosuggestionsSetting {
                                is_natural_language_autosuggestions_enabled: new_value,
                            },
                            ctx
                        );
                    }
                    Err(e) => {
                        log::warn!(
                            "Failed to set value for Natural Language Autosuggestions setting: {e:?}"
                        );
                    }
                }
                ctx.notify();
            }
            AISettingsPageAction::ToggleSharedTitleGeneration => {
                match AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    settings
                        .shared_block_title_generation_enabled_internal
                        .toggle_and_save_value(ctx)
                }) {
                    Ok(_new_value) => {
                        send_telemetry_from_ctx!(
                            TelemetryEvent::ToggleSharedBlockTitleGenerationSetting {
                                is_shared_block_title_generation_enabled: true,
                            },
                            ctx
                        );
                    }
                    Err(e) => {
                        log::warn!(
                            "Failed to set value for Shared Block Title Generation setting: {e:?}"
                        );
                    }
                }
                ctx.notify();
            }
            AISettingsPageAction::ToggleGitOperationsAutogen => {
                match AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    settings
                        .git_operations_autogen_enabled_internal
                        .toggle_and_save_value(ctx)
                }) {
                    Ok(new_value) => {
                        send_telemetry_from_ctx!(
                            TelemetryEvent::ToggleGitOperationsAutogenSetting {
                                is_git_operations_autogen_enabled: new_value,
                            },
                            ctx
                        );
                    }
                    Err(e) => {
                        log::warn!("Failed to set value for Git Operations Autogen setting: {e:?}");
                    }
                }
                ctx.notify();
            }
            AISettingsPageAction::ToggleAIInputAutoDetection => {
                match AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    settings
                        .ai_autodetection_enabled_internal
                        .toggle_and_save_value(ctx)
                }) {
                    Ok(new_value) => {
                        send_telemetry_from_ctx!(
                            TelemetryEvent::AgentModeToggleAutoDetectionSetting {
                                is_autodetection_enabled: new_value,
                                origin: AgentModeAutoDetectionSettingOrigin::SettingsPage
                            },
                            ctx
                        );
                    }
                    Err(e) => {
                        log::warn!("Failed to set value for Input Auto-detection: {e:?}");
                    }
                }
                ctx.notify();
            }
            AISettingsPageAction::ToggleNLDInTerminal => {
                match AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    settings
                        .nld_in_terminal_enabled_internal
                        .toggle_and_save_value(ctx)
                }) {
                    Ok(_new_value) => {}
                    Err(e) => {
                        log::warn!("Failed to set value for NLD in Terminal: {e:?}");
                    }
                }
                ctx.notify();
            }
            AISettingsPageAction::ToggleCLIAgentToolbar => {
                match AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    settings
                        .should_render_cli_agent_footer
                        .toggle_and_save_value(ctx)
                }) {
                    Ok(new_value) => {
                        send_telemetry_from_ctx!(
                            TelemetryEvent::ToggleCLIAgentToolbarSetting {
                                is_enabled: new_value,
                            },
                            ctx
                        );
                    }
                    Err(e) => {
                        log::warn!("Failed to set value for CLI Agent Footer setting: {e:?}");
                    }
                }
                ctx.notify();
            }
            AISettingsPageAction::ToggleAutoToggleRichInput => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings.auto_toggle_rich_input.toggle_and_save_value(ctx));
                });
                ctx.notify();
            }
            AISettingsPageAction::ToggleAutoOpenRichInputOnCLIAgentStart => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings
                        .auto_open_rich_input_on_cli_agent_start
                        .toggle_and_save_value(ctx));
                });
                ctx.notify();
            }
            AISettingsPageAction::ToggleAutoDismissRichInputAfterSubmit => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings
                        .auto_dismiss_rich_input_after_submit
                        .toggle_and_save_value(ctx));
                });
                ctx.notify();
            }
            AISettingsPageAction::ToggleUseAgentToolbar => {
                match AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    settings
                        .should_render_use_agent_footer_for_user_commands
                        .toggle_and_save_value(ctx)
                }) {
                    Ok(new_value) => {
                        send_telemetry_from_ctx!(
                            TelemetryEvent::ToggleUseAgentToolbarSetting {
                                is_enabled: new_value,
                            },
                            ctx
                        );
                    }
                    Err(e) => {
                        log::warn!("Failed to set value for Use Agent Footer setting: {e:?}");
                    }
                }
                ctx.notify();
            }
            AISettingsPageAction::ToggleCodebaseContext => {
                match CodeSettings::handle(ctx).update(ctx, |settings, ctx| {
                    settings.codebase_context_enabled.toggle_and_save_value(ctx)
                }) {
                    Ok(new_value) => {
                        send_telemetry_from_ctx!(
                            TelemetryEvent::ToggleCodebaseContext {
                                is_codebase_context_enabled: new_value
                            },
                            ctx
                        );
                    }
                    Err(e) => {
                        log::warn!("Failed to set value for Codebase Context: {e:?}");
                    }
                }
                ctx.notify();
            }
            AISettingsPageAction::ToggleVoiceInput => {
                match AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    settings
                        .voice_input_enabled_internal
                        .toggle_and_save_value(ctx)
                }) {
                    Ok(new_value) => {
                        send_telemetry_from_ctx!(
                            TelemetryEvent::ToggleVoiceInputSetting {
                                is_voice_input_enabled: new_value,
                            },
                            ctx
                        );
                    }
                    Err(e) => {
                        log::warn!("Failed to set value for Voice Input: {e:?}");
                    }
                }
                ctx.notify();
            }
            AISettingsPageAction::ToggleApiKeysEnabled => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings.api_keys_enabled.toggle_and_save_value(ctx));
                });
                Self::refresh_base_model_menu(&self.base_model_dropdown, ctx);
                Self::refresh_coding_model_menu(&self.coding_model_dropdown, ctx);
                ctx.notify();
            }
            AISettingsPageAction::ToggleCanUseWarpCreditsWithByok => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings
                        .can_use_warp_credits_with_byok
                        .toggle_and_save_value(ctx));
                });
                ctx.notify();
            }
            AISettingsPageAction::RefreshByokModels => {
                self.mark_operation_running(
                    AISettingsOperation::ByokModelRefresh,
                    "Refreshing BYOK model discovery...",
                    ctx,
                );
                LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                    prefs.refresh_byok_provider_templates(ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::HyperlinkClick(hyperlink) => {
                ctx.notify();
                ctx.open_url(&hyperlink.url);
            }
            AISettingsPageAction::ToggleShowInputHintText => {
                InputSettings::handle(ctx).update(ctx, |input_settings, ctx| {
                    report_if_error!(input_settings.show_hint_text.toggle_and_save_value(ctx));
                    send_telemetry_from_ctx!(
                        // We purposely keep the FeaturesPageAction event, even though we have moved the setting to AI settings.
                        TelemetryEvent::FeaturesPageAction {
                            action: "ToggleShowInputHintText".to_string(),
                            value: format!("{}", *input_settings.show_hint_text),
                        },
                        ctx
                    );
                });
            }
            AISettingsPageAction::ToggleShowAgentTips => {
                InputSettings::handle(ctx).update(ctx, |input_settings, ctx| match input_settings
                    .show_agent_tips
                    .toggle_and_save_value(ctx)
                {
                    Ok(new_value) => {
                        send_telemetry_from_ctx!(
                            TelemetryEvent::ToggleShowAgentTips {
                                is_enabled: new_value,
                            },
                            ctx
                        );
                    }
                    Err(e) => {
                        log::warn!("Failed to set value for Show Agent Tips setting: {e:?}");
                    }
                });
                ctx.notify();
            }
            AISettingsPageAction::ToggleShowOzUpdatesInZeroState => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings
                        .should_show_oz_updates_in_zero_state
                        .toggle_and_save_value(ctx));
                });
                ctx.notify();
            }
            AISettingsPageAction::SetThinkingDisplayMode(mode) => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings.thinking_display_mode.set_value(*mode, ctx));
                });
                ctx.notify();
            }
            AISettingsPageAction::AttemptLoginGatedUpgrade => {
                AuthManager::handle(ctx).update(ctx, |auth_manager, ctx| {
                    auth_manager.attempt_login_gated_feature(
                        action.into(),
                        AuthViewVariant::RequireLoginCloseable,
                        ctx,
                    )
                });
            }
            AISettingsPageAction::RemoveCLIAgentToolbarEnabledCommand(command) => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    settings.remove_cli_agent_footer_enabled_command(command, ctx);
                });
            }
            AISettingsPageAction::SetCLIAgentForCommand { pattern, agent } => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    settings.set_cli_agent_for_command(pattern, *agent, ctx);
                });
            }
            AISettingsPageAction::RemoveFromCommandExecutionAllowlist(cmd) => {
                BlocklistAIPermissions::handle(ctx).update(ctx, |model, ctx| {
                    report_if_error!(model.remove_command_from_autoexecution_allowlist(cmd, ctx));
                })
            }
            AISettingsPageAction::RemoveFromCommandExecutionDenylist(cmd) => {
                BlocklistAIPermissions::handle(ctx).update(ctx, |model, ctx| {
                    report_if_error!(model.remove_command_from_denylist(cmd, ctx));
                })
            }
            AISettingsPageAction::OpenAIFactCollection => {
                ctx.emit(AISettingsPageEvent::OpenAIFactCollection)
            }
            AISettingsPageAction::OpenMCPServerCollection => {
                ctx.emit(AISettingsPageEvent::OpenMCPServerCollection)
            }
            AISettingsPageAction::OpenExecutionProfileEditor(profile_id) => {
                ctx.emit(AISettingsPageEvent::OpenExecutionProfileEditor(*profile_id))
            }
            AISettingsPageAction::SetBaseModel(id) => {
                AIExecutionProfilesModel::handle(ctx).update(ctx, |profiles_model, ctx| {
                    let profile = profiles_model.default_profile(ctx);
                    profiles_model.set_base_model(*profile.id(), Some(id.clone()), ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::SetCodingModel(id) => {
                LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                    prefs.update_preferred_coding_llm(id, None, ctx);
                });
            }
            AISettingsPageAction::SetAutonomyReadonlyCommandsSetting
            | AISettingsPageAction::SetAutonomySupervisedSetting => {
                let readonly_cmd_execution_enabled = matches!(
                    action,
                    AISettingsPageAction::SetAutonomyReadonlyCommandsSetting
                );
                BlocklistAIPermissions::handle(ctx).update(ctx, |model, ctx| {
                    match model.set_should_autoexecute_readonly_commands(
                        readonly_cmd_execution_enabled,
                        ctx,
                    ) {
                        Ok(_) => {
                            send_telemetry_from_ctx!(
                                TelemetryEvent::ToggledAgentModeAutoexecuteReadonlyCommandsSetting {
                                    src: AutonomySettingToggleSource::SettingsPage,
                                    enabled: readonly_cmd_execution_enabled,
                                },
                                ctx);
                        }
                        Err(e) => report_error!(e),
                    }
                });
            }
            AISettingsPageAction::SetCodingPermission(p) => {
                BlocklistAIPermissions::handle(ctx).update(ctx, |model, ctx| {
                    match model.set_coding_permissions(*p, ctx) {
                        Ok(_) => {
                            send_telemetry_from_ctx!(
                                TelemetryEvent::ChangedAgentModeCodingPermissions {
                                    src: AutonomySettingToggleSource::SettingsPage,
                                    new: *p,
                                },
                                ctx
                            );
                        }
                        Err(e) => report_error!(e),
                    }
                });
            }
            AISettingsPageAction::SetApplyCodeDiffs(permission) => {
                AIExecutionProfilesModel::handle(ctx).update(ctx, |model, ctx| {
                    let profile = model.default_profile(ctx);
                    model.set_apply_code_diffs(*profile.id(), permission, ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::SetReadFiles(permission) => {
                AIExecutionProfilesModel::handle(ctx).update(ctx, |model, ctx| {
                    let profile = model.default_profile(ctx);
                    model.set_read_files(*profile.id(), permission, ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::SetExecuteCommands(permission) => {
                AIExecutionProfilesModel::handle(ctx).update(ctx, |model, ctx| {
                    let profile = model.default_profile(ctx);
                    model.set_execute_commands(*profile.id(), permission, ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::SetWriteToPty(permission) => {
                AIExecutionProfilesModel::handle(ctx).update(ctx, |model, ctx| {
                    let profile = model.default_profile(ctx);
                    model.set_write_to_pty(*profile.id(), permission, ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::SetMCPPermissions(permission) => {
                AIExecutionProfilesModel::handle(ctx).update(ctx, |model, ctx| {
                    let profile = model.default_profile(ctx);
                    model.set_mcp_permissions(*profile.id(), permission, ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::RemoveDirectoryFromCodeReadAllowlist(dir) => {
                BlocklistAIPermissions::handle(ctx).update(ctx, |model, ctx| {
                    report_if_error!(
                        model.remove_filepath_from_code_read_allowlist(dir.to_owned(), ctx)
                    );
                });
            }
            AISettingsPageAction::ToggleRules => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    let _ = settings.memory_enabled.toggle_and_save_value(ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::ToggleRuleSuggestions => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    let _ = settings
                        .rule_suggestions_enabled_internal
                        .toggle_and_save_value(ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::ToggleWarpDriveContext => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    let _ = settings
                        .warp_drive_context_enabled
                        .toggle_and_save_value(ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::RemoveFromProfileDirectoryAllowlist(path_buf) => {
                AIExecutionProfilesModel::handle(ctx).update(ctx, |model, ctx| {
                    let profile = model.default_profile(ctx);
                    let profile_id = profile.id();
                    model.remove_from_directory_allowlist(
                        *profile_id,
                        &PathBuf::from(path_buf),
                        ctx,
                    );
                });
                ctx.notify();
            }
            AISettingsPageAction::RemoveFromProfileCommandDenylist(cmd) => {
                AIExecutionProfilesModel::handle(ctx).update(ctx, |model, ctx| {
                    let profile = model.default_profile(ctx);
                    let profile_id = profile.id();

                    model.remove_from_command_denylist(*profile_id, cmd, ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::RemoveFromProfileCommandAllowlist(command) => {
                AIExecutionProfilesModel::handle(ctx).update(ctx, |model, ctx| {
                    let profile = model.default_profile(ctx);
                    let profile_id = profile.id();

                    model.remove_from_command_allowlist(*profile_id, command, ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::ToggleShowBaseModelPickerInPrompt => {
                SessionSettings::handle(ctx).update(ctx, |settings, ctx| {
                    if let Err(e) = settings
                        .show_model_selectors_in_prompt
                        .toggle_and_save_value(ctx)
                    {
                        log::warn!(
                            "Failed to set value for Show Base Model Picker in Prompt: {e:?}"
                        );
                    }
                });
                ctx.notify();
            }
            AISettingsPageAction::AddToMCPAllowlist(id) => {
                AIExecutionProfilesModel::handle(ctx).update(ctx, |model, ctx| {
                    let profile = model.default_profile(ctx);
                    let profile_id = profile.id();
                    model.add_to_mcp_allowlist(*profile_id, id, ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::RemoveFromMCPAllowlist(id) => {
                AIExecutionProfilesModel::handle(ctx).update(ctx, |model, ctx| {
                    let profile = model.default_profile(ctx);
                    let profile_id = profile.id();
                    model.remove_from_mcp_allowlist(*profile_id, id, ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::AddToMCPDenylist(id) => {
                AIExecutionProfilesModel::handle(ctx).update(ctx, |model, ctx| {
                    let profile = model.default_profile(ctx);
                    let profile_id = profile.id();
                    model.add_to_mcp_denylist(*profile_id, id, ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::RemoveFromMCPDenylist(id) => {
                AIExecutionProfilesModel::handle(ctx).update(ctx, |model, ctx| {
                    let profile = model.default_profile(ctx);
                    let profile_id = profile.id();
                    model.remove_from_mcp_denylist(*profile_id, id, ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::CreateProfile => {
                let new_profile_id = AIExecutionProfilesModel::handle(ctx)
                    .update(ctx, |model, ctx| model.create_profile(ctx));

                if let Some(profile_id) = new_profile_id {
                    self.profile_views = Self::create_profile_views(ctx);
                    ctx.emit(AISettingsPageEvent::OpenExecutionProfileEditor(profile_id));
                }
                ctx.notify();
            }
            AISettingsPageAction::SignupAnonymousUser => {
                ctx.emit(AISettingsPageEvent::SignupAnonymousUser);
            }
            AISettingsPageAction::ToggleAwsBedrockAutoLogin => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings.aws_bedrock_auto_login.toggle_and_save_value(ctx));
                });
                ctx.notify();
            }
            AISettingsPageAction::ToggleAwsBedrockCredentialsEnabled => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings
                        .aws_bedrock_credentials_enabled
                        .toggle_and_save_value(ctx));
                });
                ctx.notify();
            }
            AISettingsPageAction::RefreshAwsBedrockCredentials => {
                #[cfg(not(target_family = "wasm"))]
                ApiKeyManager::handle(ctx).update(ctx, |manager, ctx| {
                    drop(refresh_aws_credentials(manager, ctx));
                });
                ctx.notify();
            }
            AISettingsPageAction::ToggleLocalAIEnabled => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings.local_ai_enabled.toggle_and_save_value(ctx));
                });
                LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                    prefs.refresh_local_models(ctx);
                    prefs.refresh_local_backend_statuses(ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::ToggleLocalAIOllamaEnabled => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings.local_ai_ollama_enabled.toggle_and_save_value(ctx));
                });
                LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                    prefs.refresh_local_models(ctx);
                    prefs.refresh_local_backend_statuses(ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::ToggleLocalAILlamaCppEnabled => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings
                        .local_ai_llama_cpp_enabled
                        .toggle_and_save_value(ctx));
                });
                LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                    prefs.refresh_local_models(ctx);
                    prefs.refresh_local_backend_statuses(ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::ToggleLocalAIHermesAgentEnabled => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings
                        .local_ai_hermes_agent_enabled
                        .toggle_and_save_value(ctx));
                });
                LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                    prefs.refresh_local_models(ctx);
                    prefs.refresh_local_backend_statuses(ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::RefreshLocalModels => {
                self.mark_operation_running(
                    AISettingsOperation::LocalModelRefresh,
                    "Refreshing local model discovery...",
                    ctx,
                );
                LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                    prefs.refresh_local_models(ctx);
                    prefs.refresh_local_backend_statuses(ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::UseLocalAIEndpoint(kind, endpoint) => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings.local_ai_enabled.set_value(true, ctx));
                    match kind {
                        LocalBackendKind::Ollama => {
                            report_if_error!(settings.local_ai_ollama_enabled.set_value(true, ctx));
                            report_if_error!(settings
                                .local_ai_ollama_endpoint
                                .set_value(endpoint.clone(), ctx));
                        }
                        LocalBackendKind::LlamaCpp => {
                            report_if_error!(settings
                                .local_ai_llama_cpp_enabled
                                .set_value(true, ctx));
                            report_if_error!(settings
                                .local_ai_llama_cpp_endpoint
                                .set_value(endpoint.clone(), ctx));
                        }
                        LocalBackendKind::HermesAgent => {
                            report_if_error!(settings
                                .local_ai_hermes_agent_enabled
                                .set_value(true, ctx));
                            report_if_error!(settings
                                .local_ai_hermes_agent_endpoint
                                .set_value(endpoint.clone(), ctx));
                        }
                    }
                });
                LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                    prefs.refresh_local_models(ctx);
                    prefs.refresh_local_backend_statuses(ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::CopyHermesAgentSetupCommand => {
                let api_key = AISettings::as_ref(ctx)
                    .local_ai_hermes_agent_api_key
                    .value()
                    .clone();
                ctx.clipboard()
                    .write(ClipboardContent::plain_text(hermes_agent_setup_command(
                        &api_key,
                    )));
            }
            AISettingsPageAction::CopyHermesAgentVerificationCommand => {
                let settings = AISettings::as_ref(ctx);
                let endpoint = settings.local_ai_hermes_agent_endpoint.value().clone();
                let api_key = settings.local_ai_hermes_agent_api_key.value().clone();
                ctx.clipboard()
                    .write(ClipboardContent::plain_text(hermes_agent_verify_command(
                        &endpoint, &api_key,
                    )));
            }
            AISettingsPageAction::RunSubscriptionCLISetup(provider_id) => {
                self.mark_operation_running(
                    AISettingsOperation::SubscriptionCLISetup(provider_id.clone()),
                    format!(
                        "Opening setup shell for {}...",
                        subscription_cli_display_name(provider_id)
                    ),
                    ctx,
                );
                show_subscription_cli_progress_toast(
                    ctx,
                    provider_id,
                    format!(
                        "Opening setup shell for {}...",
                        subscription_cli_display_name(provider_id)
                    ),
                );
                let result = launch_subscription_cli_setup(provider_id);
                match &result {
                    Ok(message) => self.mark_operation_succeeded(
                        AISettingsOperation::SubscriptionCLISetup(provider_id.clone()),
                        message.clone(),
                        ctx,
                    ),
                    Err(error) => self.mark_operation_failed(
                        AISettingsOperation::SubscriptionCLISetup(provider_id.clone()),
                        format!(
                            "{} setup failed: {error}",
                            subscription_cli_display_name(provider_id)
                        ),
                        ctx,
                    ),
                }
                show_subscription_cli_toast(ctx, provider_id, result);
                LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                    prefs.refresh_cli_subscription_models(ctx);
                });
                ctx.notify();
            }
            AISettingsPageAction::ValidateSubscriptionCLI(provider_id) => {
                self.mark_operation_running(
                    AISettingsOperation::SubscriptionCLIValidation(provider_id.clone()),
                    format!(
                        "Validating {}...",
                        subscription_cli_display_name(provider_id)
                    ),
                    ctx,
                );
                show_subscription_cli_progress_toast(
                    ctx,
                    provider_id,
                    format!(
                        "Validating {}...",
                        subscription_cli_display_name(provider_id)
                    ),
                );
                let provider_id = provider_id.clone();
                ctx.spawn(
                    async move { validate_subscription_cli(&provider_id).await },
                    |view, result, ctx| {
                        let (provider_id, result) = result;
                        match &result {
                            Ok(message) => view.mark_operation_succeeded(
                                AISettingsOperation::SubscriptionCLIValidation(provider_id.clone()),
                                message.clone(),
                                ctx,
                            ),
                            Err(error) => view.mark_operation_failed(
                                AISettingsOperation::SubscriptionCLIValidation(provider_id.clone()),
                                format!(
                                    "{} validation failed: {error}",
                                    subscription_cli_display_name(&provider_id)
                                ),
                                ctx,
                            ),
                        }
                        show_subscription_cli_toast(ctx, &provider_id, result);
                        LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                            prefs.refresh_cli_subscription_models(ctx);
                        });
                        ctx.notify();
                    },
                );
            }
            AISettingsPageAction::ToggleCloudAgentComputerUse => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings
                        .cloud_agent_computer_use_enabled
                        .toggle_and_save_value(ctx));
                });
                ctx.notify();
            }
            AISettingsPageAction::ToggleFileBasedMcp => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings.file_based_mcp_enabled.toggle_and_save_value(ctx));
                });
                ctx.notify();
            }
            AISettingsPageAction::ToggleIncludeAgentCommandsInHistory => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings
                        .include_agent_commands_in_history
                        .toggle_and_save_value(ctx));
                });
                ctx.notify();
            }
            #[cfg(feature = "local_fs")]
            AISettingsPageAction::SetConversationLayout(layout) => {
                crate::util::file::external_editor::EditorSettings::handle(ctx).update(
                    ctx,
                    |settings, ctx| {
                        report_if_error!(settings
                            .open_conversation_layout_preference
                            .set_value(*layout, ctx));
                    },
                );
                send_telemetry_from_ctx!(
                    TelemetryEvent::FeaturesPageAction {
                        action: "SetConversationLayout".to_string(),
                        value: format!("{layout:?}")
                    },
                    ctx
                );
                ctx.notify();
            }
            AISettingsPageAction::ToggleOrchestration => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings.orchestration_enabled.toggle_and_save_value(ctx));
                });
                ctx.notify();
            }
            AISettingsPageAction::ToggleShowConversationHistory => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings
                        .show_conversation_history
                        .toggle_and_save_value(ctx));
                });
                ctx.notify();
            }
            AISettingsPageAction::ToggleAgentAttribution => {
                // The updated value syncs to warp-server automatically via
                // `CloudPreferencesSyncer` as a `JsonPreference` GSO keyed
                // `Global_AgentAttributionEnabled`; no bespoke server call needed.
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings
                        .agent_attribution_enabled
                        .toggle_and_save_value(ctx));
                });
                ctx.notify();
            }
        }
    }
}

impl SettingsPageMeta for AISettingsPageView {
    fn section() -> SettingsSection {
        SettingsSection::AI
    }

    fn should_render(&self, _ctx: &AppContext) -> bool {
        FeatureFlag::AgentMode.is_enabled()
    }

    fn on_page_selected(&mut self, _: bool, ctx: &mut ViewContext<Self>) {
        AIRequestUsageModel::handle(ctx).update(ctx, |ai_request_usage_model, ctx| {
            ai_request_usage_model.refresh_request_usage_async(ctx)
        });
    }

    fn update_filter(&mut self, query: &str, ctx: &mut ViewContext<Self>) -> MatchData {
        self.page.update_filter(query, ctx)
    }

    fn scroll_to_widget(&mut self, widget_id: &'static str) {
        self.page.scroll_to_widget(widget_id)
    }

    fn clear_highlighted_widget(&mut self) {
        self.page.clear_highlighted_widget();
    }
}

impl From<ViewHandle<AISettingsPageView>> for SettingsPageViewHandle {
    fn from(view_handle: ViewHandle<AISettingsPageView>) -> Self {
        SettingsPageViewHandle::AI(view_handle)
    }
}

fn render_ai_setting_toggle<S: Setting>(
    label: impl Into<String>,
    action: AISettingsPageAction,
    is_setting_enabled: bool,
    is_setting_toggleable: bool,
    switch_state: SwitchStateHandle,
    tooltip_states: &RefCell<HashMap<String, MouseStateHandle>>,
    app: &AppContext,
) -> Box<dyn Element> {
    let appearance = Appearance::as_ref(app);
    build_toggle_element(
        render_body_item_label::<AISettingsPageAction>(
            label.into(),
            Some(styles::header_font_color(is_setting_toggleable, app)),
            None,
            LocalOnlyIconState::for_setting(
                S::storage_key(),
                S::sync_to_cloud(),
                &mut tooltip_states.borrow_mut(),
                app,
            ),
            ToggleState::Enabled,
            appearance,
        ),
        render_ai_feature_switch(
            switch_state,
            is_setting_enabled,
            is_setting_toggleable,
            action,
            app,
        ),
        appearance,
        None,
    )
}

fn render_ai_setting_label<S: Setting>(
    label: impl Into<String>,
    is_setting_toggleable: bool,
    tooltip_states: &RefCell<HashMap<String, MouseStateHandle>>,
    app: &AppContext,
) -> Box<dyn Element> {
    let appearance = Appearance::as_ref(app);
    Container::new(render_body_item_label::<AISettingsPageAction>(
        label.into(),
        Some(styles::header_font_color(is_setting_toggleable, app)),
        None,
        LocalOnlyIconState::for_setting(
            S::storage_key(),
            S::sync_to_cloud(),
            &mut tooltip_states.borrow_mut(),
            app,
        ),
        ToggleState::Enabled,
        appearance,
    ))
    .with_margin_bottom(HEADER_PADDING)
    .finish()
}

fn render_ai_setting_description(
    description: impl Into<Cow<'static, str>>,
    is_setting_toggleable: bool,
    app: &AppContext,
) -> Box<dyn Element> {
    let default_font_size = Appearance::as_ref(app).ui_font_size();
    render_ai_setting_description_with_font_size(
        description,
        default_font_size,
        is_setting_toggleable,
        app,
    )
}

fn render_ai_setting_description_with_font_size(
    description: impl Into<Cow<'static, str>>,
    font_size: f32,
    is_setting_toggleable: bool,
    app: &AppContext,
) -> Box<dyn Element> {
    let ui_builder = Appearance::as_ref(app).ui_builder();
    ui_builder
        .paragraph(description)
        .with_style(UiComponentStyles {
            font_size: Some(font_size),
            font_color: Some(styles::description_font_color(is_setting_toggleable, app).into()),
            margin: Some(
                Coords::default()
                    .top(styles::DESCRIPTION_NEGATIVE_MARGIN_OFFSET)
                    .bottom(styles::DESCRIPTION_MARGIN_BOTTOM)
                    .right(styles::TOGGLE_WIDTH_MARGIN),
            ),
            ..Default::default()
        })
        .build()
        .finish()
}

fn render_operation_feedback(
    feedback: &AISettingsOperationFeedback,
    appearance: &Appearance,
) -> Box<dyn Element> {
    let (icon, color) = match feedback.state {
        AISettingsOperationState::Running => {
            (Icon::Loading, appearance.theme().accent().into_solid())
        }
        AISettingsOperationState::Succeeded => (
            Icon::CheckCircleBroken,
            appearance.theme().terminal_colors().normal.green.into(),
        ),
        AISettingsOperationState::Failed => {
            (Icon::AlertCircle, appearance.theme().ui_error_color())
        }
    };

    Container::new(
        Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(8.)
            .with_child(
                ConstrainedBox::new(
                    icon.to_warpui_icon(warp_core::ui::theme::Fill::Solid(color))
                        .finish(),
                )
                .with_width(14.)
                .with_height(14.)
                .finish(),
            )
            .with_child(
                Text::new(
                    feedback.message.clone(),
                    appearance.ui_font_family(),
                    CONTENT_FONT_SIZE,
                )
                .with_color(color)
                .soft_wrap(true)
                .finish(),
            )
            .finish(),
    )
    .with_uniform_padding(8.)
    .with_background(appearance.theme().surface_1())
    .with_border(Border::all(1.).with_border_fill(appearance.theme().outline()))
    .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
    .finish()
}

fn render_toolbar_layout_editor(
    editor: &ViewHandle<AgentToolbarInlineEditor>,
    appearance: &Appearance,
) -> Box<dyn Element> {
    let label = Container::new(
        appearance
            .ui_builder()
            .span("Toolbar layout".to_string())
            .with_style(UiComponentStyles {
                font_size: Some(CONTENT_FONT_SIZE),
                ..Default::default()
            })
            .build()
            .finish(),
    )
    .with_margin_bottom(4.)
    .finish();
    let editor = Container::new(ChildView::new(editor).finish())
        .with_margin_bottom(16.)
        .finish();

    Flex::column().with_child(label).with_child(editor).finish()
}

fn render_ai_feature_switch(
    state_handle: SwitchStateHandle,
    is_setting_enabled: bool,
    is_setting_toggleable: bool,
    toggle_action: AISettingsPageAction,
    app: &AppContext,
) -> Box<dyn Element> {
    let appearance = Appearance::as_ref(app);
    let ui_builder = appearance.ui_builder();
    ui_builder
        .switch(state_handle)
        .check(is_setting_enabled)
        .with_disabled(!is_setting_toggleable)
        .with_disabled_styles(UiComponentStyles {
            background: Some(Fill::Solid(internal_colors::neutral_4(appearance.theme()))),
            foreground: Some(Fill::Solid(internal_colors::neutral_5(appearance.theme()))),
            ..Default::default()
        })
        .build()
        .on_click(move |ctx, _, _| {
            if !is_setting_toggleable {
                return;
            }
            ctx.dispatch_typed_action(toggle_action.clone());
        })
        .finish()
}

fn render_ai_list(
    header: &str,
    description: &str,
    input_list: Box<dyn Element>,
    view: &AISettingsPageView,
    ai_settings: &AISettings,
    app: &AppContext,
) -> Box<dyn Element> {
    let setting_header = render_ai_setting_label::<AgentModeCommandExecutionDenylist>(
        header.to_string(),
        ai_settings.is_any_ai_enabled(app),
        &view.local_only_icon_tooltip_states,
        app,
    );

    let description = render_ai_setting_description(
        description.to_string(),
        ai_settings.is_any_ai_enabled(app),
        app,
    );

    Flex::column()
        .with_child(setting_header)
        .with_child(Container::new(description).with_margin_bottom(-8.).finish())
        .with_child(input_list)
        .finish()
}

#[derive(Default)]
struct GlobalAIWidget {
    switch_state: SwitchStateHandle,
}

impl SettingsWidget for GlobalAIWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        "oz loom agent global ai a.i. active next command prompt code diffs suggestion suggested suggestions \
                agent mode natural language detection input hint api keys bring your own byo google anthropic openai"
    }

    fn render(
        &self,
        _view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ui_builder = appearance.ui_builder();
        let is_ai_disabled_due_to_remote_session_org_policy =
            AISettings::as_ref(app).is_ai_disabled_due_to_remote_session_org_policy(app);

        let is_anonymous = AuthStateProvider::as_ref(app)
            .get()
            .is_anonymous_or_logged_out();

        let mut row = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(
                Text::new_inline(
                    "Loom Agent",
                    appearance.ui_font_family(),
                    PRIMARY_HEADER_FONT_SIZE,
                )
                .with_style(Properties::default().weight(Weight::Bold))
                .with_color(appearance.theme().active_ui_text_color().into())
                .finish(),
            );

        if is_ai_disabled_due_to_remote_session_org_policy {
            row.add_child(
                ConstrainedBox::new(
                    Container::new(
                        Text::new("Your organization disallows AI when the active pane contains content from a remote session", appearance.ui_font_family(), 12.)
                            .with_color(appearance.theme().ui_warning_color())
                            .finish()
                    )
                    .with_padding_left(8.)
                    .with_padding_right(8.)
                    .finish()
                )
                .with_max_width(400.)
                .finish()
            );
        }

        // Local/BYOK AI does not require an account, so anonymous users still
        // need direct access to the global AI switch.
        if is_anonymous {
            row.add_child(
                Flex::row()
                    .with_cross_axis_alignment(CrossAxisAlignment::Center)
                    .with_child(
                        Container::new(
                            Text::new_inline(
                                "Sign in for hosted cloud AI, or use Local AI / API Keys below without an account.",
                                appearance.ui_font_family(),
                                14.,
                            )
                            .with_color(
                                appearance
                                    .theme()
                                    .sub_text_color(appearance.theme().surface_2())
                                    .into_solid(),
                            )
                            .finish(),
                        )
                        .with_margin_right(16.)
                        .finish(),
                    )
                    .with_child(
                        Container::new(
                            ui_builder
                                .switch(self.switch_state.clone())
                                .check(AISettings::as_ref(app).is_any_ai_enabled(app))
                                .build()
                                .on_click(move |ctx, _, _| {
                                    ctx.dispatch_typed_action(AISettingsPageAction::ToggleGlobalAI);
                                })
                                .finish(),
                        )
                        .with_padding_right(TOGGLE_BUTTON_RIGHT_PADDING)
                        .finish(),
                    )
                    .finish(),
            );
        } else {
            row.add_child(
                Container::new(
                    ui_builder
                        .switch(self.switch_state.clone())
                        .check(AISettings::as_ref(app).is_any_ai_enabled(app))
                        .build()
                        .on_click(move |ctx, _, _| {
                            ctx.dispatch_typed_action(AISettingsPageAction::ToggleGlobalAI);
                        })
                        .finish(),
                )
                .with_padding_right(TOGGLE_BUTTON_RIGHT_PADDING)
                .finish(),
            );
        }

        Container::new(row.finish())
            .with_padding_bottom(15.)
            .finish()
    }
}

#[derive(Default)]
struct UsageWidget {
    requests_highlight_index: HighlightedHyperlink,
}

impl UsageWidget {
    fn render_request_usage_count(
        &self,
        used: usize,
        limit: usize,
        is_unlimited: bool,
        workspace_is_delinquent_due_to_payment_issue: bool,
        appearance: &Appearance,
    ) -> Box<dyn warpui::Element> {
        let mut row = Flex::row();
        if used >= limit || workspace_is_delinquent_due_to_payment_issue {
            row.add_child(
                ConstrainedBox::new(
                    Icon::AlertTriangle
                        .to_warpui_icon(appearance.theme().ui_error_color().into())
                        .finish(),
                )
                .with_height(16.)
                .with_width(16.)
                .finish(),
            )
        }

        let request_count_label = if workspace_is_delinquent_due_to_payment_issue {
            "Restricted due to billing issue".to_string()
        } else if is_unlimited {
            "Unlimited".to_string()
        } else {
            format!("{used}/{limit}")
        };

        row.add_child(
            appearance
                .ui_builder()
                .paragraph(request_count_label)
                .with_style(UiComponentStyles {
                    font_color: {
                        if used >= limit {
                            Some(appearance.theme().ui_error_color())
                        } else {
                            Some(blended_colors::text_sub(
                                appearance.theme(),
                                appearance.theme().surface_1(),
                            ))
                        }
                    },
                    font_size: Some(16.),
                    margin: Some(Coords {
                        top: 0.,
                        bottom: 0.,
                        left: 8.,
                        right: 0.,
                    }),
                    ..Default::default()
                })
                .build()
                .finish(),
        );

        row.finish()
    }

    /// Renders a row of what is being limited, along with the current used/limit.
    #[allow(clippy::too_many_arguments)]
    fn render_ai_usage_limit_row(
        &self,
        header: impl Into<Cow<'static, str>>,
        description: impl Into<Cow<'static, str>>,
        used: usize,
        limit: usize,
        is_unlimited: bool,
        workspace_is_delinquent_due_to_payment_issue: bool,
        appearance: &Appearance,
    ) -> Box<dyn warpui::Element> {
        let request_usage_details = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::End)
            .with_child(self.render_request_usage_count(
                used,
                limit,
                is_unlimited,
                workspace_is_delinquent_due_to_payment_issue,
                appearance,
            ));

        let request_usage_description = FormattedTextElement::from_str(
            description,
            appearance.ui_font_family(),
            appearance.ui_font_size(),
        )
        .with_color(blended_colors::text_sub(
            appearance.theme(),
            appearance.theme().surface_1(),
        ));

        Flex::row()
            .with_child(
                Shrinkable::new(
                    2.,
                    Container::new(
                        Flex::column()
                            .with_child(
                                appearance
                                    .ui_builder()
                                    .paragraph(header)
                                    .with_style(UiComponentStyles {
                                        font_color: Some(blended_colors::text_main(
                                            appearance.theme(),
                                            appearance.theme().surface_1(),
                                        )),
                                        margin: Some(Coords {
                                            top: 0.,
                                            bottom: 4.,
                                            left: 0.,
                                            right: 0.,
                                        }),
                                        ..Default::default()
                                    })
                                    .build()
                                    .finish(),
                            )
                            .with_child(request_usage_description.finish())
                            .finish(),
                    )
                    .with_margin_bottom(16.)
                    .finish(),
                )
                .finish(),
            )
            .with_child(
                Shrinkable::new(
                    1.,
                    Container::new(request_usage_details.finish())
                        .with_margin_bottom(16.)
                        .finish(),
                )
                .finish(),
            )
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
            .with_main_axis_size(MainAxisSize::Max)
            .finish()
    }
}

impl SettingsWidget for UsageWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        "a.i. ai usage limit plan"
    }

    fn render(
        &self,
        _view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ai_request_usage_model = AIRequestUsageModel::as_ref(app);
        let next_refresh_time = ai_request_usage_model.next_refresh_time();
        let formatted_next_refresh_time = next_refresh_time.format("%b %d").to_string();
        let workspace_is_delinquent_due_to_payment_issue = UserWorkspaces::as_ref(app)
            .current_team()
            .map(|team| team.billing_metadata.is_delinquent_due_to_payment_issue())
            .unwrap_or_default();

        let usage_header = Container::new(
            Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_child(
                    build_sub_header(
                        appearance,
                        "Usage",
                        Some(styles::header_font_color(true, app)),
                    )
                    .finish(),
                )
                .with_child(
                    appearance
                        .ui_builder()
                        .paragraph(format!("Resets {formatted_next_refresh_time}"))
                        .with_style(UiComponentStyles {
                            font_color: Some(blended_colors::text_sub(
                                appearance.theme(),
                                appearance.theme().surface_1(),
                            )),
                            ..Default::default()
                        })
                        .build()
                        .finish(),
                )
                .finish(),
        )
        .with_padding_bottom(HEADER_PADDING)
        .finish();

        let request_limit_description = format!(
            "This is the {} limit of hosted AI credits for your account.",
            ai_request_usage_model.refresh_duration_to_string()
        );

        let request_usage_row = self.render_ai_usage_limit_row(
            "Hosted credits",
            request_limit_description,
            ai_request_usage_model.requests_used(),
            ai_request_usage_model.request_limit(),
            ai_request_usage_model.is_unlimited(),
            workspace_is_delinquent_due_to_payment_issue,
            appearance,
        );

        let auth_state = AuthStateProvider::as_ref(app).get();
        let upgrade_cta_text_fragments = if let Some(team) =
            UserWorkspaces::as_ref(app).current_team()
        {
            let current_user_email = auth_state.user_email().unwrap_or_default();
            let has_admin_permissions = team.has_admin_permissions(&current_user_email);
            if team.billing_metadata.can_upgrade_to_higher_tier_plan() {
                if hosted_account_support_enabled() {
                    let upgrade_url = UserWorkspaces::upgrade_link_for_team(team.uid);
                    if has_admin_permissions {
                        vec![
                            FormattedTextFragment::hyperlink("Upgrade", upgrade_url),
                            FormattedTextFragment::plain_text(" to get more hosted AI usage."),
                        ]
                    } else {
                        vec![
                            FormattedTextFragment::hyperlink("Compare plans", upgrade_url),
                            FormattedTextFragment::plain_text(" for more hosted AI usage."),
                        ]
                    }
                } else {
                    vec![FormattedTextFragment::plain_text(
                            "Loom-hosted plan upgrades are not available in this build. Use local providers or BYOK settings instead."
                                .to_string(),
                        )]
                }
            } else {
                vec![
                    FormattedTextFragment::hyperlink(
                        "Contact support",
                        "mailto:support@rustcor.dev",
                    ),
                    FormattedTextFragment::plain_text(" for more hosted AI usage."),
                ]
            }
        } else if hosted_account_support_enabled() {
            let user_id = auth_state.user_id().unwrap_or_default();
            let upgrade_url = UserWorkspaces::upgrade_link(user_id);
            vec![
                FormattedTextFragment::hyperlink("Upgrade", upgrade_url),
                FormattedTextFragment::plain_text(" to get more hosted AI usage."),
            ]
        } else {
            vec![FormattedTextFragment::plain_text(
                        "Loom-hosted plan upgrades are not available in this build. Use local providers or BYOK settings instead."
                            .to_string(),
                    )]
        };

        let mut upgrade_cta = FormattedTextElement::new(
            FormattedText::new([FormattedTextLine::Line(upgrade_cta_text_fragments)]),
            appearance.ui_font_size(),
            appearance.ui_font_family(),
            appearance.ui_font_family(),
            blended_colors::text_sub(appearance.theme(), appearance.theme().surface_1()),
            self.requests_highlight_index.clone(),
        )
        .with_hyperlink_font_color(appearance.theme().accent().into_solid());

        if AuthStateProvider::as_ref(app)
            .get()
            .is_anonymous_or_logged_out()
        {
            upgrade_cta = upgrade_cta.register_default_click_handlers(|_, ctx, _| {
                ctx.dispatch_typed_action(AISettingsPageAction::AttemptLoginGatedUpgrade);
            });
        } else {
            upgrade_cta = upgrade_cta.register_default_click_handlers(|url, ctx, _| {
                ctx.dispatch_typed_action(AISettingsPageAction::HyperlinkClick(url));
            })
        }

        Flex::column()
            .with_children([
                render_separator(appearance),
                usage_header,
                request_usage_row,
                Container::new(upgrade_cta.finish())
                    .with_margin_bottom(16.)
                    .finish(),
            ])
            .finish()
    }
}

#[derive(Default)]
struct ActiveAIWidget {
    active_ai_toggle: SwitchStateHandle,
    intelligent_autosuggestions_toggle: SwitchStateHandle,
    prompt_suggestions_toggle: SwitchStateHandle,
    code_suggestions_toggle: SwitchStateHandle,
    natural_language_autosuggestions_toggle: SwitchStateHandle,
    shared_block_title_generation_toggle: SwitchStateHandle,
    git_operations_autogen_toggle: SwitchStateHandle,
}

impl ActiveAIWidget {
    fn is_next_command_toggleable(&self, app: &AppContext) -> bool {
        UserWorkspaces::as_ref(app).is_next_command_enabled()
            && AISettings::as_ref(app)
                .intelligent_autosuggestions_enabled_internal
                .is_supported_on_current_platform()
    }

    fn is_prompt_suggestions_toggleable(&self, app: &AppContext) -> bool {
        UserWorkspaces::as_ref(app).is_prompt_suggestions_toggleable()
            && AISettings::as_ref(app)
                .prompt_suggestions_enabled_internal
                .is_supported_on_current_platform()
    }

    fn is_suggested_code_banners_toggleable(&self, app: &AppContext) -> bool {
        (self.is_prompt_suggestions_toggleable(app)
            || UserWorkspaces::as_ref(app).is_code_suggestions_toggleable())
            && AISettings::as_ref(app)
                .code_suggestions_enabled_internal
                .is_supported_on_current_platform()
    }

    fn is_natural_language_autosuggestions_toggleable(&self, app: &AppContext) -> bool {
        FeatureFlag::PredictAMQueries.is_enabled()
            && AISettings::as_ref(app)
                .natural_language_autosuggestions_enabled_internal
                .is_supported_on_current_platform()
    }

    // TODO: Check if the user's enterprise billing policy allows toggling this feature.
    fn is_shared_block_title_generation_toggleable(&self, app: &AppContext) -> bool {
        FeatureFlag::SharedBlockTitleGeneration.is_enabled()
            && AISettings::as_ref(app)
                .shared_block_title_generation_enabled_internal
                .is_supported_on_current_platform()
            && (!UserWorkspaces::as_ref(app)
                .current_team()
                .is_some_and(|team| {
                    team.billing_metadata.customer_type == CustomerType::Enterprise
                })
                // Override the enterprise check for dogfood builds, as our dogfood team
                // is an enterprise team.
                || ChannelState::channel().is_dogfood())
    }

    fn is_git_operations_autogen_toggleable(&self, app: &AppContext) -> bool {
        FeatureFlag::GitOperationsInCodeReview.is_enabled()
            && AISettings::as_ref(app)
                .git_operations_autogen_enabled_internal
                .is_supported_on_current_platform()
            && UserWorkspaces::as_ref(app).ai_allowed_for_current_team()
    }

    fn render_next_command_section(
        &self,
        view: &AISettingsPageView,
        app: &warpui::AppContext,
    ) -> Box<dyn warpui::Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_toggleable = ai_settings.is_active_ai_enabled(app);

        Flex::column()
            .with_child(
                render_ai_setting_toggle::<IntelligentAutosuggestionsEnabled>(
                    "Next Command",
                    AISettingsPageAction::ToggleIntelligentAutosuggestions,
                    *ai_settings.intelligent_autosuggestions_enabled_internal,
                    is_toggleable,
                    self.intelligent_autosuggestions_toggle.clone(),
                    &view.local_only_icon_tooltip_states,
                    app,
                ),
            )
            .with_child(render_ai_setting_description(
                NEXT_COMMAND_DESCRIPTION,
                is_toggleable,
                app,
            ))
            .finish()
    }

    fn render_prompt_suggestions_section(
        &self,
        view: &AISettingsPageView,
        app: &warpui::AppContext,
    ) -> Box<dyn warpui::Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_toggleable = ai_settings.is_active_ai_enabled(app);
        Flex::column()
            .with_child(
                render_ai_setting_toggle::<AgentModeQuerySuggestionsEnabled>(
                    "Prompt Suggestions",
                    AISettingsPageAction::TogglePromptSuggestions,
                    *ai_settings.prompt_suggestions_enabled_internal,
                    is_toggleable,
                    self.prompt_suggestions_toggle.clone(),
                    &view.local_only_icon_tooltip_states,
                    app,
                ),
            )
            .with_child(render_ai_setting_description(
                PROMPT_SUGGESTIONS_DESCRIPTION,
                is_toggleable,
                app,
            ))
            .finish()
    }

    fn render_suggested_code_banners_section(
        &self,
        view: &AISettingsPageView,
        app: &warpui::AppContext,
    ) -> Box<dyn warpui::Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_toggleable = ai_settings.is_active_ai_enabled(app);
        Flex::column()
            .with_child(
                render_ai_setting_toggle::<AgentModeQuerySuggestionsEnabled>(
                    "Suggested Code Banners",
                    AISettingsPageAction::ToggleCodeSuggestions,
                    *ai_settings.code_suggestions_enabled_internal,
                    is_toggleable,
                    self.code_suggestions_toggle.clone(),
                    &view.local_only_icon_tooltip_states,
                    app,
                ),
            )
            .with_child(render_ai_setting_description(
                SUGGESTED_CODE_BANNERS_DESCRIPTION,
                is_toggleable,
                app,
            ))
            .finish()
    }

    fn render_natural_language_autosuggestions_section(
        &self,
        view: &AISettingsPageView,
        app: &warpui::AppContext,
    ) -> Box<dyn warpui::Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_toggleable = ai_settings.is_active_ai_enabled(app);
        Flex::column()
            .with_child(render_ai_setting_toggle::<
                NaturalLanguageAutosuggestionsEnabled,
            >(
                "Natural Language Autosuggestions",
                AISettingsPageAction::ToggleNaturalLanguageAutosuggestions,
                *ai_settings.natural_language_autosuggestions_enabled_internal,
                is_toggleable,
                self.natural_language_autosuggestions_toggle.clone(),
                &view.local_only_icon_tooltip_states,
                app,
            ))
            .with_child(render_ai_setting_description(
                NATURAL_LANGUAGE_AUTOSUGGESTIONS,
                is_toggleable,
                app,
            ))
            .finish()
    }

    fn render_shared_block_title_generation_section(
        &self,
        view: &AISettingsPageView,
        app: &warpui::AppContext,
    ) -> Box<dyn warpui::Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_toggleable = ai_settings.is_active_ai_enabled(app);
        Flex::column()
            .with_child(
                render_ai_setting_toggle::<SharedBlockTitleGenerationEnabled>(
                    "Shared Block Title Generation",
                    AISettingsPageAction::ToggleSharedTitleGeneration,
                    *ai_settings.shared_block_title_generation_enabled_internal,
                    is_toggleable,
                    self.shared_block_title_generation_toggle.clone(),
                    &view.local_only_icon_tooltip_states,
                    app,
                ),
            )
            .with_child(render_ai_setting_description(
                SHARED_BLOCK_TITLE_GENERATION_DESCRIPTION,
                is_toggleable,
                app,
            ))
            .finish()
    }

    fn render_git_operations_autogen_section(
        &self,
        view: &AISettingsPageView,
        app: &warpui::AppContext,
    ) -> Box<dyn warpui::Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_toggleable = ai_settings.is_active_ai_enabled(app);
        Flex::column()
            .with_child(render_ai_setting_toggle::<GitOperationsAutogenEnabled>(
                "Commit & Pull Request Generation",
                AISettingsPageAction::ToggleGitOperationsAutogen,
                *ai_settings.git_operations_autogen_enabled_internal,
                is_toggleable,
                self.git_operations_autogen_toggle.clone(),
                &view.local_only_icon_tooltip_states,
                app,
            ))
            .with_child(render_ai_setting_description(
                GIT_OPERATIONS_AUTOGEN_DESCRIPTION,
                is_toggleable,
                app,
            ))
            .finish()
    }
}

impl SettingsWidget for ActiveAIWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        "active ai a.i. next command prompt suggestions code diffs suggested banners passive unit tests commit pull request pr git code review autogen generate"
    }

    fn should_render(&self, app: &AppContext) -> bool {
        self.is_next_command_toggleable(app)
            || self.is_prompt_suggestions_toggleable(app)
            || self.is_suggested_code_banners_toggleable(app)
            || self.is_natural_language_autosuggestions_toggleable(app)
            || self.is_shared_block_title_generation_toggleable(app)
            || self.is_git_operations_autogen_toggleable(app)
    }

    fn render(
        &self,
        view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_any_ai_enabled = ai_settings.is_any_ai_enabled(app);
        let mut column = Flex::column()
            .with_child(render_separator(appearance))
            .with_child(
                Container::new(
                    Flex::row()
                        .with_main_axis_size(MainAxisSize::Max)
                        .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                        .with_child(
                            build_sub_header(
                                appearance,
                                "Active AI",
                                Some(styles::header_font_color(is_any_ai_enabled, app)),
                            )
                            .finish(),
                        )
                        .with_child(
                            Container::new(render_ai_feature_switch(
                                self.active_ai_toggle.clone(),
                                *ai_settings.is_active_ai_enabled_internal,
                                is_any_ai_enabled,
                                AISettingsPageAction::ToggleActiveAI,
                                app,
                            ))
                            .with_padding_right(TOGGLE_BUTTON_RIGHT_PADDING)
                            .finish(),
                        )
                        .finish(),
                )
                .with_padding_bottom(HEADER_PADDING)
                .finish(),
            );

        if self.is_next_command_toggleable(app) {
            column.add_child(self.render_next_command_section(view, app));
        }

        if self.is_prompt_suggestions_toggleable(app) {
            column.add_child(self.render_prompt_suggestions_section(view, app));
        }

        if self.is_suggested_code_banners_toggleable(app) {
            column.add_child(self.render_suggested_code_banners_section(view, app));
        }

        if self.is_natural_language_autosuggestions_toggleable(app) {
            column.add_child(self.render_natural_language_autosuggestions_section(view, app));
        }

        if self.is_shared_block_title_generation_toggleable(app) {
            column.add_child(self.render_shared_block_title_generation_section(view, app));
        }

        if self.is_git_operations_autogen_toggleable(app) {
            column.add_child(self.render_git_operations_autogen_section(view, app));
        }

        column.finish()
    }
}

#[derive(Default)]
struct AgentsWidget {
    codebase_context_toggle: SwitchStateHandle,
    codebase_context_link_index: HighlightedHyperlink,
    show_in_prompt_checkbox: MouseStateHandle,
}

impl SettingsWidget for AgentsWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        if MCPServersWidget::should_show_mcp() {
            "ai a.i. agent autonomy profiles allowlist denylist autoexecute permissions models llms planning mcp server"
        } else {
            "ai a.i. agent autonomy profiles allowlist denylist autoexecute permissions models llms planning"
        }
    }

    fn render(
        &self,
        view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_any_ai_enabled = ai_settings.is_any_ai_enabled(app);

        let mut column = Flex::column();

        if FeatureFlag::ProfilesDesignRevamp.is_enabled() {
            column.add_child(
                Container::new(self.render_profiles_section(view, ai_settings, appearance, app))
                    .with_margin_bottom(8.)
                    .finish(),
            );
        } else {
            // Legacy layout: show Agents header + Models + Permissions
            let mut agents_header = Flex::column();
            agents_header.add_child(
                build_sub_header(
                    appearance,
                    "Agents",
                    Some(styles::header_font_color(is_any_ai_enabled, app)),
                )
                .with_padding_bottom(HEADER_PADDING)
                .finish(),
            );
            agents_header.add_child(render_ai_setting_description(
                "Set the boundaries for how your Agent operates. Choose what it can access, how much autonomy it has, and when it must ask for your approval. You can also fine-tune behavior around natural language input, codebase awareness, and more.",
                ai_settings.is_any_ai_enabled(app),
                app,
            ));
            let agents_header = agents_header.finish();
            column.add_children([
                render_separator(appearance),
                Container::new(agents_header)
                    .with_margin_bottom(8.)
                    .finish(),
            ]);
            column.add_children([
                Container::new(self.render_models_section(view, ai_settings, appearance, app))
                    .with_margin_bottom(8.)
                    .finish(),
                Container::new(self.render_permissions_section(view, ai_settings, appearance, app))
                    .with_margin_bottom(8.)
                    .finish(),
            ]);
        };

        column.finish()
    }
}

impl AgentsWidget {
    fn render_profiles_section(
        &self,
        view: &AISettingsPageView,
        ai_settings: &AISettings,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let is_any_ai_enabled = ai_settings.is_any_ai_enabled(app);

        let header_and_description = Flex::column()
            .with_child(
                build_sub_header(
                    appearance,
                    "Profiles",
                    Some(styles::header_font_color(is_any_ai_enabled, app)),
                )
                .finish(),
            )
            .with_child(
                Container::new(
                    render_ai_setting_description(
                        "Profiles let you define how your Agent operates — from the actions it can take and when it needs approval, to the models it uses for tasks like coding and planning. You can also scope them to individual projects.",
                        is_any_ai_enabled,
                        app,
                    )
                )
                .with_margin_top(12.)
                .finish()
            )
            .finish();

        let mut profiles_row = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_cross_axis_alignment(CrossAxisAlignment::Start)
            .with_child(Shrinkable::new(1., header_and_description).finish());

        if FeatureFlag::MultiProfile.is_enabled() {
            profiles_row.add_child(
                Container::new(view.add_profile_button.as_ref(app).render(app))
                    .with_margin_left(16.)
                    .finish(),
            );
        }

        let profiles_header = Container::new(profiles_row.finish())
            .with_margin_bottom(12.0)
            .finish();

        let mut profile_elements = vec![profiles_header];

        for profile_view in &view.profile_views {
            profile_elements.push(
                Container::new(ChildView::new(profile_view).finish())
                    .with_margin_bottom(8.)
                    .finish(),
            );
        }

        Flex::column().with_children(profile_elements).finish()
    }

    fn render_models_section(
        &self,
        view: &AISettingsPageView,
        ai_settings: &AISettings,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let is_any_ai_enabled = ai_settings.is_any_ai_enabled(app);
        let model_subheader = Container::new(render_custom_size_header(
            appearance,
            "Models",
            14.0,
            Some(styles::header_font_color(is_any_ai_enabled, app)),
        ))
        .with_margin_bottom(8.0)
        .finish();

        let base_model_setting =
            Container::new(self.render_base_model_setting(view, ai_settings, appearance, app))
                .with_margin_bottom(8.0)
                .finish();

        Flex::column()
            .with_children([model_subheader, base_model_setting])
            .finish()
    }

    fn render_permissions_section(
        &self,
        view: &AISettingsPageView,
        ai_settings: &AISettings,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let is_any_ai_enabled = ai_settings.is_any_ai_enabled(app);
        let permissions_subheader = Container::new(render_custom_size_header(
            appearance,
            "Permissions",
            14.0,
            Some(styles::header_font_color(is_any_ai_enabled, app)),
        ))
        .with_margin_bottom(4.0)
        .finish();

        let code_diff_setting =
            BlocklistAIPermissions::as_ref(app).get_apply_code_diffs_setting(app, None);
        let code_diffs = self.render_execution_profile_dropdown(
            "Apply code diffs",
            Icon::Code2,
            code_diff_setting.description(),
            &view.apply_code_diffs_dropdown_menu,
            ai_settings,
            appearance,
            app,
        );

        let read_files_setting =
            BlocklistAIPermissions::as_ref(app).get_read_files_setting(app, None);
        let mut read_files_flex = Flex::column().with_main_axis_size(MainAxisSize::Min);
        read_files_flex.add_child(self.render_execution_profile_dropdown(
            "Read files",
            Icon::Notebook,
            read_files_setting.description(),
            &view.read_files_dropdown_menu,
            ai_settings,
            appearance,
            app,
        ));

        if read_files_setting == ActionPermission::AlwaysAsk {
            let directory_allowlist =
                BlocklistAIPermissions::as_ref(app).get_read_files_allowlist(app, None);
            read_files_flex.add_child(
                Container::new(Self::render_directory_allowlist(
                    directory_allowlist,
                    view,
                    ai_settings,
                    appearance,
                    app,
                ))
                .with_margin_bottom(HEADER_PADDING)
                .finish(),
            );
        }
        let read_files = read_files_flex.finish();

        let execute_commands_setting =
            BlocklistAIPermissions::as_ref(app).get_execute_commands_setting(app, None);
        let mut execute_commands_flex = Flex::column().with_main_axis_size(MainAxisSize::Min);
        execute_commands_flex.add_child(self.render_execution_profile_dropdown(
            "Execute commands",
            Icon::Terminal,
            execute_commands_setting.description(),
            &view.execute_commands_dropdown_menu,
            ai_settings,
            appearance,
            app,
        ));

        if execute_commands_setting == ActionPermission::AlwaysAsk
            || execute_commands_setting == ActionPermission::AgentDecides
        {
            let command_allowlist =
                BlocklistAIPermissions::as_ref(app).get_execute_commands_allowlist(app, None);
            execute_commands_flex.add_child(
                Container::new(Self::render_command_allowlist(
                    command_allowlist,
                    view,
                    ai_settings,
                    appearance,
                    app,
                ))
                .with_margin_bottom(8.)
                .finish(),
            );
        }

        if execute_commands_setting != ActionPermission::AlwaysAsk {
            let command_denylist = Container::new(Self::render_command_denylist(
                BlocklistAIPermissions::as_ref(app).get_execute_commands_denylist(app, None),
                view,
                ai_settings,
                appearance,
                app,
            ))
            .with_margin_bottom(8.)
            .finish();
            execute_commands_flex.add_child(command_denylist);
        }
        let execute_commands = execute_commands_flex.finish();

        let mut widget_children = vec![permissions_subheader];

        if UserWorkspaces::as_ref(app)
            .ai_autonomy_settings()
            .has_any_overrides()
        {
            widget_children.push(
                Container::new(render_settings_info_banner(
                    "Some of your permissions are managed by your workspace.",
                    None,
                    appearance,
                ))
                .with_margin_bottom(12.0)
                .finish(),
            );
        }

        widget_children.extend([code_diffs, read_files, execute_commands]);

        let write_to_pty_setting =
            BlocklistAIPermissions::as_ref(app).get_write_to_pty_setting(app, None);
        let write_to_pty = self.render_execution_profile_dropdown(
            "Interact with running commands",
            Icon::Workflow,
            write_to_pty_setting.description(),
            &view.write_to_pty_autonomy_dropdown_menu,
            ai_settings,
            appearance,
            app,
        );
        widget_children.push(write_to_pty);

        if MCPServersWidget::should_show_mcp() {
            let mcp_permissions = self.render_mcp_permissions(view, ai_settings, appearance, app);
            widget_children.push(mcp_permissions);
        }

        if !FeatureFlag::FullSourceCodeEmbedding.is_enabled() {
            let codebase_context = Self::render_codebase_context_outline_generation_setting(
                self.codebase_context_toggle.clone(),
                self.codebase_context_link_index.clone(),
                view,
                ai_settings,
                appearance,
                app,
            );
            widget_children.push(codebase_context);
        }

        Flex::column().with_children(widget_children).finish()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_execution_profile_dropdown(
        &self,
        header_text: &str,
        header_icon: Icon,
        permission_description: &'static str,
        dropdown_menu: &ViewHandle<Dropdown<AISettingsPageAction>>,
        ai_settings: &AISettings,
        appearance: &Appearance,
        app: &warpui::AppContext,
    ) -> Box<dyn Element> {
        let header = Container::new(render_body_item_label_with_icon::<AISettingsPageAction>(
            header_text.into(),
            header_icon,
            Some(styles::header_font_color(
                ai_settings.is_any_ai_enabled(app),
                app,
            )),
            None,
            LocalOnlyIconState::Hidden,
            ToggleState::Enabled,
            appearance,
        ))
        .finish();

        let description_color = appearance.theme().disabled_ui_text_color();
        let alert_icon = Container::new(
            ConstrainedBox::new(
                Icon::AlertCircle
                    .to_warpui_icon(
                        appearance
                            .theme()
                            .sub_text_color(appearance.theme().surface_2()),
                    )
                    .finish(),
            )
            .with_width(14.)
            .with_height(14.)
            .finish(),
        )
        .with_margin_right(4.)
        .finish();
        let text = Text::new(
            permission_description,
            appearance.ui_font_family(),
            appearance.ui_font_size(),
        )
        .with_color(description_color.into())
        .finish();
        let description = Flex::row()
            .with_children([alert_icon, Shrinkable::new(1.0, text).finish()])
            .finish();

        Container::new(
            Flex::column()
                .with_child(header)
                .with_child(ChildView::new(dropdown_menu).finish())
                .with_child(description)
                .finish(),
        )
        .with_margin_bottom(12.)
        .finish()
    }

    fn render_command_denylist(
        command_denylist: Vec<AgentModeCommandExecutionPredicate>,
        view: &AISettingsPageView,
        ai_settings: &AISettings,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let list = render_input_list(
            None,
            command_denylist
                .into_iter()
                .zip(view.command_denylist_mouse_state_handles.clone())
                .rev()
                .map(|(cmd, mouse_state_handle)| InputListItem {
                    item: cmd.to_string(),
                    mouse_state_handle,
                    on_remove_action: AISettingsPageAction::RemoveFromProfileCommandDenylist(cmd),
                }),
            Some(&view.command_denylist_editor),
            !ai_settings.is_command_denylist_editable(app),
            appearance,
        );
        render_ai_list(
            "Command denylist",
            "Regular expressions to match commands that the Loom Agent should always ask permission to execute.",
            list,
            view,
            ai_settings,
            app,
        )
    }

    fn render_command_allowlist(
        command_allowlist: Vec<AgentModeCommandExecutionPredicate>,
        view: &AISettingsPageView,
        ai_settings: &AISettings,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let list = render_input_list(
            None,
            command_allowlist
                .into_iter()
                .zip(view.command_allowlist_mouse_state_handles.clone())
                .rev()
                .map(|(cmd, mouse_state_handle)| InputListItem {
                    item: cmd.to_string(),
                    mouse_state_handle,
                    on_remove_action: AISettingsPageAction::RemoveFromProfileCommandAllowlist(cmd),
                }),
            Some(&view.command_allowlist_editor),
            !ai_settings.is_command_allowlist_editable(app),
            appearance,
        );

        render_ai_list(
            "Command allowlist",
            "Regular expressions to match commands that can be automatically executed by the Loom Agent.",
            list,
            view,
            ai_settings,
            app,
        )
    }

    fn render_directory_allowlist(
        directory_allowlist: Vec<PathBuf>,
        view: &AISettingsPageView,
        ai_settings: &AISettings,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let list = render_input_list(
            None,
            directory_allowlist
                .clone()
                .into_iter()
                .zip(view.directory_allowlist_mouse_state_handles.clone())
                .rev()
                .map(|(path, mouse_state_handle)| InputListItem {
                    item: path.display().to_string(),
                    mouse_state_handle,
                    on_remove_action: AISettingsPageAction::RemoveFromProfileDirectoryAllowlist(
                        path,
                    ),
                }),
            Some(&view.directory_allowlist_editor),
            !ai_settings.is_directory_allowlist_editable(app),
            appearance,
        );

        render_ai_list(
            "Directory allowlist",
            "Give the agent file access to certain directories.",
            list,
            view,
            ai_settings,
            app,
        )
    }

    fn render_base_model_setting(
        &self,
        view: &AISettingsPageView,
        ai_settings: &AISettings,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let show_in_prompt_checkbox = {
            let is_checked = *SessionSettings::as_ref(app).show_model_selectors_in_prompt;

            let mut checkbox = appearance
                .ui_builder()
                .checkbox(self.show_in_prompt_checkbox.clone(), None)
                .check(is_checked);

            if !ai_settings.is_any_ai_enabled(app) {
                checkbox = checkbox.disabled();
            }

            Container::new(
                Flex::row()
                    .with_cross_axis_alignment(CrossAxisAlignment::Center)
                    .with_children([
                        checkbox
                            .build()
                            .on_click(move |ctx, _, _| {
                                ctx.dispatch_typed_action(
                                    AISettingsPageAction::ToggleShowBaseModelPickerInPrompt,
                                );
                            })
                            .finish(),
                        appearance
                            .ui_builder()
                            .span("Show model picker in prompt".to_string())
                            .with_style(UiComponentStyles {
                                font_color: Some(
                                    theme.sub_text_color(theme.surface_2()).into_solid(),
                                ),
                                font_size: Some(12.0),
                                ..Default::default()
                            })
                            .build()
                            .finish(),
                    ])
                    .finish(),
            )
            .with_margin_top(-6.0)
            .with_margin_left(-4.0)
            .finish()
        };

        render_dropdown_item(
            appearance,
            "Base model",
            Some(
                "This model serves as the primary engine behind the Loom Agent. It powers most interactions and invokes other models for tasks like planning or code generation when necessary. Loom may automatically switch to alternate models based on model availability or for auxiliary tasks such as conversation summarization.",
            ),
            Some(show_in_prompt_checkbox),
            LocalOnlyIconState::Hidden,
            (!ai_settings.is_any_ai_enabled(app))
                .then(|| appearance.theme().disabled_ui_text_color()),
            &view.base_model_dropdown,
        )
    }

    fn render_codebase_context_outline_generation_setting(
        codebase_context_toggle: SwitchStateHandle,
        codebase_context_link_index: HighlightedHyperlink,
        view: &AISettingsPageView,
        ai_settings: &AISettings,
        appearance: &Appearance,
        app: &warpui::AppContext,
    ) -> Box<dyn Element> {
        let code_settings = CodeSettings::as_ref(app);
        let toggle = render_ai_setting_toggle::<CodebaseContextEnabled>(
            "Codebase Context",
            AISettingsPageAction::ToggleCodebaseContext,
            *code_settings.codebase_context_enabled,
            ai_settings.is_any_ai_enabled(app),
            codebase_context_toggle,
            &view.local_only_icon_tooltip_states,
            app,
        );

        let codebase_context_description = vec![
            FormattedTextFragment::plain_text(
                "Allow the Loom Agent to generate an outline of your codebase that can be used for context. No code is ever stored on our servers. ",
            ),
            FormattedTextFragment::hyperlink(
                "Learn more",
                "https://github.com/rustcor-foundry/loom",
            ),
        ];
        let description = Container::new(
            FormattedTextElement::new(
                FormattedText::new([FormattedTextLine::Line(codebase_context_description)]),
                CONTENT_FONT_SIZE,
                appearance.ui_font_family(),
                appearance.ui_font_family(),
                styles::description_font_color(ai_settings.is_any_ai_enabled(app), app).into(),
                codebase_context_link_index,
            )
            .with_hyperlink_font_color(appearance.theme().accent().into_solid())
            .register_default_click_handlers(|url, ctx, _| {
                ctx.dispatch_typed_action(AISettingsPageAction::HyperlinkClick(url));
            })
            .finish(),
        )
        .with_margin_top(styles::DESCRIPTION_NEGATIVE_MARGIN_OFFSET)
        .with_margin_bottom(styles::DESCRIPTION_MARGIN_BOTTOM)
        .with_margin_right(styles::TOGGLE_WIDTH_MARGIN)
        .finish();

        Flex::column()
            .with_child(toggle)
            .with_child(description)
            .finish()
    }

    fn render_mcp_permissions(
        &self,
        view: &AISettingsPageView,
        ai_settings: &AISettings,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let all_runnable_mcp_servers =
            TemplatableMCPServerManager::get_all_cloud_synced_mcp_servers(app);
        if all_runnable_mcp_servers.is_empty() {
            self.render_mcp_permissions_zero_state(ai_settings, appearance, app)
        } else {
            self.render_mcp_permissions_with_servers(view, ai_settings, appearance, app)
        }
    }

    fn render_mcp_permissions_zero_state(
        &self,
        ai_settings: &AISettings,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let header = Container::new(render_body_item_label_with_icon::<AISettingsPageAction>(
            "Call MCP servers".into(),
            Icon::Dataflow,
            Some(styles::header_font_color(
                ai_settings.is_any_ai_enabled(app),
                app,
            )),
            None,
            LocalOnlyIconState::Hidden,
            ToggleState::Enabled,
            appearance,
        ))
        .with_margin_bottom(4.)
        .finish();

        let subtext = {
            let subtext_fragments = vec![
                FormattedTextFragment::plain_text(
                    "You haven't added any MCP servers yet. Once you do, you'll be able to control how much autonomy the Loom Agent has when interacting with them. ",
                ),
                FormattedTextFragment::hyperlink_action(
                    "Add a server",
                    AISettingsPageAction::OpenMCPServerCollection,
                ),
                FormattedTextFragment::plain_text(" or "),
                FormattedTextFragment::hyperlink(
                    "learn more about MCPs.",
                    "https://github.com/rustcor-foundry/loom",
                ),
            ];

            Container::new(
                FormattedTextElement::new(
                    FormattedText::new([FormattedTextLine::Line(subtext_fragments)]),
                    CONTENT_FONT_SIZE,
                    appearance.ui_font_family(),
                    appearance.ui_font_family(),
                    styles::description_font_color(ai_settings.is_any_ai_enabled(app), app).into(),
                    HighlightedHyperlink::default(),
                )
                .with_hyperlink_font_color(appearance.theme().accent().into_solid())
                .register_default_click_handlers_with_action_support(|hyperlink_lens, ctx, _app| {
                    match hyperlink_lens {
                        HyperlinkLens::Url(url) => {
                            ctx.dispatch_typed_action(AISettingsPageAction::HyperlinkClick(
                                HyperlinkUrl {
                                    url: url.to_owned(),
                                },
                            ));
                        }
                        HyperlinkLens::Action(action_ref) => {
                            if let Some(action) =
                                action_ref.as_any().downcast_ref::<AISettingsPageAction>()
                            {
                                ctx.dispatch_typed_action(action.clone());
                            }
                        }
                    }
                })
                .finish(),
            )
            .with_margin_bottom(4.0)
            .finish()
        };

        Flex::column()
            .with_child(header)
            .with_child(subtext)
            .finish()
    }

    fn render_mcp_permissions_with_servers(
        &self,
        view: &AISettingsPageView,
        ai_settings: &AISettings,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let mut column = Flex::column();

        let current_mcp_setting =
            BlocklistAIPermissions::as_ref(app).get_mcp_permissions_setting(app, None);

        let permission_setting = self.render_execution_profile_dropdown(
            "Call MCP servers",
            Icon::Dataflow,
            current_mcp_setting.description(),
            &view.mcp_permissions_dropdown_menu,
            ai_settings,
            appearance,
            app,
        );
        column.add_child(permission_setting);

        if current_mcp_setting == ActionPermission::AlwaysAsk
            || current_mcp_setting == ActionPermission::AgentDecides
        {
            let allowlist = self.render_mcp_list(
                "MCP allowlist",
                "Allow the Loom Agent to call these MCP servers.",
                &view.mcp_allowlist_dropdown,
                BlocklistAIPermissions::as_ref(app).get_mcp_allowlist(app, None),
                view.mcp_allowlist_mouse_state_handles.clone(),
                AISettingsPageAction::RemoveFromMCPAllowlist,
                ai_settings,
                appearance,
                app,
            );
            column.add_child(allowlist);
        }

        if current_mcp_setting == ActionPermission::AlwaysAllow
            || current_mcp_setting == ActionPermission::AgentDecides
        {
            let denylist = self.render_mcp_list(
                "MCP denylist",
                "The Loom Agent will always ask for permission before calling any MCP servers on this list.",
                &view.mcp_denylist_dropdown,
                BlocklistAIPermissions::as_ref(app).get_mcp_denylist(app, None),
                view.mcp_denylist_mouse_state_handles.clone(),
                AISettingsPageAction::RemoveFromMCPDenylist,
                ai_settings,
                appearance,
                app,
            );
            column.add_child(denylist);
        }

        column.finish()
    }

    // Helper function to render the allow and denylists for mcp servers
    #[allow(clippy::too_many_arguments)]
    fn render_mcp_list(
        &self,
        title: &str,
        description: &str,
        dropdown: &ViewHandle<FilterableDropdown<AISettingsPageAction>>,
        items: Vec<uuid::Uuid>,
        mouse_state_handles: Vec<MouseStateHandle>,
        action: impl Fn(uuid::Uuid) -> AISettingsPageAction,
        ai_settings: &AISettings,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let selector = Container::new(
            Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .with_children(vec![
                    Shrinkable::new(
                        1.0,
                        Container::new(render_dropdown_item_label(
                            title.to_string(),
                            Some(description.to_string()),
                            LocalOnlyIconState::Hidden,
                            (!ai_settings.is_any_ai_enabled(app))
                                .then(|| appearance.theme().disabled_ui_text_color()),
                            appearance,
                        ))
                        .with_margin_right(4.)
                        .finish(),
                    )
                    .finish(),
                    ChildView::new(dropdown).finish(),
                ])
                .finish(),
        )
        .with_margin_bottom(2.)
        .finish();

        let items = render_input_list(
            None,
            items
                .into_iter()
                .rev()
                .zip(mouse_state_handles.clone())
                .filter_map(|(uuid, mouse_state_handle)| {
                    let server_name = TemplatableMCPServerManager::get_mcp_name(&uuid, app);
                    server_name.map(|server_name| InputListItem {
                        item: server_name,
                        mouse_state_handle,
                        on_remove_action: action(uuid),
                    })
                }),
            None,
            !ai_settings.is_any_ai_enabled(app),
            appearance,
        );

        Container::new(Flex::column().with_children(vec![selector, items]).finish())
            .with_margin_bottom(8.)
            .finish()
    }
}

#[derive(Default)]
struct AIInputWidget {
    incorrect_autodetection_highlight_index: HighlightedHyperlink,
    autodetection_toggle: SwitchStateHandle,
    nld_in_terminal_toggle: SwitchStateHandle,
    show_input_hint_toggle: SwitchStateHandle,
    show_agent_tips_toggle: SwitchStateHandle,
    include_agent_commands_in_history_toggle: SwitchStateHandle,
}

impl SettingsWidget for AIInputWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        "oz agent ai input natural language detection autodetection prompt terminal command commands history shell executed execution"
    }

    fn render(
        &self,
        view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_any_ai_enabled = ai_settings.is_any_ai_enabled(app);

        let input_header = build_sub_header(
            appearance,
            "Input",
            Some(styles::header_font_color(is_any_ai_enabled, app)),
        )
        .with_padding_bottom(HEADER_PADDING)
        .finish();

        let natural_language_detection_section = Self::render_natural_language_detection_section(
            self.incorrect_autodetection_highlight_index.clone(),
            self.autodetection_toggle.clone(),
            self.nld_in_terminal_toggle.clone(),
            view,
            ai_settings,
            appearance,
            app,
        );

        let show_input_hint_text = render_ai_setting_toggle::<ShowHintText>(
            "Show input hint text",
            AISettingsPageAction::ToggleShowInputHintText,
            *InputSettings::as_ref(app).show_hint_text,
            is_any_ai_enabled,
            self.show_input_hint_toggle.clone(),
            &view.local_only_icon_tooltip_states,
            app,
        );

        let mut widget_children = vec![
            render_separator(appearance),
            input_header,
            natural_language_detection_section,
            show_input_hint_text,
        ];

        if FeatureFlag::AgentTips.is_enabled() {
            let agent_tips_toggle = render_ai_setting_toggle::<ShowAgentTips>(
                "Show agent tips",
                AISettingsPageAction::ToggleShowAgentTips,
                *InputSettings::as_ref(app).show_agent_tips,
                is_any_ai_enabled,
                self.show_agent_tips_toggle.clone(),
                &view.local_only_icon_tooltip_states,
                app,
            );
            widget_children.push(agent_tips_toggle);
        }

        widget_children.push(render_ai_setting_toggle::<IncludeAgentCommandsInHistory>(
            "Include agent-executed commands in history",
            AISettingsPageAction::ToggleIncludeAgentCommandsInHistory,
            *ai_settings.include_agent_commands_in_history,
            is_any_ai_enabled,
            self.include_agent_commands_in_history_toggle.clone(),
            &view.local_only_icon_tooltip_states,
            app,
        ));

        Flex::column().with_children(widget_children).finish()
    }
}

impl AIInputWidget {
    fn render_natural_language_detection_section(
        incorrect_autodetection_highlight_index: HighlightedHyperlink,
        autodetection_toggle: SwitchStateHandle,
        nld_in_terminal_toggle: SwitchStateHandle,
        view: &AISettingsPageView,
        ai_settings: &AISettings,
        appearance: &Appearance,
        app: &warpui::AppContext,
    ) -> Box<dyn warpui::Element> {
        let is_toggleable = ai_settings.is_any_ai_enabled(app);
        let is_nld_enabled = *ai_settings.ai_autodetection_enabled_internal.value();

        let autodetection_denylist_input_field = appearance
            .ui_builder()
            .text_input(view.autodetection_denylist_editor.clone())
            .with_style(UiComponentStyles {
                width: Some(280.),
                padding: Some(Coords {
                    top: 4.,
                    bottom: 4.,
                    left: 6.,
                    right: 6.,
                }),
                background: Some(appearance.theme().surface_2().into()),
                ..Default::default()
            })
            .build()
            .finish();

        let mut section = Flex::column();

        if FeatureFlag::AgentView.is_enabled() {
            static AUTODETECTION_DESCRIPTION_FRAGMENTS: LazyLock<Vec<FormattedTextFragment>> =
                LazyLock::new(|| {
                    vec![
                        FormattedTextFragment::plain_text("Encountered an incorrect detection? "),
                        FormattedTextFragment::hyperlink(
                            "Let us know",
                            "https://github.com/rustcor-foundry/loom/issues",
                        ),
                    ]
                });

            section.add_children([
                render_ai_setting_toggle::<NLDInTerminalEnabled>(
                    "Autodetect agent prompts in terminal input",
                    AISettingsPageAction::ToggleNLDInTerminal,
                    ai_settings.is_nld_in_terminal_enabled(app),
                    is_toggleable,
                    nld_in_terminal_toggle,
                    &view.local_only_icon_tooltip_states,
                    app,
                ),
                render_ai_setting_toggle::<AIAutoDetectionEnabled>(
                    "Autodetect terminal commands in agent input",
                    AISettingsPageAction::ToggleAIInputAutoDetection,
                    is_nld_enabled,
                    is_toggleable,
                    autodetection_toggle,
                    &view.local_only_icon_tooltip_states,
                    app,
                ),
                Container::new(
                    FormattedTextElement::new(
                        FormattedText::new([FormattedTextLine::Line(
                            (*AUTODETECTION_DESCRIPTION_FRAGMENTS).clone(),
                        )]),
                        CONTENT_FONT_SIZE,
                        appearance.ui_font_family(),
                        appearance.ui_font_family(),
                        styles::description_font_color(is_toggleable, app).into(),
                        incorrect_autodetection_highlight_index,
                    )
                    .with_hyperlink_font_color(appearance.theme().accent().into_solid())
                    .register_default_click_handlers(|url, ctx, _| {
                        ctx.dispatch_typed_action(AISettingsPageAction::HyperlinkClick(url));
                    })
                    .finish(),
                )
                .with_margin_top(styles::DESCRIPTION_NEGATIVE_MARGIN_OFFSET)
                .with_margin_bottom(styles::DESCRIPTION_MARGIN_BOTTOM)
                .with_margin_right(styles::TOGGLE_WIDTH_MARGIN)
                .finish(),
            ])
        } else {
            static NATURAL_LANGUAGE_DETECTION_DESCRIPTION_FRAGMENTS: LazyLock<
                Vec<FormattedTextFragment>,
            > = LazyLock::new(|| {
                vec![
                    FormattedTextFragment::plain_text(
                        "Enabling natural language detection will detect when natural language is written in the terminal input, and then automatically switch to Agent Mode for AI queries.",
                    ),
                    FormattedTextFragment::plain_text(
                        " Encountered an incorrect input detection? ",
                    ),
                    FormattedTextFragment::hyperlink(
                        "Let us know",
                        "https://github.com/rustcor-foundry/loom/issues",
                    ),
                ]
            });

            section.add_children([
                render_ai_setting_toggle::<AIAutoDetectionEnabled>(
                    "Natural language detection",
                    AISettingsPageAction::ToggleAIInputAutoDetection,
                    is_nld_enabled,
                    is_toggleable,
                    autodetection_toggle,
                    &view.local_only_icon_tooltip_states,
                    app,
                ),
                Container::new(
                    FormattedTextElement::new(
                        FormattedText::new([FormattedTextLine::Line(
                            (*NATURAL_LANGUAGE_DETECTION_DESCRIPTION_FRAGMENTS).clone(),
                        )]),
                        CONTENT_FONT_SIZE,
                        appearance.ui_font_family(),
                        appearance.ui_font_family(),
                        styles::description_font_color(is_toggleable, app).into(),
                        incorrect_autodetection_highlight_index,
                    )
                    .with_hyperlink_font_color(appearance.theme().accent().into_solid())
                    .register_default_click_handlers(|url, ctx, _| {
                        ctx.dispatch_typed_action(AISettingsPageAction::HyperlinkClick(url));
                    })
                    .finish(),
                )
                .with_margin_top(styles::DESCRIPTION_NEGATIVE_MARGIN_OFFSET)
                .with_margin_bottom(styles::DESCRIPTION_MARGIN_BOTTOM)
                .with_margin_right(styles::TOGGLE_WIDTH_MARGIN)
                .finish(),
            ]);
        }

        section
            .with_child(render_ai_setting_label::<AICommandDenylist>(
                "Natural language denylist".to_owned(),
                is_toggleable,
                &view.local_only_icon_tooltip_states,
                app,
            ))
            .with_child(render_ai_setting_description(
                "Commands listed here will never trigger natural language detection.",
                is_toggleable,
                app,
            ))
            .with_child(
                Container::new(autodetection_denylist_input_field)
                    .with_margin_bottom(styles::DESCRIPTION_MARGIN_BOTTOM)
                    .finish(),
            )
            .finish()
    }
}

#[derive(Default)]
struct MCPServersWidget {
    manage_mcp_servers_button: MouseStateHandle,
    mcp_docs_link_index: HighlightedHyperlink,
    file_based_mcp_toggle: SwitchStateHandle,
    file_based_mcp_docs_link_index: HighlightedHyperlink,
}

impl MCPServersWidget {
    fn should_show_mcp() -> bool {
        FeatureFlag::McpServer.is_enabled() && ContextFlag::ShowMCPServers.is_enabled()
    }
}

impl SettingsWidget for MCPServersWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        "oz agent mcp server servers model context protocol file-based file based project claude .mcp.json .claude/.mcp.json .codex config.toml .codex/config.toml"
    }

    fn should_render(&self, _app: &AppContext) -> bool {
        MCPServersWidget::should_show_mcp()
    }

    fn render(
        &self,
        view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let is_any_ai_enabled = AISettings::as_ref(app).is_any_ai_enabled(app);
        let ai_settings = AISettings::as_ref(app);

        let header = build_sub_header(
            appearance,
            "MCP Servers",
            Some(styles::header_font_color(is_any_ai_enabled, app)),
        )
        .with_padding_bottom(HEADER_PADDING)
        .finish();

        let mcp_description = vec![
            FormattedTextFragment::plain_text(
                "Add MCP servers to extend the Loom Agent's capabilities. \
            MCP servers expose data sources or tools to agents through a standardized interface, essentially acting like plugins. ",
            ),
            FormattedTextFragment::hyperlink(
                "Learn more",
                "https://github.com/rustcor-foundry/loom",
            ),
        ];

        let description = Container::new(
            FormattedTextElement::new(
                FormattedText::new([FormattedTextLine::Line(mcp_description)]),
                CONTENT_FONT_SIZE,
                appearance.ui_font_family(),
                appearance.ui_font_family(),
                styles::description_font_color(is_any_ai_enabled, app).into(),
                self.mcp_docs_link_index.clone(),
            )
            .with_hyperlink_font_color(appearance.theme().accent().into_solid())
            .register_default_click_handlers(|url, ctx, _| {
                ctx.dispatch_typed_action(AISettingsPageAction::HyperlinkClick(url));
            })
            .finish(),
        )
        .with_margin_top(styles::DESCRIPTION_NEGATIVE_MARGIN_OFFSET)
        .with_margin_bottom(styles::DESCRIPTION_MARGIN_BOTTOM)
        .with_margin_right(styles::TOGGLE_WIDTH_MARGIN)
        .finish();

        let file_based_mcp_toggle = if FeatureFlag::FileBasedMcp.is_enabled() {
            Some(
                Flex::column()
                    .with_child(render_ai_setting_toggle::<FileBasedMcpEnabled>(
                        "Auto-spawn servers from third-party agents",
                        AISettingsPageAction::ToggleFileBasedMcp,
                        *ai_settings.file_based_mcp_enabled,
                        is_any_ai_enabled,
                        self.file_based_mcp_toggle.clone(),
                        &view.local_only_icon_tooltip_states,
                        app,
                    ))
                    .with_child({
                        static FILE_BASED_MCP_DESCRIPTION_FRAGMENTS: LazyLock<
                            Vec<FormattedTextFragment>,
                        > = LazyLock::new(|| {
                            vec![
                                FormattedTextFragment::plain_text(
                                    "Automatically detect and spawn MCP servers from globally-scoped third-party AI agent configuration files (e.g. in your home directory). Servers detected inside a repository are never spawned automatically and must be enabled individually from the MCP settings page. ",
                                ),
                                FormattedTextFragment::hyperlink(
                                    "See supported providers.",
                                    "https://github.com/rustcor-foundry/loom",
                                ),
                            ]
                        });
                        Container::new(
                            FormattedTextElement::new(
                                FormattedText::new([FormattedTextLine::Line(
                                    (*FILE_BASED_MCP_DESCRIPTION_FRAGMENTS).clone(),
                                )]),
                                CONTENT_FONT_SIZE,
                                appearance.ui_font_family(),
                                appearance.ui_font_family(),
                                styles::description_font_color(is_any_ai_enabled, app).into(),
                                self.file_based_mcp_docs_link_index.clone(),
                            )
                            .with_hyperlink_font_color(appearance.theme().accent().into_solid())
                            .register_default_click_handlers(|url, ctx, _| {
                                ctx.dispatch_typed_action(AISettingsPageAction::HyperlinkClick(url));
                            })
                            .finish(),
                        )
                        .with_margin_top(styles::DESCRIPTION_NEGATIVE_MARGIN_OFFSET)
                        .with_margin_bottom(styles::DESCRIPTION_MARGIN_BOTTOM)
                        .with_margin_right(styles::TOGGLE_WIDTH_MARGIN)
                        .finish()
                    })
                    .finish(),
            )
        } else {
            None
        };

        let button = render_full_pane_width_ai_button(
            "Manage MCP servers",
            is_any_ai_enabled,
            self.manage_mcp_servers_button.clone(),
            AISettingsPageAction::OpenMCPServerCollection,
            appearance,
        );

        let mut column = Flex::column()
            .with_child(header)
            .with_child(description)
            .with_child(button);

        if let Some(toggle) = file_based_mcp_toggle {
            column = column.with_child(toggle);
        }
        column.finish()
    }
}

#[derive(Default)]
struct AIFactWidget {
    rules_toggle: SwitchStateHandle,
    rules_link_index: HighlightedHyperlink,
    manage_rules_button: MouseStateHandle,
    rule_suggestions_toggle: SwitchStateHandle,
    warp_drive_context_toggle: SwitchStateHandle,
}

impl AIFactWidget {
    fn render_rules_toggle(
        &self,
        view: &AISettingsPageView,
        ai_settings: &AISettings,
        appearance: &Appearance,
        app: &warpui::AppContext,
    ) -> Box<dyn Element> {
        let toggle = render_ai_setting_toggle::<MemoryEnabled>(
            "Rules",
            AISettingsPageAction::ToggleRules,
            *ai_settings.memory_enabled,
            ai_settings.is_any_ai_enabled(app),
            self.rules_toggle.clone(),
            &view.local_only_icon_tooltip_states,
            app,
        );

        let rules_description = vec![
            FormattedTextFragment::plain_text(
                "Rules help the Loom Agent follow your conventions, whether for codebases or specific workflows. ",
            ),
            FormattedTextFragment::hyperlink(
                "Learn more",
                "https://github.com/rustcor-foundry/loom",
            ),
        ];
        let description = Container::new(
            FormattedTextElement::new(
                FormattedText::new([FormattedTextLine::Line(rules_description)]),
                CONTENT_FONT_SIZE,
                appearance.ui_font_family(),
                appearance.ui_font_family(),
                styles::description_font_color(ai_settings.is_any_ai_enabled(app), app).into(),
                self.rules_link_index.clone(),
            )
            .with_hyperlink_font_color(appearance.theme().accent().into_solid())
            .register_default_click_handlers(|url, ctx, _| {
                ctx.dispatch_typed_action(AISettingsPageAction::HyperlinkClick(url));
            })
            .finish(),
        )
        .with_margin_top(styles::DESCRIPTION_NEGATIVE_MARGIN_OFFSET)
        .with_margin_bottom(styles::DESCRIPTION_MARGIN_BOTTOM)
        .with_margin_right(styles::TOGGLE_WIDTH_MARGIN)
        .finish();

        Flex::column()
            .with_child(toggle)
            .with_child(description)
            .finish()
    }

    fn render_rule_suggestions_toggle(
        &self,
        view: &AISettingsPageView,
        ai_settings: &AISettings,
        app: &warpui::AppContext,
    ) -> Box<dyn Element> {
        let toggle = render_ai_setting_toggle::<RuleSuggestionsEnabled>(
            "Suggested Rules",
            AISettingsPageAction::ToggleRuleSuggestions,
            *ai_settings.rule_suggestions_enabled_internal,
            ai_settings.is_any_ai_enabled(app),
            self.rule_suggestions_toggle.clone(),
            &view.local_only_icon_tooltip_states,
            app,
        );

        let description = render_ai_setting_description(
            "Let AI suggest rules to save based on your interactions.",
            ai_settings.is_any_ai_enabled(app),
            app,
        );

        Flex::column()
            .with_child(toggle)
            .with_child(description)
            .finish()
    }

    fn render_warp_drive_context_toggle(
        &self,
        view: &AISettingsPageView,
        ai_settings: &AISettings,
        app: &warpui::AppContext,
    ) -> Box<dyn Element> {
        let toggle = render_ai_setting_toggle::<WarpDriveContextEnabled>(
            "Loom Drive as agent context",
            AISettingsPageAction::ToggleWarpDriveContext,
            *ai_settings.warp_drive_context_enabled,
            ai_settings.is_any_ai_enabled(app),
            self.warp_drive_context_toggle.clone(),
            &view.local_only_icon_tooltip_states,
            app,
        );

        let description = render_ai_setting_description(
            "The Loom Agent can leverage your Loom Drive Contents to tailor responses to your personal and team developer workflows and environments. This includes any Workflows, Notebooks, and Environment Variables.",
            ai_settings.is_any_ai_enabled(app),
            app,
        );

        Flex::column()
            .with_child(toggle)
            .with_child(description)
            .finish()
    }
}

impl SettingsWidget for AIFactWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        "agent oz ai a.i. knowledge fact memory memories rules loom drive context workflows notebooks environment variables"
    }

    fn should_render(&self, _app: &AppContext) -> bool {
        FeatureFlag::AIRules.is_enabled()
    }

    fn render(
        &self,
        view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_any_ai_enabled = ai_settings.is_any_ai_enabled(app);

        let header = build_sub_header(
            appearance,
            "Knowledge",
            Some(styles::header_font_color(is_any_ai_enabled, app)),
        )
        .with_margin_bottom(HEADER_PADDING)
        .finish();

        let button = render_full_pane_width_ai_button(
            "Manage rules",
            is_any_ai_enabled,
            self.manage_rules_button.clone(),
            AISettingsPageAction::OpenAIFactCollection,
            appearance,
        );

        let mut column = Flex::column()
            .with_child(header)
            .with_child(self.render_rules_toggle(view, ai_settings, appearance, app));

        if FeatureFlag::SuggestedRules.is_enabled() {
            column.add_child(self.render_rule_suggestions_toggle(view, ai_settings, app));
        }

        column
            .with_child(button)
            .with_child(self.render_warp_drive_context_toggle(view, ai_settings, app))
            .finish()
    }
}

#[derive(Default)]
struct VoiceWidget {
    voice_input_toggle: SwitchStateHandle,
    wispr_highlight_index: HighlightedHyperlink,
}

impl VoiceWidget {
    fn render_voice_section(
        &self,
        view: &AISettingsPageView,
        appearance: &Appearance,
        app: &warpui::AppContext,
    ) -> Box<dyn warpui::Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_toggleable = ai_settings.is_any_ai_enabled(app);
        let mut column = Flex::column().with_child(render_ai_setting_toggle::<VoiceInputEnabled>(
            "Voice Input",
            AISettingsPageAction::ToggleVoiceInput,
            *ai_settings.voice_input_enabled_internal,
            is_toggleable,
            self.voice_input_toggle.clone(),
            &view.local_only_icon_tooltip_states,
            app,
        ));

        let voice_input_description_text_fragments = vec![
            FormattedTextFragment::plain_text(
            "Voice input allows you to control Loom by speaking directly to your terminal (powered by ",
            ),
            FormattedTextFragment::hyperlink("Wispr Flow", WISPR_FLOW_URL),
            FormattedTextFragment::plain_text(")."),
        ];

        let voice_input_description = FormattedTextElement::new(
            FormattedText::new([FormattedTextLine::Line(
                voice_input_description_text_fragments,
            )]),
            appearance.ui_font_size(),
            appearance.ui_font_family(),
            appearance.ui_font_family(),
            styles::description_font_color(is_toggleable, app).into(),
            self.wispr_highlight_index.clone(),
        )
        .with_hyperlink_font_color(appearance.theme().accent().into_solid())
        .register_default_click_handlers(|url, ctx, _| {
            ctx.dispatch_typed_action(AISettingsPageAction::HyperlinkClick(url));
        });

        column.add_child(
            Container::new(voice_input_description.finish())
                .with_margin_top(styles::DESCRIPTION_NEGATIVE_MARGIN_OFFSET)
                .with_margin_bottom(styles::DESCRIPTION_MARGIN_BOTTOM)
                .with_margin_right(styles::TOGGLE_WIDTH_MARGIN)
                .finish(),
        );

        if ai_settings.is_voice_input_enabled(app) {
            column.add_child(render_dropdown_item(
                appearance,
                "Key for Activating Voice Input",
                Some("Press and hold to activate."),
                None,
                LocalOnlyIconState::for_setting(
                    VoiceInputToggleKey::storage_key(),
                    VoiceInputToggleKey::sync_to_cloud(),
                    &mut view.local_only_icon_tooltip_states.borrow_mut(),
                    app,
                ),
                None,
                &view.voice_input_toggle_key_dropdown,
            ));
        }

        column.finish()
    }
}

impl SettingsWidget for VoiceWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        "voice agent oz ai a.i. speech input natural language talk english"
    }

    fn should_render(&self, app: &AppContext) -> bool {
        cfg!(feature = "voice_input") && UserWorkspaces::as_ref(app).is_voice_enabled()
    }

    fn render(
        &self,
        view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_any_ai_enabled = ai_settings.is_any_ai_enabled(app);
        Flex::column()
            .with_child(render_separator(appearance))
            .with_child(
                build_sub_header(
                    appearance,
                    "Voice",
                    Some(styles::header_font_color(is_any_ai_enabled, app)),
                )
                .with_padding_bottom(HEADER_PADDING)
                .finish(),
            )
            .with_child(self.render_voice_section(view, appearance, app))
            .finish()
    }
}
#[derive(Default)]
struct OtherAIWidget {
    show_oz_updates_in_zero_state_toggle: SwitchStateHandle,
    use_agent_footer_toggle: SwitchStateHandle,
    show_conversation_history_toggle: SwitchStateHandle,
}

impl OtherAIWidget {
    fn create_thinking_display_mode_dropdown(
        ctx: &mut ViewContext<AISettingsPageView>,
    ) -> ViewHandle<Dropdown<AISettingsPageAction>> {
        let items: Vec<DropdownItem<AISettingsPageAction>> = ThinkingDisplayMode::iter()
            .map(|mode| {
                DropdownItem::new(
                    mode.display_name(),
                    AISettingsPageAction::SetThinkingDisplayMode(mode),
                )
            })
            .collect();

        ctx.add_typed_action_view(|ctx| {
            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_top_bar_max_width(AI_SETTINGS_DROPDOWN_WIDTH);
            dropdown.set_menu_width(AI_SETTINGS_DROPDOWN_WIDTH, ctx);
            dropdown.set_menu_max_height(AI_SETTINGS_DROPDOWN_MAX_HEIGHT, ctx);
            dropdown.add_items(items, ctx);
            dropdown
        })
    }
}

impl SettingsWidget for OtherAIWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        "other oz updates zero state empty changelog new conversation agent what's new use agent footer toolbar layout chip chips rearrange re-arrange thinking expanded reasoning collapse never show hide conversation history"
    }

    fn render(
        &self,
        view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_any_ai_enabled = ai_settings.is_any_ai_enabled(app);
        let is_toggleable = is_any_ai_enabled;

        let mut column = Flex::column()
            .with_child(render_separator(appearance))
            .with_child(
                build_sub_header(
                    appearance,
                    "Other",
                    Some(styles::header_font_color(is_any_ai_enabled, app)),
                )
                .with_padding_bottom(HEADER_PADDING)
                .finish(),
            );

        if FeatureFlag::AgentView.is_enabled() {
            let mut agent_view_column = Flex::column()
                .with_child(render_ai_setting_toggle::<ShouldShowOzUpdatesInZeroState>(
                    "Show Oz changelog in new conversation view",
                    AISettingsPageAction::ToggleShowOzUpdatesInZeroState,
                    *ai_settings.should_show_oz_updates_in_zero_state,
                    is_toggleable,
                    self.show_oz_updates_in_zero_state_toggle.clone(),
                    &view.local_only_icon_tooltip_states,
                    app,
                ))
                .with_child(render_ai_setting_toggle::<ShouldRenderUseAgentToolbarForUserCommands>(
                    "Show \"Use Agent\" footer",
                    AISettingsPageAction::ToggleUseAgentToolbar,
                    *ai_settings.should_render_use_agent_footer_for_user_commands,
                    is_toggleable,
                    self.use_agent_footer_toggle.clone(),
                    &view.local_only_icon_tooltip_states,
                    app,
                ))
                .with_child(render_ai_setting_description(
                    "Shows hint to use the \"Full Terminal Use\"-enabled agent in long running commands.",
                    is_toggleable,
                    app,
                ));

            if is_toggleable && FeatureFlag::AgentToolbarEditor.is_enabled() {
                agent_view_column.add_child(render_toolbar_layout_editor(
                    &view.agent_toolbar_inline_editor,
                    appearance,
                ));
            }

            column.add_child(agent_view_column.finish());
        }

        column.add_child(render_ai_setting_toggle::<ShowConversationHistory>(
            "Show conversation history in tools panel",
            AISettingsPageAction::ToggleShowConversationHistory,
            *ai_settings.show_conversation_history,
            is_toggleable,
            self.show_conversation_history_toggle.clone(),
            &view.local_only_icon_tooltip_states,
            app,
        ));

        column.add_child(render_dropdown_item(
            appearance,
            "Agent thinking display",
            Some("Controls how reasoning/thinking traces are displayed."),
            None,
            LocalOnlyIconState::for_setting(
                ThinkingDisplayMode::storage_key(),
                ThinkingDisplayMode::sync_to_cloud(),
                &mut view.local_only_icon_tooltip_states.borrow_mut(),
                app,
            ),
            (!is_any_ai_enabled).then(|| appearance.theme().disabled_ui_text_color()),
            &view.thinking_display_mode_dropdown,
        ));

        // TODO: OpenConversationLayoutPreference should not depend on local_fs, but it lives under the external editor settings
        // which does require local_fs. It was a mistake to put it there, but now we keep it there for backward compatibility.
        #[cfg(feature = "local_fs")]
        if FeatureFlag::OpenWarpNewSettingsModes.is_enabled() {
            use crate::util::file::external_editor::settings::OpenConversationLayoutPreference;

            column.add_child(render_dropdown_item(
                appearance,
                "Preferred layout when opening existing agent conversations",
                None,
                None,
                LocalOnlyIconState::for_setting(
                    OpenConversationLayoutPreference::storage_key(),
                    OpenConversationLayoutPreference::sync_to_cloud(),
                    &mut view.local_only_icon_tooltip_states.borrow_mut(),
                    app,
                ),
                (!is_any_ai_enabled).then(|| appearance.theme().disabled_ui_text_color()),
                &view.conversation_layout_dropdown,
            ));
        }

        column.finish()
    }
}

#[cfg(not(target_family = "wasm"))]
pub(crate) fn cli_agent_settings_widget_id() -> &'static str {
    CLIAgentWidget::static_widget_id()
}

#[derive(Default)]
struct CLIAgentWidget {
    cli_agent_footer_toggle: SwitchStateHandle,
    auto_toggle_rich_input_toggle: SwitchStateHandle,
    auto_toggle_rich_input_info_tooltip: MouseStateHandle,
    auto_open_rich_input_on_cli_agent_start_toggle: SwitchStateHandle,
    auto_dismiss_rich_input_toggle: SwitchStateHandle,
}

impl SettingsWidget for CLIAgentWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        "third party cli coding agent claude codex gemini toolbar footer layout chip chips rearrange re-arrange bar command regex auto show rich input dismiss"
    }

    fn render(
        &self,
        view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ai_settings = AISettings::as_ref(app);

        // The Coding Agents section is always enabled, independent of the
        // global AI toggle, because these settings control third-party coding
        // agents (Claude Code, Codex, Gemini CLI) rather than Warp's own AI.
        let cli_agent_footer_toggle = render_ai_setting_toggle::<ShouldRenderCLIAgentToolbar>(
            "Show coding agent toolbar",
            AISettingsPageAction::ToggleCLIAgentToolbar,
            *ai_settings.should_render_cli_agent_footer,
            true,
            self.cli_agent_footer_toggle.clone(),
            &view.local_only_icon_tooltip_states,
            app,
        );

        let description_fragments = vec![
            FormattedTextFragment::plain_text(
                "Show a toolbar with quick actions when running coding agents like ",
            ),
            FormattedTextFragment::inline_code("claude"),
            FormattedTextFragment::plain_text(", "),
            FormattedTextFragment::inline_code("codex"),
            FormattedTextFragment::plain_text(", or "),
            FormattedTextFragment::inline_code("gemini"),
            FormattedTextFragment::plain_text("."),
        ];

        let description = FormattedTextElement::new(
            FormattedText::new([FormattedTextLine::Line(description_fragments)]),
            appearance.ui_font_size(),
            appearance.ui_font_family(),
            appearance.monospace_font_family(),
            styles::description_font_color(true, app).into(),
            HighlightedHyperlink::default(),
        );

        let is_footer_enabled = *ai_settings.should_render_cli_agent_footer;

        let mut column = Flex::column()
            .with_child(
                build_sub_header(
                    appearance,
                    "Third party CLI agents",
                    Some(styles::header_font_color(true, app)),
                )
                .with_padding_bottom(HEADER_PADDING)
                .finish(),
            )
            .with_child(cli_agent_footer_toggle)
            .with_child(
                Container::new(description.finish())
                    .with_margin_top(styles::DESCRIPTION_NEGATIVE_MARGIN_OFFSET)
                    .with_margin_bottom(styles::DESCRIPTION_MARGIN_BOTTOM)
                    .with_margin_right(styles::TOGGLE_WIDTH_MARGIN)
                    .finish(),
            );

        if is_footer_enabled {
            use super::settings_page::AdditionalInfo;
            use crate::settings::{
                AutoDismissRichInputAfterSubmit, AutoOpenRichInputOnCLIAgentStart,
                AutoToggleRichInput,
            };

            if FeatureFlag::CLIAgentRichInput.is_enabled() {
                // Setting 1: Auto show/hide rich input based on agent status
                let auto_show_toggle_label = render_body_item_label::<AISettingsPageAction>(
                    "Auto show/hide Rich Input based on agent status".into(),
                    Some(styles::header_font_color(true, app)),
                    Some(AdditionalInfo {
                        mouse_state: self.auto_toggle_rich_input_info_tooltip.clone(),
                        on_click_action: None,
                        secondary_text: None,
                        tooltip_override_text: Some(
                            "Requires the Loom plugin for your coding agent".to_owned(),
                        ),
                    }),
                    LocalOnlyIconState::for_setting(
                        AutoToggleRichInput::storage_key(),
                        AutoToggleRichInput::sync_to_cloud(),
                        &mut view.local_only_icon_tooltip_states.borrow_mut(),
                        app,
                    ),
                    ToggleState::Enabled,
                    appearance,
                );
                column.add_child(build_toggle_element(
                    auto_show_toggle_label,
                    render_ai_feature_switch(
                        self.auto_toggle_rich_input_toggle.clone(),
                        *ai_settings.auto_toggle_rich_input,
                        true,
                        AISettingsPageAction::ToggleAutoToggleRichInput,
                        app,
                    ),
                    appearance,
                    None,
                ));

                column.add_child(
                    render_ai_setting_toggle::<AutoOpenRichInputOnCLIAgentStart>(
                        "Auto open Rich Input when a coding agent session starts",
                        AISettingsPageAction::ToggleAutoOpenRichInputOnCLIAgentStart,
                        *ai_settings.auto_open_rich_input_on_cli_agent_start,
                        true,
                        self.auto_open_rich_input_on_cli_agent_start_toggle.clone(),
                        &view.local_only_icon_tooltip_states,
                        app,
                    ),
                );

                // Setting 2: Auto dismiss rich input after prompt submission
                column.add_child(render_ai_setting_toggle::<AutoDismissRichInputAfterSubmit>(
                    "Auto dismiss Rich Input after prompt submission",
                    AISettingsPageAction::ToggleAutoDismissRichInputAfterSubmit,
                    *ai_settings.auto_dismiss_rich_input_after_submit,
                    true,
                    self.auto_dismiss_rich_input_toggle.clone(),
                    &view.local_only_icon_tooltip_states,
                    app,
                ));
            }

            let command_list = {
                let mut list_column = Flex::column();

                list_column.add_child(
                    appearance
                        .ui_builder()
                        .span("Commands that enable the toolbar".to_string())
                        .with_style(UiComponentStyles {
                            font_size: Some(CONTENT_FONT_SIZE),
                            ..Default::default()
                        })
                        .build()
                        .finish(),
                );

                list_column
                    .add_child(ChildView::new(&view.cli_agent_footer_command_editor).finish());

                let background = appearance.theme().surface_1();
                let font_color = appearance.theme().foreground();
                let items: Vec<_> = ai_settings
                    .cli_agent_footer_enabled_commands
                    .value()
                    .keys()
                    .cloned()
                    .collect();
                let len = items.len();
                for (rev_i, pattern) in items.iter().rev().enumerate() {
                    let original_i = len - 1 - rev_i;
                    let remove_action =
                        AISettingsPageAction::RemoveCLIAgentToolbarEnabledCommand(pattern.clone());
                    let mouse_state = view
                        .cli_agent_footer_command_mouse_state_handles
                        .get(original_i)
                        .cloned()
                        .unwrap_or_default();

                    let remove_button = appearance
                        .ui_builder()
                        .close_button(16., mouse_state)
                        .build()
                        .on_click(move |ctx, _, _| {
                            ctx.dispatch_typed_action(remove_action.clone());
                        })
                        .finish();

                    let label = appearance
                        .ui_builder()
                        .wrappable_text(pattern.clone(), true)
                        .with_style(UiComponentStyles {
                            font_color: Some(font_color.into_solid()),
                            font_family_id: Some(appearance.monospace_font_family()),
                            font_size: Some(appearance.ui_font_size()),
                            ..Default::default()
                        })
                        .build()
                        .finish();

                    let mut right_side =
                        Flex::row().with_cross_axis_alignment(CrossAxisAlignment::Center);
                    if let Some(dropdown_handle) = view
                        .cli_agent_footer_command_agent_dropdowns
                        .get(original_i)
                    {
                        right_side.add_child(
                            Container::new(ChildView::new(dropdown_handle).finish())
                                .with_margin_right(8.)
                                .finish(),
                        );
                    }
                    right_side.add_child(remove_button);

                    let row = Container::new(
                        Flex::row()
                            .with_cross_axis_alignment(CrossAxisAlignment::Center)
                            .with_main_axis_size(MainAxisSize::Max)
                            .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                            .with_children([
                                Shrinkable::new(1., label).finish(),
                                right_side.finish(),
                            ])
                            .finish(),
                    )
                    .with_background(background)
                    .with_horizontal_padding(8.)
                    .with_vertical_padding(4.)
                    .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
                    .with_margin_bottom(4.)
                    .finish();

                    list_column.add_child(row);
                }

                list_column.finish()
            };
            let command_list_description = appearance
                .ui_builder()
                .paragraph(
                    "Add regex patterns to show the coding agent toolbar for matching commands.",
                )
                .with_style(UiComponentStyles {
                    font_size: Some(appearance.ui_font_size()),
                    font_color: Some(styles::description_font_color(true, app).into()),
                    margin: Some(
                        Coords::default()
                            .top(4.)
                            .bottom(styles::DESCRIPTION_MARGIN_BOTTOM)
                            .right(styles::TOGGLE_WIDTH_MARGIN),
                    ),
                    ..Default::default()
                })
                .build()
                .finish();

            column.add_child(command_list);
            column.add_child(command_list_description);

            if FeatureFlag::AgentToolbarEditor.is_enabled() {
                column.add_child(render_toolbar_layout_editor(
                    &view.cli_agent_toolbar_inline_editor,
                    appearance,
                ));
            }
        }

        column.finish()
    }
}

/// The presentation state of the agent attribution toggle, derived from the
/// org-level [`AdminEnablementSetting`], the user's stored preference, and
/// whether AI is globally enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AgentAttributionToggleState {
    /// Whether the toggle is rendered in the checked state.
    pub(crate) is_enabled: bool,
    /// Whether the org has forced the value (locking the toggle with a tooltip).
    pub(crate) is_forced_by_org: bool,
    /// Whether the toggle should be rendered as non-interactive overall
    /// (forced by the org, or AI globally disabled).
    pub(crate) is_disabled: bool,
}

/// Derive the toggle state from its three inputs.
pub(crate) fn derive_agent_attribution_toggle_state(
    org_setting: &AdminEnablementSetting,
    user_pref: bool,
    is_any_ai_enabled: bool,
) -> AgentAttributionToggleState {
    let is_forced_by_org = match org_setting {
        AdminEnablementSetting::Enable | AdminEnablementSetting::Disable => true,
        AdminEnablementSetting::RespectUserSetting => false,
    };
    let is_enabled = match org_setting {
        AdminEnablementSetting::Enable => true,
        AdminEnablementSetting::Disable => false,
        AdminEnablementSetting::RespectUserSetting => user_pref,
    };
    AgentAttributionToggleState {
        is_enabled,
        is_forced_by_org,
        is_disabled: is_forced_by_org || !is_any_ai_enabled,
    }
}

#[derive(Default)]
struct AgentAttributionWidget {
    toggle: SwitchStateHandle,
}

impl SettingsWidget for AgentAttributionWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        "agent attribution commit pull request co-author author credit oz warp"
    }

    fn render(
        &self,
        _view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_any_ai_enabled = ai_settings.is_any_ai_enabled(app);

        let org_setting = UserWorkspaces::as_ref(app).get_agent_attribution_setting();
        let state = derive_agent_attribution_toggle_state(
            &org_setting,
            *ai_settings.agent_attribution_enabled,
            is_any_ai_enabled,
        );

        let ui_builder = appearance.ui_builder();
        let toggle = if state.is_forced_by_org {
            ui_builder
                .switch(self.toggle.clone())
                .check(state.is_enabled)
                .with_tooltip(TooltipConfig {
                    text: "This option is enforced by your organization's settings and cannot be customized.".to_string(),
                    styles: ui_builder.default_tool_tip_styles(),
                })
                .disable()
                .build()
                .finish()
        } else if !is_any_ai_enabled {
            ui_builder
                .switch(self.toggle.clone())
                .check(state.is_enabled)
                .with_disabled(true)
                .build()
                .finish()
        } else {
            ui_builder
                .switch(self.toggle.clone())
                .check(state.is_enabled)
                .build()
                .on_click(move |ctx, _, _| {
                    ctx.dispatch_typed_action(AISettingsPageAction::ToggleAgentAttribution);
                })
                .finish()
        };

        let toggle_row = build_toggle_element(
            render_body_item_label::<AISettingsPageAction>(
                "Enable agent attribution".to_string(),
                Some(styles::header_font_color(!state.is_disabled, app)),
                None,
                LocalOnlyIconState::Hidden,
                ToggleState::Enabled,
                appearance,
            ),
            toggle,
            appearance,
            None,
        );

        Flex::column()
            .with_child(render_separator(appearance))
            .with_child(
                build_sub_header(
                    appearance,
                    "Agent Attribution",
                    Some(styles::header_font_color(is_any_ai_enabled, app)),
                )
                .with_padding_bottom(HEADER_PADDING)
                .finish(),
            )
            .with_child(toggle_row)
            .with_child(render_ai_setting_description(
                "Loom Agent can add attribution to commit messages and pull requests it creates",
                !state.is_disabled,
                app,
            ))
            .finish()
    }
}

#[cfg(test)]
#[path = "ai_page_tests.rs"]
mod tests;

#[derive(Default)]
struct CloudAgentComputerUseWidget {
    toggle: SwitchStateHandle,
    orchestration_toggle: SwitchStateHandle,
}

impl SettingsWidget for CloudAgentComputerUseWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        "hosted cloud agent computer use orchestration multi-agent"
    }

    fn render(
        &self,
        view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        use crate::ai::execution_profiles::{CloudAgentComputerUseState, ComputerUsePermission};

        let is_any_ai_enabled = AISettings::as_ref(app).is_any_ai_enabled(app);

        // Determine toggle state based on workspace autonomy setting and user preference
        let CloudAgentComputerUseState {
            enabled: is_checked,
            is_forced_by_org,
        } = ComputerUsePermission::resolve_cloud_agent_state(app);

        // Toggle is disabled if forced by org settings OR if AI is globally disabled
        let is_disabled = is_forced_by_org || !is_any_ai_enabled;

        let ui_builder = appearance.ui_builder();
        let toggle = if is_forced_by_org {
            // Disabled by organization setting - show tooltip on hover
            ui_builder
                .switch(self.toggle.clone())
                .check(is_checked)
                .with_tooltip(TooltipConfig {
                    text: "This option is enforced by your organization's settings and cannot be customized.".to_string(),
                    styles: ui_builder.default_tool_tip_styles(),
                })
                .disable()
                .build()
                .finish()
        } else if !is_any_ai_enabled {
            // Disabled because AI is off globally - no tooltip needed
            ui_builder
                .switch(self.toggle.clone())
                .check(is_checked)
                .with_disabled(true)
                .build()
                .finish()
        } else {
            // Enabled - allow toggling
            ui_builder
                .switch(self.toggle.clone())
                .check(is_checked)
                .build()
                .on_click(move |ctx, _, _| {
                    ctx.dispatch_typed_action(AISettingsPageAction::ToggleCloudAgentComputerUse);
                })
                .finish()
        };

        let toggle_row = build_toggle_element(
            render_body_item_label::<AISettingsPageAction>(
                "Computer use in Cloud Agents".to_string(),
                Some(styles::header_font_color(!is_disabled, app)),
                None,
                LocalOnlyIconState::Hidden,
                ToggleState::Enabled,
                appearance,
            ),
            toggle,
            appearance,
            None,
        );

        let mut column = Flex::column()
            .with_child(render_separator(appearance))
            .with_child(
                build_sub_header(
                    appearance,
                    "Experimental",
                    Some(styles::header_font_color(is_any_ai_enabled, app)),
                )
                .with_padding_bottom(HEADER_PADDING)
                .finish(),
            )
            .with_child(toggle_row)
            .with_child(render_ai_setting_description(
                "Enable computer use in cloud agent conversations started from the Loom app.",
                !is_disabled,
                app,
            ));

        if FeatureFlag::Orchestration.is_enabled() {
            let ai_settings = AISettings::as_ref(app);
            column.add_child(render_ai_setting_toggle::<OrchestrationEnabled>(
                "Orchestration",
                AISettingsPageAction::ToggleOrchestration,
                *ai_settings.orchestration_enabled,
                is_any_ai_enabled,
                self.orchestration_toggle.clone(),
                &view.local_only_icon_tooltip_states,
                app,
            ));
            column.add_child(render_ai_setting_description(
                "Enable multi-agent orchestration, allowing the agent to spawn and coordinate parallel sub-agents.",
                is_any_ai_enabled,
                app,
            ));
        }

        column.finish()
    }
}

struct ApiKeysWidget {
    openai_api_key_editor: ViewHandle<EditorView>,
    nvidia_api_key_editor: ViewHandle<EditorView>,
    anthropic_api_key_editor: ViewHandle<EditorView>,
    google_api_key_editor: ViewHandle<EditorView>,
    ollama_api_key_editor: ViewHandle<EditorView>,
    open_router_api_key_editor: ViewHandle<EditorView>,
    deepseek_api_key_editor: ViewHandle<EditorView>,
    groq_api_key_editor: ViewHandle<EditorView>,
    together_api_key_editor: ViewHandle<EditorView>,
    qwen_api_key_editor: ViewHandle<EditorView>,
    xai_api_key_editor: ViewHandle<EditorView>,
    mistral_api_key_editor: ViewHandle<EditorView>,
    cohere_api_key_editor: ViewHandle<EditorView>,
    sakana_api_key_editor: ViewHandle<EditorView>,

    api_keys_enabled: SwitchStateHandle,
    can_use_warp_credits_with_byok: SwitchStateHandle,
    refresh_byok_models_button: ViewHandle<ActionButton>,
}

#[derive(Default)]
struct ProviderReadinessWidget;

struct ProviderReadinessCard {
    icon: Icon,
    title: String,
    status: String,
    detail: String,
}

impl ProviderReadinessCard {
    fn new(
        icon: Icon,
        title: impl Into<String>,
        status: impl Into<String>,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            icon,
            title: title.into(),
            status: status.into(),
            detail: detail.into(),
        }
    }
}

impl ProviderReadinessWidget {
    fn summarize_local_readiness(
        local_model_count: usize,
        local_ai_enabled: bool,
        detected_local_model_count: usize,
    ) -> (String, String) {
        if local_model_count > 0 {
            (
                "Ready".to_string(),
                format!("{local_model_count} local model entries are available in model pickers."),
            )
        } else if local_ai_enabled && detected_local_model_count > 0 {
            (
                "Refresh needed".to_string(),
                format!("{detected_local_model_count} models were detected on local servers. Refresh models to populate the picker."),
            )
        } else if local_ai_enabled {
            (
                "Setup needed".to_string(),
                "Local AI is enabled, but no local model entries are available yet.".to_string(),
            )
        } else {
            (
                "Off".to_string(),
                "Enable Local AI to route eligible requests to Ollama, llama.cpp, LM Studio, or another OpenAI-compatible local endpoint.".to_string(),
            )
        }
    }

    fn summarize_byok_readiness(
        api_keys_enabled: bool,
        byok_ready_count: usize,
        byok_setup_count: usize,
        key_count: usize,
    ) -> (String, String) {
        if !api_keys_enabled {
            (
                "Off".to_string(),
                "Enable API keys to use locally stored provider credentials without a hosted account.".to_string(),
            )
        } else if byok_ready_count > 0 {
            (
                "Ready".to_string(),
                format!("{byok_ready_count} BYOK model entries are ready; {key_count} provider key(s) are stored locally."),
            )
        } else if byok_setup_count > 0 || key_count > 0 {
            (
                "Setup needed".to_string(),
                "Provider templates or keys are present, but the BYOK model entry is not fully ready yet. Complete setup before using this provider directly.".to_string(),
            )
        } else {
            (
                "No keys".to_string(),
                "Add a provider key or quick-add a BYOK model from the catalog to use external providers directly.".to_string(),
            )
        }
    }

    fn summarize_cli_readiness(cli_count: usize) -> (String, String) {
        if cli_count > 0 {
            (
                "Ready".to_string(),
                format!("{cli_count} subscription CLI command(s) detected. CLI providers use their own authentication."),
            )
        } else {
            (
                "Optional".to_string(),
                "Install and authenticate Claude Code, Codex with ChatGPT sign-in, or Gemini CLI to add subscription-backed local command providers.".to_string(),
            )
        }
    }

    fn summarize_hosted_readiness(
        signed_in: bool,
        hosted_available: bool,
        cloud_escalation_enabled: bool,
    ) -> (String, String) {
        if !signed_in {
            (
                "Optional".to_string(),
                "Sign in only when you want hosted models, hosted cloud agents, or account-backed collaboration.".to_string(),
            )
        } else if hosted_available {
            let fallback = if cloud_escalation_enabled {
                "Cloud escalation fallback is enabled as the global default for BYOK errors."
            } else {
                "Cloud escalation fallback is off by global default unless a hosted model is selected."
            };
            ("Available".to_string(), fallback.to_string())
        } else {
            (
                "Credits needed".to_string(),
                "Hosted model requests need hosted credits or a plan change; local and BYOK paths can still work independently.".to_string(),
            )
        }
    }

    fn render_readiness_card(
        appearance: &Appearance,
        card: ProviderReadinessCard,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let title_color = styles::header_font_color(true, app);
        let detail_color = styles::description_font_color(true, app);

        let icon = Container::new(
            ConstrainedBox::new(card.icon.to_warpui_icon(title_color).finish())
                .with_width(16.)
                .with_height(16.)
                .finish(),
        )
        .finish();

        let title = Text::new_inline(card.title, appearance.ui_font_family(), CONTENT_FONT_SIZE)
            .with_color(title_color.into())
            .finish();
        let status = Text::new_inline(card.status, appearance.ui_font_family(), 12.)
            .with_color(appearance.theme().accent().into())
            .finish();
        let detail = appearance
            .ui_builder()
            .wrappable_text(card.detail, true)
            .with_style(UiComponentStyles {
                font_color: Some(detail_color.into()),
                ..Default::default()
            })
            .build()
            .finish();

        let header = Flex::row()
            .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(title)
            .with_child(status)
            .finish();

        Container::new(
            Flex::row()
                .with_spacing(10.)
                .with_cross_axis_alignment(CrossAxisAlignment::Start)
                .with_child(icon)
                .with_child(
                    Expanded::new(
                        1.,
                        Flex::column()
                            .with_spacing(4.)
                            .with_child(header)
                            .with_child(detail)
                            .finish(),
                    )
                    .finish(),
                )
                .finish(),
        )
        .with_uniform_padding(12.)
        .with_background(appearance.theme().surface_2())
        .with_border(Border::all(1.).with_border_fill(appearance.theme().outline()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
        .finish()
    }
}

fn is_local_ai_picker_model_id(model_id: &str) -> bool {
    model_id.starts_with("local:")
        || model_id.starts_with("ollama:")
        || model_id.starts_with("llama.cpp:")
        || model_id.starts_with("hermes-agent:")
}

impl SettingsWidget for ProviderReadinessWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        "provider readiness local byok api keys cli hosted cloud escalation fallback"
    }

    fn render(
        &self,
        _view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ai_settings = AISettings::as_ref(app);
        let llm_preferences = LLMPreferences::as_ref(app);

        let local_model_count = llm_preferences
            .get_base_llm_choices_for_agent_mode()
            .filter(|llm| is_local_ai_picker_model_id(&llm.id.to_string()))
            .count();
        let detected_local_model_count = llm_preferences
            .local_backend_statuses()
            .iter()
            .filter(|status| status.reachable)
            .map(|status| status.models.len())
            .sum::<usize>();
        let (local_status, local_detail) = Self::summarize_local_readiness(
            local_model_count,
            *ai_settings.local_ai_enabled.value(),
            detected_local_model_count,
        );

        let byok_choices = llm_preferences
            .get_base_llm_choices_for_agent_mode()
            .filter(|llm| {
                llm.id
                    .to_string()
                    .starts_with(PROVIDER_TEMPLATE_MODEL_PREFIX)
            })
            .collect_vec();
        let byok_ready_count = byok_choices
            .iter()
            .filter(|llm| llm.disable_reason.is_none())
            .count();
        let byok_setup_count = byok_choices
            .iter()
            .filter(|llm| matches!(llm.disable_reason, Some(DisableReason::ByokSetupIncomplete)))
            .count();
        let key_count = provider_key_count(ApiKeyManager::as_ref(app).keys());
        let (byok_status, byok_detail) = Self::summarize_byok_readiness(
            ai_settings.are_api_keys_enabled(),
            byok_ready_count,
            byok_setup_count,
            key_count,
        );

        let cli_count = ["claude", "codex", "gemini"]
            .into_iter()
            .filter(|binary| which::which(binary).is_ok())
            .count();
        let (cli_status, cli_detail) = Self::summarize_cli_readiness(cli_count);

        let signed_in = AuthStateProvider::as_ref(app).get().user_id().is_some();
        let hosted_available = AIRequestUsageModel::as_ref(app).has_any_ai_remaining(app);
        let cloud_escalation_enabled =
            ai_settings.are_api_keys_enabled() && *ai_settings.can_use_warp_credits_with_byok;
        let (hosted_status, hosted_detail) =
            Self::summarize_hosted_readiness(signed_in, hosted_available, cloud_escalation_enabled);

        Container::new(
            Flex::column()
                .with_child(render_separator(appearance))
                .with_child(
                    build_sub_header(
                        appearance,
                        "Provider readiness",
                        Some(styles::header_font_color(true, app)),
                    )
                    .with_padding_bottom(HEADER_PADDING)
                    .finish(),
                )
                .with_child(
                    Flex::column()
                        .with_spacing(8.)
                        .with_child(Self::render_readiness_card(
                            appearance,
                            ProviderReadinessCard::new(
                                Icon::Dataflow,
                                "Local models",
                                local_status,
                                local_detail,
                            ),
                            app,
                        ))
                        .with_child(Self::render_readiness_card(
                            appearance,
                            ProviderReadinessCard::new(
                                Icon::Key,
                                "BYOK providers",
                                byok_status,
                                byok_detail,
                            ),
                            app,
                        ))
                        .with_child(Self::render_readiness_card(
                            appearance,
                            ProviderReadinessCard::new(
                                Icon::Terminal,
                                "CLI providers",
                                cli_status,
                                cli_detail,
                            ),
                            app,
                        ))
                        .with_child(Self::render_readiness_card(
                            appearance,
                            ProviderReadinessCard::new(
                                Icon::OzCloud,
                                "Hosted cloud",
                                hosted_status,
                                hosted_detail,
                            ),
                            app,
                        ))
                        .finish(),
                )
                .finish(),
        )
        .with_margin_bottom(HEADER_PADDING)
        .finish()
    }
}

#[cfg(feature = "loom_browser_shell")]
#[derive(Default)]
struct BrowserShellProviderStatusWidget;

#[cfg(feature = "loom_browser_shell")]
impl BrowserShellProviderStatusWidget {
    fn status_items(app: &AppContext) -> Vec<BrowserShellStatusItem> {
        let ai_settings = AISettings::as_ref(app);
        let llm_preferences = LLMPreferences::as_ref(app);
        let active_model = llm_preferences.get_active_base_model(app, None);

        let local_model_count = llm_preferences
            .get_base_llm_choices_for_agent_mode()
            .filter(|llm| is_local_ai_picker_model_id(&llm.id.to_string()))
            .count();
        let detected_local_model_count = llm_preferences
            .local_backend_statuses()
            .iter()
            .filter(|status| status.reachable)
            .map(|status| status.models.len())
            .sum::<usize>();
        let (local_status, _) = ProviderReadinessWidget::summarize_local_readiness(
            local_model_count,
            *ai_settings.local_ai_enabled.value(),
            detected_local_model_count,
        );

        let byok_choices = llm_preferences
            .get_base_llm_choices_for_agent_mode()
            .filter(|llm| {
                llm.id
                    .to_string()
                    .starts_with(PROVIDER_TEMPLATE_MODEL_PREFIX)
            })
            .collect_vec();
        let byok_ready_count = byok_choices
            .iter()
            .filter(|llm| llm.disable_reason.is_none())
            .count();
        let byok_setup_count = byok_choices
            .iter()
            .filter(|llm| matches!(llm.disable_reason, Some(DisableReason::ByokSetupIncomplete)))
            .count();
        let (byok_status, _) = ProviderReadinessWidget::summarize_byok_readiness(
            ai_settings.are_api_keys_enabled(),
            byok_ready_count,
            byok_setup_count,
            provider_key_count(ApiKeyManager::as_ref(app).keys()),
        );

        let cli_count = ["claude", "codex", "gemini"]
            .into_iter()
            .filter(|binary| which::which(binary).is_ok())
            .count();
        let (cli_status, _) = ProviderReadinessWidget::summarize_cli_readiness(cli_count);

        let signed_in = AuthStateProvider::as_ref(app).get().user_id().is_some();
        let hosted_available = AIRequestUsageModel::as_ref(app).has_any_ai_remaining(app);
        let cloud_escalation_enabled =
            ai_settings.are_api_keys_enabled() && *ai_settings.can_use_warp_credits_with_byok;
        let (hosted_status, _) = ProviderReadinessWidget::summarize_hosted_readiness(
            signed_in,
            hosted_available,
            cloud_escalation_enabled,
        );

        vec![
            BrowserShellStatusItem::new(
                "active-ai-route",
                "Active",
                if active_model.disable_reason.is_none() {
                    BrowserShellStatusSeverity::Ready
                } else {
                    BrowserShellStatusSeverity::Warning
                },
            )
            .with_resource(LoomResource::new(
                LoomResourceKind::Model,
                active_model.display_name.clone(),
                format!("model://{}", active_model.id),
            )),
            BrowserShellStatusItem::new(
                "local-ai-readiness",
                "Local",
                Self::severity_for_status(&local_status),
            )
            .with_resource(LoomResource::new(
                LoomResourceKind::Model,
                local_status,
                "model://local",
            )),
            BrowserShellStatusItem::new(
                "byok-readiness",
                "BYOK",
                Self::severity_for_status(&byok_status),
            )
            .with_resource(LoomResource::new(
                LoomResourceKind::Model,
                byok_status,
                "model://byok",
            )),
            BrowserShellStatusItem::new(
                "cli-provider-readiness",
                "CLI",
                Self::severity_for_status(&cli_status),
            )
            .with_resource(LoomResource::new(
                LoomResourceKind::Model,
                cli_status,
                "model://cli",
            )),
            BrowserShellStatusItem::new(
                "hosted-readiness",
                "Cloud",
                Self::severity_for_status(&hosted_status),
            )
            .with_resource(LoomResource::new(
                LoomResourceKind::Model,
                hosted_status,
                "model://hosted",
            )),
        ]
    }

    fn severity_for_status(status: &str) -> BrowserShellStatusSeverity {
        match status {
            "Ready" | "Available" => BrowserShellStatusSeverity::Ready,
            "Setup needed" | "Refresh needed" | "No keys" | "Credits needed" => {
                BrowserShellStatusSeverity::Warning
            }
            "Off" | "Optional" => BrowserShellStatusSeverity::Neutral,
            _ => BrowserShellStatusSeverity::Neutral,
        }
    }

    fn severity_color(
        severity: BrowserShellStatusSeverity,
        appearance: &Appearance,
    ) -> warpui::color::ColorU {
        match severity {
            BrowserShellStatusSeverity::Neutral => appearance
                .theme()
                .sub_text_color(appearance.theme().surface_1())
                .into_solid(),
            BrowserShellStatusSeverity::Ready => {
                appearance.theme().terminal_colors().normal.green.into()
            }
            BrowserShellStatusSeverity::Running => appearance.theme().accent().into_solid(),
            BrowserShellStatusSeverity::Warning => {
                appearance.theme().terminal_colors().normal.yellow.into()
            }
            BrowserShellStatusSeverity::Error => appearance.theme().ui_error_color().into(),
        }
    }

    fn render_chip(
        item: &BrowserShellStatusItem,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let status = item
            .resource
            .as_ref()
            .map(|resource| resource.display.clone())
            .unwrap_or_else(|| "Unknown".to_string());
        let color = Self::severity_color(item.severity, appearance);
        let dot = Container::new(
            ConstrainedBox::new(warpui::elements::Empty::new().finish())
                .with_width(7.)
                .with_height(7.)
                .finish(),
        )
        .with_background(Fill::Solid(color))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(999.)))
        .finish();

        let title = Text::new_inline(
            item.label.clone(),
            appearance.ui_font_family(),
            CONTENT_FONT_SIZE,
        )
        .with_color(styles::header_font_color(true, app).into())
        .with_style(Properties::default().weight(Weight::Semibold))
        .finish();
        let status = Text::new(status, appearance.ui_font_family(), CONTENT_FONT_SIZE)
            .with_color(styles::description_font_color(true, app).into())
            .soft_wrap(true)
            .finish();

        Container::new(
            Flex::row()
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_spacing(8.)
                .with_child(dot)
                .with_child(
                    Expanded::new(
                        1.,
                        Flex::column()
                            .with_spacing(2.)
                            .with_child(title)
                            .with_child(status)
                            .finish(),
                    )
                    .finish(),
                )
                .finish(),
        )
        .with_uniform_padding(10.)
        .with_background(appearance.theme().surface_1())
        .with_border(Border::all(1.).with_border_fill(appearance.theme().outline()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
        .finish()
    }
}

#[cfg(feature = "loom_browser_shell")]
impl SettingsWidget for BrowserShellProviderStatusWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        "browser shell provider status active route local byok cli hosted"
    }

    fn should_render(&self, _app: &AppContext) -> bool {
        FeatureFlag::LoomBrowserShell.is_enabled()
    }

    fn render(
        &self,
        _view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let items = Self::status_items(app);
        let mut row = Flex::row().with_spacing(8.);
        for item in &items {
            row.add_child(Expanded::new(1., Self::render_chip(item, appearance, app)).finish());
        }

        Container::new(
            Flex::column()
                .with_spacing(8.)
                .with_child(
                    Text::new_inline(
                        "Browser shell provider status",
                        appearance.ui_font_family(),
                        CONTENT_FONT_SIZE,
                    )
                    .with_color(styles::header_font_color(true, app).into())
                    .with_style(Properties::default().weight(Weight::Semibold))
                    .finish(),
                )
                .with_child(row.finish())
                .finish(),
        )
        .with_margin_bottom(HEADER_PADDING)
        .finish()
    }
}

fn provider_key_count(keys: &ApiKeys) -> usize {
    [
        keys.openai.as_ref(),
        keys.nvidia.as_ref(),
        keys.anthropic.as_ref(),
        keys.google.as_ref(),
        keys.ollama.as_ref(),
        keys.open_router.as_ref(),
        keys.deepseek.as_ref(),
        keys.groq.as_ref(),
        keys.together.as_ref(),
        keys.qwen.as_ref(),
        keys.xai.as_ref(),
        keys.mistral.as_ref(),
        keys.cohere.as_ref(),
        keys.sakana.as_ref(),
    ]
    .into_iter()
    .filter(|key| key.is_some())
    .count()
        + keys.custom.len()
}

impl ApiKeysWidget {
    fn new(ctx: &mut ViewContext<<Self as SettingsWidget>::View>) -> Self {
        let api_keys_enabled = AISettings::as_ref(ctx).are_api_keys_enabled();

        let ApiKeys {
            openai: openai_key,
            nvidia: nvidia_key,
            anthropic: anthropic_key,
            google: google_key,
            ollama: ollama_key,
            open_router: open_router_key,
            deepseek: deepseek_key,
            groq: groq_key,
            together: together_key,
            qwen: qwen_key,
            xai: xai_key,
            mistral: mistral_key,
            cohere: cohere_key,
            sakana: sakana_key,
            ..
        } = ApiKeyManager::as_ref(ctx).keys().clone();

        // A helper macro to create and configure an API key editor.  This avoids a lot
        // of code duplication and ensures consistency between the editors.
        macro_rules! create_api_key_editor {
            ($editor:ident, $key:ident, $set_func:ident, $placeholder:literal) => {
                let $editor = ctx.add_typed_action_view(move |ctx| {
                    let appearance = Appearance::handle(ctx).as_ref(ctx);
                    let options = SingleLineEditorOptions {
                        is_password: true,
                        text: TextOptions {
                            font_size_override: Some(appearance.ui_font_size()),
                            font_family_override: Some(appearance.monospace_font_family()),
                            text_colors_override: Some(TextColors {
                                default_color: appearance.theme().active_ui_text_color(),
                                disabled_color: appearance.theme().disabled_ui_text_color(),
                                hint_color: appearance.theme().disabled_ui_text_color(),
                            }),
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    let mut editor = EditorView::single_line(options, ctx);
                    editor.set_placeholder_text($placeholder, ctx);
                    if let Some(key) = &$key {
                        editor.set_buffer_text(key, ctx);
                    }
                    editor
                });
                AISettingsPageView::update_editor_interaction_state(
                    $editor.clone(),
                    api_keys_enabled,
                    ctx,
                );
                ctx.subscribe_to_view(&$editor, |_, $editor, event, ctx| {
                    if matches!(event, EditorEvent::Blurred | EditorEvent::Enter) {
                        let buffer_text = $editor.as_ref(ctx).buffer_text(ctx);
                        let key = buffer_text.is_empty().not().then_some(buffer_text);
                        ApiKeyManager::handle(ctx).update(ctx, |model, ctx| {
                            model.$set_func(key, ctx);
                        });
                    }
                });
                let editor_clone = $editor.clone();
                ctx.subscribe_to_model(&AISettings::handle(ctx), move |_, settings, event, ctx| {
                    if matches!(event, AISettingsChangedEvent::ApiKeysEnabled { .. }) {
                        AISettingsPageView::update_editor_interaction_state(
                            editor_clone.clone(),
                            settings.as_ref(ctx).are_api_keys_enabled(),
                            ctx,
                        );
                        ctx.notify();
                    }
                })
            };
        }

        create_api_key_editor!(openai_api_key_editor, openai_key, set_openai_key, "sk-...");
        create_api_key_editor!(
            nvidia_api_key_editor,
            nvidia_key,
            set_nvidia_key,
            "nvapi-..."
        );
        create_api_key_editor!(
            anthropic_api_key_editor,
            anthropic_key,
            set_anthropic_key,
            "sk-ant-..."
        );
        create_api_key_editor!(
            google_api_key_editor,
            google_key,
            set_google_key,
            "AIzaSy..."
        );
        create_api_key_editor!(
            ollama_api_key_editor,
            ollama_key,
            set_ollama_key,
            "ollama-..."
        );
        create_api_key_editor!(
            open_router_api_key_editor,
            open_router_key,
            set_open_router_key,
            "sk-or-..."
        );
        create_api_key_editor!(
            deepseek_api_key_editor,
            deepseek_key,
            set_deepseek_key,
            "sk-..."
        );
        create_api_key_editor!(groq_api_key_editor, groq_key, set_groq_key, "gsk_...");
        create_api_key_editor!(
            together_api_key_editor,
            together_key,
            set_together_key,
            "tok_..."
        );
        create_api_key_editor!(
            qwen_api_key_editor,
            qwen_key,
            set_qwen_key,
            "sk-... or sk-sp-..."
        );
        create_api_key_editor!(xai_api_key_editor, xai_key, set_xai_key, "xai-...");
        create_api_key_editor!(mistral_api_key_editor, mistral_key, set_mistral_key, "...");
        create_api_key_editor!(cohere_api_key_editor, cohere_key, set_cohere_key, "...");
        create_api_key_editor!(sakana_api_key_editor, sakana_key, set_sakana_key, "...");

        let refresh_byok_models_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Refresh models", SecondaryTheme)
                .with_icon(Icon::RefreshCw04)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(AISettingsPageAction::RefreshByokModels);
                })
        });
        refresh_byok_models_button.update(ctx, |button, ctx| {
            button.set_disabled(!api_keys_enabled, ctx);
        });

        let refresh_byok_models_button_clone = refresh_byok_models_button.clone();
        ctx.subscribe_to_model(&AISettings::handle(ctx), move |_, _, event, ctx| {
            if matches!(event, AISettingsChangedEvent::ApiKeysEnabled { .. }) {
                refresh_byok_models_button_clone.update(ctx, |button, ctx| {
                    button.set_disabled(!AISettings::as_ref(ctx).are_api_keys_enabled(), ctx);
                });
                ctx.notify();
            }
        });

        let refresh_byok_models_button_clone = refresh_byok_models_button.clone();
        ctx.subscribe_to_model(&LLMPreferences::handle(ctx), move |_, _, event, ctx| {
            if matches!(event, LLMPreferencesEvent::UpdatedAvailableLLMs) {
                refresh_byok_models_button_clone.update(ctx, |button, ctx| {
                    button.set_label("Models refreshed", ctx);
                    button.set_icon(Some(Icon::Check), ctx);
                    button.set_disabled(!AISettings::as_ref(ctx).are_api_keys_enabled(), ctx);
                });
                let refresh_byok_models_button_clone = refresh_byok_models_button_clone.clone();
                ctx.spawn(
                    async {
                        warpui::r#async::Timer::after(std::time::Duration::from_secs(2)).await
                    },
                    move |_, _, ctx| {
                        refresh_byok_models_button_clone.update(ctx, |button, ctx| {
                            button.set_label("Refresh models", ctx);
                            button.set_icon(Some(Icon::RefreshCw04), ctx);
                            button
                                .set_disabled(!AISettings::as_ref(ctx).are_api_keys_enabled(), ctx);
                        });
                        ctx.notify();
                    },
                );
                ctx.notify();
            }
        });

        Self {
            openai_api_key_editor,
            nvidia_api_key_editor,
            anthropic_api_key_editor,
            google_api_key_editor,
            ollama_api_key_editor,
            open_router_api_key_editor,
            deepseek_api_key_editor,
            groq_api_key_editor,
            together_api_key_editor,
            qwen_api_key_editor,
            xai_api_key_editor,
            mistral_api_key_editor,
            cohere_api_key_editor,
            sakana_api_key_editor,

            api_keys_enabled: Default::default(),
            can_use_warp_credits_with_byok: Default::default(),
            refresh_byok_models_button,
        }
    }

    fn render_byok_available_models_section(
        &self,
        view: &AISettingsPageView,
        appearance: &Appearance,
        app: &AppContext,
        api_keys_enabled: bool,
    ) -> Box<dyn Element> {
        let api_keys = ApiKeyManager::as_ref(app).keys();
        let mut templates = provider_templates::load_provider_templates(app)
            .into_iter()
            .filter(|template| {
                template.kind == ProviderTemplateKind::ApiKey && template.protocol.is_some()
            })
            .collect_vec();
        templates.sort_by(|a, b| {
            a.provider_name
                .cmp(&b.provider_name)
                .then_with(|| a.model_name.cmp(&b.model_name))
                .then_with(|| a.model_id.cmp(&b.model_id))
        });
        let mut provider_counts = HashMap::new();
        templates.retain(|template| {
            let count = provider_counts
                .entry(template.provider_id.clone())
                .or_insert(0usize);
            if *count >= 100 {
                return false;
            }
            *count += 1;
            true
        });

        let ready_count = templates
            .iter()
            .filter(|template| provider_template_is_ready(template, api_keys, api_keys_enabled))
            .count();
        let total_count = templates.len();
        let title = Text::new_inline(
            "Available BYOK models",
            appearance.ui_font_family(),
            CONTENT_FONT_SIZE,
        )
        .with_color(styles::header_font_color(api_keys_enabled, app).into())
        .with_style(Properties::default().weight(Weight::Semibold))
        .finish();
        let header = Flex::row()
            .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(title)
            .with_child(ChildView::new(&self.refresh_byok_models_button).finish())
            .finish();

        let mut column = Flex::column().with_spacing(8.).with_child(header);
        if let Some(feedback) =
            view.render_operation_feedback(&AISettingsOperation::ByokModelRefresh, appearance)
        {
            column.add_child(feedback);
        }

        if templates.is_empty() {
            let detail = if !api_keys_enabled {
                "Enable API keys to discover provider model lists and add BYOK entries to model pickers."
            } else if !api_keys.has_any_key() {
                "Add at least one provider API key, or start Ollama locally and refresh models to poll its unauthenticated model list."
            } else {
                "No BYOK models have been discovered yet. Refresh models to poll providers with saved keys, or add a model from the catalog."
            };
            column.add_child(ModelCatalogView::render_status_card(
                appearance,
                Icon::Key,
                "No BYOK models available",
                detail,
                if api_keys_enabled {
                    BridgeCardTone::Neutral
                } else {
                    BridgeCardTone::Warn
                },
                Some("BYOK".to_string()),
                None,
                app,
            ));
            return column.finish();
        }

        let summary = if total_count == 1 {
            format!("{ready_count} of 1 BYOK model is ready.")
        } else {
            format!("{ready_count} of {total_count} BYOK models are ready.")
        };
        column.add_child(render_ai_setting_description(
            summary,
            api_keys_enabled,
            app,
        ));

        for template in templates.iter().take(12) {
            let is_ready = provider_template_is_ready(template, api_keys, api_keys_enabled);
            let mut detail_parts = vec![template.model_id.clone()];
            if let Some(protocol) = template.protocol {
                detail_parts.push(protocol.label().to_string());
            }
            if let Some(endpoint) = &template.endpoint {
                detail_parts.push(endpoint.clone());
            }
            detail_parts.extend(provider_template_readiness_parts(
                template,
                api_keys,
                api_keys_enabled,
            ));

            column.add_child(ModelCatalogView::render_status_card(
                appearance,
                if is_ready {
                    Icon::CheckCircleBroken
                } else {
                    Icon::AlertCircle
                },
                format!("{} - {}", template.provider_name, template.model_name),
                detail_parts.join(" - "),
                if is_ready {
                    BridgeCardTone::Success
                } else {
                    BridgeCardTone::Warn
                },
                Some(if is_ready {
                    "Ready".to_string()
                } else {
                    "Setup needed".to_string()
                }),
                None,
                app,
            ));
        }

        if total_count > 12 {
            column.add_child(ModelCatalogView::render_status_card(
                appearance,
                Icon::Dataflow,
                "More BYOK models available",
                format!(
                    "{} additional discovered models are saved locally.",
                    total_count - 12
                ),
                BridgeCardTone::Neutral,
                Some("More".to_string()),
                None,
                app,
            ));
        }

        column.finish()
    }

    fn render_api_keys_section(
        &self,
        view: &AISettingsPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_enabled = ai_settings.are_api_keys_enabled();

        let mut column = Flex::column()
            .with_spacing(16.)
            .with_child(render_ai_setting_toggle::<ApiKeysEnabled>(
                "Enable API keys",
                AISettingsPageAction::ToggleApiKeysEnabled,
                is_enabled,
                true,
                self.api_keys_enabled.clone(),
                &view.local_only_icon_tooltip_states,
                app,
            ))
            .with_child(
                Container::new(
                    render_ai_setting_description(
                "Use your own API keys from model providers for the Loom Agent. API keys are stored locally and never synced to the cloud. Using auto models or models from providers you have not provided API keys for may consume hosted credits when cloud escalation fallback is enabled. Explicitly selected hosted models still work when this fallback is off. Profiles can override the global fallback default.",
                        is_enabled,
                        app,
                    ))
                // Remove the bottom margin of the description so that it doesn't
                // create extra space between the description and the API key inputs.
                .with_margin_bottom(-styles::DESCRIPTION_MARGIN_BOTTOM).finish()
            );

        /// Helper function to render the UI for an API key input field.
        fn render_api_key_input(
            appearance: &Appearance,
            label: &'static str,
            editor: ViewHandle<EditorView>,
            is_enabled: bool,
            app: &AppContext,
        ) -> Box<dyn Element> {
            let padding = Some(Coords {
                top: 10.,
                bottom: 10.,
                left: 16.,
                right: 16.,
            });
            let editor_style = UiComponentStyles {
                padding,
                background: Some(appearance.theme().surface_2().into()),
                ..Default::default()
            };

            let label = Text::new_inline(label, appearance.ui_font_family(), CONTENT_FONT_SIZE)
                .with_color(styles::header_font_color(is_enabled, app).into())
                .finish();

            let input = appearance
                .ui_builder()
                .text_input(editor)
                .with_style(editor_style)
                .build()
                .finish();

            Flex::column()
                .with_spacing(8.)
                .with_child(label)
                .with_child(input)
                .finish()
        }

        column.add_child(render_api_key_input(
            appearance,
            "OpenAI API Key",
            self.openai_api_key_editor.clone(),
            is_enabled,
            app,
        ));
        column.add_child(render_api_key_input(
            appearance,
            "NVIDIA API Key",
            self.nvidia_api_key_editor.clone(),
            is_enabled,
            app,
        ));
        column.add_child(render_api_key_input(
            appearance,
            "Anthropic API Key",
            self.anthropic_api_key_editor.clone(),
            is_enabled,
            app,
        ));
        column.add_child(render_api_key_input(
            appearance,
            "Google API Key",
            self.google_api_key_editor.clone(),
            is_enabled,
            app,
        ));
        column.add_child(render_api_key_input(
            appearance,
            "Ollama API Key",
            self.ollama_api_key_editor.clone(),
            is_enabled,
            app,
        ));
        column.add_child(render_api_key_input(
            appearance,
            "OpenRouter API Key",
            self.open_router_api_key_editor.clone(),
            is_enabled,
            app,
        ));
        column.add_child(render_api_key_input(
            appearance,
            "DeepSeek API Key",
            self.deepseek_api_key_editor.clone(),
            is_enabled,
            app,
        ));
        column.add_child(render_api_key_input(
            appearance,
            "Groq API Key",
            self.groq_api_key_editor.clone(),
            is_enabled,
            app,
        ));
        column.add_child(render_api_key_input(
            appearance,
            "Together API Key",
            self.together_api_key_editor.clone(),
            is_enabled,
            app,
        ));
        column.add_child(render_api_key_input(
            appearance,
            "Alibaba / Qwen API Key (standard or Coding Plan)",
            self.qwen_api_key_editor.clone(),
            is_enabled,
            app,
        ));
        column.add_child(render_api_key_input(
            appearance,
            "xAI API Key",
            self.xai_api_key_editor.clone(),
            is_enabled,
            app,
        ));
        column.add_child(render_api_key_input(
            appearance,
            "Mistral API Key",
            self.mistral_api_key_editor.clone(),
            is_enabled,
            app,
        ));
        column.add_child(render_api_key_input(
            appearance,
            "Cohere API Key",
            self.cohere_api_key_editor.clone(),
            is_enabled,
            app,
        ));
        column.add_child(render_api_key_input(
            appearance,
            "Sakana (Fugu) API Key",
            self.sakana_api_key_editor.clone(),
            is_enabled,
            app,
        ));
        column.add_child(
            self.render_byok_available_models_section(view, appearance, app, is_enabled),
        );

        column.finish()
    }

    fn render_can_use_warp_credits_with_byok_toggle(
        &self,
        view: &AISettingsPageView,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ai_settings = AISettings::as_ref(app);

        let toggle = render_ai_setting_toggle::<CanUseWarpCreditsWithByok>(
            "Cloud escalation fallback default",
            AISettingsPageAction::ToggleCanUseWarpCreditsWithByok,
            *ai_settings.can_use_warp_credits_with_byok,
            ai_settings.are_api_keys_enabled(),
            self.can_use_warp_credits_with_byok.clone(),
            &view.local_only_icon_tooltip_states,
            app,
        );

        let description = render_ai_setting_description(
            "When enabled, BYOK requests may escalate to a hosted model after a provider error unless the active profile overrides this default. This does not disable explicitly selected hosted models. Loom shows hosted credit usage separately from local and BYOK setup.",
            ai_settings.are_api_keys_enabled(),
            app,
        );

        Flex::column()
            .with_child(toggle)
            .with_child(description)
            .finish()
    }
}

impl SettingsWidget for ApiKeysWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        "api keys bring your own byo openai nvidia nim anthropic google claude gemini gpt openrouter deepseek groq together alibaba qwen dashscope xai mistral cohere sakana fugu custom generic openai-compatible"
    }

    fn render(
        &self,
        view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_any_ai_enabled = ai_settings.is_any_ai_enabled(app);
        let api_keys_enabled = ai_settings.are_api_keys_enabled();

        let mut column = Flex::column()
            .with_child(render_separator(appearance))
            .with_child(
                build_sub_header(
                    appearance,
                    "API Keys",
                    Some(styles::header_font_color(is_any_ai_enabled, app)),
                )
                .with_padding_bottom(HEADER_PADDING)
                .finish(),
            )
            .with_child(self.render_api_keys_section(view, appearance, app));

        if api_keys_enabled {
            column.add_child(
                Container::new(self.render_can_use_warp_credits_with_byok_toggle(view, app))
                    .with_margin_top(16.)
                    .finish(),
            );
        }

        Container::new(column.finish())
            .with_margin_bottom(HEADER_PADDING)
            .finish()
    }
}

struct ModelCatalogWidget {
    catalog_view: ViewHandle<ModelCatalogView>,
}

impl ModelCatalogWidget {
    fn new(ctx: &mut ViewContext<<Self as SettingsWidget>::View>) -> Self {
        let catalog_view = ctx.add_view(ModelCatalogView::new);
        ctx.subscribe_to_view(&catalog_view, |me, _, event, ctx| match event {
            ModelCatalogViewEvent::ManualProviderAdded(id) => {
                me.maybe_prompt_set_default_model_for_new_model(id.clone(), ctx);
            }
        });
        Self { catalog_view }
    }
}

impl SettingsWidget for ModelCatalogWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        "model catalog models.dev provider quick add byok openai anthropic google ollama"
    }

    fn render(
        &self,
        _view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let is_any_ai_enabled = AISettings::as_ref(app).is_any_ai_enabled(app);

        Container::new(
            Flex::column()
                .with_child(render_separator(appearance))
                .with_child(
                    build_sub_header(
                        appearance,
                        "Model catalog",
                        Some(styles::header_font_color(is_any_ai_enabled, app)),
                    )
                    .with_padding_bottom(HEADER_PADDING)
                    .finish(),
                )
                .with_child(ChildView::new(&self.catalog_view).finish())
                .finish(),
        )
        .with_margin_bottom(HEADER_PADDING)
        .finish()
    }
}

#[derive(Debug, Clone, PartialEq)]
enum ModelCatalogAction {
    RefreshCatalog,
    UseTopCatalogResult,
    SaveManualProvider,
    ClearManualProviderForm,
    EditManualProvider(String),
    RemoveSavedTemplate(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ModelCatalogLoadState {
    Loading,
    LoadedFromCache,
    LoadedFromNetwork,
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BridgeCardTone {
    Engage,
    Success,
    Info,
    Warn,
    Error,
    Neutral,
}

struct ModelCatalogView {
    search_editor: ViewHandle<EditorView>,
    refresh_button: ViewHandle<ActionButton>,
    quick_add_button: ViewHandle<ActionButton>,
    manual_provider_name_editor: ViewHandle<EditorView>,
    manual_model_id_editor: ViewHandle<EditorView>,
    manual_endpoint_editor: ViewHandle<EditorView>,
    manual_api_key_editor: ViewHandle<EditorView>,
    save_manual_button: ViewHandle<ActionButton>,
    clear_manual_button: ViewHandle<ActionButton>,
    catalog: Option<ModelsDevCatalog>,
    search_query: String,
    load_state: ModelCatalogLoadState,
    quick_add_message: Option<String>,
    manual_provider_message: Option<String>,
    editing_manual_template_id: Option<String>,
    saved_templates: Vec<ProviderTemplate>,
    edit_template_buttons: HashMap<String, ViewHandle<ActionButton>>,
    remove_template_buttons: HashMap<String, ViewHandle<ActionButton>>,
}

impl ModelCatalogView {
    fn new(ctx: &mut ViewContext<Self>) -> Self {
        let search_editor = ctx.add_typed_action_view(|ctx| {
            let appearance = Appearance::as_ref(ctx);
            let options = SingleLineEditorOptions {
                max_buffer_len: Some(160),
                text: TextOptions {
                    font_size_override: Some(appearance.ui_font_size()),
                    font_family_override: Some(appearance.ui_font_family()),
                    text_colors_override: Some(TextColors {
                        default_color: appearance.theme().active_ui_text_color(),
                        disabled_color: appearance.theme().disabled_ui_text_color(),
                        hint_color: appearance.theme().disabled_ui_text_color(),
                    }),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text("Search providers or models", ctx);
            editor
        });

        let refresh_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Refresh catalog", SecondaryTheme)
                .with_icon(Icon::RefreshCw04)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(ModelCatalogAction::RefreshCatalog);
                })
        });
        let quick_add_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Use result", SecondaryTheme)
                .with_icon(Icon::Check)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(ModelCatalogAction::UseTopCatalogResult);
                })
        });
        quick_add_button.update(ctx, |button, ctx| {
            button.set_disabled(true, ctx);
        });

        let manual_provider_name_editor =
            Self::new_manual_editor("Provider name", "Custom provider", false, ctx);
        let manual_model_id_editor =
            Self::new_manual_editor("Model ID", "provider/model-name", false, ctx);
        let manual_endpoint_editor =
            Self::new_manual_editor("Base URL", "https://example.com/v1", false, ctx);
        let manual_api_key_editor = Self::new_manual_editor("API key", "provider key", true, ctx);

        let save_manual_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Save provider", PrimaryTheme)
                .with_icon(Icon::Check)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(ModelCatalogAction::SaveManualProvider);
                })
        });
        save_manual_button.update(ctx, |button, ctx| {
            button.set_disabled(true, ctx);
        });
        let clear_manual_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Clear", SecondaryTheme)
                .with_icon(Icon::RefreshCw04)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(ModelCatalogAction::ClearManualProviderForm);
                })
        });

        ctx.subscribe_to_view(&search_editor, |view, editor, event, ctx| {
            if matches!(event, EditorEvent::Edited(_)) {
                view.search_query = editor.as_ref(ctx).buffer_text(ctx);
                view.update_quick_add_button(ctx);
                ctx.notify();
            }
        });

        for editor in [
            manual_provider_name_editor.clone(),
            manual_model_id_editor.clone(),
            manual_endpoint_editor.clone(),
            manual_api_key_editor.clone(),
        ] {
            ctx.subscribe_to_view(&editor, |view, _, event, ctx| {
                if matches!(
                    event,
                    EditorEvent::Edited(_) | EditorEvent::Blurred | EditorEvent::Enter
                ) {
                    view.update_manual_provider_buttons(ctx);
                    if matches!(event, EditorEvent::Edited(_)) {
                        view.manual_provider_message = None;
                    }
                    ctx.notify();
                }
            });
        }

        ctx.subscribe_to_model(&LLMPreferences::handle(ctx), |view, _, event, ctx| {
            if matches!(event, LLMPreferencesEvent::UpdatedAvailableLLMs) {
                view.saved_templates = provider_templates::load_provider_templates(ctx);
                view.rebuild_saved_template_buttons(ctx);
                ctx.notify();
            }
        });

        ctx.spawn(
            async move { models_dev::read_cached_catalog(&models_dev::default_cache_root()).await },
            |view, result, ctx| {
                match result {
                    Ok(Some(catalog)) => {
                        view.catalog = Some(catalog);
                        view.load_state = ModelCatalogLoadState::LoadedFromCache;
                    }
                    Ok(None) => {
                        view.load_state = ModelCatalogLoadState::Failed(
                            "No cached models.dev catalog is available yet. Refresh when online to load provider metadata."
                                .to_string(),
                        );
                    }
                    Err(error) => {
                        view.load_state = ModelCatalogLoadState::Failed(format!(
                            "Could not read cached catalog: {error}"
                        ));
                    }
                }
                view.update_refresh_button(ctx);
                view.update_quick_add_button(ctx);
                ctx.notify();
            },
        );

        let mut view = Self {
            search_editor,
            refresh_button,
            quick_add_button,
            manual_provider_name_editor,
            manual_model_id_editor,
            manual_endpoint_editor,
            manual_api_key_editor,
            save_manual_button,
            clear_manual_button,
            catalog: None,
            search_query: String::new(),
            load_state: ModelCatalogLoadState::Loading,
            quick_add_message: None,
            manual_provider_message: None,
            editing_manual_template_id: None,
            saved_templates: provider_templates::load_provider_templates(ctx),
            edit_template_buttons: HashMap::new(),
            remove_template_buttons: HashMap::new(),
        };
        view.update_refresh_button(ctx);
        view.rebuild_saved_template_buttons(ctx);
        view.update_manual_provider_buttons(ctx);
        view
    }

    fn new_manual_editor(
        _label: &str,
        placeholder: &str,
        is_password: bool,
        ctx: &mut ViewContext<Self>,
    ) -> ViewHandle<EditorView> {
        ctx.add_typed_action_view(move |ctx| {
            let appearance = Appearance::as_ref(ctx);
            let options = SingleLineEditorOptions {
                is_password,
                max_buffer_len: Some(240),
                text: TextOptions {
                    font_size_override: Some(appearance.ui_font_size()),
                    font_family_override: Some(appearance.monospace_font_family()),
                    text_colors_override: Some(TextColors {
                        default_color: appearance.theme().active_ui_text_color(),
                        disabled_color: appearance.theme().disabled_ui_text_color(),
                        hint_color: appearance.theme().disabled_ui_text_color(),
                    }),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text(placeholder, ctx);
            editor
        })
    }

    fn editor_text(editor: &ViewHandle<EditorView>, ctx: &AppContext) -> String {
        editor.as_ref(ctx).buffer_text(ctx)
    }

    fn manual_provider_form_is_complete(&self, ctx: &AppContext) -> bool {
        !Self::editor_text(&self.manual_provider_name_editor, ctx)
            .trim()
            .is_empty()
            && !Self::editor_text(&self.manual_model_id_editor, ctx)
                .trim()
                .is_empty()
            && !Self::editor_text(&self.manual_endpoint_editor, ctx)
                .trim()
                .is_empty()
            && !Self::editor_text(&self.manual_api_key_editor, ctx)
                .trim()
                .is_empty()
    }

    fn manual_provider_form_has_content(&self, ctx: &AppContext) -> bool {
        [
            Self::editor_text(&self.manual_provider_name_editor, ctx),
            Self::editor_text(&self.manual_model_id_editor, ctx),
            Self::editor_text(&self.manual_endpoint_editor, ctx),
            Self::editor_text(&self.manual_api_key_editor, ctx),
        ]
        .into_iter()
        .any(|value| !value.trim().is_empty())
            || self.editing_manual_template_id.is_some()
    }

    fn update_manual_provider_buttons(&self, ctx: &mut ViewContext<Self>) {
        let is_complete = self.manual_provider_form_is_complete(ctx);
        let has_content = self.manual_provider_form_has_content(ctx);
        let save_label = if self.editing_manual_template_id.is_some() {
            "Update provider"
        } else {
            "Save provider"
        };

        self.save_manual_button.update(ctx, |button, ctx| {
            button.set_disabled(!is_complete, ctx);
            button.set_label(save_label, ctx);
        });
        self.clear_manual_button.update(ctx, |button, ctx| {
            button.set_disabled(!has_content, ctx);
        });
    }

    fn set_manual_provider_form(
        &mut self,
        provider_name: &str,
        model_id: &str,
        endpoint: &str,
        api_key: &str,
        editing_template_id: Option<String>,
        ctx: &mut ViewContext<Self>,
    ) {
        self.manual_provider_name_editor.update(ctx, |editor, ctx| {
            editor.set_buffer_text(provider_name, ctx);
        });
        self.manual_model_id_editor.update(ctx, |editor, ctx| {
            editor.set_buffer_text(model_id, ctx);
        });
        self.manual_endpoint_editor.update(ctx, |editor, ctx| {
            editor.set_buffer_text(endpoint, ctx);
        });
        self.manual_api_key_editor.update(ctx, |editor, ctx| {
            editor.set_buffer_text(api_key, ctx);
        });
        self.editing_manual_template_id = editing_template_id;
        self.manual_provider_message = None;
        self.update_manual_provider_buttons(ctx);
    }

    fn clear_manual_provider_form(&mut self, ctx: &mut ViewContext<Self>) {
        self.set_manual_provider_form("", "", "", "", None, ctx);
    }

    fn rebuild_saved_template_buttons(&mut self, ctx: &mut ViewContext<Self>) {
        self.edit_template_buttons.clear();
        self.remove_template_buttons.clear();

        for template in self.saved_templates.iter().filter(|template| {
            template.kind == ProviderTemplateKind::ApiKey
                && known_provider_protocol(&template.provider_id).is_none()
        }) {
            let edit_id = template.id.clone();
            self.edit_template_buttons.insert(
                template.id.clone(),
                ctx.add_typed_action_view(move |_| {
                    ActionButton::new("Edit", SecondaryTheme)
                        .with_icon(Icon::Edit)
                        .with_size(ButtonSize::Small)
                        .on_click(move |ctx| {
                            ctx.dispatch_typed_action(ModelCatalogAction::EditManualProvider(
                                edit_id.clone(),
                            ));
                        })
                }),
            );

            let remove_id = template.id.clone();
            self.remove_template_buttons.insert(
                template.id.clone(),
                ctx.add_typed_action_view(move |_| {
                    ActionButton::new("Remove", SecondaryTheme)
                        .with_icon(Icon::Trash)
                        .with_size(ButtonSize::Small)
                        .on_click(move |ctx| {
                            ctx.dispatch_typed_action(ModelCatalogAction::RemoveSavedTemplate(
                                remove_id.clone(),
                            ));
                        })
                }),
            );
        }
    }

    fn render_manual_provider_form(
        &self,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        fn render_input(
            appearance: &Appearance,
            label: &'static str,
            editor: ViewHandle<EditorView>,
            app: &AppContext,
        ) -> Box<dyn Element> {
            let editor_style = UiComponentStyles {
                padding: Some(Coords {
                    top: 10.,
                    bottom: 10.,
                    left: 16.,
                    right: 16.,
                }),
                background: Some(appearance.theme().surface_2().into()),
                ..Default::default()
            };

            Flex::column()
                .with_spacing(8.)
                .with_child(
                    Text::new_inline(label, appearance.ui_font_family(), CONTENT_FONT_SIZE)
                        .with_color(styles::header_font_color(true, app).into())
                        .finish(),
                )
                .with_child(
                    appearance
                        .ui_builder()
                        .text_input(editor)
                        .with_style(editor_style)
                        .build()
                        .finish(),
                )
                .finish()
        }

        let button_row = Flex::row()
            .with_spacing(8.)
            .with_child(ChildView::new(&self.save_manual_button).finish())
            .with_child(ChildView::new(&self.clear_manual_button).finish())
            .finish();

        let mut column = Flex::column()
            .with_spacing(12.)
            .with_child(Self::render_bridge_section_label(
                appearance,
                "MANUAL OPENAI-COMPATIBLE BYOK",
            ))
            .with_child(render_ai_setting_description(
                "Add a custom OpenAI-compatible provider with a local-only API key and base URL. Loom normalizes host-only endpoints like https://host.example to include the provider path automatically.",
                true,
                app,
            ))
            .with_child(render_input(
                appearance,
                "Provider name",
                self.manual_provider_name_editor.clone(),
                app,
            ))
            .with_child(render_input(
                appearance,
                "Model ID",
                self.manual_model_id_editor.clone(),
                app,
            ))
            .with_child(render_input(
                appearance,
                "Base URL",
                self.manual_endpoint_editor.clone(),
                app,
            ))
            .with_child(render_input(
                appearance,
                "API key",
                self.manual_api_key_editor.clone(),
                app,
            ))
            .with_child(button_row);

        if let Some(message) = &self.manual_provider_message {
            column.add_child(Self::render_status_card(
                appearance,
                Icon::CheckCircleBroken,
                if self.editing_manual_template_id.is_some() {
                    "Manual provider updated"
                } else {
                    "Manual provider saved"
                },
                message,
                BridgeCardTone::Success,
                Some("Manual".to_string()),
                None,
                app,
            ));
        }

        column.finish()
    }

    fn save_provider_api_key(
        &self,
        provider_id: &str,
        api_key: Option<String>,
        ctx: &mut ViewContext<Self>,
    ) {
        let normalized = normalize_provider_id(provider_id);
        let canonical_provider_id = known_provider_protocol(&normalized)
            .map(|provider| provider.provider_id)
            .unwrap_or(normalized.clone());

        ApiKeyManager::handle(ctx).update(ctx, |manager, ctx| {
            match canonical_provider_id.as_str() {
                "openai" => manager.set_openai_key(api_key, ctx),
                "nvidia" => manager.set_nvidia_key(api_key, ctx),
                "anthropic" => manager.set_anthropic_key(api_key, ctx),
                "google" => manager.set_google_key(api_key, ctx),
                "ollama" => manager.set_ollama_key(api_key, ctx),
                "openrouter" => manager.set_open_router_key(api_key, ctx),
                "deepseek" => manager.set_deepseek_key(api_key, ctx),
                "groq" => manager.set_groq_key(api_key, ctx),
                "together" | "together-ai" | "togetherai" => manager.set_together_key(api_key, ctx),
                "qwen"
                | "dashscope"
                | "alibaba"
                | "alibaba-cn"
                | "alibaba-coding-plan"
                | "alibaba-coding-plan-cn" => manager.set_qwen_key(api_key, ctx),
                "xai" => manager.set_xai_key(api_key, ctx),
                "mistral" => manager.set_mistral_key(api_key, ctx),
                "cohere" => manager.set_cohere_key(api_key, ctx),
                "sakana" => manager.set_sakana_key(api_key, ctx),
                _ => manager.set_custom_key(canonical_provider_id.clone(), api_key, ctx),
            }
        });
    }

    fn manual_template_action_row(&self, template_id: &str) -> Option<Box<dyn Element>> {
        let edit_button = self.edit_template_buttons.get(template_id)?;
        let remove_button = self.remove_template_buttons.get(template_id)?;

        Some(
            Flex::row()
                .with_spacing(8.)
                .with_child(ChildView::new(edit_button).finish())
                .with_child(ChildView::new(remove_button).finish())
                .finish(),
        )
    }

    fn update_refresh_button(&self, ctx: &mut ViewContext<Self>) {
        let is_loading = self.load_state == ModelCatalogLoadState::Loading;
        self.refresh_button.update(ctx, |button, ctx| {
            button.set_disabled(is_loading, ctx);
            button.set_label(
                if is_loading {
                    "Loading catalog"
                } else {
                    "Refresh catalog"
                },
                ctx,
            );
        });
    }

    fn update_quick_add_button(&self, ctx: &mut ViewContext<Self>) {
        let top_result = self.top_supported_result();
        self.quick_add_button.update(ctx, |button, ctx| {
            if let Some((provider, _model, action_kind)) = top_result {
                button.set_disabled(false, ctx);
                button.set_label(
                    match action_kind {
                        ModelCatalogQuickAddKind::LocalAI { .. } => "Use local",
                        ModelCatalogQuickAddKind::ApiKey { .. } => "Enable key",
                    },
                    ctx,
                );
                button.set_icon(
                    Some(match action_kind {
                        ModelCatalogQuickAddKind::LocalAI { .. } => Icon::Terminal,
                        ModelCatalogQuickAddKind::ApiKey { .. } => Icon::Key,
                    }),
                    ctx,
                );
                button.set_tooltip(
                    Some(format!("Apply quick-add setup for {}", provider.name)),
                    ctx,
                );
            } else {
                button.set_disabled(true, ctx);
                button.set_label("Use result", ctx);
                button.set_icon(Some(Icon::Check), ctx);
                button.set_tooltip(
                    Some("Search for a supported local or BYOK provider first"),
                    ctx,
                );
            }
        });
    }

    fn top_supported_result(
        &self,
    ) -> Option<(
        &ModelsDevProvider,
        &ModelsDevModel,
        ModelCatalogQuickAddKind,
    )> {
        self.catalog
            .as_ref()?
            .search(&self.search_query, 6)
            .into_iter()
            .find_map(|result| {
                model_catalog_action_for_provider(&result.provider.id)
                    .map(|action_kind| (result.provider, result.model, action_kind))
            })
    }

    fn render_search_editor(&self, appearance: &Appearance) -> Box<dyn Element> {
        let editor_style = UiComponentStyles {
            padding: Some(Coords {
                top: 10.,
                bottom: 10.,
                left: 16.,
                right: 16.,
            }),
            background: Some(appearance.theme().surface_2().into()),
            ..Default::default()
        };

        appearance
            .ui_builder()
            .text_input(self.search_editor.clone())
            .with_style(editor_style)
            .build()
            .finish()
    }

    fn render_bridge_section_label(
        appearance: &Appearance,
        label: impl Into<String>,
    ) -> Box<dyn Element> {
        let accent = appearance.theme().accent().into_solid();
        let rail = Container::new(
            ConstrainedBox::new(warpui::elements::Empty::new().finish())
                .with_width(28.)
                .with_height(3.)
                .finish(),
        )
        .with_background(Fill::Solid(accent))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(999.)))
        .finish();

        Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(10.)
            .with_child(rail)
            .with_child(
                Text::new_inline(label.into(), appearance.monospace_font_family(), 10.)
                    .with_style(Properties::default().weight(Weight::Bold))
                    .with_color(accent)
                    .finish(),
            )
            .finish()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_status_card(
        appearance: &Appearance,
        icon: Icon,
        title: impl Into<String>,
        detail: impl Into<String>,
        tone: BridgeCardTone,
        pill: Option<String>,
        trailing: Option<Box<dyn Element>>,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let title_color = styles::header_font_color(true, app);
        let detail_color = styles::description_font_color(true, app);
        let tone_color = Self::bridge_tone_color(appearance, tone);

        let icon = Container::new(
            ConstrainedBox::new(
                icon.to_warpui_icon(warp_core::ui::theme::Fill::Solid(tone_color))
                    .finish(),
            )
            .with_width(16.)
            .with_height(16.)
            .finish(),
        )
        .with_horizontal_padding(4.)
        .finish();

        let mut title_row = Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(8.)
            .with_child(
                Text::new_inline(title.into(), appearance.ui_font_family(), CONTENT_FONT_SIZE)
                    .with_style(Properties::default().weight(Weight::Semibold))
                    .with_color(title_color.into())
                    .finish(),
            );
        if let Some(pill) = pill {
            title_row.add_child(Self::render_bridge_status_pill(appearance, pill, tone));
        }

        let text_column = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Start)
            .with_spacing(4.)
            .with_child(title_row.finish())
            .with_child(
                Text::new(
                    detail.into(),
                    appearance.ui_font_family(),
                    CONTENT_FONT_SIZE,
                )
                .with_color(detail_color.into())
                .soft_wrap(true)
                .finish(),
            );

        let mut row = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(12.)
            .with_child(
                Expanded::new(
                    1.,
                    Flex::row()
                        .with_cross_axis_alignment(CrossAxisAlignment::Center)
                        .with_spacing(12.)
                        .with_child(icon)
                        .with_child(Expanded::new(1., text_column.finish()).finish())
                        .finish(),
                )
                .finish(),
            );

        if let Some(trailing) = trailing {
            row.add_child(trailing);
        }

        let rail = Container::new(
            ConstrainedBox::new(warpui::elements::Empty::new().finish())
                .with_width(3.)
                .finish(),
        )
        .with_background(Fill::Solid(tone_color))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(999.)))
        .with_margin_top(6.)
        .with_margin_bottom(6.)
        .finish();

        let body = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_spacing(10.)
            .with_child(rail)
            .with_child(Expanded::new(1., row.finish()).finish())
            .finish();

        Container::new(body)
            .with_uniform_padding(12.)
            .with_background(appearance.theme().surface_1())
            .with_border(Border::all(1.).with_border_fill(appearance.theme().outline()))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(8.)))
            .finish()
    }

    fn bridge_tone_color(appearance: &Appearance, tone: BridgeCardTone) -> warpui::color::ColorU {
        match tone {
            BridgeCardTone::Engage => appearance.theme().accent().into_solid(),
            BridgeCardTone::Success => appearance.theme().terminal_colors().normal.green.into(),
            BridgeCardTone::Info => appearance.theme().terminal_colors().normal.blue.into(),
            BridgeCardTone::Warn => appearance.theme().terminal_colors().normal.yellow.into(),
            BridgeCardTone::Error => appearance.theme().terminal_colors().normal.red.into(),
            BridgeCardTone::Neutral => appearance
                .theme()
                .sub_text_color(appearance.theme().surface_1())
                .into_solid(),
        }
    }

    fn render_bridge_status_pill(
        appearance: &Appearance,
        label: impl Into<String>,
        tone: BridgeCardTone,
    ) -> Box<dyn Element> {
        let tone_color = Self::bridge_tone_color(appearance, tone);
        let dot = Container::new(
            ConstrainedBox::new(warpui::elements::Empty::new().finish())
                .with_width(6.)
                .with_height(6.)
                .finish(),
        )
        .with_background(Fill::Solid(tone_color))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(999.)))
        .finish();

        Container::new(
            Flex::row()
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_spacing(6.)
                .with_child(dot)
                .with_child(
                    Text::new_inline(
                        label.into().to_uppercase(),
                        appearance.monospace_font_family(),
                        10.,
                    )
                    .with_style(Properties::default().weight(Weight::Semibold))
                    .with_color(tone_color)
                    .finish(),
                )
                .finish(),
        )
        .with_vertical_padding(2.)
        .with_horizontal_padding(8.)
        .with_background(appearance.theme().surface_2())
        .with_border(Border::all(1.).with_border_fill(appearance.theme().outline()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(999.)))
        .finish()
    }

    fn render_model_card(
        provider: &ModelsDevProvider,
        model: &ModelsDevModel,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let title = format!("{} - {}", provider.name, model.name);
        let detail = format!(
            "{} - {}",
            model.id,
            model_catalog_model_metadata(model).join(" - ")
        );
        let (tone, pill) = match model_catalog_action_for_provider(&provider.id) {
            Some(ModelCatalogQuickAddKind::LocalAI { .. }) => {
                (BridgeCardTone::Success, "Local".to_string())
            }
            Some(ModelCatalogQuickAddKind::ApiKey { .. }) => {
                (BridgeCardTone::Info, "BYOK".to_string())
            }
            None => (BridgeCardTone::Neutral, "Catalog".to_string()),
        };
        Self::render_status_card(
            appearance,
            Icon::Dataflow,
            title,
            detail,
            tone,
            Some(pill),
            None,
            app,
        )
    }

    fn render_saved_templates(
        &self,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let manual_templates = self
            .saved_templates
            .iter()
            .filter(|template| {
                template.kind == ProviderTemplateKind::ApiKey
                    && known_provider_protocol(&template.provider_id).is_none()
            })
            .collect_vec();
        let mut column = Flex::column().with_spacing(8.);
        if manual_templates.is_empty() {
            return column.finish();
        }

        let api_keys_enabled = AISettings::as_ref(app).are_api_keys_enabled();
        let api_keys = ApiKeyManager::as_ref(app).keys();

        for template in manual_templates.iter().take(4) {
            let mut detail_parts =
                vec![template.model_id.clone(), template.kind.label().to_string()];
            if let Some(endpoint) = &template.endpoint {
                detail_parts.push(endpoint.clone());
            }
            if let Some(protocol) = template.protocol {
                detail_parts.push(protocol.label().to_string());
            }
            if template.capabilities.tool_call == Some(true) {
                detail_parts.push("tools".to_string());
            }
            if template.capabilities.reasoning == Some(true) {
                detail_parts.push("reasoning".to_string());
            }
            detail_parts.extend(provider_template_readiness_parts(
                template,
                api_keys,
                api_keys_enabled,
            ));

            let (icon, tone, pill) = match template.kind {
                ProviderTemplateKind::LocalOpenAICompatible => {
                    (Icon::Terminal, BridgeCardTone::Success, "Local".to_string())
                }
                ProviderTemplateKind::ApiKey => {
                    (Icon::Key, BridgeCardTone::Info, "Manual BYOK".to_string())
                }
            };

            column.add_child(Self::render_status_card(
                appearance,
                icon,
                format!("{} - {}", template.provider_name, template.model_name),
                detail_parts.join(" - "),
                tone,
                Some(pill),
                self.manual_template_action_row(&template.id),
                app,
            ));
        }

        if manual_templates.len() > 4 {
            column.add_child(Self::render_status_card(
                appearance,
                Icon::Dataflow,
                "More manual providers saved",
                format!(
                    "{} additional manual providers are remembered locally.",
                    manual_templates.len() - 4
                ),
                BridgeCardTone::Neutral,
                Some("More".to_string()),
                None,
                app,
            ));
        }

        column.finish()
    }

    fn render_results(&self, appearance: &Appearance, app: &AppContext) -> Box<dyn Element> {
        let mut column = Flex::column().with_spacing(8.);
        let Some(catalog) = &self.catalog else {
            let detail = match &self.load_state {
                ModelCatalogLoadState::Failed(message) => message.clone(),
                ModelCatalogLoadState::Loading => "Loading cached provider metadata.".to_string(),
                ModelCatalogLoadState::LoadedFromCache
                | ModelCatalogLoadState::LoadedFromNetwork => "No catalog data loaded.".to_string(),
            };
            column.add_child(Self::render_status_card(
                appearance,
                if self.load_state == ModelCatalogLoadState::Loading {
                    Icon::Loading
                } else {
                    Icon::AlertCircle
                },
                "Provider catalog unavailable",
                detail,
                if self.load_state == ModelCatalogLoadState::Loading {
                    BridgeCardTone::Engage
                } else {
                    BridgeCardTone::Error
                },
                Some("Catalog".to_string()),
                Some(ChildView::new(&self.refresh_button).finish()),
                app,
            ));
            return column.finish();
        };

        if let Some((title, detail)) =
            model_catalog_load_notice(&self.load_state, self.catalog.is_some())
        {
            column.add_child(Self::render_status_card(
                appearance,
                if self.load_state == ModelCatalogLoadState::Loading {
                    Icon::Loading
                } else {
                    Icon::AlertCircle
                },
                title,
                detail,
                if self.load_state == ModelCatalogLoadState::Loading {
                    BridgeCardTone::Engage
                } else {
                    BridgeCardTone::Warn
                },
                Some("Cached".to_string()),
                Some(ChildView::new(&self.refresh_button).finish()),
                app,
            ));
        }

        if self.search_query.trim().is_empty() {
            let provider_count = catalog.providers().count();
            column.add_child(Self::render_status_card(
                appearance,
                Icon::Search,
                "Search provider models",
                format!(
                    "{provider_count} providers loaded. Search by provider, model name, or model ID to preview quick-add metadata."
                ),
                BridgeCardTone::Info,
                Some("Models.dev".to_string()),
                Some(ChildView::new(&self.refresh_button).finish()),
                app,
            ));
            return column.finish();
        }

        let results = catalog.search(&self.search_query, 6);
        if results.is_empty() {
            column.add_child(Self::render_status_card(
                appearance,
                Icon::Search,
                "No catalog matches",
                "Try a provider name such as OpenAI, Anthropic, Google, Ollama, or a model family such as Qwen or Claude.",
                BridgeCardTone::Neutral,
                Some("Search".to_string()),
                Some(ChildView::new(&self.refresh_button).finish()),
                app,
            ));
            return column.finish();
        }

        for (index, result) in results.into_iter().enumerate() {
            let trailing = (index == 0
                && model_catalog_action_for_provider(&result.provider.id).is_some())
            .then(|| ChildView::new(&self.quick_add_button).finish());
            column.add_child(Self::render_model_card(
                result.provider,
                result.model,
                appearance,
                app,
            ));
            if let Some(trailing) = trailing {
                column.add_child(Self::render_status_card(
                    appearance,
                    Icon::Check,
                    "Quick-add top result",
                    "Apply the first supported match above. Local providers prefill Local AI; BYOK providers enable the local API key section.",
                    BridgeCardTone::Engage,
                    Some("Quick add".to_string()),
                    Some(trailing),
                    app,
                ));
            }
        }
        column.finish()
    }
}

/// Emitted by [`ModelCatalogView`] up to the parent [`AISettingsPageView`].
pub enum ModelCatalogViewEvent {
    /// A custom BYOK provider + model was just added; carries the new model id so
    /// the page can offer to make it the default Agent Mode model.
    ManualProviderAdded(LLMId),
}

impl Entity for ModelCatalogView {
    type Event = ModelCatalogViewEvent;
}

impl TypedActionView for ModelCatalogView {
    type Action = ModelCatalogAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            ModelCatalogAction::RefreshCatalog => {
                self.load_state = ModelCatalogLoadState::Loading;
                self.update_refresh_button(ctx);
                ctx.notify();

                ctx.spawn(
                    async move {
                        models_dev::fetch_and_cache_catalog(&models_dev::default_cache_root()).await
                    },
                    |view, result, ctx| {
                        match result {
                            Ok(catalog) => {
                                view.catalog = Some(catalog);
                                view.load_state = ModelCatalogLoadState::LoadedFromNetwork;
                            }
                            Err(error) => {
                                view.load_state = ModelCatalogLoadState::Failed(format!(
                                    "Could not refresh models.dev catalog: {error}"
                                ));
                            }
                        }
                        view.update_refresh_button(ctx);
                        ctx.notify();
                    },
                );
            }
            ModelCatalogAction::UseTopCatalogResult => {
                let Some((provider, model, action_kind)) = self.top_supported_result() else {
                    self.quick_add_message =
                        Some("Search for a supported local or BYOK provider first.".to_string());
                    ctx.notify();
                    return;
                };
                let provider_name = provider.name.clone();
                let provider_doc = provider.doc.clone();
                let model_id = model.id.clone();
                let template = ProviderTemplate::from_models_dev(
                    provider,
                    model,
                    action_kind.template_kind(),
                    action_kind.endpoint().map(str::to_string),
                    Some(action_kind.protocol()),
                );
                let template_message =
                    match provider_templates::upsert_provider_template(ctx, template) {
                        Ok(ProviderTemplateUpsert::Added) => "Saved provider template.".to_string(),
                        Ok(ProviderTemplateUpsert::Updated) => {
                            "Updated saved provider template.".to_string()
                        }
                        Err(error) => format!("Provider template could not be saved: {error}"),
                    };
                self.saved_templates = provider_templates::load_provider_templates(ctx);
                LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                    prefs.refresh_provider_template_models(ctx);
                });

                match action_kind {
                    ModelCatalogQuickAddKind::LocalAI { endpoint, .. } => {
                        let provider_id = normalize_provider_id(&provider_name);
                        AISettings::handle(ctx).update(ctx, |settings, ctx| {
                            report_if_error!(settings.local_ai_enabled.set_value(true, ctx));
                            match provider_id.as_str() {
                                "ollama" => {
                                    report_if_error!(settings
                                        .local_ai_ollama_enabled
                                        .set_value(true, ctx));
                                    report_if_error!(settings
                                        .local_ai_ollama_endpoint
                                        .set_value(endpoint.to_string(), ctx));
                                }
                                "llamacpp" | "llama-cpp" | "llama.cpp" => {
                                    report_if_error!(settings
                                        .local_ai_llama_cpp_enabled
                                        .set_value(true, ctx));
                                    report_if_error!(settings
                                        .local_ai_llama_cpp_endpoint
                                        .set_value(endpoint.to_string(), ctx));
                                }
                                "hermes" | "hermes-agent" | "nous-hermes-agent" => {
                                    report_if_error!(settings
                                        .local_ai_hermes_agent_enabled
                                        .set_value(true, ctx));
                                    report_if_error!(settings
                                        .local_ai_hermes_agent_endpoint
                                        .set_value(endpoint.to_string(), ctx));
                                }
                                _ => {
                                    report_if_error!(settings
                                        .local_ai_endpoint
                                        .set_value(endpoint.to_string(), ctx));
                                }
                            }
                        });
                        LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                            prefs.refresh_local_models(ctx);
                            prefs.refresh_local_backend_statuses(ctx);
                        });
                        self.quick_add_message = Some(format!(
                            "{provider_name} is now the Local AI endpoint. Install or start `{model_id}`, then refresh models. {template_message}"
                        ));
                    }
                    ModelCatalogQuickAddKind::ApiKey { .. } => {
                        AISettings::handle(ctx).update(ctx, |settings, ctx| {
                            report_if_error!(settings.api_keys_enabled.set_value(true, ctx));
                        });
                        if let Some(doc) = provider_doc.as_deref() {
                            ctx.open_url(doc);
                        }
                        self.quick_add_message = Some(format!(
                            "API keys are enabled for BYOK setup. Add your {provider_name} key in the API Keys section, then choose the saved `{model_id}` BYOK entry from the model picker. {template_message}"
                        ));
                    }
                }
                self.update_quick_add_button(ctx);
                ctx.notify();
            }
            ModelCatalogAction::SaveManualProvider => {
                let provider_name = Self::editor_text(&self.manual_provider_name_editor, ctx)
                    .trim()
                    .to_string();
                let model_id = Self::editor_text(&self.manual_model_id_editor, ctx)
                    .trim()
                    .to_string();
                let endpoint_input = Self::editor_text(&self.manual_endpoint_editor, ctx);
                let api_key = Self::editor_text(&self.manual_api_key_editor, ctx)
                    .trim()
                    .to_string();

                if provider_name.is_empty()
                    || model_id.is_empty()
                    || endpoint_input.trim().is_empty()
                    || api_key.is_empty()
                {
                    self.manual_provider_message = Some(
                        "Provider name, model ID, base URL, and API key are all required."
                            .to_string(),
                    );
                    ctx.notify();
                    return;
                }

                let provider_id = known_provider_protocol(&provider_name)
                    .map(|provider| provider.provider_id)
                    .unwrap_or_else(|| normalize_provider_id(&provider_name));
                let endpoint = normalize_openai_compatible_base_url(
                    endpoint_input.trim(),
                    "https://example.com/v1",
                );
                let template = ProviderTemplate {
                    id: format!("api_key:{provider_id}:{model_id}"),
                    provider_id: provider_id.clone(),
                    provider_name: provider_name.clone(),
                    model_id: model_id.clone(),
                    model_name: model_id.clone(),
                    kind: ProviderTemplateKind::ApiKey,
                    endpoint: Some(endpoint.clone()),
                    docs_url: None,
                    protocol: Some(ProviderProtocol::OpenAICompatible),
                    capabilities: Default::default(),
                };

                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings.api_keys_enabled.set_value(true, ctx));
                });
                self.save_provider_api_key(&provider_id, Some(api_key), ctx);

                // Capture the new model's id before `template` is consumed, so we
                // can offer it as the default once the model pools are refreshed.
                let new_model_id = provider_template_model_id(&template);
                let upsert_result = provider_templates::upsert_provider_template(ctx, template);
                let was_newly_added = matches!(&upsert_result, Ok(ProviderTemplateUpsert::Added));
                let result_message = match upsert_result {
                    Ok(ProviderTemplateUpsert::Added) => "Saved manual BYOK provider.".to_string(),
                    Ok(ProviderTemplateUpsert::Updated) => {
                        "Updated manual BYOK provider.".to_string()
                    }
                    Err(error) => format!("Manual provider could not be saved: {error}"),
                };

                self.saved_templates = provider_templates::load_provider_templates(ctx);
                self.rebuild_saved_template_buttons(ctx);
                LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                    prefs.refresh_provider_template_models(ctx);
                });
                self.manual_provider_message = Some(format!(
                    "{result_message} `{provider_name}` is available as a saved BYOK template."
                ));
                self.quick_add_message = None;
                self.clear_manual_provider_form(ctx);

                // After adding a custom BYOK provider+model, ask the parent AI
                // settings page to offer switching the default Agent Mode model to
                // it. `refresh_provider_template_models` above is synchronous, so the
                // new model is already queryable when the page handles this.
                if was_newly_added {
                    ctx.emit(ModelCatalogViewEvent::ManualProviderAdded(new_model_id));
                }
                ctx.notify();
            }
            ModelCatalogAction::ClearManualProviderForm => {
                self.clear_manual_provider_form(ctx);
                ctx.notify();
            }
            ModelCatalogAction::EditManualProvider(template_id) => {
                if let Some(template) = self
                    .saved_templates
                    .iter()
                    .find(|template| &template.id == template_id)
                    .cloned()
                {
                    let api_key = ApiKeyManager::as_ref(ctx)
                        .keys()
                        .custom_key(&template.provider_id)
                        .unwrap_or_default()
                        .to_string();
                    self.set_manual_provider_form(
                        &template.provider_name,
                        &template.model_id,
                        template.endpoint.as_deref().unwrap_or_default(),
                        &api_key,
                        Some(template.id),
                        ctx,
                    );
                    ctx.notify();
                }
            }
            ModelCatalogAction::RemoveSavedTemplate(template_id) => {
                let removed_template = self
                    .saved_templates
                    .iter()
                    .find(|template| template.id == *template_id)
                    .cloned();
                match remove_provider_template(ctx, template_id) {
                    Ok(true) => {
                        self.saved_templates = provider_templates::load_provider_templates(ctx);
                        self.rebuild_saved_template_buttons(ctx);
                        if let Some(template) = removed_template {
                            if known_provider_protocol(&template.provider_id).is_none()
                                && self
                                    .saved_templates
                                    .iter()
                                    .all(|saved| saved.provider_id != template.provider_id)
                            {
                                self.save_provider_api_key(&template.provider_id, None, ctx);
                            }
                            if self.editing_manual_template_id.as_deref() == Some(template_id) {
                                self.clear_manual_provider_form(ctx);
                            }
                            self.manual_provider_message = Some(format!(
                                "Removed saved provider template for `{}`.",
                                template.provider_name
                            ));
                        }
                        LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                            prefs.refresh_provider_template_models(ctx);
                        });
                    }
                    Ok(false) => {
                        self.manual_provider_message =
                            Some("Saved provider template was already removed.".to_string());
                    }
                    Err(error) => {
                        self.manual_provider_message = Some(format!(
                            "Saved provider template could not be removed: {error}"
                        ));
                    }
                }
                ctx.notify();
            }
        }
    }
}

impl View for ModelCatalogView {
    fn ui_name() -> &'static str {
        "ModelCatalogView"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let description = render_ai_setting_description(
            "Search the open models.dev catalog before adding local or BYOK providers. Supported quick-add actions prefill Local AI endpoints or enable API-key setup without storing secrets.",
            true,
            app,
        );
        let quick_add_message = self.quick_add_message.as_ref().map(|message| {
            Self::render_status_card(
                appearance,
                Icon::CheckCircleBroken,
                "Quick-add ready",
                message,
                BridgeCardTone::Success,
                Some("Saved".to_string()),
                None,
                app,
            )
        });

        let mut column = Flex::column()
            .with_spacing(12.)
            .with_child(Self::render_bridge_section_label(
                appearance,
                "MODELS.DEV CATALOG",
            ))
            .with_child(description)
            .with_child(self.render_search_editor(appearance))
            .with_child(self.render_results(appearance, app))
            .with_child(self.render_manual_provider_form(appearance, app))
            .with_child(self.render_saved_templates(appearance, app));

        if let Some(message) = quick_add_message {
            column.add_child(message);
        }

        column.finish()
    }
}

fn provider_template_readiness_parts(
    template: &ProviderTemplate,
    api_keys: &ApiKeys,
    api_keys_enabled: bool,
) -> Vec<String> {
    let mut parts = Vec::new();

    if template.protocol.is_none() {
        parts.push("protocol missing; quick-add again".to_string());
    } else if provider_template_has_endpoint(template) {
        parts.push("endpoint ready".to_string());
    } else {
        parts.push("endpoint missing; add base URL".to_string());
    }

    if template.kind == ProviderTemplateKind::ApiKey {
        if !api_keys_enabled {
            parts.push("API keys disabled in AI settings".to_string());
        } else if !template.requires_api_key() {
            parts.push("key optional".to_string());
        } else if provider_template_has_api_key(template, api_keys) {
            parts.push("key ready".to_string());
        } else {
            parts.push("provider API key missing".to_string());
        }
    }

    parts
}

fn provider_template_is_ready(
    template: &ProviderTemplate,
    api_keys: &ApiKeys,
    api_keys_enabled: bool,
) -> bool {
    template.protocol.is_some()
        && provider_template_has_endpoint(template)
        && api_keys_enabled
        && (!template.requires_api_key() || provider_template_has_api_key(template, api_keys))
}

fn provider_template_has_endpoint(template: &ProviderTemplate) -> bool {
    template.has_plannable_endpoint()
}

fn provider_template_has_api_key(template: &ProviderTemplate, api_keys: &ApiKeys) -> bool {
    template.api_key(api_keys).is_some()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModelCatalogQuickAddKind {
    LocalAI {
        endpoint: &'static str,
        protocol: ProviderProtocol,
    },
    ApiKey {
        protocol: ProviderProtocol,
    },
}

impl ModelCatalogQuickAddKind {
    fn template_kind(self) -> ProviderTemplateKind {
        match self {
            Self::LocalAI { .. } => ProviderTemplateKind::LocalOpenAICompatible,
            Self::ApiKey { .. } => ProviderTemplateKind::ApiKey,
        }
    }

    fn endpoint(self) -> Option<&'static str> {
        match self {
            Self::LocalAI { endpoint, .. } => Some(endpoint),
            Self::ApiKey { .. } => None,
        }
    }

    fn protocol(self) -> ProviderProtocol {
        match self {
            Self::LocalAI { protocol, .. } | Self::ApiKey { protocol } => protocol,
        }
    }
}

fn model_catalog_action_for_provider(provider_id: &str) -> Option<ModelCatalogQuickAddKind> {
    let known = known_provider_protocol(provider_id)?;
    match known.setup_kind {
        KnownProviderSetupKind::LocalOpenAICompatible => Some(ModelCatalogQuickAddKind::LocalAI {
            endpoint: known.default_endpoint.unwrap_or(DEFAULT_OLLAMA_ENDPOINT),
            protocol: known.protocol,
        }),
        KnownProviderSetupKind::ApiKey => Some(ModelCatalogQuickAddKind::ApiKey {
            protocol: known.protocol,
        }),
    }
}

fn model_catalog_model_metadata(model: &ModelsDevModel) -> Vec<String> {
    let mut parts = Vec::new();

    if model.tool_call == Some(true) {
        parts.push("tools".to_string());
    }
    if model.reasoning == Some(true) {
        parts.push("reasoning".to_string());
    }
    if model.open_weights == Some(true) {
        parts.push("open weights".to_string());
    }
    if let Some(limit) = &model.limit {
        if let Some(context) = limit.context {
            parts.push(format!("{} context", format_catalog_number(context)));
        }
        if let Some(output) = limit.output {
            parts.push(format!("{} output", format_catalog_number(output)));
        }
    }
    if let Some(cost) = &model.cost {
        if let (Some(input), Some(output)) = (cost.input, cost.output) {
            parts.push(format!("${input:.2}/${output:.2} per 1M"));
        }
    }
    if let Some(modalities) = &model.modalities {
        if modalities.input.iter().any(|item| item == "image") {
            parts.push("image input".to_string());
        }
    }

    if parts.is_empty() {
        parts.push("metadata available".to_string());
    }

    parts
}

fn model_catalog_load_notice(
    load_state: &ModelCatalogLoadState,
    has_catalog: bool,
) -> Option<(&'static str, String)> {
    if !has_catalog {
        return None;
    }

    match load_state {
        ModelCatalogLoadState::Loading => Some((
            "Refreshing model catalog",
            "Keeping cached provider metadata visible while the refresh runs.".to_string(),
        )),
        ModelCatalogLoadState::Failed(message) => Some((
            "Using cached model catalog",
            format!("{message} Showing the last cached provider metadata."),
        )),
        ModelCatalogLoadState::LoadedFromCache | ModelCatalogLoadState::LoadedFromNetwork => None,
    }
}

fn format_catalog_number(value: u64) -> String {
    if value >= 1_000_000 {
        format!("{}M", value / 1_000_000)
    } else if value >= 1_000 {
        format!("{}K", value / 1_000)
    } else {
        value.to_string()
    }
}

struct AwsBedrockWidget {
    aws_auth_refresh_command_editor: ViewHandle<EditorView>,
    aws_auth_refresh_profile_editor: ViewHandle<EditorView>,
    credentials_enabled_toggle: SwitchStateHandle,
    auto_login_toggle: SwitchStateHandle,
    refresh_credentials_button: ViewHandle<ActionButton>,
}

impl AwsBedrockWidget {
    fn new(ctx: &mut ViewContext<<Self as SettingsWidget>::View>) -> Self {
        let ai_settings = AISettings::as_ref(ctx);
        let is_any_ai_enabled = ai_settings.is_any_ai_enabled(ctx);

        let aws_auth_refresh_command = ai_settings.aws_bedrock_auth_refresh_command.value().clone();
        let aws_auth_refresh_profile = ai_settings.aws_bedrock_profile.value().clone();
        let is_usage_enabled = is_any_ai_enabled
            && UserWorkspaces::as_ref(ctx).is_aws_bedrock_credentials_enabled(ctx);

        let aws_auth_refresh_command_editor = ctx.add_typed_action_view(move |ctx| {
            let appearance = Appearance::as_ref(ctx);
            let options = SingleLineEditorOptions {
                is_password: false,
                text: TextOptions {
                    font_size_override: Some(appearance.ui_font_size()),
                    font_family_override: Some(appearance.monospace_font_family()),
                    text_colors_override: Some(TextColors {
                        default_color: appearance.theme().active_ui_text_color(),
                        disabled_color: appearance.theme().disabled_ui_text_color(),
                        hint_color: appearance.theme().disabled_ui_text_color(),
                    }),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text("aws login", ctx);
            editor.set_buffer_text(&aws_auth_refresh_command, ctx);
            editor
        });
        AISettingsPageView::update_editor_interaction_state(
            aws_auth_refresh_command_editor.clone(),
            is_usage_enabled,
            ctx,
        );
        ctx.subscribe_to_view(&aws_auth_refresh_command_editor, |_, editor, event, ctx| {
            if matches!(event, EditorEvent::Blurred | EditorEvent::Enter) {
                let buffer_text = editor.as_ref(ctx).buffer_text(ctx);
                let should_reset = buffer_text.trim().is_empty();
                let value = if should_reset {
                    "aws login".to_string()
                } else {
                    buffer_text
                };
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    let _ = settings
                        .aws_bedrock_auth_refresh_command
                        .set_value(value, ctx);
                });
                if should_reset {
                    editor.update(ctx, |editor, ctx| {
                        editor.set_buffer_text("aws login", ctx);
                    });
                }
            }
        });

        let aws_auth_refresh_profile_editor = ctx.add_typed_action_view(move |ctx| {
            let appearance = Appearance::as_ref(ctx);
            let options = SingleLineEditorOptions {
                is_password: false,
                text: TextOptions {
                    font_size_override: Some(appearance.ui_font_size()),
                    font_family_override: Some(appearance.monospace_font_family()),
                    text_colors_override: Some(TextColors {
                        default_color: appearance.theme().active_ui_text_color(),
                        disabled_color: appearance.theme().disabled_ui_text_color(),
                        hint_color: appearance.theme().disabled_ui_text_color(),
                    }),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text("default", ctx);
            editor.set_buffer_text(&aws_auth_refresh_profile, ctx);
            editor
        });
        AISettingsPageView::update_editor_interaction_state(
            aws_auth_refresh_profile_editor.clone(),
            is_usage_enabled,
            ctx,
        );
        ctx.subscribe_to_view(&aws_auth_refresh_profile_editor, |_, editor, event, ctx| {
            if matches!(event, EditorEvent::Blurred | EditorEvent::Enter) {
                let buffer_text = editor.as_ref(ctx).buffer_text(ctx);
                let should_reset = buffer_text.trim().is_empty();
                let value = if should_reset {
                    "default".to_string()
                } else {
                    buffer_text
                };
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    let _ = settings.aws_bedrock_profile.set_value(value, ctx);
                });
                if should_reset {
                    editor.update(ctx, |editor, ctx| {
                        editor.set_buffer_text("default", ctx);
                    });
                }
            }
        });

        let refresh_credentials_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Refresh", SecondaryTheme)
                .with_icon(Icon::RefreshCw04)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(AISettingsPageAction::RefreshAwsBedrockCredentials);
                })
        });
        refresh_credentials_button.update(ctx, |button, ctx| {
            button.set_disabled(!is_usage_enabled, ctx);
        });

        // Keep enablement in sync with the Global AI toggle.
        let aws_auth_refresh_command_editor_clone = aws_auth_refresh_command_editor.clone();
        let aws_auth_refresh_profile_editor_clone = aws_auth_refresh_profile_editor.clone();
        let refresh_credentials_button_clone = refresh_credentials_button.clone();
        ctx.subscribe_to_model(&AISettings::handle(ctx), move |_, _, event, ctx| {
            if matches!(
                event,
                AISettingsChangedEvent::IsAnyAIEnabled { .. }
                    | AISettingsChangedEvent::AwsBedrockCredentialsEnabled { .. }
            ) {
                let is_any_ai_enabled = AISettings::as_ref(ctx).is_any_ai_enabled(ctx);
                let is_usage_enabled = is_any_ai_enabled
                    && UserWorkspaces::as_ref(ctx).is_aws_bedrock_credentials_enabled(ctx);

                AISettingsPageView::update_editor_interaction_state(
                    aws_auth_refresh_command_editor_clone.clone(),
                    is_usage_enabled,
                    ctx,
                );
                AISettingsPageView::update_editor_interaction_state(
                    aws_auth_refresh_profile_editor_clone.clone(),
                    is_usage_enabled,
                    ctx,
                );
                refresh_credentials_button_clone.update(ctx, |button, ctx| {
                    button.set_disabled(!is_usage_enabled, ctx);
                });

                ctx.notify();
            }
        });

        let aws_auth_refresh_command_editor_clone = aws_auth_refresh_command_editor.clone();
        let aws_auth_refresh_profile_editor_clone = aws_auth_refresh_profile_editor.clone();
        let refresh_credentials_button_clone = refresh_credentials_button.clone();
        ctx.subscribe_to_model(
            &UserWorkspaces::handle(ctx),
            move |_, workspace, event, ctx| {
                if let UserWorkspacesEvent::TeamsChanged = event {
                    let is_any_ai_enabled = AISettings::as_ref(ctx).is_any_ai_enabled(ctx);
                    let is_usage_enabled = is_any_ai_enabled
                        && workspace
                            .as_ref(ctx)
                            .is_aws_bedrock_credentials_enabled(ctx);

                    AISettingsPageView::update_editor_interaction_state(
                        aws_auth_refresh_command_editor_clone.clone(),
                        is_usage_enabled,
                        ctx,
                    );
                    AISettingsPageView::update_editor_interaction_state(
                        aws_auth_refresh_profile_editor_clone.clone(),
                        is_usage_enabled,
                        ctx,
                    );
                    refresh_credentials_button_clone.update(ctx, |button, ctx| {
                        button.set_disabled(!is_usage_enabled, ctx);
                    });

                    ctx.notify();
                }
            },
        );

        Self {
            aws_auth_refresh_command_editor,
            aws_auth_refresh_profile_editor,
            credentials_enabled_toggle: SwitchStateHandle::default(),
            auto_login_toggle: SwitchStateHandle::default(),
            refresh_credentials_button,
        }
    }

    fn render_aws_bedrock_section(
        &self,
        appearance: &Appearance,
        app: &AppContext,
        is_bedrock_available: bool,
    ) -> Box<dyn Element> {
        let ai_settings = AISettings::as_ref(app);
        let user_workspaces = UserWorkspaces::as_ref(app);
        let is_any_ai_enabled = ai_settings.is_any_ai_enabled(app);
        let is_section_enabled = is_any_ai_enabled && is_bedrock_available;
        let is_admin_enforced = matches!(
            user_workspaces.aws_bedrock_host_enablement_setting(),
            crate::workspaces::workspace::HostEnablementSetting::Enforce
        );
        let is_toggleable =
            is_section_enabled && user_workspaces.is_aws_bedrock_credentials_toggleable();
        let are_credentials_enabled = user_workspaces.is_aws_bedrock_credentials_enabled(app);
        let is_usage_enabled = is_section_enabled && are_credentials_enabled;
        let toggle_description = if is_admin_enforced {
            "Loom loads and sends local AWS CLI credentials for Bedrock-supported models. This setting is managed by your organization.".to_string()
        } else {
            "Loom loads and sends local AWS CLI credentials for Bedrock-supported models."
                .to_string()
        };

        let mut column = Flex::column().with_spacing(16.).with_child(
            Flex::column()
                .with_child(render_ai_setting_toggle::<AwsBedrockCredentialsEnabled>(
                    "Use AWS Bedrock credentials",
                    AISettingsPageAction::ToggleAwsBedrockCredentialsEnabled,
                    are_credentials_enabled,
                    is_toggleable,
                    self.credentials_enabled_toggle.clone(),
                    &RefCell::new(HashMap::new()),
                    app,
                ))
                .with_child(render_ai_setting_description(
                    toggle_description,
                    is_section_enabled,
                    app,
                ))
                .finish(),
        );

        /// Helper function to render the UI for an input field.
        fn render_input(
            appearance: &Appearance,
            label: &'static str,
            editor: ViewHandle<EditorView>,
            is_enabled: bool,
            app: &AppContext,
        ) -> Box<dyn Element> {
            let padding = Some(Coords {
                top: 10.,
                bottom: 10.,
                left: 16.,
                right: 16.,
            });
            let editor_style = UiComponentStyles {
                padding,
                background: Some(appearance.theme().surface_2().into()),
                ..Default::default()
            };

            let label = Text::new_inline(label, appearance.ui_font_family(), CONTENT_FONT_SIZE)
                .with_color(styles::header_font_color(is_enabled, app).into())
                .finish();

            let input = appearance
                .ui_builder()
                .text_input(editor)
                .with_style(editor_style)
                .build()
                .finish();

            Flex::column()
                .with_spacing(8.)
                .with_child(label)
                .with_child(input)
                .finish()
        }

        fn render_credential_status_card(
            refresh_button: &ViewHandle<ActionButton>,
            appearance: &Appearance,
            are_credentials_enabled: bool,
            app: &AppContext,
        ) -> Box<dyn Element> {
            let (title_color, detail_color) = (
                styles::header_font_color(are_credentials_enabled, app),
                styles::description_font_color(are_credentials_enabled, app),
            );
            let (title_text, detail_text, icon) = ApiKeyManager::as_ref(app)
                .aws_credentials_state()
                .user_facing_components();

            let icon = Container::new(
                ConstrainedBox::new(icon.to_warpui_icon(title_color).finish())
                    .with_width(16.)
                    .with_height(16.)
                    .finish(),
            )
            .with_horizontal_padding(4.)
            .finish();

            let text_column = Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Start)
                .with_spacing(4.)
                .with_child(
                    Text::new_inline(title_text, appearance.ui_font_family(), CONTENT_FONT_SIZE)
                        .with_style(Properties::default().weight(Weight::Semibold))
                        .with_color(title_color.into())
                        .finish(),
                )
                .with_child(
                    Text::new(detail_text, appearance.ui_font_family(), CONTENT_FONT_SIZE)
                        .with_color(detail_color.into())
                        .soft_wrap(true)
                        .finish(),
                );

            Container::new(
                Flex::row()
                    .with_main_axis_size(MainAxisSize::Max)
                    .with_cross_axis_alignment(CrossAxisAlignment::Center)
                    .with_spacing(12.)
                    .with_child(
                        Expanded::new(
                            1.,
                            Flex::row()
                                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                                .with_spacing(12.)
                                .with_child(icon)
                                .with_child(Expanded::new(1., text_column.finish()).finish())
                                .finish(),
                        )
                        .finish(),
                    )
                    .with_child(ChildView::new(refresh_button).finish())
                    .finish(),
            )
            .with_uniform_padding(12.)
            .with_background(appearance.theme().surface_2())
            .with_border(Border::all(1.).with_border_fill(appearance.theme().outline()))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
            .finish()
        }

        column.add_child(
            Container::new(render_credential_status_card(
                &self.refresh_credentials_button,
                appearance,
                are_credentials_enabled,
                app,
            ))
            .with_margin_top(-styles::DESCRIPTION_MARGIN_BOTTOM)
            .finish(),
        );
        column.add_child(render_input(
            appearance,
            "Login Command",
            self.aws_auth_refresh_command_editor.clone(),
            is_usage_enabled,
            app,
        ));
        column.add_child(render_input(
            appearance,
            "AWS Profile",
            self.aws_auth_refresh_profile_editor.clone(),
            is_usage_enabled,
            app,
        ));

        let auto_login_enabled = *AISettings::as_ref(app).aws_bedrock_auto_login.value();

        let toggle = render_ai_setting_toggle::<AwsBedrockAutoLogin>(
            "Automatically run login command",
            AISettingsPageAction::ToggleAwsBedrockAutoLogin,
            auto_login_enabled,
            is_usage_enabled,
            self.auto_login_toggle.clone(),
            &RefCell::new(HashMap::new()),
            app,
        );
        let description = render_ai_setting_description(
            "When enabled, the login command will run automatically when AWS Bedrock credentials expire.",
            is_usage_enabled,
            app,
        );
        column.add_child(
            Flex::column()
                .with_child(toggle)
                .with_child(description)
                .finish(),
        );

        column.finish()
    }
}

impl SettingsWidget for AwsBedrockWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        "aws bedrock amazon credentials login profile"
    }

    fn should_render(&self, app: &AppContext) -> bool {
        // Only show if admin has enabled AWS Bedrock for the workspace
        UserWorkspaces::as_ref(app).is_aws_bedrock_available_from_workspace()
    }

    fn render(
        &self,
        _view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_any_ai_enabled = ai_settings.is_any_ai_enabled(app);
        let is_bedrock_available =
            UserWorkspaces::as_ref(app).is_aws_bedrock_available_from_workspace();

        let column = Flex::column()
            .with_child(render_separator(appearance))
            .with_child(
                build_sub_header(
                    appearance,
                    "AWS Bedrock",
                    Some(styles::header_font_color(is_any_ai_enabled, app)),
                )
                .with_padding_bottom(HEADER_PADDING)
                .finish(),
            )
            .with_child(self.render_aws_bedrock_section(appearance, app, is_bedrock_available));

        Container::new(column.finish())
            .with_margin_bottom(HEADER_PADDING)
            .finish()
    }
}

// ─── Local AI widget ──────────────────────────────────────────────────────────

struct SubscriptionCLIProvider {
    display_name: &'static str,
    binary_name: &'static str,
    model_id_hint: &'static str,
    setup_hint: &'static str,
    path: Option<String>,
}

const OLLAMA_LIBRARY_URL: &str = "https://ollama.com/library";
const DEFAULT_OLLAMA_ENDPOINT: &str = "http://localhost:11434/v1";
const DEFAULT_LLAMA_CPP_ENDPOINT: &str = "http://localhost:8080/v1";
const DEFAULT_HERMES_AGENT_ENDPOINT: &str = "http://localhost:8642/v1";
const HERMES_AGENT_API_SERVER_DOCS_URL: &str =
    "https://github.com/NousResearch/hermes-agent/blob/main/website/docs/user-guide/features/api-server.md";

fn powershell_single_quoted(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn hermes_agent_setup_command(api_key: &str) -> String {
    let mut lines = vec![
        "$env:API_SERVER_ENABLED = 'true'".to_string(),
        "$env:API_SERVER_HOST = '127.0.0.1'".to_string(),
        "$env:API_SERVER_PORT = '8642'".to_string(),
    ];

    if !api_key.trim().is_empty() {
        lines.push(format!(
            "$env:API_SERVER_KEY = {}",
            powershell_single_quoted(api_key.trim())
        ));
    } else {
        lines.push("# Optional: $env:API_SERVER_KEY = 'change-me-local-dev'".to_string());
    }

    lines.push("hermes gateway".to_string());
    lines.join("\n")
}

fn hermes_agent_verify_command(endpoint: &str, api_key: &str) -> String {
    let endpoint = normalize_openai_compatible_base_url(endpoint, DEFAULT_HERMES_AGENT_ENDPOINT);
    let endpoint = endpoint.trim_end_matches('/');
    let mut lines = vec!["$headers = @{}".to_string()];

    if !api_key.trim().is_empty() {
        lines.push(format!(
            "$headers.Authorization = 'Bearer ' + {}",
            powershell_single_quoted(api_key.trim())
        ));
    }

    lines.extend([
        format!(
            "Invoke-RestMethod -Uri {} -Headers $headers",
            powershell_single_quoted(&format!("{endpoint}/models"))
        ),
        "$body = @{ model = 'hermes-agent'; messages = @(@{ role = 'user'; content = 'Reply with hermes-ok only.' }); stream = $false } | ConvertTo-Json -Depth 5".to_string(),
        format!(
            "Invoke-RestMethod -Method Post -Uri {} -Headers $headers -ContentType 'application/json' -Body $body",
            powershell_single_quoted(&format!("{endpoint}/chat/completions"))
        ),
    ]);

    lines.join("\n")
}

fn subscription_cli_display_name(provider_id: &str) -> &'static str {
    match provider_id {
        "claude" => "Claude Code",
        "codex" => "ChatGPT / Codex",
        "gemini" => "Gemini CLI",
        _ => "Subscription CLI",
    }
}

fn subscription_cli_setup_script(provider_id: &str) -> Option<String> {
    let script = match provider_id {
        "claude" => {
            r#"
Write-Host "Setting up Claude Code for Loom..." -ForegroundColor Cyan
if (-not (Get-Command claude -ErrorAction SilentlyContinue)) {
  Write-Host "Installing Claude Code CLI with npm..."
  npm install -g @anthropic-ai/claude-code
}
Write-Host "Starting Claude login. Complete the provider prompt, then return to Loom and click Validate."
claude auth login
Write-Host "Validating Claude Code..."
claude --print --output-format stream-json --verbose --no-session-persistence --disable-slash-commands --tools "" "Reply with loom-ok only."
"#
        }
        "codex" => {
            r#"
Write-Host "Setting up ChatGPT / Codex for Loom..." -ForegroundColor Cyan
if (-not (Get-Command codex -ErrorAction SilentlyContinue)) {
  Write-Host "Installing Codex CLI with npm..."
  npm install -g @openai/codex
}
Write-Host "Starting Codex login. Choose ChatGPT sign-in when prompted if you want subscription access."
codex login
Write-Host "Validating Codex..."
codex --ask-for-approval never exec --json --ephemeral --ignore-rules --color never --sandbox read-only --skip-git-repo-check "Reply with loom-ok only."
"#
        }
        "gemini" => {
            r#"
Write-Host "Setting up Gemini CLI for Loom..." -ForegroundColor Cyan
if (-not (Get-Command gemini -ErrorAction SilentlyContinue)) {
  Write-Host "Installing Gemini CLI with npm..."
  npm install -g @google/gemini-cli
}
Write-Host ""
Write-Host "Gemini CLI needs a selected auth method before Loom can run headless requests."
Write-Host "1. Login with Google (Google AI Pro/Ultra subscription)"
Write-Host "2. Gemini API key (GEMINI_API_KEY or ~/.gemini/.env)"
Write-Host "3. Vertex AI / Google Cloud auth"
$choice = Read-Host "Choose auth method to save in ~/.gemini/settings.json [1]"
if ([string]::IsNullOrWhiteSpace($choice)) { $choice = "1" }
$authType = switch ($choice) {
  "1" { "oauth-personal" }
  "2" { "gemini-api-key" }
  "3" { "vertex-ai" }
  default { "oauth-personal" }
}
$settingsDir = Join-Path $env:USERPROFILE ".gemini"
$settingsPath = Join-Path $settingsDir "settings.json"
New-Item -ItemType Directory -Force $settingsDir | Out-Null
if (Test-Path $settingsPath) {
  $rawSettings = Get-Content $settingsPath -Raw
  if ([string]::IsNullOrWhiteSpace($rawSettings)) {
    $settings = [pscustomobject]@{}
  } else {
    $settings = $rawSettings | ConvertFrom-Json
  }
} else {
  $settings = [pscustomobject]@{}
}
if ($null -eq $settings.security) {
  $settings | Add-Member -NotePropertyName security -NotePropertyValue ([pscustomobject]@{}) -Force
}
if ($null -eq $settings.security.auth) {
  $settings.security | Add-Member -NotePropertyName auth -NotePropertyValue ([pscustomobject]@{}) -Force
}
$settings.security.auth | Add-Member -NotePropertyName selectedType -NotePropertyValue $authType -Force
$settings | ConvertTo-Json -Depth 32 | Set-Content -Path $settingsPath -Encoding UTF8
Write-Host "Saved Gemini auth method '$authType' to $settingsPath"
if ($authType -eq "oauth-personal") {
  Write-Host "Starting Gemini login. Complete the browser/provider prompt, then return to Loom and click Validate."
  gemini --skip-trust
} elseif ($authType -eq "gemini-api-key") {
  Write-Host "Set GEMINI_API_KEY in your environment or ~/.gemini/.env before validating."
} elseif ($authType -eq "vertex-ai") {
  Write-Host "Complete Google Cloud/Vertex environment setup before validating."
}
Write-Host "Return to Loom and click Validate when Gemini setup is complete."
"#
        }
        _ => return None,
    };

    Some(script.trim().to_string())
}

fn launch_subscription_cli_setup(provider_id: &str) -> Result<String, String> {
    let script = subscription_cli_setup_script(provider_id)
        .ok_or_else(|| format!("Unknown subscription CLI provider `{provider_id}`"))?;

    #[cfg(windows)]
    {
        // Setup is intentionally interactive: the repo command wrappers add
        // CREATE_NO_WINDOW on Windows, which would hide provider login prompts.
        #[allow(clippy::disallowed_types)]
        let mut command = std::process::Command::new("powershell.exe");
        command
            .args(["-NoExit", "-ExecutionPolicy", "Bypass", "-Command", &script])
            .spawn()
            .map_err(|error| format!("Failed to launch setup shell: {error}"))?;
        Ok(format!(
            "Opened setup shell for {}.",
            subscription_cli_display_name(provider_id)
        ))
    }

    #[cfg(not(windows))]
    {
        let _ = script;
        Err("Automatic setup shell launch is currently only wired for Windows.".to_string())
    }
}

fn subscription_cli_validation_args(provider_id: &str) -> Option<(&'static str, Vec<String>)> {
    match provider_id {
        "claude" => Some((
            "claude",
            // NB: do NOT pass `--tools ""` here. Claude Code's `--tools` is
            // variadic (`--tools <tools...>`), so an empty value greedily
            // consumes the following positional prompt as a tool name, leaving
            // claude with no prompt ("Input must be provided ... when using
            // --print"). The prompt must remain the trailing positional arg.
            vec![
                "--print".to_string(),
                "--output-format".to_string(),
                "stream-json".to_string(),
                "--verbose".to_string(),
                "--no-session-persistence".to_string(),
                "--disable-slash-commands".to_string(),
                "Reply with loom-ok only.".to_string(),
            ],
        )),
        "codex" => Some((
            "codex",
            vec![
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
                "Reply with loom-ok only.".to_string(),
            ],
        )),
        "gemini" => Some((
            "gemini",
            vec![
                "--prompt".to_string(),
                "Reply with loom-ok only.".to_string(),
                "--output-format".to_string(),
                "json".to_string(),
                "--skip-trust".to_string(),
                "--approval-mode".to_string(),
                "plan".to_string(),
            ],
        )),
        _ => None,
    }
}

async fn validate_subscription_cli(provider_id: &str) -> (String, Result<String, String>) {
    let result = async {
        let (binary, args) = subscription_cli_validation_args(provider_id)
            .ok_or_else(|| format!("Unknown subscription CLI provider `{provider_id}`"))?;
        let binary_path = which::which(binary)
            .map_err(|_| format!("`{binary}` was not found on PATH. Run Setup first."))?;

        let mut command = crate::util::background_tokio_command(binary_path);
        command.kill_on_drop(true);
        command
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        let timeout = subscription_cli_validation_timeout(provider_id);
        let output = tokio::time::timeout(timeout, command.output())
            .await
            .map_err(|_| subscription_cli_validation_timeout_error(provider_id, binary, timeout))?
            .map_err(|error| format!("Failed to run `{binary}` validation: {error}"))?;

        if !output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let details = subscription_cli_validation_error(binary, &stdout, &stderr);
            return Err(format!(
                "`{binary}` validation exited with {}: {}",
                output.status, details
            ));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        if stdout.trim().is_empty() {
            return Err(format!("`{binary}` validation produced no output"));
        }

        Ok(format!(
            "{} validated successfully.",
            subscription_cli_display_name(provider_id)
        ))
    }
    .await;

    (provider_id.to_string(), result)
}

fn subscription_cli_validation_timeout(provider_id: &str) -> Duration {
    match provider_id {
        "gemini" => Duration::from_secs(45),
        _ => Duration::from_secs(120),
    }
}

fn subscription_cli_validation_timeout_error(
    provider_id: &str,
    binary: &str,
    timeout: Duration,
) -> String {
    if provider_id == "gemini" {
        return "Gemini CLI did not finish a headless validation within 45 seconds. Open Setup, complete the Gemini login flow in the shell, close that Gemini session, then click Validate again. If it still stalls, refresh the Gemini login with `gemini --skip-trust` from a terminal.".to_string();
    }

    format!(
        "`{binary}` validation timed out after {} seconds",
        timeout.as_secs()
    )
}

fn subscription_cli_validation_error(binary: &str, stdout: &str, stderr: &str) -> String {
    let stdout = stdout.trim();
    let stderr = stderr.trim();
    let details = match (stderr.is_empty(), stdout.is_empty()) {
        (false, false) => format!("{stderr}\n{stdout}"),
        (false, true) => stderr.to_string(),
        (true, false) => stdout.to_string(),
        (true, true) => "no error output".to_string(),
    };

    if binary == "gemini"
        && (details.contains("Please set an Auth method")
            || details.contains("GEMINI_API_KEY")
            || details.contains("GOOGLE_GENAI_USE_VERTEXAI"))
    {
        return "Gemini CLI needs an auth method before Loom can run it headlessly. Click Setup, choose Login with Google for Google AI Pro/Ultra, or configure GEMINI_API_KEY/Vertex AI environment variables, then Validate again.".to_string();
    }

    details
}

fn show_subscription_cli_progress_toast(
    ctx: &mut ViewContext<AISettingsPageView>,
    _provider_id: &str,
    message: String,
) {
    let window_id = ctx.window_id();
    let toast = crate::view_components::DismissibleToast::default(message);
    crate::ToastStack::handle(ctx).update(ctx, |toast_stack, ctx| {
        toast_stack.add_ephemeral_toast(toast, window_id, ctx);
    });
}

fn show_subscription_cli_toast(
    ctx: &mut ViewContext<AISettingsPageView>,
    provider_id: &str,
    result: Result<String, String>,
) {
    let window_id = ctx.window_id();
    let toast = match result {
        Ok(message) => crate::view_components::DismissibleToast::success(message),
        Err(error) => crate::view_components::DismissibleToast::error(format!(
            "{} setup check failed: {error}",
            subscription_cli_display_name(provider_id)
        )),
    };
    crate::ToastStack::handle(ctx).update(ctx, |toast_stack, ctx| {
        toast_stack.add_ephemeral_toast(toast, window_id, ctx);
    });
}

#[derive(Clone, Debug, PartialEq)]
enum LocalModelInstallHelperAction {
    OpenOllamaLibrary,
    PullOllamaModel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum LocalModelInstallState {
    Idle,
    Pulling(String),
    Succeeded(String),
    Failed(String),
}

struct LocalModelInstallHelper {
    model_editor: ViewHandle<EditorView>,
    open_library_button: ViewHandle<ActionButton>,
    pull_button: ViewHandle<ActionButton>,
    ollama_path: Option<String>,
    install_state: LocalModelInstallState,
}

impl LocalModelInstallHelper {
    fn new(ctx: &mut ViewContext<Self>) -> Self {
        let model_editor = ctx.add_typed_action_view(|ctx| {
            let appearance = Appearance::as_ref(ctx);
            let options = SingleLineEditorOptions {
                max_buffer_len: Some(160),
                text: TextOptions {
                    font_size_override: Some(appearance.ui_font_size()),
                    font_family_override: Some(appearance.monospace_font_family()),
                    text_colors_override: Some(TextColors {
                        default_color: appearance.theme().active_ui_text_color(),
                        disabled_color: appearance.theme().disabled_ui_text_color(),
                        hint_color: appearance.theme().disabled_ui_text_color(),
                    }),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text("qwen2.5-coder:7b", ctx);
            editor
        });

        let open_library_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Browse models", SecondaryTheme)
                .with_icon(Icon::LinkExternal)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(LocalModelInstallHelperAction::OpenOllamaLibrary);
                })
        });

        let pull_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Download model", PrimaryTheme)
                .with_icon(Icon::Download)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(LocalModelInstallHelperAction::PullOllamaModel);
                })
        });

        let ollama_path = find_ollama_cli_path();

        pull_button.update(ctx, |button, ctx| {
            button.set_disabled(ollama_path.is_none(), ctx);
        });

        Self {
            model_editor,
            open_library_button,
            pull_button,
            ollama_path,
            install_state: LocalModelInstallState::Idle,
        }
    }

    fn update_pull_button(&self, ctx: &mut ViewContext<Self>) {
        let is_pulling = matches!(self.install_state, LocalModelInstallState::Pulling(_));
        self.pull_button.update(ctx, |button, ctx| {
            button.set_disabled(is_pulling || self.ollama_path.is_none(), ctx);
            button.set_label(
                if is_pulling {
                    "Downloading"
                } else {
                    "Download model"
                },
                ctx,
            );
        });
    }

    fn model_id_from_editor(&self, ctx: &ViewContext<Self>) -> Result<String, String> {
        let model_id = self
            .model_editor
            .as_ref(ctx)
            .buffer_text(ctx)
            .trim()
            .to_string();

        if model_id.is_empty() {
            return Err("Paste an Ollama model ID first.".to_string());
        }

        if model_id
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
        {
            return Err("Model IDs cannot contain spaces.".to_string());
        }

        Ok(model_id)
    }

    fn status_message(&self) -> String {
        match &self.install_state {
            LocalModelInstallState::Idle if self.ollama_path.is_none() => {
            "Ollama CLI was not found in PATH. Install Ollama, then reopen settings or restart Loom.".to_string()
            }
            LocalModelInstallState::Idle => {
                "Open the Ollama library, paste a model ID, then download it. Installed models appear in Discovered models as Local entries.".to_string()
            }
            LocalModelInstallState::Pulling(model) => {
                format!("Downloading {model} with Ollama. This can take a while for larger models.")
            }
            LocalModelInstallState::Succeeded(model) => {
                format!("{model} is installed. Local AI is enabled and model discovery is refreshing.")
            }
            LocalModelInstallState::Failed(message) => message.clone(),
        }
    }

    fn render_editor(&self, appearance: &Appearance, app: &AppContext) -> Box<dyn Element> {
        let editor_style = UiComponentStyles {
            padding: Some(Coords {
                top: 10.,
                bottom: 10.,
                left: 16.,
                right: 16.,
            }),
            background: Some(appearance.theme().surface_2().into()),
            ..Default::default()
        };

        appearance
            .ui_builder()
            .text_input(self.model_editor.clone())
            .with_style(editor_style)
            .build()
            .with_min_width(
                app.font_cache()
                    .em_width(appearance.ui_font_family(), CONTENT_FONT_SIZE)
                    * 18.,
            )
            .finish()
    }
}

impl TypedActionView for LocalModelInstallHelper {
    type Action = LocalModelInstallHelperAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            LocalModelInstallHelperAction::OpenOllamaLibrary => {
                ctx.open_url(OLLAMA_LIBRARY_URL);
            }
            LocalModelInstallHelperAction::PullOllamaModel => {
                if matches!(self.install_state, LocalModelInstallState::Pulling(_)) {
                    return;
                }

                let model_id = match self.model_id_from_editor(ctx) {
                    Ok(model_id) => model_id,
                    Err(message) => {
                        self.install_state = LocalModelInstallState::Failed(message);
                        ctx.notify();
                        return;
                    }
                };

                if self.ollama_path.is_none() {
                    self.install_state = LocalModelInstallState::Failed(
                        "Ollama CLI was not found in PATH. Install Ollama before downloading models."
                            .to_string(),
                    );
                    ctx.notify();
                    return;
                }

                self.install_state = LocalModelInstallState::Pulling(model_id.clone());
                self.update_pull_button(ctx);
                ctx.notify();

                ctx.spawn(
                    pull_ollama_model(model_id.clone()),
                    move |me, result, ctx| {
                        match result {
                            Ok(()) => {
                                me.install_state =
                                    LocalModelInstallState::Succeeded(model_id.clone());
                                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                                    report_if_error!(settings
                                        .local_ai_enabled
                                        .set_value(true, ctx));
                                    report_if_error!(settings
                                        .local_ai_ollama_enabled
                                        .set_value(true, ctx));
                                    report_if_error!(settings
                                        .local_ai_ollama_endpoint
                                        .set_value(DEFAULT_OLLAMA_ENDPOINT.to_string(), ctx,));
                                });
                                LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                                    prefs.refresh_local_models(ctx);
                                    prefs.refresh_local_backend_statuses(ctx);
                                });
                            }
                            Err(error) => {
                                me.install_state = LocalModelInstallState::Failed(format!(
                                    "Could not download model: {error}"
                                ));
                            }
                        }
                        me.update_pull_button(ctx);
                        ctx.notify();
                    },
                );
            }
        }
    }
}

impl Entity for LocalModelInstallHelper {
    type Event = ();
}

impl View for LocalModelInstallHelper {
    fn ui_name() -> &'static str {
        "LocalModelInstallHelper"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let is_enabled = self.ollama_path.is_some();
        let title_color = styles::header_font_color(true, app);
        let detail_color = match self.install_state {
            LocalModelInstallState::Failed(_) => appearance.theme().ui_error_color().into(),
            _ => styles::description_font_color(is_enabled, app),
        };

        let title = Text::new_inline(
            "Install an Ollama model",
            appearance.ui_font_family(),
            CONTENT_FONT_SIZE,
        )
        .with_color(title_color.into())
        .finish();

        let status = Text::new(
            self.status_message(),
            appearance.ui_font_family(),
            CONTENT_FONT_SIZE,
        )
        .with_color(detail_color.into())
        .soft_wrap(true)
        .finish();

        let controls = Flex::column()
            .with_spacing(8.)
            .with_child(self.render_editor(appearance, app))
            .with_child(
                Flex::row()
                    .with_cross_axis_alignment(CrossAxisAlignment::Center)
                    .with_spacing(8.)
                    .with_child(ChildView::new(&self.open_library_button).finish())
                    .with_child(ChildView::new(&self.pull_button).finish())
                    .finish(),
            )
            .finish();

        Container::new(
            Flex::column()
                .with_spacing(8.)
                .with_child(title)
                .with_child(status)
                .with_child(controls)
                .finish(),
        )
        .with_uniform_padding(12.)
        .with_background(appearance.theme().surface_2())
        .with_border(Border::all(1.).with_border_fill(appearance.theme().outline()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
        .finish()
    }
}

#[cfg(not(target_family = "wasm"))]
async fn pull_ollama_model(model_id: String) -> anyhow::Result<()> {
    let ollama_path = find_ollama_cli_path()
        .ok_or_else(|| anyhow::anyhow!("`ollama` was not found on this system"))?;
    let output = tokio::process::Command::new(ollama_path)
        .arg("pull")
        .arg(&model_id)
        .output()
        .await?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let message = if !stderr.trim().is_empty() {
            stderr.trim()
        } else {
            stdout.trim()
        };
        anyhow::bail!("{message}");
    }

    Ok(())
}

#[cfg(not(target_family = "wasm"))]
fn find_ollama_cli_path() -> Option<String> {
    if let Ok(path) = which::which("ollama") {
        return Some(path.to_string_lossy().into_owned());
    }

    #[cfg(target_os = "windows")]
    {
        let local_app_data = std::env::var_os("LOCALAPPDATA")?;
        let path = std::path::PathBuf::from(local_app_data)
            .join("Programs")
            .join("Ollama")
            .join("ollama.exe");
        if path.is_file() {
            return Some(path.to_string_lossy().into_owned());
        }
    }

    None
}

#[cfg(target_family = "wasm")]
async fn pull_ollama_model(_model_id: String) -> anyhow::Result<()> {
    anyhow::bail!("model downloads are only available in the desktop app")
}

struct LocalAIWidget {
    endpoint_editor: ViewHandle<EditorView>,
    ollama_endpoint_editor: ViewHandle<EditorView>,
    llama_cpp_endpoint_editor: ViewHandle<EditorView>,
    hermes_agent_endpoint_editor: ViewHandle<EditorView>,
    api_key_editor: ViewHandle<EditorView>,
    hermes_agent_api_key_editor: ViewHandle<EditorView>,
    enabled_toggle: SwitchStateHandle,
    ollama_enabled_toggle: SwitchStateHandle,
    llama_cpp_enabled_toggle: SwitchStateHandle,
    hermes_agent_enabled_toggle: SwitchStateHandle,
    refresh_button: ViewHandle<ActionButton>,
    use_ollama_endpoint_button: ViewHandle<ActionButton>,
    use_llama_cpp_endpoint_button: ViewHandle<ActionButton>,
    use_hermes_agent_endpoint_button: ViewHandle<ActionButton>,
    copy_hermes_agent_setup_button: ViewHandle<ActionButton>,
    copy_hermes_agent_verify_button: ViewHandle<ActionButton>,
    open_hermes_agent_docs_button: ViewHandle<ActionButton>,
    model_install_helper: ViewHandle<LocalModelInstallHelper>,
    subscription_cli_providers: Vec<SubscriptionCLIProvider>,
    subscription_setup_buttons: HashMap<&'static str, ViewHandle<ActionButton>>,
    subscription_validate_buttons: HashMap<&'static str, ViewHandle<ActionButton>>,
}

impl LocalAIWidget {
    fn new(ctx: &mut ViewContext<<Self as SettingsWidget>::View>) -> Self {
        let ai_settings = AISettings::as_ref(ctx);
        let endpoint = ai_settings.local_ai_endpoint.value().clone();
        let ollama_endpoint = ai_settings.local_ai_ollama_endpoint.value().clone();
        let llama_cpp_endpoint = ai_settings.local_ai_llama_cpp_endpoint.value().clone();
        let hermes_agent_endpoint = ai_settings.local_ai_hermes_agent_endpoint.value().clone();
        let api_key = ai_settings.local_ai_api_key.value().clone();
        let hermes_agent_api_key = ai_settings.local_ai_hermes_agent_api_key.value().clone();
        let is_enabled = *ai_settings.local_ai_enabled.value();
        let ollama_enabled = *ai_settings.local_ai_ollama_enabled.value();
        let llama_cpp_enabled = *ai_settings.local_ai_llama_cpp_enabled.value();
        let hermes_agent_enabled = *ai_settings.local_ai_hermes_agent_enabled.value();

        let endpoint_editor = ctx.add_typed_action_view(move |ctx| {
            let appearance = Appearance::as_ref(ctx);
            let options = SingleLineEditorOptions {
                is_password: false,
                text: TextOptions {
                    font_size_override: Some(appearance.ui_font_size()),
                    font_family_override: Some(appearance.monospace_font_family()),
                    text_colors_override: Some(TextColors {
                        default_color: appearance.theme().active_ui_text_color(),
                        disabled_color: appearance.theme().disabled_ui_text_color(),
                        hint_color: appearance.theme().disabled_ui_text_color(),
                    }),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text("http://localhost:4000/v1", ctx);
            editor.set_buffer_text(&endpoint, ctx);
            editor
        });

        let ollama_endpoint_editor = ctx.add_typed_action_view(move |ctx| {
            let appearance = Appearance::as_ref(ctx);
            let options = SingleLineEditorOptions {
                is_password: false,
                text: TextOptions {
                    font_size_override: Some(appearance.ui_font_size()),
                    font_family_override: Some(appearance.monospace_font_family()),
                    text_colors_override: Some(TextColors {
                        default_color: appearance.theme().active_ui_text_color(),
                        disabled_color: appearance.theme().disabled_ui_text_color(),
                        hint_color: appearance.theme().disabled_ui_text_color(),
                    }),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text(DEFAULT_OLLAMA_ENDPOINT, ctx);
            editor.set_buffer_text(&ollama_endpoint, ctx);
            editor
        });

        let llama_cpp_endpoint_editor = ctx.add_typed_action_view(move |ctx| {
            let appearance = Appearance::as_ref(ctx);
            let options = SingleLineEditorOptions {
                is_password: false,
                text: TextOptions {
                    font_size_override: Some(appearance.ui_font_size()),
                    font_family_override: Some(appearance.monospace_font_family()),
                    text_colors_override: Some(TextColors {
                        default_color: appearance.theme().active_ui_text_color(),
                        disabled_color: appearance.theme().disabled_ui_text_color(),
                        hint_color: appearance.theme().disabled_ui_text_color(),
                    }),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text(DEFAULT_LLAMA_CPP_ENDPOINT, ctx);
            editor.set_buffer_text(&llama_cpp_endpoint, ctx);
            editor
        });

        let hermes_agent_endpoint_editor = ctx.add_typed_action_view(move |ctx| {
            let appearance = Appearance::as_ref(ctx);
            let options = SingleLineEditorOptions {
                is_password: false,
                text: TextOptions {
                    font_size_override: Some(appearance.ui_font_size()),
                    font_family_override: Some(appearance.monospace_font_family()),
                    text_colors_override: Some(TextColors {
                        default_color: appearance.theme().active_ui_text_color(),
                        disabled_color: appearance.theme().disabled_ui_text_color(),
                        hint_color: appearance.theme().disabled_ui_text_color(),
                    }),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text(DEFAULT_HERMES_AGENT_ENDPOINT, ctx);
            editor.set_buffer_text(&hermes_agent_endpoint, ctx);
            editor
        });

        let api_key_editor = ctx.add_typed_action_view(move |ctx| {
            let appearance = Appearance::as_ref(ctx);
            let options = SingleLineEditorOptions {
                is_password: true,
                text: TextOptions {
                    font_size_override: Some(appearance.ui_font_size()),
                    font_family_override: Some(appearance.monospace_font_family()),
                    text_colors_override: Some(TextColors {
                        default_color: appearance.theme().active_ui_text_color(),
                        disabled_color: appearance.theme().disabled_ui_text_color(),
                        hint_color: appearance.theme().disabled_ui_text_color(),
                    }),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text("Bearer token (optional)", ctx);
            editor.set_buffer_text(&api_key, ctx);
            editor
        });

        let hermes_agent_api_key_editor = ctx.add_typed_action_view(move |ctx| {
            let appearance = Appearance::as_ref(ctx);
            let options = SingleLineEditorOptions {
                is_password: true,
                text: TextOptions {
                    font_size_override: Some(appearance.ui_font_size()),
                    font_family_override: Some(appearance.monospace_font_family()),
                    text_colors_override: Some(TextColors {
                        default_color: appearance.theme().active_ui_text_color(),
                        disabled_color: appearance.theme().disabled_ui_text_color(),
                        hint_color: appearance.theme().disabled_ui_text_color(),
                    }),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text("Bearer token (optional)", ctx);
            editor.set_buffer_text(&hermes_agent_api_key, ctx);
            editor
        });

        AISettingsPageView::update_editor_interaction_state(
            endpoint_editor.clone(),
            is_enabled,
            ctx,
        );
        AISettingsPageView::update_editor_interaction_state(
            ollama_endpoint_editor.clone(),
            is_enabled && ollama_enabled,
            ctx,
        );
        AISettingsPageView::update_editor_interaction_state(
            llama_cpp_endpoint_editor.clone(),
            is_enabled && llama_cpp_enabled,
            ctx,
        );
        AISettingsPageView::update_editor_interaction_state(
            hermes_agent_endpoint_editor.clone(),
            is_enabled && hermes_agent_enabled,
            ctx,
        );
        AISettingsPageView::update_editor_interaction_state(
            api_key_editor.clone(),
            is_enabled,
            ctx,
        );
        AISettingsPageView::update_editor_interaction_state(
            hermes_agent_api_key_editor.clone(),
            is_enabled && hermes_agent_enabled,
            ctx,
        );

        ctx.subscribe_to_view(&endpoint_editor, |_, editor, event, ctx| {
            if matches!(event, EditorEvent::Blurred | EditorEvent::Enter) {
                let value = editor.as_ref(ctx).buffer_text(ctx);
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    let _ = settings.local_ai_endpoint.set_value(value, ctx);
                });
                LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                    prefs.refresh_local_models(ctx);
                    prefs.refresh_local_backend_statuses(ctx);
                });
            }
        });

        ctx.subscribe_to_view(&ollama_endpoint_editor, |_, editor, event, ctx| {
            if matches!(event, EditorEvent::Blurred | EditorEvent::Enter) {
                let value = editor.as_ref(ctx).buffer_text(ctx);
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    let _ = settings.local_ai_ollama_endpoint.set_value(value, ctx);
                });
                LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                    prefs.refresh_local_models(ctx);
                    prefs.refresh_local_backend_statuses(ctx);
                });
            }
        });

        ctx.subscribe_to_view(&llama_cpp_endpoint_editor, |_, editor, event, ctx| {
            if matches!(event, EditorEvent::Blurred | EditorEvent::Enter) {
                let value = editor.as_ref(ctx).buffer_text(ctx);
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    let _ = settings.local_ai_llama_cpp_endpoint.set_value(value, ctx);
                });
                LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                    prefs.refresh_local_models(ctx);
                    prefs.refresh_local_backend_statuses(ctx);
                });
            }
        });

        ctx.subscribe_to_view(&hermes_agent_endpoint_editor, |_, editor, event, ctx| {
            if matches!(event, EditorEvent::Blurred | EditorEvent::Enter) {
                let value = editor.as_ref(ctx).buffer_text(ctx);
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    let _ = settings
                        .local_ai_hermes_agent_endpoint
                        .set_value(value, ctx);
                });
                LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                    prefs.refresh_local_models(ctx);
                    prefs.refresh_local_backend_statuses(ctx);
                });
            }
        });

        ctx.subscribe_to_view(&api_key_editor, |_, editor, event, ctx| {
            if matches!(event, EditorEvent::Blurred | EditorEvent::Enter) {
                let value = editor.as_ref(ctx).buffer_text(ctx);
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    let _ = settings.local_ai_api_key.set_value(value, ctx);
                });
            }
        });

        ctx.subscribe_to_view(&hermes_agent_api_key_editor, |_, editor, event, ctx| {
            if matches!(event, EditorEvent::Blurred | EditorEvent::Enter) {
                let value = editor.as_ref(ctx).buffer_text(ctx);
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    let _ = settings.local_ai_hermes_agent_api_key.set_value(value, ctx);
                });
                LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
                    prefs.refresh_local_models(ctx);
                    prefs.refresh_local_backend_statuses(ctx);
                });
            }
        });

        let refresh_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Refresh models", SecondaryTheme)
                .with_icon(Icon::RefreshCw04)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(AISettingsPageAction::RefreshLocalModels);
                })
        });
        refresh_button.update(ctx, |button, ctx| {
            button.set_disabled(!is_enabled, ctx);
        });

        let use_ollama_endpoint_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Use endpoint", SecondaryTheme)
                .with_icon(Icon::Check)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(AISettingsPageAction::UseLocalAIEndpoint(
                        LocalBackendKind::Ollama,
                        DEFAULT_OLLAMA_ENDPOINT.to_string(),
                    ));
                })
        });

        let use_llama_cpp_endpoint_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Use endpoint", SecondaryTheme)
                .with_icon(Icon::Check)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(AISettingsPageAction::UseLocalAIEndpoint(
                        LocalBackendKind::LlamaCpp,
                        DEFAULT_LLAMA_CPP_ENDPOINT.to_string(),
                    ));
                })
        });

        let use_hermes_agent_endpoint_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Use endpoint", SecondaryTheme)
                .with_icon(Icon::Check)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(AISettingsPageAction::UseLocalAIEndpoint(
                        LocalBackendKind::HermesAgent,
                        DEFAULT_HERMES_AGENT_ENDPOINT.to_string(),
                    ));
                })
        });

        let copy_hermes_agent_setup_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Copy setup", SecondaryTheme)
                .with_icon(Icon::Copy)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(AISettingsPageAction::CopyHermesAgentSetupCommand);
                })
        });

        let copy_hermes_agent_verify_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Copy verify", SecondaryTheme)
                .with_icon(Icon::Copy)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(
                        AISettingsPageAction::CopyHermesAgentVerificationCommand,
                    );
                })
        });

        let open_hermes_agent_docs_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("API docs", SecondaryTheme)
                .with_icon(Icon::LinkExternal)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(AISettingsPageAction::OpenUrl(
                        HERMES_AGENT_API_SERVER_DOCS_URL.to_string(),
                    ));
                })
        });

        let model_install_helper = ctx.add_view(LocalModelInstallHelper::new);

        let subscription_cli_providers = [
            (
                "Claude Code",
                "claude",
                "claude-code[:model]",
                "Install Claude Code and run `claude auth login` to use a Claude subscription.",
            ),
            (
                "ChatGPT / Codex",
                "codex",
                "codex[:model]",
                "Install Codex CLI and run `codex login` with ChatGPT sign-in.",
            ),
            (
                "Gemini CLI",
                "gemini",
                "gemini[:model]",
                "Install Gemini CLI, choose an auth method, and complete its normal authentication flow.",
            ),
        ]
        .into_iter()
        .map(
            |(display_name, binary_name, model_id_hint, setup_hint)| SubscriptionCLIProvider {
                display_name,
                binary_name,
                model_id_hint,
                setup_hint,
                path: which::which(binary_name)
                    .ok()
                    .map(|path| path.to_string_lossy().into_owned()),
            },
        )
        .collect::<Vec<_>>();

        let subscription_setup_buttons = subscription_cli_providers
            .iter()
            .map(|provider| {
                let provider_id = provider.binary_name.to_string();
                let button = ctx.add_typed_action_view(move |_| {
                    ActionButton::new("Setup", SecondaryTheme)
                        .with_icon(Icon::Terminal)
                        .with_size(ButtonSize::Small)
                        .on_click(move |ctx| {
                            ctx.dispatch_typed_action(
                                AISettingsPageAction::RunSubscriptionCLISetup(provider_id.clone()),
                            );
                        })
                });
                (provider.binary_name, button)
            })
            .collect::<HashMap<_, _>>();
        let subscription_validate_buttons = subscription_cli_providers
            .iter()
            .map(|provider| {
                let provider_id = provider.binary_name.to_string();
                let button = ctx.add_typed_action_view(move |_| {
                    ActionButton::new("Validate", SecondaryTheme)
                        .with_icon(Icon::Check)
                        .with_size(ButtonSize::Small)
                        .on_click(move |ctx| {
                            ctx.dispatch_typed_action(
                                AISettingsPageAction::ValidateSubscriptionCLI(provider_id.clone()),
                            );
                        })
                });
                (provider.binary_name, button)
            })
            .collect::<HashMap<_, _>>();

        LLMPreferences::handle(ctx).update(ctx, |prefs, ctx| {
            prefs.refresh_cli_subscription_models(ctx);
            prefs.refresh_local_models(ctx);
            prefs.refresh_local_backend_statuses(ctx);
        });

        let endpoint_editor_clone = endpoint_editor.clone();
        let ollama_endpoint_editor_clone = ollama_endpoint_editor.clone();
        let llama_cpp_endpoint_editor_clone = llama_cpp_endpoint_editor.clone();
        let hermes_agent_endpoint_editor_clone = hermes_agent_endpoint_editor.clone();
        let api_key_editor_clone = api_key_editor.clone();
        let hermes_agent_api_key_editor_clone = hermes_agent_api_key_editor.clone();
        let refresh_button_clone = refresh_button.clone();
        ctx.subscribe_to_model(&AISettings::handle(ctx), move |_, _, event, ctx| {
            if matches!(event, AISettingsChangedEvent::LocalAIEndpoint { .. }) {
                let endpoint = AISettings::as_ref(ctx).local_ai_endpoint.value().clone();
                endpoint_editor_clone.update(ctx, |editor, ctx| {
                    editor.set_buffer_text(&endpoint, ctx);
                });
            }

            if matches!(event, AISettingsChangedEvent::LocalAIOllamaEndpoint { .. }) {
                let endpoint = AISettings::as_ref(ctx)
                    .local_ai_ollama_endpoint
                    .value()
                    .clone();
                ollama_endpoint_editor_clone.update(ctx, |editor, ctx| {
                    editor.set_buffer_text(&endpoint, ctx);
                });
            }

            if matches!(
                event,
                AISettingsChangedEvent::LocalAILlamaCppEndpoint { .. }
            ) {
                let endpoint = AISettings::as_ref(ctx)
                    .local_ai_llama_cpp_endpoint
                    .value()
                    .clone();
                llama_cpp_endpoint_editor_clone.update(ctx, |editor, ctx| {
                    editor.set_buffer_text(&endpoint, ctx);
                });
            }

            if matches!(
                event,
                AISettingsChangedEvent::LocalAIHermesAgentEndpoint { .. }
            ) {
                let endpoint = AISettings::as_ref(ctx)
                    .local_ai_hermes_agent_endpoint
                    .value()
                    .clone();
                hermes_agent_endpoint_editor_clone.update(ctx, |editor, ctx| {
                    editor.set_buffer_text(&endpoint, ctx);
                });
            }

            if matches!(event, AISettingsChangedEvent::LocalAIApiKey { .. }) {
                let api_key = AISettings::as_ref(ctx).local_ai_api_key.value().clone();
                api_key_editor_clone.update(ctx, |editor, ctx| {
                    editor.set_buffer_text(&api_key, ctx);
                });
            }

            if matches!(
                event,
                AISettingsChangedEvent::LocalAIHermesAgentApiKey { .. }
            ) {
                let api_key = AISettings::as_ref(ctx)
                    .local_ai_hermes_agent_api_key
                    .value()
                    .clone();
                hermes_agent_api_key_editor_clone.update(ctx, |editor, ctx| {
                    editor.set_buffer_text(&api_key, ctx);
                });
            }

            if matches!(
                event,
                AISettingsChangedEvent::IsAnyAIEnabled { .. }
                    | AISettingsChangedEvent::LocalAIEnabled { .. }
                    | AISettingsChangedEvent::LocalAIOllamaEnabled { .. }
                    | AISettingsChangedEvent::LocalAILlamaCppEnabled { .. }
                    | AISettingsChangedEvent::LocalAIHermesAgentEnabled { .. }
            ) {
                let enabled = *AISettings::as_ref(ctx).local_ai_enabled.value();
                let ollama_enabled = *AISettings::as_ref(ctx).local_ai_ollama_enabled.value();
                let llama_cpp_enabled = *AISettings::as_ref(ctx).local_ai_llama_cpp_enabled.value();
                let hermes_agent_enabled = *AISettings::as_ref(ctx)
                    .local_ai_hermes_agent_enabled
                    .value();
                AISettingsPageView::update_editor_interaction_state(
                    endpoint_editor_clone.clone(),
                    enabled,
                    ctx,
                );
                AISettingsPageView::update_editor_interaction_state(
                    ollama_endpoint_editor_clone.clone(),
                    enabled && ollama_enabled,
                    ctx,
                );
                AISettingsPageView::update_editor_interaction_state(
                    llama_cpp_endpoint_editor_clone.clone(),
                    enabled && llama_cpp_enabled,
                    ctx,
                );
                AISettingsPageView::update_editor_interaction_state(
                    hermes_agent_endpoint_editor_clone.clone(),
                    enabled && hermes_agent_enabled,
                    ctx,
                );
                AISettingsPageView::update_editor_interaction_state(
                    api_key_editor_clone.clone(),
                    enabled,
                    ctx,
                );
                AISettingsPageView::update_editor_interaction_state(
                    hermes_agent_api_key_editor_clone.clone(),
                    enabled && hermes_agent_enabled,
                    ctx,
                );
                refresh_button_clone.update(ctx, |button, ctx| {
                    button.set_disabled(!enabled, ctx);
                });
                ctx.notify();
            }
        });

        Self {
            endpoint_editor,
            ollama_endpoint_editor,
            llama_cpp_endpoint_editor,
            hermes_agent_endpoint_editor,
            api_key_editor,
            hermes_agent_api_key_editor,
            enabled_toggle: SwitchStateHandle::default(),
            ollama_enabled_toggle: SwitchStateHandle::default(),
            llama_cpp_enabled_toggle: SwitchStateHandle::default(),
            hermes_agent_enabled_toggle: SwitchStateHandle::default(),
            refresh_button,
            use_ollama_endpoint_button,
            use_llama_cpp_endpoint_button,
            use_hermes_agent_endpoint_button,
            copy_hermes_agent_setup_button,
            copy_hermes_agent_verify_button,
            open_hermes_agent_docs_button,
            model_install_helper,
            subscription_cli_providers,
            subscription_setup_buttons,
            subscription_validate_buttons,
        }
    }

    fn render_status_card(
        appearance: &Appearance,
        icon: Icon,
        title: impl Into<String>,
        detail: impl Into<String>,
        is_enabled: bool,
        trailing: Option<Box<dyn Element>>,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let title_color = styles::header_font_color(is_enabled, app);
        let detail_color = styles::description_font_color(is_enabled, app);

        let icon = Container::new(
            ConstrainedBox::new(icon.to_warpui_icon(title_color).finish())
                .with_width(16.)
                .with_height(16.)
                .finish(),
        )
        .with_horizontal_padding(4.)
        .finish();

        let text_column = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Start)
            .with_spacing(4.)
            .with_child(
                Text::new_inline(title.into(), appearance.ui_font_family(), CONTENT_FONT_SIZE)
                    .with_style(Properties::default().weight(Weight::Semibold))
                    .with_color(title_color.into())
                    .finish(),
            )
            .with_child(
                Text::new(
                    detail.into(),
                    appearance.ui_font_family(),
                    CONTENT_FONT_SIZE,
                )
                .with_color(detail_color.into())
                .soft_wrap(true)
                .finish(),
            );

        let mut row = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(12.)
            .with_child(
                Expanded::new(
                    1.,
                    Flex::row()
                        .with_cross_axis_alignment(CrossAxisAlignment::Center)
                        .with_spacing(12.)
                        .with_child(icon)
                        .with_child(Expanded::new(1., text_column.finish()).finish())
                        .finish(),
                )
                .finish(),
            );

        if let Some(trailing) = trailing {
            row.add_child(trailing);
        }

        Container::new(row.finish())
            .with_uniform_padding(12.)
            .with_background(appearance.theme().surface_2())
            .with_border(Border::all(1.).with_border_fill(appearance.theme().outline()))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
            .finish()
    }

    fn render_local_backend_setup_section(
        &self,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let statuses = LLMPreferences::as_ref(app).local_backend_statuses();

        let mut col = Flex::column().with_spacing(8.).with_child(
            Text::new_inline(
                "Local server setup",
                appearance.ui_font_family(),
                CONTENT_FONT_SIZE,
            )
            .with_color(styles::header_font_color(true, app).into())
            .finish(),
        );

        if statuses.is_empty() {
            col.add_child(Self::render_status_card(
                appearance,
                Icon::Loading,
                "Checking local AI servers",
                "Looking for enabled Ollama, llama.cpp, and Hermes Agent endpoints.",
                true,
                None,
                app,
            ));
        } else {
            for status in statuses {
                let trailing = if status.reachable && !status.models.is_empty() {
                    match status.kind {
                        LocalBackendKind::Ollama => {
                            Some(ChildView::new(&self.use_ollama_endpoint_button).finish())
                        }
                        LocalBackendKind::LlamaCpp => {
                            Some(ChildView::new(&self.use_llama_cpp_endpoint_button).finish())
                        }
                        LocalBackendKind::HermesAgent => {
                            Some(ChildView::new(&self.use_hermes_agent_endpoint_button).finish())
                        }
                    }
                } else {
                    None
                };

                col.add_child(Self::render_status_card(
                    appearance,
                    if status.reachable {
                        Icon::CheckCircleBroken
                    } else {
                        Icon::AlertCircle
                    },
                    Self::local_backend_status_title(status),
                    Self::local_backend_status_detail(status),
                    true,
                    trailing,
                    app,
                ));
            }
        }

        col.finish()
    }

    fn local_backend_status_title(status: &LocalBackendStatus) -> String {
        if !status.enabled {
            return format!("{} is disabled", status.display_name);
        }

        if status.reachable {
            format!("{} is reachable", status.display_name)
        } else {
            format!("{} is not running", status.display_name)
        }
    }

    fn local_backend_status_detail(status: &LocalBackendStatus) -> String {
        if !status.enabled {
            return format!(
                "Enable {} to discover {} models from {}.",
                status.display_name, status.model_id_hint, status.base_url
            );
        }

        if !status.reachable {
            return format!(
                "{} Loom checks {} for installed models.",
                status.setup_hint, status.base_url
            );
        }

        if status.models.is_empty() {
            return match status.kind {
                LocalBackendKind::Ollama => {
                    "Ollama responded, but no models are installed. Run `ollama pull qwen2.5-coder:7b`, then refresh models.".to_string()
                }
                LocalBackendKind::LlamaCpp => {
                    "llama.cpp responded, but did not advertise any models. Start llama-server with a GGUF model and refresh models.".to_string()
                }
                LocalBackendKind::HermesAgent => {
                    "Hermes Agent responded, but did not advertise any models. Check the API server profile/model configuration and refresh models.".to_string()
                }
            };
        }

        let model_label = if status.models.len() == 1 {
            "model"
        } else {
            "models"
        };
        format!(
            "{} {} found: {}. Use this endpoint to add them to Discovered models.",
            status.models.len(),
            model_label,
            status.models.join(", ")
        )
    }

    fn render_local_ai_section(
        &self,
        view: &AISettingsPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_enabled = *ai_settings.local_ai_enabled.value();
        let is_ollama_enabled = *ai_settings.local_ai_ollama_enabled.value();
        let is_llama_cpp_enabled = *ai_settings.local_ai_llama_cpp_enabled.value();
        let is_hermes_agent_enabled = *ai_settings.local_ai_hermes_agent_enabled.value();

        fn render_editor_field(
            appearance: &Appearance,
            label: &'static str,
            editor: ViewHandle<EditorView>,
            is_enabled: bool,
            app: &AppContext,
        ) -> Box<dyn Element> {
            let editor_style = UiComponentStyles {
                padding: Some(Coords {
                    top: 10.,
                    bottom: 10.,
                    left: 16.,
                    right: 16.,
                }),
                background: Some(appearance.theme().surface_2().into()),
                ..Default::default()
            };
            let label_el = Text::new_inline(label, appearance.ui_font_family(), CONTENT_FONT_SIZE)
                .with_color(styles::header_font_color(is_enabled, app).into())
                .finish();
            let input = appearance
                .ui_builder()
                .text_input(editor)
                .with_style(editor_style)
                .build()
                .finish();
            Flex::column()
                .with_spacing(8.)
                .with_child(label_el)
                .with_child(input)
                .finish()
        }

        let local_models: Vec<String> = LLMPreferences::as_ref(app)
            .get_base_llm_choices_for_agent_mode()
            .filter(|m| m.provider.is_local())
            .map(|m| m.display_name.clone())
            .collect();
        let local_backend_statuses = LLMPreferences::as_ref(app).local_backend_statuses();
        let has_detected_backend_models = local_backend_statuses
            .iter()
            .any(|status| status.reachable && !status.models.is_empty());
        let should_show_model_install_helper = local_models.is_empty()
            && !local_backend_statuses.is_empty()
            && !has_detected_backend_models;

        let models_el = if local_models.is_empty() {
            let (title, detail) = if is_enabled {
                (
                    "No local models found",
                    "Check that your OpenAI-compatible server is running and that the endpoint URL is correct.",
                )
            } else {
                (
                    "Model discovery is off",
                    "Enable local AI to query the configured endpoint for available models.",
                )
            };
            Self::render_status_card(
                appearance,
                Icon::Dataflow,
                title,
                detail,
                is_enabled,
                Some(ChildView::new(&self.refresh_button).finish()),
                app,
            )
        } else {
            let model_count = local_models.len();
            let title = if model_count == 1 {
                "1 local model available".to_string()
            } else {
                format!("{model_count} local models available")
            };
            Self::render_status_card(
                appearance,
                Icon::Dataflow,
                title,
                local_models.join(", "),
                is_enabled,
                Some(ChildView::new(&self.refresh_button).finish()),
                app,
            )
        };

        let mut col = Flex::column().with_spacing(16.);

        col.add_child(
            Flex::column()
                .with_child(render_ai_setting_toggle::<LocalAIEnabled>(
                    "Enable local AI",
                    AISettingsPageAction::ToggleLocalAIEnabled,
                    is_enabled,
                    true,
                    self.enabled_toggle.clone(),
                    &RefCell::new(HashMap::new()),
                    app,
                ))
                .with_child(render_ai_setting_description(
                    "Route requests to local OpenAI-compatible endpoints such as Ollama, llama.cpp, Hermes Agent, LM Studio, or another local server.",
                    true,
                    app,
                ))
                .finish(),
        );

        col.add_child(self.render_local_backend_setup_section(appearance, app));

        if should_show_model_install_helper {
            col.add_child(ChildView::new(&self.model_install_helper).finish());
        }

        col.add_child(
            Flex::column()
                .with_spacing(8.)
                .with_child(render_ai_setting_toggle::<LocalAIOllamaEnabled>(
                    "Enable Ollama",
                    AISettingsPageAction::ToggleLocalAIOllamaEnabled,
                    is_enabled && is_ollama_enabled,
                    is_enabled,
                    self.ollama_enabled_toggle.clone(),
                    &RefCell::new(HashMap::new()),
                    app,
                ))
                .with_child(render_editor_field(
                    appearance,
                    "Ollama endpoint URL",
                    self.ollama_endpoint_editor.clone(),
                    is_enabled && is_ollama_enabled,
                    app,
                ))
                .finish(),
        );

        col.add_child(
            Flex::column()
                .with_spacing(8.)
                .with_child(render_ai_setting_toggle::<LocalAILlamaCppEnabled>(
                    "Enable llama.cpp",
                    AISettingsPageAction::ToggleLocalAILlamaCppEnabled,
                    is_enabled && is_llama_cpp_enabled,
                    is_enabled,
                    self.llama_cpp_enabled_toggle.clone(),
                    &RefCell::new(HashMap::new()),
                    app,
                ))
                .with_child(render_editor_field(
                    appearance,
                    "llama.cpp endpoint URL",
                    self.llama_cpp_endpoint_editor.clone(),
                    is_enabled && is_llama_cpp_enabled,
                    app,
                ))
                .finish(),
        );

        col.add_child(
            Flex::column()
                .with_spacing(8.)
                .with_child(render_ai_setting_toggle::<LocalAIHermesAgentEnabled>(
                    "Enable Hermes Agent",
                    AISettingsPageAction::ToggleLocalAIHermesAgentEnabled,
                    is_enabled && is_hermes_agent_enabled,
                    is_enabled,
                    self.hermes_agent_enabled_toggle.clone(),
                    &RefCell::new(HashMap::new()),
                    app,
                ))
                .with_child(render_editor_field(
                    appearance,
                    "Hermes Agent endpoint URL",
                    self.hermes_agent_endpoint_editor.clone(),
                    is_enabled && is_hermes_agent_enabled,
                    app,
                ))
                .with_child(render_editor_field(
                    appearance,
                    "Hermes Agent API key (optional)",
                    self.hermes_agent_api_key_editor.clone(),
                    is_enabled && is_hermes_agent_enabled,
                    app,
                ))
                .with_child(
                    Flex::row()
                        .with_spacing(8.)
                        .with_child(ChildView::new(&self.copy_hermes_agent_setup_button).finish())
                        .with_child(ChildView::new(&self.copy_hermes_agent_verify_button).finish())
                        .with_child(ChildView::new(&self.open_hermes_agent_docs_button).finish())
                        .finish(),
                )
                .finish(),
        );

        col.add_child(render_editor_field(
            appearance,
            "Custom endpoint URL",
            self.endpoint_editor.clone(),
            is_enabled,
            app,
        ));

        col.add_child(render_editor_field(
            appearance,
            "API Key (optional)",
            self.api_key_editor.clone(),
            is_enabled,
            app,
        ));

        let mut discovered_models_column = Flex::column().with_spacing(8.).with_child(
            Text::new_inline(
                "Discovered models",
                appearance.ui_font_family(),
                CONTENT_FONT_SIZE,
            )
            .with_color(styles::header_font_color(is_enabled, app).into())
            .finish(),
        );
        if let Some(feedback) =
            view.render_operation_feedback(&AISettingsOperation::LocalModelRefresh, appearance)
        {
            discovered_models_column.add_child(feedback);
        }
        discovered_models_column.add_child(models_el);
        col.add_child(discovered_models_column.finish());

        let mut subscription_col = Flex::column().with_spacing(8.);
        subscription_col.add_child(
            Text::new_inline(
                "Subscription providers",
                appearance.ui_font_family(),
                CONTENT_FONT_SIZE,
            )
            .with_color(styles::header_font_color(true, app).into())
            .finish(),
        );
        for cli in &self.subscription_cli_providers {
            let (icon, title, detail) = match cli.path.as_ref() {
                Some(path) => (
                    match cli.binary_name {
                        "claude" => Icon::ClaudeLogo,
                        "codex" => Icon::OpenAILogo,
                        "gemini" => Icon::GeminiLogo,
                        _ => Icon::Terminal,
                    },
                    format!("{} ready", cli.display_name),
                    format!("Model ID: {}. Binary: {}", cli.model_id_hint, path),
                ),
                None => (
                    Icon::Terminal,
                    format!("{} setup available", cli.display_name),
                    format!(
                        "{} Model ID: {}. Binary: `{}`.",
                        cli.setup_hint, cli.model_id_hint, cli.binary_name
                    ),
                ),
            };
            let action_row = Flex::row()
                .with_spacing(8.)
                .with_child(
                    ChildView::new(
                        self.subscription_setup_buttons
                            .get(cli.binary_name)
                            .expect("setup button for subscription provider"),
                    )
                    .finish(),
                )
                .with_child(
                    ChildView::new(
                        self.subscription_validate_buttons
                            .get(cli.binary_name)
                            .expect("validate button for subscription provider"),
                    )
                    .finish(),
                )
                .finish();
            subscription_col.add_child(Self::render_status_card(
                appearance,
                icon,
                title,
                detail,
                true,
                Some(action_row),
                app,
            ));
            for operation in [
                AISettingsOperation::SubscriptionCLISetup(cli.binary_name.to_string()),
                AISettingsOperation::SubscriptionCLIValidation(cli.binary_name.to_string()),
            ] {
                if let Some(feedback) = view.render_operation_feedback(&operation, appearance) {
                    subscription_col.add_child(feedback);
                }
            }
        }

        let api_keys_enabled = AISettings::as_ref(app).are_api_keys_enabled();
        let has_xai_key = ApiKeyManager::as_ref(app).keys().xai.is_some();
        let (grok_title, grok_detail) = if has_xai_key && api_keys_enabled {
            (
                "Grok / xAI BYOK ready",
                "xAI API key is stored locally. Refresh BYOK models in Cloud AI to populate Grok model choices.",
            )
        } else if has_xai_key {
            (
                "Grok / xAI key saved",
                "Enable API keys in Cloud AI to use the stored xAI key for Grok models.",
            )
        } else {
            (
                "Grok / xAI setup available",
                "Save an xAI API key in Cloud AI API Keys to use Grok models. SuperGrok browser OAuth is not enabled in Loom until it can stay local-first.",
            )
        };
        subscription_col.add_child(Self::render_status_card(
            appearance,
            Icon::Key,
            grok_title,
            grok_detail,
            true,
            None,
            app,
        ));

        col.add_child(
            Flex::column()
                .with_child(subscription_col.finish())
                .with_child(render_ai_setting_description(
                    "Claude and ChatGPT subscription providers use their official authenticated CLIs. Grok currently uses the local xAI BYOK path.",
                    true,
                    app,
                ))
                .finish(),
        );

        col.finish()
    }
}

impl SettingsWidget for LocalAIWidget {
    type View = AISettingsPageView;

    fn search_terms(&self) -> &str {
        "local ai ollama hermes llama endpoint model claude code chatgpt codex gemini grok xai cli subscription agent subprocess"
    }

    fn should_render(&self, _app: &AppContext) -> bool {
        true
    }

    fn render(
        &self,
        view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_any_ai_enabled = ai_settings.is_any_ai_enabled(app);

        let column = Flex::column()
            .with_child(render_separator(appearance))
            .with_child(
                build_sub_header(
                    appearance,
                    "Local AI",
                    Some(styles::header_font_color(is_any_ai_enabled, app)),
                )
                .with_padding_bottom(HEADER_PADDING)
                .finish(),
            )
            .with_child(self.render_local_ai_section(view, appearance, app));

        Container::new(column.finish())
            .with_margin_bottom(HEADER_PADDING)
            .finish()
    }
}

#[cfg(test)]
mod provider_readiness_tests {
    #[cfg(feature = "loom_browser_shell")]
    use super::BrowserShellProviderStatusWidget;
    use super::ProviderReadinessWidget;
    #[cfg(feature = "loom_browser_shell")]
    use crate::workspace::view::browser_shell::BrowserShellStatusSeverity;

    #[test]
    fn local_readiness_distinguishes_off_detected_and_picker_ready() {
        let (status, detail) = ProviderReadinessWidget::summarize_local_readiness(0, false, 0);
        assert_eq!(status, "Off");
        assert!(detail.contains("Enable Local AI"));

        let (status, detail) = ProviderReadinessWidget::summarize_local_readiness(0, true, 2);
        assert_eq!(status, "Refresh needed");
        assert!(detail.contains("Refresh models"));

        let (status, detail) = ProviderReadinessWidget::summarize_local_readiness(3, true, 0);
        assert_eq!(status, "Ready");
        assert!(detail.contains("model pickers"));
    }

    #[test]
    fn byok_readiness_separates_disabled_missing_keys_setup_and_ready() {
        let (status, detail) = ProviderReadinessWidget::summarize_byok_readiness(false, 0, 0, 0);
        assert_eq!(status, "Off");
        assert!(detail.contains("without a hosted account"));

        let (status, detail) = ProviderReadinessWidget::summarize_byok_readiness(true, 0, 0, 0);
        assert_eq!(status, "No keys");
        assert!(detail.contains("provider key"));

        let (status, detail) = ProviderReadinessWidget::summarize_byok_readiness(true, 0, 1, 0);
        assert_eq!(status, "Setup needed");
        assert!(detail.contains("not fully ready"));

        let (status, detail) = ProviderReadinessWidget::summarize_byok_readiness(true, 2, 0, 1);
        assert_eq!(status, "Ready");
        assert!(detail.contains("2 BYOK model entries"));
        assert!(detail.contains("1 provider key(s)"));
    }

    #[test]
    fn hosted_readiness_keeps_sign_in_and_fallback_distinct() {
        let (status, detail) =
            ProviderReadinessWidget::summarize_hosted_readiness(false, false, false);
        assert_eq!(status, "Optional");
        assert!(detail.contains("Sign in only"));

        let (status, detail) =
            ProviderReadinessWidget::summarize_hosted_readiness(true, true, false);
        assert_eq!(status, "Available");
        assert!(detail.contains("unless a hosted model is selected"));

        let (status, detail) =
            ProviderReadinessWidget::summarize_hosted_readiness(true, true, true);
        assert_eq!(status, "Available");
        assert!(detail.contains("BYOK errors"));

        let (status, detail) =
            ProviderReadinessWidget::summarize_hosted_readiness(true, false, true);
        assert_eq!(status, "Credits needed");
        assert!(detail.contains("local and BYOK paths can still work independently"));
    }

    #[cfg(feature = "loom_browser_shell")]
    #[test]
    fn browser_shell_status_severity_marks_attention_states() {
        assert_eq!(
            BrowserShellProviderStatusWidget::severity_for_status("Ready"),
            BrowserShellStatusSeverity::Ready
        );
        assert_eq!(
            BrowserShellProviderStatusWidget::severity_for_status("Setup needed"),
            BrowserShellStatusSeverity::Warning
        );
        assert_eq!(
            BrowserShellProviderStatusWidget::severity_for_status("Optional"),
            BrowserShellStatusSeverity::Neutral
        );
    }
}

mod styles {
    use warp_core::ui::{appearance::Appearance, theme::Fill};
    use warpui::{AppContext, SingletonEntity};

    // Apply a negative margin to the description text so it appears closer to the main
    // settings option text.
    pub const DESCRIPTION_NEGATIVE_MARGIN_OFFSET: f32 = -12.;

    /// The space between a description and the next toggle.
    pub const DESCRIPTION_MARGIN_BOTTOM: f32 = 12.;

    /// Margin to leave for switch toggle to the right of the description subtext.
    pub const TOGGLE_WIDTH_MARGIN: f32 = 48.;

    pub fn header_font_color(is_enabled_setting: bool, app: &AppContext) -> Fill {
        let appearance = Appearance::as_ref(app);
        if is_enabled_setting {
            appearance
                .theme()
                .main_text_color(appearance.theme().surface_2())
        } else {
            appearance.theme().disabled_ui_text_color()
        }
    }

    pub fn description_font_color(is_enabled_setting: bool, app: &AppContext) -> Fill {
        let appearance = Appearance::as_ref(app);
        if is_enabled_setting {
            appearance
                .theme()
                .sub_text_color(appearance.theme().surface_1())
        } else {
            appearance.theme().disabled_ui_text_color()
        }
    }
}
