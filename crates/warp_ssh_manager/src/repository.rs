//! Diesel CRUD over `ssh_nodes` + `ssh_servers`。返回的全部是 `crate::types`
//! 里的 plain 数据结构,把 ORM 细节挡在 crate 边界内。
//!
//! 所有写操作都把 sort_order 默认放在同 parent 下当前最大 +1,UI 不关心顺序时
//! 直接 append。move_node 调用方负责传新的 sort_order。

use chrono::Utc;
use diesel::prelude::*;
use diesel::result::Error as DieselError;
use diesel::sqlite::SqliteConnection;
use thiserror::Error;
use uuid::Uuid;

use crate::ssh_config_parser::SshConfigCandidate;
use crate::types::{
    AuthType, NodeKind, SshJumpHop, SshJumpHopRole, SshJumpRoute, SshJumpRouteError, SshNode,
    SshServerInfo,
};
use persistence::model::{
    NewSshJumpRoute, NewSshJumpRouteHop, NewSshNode, NewSshServer, SshJumpRouteHopRow,
    SshJumpRouteRow, SshNodeRow, SshServerRow,
};
use persistence::schema::{ssh_jump_route_hops, ssh_jump_routes, ssh_nodes, ssh_servers};

#[derive(Debug, Error)]
pub enum SshRepositoryError {
    #[error("database error: {0}")]
    Db(#[from] DieselError),
    #[error("node not found: {0}")]
    NotFound(String),
    #[error("invalid value in db column `{column}`: {value}")]
    InvalidEnum { column: &'static str, value: String },
    #[error("invalid jump route: {0}")]
    InvalidJumpRoute(#[from] SshJumpRouteError),
    #[error("ssh config candidate has no ProxyJump hops: {0}")]
    NoProxyJumpCandidate(String),
    #[error("ssh config ProxyJump alias matches multiple saved servers: {0}")]
    AmbiguousProxyJumpAlias(String),
}

/// 数据访问层。每个方法都接受 `&mut SqliteConnection`,调用方持有连接,
/// 这样事务边界由调用方决定(典型 UI 模型层每次操作开一个新事务)。
pub struct SshRepository;

impl SshRepository {
    /// 列所有节点(folder + server),不含详情。调用方排成树。
    pub fn list_nodes(conn: &mut SqliteConnection) -> Result<Vec<SshNode>, SshRepositoryError> {
        let rows: Vec<SshNodeRow> = ssh_nodes::table
            .order((ssh_nodes::parent_id.asc(), ssh_nodes::sort_order.asc()))
            .load(conn)?;
        rows.into_iter().map(node_from_row).collect()
    }

    pub fn get_server(
        conn: &mut SqliteConnection,
        node_id: &str,
    ) -> Result<Option<SshServerInfo>, SshRepositoryError> {
        let row: Option<SshServerRow> = ssh_servers::table.find(node_id).first(conn).optional()?;
        row.map(server_from_row).transpose()
    }

    pub fn create_folder(
        conn: &mut SqliteConnection,
        parent_id: Option<&str>,
        name: &str,
    ) -> Result<SshNode, SshRepositoryError> {
        let id = new_uuid();
        let sort = next_sort_order(conn, parent_id)?;
        diesel::insert_into(ssh_nodes::table)
            .values(NewSshNode {
                id: &id,
                parent_id,
                kind: NodeKind::Folder.as_db_str(),
                name,
                sort_order: sort,
            })
            .execute(conn)?;
        Self::get_node(conn, &id)
    }

    pub fn create_server(
        conn: &mut SqliteConnection,
        parent_id: Option<&str>,
        name: &str,
        info: &SshServerInfo,
    ) -> Result<SshNode, SshRepositoryError> {
        let id = new_uuid();
        let sort = next_sort_order(conn, parent_id)?;
        conn.transaction::<_, DieselError, _>(|conn| {
            diesel::insert_into(ssh_nodes::table)
                .values(NewSshNode {
                    id: &id,
                    parent_id,
                    kind: NodeKind::Server.as_db_str(),
                    name,
                    sort_order: sort,
                })
                .execute(conn)?;
            diesel::insert_into(ssh_servers::table)
                .values(NewSshServer {
                    node_id: &id,
                    host: &info.host,
                    port: info.port as i32,
                    username: &info.username,
                    auth_type: info.auth_type.as_db_str(),
                    key_path: info.key_path.as_deref(),
                    startup_command: info.startup_command.as_deref(),
                    notes: info.notes.as_deref(),
                })
                .execute(conn)?;
            Ok(())
        })?;
        Self::get_node(conn, &id)
    }

    pub fn rename_node(
        conn: &mut SqliteConnection,
        node_id: &str,
        new_name: &str,
    ) -> Result<(), SshRepositoryError> {
        let n = diesel::update(ssh_nodes::table.find(node_id))
            .set((
                ssh_nodes::name.eq(new_name),
                ssh_nodes::updated_at.eq(Utc::now().naive_utc()),
            ))
            .execute(conn)?;
        if n == 0 {
            return Err(SshRepositoryError::NotFound(node_id.to_string()));
        }
        Ok(())
    }

    pub fn update_server(
        conn: &mut SqliteConnection,
        info: &SshServerInfo,
    ) -> Result<(), SshRepositoryError> {
        let n = diesel::update(ssh_servers::table.find(&info.node_id))
            .set((
                ssh_servers::host.eq(&info.host),
                ssh_servers::port.eq(info.port as i32),
                ssh_servers::username.eq(&info.username),
                ssh_servers::auth_type.eq(info.auth_type.as_db_str()),
                ssh_servers::key_path.eq(info.key_path.as_deref()),
                ssh_servers::startup_command.eq(info.startup_command.as_deref()),
                ssh_servers::notes.eq(info.notes.as_deref()),
            ))
            .execute(conn)?;
        if n == 0 {
            return Err(SshRepositoryError::NotFound(info.node_id.clone()));
        }
        diesel::update(ssh_nodes::table.find(&info.node_id))
            .set(ssh_nodes::updated_at.eq(Utc::now().naive_utc()))
            .execute(conn)?;
        Ok(())
    }

    /// 删除节点,ON DELETE CASCADE 会同步删 children + ssh_servers 行。
    /// 调用方负责清 keychain 里对应的 secret。
    pub fn delete_node(
        conn: &mut SqliteConnection,
        node_id: &str,
    ) -> Result<(), SshRepositoryError> {
        let n = diesel::delete(ssh_nodes::table.find(node_id)).execute(conn)?;
        if n == 0 {
            return Err(SshRepositoryError::NotFound(node_id.to_string()));
        }
        Ok(())
    }

    /// 同时支持改 parent + 改顺序。new_parent_id=None 表示移到 root。
    pub fn move_node(
        conn: &mut SqliteConnection,
        node_id: &str,
        new_parent_id: Option<&str>,
        new_sort_order: i32,
    ) -> Result<(), SshRepositoryError> {
        let n = diesel::update(ssh_nodes::table.find(node_id))
            .set((
                ssh_nodes::parent_id.eq(new_parent_id),
                ssh_nodes::sort_order.eq(new_sort_order),
                ssh_nodes::updated_at.eq(Utc::now().naive_utc()),
            ))
            .execute(conn)?;
        if n == 0 {
            return Err(SshRepositoryError::NotFound(node_id.to_string()));
        }
        Ok(())
    }

    /// Move a node to the end of the target parent. `new_parent_id = None` moves it to root.
    pub fn move_node_to_end(
        conn: &mut SqliteConnection,
        node_id: &str,
        new_parent_id: Option<&str>,
    ) -> Result<(), SshRepositoryError> {
        let sort = next_sort_order_excluding(conn, new_parent_id, node_id)?;
        Self::move_node(conn, node_id, new_parent_id, sort)
    }

    pub fn touch_last_connected(
        conn: &mut SqliteConnection,
        node_id: &str,
    ) -> Result<(), SshRepositoryError> {
        diesel::update(ssh_servers::table.find(node_id))
            .set(ssh_servers::last_connected_at.eq(Some(Utc::now().naive_utc())))
            .execute(conn)?;
        Ok(())
    }

    /// 更新单个 folder 的折叠状态。Server 节点也允许设(虽然 UI 不用),
    /// 简化调用方逻辑。
    pub fn set_collapsed(
        conn: &mut SqliteConnection,
        node_id: &str,
        collapsed: bool,
    ) -> Result<(), SshRepositoryError> {
        let n = diesel::update(ssh_nodes::table.find(node_id))
            .set((
                ssh_nodes::is_collapsed.eq(collapsed),
                ssh_nodes::updated_at.eq(Utc::now().naive_utc()),
            ))
            .execute(conn)?;
        if n == 0 {
            return Err(SshRepositoryError::NotFound(node_id.to_string()));
        }
        Ok(())
    }

    /// 把所有 folder 节点的 `is_collapsed` 一次性设成给定值。
    pub fn set_all_folders_collapsed(
        conn: &mut SqliteConnection,
        collapsed: bool,
    ) -> Result<(), SshRepositoryError> {
        diesel::update(ssh_nodes::table.filter(ssh_nodes::kind.eq(NodeKind::Folder.as_db_str())))
            .set((
                ssh_nodes::is_collapsed.eq(collapsed),
                ssh_nodes::updated_at.eq(Utc::now().naive_utc()),
            ))
            .execute(conn)?;
        Ok(())
    }

    pub fn list_jump_routes(
        conn: &mut SqliteConnection,
    ) -> Result<Vec<SshJumpRoute>, SshRepositoryError> {
        let rows: Vec<SshJumpRouteRow> = ssh_jump_routes::table
            .order(ssh_jump_routes::name.asc())
            .load(conn)?;
        rows.into_iter()
            .map(|row| jump_route_from_row(conn, row))
            .collect()
    }

    pub fn get_jump_route(
        conn: &mut SqliteConnection,
        route_id: &str,
    ) -> Result<Option<SshJumpRoute>, SshRepositoryError> {
        let row: Option<SshJumpRouteRow> = ssh_jump_routes::table
            .find(route_id)
            .first(conn)
            .optional()?;
        row.map(|row| jump_route_from_row(conn, row)).transpose()
    }

    pub fn create_jump_route(
        conn: &mut SqliteConnection,
        route: &SshJumpRoute,
    ) -> Result<SshJumpRoute, SshRepositoryError> {
        route.validate()?;
        ensure_route_servers_exist(conn, route)?;
        let route_id = if route.id.trim().is_empty() {
            new_uuid()
        } else {
            route.id.clone()
        };
        conn.transaction::<_, SshRepositoryError, _>(|conn| {
            diesel::insert_into(ssh_jump_routes::table)
                .values(NewSshJumpRoute {
                    id: &route_id,
                    name: &route.name,
                    final_server_id: &route.final_server_id,
                    notes: route.notes.as_deref(),
                })
                .execute(conn)?;
            insert_jump_route_hops(conn, &route_id, &route.hops)?;
            Ok(())
        })?;
        Self::get_jump_route(conn, &route_id)?
            .ok_or_else(|| SshRepositoryError::NotFound(route_id.clone()))
    }

    pub fn create_jump_route_from_proxy_jump_candidate(
        conn: &mut SqliteConnection,
        candidate: &SshConfigCandidate,
        route_name: Option<&str>,
        notes: Option<&str>,
    ) -> Result<SshJumpRoute, SshRepositoryError> {
        let proxy_jump = candidate
            .proxy_jump
            .as_ref()
            .ok_or_else(|| SshRepositoryError::NoProxyJumpCandidate(candidate.alias.clone()))?;
        let mut aliases = proxy_jump
            .iter()
            .map(|hop| proxy_jump_route_alias(hop))
            .filter(|alias| !alias.is_empty())
            .collect::<Vec<_>>();
        if aliases.is_empty() {
            return Err(SshRepositoryError::NoProxyJumpCandidate(
                candidate.alias.clone(),
            ));
        }
        aliases.push(candidate.alias.clone());

        let mut hops = Vec::with_capacity(aliases.len());
        for (index, alias) in aliases.iter().enumerate() {
            let server_id = find_server_id_by_host_alias(conn, alias)?;
            let role = if index == 0 {
                SshJumpHopRole::Bastion
            } else if index == aliases.len() - 1 {
                SshJumpHopRole::Target
            } else {
                SshJumpHopRole::Intermediate
            };
            hops.push(SshJumpHop { server_id, role });
        }

        let hop_server_ids = hops
            .iter()
            .map(|hop| hop.server_id.as_str())
            .collect::<Vec<_>>();
        if let Some(existing) = Self::list_jump_routes(conn)?
            .into_iter()
            .find(|route| route.hop_server_ids().eq(hop_server_ids.iter().copied()))
        {
            return Ok(existing);
        }

        let route = SshJumpRoute {
            id: String::new(),
            name: route_name
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| {
                    format!(
                        "{} via {}",
                        candidate.alias,
                        aliases[..aliases.len() - 1].join(", ")
                    )
                }),
            final_server_id: hops.last().expect("route has final hop").server_id.clone(),
            hops,
            notes: notes.map(str::to_string),
        };
        Self::create_jump_route(conn, &route)
    }

    pub fn update_jump_route(
        conn: &mut SqliteConnection,
        route: &SshJumpRoute,
    ) -> Result<(), SshRepositoryError> {
        route.validate()?;
        ensure_route_servers_exist(conn, route)?;
        let updated = conn.transaction::<_, SshRepositoryError, _>(|conn| {
            let updated = diesel::update(ssh_jump_routes::table.find(&route.id))
                .set((
                    ssh_jump_routes::name.eq(&route.name),
                    ssh_jump_routes::final_server_id.eq(&route.final_server_id),
                    ssh_jump_routes::notes.eq(route.notes.as_deref()),
                    ssh_jump_routes::updated_at.eq(Utc::now().naive_utc()),
                ))
                .execute(conn)?;
            if updated == 0 {
                return Ok(updated);
            }
            diesel::delete(
                ssh_jump_route_hops::table.filter(ssh_jump_route_hops::route_id.eq(&route.id)),
            )
            .execute(conn)?;
            insert_jump_route_hops(conn, &route.id, &route.hops)?;
            Ok(updated)
        })?;
        if updated == 0 {
            return Err(SshRepositoryError::NotFound(route.id.clone()));
        }
        Ok(())
    }

    pub fn delete_jump_route(
        conn: &mut SqliteConnection,
        route_id: &str,
    ) -> Result<(), SshRepositoryError> {
        let n = diesel::delete(ssh_jump_routes::table.find(route_id)).execute(conn)?;
        if n == 0 {
            return Err(SshRepositoryError::NotFound(route_id.to_string()));
        }
        Ok(())
    }

    fn get_node(conn: &mut SqliteConnection, node_id: &str) -> Result<SshNode, SshRepositoryError> {
        let row: SshNodeRow = ssh_nodes::table
            .find(node_id)
            .first(conn)
            .map_err(|e| match e {
                DieselError::NotFound => SshRepositoryError::NotFound(node_id.to_string()),
                other => SshRepositoryError::Db(other),
            })?;
        node_from_row(row)
    }
}

fn ensure_route_servers_exist(
    conn: &mut SqliteConnection,
    route: &SshJumpRoute,
) -> Result<(), SshRepositoryError> {
    for server_id in route.hop_server_ids() {
        let exists = ssh_servers::table
            .find(server_id)
            .select(ssh_servers::node_id)
            .first::<String>(conn)
            .optional()?
            .is_some();
        if !exists {
            return Err(SshRepositoryError::NotFound(server_id.to_string()));
        }
    }
    Ok(())
}

fn find_server_id_by_host_alias(
    conn: &mut SqliteConnection,
    alias: &str,
) -> Result<String, SshRepositoryError> {
    let ids = ssh_servers::table
        .filter(ssh_servers::host.eq(alias))
        .select(ssh_servers::node_id)
        .order(ssh_servers::node_id.asc())
        .limit(2)
        .load::<String>(conn)?;
    match ids.as_slice() {
        [id] => Ok(id.clone()),
        [] => Err(SshRepositoryError::NotFound(alias.to_string())),
        _ => Err(SshRepositoryError::AmbiguousProxyJumpAlias(
            alias.to_string(),
        )),
    }
}

fn proxy_jump_route_alias(raw: &str) -> String {
    let raw = raw.trim();
    let host_port = raw.rsplit('@').next().unwrap_or(raw);
    if let Some(stripped) = host_port.strip_prefix('[')
        && let Some((host, _)) = stripped.split_once(']')
    {
        return host.to_string();
    }
    if host_port.matches(':').count() == 1 {
        return host_port
            .split_once(':')
            .map(|(host, _)| host)
            .unwrap_or(host_port)
            .to_string();
    }
    host_port.to_string()
}

fn insert_jump_route_hops(
    conn: &mut SqliteConnection,
    route_id: &str,
    hops: &[SshJumpHop],
) -> Result<(), SshRepositoryError> {
    for (index, hop) in hops.iter().enumerate() {
        diesel::insert_into(ssh_jump_route_hops::table)
            .values(NewSshJumpRouteHop {
                route_id,
                server_id: &hop.server_id,
                hop_order: index as i32,
                role: hop.role.as_db_str(),
            })
            .execute(conn)?;
    }
    Ok(())
}

fn next_sort_order(
    conn: &mut SqliteConnection,
    parent_id: Option<&str>,
) -> Result<i32, SshRepositoryError> {
    let max: Option<i32> = match parent_id {
        Some(p) => ssh_nodes::table
            .filter(ssh_nodes::parent_id.eq(p))
            .select(diesel::dsl::max(ssh_nodes::sort_order))
            .first(conn)?,
        None => ssh_nodes::table
            .filter(ssh_nodes::parent_id.is_null())
            .select(diesel::dsl::max(ssh_nodes::sort_order))
            .first(conn)?,
    };
    Ok(max.unwrap_or(-1) + 1)
}

fn next_sort_order_excluding(
    conn: &mut SqliteConnection,
    parent_id: Option<&str>,
    exclude_node_id: &str,
) -> Result<i32, SshRepositoryError> {
    let max: Option<i32> = match parent_id {
        Some(p) => ssh_nodes::table
            .filter(ssh_nodes::parent_id.eq(p))
            .filter(ssh_nodes::id.ne(exclude_node_id))
            .select(diesel::dsl::max(ssh_nodes::sort_order))
            .first(conn)?,
        None => ssh_nodes::table
            .filter(ssh_nodes::parent_id.is_null())
            .filter(ssh_nodes::id.ne(exclude_node_id))
            .select(diesel::dsl::max(ssh_nodes::sort_order))
            .first(conn)?,
    };
    Ok(max.unwrap_or(-1) + 1)
}

fn new_uuid() -> String {
    Uuid::new_v4().to_string()
}

fn node_from_row(r: SshNodeRow) -> Result<SshNode, SshRepositoryError> {
    let kind = NodeKind::parse(&r.kind).ok_or_else(|| SshRepositoryError::InvalidEnum {
        column: "ssh_nodes.kind",
        value: r.kind.clone(),
    })?;
    Ok(SshNode {
        id: r.id,
        parent_id: r.parent_id,
        kind,
        name: r.name,
        sort_order: r.sort_order,
        created_at: r.created_at,
        updated_at: r.updated_at,
        is_collapsed: r.is_collapsed,
    })
}

fn server_from_row(r: SshServerRow) -> Result<SshServerInfo, SshRepositoryError> {
    let auth = AuthType::parse(&r.auth_type).ok_or_else(|| SshRepositoryError::InvalidEnum {
        column: "ssh_servers.auth_type",
        value: r.auth_type.clone(),
    })?;
    Ok(SshServerInfo {
        node_id: r.node_id,
        host: r.host,
        port: r.port as u16,
        username: r.username,
        auth_type: auth,
        key_path: r.key_path,
        startup_command: r.startup_command,
        notes: r.notes,
        last_connected_at: r.last_connected_at,
    })
}

fn jump_route_from_row(
    conn: &mut SqliteConnection,
    row: SshJumpRouteRow,
) -> Result<SshJumpRoute, SshRepositoryError> {
    let hop_rows: Vec<SshJumpRouteHopRow> = ssh_jump_route_hops::table
        .filter(ssh_jump_route_hops::route_id.eq(&row.id))
        .order(ssh_jump_route_hops::hop_order.asc())
        .load(conn)?;
    let hops = hop_rows
        .into_iter()
        .map(hop_from_row)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SshJumpRoute {
        id: row.id,
        name: row.name,
        hops,
        final_server_id: row.final_server_id,
        notes: row.notes,
    })
}

fn hop_from_row(row: SshJumpRouteHopRow) -> Result<SshJumpHop, SshRepositoryError> {
    let role = SshJumpHopRole::parse(&row.role).ok_or_else(|| SshRepositoryError::InvalidEnum {
        column: "ssh_jump_route_hops.role",
        value: row.role.clone(),
    })?;
    Ok(SshJumpHop {
        server_id: row.server_id,
        role,
    })
}

/// 测试用:把 SSH 相关 migrations 全部跑一遍在内存 SQLite。新增 migration
/// 时这里要追加 include_str!。
#[cfg(test)]
pub(crate) fn setup_in_memory() -> SqliteConnection {
    use diesel::connection::SimpleConnection;
    let mut conn = SqliteConnection::establish(":memory:").unwrap();
    conn.batch_execute("PRAGMA foreign_keys = ON;").unwrap();
    for up in [
        include_str!(
            "../../persistence/migrations/2026-05-04-120000_add_ssh_manager_tables/up.sql"
        ),
        include_str!(
            "../../persistence/migrations/2026-05-04-130000_add_ssh_nodes_is_collapsed/up.sql"
        ),
        include_str!(
            "../../persistence/migrations/2026-05-23-140000_add_startup_command_and_notes/up.sql"
        ),
        include_str!("../../persistence/migrations/2026-06-07-120000_add_ssh_jump_routes/up.sql"),
    ] {
        conn.batch_execute(up).unwrap();
    }
    conn
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_server(name: &str) -> SshServerInfo {
        SshServerInfo {
            node_id: String::new(), // 由 create_server 分配
            host: format!("{name}.example.com"),
            port: 22,
            username: "root".into(),
            auth_type: AuthType::Password,
            key_path: None,
            startup_command: None,
            notes: None,
            last_connected_at: None,
        }
    }

    fn config_alias_server(alias: &str) -> SshServerInfo {
        let mut server = sample_server(alias);
        server.host = alias.to_string();
        server
    }

    fn proxy_jump_candidate(alias: &str, hops: Vec<&str>) -> SshConfigCandidate {
        SshConfigCandidate {
            alias: alias.to_string(),
            hostname: None,
            user: None,
            port: None,
            identity_file: None,
            proxy_jump: Some(hops.into_iter().map(str::to_string).collect()),
        }
    }

    fn route(id: &str, first: &str, second: &str) -> SshJumpRoute {
        SshJumpRoute {
            id: id.to_string(),
            name: "Prod through bastion".to_string(),
            hops: vec![
                SshJumpHop {
                    server_id: first.to_string(),
                    role: SshJumpHopRole::Bastion,
                },
                SshJumpHop {
                    server_id: second.to_string(),
                    role: SshJumpHopRole::Target,
                },
            ],
            final_server_id: second.to_string(),
            notes: Some("maintenance route".to_string()),
        }
    }

    #[test]
    fn create_and_list_root_folder() {
        let mut conn = setup_in_memory();
        let f = SshRepository::create_folder(&mut conn, None, "Prod").unwrap();
        assert_eq!(f.kind, NodeKind::Folder);
        assert_eq!(f.name, "Prod");
        assert!(f.parent_id.is_none());

        let all = SshRepository::list_nodes(&mut conn).unwrap();
        assert_eq!(all.len(), 1);
    }

    #[test]
    fn nested_folders_and_server() {
        let mut conn = setup_in_memory();
        let prod = SshRepository::create_folder(&mut conn, None, "Prod").unwrap();
        let web = SshRepository::create_folder(&mut conn, Some(&prod.id), "Web").unwrap();
        let srv = SshRepository::create_server(
            &mut conn,
            Some(&web.id),
            "edge1",
            &sample_server("edge1"),
        )
        .unwrap();

        let all = SshRepository::list_nodes(&mut conn).unwrap();
        assert_eq!(all.len(), 3);
        let by_id: std::collections::HashMap<_, _> =
            all.into_iter().map(|n| (n.id.clone(), n)).collect();
        assert_eq!(by_id[&web.id].parent_id.as_deref(), Some(prod.id.as_str()));
        assert_eq!(by_id[&srv.id].parent_id.as_deref(), Some(web.id.as_str()));

        let server = SshRepository::get_server(&mut conn, &srv.id)
            .unwrap()
            .unwrap();
        assert_eq!(server.host, "edge1.example.com");
        assert_eq!(server.port, 22);
    }

    #[test]
    fn sort_order_appends_within_parent() {
        let mut conn = setup_in_memory();
        let a = SshRepository::create_folder(&mut conn, None, "A").unwrap();
        let b = SshRepository::create_folder(&mut conn, None, "B").unwrap();
        let c = SshRepository::create_folder(&mut conn, None, "C").unwrap();
        assert_eq!(a.sort_order, 0);
        assert_eq!(b.sort_order, 1);
        assert_eq!(c.sort_order, 2);

        // 不同 parent 各自从 0 开始
        let child = SshRepository::create_folder(&mut conn, Some(&a.id), "child").unwrap();
        assert_eq!(child.sort_order, 0);
    }

    #[test]
    fn rename_and_update_server() {
        let mut conn = setup_in_memory();
        let s =
            SshRepository::create_server(&mut conn, None, "old", &sample_server("foo")).unwrap();
        SshRepository::rename_node(&mut conn, &s.id, "new").unwrap();
        let mut info = SshRepository::get_server(&mut conn, &s.id)
            .unwrap()
            .unwrap();
        info.host = "bar.example.com".into();
        info.port = 2222;
        info.auth_type = AuthType::Key;
        info.key_path = Some("/k".into());
        SshRepository::update_server(&mut conn, &info).unwrap();

        let got = SshRepository::get_server(&mut conn, &s.id)
            .unwrap()
            .unwrap();
        assert_eq!(got.host, "bar.example.com");
        assert_eq!(got.port, 2222);
        assert_eq!(got.auth_type, AuthType::Key);
        assert_eq!(got.key_path.as_deref(), Some("/k"));
    }

    #[test]
    fn delete_cascades_to_children_and_server_row() {
        let mut conn = setup_in_memory();
        let parent = SshRepository::create_folder(&mut conn, None, "P").unwrap();
        let _child =
            SshRepository::create_server(&mut conn, Some(&parent.id), "c", &sample_server("c"))
                .unwrap();
        SshRepository::delete_node(&mut conn, &parent.id).unwrap();

        assert!(SshRepository::list_nodes(&mut conn).unwrap().is_empty());
    }

    #[test]
    fn move_node_changes_parent_and_order() {
        let mut conn = setup_in_memory();
        let a = SshRepository::create_folder(&mut conn, None, "A").unwrap();
        let b = SshRepository::create_folder(&mut conn, None, "B").unwrap();
        let leaf =
            SshRepository::create_server(&mut conn, Some(&a.id), "x", &sample_server("x")).unwrap();

        SshRepository::move_node(&mut conn, &leaf.id, Some(&b.id), 5).unwrap();
        let nodes = SshRepository::list_nodes(&mut conn).unwrap();
        let leaf_now = nodes.iter().find(|n| n.id == leaf.id).unwrap();
        assert_eq!(leaf_now.parent_id.as_deref(), Some(b.id.as_str()));
        assert_eq!(leaf_now.sort_order, 5);
    }

    #[test]
    fn delete_missing_returns_not_found() {
        let mut conn = setup_in_memory();
        let err = SshRepository::delete_node(&mut conn, "nope").unwrap_err();
        assert!(matches!(err, SshRepositoryError::NotFound(_)));
    }

    #[test]
    fn move_node_to_end_from_folder_a_to_folder_b() {
        let mut conn = setup_in_memory();
        let a = SshRepository::create_folder(&mut conn, None, "A").unwrap();
        let b = SshRepository::create_folder(&mut conn, None, "B").unwrap();
        let srv =
            SshRepository::create_server(&mut conn, Some(&a.id), "srv1", &sample_server("srv1"))
                .unwrap();

        SshRepository::move_node_to_end(&mut conn, &srv.id, Some(&b.id)).unwrap();

        let nodes = SshRepository::list_nodes(&mut conn).unwrap();
        let moved = nodes.iter().find(|n| n.id == srv.id).unwrap();
        assert_eq!(moved.parent_id.as_deref(), Some(b.id.as_str()));
        assert_eq!(moved.sort_order, 0);
    }

    #[test]
    fn move_node_to_end_to_root() {
        let mut conn = setup_in_memory();
        let folder = SshRepository::create_folder(&mut conn, None, "F").unwrap();
        let srv = SshRepository::create_server(
            &mut conn,
            Some(&folder.id),
            "srv1",
            &sample_server("srv1"),
        )
        .unwrap();

        SshRepository::move_node_to_end(&mut conn, &srv.id, None).unwrap();

        let nodes = SshRepository::list_nodes(&mut conn).unwrap();
        let moved = nodes.iter().find(|n| n.id == srv.id).unwrap();
        assert!(moved.parent_id.is_none());
    }

    #[test]
    fn move_node_to_end_appends_after_existing_children() {
        let mut conn = setup_in_memory();
        let folder = SshRepository::create_folder(&mut conn, None, "F").unwrap();
        let _s1 =
            SshRepository::create_server(&mut conn, Some(&folder.id), "s1", &sample_server("s1"))
                .unwrap();
        let _s2 =
            SshRepository::create_server(&mut conn, Some(&folder.id), "s2", &sample_server("s2"))
                .unwrap();

        let other = SshRepository::create_folder(&mut conn, None, "Other").unwrap();
        let srv = SshRepository::create_server(
            &mut conn,
            Some(&other.id),
            "mover",
            &sample_server("mover"),
        )
        .unwrap();

        SshRepository::move_node_to_end(&mut conn, &srv.id, Some(&folder.id)).unwrap();

        let nodes = SshRepository::list_nodes(&mut conn).unwrap();
        let moved = nodes.iter().find(|n| n.id == srv.id).unwrap();
        assert_eq!(moved.sort_order, 2);
        assert_eq!(moved.parent_id.as_deref(), Some(folder.id.as_str()));
    }

    #[test]
    fn move_node_to_end_uses_existing_order_when_moving_within_same_parent() {
        let mut conn = setup_in_memory();
        let folder = SshRepository::create_folder(&mut conn, None, "F").unwrap();
        let srv = SshRepository::create_server(
            &mut conn,
            Some(&folder.id),
            "srv1",
            &sample_server("srv1"),
        )
        .unwrap();

        SshRepository::move_node_to_end(&mut conn, &srv.id, Some(&folder.id)).unwrap();

        let nodes = SshRepository::list_nodes(&mut conn).unwrap();
        let moved = nodes.iter().find(|n| n.id == srv.id).unwrap();
        assert_eq!(moved.sort_order, 0);
        assert_eq!(moved.parent_id.as_deref(), Some(folder.id.as_str()));
    }

    #[test]
    fn move_node_to_end_missing_node_returns_not_found() {
        let mut conn = setup_in_memory();
        let err = SshRepository::move_node_to_end(&mut conn, "nonexistent", None).unwrap_err();
        assert!(matches!(err, SshRepositoryError::NotFound(_)));
    }

    #[test]
    fn create_list_update_and_delete_jump_route() {
        let mut conn = setup_in_memory();
        let bastion =
            SshRepository::create_server(&mut conn, None, "bastion", &sample_server("bastion"))
                .unwrap();
        let prod =
            SshRepository::create_server(&mut conn, None, "prod", &sample_server("prod")).unwrap();
        let standby =
            SshRepository::create_server(&mut conn, None, "standby", &sample_server("standby"))
                .unwrap();

        let created =
            SshRepository::create_jump_route(&mut conn, &route("route-1", &bastion.id, &prod.id))
                .unwrap();
        assert_eq!(created.id, "route-1");
        assert_eq!(
            created.preview_path().unwrap(),
            format!("{} -> {}", bastion.id, prod.id)
        );

        let routes = SshRepository::list_jump_routes(&mut conn).unwrap();
        assert_eq!(routes, vec![created.clone()]);

        let mut updated = created;
        updated.name = "Prod through standby".to_string();
        updated.hops = vec![
            SshJumpHop {
                server_id: standby.id.clone(),
                role: SshJumpHopRole::Bastion,
            },
            SshJumpHop {
                server_id: prod.id.clone(),
                role: SshJumpHopRole::Target,
            },
        ];
        SshRepository::update_jump_route(&mut conn, &updated).unwrap();
        let got = SshRepository::get_jump_route(&mut conn, "route-1")
            .unwrap()
            .unwrap();
        assert_eq!(got.name, "Prod through standby");
        assert_eq!(
            got.proxy_jump_server_ids().unwrap(),
            vec![standby.id.as_str()]
        );

        SshRepository::delete_jump_route(&mut conn, "route-1").unwrap();
        assert!(
            SshRepository::get_jump_route(&mut conn, "route-1")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn create_jump_route_rejects_missing_server_reference() {
        let mut conn = setup_in_memory();
        let bastion =
            SshRepository::create_server(&mut conn, None, "bastion", &sample_server("bastion"))
                .unwrap();
        let err = SshRepository::create_jump_route(
            &mut conn,
            &route("route-1", &bastion.id, "missing-prod"),
        )
        .unwrap_err();

        assert!(matches!(err, SshRepositoryError::NotFound(id) if id == "missing-prod"));
    }

    #[test]
    fn create_jump_route_from_proxy_jump_candidate_resolves_saved_aliases() {
        let mut conn = setup_in_memory();
        let bastion = SshRepository::create_server(
            &mut conn,
            None,
            "bastion",
            &config_alias_server("bastion"),
        )
        .unwrap();
        let prod =
            SshRepository::create_server(&mut conn, None, "prod", &config_alias_server("prod"))
                .unwrap();
        let candidate = proxy_jump_candidate("prod", vec!["bastion"]);

        let route = SshRepository::create_jump_route_from_proxy_jump_candidate(
            &mut conn,
            &candidate,
            None,
            Some("Imported from ~/.ssh/config"),
        )
        .unwrap();

        assert_eq!(route.name, "prod via bastion");
        assert_eq!(route.final_server_id, prod.id);
        assert_eq!(route.notes.as_deref(), Some("Imported from ~/.ssh/config"));
        assert_eq!(
            route.hops,
            vec![
                SshJumpHop {
                    server_id: bastion.id,
                    role: SshJumpHopRole::Bastion,
                },
                SshJumpHop {
                    server_id: prod.id,
                    role: SshJumpHopRole::Target,
                },
            ]
        );
    }

    #[test]
    fn create_jump_route_from_proxy_jump_candidate_normalizes_hop_hosts() {
        let mut conn = setup_in_memory();
        let edge =
            SshRepository::create_server(&mut conn, None, "edge", &config_alias_server("edge"))
                .unwrap();
        let bastion = SshRepository::create_server(
            &mut conn,
            None,
            "bastion",
            &config_alias_server("bastion"),
        )
        .unwrap();
        let app = SshRepository::create_server(&mut conn, None, "app", &config_alias_server("app"))
            .unwrap();
        let candidate = proxy_jump_candidate("app", vec!["edge", "user@bastion:2222"]);

        let route = SshRepository::create_jump_route_from_proxy_jump_candidate(
            &mut conn,
            &candidate,
            Some("App route"),
            None,
        )
        .unwrap();

        assert_eq!(route.name, "App route");
        assert_eq!(
            route.hops,
            vec![
                SshJumpHop {
                    server_id: edge.id,
                    role: SshJumpHopRole::Bastion,
                },
                SshJumpHop {
                    server_id: bastion.id,
                    role: SshJumpHopRole::Intermediate,
                },
                SshJumpHop {
                    server_id: app.id,
                    role: SshJumpHopRole::Target,
                },
            ]
        );
    }

    #[test]
    fn create_jump_route_from_proxy_jump_candidate_is_idempotent() {
        let mut conn = setup_in_memory();
        SshRepository::create_server(&mut conn, None, "bastion", &config_alias_server("bastion"))
            .unwrap();
        SshRepository::create_server(&mut conn, None, "prod", &config_alias_server("prod"))
            .unwrap();
        let candidate = proxy_jump_candidate("prod", vec!["bastion"]);

        let first = SshRepository::create_jump_route_from_proxy_jump_candidate(
            &mut conn, &candidate, None, None,
        )
        .unwrap();
        let second = SshRepository::create_jump_route_from_proxy_jump_candidate(
            &mut conn, &candidate, None, None,
        )
        .unwrap();

        assert_eq!(first, second);
        assert_eq!(SshRepository::list_jump_routes(&mut conn).unwrap().len(), 1);
    }

    #[test]
    fn create_jump_route_from_proxy_jump_candidate_rejects_missing_alias() {
        let mut conn = setup_in_memory();
        SshRepository::create_server(&mut conn, None, "prod", &config_alias_server("prod"))
            .unwrap();
        let candidate = proxy_jump_candidate("prod", vec!["missing"]);

        let err = SshRepository::create_jump_route_from_proxy_jump_candidate(
            &mut conn, &candidate, None, None,
        )
        .unwrap_err();

        assert!(matches!(err, SshRepositoryError::NotFound(alias) if alias == "missing"));
    }

    #[test]
    fn create_jump_route_from_proxy_jump_candidate_rejects_ambiguous_alias() {
        let mut conn = setup_in_memory();
        SshRepository::create_server(
            &mut conn,
            None,
            "bastion-a",
            &config_alias_server("bastion"),
        )
        .unwrap();
        SshRepository::create_server(
            &mut conn,
            None,
            "bastion-b",
            &config_alias_server("bastion"),
        )
        .unwrap();
        SshRepository::create_server(&mut conn, None, "prod", &config_alias_server("prod"))
            .unwrap();
        let candidate = proxy_jump_candidate("prod", vec!["bastion"]);

        let err = SshRepository::create_jump_route_from_proxy_jump_candidate(
            &mut conn, &candidate, None, None,
        )
        .unwrap_err();

        assert!(
            matches!(err, SshRepositoryError::AmbiguousProxyJumpAlias(alias) if alias == "bastion")
        );
    }

    #[test]
    fn create_jump_route_from_proxy_jump_candidate_requires_proxy_jump() {
        let mut conn = setup_in_memory();
        let mut candidate = proxy_jump_candidate("prod", vec![]);
        candidate.proxy_jump = None;

        let err = SshRepository::create_jump_route_from_proxy_jump_candidate(
            &mut conn, &candidate, None, None,
        )
        .unwrap_err();

        assert!(matches!(err, SshRepositoryError::NoProxyJumpCandidate(alias) if alias == "prod"));
    }

    #[test]
    fn deleting_server_cascades_jump_route() {
        let mut conn = setup_in_memory();
        let bastion =
            SshRepository::create_server(&mut conn, None, "bastion", &sample_server("bastion"))
                .unwrap();
        let prod =
            SshRepository::create_server(&mut conn, None, "prod", &sample_server("prod")).unwrap();
        SshRepository::create_jump_route(&mut conn, &route("route-1", &bastion.id, &prod.id))
            .unwrap();

        SshRepository::delete_node(&mut conn, &prod.id).unwrap();

        assert!(
            SshRepository::get_jump_route(&mut conn, "route-1")
                .unwrap()
                .is_none()
        );
    }
}
