use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::Path;

use chrono::Utc;
use rusqlite::Connection;
use serde_json::Value;
use uuid::Uuid;

use crate::db::{helpers, schema::DbTable, SqliteDbState};
use crate::scan::is_directory_link;

use super::path::is_within_root;
use super::path::{canonicalize_existing, path_identity};
use super::scanner::{extension_and_category, is_disallowed_system_root, MAX_ARTIFACT_FILE_SIZE};
use super::types::{
    AdoptArtifactCandidatesRequest, AdoptArtifactChangesRequest, Artifact, ArtifactCandidate,
    ArtifactCategory, ArtifactChangeKind, ArtifactListQuery, ArtifactListResult,
    ArtifactPreferences, ArtifactScanRoot, ArtifactScanRootInput, ArtifactSortBy, ArtifactStatus,
    ArtifactView, SortDirection,
};

pub const ARTIFACT_PREFERENCES_KEY: &str = "artifact_preferences";
pub const MAX_PAGE_SIZE: usize = 200;
pub const MAX_ADOPTION_CANDIDATES: usize = 1_000;
pub const MAX_ADOPTION_REQUEST_BYTES: usize = 2 * 1024 * 1024;

pub(crate) fn artifact_to_db_value(artifact: &Artifact) -> Result<Value, String> {
    let mut value = serde_json::to_value(artifact).map_err(|error| error.to_string())?;
    let object = value
        .as_object_mut()
        .ok_or_else(|| "Artifact serialization did not produce an object".to_string())?;
    object.remove("id");
    object.insert(
        "path_identity".into(),
        Value::String(path_identity(Path::new(&artifact.path))),
    );
    Ok(value)
}

pub(crate) fn artifact_from_db_value(value: Value) -> Result<Artifact, String> {
    serde_json::from_value(value).map_err(|error| error.to_string())
}

pub fn get_artifact_preferences(state: &SqliteDbState) -> Result<ArtifactPreferences, String> {
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    helpers::db_get(&conn, DbTable::Settings, ARTIFACT_PREFERENCES_KEY)?
        .map(serde_json::from_value)
        .transpose()
        .map_err(|error| error.to_string())
        .map(|value| value.unwrap_or_default())
}

pub fn save_artifact_preferences(
    state: &SqliteDbState,
    inputs: Vec<ArtifactScanRootInput>,
) -> Result<ArtifactPreferences, String> {
    let current = get_artifact_preferences(state)?;
    let now = Utc::now().to_rfc3339();
    let mut root_ids = HashSet::new();
    let mut path_identities = HashSet::new();
    let mut roots = Vec::with_capacity(inputs.len());

    for input in inputs {
        let source = input.source.trim();
        if source.is_empty() {
            return Err("Every scan root must have a source name".into());
        }
        if input.categories.is_empty() {
            return Err("Every scan root must allow at least one file category".into());
        }
        if let Some(project_id) = input.project_id.as_deref() {
            if !super::project_store::project_exists(state, project_id)? {
                return Err("The selected artifact project does not exist".into());
            }
        }

        let category_count = input
            .categories
            .iter()
            .copied()
            .collect::<HashSet<ArtifactCategory>>()
            .len();
        if category_count != input.categories.len() {
            return Err("A scan root contains duplicate file categories".into());
        }

        let canonical = canonicalize_existing(Path::new(input.path.trim()))?;
        if is_disallowed_system_root(&canonical) {
            return Err("System directories cannot be used as artifact scan roots".into());
        }
        let metadata = std::fs::symlink_metadata(&canonical).map_err(|error| {
            format!("Unable to inspect the selected scan root: {}", error.kind())
        })?;
        if !metadata.is_dir() || is_directory_link(&canonical, metadata.file_type().is_symlink()) {
            return Err("A scan root must be a real directory, not a file or link".into());
        }

        let identity = path_identity(&canonical);
        if !path_identities.insert(identity) {
            return Err("The same scan root cannot be added more than once".into());
        }

        let id = input.id.unwrap_or_else(|| Uuid::new_v4().to_string());
        if !root_ids.insert(id.clone()) {
            return Err("Scan root identifiers must be unique".into());
        }
        let existing = current.roots.iter().find(|root| root.id == id);
        roots.push(ArtifactScanRoot {
            id,
            path: canonical.to_string_lossy().to_string(),
            source: source.to_string(),
            enabled: input.enabled,
            categories: input.categories,
            project_id: input.project_id,
            created_at: existing
                .map(|root| root.created_at.clone())
                .unwrap_or_else(|| now.clone()),
            updated_at: now.clone(),
        });
    }

    let preferences = ArtifactPreferences { roots };
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    helpers::db_put(
        &conn,
        DbTable::Settings,
        ARTIFACT_PREFERENCES_KEY,
        &serde_json::to_value(&preferences).map_err(|error| error.to_string())?,
    )?;
    Ok(preferences)
}

pub fn artifact_path_exists(conn: &Connection, path: &Path) -> Result<bool, String> {
    conn.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM artifact
            WHERE json_extract(data, '$.path_identity') = ?1
        )",
        [path_identity(path)],
        |row| row.get(0),
    )
    .map_err(|error| error.to_string())
}

pub fn insert_artifact(conn: &Connection, artifact: &Artifact) -> Result<(), String> {
    let value = artifact_to_db_value(artifact)?;
    let json = serde_json::to_string(&value).map_err(|error| error.to_string())?;
    conn.execute(
        "INSERT INTO artifact (id, data, created_at, updated_at) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![artifact.id, json, artifact.created_at, artifact.updated_at],
    )
    .map_err(|error| {
        if error.to_string().contains("idx_artifact_path_identity") {
            "This file is already in the artifact library".to_string()
        } else {
            error.to_string()
        }
    })?;
    Ok(())
}

