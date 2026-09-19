# Loom Documentation

This directory contains user-facing feature documentation and developer change tracking for Loom's `main` branch. Loom is the Rustcor local-first fork: the product surface, onboarding, settings, CI/CD, and feature docs should describe Loom, while internal compatibility notes can still call out inherited upstream behavior when that context matters.

Current development release: `v0.2.0`.

## Version bumps

Use the helper instead of manually hunting version strings:

```powershell
script\loom\bump_version.ps1 v0.1.6 -DryRun
script\loom\bump_version.ps1 v0.1.6
script\loom\bump_version.ps1 v0.1.6 -CheckOnly
```

The helper updates Loom's public release surfaces only: app package metadata,
lockfile app package entry, About-page fallback text, macOS plist metadata,
Windows installer/resource defaults, Gitea release-build release-tag default,
and release docs.
It intentionally leaves internal crate versions, dependency versions, tests,
fixtures, and historical changelog entries alone.

## What changed from the upstream base

- **Local AI first-class path:** Ollama, llama.cpp, and generic OpenAI-compatible endpoints can power the agent without a hosted account.
- **Tool parity for local models:** Local models can use the same client-owned shell, file, grep, code search, diff, MCP, document, orchestration, and computer-use action paths that cloud models use.
- **Account-free AI:** Local AI, BYO API keys, and CLI backends are available without signing into a hosted account or requiring a paid plan gate for API keys.
- **Vendor-agnostic AI:** Hosted inference is treated as one provider lane beside local, BYOK, CLI, and MCP-backed execution.
- **CLI backends:** Claude Code, Codex CLI, and Gemini CLI can be used as model backends through the app's normal AI surfaces.
- **Bundled web research helper:** WSKY Distiller can be bundled and exposed to local models for Markdown-focused URL research.
- **Repo intelligence:** GitNexus is available as a built-in MCP option with Loom-native wrapper tools for indexed repositories, related code, symbol context, and change-impact analysis.
- **Local orchestration fabric:** Conductor is available as a built-in MCP option for presence, claim leases, task packs, handoffs, journal evidence, and review gates, with deeper automatic routing still gated behind future phases.
- **SSH and SFTP:** Saved SSH servers, `~/.ssh/config` import, keychain-backed secrets, terminal connect, and a transient SFTP browser pane are available from the left panel.
- **Loom surface polish:** App display names, agent labels, onboarding/settings copy, and the default `Loom Bridge` console theme now use the Loom brand.
- **Gitea CI/CD:** Native Gitea Actions workflows validate the Loom branch and provide manual Linux, Windows, and macOS artifacts on self-hosted runners, with release assets published back to Gitea.
- **Network Shares planning:** Specs define a future local filesystem-backed sharing surface for SMB/NFS/mapped shares that borrows Loom Drive concepts without depending on a hosted account.
- **Repo Intelligence planning:** Specs define an MCP-first GitNexus integration for local repository graphs, symbol context, impact analysis, and history-aware agent tools.
- **Portable Fabric planning:** Specs define a premium, offline portable-fabric tier that bundles the verification-memory loop (recall, verification capture, self-invalidation) into Loom with no central host, reusing the Conductor MCP boundary.

## Structure

```text
docs/
|-- features/              # User-facing guides for specific features
|   |-- local-ai.md        # Ollama and llama.cpp local AI setup
|   |-- cli-backends.md    # Claude Code, Codex, and Gemini CLI backends
|   |-- account-free-ai.md # Using AI without a hosted account
|   |-- conductor.md       # Local orchestration fabric integration
|   |-- ssh-sftp.md        # Saved SSH servers and SFTP browser
|   `-- vendor-agnostic-ai.md
|-- development/
|   |-- changelog.md       # Developer changelog for this fork
|   `-- gitea-ci.md        # Gitea Actions runner and workflow setup
`-- ../specs/               # Product and technical plans for larger work
```

## Features

| Guide | Summary |
|-------|---------|
| [Local AI](features/local-ai.md) | Run AI entirely on your machine via Ollama or llama.cpp |
| [CLI Backends](features/cli-backends.md) | Use Claude Code, Codex CLI, or Gemini CLI with your existing subscription |
| [Account-Free AI](features/account-free-ai.md) | Use all AI features without creating a hosted account |
| [Vendor-Agnostic AI](features/vendor-agnostic-ai.md) | Keep local, BYOK, CLI, MCP, and hosted providers behind the same Loom-owned tool path |
| [Conductor](features/conductor.md) | Use Conductor as Loom's local multi-agent orchestration fabric |
| [SSH Manager and SFTP Browser](features/ssh-sftp.md) | Save SSH servers, connect from the left panel, and browse files over SFTP |

## Specs

| Document | Summary |
|----------|---------|
| [Network Shares Product](../specs/network-shares/PRODUCT.md) | Product behavior for local SMB/NFS/mapped-folder sharing |
| [Network Shares Tech](../specs/network-shares/TECH.md) | Technical plan for filesystem-backed sharing and AI context |
| [Repo Intelligence Product](../specs/repo-intelligence-providers/PRODUCT.md) | Product behavior for optional repo intelligence providers such as GitNexus |
| [Repo Intelligence Tech](../specs/repo-intelligence-providers/TECH.md) | MCP-first GitNexus install/status plan and provider abstraction phases |
| [Conductor Product](../specs/conductor-first-class-integration/PRODUCT.md) | Product behavior for first-class Conductor orchestration |
| [Conductor Tech](../specs/conductor-first-class-integration/TECH.md) | MCP-first Conductor detection, status, and tool-boundary plan |
| [Portable Fabric Product](../specs/portable-fabric/PRODUCT.md) | Premium tier: Loom as a standalone, offline verified-memory loop (bundled binaries; gated on a product decision) |
| [Portable Fabric Tech](../specs/portable-fabric/TECH.md) | How a bundled `conductor` drops in over the existing stdio boundary and reuses the Phase-4 MCP-call seam |
| [Operator Mission Control Product](../specs/operator-mission-control/PRODUCT.md) | Product behavior for supervised multi-pane missions, replay, incident capture, SRE status, and visual jump hosts |
| [Operator Mission Control Tech](../specs/operator-mission-control/TECH.md) | Technical plan for Mission state, approval-gated suggestions, Flight Recorder, incident capture, SRE gutter, and SSH jump routes |

## Development

| Document | Summary |
|----------|---------|
| [Changelog](development/changelog.md) | Record of features added and architectural changes |
| [Gitea CI/CD](development/gitea-ci.md) | Self-hosted runner labels, workflows, and platform build notes |
| [Local Gitea Setup](development/local-gitea-setup.md) | Repository Actions and host runner setup checklist |

## Planning

| Document | Summary |
|----------|---------|
| [Loom](planning/loom.md) | Vision and architecture for a from-scratch Rust agent orchestration platform that builds on this local-first work |
