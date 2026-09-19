use std::{collections::BTreeSet, time::Duration};

use chrono::{Duration as ChronoDuration, Utc};

use super::model::{
    decrypt_incident_capture_bundle, encrypt_incident_capture_bundle,
    mission_live_pane_target_matches, mission_pane_live_pane_id, mission_terminal_live_pane_id,
    write_encrypted_incident_capture_bundle, write_incident_capture_bundle, IncidentCaptureBundle,
    IncidentCaptureBundleFile, IncidentCaptureEncryptionError, IncidentCaptureExportError,
    MissionError, MissionEvidenceKind, MissionMetricSource, MissionModel, MissionModelSnapshot,
    MissionPaneKind, MissionPaneRole, MissionPaneSignal, MissionPaneStatus, MissionReplayFilter,
    MissionStatus, MissionStepStatus, MissionSuggestionStatus,
};
use crate::persistence::ModelEvent;

#[test]
fn live_pane_target_matcher_accepts_raw_and_prefixed_identifiers() {
    assert_eq!(
        mission_terminal_live_pane_id("terminal-1"),
        "terminal:terminal-1"
    );
    assert_eq!(
        mission_pane_live_pane_id("Pane Terminal (pane-1)"),
        "pane:Pane Terminal (pane-1)"
    );
    assert!(mission_live_pane_target_matches(
        &mission_pane_live_pane_id("Pane Terminal (pane-1)"),
        "Pane Terminal (pane-1)",
        "terminal-1"
    ));
    assert!(mission_live_pane_target_matches(
        &mission_terminal_live_pane_id("terminal-1"),
        "Pane Terminal (pane-1)",
        "terminal-1"
    ));
    assert!(mission_live_pane_target_matches(
        "Pane Terminal (pane-1)",
        "Pane Terminal (pane-1)",
        "terminal-1"
    ));
    assert!(mission_live_pane_target_matches(
        "terminal-1",
        "Pane Terminal (pane-1)",
        "terminal-1"
    ));
    assert!(!mission_live_pane_target_matches(
        "terminal:terminal-2",
        "Pane Terminal (pane-1)",
        "terminal-1"
    ));
    assert!(!mission_live_pane_target_matches(
        "   ",
        "Pane Terminal (pane-1)",
        "terminal-1"
    ));
}

#[test]
fn incident_capture_bundle_writes_files_to_local_directory() {
    let mut model = MissionModel::new();
    let mission_id = model.create_mission("Prod Repair", "Restore the prod service");
    let pane_id = model
        .add_pane(
            &mission_id,
            "ssh:prod",
            MissionPaneKind::SshTerminal,
            MissionPaneRole::Ssh,
            Some("check service state".to_string()),
        )
        .unwrap();
    let selected = BTreeSet::from([pane_id]);
    let bundle = model
        .incident_capture_bundle(&mission_id, &selected)
        .unwrap();
    let temp_dir = tempfile::tempdir().unwrap();

    let export = write_incident_capture_bundle(&bundle, temp_dir.path()).unwrap();

    assert!(export.directory.ends_with("incident-prod-repair"));
    assert_eq!(export.files.len(), 2);
    assert!(export.directory.join("summary.md").is_file());
    assert!(export.directory.join("manifest.json").is_file());
    let summary = std::fs::read_to_string(export.directory.join("summary.md")).unwrap();
    assert!(summary.contains("Mission: Prod Repair"));
    let manifest = std::fs::read_to_string(export.directory.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"mission_name\": \"Prod Repair\""));
}

#[test]
fn incident_capture_bundle_export_rejects_unsafe_paths() {
    let bundle = IncidentCaptureBundle {
        directory_name: "incident-safe".to_string(),
        files: vec![IncidentCaptureBundleFile {
            relative_path: "../secret.txt".to_string(),
            contents: "nope".to_string(),
        }],
    };
    let temp_dir = tempfile::tempdir().unwrap();

    let err = write_incident_capture_bundle(&bundle, temp_dir.path()).unwrap_err();

    assert!(matches!(err, IncidentCaptureExportError::UnsafePath(_)));
    assert!(!temp_dir.path().join("secret.txt").exists());
}

