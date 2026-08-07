use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::Ordering;

use tauri::AppHandle;

use crate::db::SqliteDbState;
use crate::scan::{emit_progress_with_candidates, ScanControl};

use super::path_service::{
    is_descendant_or_same, is_safe_open_target, normalize_path_key, resolve_real_path,
};
use super::workspace_scanner::{
    find_project_directory, find_skill, find_tool_root, scan_workspaces,
    SkillWorkspaceSnapshotRegistry,
};
use super::workspace_store;
use super::workspace_types::{
    SkillWorkspacePreferences, SkillWorkspaceSnapshot, SkillWorkspaceUiState, WorkspaceSource,
};

const MAX_SCAN_ID_LENGTH: usize = 128;
const MAX_SKILL_MARKDOWN_BYTES: u64 = 1_048_576;

#[tauri::command]
pub async fn get_skill_workspace_preferences(
    state: tauri::State<'_, SqliteDbState>,
) -> Result<SkillWorkspacePreferences, String> {
    workspace_store::load_preferences(&state)
}

#[tauri::command]
pub async fn save_skill_workspace_sources(
    state: tauri::State<'_, SqliteDbState>,
    sources: Vec<WorkspaceSource>,
) -> Result<SkillWorkspacePreferences, String> {
    workspace_store::update_sources(&state, sources)
}

#[tauri::command]
pub async fn save_skill_workspace_adapters(
    state: tauri::State<'_, SqliteDbState>,
    adapters: Vec<super::workspace_types::AiToolAdapter>,
) -> Result<SkillWorkspacePreferences, String> {
    workspace_store::update_adapters(&state, adapters)
}

#[tauri::command]
pub async fn save_skill_workspace_ui_state(
    state: tauri::State<'_, SqliteDbState>,
    ui_state: SkillWorkspaceUiState,
) -> Result<SkillWorkspacePreferences, String> {
    workspace_store::update_ui_state(&state, ui_state)
}

#[tauri::command]
pub async fn scan_skill_workspaces(
    app: AppHandle,
    state: tauri::State<'_, SqliteDbState>,
    control: tauri::State<'_, ScanControl>,
    snapshots: tauri::State<'_, SkillWorkspaceSnapshotRegistry>,
    scan_id: String,
) -> Result<SkillWorkspaceSnapshot, String> {
    let scan_id = scan_id.trim().to_string();
    if scan_id.is_empty() || scan_id.len() > MAX_SCAN_ID_LENGTH {
        return Err(format!(
            "Scan identifiers must contain between 1 and {MAX_SCAN_ID_LENGTH} characters"
        ));
    }
    let preferences = workspace_store::load_preferences(&state)?;
    let token = control.start(&scan_id)?;
    let worker_id = scan_id.clone();
    let worker_app = app.clone();
    let sources = preferences.sources;
    let adapters = preferences.adapters;
    let result = tokio::task::spawn_blocking(move || {
        scan_workspaces(
            &sources,
            &adapters,
            || token.load(Ordering::Relaxed),
            |scanned, candidates, current_path, phase| {
                emit_progress_with_candidates(
                    &worker_app,
                    &worker_id,
                    "skills",
                    scanned,
                    Some(candidates),
                    current_path.to_string_lossy(),
                    phase,
                );
            },
        )
    })
    .await
    .map_err(|error| format!("Skill workspace scan task failed: {error}"));
    control.finish(&scan_id);
    let snapshot = result??;
    snapshots.replace(snapshot.clone())?;
    Ok(snapshot)
}

#[tauri::command]
pub async fn read_scanned_skill_content(
    snapshots: tauri::State<'_, SkillWorkspaceSnapshotRegistry>,
    snapshot_id: String,
    skill_id: String,
) -> Result<String, String> {
    let skill = authorized_skill(&snapshots, &snapshot_id, &skill_id)?;
    let file = PathBuf::from(&skill.skill_file_path);
    let metadata = std::fs::metadata(&file)
        .map_err(|error| format!("SKILL.md is no longer readable: {error}"))?;
    if !metadata.is_file() || metadata.len() > MAX_SKILL_MARKDOWN_BYTES {
        return Err("SKILL.md must be a readable text file no larger than 1 MiB".into());
    }
    std::fs::read_to_string(&file).map_err(|error| format!("Cannot read SKILL.md: {error}"))
}

#[tauri::command]
pub async fn reveal_scanned_skill(
    snapshots: tauri::State<'_, SkillWorkspaceSnapshotRegistry>,
    snapshot_id: String,
    skill_id: String,
) -> Result<(), String> {
    let skill = authorized_skill(&snapshots, &snapshot_id, &skill_id)?;
    launch_file_manager(Path::new(&skill.skill_file_path), true)
}

#[tauri::command]
pub async fn open_scanned_skill_file(
    snapshots: tauri::State<'_, SkillWorkspaceSnapshotRegistry>,
    snapshot_id: String,
    skill_id: String,
) -> Result<(), String> {
    let skill = authorized_skill(&snapshots, &snapshot_id, &skill_id)?;
    launch_file_manager(Path::new(&skill.skill_file_path), false)
}

#[tauri::command]
pub async fn open_scanned_workspace_directory(
    snapshots: tauri::State<'_, SkillWorkspaceSnapshotRegistry>,
    snapshot_id: String,
    project_id: String,
) -> Result<(), String> {
    let snapshot = snapshots.get(&snapshot_id)?;
    let path = find_project_directory(&snapshot, &project_id)
        .ok_or_else(|| "Project is not part of the current scan snapshot".to_string())?;
    authorized_registered_directory(&path, &project_id)?;
    launch_file_manager(&path, false)
}

