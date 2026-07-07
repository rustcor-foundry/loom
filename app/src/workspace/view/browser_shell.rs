//! Feature-gated scaffolding for Loom's local-first browser shell.
//!
//! Keep this module small and model-oriented until each visible shell slice is
//! ready to land. Workspace rendering and command routing should remain owned
//! by `workspace::view`.

#![allow(dead_code)]

use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BrowserShellRegion {
    TopChrome,
    ActivityRail,
    SidePanel,
    BottomDock,
    StatusBar,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LoomResourceKind {
    Local,
    Repo,
    Ssh,
    Sftp,
    Model,
    Mission,
    Settings,
    Loom,
}

impl LoomResourceKind {
    pub(crate) fn scheme(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Repo => "repo",
            Self::Ssh => "ssh",
            Self::Sftp => "sftp",
            Self::Model => "model",
            Self::Mission => "mission",
            Self::Settings => "settings",
            Self::Loom => "loom",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Local => "Local",
            Self::Repo => "Repo",
            Self::Ssh => "SSH",
            Self::Sftp => "SFTP",
            Self::Model => "Model",
            Self::Mission => "Mission",
            Self::Settings => "Settings",
            Self::Loom => "Loom",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct LoomResource {
    pub(crate) kind: LoomResourceKind,
    pub(crate) display: String,
    pub(crate) redacted_uri: String,
}

impl LoomResource {
    pub(crate) fn new(
        kind: LoomResourceKind,
        display: impl Into<String>,
        uri: impl AsRef<str>,
    ) -> Self {
        Self {
            kind,
            display: display.into(),
            redacted_uri: redact_resource_uri(uri.as_ref()),
        }
    }

    pub(crate) fn workspace(display: impl Into<String>) -> Self {
        Self {
            kind: LoomResourceKind::Local,
            display: display.into(),
            redacted_uri: "local://workspace".to_string(),
        }
    }

    pub(crate) fn from_path(
        kind: LoomResourceKind,
        path: &Path,
        fallback_display: impl Into<String>,
    ) -> Self {
        let fallback_display = fallback_display.into();
        let display = path
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.trim().is_empty())
            .map(str::to_string)
            .unwrap_or(fallback_display);
        let uri = format!("{}://{}", kind.scheme(), resource_uri_segment(&display));
        Self::new(kind, display, uri)
    }
}

fn resource_uri_segment(display: &str) -> String {
    let mut segment = String::with_capacity(display.len());
    for ch in display.trim().chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            segment.push(ch);
        } else if ch.is_whitespace() {
            segment.push('-');
        } else {
            segment.push('_');
        }
    }

    if segment.is_empty() {
        "workspace".to_string()
    } else {
        segment
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BrowserShellStatusSeverity {
    Neutral,
    Ready,
    Running,
    Warning,
    Error,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct BrowserShellStatusItem {
    pub(crate) id: &'static str,
    pub(crate) label: String,
    pub(crate) severity: BrowserShellStatusSeverity,
    pub(crate) resource: Option<LoomResource>,
}

impl BrowserShellStatusItem {
    pub(crate) fn new(
        id: &'static str,
        label: impl Into<String>,
        severity: BrowserShellStatusSeverity,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            severity,
            resource: None,
        }
    }

    pub(crate) fn with_resource(mut self, resource: LoomResource) -> Self {
        self.resource = Some(resource);
        self
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum LoomResourceRoute {
    Workspace,
    Repo { display: String },
    SettingsAI,
    SettingsLocalAI,
    SettingsBYOK,
    SshManager,
    NetworkDiagnostics,
    ActiveMission,
}

impl LoomResourceRoute {
    pub(crate) fn parse(uri: &str) -> Result<Self, LoomResourceRouteError> {
        let redacted = redact_resource_uri(uri);
        let (scheme, rest) = redacted
            .split_once("://")
            .ok_or(LoomResourceRouteError::MissingScheme)?;
        let scheme = scheme.trim().to_ascii_lowercase();
        let path = rest
            .split(['?', '#'])
            .next()
            .unwrap_or_default()
            .trim_matches('/');

        match scheme.as_str() {
            "local" if path.eq_ignore_ascii_case("workspace") || path.is_empty() => {
                Ok(Self::Workspace)
            }
            "repo" if !path.is_empty() => Ok(Self::Repo {
                display: path.to_string(),
            }),
            "settings" if path.eq_ignore_ascii_case("ai") => Ok(Self::SettingsAI),
            "settings" if path.eq_ignore_ascii_case("ai/local") => Ok(Self::SettingsLocalAI),
            "settings" if path.eq_ignore_ascii_case("ai/byok") => Ok(Self::SettingsBYOK),
            "ssh" if path.eq_ignore_ascii_case("manager") => Ok(Self::SshManager),
            "loom" if path.eq_ignore_ascii_case("diagnostics/network") => {
                Ok(Self::NetworkDiagnostics)
            }
            "mission" if path.eq_ignore_ascii_case("active") => Ok(Self::ActiveMission),
            _ => Err(LoomResourceRouteError::Unsupported),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LoomResourceRouteError {
    MissingScheme,
    Unsupported,
}

pub(crate) fn redact_resource_uri(uri: &str) -> String {
    let trimmed = uri.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let without_credentials = redact_authority_credentials(trimmed);
    redact_sensitive_query_values(&without_credentials)
}

fn redact_authority_credentials(uri: &str) -> String {
    let Some(scheme_end) = uri.find("://") else {
        return uri.to_string();
    };
    let authority_start = scheme_end + "://".len();
    let authority_end = uri[authority_start..]
        .find(['/', '?', '#'])
        .map(|index| authority_start + index)
        .unwrap_or(uri.len());
    let authority = &uri[authority_start..authority_end];
    let Some(at_index) = authority.rfind('@') else {
        return uri.to_string();
    };

    let mut redacted = String::with_capacity(uri.len());
    redacted.push_str(&uri[..authority_start]);
    redacted.push_str("<redacted>@");
    redacted.push_str(&authority[at_index + 1..]);
    redacted.push_str(&uri[authority_end..]);
    redacted
}

fn redact_sensitive_query_values(uri: &str) -> String {
    let Some(query_start) = uri.find('?') else {
        return uri.to_string();
    };
    let fragment_start = uri[query_start + 1..]
        .find('#')
        .map(|index| query_start + 1 + index)
        .unwrap_or(uri.len());

    let mut redacted = String::with_capacity(uri.len());
    redacted.push_str(&uri[..query_start + 1]);

    let query = &uri[query_start + 1..fragment_start];
    for (index, part) in query.split('&').enumerate() {
        if index > 0 {
            redacted.push('&');
        }

        let (key, value) = part.split_once('=').unwrap_or((part, ""));
        redacted.push_str(key);
        if part.contains('=') {
            redacted.push('=');
            if is_sensitive_query_key(key) {
                redacted.push_str("<redacted>");
            } else {
                redacted.push_str(value);
            }
        }
    }

    redacted.push_str(&uri[fragment_start..]);
    redacted
}

fn is_sensitive_query_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    key.contains("token")
        || key.contains("secret")
        || key.contains("password")
        || key == "key"
        || key.ends_with("_key")
        || key == "api-key"
        || key == "apikey"
        || key == "auth"
        || key == "authorization"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_authority_credentials() {
        assert_eq!(
            redact_resource_uri("ssh://paul:password@example.com:22/home/paul"),
            "ssh://<redacted>@example.com:22/home/paul"
        );
    }

    #[test]
    fn redacts_sensitive_query_values() {
        assert_eq!(
            redact_resource_uri(
                "model://ollama/deepseek?api_key=abc123&region=local&token=xyz#ready",
            ),
            "model://ollama/deepseek?api_key=<redacted>&region=local&token=<redacted>#ready"
        );
    }

    #[test]
    fn keeps_non_sensitive_resource_displayable() {
        assert_eq!(
            redact_resource_uri("repo://loom?branch=main&view=status"),
            "repo://loom?branch=main&view=status"
        );
    }

    #[test]
    fn workspace_resource_uses_stable_safe_uri() {
        let resource = LoomResource::workspace("Loom");
        assert_eq!(resource.kind, LoomResourceKind::Local);
        assert_eq!(resource.display, "Loom");
        assert_eq!(resource.redacted_uri, "local://workspace");
    }

    #[test]
    fn path_resource_uses_basename_not_private_path() {
        let resource = LoomResource::from_path(
            LoomResourceKind::Repo,
            Path::new(r"C:\Users\Paul\Projects\loom"),
            "workspace",
        );
        assert_eq!(resource.kind, LoomResourceKind::Repo);
        assert_eq!(resource.display, "loom");
        assert_eq!(resource.redacted_uri, "repo://loom");
    }

    #[test]
    fn path_resource_sanitizes_uri_segment() {
        let resource =
            LoomResource::from_path(LoomResourceKind::Local, Path::new("My Workspace!"), "Loom");
        assert_eq!(resource.display, "My Workspace!");
        assert_eq!(resource.redacted_uri, "local://My-Workspace_");
    }

    #[test]
    fn parses_supported_resource_routes() {
        assert_eq!(
            LoomResourceRoute::parse("local://workspace"),
            Ok(LoomResourceRoute::Workspace)
        );
        assert_eq!(
            LoomResourceRoute::parse("repo://loom"),
            Ok(LoomResourceRoute::Repo {
                display: "loom".to_string()
            })
        );
        assert_eq!(
            LoomResourceRoute::parse("settings://ai"),
            Ok(LoomResourceRoute::SettingsAI)
        );
        assert_eq!(
            LoomResourceRoute::parse("settings://ai/local"),
            Ok(LoomResourceRoute::SettingsLocalAI)
        );
        assert_eq!(
            LoomResourceRoute::parse("settings://ai/byok"),
            Ok(LoomResourceRoute::SettingsBYOK)
        );
        assert_eq!(
            LoomResourceRoute::parse("ssh://manager"),
            Ok(LoomResourceRoute::SshManager)
        );
        assert_eq!(
            LoomResourceRoute::parse("loom://diagnostics/network"),
            Ok(LoomResourceRoute::NetworkDiagnostics)
        );
        assert_eq!(
            LoomResourceRoute::parse("mission://active"),
            Ok(LoomResourceRoute::ActiveMission)
        );
    }

    #[test]
    fn rejects_unsupported_resource_routes() {
        assert_eq!(
            LoomResourceRoute::parse("https://example.com"),
            Err(LoomResourceRouteError::Unsupported)
        );
        assert_eq!(
            LoomResourceRoute::parse("repo://"),
            Err(LoomResourceRouteError::Unsupported)
        );
        assert_eq!(
            LoomResourceRoute::parse("settings://billing"),
            Err(LoomResourceRouteError::Unsupported)
        );
        assert_eq!(
            LoomResourceRoute::parse("not-a-route"),
            Err(LoomResourceRouteError::MissingScheme)
        );
    }
}
