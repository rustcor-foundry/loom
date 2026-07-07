# Loom

**The platform for private AI coding work.**

Loom is an AI-aware terminal for engineers who can't — or won't — send their
source code to a cloud model. Open source. Vendor-agnostic. Local-first by
default.

Maintained by [Rustcor](https://rustcor.com). Built on the open-source Warp
terminal foundation. Current release: `v0.1.8`.

---

## What it is

A modern Rust-based terminal with AI built in. Run any local model — Ollama,
llama.cpp, vLLM, LM Studio, any OpenAI-compatible endpoint — and the agent
loop, tool surface, MCP support, and code-aware actions all work the same as
they would against a cloud model. No account required for local operation.

---

## What's actually in the box

**AI providers — your choice.**

- Ollama (native API)
- llama.cpp `llama-server`
- vLLM, LM Studio
- Any OpenAI-compatible endpoint (custom base URL, custom model id, custom
  API key)
- BYOK for Anthropic / OpenAI / others when you want them
- CLI backends: Claude Code, Codex, Gemini

**Tool surface — full client-owned ops.**

Local models get parity access to the same paths cloud models use:
shell, file read/write, grep, code search, diff, MCP, document
operations, orchestration, computer-use. No stripped-down "local mode."

**MCP — first-class.**

Standard Model Context Protocol support. Any MCP server you point Loom at
(local or remote) appears in the agent's tool surface. Includes a
built-in preset for the [GitNexus](#gitnexus-integration-optional) MCP
server with Loom-native wrapper tools.

**SSH and SFTP.**

Save SSH servers and folders locally, import hosts from `~/.ssh/config`,
connect in a terminal pane, and open a transient SFTP file browser for a
saved server. Server metadata stays in local SQLite and secrets stay in
the operating system keychain.

**Account-free.**

Local model use, BYO API keys, and CLI-backend flows all work without
signing up for anything. Cloud features that require an account are
optional and clearly labeled.

**Privacy by default.**

No telemetry sent without explicit opt-in. No code, prompts, or output
leave the host unless you configure a cloud provider. Audit trail for
agent actions stays on your machine.

---

## GitNexus integration (optional)

Loom ships first-class integration with [GitNexus](https://github.com/abhigyanpatwari/GitNexus)
— a third-party MCP server (by Abhigyan Patwari) that builds a code
knowledge graph and exposes semantic-code-search, symbol context, and
change-impact analysis as MCP tools.

This is **not a Rustcor project**. GitNexus is independently maintained
and licensed [PolyForm-Noncommercial-1.0.0](https://polyformproject.org/licenses/noncommercial/1.0.0/).
You can use it with Loom personally and inside non-commercial work
freely. Commercial users of Loom + GitNexus together should review the
PolyForm Noncommercial terms separately. Loom's own license terms (MIT
+ AGPL v3) are unaffected by your choice to use or skip GitNexus.

**One-click install via the gallery preset.** Loom's MCP gallery has a
GitNexus card that runs `npx -y gitnexus@latest mcp` under the hood —
no manual config required. The card surfaces install state, command
status, and analyze-flow buttons.

**Loom-native wrapper tools.** When a GitNexus MCP server is active,
the local-model dispatcher exposes five wrapper tools translated from
the underlying GitNexus MCP API. Each maps to one upstream tool:

| Wrapper                        | Upstream MCP tool | What it does |
|--------------------------------|-------------------|--------------|
| `list_indexed_repositories`    | `list_repos`      | List repos GitNexus has indexed |
| `find_related_code`            | `query`           | Free-text search across the indexed graph |
| `get_symbol_context`           | `context`         | Pull symbol-level context for a name |
| `analyze_code_impact`          | `impact`          | Blast-radius analysis for a change |
| `detect_change_impact`         | `detect_changes`  | Diff-aware impact detection |

The wrappers exist so local models get clear, descriptive tool names
that read well in agent reasoning, rather than the underlying
single-word MCP names.

Skip GitNexus entirely if you want; Loom is a complete
terminal-with-AI on its own.

---

## Quick start

### Linux (Ubuntu / Debian)

```bash
curl -L https://github.com/rustcor-foundry/loom/releases/latest/download/loom-x86_64-linux.tar.gz | tar -xz
./loom
```

### Windows

Download the latest installer from the [releases page](https://github.com/rustcor-foundry/loom/releases).

### macOS

Build from source (see [Build from source](#build-from-source)). Pre-built
macOS binaries land in v0.2.

### Configure a local model (Ollama example)

```bash
ollama pull qwen2.5-coder:7b-instruct
```

In Loom: Settings → AI → Providers → Add provider → Ollama. Point at
`http://localhost:11434`. Pick the model. Done.

For `llama-server`, vLLM, LM Studio: same flow, pick "Custom OpenAI-compat"
and supply the base URL.

---

## What's different from upstream Warp

This fork adds and sometimes diverges from upstream Warp. Notable deltas
in v0.1.1:

- **Local AI is first-class**, not a feature flag. The agent's tool surface
  works against any local provider with the same fidelity as cloud.
- **Account-free flows** for local model use and CLI backends. Upstream
  requires a Warp account for AI features.
- **Vendor-neutral defaults.** No preferred cloud, no telemetry-by-default,
  no upsell flow.
- **Built-in GitNexus preset and wrapper tools** for repository
  intelligence out of the box.
- **Independent CI/CD** on Gitea Actions; the upstream `.github/`
  directory is preserved for those who want a GitHub-side build path.

The fork keeps enough upstream compatibility that Warp updates can be
cherry-picked into Loom on a regular cadence. Public releases happen from
the `main` branch.

For the precise list of changes, see
[docs/development/changelog.md](docs/development/changelog.md).

---

## Build from source

Requires Rust 1.78+, `protoc`, and the platform's standard build deps. Full
contributor instructions in [AGENTS.md](AGENTS.md) and
[docs/development/](docs/development/).

```bash
git clone https://github.com/rustcor-foundry/loom.git
cd loom
cargo build --release
./target/release/loom
```

---

## License

Loom inherits the upstream Warp dual-license split:

- UI framework crates: [MIT](LICENSE-MIT)
- Everything else: [AGPL v3](LICENSE-AGPL)

If you redistribute Loom, the AGPL copy-left obligations apply to the
non-UI portions. If you build a commercial product on top of Loom, talk
to us — we sell commercial licenses for closed-source deployments.

The optional GitNexus integration carries a separate
[PolyForm-Noncommercial-1.0.0](https://polyformproject.org/licenses/noncommercial/1.0.0/)
license attached to the upstream `gitnexus` package; using GitNexus
through Loom does not change Loom's own license terms but does mean
the GitNexus tool surface follows GitNexus's license. Skip GitNexus if
that's a problem for your use case.

---

## Contributing

Public OSS contributions welcome. File issues and pull requests against
this GitHub repository. Larger or behavior-shaping changes should land
a spec in `specs/` first; see existing specs for the format.

[CONTRIBUTING.md](CONTRIBUTING.md) covers the workflow.

---

## Upstream

Loom is based on the open-source [Warp](https://github.com/warpdotdev/warp)
terminal. Upstream remains the authoritative reference for inherited
internals (rendering, command blocks, shell integration, and the rest of
the terminal surface). This fork's product direction is independent and
prioritizes local-first operation, vendor-neutral AI, and the
integrations described above.

---

## Credits

- [Warp](https://github.com/warpdotdev/warp) — the open-source terminal
  Loom is based on.
- [GitNexus](https://github.com/abhigyanpatwari/GitNexus) by Abhigyan
  Patwari — the third-party MCP server Loom ships a built-in preset and
  wrapper tools for.

---

## More

- Documentation: `docs/`
- Architectural specs: `specs/`
- Changelog: [docs/development/changelog.md](docs/development/changelog.md)
- Issues / discussions: [GitHub issues](https://github.com/rustcor-foundry/loom/issues)
- Rustcor: [rustcor.com](https://rustcor.com)
