# Conductor First-Class Integration

## Summary

Loom should integrate Rustcor Conductor as a first-class local orchestration fabric. The first shipped version should make Conductor easy to detect, configure, start, and use through MCP, while preserving Loom's existing agent tools, permission model, local-first privacy guarantees, and normal terminal workflow.

## Problem

Conductor is not just another MCP preset. In the Rustcor Gitea repo (the Rustcor Conductor project, reviewed at `1e9cff2`), Conductor owns context packs, workspace presence, claims, handoffs, journal evidence, review gates, provider state, and a TUI/MCP split over one engine. If Loom treats it as a generic gallery entry, users get tools but miss the product value: visibility, status, trust, and safe orchestration across agents.

## Goals

1. Make Conductor feel built into Loom, not pasted into MCP settings.
2. Use Conductor MCP as the first protocol surface, but design the app boundary so later native calls or bundled binaries can replace command-line glue without changing user behavior.
3. Preserve one source of truth: Conductor owns orchestration context, presence, claims, handoffs, and review evidence; Loom owns terminal UI, local model execution, and tool approval.
4. Keep all setup, startup, mutation, and external-provider behavior explicit, visible, cancellable where possible, and local-first.
5. Make the launch workflow production-real: multiple live agents can coordinate through Conductor in Loom panes while the Conductor TUI shows real actors, leases, journal events, and review state.

## Non-Goals

1. Do not fork or vendor Conductor code into Loom in the first slice.
2. Do not replace Loom's native local tools, GitNexus wrapper tools, file search, terminal execution, or subagent runtime with Conductor.
3. Do not auto-start Conductor, auto-create claims, auto-write to the journal, or auto-run providers when the user opens a workspace.
4. Do not expose high-impact Conductor actions as free-form autonomous behavior without Loom's normal MCP tool approval path.
5. Do not require wsky-ai-control, GitNexus, Hermes, or other Rustcor services to be running for Loom itself to remain usable.

## Figma

Figma: none provided.

## Behavior

1. Loom exposes a first-class "Conductor" integration area in the local tooling or MCP settings experience. The area is visually grouped with other local-first tooling such as GitNexus, but it is labeled as an orchestration fabric rather than a generic MCP server.

2. The Conductor area shows a clear local status model:
   - Not installed or binary not found.
   - Installed but not configured.
   - Config found.
   - MCP server installed in Loom but stopped.
   - MCP server starting.
   - MCP server running with discovered tools.
   - MCP server failed, with the short failure message.
   - Optional providers degraded, such as wsky unavailable, GitNexus oracle unavailable, or inference disabled.

3. Loom detects Conductor without mutating the machine. Detection may inspect common command names such as `conductor`, configured binary paths, and known config paths such as `~/.config/conductor/config.toml`; detection must not run `conductor mcp serve`, create a journal, start providers, or write an identity file.

4. When Conductor is missing, Loom presents setup guidance as copyable commands or links to local docs. It must not install packages, clone repositories, or build Conductor unless the user explicitly chooses a future install flow.

5. When Conductor is installed, Loom can add a built-in Conductor MCP server entry without requiring pasted JSON. The default server command should be equivalent to `conductor mcp serve` and should run over stdio. If the binary path is not on `PATH`, the UI lets the user set or browse to the binary path before enabling the server.

6. The Conductor MCP entry is local-only by default. It is not synced through Loom cloud or exposed as a team-shared server unless the user explicitly chooses an export/share path in a later feature.

7. Loom surfaces the Conductor config path and journal path when it can determine them. These paths are shown for transparency and troubleshooting. Loom must not show raw journal contents, source snippets, context-pack payloads, or secrets in ordinary settings UI.

8. When Conductor MCP is running, local AI, BYOK/native providers, and cloud-backed agents see Conductor tools through the same MCP context path. The model should be guided to use Conductor for context packs, presence, claims, handoffs, review verdicts, and orchestration state, while continuing to use Loom native tools for direct file reads, edits, shell commands, and normal terminal work.