#[test]
fn encrypted_incident_capture_bundle_roundtrips_and_writes_single_file() {
    let bundle = IncidentCaptureBundle {
        directory_name: "incident-prod".to_string(),
        files: vec![
            IncidentCaptureBundleFile {
                relative_path: "summary.md".to_string(),
                contents: "Mission: Prod".to_string(),
            },
            IncidentCaptureBundleFile {
                relative_path: "manifest.json".to_string(),
                contents: "{\"mission_name\":\"Prod\"}".to_string(),
            },
        ],
    };

    let encrypted =
        encrypt_incident_capture_bundle(&bundle, "correct horse battery staple").unwrap();

    assert_eq!(encrypted.file_name, "incident-prod.loom-incident.enc");
    assert!(!String::from_utf8_lossy(&encrypted.contents).contains("Mission: Prod"));
    let restored =
        decrypt_incident_capture_bundle(&encrypted, "correct horse battery staple").unwrap();
    assert_eq!(restored, bundle);
    let wrong_passphrase =
        decrypt_incident_capture_bundle(&encrypted, "wrong passphrase").unwrap_err();
    assert_eq!(wrong_passphrase, IncidentCaptureEncryptionError::Decrypt);

    let temp_dir = tempfile::tempdir().unwrap();
    let export = write_encrypted_incident_capture_bundle(&encrypted, temp_dir.path()).unwrap();
    assert_eq!(export.files.len(), 1);
    assert!(export.files[0].ends_with("incident-prod.loom-incident.enc"));
    assert_eq!(std::fs::read(&export.files[0]).unwrap(), encrypted.contents);
}

#[test]
fn encrypted_incident_capture_bundle_rejects_empty_passphrase() {
    let bundle = IncidentCaptureBundle {
        directory_name: "incident-prod".to_string(),
        files: Vec::new(),
    };

    let err = encrypt_incident_capture_bundle(&bundle, "").unwrap_err();
    assert_eq!(err, IncidentCaptureEncryptionError::EmptyPassphrase);
}

#[test]
fn mission_mutations_enqueue_persistence_snapshots() {
    let (sender, receiver) = std::sync::mpsc::sync_channel(8);
    let mut model = MissionModel::new_with_persistence_sender(Some(sender));
    let mission_id = model.create_mission("Persist me", "Keep mission state after restart");
    let _created_snapshot = match receiver.recv_timeout(Duration::from_secs(1)).unwrap() {
        ModelEvent::SaveMissionControlSnapshot(snapshot) => snapshot,
        other => panic!("expected Mission snapshot save, got {other:?}"),
    };

    let pane_id = model
        .add_pane(
            &mission_id,
            "terminal:42",
            MissionPaneKind::Terminal,
            MissionPaneRole::Tests,
            Some("run focused test".to_string()),
        )
        .unwrap();
    let updated_snapshot = match receiver.recv_timeout(Duration::from_secs(1)).unwrap() {
        ModelEvent::SaveMissionControlSnapshot(snapshot) => snapshot,
        other => panic!("expected Mission snapshot save, got {other:?}"),
    };

    let mission = updated_snapshot
        .missions
        .iter()
        .find(|mission| mission.id == mission_id)
        .unwrap();
    assert_eq!(
        updated_snapshot.active_mission_id.as_ref(),
        Some(&mission_id)
    );
    assert_eq!(mission.panes[&pane_id].live_pane_id, "terminal:42");
}

#[test]
fn active_mission_tracks_latest_created_and_restores() {
    let mut model = MissionModel::new();
    let first_mission_id = model.create_mission("First", "Older mission");
    let second_mission_id = model.create_mission("Second", "Current mission");
    assert_eq!(model.active_mission_id(), Some(&second_mission_id));

    model.set_active_mission(&first_mission_id).unwrap();
    assert_eq!(model.active_mission_id(), Some(&first_mission_id));

    let snapshot = model.persistence_snapshot();
    let restored = MissionModel::restore_from_snapshot(snapshot).unwrap();

    assert_eq!(restored.active_mission_id(), Some(&first_mission_id));
}

#[test]
fn add_pane_to_active_or_create_creates_mission_when_none_exists() {
    let mut model = MissionModel::new();

    let (mission_id, pane_id) = model
        .add_pane_to_active_or_create(
            "terminal:7",
            MissionPaneKind::Terminal,
            MissionPaneRole::Scratch,
            Some("inspect logs".to_string()),
        )
        .unwrap();

    assert_eq!(model.active_mission_id(), Some(&mission_id));
    let mission = model.mission(&mission_id).unwrap();
    assert_eq!(mission.name, "Operator Mission");
    assert_eq!(mission.panes[&pane_id].live_pane_id, "terminal:7");
}

#[test]
fn add_pane_to_active_or_create_reuses_existing_live_pane() {
    let mut model = MissionModel::new();

    let (mission_id, first_pane_id) = model
        .add_pane_to_active_or_create(
            "terminal:7",
            MissionPaneKind::Terminal,
            MissionPaneRole::Scratch,
            None,
        )
        .unwrap();
    let (same_mission_id, second_pane_id) = model
        .add_pane_to_active_or_create(
            "terminal:7",
            MissionPaneKind::Terminal,
            MissionPaneRole::Tests,
            Some("different objective should not duplicate".to_string()),
        )
        .unwrap();

    assert_eq!(same_mission_id, mission_id);
    assert_eq!(second_pane_id, first_pane_id);
    assert_eq!(model.mission(&mission_id).unwrap().panes.len(), 1);
}

