use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::Ordering;

use tauri::AppHandle;

use crate::db::{helpers, schema::DbTable, SqliteDbState};
use crate::scan::{emit_progress_with_candidates, ScanControl};

use super::scanner::{
    existing_path_identities, is_direct_open_allowed, scan_roots_controlled, ScanLimits,
};
use super::types::{
    AdoptArtifactCandidatesRequest, AdoptArtifactChangesRequest, Artifact,
    ArtifactIncrementalScanResult, ArtifactListQuery, ArtifactListResult, ArtifactPreferences,
    ArtifactPreview, ArtifactProject, ArtifactProjectInput, ArtifactProjectListQuery,
    ArtifactProjectListResult, ArtifactScanResult, ArtifactScanRootInput,
    AssignArtifactRootProjectRequest, RefreshArtifactHealthRequest, ScanArtifactsRequest,
    UpdateArtifactMetadataRequest, UpdateArtifactProjectRequest,
};
use super::{incremental_scanner, project_store, store, thumbnail};

const MAX_SCAN_ID_LENGTH: usize = 128;

#[tauri::command]
pub async fn get_artifact_preferences(
    state: tauri::State<'_, SqliteDbState>,
) -> Result<ArtifactPreferences, String> {
    store::get_artifact_preferences(&state)
}

#[tauri::command]
pub async fn save_artifact_preferences(
    state: tauri::State<'_, SqliteDbState>,
    roots: Vec<ArtifactScanRootInput>,
) -> Result<ArtifactPreferences, String> {
    store::save_artifact_preferences(&state, roots)
}

#[tauri::command]
pub async fn get_artifacts(
    state: tauri::State<'_, SqliteDbState>,
    query: ArtifactListQuery,
) -> Result<ArtifactListResult, String> {
    store::list_artifacts(&state, query)
}

#[tauri::command]
pub async fn remove_artifact(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
) -> Result<bool, String> {
    store::remove_artifact(&state, &id)
}

#[tauri::command]
pub async fn refresh_artifact_health(
    state: tauri::State<'_, SqliteDbState>,
    request: RefreshArtifactHealthRequest,
) -> Result<Vec<Artifact>, String> {
    store::refresh_artifact_health(&state, request.ids)
}

#[tauri::command]
pub async fn adopt_artifact_candidates(
    state: tauri::State<'_, SqliteDbState>,
    request: AdoptArtifactCandidatesRequest,
) -> Result<Vec<Artifact>, String> {
    store::adopt_candidates(&state, request)
}

#[tauri::command]
pub async fn list_artifact_projects(
    state: tauri::State<'_, SqliteDbState>,
    query: ArtifactProjectListQuery,
) -> Result<ArtifactProjectListResult, String> {
    project_store::list_projects(&state, query)
}

#[tauri::command]
pub async fn create_artifact_project(
    state: tauri::State<'_, SqliteDbState>,
    input: ArtifactProjectInput,
) -> Result<ArtifactProject, String> {
    project_store::create_project(&state, input)
}

#[tauri::command]
pub async fn update_artifact_project(
    state: tauri::State<'_, SqliteDbState>,
    request: UpdateArtifactProjectRequest,
) -> Result<ArtifactProject, String> {
    project_store::update_project(&state, &request.id, request.input)
}

#[tauri::command]
pub async fn delete_artifact_project(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
) -> Result<bool, String> {
    project_store::delete_project(&state, &id)
}

#[tauri::command]
pub async fn assign_artifact_root_project(
    state: tauri::State<'_, SqliteDbState>,
    request: AssignArtifactRootProjectRequest,
) -> Result<ArtifactPreferences, String> {
    project_store::assign_root_project(&state, &request.root_id, request.project_id)
}

#[tauri::command]
pub async fn update_artifact_metadata(
    state: tauri::State<'_, SqliteDbState>,
    request: UpdateArtifactMetadataRequest,
) -> Result<Artifact, String> {
    project_store::update_artifact_metadata(&state, request)
}

