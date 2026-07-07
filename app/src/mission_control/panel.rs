use std::collections::BTreeSet;

use chrono::{DateTime, Duration as ChronoDuration, Utc};
use warp_core::ui::Icon;
use warpui::elements::{
    Border, ChildView, Clipped, ConstrainedBox, Container, CornerRadius, CrossAxisAlignment,
    Element, Flex, MainAxisAlignment, MainAxisSize, MouseStateHandle, ParentElement, Radius,
    Shrinkable, Text,
};
use warpui::platform::Cursor;
use warpui::ui_components::components::{Coords, UiComponent, UiComponentStyles};
use warpui::{
    AppContext, Entity, FocusContext, SingletonEntity, TypedActionView, View, ViewContext,
    ViewHandle,
};

use super::model::{
    IncidentCapturePaneReview, IncidentCaptureReview, Mission, MissionActivityItem,
    MissionActivityKind, MissionEvidenceKind, MissionId, MissionMetricSource, MissionModel,
    MissionOverview, MissionPaneHealthSummary, MissionPaneId, MissionPaneKind, MissionPaneRef,
    MissionPaneRole, MissionPaneStatus, MissionRemoteMetrics, MissionReplayFilter,
    MissionReplayItem, MissionStatus, MissionStep, MissionStepId, MissionStepStatus,
    MissionSuggestionId, MissionSuggestionStatus,
};
use crate::appearance::Appearance;
use crate::editor::{EditorView, Event as EditorEvent, SingleLineEditorOptions, TextOptions};
use crate::ui_components::{
    buttons::icon_button,
    icons::{self},
};
use crate::workspace::WorkspaceAction;

const PANEL_PADDING: f32 = 8.0;
const ROW_PADDING: f32 = 8.0;
const ROW_RADIUS: f32 = 6.0;
const TITLE_FONT_SIZE: f32 = 14.0;
const BODY_FONT_SIZE: f32 = 12.0;
const INLINE_EDITOR_MAX_WIDTH: f32 = 320.0;

