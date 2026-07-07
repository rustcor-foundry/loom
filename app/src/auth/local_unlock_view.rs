use crate::appearance::Appearance;
use crate::auth::local_user;
use crate::editor::Event as EditorEvent;
use crate::editor::{
    EditorView, PropagateAndNoOpNavigationKeys, SingleLineEditorOptions, TextOptions,
};
use warp_editor::editor::NavigationKey;
use warpui::elements::{
    ChildView, Container, CornerRadius, CrossAxisAlignment, EventContext, Flex, MainAxisAlignment,
    MouseStateHandle, Padding, ParentElement, Radius, Text,
};
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::{Coords, UiComponent, UiComponentStyles};
use warpui::{
    AppContext, Element, Entity, FocusContext, SingletonEntity, TypedActionView, View, ViewContext,
    ViewHandle,
};

const LABEL_FONT_SIZE: f32 = 13.;

pub struct LocalUnlockView {
    passphrase_editor: ViewHandle<EditorView>,
    unlock_button_mouse_state: MouseStateHandle,
    error_message: Option<String>,
}

#[derive(Debug)]
pub enum LocalUnlockAction {
    Unlock,
}

pub enum LocalUnlockEvent {
    Unlocked,
}

impl LocalUnlockView {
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
            editor.set_placeholder_text("Enter local passphrase", ctx);
            editor
        });

        ctx.subscribe_to_view(&passphrase_editor, |me, _, event, ctx| {
            me.handle_editor_event(event, ctx);
        });

        Self {
            passphrase_editor,
            unlock_button_mouse_state: Default::default(),
            error_message: None,
        }
    }

    fn handle_editor_event(&mut self, event: &EditorEvent, ctx: &mut ViewContext<Self>) {
        match event {
            EditorEvent::Enter => self.try_unlock(ctx),
            EditorEvent::Navigate(NavigationKey::Tab)
            | EditorEvent::Navigate(NavigationKey::ShiftTab) => ctx.focus(&self.passphrase_editor),
            EditorEvent::Edited(_) => {
                self.error_message = None;
                ctx.notify();
            }
            _ => {}
        }
    }

    fn try_unlock(&mut self, ctx: &mut ViewContext<Self>) {
        let passphrase = self.passphrase_editor.as_ref(ctx).buffer_text(ctx);
        if local_user::verify_local_app_lock_secret(&passphrase, ctx) {
            self.passphrase_editor.update(ctx, |editor, ctx| {
                editor.clear_buffer_and_reset_undo_stack(ctx);
            });
            self.error_message = None;
            ctx.emit(LocalUnlockEvent::Unlocked);
            return;
        }

        self.error_message = Some("Incorrect passphrase".to_string());
        ctx.notify();
    }
}

impl Entity for LocalUnlockView {
    type Event = LocalUnlockEvent;
}

impl View for LocalUnlockView {
    fn ui_name() -> &'static str {
        "LocalUnlockView"
    }

    fn on_focus(&mut self, focus_ctx: &FocusContext, ctx: &mut ViewContext<Self>) {
        if focus_ctx.is_self_focused() {
            ctx.focus(&self.passphrase_editor);
        }
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();

        let button_style = UiComponentStyles {
            font_size: Some(14.),
            padding: Some(Coords::uniform(8.).left(14.).right(14.)),
            ..Default::default()
        };

        let title = Text::new("Unlock Loom", appearance.header_font_family(), 28.)
            .with_color(theme.active_ui_text_color().into())
            .finish();

        let description = appearance
            .ui_builder()
            .paragraph("This device has an optional local app lock enabled. Enter the local passphrase to continue.")
            .with_style(UiComponentStyles {
                font_color: Some(theme.sub_text_color(theme.background()).into_solid()),
                ..Default::default()
            })
            .build()
            .finish();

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

        let unlock_button = appearance
            .ui_builder()
            .button(
                ButtonVariant::Accent,
                self.unlock_button_mouse_state.clone(),
            )
            .with_text_label("Unlock".to_string())
            .with_style(button_style)
            .build()
            .on_click(|ctx: &mut EventContext<'_>, _, _| {
                ctx.dispatch_typed_action(LocalUnlockAction::Unlock);
            })
            .finish();

        Container::new(
            Flex::column()
                .with_main_axis_alignment(MainAxisAlignment::Center)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_child(
                    Container::new(
                        Flex::column()
                            .with_cross_axis_alignment(CrossAxisAlignment::Start)
                            .with_child(title)
                            .with_child(Container::new(description).with_margin_top(12.).finish())
                            .with_child(
                                Container::new(ChildView::new(&self.passphrase_editor).finish())
                                    .with_margin_top(20.)
                                    .finish(),
                            )
                            .with_child(Container::new(error).with_margin_top(8.).finish())
                            .with_child(Container::new(unlock_button).with_margin_top(20.).finish())
                            .finish(),
                    )
                    .with_background(theme.surface_2())
                    .with_corner_radius(CornerRadius::with_all(Radius::Pixels(12.)))
                    .with_padding(Padding::uniform(24.))
                    .finish(),
                )
                .finish(),
        )
        .with_background(theme.background())
        .finish()
    }
}

impl TypedActionView for LocalUnlockView {
    type Action = LocalUnlockAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            LocalUnlockAction::Unlock => self.try_unlock(ctx),
        }
    }
}
