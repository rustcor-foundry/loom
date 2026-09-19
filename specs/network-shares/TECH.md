# Network Shares - Tech Spec

Companion to `PRODUCT.md` in this directory; refer there for user-visible behavior.

## Context

- `app/src/drive/settings.rs:43` gates Loom Drive on account state when `SkipFirebaseAnonymousUser` is enabled. Network Shares should not use this gate.
- `app/src/drive/index.rs:1` and `app/src/drive/panel.rs:1` render the existing Drive panel around `CloudModel`, `Space`, `Owner`, and `DriveIndexAction`. The row density, icon treatment, menus, import/export actions, and status affordances are the UI patterns to reuse.
- `app/src/cloud_object/mod.rs:110` defines `CloudObject`, including server IDs, permissions, object links, create/update queue items, revisions, and Loom Drive rendering hooks. These are cloud-object semantics and should not be the v1 persistence model for filesystem items.
- `app/src/cloud_object/model/persistence.rs:86` stores cloud objects in memory and emits persistence events for sqlite. It is useful as a shape reference, but v1 Network Shares should avoid inserting filesystem items into `CloudModel`.
- `app/src/server/sync_queue.rs:1` sends `QueueItem`s to Warp server. Network Shares should not use `SyncQueue` for local filesystem saves.
- `app/src/workspaces/user_workspaces.rs:622` maps `Space::Personal` to an authenticated `Owner::User`. Network Shares needs its own root identity and should not require a `UserUid`.
- `app/src/drive/export.rs:261` serializes workflows, notebooks, and env var collections to files. Reuse those serializers where possible.
- `app/src/drive/import/nodes.rs:83` discovers importable files and folders from a local path, and `app/src/drive/import/queue.rs:1` turns import nodes into cloud objects. Network Shares can reuse the discovery/parsing ideas, but should save to the filesystem instead of enqueueing cloud creates.
- `app/src/ai/agent/api/local_llm.rs` already receives local prompt context and tool-result follow-ups. Network Share context should enter through the same context attachment machinery rather than inventing a local-only prompt path.
- `app/src/warp_managed_paths_watcher.rs:1` provides an existing debounced path watcher pattern that may be reusable for share refreshes.
- `app/src/ai/agent/api.rs:175` builds MCP context from active, file-scoped, and CLI-spawned MCP servers. Repo Intelligence Providers should use this path first so local and cloud agents see the same provider tools.
- `app/src/ai/get_relevant_files/controller.rs:190` sends semantic codebase search requests through Warp's native codebase retrieval path. Provider-backed search should augment this later rather than replacing it in the first integration.
- `app/src/ai/blocklist/action_model/execute/grep.rs:348` already prefers `git grep` inside repositories, then falls back to ripgrep or shell grep. Git-aware providers should focus on graph, symbol, and history context instead of duplicating this baseline search path.
- `crates/ai/src/index/full_source_code_embedding/codebase_index.rs:147` owns Warp's native codebase index. Any provider abstraction must preserve its existing indexing, ignore, sync, and permission behavior.
- `app/src/ai/agent_sdk/driver/snapshot.rs:710` gathers repo metadata and dirty patches for hosted/ambient agent runs. Repo Intelligence Providers should not disturb this snapshot contract.

## Proposed Changes

### Module Shape

Add a new `app/src/network_shares/` module rather than extending `app/src/drive/` cloud object models directly.

Suggested submodules:

- `settings.rs` - local settings for enablement and registered share roots.
- `model.rs` - singleton `NetworkSharesModel` that owns root state, item cache, scan jobs, status, and events.
- `scanner.rs` - async filesystem scanner and text/binary sniffing.
- `metadata.rs` - `.loom` metadata read/write and schema migration.
- `items.rs` - typed item model and row adapters.
- `panel.rs` / `index.rs` - UI surface, borrowing Drive row/menu styling.
- `import_export.rs` - adapters to existing Warp import/export serializers.
- `ai_context.rs` - context provider for selected share items and folders.

The module should expose a narrow API:

```rust
pub struct NetworkShareId(...);
pub struct NetworkShareRoot { id, display_name, path, access_mode, status, ... }
pub enum NetworkShareStatus { Checking, Online, Offline, PermissionDenied, Error(...) }
pub enum NetworkShareAccessMode { ReadWrite, ReadOnly }
pub enum NetworkShareItemKind { Folder, Notebook, Workflow, EnvVarCollection, McpServer, Rule, Fact, TextFile, UnsupportedFile }
pub struct NetworkShareItem { id, share_id, path, display_name, kind, status, metadata, ... }
```

