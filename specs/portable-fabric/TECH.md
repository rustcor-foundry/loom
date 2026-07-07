# Portable Fabric (Premium) -- Technical Plan

## Status

Proposed; gated on the product decision in `PRODUCT.md`. No code is committed by this spec. It records how the bundle drops in so that the Phase-4 seam (`../conductor-first-class-integration/PHASE4-TECH.md`) and any later recall/producer wiring are built endpoint-agnostic.

## Context

Loom already spawns Conductor as `conductor mcp serve` over stdio (see `../conductor-first-class-integration/TECH.md`, goal #2: design the app boundary so later native calls or bundled binaries can replace command-line glue without changing user behavior, and the 2026-05-08 Addendum on the stdio/HTTP surfaces). The portable fabric is that same boundary, pointed at local state instead of a remote host.

Conductor's MCP server already carries the fabric-memory tools (`recall_fabric_memory`, `record_verification`) alongside the orchestration tools. The portable bundle is a `conductor` binary built with the fabric-memory crates (journal, edges, recall, feed, consolidate, invalidate) and configured to a local data directory.

## Proposed changes

1. Bundle a `conductor` binary carrying the fabric-memory crates, shipped with Loom (or downloaded on first enable of the tier). Configure it to a local data dir (`~/.loom/fabric/` or per-workspace `.loom/`).
2. Spawn it over stdio through the existing `TemplatableMCPServerManager`, exactly like the current Conductor MCP preset -- the bundle is just a Conductor whose endpoint is local and whose data dir is the user's machine.
3. Reuse the Phase-4 MCP-call seam. The programmatic tool-call path built for `should_route_to_frontier` (the same path raw `call_mcp_tool` uses, via `reconnecting_peer::call_tool`) is what recall and `record_verification` call. The endpoint is the only variable: remote Conductor vs. bundled Conductor. A small helper (e.g. `conductor::call_conductor_tool(name, args, timeout)`) is the single chokepoint both the central thin client and the portable bundle share.
4. Recall injection mirrors the (deferred) central L1: call `recall_fabric_memory{path, query}` at the request-context build seam and fold the summary into the prompt. Endpoint-agnostic.
5. Verification capture at the command-completion hook (terminal `BlockCompleted` with exit code): classify build/test/lint/verify commands (reuse the agent's verify-command classes) and call `record_verification{path, command, ok, files: []}`. Best-effort, opt-in.
6. Invalidation from Loom's own edits. Loom's edit tools already know the changed paths; feed them to the bundled `fabric-memory-invalidate` on edit / save / local commit. No Gitea Action, no webhook -- Loom owns the edit surface, so invalidation is a local consequence of editing.
7. Tiers. T1 = bundled `conductor` only (journal-only recall, direct-hit invalidation). T2 adds bundled `zeroclaw-gateway` + `gitnexus` + a consolidate tick.

## Why deferring the thin client costs nothing

Items 3-5 are the same code whether Loom points at a remote Conductor (`:8745`) or the bundled one. Building the Phase-4 routing seam now (which is independently justified) lays the chokepoint; if and when portable fabric is greenlit, recall/producer/invalidation slot onto that seam with only the endpoint and data-dir lifecycle as new work.

## Risks and open questions

1. Bundle size and packaging. Shipping `conductor` (+ optionally `zeroclaw-gateway`, `gitnexus`) per platform is real packaging work. Mitigation: T1 is a single binary; treat T2 binaries as an optional download.
2. Data-dir lifecycle. Global (`~/.loom/fabric/`) vs. per-workspace (`.loom/`), migration, and wipe semantics need a concrete design. Default to global with a documented path.
3. T1 recall quality without ZeroClaw. Journal-only recall is leaner than the central ZeroClaw-first path; confirm it is good enough for the solo loop before investing in T2.
4. Inference stays external. The bundle never ships a model; it relies on Loom's provider layer. Make the "no inference bundled" boundary explicit in the UI.

## Tests and validation

1. T1 offline E2E: with no network, run a verify command in a Loom pane -> confirm it is recorded in the local journal -> start a new session -> confirm recall injects the recipe.
2. Invalidation: edit the build manifest -> confirm the affected recipe is invalidated and no longer recalled.
3. Endpoint-agnostic seam: the recall/producer unit tests from the Phase-4 / thin-client work pass unchanged against a bundled-Conductor endpoint (only the endpoint fixture changes).
4. Privacy: assert no outbound network calls from the fabric path in T1.

## Phases (gated on the Decision Gate in PRODUCT.md)

1. Gate: commit to portable fabric as a product direction.
2. T1: bundle `conductor`, local data dir, recall + `record_verification` + edit-driven invalidation over the shared seam, offline.
3. T2: bundle `zeroclaw-gateway` + `gitnexus` + consolidate tick for richer recall and dependency-aware invalidation.
