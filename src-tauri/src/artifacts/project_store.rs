use std::collections::{HashMap, HashSet};

use chrono::Utc;
use rusqlite::Connection;
use serde_json::Value;
use uuid::Uuid;

use crate::db::{helpers, schema::DbTable, SqliteDbState};

use super::store::{artifact_from_db_value, artifact_to_db_value, get_artifact_preferences};
use super::types::{
    Artifact, ArtifactPreferences, ArtifactProject, ArtifactProjectInput, ArtifactProjectListQuery,
    ArtifactProjectListResult, UpdateArtifactMetadataRequest,
};

pub const MAX_PROJECT_NAME_CHARS: usize = 80;
pub const MAX_PROJECT_DESCRIPTION_CHARS: usize = 500;
pub const MAX_ARTIFACT_TAGS: usize = 12;
pub const MAX_TAG_CHARS: usize = 32;
pub const MAX_NOTE_CHARS: usize = 2_000;
const DEFAULT_PROJECT_COLOR: &str = "#64748B";

fn project_to_value(project: &ArtifactProject) -> Result<Value, String> {
    let mut value = serde_json::to_value(project).map_err(|error| error.to_string())?;
    value
        .as_object_mut()
        .ok_or_else(|| "Project serialization did not produce an object".to_string())?
        .remove("id");
    if let Some(object) = value.as_object_mut() {
        object.remove("rootCount");
        object.remove("artifactCount");
    }
    Ok(value)
}

fn project_from_value(value: Value) -> Result<ArtifactProject, String> {
    serde_json::from_value(value).map_err(|error| error.to_string())
}

fn normalize_project_input(
    input: ArtifactProjectInput,
) -> Result<(String, String, String), String> {
    let name = input.name.trim().to_string();
    if name.is_empty() || name.chars().count() > MAX_PROJECT_NAME_CHARS {
        return Err(format!(
            "Project names must contain between 1 and {MAX_PROJECT_NAME_CHARS} characters"
        ));
    }
    let description = input.description.trim().to_string();
    if description.chars().count() > MAX_PROJECT_DESCRIPTION_CHARS {
        return Err(format!(
            "Project descriptions can contain at most {MAX_PROJECT_DESCRIPTION_CHARS} characters"
        ));
    }
    let color = input
        .color
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(DEFAULT_PROJECT_COLOR)
        .to_ascii_uppercase();
    if color.len() != 7
        || !color.starts_with('#')
        || !color[1..].chars().all(|value| value.is_ascii_hexdigit())
    {
        return Err("Project colors must use the #RRGGBB format".into());
    }
    Ok((name, description, color))
}

fn ensure_unique_name(
    conn: &Connection,
    name: &str,
    excluding_id: Option<&str>,
) -> Result<(), String> {
    let exists: bool = conn
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM artifact_project
                WHERE lower(json_extract(data, '$.name')) = lower(?1)
                  AND (?2 IS NULL OR id <> ?2)
            )",
            rusqlite::params![name, excluding_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if exists {
        Err("An artifact project with this name already exists".into())
    } else {
        Ok(())
    }
}

pub fn project_exists(state: &SqliteDbState, id: &str) -> Result<bool, String> {
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    Ok(helpers::db_get(&conn, DbTable::ArtifactProject, id)?.is_some())
}

pub fn list_projects(
    state: &SqliteDbState,
    query: ArtifactProjectListQuery,
) -> Result<ArtifactProjectListResult, String> {
    if query.page == 0 || query.page_size == 0 || query.page_size > 200 {
        return Err("Project pagination is out of range".into());
    }
    let preferences = get_artifact_preferences(state)?;
    let mut root_counts = HashMap::<String, usize>::new();
    for root in preferences.roots {
        if let Some(project_id) = root.project_id {
            *root_counts.entry(project_id).or_default() += 1;
        }
    }
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    let mut artifact_counts = HashMap::<String, usize>::new();
    for value in helpers::db_list(&conn, DbTable::Artifact, None)? {
        if let Some(project_id) = artifact_from_db_value(value)?.project_id {
            *artifact_counts.entry(project_id).or_default() += 1;
        }
    }
    let search = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let mut projects = helpers::db_list(&conn, DbTable::ArtifactProject, Some("updated_at DESC"))?
        .into_iter()
        .map(project_from_value)
        .collect::<Result<Vec<_>, _>>()?;
    for project in &mut projects {
        project.root_count = root_counts.get(&project.id).copied().unwrap_or_default();
        project.artifact_count = artifact_counts
            .get(&project.id)
            .copied()
            .unwrap_or_default();
    }
    if let Some(search) = search {
        let search = search.to_lowercase();
        projects.retain(|project| {
            project.name.to_lowercase().contains(&search)
                || project.description.to_lowercase().contains(&search)
        });
    }
    let total = projects.len();
    let start = (query.page - 1).saturating_mul(query.page_size);
    Ok(ArtifactProjectListResult {
        items: projects
            .into_iter()
            .skip(start)
            .take(query.page_size)
            .collect(),
        total,
        page: query.page,
        page_size: query.page_size,
    })
}