#[test]
fn suggestion_approval_returns_action_without_executing() {
    let mut model = MissionModel::new();
    let mission_id = model.create_mission("Deploy watch", "Watch tests and logs");
    let pane_id = model
        .add_pane(
            &mission_id,
            "terminal:1",
            MissionPaneKind::Terminal,
            MissionPaneRole::Tests,
            Some("run cargo test".to_string()),
        )
        .unwrap();
    let step_id = model
        .add_step(&mission_id, "Run focused tests", Some(pane_id.clone()))
        .unwrap();
    let suggestion_id = model
        .add_suggestion(
            &mission_id,
            pane_id,
            Some(step_id),
            "cargo test mission_control",
            "Validate the first Mission Control state machine slice",
            "Focused tests pass or produce actionable failures",
        )
        .unwrap();

    let action = model
        .approve_suggestion(&mission_id, &suggestion_id)
        .unwrap();

    assert_eq!(action.target_live_pane_id, "terminal:1");
    assert_eq!(action.command, "cargo test mission_control");
    let mission = model.mission(&mission_id).unwrap();
    assert_eq!(
        mission.suggestions[&suggestion_id].status,
        MissionSuggestionStatus::Approved
    );
}

#[test]
fn snapshot_restore_marks_live_panes_unavailable_without_dropping_mission() {
    let mut model = MissionModel::new();
    let mission_id = model.create_mission("Remote maintenance", "Patch service through bastion");
    let pane_id = model
        .add_pane(
            &mission_id,
            "ssh:prod",
            MissionPaneKind::SshTerminal,
            MissionPaneRole::Ssh,
            Some("verify prod service".to_string()),
        )
        .unwrap();
    model
        .attach_jump_route(&mission_id, &pane_id, "route:bastion-prod")
        .unwrap();
    let step_id = model
        .add_step(&mission_id, "Check prod service", Some(pane_id.clone()))
        .unwrap();
    model
        .update_step_status(&mission_id, &step_id, MissionStepStatus::Running)
        .unwrap();
    let suggestion_id = model
        .add_suggestion(
            &mission_id,
            pane_id.clone(),
            Some(step_id.clone()),
            "systemctl status app",
            "Check service status after restart",
            "Service state is visible",
        )
        .unwrap();
    model
        .record_pane_evidence(
            &mission_id,
            &pane_id,
            Some(step_id.clone()),
            MissionEvidenceKind::CommandStarted {
                command: Some("systemctl status app".to_string()),
            },
        )
        .unwrap();

    let json = serde_json::to_string(&model.persistence_snapshot()).unwrap();
    let snapshot: MissionModelSnapshot = serde_json::from_str(&json).unwrap();
    let restored = MissionModel::restore_from_snapshot(snapshot).unwrap();
    let mission = restored.mission(&mission_id).unwrap();

    assert_eq!(mission.status, MissionStatus::Blocked);
    assert_eq!(
        mission.panes[&pane_id].status,
        MissionPaneStatus::Unavailable
    );
    assert_eq!(mission.steps[&step_id].status, MissionStepStatus::Blocked);
    assert_eq!(
        mission.suggestions[&suggestion_id].status,
        MissionSuggestionStatus::Blocked
    );
    assert_eq!(
        mission.panes[&pane_id].jump_route_id.as_deref(),
        Some("route:bastion-prod")
    );
    assert_eq!(mission.evidence.len(), 1);
}

#[test]
fn snapshot_restore_rejects_unknown_versions() {
    let snapshot = MissionModelSnapshot {
        version: 999,
        active_mission_id: None,
        missions: Vec::new(),
    };

    match MissionModel::restore_from_snapshot(snapshot) {
        Err(err) => assert_eq!(err, MissionError::UnsupportedSnapshotVersion(999)),
        Ok(_) => panic!("unsupported snapshot version should fail"),
    }
}