pub fn get_artifact(conn: &Connection, id: &str) -> Result<Option<Artifact>, String> {
    helpers::db_get(conn, DbTable::Artifact, id)?
        .map(artifact_from_db_value)
        .transpose()
}

pub fn list_artifacts(
    state: &SqliteDbState,
    query: ArtifactListQuery,
) -> Result<ArtifactListResult, String> {
    if query.page == 0 {
        return Err("Page numbers start at 1".into());
    }
    if query.page_size == 0 || query.page_size > MAX_PAGE_SIZE {
        return Err(format!("Page size must be between 1 and {MAX_PAGE_SIZE}"));
    }

    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    let mut all = helpers::db_list(&conn, DbTable::Artifact, None)?
        .into_iter()
        .map(artifact_from_db_value)
        .collect::<Result<Vec<_>, _>>()?;
    let mut sources = all
        .iter()
        .map(|artifact| artifact.source.clone())
        .collect::<Vec<_>>();
    sources.sort_by_key(|source| source.to_lowercase());
    sources.dedup_by(|left, right| left.eq_ignore_ascii_case(right));

    let search = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_lowercase);
    all.retain(|artifact| {
        search
            .as_ref()
            .is_none_or(|search| artifact.name.to_lowercase().contains(search))
            && (query.categories.is_empty() || query.categories.contains(&artifact.category))
            && (query.sources.is_empty()
                || query
                    .sources
                    .iter()
                    .any(|source| source.eq_ignore_ascii_case(&artifact.source)))
            && (query.statuses.is_empty() || query.statuses.contains(&artifact.status))
            && query
                .project_id
                .as_ref()
                .is_none_or(|project_id| artifact.project_id.as_ref() == Some(project_id))
            && (!query.unclassified_only || artifact.project_id.is_none())
            && (query.tags.is_empty()
                || query.tags.iter().all(|tag| {
                    artifact
                        .tags
                        .iter()
                        .any(|value| value.eq_ignore_ascii_case(tag))
                }))
            && (!query.favorite_only || artifact.is_favorite)
            && match query.view {
                None | Some(ArtifactView::All) => true,
                Some(ArtifactView::Invalid) => artifact.status != ArtifactStatus::Healthy,
                Some(ArtifactView::RecentAdded) => is_recent(&artifact.created_at),
                Some(ArtifactView::RecentModified) => is_recent(&artifact.modified_at),
            }
    });

    all.sort_by(|left, right| {
        let ordering = match query.sort_by {
            ArtifactSortBy::Name => left.name.to_lowercase().cmp(&right.name.to_lowercase()),
            ArtifactSortBy::ModifiedAt => left.modified_at.cmp(&right.modified_at),
            ArtifactSortBy::SizeBytes => left.size_bytes.cmp(&right.size_bytes),
            ArtifactSortBy::CreatedAt => left.created_at.cmp(&right.created_at),
        };
        match query.sort_direction {
            SortDirection::Asc => ordering,
            SortDirection::Desc => match ordering {
                Ordering::Less => Ordering::Greater,
                Ordering::Equal => Ordering::Equal,
                Ordering::Greater => Ordering::Less,
            },
        }
    });

    let total = all.len();
    let start = query.page.saturating_sub(1).saturating_mul(query.page_size);
    let items = all.into_iter().skip(start).take(query.page_size).collect();
    Ok(ArtifactListResult {
        items,
        total,
        page: query.page,
        page_size: query.page_size,
        sources,
    })
}

pub fn remove_artifact(state: &SqliteDbState, id: &str) -> Result<bool, String> {
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    helpers::db_delete(&conn, DbTable::Artifact, id)
}

pub fn update_artifact_status(
    conn: &Connection,
    artifact: &mut Artifact,
    status: ArtifactStatus,
) -> Result<(), String> {
    artifact.status = status;
    if status == ArtifactStatus::Healthy {
        artifact.last_seen_at = Utc::now().to_rfc3339();
    }
    artifact.updated_at = Utc::now().to_rfc3339();
    helpers::db_put(
        conn,
        DbTable::Artifact,
        &artifact.id,
        &artifact_to_db_value(artifact)?,
    )
}

pub struct NewArtifact {
    pub name: String,
    pub path: String,
    pub extension: String,
    pub category: ArtifactCategory,
    pub source: String,
    pub source_root_id: String,
    pub size_bytes: u64,
    pub modified_at: String,
}

pub fn new_artifact(input: NewArtifact) -> Artifact {
    let now = Utc::now().to_rfc3339();
    Artifact {
        id: Uuid::new_v4().to_string(),
        name: input.name,
        path: input.path,
        extension: input.extension,
        category: input.category,
        source: input.source,
        source_root_id: input.source_root_id,
        size_bytes: input.size_bytes,
        modified_at: input.modified_at.clone(),
        status: ArtifactStatus::Healthy,
        project_id: None,
        tags: Vec::new(),
        note: String::new(),
        is_favorite: false,
        last_seen_at: input.modified_at,
        preview_status: None,
        created_at: now.clone(),
        updated_at: now,
    }
}

fn is_recent(value: &str) -> bool {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|date| date.with_timezone(&Utc) >= Utc::now() - chrono::Duration::days(30))
        .unwrap_or(false)
}