pub fn create_project(
    state: &SqliteDbState,
    input: ArtifactProjectInput,
) -> Result<ArtifactProject, String> {
    let (name, description, color) = normalize_project_input(input)?;
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    ensure_unique_name(&conn, &name, None)?;
    let now = Utc::now().to_rfc3339();
    let project = ArtifactProject {
        id: Uuid::new_v4().to_string(),
        name,
        description,
        color,
        root_count: 0,
        artifact_count: 0,
        created_at: now.clone(),
        updated_at: now,
    };
    helpers::db_put(
        &conn,
        DbTable::ArtifactProject,
        &project.id,
        &project_to_value(&project)?,
    )?;
    Ok(project)
}

pub fn update_project(
    state: &SqliteDbState,
    id: &str,
    input: ArtifactProjectInput,
) -> Result<ArtifactProject, String> {
    let (name, description, color) = normalize_project_input(input)?;
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    let current = helpers::db_get(&conn, DbTable::ArtifactProject, id)?
        .map(project_from_value)
        .transpose()?
        .ok_or_else(|| "The artifact project was not found".to_string())?;
    ensure_unique_name(&conn, &name, Some(id))?;
    let project = ArtifactProject {
        id: id.to_string(),
        name,
        description,
        color,
        root_count: current.root_count,
        artifact_count: current.artifact_count,
        created_at: current.created_at,
        updated_at: Utc::now().to_rfc3339(),
    };
    helpers::db_put(
        &conn,
        DbTable::ArtifactProject,
        id,
        &project_to_value(&project)?,
    )?;
    Ok(project)
}

pub fn delete_project(state: &SqliteDbState, id: &str) -> Result<bool, String> {
    let mut preferences = get_artifact_preferences(state)?;
    let mut conn = state.conn.lock().map_err(|error| error.to_string())?;
    if helpers::db_get(&conn, DbTable::ArtifactProject, id)?.is_none() {
        return Ok(false);
    }
    let transaction = conn.transaction().map_err(|error| error.to_string())?;
    for root in &mut preferences.roots {
        if root.project_id.as_deref() == Some(id) {
            root.project_id = None;
            root.updated_at = Utc::now().to_rfc3339();
        }
    }
    helpers::db_put(
        &transaction,
        DbTable::Settings,
        super::store::ARTIFACT_PREFERENCES_KEY,
        &serde_json::to_value(&preferences).map_err(|error| error.to_string())?,
    )?;
    let artifacts = helpers::db_list(&transaction, DbTable::Artifact, None)?;
    for value in artifacts {
        let mut artifact = artifact_from_db_value(value)?;
        if artifact.project_id.as_deref() == Some(id) {
            artifact.project_id = None;
            artifact.updated_at = Utc::now().to_rfc3339();
            helpers::db_put(
                &transaction,
                DbTable::Artifact,
                &artifact.id,
                &artifact_to_db_value(&artifact)?,
            )?;
        }
    }
    helpers::db_delete(&transaction, DbTable::ArtifactProject, id)?;
    transaction.commit().map_err(|error| error.to_string())?;
    Ok(true)
}

fn normalize_tags(tags: Vec<String>) -> Result<Vec<String>, String> {
    if tags.len() > MAX_ARTIFACT_TAGS {
        return Err(format!(
            "Artifacts can have at most {MAX_ARTIFACT_TAGS} tags"
        ));
    }
    let mut normalized = Vec::new();
    let mut identities = HashSet::new();
    for tag in tags {
        let tag = tag.trim().to_string();
        if tag.is_empty() || tag.chars().count() > MAX_TAG_CHARS {
            return Err(format!(
                "Tags must contain between 1 and {MAX_TAG_CHARS} characters"
            ));
        }
        if identities.insert(tag.to_lowercase()) {
            normalized.push(tag);
        }
    }
    Ok(normalized)
}

pub fn update_artifact_metadata(
    state: &SqliteDbState,
    request: UpdateArtifactMetadataRequest,
) -> Result<Artifact, String> {
    let note = request.note.trim().to_string();
    if note.chars().count() > MAX_NOTE_CHARS {
        return Err(format!(
            "Notes can contain at most {MAX_NOTE_CHARS} characters"
        ));
    }
    if let Some(project_id) = request.project_id.as_deref() {
        if !project_exists(state, project_id)? {
            return Err("The selected artifact project does not exist".into());
        }
    }
    let tags = normalize_tags(request.tags)?;
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    let mut artifact = super::store::get_artifact(&conn, &request.id)?
        .ok_or_else(|| "The artifact record was not found".to_string())?;
    artifact.project_id = request.project_id;
    artifact.tags = tags;
    artifact.note = note;
    artifact.is_favorite = request.is_favorite;
    artifact.updated_at = Utc::now().to_rfc3339();
    helpers::db_put(
        &conn,
        DbTable::Artifact,
        &artifact.id,
        &artifact_to_db_value(&artifact)?,
    )?;
    Ok(artifact)
}

