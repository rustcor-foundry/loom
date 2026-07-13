# SSH Manager and SFTP Browser

Loom includes a local saved-server manager for SSH hosts and an SFTP file browser that opens from those saved hosts. The feature is local-first: server metadata is stored in Loom's local SQLite database, while passwords and passphrases are stored in the operating system keychain.

## What It Does

- Save SSH servers and folders in the left panel.
- Import host entries from `~/.ssh/config` when auto-discovery is enabled.
- Store connection metadata such as host, port, username, auth type, key path, startup command, root password behavior, and notes.
- Connect to a saved server in a new terminal pane.
- Open an editor pane for a saved server without persisting that pane across restarts.
- Open an SFTP browser pane for a saved server.

## SFTP Browser

The SFTP pane provides a file-manager view over a saved SSH server:

- Breadcrumb navigation with back, forward, up, and refresh controls.
- Directory-first file listing with search filtering.
- Upload, download, rename, delete, new folder, move, and file-details actions.
- Drag-and-drop upload support.
- Transfer tracking with cancellation state.
- Remote path normalization and traversal checks for file operations.

SFTP panes are intentionally transient. Closing and reopening Loom does not restore the pane itself; reopen it from the SSH manager tree. Saved server records remain available.

## Settings

SSH settings live under **Settings -> Features**:

| Setting | Purpose |
|---------|---------|
| SSH wrapper | Existing terminal SSH integration behavior |
| SSH auto-discovery | Enables Loom's SSH manager to look for importable hosts from `~/.ssh/config` |

## Storage And Secrets

Loom stores folder and server metadata in local SQLite tables:

- `ssh_nodes`
- `ssh_servers`

Secrets are not stored in those tables. Passwords, passphrases, and root-password values use the OS keychain through the SSH manager secret store.

## Validation

The SSH/SFTP implementation has focused Rust coverage:

- `cargo test -p warp_ssh_manager`
- `cargo test -p warp_sftp`
- `cargo test -p warp sftp_manager --lib -- --test-threads=1`
