# Loom FAQ

## What is Loom?

Loom is a Rustcor-maintained local-first agentic terminal. It builds on an
open-source Rust terminal foundation while adding local-first AI, account-free
AI setup, CLI model backends, local tool parity, and Loom-owned branding.

## Is this a full rewrite?

No. The fork intentionally stays close enough to the upstream base that we can
evaluate and selectively adopt improvements. Internal crate names, binary
names, URL schemes, and some compatibility strings still use inherited naming
where changing them would create migration risk.

## Where does development happen?

Active Loom work happens in Gitea on the
`main` branch. `master` is retained as the upstream base reference.

The upstream `.github` directory remains in the repo in case we later want a
GitHub mirror/build lane, but active CI/CD is under `.gitea/workflows` and runs
against `main`.

## How do I build it?

See [AGENTS.md](AGENTS.md) for the current local build commands. Some inherited
package and binary names are still used by the build system while the product
surface is Loom.

On Windows, close the running debug app before rebuilding because the executable
can be locked by the running process.

## What should I run before pushing?

For most code changes, run formatting and the focused desktop check described in
[AGENTS.md](AGENTS.md).

Run focused tests for the surface you changed. Larger behavior changes should
include broader validation and a changelog entry under
[docs/development/changelog.md](docs/development/changelog.md).

## Can Loom run without a hosted account?

Yes for the local-first AI path. Ollama, llama.cpp, generic local
OpenAI-compatible servers, BYO API keys, and supported CLI backends can be used
without signing into a hosted account.

Some inherited cloud-backed surfaces still depend on hosted services, including
cloud Drive sync, hosted collaboration, and hosted cloud-agent workflows. Loom
keeps those paths available where they still work, but they are not required for
local AI.

## What local AI providers are supported?

- Ollama: `ollama:<model>`
- llama.cpp server: `llama.cpp:<model>`
- Generic OpenAI-compatible endpoints: `local:<model>`
- CLI backends such as Claude Code, Codex CLI, and Gemini CLI where configured.

See [docs/features/local-ai.md](docs/features/local-ai.md) and
[docs/features/cli-backends.md](docs/features/cli-backends.md).

## Does local AI get the same tools as cloud AI?

That is the goal of the parity lane. Local models can use the client-owned
terminal, file, grep, code-search, diff, MCP, document, orchestration, and
computer-use action paths that cloud models use, subject to the same local
permissions and UI controls.

## What is WSKY Distiller?

WSKY Distiller is a Rustcor tool for turning URLs into Markdown that is easier
for local models to consume. `wsky-distill` handles ordinary pages, while
`wsky-render` supports JavaScript-heavy pages before distillation.

## What are GitNexus and Conductor?

GitNexus is Loom's current repository-intelligence provider path. It is exposed
as a built-in MCP option plus Loom-native wrapper tools for indexed
repositories, related code, symbol context, and change-impact analysis.

Conductor is Loom's local orchestration fabric for multi-agent work: repo cards,
presence, claim leases, task packs, handoffs, journal evidence, and review
gates. Loom exposes Conductor through MCP first, while deeper automatic routing
remains gated behind future integration phases.

## What is still inherited from upstream?

A lot of the base application: terminal rendering, panes, profiles, Drive
architecture, settings infrastructure, integration tests, the UI framework, and
platform packaging. Loom documents meaningful differences in
[docs/development/changelog.md](docs/development/changelog.md).

## How do security reports work?

Do not open public issues for vulnerabilities. See [SECURITY.md](SECURITY.md).