#[test]
fn unavailable_pane_blocks_targeted_steps_and_suggestions() {
    let mut model = MissionModel::new();
    let mission_id = model.create_mission("Incident", "Restore service");
    let pane_id = model
        .add_pane(
            &mission_id,
            "ssh:prod",
            MissionPaneKind::SshTerminal,
            MissionPaneRole::Ssh,
            None,
        )
        .unwrap();
    let step_id = model
        .add_step(&mission_id, "Check service status", Some(pane_id.clone()))
        .unwrap();
    model
        .update_step_status(&mission_id, &step_id, MissionStepStatus::Running)
        .unwrap();
    let suggestion_id = model
        .add_suggestion(
            &mission_id,
            pane_id.clone(),
            Some(step_id.clone()),
            "systemctl status app",
            "The service is unhealthy",
            "Service state is visible",
        )
        .unwrap();

    model.mark_pane_unavailable(&mission_id, &pane_id).unwrap();

    let mission = model.mission(&mission_id).unwrap();
    assert_eq!(mission.status, MissionStatus::Blocked);
    assert_eq!(
        mission.panes[&pane_id].status,
        MissionPaneStatus::Unavailable
    );
    assert_eq!(mission.steps[&step_id].status, MissionStepStatus::Blocked);
    assert_eq!(
        mission.suggestions[&suggestion_id].status,
        MissionSuggestionStatus::Blocked
    );
}

#[test]
fn incident_preview_counts_selected_panes_steps_and_blockers() {
    let mut model = MissionModel::new();
    let mission_id = model.create_mission("Remote repair", "Patch a service through bastion");
    let pane_id = model
        .add_pane(
            &mission_id,
            "ssh:bastion",
            MissionPaneKind::SshTerminal,
            MissionPaneRole::Ssh,
            None,
        )
        .unwrap();
    model
        .attach_jump_route(&mission_id, &pane_id, "route:bastion-prod")
        .unwrap();
    let step_id = model
        .add_step(
            &mission_id,
            "Connect through jump host",
            Some(pane_id.clone()),
        )
        .unwrap();
    model
        .update_step_status(&mission_id, &step_id, MissionStepStatus::Blocked)
        .unwrap();

    let selected = BTreeSet::from([pane_id.clone()]);
    let preview = model
        .incident_capture_preview(&mission_id, &selected)
        .unwrap();

    assert_eq!(preview.mission_name, "Remote repair");
    assert_eq!(preview.selected_pane_count, 1);
    assert_eq!(preview.step_count, 1);
    assert_eq!(preview.pending_blocker_count, 1);
    assert_eq!(
        model.mission(&mission_id).unwrap().panes[&pane_id].jump_route_id,
        Some("route:bastion-prod".to_string())
    );
}

#[test]
fn incident_capture_review_summarizes_export_without_mutating_activity() {
    let mut model = MissionModel::new();
    let mission_id = model.create_mission("Review incident", "Inspect a remote outage");
    let pane_id = model
        .add_pane(
            &mission_id,
            "ssh:prod",
            MissionPaneKind::SshTerminal,
            MissionPaneRole::Ssh,
            Some("inspect production service".to_string()),
        )
        .unwrap();
    model
        .attach_jump_route(&mission_id, &pane_id, "route:bastion-prod")
        .unwrap();
    let step_id = model
        .add_step(&mission_id, "Inspect service", Some(pane_id.clone()))
        .unwrap();
    model
        .record_pane_evidence(
            &mission_id,
            &pane_id,
            Some(step_id.clone()),
            MissionEvidenceKind::OutputObserved {
                excerpt: Some("app.service failed".to_string()),
            },
        )
        .unwrap();
    model
        .add_suggestion(
            &mission_id,
            pane_id.clone(),
            Some(step_id),
            "systemctl status app",
            "Check the service state",
            "Service status is visible",
        )
        .unwrap();
    let activity_count = model.mission(&mission_id).unwrap().activity.len();

    let review = model
        .incident_capture_review(&mission_id, &BTreeSet::from([pane_id.clone()]))
        .unwrap();

    assert_eq!(review.mission_name, "Review incident");
    assert_eq!(review.selected_pane_count, 1);
    assert_eq!(review.step_count, 1);
    assert_eq!(review.evidence_count, 1);
    assert_eq!(review.pending_or_blocked_suggestion_count, 1);
    assert_eq!(review.bundle_files, vec!["summary.md", "manifest.json"]);
    assert_eq!(
        review.selected_panes[0].jump_route_id.as_deref(),
        Some("route:bastion-prod")
    );
    assert!(review
        .redaction_notes
        .iter()
        .any(|note| note.contains("secret")));
    assert_eq!(
        model.mission(&mission_id).unwrap().activity.len(),
        activity_count
    );
}

