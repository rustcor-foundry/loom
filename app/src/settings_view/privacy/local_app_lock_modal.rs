use crate::appearance::Appearance;
use crate::editor::Event as EditorEvent;
use crate::editor::{
    EditorView, PropagateAndNoOpNavigationKeys, SingleLineEditorOptions, TextOptions,
};
use crate::modal::{Modal, ModalViewState};
use warp_editor::editor::NavigationKey;
use warpui::elements::{
    ChildView, Container, CrossAxisAlignment, EventContext, Expanded, Flex, MainAxisSize,
    MouseStateHandle, ParentElement, Text,
};
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::{Coords, UiComponent, UiComponentStyles};
use warpui::{
    AppContext, Element, Entity, SingletonEntity, TypedActionView, View, ViewContext, ViewHandle,
};

const LABEL_FONT_SIZE: f32 = 12.;

pub struct LocalAppLockModal {
    passphrase_editor: ViewHandle<EditorView>,
    confirm_editor: ViewHandle<EditorView>,
    cancel_button_mouse_state: MouseStateHandle,
    submit_button_mouse_state: MouseStateHandle,
    error_message: Option<String>,
}

#[derive(Debug)]
pub enum LocalAppLockModalAction {
    Cancel,
    Submit,
}

pub enum LocalAppLockModalEvent {
    Close,
    Submit { passphrase: String },
}

impl LocalAppLockModal {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        let font_family = Appearance::as_ref(ctx).ui_font_family();

        let passphrase_editor = ctx.add_typed_action_view(|ctx| {
            let options = SingleLineEditorOptions {
                text: TextOptions {
                    font_family_override: Some(font_family),
                    ..Default::default()
                },
                propagate_and_no_op_vertical_navigation_keys:
                    PropagateAndNoOpNavigationKeys::Always,
                is_password: true,
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text("Enter a passphrase", ctx);
            editor
        });

        let confirm_editor = ctx.add_typed_action_view(|ctx| {
            let options = SingleLineEditorOptions {
                text: TextOptions {
                    font_family_override: Some(font_family),
                    ..Default::default()
                },
                propagate_and_no_op_vertical_navigation_keys:
                    PropagateAndNoOpNavigationKeys::Always,
                is_password: true,
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text("Confirm the passphrase", ctx);
            editor
        });

        ctx.subscribe_to_view(&passphrase_editor, |me, _, event, ctx| {
            me.handle_editor_event(event, false, ctx);
        });
        ctx.subscribe_to_view(&confirm_editor, |me, _, event, ctx| {
            me.handle_editor_event(event, true, ctx);
        });

        Self {
            passphrase_editor,
            confirm_editor,
            cancel_button_mouse_state: Default::default(),
            submit_button_mouse_state: Default::default(),
            error_message: None,
        }
    }

    pub fn on_open(&mut self, ctx: &mut ViewContext<Self>) {
        self.error_message = None;
        ctx.focus(&self.passphrase_editor);
    }

    pub fn on_close(&mut self, ctx: &mut ViewContext<Self>) {
        self.error_message = None;
        self.passphrase_editor.update(ctx, |editor, ctx| {
            editor.clear_buffer_and_reset_undo_stack(ctx);
        });
        self.confirm_editor.update(ctx, |editor, ctx| {
            editor.clear_buffer_and_reset_undo_stack(ctx);
        });
    }

    fn handle_editor_event(
        &mut self,
        event: &EditorEvent,
        is_confirm_editor: bool,
        ctx: &mut ViewContext<Self>,
    ) {
        match event {
            EditorEvent::Navigate(NavigationKey::Tab)
            | EditorEvent::Navigate(NavigationKey::ShiftTab) => {
                if is_confirm_editor {
                    ctx.focus(&self.passphrase_editor);
                } else {
                    ctx.focus(&self.confirm_editor);
                }
            }
            EditorEvent::Enter => self.submit(ctx),
            EditorEvent::Escape => self.cancel(ctx),
            EditorEvent::Edited(_) => {
                self.error_message = None;
                ctx.notify();
            }
            _ => {}
        }
    }

    fn submit(&mut self, ctx: &mut ViewContext<Self>) {
        let passphrase = self
            .passphrase_editor
            .as_ref(ctx)
            .buffer_text(ctx)
            .trim()
            .to_string();
        let confirm = self
            .confirm_editor
            .as_ref(ctx)
            .buffer_text(ctx)
            .trim()
            .to_string();

        if passphrase.len() < 4 {
            self.error_message = Some("Passphrase must be at least 4 characters.".to_string());
            ctx.notify();
            return;
        }
        if passphrase != confirm {
            self.error_message = Some("Passphrases do not match.".to_string());
            ctx.notify();
            return;
        }

        ctx.emit(LocalAppLockModalEvent::Submit { passphrase });
    }

    fn cancel(&mut self, ctx: &mut ViewContext<Self>) {
        ctx.emit(LocalAppLockModalEvent::Close);
    }
}

impl Entity for LocalAppLockModal {
    type Event = LocalAppLockModalEvent;
}

impl View for LocalAppLockModal {
    fn ui_name() -> &'static str {
        "LocalAppLockModal"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let button_style = UiComponentStyles {
            font_size: Some(14.),
            padding: Some(Coords::uniform(8.).left(12.).right(12.)),
            ..Default::default()
        };