pub(crate) struct MissionControlPanel {
    create_mission_button: MouseStateHandle,
    add_pane_button: MouseStateHandle,
    capture_incident_button: MouseStateHandle,
    command_editor: ViewHandle<EditorView>,
    replay_search_editor: ViewHandle<EditorView>,
    incident_passphrase_editor: ViewHandle<EditorView>,
    editing_suggestion: Option<EditingSuggestion>,
    replay_pane_filter: Option<MissionPaneId>,
    replay_step_filter: Option<MissionStepId>,
    replay_time_window: ReplayTimeWindow,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct EditingSuggestion {
    mission_id: MissionId,
    suggestion_id: MissionSuggestionId,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum ReplayTimeWindow {
    #[default]
    All,
    Latest5Minutes,
    Latest30Minutes,
    Latest2Hours,
}

#[derive(Clone, Debug)]
pub(crate) enum MissionControlPanelAction {
    StartEditingSuggestion {
        mission_id: MissionId,
        suggestion_id: MissionSuggestionId,
        command: String,
    },
    SaveEditingSuggestion,
    CancelEditingSuggestion,
    CycleReplayPaneFilter {
        pane_ids: Vec<MissionPaneId>,
    },
    CycleReplayStepFilter {
        step_ids: Vec<MissionStepId>,
    },
    CycleReplayTimeWindow,
    ClearReplayFilters,
    ClearReplaySearch,
    CopyEncryptedIncidentBundle {
        mission_id: MissionId,
    },
    AddRemoteMetricsProbeSuggestion {
        mission_id: MissionId,
        pane_id: MissionPaneId,
    },
}

impl MissionControlPanel {
    pub(crate) fn new(ctx: &mut ViewContext<Self>) -> Self {
        if !ctx.has_singleton_model::<MissionModel>() {
            ctx.add_singleton_model(|_| MissionModel::new());
        }
        ctx.subscribe_to_model(&MissionModel::handle(ctx), |_me, _, _, ctx| {
            ctx.notify();
        });

        let font_family = Appearance::as_ref(ctx).ui_font_family();
        let command_editor = ctx.add_typed_action_view(|ctx| {
            let options = SingleLineEditorOptions {
                text: TextOptions {
                    font_family_override: Some(font_family),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text("Edit command", ctx);
            editor
        });

        ctx.subscribe_to_view(&command_editor, |me, _, event, ctx| {
            me.handle_command_editor_event(event, ctx);
        });

        let replay_search_editor = ctx.add_typed_action_view(|ctx| {
            let options = SingleLineEditorOptions {
                text: TextOptions {
                    font_family_override: Some(font_family),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text("Search replay", ctx);
            editor
        });

        ctx.subscribe_to_view(&replay_search_editor, |me, _, event, ctx| {
            me.handle_replay_search_editor_event(event, ctx);
        });

        let incident_passphrase_editor = ctx.add_typed_action_view(|ctx| {
            let options = SingleLineEditorOptions {
                text: TextOptions {
                    font_family_override: Some(font_family),
                    ..Default::default()
                },
                is_password: true,
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text("Encryption passphrase", ctx);
            editor
        });

        Self {
            create_mission_button: MouseStateHandle::default(),
            add_pane_button: MouseStateHandle::default(),
            capture_incident_button: MouseStateHandle::default(),
            command_editor,
            replay_search_editor,
            incident_passphrase_editor,
            editing_suggestion: None,
            replay_pane_filter: None,
            replay_step_filter: None,
            replay_time_window: ReplayTimeWindow::All,
        }
    }

    fn icon_action_button(
        &self,
        appearance: &Appearance,
        icon: icons::Icon,
        tooltip_text: &'static str,
        mouse_state: MouseStateHandle,
        action: WorkspaceAction,
    ) -> Box<dyn Element> {
        let tooltip = appearance
            .ui_builder()
            .tool_tip(tooltip_text.to_string())
            .build()
            .finish();

        icon_button(appearance, icon, false, mouse_state)
            .with_tooltip(move || tooltip)
            .with_style(UiComponentStyles {
                width: Some(26.0),
                height: Some(26.0),
                padding: Some(Coords::uniform(4.0)),
                ..Default::default()
            })
            .build()
            .on_click(move |ctx, _, _| {
                ctx.dispatch_typed_action(action.clone());
            })
            .with_cursor(Cursor::PointingHand)
            .finish()
    }

    fn local_icon_action_button(
        &self,
        appearance: &Appearance,
        icon: icons::Icon,
        tooltip_text: &'static str,
        action: MissionControlPanelAction,
    ) -> Box<dyn Element> {
        let tooltip = appearance
            .ui_builder()
            .tool_tip(tooltip_text.to_string())
            .build()
            .finish();

        icon_button(appearance, icon, false, MouseStateHandle::default())
            .with_tooltip(move || tooltip)
            .with_style(UiComponentStyles {
                width: Some(26.0),
                height: Some(26.0),
                padding: Some(Coords::uniform(4.0)),
                ..Default::default()
            })
            .build()
            .on_click(move |ctx, _, _| {
                ctx.dispatch_typed_action(action.clone());
            })
            .with_cursor(Cursor::PointingHand)
            .finish()
    }

    fn handle_command_editor_event(&mut self, event: &EditorEvent, ctx: &mut ViewContext<Self>) {
        match event {
            EditorEvent::Enter => self.save_editing_suggestion(ctx),
            EditorEvent::Edited(_) => ctx.notify(),
            _ => {}
        }
    }

    fn handle_replay_search_editor_event(
        &mut self,
        event: &EditorEvent,
        ctx: &mut ViewContext<Self>,
    ) {
        if matches!(event, EditorEvent::Edited(_)) {
            ctx.notify();
        }
    }

    fn cycle_replay_pane_filter(
        &mut self,
        pane_ids: &[MissionPaneId],
        ctx: &mut ViewContext<Self>,
    ) {
        self.replay_pane_filter = next_replay_filter(&self.replay_pane_filter, pane_ids);
        ctx.notify();
    }

    fn cycle_replay_step_filter(
        &mut self,
        step_ids: &[MissionStepId],
        ctx: &mut ViewContext<Self>,
    ) {
        self.replay_step_filter = next_replay_filter(&self.replay_step_filter, step_ids);
        ctx.notify();
    }

    fn clear_replay_filters(&mut self, ctx: &mut ViewContext<Self>) {
        self.replay_pane_filter = None;
        self.replay_step_filter = None;
        self.replay_time_window = ReplayTimeWindow::All;
        ctx.notify();
    }

    fn cycle_replay_time_window(&mut self, ctx: &mut ViewContext<Self>) {
        self.replay_time_window = self.replay_time_window.next();
        ctx.notify();
    }

    fn clear_replay_search(&mut self, ctx: &mut ViewContext<Self>) {
        self.replay_search_editor.update(ctx, |editor, ctx| {
            editor.clear_buffer_and_reset_undo_stack(ctx);
        });
        ctx.notify();
    }

    fn copy_encrypted_incident_bundle(
        &mut self,
        mission_id: MissionId,
        ctx: &mut ViewContext<Self>,
    ) {
        let passphrase = self.incident_passphrase_editor.as_ref(ctx).buffer_text(ctx);
        ctx.dispatch_typed_action(
            &WorkspaceAction::CopyOperatorMissionEncryptedIncidentBundle {
                mission_id,
                passphrase: passphrase.clone(),
            },
        );
        if !passphrase.trim().is_empty() {
            self.incident_passphrase_editor.update(ctx, |editor, ctx| {
                editor.clear_buffer_and_reset_undo_stack(ctx);
            });
        }
        ctx.notify();
    }

    fn add_remote_metrics_probe_suggestion(
        &mut self,
        mission_id: MissionId,
        pane_id: MissionPaneId,
        ctx: &mut ViewContext<Self>,
    ) {
        MissionModel::handle(ctx).update(ctx, |model, ctx| {
            if let Err(err) = model.add_suggestion(
                &mission_id,
                pane_id,
                None,
                warp_ssh_manager::build_remote_metrics_probe_command(),
                "Collect a labeled CPU, memory, and disk snapshot from the SSH target",
                "Mission SRE shows the target metrics after the probe output is observed",
            ) {
                log::warn!("failed to add remote metrics probe suggestion: {err}");
            }
            ctx.notify();
        });
        ctx.notify();
    }

    fn start_editing_suggestion(
        &mut self,
        mission_id: MissionId,
        suggestion_id: MissionSuggestionId,
        command: String,
        ctx: &mut ViewContext<Self>,
    ) {
        self.editing_suggestion = Some(EditingSuggestion {
            mission_id,
            suggestion_id,
        });
        self.command_editor.update(ctx, |editor, ctx| {
            editor.set_buffer_text_with_base_buffer(&command, ctx);
        });
        ctx.focus(&self.command_editor);
        ctx.notify();
    }

    fn cancel_editing_suggestion(&mut self, ctx: &mut ViewContext<Self>) {
        self.editing_suggestion = None;
        self.command_editor.update(ctx, |editor, ctx| {
            editor.clear_buffer_and_reset_undo_stack(ctx);
        });
        ctx.notify();
    }

    fn save_editing_suggestion(&mut self, ctx: &mut ViewContext<Self>) {
        let Some(editing) = self.editing_suggestion.clone() else {
            return;
        };
        let command = self.command_editor.as_ref(ctx).buffer_text(ctx);
        if command.trim().is_empty() {
            log::warn!("cannot save empty Mission suggestion command");
            return;
        }

        MissionModel::handle(ctx).update(ctx, |model, ctx| {
            if let Err(err) = model.edit_suggestion_command(
                &editing.mission_id,
                &editing.suggestion_id,
                command.trim().to_string(),
            ) {
                log::warn!("failed to edit Mission suggestion command: {err}");
                return;
            }
            ctx.notify();
        });

        self.editing_suggestion = None;
        self.command_editor.update(ctx, |editor, ctx| {
            editor.clear_buffer_and_reset_undo_stack(ctx);
        });
        ctx.notify();
    }

    fn render_toolbar(
        &self,
        active_mission_id: Option<&MissionId>,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let title = Text::new_inline(
            "Missions".to_string(),
            appearance.ui_font_family(),
            TITLE_FONT_SIZE,
        )
        .with_color(theme.main_text_color(theme.background()).into())
        .finish();

        let controls = Flex::row()
            .with_main_axis_size(MainAxisSize::Min)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(4.0)
            .with_child(self.icon_action_button(
                appearance,
                Icon::Plus,
                "Create Mission",
                self.create_mission_button.clone(),
                WorkspaceAction::CreateOperatorMission,
            ))
            .with_child(self.icon_action_button(
                appearance,
                Icon::Terminal,
                "Add focused pane to Mission",
                self.add_pane_button.clone(),
                WorkspaceAction::AddFocusedPaneToOperatorMission,
            ));
        let controls = if let Some(mission_id) = active_mission_id {
            controls.with_child(self.icon_action_button(
                appearance,
                Icon::Copy,
                "Copy incident summary",
                self.capture_incident_button.clone(),
                WorkspaceAction::CopyOperatorMissionIncidentMarkdown {
                    mission_id: mission_id.clone(),
                },
            ))
        } else {
            controls
        }
        .finish();

        Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(title)
            .with_child(controls)
            .finish()
    }

    fn render_empty_state(&self, appearance: &Appearance) -> Box<dyn Element> {
        let theme = appearance.theme();
        let muted = theme.sub_text_color(theme.background());
        Container::new(
            Text::new_inline(
                "No Missions yet".to_string(),
                appearance.ui_font_family(),
                BODY_FONT_SIZE,
            )
            .with_color(muted.into())
            .finish(),
        )
        .with_uniform_padding(ROW_PADDING)
        .with_margin_top(4.0)
        .finish()
    }

    fn render_mission_row(
        &self,
        overview: &MissionOverview,
        is_active: bool,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let background = if is_active {
            theme.surface_2()
        } else {
            theme.surface_1()
        };
        let main = theme.main_text_color(background);
        let muted = theme.sub_text_color(background);
        let border_color = if overview.blocked_step_count > 0 || overview.failed_pane_count > 0 {
            theme.ui_error_color().into()
        } else if overview.pending_approval_count > 0 {
            theme.accent()
        } else {
            theme.surface_3()
        };

        let title = Text::new_inline(
            overview.name.clone(),
            appearance.ui_font_family(),
            TITLE_FONT_SIZE,
        )
        .with_color(main.into())
        .finish();
        let status = Text::new_inline(
            status_label(&overview.status).to_string(),
            appearance.ui_font_family(),
            BODY_FONT_SIZE,
        )
        .with_color(muted.into())
        .finish();
        let goal = Text::new_inline(
            overview.goal.clone(),
            appearance.ui_font_family(),
            BODY_FONT_SIZE,
        )
        .with_color(muted.into())
        .finish();
        let metrics = Text::new_inline(
            format!(
                "{} panes  {} active steps  {} approvals  {} blocked  {} routes",
                overview.pane_count,
                overview.active_step_count,
                overview.pending_approval_count,
                overview.blocked_step_count,
                overview.jump_route_count
            ),
            appearance.ui_font_family(),
            BODY_FONT_SIZE,
        )
        .with_color(muted.into())
        .finish();
        let select_button = self.icon_action_button(
            appearance,
            if is_active {
                Icon::Check
            } else {
                Icon::ChevronRight
            },
            if is_active {
                "Active Mission"
            } else {
                "Set active Mission"
            },
            MouseStateHandle::default(),
            WorkspaceAction::SetActiveOperatorMission {
                mission_id: overview.mission_id.clone(),
            },
        );

        Container::new(
            Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
                .with_spacing(3.0)
                .with_child(
                    Flex::row()
                        .with_main_axis_size(MainAxisSize::Max)
                        .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                        .with_cross_axis_alignment(CrossAxisAlignment::Center)
                        .with_child(Shrinkable::new(1.0, title).finish())
                        .with_child(
                            Flex::row()
                                .with_main_axis_size(MainAxisSize::Min)
                                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                                .with_spacing(4.0)
                                .with_child(status)
                                .with_child(select_button)
                                .finish(),
                        )
                        .finish(),
                )
                .with_child(goal)
                .with_child(metrics)
                .finish(),
        )
        .with_uniform_padding(ROW_PADDING)
        .with_margin_bottom(6.0)
        .with_background(background)
        .with_border(Border::all(1.0).with_border_fill(border_color))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(ROW_RADIUS)))
        .finish()
    }

    fn render_section_label(
        &self,
        label: &'static str,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        Container::new(
            Text::new_inline(
                label.to_string(),
                appearance.ui_font_family(),
                BODY_FONT_SIZE,
            )
            .with_color(theme.sub_text_color(theme.background()).into())
            .finish(),
        )
        .with_margin_top(8.0)
        .with_margin_bottom(4.0)
        .finish()
    }

    fn render_active_mission_details(
        &self,
        mission_model: &MissionModel,
        mission: Option<&Mission>,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let Some(mission) = mission else {
            let theme = appearance.theme();
            return Container::new(
                Text::new_inline(
                    "No active Mission".to_string(),
                    appearance.ui_font_family(),
                    BODY_FONT_SIZE,
                )
                .with_color(theme.sub_text_color(theme.background()).into())
                .finish(),
            )
            .with_uniform_padding(ROW_PADDING)
            .with_margin_top(6.0)
            .finish();
        };

        let pending_suggestions = mission
            .suggestions
            .values()
            .filter(|suggestion| suggestion.status == MissionSuggestionStatus::PendingApproval)
            .collect::<Vec<_>>();

        let mut content = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_child(self.render_section_label("Panes", appearance));

        if mission.panes.is_empty() {
            content =
                content.with_child(self.render_detail_empty_state("No panes attached", appearance));
        } else {
            for pane in mission.panes.values() {
                content = content.with_child(self.render_pane_row(pane, appearance));
            }
        }

        content = content.with_child(self.render_section_label("SRE", appearance));
        let pane_health = mission_model
            .pane_health_summaries(&mission.id)
            .unwrap_or_else(|err| {
                log::warn!("failed to build Mission pane health summaries: {err}");
                Vec::new()
            });
        if pane_health.is_empty() {
            content = content
                .with_child(self.render_detail_empty_state("No pane health signals", appearance));
        } else {
            for health in &pane_health {
                content =
                    content.with_child(self.render_health_row(&mission.id, health, appearance));
            }
        }

        content = content.with_child(self.render_section_label("Steps", appearance));
        if mission.steps.is_empty() {
            content =
                content.with_child(self.render_detail_empty_state("No steps yet", appearance));
        } else {
            for step in mission.steps.values() {
                content = content.with_child(self.render_step_row(mission, step, appearance));
            }
        }

        content = content
            .with_child(self.render_section_label("Replay", appearance))
            .with_child(self.render_replay_controls(mission_model, mission, appearance, app));
        if mission.evidence.is_empty() {
            content = content
                .with_child(self.render_detail_empty_state("No recorded evidence", appearance));
        } else {
            let replay_items = self.filtered_replay_items(mission_model, mission, app);
            if replay_items.is_empty() {
                content = content
                    .with_child(self.render_detail_empty_state("No replay matches", appearance));
            }
            for item in replay_items {
                content = content.with_child(self.render_replay_row(mission, &item, appearance));
            }
        }

        content = content
            .with_child(self.render_section_label("Incident review", appearance))
            .with_child(self.render_incident_capture_review(mission_model, mission, appearance));

        content = content.with_child(self.render_section_label("Activity", appearance));
        if mission.activity.is_empty() {
            content =
                content.with_child(self.render_detail_empty_state("No activity yet", appearance));
        } else {
            for activity in mission.activity.iter().rev().take(6) {
                content = content.with_child(self.render_activity_row(activity, appearance));
            }
        }

        content = content.with_child(self.render_section_label("Pending approvals", appearance));

        if pending_suggestions.is_empty() {
            content = content
                .with_child(self.render_detail_empty_state("No pending approvals", appearance));
        } else {
            for suggestion in pending_suggestions {
                content =
                    content.with_child(self.render_suggestion_row(mission, suggestion, appearance));
            }
        }

        content.finish()
    }

    fn render_detail_empty_state(
        &self,
        message: &'static str,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        Container::new(
            Text::new_inline(
                message.to_string(),
                appearance.ui_font_family(),
                BODY_FONT_SIZE,
            )
            .with_color(theme.sub_text_color(theme.background()).into())
            .finish(),
        )
        .with_uniform_padding(ROW_PADDING)
        .finish()
    }

    fn render_incident_capture_review(
        &self,
        mission_model: &MissionModel,
        mission: &Mission,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let selected_pane_ids = mission.panes.keys().cloned().collect::<BTreeSet<_>>();
        let review = match mission_model.incident_capture_review(&mission.id, &selected_pane_ids) {
            Ok(review) => review,
            Err(err) => {
                log::warn!("failed to build Mission incident capture review: {err}");
                return self.render_detail_empty_state("Incident review unavailable", appearance);
            }
        };

        self.render_incident_capture_review_row(&review, appearance)
    }

    fn render_incident_capture_review_row(
        &self,
        review: &IncidentCaptureReview,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let background = theme.surface_1();
        let main = theme.main_text_color(background);
        let muted = theme.sub_text_color(background);
        let summary = format!(
            "{} panes  {} steps  {} evidence  {} pending/blockers",
            review.selected_pane_count,
            review.step_count,
            review.evidence_count,
            review.pending_blocker_count + review.pending_or_blocked_suggestion_count
        );
        let sre = format!(
            "SRE {} busy  {} failed  {} unavailable  {} approvals",
            review.sre_summary.busy_pane_count,
            review.sre_summary.failed_pane_count,
            review.sre_summary.unavailable_pane_count,
            review.sre_summary.pending_approval_count
        );
        let files = format!("Bundle files {}", review.bundle_files.join(", "));

        let mut body = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(3.0)
            .with_child(
                Text::new_inline(
                    format!(
                        "{}  {}",
                        truncate(&review.mission_name, 80),
                        status_label(&review.status)
                    ),
                    appearance.ui_font_family(),
                    BODY_FONT_SIZE,
                )
                .with_color(main.into())
                .finish(),
            )
            .with_child(
                Text::new_inline(summary, appearance.ui_font_family(), BODY_FONT_SIZE)
                    .with_color(muted.into())
                    .finish(),
            )
            .with_child(
                Text::new_inline(sre, appearance.ui_font_family(), BODY_FONT_SIZE)
                    .with_color(muted.into())
                    .finish(),
            )
            .with_child(
                Text::new_inline(files, appearance.ui_font_family(), BODY_FONT_SIZE)
                    .with_color(muted.into())
                    .finish(),
            );

        for pane in review.selected_panes.iter().take(3) {
            body = body.with_child(self.render_incident_capture_pane_line(pane, appearance, muted));
        }
        if review.selected_panes.len() > 3 {
            body = body.with_child(
                Text::new_inline(
                    format!("{} more panes selected", review.selected_panes.len() - 3),
                    appearance.ui_font_family(),
                    BODY_FONT_SIZE,
                )
                .with_color(muted.into())
                .finish(),
            );
        }
        for note in &review.redaction_notes {
            body = body.with_child(
                Text::new_inline(
                    format!("Review note: {}", truncate(note, 120)),
                    appearance.ui_font_family(),
                    BODY_FONT_SIZE,
                )
                .with_color(muted.into())
                .finish(),
            );
        }

        body = body.with_child(self.render_incident_encryption_controls(review, appearance));

        Container::new(body.finish())
            .with_uniform_padding(ROW_PADDING)
            .with_margin_bottom(6.0)
            .with_background(background)
            .with_border(Border::all(1.0).with_border_fill(theme.surface_3()))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(ROW_RADIUS)))
            .finish()
    }

    fn render_incident_encryption_controls(
        &self,
        review: &IncidentCaptureReview,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let editor = self.render_incident_passphrase_editor(appearance);
        Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(6.0)
            .with_child(editor)
            .with_child(self.local_icon_action_button(
                appearance,
                Icon::Lock,
                "Copy encrypted incident bundle",
                MissionControlPanelAction::CopyEncryptedIncidentBundle {
                    mission_id: review.mission_id.clone(),
                },
            ))
            .finish()
    }

    fn render_incident_passphrase_editor(&self, appearance: &Appearance) -> Box<dyn Element> {
        let theme = appearance.theme();
        Container::new(
            ConstrainedBox::new(
                Clipped::new(ChildView::new(&self.incident_passphrase_editor).finish()).finish(),
            )
            .with_max_width(INLINE_EDITOR_MAX_WIDTH)
            .finish(),
        )
        .with_uniform_padding(6.0)
        .with_background(theme.background())
        .with_border(Border::all(1.0).with_border_fill(theme.outline()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.0)))
        .finish()
    }