#[test]
fn suggestions_can_be_edited_rejected_dismissed_and_blocked_by_removed_panes() {
    let mut model = MissionModel::new();
    let mission_id = model.create_mission("Maintenance", "Patch remote host");
    let pane_id = model
        .add_pane(
            &mission_id,
            "ssh:maintenance",
            MissionPaneKind::SshTerminal,
            MissionPaneRole::Ssh,
            None,
        )
        .unwrap();

    let rejected_id = model
        .add_suggestion(
            &mission_id,
            pane_id.clone(),
            None,
            "uptime",
            "Check host load before patching",
            "Host load is known",
        )
        .unwrap();
    model
        .edit_suggestion_command(&mission_id, &rejected_id, "uptime && whoami")
        .unwrap();
    model.reject_suggestion(&mission_id, &rejected_id).unwrap();

    let dismissed_id = model
        .add_suggestion(
            &mission_id,
            pane_id.clone(),
            None,
            "df -h",
            "Check disk usage before patching",
            "Disk usage is known",
        )
        .unwrap();
    model
        .dismiss_suggestion(&mission_id, &dismissed_id)
        .unwrap();

    let blocked_id = model
        .add_suggestion(
            &mission_id,
            pane_id.clone(),
            None,
            "sudo apt update",
            "Prepare package metadata",
            "Package metadata is current",
        )
        .unwrap();
    model.remove_pane(&mission_id, &pane_id).unwrap();

    let mission = model.mission(&mission_id).unwrap();
    assert_eq!(
        mission.suggestions[&rejected_id].command,
        "uptime && whoami"
    );
    assert_eq!(
        mission.suggestions[&rejected_id].status,
        MissionSuggestionStatus::Rejected
    );
    assert_eq!(
        mission.suggestions[&dismissed_id].status,
        MissionSuggestionStatus::Dismissed
    );
    assert_eq!(
        mission.suggestions[&blocked_id].status,
        MissionSuggestionStatus::Blocked
    );
}

#[test]
fn overview_and_pane_health_summaries_track_operator_status() {
    let mut model = MissionModel::new();
    let mission_id = model.create_mission("QA pass", "Watch tests, logs, and server health");
    let tests_pane_id = model
        .add_pane(
            &mission_id,
            "terminal:tests",
            MissionPaneKind::Terminal,
            MissionPaneRole::Tests,
            Some("run focused QA".to_string()),
        )
        .unwrap();
    let logs_pane_id = model
        .add_pane(
            &mission_id,
            "terminal:logs",
            MissionPaneKind::Log,
            MissionPaneRole::Logs,
            Some("watch server logs".to_string()),
        )
        .unwrap();
    let step_id = model
        .add_step(&mission_id, "Run QA", Some(tests_pane_id.clone()))
        .unwrap();
    model
        .update_step_status(&mission_id, &step_id, MissionStepStatus::Running)
        .unwrap();
    model
        .add_suggestion(
            &mission_id,
            logs_pane_id.clone(),
            None,
            "tail -f app.log",
            "Keep logs visible during QA",
            "New errors are visible",
        )
        .unwrap();

    model
        .observe_pane_signal(
            &mission_id,
            &tests_pane_id,
            MissionPaneSignal::CommandStarted,
        )
        .unwrap();
    model
        .observe_pane_signal(
            &mission_id,
            &logs_pane_id,
            MissionPaneSignal::CommandFinished { success: false },
        )
        .unwrap();

    let overview = model.mission_overview(&mission_id).unwrap();
    assert_eq!(overview.status, MissionStatus::Blocked);
    assert_eq!(overview.pane_count, 2);
    assert_eq!(overview.busy_pane_count, 1);
    assert_eq!(overview.failed_pane_count, 1);
    assert_eq!(overview.pending_approval_count, 1);
    assert_eq!(overview.active_step_count, 1);

    let all_overviews = model.mission_overviews();
    assert_eq!(all_overviews.len(), 1);
    assert_eq!(all_overviews[0].mission_id, mission_id);

    let pane_health = model.pane_health_summaries(&mission_id).unwrap();
    let logs_health = pane_health
        .iter()
        .find(|summary| summary.pane_id == logs_pane_id)
        .unwrap();
    assert_eq!(logs_health.status, MissionPaneStatus::Failed);
    assert_eq!(logs_health.pending_approval_count, 1);
}

#[test]
fn remote_metrics_probe_output_updates_pane_health_summary() {
    let mut model = MissionModel::new();
    let mission_id = model.create_mission("Remote metrics", "Watch an SSH target");
    let pane_id = model
        .add_pane(
            &mission_id,
            "terminal:ssh-prod",
            MissionPaneKind::SshTerminal,
            MissionPaneRole::Ssh,
            Some("watch prod host metrics".to_string()),
        )
        .unwrap();

    model
        .record_pane_evidence(
            &mission_id,
            &pane_id,
            None,
            MissionEvidenceKind::OutputObserved {
                excerpt: Some("__loom_metrics_v1 source=ssh-target cpu_load_1m=0.42 memory_used_kib=1048576 memory_total_kib=2097152 disk_used_kib=4194304 disk_total_kib=8388608".to_string()),
            },
        )
        .unwrap();

    let pane_health = model.pane_health_summaries(&mission_id).unwrap();
    let metrics = pane_health[0].remote_metrics.as_ref().unwrap();
    assert_eq!(metrics.source, MissionMetricSource::SshTarget);
    assert_eq!(metrics.cpu_load_1m.as_deref(), Some("0.42"));
    assert_eq!(metrics.memory_used_kib, Some(1048576));
    assert_eq!(metrics.memory_total_kib, Some(2097152));
    assert_eq!(metrics.disk_used_kib, Some(4194304));
    assert_eq!(metrics.disk_total_kib, Some(8388608));
}

