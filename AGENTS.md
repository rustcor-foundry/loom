<!-- rustcor-ai-rails:start -->
<!-- rustcor-ai-rails:v1 -->
# AI entry contract

This is the first instruction file for AI work in **rustcor/loom**. Read it before planning or editing. Then read the README, the nearest nested `AGENTS.md`, relevant architecture/decision documents, and the CI workflows that govern the area being changed.

## Repository profile

- Build surfaces detected: Cargo.toml, app/Cargo.toml
- Gitea workflow authority: ci.yml, release-build.yml
- Primary risk focus: prompt/tool boundaries, workspace isolation, evidence integrity, concurrency, and escalation behavior

If a listed surface is generated, vendored, upstream-owned, platform-specific, or only a scaffold, determine that from repository evidence before changing it. Never assume every manifest belongs to one build.

## Engineering rails

### Architecture

- Keep one coherent responsibility per module. Do not combine transport, authorization, persistence, orchestration, rendering, and platform execution merely because an existing file already handles the feature.
- Treat 800 production lines as a review signal. At 1,500 production lines, do not add another responsibility without explicit justification. Prefer extracting a coherent seam, while keeping the requested change scoped.
- Reuse typed domain concepts; do not create parallel stringly typed status, phase, action, or error vocabularies.
- Keep adapters thin and business rules independently exercisable. Do not perform unrelated rewrites.

### Boundary safety

- Treat disk formats, network/IPC messages, environment and CLI input, webhooks, database rows, hardware responses, and model/tool output as untrusted.
- Validate lengths, tags, versions, ranges, identities, and state transitions. Unknown variants fail explicitly.
- Do not use panic paths, unchecked indexing, `unwrap`, or `expect` on externally influenced production data. Return typed, contextual errors.
- Keep blocking filesystem/process/device work off async executor threads unless a dedicated blocking contract exists.
- Security-sensitive work must consider replay, concurrency, idempotency, authorization scope, secret disclosure, downgrade behavior, and auditability. Document every unsafe invariant adjacent to the unsafe block.

### Evidence-driven tests

- Each test protects a named invariant, failure mechanism, compatibility contract, or regression.
- Prefer property, state-machine, fuzz, mutation, differential, and boundary tests when they expose more behavior than example enumeration.
- Avoid broad snapshots or exhaustive response/presentation assertions unless that shape is the supported contract.
- Coverage percentage and test LOC are diagnostic data, not targets. Never weaken, skip, or delete a meaningful test to make a change pass.

### Verification and claims

- Existing CI and documented workflows are the executable source of truth. Establish a relevant baseline when practical; run narrow checks while iterating, then applicable format, lint, build, and test gates.
- Never invent a command or claim an unrun check passed. Report platform/dependency blockers precisely.
- Use maturity terms literally: prototype, tested, production-hardened, and formally verified are distinct evidence levels.
- Completion reports name changed behavior, protected invariants, commands run with results, and remaining risks or unverified surfaces.

Repository-specific instructions below may strengthen this contract. They must not silently weaken it.
<!-- rustcor-ai-rails:end -->

# Loom - Codex Guidance

This file is loaded automatically at the start of every Codex session.

## Branch

All Loom product work lives on `main` in the local Gitea repo
(public mirror at github.com/rustcor-foundry/loom). `master` is reserved
as the upstream open-source base reference. Never commit Loom product work
directly to `master`.

## Normal development

For ordinary Loom work, stay on `main` and update from the local Gitea repo.
Do not fetch or merge upstream as part of normal feature or bugfix work.

```powershell
git status --short --branch
git pull --ff-only origin main
```

## Weekly upstream intake

Public upstream updates usually land on Thursday. Plan the Loom intake pass for
Friday, using the dedicated upstream process rather than ad hoc merges.

The intake script refreshes the local `upstream/master` tracking ref directly
from the public Warp repo (`https://github.com/warpdotdev/warp.git`) before it
analyzes changes. An `upstream` remote is optional.

Curate narrowly: skip generic Warp-only product growth behavior by default.
Prefer upstream changes that clearly matter to Loom local AI/tooling,
security, stability, packaging, intake/build infrastructure, or useful UI/UX
fixes and improvements. Do not pull Warp branding, promo, billing, signup, or
hosted-growth surfaces; treat hosted/cloud ambient-agent changes as reference
material unless they directly affect a Loom surface we still rely on.

```powershell
git status --short --branch
git pull --ff-only origin main
ops\upstream-intake\intake_report.ps1 -UseUpstreamBaseline -UpstreamBaselineRef <last-reviewed-upstream-sha>
```

Use [ops/upstream-intake/README.md](ops/upstream-intake/README.md) for the full
process. Create a temporary curated work branch only after the approved commits
or Loom-specific adaptations are clear.

Normal weekly intake should be incremental: compare the newest fetched
`upstream/master` against the last promoted intake report's upstream SHA. Do not
re-review older upstream commits unless the current weekly diff touches the same
files as an open deferral or follow-up.

See [docs/development/changelog.md](docs/development/changelog.md) for a record
of what we've changed and why.

## What we've built (our additions)

Full details in [docs/development/changelog.md](docs/development/changelog.md). Quick reference:

| Feature | Entry point | Model prefix |
|---------|------------|-------------|
| Ollama | `app/src/ai/agent/api/local_llm.rs` | `ollama:<model>` |
| llama.cpp | `app/src/ai/agent/api/local_llm.rs` | `llama.cpp:<model>` |
| Generic OpenAI-compat | `app/src/ai/agent/api/local_llm.rs` | `local:<model>` |
| Codex CLI | `app/src/ai/agent/api/subprocess_llm.rs` | `Codex[:<model>]` |
| Codex CLI | `app/src/ai/agent/api/subprocess_llm.rs` | `codex[:<model>]` |

## High-conflict files during upstream intake

These files are touched by both us and upstream. Review carefully when
cherry-picking or adapting upstream changes:

- `app/src/settings/ai.rs` - we added `local_ai_*` settings and rewrote `is_any_ai_enabled()`
- `app/src/settings_view/ai_page.rs` - we added `LocalAIWidget` CLI detection and changed API key gating
- `app/src/ai/agent/api/impl.rs` - we added two dispatch blocks (local_llm, subprocess_llm)
- `app/src/ai/llms.rs` - we added local-first provider metadata, readiness, and fallback routing
- `app/src/ai/mcp/mod.rs` - we added local tool and GitNexus wrapper exposure
- `app/src/ai/execution_profiles/` - we changed provider/model gating and local-first defaults
- `app/src/terminal/view/ambient_agent/` - we changed model picker/provider parity behavior
- `crates/onboarding/src/slides/intro_slide.rs` - we added "Continue without account" link

## New files we own (no upstream conflict risk)

- `app/src/ai/agent/api/local_llm.rs`
- `app/src/ai/agent/api/subprocess_llm.rs`
- `app/src/orchestration/conductor_routing.rs`
- `docs/`
- `ops/upstream-intake/`
- `script/loom/`
- `script/sync-upstream`

## Docs

User-facing feature docs are in `docs/features/`. Keep them updated when behaviour changes:

- [docs/features/local-ai.md](docs/features/local-ai.md)
- [docs/features/cli-backends.md](docs/features/cli-backends.md)
- [docs/features/account-free-ai.md](docs/features/account-free-ai.md)

Add an entry to [docs/development/changelog.md](docs/development/changelog.md) for every meaningful change.

## Building

```bash
# Close Loom first - the running process locks the binary
cargo build -p warp
```

Build takes ~5 minutes from cold, ~30 seconds incremental.
