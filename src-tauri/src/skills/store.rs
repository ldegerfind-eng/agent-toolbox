use super::adapter;
use super::types::{CreateSkillPayload, Skill, UpdateSkillPayload};
use crate::db::helpers;
use crate::db::schema::DbTable;
use crate::db::SqliteDbState;
use rusqlite::Connection;
use std::path::{Path, PathBuf};

fn path_key(path: &str) -> String {
    let normalized = Path::new(path).canonicalize().unwrap_or_else(|_| {
        let mut normalized = PathBuf::new();
        for component in Path::new(path).components() {
            match component {
                std::path::Component::CurDir => {}
                std::path::Component::ParentDir => {
                    normalized.pop();
                }
                _ => normalized.push(component.as_os_str()),
            }
        }
        normalized
    });
    #[cfg(windows)]
    let normalized = {
        let value = normalized.to_string_lossy();
        if let Some(rest) = value.strip_prefix(r"\\?\UNC\") {
            PathBuf::from(format!(r"\\{rest}"))
        } else if let Some(rest) = value.strip_prefix(r"\\?\") {
            PathBuf::from(rest)
        } else {
            normalized
        }
    };
    let value = normalized
        .to_string_lossy()
        .trim_end_matches(['/', '\\'])
        .to_string();
    if cfg!(windows) {
        value.to_lowercase()
    } else {
        value
    }
}

fn validate_skill_identity(
    conn: &Connection,
    skill: &Skill,
    exclude_id: Option<&str>,
) -> Result<(), String> {
    let skill_name = skill.name.trim();
    if skill_name.is_empty() {
        return Err("Skill name is required".into());
    }
    let candidate_path =
        (!skill.central_path.trim().is_empty()).then(|| path_key(&skill.central_path));
    for existing in helpers::db_list(conn, DbTable::Skill, None)?
        .into_iter()
        .map(adapter::from_db_value)
        .filter(|existing| Some(existing.id.as_str()) != exclude_id)
    {
        if candidate_path.as_ref().is_some_and(|path| {
            !existing.central_path.trim().is_empty() && *path == path_key(&existing.central_path)
        }) {
            return Err(format!(
                "Skill path is already managed by {}: {}",
                existing.name, existing.central_path
            ));
        }
        if existing.name.trim().eq_ignore_ascii_case(skill_name) && !skill.independent_copy {
            return Err(format!(
                "A managed Skill already uses this name: {skill_name}. Mark it as an independent copy to keep both."
            ));
        }
    }
    Ok(())
}

pub fn load_skill_list(state: &SqliteDbState) -> Result<Vec<Skill>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let rows = helpers::db_list(
        &conn,
        DbTable::Skill,
        Some("json_extract(data, '$.sort_index') ASC, updated_at DESC"),
    )?;
    Ok(rows.into_iter().map(adapter::from_db_value).collect())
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
        health_message: None,
        last_scanned_at: payload.last_scanned_at,
        last_checked_at: None,
        content_hash: None,
        status: "ok".into(),
        target_path: payload.target_path.unwrap_or_default(),
        tags: payload.tags.unwrap_or_default(),
        notes: payload.notes,
        sort_index: 0,
        independent_copy: payload.independent_copy.unwrap_or(false),
        ..Default::default()
    };

    validate_skill_identity(conn, &skill, None)?;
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
    if let Some(v) = payload.independent_copy {
        skill.independent_copy = v;
    }

    validate_skill_identity(&conn, &skill, Some(id))?;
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

#[cfg(test)]
mod tests {
    use super::{create_skill, update_skill};
    use crate::db::SqliteDbState;
    use crate::skills::types::{CreateSkillPayload, UpdateSkillPayload};

    #[test]
    fn duplicate_paths_are_rejected_and_duplicate_names_require_independent_copy() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-identity-{}",
            uuid::Uuid::new_v4()
        ));
        let state = SqliteDbState::new(&root).unwrap();
        let first = create_skill(
            &state,
            CreateSkillPayload {
                name: "Review".into(),
                central_path: Some(root.join("review-one").to_string_lossy().to_string()),
                ..Default::default()
            },
        )
        .unwrap();

        assert!(create_skill(
            &state,
            CreateSkillPayload {
                name: "Review".into(),
                central_path: Some(root.join("review-two").to_string_lossy().to_string()),
                ..Default::default()
            }
        )
        .is_err());
        assert!(create_skill(
            &state,
            CreateSkillPayload {
                name: "Other".into(),
                central_path: Some(first.central_path.clone()),
                independent_copy: Some(true),
                ..Default::default()
            }
        )
        .is_err());
        let copy = create_skill(
            &state,
            CreateSkillPayload {
                name: "Review".into(),
                central_path: Some(root.join("review-copy").to_string_lossy().to_string()),
                independent_copy: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(copy.independent_copy);
        assert!(update_skill(
            &state,
            &copy.id,
            UpdateSkillPayload {
                independent_copy: Some(false),
                ..Default::default()
            }
        )
        .is_err());

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }
}
