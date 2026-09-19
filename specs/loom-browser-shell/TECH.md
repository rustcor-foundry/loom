# Loom Browser Shell Technical Spec

## Context

`PRODUCT.md` defines Loom Browser Shell as an incremental, feature-gated redesign of the app chrome around the existing terminal workspace. The intent is to express Loom's local-first model in the UI without rewriting terminal rendering or disturbing stable workflows.

Relevant existing pieces:

- `app/src/workspace/view.rs` owns the main workspace, action routing, pane interactions, and left-panel event handling.
- `app/src/workspace/view/left_panel.rs` already hosts toolbelt entries for Project Explorer, Global Search, Warp Drive, SSH Manager, conversation history, and feature-gated Mission Control.
- `app/src/app_state.rs` persists tab state, left-panel state, vertical-tabs state, and panel widths.
- `app/src/workspace/view/vertical_tabs.rs`, `app/src/workspace/header_toolbar_item.rs`, and `app/src/workspace/header_toolbar_editor.rs` are the closest existing tab/chrome surfaces.
- `app/src/pane_group/pane/view/header/` owns pane header UI that must continue to work inside any shell redesign.
- `app/src/settings_view/ai_page.rs` owns Local AI, BYOK, provider discovery, and subscription CLI setup controls.
- `app/src/ssh_manager/panel.rs`, `app/src/sftp_manager/`, and `app/src/mission_control/` are core local-first panels that should be reused.
- `docs/features/local-ai.md`, `docs/features/cli-backends.md`, `docs/features/ssh-sftp.md`, and `docs/features/account-free-ai.md` document current user-facing behavior.
- Zenith review identified useful structural inspiration: compact top menu/toolbar, session tabs with status dots, an operator command/status dock, and semantic UI constants. Loom should reuse the information architecture idea, not copy Zenith's theme or implementation.

## Rollout

1. Add a compile/runtime feature flag named `LoomBrowserShell`.
2. Keep the flag out of default builds until an initial vertical slice is ready for daily use.
3. Each UI slice must preserve the flag-disabled path exactly.
4. Prefer small slices that can be QA'd with screenshots and manual workflows before broader visual changes.

## Proposed Architecture

### Shell module

Add a new workspace-level module only when the first visual slice starts, likely:

- `app/src/workspace/view/browser_shell.rs`

The scaffold now exists at `app/src/workspace/view/browser_shell.rs`. It should
stay small and model-oriented until a visible slice is ready. Over time it may
expose small composable views rather than a parallel workspace implementation:

- `BrowserShellChrome`
- `BrowserShellActivityRail`
- `BrowserShellStatusBar`
- `BrowserShellDock`
- `LoomResource`
- `LoomResourceRoute`

The workspace view should remain the owner of pane groups, focus, commands, and panel state. Browser-shell views should emit workspace actions or local shell actions that route through existing workspace code.

### Resource model

Introduce a lightweight resource descriptor before adding address-bar behavior:

```rust
pub enum LoomResourceKind {
    Local,
    Repo,
    Ssh,
    Sftp,
    Model,
    Mission,
    Settings,
    Loom,
}

pub struct LoomResource {
    pub kind: LoomResourceKind,
    pub display: String,
    pub redacted_uri: String,
}
```

Keep the first version display-only unless there is a direct existing navigation path. Parsing free-form user input can come later after supported routes are explicit.

The initial scaffold includes safe resource strings and redaction helpers for
credentials and sensitive query parameters. Browser chrome must use redacted
strings, not raw settings values, local registry paths, or provider secrets.

### Activity rail

Start from the existing `LeftPanelToolbeltTab` and `LeftPanelDisplayedTab` model rather than creating a second navigation store.

Expected first-step mapping:

- Terminal/Workspace: close or focus the side panel and return to the pane group.
- Repo/Files: Project Explorer or Global Search, depending on current app support.
- SSH/SFTP: SSH Manager and SFTP entry points.
- AI Providers: AI settings/provider readiness surface.
- Missions: `OperatorMissionControl` when that feature is enabled.
- Conversations/History: existing conversation list.
- Settings: existing settings view.