Keep these independent from `CloudObjectTypeAndId`, `Owner`, and `Space` in v1. Add conversion helpers only at import/export boundaries.

### Persistence and Metadata

Registered share roots should be local app configuration. A small settings group is likely enough for v1 if the settings framework supports a serializable `Vec<NetworkShareRootConfig>`. If that becomes awkward, use sqlite/user preferences through the existing persistence patterns, but keep it local-only and non-cloud-synced.

Each writable share can have an optional hidden metadata directory:

```text
<share>/.loom/
  share.toml
  items/
    <stable-item-id>.json
```

The files themselves remain the source of truth for content. Metadata should track only what plain files cannot express well:

- Stable item ID.
- Item kind.
- Original Warp object type when imported from Loom Drive.
- Last known content hash and modified time.
- Optional display metadata that should not rename the file.
- Schema version.

Do not require `.loom` for read-only shares or existing plain folders. A share without metadata should still browse and recognize files by extension/content.

### Filesystem Model

Use OS-mounted filesystems only in v1. Do not add SMB/NFS protocol crates or credential forms.

Path handling requirements:

- Canonicalize roots when possible, but preserve the user-entered display path for UNC readability.
- On Windows, accept UNC and mapped-drive paths.
- On Unix-like platforms, treat mounted paths as ordinary directories.
- Keep all mutating file operations inside the registered root after canonicalization.
- Detect symlink/junction cycles during scans.
- Do not follow links outside the root by default for mutating actions.

Access mode detection:

- Readable directory + successful create/delete probe in `.loom` or a temp probe file means read-write.
- Readable directory + failed write probe means read-only.
- Failed read means unavailable/error.
- Avoid destructive probes; create a uniquely named temp file and delete it.

### Asset Formats

Prefer existing human-readable export formats:

- Notebook: Markdown, using `export_notebook` where possible.
- Workflow/prompt: YAML, using `workflows::export_workflow::export_serialize`.
- Env var collection: `.env`, using existing export logic from `ExportManager`.
- MCP server config: structured JSON/TOML aligned with existing MCP model serialization.
- Rules/facts/knowledge: Markdown or JSON, depending on the existing cloud generic-string model.

The scanner should recognize obvious extensions first, then parse only small candidate files. Large or binary files should remain ordinary files and should not be parsed as assets.

### UI Integration

Do not place Network Shares behind `WarpDriveSettings::is_warp_drive_enabled`. Add a separate enablement setting and tools panel entry/section.

The fastest high-quality UI path is to reuse Drive visual components, not `CloudObject`:

- Extract or duplicate a small row-style helper from `drive/items/item.rs` only if needed.
- Use the same icon set, hover behavior, menu direction logic, and compact spacing as Drive rows.
- Implement share-level status cards and item rows around `NetworkShareItem`, not `CloudObject`.
- Reuse existing file picker APIs for adding roots and choosing import/export destinations.

Initial actions:

- Add share.
- Rename registered share display name.
- Remove registered share.
- Refresh share.
- Open in file explorer.
- Open terminal here.
- Create supported asset in folder.
- Import from Loom Drive to share.
- Export/copy from share to Loom Drive.
- Attach to AI context.

### Editing and Conflicts

Opening a typed Network Share item should route to the closest existing editor surface where possible:

- Markdown notebooks can use notebook/editor infrastructure after a filesystem-backed source is introduced.
- Workflows can use workflow editor infrastructure after a filesystem-backed source is introduced.
- Env var collections can use env var collection editor infrastructure after a filesystem-backed source is introduced.

Avoid creating fake `CloudObject`s just to reuse existing editors. Instead, add source enums alongside existing manager source types, similar to how current managers distinguish new/open/import sources.

Conflict detection should be file-level in v1:

- Store last loaded modified time and content hash for opened files.
- Before save, re-stat and hash when timestamps changed.
- If disk differs from the loaded base, emit conflict state and block overwrite.
- Offer reload, save copy, or inspect both versions. The inspect UI can start simple.

### AI Context

Network Shares should feed into the existing context attachment path.

Add an `AIContext` provider or data source that can produce:

- A single text file or supported item.
- A folder summary with bounded file listing.
- A bounded recursive text bundle when the user explicitly attaches a folder.

