# Operator Mission Control Technical Spec

## Context

Operator Mission Control combines five user-visible capabilities from `PRODUCT.md`: Mission workflows, Flight Recorder replay, Incident Capture, SRE gutter/status, and Visual Jump Hosts.

The current Loom tree already has several pieces to build on:

- `app/src/ai/active_agent_views_model.rs:64` tracks active/focused agent conversations by terminal view and can inspire Mission pane scoping, but Mission state should not be tied only to agent-view conversations.
- `app/src/persistence/mod.rs:203` defines `BlockCompleted`, and `app/src/persistence/mod.rs:235` defines the SQLite writer `ModelEvent` stream that already saves terminal blocks, commands, workspace state, AI queries, and cloud-object-like local records.
- `app/src/persistence/sqlite.rs:533` handles `ModelEvent::SaveBlock`, while `app/src/persistence/sqlite.rs:621` and `app/src/persistence/sqlite.rs:624` persist command start/finish metadata. These are the natural source for Flight Recorder and Mission step evidence.
- `app/src/terminal/recorder.rs:19` implements per-session PTY recording and `app/src/terminal/recorder.rs:42` exposes an inactive PTY receiver. This can feed capture/replay without requiring a new terminal backend.
- `app/src/workspace/view.rs:5703` routes left-panel events to workspace actions, and `app/src/workspace/view.rs:5776` opens saved SSH servers into terminals with secret/startup/root-password injectors. Mission actions should route through this workspace layer instead of bypassing terminal ownership.
- `app/src/workspace/view.rs:19717` already handles `WorkspaceAction::OpenSshTerminal`; Mission-approved command execution should similarly use existing workspace/terminal dispatch paths.
- `app/src/workspace/view/left_panel.rs:230` constructs the SSH Manager panel and forwards SSH/SFTP events. A Mission panel can follow this pattern or reuse the existing AI/right-panel lane depending on UX fit.
- `app/src/ssh_manager/panel.rs:64` defines SSH Manager actions and `app/src/ssh_manager/panel.rs:113` defines events for editing, connecting, and opening SFTP. Jump route UI should extend this surface rather than create a separate host database.
- `crates/warp_ssh_manager/src/types.rs` owns saved SSH node/server data, and `crates/warp_ssh_manager/src/repository.rs:49` through `crates/warp_ssh_manager/src/repository.rs:187` owns create/update/move/touch behavior. Visual Jump Hosts should add route data here or in a sibling crate/module that references saved server node IDs.
- `app/src/persistence/sqlite.rs:1077` treats SSH editor and SFTP browser panes as transient. Mission state should persist independently of those transient panes and mark missing live panes unavailable after restart.

The current worktree also has dirty, unrelated changes under `C:\Software Projects\Loom`; implementation should continue from clean `main` or a clean worktree.

## Proposed changes

### Feature flag and rollout

1. Add a feature flag, tentatively `FeatureFlag::OperatorMissionControl`, and keep all UI entry points behind it until the first vertical slice is usable.
2. Split implementation into phases so useful pieces land without waiting for the whole system:
   - Phase 1: Mission model + manual pane roles/objectives + read-only Mission surface.
   - Phase 2: approval-gated suggestions using existing local/BYOK AI routing.
   - Phase 3: Flight Recorder search/replay for Mission panes.
   - Phase 4: Incident Capture export.
   - Phase 5: Visual Jump Host routes in SSH Manager and Mission linking.
   - Phase 6: SRE gutter polish and optional metrics expansion.

