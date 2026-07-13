use super::WorkspaceAction;
use crate::pane_group::TerminalPaneId;
use crate::workspace::tab_settings::{
    VerticalTabsDisplayGranularity, VerticalTabsPrimaryInfo, VerticalTabsTabItemMode,
    VerticalTabsViewMode,
};
use crate::workspace::PaneViewLocator;
use warpui::EntityId;

#[cfg(feature = "operator_mission_control")]
use crate::mission_control::{MissionModel, MissionPaneKind, MissionPaneRole};

#[test]
fn vertical_tabs_view_mode_change_does_not_save_workspace_state() {
    assert!(
        !WorkspaceAction::SetVerticalTabsViewMode(VerticalTabsViewMode::Compact)
            .should_save_app_state_on_action()
    );
}

#[test]
fn vertical_tabs_panel_toggle_still_saves_workspace_state() {
    assert!(WorkspaceAction::ToggleVerticalTabsPanel.should_save_app_state_on_action());
}

#[test]
fn settings_popup_toggle_does_not_save_workspace_state() {
    assert!(!WorkspaceAction::ToggleVerticalTabsSettingsPopup.should_save_app_state_on_action());
}

#[test]
fn display_granularity_change_does_not_save_workspace_state() {
    assert!(!WorkspaceAction::SetVerticalTabsDisplayGranularity(
        VerticalTabsDisplayGranularity::Panes
    )
    .should_save_app_state_on_action());
    assert!(!WorkspaceAction::SetVerticalTabsDisplayGranularity(
        VerticalTabsDisplayGranularity::Tabs
    )
    .should_save_app_state_on_action());
}

#[test]
fn tab_item_mode_change_does_not_save_workspace_state() {
    assert!(
        !WorkspaceAction::SetVerticalTabsTabItemMode(VerticalTabsTabItemMode::FocusedSession)
            .should_save_app_state_on_action()
    );
    assert!(
        !WorkspaceAction::SetVerticalTabsTabItemMode(VerticalTabsTabItemMode::Summary)
            .should_save_app_state_on_action()
    );
}

#[test]
fn primary_info_change_does_not_save_workspace_state() {
    assert!(
        !WorkspaceAction::SetVerticalTabsPrimaryInfo(VerticalTabsPrimaryInfo::Command)
            .should_save_app_state_on_action()
    );
    assert!(!WorkspaceAction::SetVerticalTabsPrimaryInfo(
        VerticalTabsPrimaryInfo::WorkingDirectory
    )
    .should_save_app_state_on_action());
    assert!(
        !WorkspaceAction::SetVerticalTabsPrimaryInfo(VerticalTabsPrimaryInfo::Branch)
            .should_save_app_state_on_action()
    );
}

#[test]
fn pane_name_actions_save_workspace_state() {
    let locator = PaneViewLocator {
        pane_group_id: EntityId::new(),
        pane_id: TerminalPaneId::dummy_terminal_pane_id().into(),
    };

    assert!(WorkspaceAction::RenamePane(locator).should_save_app_state_on_action());
    assert!(WorkspaceAction::ResetPaneName(locator).should_save_app_state_on_action());
}

#[cfg(feature = "operator_mission_control")]
#[test]
fn operator_mission_control_actions_do_not_save_workspace_state() {
    let mut model = MissionModel::new();
    let mission_id = model.create_mission("Prod repair", "Restore service");
    let pane_id = model
        .add_pane(
            &mission_id,
            "ssh:prod",
            MissionPaneKind::SshTerminal,
            MissionPaneRole::Ssh,
            None,
        )
        .unwrap();
    let suggestion_id = model
        .add_suggestion(
            &mission_id,
            pane_id,
            None,
            "systemctl status app",
            "Check service state",
            "Service state is visible",
        )
        .unwrap();

    let actions = vec![
        WorkspaceAction::CreateOperatorMission,
        WorkspaceAction::AddFocusedPaneToOperatorMission,
        WorkspaceAction::ShowOperatorMissionControl,
        WorkspaceAction::SetActiveOperatorMission {
            mission_id: mission_id.clone(),
        },
        WorkspaceAction::CopyOperatorMissionIncidentMarkdown {
            mission_id: mission_id.clone(),
        },
        WorkspaceAction::CopyOperatorMissionEncryptedIncidentBundle {
            mission_id: mission_id.clone(),
            passphrase: "passphrase".to_string(),
        },
        WorkspaceAction::CopyActiveOperatorMissionIncidentMarkdown,
        WorkspaceAction::ApproveOperatorMissionSuggestion {
            mission_id: mission_id.clone(),
            suggestion_id: suggestion_id.clone(),
        },
        WorkspaceAction::RejectOperatorMissionSuggestion {
            mission_id: mission_id.clone(),
            suggestion_id: suggestion_id.clone(),
        },
        WorkspaceAction::DismissOperatorMissionSuggestion {
            mission_id,
            suggestion_id,
        },
    ];

    for action in actions {
        assert!(!action.should_save_app_state_on_action(), "{action:?}");
    }
}

#[cfg(feature = "loom_browser_shell")]
#[test]
fn browser_shell_sre_console_toggle_does_not_save_workspace_state() {
    assert!(!WorkspaceAction::ToggleBrowserShellSreConsole.should_save_app_state_on_action());
}

#[cfg(all(feature = "loom_browser_shell", feature = "operator_mission_control"))]
#[test]
fn browser_shell_mission_panel_toggle_does_not_save_workspace_state() {
    assert!(!WorkspaceAction::ToggleBrowserShellMissionPanel.should_save_app_state_on_action());
}
