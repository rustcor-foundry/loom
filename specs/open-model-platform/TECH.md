# Open Model Platform

## Context

This spec implements the behavior in `specs/open-model-platform/PRODUCT.md`.

Current Loom model routing is already more capable than upstream in several places:

- `app/src/ai/llms.rs` owns `LLMPreferences`, available model pools, local model discovery injection, and active model lookup.
- `app/src/ai/execution_profiles/mod.rs` stores profile-level base, coding, CLI-agent, and computer-use model fields.
- `app/src/ai/execution_profiles/profiles.rs` edits profile fields and emits `AIExecutionProfileModelSelected` telemetry.
- `app/src/ai/execution_profiles/editor/mod.rs` and `editor/ui_helpers.rs` render the profile model selectors.
- `app/src/ai/predict/local_active_ai.rs` is the local one-shot helper for Next Command, natural-language command search, natural-language prompt autosuggestions, Prompt Suggestions, shared block titles, workflow command metadata, and git-writing content.
- `app/src/ai/local_model_discovery.rs` discovers OpenAI-compatible local models and normalizes shorthand endpoints.
- `app/src/settings_view/ai_page.rs` renders Local AI setup, API keys, and model settings.

OpenWarp has reference ideas worth adapting, not wholesale porting: `agent_providers`, `models_dev`, native `genai` routing, active-AI profile model slots, and Minijinja prompt rendering. Loom should keep its existing local tool bridge and permission model as the source of truth.

## Proposed Changes

1. Add profile-level Active AI and Next Command model slots.
   - Add `active_ai_model: Option<LLMId>` and `next_command_model: Option<LLMId>` to `AIExecutionProfile`.
   - Default both fields to `None`.
   - Include them in `BlocklistAIPermissions::permissions_profile_for_id`.
   - Add `set_active_ai_model` and `set_next_command_model` to `AIExecutionProfilesModel`.
   - Add `LLMPreferences::get_active_ai_model`, `get_default_active_ai_model`, `get_active_next_command_model`, and `get_default_next_command_model`.
   - Validate those fields in `LLMPreferences::on_server_update` against the agent-mode model pool and clear only invalid fields.

2. Render Active AI and Next Command selectors in the execution profile editor.
   - Reuse existing `FilterableDropdown` model rows and `available_model_menu_items`.
   - Add action variants for `SetActiveAIModel` and `SetNextCommandModel`.
   - Reuse the agent-mode model choice pool.
   - The row descriptions should explain inheritance and intended usage in compact settings language.

3. Route local one-shot helpers through profile-specific model lookup.
   - `LocalActiveAIConfig` should accept a model role, not always read the active base model.
   - Next Command uses `get_active_next_command_model`.
   - Prompt autosuggestions, Prompt Suggestions, Relevant Files fallback, and git-writing helpers use `get_active_ai_model`.
   - Existing behavior remains the fallback when the new fields are unset.

4. Add provider catalog foundation.
   - Create a small `models_dev` module that can deserialize the current `https://models.dev/api.json` shape into provider/model metadata.
   - Cache successful fetches locally.
   - Expose search-friendly structs to settings UI without tying the catalog directly to request dispatch.
   - Keep network fetch optional and retryable.
   - Status: foundation landed in `app/src/ai/models_dev.rs`; AI settings now consumes the cached/searchable catalog for quick-add flows.

5. Add provider quick-add UI.
   - Add a settings widget near API Keys / Local AI.
   - Use existing settings card/button/dropdown patterns and shared button themes.
   - First version should create local OpenAI-compatible entries and BYOK OpenAI-compatible provider templates; native protocol templates can follow.
   - Store provider templates in private user preferences as non-secret setup records. The store should dedupe by provider/model/kind and preserve endpoint/docs/capability metadata for native provider routing.
   - Status: catalog UI landed in AI settings. It can read cached metadata, refresh models.dev, search results, render model capability cards, and quick-add supported existing setup paths. Local providers prefill Local AI endpoints; OpenAI/Anthropic/Google/DeepSeek/OpenRouter/Groq/Together/Alibaba/Qwen/xAI/Mistral/Cohere enable API-key setup and open provider docs when available. Quick-add saves non-secret provider templates locally with explicit protocol metadata when known, and saved BYOK templates now flow into the model picker and native router. Manual arbitrary-provider entry remains a Phase 3 feature.