#[tauri::command]
pub async fn open_scanned_tool_root(
    snapshots: tauri::State<'_, SkillWorkspaceSnapshotRegistry>,
    snapshot_id: String,
    root_id: String,
) -> Result<(), String> {
    let snapshot = snapshots.get(&snapshot_id)?;
    let path = find_tool_root(&snapshot, &root_id)
        .ok_or_else(|| "Tool root is not part of the current scan snapshot".to_string())?;
    authorized_registered_directory(&path, &root_id)?;
    launch_file_manager(&path, false)
}

fn authorized_skill(
    snapshots: &SkillWorkspaceSnapshotRegistry,
    snapshot_id: &str,
    skill_id: &str,
) -> Result<super::workspace_types::ProjectSkill, String> {
    let snapshot = snapshots.get(snapshot_id)?;
    let skill = find_skill(&snapshot, skill_id)
        .ok_or_else(|| "Skill is not part of the current scan snapshot".to_string())?;
    let real_skill = resolve_real_path(Path::new(&skill.skill_path))?;
    let real_file = resolve_real_path(Path::new(&skill.skill_file_path))?;
    let metadata = std::fs::metadata(&real_file)
        .map_err(|error| format!("SKILL.md is no longer readable: {error}"))?;
    if !real_skill.is_dir()
        || !metadata.is_file()
        || !is_safe_open_target(&real_skill)
        || !is_safe_open_target(&real_file)
        || normalize_path_key(&real_skill) != normalize_path_key(Path::new(&skill.real_skill_path))
        || !is_descendant_or_same(&real_file, &real_skill)
        || real_file
            .file_name()
            .and_then(|name| name.to_str())
            .is_none_or(|name| !name.eq_ignore_ascii_case("SKILL.md"))
    {
        return Err(
            "Skill path changed outside the trusted scan snapshot. Scan again before opening it."
                .into(),
        );
    }
    Ok(skill)
}

fn authorized_registered_directory(path: &Path, registered_path_key: &str) -> Result<(), String> {
    let real_path = resolve_real_path(path)?;
    if !real_path.is_dir()
        || !is_safe_open_target(&real_path)
        || normalize_path_key(&real_path) != registered_path_key
    {
        return Err("The registered directory changed outside the current scan snapshot".into());
    }
    Ok(())
}

fn launch_file_manager(path: &Path, reveal: bool) -> Result<(), String> {
    let real_path = resolve_real_path(path)?;
    if !is_safe_open_target(&real_path) {
        return Err("The requested location is not safe to open".into());
    }
    #[cfg(windows)]
    {
        if !reveal {
            use std::os::windows::ffi::OsStrExt;
            let operation = "open".encode_utf16().chain(Some(0)).collect::<Vec<_>>();
            let file = real_path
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
            } as isize;
            if result <= 32 {
                return Err(format!(
                    "Windows could not open the requested location (code {result})"
                ));
            }
            return Ok(());
        }
        Command::new("explorer.exe")
            .arg(format!("/select,{}", real_path.to_string_lossy()))
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Unable to reveal the requested location: {}", error.kind()))
    }
    #[cfg(target_os = "macos")]
    {
        let mut command = Command::new("open");
        if reveal {
            command.arg("-R");
        }
        command
            .arg(real_path)
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(if reveal {
                real_path.parent().unwrap_or(&real_path)
            } else {
                &real_path
            })
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::{authorized_registered_directory, authorized_skill};
    use crate::skills::path_service::normalize_path_key;
    use crate::skills::workspace_scanner::{scan_workspaces, SkillWorkspaceSnapshotRegistry};
    use crate::skills::workspace_types::{built_in_adapters, WorkspaceSource, WorkspaceSourceType};

    fn scan_root(path: &std::path::Path) -> WorkspaceSource {
        WorkspaceSource {
            id: uuid::Uuid::new_v4().to_string(),
            path: path.to_string_lossy().to_string(),
            source_type: WorkspaceSourceType::ScanRoot,
            enabled: true,
        }
    }

    #[test]
    fn skill_and_directory_access_require_the_current_snapshot_and_disk_state() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-workspace-access-{}",
            uuid::Uuid::new_v4()
        ));
        let collection = root.join("collection");
        let project = collection.join("project");
        let skill_directory = project.join(".agents/skills/review");
        std::fs::create_dir_all(&skill_directory).unwrap();
        std::fs::write(skill_directory.join("SKILL.md"), "---\n---\n").unwrap();

        let snapshot = scan_workspaces(
            &[scan_root(&collection)],
            &built_in_adapters(),
            || false,
            |_, _, _, _| {},
        )
        .unwrap();
        let skill = snapshot.projects[0].tool_groups[0].skills[0].clone();
        let registry = SkillWorkspaceSnapshotRegistry::default();
        registry.replace(snapshot.clone()).unwrap();

        assert!(authorized_skill(&registry, &snapshot.snapshot_id, &skill.skill_id).is_ok());
        assert!(authorized_skill(&registry, &snapshot.snapshot_id, "unknown-skill").is_err());
        assert!(authorized_registered_directory(&project, &normalize_path_key(&project)).is_ok());
        assert!(
            authorized_registered_directory(&collection, &normalize_path_key(&project)).is_err()
        );

        std::fs::remove_dir_all(&skill_directory).unwrap();
        assert!(authorized_skill(&registry, &snapshot.snapshot_id, &skill.skill_id).is_err());

        let _ = std::fs::remove_dir_all(root);
    }
}