fn estimated_candidate_bytes(candidate: &ArtifactCandidate) -> usize {
    candidate.path.len()
        + candidate.name.len()
        + candidate.extension.len()
        + candidate.source.len()
        + candidate.scan_root_id.len()
        + 128
}

pub(crate) fn validate_candidate(
    conn: &Connection,
    candidate: &ArtifactCandidate,
    roots: &[ArtifactScanRoot],
) -> Result<Artifact, String> {
    let root = roots
        .iter()
        .find(|root| root.id == candidate.scan_root_id && root.enabled)
        .ok_or_else(|| "The candidate scan root is no longer enabled or available".to_string())?;
    let input_path = Path::new(&candidate.path);
    let input_metadata = std::fs::symlink_metadata(input_path)
        .map_err(|error| format!("A selected candidate is unavailable: {}", error.kind()))?;
    if !input_metadata.is_file()
        || is_directory_link(input_path, input_metadata.file_type().is_symlink())
    {
        return Err("A selected candidate is not a regular file".into());
    }

    let canonical_root = canonicalize_existing(Path::new(&root.path))?;
    let canonical_file = canonicalize_existing(input_path)?;
    if !is_within_root(&canonical_file, &canonical_root) {
        return Err("A selected candidate is outside its configured scan root".into());
    }
    let metadata = std::fs::metadata(&canonical_file)
        .map_err(|error| format!("Unable to refresh candidate metadata: {}", error.kind()))?;
    if metadata.len() > MAX_ARTIFACT_FILE_SIZE {
        return Err("A selected candidate exceeds the 2 GiB file size limit".into());
    }
    let (extension, category) = extension_and_category(&canonical_file)
        .ok_or_else(|| "A selected candidate no longer has a supported file type".to_string())?;
    if !root.categories.contains(&category) {
        return Err("A selected candidate type is no longer enabled for its scan root".into());
    }
    if artifact_path_exists(conn, &canonical_file)? {
        return Err("A selected candidate is already in the artifact library".into());
    }
    let name = canonical_file
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "A selected candidate has an unsupported file name".to_string())?
        .to_string();
    let modified = metadata
        .modified()
        .map(chrono::DateTime::<Utc>::from)
        .map_err(|error| format!("Unable to refresh candidate metadata: {}", error.kind()))?
        .to_rfc3339();
    let mut artifact = new_artifact(NewArtifact {
        name,
        path: canonical_file.to_string_lossy().to_string(),
        extension,
        category,
        source: root.source.clone(),
        source_root_id: root.id.clone(),
        size_bytes: metadata.len(),
        modified_at: modified,
    });
    artifact.project_id = root.project_id.clone();
    Ok(artifact)
}

pub fn adopt_changes(
    state: &SqliteDbState,
    request: AdoptArtifactChangesRequest,
) -> Result<Vec<Artifact>, String> {
    if request.selected_indices.is_empty() {
        return Err("Select at least one change to adopt".into());
    }
    if request.selected_indices.len() > MAX_ADOPTION_CANDIDATES {
        return Err(format!(
            "A single adoption can contain at most {MAX_ADOPTION_CANDIDATES} changes"
        ));
    }
    let estimated_bytes = request
        .candidates
        .iter()
        .map(|change| estimated_candidate_bytes(&change.candidate) + 96)
        .sum::<usize>();
    if estimated_bytes > MAX_ADOPTION_REQUEST_BYTES {
        return Err("The adoption request exceeds the 2 MiB safety limit".into());
    }
    let mut unique = HashSet::new();
    for index in &request.selected_indices {
        if *index >= request.candidates.len() || !unique.insert(*index) {
            return Err("A selected change index is invalid or duplicated".into());
        }
        if request.candidates[*index].kind == ArtifactChangeKind::Existing {
            return Err("Unchanged artifacts cannot be adopted".into());
        }
    }

    let preferences = get_artifact_preferences(state)?;
    let mut conn = state.conn.lock().map_err(|error| error.to_string())?;
    let transaction = conn.transaction().map_err(|error| error.to_string())?;
    let mut adopted = Vec::new();
    for index in request.selected_indices {
        let change = &request.candidates[index];
        if change.kind == ArtifactChangeKind::Added {
            let mut artifact =
                validate_candidate(&transaction, &change.candidate, &preferences.roots)?;
            artifact.project_id = preferences
                .roots
                .iter()
                .find(|root| root.id == artifact.source_root_id)
                .and_then(|root| root.project_id.clone());
            insert_artifact(&transaction, &artifact)?;
            adopted.push(artifact);
            continue;
        }

        let id = change
            .artifact_id
            .as_deref()
            .ok_or_else(|| "A changed candidate is missing its artifact identity".to_string())?;
        let mut artifact = get_artifact(&transaction, id)?
            .ok_or_else(|| "A changed artifact record was not found".to_string())?;
        let root = preferences
            .roots
            .iter()
            .find(|root| root.id == change.candidate.scan_root_id && root.enabled)
            .ok_or_else(|| {
                "The candidate scan root is no longer enabled or available".to_string()
            })?;
        let input_path = Path::new(&change.candidate.path);
        let input_metadata = std::fs::symlink_metadata(input_path)
            .map_err(|error| format!("A selected candidate is unavailable: {}", error.kind()))?;
        if !input_metadata.is_file()
            || is_directory_link(input_path, input_metadata.file_type().is_symlink())
        {
            return Err("A selected candidate is not a regular file".into());
        }
        let canonical_root = canonicalize_existing(Path::new(&root.path))?;
        let canonical_file = canonicalize_existing(input_path)?;
        if !is_within_root(&canonical_file, &canonical_root)
            || path_identity(Path::new(&artifact.path)) != path_identity(&canonical_file)
            || artifact.source_root_id != root.id
        {
            return Err("A changed candidate no longer matches its trusted record".into());
        }
        let metadata = std::fs::metadata(&canonical_file)
            .map_err(|error| format!("Unable to refresh candidate metadata: {}", error.kind()))?;
        if metadata.len() > MAX_ARTIFACT_FILE_SIZE {
            return Err("A selected candidate exceeds the 2 GiB file size limit".into());
        }
        let (extension, category) = extension_and_category(&canonical_file).ok_or_else(|| {
            "A selected candidate no longer has a supported file type".to_string()
        })?;
        if !root.categories.contains(&category) {
            return Err("A selected candidate type is no longer enabled for its scan root".into());
        }
        artifact.name = canonical_file
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| "A selected candidate has an unsupported file name".to_string())?
            .to_string();
        artifact.extension = extension;
        artifact.category = category;
        artifact.source = root.source.clone();
        artifact.size_bytes = metadata.len();
        artifact.modified_at = metadata
            .modified()
            .map(chrono::DateTime::<Utc>::from)
            .map_err(|error| format!("Unable to refresh candidate metadata: {}", error.kind()))?
            .to_rfc3339();
        artifact.last_seen_at = Utc::now().to_rfc3339();
        artifact.status = ArtifactStatus::Healthy;
        artifact.updated_at = Utc::now().to_rfc3339();
        helpers::db_put(
            &transaction,
            DbTable::Artifact,
            &artifact.id,
            &artifact_to_db_value(&artifact)?,
        )?;
        adopted.push(artifact);
    }
    transaction.commit().map_err(|error| error.to_string())?;
    Ok(adopted)
}

