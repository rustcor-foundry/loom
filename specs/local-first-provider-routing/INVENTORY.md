# Local-First Provider Routing Inventory

This inventory tracks Phase 1 of the local-first provider-routing lane. It separates AI
surfaces that should participate in provider-neutral routing from cloud/account features that
should remain available but explicitly hosted.

Status legend: `[x]` inventoried, `[~]` partially inventoried, `[ ]` not inventoried.

## Provider-Route Matrix

| Surface | Current primary route | Local/BYOK/CLI status | Cloud escalation expectation | Notes |
|---|---|---|---|---|
| Main agent conversation | `app/src/ai/agent/api/impl.rs` dispatches local, CLI, native BYOK, then server path | Local, CLI, and native BYOK already intercept before server dispatch | Server/cloud path should be selected provider or explicit fallback | Internal setting names still use `warp_credits` for compatibility. |
| Local OpenAI-compatible agent | `app/src/ai/agent/api/local_llm.rs` | Implemented with tool-call bridge, MCP, computer use, orchestration, and GitNexus wrappers | No implicit cloud fallback inside local request path | Continue treating as baseline provider contract. |
| Native BYOK agent | `app/src/ai/agent/api/native_provider_llm.rs` | Implemented for provider request shaping and tool-call continuation | Missing keys/setup should fail with readiness guidance before fallback | Needs clearer provider readiness surface. |
| CLI backend agent | `app/src/ai/agent/api/subprocess_llm.rs` | Implemented for supported local CLIs | CLI failure should not silently cloud-escalate | Future Aider-style providers belong here or in MCP. |
| Active AI helpers | `app/src/ai/predict/local_active_ai.rs` and passive suggestion callers | Local/BYOK path exists for several helper calls | Cloud fallback currently exists as helper fallback | Needs explicit "cloud escalation" language and source/target visibility. |
| Next Command | `app/src/ai/predict/next_command_model.rs` with Local Active AI helper path | Local/BYOK helper route exists before cloud for selected cases | Cloud fallback should be profile-visible | Inventory complete; implementation audit remains. |
| Prompt Suggestions | `app/src/ai/blocklist/passive_suggestions/legacy.rs` | Local Active AI route exists before server path | Cloud fallback should be explained as fallback | Server API path remains for hosted suggestions. |
| Shared block title generation | Local Active AI plus existing server API path | Local/BYOK helper route exists from prior parity work | Hosted fallback should be explicit | Needs UI/status confirmation. |
| Git-writing helpers | Code review/git helper paths and Local Active AI | Local/BYOK route exists for commit/PR drafting | Hosted fallback should be explicit | Keep `gh` fill fallback separate from model fallback. |
| Code review helpers | Code review pane and agent tool contracts | Main agent local/BYOK tools cover review actions; helper coverage is mixed | Hosted fallback should be tied to selected provider | Needs deeper implementation audit. |
| Computer/browser use | `request_computer_use` and `use_computer` tools in local tool bridge | Local/BYOK-capable through Loom-mediated tools | Cloud should not have extra permissions | Approval path is Loom-owned and must stay provider-neutral. |
| MCP tools/resources | `read_mcp_resource`, `call_mcp_tool`, GitNexus wrappers | Local/BYOK-capable through Loom-mediated tools | Cloud should not have extra permissions | Server id/tool boundary should remain explicit. |
| Orchestration/subagents | `start_agent`, `send_message_to_agent`, `StartAgentExecutor` | Local child inheritance exists for local profile/model | Remote/cloud subagents should be explicit execution mode | Needs provider inheritance visibility. |
| Ambient/cloud agents | `app/src/ai/ambient_agents/*`, `app/src/ai/agent_sdk/*` | Cloud/account feature, not a local inference path | Remains hosted by design | Language should say hosted cloud agents, not imply default AI path. |
| Artifact/handoff hydration | `AIClient` calls under `agent_sdk` and artifacts | Mostly cloud task data/service plumbing | Not a model provider fallback | Keep as account/service surface. |
| Conversation history/hydration | `AIClient` calls under conversation/history models | Mostly cloud persistence/service plumbing | Not a model provider fallback | Keep separate from local inference routing. |

## Hosted-Assumption Hotspots