    fn render_incident_capture_pane_line(
        &self,
        pane: &IncidentCapturePaneReview,
        appearance: &Appearance,
        muted: warp_core::ui::theme::Fill,
    ) -> Box<dyn Element> {
        let mut detail = format!(
            "{} {}  {}  {}",
            pane_role_label(&pane.role),
            pane_kind_label(&pane.kind),
            pane_status_label(&pane.status),
            truncate(&pane.live_pane_id, 72)
        );
        if let Some(objective) = &pane.objective {
            detail.push_str(&format!("  {}", truncate(objective, 80)));
        }
        if let Some(route_id) = &pane.jump_route_id {
            detail.push_str(&format!("  Route {}", truncate(route_id, 48)));
        }
        if let Some(metrics) = &pane.remote_metrics_summary {
            detail.push_str(&format!("  Metrics {}", truncate(metrics, 80)));
        }

        Text::new_inline(detail, appearance.ui_font_family(), BODY_FONT_SIZE)
            .with_color(muted.into())
            .finish()
    }

    fn render_pane_row(&self, pane: &MissionPaneRef, appearance: &Appearance) -> Box<dyn Element> {
        let theme = appearance.theme();
        let background = theme.surface_1();
        let main = theme.main_text_color(background);
        let muted = theme.sub_text_color(background);
        let title = format!(
            "{}  {}",
            pane_role_label(&pane.role),
            pane_status_label(&pane.status)
        );
        let objective = pane
            .objective
            .as_deref()
            .map(|objective| truncate(objective, 140))
            .unwrap_or_else(|| "No objective set".to_string());
        let route = pane
            .jump_route_id
            .as_deref()
            .map(|route_id| format!("  Route {}", truncate(route_id, 48)))
            .unwrap_or_default();
        let detail = format!(
            "{}  {}{}",
            pane_kind_label(&pane.kind),
            truncate(&pane.live_pane_id, 80),
            route
        );

        Container::new(
            Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
                .with_spacing(3.0)
                .with_child(
                    Text::new_inline(title, appearance.ui_font_family(), BODY_FONT_SIZE)
                        .with_color(main.into())
                        .finish(),
                )
                .with_child(
                    Text::new_inline(objective, appearance.ui_font_family(), BODY_FONT_SIZE)
                        .with_color(muted.into())
                        .finish(),
                )
                .with_child(
                    Text::new_inline(detail, appearance.ui_font_family(), BODY_FONT_SIZE)
                        .with_color(muted.into())
                        .finish(),
                )
                .finish(),
        )
        .with_uniform_padding(ROW_PADDING)
        .with_margin_bottom(6.0)
        .with_background(background)
        .with_border(Border::all(1.0).with_border_fill(theme.surface_3()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(ROW_RADIUS)))
        .finish()
    }