If a destination is not available because its feature is disabled, hide it or show a disabled state with a clear tooltip.

### Top chrome

Use existing tab/workspace structures first:

- Preserve existing tab creation, close, drag, split, and focus behavior.
- Add status affordances only after status data is available.
- Do not migrate all tab rendering in the first slice.

Resource/address chrome should begin as a read-only location display plus actions for copy, refresh, and command palette. Editable navigation can follow once resource routes are backed by explicit actions.

### Bottom dock

The bottom dock should be a workspace-owned panel with persisted open/closed state and height only after the first visible dock slice is proven. Avoid adding persistence until the UI and data model settle.

Candidate data sources:

- Provider setup and model discovery progress from AI settings/provider discovery.
- Background job/progress events from existing refresh/setup actions.
- Mission activity from `MissionModel`.
- SSH/SFTP transfer or connection diagnostics where exposed.
- Network/log diagnostics only if already collected locally.

### Status bar

Status items should be compact, non-blocking, and derived from existing settings/models. Initial items can include:

- Current AI route/provider/model.
- Local AI readiness.
- BYOK readiness.
- Subscription CLI readiness.
- Active repo when known.
- Active Mission approval state when `OperatorMissionControl` is enabled.

Avoid polling from view code. Status items should subscribe to existing models or state already updated by setup/refresh actions.

### Provider feedback

The recent BYOK and subscription-provider work exposed a common UX issue: clicks can run background setup or validation without enough visible progress. Browser Shell should introduce a reusable feedback pattern:

- Each long-running setup/refresh action has `idle`, `running`, `succeeded`, `warned`, or `failed` state.
- Buttons show a spinner/progress affordance while running.
- Results appear near the initiating control and can also surface in the bottom dock.
- The same status should feed model-picker readiness where practical.

Prefer adapting existing settings-page state before adding a global job system.

## Implementation Phases

### Phase 0: Foundation

- Add `loom_browser_shell` to `app/Cargo.toml`.
- Add `FeatureFlag::LoomBrowserShell` in `crates/warp_features`.
- Enable it from `app/src/lib.rs` only when the compile feature is set.
- Add this product and technical spec.
- Add a changelog entry.
- Add `app/src/workspace/view/browser_shell.rs` with safe resource/status
  primitives and redaction tests.

See `IMPLEMENTATION_PLAN.md` for milestone sequencing and QA exit criteria.

### Phase 1: Feedback and Status Slice

- Add a small reusable in-progress/success/failure affordance for refresh/setup actions in AI settings.
- Feed provider readiness into a compact status surface behind `LoomBrowserShell`.
- Verify Local AI, Ollama Cloud BYOK, OpenRouter BYOK, Codex CLI, Claude Code, and Gemini CLI states.

Current implementation status: AI settings now has a shared operation-feedback
state for Local model refresh, BYOK model refresh, subscription CLI setup, and
subscription CLI validation. This settings-only feedback improvement is allowed
to ship outside the `LoomBrowserShell` chrome flag because it improves existing
setup flows without changing workspace navigation. It renders inline feedback
near the relevant controls and keeps existing toasts for CLI setup/validation.
The first compact status slice now exists behind `LoomBrowserShell` in AI
settings, rendering Active route, Local, BYOK, CLI, and Cloud readiness from
`BrowserShellStatusItem` primitives. It is intentionally colocated with
provider settings until workspace chrome layout begins.

### Phase 2: Activity Rail Polish

- Refine left-panel/toolbelt presentation behind the flag using existing entries.
- Add clear status badges for setup-needed, running, blocked, and waiting-for-approval where data exists.
- Ensure Mission Control and SSH/SFTP remain reachable without new routes.

Current implementation status: the existing left-panel toolbelt has a first
`LoomBrowserShell`-gated status-badge pass. It preserves the current icons,
tooltips, actions, panel routing, and default-build rendering. SSH Manager gets
a ready cue, conversations get a cue when the local conversations/tasks model
has items, and Mission Control derives ready/running/warning/error cues from the
active `MissionModel` overview when `operator_mission_control` is compiled.
The rail subscribes to those existing models and does not add polling or a
parallel navigation store.

