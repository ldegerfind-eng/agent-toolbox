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
    AiToolAdapter, SkillWorkspacePreferences, SkillWorkspaceSnapshot, SkillWorkspaceUiState,
    WorkspaceSkillPackageEntry, WorkspaceSkillPackageListing, WorkspaceSource,
};

const MAX_SCAN_ID_LENGTH: usize = 128;
const MAX_SKILL_MARKDOWN_BYTES: u64 = 1_048_576;
const MAX_SKILL_PACKAGE_ENTRIES: usize = 5_000;
const MAX_SKILL_PACKAGE_DEPTH: usize = 16;

#[tauri::command]
pub async fn get_skill_workspace_preferences(
    state: tauri::State<'_, SqliteDbState>,
) -> Result<SkillWorkspacePreferences, String> {
    workspace_store::load_preferences(&state)
}

#[tauri::command]
pub async fn save_skill_workspace_sources(
    state: tauri::State<'_, SqliteDbState>,
    snapshots: tauri::State<'_, SkillWorkspaceSnapshotRegistry>,
    sources: Vec<WorkspaceSource>,
) -> Result<SkillWorkspacePreferences, String> {
    let preferences = workspace_store::update_sources(&state, sources)?;
    snapshots.invalidate()?;
    Ok(preferences)
}

#[tauri::command]
pub async fn save_skill_workspace_adapters(
    state: tauri::State<'_, SqliteDbState>,
    snapshots: tauri::State<'_, SkillWorkspaceSnapshotRegistry>,
    adapters: Vec<super::workspace_types::AiToolAdapter>,
) -> Result<SkillWorkspacePreferences, String> {
    let preferences = workspace_store::update_adapters(&state, adapters)?;
    snapshots.invalidate()?;
    Ok(preferences)
}

#[tauri::command]
pub async fn save_skill_workspace_configuration(
    state: tauri::State<'_, SqliteDbState>,
    snapshots: tauri::State<'_, SkillWorkspaceSnapshotRegistry>,
    sources: Vec<WorkspaceSource>,
    adapters: Vec<AiToolAdapter>,
) -> Result<SkillWorkspacePreferences, String> {
    let preferences = workspace_store::update_configuration(&state, sources, adapters)?;
    snapshots.invalidate()?;
    Ok(preferences)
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
    let generation = match snapshots.begin_scan() {
        Ok(generation) => generation,
        Err(error) => {
            control.finish(&scan_id);
            return Err(error);
        }
    };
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
    if !snapshots.publish(generation, snapshot.clone())? {
        return Err("A newer Skill workspace scan or settings change superseded this scan".into());
    }
    Ok(snapshot)
}

#[tauri::command]
pub async fn read_scanned_skill_content(
    snapshots: tauri::State<'_, SkillWorkspaceSnapshotRegistry>,
    snapshot_id: String,
    skill_id: String,
) -> Result<String, String> {
    read_scanned_skill_package_file_inner(&snapshots, &snapshot_id, &skill_id, "SKILL.md")
}

#[tauri::command]
pub async fn list_scanned_skill_package_files(
    snapshots: tauri::State<'_, SkillWorkspaceSnapshotRegistry>,
    snapshot_id: String,
    skill_id: String,
) -> Result<WorkspaceSkillPackageListing, String> {
    let skill = authorized_skill(&snapshots, &snapshot_id, &skill_id)?;
    let root = resolve_real_path(Path::new(&skill.real_skill_path))?;
    let mut entries = Vec::new();
    let mut complete = true;
    collect_scanned_skill_package_entries(&root, &root, &mut entries, 0, &mut complete)?;
    Ok(WorkspaceSkillPackageListing { entries, complete })
}