    fn render_health_row(
        &self,
        mission_id: &MissionId,
        health: &MissionPaneHealthSummary,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let background = theme.surface_1();
        let main = theme.main_text_color(background);
        let muted = theme.sub_text_color(background);
        let route = health
            .jump_route_id
            .as_deref()
            .map(|route_id| format!("  Route {}", truncate(route_id, 48)))
            .unwrap_or_default();
        let objective = health
            .objective
            .as_deref()
            .map(|objective| truncate(objective, 120))
            .unwrap_or_else(|| "No objective set".to_string());
        let status = format!(
            "{}  {} pending approvals  {} blocked steps",
            pane_status_label(&health.status),
            health.pending_approval_count,
            health.blocked_step_count
        );
        let detail = format!(
            "{}  {}{}",
            pane_role_label(&health.role),
            truncate(&health.live_pane_id, 80),
            route
        );
        let mut body = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(3.0)
            .with_child(
                Text::new_inline(status, appearance.ui_font_family(), BODY_FONT_SIZE)
                    .with_color(main.into())
                    .finish(),
            )
            .with_child(
                Text::new_inline(detail, appearance.ui_font_family(), BODY_FONT_SIZE)
                    .with_color(muted.into())
                    .finish(),
            )
            .with_child(
                Text::new_inline(objective, appearance.ui_font_family(), BODY_FONT_SIZE)
                    .with_color(muted.into())
                    .finish(),
            );
        if let Some(metrics) = &health.remote_metrics {
            body = body.with_child(
                Text::new_inline(
                    remote_metrics_label(metrics),
                    appearance.ui_font_family(),
                    BODY_FONT_SIZE,
                )
                .with_color(muted.into())
                .finish(),
            );
        }
        let mut row = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(Shrinkable::new(1.0, body.finish()).finish());
        if is_remote_metrics_probe_candidate(health) {
            row = row.with_child(self.local_icon_action_button(
                appearance,
                Icon::Terminal,
                "Add remote metrics probe",
                MissionControlPanelAction::AddRemoteMetricsProbeSuggestion {
                    mission_id: mission_id.clone(),
                    pane_id: health.pane_id.clone(),
                },
            ));
        }

        Container::new(row.finish())
            .with_uniform_padding(ROW_PADDING)
            .with_margin_bottom(6.0)
            .with_background(background)
            .with_border(Border::all(1.0).with_border_fill(theme.surface_3()))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(ROW_RADIUS)))
            .finish()
    }

    fn render_step_row(
        &self,
        mission: &Mission,
        step: &MissionStep,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let background = theme.surface_1();
        let main = theme.main_text_color(background);
        let muted = theme.sub_text_color(background);
        let target = step
            .target_pane_id
            .as_ref()
            .and_then(|pane_id| mission.panes.get(pane_id))
            .map(pane_summary_label)
            .unwrap_or_else(|| "Unassigned".to_string());
        let detail = format!(
            "{}  Target {}",
            step_status_label(&step.status),
            truncate(&target, 80)
        );

        Container::new(
            Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
                .with_spacing(3.0)
                .with_child(
                    Text::new_inline(
                        truncate(&step.title, 120),
                        appearance.ui_font_family(),
                        BODY_FONT_SIZE,
                    )
                    .with_color(main.into())
                    .finish(),
                )
                .with_child(
                    Text::new_inline(detail, appearance.ui_font_family(), BODY_FONT_SIZE)
                        .with_color(muted.into())
                        .finish(),
                )
                .finish(),
        )
        .with_uniform_padding(ROW_PADDING)
        .with_margin_bottom(6.0)
        .with_background(background)
        .with_border(Border::all(1.0).with_border_fill(theme.surface_3()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(ROW_RADIUS)))
        .finish()
    }

    fn render_replay_row(
        &self,
        mission: &Mission,
        item: &MissionReplayItem,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let background = theme.surface_1();
        let main = theme.main_text_color(background);
        let muted = theme.sub_text_color(background);
        let pane = mission
            .panes
            .get(&item.pane_id)
            .map(pane_summary_label)
            .unwrap_or_else(|| "Unknown pane".to_string());
        let step = item
            .step_id
            .as_ref()
            .and_then(|step_id| mission.steps.get(step_id))
            .map(|step| step.title.as_str())
            .unwrap_or("Unassigned");
        let detail = format!(
            "{}  Step {}  {}",
            truncate(&pane, 80),
            truncate(step, 80),
            replay_timestamp_label(item)
        );

        Container::new(
            Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
                .with_spacing(3.0)
                .with_child(
                    Text::new_inline(
                        format!("#{} {}", item.sequence, evidence_kind_label(&item.kind)),
                        appearance.ui_font_family(),
                        BODY_FONT_SIZE,
                    )
                    .with_color(main.into())
                    .finish(),
                )
                .with_child(
                    Text::new_inline(detail, appearance.ui_font_family(), BODY_FONT_SIZE)
                        .with_color(muted.into())
                        .finish(),
                )
                .with_child(
                    Text::new_inline(
                        truncate(&item.body, 140),
                        appearance.ui_font_family(),
                        BODY_FONT_SIZE,
                    )
                    .with_color(muted.into())
                    .finish(),
                )
                .finish(),
        )
        .with_uniform_padding(ROW_PADDING)
        .with_margin_bottom(6.0)
        .with_background(background)
        .with_border(Border::all(1.0).with_border_fill(theme.surface_3()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(ROW_RADIUS)))
        .finish()
    }

    fn render_replay_controls(
        &self,
        mission_model: &MissionModel,
        mission: &Mission,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let background = theme.surface_1();
        let muted = theme.sub_text_color(background);
        let pane_ids = mission.panes.keys().cloned().collect::<Vec<_>>();
        let step_ids = mission.steps.keys().cloned().collect::<Vec<_>>();
        let result_count = self
            .filtered_replay_items(mission_model, mission, app)
            .len();

        let search_row = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(4.0)
            .with_child(Shrinkable::new(1.0, self.render_replay_search_editor(appearance)).finish())
            .with_child(self.local_icon_action_button(
                appearance,
                Icon::X,
                "Clear replay search",
                MissionControlPanelAction::ClearReplaySearch,
            ))
            .finish();

        let filters = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(6.0)
            .with_child(
                Shrinkable::new(
                    1.0,
                    Text::new_inline(
                        self.replay_filter_label(mission, result_count),
                        appearance.ui_font_family(),
                        BODY_FONT_SIZE,
                    )
                    .with_color(muted.into())
                    .finish(),
                )
                .finish(),
            )
            .with_child(
                Flex::row()
                    .with_main_axis_size(MainAxisSize::Min)
                    .with_cross_axis_alignment(CrossAxisAlignment::Center)
                    .with_spacing(4.0)
                    .with_child(self.local_icon_action_button(
                        appearance,
                        Icon::ChevronRight,
                        "Next pane filter",
                        MissionControlPanelAction::CycleReplayPaneFilter { pane_ids },
                    ))
                    .with_child(self.local_icon_action_button(
                        appearance,
                        Icon::ChevronRight,
                        "Next step filter",
                        MissionControlPanelAction::CycleReplayStepFilter { step_ids },
                    ))
                    .with_child(self.local_icon_action_button(
                        appearance,
                        Icon::Clock,
                        "Next replay time window",
                        MissionControlPanelAction::CycleReplayTimeWindow,
                    ))
                    .with_child(self.local_icon_action_button(
                        appearance,
                        Icon::X,
                        "Clear replay filters",
                        MissionControlPanelAction::ClearReplayFilters,
                    ))
                    .finish(),
            )
            .finish();

        Container::new(
            Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
                .with_spacing(5.0)
                .with_child(search_row)
                .with_child(filters)
                .finish(),
        )
        .with_uniform_padding(ROW_PADDING)
        .with_margin_bottom(6.0)
        .with_background(background)
        .with_border(Border::all(1.0).with_border_fill(theme.surface_3()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(ROW_RADIUS)))
        .finish()
    }

    fn render_replay_search_editor(&self, appearance: &Appearance) -> Box<dyn Element> {
        let theme = appearance.theme();
        Container::new(
            ConstrainedBox::new(
                Clipped::new(ChildView::new(&self.replay_search_editor).finish()).finish(),
            )
            .with_max_width(INLINE_EDITOR_MAX_WIDTH)
            .finish(),
        )
        .with_uniform_padding(6.0)
        .with_background(theme.background())
        .with_border(Border::all(1.0).with_border_fill(theme.outline()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.0)))
        .finish()
    }

    fn filtered_replay_items(
        &self,
        mission_model: &MissionModel,
        mission: &Mission,
        app: &AppContext,
    ) -> Vec<MissionReplayItem> {
        let query = self
            .replay_search_editor
            .as_ref(app)
            .buffer_text(app)
            .trim()
            .to_string();
        let pane_id = self
            .replay_pane_filter
            .as_ref()
            .filter(|pane_id| mission.panes.contains_key(*pane_id))
            .cloned();
        let step_id = self
            .replay_step_filter
            .as_ref()
            .filter(|step_id| mission.steps.contains_key(*step_id))
            .cloned();
        let (recorded_after, recorded_before) = self.replay_time_window.bounds(mission);
        let filter = MissionReplayFilter {
            pane_id,
            step_id,
            query: (!query.is_empty()).then_some(query),
            recorded_after,
            recorded_before,
        };

        mission_model
            .replay_items(&mission.id, filter)
            .unwrap_or_else(|err| {
                log::warn!("failed to build Mission replay items: {err}");
                Vec::new()
            })
            .into_iter()
            .rev()
            .take(20)
            .collect()
    }

    fn replay_filter_label(&self, mission: &Mission, result_count: usize) -> String {
        format!(
            "Pane {}  Step {}  Time {}  {} results",
            self.current_replay_pane_label(mission),
            self.current_replay_step_label(mission),
            self.replay_time_window.label(mission),
            result_count
        )
    }

    fn current_replay_pane_label(&self, mission: &Mission) -> String {
        self.replay_pane_filter
            .as_ref()
            .and_then(|pane_id| mission.panes.get(pane_id))
            .map(pane_summary_label)
            .unwrap_or_else(|| "all".to_string())
    }

    fn current_replay_step_label(&self, mission: &Mission) -> String {
        self.replay_step_filter
            .as_ref()
            .and_then(|step_id| mission.steps.get(step_id))
            .map(|step| truncate(&step.title, 40))
            .unwrap_or_else(|| "all".to_string())
    }

    fn render_activity_row(
        &self,
        activity: &MissionActivityItem,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let background = theme.surface_1();
        let main = theme.main_text_color(background);
        let muted = theme.sub_text_color(background);

        Container::new(
            Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
                .with_spacing(3.0)
                .with_child(
                    Text::new_inline(
                        activity_kind_label(&activity.kind).to_string(),
                        appearance.ui_font_family(),
                        BODY_FONT_SIZE,
                    )
                    .with_color(main.into())
                    .finish(),
                )
                .with_child(
                    Text::new_inline(
                        truncate(&activity.message, 140),
                        appearance.ui_font_family(),
                        BODY_FONT_SIZE,
                    )
                    .with_color(muted.into())
                    .finish(),
                )
                .finish(),
        )
        .with_uniform_padding(ROW_PADDING)
        .with_margin_bottom(6.0)
        .with_background(background)
        .with_border(Border::all(1.0).with_border_fill(theme.surface_3()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(ROW_RADIUS)))
        .finish()
    }

    fn render_suggestion_row(
        &self,
        mission: &Mission,
        suggestion: &super::model::MissionSuggestion,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let background = theme.surface_1();
        let main = theme.main_text_color(background);
        let muted = theme.sub_text_color(background);
        let target = mission
            .panes
            .get(&suggestion.target_pane_id)
            .map(pane_summary_label)
            .unwrap_or_else(|| "Unknown pane".to_string());

        let approve_action = WorkspaceAction::ApproveOperatorMissionSuggestion {
            mission_id: mission.id.clone(),
            suggestion_id: suggestion.id.clone(),
        };
        let reject_action = WorkspaceAction::RejectOperatorMissionSuggestion {
            mission_id: mission.id.clone(),
            suggestion_id: suggestion.id.clone(),
        };
        let dismiss_action = WorkspaceAction::DismissOperatorMissionSuggestion {
            mission_id: mission.id.clone(),
            suggestion_id: suggestion.id.clone(),
        };
        let edit_action = MissionControlPanelAction::StartEditingSuggestion {
            mission_id: mission.id.clone(),
            suggestion_id: suggestion.id.clone(),
            command: suggestion.command.clone(),
        };
        let is_editing = self.editing_suggestion.as_ref()
            == Some(&EditingSuggestion {
                mission_id: mission.id.clone(),
                suggestion_id: suggestion.id.clone(),
            });

        let mut controls = Flex::row()
            .with_main_axis_size(MainAxisSize::Min)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(4.0);
        if is_editing {
            controls = controls
                .with_child(self.local_icon_action_button(
                    appearance,
                    Icon::Save,
                    "Save command",
                    MissionControlPanelAction::SaveEditingSuggestion,
                ))
                .with_child(self.local_icon_action_button(
                    appearance,
                    Icon::X,
                    "Cancel editing",
                    MissionControlPanelAction::CancelEditingSuggestion,
                ));
        } else {
            controls = controls
                .with_child(self.local_icon_action_button(
                    appearance,
                    Icon::Pencil,
                    "Edit command",
                    edit_action,
                ))
                .with_child(self.icon_action_button(
                    appearance,
                    Icon::Check,
                    "Approve",
                    MouseStateHandle::default(),
                    approve_action,
                ))
                .with_child(self.icon_action_button(
                    appearance,
                    Icon::X,
                    "Reject",
                    MouseStateHandle::default(),
                    reject_action,
                ))
                .with_child(self.icon_action_button(
                    appearance,
                    Icon::Trash,
                    "Dismiss",
                    MouseStateHandle::default(),
                    dismiss_action,
                ));
        }
        let controls = controls.finish();

        let header = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(
                Shrinkable::new(
                    1.0,
                    Text::new_inline(target, appearance.ui_font_family(), BODY_FONT_SIZE)
                        .with_color(muted.into())
                        .finish(),
                )
                .finish(),
            )
            .with_child(controls)
            .finish();

        Container::new(
            Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
                .with_spacing(4.0)
                .with_child(header)
                .with_child(if is_editing {
                    self.render_command_editor(appearance)
                } else {
                    Text::new_inline(
                        truncate(&suggestion.command, 120),
                        appearance.ui_font_family(),
                        BODY_FONT_SIZE,
                    )
                    .with_color(main.into())
                    .finish()
                })
                .with_child(
                    Text::new_inline(
                        truncate(&suggestion.rationale, 140),
                        appearance.ui_font_family(),
                        BODY_FONT_SIZE,
                    )
                    .with_color(muted.into())
                    .finish(),
                )
                .with_child(
                    Text::new_inline(
                        truncate(&suggestion.expected_effect, 140),
                        appearance.ui_font_family(),
                        BODY_FONT_SIZE,
                    )
                    .with_color(muted.into())
                    .finish(),
                )
                .finish(),
        )
        .with_uniform_padding(ROW_PADDING)
        .with_margin_bottom(6.0)
        .with_background(background)
        .with_border(Border::all(1.0).with_border_fill(theme.surface_3()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(ROW_RADIUS)))
        .finish()
    }

    fn render_command_editor(&self, appearance: &Appearance) -> Box<dyn Element> {
        let theme = appearance.theme();
        Container::new(
            ConstrainedBox::new(
                Clipped::new(ChildView::new(&self.command_editor).finish()).finish(),
            )
            .with_max_width(INLINE_EDITOR_MAX_WIDTH)
            .finish(),
        )
        .with_uniform_padding(6.0)
        .with_background(theme.background())
        .with_border(Border::all(1.0).with_border_fill(theme.outline()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.0)))
        .finish()
    }
}