| Hotspot | Current risk | First cleanup |
|---|---|---|
| Fallback setting names | Internal names still say `warp_credits` | Keep storage-compatible names for now; surface as hosted/cloud escalation. |
| Credit/quota UI | Credits can read as default AI currency | Label as hosted/cloud credits where the surface is cloud-only. |
| Cloud agent setup | Some copy says Oz/Warp cloud agents | Rename visible copy to hosted cloud agents/Loom where appropriate. |
| Model availability | Upgrade-gated disable reasons can hide BYOK/local alternatives | Readiness should distinguish hosted plan limits from local/BYOK setup gaps. |
| Server API call sites | Many `AIClient` calls are service/persistence, not model inference | Classify before refactor; do not force local routing onto cloud-only service data. |
| Account requirements | Cloud collaboration and inference are easy to conflate | Keep account-backed collaboration separate from model execution in UI/docs. |

## Server API Call Classification

| Area | Representative paths | Classification | Provider-routing implication |
|---|---|---|---|
| Agent conversation list/history | `app/src/ai/agent_conversations_model.rs`, `app/src/ai/blocklist/history_model.rs`, `app/src/ai/blocklist/history_model/conversation_loader.rs` | Persistence/hydration | Keep account-backed; do not route to local models. |
| Conversation conversion/forking | `app/src/ai/conversation_utils.rs`, `app/src/ai/agent/api/convert_conversation.rs`, `app/src/terminal/view/shared_session/conversation_ended_tombstone_view.rs` | Persistence/handoff hydration | Keep service-backed where server conversation tokens are involved. |
| Main agent inference | `app/src/ai/agent/api/impl.rs`, `app/src/ai/agent/api/local_llm.rs`, `app/src/ai/agent/api/native_provider_llm.rs`, `app/src/ai/agent/api/subprocess_llm.rs` | Model execution | Provider-neutral dispatch already exists; Phase 2 should make fallback policy explicit. |
| Passive suggestions/model helpers | `app/src/ai/blocklist/passive_suggestions/legacy.rs`, `app/src/ai/blocklist/passive_suggestions/maa.rs`, `app/src/ai/predict/local_active_ai.rs`, `app/src/terminal/input.rs` | Mixed inference/helper fallback | Local/BYOK should remain primary where configured; hosted fallback needs visible policy. |
| Ambient/cloud agent tasks | `app/src/ai/agent_sdk/ambient.rs`, `app/src/ai/ambient_agents/task.rs`, `app/src/terminal/view/ambient_agent/model.rs` | Hosted cloud task service | Keep hosted by design and label clearly. |
| Agent SDK driver/environment | `app/src/ai/agent_sdk/driver.rs`, `app/src/ai/agent_sdk/environment.rs`, `app/src/ai/agent_sdk/agent_config.rs` | Hosted environment/worker orchestration | Keep account-backed; self-hosted worker selection is separate from local model routing. |
| Integrations | `app/src/ai/agent_sdk/integration.rs`, `app/src/settings_view/update_environment_form.rs` | Hosted integration management | Keep hosted/account-backed. |
| Harness support | `app/src/ai/agent_sdk/harness_support.rs` | Hosted run support | Keep hosted; document as cloud-agent support service. |
| Artifacts | `app/src/ai/agent_sdk/artifact.rs`, `app/src/ai/artifacts/mod.rs`, `app/src/ai/blocklist/action_model/execute/upload_artifact.rs` | Artifact upload/download/persistence | Keep service-backed, but local agents should expose the same tool contract. |
| Response/shared-session streams | `app/src/ai/blocklist/controller/response_stream.rs`, `app/src/ai/blocklist/controller/shared_session.rs`, `app/src/terminal/shared_session/viewer/network.rs` | Collaboration/streaming | Keep account-backed; not a model route. |
| Local model discovery | `app/src/ai/llms.rs` | Provider readiness/catalog hydration | Keep as readiness data; avoid upgrade messaging that hides local/BYOK choices. |
| Platform API keys | `app/src/settings_view/platform_page.rs`, `app/src/settings_view/platform/create_api_key_modal.rs` | Account/security management | Keep hosted account surface; copy should say hosted cloud agents. |
| Docker/codebase indexing support | `app/src/ai/get_relevant_files/controller.rs`, `app/src/terminal/view/docker_sandbox/mod.rs` | Service/helper infrastructure | Review per feature before routing; not general inference by default. |