#[test]
fn observer_recovers_output_and_blocks_on_connection_loss() {
    let mut model = MissionModel::new();
    let mission_id = model.create_mission("Remote watch", "Watch an SSH target");
    let pane_id = model
        .add_pane(
            &mission_id,
            "ssh:remote",
            MissionPaneKind::SshTerminal,
            MissionPaneRole::Ssh,
            None,
        )
        .unwrap();
    let suggestion_id = model
        .add_suggestion(
            &mission_id,
            pane_id.clone(),
            None,
            "journalctl -u app",
            "Inspect app service logs",
            "Recent service logs are visible",
        )
        .unwrap();

    model.mark_pane_unavailable(&mission_id, &pane_id).unwrap();
    model
        .observe_pane_signal(&mission_id, &pane_id, MissionPaneSignal::OutputObserved)
        .unwrap();
    assert_eq!(
        model.mission(&mission_id).unwrap().panes[&pane_id].status,
        MissionPaneStatus::Available
    );

    let replacement_suggestion_id = model
        .add_suggestion(
            &mission_id,
            pane_id.clone(),
            None,
            "systemctl status app",
            "Check current service status",
            "Service state is visible",
        )
        .unwrap();
    model
        .observe_pane_signal(&mission_id, &pane_id, MissionPaneSignal::ConnectionLost)
        .unwrap();
    let mission = model.mission(&mission_id).unwrap();
    assert_eq!(mission.status, MissionStatus::Blocked);
    assert_eq!(
        mission.panes[&pane_id].status,
        MissionPaneStatus::Unavailable
    );
    assert_eq!(
        mission.suggestions[&replacement_suggestion_id].status,
        MissionSuggestionStatus::Blocked
    );
    assert_eq!(
        mission.suggestions[&suggestion_id].status,
        MissionSuggestionStatus::Blocked
    );
}

#[test]
fn standard_templates_create_unassigned_mission_steps() {
    let mut model = MissionModel::new();

    let templates = MissionModel::standard_templates();
    assert!(templates
        .iter()
        .any(|template| template.key == "remote-maintenance"
            && template.roles.contains(&MissionPaneRole::JumpHost)));

    let mission_id = model
        .create_mission_from_template("incident-response")
        .unwrap();
    let mission = model.mission(&mission_id).unwrap();

    assert_eq!(mission.name, "Incident response");
    assert_eq!(mission.steps.len(), 5);
    assert!(mission
        .steps
        .values()
        .all(|step| step.target_pane_id.is_none()));
}

#[test]
fn failed_steps_can_be_retried_skipped_and_reassigned() {
    let mut model = MissionModel::new();
    let mission_id = model.create_mission("Repair", "Move work between panes");
    let first_pane_id = model
        .add_pane(
            &mission_id,
            "terminal:first",
            MissionPaneKind::Terminal,
            MissionPaneRole::Tests,
            None,
        )
        .unwrap();
    let second_pane_id = model
        .add_pane(
            &mission_id,
            "terminal:second",
            MissionPaneKind::Terminal,
            MissionPaneRole::Scratch,
            None,
        )
        .unwrap();
    let step_id = model
        .add_step(&mission_id, "Retryable step", Some(first_pane_id))
        .unwrap();

    model
        .update_step_status(&mission_id, &step_id, MissionStepStatus::Failed)
        .unwrap();
    model.retry_step(&mission_id, &step_id).unwrap();
    assert_eq!(
        model.mission(&mission_id).unwrap().steps[&step_id].status,
        MissionStepStatus::Ready
    );

    model
        .reassign_step(&mission_id, &step_id, second_pane_id.clone())
        .unwrap();
    assert_eq!(
        model.mission(&mission_id).unwrap().steps[&step_id].target_pane_id,
        Some(second_pane_id)
    );

    model.skip_step(&mission_id, &step_id).unwrap();
    assert_eq!(
        model.mission(&mission_id).unwrap().steps[&step_id].status,
        MissionStepStatus::Skipped
    );
}

