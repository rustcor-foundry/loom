# Local-First Provider Routing Phases

Status legend: `[ ]` not started, `[~]` in progress, `[x]` complete.

## Phase 1 - Inventory And Language Cleanup

Goal: make the current product honest and legible without changing routing behavior.

- [x] Rename surface identity from earlier fork-facing copy to Loom where this fork owns the surface.
- [x] Document local-first, provider-agnostic, cloud-capable direction.
- [x] Inventory every AI surface that can call a model:
  - Main agent requests.
  - Local Active AI helpers.
  - Next Command.
  - Shared block title generation.
  - Git-writing helpers.
  - Code review helpers.
  - Computer/browser use.
  - MCP tool/resource calls.
  - Orchestration/subagent flows.
  - Cloud/Oz/ambient agent flows.
- [x] Inventory every remaining hosted-model assumption:
  - Settings copy and readiness gates.
  - Fallback toggles and default values.
  - Model catalog/model picker labels.
  - Credit/quota messaging.
  - Server API routing.
  - Prompt templates and system guidance.
  - Telemetry names that appear in user-facing reports or logs.
- [x] Replace user-facing "cloud as default" copy with "selected provider" or "hosted escalation" language.
- [x] Add a provider-route matrix to docs showing each AI surface and its current local/BYOK/CLI/cloud support.
- [x] Classify server API call sites as model execution, hosted task services, persistence/hydration, artifact services, integrations, or account/security plumbing.
- [x] Normalize model picker readiness labels so local/BYOK setup gaps are distinct from hosted plan gates.

Exit criteria:

- No user-facing AI copy implies that hosted cloud is the only/default path.
- Docs explain local-first priority and explicit cloud escalation.
- The team has a concrete inventory of surfaces that still need routing work.

## Phase 2 - Provider Readiness And Explicit Fallback

Goal: make provider selection and fallback behavior visible and controlled.

- [x] Add a unified provider readiness view for local, BYOK, CLI, and hosted providers.
- [x] Convert hosted model fallback copy and controls to "cloud escalation" language.
- [x] Make fallback state profile-aware where profiles already control model routing.
- [x] Ensure fallback shows the source provider, target provider, reason, and cost/privacy implications.
- [x] Prevent silent fallback when no explicit fallback setting exists.
- [x] Preserve existing explicit cloud selections for users who already rely on hosted models.
- [x] Add focused tests for readiness text, fallback labels, and disabled/unavailable provider states.

Exit criteria:

- Users can tell which provider is selected before sending a request.
- Users can tell when cloud escalation is enabled.
- Unavailable providers produce setup guidance instead of surprise cloud routing or upgrade-wall language.

## Phase 3 - Full Surface Routing Parity

Goal: route all eligible AI surfaces through the provider model instead of hard-coded cloud assumptions.

- [x] Route remaining Active AI helpers through selected local/BYOK/CLI providers before cloud escalation.
- [x] Route Next Command through the selected helper model path before cloud escalation.
- [x] Route git-writing, title-generation, and code-review helpers through selected provider paths where capability-compatible.
- [x] Ensure computer/browser-use planning can use local/BYOK providers with the same approval model as cloud providers.
- [x] Ensure MCP resource/tool access remains provider-neutral and Loom-mediated.
- [x] Ensure orchestration/subagent provider inheritance prefers the active local/BYOK/CLI profile unless explicitly overridden.
- [x] Add regression coverage for each surface's provider selection and fallback behavior.

Exit criteria:

- All standard AI helper surfaces prefer local/BYOK/CLI paths when configured.
- Cloud is still available, but only as selected provider or explicit escalation.
- Tool and context access are consistent across provider types.

## Phase 4 - Cloud Separation And Account Boundaries

Goal: keep cloud collaboration valuable without letting it leak into local AI requirements.

- [ ] Separate inference-provider status from account/collaboration status in settings.
- [ ] Make Loom Drive, session sharing, teams, and sync explain their account requirements independently of AI model execution.
- [ ] Audit onboarding so "continue without account" still lands users in a capable local/BYOK setup path.
- [ ] Audit platform/cloud API key pages so they describe account-backed APIs without implying BYOK/local AI requires them.
- [ ] Document which features require a hosted account and which do not.

Exit criteria:

- A user can understand why they might sign in without believing sign-in is required for local/BYOK AI.
- Account-backed collaboration and hosted inference are separate concepts in UI and docs.

## Phase 5 - Polish, QA, And Migration Safety

Goal: ship the lane with confidence and no accidental breakage for existing users.

- [ ] Manual QA local-only path: no account, local model configured, cloud disabled.
- [ ] Manual QA BYOK path: no account, external provider key configured, local model absent.
- [ ] Manual QA CLI path: authenticated CLI backend selected.
- [ ] Manual QA cloud escalation path: local provider unavailable, cloud fallback explicitly enabled.
- [ ] Manual QA signed-in cloud path: explicit hosted provider remains usable.
- [ ] Confirm no credentials appear in logs, docs, telemetry payloads, prompt templates, or provider cache files.
- [ ] Confirm docs and changelog reflect the final shipped behavior.
- [ ] Build and smoke-test the app on Windows; run CI lanes for Linux/Windows where available.

Exit criteria:

- Local-first behavior works without an account.
- BYOK and CLI providers remain first-class.
- Cloud remains available as explicit provider/escalation.
- Existing cloud users are not stranded.