6. Add prompt template storage and rendering.
   - Add optional profile fields or profile-adjacent local settings for agent, active-AI, and next-command template overrides.
   - Use a constrained templating engine already present in the workspace where possible.
   - Render with an allowlisted context map and fall back to built-in prompts on errors.
   - Keep tool schema and output-format instructions outside user-editable template sections or append them after rendering.
   - Status: local-only prompt template storage and safe Handlebars rendering landed in `app/src/ai/prompt_templates.rs`. It supports agent, Active AI, and Next Command slots, allowlisted variables, empty/disallowed fallback behavior, and private preference persistence. The execution profile editor now exposes local-only autosaving editors for those slots. Local Active AI and Next Command helper calls render the relevant templates and append the built-in JSON/output contract after custom text. The local main-agent path also renders the Agent system prompt template and appends Loom's required local-agent contract after custom text. Cloud agent system-prompt routing remains server-owned and unchanged.

7. Add native provider router after the catalog and profile model foundations are stable.
   - Keep existing OpenAI-compatible local path as the fallback.
   - Introduce explicit provider protocol metadata; do not infer protocol from model name alone.
   - Add native adapters incrementally: OpenAI Responses, Anthropic, Gemini, DeepSeek, Ollama/OpenAI-compatible.
   - Preserve the existing Loom tool-call bridge as the normalized internal action layer.
   - Status: explicit provider protocol metadata landed in `app/src/ai/provider_protocols.rs` and is persisted on provider templates. Native request planning landed in `app/src/ai/native_provider_router.rs`; it maps explicit templates to Anthropic Messages, Gemini Generate Content, DeepSeek Chat Completions, OpenAI Responses, or OpenAI-compatible wire plans, selects matching secure-store keys for supported BYOK providers, builds protocol-specific non-streaming JSON request bodies, prepares redacted executable HTTP request shapes with explicit missing-protocol/missing-endpoint/missing-key errors, executes prepared requests through a standalone async helper, parses provider-specific text responses, translates Loom tool schemas into provider-specific request formats, normalizes provider tool-call response shapes into `{ id, name, arguments }` records, and serializes follow-up tool calls/results in provider-native continuation shapes where supported. Saved BYOK provider templates are now injected into the Base Agent and Full Terminal Use model pools as `byop:` model IDs, and `app/src/ai/agent/api/native_provider_llm.rs` intercepts those IDs before cloud dispatch. Returned compatible native provider tool calls reuse the Local AI converter to become Loom client-side tool calls. The secure API-key store and settings UI now include OpenAI, Anthropic, Google/Gemini, OpenRouter, DeepSeek, Groq, Together, Alibaba/Qwen/DashScope, xAI, Mistral, and Cohere, and known OpenAI-compatible provider templates include default base URLs for request planning. BYOK picker entries are marked unavailable when API-key support, a provider key, or an endpoint is missing, and refresh when API-key settings change.

## Testing and Validation

1. Behavior 10-15:
   - Unit test profile serialization defaults for `active_ai_model` and `next_command_model`.
   - Unit test setters update only the intended field.
   - Unit test `LLMPreferences` active/default lookup falls back to the base model when fields are unset or invalid.
   - Manual QA profile editor: selecting Active AI and Next Command models persists and refreshes dropdown state.

2. Behavior 1-9 and 24-27:
   - Unit test models.dev deserialization with a trimmed provider/model JSON fixture.
   - Unit test cache read/write failure behavior.
   - Unit test provider template serialization and idempotent upsert behavior.
   - Manual QA offline startup with cached catalog and without catalog.

3. Behavior 16-21:
   - Unit test template rendering with safe variables.
   - Unit test template rendering cannot access secrets or arbitrary environment values.
   - Unit test malformed templates fall back to built-in prompts.
   - Unit test prompt template store serialization and clearing behavior.

