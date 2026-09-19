# Repo Intelligence Providers

## Context

This spec implements the behavior in `specs/repo-intelligence-providers/PRODUCT.md`.

Current Loom foundations already make an MCP-first provider practical:

- `app/src/ai/mcp/file_based_manager.rs` discovers file-based MCP servers for the user's home directory and the detected repository root for a working directory.
- `app/src/ai/mcp/parsing.rs` normalizes common MCP JSON and Codex TOML shapes into Loom templatable MCP servers.
- `app/src/settings_view/mcp_servers_page.rs` already supports gallery-style install flows and explicit confirmation for deeplink autoinstall.
- `app/src/ai/agent/api.rs` builds agent-visible MCP context from active, file-scoped, and CLI-spawned MCP servers.
- `app/src/ai/get_relevant_files/controller.rs`, `app/src/ai/persisted_workspace.rs`, and `crates/ai/src/index/full_source_code_embedding/codebase_index.rs` own native codebase context and should remain the baseline.
- `app/src/ai/agent_sdk/driver/snapshot.rs` gathers repo metadata and dirty patches for agent runs; provider work must not disturb this contract.

GitNexus facts from upstream documentation:

- Install/run shapes: `npm install -g gitnexus`, `npx gitnexus analyze`, `gitnexus analyze`, and `npx -y gitnexus@latest mcp`.
- Requirements: Node.js >= 18 and a git repository.
- Storage: per-repo `.gitnexus/` plus global `~/.gitnexus/registry.json`.
- MCP server: one stdio server can serve all indexed repos from the global registry.
- MCP tools include `list_repos`, `query`, `context`, `impact`, `detect_changes`, `rename`, and `cypher`.
- MCP resources include `gitnexus://repos`, `gitnexus://repo/{name}/context`, clusters, processes, process traces, and schema resources.
- Multi-repo use requires explicit `repo` selection when more than one repo is indexed.

References:

- https://gitnexus.homes/
- https://abhigyanpatwari-gitnexus.mintlify.app/installation
- https://abhigyanpatwari-gitnexus.mintlify.app/mcp/multi-repo
- https://contextqmd.com/libraries/gitnexus/versions/1.4.10/pages/gitnexus/README

## Proposed Changes

### Phase 1: GitNexus MCP Install And Status

Add a known-provider entry for GitNexus without introducing a broad abstraction yet.

Status: started. Loom now ships a built-in GitNexus MCP gallery option with the documented `npx -y gitnexus@latest mcp` command, explicit installation instructions, and no automatic indexing/setup behavior. MCP settings also show a read-only GitNexus status card that checks Node/`npx` PATH availability, reports GitNexus MCP install/running/tool-discovery state, reads `~/.gitnexus/registry.json`, and compares the active local terminal path against indexed repository paths. A compile-time `gitnexus_mutating_actions` feature flag exists as the required outer gate for in-app setup, indexing, or refactor actions that can mutate local files.

1. Add a built-in GitNexus MCP template.
   - Name: `GitNexus`.
   - Description: local repository knowledge graph and code intelligence provider.
   - Transport: stdio.
   - Command: `npx`.
   - Args: `["-y", "gitnexus@latest", "mcp"]`.
   - Windows launcher compatibility should follow the existing MCP process launcher behavior. If direct `npx` resolution is unreliable on Windows, use the same shell-wrapping pattern already required for other Windows MCP commands.

2. Prefer in-app installation through the existing templatable MCP manager.
   - Reuse `TemplatableMCPServer` and `TemplatableMCPServerManager`.
   - Do not depend on the cloud-fed MCP gallery for this fork-specific provider unless the gallery already supports local static entries.
   - If adding a static local gallery layer is cleaner, keep it additive: server-fed gallery items plus Loom-local gallery items.
   - Status: the gallery manager now merges Loom-local built-ins back into the gallery after server-fed gallery refreshes.

3. Add a provider status model.
   - Candidate module: `app/src/repo_intelligence/`.
   - Start with a small `GitNexusStatus` instead of a full provider registry if that keeps the first patch smaller.
   - Inputs:
     - Current cwd and detected git root.
     - MCP installation state for `GitNexus`.
   - `node` and `npx` PATH checks first; `node --version`, `npx --version`, and optionally `npx -y gitnexus@latest --version` checks with timeouts can follow later if the UI needs version precision.
     - Optional `~/.gitnexus/registry.json` read for local status.
     - Optional MCP `gitnexus://repos` read after the MCP server is running.
   - Output states should match the product spec.
   - Status: initial read-only runtime, MCP install/running/tool-discovery, registry, and active-path matching diagnostics landed. Version checks, MCP resource reads, and current-repo freshness remain follow-up work.