impl Entity for MissionControlPanel {
    type Event = ();
}

impl View for MissionControlPanel {
    fn ui_name() -> &'static str {
        "MissionControlPanel"
    }

    fn on_focus(&mut self, _focus_ctx: &FocusContext, _ctx: &mut ViewContext<Self>) {}

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let mission_model = MissionModel::handle(app);
        let mission_model = mission_model.as_ref(app);
        let active_mission_id = mission_model.active_mission_id().cloned();
        let active_mission = active_mission_id
            .as_ref()
            .and_then(|mission_id| mission_model.mission(mission_id))
            .cloned();
        let overviews = mission_model.mission_overviews();

        let mut content = Flex::column()
            .with_main_axis_size(MainAxisSize::Max)
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_child(self.render_toolbar(active_mission_id.as_ref(), appearance));

        if overviews.is_empty() {
            content = content.with_child(self.render_empty_state(appearance));
        } else {
            for overview in overviews {
                let is_active = active_mission_id.as_ref() == Some(&overview.mission_id);
                content =
                    content.with_child(self.render_mission_row(&overview, is_active, appearance));
            }
        }

        content = content.with_child(self.render_active_mission_details(
            mission_model,
            active_mission.as_ref(),
            appearance,
            app,
        ));

        Container::new(content.finish())
            .with_uniform_padding(PANEL_PADDING)
            .finish()
    }
}