4. Behavior 22-23:
   - Unit test provider protocol selection from explicit metadata.
   - Unit test unknown providers do not guess native protocols.
   - Unit test native request planning for Anthropic, Gemini, DeepSeek, known OpenAI-compatible defaults, unknown OpenAI-compatible missing-endpoint behavior, and no-protocol behavior.
   - Unit test request body shaping for OpenAI Responses, OpenAI-compatible chat completions, Anthropic Messages, and Gemini Generate Content, including system-prompt placement differences.
   - Unit test provider-specific tool schema translation for OpenAI Responses, OpenAI-compatible chat completions, Anthropic Messages, and Gemini Generate Content.
   - Unit test provider-specific tool call/result continuation message shaping for OpenAI Responses, OpenAI-compatible chat completions, Anthropic Messages, and Gemini Generate Content.
   - Unit test HTTP request header construction for bearer, Anthropic, and Gemini API-key auth, including missing-key errors and redacted debug output.
   - Unit test secure key selection for stored OpenAI, Anthropic, Google, OpenRouter, DeepSeek, Groq, Together, Alibaba/Qwen/DashScope, xAI, Mistral, and Cohere keys, including no-guess behavior for unknown providers.
   - Unit test whole-template request preparation success and explicit missing-protocol/missing-key errors.
   - Unit test text response parsing for OpenAI Responses, OpenAI-compatible chat completions, Anthropic Messages, Gemini Generate Content, and missing-text cases.
   - Unit test tool-call normalization for OpenAI Responses `function_call` items, OpenAI-compatible `tool_calls`, Anthropic `tool_use` content blocks, Gemini `functionCall` parts, and non-JSON argument preservation.
   - Unit test the standalone async execution helper with local loopback responses for success, HTTP status redaction, and invalid JSON.
   - Unit test `byop:` model ID generation, saved-template model pool injection/removal, local BYOK dispatch template lookup, native provider message construction, and task-history tool-call/result preservation.
   - Unit test BYOK picker readiness for missing keys, missing endpoints, and ready templates.
   - Unit test a returned native BYOK tool call flowing through the Local AI converter into an Loom `RunShellCommand` tool call.
   - Integration/manual QA for at least one OpenAI-compatible local endpoint and one BYOK provider.

5. Regression checks:
   - `cargo fmt --check`
   - `cargo check -p warp`
   - Focused unit tests for `local_active_ai`, `local_model_discovery`, profile model setters, models.dev parsing, provider templates, and prompt templates.

## Phased Borrow List

Phase 1: stabilize the borrowed foundations already landed.

- Status: complete as of the Phase 1 stabilization pass. The landed foundations now have focused coverage for shared provider metadata, secure key compatibility, cached catalog parsing, provider templates, prompt templates, profile model setters, Local AI discovery/routing loopbacks, BYOK request planning, provider-specific tool schema translation, and tool-result continuation. `cargo check -p warp` is warning-clean after removing broad dead-code suppressions from the new foundation modules.
- Keep provider metadata, provider key aliases, endpoint readiness, Model Catalog quick-add classification, model-picker readiness, and native router planning on one shared source of truth.
- Keep compatibility tests for upgraded secure API-key JSON, cached model metadata, provider templates, prompt templates, and profile model selections.
- Close compile warnings, dead-code drift, stale docs language, and duplicated provider tables as soon as they appear.
- Expand focused unit and loopback coverage around existing behavior only: Local AI routing, Active AI/Next Command routing, BYOK request planning, tool schema translation, and tool-result continuation.

Phase 2: polish existing parity without adding new user-facing surfaces.

