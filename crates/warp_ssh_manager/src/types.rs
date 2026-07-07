use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 连接状态 —— 仅用于 UI 层显示，不持久化
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConnectionStatus {
    Unknown,
    Online,
    Offline,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum NodeKind {
    Folder,
    Server,
}

impl NodeKind {
    pub fn as_db_str(&self) -> &'static str {
        match self {
            NodeKind::Folder => "folder",
            NodeKind::Server => "server",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "folder" => Some(NodeKind::Folder),
            "server" => Some(NodeKind::Server),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AuthType {
    Password,
    Key,
}

impl AuthType {
    pub fn as_db_str(&self) -> &'static str {
        match self {
            AuthType::Password => "password",
            AuthType::Key => "key",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "password" => Some(AuthType::Password),
            "key" => Some(AuthType::Key),
            _ => None,
        }
    }
}

/// 树节点(folder 或 server),不含 server-only metadata。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SshNode {
    pub id: String,
    pub parent_id: Option<String>,
    pub kind: NodeKind,
    pub name: String,
    pub sort_order: i32,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    /// 仅对 folder 有意义,UI 据此决定是否隐藏子节点。SQLite 持久化让重启后
    /// 状态保持。
    pub is_collapsed: bool,
}

/// Server 节点的连接配置。`password` / `passphrase` 不在此处 — 走 keychain。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SshServerInfo {
    pub node_id: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub auth_type: AuthType,
    pub key_path: Option<String>,
    pub startup_command: Option<String>,
    pub notes: Option<String>,
    pub last_connected_at: Option<NaiveDateTime>,
}

impl SshServerInfo {
    pub fn new_default(node_id: String) -> Self {
        Self {
            node_id,
            host: String::new(),
            port: 22,
            username: String::new(),
            auth_type: AuthType::Password,
            key_path: None,
            startup_command: None,
            notes: None,
            last_connected_at: None,
        }
    }

    /// 从现有服务器克隆配置，生成新的 node_id
    pub fn clone_from_template(source: &Self, new_node_id: String) -> Self {
        Self {
            node_id: new_node_id,
            host: source.host.clone(),
            port: source.port,
            username: source.username.clone(),
            auth_type: source.auth_type,
            key_path: source.key_path.clone(),
            startup_command: source.startup_command.clone(),
            notes: source.notes.clone(),
            last_connected_at: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum SshJumpHopRole {
    Bastion,
    Intermediate,
    Target,
}

impl SshJumpHopRole {
    pub fn as_db_str(&self) -> &'static str {
        match self {
            SshJumpHopRole::Bastion => "bastion",
            SshJumpHopRole::Intermediate => "intermediate",
            SshJumpHopRole::Target => "target",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "bastion" => Some(SshJumpHopRole::Bastion),
            "intermediate" => Some(SshJumpHopRole::Intermediate),
            "target" => Some(SshJumpHopRole::Target),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SshJumpHop {
    pub server_id: String,
    pub role: SshJumpHopRole,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SshJumpRoute {
    pub id: String,
    pub name: String,
    pub hops: Vec<SshJumpHop>,
    pub final_server_id: String,
    pub notes: Option<String>,
}

#[derive(Debug, Error, Eq, PartialEq)]
pub enum SshJumpRouteError {
    #[error("jump route must include at least two hops")]
    TooFewHops,
    #[error("jump route final server must match the last hop")]
    FinalServerMismatch,
    #[error("jump route includes an empty server id")]
    EmptyServerId,
}

impl SshJumpRoute {
    pub fn validate(&self) -> Result<(), SshJumpRouteError> {
        if self.hops.len() < 2 {
            return Err(SshJumpRouteError::TooFewHops);
        }
        if self.hops.iter().any(|hop| hop.server_id.trim().is_empty())
            || self.final_server_id.trim().is_empty()
        {
            return Err(SshJumpRouteError::EmptyServerId);
        }
        if self
            .hops
            .last()
            .is_none_or(|hop| hop.server_id != self.final_server_id)
        {
            return Err(SshJumpRouteError::FinalServerMismatch);
        }
        Ok(())
    }

    pub fn hop_server_ids(&self) -> impl Iterator<Item = &str> {
        self.hops.iter().map(|hop| hop.server_id.as_str())
    }

    pub fn preview_path(&self) -> Result<String, SshJumpRouteError> {
        self.validate()?;
        Ok(self.hop_server_ids().collect::<Vec<_>>().join(" -> "))
    }

    pub fn proxy_jump_server_ids(&self) -> Result<Vec<&str>, SshJumpRouteError> {
        self.validate()?;
        Ok(self
            .hops
            .iter()
            .take(self.hops.len() - 1)
            .map(|hop| hop.server_id.as_str())
            .collect())
    }
}

#[cfg(test)]
mod jump_route_tests {
    use super::*;

    fn route(hops: Vec<&str>, final_server_id: &str) -> SshJumpRoute {
        SshJumpRoute {
            id: "route-1".to_string(),
            name: "Prod through bastion".to_string(),
            hops: hops
                .into_iter()
                .enumerate()
                .map(|(index, server_id)| SshJumpHop {
                    server_id: server_id.to_string(),
                    role: if index == 0 {
                        SshJumpHopRole::Bastion
                    } else {
                        SshJumpHopRole::Target
                    },
                })
                .collect(),
            final_server_id: final_server_id.to_string(),
            notes: None,
        }
    }

    #[test]
    fn validates_explicit_bastion_to_target_route() {
        let route = route(vec!["bastion", "prod"], "prod");

        assert_eq!(route.validate(), Ok(()));
        assert_eq!(
            route.hop_server_ids().collect::<Vec<_>>(),
            vec!["bastion", "prod"]
        );
        assert_eq!(route.preview_path(), Ok("bastion -> prod".to_string()));
        assert_eq!(route.proxy_jump_server_ids(), Ok(vec!["bastion"]));
    }

    #[test]
    fn rejects_route_without_a_jump_hop() {
        let route = route(vec!["prod"], "prod");

        assert_eq!(route.validate(), Err(SshJumpRouteError::TooFewHops));
    }

    #[test]
    fn rejects_route_when_final_server_does_not_match_last_hop() {
        let route = route(vec!["bastion", "prod"], "db");

        assert_eq!(
            route.validate(),
            Err(SshJumpRouteError::FinalServerMismatch)
        );
    }
}
