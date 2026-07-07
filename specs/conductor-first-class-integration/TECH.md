# Conductor First-Class Integration

## Context

This spec implements the behavior in `PRODUCT.md` for Rustcor Conductor, not the public Conductor OSS project. The source reviewed was `the Rustcor Conductor project (separate Rustcor sibling repo)` at commit `1e9cff2`.

Conductor currently ships a Rust MCP stdio server in `crates/conductor_mcp/src/lib.rs`. The server advertises MCP protocol `2024-11-05`, responds to `initialize`, `ping`, `tools/list`, and `tools/call`, and exposes context, provider/session, presence, handoff, and review workflow tools. The dashboard binary exposes `conductor mcp serve` from `crates/conductor_dashboard/src/main.rs`. Configuration defaults to `~/.config/conductor/config.toml`; optional providers include `local`/`wsky`, GitNexus oracle, and inference adapters.

Loom already has the main building blocks for a disciplined integration:

- `app/src/ai/mcp/templatable.rs` - parses and stores templatable MCP server definitions.
- `app/src/ai/mcp/templatable_manager.rs` - owns installed MCP lifecycle, active servers, discovered tools, resources, server state, and error messages.
- `app/src/settings_view/mcp_servers/list_page.rs:1324` - shows the existing GitNexus first-class local tooling card inside MCP settings.
- `app/src/repo_intelligence/gitnexus.rs:301` - models a local provider status object, local guidance, and native wrapper mapping for GitNexus.
- `app/src/ai/agent/api/local_llm.rs:361` - computes local tool capabilities from request context.
- `app/src/ai/agent/api/local_llm.rs:1159` - builds local OpenAI-compatible tool schemas.
- `app/src/ai/agent/api/local_llm.rs:1327` and `:2167` - already expose raw MCP tool calls for local models.
- `app/src/ai/agent/api/local_llm.rs:1852` - exposes the same local tool schemas to native BYOK providers.

The GitNexus lane gives the pattern to reuse, but Conductor should not be another GitNexus card copy. GitNexus is a code-graph provider; Conductor is a coordination fabric over context, presence, claims, handoffs, review evidence, and optional providers.

## Proposed Changes

1. Add a new first-class Conductor integration module:
   - `app/src/orchestration/conductor.rs` or `app/src/conductor_integration.rs`.
   - Keep it separate from `repo_intelligence` because Conductor is not just repo intelligence.
   - Define constants for recognized server names, tool names, config paths, default command shape, and status copy.

2. Model Conductor status explicitly:
   - `ConductorRuntimeStatus`: binary available/missing, resolved path, config path, optional journal path.
   - `ConductorMcpStatus`: not installed, installed stopped, starting, running no tools, running with tool count, failed with message.
   - `ConductorProviderHealth`: best-effort derived state for local/wsky provider, GitNexus oracle, and inference config. Phase 1 can read config only and avoid live provider probes unless probes are cheap and read-only.

3. Detect without side effects:
   - Use `which::which("conductor")` and possibly configured binary path.
   - Read `~/.config/conductor/config.toml` if present.
   - Parse only enough TOML to surface provider/oracle/inference/journal settings.
   - Do not run `conductor mcp serve` during detection.
   - Do not create `~/.conductor/identity.toml` or journal files during detection.

4. Add a built-in MCP template:
   - Server name: `Conductor`.
   - Command: user-resolved `conductor` or absolute binary path.
   - Args: `["mcp", "serve"]`.
   - Description should explain context packs, presence, claims, handoffs, and review evidence.
   - The template should be installed locally only, similar to the GitNexus built-in local option, not through cloud sync.

5. Add Conductor MCP guidance:
   - `conductor::local_agent_usage_guidance(server_name, server_id)`.
   - Mention using `server_id` for raw `call_mcp_tool`.
   - Tell agents to prefer Conductor for `get_repo_card`, `get_working_context`, `get_task_pack`, `actors`, `claims`, `latest_handoff`, `get_review_verdict`, and review workflow.
   - Tell agents to keep using Loom native tools for direct file reads, edits, shell commands, terminal actions, and exact search.

6. Hook guidance into local request context:
   - Extend `build_request_context` in `app/src/ai/agent/api/local_llm.rs` where GitNexus guidance is currently injected.
   - Add Conductor guidance for active MCP servers whose name matches `Conductor` or `conductor_mcp`.
   - Ensure this guidance applies to local OpenAI-compatible and native BYOK paths.

7. Keep phase 1 on raw MCP tools:
   - Do not add Conductor wrapper tools in the first code slice.
   - Raw MCP gives full tool coverage immediately and keeps the permission/result path identical to other MCP calls.
   - Wrapper tools can be a phase 2 follow-up once manual QA proves which calls models struggle to use.

8. Add a Conductor status section to MCP settings:
   - Follow the `render_gitnexus_status_section` pattern, but avoid GitNexus-specific command runner behavior.
   - Show binary/config/MCP/provider summaries.
   - Provide actions:
     - Copy `conductor mcp serve`.
     - Install/add Conductor MCP preset.
     - Restart/enable existing Conductor MCP server if the existing manager exposes the action cleanly.
     - Open/copy config path when available.
   - Do not include in-app journal-writing actions in phase 1.

9. Preserve MCP lifecycle ownership:
   - Use `TemplatableMCPServerManager` for installation/start/stop/discovery.
   - Avoid a second, Conductor-specific stdio client in phase 1.
   - If later phases need lower-latency or richer status, add an internal `ConductorClient` behind the same UX contract rather than bypassing the MCP manager ad hoc.

