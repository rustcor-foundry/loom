# Phase 4: Automatic Frontier Routing

Implements the next slice of Conductor integration on top of the Phase 1 plumbing already shipped on Loom `main`. Phase 1 made Conductor visible as an MCP server with raw tool access. Phase 4 adds **automatic provider-selection routing** so the user does not have to invoke `should_escalate` by hand.

## Status & priority (2026-06-20)

**This is the do-now slice of the Loom x fabric story.** Phase 4 (BYOK auto-escalation) is a Loom-native provider-routing feature: it asks Conductor whether to escalate and, if so, routes to a configured BYOK frontier provider. It is memory-independent -- it does not depend on fabric-memory recall or verification -- so it is worth building regardless of the rest of the fabric integration, and it is the one piece committed to now.

The broader plan to wire Loom as a thin client of the central fabric's verified memory (`recall_fabric_memory` / `record_verification` against a remote Conductor) is deferred as low-leverage (see `LOOM-INTEGRATION-PLAN.md` in the `rustcor-foundry` repo). Where deep memory integration earns its keep is the portable fabric premium tier (`../portable-fabric/PRODUCT.md`), which bundles the memory loop into Loom to run offline. The MCP-call seam built below is exactly what that bundle reuses -- only the Conductor endpoint changes -- so building it now is not throwaway work.

## Context

Conductor exposes three Phase 7 MCP tools (now also reachable over HTTP+SSE on `conductor.localhost:8745` per `rustcor/conductor#2`):

| Tool | Purpose |
|------|---------|
| `should_escalate` | Returns `{escalate, auto_escalate, reason, risk, frontier_model}` for a session. |
| `get_escalation_package` | Returns a compact `DeepPack` payload to hand to a frontier model. |
| `record_frontier_escalation` | Journals the completed runtime result for audit. |

Conductor’s `[escalation].auto_escalate` config flag is the policy hook. When set, an external runtime (Loom) is expected to query `should_escalate` before each provider-selection round and route to the configured BYOK frontier provider when the verdict says yes.

## Hook point

`app/src/ai/agent/api/impl.rs::generate_multi_agent_output` is the existing chain:

```rust
local_llm::try_generate_multi_agent_output(&params)        // 1. local Ollama / llama.cpp
  ?? subprocess_llm::try_generate_multi_agent_output(...)  // 2. Codex / Claude Code / Gemini
  ?? native_provider_llm::try_generate_multi_agent_output  // 3. direct BYOK
  ?? hosted_cloud_path                                      // 4. Loom-hosted credits
```

Phase 4 inserts a Conductor probe **before** step 1. When the probe says \"escalate,\" the chain is reordered to try BYOK first.

## Proposed design (v1)

### 1. New module: `app/src/orchestration/conductor_routing.rs`

A single `pub async fn should_route_to_frontier(params: &RequestParams) -> EscalationDecision` that:

- Returns `EscalationDecision::SkipUnconfigured` when there is no active Conductor MCP server, no resolvable repo path, or Loom’s `[conductor].follow_auto_escalate` is false (default false).
- Otherwise issues a `tools/call should_escalate` to the Conductor MCP server through the existing `TemplatableMCPServerManager` (the same path raw `call_mcp_tool` uses).
- Maps the response to `EscalationDecision::Route { reason, frontier_model_hint }` or `EscalationDecision::StayLocal { reason }`.
- Has a 500ms timeout — Conductor must not slow down a normal local round if it stalls.

### 2. Loom config opt-in

Add a `[conductor]` section to Loom’s user settings:

```toml
[conductor]
follow_auto_escalate = false
mcp_timeout_ms = 500
record_frontier_calls = true
```

`follow_auto_escalate = true` is the explicit opt-in. Loom does not honor Conductor’s `[escalation].auto_escalate` blindly because Loom is the runtime that pays for BYOK calls — the local user must consent at the Loom level too.

### 3. Dispatcher reorder

```rust
pub async fn generate_multi_agent_output(...) -> Result<ResponseStream, _> {
    if let EscalationDecision::Route { .. } = conductor_routing::should_route_to_frontier(&params).await {
        if let Some(stream) = native_provider_llm::try_generate_multi_agent_output(&params).await {
            schedule_record_frontier_escalation(&params, ...);
            return Ok(stream.take_until(cancellation_rx).boxed());
        }
    }
    if let Some(stream) = local_llm::try_generate_multi_agent_output(&params).await { ... }
    if let Some(stream) = subprocess_llm::try_generate_multi_agent_output(&params).await { ... }
    if let Some(stream) = native_provider_llm::try_generate_multi_agent_output(&params).await { ... }
    // hosted cloud fallthrough
}
```

### 4. Audit callback

After a BYOK round triggered by an escalation completes, invoke `record_frontier_escalation` so Conductor’s journal has a `FrontierEscalation` event for the run. Phase 4 v1 fires this for *every* `native_provider_llm` round that was selected via the Conductor probe; v2 can refine to fire only after the stream completes successfully.

### 5. What we explicitly do NOT do in Phase 4 v1

- **Synthesize Conductor sessions on Loom’s behalf in a stateful way.** `should_escalate` takes a `session` field. Loom does not have Conductor session UUIDs. v1 passes a synthetic session shape with `id = UUIDv5 from conversation_id`, `repo = workspace_root`, `host = local hostname`. Conductor returns whatever its policy says given those caller-supplied facts; richer state plumbing is Phase 5.
- **Real-time risk/confidence telemetry.** Conductor’s policy has `on_low_confidence` and `on_risk` thresholds. With synthetic sessions those signals are flat. v1 effectively reduces to: \"if Conductor says auto_escalate is on AND its default policy fires, route to BYOK.\" Phase 5 plumbs richer signals.
- **Replace the existing chain.** v1 only *prepends* a BYOK attempt when escalation is requested. If BYOK is unavailable or fails, the existing chain still runs.

## Tests

Unit tests in `conductor_routing.rs`:

1. `should_route_to_frontier` returns `SkipUnconfigured` when `follow_auto_escalate` is false.
2. Returns `SkipUnconfigured` when no active Conductor MCP server is registered.
3. Returns `Route` when MCP responds with `escalate=true, auto_escalate=true`.
4. Returns `StayLocal` when MCP responds with `escalate=false`.
5. Times out cleanly at the configured `mcp_timeout_ms`.

Integration: hand-test by running `conductor mcp serve` (Phase 6 escalation policy with `auto_escalate = true`), launching Loom with `[conductor].follow_auto_escalate = true`, sending an agent prompt, and confirming the request goes through `native_provider_llm` with a `FrontierEscalation` journal event landing in `~/.conductor/journal/`.

## Risks

1. **Probe latency.** A round-trip MCP call before every agent turn adds latency. Mitigated by the 500ms hard timeout and the default-off opt-in.
2. **BYOK key absence.** If `follow_auto_escalate` is on but no native BYOK provider is configured, the dispatcher falls through to the existing chain.
3. **Conductor down.** If Conductor MCP isn’t running, the probe fails fast.
4. **Synthetic session noise.** Conductor’s journal will accumulate escalation events from Loom-synthesized session IDs that don’t match any real Conductor session. v1 accepts this; Phase 5 unifies the session model.

## Phase 5 follow-ups (out of scope)

- Loom calls Conductor’s `enter` / `claim` / `handoff` to make Loom conversations visible as Conductor sessions.
- Surface escalation verdicts in Loom UI.
- Stream `record_frontier_escalation` audit details into Loom’s settings panel.
