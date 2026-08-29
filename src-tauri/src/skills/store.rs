use super::adapter;
use super::types::{CreateSkillPayload, Skill, UpdateSkillPayload};
use crate::db::helpers;
use crate::db::schema::DbTable;
use crate::db::SqliteDbState;
use rusqlite::Connection;
use std::collections::HashSet;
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

fn skill_directory_key(skill: &Skill) -> Option<String> {
    if !skill.central_path.trim().is_empty() {
        return Some(path_key(&skill.central_path));
    }

    let source_root = skill.source_root.as_deref()?.trim();
    let source_relative_path = skill.source_relative_path.as_deref()?.trim();
    let relative_path = Path::new(source_relative_path);
    if source_root.is_empty()
        || source_relative_path.is_empty()
        || relative_path.is_absolute()
        || relative_path
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return None;
    }

    let package_path = Path::new(source_root).join(relative_path);
    Some(path_key(&package_path.to_string_lossy()))
}

fn deduplicate_skill_list(skills: Vec<Skill>) -> Vec<Skill> {
    let mut seen_paths = HashSet::new();
    skills
        .into_iter()
        .filter(|skill| {
            skill_directory_key(skill)
                .map(|path| seen_paths.insert(path))
                .unwrap_or(true)
        })
        .collect()
}

