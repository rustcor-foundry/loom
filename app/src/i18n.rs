pub(crate) fn t(key: &'static str) -> &'static str {
    match key {
        "workspace-left-panel-ssh-manager" => "SSH manager",
        "workspace-left-panel-ssh-manager-tree-empty" => "No SSH hosts yet",
        "workspace-left-panel-ssh-manager-menu-new-folder" => "New folder",
        "workspace-left-panel-ssh-manager-menu-new-server" => "New server",
        "workspace-left-panel-ssh-manager-menu-rename" => "Rename",
        "workspace-left-panel-ssh-manager-menu-delete" => "Delete",
        "workspace-left-panel-ssh-manager-menu-edit" => "Edit",
        "workspace-left-panel-ssh-manager-menu-clone" => "Clone",
        "workspace-left-panel-ssh-manager-menu-connect" => "Connect",
        "workspace-left-panel-ssh-manager-menu-sftp" => "File Manager",
        "workspace-left-panel-ssh-manager-error-name-required" => "Name is required",
        "workspace-left-panel-ssh-manager-error-port-invalid" => "Port must be between 1 and 65535",
        "workspace-left-panel-ssh-manager-error-host-required" => "Host is required",
        "workspace-left-panel-ssh-manager-detail-key-path" => "Key path",
        "workspace-left-panel-ssh-manager-auth-password" => "Password",
        "workspace-left-panel-ssh-manager-auth-key" => "SSH key",
        "workspace-left-panel-ssh-manager-detail-auth" => "Authentication",
        "workspace-left-panel-ssh-manager-save" => "Save",
        "workspace-left-panel-ssh-manager-connect" => "Connect",
        "workspace-left-panel-ssh-manager-test" => "Test",
        "workspace-left-panel-ssh-manager-testing" => "Testing...",
        "workspace-left-panel-ssh-manager-status-saved" => "Saved",
        "workspace-left-panel-ssh-manager-status-online" => "Online",
        "workspace-left-panel-ssh-manager-status-offline" => "Offline",
        "workspace-left-panel-ssh-manager-status-unknown" => "Not tested",
        "workspace-left-panel-ssh-manager-pane-folder-body" => {
            "Select a server or create a new one in this folder."
        }
        "workspace-left-panel-ssh-manager-server-missing" => "SSH server not found",
        "workspace-left-panel-ssh-manager-field-name" => "Name",
        "workspace-left-panel-ssh-manager-detail-host" => "Host",
        "workspace-left-panel-ssh-manager-detail-port" => "Port",
        "workspace-left-panel-ssh-manager-detail-user" => "User",
        "workspace-left-panel-ssh-manager-passphrase" => "Passphrase",
        "workspace-left-panel-ssh-manager-root-password-placeholder" => "Optional root password",
        "workspace-left-panel-ssh-manager-startup-command-placeholder" => {
            "Optional command to run after login"
        }
        "workspace-left-panel-ssh-manager-notes-placeholder" => "Notes",
        "workspace-left-panel-ssh-manager-startup-command" => "Startup command",
        "workspace-left-panel-ssh-manager-root-password" => "Root password",
        "terminal-su-root-password-confirm" => "Fill root password",
        "terminal-su-root-password-confirm-subtitle" => {
            "Use the saved root password for this SSH host"
        }
        "terminal-su-root-password-cancel" => "Cancel",
        "workspace-left-panel-ssh-manager-notes" => "Notes",
        "workspace-left-panel-ssh-manager-field-group" => "Group",
        "workspace-left-panel-ssh-manager-group-root" => "Root",
        "workspace-left-panel-ssh-manager-candidates-header" => "From ~/.ssh/config",
        "workspace-left-panel-ssh-manager-candidates-not-found" => "~/.ssh/config not found",
        "workspace-left-panel-ssh-manager-candidates-empty" => "No importable SSH hosts found",
        "workspace-left-panel-ssh-manager-candidates-error" => "Could not read SSH config",
        "workspace-left-panel-ssh-manager-candidates-added" => "Added",
        "toggle-suffix-ssh-auto-discovery" => "auto-discover SSH hosts",
        "toggle-suffix-link-tooltip" => "show tooltips when clicking links",
        _ => key,
    }
}