## Phase 1 Cleanup Log

- [x] Created this provider-route matrix.
- [x] Classified ambient/Oz cloud agents as hosted cloud features rather than local-first inference surfaces.
- [x] Started visible language cleanup for hosted cloud agent copy.
- [x] Updated hosted credit/upgrade labels in prompt alerts, inline banners, buy-credits banner, model disable tooltips, and first-time cloud agent setup.
- [x] Updated hosted cloud agent tips and comments to avoid presenting Oz/Warp cloud as the default AI path.
- [x] Centralized model picker disable/readiness handling so hosted-plan gates, BYOK setup gaps, and outages render consistently across execution profiles, inline model search, and cloud-agent model menus.
- [x] Audited prompt template/system guidance surfaces; current prompt-template support is local-only and appends Loom-owned contracts after custom text.
- [x] Audited telemetry-facing descriptions; compatibility event names remain internal, while user/log-facing hosted credit and hosted cloud agent language has been cleaned.
- [x] Audit remaining upgrade/credits labels in AI settings and block status surfaces.
- [x] Audit model picker disable reasons for local/BYOK alternatives.
- [x] Audit server API call sites and mark each as inference, persistence, account, artifact, or cloud-agent service.

## Phase 2 Progress Log

- [x] Added a provider readiness section to AI settings that summarizes local models, BYOK providers, CLI providers, and hosted cloud status in one place.
- [x] Renamed the API key fallback control from hosted model fallback to cloud escalation fallback, with copy that calls out BYOK error fallback and hosted credit usage.
- [x] Updated the in-progress fallback banner to name cloud escalation, the selected model when known, the hosted fallback model when known, and hosted credit/provider-processing impact.
- [x] Added a profile-level cloud escalation fallback override. Existing profiles inherit the global setting until the profile switch is changed; main agent requests now send the active profile's resolved fallback policy.
- [x] Kept the global cloud escalation default off by default and made the active profile's resolved setting the value sent to the hosted request path, so fallback requires either an explicit global default or profile override.
- [x] Enriched fallback status provenance so the in-progress banner names the source provider/model, target provider/model, primary-provider-error reason, and hosted credit/provider-processing impact when local model metadata can resolve it.
- [x] Centralized profile fallback-policy resolution and clarified that cloud escalation only gates BYOK/provider fallback; explicitly selected hosted models continue to route through the hosted provider path.
- [x] Added focused readiness state tests for local, BYOK, CLI, hosted, fallback, setup, and hosted-credit messaging.

## Phase 3 Progress Log

- [~] Started helper-surface parity QA by auditing Active AI, Next Command, shared block titles, AM-query prediction, git-writing/code-review helpers, command search, and workflow metadata. These already call `LocalActiveAIConfig` before hosted APIs when a local or native BYOK helper model is configured.
- [x] Added focused Local Active AI request-shaping tests for prompt suggestions, AM-query prediction, code-review content, shared block titles, Next Command, natural-language command search, and workflow metadata.
- [x] Added a provider-neutral local tool capability regression test covering MCP resources/tools, computer-use approval/action tools, orchestration tools, and GitNexus wrappers. Native BYOK derives its provider tool schemas from the same local tool bridge, so local and BYOK remain Loom-mediated instead of provider-specific.
- [x] Audited local subagent startup. `start_agent` requests flow through Loom's local child conversation path, and child panes copy the parent terminal view's active AI profile plus effective base model before the child conversation starts; explicit local harness children keep their harness-specific environment while inheriting the parent's provider selection.
- [x] Added first-class CLI helper routing for Claude Code, Codex, and Gemini CLI. Claude Code helper calls use its documented text-only/scripted mode with tools disabled; Codex helper calls use `codex exec` with read-only sandboxing, no approvals, ephemeral sessions, skipped execpolicy rule loading, a bounded timeout, and the same response contracts as the other helper providers; Gemini helper calls use headless JSON plan mode with a bounded timeout while more autonomous Gemini modes remain deliberate terminal/harness unlocks.