impl TypedActionView for MissionControlPanel {
    type Action = MissionControlPanelAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            MissionControlPanelAction::StartEditingSuggestion {
                mission_id,
                suggestion_id,
                command,
            } => self.start_editing_suggestion(
                mission_id.clone(),
                suggestion_id.clone(),
                command.clone(),
                ctx,
            ),
            MissionControlPanelAction::SaveEditingSuggestion => self.save_editing_suggestion(ctx),
            MissionControlPanelAction::CancelEditingSuggestion => {
                self.cancel_editing_suggestion(ctx)
            }
            MissionControlPanelAction::CycleReplayPaneFilter { pane_ids } => {
                self.cycle_replay_pane_filter(pane_ids, ctx);
            }
            MissionControlPanelAction::CycleReplayStepFilter { step_ids } => {
                self.cycle_replay_step_filter(step_ids, ctx);
            }
            MissionControlPanelAction::CycleReplayTimeWindow => self.cycle_replay_time_window(ctx),
            MissionControlPanelAction::ClearReplayFilters => self.clear_replay_filters(ctx),
            MissionControlPanelAction::ClearReplaySearch => self.clear_replay_search(ctx),
            MissionControlPanelAction::CopyEncryptedIncidentBundle { mission_id } => {
                self.copy_encrypted_incident_bundle(mission_id.clone(), ctx);
            }
            MissionControlPanelAction::AddRemoteMetricsProbeSuggestion {
                mission_id,
                pane_id,
            } => self.add_remote_metrics_probe_suggestion(mission_id.clone(), pane_id.clone(), ctx),
        }
    }
}

