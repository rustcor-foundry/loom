# Repo Intelligence Providers

## Summary

Repo Intelligence Providers give Loom agents optional, local-first access to deeper repository understanding than file search alone can provide. GitNexus is the first planned provider because it indexes repositories into a local knowledge graph and exposes repo-aware MCP tools for search, symbol context, impact analysis, change detection, and refactoring support.

## Problem

Loom already has useful repository context through project rules, terminal state, file reads, grep, native relevant-file ranking, git metadata, and codebase indexing. Those tools are strong for retrieval and editing, but they do not yet expose a first-class graph of symbols, call chains, execution flows, or change blast radius.

External projects such as GitNexus can fill that gap, but wiring them directly into prompts or replacing Loom's native context engine too early would add risk. The app needs a provider lane that keeps third-party intelligence explicit, permissioned, inspectable, and available to local, BYOK, and cloud models through the same tool path.

## Goals

1. Let users enable repository intelligence providers without hand-editing MCP JSON when a known provider is supported.
2. Make GitNexus the first provider through an MCP-first integration.
3. Keep Loom's native repo context as the default baseline.
4. Expose graph and history capabilities only as explicit tools or resources the agent can request on demand.
5. Preserve local-first privacy expectations: indexes and registry metadata stay on the user's machine unless the user explicitly places them somewhere else.
6. Make provider status visible enough that users can tell whether a repo is indexed, stale, missing Node.js, missing GitNexus, or disconnected from MCP.
7. Keep local AI, BYOK, and cloud models on the same provider capability path once MCP tools are enabled.

## Non-Goals

1. Do not replace Loom's native `search_codebase`, grep, file-read, project-rule, or git snapshot flows in v1.
2. Do not silently install npm packages, run `gitnexus analyze`, or mutate repositories when a workspace opens.
3. Do not run `gitnexus setup` automatically because it may configure other editors or write files outside Loom's control. Any future in-app setup path must be feature-gated, user-enabled, and explicitly confirmed per run.
4. Do not sync provider indexes through Loom cloud or Network Shares by default.
5. Do not build a provider-specific prompt path that only works for local models.
6. Do not expose high-impact provider actions, such as multi-file rename, without Loom's normal tool approval and permission gates.

## Figma

Figma: none provided.

## Behavior

1. A Repo Intelligence section appears under a code, knowledge, or AI settings surface. It explains provider state through concise status rows and actions, not a marketing page.

2. The section shows Loom Native as always available when the current workspace has a readable repository. Native includes existing file search, grep, project rules, git metadata, relevant-file ranking, and codebase index behavior.

3. GitNexus appears as an optional provider. Its card can represent at least these states:
   - Not installed or `npx` unavailable.
   - MCP server not configured in Loom.
   - MCP server configured but not reachable.
   - GitNexus reachable but no indexed repositories registered.
   - Current repository indexed and fresh.
   - Current repository indexed but stale.
   - Current repository missing from the GitNexus registry.
   - Error, with the provider's short diagnostic when available.

4. Users can install or enable the GitNexus MCP server from Loom without pasting JSON. The generated MCP server should use the documented stdio command shape: `npx -y gitnexus@latest mcp`, with Windows shell handling when required by the MCP launcher.

5. The GitNexus MCP install action is explicit. Loom does not install the server on behalf of a user until they click an install or enable action.

6. Loom may show setup commands for users who prefer a terminal:
   - `npm install -g gitnexus`
   - `npx gitnexus analyze`
   - `npx -y gitnexus@latest mcp`

7. Indexing a repository is always a separate user action from installing the MCP server. The UI must make it clear that GitNexus indexing creates a `.gitnexus/` directory and may update local repository metadata.

8. The default version offers copyable commands instead of running `gitnexus analyze` directly. Builds that enable the `gitnexus_mutating_actions` feature may also show an in-app index runner. That runner must remain user initiated, show the repo path, require confirmation, stream output, and never hide file mutation side effects.

9. Loom does not run `gitnexus setup` automatically. If the UI mentions it, it must explain that it configures other editors and is outside Loom's managed install path.

10. Once enabled, GitNexus tools and resources are available through the existing MCP execution path. Local AI, BYOK, and cloud models see the same provider tools when those tools are active and permitted.

10a. Loom may expose friendly wrapper tool names for high-confidence GitNexus actions. These wrappers must still route through the normal MCP tool-call action, carry the GitNexus `server_id`, and return through the same approval/result UI as raw MCP tool calls. The v1 wrapper set is read/analysis-only: `list_indexed_repositories`, `find_related_code`, `get_symbol_context`, `analyze_code_impact`, and `detect_change_impact`.

11. Agents should be guided to use GitNexus for relationship-aware questions:
    - Which symbols call or depend on this function?
    - What code is likely affected by this change?
    - Which execution flow includes this component?
    - What changed in this branch or diff?
    - Which repository in a multi-repo registry should be queried?

12. Agents should keep using native Loom tools for direct file reads, exact text search, terminal commands, shell-native git operations, and ordinary editing unless graph context would materially improve the answer.

13. Loom should not dump GitNexus graph summaries into every prompt. The provider should be queried only when the task benefits from graph, symbol, process, or history context.

14. With one indexed repository, GitNexus tools may omit the `repo` parameter. With multiple indexed repositories, Loom should encourage explicit repo selection or pass the current repo path/name where a wrapper can do so reliably.

15. The status UI should read the GitNexus repository registry or MCP resources when available. It should prefer the current working directory's detected git root over a global, ambiguous repo.

16. Provider errors must be actionable. Missing Node.js, missing `npx`, missing GitNexus package, no git repository, no indexed repo, stale index, MCP startup failure, and provider tool failure should produce different messages when Loom can distinguish them.

17. GitNexus local data is treated as sensitive. Loom should avoid logging raw source snippets, symbol lists, path-heavy graph output, or registry contents unless logs are already local and intentionally verbose.

18. Network Shares may later store provider configuration, project rules, generated wiki notes, or exported graph summaries as ordinary files. Provider indexes remain machine-local by default.

19. If GitNexus is disabled, missing, or broken, Loom remains fully usable with its native context tools. Provider failure must degrade gracefully.

20. Any future provider-assisted replacement or augmentation of `search_codebase` requires a separate flag, comparison QA, permission review, and rollback plan.

## Open Questions

1. Should the first GitNexus UI live under MCP Servers, AI settings, Knowledge, or a new Repo Intelligence settings page?
2. Resolved for v1: stay copy-command only by default, with a gated in-app `npx gitnexus analyze` path available for QA and opt-in builds. The gated path supports user cancellation, has a fixed timeout, reports startup/exit/timeout errors, and refreshes the status card from the local registry on completion; richer rollback remains follow-up work before this can become default-on.
3. Should GitNexus be globally configured through one MCP server for all indexed repos, or should Loom also support repo-scoped project MCP entries for clearer trust boundaries?
4. Resolved for v1: local OpenAI-compatible and native BYOK models get friendly Loom wrapper names for read/analysis actions, while raw GitNexus MCP tools remain visible and usable through the normal MCP path.
5. Should Loom read `~/.gitnexus/registry.json` directly for status, or query `gitnexus://repos` through MCP only?
6. How should the app present GitNexus `rename` safely, given that it can plan or apply coordinated multi-file changes?