fn validate_skill_identity(
    conn: &Connection,
    skill: &Skill,
    exclude_id: Option<&str>,
) -> Result<(), String> {
    let candidate_path = skill_directory_key(skill);
    for existing in helpers::db_list(conn, DbTable::Skill, None)?
        .into_iter()
        .map(adapter::from_db_value)
        .filter(|existing| Some(existing.id.as_str()) != exclude_id)
    {
        let same_path = candidate_path
            .as_ref()
            .is_some_and(|path| skill_directory_key(&existing).as_ref() == Some(path));
        if same_path {
            return Err(format!(
                "Skill path is already managed by {}: {}",
                existing.name, existing.central_path
            ));
        }
        if existing.name.trim().eq_ignore_ascii_case(skill.name.trim()) && !skill.independent_copy {
            return Err(format!(
                "A different Skill named {} is already managed; set independent_copy to create an independent copy",
                existing.name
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
    Ok(deduplicate_skill_list(
        rows.into_iter().map(adapter::from_db_value).collect(),
    ))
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

pub fn update_scanned_skill_source_with_conn(
    conn: &Connection,
    skill: &Skill,
    source_root: String,
    source_relative_path: String,
) -> Result<Skill, String> {
    let now = chrono::Utc::now().to_rfc3339();
    let mut updated = skill.clone();
    updated.source_root = Some(source_root);
    updated.source_relative_path = Some(source_relative_path);
    updated.source_health = "ok".into();
    updated.last_scanned_at = Some(now.clone());
    updated.updated_at = now;
    helpers::db_put(
        conn,
        DbTable::Skill,
        &updated.id,
        &adapter::to_db_value(&updated),
    )?;
    Ok(updated)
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

pub fn delete_skills(state: &SqliteDbState, ids: &[String]) -> Result<Vec<String>, String> {
    if ids.is_empty() {
        return Err("Select at least one Skill to delete".into());
    }

    let mut unique_ids = HashSet::with_capacity(ids.len());
    for id in ids {
        if id.trim().is_empty() || !unique_ids.insert(id) {
            return Err("Skill IDs must be unique and non-empty".into());
        }
    }

    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let tx = conn
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    for id in ids {
        if helpers::db_get(&tx, DbTable::Skill, id)?.is_none() {
            return Err(format!("Skill {id} was not found during batch deletion"));
        }
    }
    for id in ids {
        if !helpers::db_delete(&tx, DbTable::Skill, id)? {
            return Err(format!("Skill {id} could not be deleted"));
        }
    }
    tx.commit().map_err(|error| error.to_string())?;
    Ok(ids.to_vec())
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

pub fn save_skill_health_sync(
    state: &SqliteDbState,
    checked: Vec<Skill>,
    removed_ids: &[String],
) -> Result<Vec<Skill>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let tx = conn
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    let checked = checked
        .into_iter()
        .map(|mut skill| {
            skill.updated_at = chrono::Utc::now().to_rfc3339();
            helpers::db_put(
                &tx,
                DbTable::Skill,
                &skill.id,
                &adapter::to_db_value(&skill),
            )?;
            Ok(skill)
        })
        .collect::<Result<Vec<_>, String>>()?;
    for id in removed_ids {
        if !helpers::db_delete(&tx, DbTable::Skill, id)? {
            return Err(format!(
                "Skill {id} was not found during health synchronization"
            ));
        }
    }
    tx.commit().map_err(|error| error.to_string())?;
    Ok(checked)
}

#[cfg(test)]
mod tests {
    use super::{
        create_skill, deduplicate_skill_list, delete_skills, load_skill, save_skill_health_sync,
        update_skill,
    };
    use crate::db::SqliteDbState;
    use crate::skills::types::{CreateSkillPayload, Skill, UpdateSkillPayload};

    #[test]
    fn legacy_path_variants_are_hidden_without_merging_same_named_skills() {
        let current = Skill {
            id: "current".into(),
            name: "writing".into(),
            central_path: r"D:\Projects\project-a\skills\writing".into(),
            ..Default::default()
        };
        let legacy = Skill {
            id: "legacy".into(),
            name: "writing".into(),
            central_path: r"d:/projects/project-a/skills/writing/".into(),
            ..Default::default()
        };
        let other_project = Skill {
            id: "other-project".into(),
            name: "writing".into(),
            central_path: r"E:\Projects\project-b\skills\writing".into(),
            ..Default::default()
        };

        let visible = deduplicate_skill_list(vec![current, legacy, other_project]);

        assert_eq!(visible.len(), 2);
        assert_eq!(visible[0].id, "current");
        assert_eq!(visible[1].id, "other-project");
    }

    #[test]
    fn duplicate_paths_are_rejected_and_same_named_skills_require_independent_copy() {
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

        let second = create_skill(
            &state,
            CreateSkillPayload {
                name: "Review".into(),
                central_path: Some(root.join("review-two").to_string_lossy().to_string()),
                independent_copy: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(second.name, "Review");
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
            },
        )
        .is_err());
        assert!(
            load_skill(&state, &copy.id)
                .unwrap()
                .unwrap()
                .independent_copy
        );

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn batch_delete_removes_all_indexes_or_none() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-batch-delete-{}",
            uuid::Uuid::new_v4()
        ));
        let state = SqliteDbState::new(&root).unwrap();
        let first = create_skill(
            &state,
            CreateSkillPayload {
                name: "First".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let second = create_skill(
            &state,
            CreateSkillPayload {
                name: "Second".into(),
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(
            delete_skills(&state, &[first.id.clone(), second.id.clone()]).unwrap(),
            vec![first.id.clone(), second.id.clone()]
        );
        assert!(load_skill(&state, &first.id).unwrap().is_none());
        assert!(load_skill(&state, &second.id).unwrap().is_none());

        let retained = create_skill(
            &state,
            CreateSkillPayload {
                name: "Retained".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(delete_skills(&state, &[retained.id.clone(), "missing".into()]).is_err());
        assert!(load_skill(&state, &retained.id).unwrap().is_some());

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn health_sync_rolls_back_updates_when_index_removal_fails() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-health-sync-rollback-{}",
            uuid::Uuid::new_v4()
        ));
        let state = SqliteDbState::new(&root).unwrap();
        let retained = create_skill(
            &state,
            CreateSkillPayload {
                name: "Retained".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let removed = create_skill(
            &state,
            CreateSkillPayload {
                name: "Removed".into(),
                ..Default::default()
            },
        )
        .unwrap();
        {
            let conn = state.conn.lock().unwrap();
            conn.execute_batch(&format!(
                "CREATE TRIGGER reject_health_delete BEFORE DELETE ON skill \
                 WHEN OLD.id = '{}' BEGIN SELECT RAISE(ABORT, 'forced health sync failure'); END;",
                removed.id
            ))
            .unwrap();
        }
        let mut updated = retained.clone();
        updated.source_health = "ok".into();

        assert!(
            save_skill_health_sync(&state, vec![updated], std::slice::from_ref(&removed.id))
                .is_err()
        );
        assert_eq!(
            load_skill(&state, &retained.id)
                .unwrap()
                .unwrap()
                .source_health,
            "unknown"
        );
        assert!(load_skill(&state, &removed.id).unwrap().is_some());

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }
}