10. Document source-of-truth boundaries:
    - Add `docs/features/conductor.md`.
    - Update `docs/features/local-ai.md` and `docs/development/changelog.md`.
    - The docs should state that Conductor owns orchestration evidence, Loom owns terminal/tool approval, GitNexus owns code graph, and local AI/BYOK/cloud models consume the same MCP surface.

## Launch Demo Critical Path

The live recording requires the following production path to work end to end:

1. Loom can install the built-in `Conductor` MCP template with `conductor mcp serve`.
2. MCP settings show whether the `conductor` binary, config, and MCP tools are ready without mutating the machine.
3. Local, BYOK/native, and cloud-backed agents receive Conductor-specific MCP guidance in request context.
4. Agents call raw Conductor MCP tools through the same `call_mcp_tool` path as other servers.
5. Conductor journal-mutating tools remain visible tool calls, so `enter`, `claim`, `handoff`, `request_review`, and `exit` can be trusted in a recorded session.
6. The Conductor TUI runs in a normal terminal pane and observes the same journal/provider state that MCP writes.

## End-To-End Flow

```mermaid
sequenceDiagram
    participant User
    participant Settings as Loom MCP Settings
    participant Manager as TemplatableMCPServerManager
    participant Conductor as conductor mcp serve
    participant Agent as Local/BYOK/Cloud Agent

    User->>Settings: Open Conductor integration
    Settings->>Settings: Detect binary and config read-only
    User->>Settings: Add/enable Conductor MCP
    Settings->>Manager: Install/start stdio server
    Manager->>Conductor: conductor mcp serve
    Conductor-->>Manager: tools/list with Conductor tools
    Manager-->>Settings: running with tools
    Agent->>Manager: call_mcp_tool get_task_pack
    Manager->>Conductor: tools/call get_task_pack
    Conductor-->>Agent: structured context pack result
```

## Testing And Validation

1. Unit-test Conductor detection:
   - Missing binary, missing config.
   - Binary found, config missing.
   - Config present with local provider.
   - Config present with wsky/GitNexus/inference settings.
   - Invalid TOML produces an actionable degraded state, not a panic.

2. Unit-test Conductor server-name matching and guidance:
   - `Conductor` and `conductor_mcp` match.
   - Non-Conductor servers do not receive Conductor guidance.
   - Guidance names raw MCP tools and includes `server_id`.

3. Unit-test MCP template generation:
   - Command and args serialize to a valid templatable MCP server.
   - Absolute binary paths with spaces serialize correctly.
   - No secrets from config are copied into the template.

4. Extend local model context tests:
   - An active Conductor MCP server adds guidance to request context.
   - The raw `call_mcp_tool` schema remains available.
   - No Conductor wrapper tools appear in phase 1.

5. UI smoke/manual QA:
   - Fresh machine state: Conductor missing state is understandable.
   - Installed Conductor: config path and command guidance render.
   - Add/enable server: tools are discovered.
   - Tool call: `get_repo_card` works from a local AI/BYOK model through `call_mcp_tool`.
   - Mutation tool call: `claim` or `handoff` is visible as an MCP tool call before execution.
   - Broken config/provider: status card degrades gracefully.

6. Commands before commit:
   - `cargo fmt --check`
   - `cargo check -p warp`
   - Focused unit tests for the new Conductor module and local LLM context injection.
   - `cargo clippy -p warp --lib --tests -- -D warnings` if the touched surface stays within the app crate.

## Risks And Mitigations

1. Risk: treating Conductor as a generic preset hides its safety model.
   Mitigation: first-class status section, docs, and agent guidance.

2. Risk: detection accidentally mutates Conductor state.
   Mitigation: phase 1 detection is path/config-read only; no subprocess probes except optional `--version` if added later and proven read-only.

3. Risk: agents overuse Conductor for direct file work.
   Mitigation: prompt guidance explicitly keeps file reads/edits/search on Loom native tools.

4. Risk: journal-writing tools are called invisibly.
   Mitigation: keep all Conductor actions on the normal MCP tool-call path and avoid wrappers until we know the safe UX.

5. Risk: Conductor provider failures look like Loom failures.
   Mitigation: separate Conductor MCP health from optional provider health.

## Phases

1. Phase 1: first-class detection, MCP preset, status card, docs, and raw MCP guidance.
2. Phase 2: friendly wrappers for stable read/analysis calls such as `get_repo_card`, `get_working_context`, `get_task_pack`, `actors`, `claims`, and `get_review_verdict`.
3. Phase 3: visible presence/journal surfaces in Loom, such as active actors and claim warnings in repo-aware contexts.
4. Phase 4: deeper orchestration handshake with Loom-native subagents, only after permission parity and manual QA.


---

## Addendum (2026-05-08)

Two facts about the upstream Conductor surface that postdate this spec:

1. **Conductor MCP is now reachable over HTTP+SSE** in addition to stdio. `conductor mcp serve --transport sse --bind conductor.localhost:8745` exposes the Streamable HTTP variant: a single `POST /mcp` endpoint with `Mcp-Session-Id` header propagation. Phase 1’s built-in MCP preset stays on stdio (the local agent integration path the rest of this spec describes); future remote scenarios — ZeroClaw, cross-host fabric tools — can target the HTTP endpoint directly without going through Loom.

2. **Conductor’s Phase 7 ships three escalation tools**: `should_escalate` (policy verdict), `get_escalation_package` (compact DeepPack handoff), and `record_frontier_escalation` (audit callback). All three are exposed identically on stdio and HTTP. These are the surface Loom’s Phase 4 — automatic frontier routing — consumes. See `PHASE4-TECH.md` in this directory for the design.