#[tauri::command]
pub async fn read_scanned_skill_package_file(
    snapshots: tauri::State<'_, SkillWorkspaceSnapshotRegistry>,
    snapshot_id: String,
    skill_id: String,
    path: String,
) -> Result<String, String> {
    read_scanned_skill_package_file_inner(&snapshots, &snapshot_id, &skill_id, &path)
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
    let original_file = Path::new(&skill.skill_file_path);
    let original_metadata = std::fs::symlink_metadata(original_file)
        .map_err(|error| format!("SKILL.md is no longer readable: {error}"))?;
    let real_skill = resolve_real_path(Path::new(&skill.skill_path))?;
    let real_file = resolve_real_path(original_file)?;
    let metadata = std::fs::metadata(&real_file)
        .map_err(|error| format!("SKILL.md is no longer readable: {error}"))?;
    if is_link_or_reparse_point(&original_metadata)
        || !real_skill.is_dir()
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

fn read_scanned_skill_package_file_inner(
    snapshots: &SkillWorkspaceSnapshotRegistry,
    snapshot_id: &str,
    skill_id: &str,
    relative_path: &str,
) -> Result<String, String> {
    let skill = authorized_skill(snapshots, snapshot_id, skill_id)?;
    let root = resolve_real_path(Path::new(&skill.real_skill_path))?;
    let file = authorized_skill_package_path(&root, relative_path)?;
    let metadata = std::fs::metadata(&file)
        .map_err(|error| format!("Skill package file is no longer readable: {error}"))?;
    if !metadata.is_file()
        || metadata.len() > MAX_SKILL_MARKDOWN_BYTES
        || !is_previewable_text_file(&file)
    {
        return Err("Skill package file must be supported text no larger than 1 MiB".into());
    }
    std::fs::read_to_string(&file)
        .map_err(|error| format!("Cannot read Skill package file: {error}"))
}

fn authorized_skill_package_path(root: &Path, relative_path: &str) -> Result<PathBuf, String> {
    let relative = Path::new(relative_path);
    if relative.as_os_str().is_empty()
        || relative.is_absolute()
        || relative
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err("Skill package file path is invalid".into());
    }
    let mut current = root.to_path_buf();
    for component in relative.components() {
        let std::path::Component::Normal(segment) = component else {
            return Err("Skill package file path is invalid".into());
        };
        current.push(segment);
        let metadata = std::fs::symlink_metadata(&current)
            .map_err(|error| format!("Cannot access Skill package file: {error}"))?;
        if is_link_or_reparse_point(&metadata) {
            return Err("Skill package paths must not contain links or reparse points".into());
        }
    }
    let real_file = resolve_real_path(&current)?;
    if normalize_path_key(&real_file) == normalize_path_key(root)
        || !is_descendant_or_same(&real_file, root)
    {
        return Err("Skill package file path escapes the scanned Skill directory".into());
    }
    Ok(real_file)
}