9. Conductor tools are grouped into capability families for user understanding:
   - Context: `get_repo_card`, `get_working_context`, `get_task_pack`.
   - Session/provider visibility: `list_sessions`, `list_hosts`.
   - Presence and coordination: `enter`, `actors`, `claims`, `latest_handoff`, `claim`, `release`, `handoff`, `exit`.
   - Review workflow: `get_review_verdict`, `submit_handoff`, `request_review`.

10. Loom may expose friendly wrapper names for high-confidence Conductor tools, but only after raw MCP usage is working. Wrapper calls must still route through the MCP tool-call action, preserve the Conductor server id, and return through normal Loom result rendering and approvals.

11. Any Conductor tool that writes to the journal or changes coordination state is treated as a meaningful local action. At minimum, `enter`, `claim`, `release`, `handoff`, `submit_handoff`, `request_review`, and `exit` must be visible as tool calls and must not be silently synthesized by prompt guidance alone.

12. Read-oriented Conductor calls such as context packs, sessions, hosts, actors, claims, latest handoff, and review verdict lookup may be described as read/analysis tools, but Loom should still show their source server and arguments in the normal MCP tool UI.

13. If Conductor returns a structured tool error, Loom surfaces the error text and keeps the conversation usable. Known categories such as invalid repository path, provider unavailable, and execution failure should remain distinguishable in the user-visible result.

14. If Conductor MCP starts but discovers zero tools, Loom shows a "running, no tools discovered" state and offers restart/copy diagnostic actions. It should not claim that Conductor is usable until tools are actually discovered.

15. If Conductor is configured for optional providers but those providers are down, Loom does not treat Conductor as entirely broken. The UI should explain that Conductor is available with degraded context or provider data.

16. If the active Loom terminal is in a local git repo, Conductor actions that accept a path should default to that repo path when the model or user omits a path. If no local repo can be determined, Loom guidance should ask the user/model to provide a path instead of guessing.

17. Conductor must not replace GitNexus in Loom. GitNexus remains the code-graph provider; Conductor may call or summarize GitNexus-backed context through its own configured oracle, but Loom should still expose GitNexus directly when installed.

18. Conductor must not replace Loom subagents in the first slice. Loom-native subagents remain the internal local child-agent lane. Conductor becomes a coordination and evidence fabric that can observe and guide agents, with deeper runtime integration considered only after MCP behavior is stable.

19. Loom should not auto-enter a repo as an actor on app startup. A future "join this repo with Conductor presence" control may call `enter`, but the user must see the intent and repo first.

20. Claim leases are advisory in Loom. When Conductor reports overlapping claims, Loom may warn the user or model, but it must not block native file edits unless a later explicit hard-lock mode is designed.

21. Conductor setup and status must work without a hosted account. All essential behavior belongs to local settings and local secure storage, not cloud account state.

22. The first manual QA path should include: configure Conductor, start MCP, verify tools are discovered, fetch a repo card, fetch a working context, enter a repo, create and release a path claim, submit a handoff, request a review verdict, stop/restart the MCP server, and confirm degraded-provider states are understandable.

23. Documentation must describe the relationship between Loom, Conductor, GitNexus, wsky-ai-control, Hermes, and local AI. It should explicitly say which system owns which truth so users and future agents do not duplicate state.

24. The integration is complete for phase 1 only when a user can enable Conductor from Loom, see whether it is healthy, and let agents use its MCP tools without hand-editing JSON.

## Launch Demo Readiness

The target launch recording is a real 90-second workflow, not a simulation:

1. Loom opens with panes for Codex, Claude Code, Aider, and the Conductor TUI.
2. Codex works on tests in `crates/conductor_journal`.
3. Claude Code refactors `crates/conductor_presence` around a lease API.
4. Aider updates README/status documentation.
5. Conductor TUI shows all three actors with live presence and non-overlapping claim leases.
6. Agents record journal evidence and handoff summaries.
7. A review gate verdict appears from Conductor evidence.

The product is ready for this recording only when those events are driven by real Loom panes, real
agent/tool invocations, real Conductor MCP calls, and real Conductor journal state. Hard-coded output,
mock actors, fake leases, or pre-rendered review results do not satisfy the launch bar.
