use super::adapter;
use super::types::{CreateSkillPayload, Skill, UpdateSkillPayload};
use crate::db::helpers;
use crate::db::schema::DbTable;
use crate::db::SqliteDbState;
use rusqlite::Connection;
use std::collections::HashSet;

pub fn load_skill_list(state: &SqliteDbState) -> Result<Vec<Skill>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let rows = helpers::db_list(
        &conn,
        DbTable::Skill,
        Some("json_extract(data, '$.sort_index') ASC, updated_at DESC"),
    )?;
    let mut seen = HashSet::new();
    Ok(rows
        .into_iter()
        .map(adapter::from_db_value)
        .filter(|skill| {
            let key = format!(
                "{}::{}",
                skill.name.to_lowercase(),
                skill.central_path.to_lowercase()
            );
            seen.insert(key)
        })
        .collect())
}

pub fn load_skill(state: &SqliteDbState, id: &str) -> Result<Option<Skill>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    helpers::db_get(&conn, DbTable::Skill, id).map(|v| v.map(adapter::from_db_value))
}

pub fn create_skill(state: &SqliteDbState, payload: CreateSkillPayload) -> Result<Skill, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    create_skill_with_conn(&conn, payload)
}

pub fn create_skill_with_conn(
    conn: &Connection,
    payload: CreateSkillPayload,
) -> Result<Skill, String> {
    let now = chrono::Utc::now().to_rfc3339();

    let skill = Skill {
        name: payload.name,
        description: payload.description,
        source_type: payload.source_type.unwrap_or_else(|| "local".into()),
        source_url: payload.source_url,
        source_branch: payload.source_branch.or(Some("main".into())),
        central_path: payload.central_path.unwrap_or_default(),
        source_root: payload.source_root,
        source_relative_path: payload.source_relative_path,
        source_health: payload.source_health.unwrap_or_else(|| "unknown".into()),
        last_scanned_at: payload.last_scanned_at,
        content_hash: None,
        status: "ok".into(),
        target_path: payload.target_path.unwrap_or_default(),
        tags: payload.tags.unwrap_or_default(),
        notes: payload.notes,
        sort_index: 0,
        ..Default::default()
    };

    let db_value = adapter::to_db_value(&skill);
    let id = helpers::db_create(conn, DbTable::Skill, &db_value)?;
    let mut s = skill;
    s.id = id;
    s.created_at = now.clone();
    s.updated_at = now;
    helpers::db_put(conn, DbTable::Skill, &s.id, &adapter::to_db_value(&s))?;
    Ok(s)
}

pub fn update_skill(
    state: &SqliteDbState,
    id: &str,
    payload: UpdateSkillPayload,
) -> Result<Skill, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let existing =
        helpers::db_get(&conn, DbTable::Skill, id)?.ok_or("Skill not found".to_string())?;
    let mut skill = adapter::from_db_value(existing);

    if let Some(v) = payload.name {
        skill.name = v;
    }
    if let Some(v) = payload.description {
        skill.description = Some(v);
    }
    if let Some(v) = payload.source_type {
        skill.source_type = v;
    }
    if let Some(v) = payload.source_url {
        skill.source_url = Some(v);
    }
    if let Some(v) = payload.source_branch {
        skill.source_branch = Some(v);
    }
    if let Some(v) = payload.central_path {
        skill.central_path = v;
    }
    if let Some(v) = payload.target_path {
        skill.target_path = v;
    }
    if let Some(v) = payload.tags {
        skill.tags = v;
    }
    if let Some(v) = payload.notes {
        skill.notes = Some(v);
    }
    if let Some(v) = payload.source_root {
        skill.source_root = Some(v);
    }
    if let Some(v) = payload.source_relative_path {
        skill.source_relative_path = Some(v);
    }
    if let Some(v) = payload.source_health {
        skill.source_health = v;
    }
    if let Some(v) = payload.last_scanned_at {
        skill.last_scanned_at = Some(v);
    }

    skill.updated_at = chrono::Utc::now().to_rfc3339();
    let db_value = adapter::to_db_value(&skill);
    helpers::db_put(&conn, DbTable::Skill, id, &db_value)?;
    Ok(skill)
}

pub fn delete_skill(state: &SqliteDbState, id: &str) -> Result<bool, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    helpers::db_delete(&conn, DbTable::Skill, id)
}

pub fn save_synced_skill(state: &SqliteDbState, skill: &Skill) -> Result<Skill, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let mut updated = skill.clone();
    updated.updated_at = chrono::Utc::now().to_rfc3339();
    helpers::db_put(
        &conn,
        DbTable::Skill,
        &updated.id,
        &adapter::to_db_value(&updated),
    )?;
    Ok(updated)
}
