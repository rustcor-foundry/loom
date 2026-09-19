#![allow(dead_code)]

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
    sync::mpsc::SyncSender,
};

use base64::{engine::general_purpose, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    ChaCha20Poly1305, Key, Nonce,
};
use chrono::{DateTime, Utc};
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use thiserror::Error;
use uuid::Uuid;
use warp_ssh_manager::{RemoteHostMetrics, RemoteMetricSource};
use warpui::{Entity, SingletonEntity};

use crate::persistence::ModelEvent;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct MissionId(String);

impl MissionId {
    fn new() -> Self {
        Self(Uuid::new_v4().to_string())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub(crate) struct MissionPaneId(String);

impl MissionPaneId {
    fn new() -> Self {
        Self(Uuid::new_v4().to_string())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub(crate) struct MissionStepId(String);

impl MissionStepId {
    fn new() -> Self {
        Self(Uuid::new_v4().to_string())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct MissionSuggestionId(String);

impl MissionSuggestionId {
    fn new() -> Self {
        Self(Uuid::new_v4().to_string())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum MissionStatus {
    Draft,
    Active,
    WaitingForOperator,
    Blocked,
    Completed,
    Failed,
    Paused,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum MissionPaneKind {
    Terminal,
    SshTerminal,
    SftpBrowser,
    Code,
    Log,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum MissionPaneRole {
    Code,
    Tests,
    Server,
    Logs,
    Database,
    Ssh,
    Sftp,
    JumpHost,
    Scratch,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum MissionPaneStatus {
    Available,
    Busy,
    Failed,
    Unavailable,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum MissionStepStatus {
    Pending,
    Ready,
    Running,
    WaitingForApproval,
    Blocked,
    Completed,
    Failed,
    Skipped,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum MissionSuggestionStatus {
    PendingApproval,
    Approved,
    Rejected,
    Dismissed,
    Blocked,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum MissionActivityKind {
    MissionCreated,
    MissionCreatedFromTemplate,
    PaneAdded,
    PaneRemoved,
    PaneUnavailable,
    PaneSignalObserved,
    StepAdded,
    StepReassigned,
    StepRetried,
    StepSkipped,
    StepUpdated,
    EvidenceRecorded,
    SuggestionAdded,
    SuggestionEdited,
    SuggestionApproved,
    SuggestionRejected,
    SuggestionDismissed,
    SuggestionReassigned,
    IncidentMarkdownBuilt,
    IncidentPreviewed,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum MissionEvidenceKind {
    CommandStarted {
        command: Option<String>,
    },
    CommandFinished {
        success: bool,
        exit_code: Option<i32>,
    },
    OutputObserved {
        excerpt: Option<String>,
    },
    PaneDisconnected,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum MissionMetricSource {
    SshTarget,
    Unknown,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct MissionRemoteMetrics {
    pub source: MissionMetricSource,
    pub observed_at: DateTime<Utc>,
    pub cpu_load_1m: Option<String>,
    pub memory_used_kib: Option<u64>,
    pub memory_total_kib: Option<u64>,
    pub disk_used_kib: Option<u64>,
    pub disk_total_kib: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct MissionEvidenceItem {
    pub sequence: u64,
    #[serde(default)]
    pub recorded_at: Option<DateTime<Utc>>,
    pub pane_id: MissionPaneId,
    pub step_id: Option<MissionStepId>,
    pub kind: MissionEvidenceKind,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct MissionPaneRef {
    pub id: MissionPaneId,
    pub live_pane_id: String,
    pub kind: MissionPaneKind,
    pub role: MissionPaneRole,
    pub objective: Option<String>,
    pub status: MissionPaneStatus,
    pub jump_route_id: Option<String>,
    #[serde(default)]
    pub remote_metrics: Option<MissionRemoteMetrics>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct MissionStep {
    pub id: MissionStepId,
    pub title: String,
    pub target_pane_id: Option<MissionPaneId>,
    pub status: MissionStepStatus,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct MissionSuggestion {
    pub id: MissionSuggestionId,
    pub step_id: Option<MissionStepId>,
    pub target_pane_id: MissionPaneId,
    pub command: String,
    pub rationale: String,
    pub expected_effect: String,
    pub status: MissionSuggestionStatus,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct MissionActivityItem {
    pub kind: MissionActivityKind,
    pub message: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Mission {
    pub id: MissionId,
    pub name: String,
    pub goal: String,
    pub status: MissionStatus,
    pub panes: BTreeMap<MissionPaneId, MissionPaneRef>,
    pub steps: BTreeMap<MissionStepId, MissionStep>,
    pub suggestions: BTreeMap<MissionSuggestionId, MissionSuggestion>,
    pub evidence: Vec<MissionEvidenceItem>,
    pub activity: Vec<MissionActivityItem>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MissionOverview {
    pub mission_id: MissionId,
    pub name: String,
    pub goal: String,
    pub status: MissionStatus,
    pub pane_count: usize,
    pub busy_pane_count: usize,
    pub failed_pane_count: usize,
    pub unavailable_pane_count: usize,
    pub pending_approval_count: usize,
    pub blocked_step_count: usize,
    pub active_step_count: usize,
    pub jump_route_count: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MissionPaneHealthSummary {
    pub pane_id: MissionPaneId,
    pub live_pane_id: String,
    pub kind: MissionPaneKind,
    pub role: MissionPaneRole,
    pub status: MissionPaneStatus,
    pub objective: Option<String>,
    pub jump_route_id: Option<String>,
    pub pending_approval_count: usize,
    pub blocked_step_count: usize,
    pub remote_metrics: Option<MissionRemoteMetrics>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct MissionReplayFilter {
    pub pane_id: Option<MissionPaneId>,
    pub step_id: Option<MissionStepId>,
    pub query: Option<String>,
    pub recorded_after: Option<DateTime<Utc>>,
    pub recorded_before: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MissionReplayItem {
    pub sequence: u64,
    pub recorded_at: Option<DateTime<Utc>>,
    pub pane_id: MissionPaneId,
    pub step_id: Option<MissionStepId>,
    pub title: String,
    pub body: String,
    pub kind: MissionEvidenceKind,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MissionTemplate {
    pub key: &'static str,
    pub name: &'static str,
    pub goal: &'static str,
    pub steps: &'static [&'static str],
    pub roles: &'static [MissionPaneRole],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ApprovedMissionAction {
    pub target_live_pane_id: String,
    pub command: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[allow(dead_code)]
pub(crate) struct MissionCommandDispatchRequest {
    pub target_live_pane_id: String,
    pub command: String,
}

impl From<ApprovedMissionAction> for MissionCommandDispatchRequest {
    fn from(action: ApprovedMissionAction) -> Self {
        Self {
            target_live_pane_id: action.target_live_pane_id,
            command: action.command,
        }
    }
}

pub(crate) fn mission_terminal_live_pane_id(terminal_view_id: impl std::fmt::Display) -> String {
    prefixed_live_pane_id(MISSION_TERMINAL_TARGET_PREFIX, terminal_view_id)
}

pub(crate) fn mission_pane_live_pane_id(pane_id: impl std::fmt::Display) -> String {
    prefixed_live_pane_id(MISSION_PANE_TARGET_PREFIX, pane_id)
}

pub(crate) fn mission_live_pane_target_matches(
    target_live_pane_id: &str,
    pane_id: impl std::fmt::Display,
    terminal_view_id: impl std::fmt::Display,
) -> bool {
    let target = target_live_pane_id.trim();
    if target.is_empty() {
        return false;
    }

    let pane_id = pane_id.to_string();
    let terminal_view_id = terminal_view_id.to_string();

    target_matches_identifier(target, MISSION_PANE_TARGET_PREFIX, &pane_id)
        || target_matches_identifier(target, MISSION_TERMINAL_TARGET_PREFIX, &terminal_view_id)
}

fn prefixed_live_pane_id(prefix: &str, identifier: impl std::fmt::Display) -> String {
    format!("{prefix}:{identifier}")
}

fn target_matches_identifier(target: &str, prefix: &str, identifier: &str) -> bool {
    target == identifier || target == prefixed_live_pane_id(prefix, identifier)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct IncidentCapturePreview {
    pub mission_id: MissionId,
    pub mission_name: String,
    pub status: MissionStatus,
    pub selected_pane_count: usize,
    pub step_count: usize,
    pub pending_blocker_count: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct IncidentCaptureReview {
    pub mission_id: MissionId,
    pub mission_name: String,
    pub status: MissionStatus,
    pub selected_pane_count: usize,
    pub step_count: usize,
    pub evidence_count: usize,
    pub pending_blocker_count: usize,
    pub pending_or_blocked_suggestion_count: usize,
    pub sre_summary: MissionOverview,
    pub selected_panes: Vec<IncidentCapturePaneReview>,
    pub bundle_files: Vec<String>,
    pub redaction_notes: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct IncidentCapturePaneReview {
    pub pane_id: MissionPaneId,
    pub live_pane_id: String,
    pub kind: MissionPaneKind,
    pub role: MissionPaneRole,
    pub status: MissionPaneStatus,
    pub objective: Option<String>,
    pub jump_route_id: Option<String>,
    pub remote_metrics_summary: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct IncidentCaptureBundle {
    pub directory_name: String,
    pub files: Vec<IncidentCaptureBundleFile>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct IncidentCaptureBundleFile {
    pub relative_path: String,
    pub contents: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct EncryptedIncidentCaptureBundle {
    pub file_name: String,
    pub contents: Vec<u8>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct EncryptedIncidentCaptureEnvelope {
    version: u32,
    cipher: String,
    kdf: String,
    iterations: u32,
    salt: String,
    nonce: String,
    ciphertext: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct IncidentCaptureExport {
    pub directory: PathBuf,
    pub files: Vec<PathBuf>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct IncidentCaptureBundleManifest {
    mission_id: MissionId,
    mission_name: String,
    status: MissionStatus,
    selected_panes: Vec<MissionPaneRef>,
    step_count: usize,
    evidence_count: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct MissionModelSnapshot {
    pub version: u32,
    #[serde(default)]
    pub active_mission_id: Option<MissionId>,
    pub missions: Vec<Mission>,
}

#[derive(Debug, Error, Eq, PartialEq)]
pub(crate) enum MissionError {
    #[error("mission not found")]
    MissionNotFound,
    #[error("mission pane not found")]
    PaneNotFound,
    #[error("mission step not found")]
    StepNotFound,
    #[error("mission suggestion not found")]
    SuggestionNotFound,
    #[error("target pane is unavailable")]
    TargetPaneUnavailable,
    #[error("mission template not found")]
    TemplateNotFound,
    #[error("suggestion is not pending approval")]
    SuggestionNotPendingApproval,
    #[error("unsupported mission snapshot version: {0}")]
    UnsupportedSnapshotVersion(u32),
}

#[derive(Debug, Error)]
pub(crate) enum IncidentCaptureExportError {
    #[error("incident bundle path is unsafe: {0}")]
    UnsafePath(String),
    #[error("failed to create incident bundle directory `{path}`: {source}")]
    CreateDirectory {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("failed to write incident bundle file `{path}`: {source}")]
    WriteFile {
        path: PathBuf,
        source: std::io::Error,
    },
}

#[derive(Debug, Error, Eq, PartialEq)]
pub(crate) enum IncidentCaptureEncryptionError {
    #[error("incident bundle passphrase cannot be empty")]
    EmptyPassphrase,
    #[error("failed to serialize incident bundle")]
    Serialize,
    #[error("failed to parse encrypted incident bundle")]
    Parse,
    #[error("failed to encrypt incident bundle")]
    Encrypt,
    #[error("failed to decrypt incident bundle")]
    Decrypt,
    #[error("unsupported encrypted incident bundle version: {0}")]
    UnsupportedVersion(u32),
    #[error("unsupported encrypted incident bundle cipher: {0}")]
    UnsupportedCipher(String),
    #[error("unsupported encrypted incident bundle kdf: {0}")]
    UnsupportedKdf(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum MissionPaneSignal {
    CommandStarted,
    CommandFinished { success: bool },
    OutputObserved,
    ConnectionLost,
}

#[derive(Default)]
pub(crate) struct MissionModel {
    missions: BTreeMap<MissionId, Mission>,
    active_mission_id: Option<MissionId>,
    model_event_sender: Option<SyncSender<ModelEvent>>,
}

impl Entity for MissionModel {
    type Event = ();
}

impl SingletonEntity for MissionModel {}

impl MissionModel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn new_with_persistence_sender(model_event_sender: Option<SyncSender<ModelEvent>>) -> Self {
        Self {
            missions: BTreeMap::new(),
            active_mission_id: None,
            model_event_sender,
        }
    }

    pub fn set_persistence_sender(&mut self, model_event_sender: Option<SyncSender<ModelEvent>>) {
        self.model_event_sender = model_event_sender;
    }

    pub fn persistence_snapshot(&self) -> MissionModelSnapshot {
        MissionModelSnapshot {
            version: MISSION_MODEL_SNAPSHOT_VERSION,
            active_mission_id: self.active_mission_id.clone(),
            missions: self.missions.values().cloned().collect(),
        }
    }

    pub fn restore_from_snapshot(snapshot: MissionModelSnapshot) -> Result<Self, MissionError> {
        if snapshot.version != MISSION_MODEL_SNAPSHOT_VERSION {
            return Err(MissionError::UnsupportedSnapshotVersion(snapshot.version));
        }
        let requested_active_mission_id = snapshot.active_mission_id;
        let mut missions = BTreeMap::new();
        for mut mission in snapshot.missions {
            mark_restored_live_panes_unavailable(&mut mission);
            missions.insert(mission.id.clone(), mission);
        }
        let active_mission_id = requested_active_mission_id
            .filter(|mission_id| missions.contains_key(mission_id))
            .or_else(|| missions.keys().next().cloned());
        Ok(Self {
            missions,
            active_mission_id,
            model_event_sender: None,
        })
    }

    pub fn create_mission(
        &mut self,
        name: impl Into<String>,
        goal: impl Into<String>,
    ) -> MissionId {
        let id = MissionId::new();
        let name = name.into();
        let goal = goal.into();
        let mission = Mission {
            id: id.clone(),
            name,
            goal,
            status: MissionStatus::Draft,
            panes: BTreeMap::new(),
            steps: BTreeMap::new(),
            suggestions: BTreeMap::new(),
            evidence: Vec::new(),
            activity: vec![MissionActivityItem {
                kind: MissionActivityKind::MissionCreated,
                message: "Mission created".to_string(),
            }],
        };
        self.missions.insert(id.clone(), mission);
        self.active_mission_id = Some(id.clone());
        self.persist_snapshot();
        id
    }

    pub fn standard_templates() -> &'static [MissionTemplate] {
        &STANDARD_MISSION_TEMPLATES
    }

    pub fn create_mission_from_template(
        &mut self,
        template_key: &str,
    ) -> Result<MissionId, MissionError> {
        let template = Self::standard_templates()
            .iter()
            .find(|template| template.key == template_key)
            .ok_or(MissionError::TemplateNotFound)?;
        let mission_id = self.create_mission(template.name, template.goal);
        for step in template.steps {
            self.add_step(&mission_id, *step, None)?;
        }
        self.push_activity(
            &mission_id,
            MissionActivityKind::MissionCreatedFromTemplate,
            "Mission created from template",
        )?;
        Ok(mission_id)
    }

    pub fn mission(&self, mission_id: &MissionId) -> Option<&Mission> {
        self.missions.get(mission_id)
    }

    pub fn active_mission_id(&self) -> Option<&MissionId> {
        self.active_mission_id.as_ref()
    }

    pub fn set_active_mission(&mut self, mission_id: &MissionId) -> Result<(), MissionError> {
        if !self.missions.contains_key(mission_id) {
            return Err(MissionError::MissionNotFound);
        }
        self.active_mission_id = Some(mission_id.clone());
        self.persist_snapshot();
        Ok(())
    }

    pub fn mission_overviews(&self) -> Vec<MissionOverview> {
        self.missions
            .values()
            .map(MissionOverview::from_mission)
            .collect()
    }

    pub fn mission_overview(&self, mission_id: &MissionId) -> Option<MissionOverview> {
        self.missions
            .get(mission_id)
            .map(MissionOverview::from_mission)
    }

    pub fn pane_health_summaries(
        &self,
        mission_id: &MissionId,
    ) -> Result<Vec<MissionPaneHealthSummary>, MissionError> {
        let mission = self
            .missions
            .get(mission_id)
            .ok_or(MissionError::MissionNotFound)?;
        Ok(mission
            .panes
            .values()
            .map(|pane| MissionPaneHealthSummary::from_pane(mission, pane))
            .collect())
    }

    pub fn replay_items(
        &self,
        mission_id: &MissionId,
        filter: MissionReplayFilter,
    ) -> Result<Vec<MissionReplayItem>, MissionError> {
        let mission = self
            .missions
            .get(mission_id)
            .ok_or(MissionError::MissionNotFound)?;
        let query = filter.query.as_ref().map(|query| query.to_lowercase());
        Ok(mission
            .evidence
            .iter()
            .filter(|item| {
                filter
                    .pane_id
                    .as_ref()
                    .is_none_or(|pane_id| &item.pane_id == pane_id)
            })
            .filter(|item| {
                filter
                    .step_id
                    .as_ref()
                    .is_none_or(|step_id| item.step_id.as_ref() == Some(step_id))
            })
            .filter_map(|item| MissionReplayItem::from_evidence(mission, item))
            .filter(|item| {
                filter.recorded_after.as_ref().is_none_or(|after| {
                    item.recorded_at
                        .as_ref()
                        .is_some_and(|recorded_at| recorded_at >= after)
                })
            })
            .filter(|item| {
                filter.recorded_before.as_ref().is_none_or(|before| {
                    item.recorded_at
                        .as_ref()
                        .is_some_and(|recorded_at| recorded_at <= before)
                })
            })
            .filter(|item| {
                query.as_ref().is_none_or(|query| {
                    item.title.to_lowercase().contains(query)
                        || item.body.to_lowercase().contains(query)
                })
            })
            .collect())
    }

    pub fn add_pane(
        &mut self,
        mission_id: &MissionId,
        live_pane_id: impl Into<String>,
        kind: MissionPaneKind,
        role: MissionPaneRole,
        objective: Option<String>,
    ) -> Result<MissionPaneId, MissionError> {
        let pane_id = MissionPaneId::new();
        let pane = MissionPaneRef {
            id: pane_id.clone(),
            live_pane_id: live_pane_id.into(),
            kind,
            role,
            objective,
            status: MissionPaneStatus::Available,
            jump_route_id: None,
            remote_metrics: None,
        };
        let mission = self
            .missions
            .get_mut(mission_id)
            .ok_or(MissionError::MissionNotFound)?;
        mission.panes.insert(pane_id.clone(), pane);
        mission.activity.push(MissionActivityItem {
            kind: MissionActivityKind::PaneAdded,
            message: "Pane added to mission".to_string(),
        });
        self.persist_snapshot();
        Ok(pane_id)
    }

    pub fn add_pane_to_active_or_create(
        &mut self,
        live_pane_id: impl Into<String>,
        kind: MissionPaneKind,
        role: MissionPaneRole,
        objective: Option<String>,
    ) -> Result<(MissionId, MissionPaneId), MissionError> {
        let live_pane_id = live_pane_id.into();
        let mission_id = self
            .active_mission_id
            .clone()
            .filter(|mission_id| self.missions.contains_key(mission_id))
            .unwrap_or_else(|| {
                self.create_mission(
                    "Operator Mission",
                    "Coordinate focused Loom panes through Mission Control",
                )
            });
        if let Some(existing_pane_id) = self.missions.get(&mission_id).and_then(|mission| {
            mission
                .panes
                .iter()
                .find(|(_, pane)| pane.live_pane_id == live_pane_id)
                .map(|(pane_id, _)| pane_id.clone())
        }) {
            return Ok((mission_id, existing_pane_id));
        }
        let pane_id = self.add_pane(&mission_id, live_pane_id, kind, role, objective)?;
        Ok((mission_id, pane_id))
    }

    pub fn attach_jump_route(
        &mut self,
        mission_id: &MissionId,
        pane_id: &MissionPaneId,
        jump_route_id: impl Into<String>,
    ) -> Result<(), MissionError> {
        let pane = self.pane_mut(mission_id, pane_id)?;
        pane.jump_route_id = Some(jump_route_id.into());
        pane.role = MissionPaneRole::JumpHost;
        self.persist_snapshot();
        Ok(())
    }

    pub fn remove_pane(
        &mut self,
        mission_id: &MissionId,
        pane_id: &MissionPaneId,
    ) -> Result<(), MissionError> {
        let mission = self
            .missions
            .get_mut(mission_id)
            .ok_or(MissionError::MissionNotFound)?;
        mission
            .panes
            .remove(pane_id)
            .ok_or(MissionError::PaneNotFound)?;
        for suggestion in mission.suggestions.values_mut() {
            if &suggestion.target_pane_id == pane_id
                && suggestion.status == MissionSuggestionStatus::PendingApproval
            {
                suggestion.status = MissionSuggestionStatus::Blocked;
            }
        }
        mission.activity.push(MissionActivityItem {
            kind: MissionActivityKind::PaneRemoved,
            message: "Pane removed from mission".to_string(),
        });
        self.persist_snapshot();
        Ok(())
    }

    pub fn mark_pane_unavailable(
        &mut self,
        mission_id: &MissionId,
        pane_id: &MissionPaneId,
    ) -> Result<(), MissionError> {
        let mission = self
            .missions
            .get_mut(mission_id)
            .ok_or(MissionError::MissionNotFound)?;
        let pane = mission
            .panes
            .get_mut(pane_id)
            .ok_or(MissionError::PaneNotFound)?;
        pane.status = MissionPaneStatus::Unavailable;
        for step in mission.steps.values_mut() {
            if step.target_pane_id.as_ref() == Some(pane_id)
                && matches!(
                    step.status,
                    MissionStepStatus::Ready
                        | MissionStepStatus::Running
                        | MissionStepStatus::WaitingForApproval
                )
            {
                step.status = MissionStepStatus::Blocked;
            }
        }
        for suggestion in mission.suggestions.values_mut() {
            if &suggestion.target_pane_id == pane_id
                && suggestion.status == MissionSuggestionStatus::PendingApproval
            {
                suggestion.status = MissionSuggestionStatus::Blocked;
            }
        }
        mission.status = MissionStatus::Blocked;
        mission.activity.push(MissionActivityItem {
            kind: MissionActivityKind::PaneUnavailable,
            message: "Pane became unavailable".to_string(),
        });
        self.persist_snapshot();
        Ok(())
    }

    pub fn observe_pane_signal(
        &mut self,
        mission_id: &MissionId,
        pane_id: &MissionPaneId,
        signal: MissionPaneSignal,
    ) -> Result<(), MissionError> {
        let kind = match signal {
            MissionPaneSignal::CommandStarted => {
                MissionEvidenceKind::CommandStarted { command: None }
            }
            MissionPaneSignal::CommandFinished { success } => {
                MissionEvidenceKind::CommandFinished {
                    success,
                    exit_code: None,
                }
            }
            MissionPaneSignal::OutputObserved => {
                MissionEvidenceKind::OutputObserved { excerpt: None }
            }
            MissionPaneSignal::ConnectionLost => MissionEvidenceKind::PaneDisconnected,
        };
        self.record_pane_evidence(mission_id, pane_id, None, kind)
    }

    pub fn record_pane_evidence(
        &mut self,
        mission_id: &MissionId,
        pane_id: &MissionPaneId,
        step_id: Option<MissionStepId>,
        kind: MissionEvidenceKind,
    ) -> Result<(), MissionError> {
        let mission = self
            .missions
            .get_mut(mission_id)
            .ok_or(MissionError::MissionNotFound)?;
        if let Some(step_id) = &step_id {
            if !mission.steps.contains_key(step_id) {
                return Err(MissionError::StepNotFound);
            }
        }
        let pane = mission
            .panes
            .get_mut(pane_id)
            .ok_or(MissionError::PaneNotFound)?;
        match &kind {
            MissionEvidenceKind::CommandStarted { .. } => {
                pane.status = MissionPaneStatus::Busy;
                if mission.status == MissionStatus::Draft || mission.status == MissionStatus::Paused
                {
                    mission.status = MissionStatus::Active;
                }
            }
            MissionEvidenceKind::CommandFinished { success, .. } => {
                pane.status = if *success {
                    MissionPaneStatus::Available
                } else {
                    MissionPaneStatus::Failed
                };
                if !*success {
                    mission.status = MissionStatus::Blocked;
                }
            }
            MissionEvidenceKind::OutputObserved { excerpt } => {
                if pane.status == MissionPaneStatus::Unavailable {
                    pane.status = MissionPaneStatus::Available;
                }
                if let Some(metrics) = excerpt
                    .as_deref()
                    .and_then(warp_ssh_manager::parse_remote_metrics_probe_output)
                {
                    pane.remote_metrics = Some(MissionRemoteMetrics::from_remote_metrics(metrics));
                }
            }
            MissionEvidenceKind::PaneDisconnected => {
                pane.status = MissionPaneStatus::Unavailable;
                mission.status = MissionStatus::Blocked;
                for suggestion in mission.suggestions.values_mut() {
                    if &suggestion.target_pane_id == pane_id
                        && suggestion.status == MissionSuggestionStatus::PendingApproval
                    {
                        suggestion.status = MissionSuggestionStatus::Blocked;
                    }
                }
            }
        }
        let sequence = mission.evidence.len() as u64 + 1;
        mission.evidence.push(MissionEvidenceItem {
            sequence,
            recorded_at: Some(Utc::now()),
            pane_id: pane_id.clone(),
            step_id,
            kind,
        });
        mission.activity.push(MissionActivityItem {
            kind: MissionActivityKind::EvidenceRecorded,
            message: "Mission evidence recorded".to_string(),
        });
        mission.activity.push(MissionActivityItem {
            kind: MissionActivityKind::PaneSignalObserved,
            message: "Pane signal observed".to_string(),
        });
        self.persist_snapshot();
        Ok(())
    }

    pub fn add_step(
        &mut self,
        mission_id: &MissionId,
        title: impl Into<String>,
        target_pane_id: Option<MissionPaneId>,
    ) -> Result<MissionStepId, MissionError> {
        let mission = self
            .missions
            .get_mut(mission_id)
            .ok_or(MissionError::MissionNotFound)?;
        if let Some(target_pane_id) = &target_pane_id {
            if !mission.panes.contains_key(target_pane_id) {
                return Err(MissionError::PaneNotFound);
            }
        }
        let step_id = MissionStepId::new();
        mission.steps.insert(
            step_id.clone(),
            MissionStep {
                id: step_id.clone(),
                title: title.into(),
                target_pane_id,
                status: MissionStepStatus::Pending,
            },
        );
        mission.activity.push(MissionActivityItem {
            kind: MissionActivityKind::StepAdded,
            message: "Mission step added".to_string(),
        });
        self.persist_snapshot();
        Ok(step_id)
    }

    pub fn update_step_status(
        &mut self,
        mission_id: &MissionId,
        step_id: &MissionStepId,
        status: MissionStepStatus,
    ) -> Result<(), MissionError> {
        let mission = self
            .missions
            .get_mut(mission_id)
            .ok_or(MissionError::MissionNotFound)?;
        let step = mission
            .steps
            .get_mut(step_id)
            .ok_or(MissionError::StepNotFound)?;
        step.status = status;
        mission.activity.push(MissionActivityItem {
            kind: MissionActivityKind::StepUpdated,
            message: "Mission step updated".to_string(),
        });
        self.persist_snapshot();
        Ok(())
    }

    pub fn skip_step(
        &mut self,
        mission_id: &MissionId,
        step_id: &MissionStepId,
    ) -> Result<(), MissionError> {
        self.set_step_status_with_activity(
            mission_id,
            step_id,
            MissionStepStatus::Skipped,
            MissionActivityKind::StepSkipped,
            "Mission step skipped",
        )
    }

    pub fn retry_step(
        &mut self,
        mission_id: &MissionId,
        step_id: &MissionStepId,
    ) -> Result<(), MissionError> {
        self.set_step_status_with_activity(
            mission_id,
            step_id,
            MissionStepStatus::Ready,
            MissionActivityKind::StepRetried,
            "Mission step marked ready for retry",
        )
    }

    pub fn reassign_step(
        &mut self,
        mission_id: &MissionId,
        step_id: &MissionStepId,
        target_pane_id: MissionPaneId,
    ) -> Result<(), MissionError> {
        let mission = self
            .missions
            .get_mut(mission_id)
            .ok_or(MissionError::MissionNotFound)?;
        if !mission.panes.contains_key(&target_pane_id) {
            return Err(MissionError::PaneNotFound);
        }
        let step = mission
            .steps
            .get_mut(step_id)
            .ok_or(MissionError::StepNotFound)?;
        step.target_pane_id = Some(target_pane_id);
        if step.status == MissionStepStatus::Blocked {
            step.status = MissionStepStatus::Ready;
        }
        mission.activity.push(MissionActivityItem {
            kind: MissionActivityKind::StepReassigned,
            message: "Mission step reassigned".to_string(),
        });
        self.persist_snapshot();
        Ok(())
    }

    pub fn add_suggestion(
        &mut self,
        mission_id: &MissionId,
        target_pane_id: MissionPaneId,
        step_id: Option<MissionStepId>,
        command: impl Into<String>,
        rationale: impl Into<String>,
        expected_effect: impl Into<String>,
    ) -> Result<MissionSuggestionId, MissionError> {
        let mission = self
            .missions
            .get_mut(mission_id)
            .ok_or(MissionError::MissionNotFound)?;
        let target = mission
            .panes
            .get(&target_pane_id)
            .ok_or(MissionError::PaneNotFound)?;
        if target.status == MissionPaneStatus::Unavailable {
            return Err(MissionError::TargetPaneUnavailable);
        }
        if let Some(step_id) = &step_id {
            if !mission.steps.contains_key(step_id) {
                return Err(MissionError::StepNotFound);
            }
        }
        let suggestion_id = MissionSuggestionId::new();
        mission.suggestions.insert(
            suggestion_id.clone(),
            MissionSuggestion {
                id: suggestion_id.clone(),
                step_id,
                target_pane_id,
                command: command.into(),
                rationale: rationale.into(),
                expected_effect: expected_effect.into(),
                status: MissionSuggestionStatus::PendingApproval,
            },
        );
        mission.status = MissionStatus::WaitingForOperator;
        mission.activity.push(MissionActivityItem {
            kind: MissionActivityKind::SuggestionAdded,
            message: "Mission suggestion added".to_string(),
        });
        self.persist_snapshot();
        Ok(suggestion_id)
    }

    pub fn edit_suggestion_command(
        &mut self,
        mission_id: &MissionId,
        suggestion_id: &MissionSuggestionId,
        command: impl Into<String>,
    ) -> Result<(), MissionError> {
        let suggestion = self.suggestion_mut(mission_id, suggestion_id)?;
        if suggestion.status != MissionSuggestionStatus::PendingApproval {
            return Err(MissionError::SuggestionNotPendingApproval);
        }
        suggestion.command = command.into();
        self.push_activity(
            mission_id,
            MissionActivityKind::SuggestionEdited,
            "Mission suggestion edited",
        )
    }

    pub fn approve_suggestion(
        &mut self,
        mission_id: &MissionId,
        suggestion_id: &MissionSuggestionId,
    ) -> Result<ApprovedMissionAction, MissionError> {
        let mission = self
            .missions
            .get_mut(mission_id)
            .ok_or(MissionError::MissionNotFound)?;
        let suggestion = mission
            .suggestions
            .get_mut(suggestion_id)
            .ok_or(MissionError::SuggestionNotFound)?;
        if suggestion.status != MissionSuggestionStatus::PendingApproval {
            return Err(MissionError::SuggestionNotPendingApproval);
        }
        let pane = mission
            .panes
            .get(&suggestion.target_pane_id)
            .ok_or(MissionError::PaneNotFound)?;
        if pane.status == MissionPaneStatus::Unavailable {
            suggestion.status = MissionSuggestionStatus::Blocked;
            self.persist_snapshot();
            return Err(MissionError::TargetPaneUnavailable);
        }
        suggestion.status = MissionSuggestionStatus::Approved;
        mission.activity.push(MissionActivityItem {
            kind: MissionActivityKind::SuggestionApproved,
            message: "Mission suggestion approved".to_string(),
        });
        let action = ApprovedMissionAction {
            target_live_pane_id: pane.live_pane_id.clone(),
            command: suggestion.command.clone(),
        };
        self.persist_snapshot();
        Ok(action)
    }

    pub fn reject_suggestion(
        &mut self,
        mission_id: &MissionId,
        suggestion_id: &MissionSuggestionId,
    ) -> Result<(), MissionError> {
        self.set_suggestion_terminal_status(
            mission_id,
            suggestion_id,
            MissionSuggestionStatus::Rejected,
            MissionActivityKind::SuggestionRejected,
            "Mission suggestion rejected",
        )
    }

    pub fn dismiss_suggestion(
        &mut self,
        mission_id: &MissionId,
        suggestion_id: &MissionSuggestionId,
    ) -> Result<(), MissionError> {
        self.set_suggestion_terminal_status(
            mission_id,
            suggestion_id,
            MissionSuggestionStatus::Dismissed,
            MissionActivityKind::SuggestionDismissed,
            "Mission suggestion dismissed",
        )
    }

    pub fn reassign_suggestion(
        &mut self,
        mission_id: &MissionId,
        suggestion_id: &MissionSuggestionId,
        target_pane_id: MissionPaneId,
    ) -> Result<(), MissionError> {
        let mission = self
            .missions
            .get_mut(mission_id)
            .ok_or(MissionError::MissionNotFound)?;
        let pane = mission
            .panes
            .get(&target_pane_id)
            .ok_or(MissionError::PaneNotFound)?;
        if pane.status == MissionPaneStatus::Unavailable {
            return Err(MissionError::TargetPaneUnavailable);
        }
        let suggestion = mission
            .suggestions
            .get_mut(suggestion_id)
            .ok_or(MissionError::SuggestionNotFound)?;
        if !matches!(
            suggestion.status,
            MissionSuggestionStatus::PendingApproval | MissionSuggestionStatus::Blocked
        ) {
            return Err(MissionError::SuggestionNotPendingApproval);
        }
        suggestion.target_pane_id = target_pane_id;
        suggestion.status = MissionSuggestionStatus::PendingApproval;
        mission.activity.push(MissionActivityItem {
            kind: MissionActivityKind::SuggestionReassigned,
            message: "Mission suggestion reassigned".to_string(),
        });
        self.persist_snapshot();
        Ok(())
    }

    pub fn incident_capture_preview(
        &mut self,
        mission_id: &MissionId,
        selected_pane_ids: &BTreeSet<MissionPaneId>,
    ) -> Result<IncidentCapturePreview, MissionError> {
        let mission = self
            .missions
            .get(mission_id)
            .ok_or(MissionError::MissionNotFound)?;
        let selected_pane_count = selected_pane_ids
            .iter()
            .filter(|pane_id| mission.panes.contains_key(*pane_id))
            .count();
        let pending_blocker_count = mission
            .steps
            .values()
            .filter(|step| step.status == MissionStepStatus::Blocked)
            .count()
            + mission
                .suggestions
                .values()
                .filter(|suggestion| suggestion.status == MissionSuggestionStatus::Blocked)
                .count();
        let preview = IncidentCapturePreview {
            mission_id: mission.id.clone(),
            mission_name: mission.name.clone(),
            status: mission.status.clone(),
            selected_pane_count,
            step_count: mission.steps.len(),
            pending_blocker_count,
        };
        self.push_activity(
            mission_id,
            MissionActivityKind::IncidentPreviewed,
            "Incident capture preview generated",
        )?;
        Ok(preview)
    }

    pub fn incident_capture_review(
        &self,
        mission_id: &MissionId,
        selected_pane_ids: &BTreeSet<MissionPaneId>,
    ) -> Result<IncidentCaptureReview, MissionError> {
        let mission = self
            .missions
            .get(mission_id)
            .ok_or(MissionError::MissionNotFound)?;
        let selected_panes = selected_pane_ids
            .iter()
            .filter_map(|pane_id| mission.panes.get(pane_id))
            .map(IncidentCapturePaneReview::from_pane)
            .collect::<Vec<_>>();
        let selected_pane_count = selected_panes.len();
        let evidence_count = mission
            .evidence
            .iter()
            .filter(|item| selected_pane_ids.contains(&item.pane_id))
            .count();
        let pending_blocker_count = mission
            .steps
            .values()
            .filter(|step| step.status == MissionStepStatus::Blocked)
            .count()
            + mission
                .suggestions
                .values()
                .filter(|suggestion| suggestion.status == MissionSuggestionStatus::Blocked)
                .count();
        let pending_or_blocked_suggestion_count = mission
            .suggestions
            .values()
            .filter(|suggestion| {
                matches!(
                    suggestion.status,
                    MissionSuggestionStatus::PendingApproval | MissionSuggestionStatus::Blocked
                )
            })
            .count();

        Ok(IncidentCaptureReview {
            mission_id: mission.id.clone(),
            mission_name: mission.name.clone(),
            status: mission.status.clone(),
            selected_pane_count,
            step_count: mission.steps.len(),
            evidence_count,
            pending_blocker_count,
            pending_or_blocked_suggestion_count,
            sre_summary: MissionOverview::from_mission(mission),
            selected_panes,
            bundle_files: vec!["summary.md".to_string(), "manifest.json".to_string()],
            redaction_notes: vec![
                "Stored secret values are not included.".to_string(),
                "Review command output for environment-specific secrets before sharing."
                    .to_string(),
                "Incident bundles are local files until the operator shares them.".to_string(),
            ],
        })
    }

    pub fn incident_capture_markdown(
        &mut self,
        mission_id: &MissionId,
        selected_pane_ids: &BTreeSet<MissionPaneId>,
    ) -> Result<String, MissionError> {
        let mission = self
            .missions
            .get(mission_id)
            .ok_or(MissionError::MissionNotFound)?;
        let mut markdown = String::new();
        markdown.push_str("# Incident Capture\n\n");
        markdown.push_str(&format!("Mission: {}\n", mission.name));
        markdown.push_str(&format!("Goal: {}\n", mission.goal));
        markdown.push_str(&format!("Status: {:?}\n\n", mission.status));

        markdown.push_str("## SRE Summary\n\n");
        let overview = MissionOverview::from_mission(mission);
        markdown.push_str(&format!("- Panes: {}\n", overview.pane_count));
        markdown.push_str(&format!("- Busy panes: {}\n", overview.busy_pane_count));
        markdown.push_str(&format!("- Failed panes: {}\n", overview.failed_pane_count));
        markdown.push_str(&format!(
            "- Unavailable panes: {}\n",
            overview.unavailable_pane_count
        ));
        markdown.push_str(&format!(
            "- Pending approvals: {}\n",
            overview.pending_approval_count
        ));
        markdown.push_str(&format!(
            "- Blocked steps: {}\n\n",
            overview.blocked_step_count
        ));

        markdown.push_str("## Selected Panes\n\n");
        for pane_id in selected_pane_ids {
            if let Some(pane) = mission.panes.get(pane_id) {
                markdown.push_str(&format!(
                    "- {:?}: `{}` ({:?})",
                    pane.role, pane.live_pane_id, pane.status
                ));
                if let Some(objective) = &pane.objective {
                    markdown.push_str(&format!(" - {}", objective));
                }
                if let Some(route_id) = &pane.jump_route_id {
                    markdown.push_str(&format!(" - jump route `{}`", route_id));
                }
                if let Some(metrics) = &pane.remote_metrics {
                    markdown.push_str(&format!(
                        " - metrics {}",
                        mission_remote_metrics_summary(metrics)
                    ));
                }
                markdown.push('\n');
            }
        }
        markdown.push('\n');

        markdown.push_str("## Steps\n\n");
        for step in mission.steps.values() {
            let target = step
                .target_pane_id
                .as_ref()
                .map(|pane_id| pane_id.0.as_str())
                .unwrap_or("unassigned");
            markdown.push_str(&format!(
                "- [{:?}] {} (target: {})\n",
                step.status, step.title, target
            ));
        }
        markdown.push('\n');

        markdown.push_str("## Pending Or Blocked Suggestions\n\n");
        for suggestion in mission.suggestions.values().filter(|suggestion| {
            matches!(
                suggestion.status,
                MissionSuggestionStatus::PendingApproval | MissionSuggestionStatus::Blocked
            )
        }) {
            markdown.push_str(&format!(
                "- [{:?}] `{}` -> pane `{}`\n",
                suggestion.status, suggestion.command, suggestion.target_pane_id.0
            ));
            markdown.push_str(&format!("  Rationale: {}\n", suggestion.rationale));
            markdown.push_str(&format!(
                "  Expected effect: {}\n",
                suggestion.expected_effect
            ));
        }
        markdown.push('\n');

        markdown.push_str("## Evidence\n\n");
        for item in mission
            .evidence
            .iter()
            .filter(|item| selected_pane_ids.contains(&item.pane_id))
            .filter_map(|item| MissionReplayItem::from_evidence(mission, item))
        {
            markdown.push_str(&format!("- {}: {}\n", item.title, item.body));
        }
        markdown.push('\n');

        markdown.push_str("## Activity\n\n");
        for item in &mission.activity {
            markdown.push_str(&format!("- {:?}: {}\n", item.kind, item.message));
        }

        self.push_activity(
            mission_id,
            MissionActivityKind::IncidentMarkdownBuilt,
            "Incident capture markdown built",
        )?;
        Ok(markdown)
    }

    pub fn incident_capture_bundle(
        &mut self,
        mission_id: &MissionId,
        selected_pane_ids: &BTreeSet<MissionPaneId>,
    ) -> Result<IncidentCaptureBundle, MissionError> {
        let markdown = self.incident_capture_markdown(mission_id, selected_pane_ids)?;
        let mission = self
            .missions
            .get(mission_id)
            .ok_or(MissionError::MissionNotFound)?;
        let selected_panes = selected_pane_ids
            .iter()
            .filter_map(|pane_id| mission.panes.get(pane_id))
            .cloned()
            .collect::<Vec<_>>();
        let manifest = IncidentCaptureBundleManifest {
            mission_id: mission.id.clone(),
            mission_name: mission.name.clone(),
            status: mission.status.clone(),
            selected_panes,
            step_count: mission.steps.len(),
            evidence_count: mission.evidence.len(),
        };
        let manifest_json = serde_json::to_string_pretty(&manifest).unwrap_or_else(|e| {
            log::warn!("mission incident manifest serialization failed: {e}");
            "{}".to_string()
        });
        Ok(IncidentCaptureBundle {
            directory_name: format!("incident-{}", sanitize_bundle_name(&mission.name)),
            files: vec![
                IncidentCaptureBundleFile {
                    relative_path: "summary.md".to_string(),
                    contents: markdown,
                },
                IncidentCaptureBundleFile {
                    relative_path: "manifest.json".to_string(),
                    contents: manifest_json,
                },
            ],
        })
    }

    fn pane_mut(
        &mut self,
        mission_id: &MissionId,
        pane_id: &MissionPaneId,
    ) -> Result<&mut MissionPaneRef, MissionError> {
        self.missions
            .get_mut(mission_id)
            .ok_or(MissionError::MissionNotFound)?
            .panes
            .get_mut(pane_id)
            .ok_or(MissionError::PaneNotFound)
    }

    fn suggestion_mut(
        &mut self,
        mission_id: &MissionId,
        suggestion_id: &MissionSuggestionId,
    ) -> Result<&mut MissionSuggestion, MissionError> {
        self.missions
            .get_mut(mission_id)
            .ok_or(MissionError::MissionNotFound)?
            .suggestions
            .get_mut(suggestion_id)
            .ok_or(MissionError::SuggestionNotFound)
    }

    fn set_suggestion_terminal_status(
        &mut self,
        mission_id: &MissionId,
        suggestion_id: &MissionSuggestionId,
        status: MissionSuggestionStatus,
        activity_kind: MissionActivityKind,
        activity_message: &'static str,
    ) -> Result<(), MissionError> {
        let suggestion = self.suggestion_mut(mission_id, suggestion_id)?;
        if suggestion.status != MissionSuggestionStatus::PendingApproval {
            return Err(MissionError::SuggestionNotPendingApproval);
        }
        suggestion.status = status;
        self.push_activity(mission_id, activity_kind, activity_message)
    }

    fn set_step_status_with_activity(
        &mut self,
        mission_id: &MissionId,
        step_id: &MissionStepId,
        status: MissionStepStatus,
        activity_kind: MissionActivityKind,
        activity_message: &'static str,
    ) -> Result<(), MissionError> {
        let mission = self
            .missions
            .get_mut(mission_id)
            .ok_or(MissionError::MissionNotFound)?;
        let step = mission
            .steps
            .get_mut(step_id)
            .ok_or(MissionError::StepNotFound)?;
        step.status = status;
        mission.activity.push(MissionActivityItem {
            kind: activity_kind,
            message: activity_message.to_string(),
        });
        self.persist_snapshot();
        Ok(())
    }

    fn push_activity(
        &mut self,
        mission_id: &MissionId,
        kind: MissionActivityKind,
        message: &'static str,
    ) -> Result<(), MissionError> {
        self.missions
            .get_mut(mission_id)
            .ok_or(MissionError::MissionNotFound)?
            .activity
            .push(MissionActivityItem {
                kind,
                message: message.to_string(),
            });
        self.persist_snapshot();
        Ok(())
    }

    fn persist_snapshot(&self) {
        let Some(sender) = &self.model_event_sender else {
            return;
        };
        if let Err(err) = sender.send(ModelEvent::SaveMissionControlSnapshot(
            self.persistence_snapshot(),
        )) {
            log::warn!("failed to enqueue Mission Control snapshot save: {err}");
        }
    }
}

pub(crate) fn write_incident_capture_bundle(
    bundle: &IncidentCaptureBundle,
    export_root: impl AsRef<Path>,
) -> Result<IncidentCaptureExport, IncidentCaptureExportError> {
    let directory_name = safe_bundle_directory_name(&bundle.directory_name)?;
    let directory = export_root.as_ref().join(directory_name);
    fs::create_dir_all(&directory).map_err(|source| {
        IncidentCaptureExportError::CreateDirectory {
            path: directory.clone(),
            source,
        }
    })?;

    let mut written_files = Vec::with_capacity(bundle.files.len());
    for file in &bundle.files {
        let relative_path = safe_bundle_relative_path(&file.relative_path)?;
        let destination = directory.join(relative_path);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|source| {
                IncidentCaptureExportError::CreateDirectory {
                    path: parent.to_path_buf(),
                    source,
                }
            })?;
        }
        fs::write(&destination, &file.contents).map_err(|source| {
            IncidentCaptureExportError::WriteFile {
                path: destination.clone(),
                source,
            }
        })?;
        written_files.push(destination);
    }

    Ok(IncidentCaptureExport {
        directory,
        files: written_files,
    })
}

pub(crate) fn encrypt_incident_capture_bundle(
    bundle: &IncidentCaptureBundle,
    passphrase: &str,
) -> Result<EncryptedIncidentCaptureBundle, IncidentCaptureEncryptionError> {
    if passphrase.is_empty() {
        return Err(IncidentCaptureEncryptionError::EmptyPassphrase);
    }

    let plaintext =
        serde_json::to_vec(bundle).map_err(|_| IncidentCaptureEncryptionError::Serialize)?;
    let mut salt = [0u8; INCIDENT_BUNDLE_SALT_LEN];
    let mut nonce = [0u8; INCIDENT_BUNDLE_NONCE_LEN];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut nonce);
    encrypt_incident_capture_bundle_with_params(bundle, passphrase, &plaintext, salt, nonce)
}

pub(crate) fn decrypt_incident_capture_bundle(
    encrypted: &EncryptedIncidentCaptureBundle,
    passphrase: &str,
) -> Result<IncidentCaptureBundle, IncidentCaptureEncryptionError> {
    if passphrase.is_empty() {
        return Err(IncidentCaptureEncryptionError::EmptyPassphrase);
    }

    let envelope: EncryptedIncidentCaptureEnvelope = serde_json::from_slice(&encrypted.contents)
        .map_err(|_| IncidentCaptureEncryptionError::Parse)?;
    if envelope.version != INCIDENT_BUNDLE_ENCRYPTION_VERSION {
        return Err(IncidentCaptureEncryptionError::UnsupportedVersion(
            envelope.version,
        ));
    }
    if envelope.cipher != INCIDENT_BUNDLE_CIPHER {
        return Err(IncidentCaptureEncryptionError::UnsupportedCipher(
            envelope.cipher,
        ));
    }
    if envelope.kdf != INCIDENT_BUNDLE_KDF {
        return Err(IncidentCaptureEncryptionError::UnsupportedKdf(envelope.kdf));
    }

    let salt = general_purpose::STANDARD
        .decode(envelope.salt)
        .map_err(|_| IncidentCaptureEncryptionError::Parse)?;
    let nonce = general_purpose::STANDARD
        .decode(envelope.nonce)
        .map_err(|_| IncidentCaptureEncryptionError::Parse)?;
    let ciphertext = general_purpose::STANDARD
        .decode(envelope.ciphertext)
        .map_err(|_| IncidentCaptureEncryptionError::Parse)?;
    if salt.len() != INCIDENT_BUNDLE_SALT_LEN || nonce.len() != INCIDENT_BUNDLE_NONCE_LEN {
        return Err(IncidentCaptureEncryptionError::Parse);
    }
    let mut key = [0u8; INCIDENT_BUNDLE_KEY_LEN];
    pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), &salt, envelope.iterations, &mut key);
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&key));
    let plaintext = cipher
        .decrypt(
            Nonce::from_slice(&nonce),
            chacha20poly1305::aead::Payload {
                msg: &ciphertext,
                aad: INCIDENT_BUNDLE_AAD,
            },
        )
        .map_err(|_| IncidentCaptureEncryptionError::Decrypt)?;
    serde_json::from_slice(&plaintext).map_err(|_| IncidentCaptureEncryptionError::Parse)
}

pub(crate) fn write_encrypted_incident_capture_bundle(
    encrypted: &EncryptedIncidentCaptureBundle,
    export_root: impl AsRef<Path>,
) -> Result<IncidentCaptureExport, IncidentCaptureExportError> {
    let file_name = safe_bundle_directory_name(&encrypted.file_name)?;
    let export_root = export_root.as_ref();
    fs::create_dir_all(export_root).map_err(|source| {
        IncidentCaptureExportError::CreateDirectory {
            path: export_root.to_path_buf(),
            source,
        }
    })?;
    let destination = export_root.join(file_name);
    fs::write(&destination, &encrypted.contents).map_err(|source| {
        IncidentCaptureExportError::WriteFile {
            path: destination.clone(),
            source,
        }
    })?;
    Ok(IncidentCaptureExport {
        directory: export_root.to_path_buf(),
        files: vec![destination],
    })
}

fn encrypt_incident_capture_bundle_with_params(
    bundle: &IncidentCaptureBundle,
    passphrase: &str,
    plaintext: &[u8],
    salt: [u8; INCIDENT_BUNDLE_SALT_LEN],
    nonce: [u8; INCIDENT_BUNDLE_NONCE_LEN],
) -> Result<EncryptedIncidentCaptureBundle, IncidentCaptureEncryptionError> {
    let mut key = [0u8; INCIDENT_BUNDLE_KEY_LEN];
    pbkdf2_hmac::<Sha256>(
        passphrase.as_bytes(),
        &salt,
        INCIDENT_BUNDLE_KDF_ITERATIONS,
        &mut key,
    );
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&key));
    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            chacha20poly1305::aead::Payload {
                msg: plaintext,
                aad: INCIDENT_BUNDLE_AAD,
            },
        )
        .map_err(|_| IncidentCaptureEncryptionError::Encrypt)?;
    let envelope = EncryptedIncidentCaptureEnvelope {
        version: INCIDENT_BUNDLE_ENCRYPTION_VERSION,
        cipher: INCIDENT_BUNDLE_CIPHER.to_string(),
        kdf: INCIDENT_BUNDLE_KDF.to_string(),
        iterations: INCIDENT_BUNDLE_KDF_ITERATIONS,
        salt: general_purpose::STANDARD.encode(salt),
        nonce: general_purpose::STANDARD.encode(nonce),
        ciphertext: general_purpose::STANDARD.encode(ciphertext),
    };
    let contents = serde_json::to_vec_pretty(&envelope)
        .map_err(|_| IncidentCaptureEncryptionError::Serialize)?;
    Ok(EncryptedIncidentCaptureBundle {
        file_name: format!("{}.loom-incident.enc", bundle.directory_name),
        contents,
    })
}

const MISSION_MODEL_SNAPSHOT_VERSION: u32 = 1;
const MISSION_PANE_TARGET_PREFIX: &str = "pane";
const MISSION_TERMINAL_TARGET_PREFIX: &str = "terminal";
const INCIDENT_BUNDLE_ENCRYPTION_VERSION: u32 = 1;
const INCIDENT_BUNDLE_CIPHER: &str = "ChaCha20-Poly1305";
const INCIDENT_BUNDLE_KDF: &str = "PBKDF2-HMAC-SHA256";
const INCIDENT_BUNDLE_KDF_ITERATIONS: u32 = 100_000;
const INCIDENT_BUNDLE_KEY_LEN: usize = 32;
const INCIDENT_BUNDLE_SALT_LEN: usize = 16;
const INCIDENT_BUNDLE_NONCE_LEN: usize = 12;
const INCIDENT_BUNDLE_AAD: &[u8] = b"loom.incident.bundle.v1";

fn mark_restored_live_panes_unavailable(mission: &mut Mission) {
    if mission.panes.is_empty() {
        return;
    }

    for pane in mission.panes.values_mut() {
        pane.status = MissionPaneStatus::Unavailable;
    }

    let restored_pane_ids = mission.panes.keys().cloned().collect::<BTreeSet<_>>();
    for step in mission.steps.values_mut() {
        if step
            .target_pane_id
            .as_ref()
            .is_some_and(|pane_id| restored_pane_ids.contains(pane_id))
            && matches!(
                step.status,
                MissionStepStatus::Ready
                    | MissionStepStatus::Running
                    | MissionStepStatus::WaitingForApproval
            )
        {
            step.status = MissionStepStatus::Blocked;
        }
    }
    for suggestion in mission.suggestions.values_mut() {
        if restored_pane_ids.contains(&suggestion.target_pane_id)
            && suggestion.status == MissionSuggestionStatus::PendingApproval
        {
            suggestion.status = MissionSuggestionStatus::Blocked;
        }
    }
    if matches!(
        mission.status,
        MissionStatus::Active | MissionStatus::WaitingForOperator | MissionStatus::Paused
    ) {
        mission.status = MissionStatus::Blocked;
    }
    mission.activity.push(MissionActivityItem {
        kind: MissionActivityKind::PaneUnavailable,
        message: "Mission restored with unavailable live panes".to_string(),
    });
}

fn safe_bundle_directory_name(name: &str) -> Result<&Path, IncidentCaptureExportError> {
    let path = safe_bundle_relative_path(name)?;
    let mut components = path.components();
    let Some(Component::Normal(_)) = components.next() else {
        return Err(IncidentCaptureExportError::UnsafePath(name.to_string()));
    };
    if components.next().is_some() {
        return Err(IncidentCaptureExportError::UnsafePath(name.to_string()));
    }
    Ok(path)
}

fn safe_bundle_relative_path(path: &str) -> Result<&Path, IncidentCaptureExportError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(IncidentCaptureExportError::UnsafePath(path.to_string()));
    }

    let path = Path::new(trimmed);
    if path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(IncidentCaptureExportError::UnsafePath(trimmed.to_string()));
    }
    Ok(path)
}

fn sanitize_bundle_name(name: &str) -> String {
    let mut out = String::new();
    let mut previous_dash = false;
    for ch in name.chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            previous_dash = false;
        } else if !previous_dash {
            out.push('-');
            previous_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "mission".to_string()
    } else {
        trimmed.to_string()
    }
}

const IMPLEMENT_AND_VERIFY_STEPS: &[&str] = &[
    "Inspect the change scope",
    "Run focused implementation",
    "Run tests",
    "Watch logs or server output",
    "Capture final verification",
];

const INCIDENT_RESPONSE_STEPS: &[&str] = &[
    "Establish current service state",
    "Collect logs and recent command output",
    "Identify the blocker",
    "Apply an approved mitigation",
    "Capture incident summary",
];

const REMOTE_MAINTENANCE_STEPS: &[&str] = &[
    "Connect through the required jump route",
    "Open the target SSH session",
    "Open SFTP for file verification",
    "Run maintenance command",
    "Verify final state",
];

const IMPLEMENT_AND_VERIFY_ROLES: &[MissionPaneRole] = &[
    MissionPaneRole::Code,
    MissionPaneRole::Tests,
    MissionPaneRole::Server,
    MissionPaneRole::Logs,
];

const INCIDENT_RESPONSE_ROLES: &[MissionPaneRole] = &[
    MissionPaneRole::Ssh,
    MissionPaneRole::Logs,
    MissionPaneRole::Database,
    MissionPaneRole::Scratch,
];

const REMOTE_MAINTENANCE_ROLES: &[MissionPaneRole] = &[
    MissionPaneRole::Ssh,
    MissionPaneRole::Sftp,
    MissionPaneRole::JumpHost,
];

const STANDARD_MISSION_TEMPLATES: [MissionTemplate; 3] = [
    MissionTemplate {
        key: "implement-and-verify",
        name: "Implement and verify",
        goal: "Coordinate code, tests, server output, and logs through one verification mission.",
        steps: IMPLEMENT_AND_VERIFY_STEPS,
        roles: IMPLEMENT_AND_VERIFY_ROLES,
    },
    MissionTemplate {
        key: "incident-response",
        name: "Incident response",
        goal: "Collect evidence, identify blockers, approve mitigations, and capture an incident summary.",
        steps: INCIDENT_RESPONSE_STEPS,
        roles: INCIDENT_RESPONSE_ROLES,
    },
    MissionTemplate {
        key: "remote-maintenance",
        name: "Remote maintenance",
        goal: "Coordinate SSH, SFTP, jump-host context, and verification for remote maintenance.",
        steps: REMOTE_MAINTENANCE_STEPS,
        roles: REMOTE_MAINTENANCE_ROLES,
    },
];

impl MissionOverview {
    fn from_mission(mission: &Mission) -> Self {
        Self {
            mission_id: mission.id.clone(),
            name: mission.name.clone(),
            goal: mission.goal.clone(),
            status: mission.status.clone(),
            pane_count: mission.panes.len(),
            busy_pane_count: mission
                .panes
                .values()
                .filter(|pane| pane.status == MissionPaneStatus::Busy)
                .count(),
            failed_pane_count: mission
                .panes
                .values()
                .filter(|pane| pane.status == MissionPaneStatus::Failed)
                .count(),
            unavailable_pane_count: mission
                .panes
                .values()
                .filter(|pane| pane.status == MissionPaneStatus::Unavailable)
                .count(),
            pending_approval_count: mission
                .suggestions
                .values()
                .filter(|suggestion| suggestion.status == MissionSuggestionStatus::PendingApproval)
                .count(),
            blocked_step_count: mission
                .steps
                .values()
                .filter(|step| step.status == MissionStepStatus::Blocked)
                .count(),
            active_step_count: mission
                .steps
                .values()
                .filter(|step| {
                    matches!(
                        step.status,
                        MissionStepStatus::Ready
                            | MissionStepStatus::Running
                            | MissionStepStatus::WaitingForApproval
                    )
                })
                .count(),
            jump_route_count: mission
                .panes
                .values()
                .filter(|pane| pane.jump_route_id.is_some())
                .count(),
        }
    }
}

impl MissionRemoteMetrics {
    fn from_remote_metrics(metrics: RemoteHostMetrics) -> Self {
        Self {
            source: MissionMetricSource::from(metrics.source),
            observed_at: Utc::now(),
            cpu_load_1m: metrics.cpu_load_1m,
            memory_used_kib: metrics.memory_used_kib,
            memory_total_kib: metrics.memory_total_kib,
            disk_used_kib: metrics.disk_used_kib,
            disk_total_kib: metrics.disk_total_kib,
        }
    }
}

impl IncidentCapturePaneReview {
    fn from_pane(pane: &MissionPaneRef) -> Self {
        Self {
            pane_id: pane.id.clone(),
            live_pane_id: pane.live_pane_id.clone(),
            kind: pane.kind.clone(),
            role: pane.role.clone(),
            status: pane.status.clone(),
            objective: pane.objective.clone(),
            jump_route_id: pane.jump_route_id.clone(),
            remote_metrics_summary: pane
                .remote_metrics
                .as_ref()
                .map(mission_remote_metrics_summary),
        }
    }
}

impl From<RemoteMetricSource> for MissionMetricSource {
    fn from(source: RemoteMetricSource) -> Self {
        match source {
            RemoteMetricSource::SshTarget => MissionMetricSource::SshTarget,
            RemoteMetricSource::Unknown => MissionMetricSource::Unknown,
        }
    }
}

fn mission_remote_metrics_summary(metrics: &MissionRemoteMetrics) -> String {
    format!(
        "{} cpu={} memory={} disk={}",
        mission_metric_source_label(&metrics.source),
        metrics.cpu_load_1m.as_deref().unwrap_or("unknown"),
        mission_metric_ratio_label(metrics.memory_used_kib, metrics.memory_total_kib),
        mission_metric_ratio_label(metrics.disk_used_kib, metrics.disk_total_kib)
    )
}

fn mission_metric_source_label(source: &MissionMetricSource) -> &'static str {
    match source {
        MissionMetricSource::SshTarget => "SSH target",
        MissionMetricSource::Unknown => "unknown source",
    }
}

fn mission_metric_ratio_label(used_kib: Option<u64>, total_kib: Option<u64>) -> String {
    match (used_kib, total_kib) {
        (Some(used), Some(total)) => format!("{} / {} KiB", used, total),
        (Some(used), None) => format!("{used} KiB"),
        (None, Some(total)) => format!("unknown / {total} KiB"),
        (None, None) => "unknown".to_string(),
    }
}

impl MissionPaneHealthSummary {
    fn from_pane(mission: &Mission, pane: &MissionPaneRef) -> Self {
        Self {
            pane_id: pane.id.clone(),
            live_pane_id: pane.live_pane_id.clone(),
            kind: pane.kind.clone(),
            role: pane.role.clone(),
            status: pane.status.clone(),
            objective: pane.objective.clone(),
            jump_route_id: pane.jump_route_id.clone(),
            remote_metrics: pane.remote_metrics.clone(),
            pending_approval_count: mission
                .suggestions
                .values()
                .filter(|suggestion| {
                    suggestion.target_pane_id == pane.id
                        && suggestion.status == MissionSuggestionStatus::PendingApproval
                })
                .count(),
            blocked_step_count: mission
                .steps
                .values()
                .filter(|step| {
                    step.target_pane_id.as_ref() == Some(&pane.id)
                        && step.status == MissionStepStatus::Blocked
                })
                .count(),
        }
    }
}

impl MissionReplayItem {
    fn from_evidence(mission: &Mission, item: &MissionEvidenceItem) -> Option<Self> {
        let pane = mission.panes.get(&item.pane_id)?;
        let step_label = item
            .step_id
            .as_ref()
            .and_then(|step_id| mission.steps.get(step_id))
            .map(|step| step.title.as_str())
            .unwrap_or("unassigned");
        let pane_label = format!("{:?} `{}`", pane.role, pane.live_pane_id);
        let (title, body) = match &item.kind {
            MissionEvidenceKind::CommandStarted { command } => (
                format!("{} command started", pane_label),
                format!(
                    "Step: {}; command: {}",
                    step_label,
                    command.as_deref().unwrap_or("unknown")
                ),
            ),
            MissionEvidenceKind::CommandFinished { success, exit_code } => (
                format!("{} command finished", pane_label),
                format!(
                    "Step: {}; success: {}; exit code: {}",
                    step_label,
                    success,
                    exit_code
                        .map(|code| code.to_string())
                        .unwrap_or_else(|| "unknown".to_string())
                ),
            ),
            MissionEvidenceKind::OutputObserved { excerpt } => (
                format!("{} output observed", pane_label),
                format!(
                    "Step: {}; output: {}",
                    step_label,
                    excerpt.as_deref().unwrap_or("no excerpt")
                ),
            ),
            MissionEvidenceKind::PaneDisconnected => (
                format!("{} disconnected", pane_label),
                format!("Step: {}; pane disconnected", step_label),
            ),
        };
        Some(Self {
            sequence: item.sequence,
            recorded_at: item.recorded_at,
            pane_id: item.pane_id.clone(),
            step_id: item.step_id.clone(),
            title,
            body,
            kind: item.kind.clone(),
        })
    }
}