fn status_label(status: &MissionStatus) -> &'static str {
    match status {
        MissionStatus::Draft => "Draft",
        MissionStatus::Active => "Active",
        MissionStatus::WaitingForOperator => "Waiting",
        MissionStatus::Blocked => "Blocked",
        MissionStatus::Completed => "Done",
        MissionStatus::Failed => "Failed",
        MissionStatus::Paused => "Paused",
    }
}

fn pane_summary_label(pane: &MissionPaneRef) -> String {
    format!(
        "{} {}",
        pane_role_label(&pane.role),
        truncate(&pane.live_pane_id, 48)
    )
}

fn pane_kind_label(kind: &MissionPaneKind) -> &'static str {
    match kind {
        MissionPaneKind::Terminal => "Terminal",
        MissionPaneKind::SshTerminal => "SSH terminal",
        MissionPaneKind::SftpBrowser => "SFTP browser",
        MissionPaneKind::Code => "Code",
        MissionPaneKind::Log => "Log",
    }
}

fn pane_role_label(role: &MissionPaneRole) -> &'static str {
    match role {
        MissionPaneRole::Code => "Code",
        MissionPaneRole::Tests => "Tests",
        MissionPaneRole::Server => "Server",
        MissionPaneRole::Logs => "Logs",
        MissionPaneRole::Database => "Database",
        MissionPaneRole::Ssh => "SSH",
        MissionPaneRole::Sftp => "SFTP",
        MissionPaneRole::JumpHost => "Jump host",
        MissionPaneRole::Scratch => "Scratch",
    }
}

fn pane_status_label(status: &MissionPaneStatus) -> &'static str {
    match status {
        MissionPaneStatus::Available => "Available",
        MissionPaneStatus::Busy => "Busy",
        MissionPaneStatus::Failed => "Failed",
        MissionPaneStatus::Unavailable => "Unavailable",
    }
}