- Status: complete for code-level parity polish. Active AI and Next Command helper routing now uses selected saved BYOK provider templates before any cloud fallback when the template is ready, and missing BYOK setup now fails with local settings diagnostics instead of silently falling through. Natural-language command search, shared block title generation, workflow command metadata, prompt autosuggestions, Prompt Suggestions, Relevant Files fallback, and git-writing helpers use the selected Active AI local/BYOK helper model before the existing cloud path. The Model Catalog keeps cached metadata readable while refreshes run or fail, explains offline/no-cache states in existing status cards, and has focused tests for capability labels, missing cache behavior, helper request shapes, and parsers.
- Closeout audit: remaining `AIClient`/`ServerApiProvider` calls are service/account surfaces rather than one-shot helper fallbacks: request quota and model-list fetches, free-model bootstrap, cloud codebase embedding upload, negative feedback reporting, ambient/scheduled agent tasks, server conversation/history fetches, artifact upload/download, orchestration event polling, shared-session/cloud restore plumbing, and platform API-key management. The legacy AI Assistant dialogue panel stays cloud-only because Agent Mode is the first-class local/BYOK path and that panel is already marked for removal once Agent Mode fully replaces it.
- Audit cloud fallback paths so any helper that can use a selected local/BYOK model does so before Loom cloud endpoints.
- Improve error wording, disabled-state descriptions, and setup diagnostics for already-landed Local AI, BYOK, catalog, prompt-template, and profile-model flows.
- Tighten offline behavior for existing features: cached catalog use, saved provider templates, prompt templates, and model selections should remain readable and explain refresh failures clearly.
- Keep provider capability display aligned with models.dev metadata already consumed by the app, without adding override UI yet.

Phase 3: manual QA and feature additions.

- Manual QA at least one OpenAI-compatible local endpoint and one real BYOK provider end to end.
- Manual QA profile editor persistence for Active AI and Next Command selectors.
- Manual QA offline startup with a cached catalog and without any catalog.
- Add manual provider entry/edit UI for arbitrary OpenAI-compatible providers beyond catalog quick-add.
- Add native BYOK streaming responses.
- Add provider-specific reasoning knobs and response metadata for providers that expose reasoning or thinking controls.
- Add provider capability overrides for tool support, image input, context/output limits, and reasoning flags when catalog metadata is wrong or missing.
- Add a better import/export story for provider templates while keeping secrets local.
- Add `DECISIONS.md` if native provider routing keeps accumulating protocol-specific tradeoffs.

## Risks and Mitigations

1. Provider-router churn could destabilize the working OpenAI-compatible local path.
   - Mitigation: land catalog/profile/template foundations first and keep native adapters behind explicit protocol metadata.

2. Prompt templates can break tool calling.
   - Mitigation: keep tool schemas and required output contracts enforced outside user-edited template text.

3. models.dev changes over time.
   - Mitigation: deserialize permissively, ignore unknown fields, and keep manual provider entry available.

4. Execution profile sync may carry local-only model IDs to another workstation.
   - Mitigation: invalid model selections clear to inherited base/default behavior per field.

## Follow-Ups

1. Add a `DECISIONS.md` if native provider routing starts accumulating protocol-specific tradeoffs.
2. Consider provider-scoped capability overrides once users can add catalog-backed providers.
3. Plan an agent-runtime decoupling pass that separates the neutral Loom agent/orchestration interfaces from the legacy `Oz` hosted harness implementation.

## Agent Runtime Decoupling Notes

`Oz` appears in several client layers today: cloud agent setup, agent-management notifications/icons, harness selection, child-agent environment variables, handoff snapshots, dashboard links, and some codebase-indexing behavior. That does not mean every AI request is Oz-backed, but it does mean the hosted Warp product identity is still woven into the client runtime.

The cleanup should be phased:

1. Inventory `Oz` references into categories: user-facing copy/links, feature flags and telemetry, environment variables, harness enum values, cloud-only implementation details, and test fixtures.
2. Rename user-facing account-free surfaces first. Hosted cloud-agent flows may keep compatibility references internally, but the UI should say hosted cloud agent or Loom cloud service.
3. Introduce neutral runtime names around the harness layer, for example `AgentRuntime`, `HarnessRuntime`, or `CloudAgentHarness`, while preserving compatibility aliases for persisted data, env vars, and server contracts.
4. Make local, BYOK, CLI, Conductor, and hosted cloud agent paths select runtime capabilities explicitly instead of falling through an Oz-default mental model.
5. Keep any unavoidable `OZ_*` env vars and protocol names quarantined at the hosted-harness boundary with comments that mark them as compatibility shims.
3. Revisit whether prompt templates should be local-only or synced after the first implementation is stable.
