# Loom Browser Shell Product Spec

## Summary

Loom Browser Shell gives Loom a distinct local-first workspace chrome inspired by browser navigation, VS Code's activity/sidebar/drawer model, and Zenith's compact operator surfaces. The redesign keeps the terminal and live panes as the primary work area while making local resources, AI providers, SSH/SFTP, repo context, missions, and diagnostics easier to see and move between.

## Problem

Loom now has strong local-first capabilities: Local AI, BYOK providers, subscription CLI backends, SSH/SFTP management, GitNexus repo intelligence, Mission Control, and curated local workflows. The current UI still reads mostly like upstream Warp with added settings and panels. Users can miss important setup state, provider readiness, active missions, repo context, and background work because the visual shell does not yet express Loom's product model.

The redesign should make Loom feel like a purpose-built local agent browser without making the terminal smaller, hiding operator control, or turning the app into a cloud-first dashboard.

## Goals

- Establish a Loom-native visual identity that is not just upstream Warp plus settings.
- Make Loom feel like a browser for local resources: terminals, repos, SSH targets, SFTP sessions, AI providers, missions, diagnostics, and history.
- Preserve terminal-first ergonomics and existing pane workflows.
- Keep local/BYOK/subscription-provider state visible and actionable.
- Make setup, refresh, validation, and background-job feedback obvious.
- Reuse existing Loom surfaces before introducing new systems.
- Land incrementally behind a feature flag.

## Non-goals

- No terminal renderer rewrite.
- No hidden autonomous execution or command fan-out.
- No new hosted account requirement.
- No Warp growth, billing, signup, or hosted promo surfaces.
- No full Zenith clone or copy of Zenith's theme constants.
- No decorative landing page, hero surface, or marketing-style dashboard.
- No broad settings migration in the first slice.

## Figma

Figma: none provided.

## Behavior

1. When the `LoomBrowserShell` feature is disabled, Loom's existing workspace UI is unchanged.

2. When the feature is enabled, Loom presents a browser-like shell around the existing workspace. The live terminal/pane group remains the largest and most important region.

3. The shell has five persistent regions:
   - Top browser chrome for workspace/session tabs and resource navigation.
   - Left activity rail for major local-first tools.
   - Contextual side panel for the selected activity.
   - Bottom dock for output, jobs, transfers, provider status, mission activity, and diagnostics.
   - Status bar for compact readiness and trust-state signals.

4. The top tab strip represents user work, not marketing destinations. Tabs may represent terminal workspaces, SSH sessions, SFTP sessions, repo views, Mission views, AI conversations, or diagnostic views.

5. Each tab has stable dimensions, a readable title, a close affordance when applicable, and a compact status indicator when useful. Status indicators may represent running, blocked, needs setup, disconnected, or waiting for approval.

6. The resource/address field shows where the user is working. Supported resource families should include `local://`, `repo://`, `ssh://`, `sftp://`, `model://`, `mission://`, `settings://`, and `loom://` where they map cleanly to real Loom surfaces.

7. Resource text must be displayable without exposing secrets. Credentials, local registry paths, private API keys, and unredacted command arguments that may contain secrets must not be shown in browser chrome.

8. Back, forward, and reload controls should exist only where they have real meaning. Reload may refresh provider catalogs, repo intelligence, SFTP listings, Mission evidence, or diagnostics depending on the active resource.

9. The activity rail gives direct access to at least:
   - Workspace/Terminal
   - Repo/Files
   - SSH/SFTP
   - AI Providers
   - Missions
   - Conversations/History
   - Settings

10. The activity rail uses familiar icons, tooltips, selected state, and compact unread/problem indicators. It must not rely on text-only rounded pills for basic navigation.

11. The contextual side panel reuses existing panels where practical. SSH Manager, SFTP, Mission Control, Project Explorer, Global Search, conversation history, and AI settings should not be reimplemented as separate disconnected versions.

12. The bottom dock is for operational feedback, not a second settings page. Initial dock tabs should include Output, Jobs, Providers, Transfers, Diagnostics, and Missions as the backing data becomes available.

13. The status bar shows compact, current state such as selected provider/model, Local AI readiness, BYOK readiness, subscription CLI readiness, active repo, SSH/SFTP connection state, Mission approval state, background jobs, release channel, and offline/online state when known.

14. Provider setup and validation actions must provide immediate visible feedback. Refresh and setup buttons should show an in-progress state, then success, warning, or failure without requiring the user to infer that a click registered.

15. Auto-saved settings should acknowledge completion through subtle inline state, such as saving, saved, invalid, or retry needed. The indicator should be near the edited setting or in the relevant panel footer/status area.

16. Local-first trust boundaries must remain visible. Local AI, BYOK API calls, hosted account features, and subscription CLI providers should be labeled clearly enough that users know where a request will run.

17. Subscription CLI providers such as Claude Code, Codex/ChatGPT, and Gemini CLI should appear as local tool providers, not as hosted Loom account features. Their setup surfaces should explain authentication state and validation progress.

18. BYOK providers should appear as API-key-backed remote providers. Multiple saved keys should produce explicit provider/model choices rather than an ambiguous global "BYOK" state.

19. The model picker should include every ready provider/model route that is allowed by the current settings. Models that need setup may appear only if their setup state is clear and actionable.

20. Mission and approval states should be visible in tabs, the activity rail, the bottom dock, or the status bar without requiring the user to open a transcript.

21. The terminal keeps keyboard focus by default after navigation actions unless the user explicitly focuses the address field, side panel, bottom dock, or command palette.

22. Command palette actions remain first-class. Browser shell navigation should add discoverable commands without removing existing ones.

23. The shell must be responsive. On narrow widths, the side panel and bottom dock may collapse, but the terminal should remain usable and controls must not overlap.

24. Text must fit within buttons, tabs, status items, and panels on supported desktop sizes. Long paths, model names, and repo names must truncate predictably with tooltips or detail views.

25. The redesign should use a Loom-native palette derived from existing app theming. Zenith can inspire structure, compactness, and operator status language, but Loom must not copy Zenith's exact theme constants or become a one-note dark slate interface.

26. Existing persisted workspace state, panel widths, tabs, and user settings must continue to load. Any new persisted layout state should be optional and safely ignored by older builds.

27. Incomplete shell regions should fail closed. If a resource family is not implemented, its button or resource route should be hidden or show a clear unavailable state rather than a blank panel.

28. The first enabled implementation slice should be small enough to QA visually and functionally: feature-gated chrome/rail/status affordances, provider-feedback improvements, or bottom-dock diagnostics are acceptable first slices.

28a. Provider-feedback improvements may ship in the existing AI settings surface
without waiting for the full `LoomBrowserShell` chrome flag, because they improve
current setup flows and produce better status data for the later shell. New
workspace chrome, navigation, dock, and status-bar surfaces remain gated.

29. The redesign must remain usable without a hosted Loom account and without Local AI enabled.

30. Manual QA for each slice should include:
   - Feature disabled: existing UI behavior unchanged.
   - Feature enabled: terminal focus and pane workflows intact.
   - Provider setup/refresh feedback visible.
   - SSH/SFTP, Mission Control, and settings entry points reachable.
   - No secret/local-path leakage in persistent chrome.
   - Desktop/narrow-window layout does not overlap.

## Implementation Plan

Implementation sequencing and milestone exit criteria live in
`IMPLEMENTATION_PLAN.md`. The current preferred first visible slice is provider
setup/refresh feedback because it fixes a known pain point and creates reliable
status data for later shell chrome, status bar, and bottom dock surfaces.