#[test]
fn blocked_suggestion_can_be_reassigned_to_available_pane() {
    let mut model = MissionModel::new();
    let mission_id = model.create_mission("Reassign suggestion", "Move blocked command");
    let stale_pane_id = model
        .add_pane(
            &mission_id,
            "ssh:stale",
            MissionPaneKind::SshTerminal,
            MissionPaneRole::Ssh,
            None,
        )
        .unwrap();
    let available_pane_id = model
        .add_pane(
            &mission_id,
            "ssh:available",
            MissionPaneKind::SshTerminal,
            MissionPaneRole::Ssh,
            None,
        )
        .unwrap();
    let suggestion_id = model
        .add_suggestion(
            &mission_id,
            stale_pane_id.clone(),
            None,
            "uptime",
            "Check host health",
            "Host health is visible",
        )
        .unwrap();
    model
        .observe_pane_signal(
            &mission_id,
            &stale_pane_id,
            MissionPaneSignal::ConnectionLost,
        )
        .unwrap();

    model
        .reassign_suggestion(&mission_id, &suggestion_id, available_pane_id.clone())
        .unwrap();

    let suggestion = &model.mission(&mission_id).unwrap().suggestions[&suggestion_id];
    assert_eq!(suggestion.target_pane_id, available_pane_id);
    assert_eq!(suggestion.status, MissionSuggestionStatus::PendingApproval);
}

#[test]
fn incident_capture_markdown_exports_local_summary_sections() {
    let mut model = MissionModel::new();
    let mission_id = model.create_mission("Incident markdown", "Export local summary");
    let pane_id = model
        .add_pane(
            &mission_id,
            "ssh:prod",
            MissionPaneKind::SshTerminal,
            MissionPaneRole::Ssh,
            Some("inspect production service".to_string()),
        )
        .unwrap();
    let step_id = model
        .add_step(&mission_id, "Inspect service", Some(pane_id.clone()))
        .unwrap();
    model
        .update_step_status(&mission_id, &step_id, MissionStepStatus::Blocked)
        .unwrap();
    model
        .add_suggestion(
            &mission_id,
            pane_id.clone(),
            Some(step_id),
            "systemctl status app",
            "Confirm service state",
            "Service state is visible",
        )
        .unwrap();
    model
        .record_pane_evidence(
            &mission_id,
            &pane_id,
            None,
            MissionEvidenceKind::OutputObserved {
                excerpt: Some("app.service failed".to_string()),
            },
        )
        .unwrap();

    let markdown = model
        .incident_capture_markdown(&mission_id, &BTreeSet::from([pane_id]))
        .unwrap();

    assert!(markdown.contains("# Incident Capture"));
    assert!(markdown.contains("Mission: Incident markdown"));
    assert!(markdown.contains("## SRE Summary"));
    assert!(markdown.contains("## Selected Panes"));
    assert!(markdown.contains("inspect production service"));
    assert!(markdown.contains("## Pending Or Blocked Suggestions"));
    assert!(markdown.contains("systemctl status app"));
    assert!(markdown.contains("## Evidence"));
    assert!(markdown.contains("app.service failed"));
    assert!(markdown.contains("## Activity"));
}

#[test]
fn incident_capture_bundle_exports_summary_and_manifest_files() {
    let mut model = MissionModel::new();
    let mission_id = model.create_mission("Prod: East / Triage", "Bundle incident evidence");
    let pane_id = model
        .add_pane(
            &mission_id,
            "ssh:prod-east",
            MissionPaneKind::SshTerminal,
            MissionPaneRole::Ssh,
            Some("inspect production service".to_string()),
        )
        .unwrap();
    model
        .attach_jump_route(&mission_id, &pane_id, "route:bastion-prod-east")
        .unwrap();
    model
        .record_pane_evidence(
            &mission_id,
            &pane_id,
            None,
            MissionEvidenceKind::OutputObserved {
                excerpt: Some("service degraded".to_string()),
            },
        )
        .unwrap();

    let bundle = model
        .incident_capture_bundle(&mission_id, &BTreeSet::from([pane_id]))
        .unwrap();

    assert_eq!(bundle.directory_name, "incident-prod-east-triage");
    assert_eq!(bundle.files.len(), 2);
    let summary = bundle
        .files
        .iter()
        .find(|file| file.relative_path == "summary.md")
        .unwrap();
    assert!(summary.contents.contains("Mission: Prod: East / Triage"));
    assert!(summary.contents.contains("service degraded"));
    let manifest = bundle
        .files
        .iter()
        .find(|file| file.relative_path == "manifest.json")
        .unwrap();
    let manifest_json: serde_json::Value = serde_json::from_str(&manifest.contents).unwrap();
    assert_eq!(manifest_json["mission_name"], "Prod: East / Triage");
    assert_eq!(manifest_json["selected_panes"].as_array().unwrap().len(), 1);
    assert_eq!(manifest_json["evidence_count"], 1);
}