fn selected_roots(
    preferences: ArtifactPreferences,
    root_ids: Vec<String>,
) -> Result<Vec<super::types::ArtifactScanRoot>, String> {
    let selected_ids = root_ids.into_iter().collect::<HashSet<_>>();
    let roots = preferences
        .roots
        .into_iter()
        .filter(|root| root.enabled && (selected_ids.is_empty() || selected_ids.contains(&root.id)))
        .collect::<Vec<_>>();
    if roots.is_empty() {
        return Err("Select at least one enabled artifact scan root".into());
    }
    if !selected_ids.is_empty()
        && selected_ids
            .iter()
            .any(|id| !roots.iter().any(|root| &root.id == id))
    {
        return Err("A selected artifact scan root is unavailable or disabled".into());
    }
    Ok(roots)
}

#[tauri::command]
pub async fn scan_artifacts(
    app: AppHandle,
    state: tauri::State<'_, SqliteDbState>,
    control: tauri::State<'_, ScanControl>,
    request: ScanArtifactsRequest,
) -> Result<ArtifactScanResult, String> {
    let scan_id = request.scan_id.trim().to_string();
    if scan_id.is_empty() || scan_id.len() > MAX_SCAN_ID_LENGTH {
        return Err(format!(
            "Scan identifiers must contain between 1 and {MAX_SCAN_ID_LENGTH} characters"
        ));
    }
    let token = control.start(&scan_id)?;

    let prepared = (|| {
        let roots = selected_roots(store::get_artifact_preferences(&state)?, request.root_ids)?;
        let conn = state.conn.lock().map_err(|error| error.to_string())?;
        let paths = helpers::db_list(&conn, DbTable::Artifact, None)?
            .into_iter()
            .filter_map(|value| value["path"].as_str().map(str::to_string))
            .collect::<Vec<_>>();
        Ok::<_, String>((roots, existing_path_identities(paths)))
    })();

    let (roots, existing) = match prepared {
        Ok(value) => value,
        Err(error) => {
            control.finish(&scan_id);
            return Err(error);
        }
    };
    let task_scan_id = scan_id.clone();
    let task_app = app.clone();
    let task_token = token.clone();
    let scan = tokio::task::spawn_blocking(move || {
        scan_roots_controlled(
            task_scan_id.clone(),
            roots,
            existing,
            ScanLimits::default(),
            || task_token.load(Ordering::Relaxed),
            |scanned, candidates, current| {
                emit_progress_with_candidates(
                    &task_app,
                    &task_scan_id,
                    "artifacts",
                    scanned,
                    Some(candidates),
                    current,
                    "scanning",
                );
            },
        )
    })
    .await
    .map_err(|error| format!("Artifact scan task failed: {error}"));
    control.finish(&scan_id);
    scan
}

#[tauri::command]
pub async fn scan_artifacts_incremental(
    app: AppHandle,
    state: tauri::State<'_, SqliteDbState>,
    control: tauri::State<'_, ScanControl>,
    request: ScanArtifactsRequest,
) -> Result<ArtifactIncrementalScanResult, String> {
    let scan_id = request.scan_id.trim().to_string();
    if scan_id.is_empty() || scan_id.len() > MAX_SCAN_ID_LENGTH {
        return Err(format!(
            "Scan identifiers must contain between 1 and {MAX_SCAN_ID_LENGTH} characters"
        ));
    }
    let token = control.start(&scan_id)?;
    let prepared = (|| {
        let roots = selected_roots(store::get_artifact_preferences(&state)?, request.root_ids)?;
        let conn = state.conn.lock().map_err(|error| error.to_string())?;
        let artifacts = helpers::db_list(&conn, DbTable::Artifact, None)?
            .into_iter()
            .map(store::artifact_from_db_value)
            .collect::<Result<Vec<_>, _>>()?;
        Ok::<_, String>((roots, artifacts))
    })();
    let (roots, artifacts) = match prepared {
        Ok(value) => value,
        Err(error) => {
            control.finish(&scan_id);
            return Err(error);
        }
    };
    let task_scan_id = scan_id.clone();
    let task_app = app.clone();
    let task_token = token.clone();
    let scan = tokio::task::spawn_blocking(move || {
        incremental_scanner::scan_incremental_controlled(
            task_scan_id.clone(),
            roots,
            artifacts,
            ScanLimits::default(),
            || task_token.load(Ordering::Relaxed),
            |scanned, candidates, current| {
                emit_progress_with_candidates(
                    &task_app,
                    &task_scan_id,
                    "artifacts",
                    scanned,
                    Some(candidates),
                    current,
                    "incremental",
                );
            },
        )
    })
    .await
    .map_err(|error| format!("Artifact incremental scan task failed: {error}"));
    control.finish(&scan_id);
    let result = scan?;
    if result.complete && !result.missing_ids.is_empty() {
        store::refresh_artifact_health(&state, result.missing_ids.clone())?;
    }
    Ok(result)
}

