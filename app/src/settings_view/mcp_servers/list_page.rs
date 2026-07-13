use crate::ai::mcp::templatable::GalleryData;
use crate::ai::mcp::MCPServerUpdate;
use crate::modal::Modal;
use crate::modal::ModalEvent;
use crate::modal::ModalViewState;
#[cfg(feature = "private_orchestration")]
use crate::orchestration::conductor;
use crate::repo_intelligence::gitnexus;
use crate::server::telemetry::{MCPTemplateInstallationSource, TelemetryEvent};
use crate::settings::{AISettings, AISettingsChangedEvent};
use crate::settings_view::mcp_servers_page::InstallOrigin;
use crate::settings_view::settings_page::{
    build_toggle_element, render_body_item_label, LocalOnlyIconState, ToggleState,
};
use crate::util::truncation::truncate_from_end;
use crate::view_components::DismissibleToast;
use crate::ToastStack;

#[cfg(feature = "local_fs")]
use crate::ai::mcp::{
    // Import events for file-based manager and watcher conditionally
    // since their WASM variants don't export events.
    file_based_manager::FileBasedMCPManagerEvent,
    FileMCPWatcher,
    FileMCPWatcherEvent,
};

use crate::{
    ai::mcp::{
        gallery::MCPGalleryManagerEvent,
        logs,
        templatable::TemplatableMCPServer,
        templatable_manager::{TemplatableMCPServerManager, TemplatableMCPServerManagerEvent},
        FileBasedMCPManager, MCPGalleryManager, MCPProvider, TemplatableMCPServerInstallation,
    },
    appearance::Appearance,
    cloud_object::{
        model::persistence::{CloudModel, CloudModelEvent},
        GenericStringObjectFormat, JsonObjectType,
    },
    drive::CloudObjectTypeAndId,
    editor::{EditorView, PropagateAndNoOpNavigationKeys, SingleLineEditorOptions, TextOptions},
    pane_group::Direction,
    search_bar::SearchBar,
    settings_view::mcp_servers::{
        server_card::{
            ServerCardEvent, ServerCardOptions, ServerCardStatus, ServerCardView, TitleChip,
        },
        style,
        update_modal::{UpdateModalBody, UpdateModalBodyEvent},
        ServerCardItemId,
    },
    ui_components::blended_colors,
    view_components::action_button::{
        ActionButton, ButtonSize, NakedTheme, PrimaryTheme, SecondaryTheme,
    },
    workflows::local_workflows::tail_command_for_shell,
    workspace::Workspace,
    workspaces::user_workspaces::UserWorkspaces,
};
use instant::{Duration, Instant};
use markdown_parser::{FormattedText, FormattedTextFragment, FormattedTextLine};
use settings::ToggleableSetting as _;
use std::cmp::Ordering;
use std::{collections::HashMap, path::PathBuf};
use strum::IntoEnumIterator;
use uuid::Uuid;
use warp_core::features::FeatureFlag;
use warp_core::send_telemetry_from_ctx;
use warp_core::ui::{appearance::AppearanceEvent, theme::color::internal_colors, Icon};
use warpui::{
    elements::{
        Align, Border, ChildView, ConstrainedBox, Container, CornerRadius, CrossAxisAlignment,
        Expanded, Fill, Flex, FormattedTextElement, HighlightedHyperlink, MainAxisAlignment,
        MainAxisSize, ParentElement, Radius, Text,
    },
    r#async::Timer,
    ui_components::{
        components::{Coords, UiComponent, UiComponentStyles},
        switch::SwitchStateHandle,
    },
    AppContext, Element, Entity, SingletonEntity, TypedActionView, View, ViewContext, ViewHandle,
};

const DESCRIPTION_TEXT: &str = "Add MCP servers to extend the Loom Agent's capabilities. MCP servers expose data sources or tools to agents through a standardized interface, essentially acting like plugins. Add a custom server, or use the presets to get started with popular servers. You can also find team servers that have been shared with you here. ";

#[derive(Debug, Clone)]
pub enum MCPServersListPageViewEvent {
    Add,
    Edit(ServerCardItemId),
    LogOut(ServerCardItemId, String),
    StartInstallation {
        templatable_mcp_server: TemplatableMCPServer,
        instructions_in_markdown: Option<String>,
        /// Where the install request was initiated from. List-page-originated
        /// events are always `InstallOrigin::InApp` because they are emitted in
        /// response to a direct user gesture on the gallery card. See
        /// `specs/GH686/product.md`.
        origin: InstallOrigin,
    },
    ShowModal,
    HideModal,
}

#[derive(Debug, Clone)]
pub enum MCPServersListPageViewAction {
    Add,
    CancelGitNexusAnalyzeCommand,
    ConfirmGitNexusAnalyzeCommand,
    #[cfg(feature = "private_orchestration")]
    CopyConductorMcpCommand,
    CopyGitNexusAnalyzeCommand,
    StartGitNexusAnalyzeFlow,
    ToggleFileBasedMcp,
}

const EMPTY_STATE_TEXT: &str = "Once you add a MCP server, it will be shown here.";
const NO_SEARCH_RESULTS_TEXT: &str = "No search results found";
const GITNEXUS_COMMAND_OUTPUT_LINE_LIMIT: usize = 80;
const GITNEXUS_PROGRESS_TICK_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone)]
struct GitNexusAnalyzeProgress {
    started_at: Instant,
    completed_duration: Option<Duration>,
    output: Vec<gitnexus::GitNexusCommandOutputLine>,
    total_output_line_count: usize,
}

impl GitNexusAnalyzeProgress {
    fn new() -> Self {
        Self {
            started_at: Instant::now(),
            completed_duration: None,
            output: Vec::new(),
            total_output_line_count: 0,
        }
    }

    fn elapsed(&self) -> Duration {
        self.completed_duration
            .unwrap_or_else(|| self.started_at.elapsed())
    }

    fn finish(&mut self, duration: Duration) {
        self.completed_duration = Some(duration);
    }

    fn finish_now(&mut self) {
        self.completed_duration = Some(self.started_at.elapsed());
    }

    fn push_output(&mut self, line: gitnexus::GitNexusCommandOutputLine) {
        self.total_output_line_count += 1;
        self.output.push(line);
        if self.output.len() > GITNEXUS_COMMAND_OUTPUT_LINE_LIMIT {
            self.output.remove(0);
        }
    }

    fn last_output(&self) -> Option<&gitnexus::GitNexusCommandOutputLine> {
        self.output.last()
    }

    fn output(&self) -> &[gitnexus::GitNexusCommandOutputLine] {
        self.output.as_slice()
    }
}

#[derive(Debug, Clone, Default)]
enum GitNexusAnalyzeState {
    #[default]
    Idle,
    Confirming {
        repo_path: PathBuf,
    },
    Running {
        repo_path: PathBuf,
        progress: GitNexusAnalyzeProgress,
        cancel_requested: bool,
    },
    Cancelled {
        result: gitnexus::GitNexusCommandResult,
        progress: GitNexusAnalyzeProgress,
    },
    Succeeded {
        result: gitnexus::GitNexusCommandResult,
        progress: GitNexusAnalyzeProgress,
    },
    Failed {
        repo_path: Option<PathBuf>,
        message: String,
        progress: Option<GitNexusAnalyzeProgress>,
    },
}

pub struct MCPServersListPageView {
    server_cards: HashMap<ServerCardItemId, ViewHandle<ServerCardView>>,
    gallery_server_cards: HashMap<ServerCardItemId, ViewHandle<ServerCardView>>,
    // MCP server cards for uninstalled file-based servers, grouped by provider.
    file_based_template_cards: HashMap<MCPProvider, Vec<ViewHandle<ServerCardView>>>,
    update_modal_state: ModalViewState<Modal<UpdateModalBody>>,
    search_editor: ViewHandle<EditorView>,
    search_bar: ViewHandle<SearchBar>,
    add_button: ViewHandle<ActionButton>,
    #[cfg(feature = "private_orchestration")]
    copy_conductor_mcp_button: ViewHandle<ActionButton>,
    copy_gitnexus_analyze_button: ViewHandle<ActionButton>,
    run_gitnexus_analyze_button: ViewHandle<ActionButton>,
    confirm_gitnexus_analyze_button: ViewHandle<ActionButton>,
    cancel_gitnexus_analyze_button: ViewHandle<ActionButton>,
    gitnexus_analyze_state: GitNexusAnalyzeState,
    gitnexus_analyze_cancel_tx: Option<async_channel::Sender<()>>,
    file_based_mcp_toggle: SwitchStateHandle,
}

impl MCPServersListPageView {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        Self::listen_to_cloud_model_events(ctx);

        // Subscribe to templatable MCP server manager state changes
        let templatable_manager = TemplatableMCPServerManager::handle(ctx);
        ctx.subscribe_to_model(&templatable_manager, |me, _, event, ctx| {
            me.handle_templatable_mcp_manager_event(event, ctx);
        });

        // Subscribe to MCP gallery server manager state changes
        let gallery_manager = MCPGalleryManager::handle(ctx);
        ctx.subscribe_to_model(&gallery_manager, |me, _, event, ctx| {
            me.handle_mcp_gallery_manager_event(event, ctx);
        });