### Phase 3: Read-Only Resource Chrome

- Add read-only resource/location display for the active workspace or selected side-panel destination.
- Add safe redaction helpers and tests.
- Add refresh/copy/command-palette affordances when supported.

Current implementation status: the first resource-chrome slice adds a
`LoomBrowserShell`-gated read-only location pill to the existing workspace tab
bar. It derives active repo/root context from `WorkingDirectoriesModel` for the
active pane group, falls back to a generic workspace resource, displays only the
resource basename, and copies a synthetic redacted URI through the existing
`WorkspaceAction::CopyTextToClipboard` path. Resource helper tests cover
basename-only path display and URI-segment sanitization.

### Phase 4: Bottom Dock

- Add a feature-gated bottom dock with one or two high-value panels first, likely Providers and Diagnostics.
- Persist dock state only after its behavior stabilizes.
- Keep terminal focus unchanged when opening/closing the dock unless the user explicitly focuses it.

Current implementation status: the first bottom-dock slice adds a
`LoomBrowserShell`-gated dock to the existing workspace column, below the panel
row, so it takes layout space instead of overlaying terminal input. The dock
defaults collapsed, uses a non-persisted `Workspace` field plus
`WorkspaceAction::ToggleBrowserShellBottomDock`, and is explicitly excluded from
app-state save triggers. It summarizes active provider/model, Local AI, BYOK,
network diagnostics, and active Mission health from existing models without
starting setup/refresh work from the dock.

### Phase 5: Full Browser Shell Navigation

- Add editable route navigation only after resource handlers are explicit and tested.
- Add back/forward semantics per resource family.
- Expand dock and status integrations.

Current implementation status: the first navigation slice adds
`LoomResourceRoute` parsing for Loom-owned synthetic routes and a gated
`WorkspaceAction::OpenBrowserShellRoute`. The workspace handler validates the
route, then dispatches only to existing surfaces: active workspace focus, AI
settings subpages, SSH Manager, network diagnostics, and active Mission Control
when available. The resource chrome pill uses left-click to open and right-click
to copy the redacted URI; expanded bottom-dock cards use the same route handler.
Unsupported routes fail closed with a toast. The second navigation slice adds
non-persisted session route history capped at 32 entries, stores only redacted
synthetic route strings, and exposes disabled-aware back/forward controls beside
the resource chrome. The third navigation/layout slice makes Browser Shell
builds include Mission Control, moves Mission access to the right side of the
top chrome, routes `mission://active` and the Mission Control command to a
dedicated non-persisted right-side panel, replaces the tiny bottom-dock toggle
with a full-header click target, and prefers horizontal top tabs while
preserving the stored vertical-tabs setting. The fourth navigation/layout slice
repurposes the duplicate top-left Tools control as a Browser Shell SRE Console
toggle. The console opens as a non-persisted right-side panel, is mutually
exclusive with the Mission panel, and currently renders Active context,
Providers, and Diagnostics sections from existing status data. Editable address
input remains deferred until the supported route set is broader and manually
QA'd.

## Testing

- Add unit tests for resource redaction and parsing once `LoomResource` exists.
- Add targeted view/model tests for feature-flag gating where practical.
- Manual QA every visual slice with:
  - `cargo build -p warp`
  - `cargo build -p warp --features loom_browser_shell`
  - Feature disabled workspace smoke test.
  - Feature enabled terminal focus, tab, split, settings, provider refresh, SSH/SFTP, and Mission Control smoke tests.
  - Narrow-width screenshot check for text fit and overlap.

## Open Questions

- Should the first visible shell slice live in the existing left panel, the top header, or a new bottom dock?
- Which status items should be visible by default versus tucked into a diagnostics panel?
- Should editable resource navigation be command-palette backed first, or should it wait for a fuller route registry?
- Which Zenith-inspired interactions should remain Zenith-only because they fit an execution terminal better than Loom's local agent browser direction?