fn collect_scanned_skill_package_entries(
    root: &Path,
    current: &Path,
    entries: &mut Vec<WorkspaceSkillPackageEntry>,
    depth: usize,
    complete: &mut bool,
) -> Result<(), String> {
    if depth > MAX_SKILL_PACKAGE_DEPTH {
        *complete = false;
        return Ok(());
    }
    let mut children = std::fs::read_dir(current)
        .map_err(|error| format!("Cannot read scanned Skill package: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    children.sort_by_key(|entry| entry.file_name().to_string_lossy().to_ascii_lowercase());
    for child in children {
        if entries.len() >= MAX_SKILL_PACKAGE_ENTRIES {
            *complete = false;
            break;
        }
        let path = child.path();
        let metadata = match std::fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        if is_link_or_reparse_point(&metadata) {
            continue;
        }
        let real_path = match resolve_real_path(&path) {
            Ok(path) if is_descendant_or_same(&path, root) => path,
            _ => continue,
        };
        let relative = real_path
            .strip_prefix(root)
            .map_err(|error| error.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        if metadata.is_dir() {
            entries.push(WorkspaceSkillPackageEntry {
                path: relative,
                is_dir: true,
                previewable: false,
            });
            collect_scanned_skill_package_entries(root, &real_path, entries, depth + 1, complete)?;
        } else if metadata.is_file() {
            entries.push(WorkspaceSkillPackageEntry {
                path: relative,
                is_dir: false,
                previewable: metadata.len() <= MAX_SKILL_MARKDOWN_BYTES
                    && is_previewable_text_file(&real_path),
            });
        }
    }
    Ok(())
}

fn is_previewable_text_file(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|extension| extension.to_str())
            .map(|extension| extension.to_ascii_lowercase()),
        Some(extension) if matches!(
            extension.as_str(),
            "md" | "mdx" | "txt" | "json" | "yaml" | "yml" | "toml" | "js" | "jsx"
                | "ts" | "tsx" | "mjs" | "cjs" | "py" | "rs" | "sh" | "ps1" | "css"
                | "html" | "xml" | "csv" | "ini" | "conf"
        )
    )
}

#[cfg(windows)]
fn is_link_or_reparse_point(metadata: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    metadata.file_type().is_symlink()
        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_link_or_reparse_point(metadata: &std::fs::Metadata) -> bool {
    metadata.file_type().is_symlink()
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
    use super::{
        authorized_registered_directory, authorized_skill, authorized_skill_package_path,
        collect_scanned_skill_package_entries, read_scanned_skill_package_file_inner,
    };
    use crate::skills::path_service::{normalize_path_key, resolve_real_path};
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
        std::fs::create_dir_all(skill_directory.join("references")).unwrap();
        std::fs::write(skill_directory.join("SKILL.md"), "---\n---\n").unwrap();
        std::fs::write(skill_directory.join("README.md"), "# Review\n").unwrap();
        std::fs::write(skill_directory.join("references/guide.md"), "# Guide\n").unwrap();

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
        let real_skill_directory = resolve_real_path(&skill_directory).unwrap();
        let mut entries = Vec::new();
        let mut complete = true;
        collect_scanned_skill_package_entries(
            &real_skill_directory,
            &real_skill_directory,
            &mut entries,
            0,
            &mut complete,
        )
        .unwrap();
        assert!(complete);
        assert!(entries
            .iter()
            .any(|entry| entry.path == "references" && entry.is_dir));
        assert!(entries
            .iter()
            .any(|entry| entry.path == "references/guide.md" && entry.previewable));
        assert!(entries
            .iter()
            .any(|entry| entry.path == "README.md" && entry.previewable));
        assert_eq!(
            read_scanned_skill_package_file_inner(
                &registry,
                &snapshot.snapshot_id,
                &skill.skill_id,
                "references/guide.md",
            )
            .unwrap(),
            "# Guide\n"
        );
        assert!(authorized_skill_package_path(&real_skill_directory, "../outside.md").is_err());

        std::fs::remove_dir_all(&skill_directory).unwrap();
        assert!(authorized_skill(&registry, &snapshot.snapshot_id, &skill.skill_id).is_err());

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn snapshot_registry_only_publishes_the_latest_scan_generation() {
        let registry = SkillWorkspaceSnapshotRegistry::default();
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-workspace-generation-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let older = scan_workspaces(&[], &[], || false, |_, _, _, _| {}).unwrap();
        let newer = scan_workspaces(&[], &[], || false, |_, _, _, _| {}).unwrap();
        registry.replace(older.clone()).unwrap();
        let older_generation = registry.begin_scan().unwrap();
        assert!(registry.get(&older.snapshot_id).is_ok());
        let newer_generation = registry.begin_scan().unwrap();
        assert!(registry.get(&older.snapshot_id).is_ok());

        assert!(!registry.publish(older_generation, older.clone()).unwrap());
        assert!(registry.publish(newer_generation, newer.clone()).unwrap());
        assert!(registry.get(&older.snapshot_id).is_err());
        assert!(registry.get(&newer.snapshot_id).is_ok());

        registry.invalidate().unwrap();
        assert!(registry.get(&newer.snapshot_id).is_err());
        let _ = std::fs::remove_dir_all(root);
    }
}