        cfg_if::cfg_if!(
            if #[cfg(feature = "local_fs")] {
                // Refresh cards when active servers are spawned, removed, or logged out.
                let file_based_manager = FileBasedMCPManager::handle(ctx);
                ctx.subscribe_to_model(&file_based_manager, |me, _, event, ctx| match event {
                    FileBasedMCPManagerEvent::SpawnServers { .. }
                    | FileBasedMCPManagerEvent::DespawnServers { .. }
                    | FileBasedMCPManagerEvent::PurgeCredentials { .. } => {
                        // Refresh cards when servers are spawned or removed.
                        me.refresh_file_based_server_cards(ctx);
                    }
                    _ => {}
                });

                // Refresh cards when MCP config files are parsed or removed.
                let file_mcp_watcher = FileMCPWatcher::handle(ctx);
                ctx.subscribe_to_model(&file_mcp_watcher, |me, _, event, ctx| match event {
                    FileMCPWatcherEvent::ConfigParsed { .. }
                    | FileMCPWatcherEvent::ConfigRemoved { .. } => {
                        me.refresh_file_based_server_cards(ctx);
                    }
                    _ => {}
                });
            }
        );

        // Re-render when the file-based MCP enabled setting changes.
        ctx.subscribe_to_model(&AISettings::handle(ctx), |me, _, event, ctx| {
            if matches!(event, AISettingsChangedEvent::FileBasedMcpEnabled { .. }) {
                me.refresh_file_based_server_cards(ctx);
            }
        });

        let appearance = Appearance::handle(ctx);
        ctx.subscribe_to_model(&appearance, move |me, _, event, ctx| {
            if let AppearanceEvent::ThemeChanged = event {
                let appearance = Appearance::as_ref(ctx);
                let search_bar_styles = UiComponentStyles {
                    background: Some(internal_colors::neutral_2(appearance.theme()).into()),
                    border_color: Some(internal_colors::neutral_4(appearance.theme()).into()),
                    border_radius: Some(CornerRadius::with_all(Radius::Pixels(4.))),
                    padding: Some(Coords {
                        top: 8.,
                        bottom: 8.,
                        left: 12.,
                        right: 12.,
                    }),
                    ..Default::default()
                };
                me.search_bar.update(ctx, |search_bar, _| {
                    search_bar.with_style(search_bar_styles)
                });
            }
        });

        let update_modal_body = ctx.add_typed_action_view(|_ctx| UpdateModalBody::new());
        ctx.subscribe_to_view(&update_modal_body, |me, _, event, ctx| {
            me.handle_update_modal_body_event(event, ctx);
        });

        let update_modal = ctx.add_typed_action_view(|ctx| {
            Modal::new(None, update_modal_body, ctx).with_body_style(UiComponentStyles {
                padding: Some(Coords::uniform(0.)),
                ..Default::default()
            })
        });
        ctx.subscribe_to_view(&update_modal, |me, _, event, ctx| {
            me.handle_update_modal_event(event, ctx);
        });

        let update_modal_state = ModalViewState::new(update_modal);

        let gallery_server_cards = Self::create_gallery_server_cards(ctx);
        for server_card in gallery_server_cards.values() {
            ctx.subscribe_to_view(server_card, |me, _, event, ctx| {
                me.handle_server_card_event(event, ctx);
            });
        }

        let search_editor_text = TextOptions::ui_text(None, appearance.as_ref(ctx));
        let search_editor = {
            let options = SingleLineEditorOptions {
                text: search_editor_text,
                propagate_and_no_op_vertical_navigation_keys:
                    PropagateAndNoOpNavigationKeys::Always,
                ..Default::default()
            };
            ctx.add_typed_action_view(|ctx| EditorView::single_line(options, ctx))
        };
        ctx.subscribe_to_view(&search_editor, move |_, _, _, ctx| {
            ctx.notify();
        });

        search_editor.update(ctx, |editor, ctx| {
            editor.clear_buffer_and_reset_undo_stack(ctx);
            editor.set_placeholder_text("Search MCP Servers", ctx);
        });
        let search_bar = ctx.add_typed_action_view(|_| SearchBar::new(search_editor.clone()));

        let add_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Add", NakedTheme)
                .with_icon(Icon::Plus)
                .on_click(|ctx| ctx.dispatch_typed_action(MCPServersListPageViewAction::Add))
        });
        #[cfg(feature = "private_orchestration")]
        let copy_conductor_mcp_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Copy MCP command", NakedTheme)
                .with_icon(Icon::Copy)
                .with_size(ButtonSize::Small)
                .with_tooltip(format!("Copy `{}`", conductor::MCP_COMMAND))
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(MCPServersListPageViewAction::CopyConductorMcpCommand)
                })
        });
        let copy_gitnexus_analyze_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Copy index command", NakedTheme)
                .with_icon(Icon::Copy)
                .with_size(ButtonSize::Small)
                .with_tooltip(format!("Copy `{}`", gitnexus::ANALYZE_COMMAND))
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(
                        MCPServersListPageViewAction::CopyGitNexusAnalyzeCommand,
                    )
                })
        });
        let run_gitnexus_analyze_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Run index", SecondaryTheme)
                .with_icon(Icon::Play)
                .with_size(ButtonSize::Small)
                .with_tooltip("Run GitNexus indexing for the active local repository")
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(
                        MCPServersListPageViewAction::StartGitNexusAnalyzeFlow,
                    )
                })
        });
        let confirm_gitnexus_analyze_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Run now", PrimaryTheme)
                .with_icon(Icon::Play)
                .with_size(ButtonSize::Small)
                .with_tooltip("Run the confirmed GitNexus index command")
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(
                        MCPServersListPageViewAction::ConfirmGitNexusAnalyzeCommand,
                    )
                })
        });
        let cancel_gitnexus_analyze_button = ctx.add_typed_action_view(|_| {
            ActionButton::new("Cancel", NakedTheme)
                .with_icon(Icon::X)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(
                        MCPServersListPageViewAction::CancelGitNexusAnalyzeCommand,
                    )
                })
        });

        let mut me = Self {
            server_cards: Default::default(),
            gallery_server_cards,
            file_based_template_cards: Default::default(),
            update_modal_state,
            search_editor,
            search_bar,
            add_button,
            #[cfg(feature = "private_orchestration")]
            copy_conductor_mcp_button,
            copy_gitnexus_analyze_button,
            run_gitnexus_analyze_button,
            confirm_gitnexus_analyze_button,
            cancel_gitnexus_analyze_button,
            gitnexus_analyze_state: Default::default(),
            gitnexus_analyze_cancel_tx: None,
            file_based_mcp_toggle: Default::default(),
        };

        me.create_server_cards(ctx);
        me.create_file_based_server_cards(ctx);
        me
    }

    fn listen_to_cloud_model_events(ctx: &mut ViewContext<Self>) {
        let cloud_model = CloudModel::handle(ctx);
        ctx.subscribe_to_model(&cloud_model, |me, _, event, ctx| match event {
            CloudModelEvent::ObjectUpdated {
                type_and_id:
                    CloudObjectTypeAndId::GenericStringObject {
                        object_type: GenericStringObjectFormat::Json(JsonObjectType::MCPServer),
                        id: _,
                    },
                source: _,
            }
            | CloudModelEvent::ObjectTrashed {
                type_and_id:
                    CloudObjectTypeAndId::GenericStringObject {
                        object_type: GenericStringObjectFormat::Json(JsonObjectType::MCPServer),
                        id: _,
                    },
                source: _,
            }
            | CloudModelEvent::ObjectUntrashed {
                type_and_id:
                    CloudObjectTypeAndId::GenericStringObject {
                        object_type: GenericStringObjectFormat::Json(JsonObjectType::MCPServer),
                        id: _,
                    },
                source: _,
            }
            | CloudModelEvent::ObjectCreated {
                type_and_id:
                    CloudObjectTypeAndId::GenericStringObject {
                        object_type: GenericStringObjectFormat::Json(JsonObjectType::MCPServer),
                        id: _,
                    },
            }
            | CloudModelEvent::ObjectDeleted {
                type_and_id:
                    CloudObjectTypeAndId::GenericStringObject {
                        object_type: GenericStringObjectFormat::Json(JsonObjectType::MCPServer),
                        id: _,
                    },
                folder_id: _,
            }
            | CloudModelEvent::ObjectSynced {
                type_and_id:
                    CloudObjectTypeAndId::GenericStringObject {
                        object_type: GenericStringObjectFormat::Json(JsonObjectType::MCPServer),
                        id: _,
                    },
                client_id: _,
                server_id: _,
            } => {
                me.refresh_server_cards(ctx);
            }
            _ => {}
        });
    }

    fn is_shared(item_id: ServerCardItemId, app: &AppContext) -> bool {
        match item_id {
            ServerCardItemId::TemplatableMCP(template_uuid) => {
                TemplatableMCPServerManager::as_ref(app)
                    .is_server_template_shared(template_uuid, app)
            }
            ServerCardItemId::TemplatableMCPInstallation(installation_uuid) => {
                TemplatableMCPServerManager::as_ref(app)
                    .is_server_installation_shared(installation_uuid, app)
            }
            ServerCardItemId::GalleryMCP(_) | ServerCardItemId::FileBasedMCP(_) => false,
        }
    }

    fn is_shareable(
        item_id: ServerCardItemId,
        server_card_status: ServerCardStatus,
        ctx: &mut ViewContext<Self>,
    ) -> bool {
        if !UserWorkspaces::as_ref(ctx).has_teams() {
            return false;
        }
        if TemplatableMCPServerManager::get_first_team_space_id(ctx).is_none() {
            return false;
        }
        match item_id {
            ServerCardItemId::TemplatableMCP(_)
            | ServerCardItemId::TemplatableMCPInstallation(_) => {
                let is_shared = Self::is_shared(item_id, ctx);
                let is_running = matches!(server_card_status, ServerCardStatus::Running);
                !is_shared && is_running
            }
            ServerCardItemId::GalleryMCP(_) | ServerCardItemId::FileBasedMCP(_) => false,
        }
    }

    fn register_server_card(&mut self, server_card: ServerCardView, ctx: &mut ViewContext<Self>) {
        let item_id = server_card.item_id;
        let handle = ctx.add_typed_action_view(move |_ctx| server_card);
        self.server_cards.insert(item_id, handle.clone());
        ctx.subscribe_to_view(&handle, |me, _, event, ctx| {
            me.handle_server_card_event(event, ctx);
        });
        ctx.notify();
    }

    fn create_template_server_card(
        &mut self,
        template: &TemplatableMCPServer,
        ctx: &mut ViewContext<Self>,
    ) {
        let template_uuid = template.uuid;
        let item_id = ServerCardItemId::TemplatableMCP(template_uuid);
        let title_chip_text = Self::get_title_chip_text(item_id, template_uuid, ctx);
        let server_card_status = ServerCardStatus::AvailableToSave;
        let is_shareable = Self::is_shareable(item_id, server_card_status, ctx);

        let server_card = ServerCardView::new(
            item_id,
            template.name.clone(),
            template
                .description
                .clone()
                .or_else(|| Some("Available to install".to_string())),
            None, // Templates can never have tools
            None, // Templates cannot have an error
            title_chip_text.into_iter().collect(),
            ServerCardOptions {
                show_share_icon_button: is_shareable,
                ..server_card_status.into()
            },
        );
        self.register_server_card(server_card, ctx);
    }

    fn create_installation_server_card(
        &mut self,
        installation: &TemplatableMCPServerInstallation,
        ctx: &mut ViewContext<Self>,
    ) {
        let installation_uuid = installation.uuid();
        let item_id = ServerCardItemId::TemplatableMCPInstallation(installation_uuid);
        let uses_oauth = Self::should_show_oauth_components(item_id, ctx);
        let server_card_status =
            match TemplatableMCPServerManager::as_ref(ctx).get_server_state(installation_uuid) {
                Some(state) => state.into(),
                None => ServerCardStatus::Installed,
            };
        let is_shareable = Self::is_shareable(item_id, server_card_status, ctx);
        let is_update_available = TemplatableMCPServerManager::as_ref(ctx)
            .is_update_available_for_installation(installation_uuid, ctx);
        let is_authorized_editor =
            TemplatableMCPServerManager::handle(ctx).read(ctx, |templatable_manager, ctx| {
                templatable_manager.is_authorized_editor(installation.template_uuid(), ctx)
            });
        let should_show_update_symbol = is_authorized_editor && is_update_available;

        let title_chip_text = Self::get_title_chip_text(item_id, installation.template_uuid(), ctx);
        let description = installation.templatable_mcp_server().description.clone();
        let tools = (server_card_status == ServerCardStatus::Running).then_some(
            TemplatableMCPServerManager::as_ref(ctx)
                .tools_for_server(installation_uuid)
                .iter()
                .map(|tool| tool.name.to_string())
                .collect(),
        );
        let error_text = if server_card_status == ServerCardStatus::Error {
            // Get specific error message if available
            TemplatableMCPServerManager::as_ref(ctx)
                .get_server_error_message(installation_uuid)
                .map(|s| s.to_string())
        } else {
            None
        };

        let server_card = ServerCardView::new(
            item_id,
            installation.templatable_mcp_server().name.clone(),
            description,
            tools,
            error_text,
            title_chip_text.into_iter().collect(),
            ServerCardOptions {
                show_log_out_icon_button: uses_oauth,
                show_share_icon_button: is_shareable,
                show_update_available_icon_button: should_show_update_symbol,
                ..server_card_status.into()
            },
        );
        self.register_server_card(server_card, ctx);
    }

    fn create_server_cards(&mut self, ctx: &mut ViewContext<Self>) {
        let template_servers: HashMap<Uuid, TemplatableMCPServer> =
            TemplatableMCPServerManager::as_ref(ctx)
                .get_all_templatable_mcp_servers()
                .iter()
                .map(|&template| (template.uuid, template.clone()))
                .collect();
        let installed_servers: HashMap<Uuid, TemplatableMCPServerInstallation> =
            TemplatableMCPServerManager::as_ref(ctx)
                .get_installed_templatable_servers()
                .clone();

        let mut uninstalled_templates = template_servers;
        for installed_server in installed_servers.values() {
            uninstalled_templates.remove(&installed_server.template_uuid());
        }

        // Create all the server cards
        self.server_cards = Default::default();
        for (_, installation) in installed_servers {
            self.create_installation_server_card(&installation, ctx);
        }
        for (_, template) in uninstalled_templates {
            self.create_template_server_card(&template, ctx);
        }
    }

    fn refresh_server_cards(&mut self, ctx: &mut ViewContext<Self>) {
        self.create_server_cards(ctx);
    }

    fn create_gallery_server_cards(
        ctx: &mut ViewContext<Self>,
    ) -> HashMap<ServerCardItemId, ViewHandle<ServerCardView>> {
        let gallery_manager = MCPGalleryManager::handle(ctx);
        let gallery_items = gallery_manager.as_ref(ctx).get_gallery();

        gallery_items
            .into_iter()
            .map(|gallery_item| {
                let item_id = ServerCardItemId::GalleryMCP(gallery_item.uuid());
                (
                    item_id,
                    ctx.add_typed_action_view(move |_ctx| {
                        ServerCardView::new(
                            item_id,
                            gallery_item.title(),
                            Some(gallery_item.description()),
                            None,
                            None,
                            vec![],
                            ServerCardStatus::AvailableToSave.into(),
                        )
                    }),
                )
            })
            .collect()
    }

    fn share_templatable_mcp_server(&mut self, template_uuid: Uuid, ctx: &mut ViewContext<Self>) {
        TemplatableMCPServerManager::handle(ctx).update(ctx, |templatable_manager, ctx| {
            templatable_manager.share_templatable_mcp_server(template_uuid, ctx);
        });
    }

    fn share_templatable_mcp_server_installation(
        &mut self,
        installation_uuid: Uuid,
        ctx: &mut ViewContext<Self>,
    ) {
        TemplatableMCPServerManager::handle(ctx).update(ctx, |templatable_manager, ctx| {
            templatable_manager.share_templatable_mcp_server_installation(installation_uuid, ctx);
        });
    }

    pub fn delete_server(&mut self, item_id: ServerCardItemId, ctx: &mut ViewContext<Self>) {
        match item_id {
            ServerCardItemId::TemplatableMCP(template_uuid) => {
                TemplatableMCPServerManager::handle(ctx).update(
                    ctx,
                    |mcp_server_manager: &mut TemplatableMCPServerManager, ctx| {
                        mcp_server_manager.delete_templatable_mcp_server(template_uuid, ctx);
                    },
                );
            }
            ServerCardItemId::TemplatableMCPInstallation(installation_uuid) => {
                let template_uuid =
                    TemplatableMCPServerManager::as_ref(ctx).get_template_uuid(installation_uuid);

                // Deleting the template will also delete the installation
                if let Some(template_uuid) = template_uuid {
                    TemplatableMCPServerManager::handle(ctx).update(
                        ctx,
                        |mcp_server_manager: &mut TemplatableMCPServerManager, ctx| {
                            mcp_server_manager.delete_templatable_mcp_server(template_uuid, ctx);
                        },
                    );

                    self.server_cards
                        .remove(&ServerCardItemId::TemplatableMCPInstallation(
                            installation_uuid,
                        ));
                }
            }
            ServerCardItemId::GalleryMCP(_) => {
                log::warn!("Delete is not implemented for gallery MCP items.")
            }
            ServerCardItemId::FileBasedMCP(_) => {
                log::warn!("Delete is not implemented for file-based MCP servers.")
            }
        }

        ctx.notify();
    }

    fn toggle_server_running_templatable(
        &self,
        installation_uuid: Uuid,
        switch_state: bool,
        ctx: &mut ViewContext<Self>,
    ) {
        match switch_state {
            true => {
                TemplatableMCPServerManager::handle(ctx).update(ctx, |mcp_server_manager, ctx| {
                    mcp_server_manager.spawn_server(installation_uuid, ctx);
                });
            }
            false => {
                TemplatableMCPServerManager::handle(ctx).update(ctx, |mcp_server_manager, ctx| {
                    mcp_server_manager.shutdown_server(installation_uuid, ctx);
                })
            }
        }
    }

    fn get_server_card(
        &mut self,
        item_id: ServerCardItemId,
    ) -> Option<&mut ViewHandle<ServerCardView>> {
        self.server_cards.get_mut(&item_id)
    }

    fn should_show_oauth_components(item_id: ServerCardItemId, ctx: &AppContext) -> bool {
        match item_id {
            ServerCardItemId::TemplatableMCP(_) => false,
            ServerCardItemId::TemplatableMCPInstallation(uuid) => {
                let template_uuid =
                    TemplatableMCPServerManager::as_ref(ctx).get_template_uuid(uuid);
                if let Some(template_uuid) = template_uuid {
                    TemplatableMCPServerManager::as_ref(ctx)
                        .has_oauth_credentials_for_server(template_uuid)
                } else {
                    false
                }
            }
            ServerCardItemId::FileBasedMCP(uuid) => FileBasedMCPManager::as_ref(ctx)
                .get_installation_by_uuid(uuid)
                .is_some_and(|installation| {
                    installation.hash().is_some_and(|hash| {
                        TemplatableMCPServerManager::as_ref(ctx)
                            .has_oauth_credentials_for_file_based_server(hash)
                    })
                }),
            ServerCardItemId::GalleryMCP(_) => false,
        }
    }

    fn open_logs_for_server(&self, log_file_path: &PathBuf, ctx: &mut ViewContext<Self>) {
        let window_id = ctx.window_id();
        let Some(workspace_view_handle) = ctx
            .views_of_type::<Workspace>(window_id)
            .and_then(|views| views.first().cloned())
        else {
            log::error!("Could not find workspace when attempting to open MCP logs.");
            return;
        };

        workspace_view_handle.update(ctx, |workspace, ctx| {
            let active_pane_group = workspace.active_tab_pane_group();

            // If there's an active terminal session and it's not busy, return it.
            // If there is no terminal session open, add a terminal pane to the right and return the new terminal view handle.
            active_pane_group.update(ctx, |pane_group, ctx| {
                pane_group.add_terminal_pane(Direction::Right, None /*chosen_shell*/, ctx);
            });
            let Some(terminal_view_handle) = active_pane_group.as_ref(ctx).active_session_view(ctx)
            else {
                log::error!("Could not get terminal view handle when attempting to open MCP logs.");
                return;
            };

            terminal_view_handle.update(ctx, |terminal, ctx| {
                let shell_family = terminal.shell_family(ctx);
                let tail_command = tail_command_for_shell(shell_family, log_file_path);
                terminal.set_pending_command(&tail_command, ctx);
            });
        })
    }

    fn handle_server_card_event(&mut self, event: &ServerCardEvent, ctx: &mut ViewContext<Self>) {
        match event {
            ServerCardEvent::Edit(item_id) => {
                ctx.emit(MCPServersListPageViewEvent::Edit(*item_id));
            }
            ServerCardEvent::Share(item_id) => match item_id {
                ServerCardItemId::TemplatableMCP(template_uuid) => {
                    self.share_templatable_mcp_server(*template_uuid, ctx);
                }
                ServerCardItemId::TemplatableMCPInstallation(installation_uuid) => {
                    self.share_templatable_mcp_server_installation(*installation_uuid, ctx);
                }
                ServerCardItemId::GalleryMCP(_) => {
                    log::error!("Share is not implemented for gallery MCP items.")
                }
                ServerCardItemId::FileBasedMCP(_) => {
                    log::error!("Share is not implemented for file-based MCP servers.")
                }
            },
            ServerCardEvent::ViewLogs(item_id) => match item_id {
                ServerCardItemId::TemplatableMCP(_) => {
                    log::error!("Viewing logs is not implemented for templatable MCP.");
                }
                ServerCardItemId::TemplatableMCPInstallation(installation_uuid) => {
                    if let Some(template_uuid) = TemplatableMCPServerManager::as_ref(ctx)
                        .get_template_uuid(*installation_uuid)
                    {
                        let log_path = logs::log_file_path_from_uuid(&template_uuid);
                        self.open_logs_for_server(&log_path, ctx);
                    } else {
                        log::error!(
                            "Could not find template_uuid for installation {installation_uuid}"
                        );
                    }
                }
                ServerCardItemId::FileBasedMCP(uuid) => {
                    if let Some(installation) =
                        FileBasedMCPManager::as_ref(ctx).get_installation_by_uuid(*uuid)
                    {
                        let log_path = logs::log_file_path_from_uuid(&installation.template_uuid());
                        self.open_logs_for_server(&log_path, ctx);
                    } else {
                        log::error!("Could not find installation for file-based server {uuid}");
                    }
                }
                ServerCardItemId::GalleryMCP(_) => {
                    log::error!("Viewing logs is not implemented for gallery MCP items.")
                }
            },
            ServerCardEvent::ToggleRunningSwitch(item_id, switch_state) => match item_id {
                ServerCardItemId::TemplatableMCP(_) => {
                    log::error!("Running a server is not implemented for templatable MCP.");
                }
                ServerCardItemId::TemplatableMCPInstallation(uuid) => {
                    self.toggle_server_running_templatable(*uuid, *switch_state, ctx);
                }
                ServerCardItemId::FileBasedMCP(uuid) => {
                    self.toggle_server_running_file_based(*uuid, *switch_state, ctx);
                }
                ServerCardItemId::GalleryMCP(_) => {
                    log::error!("Running a server is not implemented for gallery MCP items.")
                }
            },
            ServerCardEvent::Install(item_id) => match item_id {
                ServerCardItemId::FileBasedMCP(uuid) => {
                    // Clicking the template card for a file-based server starts it.
                    self.toggle_server_running_file_based(*uuid, true, ctx);
                }
                ServerCardItemId::TemplatableMCP(template_uuid) => {
                    let templatable_mcp_server = TemplatableMCPServerManager::as_ref(ctx)
                        .get_templatable_mcp_server(*template_uuid);
                    let is_shared = TemplatableMCPServerManager::as_ref(ctx)
                        .is_server_template_shared(*template_uuid, ctx);

                    if let Some(templatable_mcp_server) = templatable_mcp_server {
                        ctx.emit(MCPServersListPageViewEvent::StartInstallation {
                            templatable_mcp_server: templatable_mcp_server.clone(),
                            instructions_in_markdown: None,
                            origin: InstallOrigin::InApp,
                        });
                        let source: MCPTemplateInstallationSource = match is_shared {
                            true => MCPTemplateInstallationSource::Shared,
                            false => MCPTemplateInstallationSource::Local,
                        };
                        send_telemetry_from_ctx!(
                            TelemetryEvent::MCPTemplateInstalled { source },
                            ctx
                        );
                    }
                }
                ServerCardItemId::TemplatableMCPInstallation(_) => {
                    log::warn!("Installing is not supported for templatable MCP installations.");
                }
                ServerCardItemId::GalleryMCP(gallery_uuid) => {
                    self.install_from_gallery(*gallery_uuid, ctx);
                }
            },
            ServerCardEvent::InstallServerUpdate(item_id) => {
                let ServerCardItemId::TemplatableMCPInstallation(installation_uuid) = item_id
                else {
                    log::error!(
                        "Install server update is only supported for templatable MCP installations"
                    );
                    return;
                };
                self.start_server_update(*installation_uuid, ctx);
            }
            ServerCardEvent::LogOut(item_id) => {
                if let Some(server_card) = self.get_server_card(*item_id) {
                    let server_name = server_card.as_ref(ctx).title();
                    ctx.emit(MCPServersListPageViewEvent::LogOut(
                        *item_id,
                        server_name.to_string(),
                    ));
                    ctx.notify();
                }
            }
        }
    }

    fn start_server_update(&mut self, installation_uuid: Uuid, ctx: &mut ViewContext<Self>) {
        let Some(installation) =
            TemplatableMCPServerManager::as_ref(ctx).get_installed_server(&installation_uuid)
        else {
            log::warn!("Cannot update server {installation_uuid}: Could not find installation.");
            return;
        };
        let server_name = installation.templatable_mcp_server().name.clone();
        let available_updates = TemplatableMCPServerManager::as_ref(ctx)
            .get_updates_available_for_installation(installation_uuid, ctx);

        // Automatically install it if there's only one update available, otherwise open the modal so the user can select which one they want to proceed with
        if available_updates.len() == 1 {
            self.process_server_update(installation_uuid, available_updates[0].clone(), ctx);
        } else {
            self.update_modal_state.view.update(ctx, |modal, ctx| {
                modal.body().update(ctx, |body, ctx| {
                    body.set_installation(installation_uuid, server_name, available_updates);
                    ctx.notify();
                });
            });
            self.update_modal_state.open();
            ctx.focus(&self.update_modal_state.view);
            ctx.emit(MCPServersListPageViewEvent::ShowModal);
        }
        ctx.notify();
    }

    fn process_server_update(
        &mut self,
        installation_uuid: Uuid,
        update: MCPServerUpdate,
        ctx: &mut ViewContext<Self>,
    ) {
        let installation =
            TemplatableMCPServerManager::as_ref(ctx).get_installed_server(&installation_uuid);
        let Some(installation) = installation else {
            log::warn!(
                "Failed to update MCP server: Could not find installation {installation_uuid}"
            );
            return;
        };
        let local_templatable_mcp_server = installation.templatable_mcp_server();

        match update {
            MCPServerUpdate::CloudTemplate { .. } => {
                let latest_templatable_mcp_server = TemplatableMCPServerManager::as_ref(ctx)
                    .get_templatable_mcp_server(installation.template_uuid())
                    .cloned();
                let Some(latest_templatable_mcp_server) = latest_templatable_mcp_server else {
                    log::warn!(
                        "Failed to update MCP server: Could not find templatable MCP server for installation {installation_uuid}"
                    );
                    return;
                };

                if local_templatable_mcp_server.version == latest_templatable_mcp_server.version {
                    log::warn!("Failed to update MCP server: Installed server is up to date");
                    return;
                }
                if local_templatable_mcp_server.version > latest_templatable_mcp_server.version {
                    log::warn!(
                        "Failed to update MCP server: Installed server is ahead of the latest template"
                    );
                    return;
                }

                self.update_installation_via_template(
                    installation.clone(),
                    latest_templatable_mcp_server,
                    ctx,
                );
                // We do not have to update the cloud template, because this update came from a cloud template
                log::info!(
                    "Successfully updated server {installation_uuid} with the newest cloud template."
                );

                // Show the toast that the server updated, even though we don't update the cloud template in this case
                let window_id = ctx.window_id();
                ToastStack::handle(ctx).update(ctx, |toast_stack, ctx| {
                    let toast = DismissibleToast::success(String::from("MCP server updated"));
                    toast_stack.add_ephemeral_toast(toast, window_id, ctx);
                });
            }
            MCPServerUpdate::Gallery { .. } => {
                let Some(GalleryData {
                    gallery_item_id,
                    version: installed_gallery_version,
                }) = local_templatable_mcp_server.gallery_data
                else {
                    log::warn!(
                        "Failed to update MCP server to newest gallery version: Installed server is not from the MCP gallery."
                    );
                    return;
                };
                let Some(gallery_item) =
                    MCPGalleryManager::as_ref(ctx).get_gallery_item(gallery_item_id)
                else {
                    log::warn!(
                        "Failed to update MCP server to newest gallery version: Could not find gallery item with uuid {gallery_item_id}"
                    );
                    return;
                };

                if installed_gallery_version == gallery_item.version() {
                    log::warn!(
                        "Failed to update MCP server to newest gallery version: Installed server is up to date"
                    );
                    return;
                }
                if installed_gallery_version > gallery_item.version() {
                    log::warn!(
                        "Failed to update MCP server to newest gallery version: Installed server is ahead of the latest gallery item"
                    );
                    return;
                }

                let Some(gallery_templatable_mcp_server) =
                    MCPGalleryManager::as_ref(ctx).get_templatable_mcp_server(gallery_item_id)
                else {
                    log::warn!(
                        "Failed to update MCP server to newest gallery version: Could not find newest gallery item"
                    );
                    return;
                };

                // We need to update both the cloud template and the installation
                let new_template = TemplatableMCPServer {
                    uuid: installation.template_uuid(),
                    ..gallery_templatable_mcp_server.clone()
                };
                self.update_installation_via_template(
                    installation.clone(),
                    new_template.clone(),
                    ctx,
                );
                TemplatableMCPServerManager::handle(ctx).update(ctx, |templatable_manager, ctx| {
                    templatable_manager.update_templatable_mcp_server(new_template, ctx);
                });
                log::info!(
                    "Successfully updated server {installation_uuid} with the newest gallery template."
                );
                // We don't need to manually show a toast, because it will appear once the cloud template update goes through
            }
        };
    }

    fn update_installation_via_template(
        &mut self,
        installation: TemplatableMCPServerInstallation,
        new_templatable_mcp_server: TemplatableMCPServer,
        ctx: &mut ViewContext<Self>,
    ) {
        let installation_uuid = installation.uuid();
        if installation.template_uuid() != new_templatable_mcp_server.uuid {
            log::warn!(
                "Unable to update installation: installation template uuid differs from the new template uuid."
            );
            return;
        }

        let local_templatable_mcp_server = installation.templatable_mcp_server();

        if local_templatable_mcp_server.template.json == new_templatable_mcp_server.template.json
            || local_templatable_mcp_server.template.variables
                == new_templatable_mcp_server.template.variables
        {
            // Re-install the server with the same variable values
            // This will also bump the version of the installed server
            TemplatableMCPServerManager::handle(ctx).update(ctx, |manager, ctx| {
                manager.update_templatable_mcp_server_installation(
                    installation_uuid,
                    &new_templatable_mcp_server,
                    true,
                    ctx,
                );
            });
            return;
        }

        // Breaking changes are detected, uninstall the server and trigger the installation modal
        TemplatableMCPServerManager::handle(ctx).update(ctx, |manager, ctx| {
            manager.delete_templatable_mcp_server_installation(installation_uuid, ctx);
        });
        ctx.emit(MCPServersListPageViewEvent::StartInstallation {
            templatable_mcp_server: new_templatable_mcp_server,
            instructions_in_markdown: None,
            origin: InstallOrigin::InApp,
        });
        ctx.notify();
    }

    fn install_from_gallery(&mut self, gallery_uuid: Uuid, ctx: &mut ViewContext<Self>) {
        let gallery_server = MCPGalleryManager::as_ref(ctx).get_gallery_item(gallery_uuid);
        let Some(gallery_server) = gallery_server else {
            log::warn!(
                "Could not install gallery item {gallery_uuid}: Unable to find gallery item with matching id."
            );
            return;
        };

        let instructions = gallery_server.instructions_in_markdown().cloned();
        log::info!(
            "[ListPage] Installing from gallery with instructions: {:?}",
            instructions.as_ref().map(|s| truncate_from_end(s, 53))
        );
        let templatable_server: Result<TemplatableMCPServer, String> =
            gallery_server.clone().try_into();
        match templatable_server {
            Ok(templatable_server) => {
                ctx.emit(MCPServersListPageViewEvent::StartInstallation {
                    templatable_mcp_server: templatable_server,
                    instructions_in_markdown: instructions,
                    origin: InstallOrigin::InApp,
                });
                send_telemetry_from_ctx!(
                    TelemetryEvent::MCPTemplateInstalled {
                        source: MCPTemplateInstallationSource::Gallery
                    },
                    ctx
                );
            }
            Err(e) => {
                log::warn!("Could not install gallery item {gallery_uuid}: {e}");
            }
        };
    }

    fn handle_update_modal_body_event(
        &mut self,
        event: &UpdateModalBodyEvent,
        ctx: &mut ViewContext<Self>,
    ) {
        match event {
            UpdateModalBodyEvent::Cancel => {
                self.update_modal_state.view.update(ctx, |modal, ctx| {
                    modal.body().update(ctx, |body, _ctx| {
                        body.clear();
                    });
                });
                self.update_modal_state.close();
                ctx.emit(MCPServersListPageViewEvent::HideModal);
                ctx.notify();
            }
            UpdateModalBodyEvent::Update {
                installation_uuid,
                update,
            } => {
                let Some(installation_uuid) = installation_uuid else {
                    log::warn!("Cannot update installation with uuid of None");
                    return;
                };
                self.process_server_update(*installation_uuid, update.clone(), ctx);
                self.update_modal_state.view.update(ctx, |modal, ctx| {
                    modal.body().update(ctx, |body, _ctx| {
                        body.clear();
                    });
                });
                self.update_modal_state.close();
                ctx.emit(MCPServersListPageViewEvent::HideModal);
                ctx.notify();
            }
        }
    }

    fn handle_update_modal_event(&mut self, event: &ModalEvent, ctx: &mut ViewContext<Self>) {
        match event {
            ModalEvent::Close => {
                self.update_modal_state.close();
                ctx.emit(MCPServersListPageViewEvent::HideModal);
                ctx.notify();
            }
        }
    }

    fn handle_templatable_mcp_manager_event(
        &mut self,
        event: &TemplatableMCPServerManagerEvent,
        ctx: &mut ViewContext<Self>,
    ) {
        match event {
            TemplatableMCPServerManagerEvent::StateChanged { uuid: _, state: _ }
            | TemplatableMCPServerManagerEvent::ServerInstallationAdded(_)
            | TemplatableMCPServerManagerEvent::ServerInstallationDeleted(_)
            | TemplatableMCPServerManagerEvent::TemplatableMCPServersUpdated
            | TemplatableMCPServerManagerEvent::LegacyServerConverted => {
                self.refresh_server_cards(ctx);
                self.refresh_file_based_server_cards(ctx);
            }
        }
    }

    fn handle_mcp_gallery_manager_event(
        &mut self,
        event: &MCPGalleryManagerEvent,
        ctx: &mut ViewContext<Self>,
    ) {
        match event {
            MCPGalleryManagerEvent::ItemsRefreshed => {
                self.refresh_gallery_cards(ctx);
                // We also need to refresh the server cards, because they use the gallery information to determine if an update is available
                self.refresh_server_cards(ctx);
            }
        }
    }

    fn refresh_gallery_cards(&mut self, ctx: &mut ViewContext<Self>) {
        self.gallery_server_cards = Self::create_gallery_server_cards(ctx);
        for server_card_handle in self.gallery_server_cards.values() {
            ctx.subscribe_to_view(server_card_handle, |me, _, event, ctx| {
                me.handle_server_card_event(event, ctx);
            });
        }
        ctx.notify();
    }

    pub fn get_modal_content(&self) -> Option<Box<dyn Element>> {
        if self.update_modal_state.is_open() {
            Some(self.update_modal_state.render())
        } else {
            None
        }
    }

    fn server_card_handle_matches_search(
        handle: &ViewHandle<ServerCardView>,
        search_term: &str,
        app: &AppContext,
    ) -> bool {
        let search_lower = search_term.to_lowercase();
        search_lower.is_empty()
            || handle
                .as_ref(app)
                .title()
                .to_lowercase()
                .contains(&search_lower)
    }

    fn render_file_based_mcp_section(
        &self,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let ai_settings = AISettings::as_ref(app);
        let is_enabled = *ai_settings.file_based_mcp_enabled;
        let is_any_ai_enabled = ai_settings.is_any_ai_enabled(app);

        let label = render_body_item_label::<MCPServersListPageViewAction>(
            "Auto-spawn servers from third-party agents".to_string(),
            None,
            None,
            LocalOnlyIconState::Hidden,
            ToggleState::Enabled,
            appearance,
        );

        let switch = appearance
            .ui_builder()
            .switch(self.file_based_mcp_toggle.clone())
            .check(is_enabled)
            .with_disabled(!is_any_ai_enabled)
            .with_disabled_styles(UiComponentStyles {
                background: Some(Fill::Solid(internal_colors::neutral_4(appearance.theme()))),
                foreground: Some(Fill::Solid(internal_colors::neutral_5(appearance.theme()))),
                ..Default::default()
            })
            .build()
            .on_click(move |ctx, _, _| {
                if !is_any_ai_enabled {
                    return;
                }
                ctx.dispatch_typed_action(MCPServersListPageViewAction::ToggleFileBasedMcp);
            })
            .finish();

        let toggle_row = build_toggle_element(label, switch, appearance, None);

        static FILE_BASED_MCP_DESCRIPTION_FRAGMENTS: std::sync::LazyLock<
            Vec<FormattedTextFragment>,
        > = std::sync::LazyLock::new(|| {
            vec![
                FormattedTextFragment::plain_text(
                    "Automatically detect and spawn MCP servers from globally-scoped third-party AI agent configuration files (e.g. in your home directory). Servers detected inside a repository are never spawned automatically and must be enabled individually in the \"Detected from\" sections below. ",
                ),
                FormattedTextFragment::hyperlink(
                    "See supported providers.",
                    "https://github.com/rustcor-foundry/loom",
                ),
            ]
        });

        let description = FormattedTextElement::new(
            FormattedText::new([FormattedTextLine::Line(
                (*FILE_BASED_MCP_DESCRIPTION_FRAGMENTS).clone(),
            )]),
            style::CONTENT_FONT_SIZE,
            appearance.ui_font_family(),
            appearance.ui_font_family(),
            blended_colors::text_sub(appearance.theme(), appearance.theme().surface_1()),
            HighlightedHyperlink::default(),
        )
        .with_hyperlink_font_color(appearance.theme().accent().into_solid())
        .register_default_click_handlers(|url, _, ctx| {
            ctx.open_url(&url.url);
        })
        .finish();

        let description_container = Container::new(description)
            .with_margin_top(-12.)
            .with_margin_bottom(12.)
            .with_margin_right(48.)
            .finish();

        Flex::column()
            .with_child(toggle_row)
            .with_child(description_container)
            .finish()
    }

    fn render_gitnexus_status_section(
        &self,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let registry_status = gitnexus::local_registry_status();
        let runtime_status = gitnexus::GitNexusRuntimeStatus::detect();
        let mcp_status = Self::gitnexus_mcp_status(app);
        let current_path = Self::active_local_session_path(app);
        let current_repo_status =
            registry_status.current_repository_status(current_path.as_deref());
        let status_label = if runtime_status.is_ready()
            && current_repo_status.is_indexed()
            && mcp_status.is_usable()
        {
            "ready"
        } else if !runtime_status.is_ready() || !mcp_status.is_usable() {
            "setup needed"
        } else if runtime_status.is_ready() {
            "index needed"
        } else {
            "setup needed"
        };
        let status_color = if runtime_status.is_ready()
            && current_repo_status.is_indexed()
            && mcp_status.is_usable()
        {
            appearance.theme().ansi_fg_green()
        } else {
            appearance.theme().ansi_fg_yellow()
        };

        let status_pill = Container::new(
            Text::new_inline(
                status_label.to_uppercase(),
                appearance.monospace_font_family(),
                10.,
            )
            .with_color(status_color)
            .finish(),
        )
        .with_vertical_padding(2.)
        .with_horizontal_padding(8.)
        .with_background(appearance.theme().surface_2())
        .with_border(Border::all(1.).with_border_fill(appearance.theme().outline()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(999.)))
        .finish();

        let title_row = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(8.)
            .with_child(
                Text::new(
                    "GitNexus repo intelligence",
                    appearance.ui_font_family(),
                    appearance.ui_font_size(),
                )
                .with_color(appearance.theme().active_ui_text_color().into())
                .finish(),
            )
            .with_child(status_pill)
            .finish();

        let summary = appearance
            .ui_builder()
            .wrappable_text(runtime_status.summary(), true)
            .with_style(style::description_text(appearance))
            .build()
            .finish();
        let runtime_detail = appearance
            .ui_builder()
            .wrappable_text(runtime_status.detail(), true)
            .with_style(style::description_text(appearance))
            .build()
            .finish();
        let mcp_summary = appearance
            .ui_builder()
            .wrappable_text(mcp_status.summary(), true)
            .with_style(style::description_text(appearance))
            .build()
            .finish();
        let mcp_detail = appearance
            .ui_builder()
            .wrappable_text(mcp_status.detail(), true)
            .with_style(style::description_text(appearance))
            .build()
            .finish();
        let registry_summary = appearance
            .ui_builder()
            .wrappable_text(registry_status.summary(), true)
            .with_style(style::description_text(appearance))
            .build()
            .finish();
        let registry_detail = appearance
            .ui_builder()
            .wrappable_text(registry_status.detail(), true)
            .with_style(style::description_text(appearance))
            .build()
            .finish();
        let current_repo_summary = appearance
            .ui_builder()
            .wrappable_text(current_repo_status.summary(), true)
            .with_style(style::description_text(appearance))
            .build()
            .finish();
        let current_repo_detail = appearance
            .ui_builder()
            .wrappable_text(current_repo_status.detail(), true)
            .with_style(style::description_text(appearance))
            .build()
            .finish();
        let mutating_actions_detail = appearance
            .ui_builder()
            .wrappable_text(gitnexus::in_app_mutating_actions_detail(), true)
            .with_style(style::description_text(appearance))
            .build()
            .finish();
        let action_row = self.render_gitnexus_action_row();
        let analyze_state = self.render_gitnexus_analyze_state(appearance);

        let mut contents = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(6.)
            .with_child(title_row)
            .with_child(summary)
            .with_child(runtime_detail)
            .with_child(mcp_summary)
            .with_child(mcp_detail)
            .with_child(registry_summary)
            .with_child(registry_detail)
            .with_child(current_repo_summary)
            .with_child(current_repo_detail)
            .with_child(mutating_actions_detail);

        if let Some(analyze_state) = analyze_state {
            contents.add_child(analyze_state);
        }

        Container::new(contents.with_child(action_row).finish())
            .with_uniform_padding(12.)
            .with_background(appearance.theme().surface_1())
            .with_border(Border::all(1.).with_border_fill(appearance.theme().outline()))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(8.)))
            .finish()
    }

    #[cfg(feature = "private_orchestration")]
    fn render_conductor_status_section(
        &self,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let runtime_status = conductor::ConductorRuntimeStatus::detect();
        let mcp_status = Self::conductor_mcp_status(app);
        let status_label = if runtime_status.is_ready_for_mcp_startup() && mcp_status.is_usable() {
            "ready"
        } else {
            "setup needed"
        };
        let status_color = if runtime_status.is_ready_for_mcp_startup() && mcp_status.is_usable() {
            appearance.theme().ansi_fg_green()
        } else {
            appearance.theme().ansi_fg_yellow()
        };

        let status_pill = Container::new(
            Text::new_inline(
                status_label.to_uppercase(),
                appearance.monospace_font_family(),
                10.,
            )
            .with_color(status_color)
            .finish(),
        )
        .with_vertical_padding(2.)
        .with_horizontal_padding(8.)
        .with_background(appearance.theme().surface_2())
        .with_border(Border::all(1.).with_border_fill(appearance.theme().outline()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(999.)))
        .finish();

        let title_row = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(8.)
            .with_child(
                Text::new(
                    "Conductor orchestration",
                    appearance.ui_font_family(),
                    appearance.ui_font_size(),
                )
                .with_color(appearance.theme().active_ui_text_color().into())
                .finish(),
            )
            .with_child(status_pill)
            .finish();

        let runtime_summary = appearance
            .ui_builder()
            .wrappable_text(runtime_status.summary(), true)
            .with_style(style::description_text(appearance))
            .build()
            .finish();
        let runtime_detail = appearance
            .ui_builder()
            .wrappable_text(runtime_status.detail(), true)
            .with_style(style::description_text(appearance))
            .build()
            .finish();
        let config_summary = appearance
            .ui_builder()
            .wrappable_text(runtime_status.config.summary(), true)
            .with_style(style::description_text(appearance))
            .build()
            .finish();
        let mcp_summary = appearance
            .ui_builder()
            .wrappable_text(mcp_status.summary(), true)
            .with_style(style::description_text(appearance))
            .build()
            .finish();
        let mcp_detail = appearance
            .ui_builder()
            .wrappable_text(mcp_status.detail(), true)
            .with_style(style::description_text(appearance))
            .build()
            .finish();
        let safety_summary = appearance
            .ui_builder()
            .wrappable_text(
                "Loom never auto-enters repositories, creates claims, writes handoffs, or requests reviews on startup. Conductor state changes happen through visible MCP tool calls.",
                true,
            )
            .with_style(style::description_text(appearance))
            .build()
            .finish();
        let action_row = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_main_axis_alignment(MainAxisAlignment::End)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(ChildView::new(&self.copy_conductor_mcp_button).finish())
            .finish();

        Container::new(
            Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
                .with_spacing(6.)
                .with_child(title_row)
                .with_child(runtime_summary)
                .with_child(runtime_detail)
                .with_child(config_summary)
                .with_child(mcp_summary)
                .with_child(mcp_detail)
                .with_child(safety_summary)
                .with_child(action_row)
                .finish(),
        )
        .with_uniform_padding(12.)
        .with_background(appearance.theme().surface_1())
        .with_border(Border::all(1.).with_border_fill(appearance.theme().outline()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(8.)))
        .finish()
    }

    fn render_gitnexus_action_row(&self) -> Box<dyn Element> {
        let mut row = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_main_axis_alignment(MainAxisAlignment::End)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(8.)
            .with_child(ChildView::new(&self.copy_gitnexus_analyze_button).finish());

        if gitnexus::in_app_mutating_actions_enabled() {
            match self.gitnexus_analyze_state {
                GitNexusAnalyzeState::Confirming { .. } => {
                    row.add_child(ChildView::new(&self.cancel_gitnexus_analyze_button).finish());
                    row.add_child(ChildView::new(&self.confirm_gitnexus_analyze_button).finish());
                }
                GitNexusAnalyzeState::Running { .. } => {
                    row.add_child(ChildView::new(&self.cancel_gitnexus_analyze_button).finish());
                }
                _ => {
                    row.add_child(ChildView::new(&self.run_gitnexus_analyze_button).finish());
                }
            }
        }

        row.finish()
    }

    fn render_gitnexus_analyze_state(&self, appearance: &Appearance) -> Option<Box<dyn Element>> {
        let (message, progress, active, activity_label) = match &self.gitnexus_analyze_state {
            GitNexusAnalyzeState::Idle => return None,
            GitNexusAnalyzeState::Confirming { repo_path } => (
                format!(
                    "Ready to run `{}`. GitNexus may create or update `.gitnexus/`, `~/.gitnexus/registry.json`, and provider context files. Confirm only when this repository should be indexed.",
                    gitnexus::analyze_command_display_for_repo(repo_path)
                ),
                None,
                false,
                "ready".to_string(),
            ),
            GitNexusAnalyzeState::Running {
                repo_path,
                progress,
                cancel_requested,
            } => {
                let elapsed = progress.elapsed();
                let activity_label = if *cancel_requested {
                    "stopping".to_string()
                } else {
                    Self::gitnexus_activity_label(elapsed)
                };
                let state_text = if *cancel_requested {
                    "Cancellation requested; waiting for GitNexus to stop."
                } else if progress.total_output_line_count == 0 {
                    "Waiting for GitNexus to emit output."
                } else {
                    "Output is streaming below as GitNexus runs."
                };
                (
                    format!(
                        "Indexing {} with `{}`. Elapsed {}. {state_text}",
                        repo_path.display(),
                        gitnexus::ANALYZE_COMMAND,
                        gitnexus::format_command_duration(elapsed)
                    ),
                    Some(progress),
                    true,
                    activity_label,
                )
            }
            GitNexusAnalyzeState::Cancelled { result, progress } => {
                let output_summary = Self::gitnexus_output_summary(progress);
                (
                    format!(
                        "GitNexus indexing was cancelled for {} after {}. {output_summary}",
                        result.repo_path.display(),
                        gitnexus::format_command_duration(result.duration)
                    ),
                    Some(progress),
                    false,
                    "cancelled".to_string(),
                )
            }
            GitNexusAnalyzeState::Succeeded { result, progress } => {
                let output_summary = Self::gitnexus_output_summary(progress);
                (
                    format!(
                        "GitNexus indexing finished for {} in {}. {output_summary}",
                        result.repo_path.display(),
                        gitnexus::format_command_duration(result.duration)
                    ),
                    Some(progress),
                    false,
                    "complete".to_string(),
                )
            }
            GitNexusAnalyzeState::Failed {
                repo_path,
                message,
                progress,
            } => {
                let location = repo_path
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "the active repository".to_string());
                (
                    format!("GitNexus indexing failed for {location}: {message}"),
                    progress.as_ref(),
                    false,
                    "failed".to_string(),
                )
            }
        };

        let status = appearance
            .ui_builder()
            .wrappable_text(message, true)
            .with_style(style::description_text(appearance))
            .build()
            .finish();

        let mut column = Flex::column().with_spacing(6.).with_child(status);

        if let Some(progress) = progress {
            column.add_child(Self::render_gitnexus_activity_summary(
                appearance,
                &activity_label,
                progress,
                active,
            ));
        }

        if let Some(progress) = progress.filter(|progress| !progress.output().is_empty()) {
            let output_text = progress
                .output()
                .iter()
                .rev()
                .take(12)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .map(|line| {
                    let prefix = match line.stream {
                        gitnexus::GitNexusCommandOutputStream::Stdout => "out",
                        gitnexus::GitNexusCommandOutputStream::Stderr => "err",
                    };
                    format!("[{prefix}] {}", line.text)
                })
                .collect::<Vec<_>>()
                .join("\n");

            column.add_child(
                Container::new(
                    Text::new(output_text, appearance.monospace_font_family(), 11.)
                        .with_color(appearance.theme().active_ui_text_color().into())
                        .soft_wrap(true)
                        .finish(),
                )
                .with_uniform_padding(8.)
                .with_background(appearance.theme().surface_2())
                .with_border(Border::all(1.).with_border_fill(appearance.theme().outline()))
                .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
                .finish(),
            );
        }

        Some(column.finish())
    }

    fn render_gitnexus_activity_summary(
        appearance: &Appearance,
        activity_label: &str,
        progress: &GitNexusAnalyzeProgress,
        active: bool,
    ) -> Box<dyn Element> {
        let color = if active {
            appearance.theme().ansi_fg_green()
        } else {
            appearance.theme().nonactive_ui_text_color().into()
        };
        let last_output = progress
            .last_output()
            .map(Self::format_gitnexus_output_line)
            .unwrap_or_else(|| "Last output: waiting for GitNexus output".to_string());
        let line_word = if progress.total_output_line_count == 1 {
            "line"
        } else {
            "lines"
        };
        let summary = format!(
            "{} - elapsed {} - {} output {} seen",
            activity_label,
            gitnexus::format_command_duration(progress.elapsed()),
            progress.total_output_line_count,
            line_word
        );

        Container::new(
            Flex::column()
                .with_spacing(4.)
                .with_child(
                    Text::new(summary, appearance.monospace_font_family(), 11.)
                        .with_color(color)
                        .soft_wrap(true)
                        .finish(),
                )
                .with_child(
                    Text::new(last_output, appearance.monospace_font_family(), 11.)
                        .with_color(appearance.theme().active_ui_text_color().into())
                        .soft_wrap(true)
                        .finish(),
                )
                .finish(),
        )
        .with_uniform_padding(8.)
        .with_background(appearance.theme().surface_2())
        .with_border(Border::all(1.).with_border_fill(appearance.theme().outline()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
        .finish()
    }

    fn gitnexus_activity_label(elapsed: Duration) -> String {
        match elapsed.as_secs() % 4 {
            0 => "indexing".to_string(),
            1 => "indexing.".to_string(),
            2 => "indexing..".to_string(),
            _ => "indexing...".to_string(),
        }
    }

    fn gitnexus_output_summary(progress: &GitNexusAnalyzeProgress) -> String {
        let line_word = if progress.total_output_line_count == 1 {
            "line"
        } else {
            "lines"
        };
        let verb = if progress.total_output_line_count == 1 {
            "was"
        } else {
            "were"
        };
        format!(
            "{} output {} {} captured.",
            progress.total_output_line_count, line_word, verb
        )
    }

    fn format_gitnexus_output_line(line: &gitnexus::GitNexusCommandOutputLine) -> String {
        let prefix = match line.stream {
            gitnexus::GitNexusCommandOutputStream::Stdout => "out",
            gitnexus::GitNexusCommandOutputStream::Stderr => "err",
        };
        format!("Last output [{prefix}]: {}", line.text)
    }

    fn gitnexus_mcp_status(app: &AppContext) -> gitnexus::GitNexusMcpStatus {
        let manager = TemplatableMCPServerManager::as_ref(app);
        let installation =
            manager
                .get_installed_templatable_servers()
                .iter()
                .find(|(_, installation)| {
                    gitnexus::is_gitnexus_server_name(&installation.templatable_mcp_server().name)
                });

        let Some((installation_uuid, _)) = installation else {
            return gitnexus::GitNexusMcpStatus::from_server_state(false, None, 0, None);
        };

        let state = manager.get_server_state(*installation_uuid);
        let tool_count = manager.tools_for_server(*installation_uuid).len();
        let error_message = manager.get_server_error_message(*installation_uuid);

        gitnexus::GitNexusMcpStatus::from_server_state(true, state, tool_count, error_message)
    }

    #[cfg(feature = "private_orchestration")]
    fn conductor_mcp_status(app: &AppContext) -> conductor::ConductorMcpStatus {
        let manager = TemplatableMCPServerManager::as_ref(app);
        let installation =
            manager
                .get_installed_templatable_servers()
                .iter()
                .find(|(_, installation)| {
                    conductor::is_conductor_server_name(&installation.templatable_mcp_server().name)
                });

        let Some((installation_uuid, _)) = installation else {
            return conductor::ConductorMcpStatus::from_server_state(false, None, 0, None);
        };

        let state = manager.get_server_state(*installation_uuid);
        let tool_count = manager.tools_for_server(*installation_uuid).len();
        let error_message = manager.get_server_error_message(*installation_uuid);

        conductor::ConductorMcpStatus::from_server_state(true, state, tool_count, error_message)
    }

    fn active_local_session_path(app: &AppContext) -> Option<PathBuf> {
        app.window_ids().find_map(|window_id| {
            let workspace_handle = app.views_of_type::<Workspace>(window_id)?.first()?.clone();
            let pane_group = workspace_handle.as_ref(app).active_tab_pane_group().clone();
            let terminal = pane_group.as_ref(app).active_session_view(app)?;
            terminal.as_ref(app).active_session_path_if_local(app)
        })
    }

    fn active_gitnexus_repository_path(app: &AppContext) -> Option<PathBuf> {
        let current_path = Self::active_local_session_path(app)?;
        gitnexus::nearest_git_root(&current_path)
    }

    fn append_gitnexus_analyze_output(
        &mut self,
        line: gitnexus::GitNexusCommandOutputLine,
        ctx: &mut ViewContext<Self>,
    ) {
        let progress = match &mut self.gitnexus_analyze_state {
            GitNexusAnalyzeState::Running { progress, .. }
            | GitNexusAnalyzeState::Cancelled { progress, .. }
            | GitNexusAnalyzeState::Succeeded { progress, .. }
            | GitNexusAnalyzeState::Failed {
                progress: Some(progress),
                ..
            } => progress,
            GitNexusAnalyzeState::Idle | GitNexusAnalyzeState::Confirming { .. } => return,
            GitNexusAnalyzeState::Failed { progress: None, .. } => return,
        };

        progress.push_output(line);
        ctx.notify();
    }

    fn schedule_gitnexus_elapsed_tick(&self, ctx: &mut ViewContext<Self>) {
        ctx.spawn(
            async { Timer::after(GITNEXUS_PROGRESS_TICK_INTERVAL).await },
            |me, _, ctx| {
                if matches!(
                    me.gitnexus_analyze_state,
                    GitNexusAnalyzeState::Running { .. }
                ) {
                    ctx.notify();
                    me.schedule_gitnexus_elapsed_tick(ctx);
                }
            },
        );
    }

    fn start_gitnexus_analyze_flow(&mut self, ctx: &mut ViewContext<Self>) {
        if !gitnexus::in_app_mutating_actions_enabled() {
            self.gitnexus_analyze_state = GitNexusAnalyzeState::Failed {
                repo_path: None,
                message: "in-app GitNexus mutating actions are disabled".to_string(),
                progress: None,
            };
            ctx.notify();
            return;
        }

        let Some(repo_path) = Self::active_gitnexus_repository_path(ctx) else {
            self.gitnexus_analyze_state = GitNexusAnalyzeState::Failed {
                repo_path: None,
                message: "no active local terminal repository path was found".to_string(),
                progress: None,
            };
            ctx.notify();
            return;
        };

        self.gitnexus_analyze_state = GitNexusAnalyzeState::Confirming { repo_path };
        ctx.notify();
    }

    fn confirm_gitnexus_analyze_command(&mut self, ctx: &mut ViewContext<Self>) {
        if !gitnexus::in_app_mutating_actions_enabled() {
            self.start_gitnexus_analyze_flow(ctx);
            return;
        }

        let GitNexusAnalyzeState::Confirming { repo_path } = &self.gitnexus_analyze_state else {
            return;
        };
        let repo_path = repo_path.clone();

        self.gitnexus_analyze_state = GitNexusAnalyzeState::Running {
            repo_path: repo_path.clone(),
            progress: GitNexusAnalyzeProgress::new(),
            cancel_requested: false,
        };
        self.gitnexus_analyze_cancel_tx = None;
        ctx.notify();

        let (output_tx, output_rx) = async_channel::unbounded();
        let (cancel_tx, cancel_rx) = async_channel::bounded(1);
        self.gitnexus_analyze_cancel_tx = Some(cancel_tx);
        self.schedule_gitnexus_elapsed_tick(ctx);
        let _ = ctx.spawn_stream_local(
            output_rx,
            |me, line, ctx| me.append_gitnexus_analyze_output(line, ctx),
            |_, _| {},
        );

        ctx.spawn(
            gitnexus::run_analyze_command(repo_path.clone(), output_tx, cancel_rx),
            move |me, result, ctx| {
                let mut previous_progress = match &me.gitnexus_analyze_state {
                    GitNexusAnalyzeState::Running { progress, .. } => progress.clone(),
                    _ => GitNexusAnalyzeProgress::new(),
                };
                me.gitnexus_analyze_cancel_tx = None;

                match result {
                    Ok(result) if result.cancelled => {
                        previous_progress.finish(result.duration);
                        me.gitnexus_analyze_state = GitNexusAnalyzeState::Cancelled {
                            result,
                            progress: previous_progress,
                        };
                    }
                    Ok(result) if result.succeeded() => {
                        previous_progress.finish(result.duration);
                        me.gitnexus_analyze_state = GitNexusAnalyzeState::Succeeded {
                            result,
                            progress: previous_progress,
                        };
                        let window_id = ctx.window_id();
                        ToastStack::handle(ctx).update(ctx, |toast_stack, ctx| {
                            toast_stack.add_ephemeral_toast(
                                DismissibleToast::success(
                                    "GitNexus repository index finished".to_string(),
                                ),
                                window_id,
                                ctx,
                            );
                        });
                    }
                    Ok(result) => {
                        let message = if result.timed_out {
                            format!(
                                "command timed out after {}",
                                gitnexus::format_command_duration(result.duration)
                            )
                        } else {
                            result
                                .exit_code
                                .map(|code| format!("command exited with status {code}"))
                                .unwrap_or_else(|| "command was terminated by signal".to_string())
                        };
                        previous_progress.finish(result.duration);
                        me.gitnexus_analyze_state = GitNexusAnalyzeState::Failed {
                            repo_path: Some(result.repo_path),
                            message,
                            progress: Some(previous_progress),
                        };
                    }
                    Err(error) => {
                        previous_progress.finish_now();
                        me.gitnexus_analyze_state = GitNexusAnalyzeState::Failed {
                            repo_path: Some(repo_path.clone()),
                            message: error.to_string(),
                            progress: Some(previous_progress),
                        };
                    }
                }

                ctx.notify();
            },
        );
    }

    fn cancel_gitnexus_analyze_command(&mut self, ctx: &mut ViewContext<Self>) {
        match &mut self.gitnexus_analyze_state {
            GitNexusAnalyzeState::Confirming { .. } => {
                self.gitnexus_analyze_state = GitNexusAnalyzeState::Idle;
                ctx.notify();
            }
            GitNexusAnalyzeState::Running {
                cancel_requested, ..
            } => {
                if !*cancel_requested {
                    if let Some(cancel_tx) = self.gitnexus_analyze_cancel_tx.as_ref() {
                        let _ = cancel_tx.try_send(());
                    }
                    *cancel_requested = true;
                    ctx.notify();
                }
            }
            _ => {}
        }
    }

    fn render_page_body(&self, appearance: &Appearance, app: &AppContext) -> Box<dyn Element> {
        let description_fragments = vec![
            FormattedTextFragment::plain_text(DESCRIPTION_TEXT),
            FormattedTextFragment::hyperlink(
                "Learn more.",
                "https://github.com/rustcor-foundry/loom",
            ),
        ];

        let description = FormattedTextElement::new(
            FormattedText::new([FormattedTextLine::Line(description_fragments)]),
            style::CONTENT_FONT_SIZE,
            appearance.ui_font_family(),
            appearance.ui_font_family(),
            blended_colors::text_sub(appearance.theme(), appearance.theme().surface_1()),
            HighlightedHyperlink::default(),
        )
        .with_hyperlink_font_color(appearance.theme().accent().into_solid())
        .register_default_click_handlers(|url, _, ctx| {
            ctx.open_url(&url.url);
        })
        .finish();

        let mut page = Flex::column()
            .with_main_axis_size(MainAxisSize::Min)
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(style::PAGE_SPACING)
            .with_child(description);

        let search_term = self.search_editor.as_ref(app).buffer_text(app);

        // Collect filtered server cards by ID.
        let filtered_server_cards: HashMap<ServerCardItemId, ViewHandle<ServerCardView>> = self
            .server_cards
            .iter()
            .filter(|(_, v)| Self::server_card_handle_matches_search(v, &search_term, app))
            .map(|(k, v)| (*k, v.clone()))
            .collect();

        // Collect filtered gallery cards.
        let deduplicated_gallery_cards = self.deduplicate_gallery_cards(app);
        let filtered_gallery_cards: Vec<ViewHandle<ServerCardView>> = deduplicated_gallery_cards
            .values()
            .filter(|v| Self::server_card_handle_matches_search(v, &search_term, app))
            .cloned()
            .collect();

        // Collect filtered file-based server cards by provider.
        let mut filtered_file_based_cards: HashMap<MCPProvider, Vec<ViewHandle<ServerCardView>>> =
            HashMap::new();
        for provider in MCPProvider::iter() {
            if let Some(cards_for_provider) = self.file_based_template_cards.get(&provider) {
                let filtered: Vec<ViewHandle<ServerCardView>> = cards_for_provider
                    .iter()
                    .filter(|card| Self::server_card_handle_matches_search(card, &search_term, app))
                    .cloned()
                    .collect();
                if !filtered.is_empty() {
                    filtered_file_based_cards.insert(provider, filtered);
                }
            }
        }

        let has_any_content = !self.server_cards.is_empty()
            || !filtered_gallery_cards.is_empty()
            || !filtered_file_based_cards.is_empty();

        if !has_any_content {
            let empty_state = self.render_empty_state(appearance, app);
            page.add_child(empty_state);
        } else {
            page.add_child(self.render_controls());

            if FeatureFlag::FileBasedMcp.is_enabled() {
                page.add_child(self.render_file_based_mcp_section(appearance, app));
            }
            if search_term.is_empty() || "gitnexus".contains(&search_term.to_lowercase()) {
                page.add_child(self.render_gitnexus_status_section(appearance, app));
            }
            if search_term.is_empty() || "conductor".contains(&search_term.to_lowercase()) {
                #[cfg(feature = "private_orchestration")]
                page.add_child(self.render_conductor_status_section(appearance, app));
            }

            if filtered_server_cards.is_empty()
                && filtered_gallery_cards.is_empty()
                && filtered_file_based_cards.is_empty()
            {
                page.add_child(Self::render_no_search_results(appearance));
            } else {
                let (owned_server_cards, mut shared_server_cards) =
                    Self::separate_server_cards_by_installed(&filtered_server_cards, app);

                if !owned_server_cards.is_empty() {
                    page.add_child(self.render_server_cards_section(
                        "My MCPs",
                        &owned_server_cards,
                        appearance,
                        app,
                    ));
                }
                if !shared_server_cards.is_empty() {
                    shared_server_cards.extend(filtered_gallery_cards);
                    let team_name = UserWorkspaces::as_ref(app)
                        .current_team()
                        .map(|team| team.name.clone());
                    let shared_by_text = match team_name {
                        Some(name) => format!("Shared by Loom and {name}"),
                        None => "Shared by Loom and from other devices".to_string(),
                    };

                    page.add_child(self.render_server_cards_section(
                        &shared_by_text,
                        &shared_server_cards,
                        appearance,
                        app,
                    ));
                } else if !filtered_gallery_cards.is_empty() {
                    page.add_child(self.render_server_cards_section(
                        "Shared from Loom",
                        &filtered_gallery_cards,
                        appearance,
                        app,
                    ));
                }

                // Render one section per provider (e.g. "Detected from Claude").
                for (provider, cards) in &filtered_file_based_cards {
                    let section_title = format!("Detected from {}", provider.display_name());
                    page.add_child(self.render_server_cards_section(
                        &section_title,
                        cards,
                        appearance,
                        app,
                    ));
                }
            }
        }

        page.finish()
    }

    fn render_controls(&self) -> Box<dyn Element> {
        Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(Expanded::new(1., ChildView::new(&self.search_bar).finish()).finish())
            .with_child(self.render_add_button())
            .finish()
    }

    fn render_add_button(&self) -> Box<dyn Element> {
        Container::new(ChildView::new(&self.add_button).finish())
            .with_margin_left(style::SECTION_MARGIN)
            .finish()
    }

    fn separate_server_cards_by_installed(
        server_cards: &HashMap<ServerCardItemId, ViewHandle<ServerCardView>>,
        app: &AppContext,
    ) -> (
        Vec<ViewHandle<ServerCardView>>,
        Vec<ViewHandle<ServerCardView>>,
    ) {
        let mut owned_server_cards = Vec::new();
        let mut shared_server_cards = Vec::new();
        for (item_id, server_card) in server_cards {
            match item_id {
                ServerCardItemId::TemplatableMCP(_) => {
                    if Self::is_shared(*item_id, app) {
                        shared_server_cards.push(server_card.clone());
                    } else {
                        owned_server_cards.push(server_card.clone());
                    }
                }
                ServerCardItemId::TemplatableMCPInstallation(_) => {
                    owned_server_cards.push(server_card.clone());
                }
                ServerCardItemId::FileBasedMCP(_) => {
                    owned_server_cards.push(server_card.clone());
                }
                ServerCardItemId::GalleryMCP(_) => {
                    log::warn!(
                        "Received an unexpected gallery server card when separating server cards by installed."
                    );
                }
            }
        }
        (owned_server_cards, shared_server_cards)
    }

    fn deduplicate_gallery_cards(
        &self,
        app: &AppContext,
    ) -> HashMap<ServerCardItemId, ViewHandle<ServerCardView>> {
        let gallery_ids = TemplatableMCPServerManager::as_ref(app).extract_server_info(
            |template| {
                template
                    .gallery_data
                    .map(|gallery_data| gallery_data.gallery_item_id)
            },
            |installation| installation.gallery_uuid(),
            app,
        );
        let names = TemplatableMCPServerManager::as_ref(app).extract_server_info(
            |template| Some(template.name.to_ascii_lowercase()),
            |installation| {
                Some(
                    installation
                        .templatable_mcp_server()
                        .name
                        .to_ascii_lowercase(),
                )
            },
            app,
        );

        let mut deduplicated_gallery_cards = self.gallery_server_cards.clone();
        deduplicated_gallery_cards.retain(|item_id, server_card| match item_id {
            ServerCardItemId::GalleryMCP(gallery_uuid) => {
                !names.contains(&server_card.as_ref(app).title().to_lowercase())
                    && !gallery_ids.contains(gallery_uuid)
            }
            _ => false,
        });
        deduplicated_gallery_cards
    }

    fn render_server_cards(
        &self,
        server_cards: &[ViewHandle<ServerCardView>],
        _appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let mut col = Flex::column().with_spacing(style::SERVER_CARD_LIST_SPACING);
        let mut ordered_server_cards: Vec<&ViewHandle<ServerCardView>> =
            server_cards.iter().collect();
        self.sort_server_cards(&mut ordered_server_cards, app);
        for server_card in ordered_server_cards {
            col.add_child(ChildView::new(server_card).finish());
        }
        col.finish()
    }

    fn sort_server_cards(
        &self,
        server_cards: &mut Vec<&ViewHandle<ServerCardView>>,
        app: &AppContext,
    ) {
        fn priority(item_id: ServerCardItemId) -> i8 {
            match item_id {
                ServerCardItemId::TemplatableMCPInstallation(_) => 1,
                ServerCardItemId::FileBasedMCP(_) => 1,
                ServerCardItemId::TemplatableMCP(_) => 2,
                ServerCardItemId::GalleryMCP(_) => 2,
            }
        }

        server_cards.sort_by(|a, b| {
            let a_ref = a.as_ref(app);
            let b_ref = b.as_ref(app);

            priority(a_ref.item_id)
                .cmp(&priority(b_ref.item_id))
                .then_with(|| {
                    // Only for uninstalled templates, we should put the ones in personal drive before the shared ones
                    if matches!(a_ref.item_id, ServerCardItemId::TemplatableMCP(_))
                        && matches!(b_ref.item_id, ServerCardItemId::TemplatableMCP(_))
                    {
                        Self::is_shared(a_ref.item_id, app)
                            .cmp(&Self::is_shared(b_ref.item_id, app))
                    } else {
                        Ordering::Equal
                    }
                })
                .then_with(|| {
                    a_ref
                        .title()
                        .to_lowercase()
                        .cmp(&b_ref.title().to_lowercase())
                })
                .then_with(|| a_ref.item_id.cmp(&b_ref.item_id))
        });
    }

    fn render_overline_header(&self, text: &str, appearance: &Appearance) -> Box<dyn Element> {
        Text::new(
            text.to_uppercase(),
            appearance.overline_font_family(),
            appearance.overline_font_size(),
        )
        .with_color(blended_colors::text_sub(
            appearance.theme(),
            appearance.theme().surface_2(),
        ))
        .finish()
    }

    fn render_server_cards_section(
        &self,
        header: &str,
        server_cards: &[ViewHandle<ServerCardView>],
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        Flex::column()
            .with_children([
                self.render_overline_header(header, appearance),
                self.render_server_cards(server_cards, appearance, app),
            ])
            .with_spacing(style::SERVER_CARD_LIST_SPACING)
            .finish()
    }

    fn render_empty_state(&self, appearance: &Appearance, _app: &AppContext) -> Box<dyn Element> {
        Container::new(
            ConstrainedBox::new(
                Align::new(
                    Flex::column()
                        .with_main_axis_size(MainAxisSize::Max)
                        .with_main_axis_alignment(MainAxisAlignment::Center)
                        .with_cross_axis_alignment(CrossAxisAlignment::Center)
                        .with_child(
                            appearance
                                .ui_builder()
                                .wrappable_text(EMPTY_STATE_TEXT, true)
                                .with_style(style::description_text(appearance))
                                .build()
                                .finish(),
                        )
                        .with_child(self.render_add_button())
                        .finish(),
                )
                .finish(),
            )
            .with_height(style::EMPTY_STATE_HEIGHT)
            .finish(),
        )
        .with_border(
            Border::all(1.).with_border_color(internal_colors::neutral_2(appearance.theme())),
        )
        .with_margin_bottom(style::SECTION_MARGIN)
        .finish()
    }

    fn render_no_search_results(appearance: &Appearance) -> Box<dyn Element> {
        Container::new(
            ConstrainedBox::new(
                Align::new(
                    Flex::column()
                        .with_main_axis_size(MainAxisSize::Max)
                        .with_main_axis_alignment(MainAxisAlignment::Center)
                        .with_cross_axis_alignment(CrossAxisAlignment::Center)
                        .with_child(
                            appearance
                                .ui_builder()
                                .wrappable_text(NO_SEARCH_RESULTS_TEXT, true)
                                .with_style(style::description_text(appearance))
                                .build()
                                .finish(),
                        )
                        .finish(),
                )
                .finish(),
            )
            .with_height(style::EMPTY_STATE_HEIGHT)
            .finish(),
        )
        .with_margin_bottom(style::SECTION_MARGIN)
        .finish()
    }

    fn file_based_root_chip_text(root_path: &PathBuf) -> Option<String> {
        // If the path is the user's home directory, set the text to "global".
        if let Some(home_dir) = dirs::home_dir() {
            if root_path == &home_dir {
                return Some("global".to_string());
            }
        }

        // If the path is the Warp data directory (e.g. ~/.warp or ~/.warp_dev), set the text to
        // "global". The Warp provider stores its data directory as the root path rather than the
        // home directory, unlike other providers that store the home directory directly.
        if root_path == &crate::warp_managed_paths_watcher::warp_data_dir() {
            return Some("global".to_string());
        }

        // Otherwise, set the text to the final path component.
        root_path
            .file_name()
            .and_then(|name| name.to_str())
            .map(|name| name.to_string())
    }

    fn get_file_based_title_chips(
        uuid: Uuid,
        provider_filter: Option<MCPProvider>,
        ctx: &AppContext,
    ) -> Vec<TitleChip> {
        // If a specific provider is given, only include that provider's directories for this installation.
        // Otherwise, include directories from all available providers for this installation.
        let providers = match provider_filter {
            Some(provider) => vec![provider],
            None => MCPProvider::iter().collect(),
        };

        let mut title_chips = Vec::new();
        for provider in providers {
            let paths = FileBasedMCPManager::as_ref(ctx)
                .directory_paths_for_installation_and_provider(uuid, provider);
            for path in paths {
                if let Some(text) = Self::file_based_root_chip_text(&path) {
                    title_chips.push(TitleChip::with_icon(text, provider.icon()));
                }
            }
        }

        // If global is present, only show global chips (global scope implies project-scope
        // chips are redundant).
        if title_chips.iter().any(|chip| chip.text == "global") {
            title_chips.retain(|chip| chip.text == "global");
        }

        title_chips
    }

    fn register_file_based_template_card(
        &mut self,
        provider: MCPProvider,
        server_card: ServerCardView,
        ctx: &mut ViewContext<Self>,
    ) {
        let handle = ctx.add_typed_action_view(move |_ctx| server_card);
        self.file_based_template_cards
            .entry(provider)
            .or_default()
            .push(handle.clone());
        ctx.subscribe_to_view(&handle, |me, _, event, ctx| {
            me.handle_server_card_event(event, ctx);
        });
        ctx.notify();
    }

    /// Creates template-style cards for a file-based server that is not yet running, one per
    /// provider where the installation was detected.
    fn create_file_based_template_cards(
        &mut self,
        installation: &TemplatableMCPServerInstallation,
        ctx: &mut ViewContext<Self>,
    ) {
        let uuid = installation.uuid();

        // Creates a template card for each (provider, uninstalled server) pair.
        for provider in MCPProvider::iter() {
            let title_chips = Self::get_file_based_title_chips(uuid, Some(provider), ctx);
            if title_chips.is_empty() {
                continue;
            }

            let server_card = ServerCardView::new(
                ServerCardItemId::FileBasedMCP(uuid),
                installation.templatable_mcp_server().name.clone(),
                installation
                    .templatable_mcp_server()
                    .description
                    .clone()
                    .or_else(|| Some("Detected from config file".to_string())),
                None, // tools only available when running
                None, // no error when not yet started
                title_chips,
                ServerCardOptions {
                    show_share_icon_button: false,
                    ..ServerCardStatus::AvailableToSave.into()
                },
            );
            self.register_file_based_template_card(provider, server_card, ctx);
        }
    }

    /// Creates an installation-style card for a file-based server that is running
    /// (or in a transitional state). Edit and share controls are omitted.
    fn create_file_based_spawned_card(
        &mut self,
        installation: &TemplatableMCPServerInstallation,
        ctx: &mut ViewContext<Self>,
    ) {
        let uuid = installation.uuid();
        let item_id = ServerCardItemId::FileBasedMCP(uuid);
        let uses_oauth = Self::should_show_oauth_components(item_id, ctx);
        let server_card_status =
            match TemplatableMCPServerManager::as_ref(ctx).get_server_state(uuid) {
                Some(state) => state.into(),
                None => ServerCardStatus::Installed,
            };
        let title_chips = Self::get_file_based_title_chips(uuid, None, ctx);
        let tools = (server_card_status == ServerCardStatus::Running).then_some(
            TemplatableMCPServerManager::as_ref(ctx)
                .tools_for_server(uuid)
                .iter()
                .map(|tool| tool.name.to_string())
                .collect(),
        );
        let error_text = if server_card_status == ServerCardStatus::Error {
            TemplatableMCPServerManager::as_ref(ctx)
                .get_server_error_message(uuid)
                .map(|s| s.to_string())
        } else {
            None
        };

        let server_card = ServerCardView::new(
            item_id,
            installation.templatable_mcp_server().name.clone(),
            installation.templatable_mcp_server().description.clone(),
            tools,
            error_text,
            title_chips,
            ServerCardOptions {
                // File-based servers cannot be edited or shared from settings.
                show_log_out_icon_button: uses_oauth,
                show_edit_config_icon_button: false,
                show_share_icon_button: false,
                ..server_card_status.into()
            },
        );
        self.register_server_card(server_card, ctx);
    }

    fn create_file_based_server_cards(&mut self, ctx: &mut ViewContext<Self>) {
        self.file_based_template_cards = Default::default();
        // Remove any previously promoted running file-based servers from the installed section.
        self.server_cards
            .retain(|id, _| !matches!(id, ServerCardItemId::FileBasedMCP(_)));

        let installations: Vec<TemplatableMCPServerInstallation> = FileBasedMCPManager::as_ref(ctx)
            .file_based_servers()
            .into_iter()
            .cloned()
            .collect();

        for installation in &installations {
            let uuid = installation.uuid();
            let has_state = TemplatableMCPServerManager::as_ref(ctx)
                .get_server_state(uuid)
                .is_some();
            if has_state {
                // Running servers are promoted to the main installed section.
                self.create_file_based_spawned_card(installation, ctx);
            } else {
                self.create_file_based_template_cards(installation, ctx);
            }
        }
    }

    #[cfg_attr(not(feature = "local_fs"), allow(dead_code))]
    fn refresh_file_based_server_cards(&mut self, ctx: &mut ViewContext<Self>) {
        self.create_file_based_server_cards(ctx);
    }

    fn toggle_server_running_file_based(
        &self,
        uuid: Uuid,
        switch_state: bool,
        ctx: &mut ViewContext<Self>,
    ) {
        match switch_state {
            true => {
                let installation = FileBasedMCPManager::as_ref(ctx)
                    .get_installation_by_uuid(uuid)
                    .cloned();
                if let Some(installation) = installation {
                    TemplatableMCPServerManager::handle(ctx).update(ctx, |mgr, ctx| {
                        mgr.spawn_ephemeral_server(installation, ctx);
                    });
                } else {
                    log::warn!("Cannot start file-based server {uuid}: installation not found");
                }
            }
            false => TemplatableMCPServerManager::handle(ctx).update(ctx, |mgr, ctx| {
                // Shuts down the file-based server without purging credentials.
                mgr.shutdown_server(uuid, ctx);
            }),
        }
    }

    fn get_title_chip_text(
        item_id: ServerCardItemId,
        template_uuid: Uuid,
        ctx: &mut ViewContext<Self>,
    ) -> Option<TitleChip> {
        match item_id {
            ServerCardItemId::TemplatableMCP(_)
            | ServerCardItemId::TemplatableMCPInstallation(_) => {
                let is_shared =
                    Self::is_shared(ServerCardItemId::TemplatableMCP(template_uuid), ctx);
                let creator =
                    TemplatableMCPServerManager::as_ref(ctx).get_creator(template_uuid, ctx);

                if is_shared {
                    match creator {
                        Some(creator) => Some(TitleChip::text(format!("Shared by: {creator}"))),
                        None => Some(TitleChip::text("Shared by a team member")),
                    }
                } else if matches!(item_id, ServerCardItemId::TemplatableMCP(_)) {
                    Some(TitleChip::text("From another device"))
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

impl Entity for MCPServersListPageView {
    type Event = MCPServersListPageViewEvent;
}

impl View for MCPServersListPageView {
    fn ui_name() -> &'static str {
        "MCPServersListPageView"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        self.render_page_body(appearance, app)
    }
}

impl TypedActionView for MCPServersListPageView {
    type Action = MCPServersListPageViewAction;

    fn handle_action(
        &mut self,
        action: &MCPServersListPageViewAction,
        ctx: &mut ViewContext<Self>,
    ) {
        match action {
            MCPServersListPageViewAction::Add => {
                ctx.emit(MCPServersListPageViewEvent::Add);
            }
            MCPServersListPageViewAction::CancelGitNexusAnalyzeCommand => {
                self.cancel_gitnexus_analyze_command(ctx);
            }
            MCPServersListPageViewAction::ConfirmGitNexusAnalyzeCommand => {
                self.confirm_gitnexus_analyze_command(ctx);
            }
            #[cfg(feature = "private_orchestration")]
            MCPServersListPageViewAction::CopyConductorMcpCommand => {
                ctx.clipboard()
                    .write(warpui::clipboard::ClipboardContent::plain_text(
                        conductor::MCP_COMMAND.to_string(),
                    ));

                let window_id = ctx.window_id();
                ToastStack::handle(ctx).update(ctx, |toast_stack, ctx| {
                    toast_stack.add_ephemeral_toast(
                        DismissibleToast::success(
                            "Conductor MCP command copied to clipboard".to_string(),
                        ),
                        window_id,
                        ctx,
                    );
                });
            }
            MCPServersListPageViewAction::CopyGitNexusAnalyzeCommand => {
                ctx.clipboard()
                    .write(warpui::clipboard::ClipboardContent::plain_text(
                        gitnexus::ANALYZE_COMMAND.to_string(),
                    ));

                let window_id = ctx.window_id();
                ToastStack::handle(ctx).update(ctx, |toast_stack, ctx| {
                    toast_stack.add_ephemeral_toast(
                        DismissibleToast::success(
                            "GitNexus index command copied to clipboard".to_string(),
                        ),
                        window_id,
                        ctx,
                    );
                });
            }
            MCPServersListPageViewAction::StartGitNexusAnalyzeFlow => {
                self.start_gitnexus_analyze_flow(ctx);
            }
            MCPServersListPageViewAction::ToggleFileBasedMcp => {
                AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    if let Err(e) = settings.file_based_mcp_enabled.toggle_and_save_value(ctx) {
                        log::warn!("Failed to toggle file-based MCP setting: {e:?}");
                    }
                });
                ctx.notify();
            }
        }
    }
}