Current implementation status: the initial gated code slices add
`operator_mission_control`, an app-registered Mission state model with
approval-returned actions, pane observer signals, Mission/pane overview
summaries, standard templates, retry/skip/reassign transitions, incident
preview state, local incident-capture markdown generation, structured Mission
evidence, read-only replay filtering/search, local incident-capture bundle
payload generation, and a versioned Mission snapshot contract whose restart
restore marks previously live panes unavailable without dropping the Mission.
The SQLite writer now has a feature-gated single-row Mission snapshot table,
save event, load helper, startup restore path, model mutation save triggering,
Mission snapshot batch coalescing in the SQLite writer, and a feature-gated
workspace dispatch hook that resolves approved Mission commands to live terminal
panes before using the existing terminal command path. Mission live-pane target
helpers now define canonical `terminal:<id>` and `pane:<id>` identifiers. The
Mission model persists the active Mission, and workspace command-palette actions
can create an Operator Mission from the focused terminal or add the focused
terminal pane to the active Mission, creating an explicit Mission first when the
user invokes add-focused-pane without an active Mission. A gated left-panel
Mission Control surface now lists Mission summaries, highlights the active
Mission, lets the operator switch the active Mission from the list, exposes
create/add-focused-pane/copy-incident icon controls, and can be opened from the
command palette with Show Mission Control. A command-palette Capture Mission
Incident action copies the active Mission's all-pane incident markdown to the
clipboard through the same workspace/model path. The panel shows active Mission
pane inventory, compact SRE pane-health summaries with pending approval and
blocked-step counts, approval-gated SSH-target metrics probes that populate
source-labeled CPU, memory, and disk snapshots from observed probe output, step
status, a read-only replay timeline with search plus pane/step scoping and UTC
recorded timestamps over Mission evidence, activity previews, and pending
approval suggestions with inline command editing plus approve, reject, and
dismiss controls; approval routes back through the workspace dispatch hook
before any command reaches a live terminal pane.
Incident capture bundle payloads can now be written to a local export directory
with path-traversal checks around bundle-relative files. The same slices add SSH
jump-route domain types, validation, preview paths, proxy-jump hop extraction,
SQLite persistence, repository CRUD, SSH config `ProxyJump` candidate extraction,
and an explicit repository helper for saving confirmed `ProxyJump` candidates as
jump routes when all hop aliases resolve to saved SSH hosts. SSH Manager
candidate rows now carry compact jump-route previews for imported `ProxyJump`
paths, expose an explicit route-save icon after the candidate host has been
imported, render saved jump routes as a route group using resolved node names,
hop-by-hop roles, notes, and generated command previews, and connect saved
routes through the existing terminal open path with OpenSSH `ProxyJump` command
generation before execution. Saved route rows also expose a Mission affordance
that opens the route terminal and links the resulting live terminal pane to the
active Mission as a jump-host pane with the saved route id attached.
Saved route rows now include inline delete confirmation, quick rename, and a
deeper inline route editor for manual route creation and hop/notes editing.

### Mission state model

3. Add a new app module, likely `app/src/mission_control/`, with:
   - `Mission`, `MissionStatus`
   - `MissionPaneRef`, `MissionPaneRole`, `MissionPaneStatus`
   - `MissionStep`, `MissionStepStatus`
   - `MissionSuggestion`, `MissionSuggestionStatus`
   - `MissionActivityItem`
   - `MissionModel` as the owner of in-memory mission state
4. Use `EntityId` or `PaneId` for live pane references, but persist a stable serializable key separately. Live-pane IDs alone are not enough after restart.
5. Keep Mission state app-owned, not cloud-object-owned. Persistence should be local-first and account-free.
6. Add persistence migrations for mission tables only after Phase 1 has settled.
   The current first pass stores the versioned Mission snapshot as one local
   SQLite row; normalized mission tables remain a later optimization if query
   needs justify them:
   - `mission_definitions`
   - `mission_panes`
   - `mission_steps`
   - `mission_suggestions`
   - `mission_activity`
7. Use `ModelEvent::SaveMissionControlSnapshot` for Mission persistence writes
   from Mission UI/actions. Prefer the main writer for Mission state because
   Mission data relates directly to existing block/command persistence.

### Mission surface

8. Add a Mission Control view in one of two places:
   - Preferred v1: a right-side/AI rail mode so it sits near existing AI workflows.
   - Acceptable fallback: a left-panel tool view if the right rail is too tightly coupled to existing AI state.
9. The view should use existing dense tool patterns: compact header, list rows, status pills, icon buttons, and no marketing-style hero/card layout.
10. Add command palette entries:
    - Create Mission
    - Add focused pane to Mission
    - Show Mission Control
    - Capture Incident
    - Open Flight Recorder for Mission