pub fn adopt_candidates(
    state: &SqliteDbState,
    request: AdoptArtifactCandidatesRequest,
) -> Result<Vec<Artifact>, String> {
    if request.selected_indices.is_empty() {
        return Err("Select at least one candidate to adopt".into());
    }
    if request.selected_indices.len() > MAX_ADOPTION_CANDIDATES {
        return Err(format!(
            "A single adoption can contain at most {MAX_ADOPTION_CANDIDATES} candidates"
        ));
    }
    let estimated_bytes = request
        .candidates
        .iter()
        .map(estimated_candidate_bytes)
        .sum::<usize>();
    if estimated_bytes > MAX_ADOPTION_REQUEST_BYTES {
        return Err("The adoption request exceeds the 2 MiB safety limit".into());
    }
    let mut unique_indices = HashSet::new();
    for index in &request.selected_indices {
        if *index >= request.candidates.len() {
            return Err("A selected candidate index is out of range".into());
        }
        if !unique_indices.insert(*index) {
            return Err("A candidate cannot be selected more than once".into());
        }
    }

    let preferences = get_artifact_preferences(state)?;
    let mut conn = state.conn.lock().map_err(|error| error.to_string())?;
    let transaction = conn.transaction().map_err(|error| error.to_string())?;
    let mut adopted = Vec::with_capacity(request.selected_indices.len());
    for index in request.selected_indices {
        let artifact =
            validate_candidate(&transaction, &request.candidates[index], &preferences.roots)?;
        insert_artifact(&transaction, &artifact)?;
        adopted.push(artifact);
    }
    transaction.commit().map_err(|error| error.to_string())?;
    Ok(adopted)
}

fn status_for_artifact(artifact: &Artifact, roots: &[ArtifactScanRoot]) -> ArtifactStatus {
    let Some(root) = roots.iter().find(|root| root.id == artifact.source_root_id) else {
        return ArtifactStatus::Inaccessible;
    };
    let path = Path::new(&artifact.path);
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return ArtifactStatus::Missing;
        }
        Err(_) => return ArtifactStatus::Inaccessible,
    };
    if !metadata.is_file() || is_directory_link(path, metadata.file_type().is_symlink()) {
        return ArtifactStatus::TypeChanged;
    }
    let canonical_root = match canonicalize_existing(Path::new(&root.path)) {
        Ok(path) => path,
        Err(_) => return ArtifactStatus::Inaccessible,
    };
    let canonical_file = match canonicalize_existing(path) {
        Ok(path) => path,
        Err(_) => return ArtifactStatus::Inaccessible,
    };
    if !is_within_root(&canonical_file, &canonical_root) {
        return ArtifactStatus::Inaccessible;
    }
    let Some((extension, category)) = extension_and_category(&canonical_file) else {
        return ArtifactStatus::TypeChanged;
    };
    if extension != artifact.extension
        || category != artifact.category
        || !root.categories.contains(&category)
        || metadata.len() > MAX_ARTIFACT_FILE_SIZE
    {
        return ArtifactStatus::TypeChanged;
    }
    ArtifactStatus::Healthy
}