#[tauri::command]
pub async fn adopt_artifact_changes(
    state: tauri::State<'_, SqliteDbState>,
    request: AdoptArtifactChangesRequest,
) -> Result<Vec<Artifact>, String> {
    store::adopt_changes(&state, request)
}

#[tauri::command]
pub async fn get_artifact_preview(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
) -> Result<ArtifactPreview, String> {
    thumbnail::get_artifact_preview(&state, &id)
}

pub(crate) fn validated_operation_artifact(
    state: &SqliteDbState,
    id: &str,
    direct_open: bool,
) -> Result<Artifact, String> {
    let refreshed = store::refresh_artifact_health(state, vec![id.to_string()])?;
    let artifact = refreshed
        .into_iter()
        .next()
        .ok_or_else(|| "Artifact record not found".to_string())?;
    if artifact.status != super::types::ArtifactStatus::Healthy {
        return Err(match artifact.status {
            super::types::ArtifactStatus::Missing => "The artifact file no longer exists",
            super::types::ArtifactStatus::Inaccessible => {
                "The artifact path is not currently accessible"
            }
            super::types::ArtifactStatus::TypeChanged => {
                "The artifact is no longer a supported regular file"
            }
            super::types::ArtifactStatus::Healthy => unreachable!(),
        }
        .into());
    }
    if direct_open && !is_direct_open_allowed(artifact.category) {
        return Err(
            "Code and script files cannot be opened directly from the artifact library".into(),
        );
    }
    if direct_open
        && artifact.category == super::types::ArtifactCategory::Image
        && thumbnail::is_raster_image_extension(&artifact.extension)
    {
        thumbnail::validate_raster_image(Path::new(&artifact.path), &artifact.extension)?;
    }
    Ok(artifact)
}

fn launch_file_manager(path: &Path, reveal: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        if !reveal {
            use std::os::windows::ffi::OsStrExt;

            let operation = "open".encode_utf16().chain(Some(0)).collect::<Vec<_>>();
            let file = path
                .as_os_str()
                .encode_wide()
                .chain(Some(0))
                .collect::<Vec<_>>();
            let result = unsafe {
                windows_sys::Win32::UI::Shell::ShellExecuteW(
                    std::ptr::null_mut(),
                    operation.as_ptr(),
                    file.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    1,
                )
            };
            let result_code = result as isize;
            if result_code <= 32 {
                return Err(format!(
                    "Windows could not open the file (code {result_code})"
                ));
            }
            return Ok(());
        }

        let mut command = Command::new("explorer.exe");
        command.arg(format!("/select,{}", path.to_string_lossy()));
        command
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Unable to open the requested location: {}", error.kind()))
    }

    #[cfg(not(windows))]
    {
        #[cfg(target_os = "macos")]
        let mut command = {
            let mut command = Command::new("open");
            if reveal {
                command.arg("-R");
            }
            command.arg(path);
            command
        };
        #[cfg(all(not(windows), not(target_os = "macos")))]
        let mut command = {
            let mut command = Command::new("xdg-open");
            command.arg(if reveal {
                path.parent().unwrap_or(path)
            } else {
                path
            });
            command
        };
        command
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Unable to open the requested location: {}", error.kind()))
    }
}

#[tauri::command]
pub async fn reveal_artifact(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
) -> Result<(), String> {
    let artifact = validated_operation_artifact(&state, &id, false)?;
    launch_file_manager(&PathBuf::from(artifact.path), true)
}