11. Add workspace actions for Mission operations rather than dispatching directly from subviews into terminal internals.

### Pane observation and evidence

12. Mission pane observation should start with existing terminal and workspace signals:
    - command start/finish metadata from persistence
    - block completion events
    - pane close/focus changes
    - SSH/SFTP connection states where exposed
    - PTY recording availability
13. Add a small `MissionObserver` that maps raw app events into Mission activity and pane health summaries. It should not execute commands.
14. Command output summarization should be optional and AI-backed. When AI is disabled, Mission still shows raw status and manual steps.

### Approval-gated suggestions

15. Add `MissionSuggestion` as structured state. A suggestion must contain target pane, command/action, rationale, and step ID.
16. Approval routes through existing terminal input paths. Do not add a new PTY write path for Mission commands.
17. Rejection/dismissal changes only suggestion state and activity.
18. Editing a suggestion creates a user-edited command value and marks the activity item as edited-before-approval.
19. Local/BYOK AI routing should reuse the existing agent API/provider selection rather than creating a new provider setting.

### Flight Recorder

20. Start with a read-only Mission timeline over existing saved blocks and command metadata. Do not require PTY byte recordings for v1 replay.
21. Add a `MissionReplayView` that can filter by Mission, pane, command, step, time window, and search query.
22. If per-session PTY recordings are available from `PtyRecorder`, link them as raw artifacts but keep replay UI based on structured blocks first.
23. Avoid mutating live panes during replay; replay opens in a separate Mission/History pane or modal.

### Incident Capture

24. Add a capture builder that gathers:
    - Mission metadata and status
    - selected Mission steps and activity
    - recent command blocks per selected pane
    - SRE/pane health summary
    - SSH/SFTP context such as server names, route names, remote path, and connection state
    - optional AI-generated summary
25. Export v1 as markdown copied to clipboard and/or a local folder bundle. Defer encrypted bundles.
26. Redaction v1 should use conservative existing secret-redaction helpers where available and avoid including keychain/vault secret values entirely.

### SRE gutter/status

27. Start with pane health and explicit, user-approved host metrics probes:
    - idle/running/failed/stale
    - last output age
    - SSH/SFTP connected/disconnected/error
    - pending approvals
    - capture/recording available
28. Remote metrics use a generated SSH-target shell probe with a parseable
    `__loom_metrics_v1` marker. The Mission model only updates metrics from
    observed probe output and labels the source explicitly as `SSH target` or
    `unknown source`.
29. Keep rendering cheap: Mission status should update on event/tick boundaries, not on every terminal frame.

### Visual Jump Hosts

30. Extend `warp_ssh_manager` with route objects:
    - `SshJumpRoute { id, name, hops: Vec<SshJumpHop>, final_server_id, notes }`
    - `SshJumpHop { server_id, role }`
31. Add migrations and repository methods for create/update/delete/list route data.
32. Extend SSH config import to detect `ProxyJump` route candidates when possible. Candidates remain suggestions until the user explicitly saves a route.
33. Add SSH Manager UI affordances:
    - New Jump Route
    - Save route from ProxyJump candidate
    - Visual route row/tree section
    - Connect route
    - Open route in Mission
34. Route connection should use OpenSSH-compatible command generation where possible. The generated command should be previewable before execution.
35. Mission pane linking should treat a route as context plus one or more live terminal/SFTP panes, not as a live pane by itself.

## End-to-end flow

```mermaid
sequenceDiagram
    participant User
    participant MissionUI
    participant MissionModel
    participant Workspace
    participant Terminal
    participant Persistence
    participant AI

    User->>MissionUI: Create mission from selected panes
    MissionUI->>MissionModel: Store roles, objective, steps
    Terminal->>Persistence: Save commands/blocks
    Persistence-->>MissionModel: Observation inputs
    MissionModel->>AI: Optional scoped Mission context
    AI-->>MissionModel: Targeted suggestion
    MissionUI-->>User: Shows exact command and target pane
    User->>MissionUI: Approve
    MissionUI->>Workspace: Dispatch approved command to target pane
    Workspace->>Terminal: Existing terminal input path
    Terminal->>Persistence: Result evidence
    MissionModel-->>MissionUI: Step/activity update
```