fn is_remote_metrics_probe_candidate(health: &MissionPaneHealthSummary) -> bool {
    matches!(
        health.kind,
        MissionPaneKind::SshTerminal | MissionPaneKind::Terminal
    ) && matches!(
        health.role,
        MissionPaneRole::Ssh | MissionPaneRole::JumpHost | MissionPaneRole::Scratch
    )
}

fn remote_metrics_label(metrics: &MissionRemoteMetrics) -> String {
    format!(
        "Metrics {}  CPU {}  Memory {}  Disk {}  Observed {}",
        metric_source_label(&metrics.source),
        metrics.cpu_load_1m.as_deref().unwrap_or("unknown"),
        metric_ratio_label(metrics.memory_used_kib, metrics.memory_total_kib),
        metric_ratio_label(metrics.disk_used_kib, metrics.disk_total_kib),
        metrics.observed_at.format("%Y-%m-%d %H:%M:%S UTC")
    )
}

fn metric_source_label(source: &MissionMetricSource) -> &'static str {
    match source {
        MissionMetricSource::SshTarget => "SSH target",
        MissionMetricSource::Unknown => "unknown source",
    }
}

fn metric_ratio_label(used_kib: Option<u64>, total_kib: Option<u64>) -> String {
    match (used_kib, total_kib) {
        (Some(used), Some(total)) => {
            format!("{} / {}", kib_to_mib_label(used), kib_to_mib_label(total))
        }
        (Some(used), None) => kib_to_mib_label(used),
        (None, Some(total)) => format!("unknown / {}", kib_to_mib_label(total)),
        (None, None) => "unknown".to_string(),
    }
}

fn kib_to_mib_label(kib: u64) -> String {
    format!("{} MiB", kib / 1024)
}

fn step_status_label(status: &MissionStepStatus) -> &'static str {
    match status {
        MissionStepStatus::Pending => "Pending",
        MissionStepStatus::Ready => "Ready",
        MissionStepStatus::Running => "Running",
        MissionStepStatus::WaitingForApproval => "Waiting for approval",
        MissionStepStatus::Blocked => "Blocked",
        MissionStepStatus::Completed => "Done",
        MissionStepStatus::Failed => "Failed",
        MissionStepStatus::Skipped => "Skipped",
    }
}

fn evidence_kind_label(kind: &MissionEvidenceKind) -> &'static str {
    match kind {
        MissionEvidenceKind::CommandStarted { .. } => "Command started",
        MissionEvidenceKind::CommandFinished { success, .. } if *success => "Command finished",
        MissionEvidenceKind::CommandFinished { .. } => "Command failed",
        MissionEvidenceKind::OutputObserved { .. } => "Output observed",
        MissionEvidenceKind::PaneDisconnected => "Pane disconnected",
    }
}

fn replay_timestamp_label(item: &MissionReplayItem) -> String {
    item.recorded_at
        .as_ref()
        .map(|recorded_at| format!("Recorded {}", recorded_at.format("%Y-%m-%d %H:%M:%S UTC")))
        .unwrap_or_else(|| "Recorded time unavailable".to_string())
}

impl ReplayTimeWindow {
    fn next(self) -> Self {
        match self {
            Self::All => Self::Latest5Minutes,
            Self::Latest5Minutes => Self::Latest30Minutes,
            Self::Latest30Minutes => Self::Latest2Hours,
            Self::Latest2Hours => Self::All,
        }
    }

    fn label(self, mission: &Mission) -> String {
        match self {
            Self::All => "all".to_string(),
            Self::Latest5Minutes => self.relative_label(mission, "latest 5m"),
            Self::Latest30Minutes => self.relative_label(mission, "latest 30m"),
            Self::Latest2Hours => self.relative_label(mission, "latest 2h"),
        }
    }

    fn bounds(self, mission: &Mission) -> (Option<DateTime<Utc>>, Option<DateTime<Utc>>) {
        let duration = match self {
            Self::All => return (None, None),
            Self::Latest5Minutes => ChronoDuration::minutes(5),
            Self::Latest30Minutes => ChronoDuration::minutes(30),
            Self::Latest2Hours => ChronoDuration::hours(2),
        };
        let Some(latest) = latest_recorded_evidence_at(mission) else {
            return (None, None);
        };
        (Some(latest - duration), Some(latest))
    }

    fn relative_label(self, mission: &Mission, label: &'static str) -> String {
        if latest_recorded_evidence_at(mission).is_some() {
            label.to_string()
        } else {
            "all".to_string()
        }
    }
}

fn latest_recorded_evidence_at(mission: &Mission) -> Option<DateTime<Utc>> {
    mission
        .evidence
        .iter()
        .filter_map(|item| item.recorded_at.as_ref().cloned())
        .max()
}

fn activity_kind_label(kind: &MissionActivityKind) -> &'static str {
    match kind {
        MissionActivityKind::MissionCreated => "Mission created",
        MissionActivityKind::MissionCreatedFromTemplate => "Template applied",
        MissionActivityKind::PaneAdded => "Pane added",
        MissionActivityKind::PaneRemoved => "Pane removed",
        MissionActivityKind::PaneUnavailable => "Pane unavailable",
        MissionActivityKind::PaneSignalObserved => "Pane signal",
        MissionActivityKind::StepAdded => "Step added",
        MissionActivityKind::StepReassigned => "Step reassigned",
        MissionActivityKind::StepRetried => "Step retried",
        MissionActivityKind::StepSkipped => "Step skipped",
        MissionActivityKind::StepUpdated => "Step updated",
        MissionActivityKind::EvidenceRecorded => "Evidence recorded",
        MissionActivityKind::SuggestionAdded => "Suggestion added",
        MissionActivityKind::SuggestionEdited => "Suggestion edited",
        MissionActivityKind::SuggestionApproved => "Suggestion approved",
        MissionActivityKind::SuggestionRejected => "Suggestion rejected",
        MissionActivityKind::SuggestionDismissed => "Suggestion dismissed",
        MissionActivityKind::SuggestionReassigned => "Suggestion reassigned",
        MissionActivityKind::IncidentMarkdownBuilt => "Incident markdown built",
        MissionActivityKind::IncidentPreviewed => "Incident previewed",
    }
}

fn next_replay_filter<T: Clone + Eq>(current: &Option<T>, values: &[T]) -> Option<T> {
    if values.is_empty() {
        return None;
    }

    let Some(current) = current else {
        return values.first().cloned();
    };

    match values.iter().position(|value| value == current) {
        Some(index) if index + 1 < values.len() => values.get(index + 1).cloned(),
        Some(_) => None,
        None => values.first().cloned(),
    }
}

fn truncate(text: &str, max_chars: usize) -> String {
    let mut output = text.chars().take(max_chars).collect::<String>();
    if text.chars().count() > max_chars {
        output.push_str("...");
    }
    output
}

#[cfg(test)]
#[path = "panel_tests.rs"]
mod tests;
