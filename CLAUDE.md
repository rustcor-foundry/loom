<!-- rustcor-claude-entry:start -->
# Claude entry point

Read and follow `AGENTS.md` before planning, editing, or running commands. Its `rustcor-ai-rails:v1` block is the canonical portfolio engineering contract. Continue with any repository-specific Claude guidance below; where instructions overlap, follow the stricter safety and verification requirement.
<!-- rustcor-claude-entry:end -->

# Loom - Claude Code Guidance

This file is loaded automatically at the start of every Claude Code session.

## Branch

All Loom product work lives on `main` in the local Gitea repo
(public mirror at github.com/rustcor-foundry/loom; primary dev surface is at the maintainers internal Gitea). master is reserved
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
ops\upstream-intake\intake_report.ps1
```

Use [ops/upstream-intake/README.md](ops/upstream-intake/README.md) for the full
process. Create a temporary curated work branch only after the approved commits
or Loom-specific adaptations are clear.

See [docs/development/changelog.md](docs/development/changelog.md) for a record
of what we've changed and why.

## What we've built (our additions)

Full details in [docs/development/changelog.md](docs/development/changelog.md). Quick reference:

| Feature | Entry point | Model prefix |
|---------|------------|-------------|
| Ollama | `app/src/ai/agent/api/local_llm.rs` | `ollama:<model>` |
| llama.cpp | `app/src/ai/agent/api/local_llm.rs` | `llama.cpp:<model>` |
| Generic OpenAI-compat | `app/src/ai/agent/api/local_llm.rs` | `local:<model>` |
| Hermes Agent | `app/src/ai/agent/api/local_llm.rs` | `hermes-agent:<profile>` |
| Claude Code CLI | `app/src/ai/agent/api/subprocess_llm.rs` | `claude-code[:<model>]` |
| Codex CLI | `app/src/ai/agent/api/subprocess_llm.rs` | `codex[:<model>]` |
| Gemini CLI | `app/src/ai/agent/api/subprocess_llm.rs` | `gemini[:<model>]` |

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
