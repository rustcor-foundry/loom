# Network Shares

## Summary

Network Shares gives local-first users a first-class place in Loom to register OS-mounted SMB/NFS shares, mapped drives, and shared folders, then use those folders as a portable library for workflows, notebooks, environment files, MCP configs, rules, and AI context. It borrows Loom Drive's ideas of typed shared assets, folders, status, import/export, and AI visibility, but remains separate from Loom Drive cloud sync and does not require a hosted account.

## Problem

Loom Drive is the right product surface for cloud-backed team sharing, permissions, and web links, but local-first users also need a way to keep Warp assets available across workstations, VMs, and hosts through infrastructure they already control. SMB and NFS are common answers for that need, but they should be treated as filesystems with local trust boundaries rather than as a replacement for Warp's cloud object service.

## Goals

1. Let users register and browse network-backed folders from inside Warp.
2. Make supported Loom assets usable from those folders without a hosted account.
3. Reuse Loom Drive concepts where they make sense: typed assets, folder browsing, status, import/export, conflict awareness, and AI context.
4. Keep the first version readable, auditable, and local-first by storing shared assets as ordinary files.
5. Keep cloud Loom Drive intact for cloud sync, account-backed sharing, team permissions, and web links.
6. Leave room for adjacent local-first tooling, such as repository intelligence providers, to use Network Shares as a portable source of rules, MCP configs, and shared project knowledge without making file sharing depend on those tools.

## Non-goals

1. Network Shares does not implement SMB, NFS, SSHFS, or other network filesystem protocols inside Warp. The operating system owns mounting, credentials, reconnect, and low-level filesystem behavior.
2. Network Shares does not store SMB/NFS usernames, passwords, Kerberos tickets, or private keys.
3. Network Shares does not provide Warp-hosted share links, cloud permissions, team ACLs, or browser access.
4. Network Shares does not replace Loom Drive. A user can use either, both, or neither.
5. Network Shares does not guarantee real-time multi-user collaborative editing in v1.

## Figma

Figma: none provided

## Behavior

1. Network Shares appears as its own area in Warp, separate from Loom Drive. Users can understand at a glance whether they are looking at cloud Loom Drive content or filesystem-backed shared content.

2. Network Shares is available without signing into a hosted account. A logged-out or local-only user can add a share, browse supported files, create supported assets, and use those assets as local AI context.

3. Loom Drive remains account-backed. Enabling or disabling Network Shares does not change Loom Drive cloud sync, team sharing, billing behavior, or account requirements.

4. The empty state explains that the user can add an existing mounted SMB/NFS/share folder or any local folder used as a shared library. The primary action is to add a share root.

5. A user can add a share root by choosing a folder with the OS folder picker or by pasting a path. Supported inputs include:
   - Windows UNC paths such as `\\server\share`.
   - Windows mapped drives such as `Z:\Warp`.
   - macOS mounted volumes such as `/Volumes/team-share`.
   - Linux mounted shares such as `/mnt/team-share` or `/media/team-share`.
   - Ordinary local folders, for testing or single-machine library use.

6. Adding a share validates that the path exists, is a directory, and can be read. If the folder is readable but not writable, Warp adds it as a read-only share.

7. If the path is unavailable, not a directory, or permission is denied, Warp keeps the add flow open and shows a specific error. The error should distinguish at least: not found, not a directory, permission denied, and other I/O failure.

8. Warp does not ask for network credentials when adding a share. If the OS denies access, Warp tells the user to mount or authenticate the share through the operating system.

9. Each registered share has a user-facing name. Warp suggests a name from the folder name or network path, and the user can rename it inside Warp without renaming the folder on disk.

10. The share list shows each share's path, status, and access mode:
    - Online read-write.
    - Online read-only.
    - Offline or unavailable.
    - Error, with a short reason.

11. Removing a registered share from Warp only unregisters the share root. It does not delete files from disk and does not unmount the network filesystem.

12. Opening a share shows a folder tree similar in density and behavior to Loom Drive: rows have icons, names, status where useful, hover affordances, context menus, and keyboard focus behavior consistent with the existing Drive panel.

13. Network Shares recognizes supported Warp asset files:
    - Notebooks from Markdown files.
    - Workflows or prompts from Warp-compatible YAML files.
    - Environment variable collections from `.env`-style files.
    - MCP server configs from structured config files.
    - AI rules, facts, or knowledge notes from Markdown or structured metadata files.

14. Unsupported files may appear as ordinary files when browsing a share, but Warp does not pretend they are editable Warp assets. Users can open them in the terminal, file explorer, or as AI context when the file is readable text.

15. Users can create supported assets inside a writable share. New assets are stored as ordinary files in the selected folder using deterministic, human-readable filenames and the same exported formats Warp already uses where possible.

16. Users can import or copy existing Loom Drive assets into a Network Share. The result is a filesystem-backed copy; it does not stay linked to the original cloud object unless a future feature explicitly introduces linking.

17. Users can export Network Share assets back into Loom Drive when signed in and when the destination Drive space allows that object type. Exporting creates a cloud copy rather than converting the network item in place.