Apply the same constraints used elsewhere:

- Size limits.
- Binary detection.
- Secret/path redaction where existing helpers exist.
- Clear labeling that context came from a Network Share path.

Local models can consume this context through the existing local prompt context. Cloud models should receive it only when the user selected it as context, consistent with other file attachments.

### Repo Intelligence Provider Lane

Add Repo Intelligence Providers as adjacent planned work, not as part of the Network Shares v1 implementation. The provider lane should share local-first principles with Network Shares while keeping its own module boundary and rollout plan.

Suggested module shape:

- `app/src/repo_intelligence/mod.rs` - provider registry and shared types.
- `app/src/repo_intelligence/settings.rs` - local provider enablement, per-repo selection, and optional bundled-tool paths.
- `app/src/repo_intelligence/providers/native.rs` - adapter over Loom's existing codebase index, grep, read-files, and project rules.
- `app/src/repo_intelligence/providers/mcp.rs` - adapter for MCP providers such as GitNexus.
- `app/src/repo_intelligence/tools.rs` - agent-facing tool definitions and conversions.
- `app/src/repo_intelligence/status.rs` - provider health, index state, and diagnostics for settings UI.

Initial provider API sketch:

```rust
pub struct RepoIntelligenceProviderId(...);
pub struct RepoIntelligenceWorkspace { root_path: PathBuf, git_head: Option<String>, branch: Option<String> }
pub enum RepoIntelligenceProviderKind { Native, Mcp { server_id: String }, Cli { command: PathBuf } }
pub enum RepoIntelligenceCapability {
    SymbolContext,
    RelatedCode,
    CodeImpact,
    ExecutionFlow,
    FileHistory,
    CommitHistory,
    BranchComparison,
}
```

GitNexus should first integrate through MCP:

1. Detect or install GitNexus as an MCP server, preferably repo-scoped or workspace-scoped.
2. Let the existing MCP manager start it, expose its tools/resources, and enforce the same MCP allowlist behavior already used by agents.
3. Add a settings/status card that shows provider availability, repo path, index status if available, and tool count.
4. Add optional Loom-native wrapper tools only for stable high-value capabilities:
   - `get_symbol_context`
   - `find_related_code`
   - `analyze_code_impact`
   - `get_execution_flow`
   - `get_file_history`
   - `compare_branches`
5. Keep the raw MCP `call_mcp_tool` escape hatch available for provider-specific tools that do not yet have native wrappers.

Do not replace `search_codebase` in the first provider PR. The safe order is:

1. MCP/provider detection and status.
2. Explicit provider tools.
3. Agent prompt/tool descriptions that teach models when to use provider tools versus native search.
4. Quality comparison against native codebase search on real repos.
5. Optional provider-assisted `search_codebase` ranking or expansion behind a feature flag.

Network Shares can support this lane by storing portable provider config and shared notes:

```text
<share>/.loom/
  repo-intelligence/
    providers.toml
    notes/
      <repo-name>.md
```

Provider indexes should remain machine-local by default. Persisting a repo graph or semantic index to a share should require an explicit user setting because those artifacts may reveal source structure, paths, symbols, and commit history.

### Import and Export Boundaries

Use explicit copy semantics:

- Loom Drive to Network Share creates files and metadata.
- Network Share to Loom Drive creates cloud objects via existing `UpdateManager` paths.
- There is no live link between the copies in v1.

For Drive-to-share, `ExportManager` has most of the serialization logic but currently owns user picker/toast state. Extract reusable serializer helpers from `app/src/drive/export.rs` so both `ExportManager` and Network Shares can call them without UI coupling.

For share-to-Drive, reuse import parsers from `app/src/drive/import/nodes.rs` where possible, but keep upload orchestration in the existing Drive import queue.

### Rollout

Add a dedicated feature flag if this will land incrementally. The first PR can include settings/model/scanner behind the flag, then the panel, then editors/import/export/AI context. Keep Loom Drive untouched except for shared visual helpers or explicit export/import actions.

## End-to-End Flow

```mermaid
flowchart LR
  User["User adds mounted share root"] --> Settings["Local share root config"]
  Settings --> Model["NetworkSharesModel"]
  Model --> Scanner["Filesystem scanner"]
  Scanner --> Items["NetworkShareItem cache"]
  Items --> Panel["Network Shares panel"]
  Items --> Editors["Filesystem-backed editors"]
  Items --> AI["AI context attachments"]
  Editors --> Files["Plain files on SMB/NFS/local folder"]
  Files --> Scanner
  Panel --> DriveImportExport["Explicit copy to/from Loom Drive"]
  DriveImportExport --> CloudModel["CloudModel/UpdateManager when signed in"]
```