#[tauri::command]
pub async fn open_artifact(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
) -> Result<(), String> {
    let artifact = validated_operation_artifact(&state, &id, true)?;
    launch_file_manager(&PathBuf::from(artifact.path), false)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::{selected_roots, validated_operation_artifact};
    use crate::artifacts::store::{
        adopt_candidates, insert_artifact, new_artifact, save_artifact_preferences, NewArtifact,
    };
    use crate::artifacts::types::{
        AdoptArtifactCandidatesRequest, ArtifactCandidate, ArtifactCategory, ArtifactPreferences,
        ArtifactScanRoot, ArtifactScanRootInput,
    };
    use crate::db::SqliteDbState;
    use uuid::Uuid;

    fn root(id: &str, enabled: bool) -> ArtifactScanRoot {
        ArtifactScanRoot {
            id: id.into(),
            path: format!("C:\\{id}"),
            source: "Codex".into(),
            enabled,
            categories: vec![ArtifactCategory::Document],
            project_id: None,
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
        }
    }

    #[test]
    fn scan_selection_only_accepts_enabled_saved_roots() {
        let preferences = ArtifactPreferences {
            roots: vec![root("enabled", true), root("disabled", false)],
        };
        assert_eq!(
            selected_roots(preferences.clone(), vec!["enabled".into()])
                .unwrap()
                .len(),
            1
        );
        assert!(selected_roots(preferences, vec!["disabled".into()]).is_err());
    }

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "agent-toolbox-artifact-operation-{}",
                Uuid::new_v4()
            ));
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

    fn candidate(root_id: &str, path: &Path) -> ArtifactCandidate {
        let extension = path.extension().unwrap().to_string_lossy();
        ArtifactCandidate {
            scan_root_id: root_id.into(),
            name: path.file_name().unwrap().to_string_lossy().to_string(),
            path: path.to_string_lossy().to_string(),
            extension: format!(".{extension}"),
            category: if extension.eq_ignore_ascii_case("py") {
                ArtifactCategory::Code
            } else if extension.eq_ignore_ascii_case("png") {
                ArtifactCategory::Image
            } else {
                ArtifactCategory::Document
            },
            source: "untrusted".into(),
            size_bytes: 0,
            modified_at: "untrusted".into(),
            already_exists: false,
            duplicate: false,
            adoptable: true,
            warning: None,
        }
    }

    #[test]
    fn file_operations_revalidate_missing_forged_and_script_paths() {
        let temp = TestDir::new();
        let root = temp.path().join("root");
        fs::create_dir(&root).unwrap();
        let document = root.join("document.md");
        let script = root.join("script.py");
        let disguised_image = root.join("disguised.png");
        let outside = temp.path().join("outside.md");
        fs::write(&document, "document").unwrap();
        fs::write(&script, "print('no execution')").unwrap();
        fs::write(&disguised_image, "not an image").unwrap();
        fs::write(&outside, "outside").unwrap();
        let state = SqliteDbState::new(temp.path()).unwrap();
        save_artifact_preferences(
            &state,
            vec![ArtifactScanRootInput {
                id: Some("root-1".into()),
                path: root.to_string_lossy().to_string(),
                source: "Codex".into(),
                enabled: true,
                categories: vec![
                    ArtifactCategory::Document,
                    ArtifactCategory::Code,
                    ArtifactCategory::Image,
                ],
                project_id: None,
            }],
        )
        .unwrap();
        let adopted = adopt_candidates(
            &state,
            AdoptArtifactCandidatesRequest {
                candidates: vec![
                    candidate("root-1", &document),
                    candidate("root-1", &script),
                    candidate("root-1", &disguised_image),
                ],
                selected_indices: vec![0, 1, 2],
            },
        )
        .unwrap();

        assert!(validated_operation_artifact(&state, &adopted[0].id, true).is_ok());
        let error = validated_operation_artifact(&state, &adopted[1].id, true).unwrap_err();
        assert!(error.contains("Code and script"));
        let error = validated_operation_artifact(&state, &adopted[2].id, true).unwrap_err();
        assert!(error.contains("contents do not match"));

        fs::remove_file(&document).unwrap();
        let error = validated_operation_artifact(&state, &adopted[0].id, false).unwrap_err();
        assert!(error.contains("no longer exists"));

        let forged = new_artifact(NewArtifact {
            name: "outside.md".into(),
            path: outside.to_string_lossy().to_string(),
            extension: ".md".into(),
            category: ArtifactCategory::Document,
            source: "Codex".into(),
            source_root_id: "root-1".into(),
            size_bytes: 7,
            modified_at: "2026-01-01T00:00:00Z".into(),
        });
        let conn = state.conn.lock().unwrap();
        insert_artifact(&conn, &forged).unwrap();
        drop(conn);
        let error = validated_operation_artifact(&state, &forged.id, false).unwrap_err();
        assert!(error.contains("not currently accessible"));
    }
}
