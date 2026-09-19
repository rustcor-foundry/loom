# Loom Orchestration Roadmap

Loom is now the product name for this local-first agentic terminal fork. This
planning note tracks the longer orchestration direction without treating Loom as
a separate future application.

## Direction

Loom should become the local control surface for serious agent work:

- Local-first inference by default, with explicit BYOK/CLI/cloud escalation.
- Multiple first-class agent panes that can coordinate without stepping on each
  other.
- MCP-native access to local services such as Conductor and GitNexus.
- Visible claim leases, handoffs, journal evidence, and review gates for
  production multi-agent work.
- Browser and computer-use tools that stay behind Loom permission controls.
- Gitea-backed development and CI/CD, with GitHub metadata retained only as an
  optional mirror/build lane.

## Current Foundation

Loom already owns the terminal UI, panes, settings, profiles, local/BYOK/cloud
model routing, CLI backend routing, MCP presets, and client-side tool approval
path. The current work should keep improving those native paths rather than
building a parallel orchestrator around them.

## Key Integrations

### Conductor

Conductor is the local orchestration fabric. Loom should use it for repo cards,
working context, task packs, actor presence, claim leases, handoffs, journal
evidence, and review verdicts. State-changing Conductor actions remain visible
MCP tool calls or explicit Loom controls.

### GitNexus

GitNexus is the repo-intelligence provider. Loom should use it for indexed
repositories, related-code lookup, symbol context, impact analysis,
execution-flow analysis, file history, commit analysis, and branch comparison.
Indexing and other mutating commands stay behind visible controls and
confirmation.

### RustyKey

RustyKey is the fleet, identity, audit, and remote-access control plane.
Loom should consume RustyKey through its existing MCP, managed-SSH, and
later managed-RustDesk surfaces before introducing larger native client
abstractions. The first priority is not a heavyweight fleet pane; it is
host-aware operator UX, launcher flows, and agent context that make the
existing RustyKey platform capabilities useful inside Loom. RustyKey should
also stay authoritative for canonical host metadata, tags, service discovery,
and derived capability summaries so Loom can consume host context packs
instead of building a competing fleet model.

### CLI Agents

Claude Code, Codex, Gemini CLI, Aider, and similar tools should be treated as
local execution backends or terminal harnesses. Low-trust helper calls stay
bounded and read-only where possible. Higher-trust autonomous modes should be
launched through visible terminal or harness controls where the user can observe
and stop them.

## Production Demo Target

The launch-quality multi-agent demo should be real, not simulated:

1. Open Loom split into multiple panes.
2. Run separate Codex, Claude Code, and Aider tasks.
3. Show Conductor TUI in another pane with actor presence and claim leases.
4. Let agents write journal evidence and request review gates.
5. End with structured handoff summaries and review verdicts.

## Phases

### Phase 1 - Local-First Surface

- Complete Loom branding and docs cleanup.
- Keep local AI and BYOK paths account-free.
- Keep hosted cloud paths available as explicit escalation choices.
- Remove dead hosted signup/referral surfaces from settings.

### Phase 2 - Tool Parity

- Preserve one Loom-owned tool contract across local, BYOK, cloud, CLI, and MCP
  model paths.
- Keep computer/browser use behind normal capability gates and approvals.
- Ensure Full Terminal Use and helper surfaces can use local and BYOK models.

### Phase 3 - Coordination

- Promote Conductor from MCP preset to first-class local coordination surface.
- Show actor/presence/lease/journal status in Loom where it helps users steer
  work.
- Keep all coordination writes auditable and cancellable.

### Phase 4 - Repo Intelligence

- Harden GitNexus setup, status, and wrapper tools.
- Add richer readiness messages and timeout behavior for indexing.
- Feed GitNexus results into agent context without replacing Loom's native file
  and terminal tools.

### Phase 5 - Sharing

- Build Network Shares as a local filesystem-backed sharing surface for SMB,
  NFS, mapped drives, and host-mounted folders.
- Borrow the useful Loom Drive concepts: shared objects, searchability, AI
  context, and clear provenance.
- Keep cloud sync optional and separate from default AI execution.

### Phase 6 - Portable Fabric (Premium, Gated)

- Offer a premium, standalone tier: bundle the verification-memory loop (recall, verification capture, self-invalidation) into Loom so the read -> edit -> run -> observe -> fix loop remembers what passed and forgets it when code changes, fully offline with no central host.
- Reuse the Conductor MCP boundary and the BYOK call seam; only the endpoint changes (a bundled local `conductor` instead of a remote host).
- Gated on a product-direction decision. See ../../specs/portable-fabric/PRODUCT.md and ../../specs/portable-fabric/TECH.md. The BYOK auto-escalation work (../../specs/conductor-first-class-integration/PHASE4-TECH.md) proceeds independently.

## Non-Goals

- Do not silently run mutating setup or indexing commands.
- Do not make cloud inference the hidden default.
- Do not replace Loom's approval path with provider-specific tool permissions.
- Do not rely on hosted account state for local AI, BYOK, CLI, or MCP-backed
  work.