#[test]
fn replay_items_filter_by_pane_step_and_search_query_without_mutating_state() {
    let mut model = MissionModel::new();
    let mission_id = model.create_mission("Replay", "Search command and output evidence");
    let tests_pane_id = model
        .add_pane(
            &mission_id,
            "terminal:tests",
            MissionPaneKind::Terminal,
            MissionPaneRole::Tests,
            None,
        )
        .unwrap();
    let logs_pane_id = model
        .add_pane(
            &mission_id,
            "terminal:logs",
            MissionPaneKind::Log,
            MissionPaneRole::Logs,
            None,
        )
        .unwrap();
    let test_step_id = model
        .add_step(
            &mission_id,
            "Run focused tests",
            Some(tests_pane_id.clone()),
        )
        .unwrap();
    let log_step_id = model
        .add_step(&mission_id, "Watch logs", Some(logs_pane_id.clone()))
        .unwrap();

    model
        .record_pane_evidence(
            &mission_id,
            &tests_pane_id,
            Some(test_step_id.clone()),
            MissionEvidenceKind::CommandStarted {
                command: Some("cargo test mission_control".to_string()),
            },
        )
        .unwrap();
    model
        .record_pane_evidence(
            &mission_id,
            &tests_pane_id,
            Some(test_step_id.clone()),
            MissionEvidenceKind::CommandFinished {
                success: true,
                exit_code: Some(0),
            },
        )
        .unwrap();
    model
        .record_pane_evidence(
            &mission_id,
            &logs_pane_id,
            Some(log_step_id.clone()),
            MissionEvidenceKind::OutputObserved {
                excerpt: Some("server ready on 127.0.0.1".to_string()),
            },
        )
        .unwrap();

    let base_time = "2026-06-08T12:00:00Z"
        .parse::<chrono::DateTime<Utc>>()
        .unwrap();
    let mut snapshot = model.persistence_snapshot();
    let mission = snapshot
        .missions
        .iter_mut()
        .find(|mission| mission.id == mission_id)
        .unwrap();
    mission.evidence[0].recorded_at = Some(base_time);
    mission.evidence[1].recorded_at = Some(base_time + ChronoDuration::minutes(10));
    mission.evidence[2].recorded_at = Some(base_time + ChronoDuration::minutes(20));
    let model = MissionModel::restore_from_snapshot(snapshot).unwrap();

    let search_results = model
        .replay_items(
            &mission_id,
            MissionReplayFilter {
                query: Some("server ready".to_string()),
                ..MissionReplayFilter::default()
            },
        )
        .unwrap();
    assert_eq!(search_results.len(), 1);
    assert_eq!(search_results[0].pane_id, logs_pane_id);

    let test_step_results = model
        .replay_items(
            &mission_id,
            MissionReplayFilter {
                step_id: Some(test_step_id),
                ..MissionReplayFilter::default()
            },
        )
        .unwrap();
    assert_eq!(test_step_results.len(), 2);
    assert_eq!(test_step_results[0].sequence, 1);
    assert_eq!(test_step_results[1].sequence, 2);
    assert!(test_step_results
        .iter()
        .all(|item| item.recorded_at.is_some()));

    let bounded_time_results = model
        .replay_items(
            &mission_id,
            MissionReplayFilter {
                recorded_after: Some(base_time + ChronoDuration::minutes(5)),
                recorded_before: Some(base_time + ChronoDuration::minutes(15)),
                ..MissionReplayFilter::default()
            },
        )
        .unwrap();
    assert_eq!(bounded_time_results.len(), 1);
    assert_eq!(bounded_time_results[0].sequence, 2);

    let after_time_results = model
        .replay_items(
            &mission_id,
            MissionReplayFilter {
                recorded_after: Some(base_time + ChronoDuration::minutes(10)),
                ..MissionReplayFilter::default()
            },
        )
        .unwrap();
    assert_eq!(
        after_time_results
            .iter()
            .map(|item| item.sequence)
            .collect::<Vec<_>>(),
        vec![2, 3]
    );

    let before_time_results = model
        .replay_items(
            &mission_id,
            MissionReplayFilter {
                recorded_before: Some(base_time + ChronoDuration::minutes(10)),
                ..MissionReplayFilter::default()
            },
        )
        .unwrap();
    assert_eq!(
        before_time_results
            .iter()
            .map(|item| item.sequence)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );

    let overview = model.mission_overview(&mission_id).unwrap();
    assert_eq!(overview.pending_approval_count, 0);
    assert_eq!(overview.failed_pane_count, 0);
}
