# Portable Fabric (Premium)

## Status

Proposed. Gated on a product-direction decision (see Decision Gate below). This spec captures the design now so that the seam work done for Phase 4 (`../conductor-first-class-integration/PHASE4-TECH.md`) is built with the portable tier in mind. It is the standalone counterpart to Rustcor's central AI Fabric; the central plan of record is `LOOM-INTEGRATION-PLAN.md` in the `rustcor-foundry` repo.

## Summary

Loom can ship as a portable, standalone fabric: the verification-memory loop -- recall, verification capture, and self-invalidation -- bundled into Loom and running entirely on the user's machine, offline, with no central Rustcor host. The pitch is a premium tier: "the coding terminal that learns your codebase, no server required."

Every coding agent is a tight read -> edit -> run -> observe -> fix loop. That loop is commodity; every agent does it. What almost none do is remember what was verified and forget it the moment the code changes. That self-invalidating, code-anchored memory is the differentiator. Loom already owns the loop (panes, terminal exec, edit tools, local/BYOK model routing). The portable fabric adds the one thing that is hard to copy: durable memory across the loop that stays honest.

## Problem

Loom's BYOK and local-model paths make it a strong solo coding terminal, but every session starts cold. The model re-derives how to build, test, and verify the repo each time; nothing carries the fact that `cd rust-src && cargo check` passed yesterday, and nothing forgets it when the build config changes. Bolting Loom onto the central fabric as a thin client (calling a remote Conductor's `recall_fabric_memory`) is low-leverage for a power dev who already knows their repo and pays for their own BYOK calls -- and it needs an always-on server. The value of verified memory is highest when it is local, private, and self-contained, which is exactly what a portable bundle delivers.

## Relationship to the rest of the Loom x fabric work

1. BYOK auto-escalation ships first and is independent. Loom's Phase-4 automatic frontier routing (`../conductor-first-class-integration/PHASE4-TECH.md`) is a Loom-native provider-routing feature. It is memory-independent and worth building regardless of whether the portable fabric is ever built. It is the one piece of this story committed to now.
2. Thin-client wiring to the central fabric is deferred. Making Loom a remote consumer/producer of a central Conductor's verified memory is shelved as low-leverage (see the foundry plan of record). The portable fabric is where deep memory integration earns its keep -- single-user, offline, owned by the user.
3. The seams are shared. The MCP-call seam built for Phase-4 routing, and the recall/producer wiring the deferred thin client would have used, are byte-identical to what the portable fabric needs -- only the Conductor endpoint changes (a bundled local binary instead of a remote host). Nothing is wasted by deferring the thin client; that work is the portable-fabric work, with a payoff.

## Goals

1. Make Loom + bundled binaries an offline, single-machine verified-memory loop: recall on read, verification capture on observe, self-invalidation on edit -- no central host, no account.
2. Reuse, do not rebuild. Use the same MCP tool names (`recall_fabric_memory`, `record_verification`) and the same call seam as the central path; only the Conductor endpoint changes.
3. Keep memory honest automatically: edits invalidate affected recipes as a consequence of editing, so recall never serves stale advice.
4. Treat it as a deliberate premium bet: binary bundling, packaging, and a local data-dir lifecycle -- not a casual slice.
5. Local-first and private by construction: nothing leaves the machine; this is the most sovereign tier Loom can offer.

## Non-Goals

1. Do not bundle heavy local inference. Inference stays on Loom's existing provider layer (local model, BYOK, or a user-pointed endpoint). The fabric remembers; it does not infer.
2. Do not bundle the central fabric's multi-agent orchestration, presence, claims, or cross-host coordination. Those are the central fabric's team-coordination value. Portable is single-user.
3. Do not depend on a hosted account, wsky-ai-control, or any always-on Rustcor service.
4. Do not replace Loom's native edit / terminal / search tools. The fabric observes and feeds them; it does not own the edit surface.
5. Do not auto-enable. The tier and its data directory are explicit user choices.

## Tiers

Ship the smallest first.

- T1 -- minimal (the tight loop). A single bundled `conductor` binary. Recall is journal-only (the clean, invalidation-filtered recall already shipped works with no ZeroClaw). Invalidation is direct-hit (the changed file's own recipes; no dependency graph). Inference is whatever Loom is already configured with. One binary turns Loom into "read -> edit -> run -> observe -> fix that remembers what passed," fully offline.
- T2 -- full. Adds a bundled `zeroclaw-gateway` (semantic / full-text recall) and `gitnexus` (dependency-aware, blast-radius invalidation), plus a periodic consolidate tick (per-repo playbooks). Richer recall and smarter invalidation, at the cost of more bundled binaries.

## Behavior

1. The portable fabric is an opt-in tier. When enabled, Loom spawns a bundled `conductor` over stdio (the same transport as the existing MCP preset) pointed at a local data directory (`~/.loom/fabric/` by default, or a per-workspace `.loom/`).
2. Recall on read. At the start of an agent turn, Loom calls `recall_fabric_memory{path, query}` against the bundled Conductor and injects the returned summary into context -- prior verified recipes, so the session starts smarter. Empty or failed recall is a no-op.
3. Verification capture on observe. When a build/test/lint/verify command completes in a Loom pane, Loom calls `record_verification{path, command, ok, files}` so the local journal records what passed. File-less verifications are fine -- the fabric judge anchors them to the build manifest.
4. Invalidation on edit. Because Loom owns the edit surface, it feeds the changed paths to the bundled invalidate step on edit / save / local commit. Recall stays fresh as a consequence of editing -- no webhook, no CI, no runner. (This is cleaner than the central model, which needs a push-triggered Action, and is only possible because Loom sees every edit.)
5. Offline and private. Everything runs against the user's machine. No data leaves; no central host is contacted for memory.
6. User owns the data. The data directory is visible, documented, and removable. Wiping it resets memory with no side effects elsewhere.

## Loop mapping

| Step | Loom (native, already there) | Fabric (bundled) |
|------|------------------------------|------------------|
| read | file read / search | `recall_fabric_memory` -> prior verified recipes injected (start smarter) |
| edit | edit tools | edit events -> invalidate affected recipes (keep memory honest) |
| run | terminal exec | -- |
| observe | command completion (exit code) | `record_verification` -> local journal + edge (remember what passed) |
| fix | model loop | recall + invalidation keep priors fresh, never stale |

## Decision Gate

Commit to the portable fabric as a product direction before building the wiring. The Phase-4 BYOK routing work proceeds regardless; the recall/producer/invalidation wiring and the binary bundling are worth building only once portable fabric is a committed product goal. Until then this spec stands as the design of record so the Phase-4 seam is built compatibly.