## Testing and validation

1. Product invariants 1-16: unit-test Mission model transitions, pane add/remove, step state transitions, suggestion approval states, retry/reassign/skip behavior, and unavailable pane handling.
2. Product invariants 8-12 and 37-39: add UI/view tests for Mission empty states, pane cards, suggestion cards, keyboard focus, and approval controls.
3. Product invariants 13-15: add tests that command success/failure evidence updates Mission state but suggestions alone do not mark completion.
4. Product invariants 20-22: add replay tests against saved block/command fixtures. Verify replay is read-only.
5. Product invariants 23-25: add Incident Capture builder tests for included sections, missing data, AI unavailable, and local markdown export.
6. Product invariants 17-19: add SRE status tests for stale output, running command, failed command, disconnected SSH/SFTP, and unknown metric source labels.
7. Product invariants 26-32: add `warp_ssh_manager` unit tests for jump route CRUD, route ordering, deleted/missing server references, ProxyJump candidate parsing, and generated command preview.
8. Product invariants 33-35: add tests proving Mission works with local AI disabled and uses existing AI routing when enabled.
9. Run validation in phases:
   - `cargo test -p warp_ssh_manager`
   - `cargo test -p warp mission_control --lib -- --test-threads=1`
   - `cargo test -p warp sftp_manager --lib -- --test-threads=1`
   - `cargo check -p warp --message-format short`

## Risks and mitigations

- Risk: Mission Control becomes a generic project-management board. Mitigation: every Mission object must stay tied to live panes, command evidence, or incident capture.
- Risk: AI suggestions feel like hidden automation. Mitigation: suggestions are structured, target one pane, and require explicit approval.
- Risk: replay duplicates existing block history poorly. Mitigation: start read-only over existing persisted blocks and command metadata before adding raw PTY replay.
- Risk: visual jump routes conflict with OpenSSH config semantics. Mitigation: save explicit route objects and keep imported ProxyJump data as user-confirmed candidates.
- Risk: UI becomes noisy. Mitigation: start with compact status and activity, no full dashboard unless the user opens details.

## Follow-ups

### Phase 1: Route and Incident Capture hardening

- Route create/edit/delete UI with explicit confirmation for destructive
  changes. The Phase 1 slices add inline saved-route delete confirmation,
  quick rename, and an inline route editor for manual route creation plus
  hop/notes editing in the SSH Manager route group, with focused helper tests
  for route trimming, hop role assignment, and invalid hop sets.
- Replay time-window scrubber over the existing read-only replay timeline. The
  first Phase 1 slice adds inclusive replay time bounds and compact latest
  5m/30m/2h window cycling in the Mission panel.
- Mission Control UI/view tests for empty states, SRE rows, approval controls,
  replay filters, and route-to-Mission actions. The Phase 1 closeout adds
  focused Mission panel helper coverage for replay windows, filter cycling,
  SRE/status labels, approval-state labels, metrics, and timestamps, plus
  Workspace action coverage for Mission Control actions.
- Incident Capture review UI before export, including selected panes, steps,
  replay evidence, SRE metrics, SSH/SFTP context, and redaction notes. The
  first Phase 1 slice adds a read-only Mission panel review for all attached
  panes without mutating Mission activity.
- Encrypted incident bundles after the review/export contract is stable. The
  first Phase 1 slice adds a local passphrase-encrypted `.loom-incident.enc`
  envelope using PBKDF2-HMAC-SHA256 and ChaCha20-Poly1305 over the existing
  incident bundle payload, plus a Mission panel passphrase field that copies the
  encrypted envelope to the clipboard for local saving or sharing.

### Phase 2: Advanced operator automation

- Multi-host broadcast input with explicit approval.
- Vault integration and configurable policy gates for Mission credentials and
  risky commands.
- Collaboration/live follower mode.