        let error = if let Some(message) = &self.error_message {
            Text::new(
                message.clone(),
                appearance.ui_font_family(),
                LABEL_FONT_SIZE,
            )
            .with_color(theme.ui_error_color().into())
            .finish()
        } else {
            Text::new("", appearance.ui_font_family(), LABEL_FONT_SIZE)
                .with_color(theme.sub_text_color(theme.background()).into())
                .finish()
        };

        let buttons_row = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(Expanded::new(1., Container::new(error).finish()).finish())
            .with_child(
                appearance
                    .ui_builder()
                    .button(
                        ButtonVariant::Secondary,
                        self.cancel_button_mouse_state.clone(),
                    )
                    .with_text_label("Cancel".to_string())
                    .with_style(button_style)
                    .build()
                    .on_click(|ctx: &mut EventContext<'_>, _, _| {
                        ctx.dispatch_typed_action(LocalAppLockModalAction::Cancel);
                    })
                    .finish(),
            )
            .with_child(
                Container::new(
                    appearance
                        .ui_builder()
                        .button(
                            ButtonVariant::Accent,
                            self.submit_button_mouse_state.clone(),
                        )
                        .with_text_label("Save passphrase".to_string())
                        .with_style(button_style)
                        .build()
                        .on_click(|ctx: &mut EventContext<'_>, _, _| {
                            ctx.dispatch_typed_action(LocalAppLockModalAction::Submit);
                        })
                        .finish(),
                )
                .with_margin_left(12.)
                .finish(),
            )
            .finish();

        Flex::column()
            .with_child(
                Text::new("Passphrase", appearance.ui_font_family(), LABEL_FONT_SIZE)
                    .with_color(theme.active_ui_text_color().into())
                    .finish(),
            )
            .with_child(
                Container::new(ChildView::new(&self.passphrase_editor).finish())
                    .with_margin_top(4.)
                    .with_margin_bottom(16.)
                    .finish(),
            )
            .with_child(
                Text::new(
                    "Confirm passphrase",
                    appearance.ui_font_family(),
                    LABEL_FONT_SIZE,
                )
                .with_color(theme.active_ui_text_color().into())
                .finish(),
            )
            .with_child(
                Container::new(ChildView::new(&self.confirm_editor).finish())
                    .with_margin_top(4.)
                    .with_margin_bottom(24.)
                    .finish(),
            )
            .with_child(buttons_row)
            .finish()
    }
}

impl TypedActionView for LocalAppLockModal {
    type Action = LocalAppLockModalAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            LocalAppLockModalAction::Cancel => self.cancel(ctx),
            LocalAppLockModalAction::Submit => self.submit(ctx),
        }
    }
}

pub struct LocalAppLockModalViewState {
    state: ModalViewState<Modal<LocalAppLockModal>>,
}

impl LocalAppLockModalViewState {
    pub fn new(state: ModalViewState<Modal<LocalAppLockModal>>) -> Self {
        Self { state }
    }

    pub fn is_open(&self) -> bool {
        self.state.is_open()
    }

    pub fn render(&self) -> Box<dyn Element> {
        self.state.render()
    }

    pub fn open<T: View>(&mut self, ctx: &mut ViewContext<T>) {
        self.state.open();
        self.state.view.update(ctx, |modal, ctx| {
            modal.body().update(ctx, |body, ctx| {
                body.on_open(ctx);
            });
        });
    }

    pub fn close<T: View>(&mut self, ctx: &mut ViewContext<T>) {
        self.state.close();
        self.state.view.update(ctx, |modal, ctx| {
            modal.body().update(ctx, |body, ctx| {
                body.on_close(ctx);
            });
        });
    }
}