4. Add UI in an existing settings surface.
   - First candidate: MCP Servers page, because GitNexus is initially an MCP provider.
   - Second candidate: AI/Knowledge settings card that deep-links to MCP install.
   - The UI should show install status, current repo indexing status, and copyable setup commands.
   - Status: MCP Servers now shows a GitNexus repo intelligence status card that distinguishes missing runtime, MCP preset not installed, installed but stopped, starting, running with no tools, running with tools, failed startup, missing registry, unreadable registry, invalid registry, empty registry, indexed current repository, and registries that do not include the current local path. The card also exposes a copy action for `npx gitnexus analyze` and reports whether in-app mutating actions are currently feature-gated off.

5. Keep indexing manual in Phase 1.
   - Show `npx gitnexus analyze` for the current repo.
   - Do not run it automatically.
   - Do not run `gitnexus setup` automatically.
   - Status: built-in install instructions explicitly keep indexing and setup manual. Default builds only copy the indexing command. Builds with `gitnexus_mutating_actions` enabled can run `npx gitnexus analyze` from the active repository root after an explicit confirmation.
   - Run-in-app behavior must require all of:
     - `FeatureFlag::GitNexusMutatingActions` enabled by the `gitnexus_mutating_actions` Cargo feature.
     - A visible user control that is disabled by default.
     - A per-run confirmation naming the command, repository path, and possible `.gitnexus/`/registry writes.
     - Streamed command output, cancellation, and a terminal-equivalent exit status.
     - No agent-initiated autorun without the same approval path.
   - Status: initial confirmed run-in-app indexing is implemented with live stdout/stderr capture, user cancellation that stops the active child process, final exit/cancel/timeout status, startup context for missing runtime failures, and a 30-minute timeout before the process is killed. The status card re-reads `~/.gitnexus/registry.json` on each render, so command completion/cancel/failure notifications refresh registry state without a separate cache invalidation step.

### Phase 2: Repo Intelligence Provider Abstraction

Introduce a small abstraction only after the GitNexus install/status path works.

Suggested module shape:

- `app/src/repo_intelligence/mod.rs` - registry and shared types.
- `app/src/repo_intelligence/gitnexus.rs` - GitNexus status, setup commands, and MCP mapping.
- `app/src/repo_intelligence/settings.rs` - local provider enablement and per-repo preferences.
- `app/src/repo_intelligence/status.rs` - health and diagnostic types.
- `app/src/repo_intelligence/tools.rs` - optional Loom-native wrapper tools.

Initial types:

```rust
pub enum RepoIntelligenceProviderId {
    Native,
    GitNexus,
}

pub struct RepoIntelligenceWorkspace {
    pub root_path: PathBuf,
    pub git_head: Option<String>,
    pub branch: Option<String>,
}

pub enum RepoIntelligenceCapability {
    NativeSearch,
    SymbolContext,
    RelatedCode,
    CodeImpact,
    ExecutionFlow,
    FileHistory,
    CommitHistory,
    BranchComparison,
    CoordinatedRename,
}

pub enum RepoIntelligenceProviderHealth {
    Available,
    MissingRuntime,
    NotConfigured,
    NotReachable,
    NoIndexedRepos,
    CurrentRepoNotIndexed,
    CurrentRepoStale,
    Error(String),
}
```

The Native provider should be represented as always available when repo context is available. This gives UI and agent instructions a stable comparison point without routing native behavior through MCP.

### Phase 3: Agent Tool Guidance

Keep raw MCP tools available first. Add Loom-native wrappers only for stable, high-value actions if raw tools prove awkward for models.

Status: started. Active GitNexus MCP servers now receive enriched server descriptions in the grouped MCP context, and local/BYOK models receive explicit guidance for raw GitNexus tool use through `call_mcp_tool` with the matching `server_id`. Loom also exposes read/analysis-only friendly wrapper tool schemas when a GitNexus server is present in the grouped MCP context; those wrappers translate back into `CallMcpTool` so permissions and result rendering stay unchanged.

Candidate wrappers:

- `get_symbol_context` -> GitNexus `context`.
- `find_related_code` -> GitNexus `query`.
- `analyze_code_impact` -> GitNexus `impact`.
- `detect_change_impact` -> GitNexus `detect_changes`.
- `list_indexed_repositories` -> GitNexus `list_repos`.

