use super::adapter;
use super::types::{validate_mcp, CreateMcpPayload, McpServer, UpdateMcpPayload};
use crate::db::helpers;
use crate::db::schema::DbTable;
use crate::db::SqliteDbState;
use rusqlite::Connection;

pub fn load_mcp_list(state: &SqliteDbState) -> Result<Vec<McpServer>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let rows = helpers::db_list(
        &conn,
        DbTable::McpServer,
        Some("json_extract(data, '$.sort_index') ASC"),
    )?;
    Ok(rows.into_iter().map(adapter::from_db_value).collect())
}

pub fn load_mcp(state: &SqliteDbState, id: &str) -> Result<Option<McpServer>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    helpers::db_get(&conn, DbTable::McpServer, id).map(|v| v.map(adapter::from_db_value))
}

pub fn create_mcp(state: &SqliteDbState, payload: CreateMcpPayload) -> Result<McpServer, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    create_mcp_with_conn(&conn, payload)
}

pub fn create_mcp_with_conn(
    conn: &Connection,
    payload: CreateMcpPayload,
) -> Result<McpServer, String> {
    let now = chrono::Utc::now().to_rfc3339();
    let mcp = McpServer {
        name: payload.name,
        server_type: payload.server_type.unwrap_or_else(|| "stdio".into()),
        server_config: payload
            .server_config
            .unwrap_or(serde_json::json!({"command": "", "args": []})),
        description: payload.description,
        timeout: payload.timeout,
        tags: payload.tags.unwrap_or_default(),
        notes: payload.notes,
        trusted: payload.trusted.unwrap_or(false),
        ..Default::default()
    };
    validate_mcp(&mcp.server_type, &mcp.server_config, mcp.timeout)?;
    let db_value = adapter::to_db_value(&mcp);
    let id = helpers::db_create(conn, DbTable::McpServer, &db_value)?;
    let mut s = mcp;
    s.id = id;
    s.created_at = now.clone();
    s.updated_at = now;
    helpers::db_put(conn, DbTable::McpServer, &s.id, &adapter::to_db_value(&s))?;
    Ok(s)
}

pub fn update_mcp(
    state: &SqliteDbState,
    id: &str,
    payload: UpdateMcpPayload,
) -> Result<McpServer, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let existing = helpers::db_get(&conn, DbTable::McpServer, id)?
        .ok_or("MCP server not found".to_string())?;
    let mut mcp = adapter::from_db_value(existing);
    if let Some(v) = payload.name {
        mcp.name = v;
    }
    if let Some(v) = payload.server_type {
        mcp.server_type = v;
    }
    if let Some(v) = payload.server_config {
        mcp.server_config = v;
    }
    if let Some(v) = payload.description {
        mcp.description = Some(v);
    }
    if let Some(v) = payload.timeout {
        mcp.timeout = Some(v);
    }
    if let Some(v) = payload.tags {
        mcp.tags = v;
    }
    if let Some(v) = payload.notes {
        mcp.notes = Some(v);
    }
    if let Some(v) = payload.trusted {
        mcp.trusted = v;
    }
    validate_mcp(&mcp.server_type, &mcp.server_config, mcp.timeout)?;
    mcp.updated_at = chrono::Utc::now().to_rfc3339();
    let db_value = adapter::to_db_value(&mcp);
    helpers::db_put(&conn, DbTable::McpServer, id, &db_value)?;
    Ok(mcp)
}

pub fn delete_mcp(state: &SqliteDbState, id: &str) -> Result<bool, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    helpers::db_delete(&conn, DbTable::McpServer, id)
}