18. Users can open, edit, and save supported assets from a writable share. Saving writes to the backing file. If the file was changed externally since Warp opened it, Warp does not silently overwrite it.

19. When a save conflict is detected, Warp shows a conflict state with actions to reload from disk, keep the local edit as a copy, or inspect both versions. The exact visual design can evolve, but silent data loss is not allowed.

20. If a share becomes unavailable while the user is browsing it, Warp keeps the registered share visible, marks it offline, and disables write actions. Open editors backed by that share should remain readable from their in-memory state and should show that saving is currently unavailable.

21. If a read-only share contains supported assets, users can open and use them, but write, rename, delete, and create actions are disabled or produce a clear read-only explanation.

22. Deleting a Network Share item is a filesystem delete operation, not a Warp-only trash operation. Warp must require explicit confirmation that names the file or folder being deleted and the share it belongs to. If the OS cannot move the item to trash/recycle bin, Warp must make permanent deletion explicit before proceeding.

23. Rename and move actions operate on files and folders inside the share. Warp must prevent actions that would move items outside the registered share root unless the user is using the OS file picker or file explorer outside Warp.

24. Network Shares handles symlinks and junctions conservatively. The UI must not recurse forever through cyclic links, and actions that follow links outside the share root must be explicit or disabled.

25. Large shares load incrementally. Opening a share with many files should not freeze the app; Warp can show loading rows, partial results, and refresh affordances.

26. Users can manually refresh a share. Refreshing re-scans the filesystem and updates recognized items, statuses, and conflict markers.

27. Warp may auto-refresh a share while it is visible, but it must debounce filesystem changes and avoid repeatedly scanning a large share in a way that makes the app sluggish.

28. Network Share content can be used as AI context. Users can attach a selected file, folder, or supported asset to an agent conversation from the share browser, subject to the same size and safety limits as other file context.

29. Local AI can use Network Share context without a hosted account. Cloud AI can use selected Network Share context only through the normal user-visible context attachment path; adding a share must not automatically upload the share's contents.

30. Network Share paths and metadata are local app configuration by default. They are not synced to Loom cloud preferences unless the user explicitly enables a future sync behavior.

31. Network Shares should not leak file contents into telemetry. Error reporting should avoid raw content and should treat share paths as potentially sensitive.

32. Multiple Warp windows use the same registered share list. A refresh or status change in one window should eventually be reflected in other windows.

33. Network Shares must work even when Loom Drive is disabled or unavailable. The reverse is also true: Loom Drive must keep working when Network Shares is disabled.

34. Users should be able to open a share folder or item in the OS file explorer and open a terminal at a share folder from the item context menu.

35. The first version may focus on OS-mounted paths. If future mount helpers are added, they must remain optional and must not be required for users who already mount SMB/NFS shares themselves.

## Adjacent planned work: Repo Intelligence Providers

Network Shares covers portable filesystem-backed assets. Repo Intelligence Providers cover deeper codebase understanding for local and cloud agents. They should be planned together because both features help local-first teams keep context under their control, but they should remain separate products in the app.

GitNexus is the first candidate provider. It is an MCP server that builds a queryable repository knowledge graph and exposes tools for repository operations, symbol context, related-code lookup, code-impact analysis, execution-flow analysis, file history, commit analysis, and branch comparison. That overlaps with Loom's existing file search and codebase search, but adds graph, symbol, and history views that the native context stack does not yet expose as first-class agent tools.

Repo Intelligence Providers should start as optional tool providers rather than replacing Loom's existing context engine. The first user-visible version should:

1. Let users enable a provider per repo or workspace from a local-first settings surface.
2. Support MCP-based providers such as GitNexus without hard-coding their internals into the agent prompt path.
3. Reuse Loom's existing MCP permission, visibility, and tool execution flow so local and cloud models see the same provider capabilities when allowed.
4. Add focused agent tools for capabilities Loom does not already expose well: symbol context, related code, code impact, execution flow, file history, commit history, and branch comparison.
5. Continue using Loom's native context chips, project rules, grep, file reads, and indexed codebase search as the default baseline.
6. Avoid automatically dumping repository graphs or large history summaries into every prompt. Agents should request that context on demand through tools.
7. Allow Network Shares to store provider configuration, shared project rules, and exported repo intelligence notes as ordinary files, while keeping provider indexes local to the machine unless the user explicitly places them on a share.

Repo Intelligence Providers become a possible enhancement to `search_codebase` only after the provider proves reliable, fast, and permission-safe. Until then, they should augment the native tools rather than replace them.

## Open questions

1. Should v1 show unsupported files by default, or should it default to a filtered "Warp assets only" view with a toggle for all files?
2. Which structured filename conventions should become canonical for MCP configs, rules, and facts?
3. Should Network Shares have its own top-level tools panel entry, or should it live as a section under a broader "Knowledge" or "Files" surface?
4. Should Repo Intelligence Providers live under the same broader "Knowledge" surface as Network Shares, or under a code-specific "Repo Intelligence" settings area?
5. Should GitNexus be bundled as an optional packaged MCP server, detected from `PATH`, or installed through a helper flow?
6. Which provider outputs are safe to persist on Network Shares, and which should stay machine-local because they may reveal source code or proprietary structure?