## Testing and Validation

Behavior numbers reference `PRODUCT.md`.

- Unit tests for root validation with temp directories: readable read-write root, read-only root, missing path, file path, permission denied where supported. Covers 5-8 and 10.
- Scanner unit tests with temp directory trees containing Markdown, YAML workflow, `.env`, JSON config, unsupported binary, and nested folders. Covers 12-14 and 25-27.
- Metadata tests for `.loom` creation, schema versioning, stable IDs, missing metadata fallback, and read-only share behavior. Covers 13, 15, 30.
- Path safety tests for attempted moves outside root, symlink cycles, and canonicalization edge cases. Covers 23-24.
- Import/export round-trip tests:
  - Cloud notebook export to share Markdown, then import/copy back to Loom Drive.
  - Workflow YAML export/import.
  - Env collection `.env` export/import.
  Covers 15-17.
- Conflict tests using temp files changed after open: unchanged save succeeds, external modification blocks overwrite, reload/save-copy paths preserve data. Covers 18-20.
- AI context tests for single file, folder summary, size limit, binary skip, and source labeling. Covers 28-31.
- UI integration tests or manual QA for:
  - Empty state and add-share flow.
  - Share status transitions online/offline/read-only.
  - Browse tree, context menus, keyboard focus, open terminal, open explorer.
  - Loom Drive disabled while Network Shares remains available.
  Covers 1-4, 10-12, 21-22, 32-34.
- Manual platform validation:
  - Windows UNC path and mapped drive.
  - macOS `/Volumes/...`.
  - Linux `/mnt/...` or `/media/...`.
  Covers 5 and OS-specific path behavior.
- Presubmit before implementation PRs: `cargo fmt --check`, `cargo check -p warp`, and focused tests for the touched modules.

## Risks and Mitigations

- **Accidental data loss on shared files.** Mitigate with explicit delete confirmations, root-bound path checks, conflict detection before overwrite, and read-only mode.
- **Network filesystems can hang or be slow.** Mitigate with async scans, timeouts where available, incremental loading, debounce, and manual refresh.
- **Symlink/junction traversal can escape the share root.** Mitigate by canonicalizing mutation targets and defaulting to no outside-root mutation.
- **Cloud Drive and Network Shares can blur together.** Mitigate with a separate panel/section, distinct labels, and explicit copy semantics.
- **Credentials are tempting to add too early.** Keep v1 OS-mounted only. Later mount helpers can be scoped as optional helpers with secure storage review.
- **Editor reuse may reveal cloud object assumptions.** Add filesystem-backed source variants instead of fake cloud IDs. Convert only at import/export boundaries.
- **Repo intelligence can duplicate or confuse native context tools.** Start providers as explicit optional tools, document when models should use each tool, and gate any provider-assisted `search_codebase` changes behind a feature flag.
- **Provider indexes may expose sensitive source metadata.** Keep indexes local by default, make share persistence opt-in, and treat paths/symbol names as sensitive in telemetry.
- **External provider startup can be brittle on Windows or offline machines.** Prefer MCP detection/status first, clear setup errors, and a native provider fallback that keeps Loom useful without GitNexus.

## Parallelization

This can split cleanly:

1. Model/scanner/settings/metadata.
2. Panel and share management UI.
3. Asset serializers/import-export adapters.
4. Filesystem-backed editor sources and conflict handling.
5. AI context provider and local/cloud context plumbing.
6. Repo Intelligence Provider planning and MCP detection/status.
7. Repo Intelligence native wrapper tools and provider comparison QA.

Keep write scopes separate by module to reduce conflicts.

## Follow-ups

- Optional SMB/NFS mount helpers that call OS tools and store no passwords in v1.
- Optional secure credential storage after a dedicated threat-model review.
- Optional file watcher integration for lower-latency refresh.
- Optional full-text indexing for selected shares.
- Optional future live link between a Loom Drive object and a Network Share file.
- Optional bundled GitNexus helper once the MCP-first integration proves valuable.
- Optional provider-assisted codebase search after quality and permission behavior match or exceed the native index.