pub fn assign_root_project(
    state: &SqliteDbState,
    root_id: &str,
    project_id: Option<String>,
) -> Result<ArtifactPreferences, String> {
    if let Some(id) = project_id.as_deref() {
        if !project_exists(state, id)? {
            return Err("The selected artifact project does not exist".into());
        }
    }
    let preferences = get_artifact_preferences(state)?;
    if !preferences.roots.iter().any(|root| root.id == root_id) {
        return Err("The artifact scan root was not found".into());
    }
    let inputs = preferences
        .roots
        .into_iter()
        .map(|root| super::types::ArtifactScanRootInput {
            id: Some(root.id.clone()),
            path: root.path,
            source: root.source,
            enabled: root.enabled,
            categories: root.categories,
            project_id: if root.id == root_id {
                project_id.clone()
            } else {
                root.project_id
            },
        })
        .collect();
    super::store::save_artifact_preferences(state, inputs)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::artifacts::store::{insert_artifact, new_artifact, NewArtifact};
    use crate::artifacts::types::{ArtifactCategory, ArtifactScanRootInput};

    fn state() -> (std::path::PathBuf, SqliteDbState) {
        let path = std::env::temp_dir().join(format!("artifact-project-{}", Uuid::new_v4()));
        fs::create_dir_all(&path).unwrap();
        let state = SqliteDbState::new(&path).unwrap();
        (path, state)
    }

    #[test]
    fn project_crud_metadata_and_delete_only_unlink_records() {
        let (temp, state) = state();
        let root = temp.join("root");
        fs::create_dir(&root).unwrap();
        let file = root.join("kept.md");
        fs::write(&file, "keep").unwrap();
        let project = create_project(
            &state,
            ArtifactProjectInput {
                name: "Website".into(),
                description: "Launch".into(),
                color: Some("#123ABC".into()),
            },
        )
        .unwrap();
        assert!(create_project(
            &state,
            ArtifactProjectInput {
                name: "website".into(),
                description: String::new(),
                color: None,
            }
        )
        .is_err());
        let project = update_project(
            &state,
            &project.id,
            ArtifactProjectInput {
                name: "Website launch".into(),
                description: "Updated launch workspace".into(),
                color: Some("#456DEF".into()),
            },
        )
        .unwrap();
        assert_eq!(project.name, "Website launch");
        assert_eq!(project.description, "Updated launch workspace");
        assert_eq!(project.color, "#456DEF");
        super::super::store::save_artifact_preferences(
            &state,
            vec![ArtifactScanRootInput {
                id: Some("root-1".into()),
                path: root.to_string_lossy().to_string(),
                source: "Codex".into(),
                enabled: true,
                categories: vec![ArtifactCategory::Document],
                project_id: Some(project.id.clone()),
            }],
        )
        .unwrap();
        let mut artifact = new_artifact(NewArtifact {
            name: "kept.md".into(),
            path: file.to_string_lossy().to_string(),
            extension: ".md".into(),
            category: ArtifactCategory::Document,
            source: "Codex".into(),
            source_root_id: "root-1".into(),
            size_bytes: 4,
            modified_at: Utc::now().to_rfc3339(),
        });
        artifact.project_id = Some(project.id.clone());
        insert_artifact(&state.conn.lock().unwrap(), &artifact).unwrap();
        let updated = update_artifact_metadata(
            &state,
            UpdateArtifactMetadataRequest {
                id: artifact.id.clone(),
                project_id: Some(project.id.clone()),
                tags: vec![" Review ".into(), "review".into()],
                note: "Ready".into(),
                is_favorite: true,
            },
        )
        .unwrap();
        assert_eq!(updated.tags, vec!["Review"]);
        assert!(updated.is_favorite);
        let filtered = super::super::store::list_artifacts(
            &state,
            super::super::types::ArtifactListQuery {
                project_id: Some(project.id.clone()),
                tags: vec!["review".into()],
                favorite_only: true,
                ..super::super::types::ArtifactListQuery::default()
            },
        )
        .unwrap();
        assert_eq!(filtered.total, 1);
        assert!(assign_root_project(&state, "root-1", Some("missing-project".into())).is_err());
        let unbound = assign_root_project(&state, "root-1", None).unwrap();
        assert!(unbound.roots[0].project_id.is_none());
        let rebound = assign_root_project(&state, "root-1", Some(project.id.clone())).unwrap();
        assert_eq!(
            rebound.roots[0].project_id.as_deref(),
            Some(project.id.as_str())
        );

        assert!(delete_project(&state, &project.id).unwrap());
        assert!(file.exists());
        assert!(get_artifact_preferences(&state).unwrap().roots[0]
            .project_id
            .is_none());
        assert!(
            super::super::store::get_artifact(&state.conn.lock().unwrap(), &artifact.id)
                .unwrap()
                .unwrap()
                .project_id
                .is_none()
        );
        let unclassified = super::super::store::list_artifacts(
            &state,
            super::super::types::ArtifactListQuery {
                unclassified_only: true,
                ..super::super::types::ArtifactListQuery::default()
            },
        )
        .unwrap();
        assert_eq!(unclassified.total, 1);
        let _ = fs::remove_dir_all(temp);
    }
}
