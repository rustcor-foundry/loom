use super::*;
use chrono::{Duration as ChronoDuration, Utc};

fn mission_with_recorded_evidence(times: &[DateTime<Utc>]) -> Mission {
    let mut model = MissionModel::new();
    let mission_id = model.create_mission("Prod repair", "Restore prod service");
    let pane_id = model
        .add_pane(
            &mission_id,
            "ssh:prod",
            MissionPaneKind::SshTerminal,
            MissionPaneRole::Ssh,
            Some("repair service".to_string()),
        )
        .unwrap();
    for _ in times {
        model
            .record_pane_evidence(
                &mission_id,
                &pane_id,
                None,
                MissionEvidenceKind::OutputObserved {
                    excerpt: Some("service output".to_string()),
                },
            )
            .unwrap();
    }
    let mut mission = model.mission(&mission_id).unwrap().clone();
    for (item, recorded_at) in mission.evidence.iter_mut().zip(times.iter()) {
        item.recorded_at = Some(*recorded_at);
    }
    mission
}

#[test]
fn replay_time_window_cycles_and_bounds_against_latest_evidence() {
    let base_time = "2026-06-08T12:00:00Z".parse::<DateTime<Utc>>().unwrap();
    let mission = mission_with_recorded_evidence(&[
        base_time,
        base_time + ChronoDuration::minutes(10),
        base_time + ChronoDuration::minutes(20),
    ]);

    assert_eq!(
        ReplayTimeWindow::All.next(),
        ReplayTimeWindow::Latest5Minutes
    );
    assert_eq!(
        ReplayTimeWindow::Latest5Minutes.next(),
        ReplayTimeWindow::Latest30Minutes
    );
    assert_eq!(
        ReplayTimeWindow::Latest30Minutes.next(),
        ReplayTimeWindow::Latest2Hours
    );
    assert_eq!(ReplayTimeWindow::Latest2Hours.next(), ReplayTimeWindow::All);

    assert_eq!(ReplayTimeWindow::All.bounds(&mission), (None, None));
    assert_eq!(
        ReplayTimeWindow::Latest5Minutes.bounds(&mission),
        (
            Some(base_time + ChronoDuration::minutes(15)),
            Some(base_time + ChronoDuration::minutes(20)),
        )
    );
    assert_eq!(
        ReplayTimeWindow::Latest5Minutes.label(&mission),
        "latest 5m"
    );
}

#[test]
fn replay_time_window_label_falls_back_without_recorded_evidence() {
    let mission = mission_with_recorded_evidence(&[]);

    assert_eq!(
        ReplayTimeWindow::Latest5Minutes.bounds(&mission),
        (None, None)
    );
    assert_eq!(ReplayTimeWindow::Latest5Minutes.label(&mission), "all");
}

#[test]
fn replay_filter_helper_cycles_all_values() {
    assert_eq!(next_replay_filter::<u8>(&None, &[]), None);
    assert_eq!(next_replay_filter(&None, &[1, 2, 3]), Some(1));
    assert_eq!(next_replay_filter(&Some(1), &[1, 2, 3]), Some(2));
    assert_eq!(next_replay_filter(&Some(3), &[1, 2, 3]), None);
    assert_eq!(next_replay_filter(&Some(9), &[1, 2, 3]), Some(1));
}

#[test]
fn panel_label_helpers_cover_statuses_and_approval_states() {
    assert_eq!(status_label(&MissionStatus::WaitingForOperator), "Waiting");
    assert_eq!(
        pane_kind_label(&MissionPaneKind::SftpBrowser),
        "SFTP browser"
    );
    assert_eq!(pane_role_label(&MissionPaneRole::JumpHost), "Jump host");
    assert_eq!(
        pane_status_label(&MissionPaneStatus::Unavailable),
        "Unavailable"
    );
    assert_eq!(
        step_status_label(&MissionStepStatus::WaitingForApproval),
        "Waiting for approval"
    );
    assert_eq!(
        activity_kind_label(&MissionActivityKind::SuggestionApproved),
        "Suggestion approved"
    );
    assert_eq!(
        evidence_kind_label(&MissionEvidenceKind::CommandFinished {
            success: false,
            exit_code: Some(1),
        }),
        "Command failed"
    );
}

#[test]
fn metrics_and_timestamp_labels_are_stable() {
    let recorded_at = "2026-06-08T12:34:56Z".parse::<DateTime<Utc>>().unwrap();
    let mission = mission_with_recorded_evidence(&[recorded_at]);
    let item = MissionReplayItem {
        sequence: 7,
        recorded_at: Some(recorded_at),
        pane_id: mission.evidence[0].pane_id.clone(),
        step_id: None,
        title: "Output observed".to_string(),
        body: "service ready".to_string(),
        kind: MissionEvidenceKind::OutputObserved {
            excerpt: Some("service ready".to_string()),
        },
    };

    assert_eq!(metric_ratio_label(Some(2048), Some(4096)), "2 MiB / 4 MiB");
    assert_eq!(metric_ratio_label(Some(2048), None), "2 MiB");
    assert_eq!(metric_ratio_label(None, Some(4096)), "unknown / 4 MiB");
    assert_eq!(metric_ratio_label(None, None), "unknown");
    assert_eq!(
        replay_timestamp_label(&item),
        "Recorded 2026-06-08 12:34:56 UTC"
    );
    assert_eq!(
        replay_timestamp_label(&MissionReplayItem {
            recorded_at: None,
            ..item
        }),
        "Recorded time unavailable"
    );
}
