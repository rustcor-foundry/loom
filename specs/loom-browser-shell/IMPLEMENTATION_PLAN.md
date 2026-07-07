# Loom Browser Shell Implementation Plan

## Current State

- `loom_browser_shell` exists as a dormant compile feature.
- `FeatureFlag::LoomBrowserShell` is registered when the compile feature is set.
- Product and technical specs exist in this directory.
- The first scaffold lives in `app/src/workspace/view/browser_shell.rs` and defines the safe resource/status vocabulary for future visual slices.

## Design Direction

Loom should feel like a local-first agent browser:

- Browser-like navigation for local resources.
- VS Code-like activity rail, side panel, bottom drawer, and status bar.
- Zenith-inspired operator density, status language, and direct feedback.
- Existing terminal and pane workflows remain primary.

The redesign should be incremental. Each slice must be useful on its own, gated, and easy to QA.

## Milestones

### M0: Foundation

Status: in progress.

Scope:

- Product spec.
- Technical spec.
- Feature flag.
- Browser-shell scaffold module.
- Resource/status primitives.
- Redaction tests for safe browser chrome strings.

Exit criteria:

- `cargo check -p warp --features loom_browser_shell` passes.
- Resource redaction tests pass.
- No visible UI changes in default builds.

### M1: Provider Feedback Slice

Goal: make setup and refresh actions feel alive and trustworthy.

Status: first three slices implemented.

Scope:

- Reusable setup/refresh action state: idle, running, success, warning, failure.
- Apply it first to AI settings actions that users already test heavily:
  - BYOK model refresh.
  - Ollama local/cloud refresh.
  - Codex CLI setup/validate.
  - Claude Code setup/validate.
  - Gemini CLI setup/validate.
- Add small motion/progress affordance to refresh buttons.
- Show the last result close to the initiating control.

Exit criteria:

- Clicking refresh/setup immediately changes visible state.
- Success and failure are visible without opening logs.
- No regression to saved key/model behavior.
- Manual QA covers Ollama Cloud, OpenRouter, Codex, Claude, and Gemini.

Implemented in the first slice:

- AI settings now tracks shared operation feedback for Local model refresh,
  BYOK model refresh, subscription CLI setup, and subscription CLI validation.
- Local model and BYOK refresh actions show inline running/success feedback near
  the controls they update.
- Subscription CLI setup/validation shows inline running/success/failure
  feedback per provider, while preserving the existing toast notifications.
- CLI validation failures use the provider-specific error messages already used
  by request execution and validation.
- This settings-only feedback is intentionally available in the existing AI
  settings UI; later workspace chrome/status/dock surfaces stay behind
  `LoomBrowserShell`.

### M2: Compact Provider Status Surface

Goal: introduce the first visible Browser Shell surface without moving core layout.

Status: first slice implemented.

Scope:

- Feature-gated provider status strip or compact status panel.
- Use `BrowserShellStatusItem` style primitives.
- Show current AI route, Local AI readiness, BYOK readiness, and subscription CLI readiness.
- Keep terminal focus unchanged.

Exit criteria:

- Feature disabled: no visual change.
- Feature enabled: provider state is visible and compact.
- Status text truncates safely on narrow windows.

Implemented in the first slice:

- Added a `LoomBrowserShell`-gated compact provider status surface to AI
  settings full, Cloud AI, and Local AI views.
- The surface renders shell-style status chips from `BrowserShellStatusItem`
  primitives for Active route, Local, BYOK, CLI, and Cloud readiness.
- The strip reuses existing provider readiness data and does not move terminal,
  workspace, or panel layout yet.

### M3: Activity Rail Polish

Goal: make Loom's local-first tools feel like one workspace.

Status: first slice implemented.

Scope:

- Refine existing left-panel toolbelt behind the flag.
- Add status badges where data exists.
- Keep existing panels and actions.
- Ensure SSH/SFTP, Mission Control, provider settings, conversations, project explorer, and search remain reachable.

Exit criteria:

- Navigation is icon-forward with tooltips.
- No duplicated panels.
- Mission/SSH/provider setup states can be recognized at a glance.

Implemented in the first slice:

- The existing left-panel toolbelt now renders `LoomBrowserShell`-gated status
  dots without changing the default workspace layout.
- SSH Manager shows a ready local-first cue.
- Agent conversations show a ready cue only when local conversations or tasks
  exist.
- Mission Control, when compiled, shows active mission state as ready, running,
  warning, or error based on existing mission overview counts.
- The rail subscribes to conversations and mission model changes so the cues
  update without adding polling.

### M4: Read-Only Resource Chrome

Goal: make "where am I working?" visible.

Status: first slice implemented.

Scope:

- Add a read-only resource/location display.
- Start with active workspace, repo, SSH/SFTP, settings, provider, or Mission resources where available.
- Use only redacted resource strings.
- Add copy and refresh affordances where a real action exists.

Exit criteria:

- No secrets or full private local paths appear in persistent chrome.
- Resource display never breaks terminal focus.
- Unsupported resources fail closed.

Implemented in the first slice:

- Added a `LoomBrowserShell`-gated resource/location pill to the existing
  workspace tab bar.
- The pill starts with active repo/root context from the active pane group and
  falls back to a generic workspace resource.
- Display text uses only the basename, not full private local paths.
- Clicking the pill copies a synthetic redacted resource URI such as
  `repo://loom` or `local://Workspace`.
- Browser-shell resource helpers now include path-basename extraction and URI
  segment sanitization tests.

### M5: Bottom Dock

Goal: give background work a home.

Status: first slice implemented.

Scope:

- Add a feature-gated bottom dock after M1/M2 prove the data model.
- Start with Providers and Diagnostics, then add Jobs, Transfers, and Missions as backing data is ready.
- Avoid persistence until the dock behavior is stable.

Exit criteria:

- Dock can open/close without layout overlap.
- Terminal remains usable at narrow heights.
- Dock content does not duplicate settings pages.

Implemented in the first slice:

- Added a `LoomBrowserShell`-gated bottom status dock to the existing workspace
  layout.
- The dock defaults to a collapsed strip and can expand/collapse without
  persisted state.
- Collapsed mode summarizes provider, local AI, BYOK, and diagnostics state.
- Expanded mode groups the same data into Providers and Diagnostics sections,
  with active Mission state included when Mission Control is compiled and active.
- The dock uses existing settings, model, network, and mission state only; it
  does not start background jobs or duplicate settings controls.

### M6: Browser Navigation

Goal: graduate from display-only resources to controlled navigation.

Status: first slice implemented.

Scope:

- Add explicit route handlers for supported resource families.
- Add back/forward semantics per resource type.
- Add editable resource input only after handlers and validation are in place.

Exit criteria:

- Unsupported typed routes are clearly rejected.
- Navigation never executes commands or connects to remotes without explicit user action.
- Route history does not persist secrets.

Implemented in the first slice:

- Added a small `LoomResourceRoute` parser for Loom-owned synthetic routes only.
- Supported routes currently include workspace, repo display routes, AI settings,
  Local AI settings, BYOK/cloud AI settings, SSH Manager, network diagnostics,
  and active Mission Control when compiled.
- Added a gated workspace action that validates routes before dispatching to
  existing workspace/settings/panel actions.
- The resource chrome pill now opens its safe route on click and still copies
  the redacted URI on right-click.
- Expanded bottom-dock cards navigate through the same route handler.
- Unsupported routes fail closed with a toast; no commands, remote connections,
  or filesystem opens are started by route parsing.

Implemented in the second slice:

- Added session-local route history capped at 32 entries and stored only as
  redacted synthetic route strings.
- Added Browser Shell back/forward controls beside the resource chrome pill.
- Direct route opens append to history; history replay does not duplicate
  entries or persist state.
- Back/forward controls are disabled when there is no previous or next route.

Implemented in the third slice:

- Browser Shell builds now include Mission Control so the shell can always show
  the mission entry point when the runtime flag is enabled.
- Added a Browser Shell-owned Mission Control button in the right side of the
  top chrome.
- `mission://active` and the Mission Control command open a dedicated
  non-persisted right-side Mission panel when Browser Shell is active.
- Removed Mission Control from the Browser Shell left tool list to avoid
  duplicate navigation.
- The status dock header is now the click target for expand/collapse, replacing
  the small edge-only toggle button.
- Browser Shell suppresses the vertical tab stack at render time and prefers
  horizontal top tabs while preserving the user's stored vertical-tabs setting.

Implemented in the fourth slice:

- Repurposed the duplicate top-left Tools control in Browser Shell mode into an
  SRE Console entry point.
- The SRE Console opens on the right side, is non-persisted, and closes the
  Browser Shell Mission panel when opened.
- The first console view is intentionally lightweight: Active context,
  Providers, and Diagnostics sections reuse existing Browser Shell status data,
  leaving runbook and incident feeds as future attachments.

## QA Matrix

Run for each milestone:

- Default build: `cargo check -p warp`.
- Gated build: `cargo check -p warp --features loom_browser_shell`.
- Unit tests for touched pure model code.
- Manual smoke:
  - Launch Loom.
  - Open terminal, split pane, close pane.
  - Open Settings > AI.
  - Refresh BYOK/Ollama models.
  - Validate Codex, Claude, and Gemini when installed.
  - Open SSH Manager and SFTP.
  - Open Mission Control when its feature is enabled.
  - Resize to narrow width and inspect overlap/text fit.

## Decisions

- Use existing workspace ownership and panel routing; do not build a second workspace.
- Start with provider feedback because it solves a real current pain and produces status data for the shell.
- Start resource chrome as read-only; editable navigation waits for explicit route handlers.
- Use theme accessors and existing button/icon components; do not introduce feature-specific button themes.
- Keep all visible changes behind `LoomBrowserShell` until the shell is stable enough for default builds.