Status: implemented for local OpenAI-compatible and native BYOK tool schemas. Wrapper calls require a GitNexus `server_id`, strip that routing field from the MCP args, validate required high-level arguments, and pass optional `repo`, `limit`, `file`, `depth`, `base_ref`, and `head_ref` fields through to GitNexus when supplied.

Defer wrapper support for GitNexus `rename` until there is a careful apply/preview distinction and a permission prompt that names touched files.

Prompt/tool guidance should say:

- Use native search/read/edit tools for direct file work.
- Use GitNexus when relationship-aware graph context is needed.
- Start with repo discovery when multiple repos are indexed.
- Prefer the current workspace repo when the current cwd maps cleanly to a GitNexus repo.
- Avoid raw `cypher` unless a task clearly needs schema-level graph inspection.
- Status: landed as context guidance for installed/running GitNexus MCP servers, with friendly read/analysis wrappers implemented for local OpenAI-compatible and native BYOK tool schemas.

### Phase 4: Provider-Assisted Native Context

This is explicitly out of v1.

Provider-assisted `search_codebase` can be considered only after:

1. GitNexus status is reliable on Windows, Linux, and macOS.
2. MCP startup and tool calls have focused tests.
3. Manual QA shows graph results improve answers on real repo tasks.
4. Permission behavior is equivalent to native context tools.
5. There is a feature flag and a rollback path.

## Testing And Validation

Phase 1 tests:

1. Unit test GitNexus MCP template serialization.
2. Unit test static local gallery merge if a local gallery layer is added.
3. Unit test status mapping for missing Node.js, missing `npx`, MCP not installed, no registry, current repo missing, stale repo, and fresh repo using fixtures.
4. Unit test registry parsing with Windows and Unix paths.
5. Unit test multi-repo matching by exact path, repo name, and basename.
6. Unit test UI action wiring for install/copy-command states where practical.
7. Manual QA on Windows with:
   - no Node.js or broken PATH,
   - Node.js present but GitNexus not indexed,
   - one indexed repo,
   - two indexed repos.

Phase 2 tests:

1. Unit test provider health aggregation.
2. Unit test Native provider remains available when GitNexus fails.
3. Unit test per-repo enablement persistence if settings are added.

Phase 3 tests:

1. Unit test wrapper argument mapping.
2. Unit test multiple repo ambiguity handling.
3. Unit test dangerous `rename` remains unavailable or approval-gated.
4. Manual QA with a local model and a BYOK model to verify the same MCP wrapper tools appear in both paths. Cloud models continue to receive enriched MCP server guidance and raw MCP tools unless/until server-owned tool schema support is extended for Loom-local wrappers.

Regression checks:

- `cargo fmt --check`
- `cargo check -p warp`
- Focused tests for any touched MCP parsing, templatable server, settings UI, and repo-intelligence modules.

## Risks And Mitigations

1. GitNexus commands can mutate the repository.
   - Mitigation: do not run setup or analyze automatically. Make side effects explicit before any future in-app run, require the `gitnexus_mutating_actions` feature gate, and keep a user-visible confirmation gate in front of every mutating command.

2. `npx` startup can be slow or flaky offline.
   - Mitigation: show status separately from enablement, use timeouts, and allow globally installed `gitnexus` as a future command override.

3. Multi-repo registry ambiguity can cause agents to query the wrong repo.
   - Mitigation: prefer current git root matching and teach agents to call `list_repos` first when ambiguous.

4. Raw graph tools can duplicate or confuse native tools.
   - Mitigation: keep native context as baseline and describe GitNexus as relationship-aware context, not general file search.

5. Provider output can expose sensitive architecture.
   - Mitigation: keep logs redacted and indexes local by default.

6. Static provider code can become GitNexus-specific sprawl.
   - Mitigation: add only a narrow GitNexus shim first, then promote shared provider types once a second provider or wrapper layer needs them.

## Follow-Ups

1. Add an Loom-local MCP gallery source if the existing gallery cannot ship fork-local templates.
2. Add an optional bundled helper once the MCP-first path proves useful.
3. Add Network Shares integration for portable provider config and generated notes.
4. Compare GitNexus against native relevant-file ranking on real tasks before considering `search_codebase` augmentation.
5. Evaluate similar providers after GitNexus works, such as CodeGraphContext or language-server-backed symbol providers.