pub fn refresh_artifact_health(
    state: &SqliteDbState,
    ids: Vec<String>,
) -> Result<Vec<Artifact>, String> {
    let preferences = get_artifact_preferences(state)?;
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    let mut artifacts = if ids.is_empty() {
        helpers::db_list(&conn, DbTable::Artifact, None)?
            .into_iter()
            .map(artifact_from_db_value)
            .collect::<Result<Vec<_>, _>>()?
    } else {
        let mut artifacts = Vec::with_capacity(ids.len());
        let mut unique = HashSet::new();
        for id in ids {
            if !unique.insert(id.clone()) {
                continue;
            }
            artifacts.push(
                get_artifact(&conn, &id)?
                    .ok_or_else(|| "An artifact record was not found".to_string())?,
            );
        }
        artifacts
    };

    for artifact in &mut artifacts {
        let status = status_for_artifact(artifact, &preferences.roots);
        update_artifact_status(&conn, artifact, status)?;
    }
    Ok(artifacts)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::artifacts::incremental_scanner::scan_incremental_controlled;
    use crate::artifacts::project_store::{create_project, update_artifact_metadata};
    use crate::artifacts::scanner::{existing_path_identities, scan_roots_controlled, ScanLimits};
    use crate::artifacts::types::{ArtifactProjectInput, UpdateArtifactMetadataRequest};
    use crate::db::SqliteDbState;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let path = std::env::temp_dir()
                .join(format!("agent-toolbox-artifact-store-{}", Uuid::new_v4()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn state() -> (TestDir, SqliteDbState) {
        let temp = TestDir::new();
        let state = SqliteDbState::new(temp.path()).unwrap();
        (temp, state)
    }

    #[test]
    fn preferences_round_trip_and_reject_duplicate_roots() {
        let (temp, state) = state();
        let root = temp.path().join("artifacts");
        fs::create_dir(&root).unwrap();
        let input = ArtifactScanRootInput {
            id: None,
            path: root.to_string_lossy().to_string(),
            source: "Codex".into(),
            enabled: true,
            categories: vec![ArtifactCategory::Image, ArtifactCategory::Document],
            project_id: None,
        };

        let saved = save_artifact_preferences(&state, vec![input.clone()]).unwrap();
        assert_eq!(saved.roots.len(), 1);
        assert_eq!(
            get_artifact_preferences(&state).unwrap().roots[0].source,
            "Codex"
        );

        let error = save_artifact_preferences(&state, vec![input.clone(), input]).unwrap_err();
        assert!(error.contains("same scan root"));
    }

    #[test]
    fn preferences_reject_files_and_empty_sources() {
        let (temp, state) = state();
        let file = temp.path().join("file.txt");
        fs::write(&file, "metadata only").unwrap();
        let error = save_artifact_preferences(
            &state,
            vec![ArtifactScanRootInput {
                id: None,
                path: file.to_string_lossy().to_string(),
                source: "Codex".into(),
                enabled: true,
                categories: vec![ArtifactCategory::Document],
                project_id: None,
            }],
        )
        .unwrap_err();
        assert!(error.contains("real directory"));
    }

    #[test]
    fn list_filters_sorts_and_paginates_records() {
        let (_temp, state) = state();
        let conn = state.conn.lock().unwrap();
        insert_artifact(
            &conn,
            &new_artifact(NewArtifact {
                name: "zeta.png".into(),
                path: "C:\\artifacts\\zeta.png".into(),
                extension: ".png".into(),
                category: ArtifactCategory::Image,
                source: "Codex".into(),
                source_root_id: "root-1".into(),
                size_bytes: 20,
                modified_at: "2026-01-02T00:00:00Z".into(),
            }),
        )
        .unwrap();
        insert_artifact(
            &conn,
            &new_artifact(NewArtifact {
                name: "alpha.md".into(),
                path: "C:\\artifacts\\alpha.md".into(),
                extension: ".md".into(),
                category: ArtifactCategory::Document,
                source: "Claude".into(),
                source_root_id: "root-2".into(),
                size_bytes: 10,
                modified_at: "2026-01-01T00:00:00Z".into(),
            }),
        )
        .unwrap();
        drop(conn);

        let result = list_artifacts(
            &state,
            ArtifactListQuery {
                search: Some("alpha".into()),
                sort_by: ArtifactSortBy::Name,
                sort_direction: SortDirection::Asc,
                ..ArtifactListQuery::default()
            },
        )
        .unwrap();
        assert_eq!(result.total, 1);
        assert_eq!(result.items[0].name, "alpha.md");
        assert_eq!(result.sources, vec!["Claude", "Codex"]);
    }

    #[test]
    fn path_identity_is_unique_and_remove_does_not_touch_file() {
        let (temp, state) = state();
        let file = temp.path().join("kept.md");
        fs::write(&file, "keep me").unwrap();
        let artifact = new_artifact(NewArtifact {
            name: "kept.md".into(),
            path: file.to_string_lossy().to_string(),
            extension: ".md".into(),
            category: ArtifactCategory::Document,
            source: "Codex".into(),
            source_root_id: "root-1".into(),
            size_bytes: 7,
            modified_at: "2026-01-01T00:00:00Z".into(),
        });
        let conn = state.conn.lock().unwrap();
        insert_artifact(&conn, &artifact).unwrap();
        assert!(insert_artifact(&conn, &artifact).is_err());
        drop(conn);

        assert!(remove_artifact(&state, &artifact.id).unwrap());
        assert!(file.exists());
    }

    fn candidate(root_id: &str, path: &Path) -> ArtifactCandidate {
        ArtifactCandidate {
            scan_root_id: root_id.into(),
            name: path.file_name().unwrap().to_string_lossy().to_string(),
            path: path.to_string_lossy().to_string(),
            extension: ".md".into(),
            category: ArtifactCategory::Document,
            source: "untrusted input".into(),
            size_bytes: 0,
            modified_at: "untrusted input".into(),
            already_exists: false,
            duplicate: false,
            adoptable: true,
            warning: None,
        }
    }

    #[test]
    fn adoption_revalidates_roots_and_rolls_back_the_batch() {
        let (temp, state) = state();
        let root = temp.path().join("root");
        fs::create_dir(&root).unwrap();
        let file = root.join("candidate.md");
        fs::write(&file, "candidate").unwrap();
        let preferences = save_artifact_preferences(
            &state,
            vec![ArtifactScanRootInput {
                id: Some("root-1".into()),
                path: root.to_string_lossy().to_string(),
                source: "Codex".into(),
                enabled: true,
                categories: vec![ArtifactCategory::Document],
                project_id: None,
            }],
        )
        .unwrap();
        assert_eq!(preferences.roots[0].id, "root-1");

        let error = adopt_candidates(
            &state,
            AdoptArtifactCandidatesRequest {
                candidates: vec![candidate("root-1", &file), candidate("root-1", &file)],
                selected_indices: vec![0, 1],
            },
        )
        .unwrap_err();
        assert!(error.contains("already"));
        let conn = state.conn.lock().unwrap();
        assert_eq!(helpers::db_count(&conn, DbTable::Artifact).unwrap(), 0);
    }

    #[test]
    fn change_adoption_rolls_back_added_and_existing_records_as_one_transaction() {
        let (temp, state) = state();
        let root = temp.path().join("root");
        fs::create_dir(&root).unwrap();
        let existing_file = root.join("existing.md");
        let added_file = root.join("added.md");
        fs::write(&existing_file, "original").unwrap();
        let preferences = save_artifact_preferences(
            &state,
            vec![ArtifactScanRootInput {
                id: Some("root-1".into()),
                path: root.to_string_lossy().to_string(),
                source: "Codex".into(),
                enabled: true,
                categories: vec![ArtifactCategory::Document],
                project_id: None,
            }],
        )
        .unwrap();
        let adopted = adopt_candidates(
            &state,
            AdoptArtifactCandidatesRequest {
                candidates: vec![candidate("root-1", &existing_file)],
                selected_indices: vec![0],
            },
        )
        .unwrap();
        let original = adopted[0].clone();

        fs::write(&existing_file, "changed contents").unwrap();
        fs::write(&added_file, "new").unwrap();
        let incremental = scan_incremental_controlled(
            "mixed-rollback-scan".into(),
            preferences.roots,
            adopted,
            ScanLimits::default(),
            || false,
            |_, _, _| {},
        );
        let added = incremental
            .candidates
            .iter()
            .find(|change| change.kind == ArtifactChangeKind::Added)
            .cloned()
            .unwrap();
        let changed = incremental
            .candidates
            .iter()
            .find(|change| change.kind == ArtifactChangeKind::Changed)
            .cloned()
            .unwrap();

        fs::remove_file(&existing_file).unwrap();
        let error = adopt_changes(
            &state,
            AdoptArtifactChangesRequest {
                candidates: vec![added, changed],
                selected_indices: vec![0, 1],
            },
        )
        .unwrap_err();
        assert!(error.contains("unavailable"));

        let conn = state.conn.lock().unwrap();
        assert_eq!(helpers::db_count(&conn, DbTable::Artifact).unwrap(), 1);
        assert!(!artifact_path_exists(&conn, &added_file).unwrap());
        let persisted = get_artifact(&conn, &original.id).unwrap().unwrap();
        assert_eq!(persisted.size_bytes, original.size_bytes);
        assert_eq!(persisted.modified_at, original.modified_at);
        assert_eq!(persisted.updated_at, original.updated_at);
    }

    #[test]
    fn adoption_rejects_out_of_root_and_out_of_range_candidates() {
        let (temp, state) = state();
        let root = temp.path().join("root");
        fs::create_dir(&root).unwrap();
        let outside = temp.path().join("outside.md");
        fs::write(&outside, "outside").unwrap();
        save_artifact_preferences(
            &state,
            vec![ArtifactScanRootInput {
                id: Some("root-1".into()),
                path: root.to_string_lossy().to_string(),
                source: "Codex".into(),
                enabled: true,
                categories: vec![ArtifactCategory::Document],
                project_id: None,
            }],
        )
        .unwrap();
        let error = adopt_candidates(
            &state,
            AdoptArtifactCandidatesRequest {
                candidates: vec![candidate("root-1", &outside)],
                selected_indices: vec![0],
            },
        )
        .unwrap_err();
        assert!(error.contains("outside"));

        let error = adopt_candidates(
            &state,
            AdoptArtifactCandidatesRequest {
                candidates: vec![candidate("root-1", &outside)],
                selected_indices: vec![1],
            },
        )
        .unwrap_err();
        assert!(error.contains("out of range"));
    }

    #[test]
    fn health_refresh_keeps_missing_and_type_changed_records() {
        let (temp, state) = state();
        let root = temp.path().join("root");
        fs::create_dir(&root).unwrap();
        let file = root.join("candidate.md");
        fs::write(&file, "candidate").unwrap();
        save_artifact_preferences(
            &state,
            vec![ArtifactScanRootInput {
                id: Some("root-1".into()),
                path: root.to_string_lossy().to_string(),
                source: "Codex".into(),
                enabled: true,
                categories: vec![ArtifactCategory::Document],
                project_id: None,
            }],
        )
        .unwrap();
        let adopted = adopt_candidates(
            &state,
            AdoptArtifactCandidatesRequest {
                candidates: vec![candidate("root-1", &file)],
                selected_indices: vec![0],
            },
        )
        .unwrap();
        let id = &adopted[0].id;

        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        let refreshed = refresh_artifact_health(&state, vec![id.clone()]).unwrap();
        assert_eq!(refreshed[0].status, ArtifactStatus::TypeChanged);
        let conn = state.conn.lock().unwrap();
        assert!(get_artifact(&conn, id).unwrap().is_some());
        drop(conn);

        fs::remove_dir(&file).unwrap();
        let refreshed = refresh_artifact_health(&state, vec![id.clone()]).unwrap();
        assert_eq!(refreshed[0].status, ArtifactStatus::Missing);
        let conn = state.conn.lock().unwrap();
        assert!(get_artifact(&conn, id).unwrap().is_some());
    }

    #[test]
    fn health_refresh_preserves_file_metadata_until_a_change_is_adopted() {
        let (temp, state) = state();
        let root = temp.path().join("root");
        fs::create_dir(&root).unwrap();
        let file = root.join("candidate.md");
        fs::write(&file, "original").unwrap();
        let preferences = save_artifact_preferences(
            &state,
            vec![ArtifactScanRootInput {
                id: Some("root-1".into()),
                path: root.to_string_lossy().to_string(),
                source: "Codex".into(),
                enabled: true,
                categories: vec![ArtifactCategory::Document],
                project_id: None,
            }],
        )
        .unwrap();
        let adopted = adopt_candidates(
            &state,
            AdoptArtifactCandidatesRequest {
                candidates: vec![candidate("root-1", &file)],
                selected_indices: vec![0],
            },
        )
        .unwrap();
        let original_size = adopted[0].size_bytes;
        let original_modified = adopted[0].modified_at.clone();

        fs::write(&file, "changed contents").unwrap();
        let refreshed = refresh_artifact_health(&state, vec![adopted[0].id.clone()]).unwrap();
        assert_eq!(refreshed[0].status, ArtifactStatus::Healthy);
        assert_eq!(refreshed[0].size_bytes, original_size);
        assert_eq!(refreshed[0].modified_at, original_modified);

        let incremental = scan_incremental_controlled(
            "health-refresh-incremental".into(),
            preferences.roots,
            refreshed,
            ScanLimits::default(),
            || false,
            |_, _, _| {},
        );
        assert!(incremental
            .candidates
            .iter()
            .any(|change| change.kind == ArtifactChangeKind::Changed));
    }

    #[test]
    fn adoption_rejects_disappeared_files_and_oversized_requests() {
        let (temp, state) = state();
        let root = temp.path().join("root");
        fs::create_dir(&root).unwrap();
        let file = root.join("gone.md");
        fs::write(&file, "temporary").unwrap();
        save_artifact_preferences(
            &state,
            vec![ArtifactScanRootInput {
                id: Some("root-1".into()),
                path: root.to_string_lossy().to_string(),
                source: "Codex".into(),
                enabled: true,
                categories: vec![ArtifactCategory::Document],
                project_id: None,
            }],
        )
        .unwrap();
        let gone = candidate("root-1", &file);
        fs::remove_file(&file).unwrap();
        let error = adopt_candidates(
            &state,
            AdoptArtifactCandidatesRequest {
                candidates: vec![gone],
                selected_indices: vec![0],
            },
        )
        .unwrap_err();
        assert!(error.contains("unavailable"));

        let mut oversized = candidate("root-1", &root.join("missing.md"));
        oversized.path = "x".repeat(MAX_ADOPTION_REQUEST_BYTES + 1);
        let error = adopt_candidates(
            &state,
            AdoptArtifactCandidatesRequest {
                candidates: vec![oversized],
                selected_indices: vec![0],
            },
        )
        .unwrap_err();
        assert!(error.contains("2 MiB"));
    }

    #[test]
    fn real_directory_workflow_requires_adoption_and_preserves_original_files() {
        let (temp, state) = state();
        let root_path = temp.path().join("workflow");
        fs::create_dir(&root_path).unwrap();
        let fixtures = [
            ("image.png", b"image".as_slice()),
            ("document.md", b"document".as_slice()),
            ("code.rs", b"fn main() {}".as_slice()),
            ("data.csv", b"name,value".as_slice()),
            ("archive.zip", b"synthetic archive metadata".as_slice()),
            ("ignored.exe", b"never execute".as_slice()),
        ];
        for (name, contents) in fixtures {
            fs::write(root_path.join(name), contents).unwrap();
        }
        let preferences = save_artifact_preferences(
            &state,
            vec![ArtifactScanRootInput {
                id: Some("workflow-root".into()),
                path: root_path.to_string_lossy().to_string(),
                source: "Codex".into(),
                enabled: true,
                categories: vec![
                    ArtifactCategory::Image,
                    ArtifactCategory::Document,
                    ArtifactCategory::Code,
                    ArtifactCategory::Data,
                    ArtifactCategory::Archive,
                ],
                project_id: None,
            }],
        )
        .unwrap();

        let scan = scan_roots_controlled(
            "workflow-scan".into(),
            preferences.roots.clone(),
            HashSet::new(),
            ScanLimits::default(),
            || false,
            |_, _, _| {},
        );
        assert!(scan.complete);
        assert_eq!(scan.candidates.len(), 5);
        assert_eq!(
            scan.candidates
                .iter()
                .map(|candidate| candidate.category)
                .collect::<HashSet<_>>()
                .len(),
            5
        );
        let conn = state.conn.lock().unwrap();
        assert_eq!(helpers::db_count(&conn, DbTable::Artifact).unwrap(), 0);
        drop(conn);

        let adopted = adopt_candidates(
            &state,
            AdoptArtifactCandidatesRequest {
                selected_indices: (0..scan.candidates.len()).collect(),
                candidates: scan.candidates,
            },
        )
        .unwrap();
        assert_eq!(adopted.len(), 5);
        assert_eq!(
            fs::read(root_path.join("document.md")).unwrap(),
            b"document"
        );

        let existing = existing_path_identities(
            adopted
                .iter()
                .map(|artifact| artifact.path.clone())
                .collect::<Vec<_>>(),
        );
        let repeated = scan_roots_controlled(
            "workflow-rescan".into(),
            preferences.roots.clone(),
            existing,
            ScanLimits::default(),
            || false,
            |_, _, _| {},
        );
        assert_eq!(repeated.candidates.len(), 5);
        assert!(repeated
            .candidates
            .iter()
            .all(|candidate| candidate.already_exists && !candidate.adoptable));

        fs::write(root_path.join("document.md"), "document changed").unwrap();
        let incremental = scan_incremental_controlled(
            "workflow-incremental".into(),
            preferences.roots,
            adopted.clone(),
            ScanLimits::default(),
            || false,
            |_, _, _| {},
        );
        let changed_index = incremental
            .candidates
            .iter()
            .position(|change| {
                change.kind == ArtifactChangeKind::Changed && change.candidate.name == "document.md"
            })
            .unwrap();
        let changed = adopt_changes(
            &state,
            AdoptArtifactChangesRequest {
                candidates: incremental.candidates,
                selected_indices: vec![changed_index],
            },
        )
        .unwrap();
        assert_eq!(changed[0].size_bytes, 16);

        let removed = adopted
            .iter()
            .find(|artifact| artifact.name == "document.md")
            .unwrap();
        assert!(remove_artifact(&state, &removed.id).unwrap());
        assert_eq!(
            fs::read(root_path.join("document.md")).unwrap(),
            b"document changed"
        );
    }

    #[test]
    fn adopting_a_changed_file_preserves_user_managed_metadata() {
        let (temp, state) = state();
        let root_path = temp.path().join("metadata");
        fs::create_dir(&root_path).unwrap();
        fs::write(root_path.join("document.md"), "original").unwrap();
        let preferences = save_artifact_preferences(
            &state,
            vec![ArtifactScanRootInput {
                id: Some("metadata-root".into()),
                path: root_path.to_string_lossy().to_string(),
                source: "Codex".into(),
                enabled: true,
                categories: vec![ArtifactCategory::Document],
                project_id: None,
            }],
        )
        .unwrap();
        let scan = scan_roots_controlled(
            "metadata-initial".into(),
            preferences.roots.clone(),
            HashSet::new(),
            ScanLimits::default(),
            || false,
            |_, _, _| {},
        );
        let adopted = adopt_candidates(
            &state,
            AdoptArtifactCandidatesRequest {
                selected_indices: vec![0],
                candidates: scan.candidates,
            },
        )
        .unwrap();
        let project = create_project(
            &state,
            ArtifactProjectInput {
                name: "Manual project".into(),
                description: String::new(),
                color: None,
            },
        )
        .unwrap();
        let managed = update_artifact_metadata(
            &state,
            UpdateArtifactMetadataRequest {
                id: adopted[0].id.clone(),
                project_id: Some(project.id.clone()),
                tags: vec!["keep".into()],
                note: "Preserve this note".into(),
                is_favorite: true,
            },
        )
        .unwrap();

        fs::write(root_path.join("document.md"), "changed contents").unwrap();
        let incremental = scan_incremental_controlled(
            "metadata-incremental".into(),
            preferences.roots,
            vec![managed],
            ScanLimits::default(),
            || false,
            |_, _, _| {},
        );
        let changed_index = incremental
            .candidates
            .iter()
            .position(|change| change.kind == ArtifactChangeKind::Changed)
            .unwrap();
        let refreshed = adopt_changes(
            &state,
            AdoptArtifactChangesRequest {
                candidates: incremental.candidates,
                selected_indices: vec![changed_index],
            },
        )
        .unwrap();

        assert_eq!(
            refreshed[0].project_id.as_deref(),
            Some(project.id.as_str())
        );
        assert_eq!(refreshed[0].tags, vec!["keep"]);
        assert_eq!(refreshed[0].note, "Preserve this note");
        assert!(refreshed[0].is_favorite);
    }

    #[test]
    fn adoption_assigns_scan_root_project_id_to_new_artifacts() {
        let (temp, state) = state();
        let root_path = temp.path().join("root-with-project");
        fs::create_dir(&root_path).unwrap();
        fs::write(root_path.join("document.md"), "document").unwrap();

        let project = crate::artifacts::project_store::create_project(
            &state,
            super::super::types::ArtifactProjectInput {
                name: "Project A".into(),
                description: String::new(),
                color: Some("#FF0000".into()),
            },
        )
        .unwrap();

        let preferences = save_artifact_preferences(
            &state,
            vec![ArtifactScanRootInput {
                id: Some("root-with-project".into()),
                path: root_path.to_string_lossy().to_string(),
                source: "Codex".into(),
                enabled: true,
                categories: vec![ArtifactCategory::Document],
                project_id: Some(project.id.clone()),
            }],
        )
        .unwrap();

        let scan = scan_roots_controlled(
            "project-adoption-scan".into(),
            preferences.roots.clone(),
            HashSet::new(),
            ScanLimits::default(),
            || false,
            |_, _, _| {},
        );

        let adopted = adopt_candidates(
            &state,
            AdoptArtifactCandidatesRequest {
                selected_indices: vec![0],
                candidates: scan.candidates,
            },
        )
        .unwrap();

        assert_eq!(adopted.len(), 1);
        assert_eq!(adopted[0].project_id.as_deref(), Some(project.id.as_str()));
    }
}
