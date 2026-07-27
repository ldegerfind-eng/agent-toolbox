use super::store;
use crate::db::helpers;
use crate::db::schema::DbTable;
use crate::db::SqliteDbState;
use crate::imports::{selected_indexes, ImportPreviewItem, ImportPreviewResult};
use crate::scan::{is_directory_link, local_fixed_drive_roots};
use crate::skills::types::{CreateSkillPayload, Skill, UpdateSkillPayload};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

const MANAGED_TARGET_MARKER: &str = ".agent-toolbox-managed";
const MAX_SKILL_SCAN_DIRECTORIES: usize = 100_000;

fn run_git(args: &[&str], current_dir: Option<&Path>) -> Result<String, String> {
    let mut command = std::process::Command::new("git");
    command.args(args);
    if let Some(dir) = current_dir {
        command.current_dir(dir);
    }
    let output = command
        .output()
        .map_err(|e| format!("Failed to run git: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

fn copy_directory_contents(source: &Path, target: &Path) -> Result<(), String> {
    std::fs::create_dir_all(target).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(source).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let destination = target.join(entry.file_name());
        if path.file_name().is_some_and(|name| name == ".git") {
            continue;
        }
        if path.is_dir() {
            copy_directory_contents(&path, &destination)?;
        } else {
            std::fs::copy(&path, &destination).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn validate_skill_name(name: &str) -> Result<&str, String> {
    let trimmed = name.trim();
    let invalid_windows_name = [
        "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
        "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
    ];
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed != name
        || trimmed.ends_with('.')
        || trimmed.chars().any(|character| {
            character.is_control()
                || matches!(
                    character,
                    '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*'
                )
        })
        || invalid_windows_name
            .iter()
            .any(|reserved| trimmed.eq_ignore_ascii_case(reserved))
    {
        return Err("Skill name must be a safe single directory name".into());
    }
    Ok(trimmed)
}

fn validate_git_source(source_url: &str, branch: &str) -> Result<(), String> {
    let source_url = source_url.trim();
    if !(source_url.starts_with("https://")
        || source_url.starts_with("ssh://")
        || source_url.starts_with("git@"))
    {
        return Err("Git Skill sources must use HTTPS or SSH".into());
    }
    if branch.is_empty()
        || branch.starts_with('-')
        || branch.contains("..")
        || branch.chars().any(|character| {
            character.is_control()
                || character.is_whitespace()
                || matches!(character, '\\' | '~' | '^' | ':' | '?' | '*' | '[')
        })
    {
        return Err("Git branch name is invalid".into());
    }
    Ok(())
}

fn normalize_absolute_path(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err(format!("Path must be absolute: {}", path.display()));
    }
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if !normalized.pop() {
                    return Err(format!("Path escapes its root: {}", path.display()));
                }
            }
            _ => normalized.push(component.as_os_str()),
        }
    }
    Ok(normalized)
}

fn resolve_existing_ancestors(path: &Path) -> Result<PathBuf, String> {
    let normalized = normalize_absolute_path(path)?;
    let mut ancestor = normalized.clone();
    let mut missing = Vec::new();
    while !ancestor.exists() {
        let name = ancestor
            .file_name()
            .ok_or_else(|| format!("Cannot resolve path safely: {}", path.display()))?
            .to_os_string();
        missing.push(name);
        if !ancestor.pop() {
            return Err(format!("Cannot resolve path safely: {}", path.display()));
        }
    }
    let mut resolved = std::fs::canonicalize(&ancestor)
        .map_err(|error| format!("Cannot resolve {}: {error}", ancestor.display()))?;
    for component in missing.into_iter().rev() {
        resolved.push(component);
    }
    normalize_absolute_path(&resolved)
}

fn path_key(path: &Path) -> String {
    let value = path
        .to_string_lossy()
        .trim_end_matches(['/', '\\'])
        .to_string();
    if cfg!(windows) {
        value.to_lowercase()
    } else {
        value
    }
}

fn is_strict_descendant(path: &Path, root: &Path) -> bool {
    let path = path_key(path);
    let root = path_key(root);
    path.starts_with(&format!("{root}{}", std::path::MAIN_SEPARATOR))
}

fn validate_sync_target(
    state: &SqliteDbState,
    target: &Path,
    central: &Path,
) -> Result<PathBuf, String> {
    let target = resolve_existing_ancestors(target)?;
    let central = resolve_existing_ancestors(central)?;
    let internal_skill_root = resolve_existing_ancestors(&state.app_dir.join("skills"))?;
    let allowed = default_skill_roots(state)
        .into_iter()
        .filter_map(|root| resolve_existing_ancestors(&root).ok())
        .filter(|root| path_key(root) != path_key(&internal_skill_root))
        .any(|root| is_strict_descendant(&target, &root));
    if !allowed {
        return Err(format!(
            "Refusing to synchronize outside configured Skill roots: {}",
            target.display()
        ));
    }
    if path_key(&target) == path_key(&central)
        || is_strict_descendant(&target, &central)
        || is_strict_descendant(&central, &target)
    {
        return Err("Skill source and target directories must be separate".into());
    }
    Ok(target)
}

fn replace_managed_directory(
    source: &Path,
    target: &Path,
    allow_unmanaged: bool,
) -> Result<(), String> {
    if target.exists() && !target.join(MANAGED_TARGET_MARKER).is_file() && !allow_unmanaged {
        return Err(format!(
            "Refusing to replace unmanaged directory {}. Move or back up the existing directory first.",
            target.display()
        ));
    }
    let parent = target
        .parent()
        .ok_or_else(|| format!("Invalid target path: {}", target.display()))?;
    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let operation_id = uuid::Uuid::new_v4();
    let staging = parent.join(format!(".agent-toolbox-staging-{operation_id}"));
    let backup = parent.join(format!(".agent-toolbox-backup-{operation_id}"));

    copy_directory_contents(source, &staging)?;
    std::fs::write(
        staging.join(MANAGED_TARGET_MARKER),
        b"managed by Agent Toolbox\n",
    )
    .map_err(|error| error.to_string())?;

    if target.exists() {
        std::fs::rename(target, &backup)
            .map_err(|error| format!("Failed to back up target: {error}"))?;
    }
    if let Err(error) = std::fs::rename(&staging, target) {
        if backup.exists() {
            let _ = std::fs::rename(&backup, target);
        }
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("Failed to activate synchronized Skill: {error}"));
    }
    if backup.exists() {
        std::fs::remove_dir_all(&backup)
            .map_err(|error| format!("Failed to remove synchronization backup: {error}"))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn get_skill_list(state: tauri::State<'_, SqliteDbState>) -> Result<Vec<Skill>, String> {
    store::load_skill_list(&state)
}

#[tauri::command]
pub async fn get_skill_detail(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
) -> Result<Skill, String> {
    store::load_skill(&state, &id)?.ok_or_else(|| "Skill not found".to_string())
}

#[tauri::command]
pub async fn read_skill_file(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
) -> Result<String, String> {
    let skill = store::load_skill(&state, &id)?.ok_or_else(|| "Skill not found".to_string())?;
    let path = PathBuf::from(&skill.central_path).join("SKILL.md");
    std::fs::read_to_string(&path).map_err(|e| format!("Failed to read {}: {e}", path.display()))
}

#[tauri::command]
pub async fn write_skill_file(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
    content: String,
) -> Result<Skill, String> {
    let skill = store::load_skill(&state, &id)?.ok_or_else(|| "Skill not found".to_string())?;
    let path = PathBuf::from(&skill.central_path).join("SKILL.md");
    std::fs::write(&path, content)
        .map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
    store::save_synced_skill(&state, &skill)
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillPackageEntry {
    pub path: String,
    pub is_dir: bool,
    pub editable: bool,
}

fn skill_package_root(state: &SqliteDbState, id: &str) -> Result<PathBuf, String> {
    let skill = store::load_skill(state, id)?.ok_or_else(|| "Skill not found".to_string())?;
    let root = std::fs::canonicalize(&skill.central_path)
        .map_err(|error| format!("Cannot access Skill directory: {error}"))?;
    if !root.is_dir() {
        return Err("Skill path is not a directory".into());
    }
    Ok(root)
}

fn package_file_path(root: &Path, relative_path: &str) -> Result<PathBuf, String> {
    let relative = Path::new(relative_path);
    if relative.as_os_str().is_empty()
        || relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
    {
        return Err("Skill package file path is invalid".into());
    }
    let path = std::fs::canonicalize(root.join(relative_path))
        .map_err(|error| format!("Cannot access Skill package file: {error}"))?;
    if !is_strict_descendant(&path, root) {
        return Err("Skill package file path escapes the Skill directory".into());
    }
    Ok(path)
}

fn is_editable_text_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|extension| extension.to_str()).map(|extension| extension.to_ascii_lowercase()),
        Some(extension) if matches!(extension.as_str(), "md" | "mdx" | "txt" | "json" | "yaml" | "yml" | "toml" | "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "py" | "rs" | "sh" | "ps1" | "css" | "html" | "xml" | "csv" | "ini" | "conf")
    )
}

fn collect_skill_package_entries(
    root: &Path,
    current: &Path,
    entries: &mut Vec<SkillPackageEntry>,
    depth: usize,
) -> Result<(), String> {
    if depth > 16 || entries.len() >= 5_000 {
        return Ok(());
    }
    let mut children = std::fs::read_dir(current)
        .map_err(|error| format!("Cannot read Skill package: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    children.sort_by_key(|entry| entry.file_name().to_string_lossy().to_ascii_lowercase());
    for child in children {
        if entries.len() >= 5_000 {
            break;
        }
        let file_type = child.file_type().map_err(|error| error.to_string())?;
        if file_type.is_symlink() {
            continue;
        }
        let path = child.path();
        let relative = path
            .strip_prefix(root)
            .map_err(|error| error.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        if file_type.is_dir() {
            entries.push(SkillPackageEntry {
                path: relative,
                is_dir: true,
                editable: false,
            });
            collect_skill_package_entries(root, &path, entries, depth + 1)?;
        } else if file_type.is_file() {
            entries.push(SkillPackageEntry {
                path: relative,
                is_dir: false,
                editable: is_editable_text_file(&path),
            });
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn list_skill_package_files(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
) -> Result<Vec<SkillPackageEntry>, String> {
    let root = skill_package_root(&state, &id)?;
    let mut entries = Vec::new();
    collect_skill_package_entries(&root, &root, &mut entries, 0)?;
    Ok(entries)
}

#[tauri::command]
pub async fn read_skill_package_file(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
    path: String,
) -> Result<String, String> {
    let root = skill_package_root(&state, &id)?;
    let path = package_file_path(&root, &path)?;
    if !path.is_file() || !is_editable_text_file(&path) {
        return Err("Skill package file is not an editable text file".into());
    }
    let metadata = std::fs::metadata(&path).map_err(|error| error.to_string())?;
    if metadata.len() > 1_048_576 {
        return Err("Skill package file is too large to edit".into());
    }
    std::fs::read_to_string(&path)
        .map_err(|error| format!("Failed to read {}: {error}", path.display()))
}

#[tauri::command]
pub async fn write_skill_package_file(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
    path: String,
    content: String,
) -> Result<Skill, String> {
    if content.len() > 1_048_576 {
        return Err("Skill package file is too large to write".into());
    }
    let root = skill_package_root(&state, &id)?;
    let path = package_file_path(&root, &path)?;
    if !path.is_file() || !is_editable_text_file(&path) {
        return Err("Skill package file is not an editable text file".into());
    }
    std::fs::write(&path, content)
        .map_err(|error| format!("Failed to write {}: {error}", path.display()))?;
    let skill = store::load_skill(&state, &id)?.ok_or_else(|| "Skill not found".to_string())?;
    store::save_synced_skill(&state, &skill)
}

#[tauri::command]
pub async fn add_skill(
    state: tauri::State<'_, SqliteDbState>,
    payload: CreateSkillPayload,
) -> Result<Skill, String> {
    store::create_skill(&state, payload)
}

#[tauri::command]
pub async fn update_skill(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
    payload: UpdateSkillPayload,
) -> Result<Skill, String> {
    store::update_skill(&state, &id, payload)
}

#[tauri::command]
pub async fn delete_skill(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
) -> Result<bool, String> {
    store::delete_skill(&state, &id)
}

#[tauri::command]
pub async fn sync_skill(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
    allow_unmanaged_target: bool,
) -> Result<Skill, String> {
    let mut skill = store::load_skill(&state, &id)?.ok_or_else(|| "Skill not found".to_string())?;
    if skill.source_type != "git" {
        return Err("Only Git skills can be synchronized".into());
    }

    let skill_name = validate_skill_name(&skill.name)?;
    let source_url = skill
        .source_url
        .as_deref()
        .ok_or("Git source URL is required")?;
    let branch = skill.source_branch.as_deref().unwrap_or("main");
    validate_git_source(source_url, branch)?;
    let central_root = resolve_existing_ancestors(&state.app_dir.join("skills"))?;
    let central_path = resolve_existing_ancestors(&central_root.join(skill_name))?;
    if !is_strict_descendant(&central_path, &central_root) {
        return Err(
            "Refusing to use a central Skill path outside the application data directory".into(),
        );
    }
    if central_path.join(".git").exists() {
        run_git(&["fetch", "origin", branch], Some(&central_path))?;
        run_git(&["checkout", branch], Some(&central_path))?;
        run_git(
            &["pull", "--ff-only", "origin", branch],
            Some(&central_path),
        )?;
    } else {
        if central_path.exists() {
            return Err(format!(
                "Central Skill path already exists and is not a Git checkout: {}",
                central_path.display()
            ));
        }
        std::fs::create_dir_all(
            central_path
                .parent()
                .ok_or_else(|| format!("Invalid central path: {}", central_path.display()))?,
        )
        .map_err(|e| e.to_string())?;
        let central = central_path.to_string_lossy().to_string();
        run_git(
            &[
                "clone",
                "--branch",
                branch,
                "--single-branch",
                source_url,
                &central,
            ],
            None,
        )?;
    }

    if skill.target_path.trim().is_empty() {
        return Err("Target path is required".into());
    }
    let target_path = validate_sync_target(
        &state,
        &PathBuf::from(shellexpand(&skill.target_path)),
        &central_path,
    )?;
    replace_managed_directory(&central_path, &target_path, allow_unmanaged_target)?;
    skill.central_path = central_path.to_string_lossy().to_string();
    skill.content_hash = Some(run_git(&["rev-parse", "HEAD"], Some(&central_path))?);
    skill.status = "ok".into();
    store::save_synced_skill(&state, &skill)
}

fn shellexpand(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
            return Path::new(&home).join(rest).to_string_lossy().to_string();
        }
    }
    path.to_string()
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
pub struct SkillScanPreferences {
    #[serde(default)]
    pub roots: Vec<String>,
}

#[derive(Debug, Default)]
struct SkillFileMetadata {
    name: Option<String>,
    description: Option<String>,
    tags: Vec<String>,
}

fn clean_string_vec(values: Vec<String>) -> Vec<String> {
    values
        .into_iter()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect()
}

fn load_skill_scan_preferences(state: &SqliteDbState) -> Result<SkillScanPreferences, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let row = helpers::db_get(&conn, DbTable::Settings, "skill_scan_preferences")?;
    Ok(row
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default())
}

fn save_skill_scan_preferences_inner(
    state: &SqliteDbState,
    preferences: SkillScanPreferences,
) -> Result<SkillScanPreferences, String> {
    let preferences = SkillScanPreferences {
        roots: clean_string_vec(preferences.roots),
    };
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let value = serde_json::to_value(&preferences).map_err(|e| e.to_string())?;
    helpers::db_put(&conn, DbTable::Settings, "skill_scan_preferences", &value)?;
    Ok(preferences)
}

fn default_skill_roots(state: &SqliteDbState) -> Vec<PathBuf> {
    let mut roots = vec![state.app_dir.join("skills")];
    if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        let home = PathBuf::from(home);
        roots.push(home.join(".agents").join("skills"));
        roots.push(home.join(".claude").join("skills"));
        roots.push(home.join(".wanlaicode").join("skills"));
        roots.push(home.join(".config").join("opencode").join("skills"));
        roots.push(home.join(".cursor").join("skills"));
        roots.push(home.join(".codex").join("skills"));
    }
    roots
}

fn parse_frontmatter_list(value: &str) -> Vec<String> {
    let value = value.trim();
    if let Some(values) = value
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
    {
        return clean_string_vec(
            values
                .split(',')
                .map(|value| value.trim_matches('"').trim_matches('\'').to_string())
                .collect(),
        );
    }
    clean_string_vec(
        value
            .split(',')
            .map(|value| value.trim_matches('"').trim_matches('\'').to_string())
            .collect(),
    )
}

fn parse_skill_md(path: &Path) -> SkillFileMetadata {
    let Ok(text) = std::fs::read_to_string(path) else {
        return SkillFileMetadata::default();
    };
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return SkillFileMetadata::default();
    }

    let mut metadata = SkillFileMetadata::default();
    let mut in_tags = false;
    for line in lines {
        let trimmed = line.trim();
        if trimmed == "---" {
            break;
        }
        if let Some(value) = trimmed.strip_prefix("name:") {
            metadata.name = Some(
                value
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'')
                    .to_string(),
            )
            .filter(|value| !value.is_empty());
            in_tags = false;
        } else if let Some(value) = trimmed.strip_prefix("description:") {
            metadata.description = Some(
                value
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'')
                    .to_string(),
            )
            .filter(|value| !value.is_empty());
            in_tags = false;
        } else if let Some(value) = trimmed.strip_prefix("tags:") {
            metadata.tags.extend(parse_frontmatter_list(value));
            in_tags = true;
        } else if let Some(value) = trimmed.strip_prefix("category:") {
            metadata.tags.extend(parse_frontmatter_list(value));
            in_tags = false;
        } else if in_tags {
            if let Some(value) = trimmed.strip_prefix('-') {
                metadata.tags.extend(parse_frontmatter_list(value));
            } else if !trimmed.is_empty() {
                in_tags = false;
            }
        }
    }
    metadata.tags = clean_string_vec(metadata.tags);
    metadata
}

fn should_skip_skill_scan_directory(name: &str) -> bool {
    let normalized = name.to_ascii_lowercase();
    if matches!(
        normalized.as_str(),
        "$recycle.bin"
            | "system volume information"
            | "windows"
            | "recovery"
            | "node_modules"
            | "target"
            | "dist"
            | "build"
            | "out"
            | "coverage"
            | "vendor"
            | "hashicorp"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "appdata"
            | ".next"
            | ".terraform"
            | ".venv"
            | "venv"
            | ".git"
            | ".hg"
            | ".svn"
    ) {
        return true;
    }
    if !name.starts_with('.') {
        return false;
    }
    !matches!(
        normalized.as_str(),
        ".agents" | ".claude" | ".codex" | ".cursor" | ".github" | ".wanlaicode" | ".config"
    )
}

fn collect_skill_directories(
    root: &Path,
    visited: &mut HashSet<PathBuf>,
    directories: &mut Vec<PathBuf>,
    warnings: &mut Vec<String>,
    _depth: usize,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(&Path),
) {
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        if cancelled() || directories.len() >= 5_000 {
            return;
        }
        if visited.len() >= MAX_SKILL_SCAN_DIRECTORIES {
            if warnings.len() < 100 {
                warnings.push(format!(
                    "Stopped after checking {MAX_SKILL_SCAN_DIRECTORIES} directories; narrow the scan roots to search additional projects"
                ));
            }
            return;
        }
        progress(&directory);
        let canonical = match std::fs::canonicalize(&directory) {
            Ok(path) => path,
            Err(error) => {
                if warnings.len() < 100 {
                    warnings.push(format!("Cannot access {}: {error}", directory.display()));
                }
                continue;
            }
        };
        if !visited.insert(canonical) {
            continue;
        }
        let entries = match std::fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) => {
                if warnings.len() < 100 {
                    warnings.push(format!("Cannot read {}: {error}", directory.display()));
                }
                continue;
            }
        };
        for entry in entries.flatten() {
            if cancelled() || directories.len() >= 5_000 {
                return;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if !file_type.is_dir() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().to_string();
            if should_skip_skill_scan_directory(&file_name) {
                continue;
            }
            let path = entry.path();
            if is_directory_link(&path, file_type.is_symlink()) {
                continue;
            }
            if path.join("SKILL.md").is_file() {
                directories.push(path);
            } else {
                pending.push(path);
            }
        }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SkillScanCandidate {
    pub name: String,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub absolute_path: String,
    pub source_root: String,
    pub source_relative_path: String,
    pub status: String,
    pub message: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SkillScanResult {
    pub candidates: Vec<SkillScanCandidate>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SkillPathInspection {
    pub name: String,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub central_path: String,
    pub target_path: String,
    pub source_root: String,
    pub source_relative_path: String,
    pub source_health: String,
    pub last_scanned_at: String,
}

fn inspect_skill_path_inner(path: &Path) -> Result<SkillPathInspection, String> {
    let path = std::fs::canonicalize(path)
        .map_err(|error| format!("Cannot access Skill path {}: {error}", path.display()))?;
    let directory = if path.is_dir() {
        path
    } else if path.is_file()
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("SKILL.md"))
    {
        path.parent()
            .ok_or_else(|| "Skill file has no parent directory".to_string())?
            .to_path_buf()
    } else {
        return Err("Choose a Skill directory or its SKILL.md file".into());
    };

    let skill_file = directory.join("SKILL.md");
    if !skill_file.is_file() {
        return Err(format!(
            "No SKILL.md file found in Skill directory: {}",
            directory.display()
        ));
    }

    let metadata = parse_skill_md(&skill_file);
    let name = metadata.name.unwrap_or_else(|| {
        directory
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_string()
    });
    if name.is_empty() {
        return Err("Skill directory must have a name".into());
    }
    let source_root = directory
        .parent()
        .ok_or_else(|| "Skill directory has no parent directory".to_string())?
        .to_path_buf();
    let source_relative_path = directory
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "Skill directory name is not valid Unicode".to_string())?
        .to_string();
    let path = directory.to_string_lossy().to_string();

    Ok(SkillPathInspection {
        name,
        description: metadata.description,
        tags: metadata.tags,
        central_path: path.clone(),
        target_path: path,
        source_root: source_root.to_string_lossy().to_string(),
        source_relative_path,
        source_health: "ok".into(),
        last_scanned_at: chrono::Utc::now().to_rfc3339(),
    })
}

fn configured_skill_roots(state: &SqliteDbState) -> Result<Vec<PathBuf>, String> {
    let configured_roots = load_skill_scan_preferences(state)?.roots;
    Ok(if configured_roots.is_empty() {
        default_skill_roots(state)
    } else {
        configured_roots
            .into_iter()
            .map(|root| PathBuf::from(shellexpand(&root)))
            .collect()
    })
}

fn skill_scan_roots(
    state: &SqliteDbState,
    scan_all_projects: bool,
) -> Result<Vec<PathBuf>, String> {
    let mut roots = configured_skill_roots(state)?;
    if scan_all_projects {
        for root in local_fixed_drive_roots() {
            if !roots
                .iter()
                .any(|configured| path_key(configured) == path_key(&root))
            {
                roots.push(root);
            }
        }
    }
    Ok(roots)
}

fn build_skill_scan_inventory_from_parts(
    existing: Vec<Skill>,
    roots: Vec<PathBuf>,
    directories: Vec<PathBuf>,
    mut warnings: Vec<String>,
) -> Result<SkillScanResult, String> {
    let mut candidates = Vec::new();
    for dir in directories {
        let metadata = parse_skill_md(&dir.join("SKILL.md"));
        let fallback_name = dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_string();
        let name = metadata.name.unwrap_or(fallback_name);
        if name.is_empty() {
            if warnings.len() < 100 {
                warnings.push(format!("Ignored unnamed Skill at {}", dir.display()));
            }
            continue;
        }
        let source_root = roots
            .iter()
            .filter(|root| dir.starts_with(root))
            .max_by_key(|root| root.components().count())
            .map(|root| root.to_string_lossy().to_string())
            .unwrap_or_default();
        let source_relative_path = Path::new(&source_root)
            .strip_prefix(Path::new(&source_root))
            .ok()
            .and_then(|_| dir.strip_prefix(&source_root).ok())
            .map(|path| path.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let existing_at_path = existing.iter().find(|skill| {
            skill
                .central_path
                .eq_ignore_ascii_case(&dir.to_string_lossy())
                || (skill.source_root.as_deref() == Some(&source_root)
                    && skill.source_relative_path.as_deref() == Some(&source_relative_path))
        });
        let name_conflict = existing
            .iter()
            .any(|skill| skill.name.eq_ignore_ascii_case(&name));
        let status = if existing_at_path.is_some() {
            "managed"
        } else if name_conflict {
            "name_conflict"
        } else {
            "new"
        };
        let message = match status {
            "managed" => Some("Already managed".into()),
            "name_conflict" => Some("Another managed Skill uses this name".into()),
            _ => None,
        };
        candidates.push(SkillScanCandidate {
            name,
            description: metadata.description,
            tags: metadata.tags,
            absolute_path: dir.to_string_lossy().to_string(),
            source_root,
            source_relative_path,
            status: status.into(),
            message,
        });
    }

    let mut paths_by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, candidate) in candidates.iter().enumerate() {
        paths_by_name
            .entry(candidate.name.to_lowercase())
            .or_default()
            .push(index);
    }
    for indexes in paths_by_name
        .into_values()
        .filter(|indexes| indexes.len() > 1)
    {
        for index in indexes {
            if candidates[index].status == "new" {
                candidates[index].status = "duplicate".into();
                candidates[index].message = Some("Another scanned Skill uses this name".into());
            }
        }
    }
    candidates.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.absolute_path.cmp(&right.absolute_path))
    });
    Ok(SkillScanResult {
        candidates,
        warnings,
    })
}

#[tauri::command]
pub async fn get_skill_scan_roots(
    state: tauri::State<'_, SqliteDbState>,
) -> Result<Vec<String>, String> {
    let prefs = load_skill_scan_preferences(&state)?;
    if prefs.roots.is_empty() {
        Ok(default_skill_roots(&state)
            .into_iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect())
    } else {
        Ok(prefs.roots)
    }
}

#[tauri::command]
pub async fn save_skill_scan_roots(
    state: tauri::State<'_, SqliteDbState>,
    roots: Vec<String>,
) -> Result<Vec<String>, String> {
    Ok(save_skill_scan_preferences_inner(&state, SkillScanPreferences { roots })?.roots)
}

#[tauri::command]
pub async fn inspect_skill_path(path: String) -> Result<SkillPathInspection, String> {
    inspect_skill_path_inner(Path::new(&path))
}

#[tauri::command]
pub async fn preview_skill_import(
    state: tauri::State<'_, SqliteDbState>,
    json: String,
) -> Result<ImportPreviewResult, String> {
    let payloads: Vec<CreateSkillPayload> =
        serde_json::from_str(&json).map_err(|error| error.to_string())?;
    let existing: HashSet<String> = store::load_skill_list(&state)?
        .into_iter()
        .map(|skill| skill.name.trim().to_ascii_lowercase())
        .collect();
    let mut seen = HashSet::new();
    let items = payloads
        .iter()
        .enumerate()
        .map(|(index, payload)| {
            let name = payload.name.trim();
            let normalized = name.to_ascii_lowercase();
            let source_type = payload.source_type.as_deref().unwrap_or("local");
            let (status, message) = if name.is_empty() {
                ("invalid", Some("Skill name is required".into()))
            } else if !matches!(source_type, "local" | "git" | "central") {
                (
                    "invalid",
                    Some("Skill source type must be local, git, or central".into()),
                )
            } else if existing.contains(&normalized) {
                (
                    "duplicate",
                    Some("A managed Skill already uses this name".into()),
                )
            } else if !seen.insert(normalized) {
                (
                    "duplicate",
                    Some("Another item in this file uses this name".into()),
                )
            } else {
                ("new", None)
            };
            ImportPreviewItem {
                key: index.to_string(),
                name: if name.is_empty() {
                    format!("Item {}", index + 1)
                } else {
                    name.into()
                },
                description: payload.description.clone(),
                source: format!("JSON item {}", index + 1),
                preview: payload
                    .central_path
                    .clone()
                    .or_else(|| payload.source_url.clone())
                    .or_else(|| payload.target_path.clone()),
                status: status.into(),
                message,
                tags: payload.tags.clone().unwrap_or_default(),
            }
        })
        .collect();
    Ok(ImportPreviewResult {
        items,
        warnings: Vec::new(),
    })
}

fn import_skill_payloads_transactional(
    state: &SqliteDbState,
    payloads: Vec<CreateSkillPayload>,
) -> Result<Vec<Skill>, String> {
    let mut names: HashSet<String> = store::load_skill_list(state)?
        .into_iter()
        .map(|skill| skill.name.trim().to_ascii_lowercase())
        .collect();
    for payload in &payloads {
        let name = payload.name.trim();
        if name.is_empty() {
            return Err("Skill name is required".into());
        }
        if !matches!(
            payload.source_type.as_deref().unwrap_or("local"),
            "local" | "git" | "central"
        ) {
            return Err(format!("Invalid source type for Skill {name}"));
        }
        if !names.insert(name.to_ascii_lowercase()) {
            return Err(format!("Skill name already exists: {name}"));
        }
    }
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    let tx = conn
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    let mut imported = Vec::new();
    for payload in payloads {
        imported.push(store::create_skill_with_conn(&tx, payload)?);
    }
    tx.commit().map_err(|error| error.to_string())?;
    Ok(imported)
}

#[tauri::command]
pub async fn import_skills(
    state: tauri::State<'_, SqliteDbState>,
    json: String,
    selected_indices: Option<Vec<usize>>,
) -> Result<Vec<Skill>, String> {
    let payloads: Vec<CreateSkillPayload> =
        serde_json::from_str(&json).map_err(|error| error.to_string())?;
    let indexes = selected_indexes(payloads.len(), selected_indices)?;
    import_skill_payloads_transactional(
        &state,
        indexes
            .into_iter()
            .map(|index| payloads[index].clone())
            .collect(),
    )
}

#[tauri::command]
pub async fn export_skills(
    state: tauri::State<'_, SqliteDbState>,
    ids: Vec<String>,
) -> Result<String, String> {
    let mut skills = Vec::new();
    for id in ids {
        skills
            .push(store::load_skill(&state, &id)?.ok_or_else(|| format!("Skill {id} not found"))?);
    }
    serde_json::to_string_pretty(&skills).map_err(|error| error.to_string())
}
#[tauri::command]
pub async fn scan_skill_inventory(
    state: tauri::State<'_, SqliteDbState>,
    control: tauri::State<'_, crate::scan::ScanControl>,
    app: tauri::AppHandle,
    scan_id: String,
    scan_all_projects: bool,
) -> Result<SkillScanResult, String> {
    let existing = store::load_skill_list(&state)?;
    let roots = skill_scan_roots(&state, scan_all_projects)?;
    let worker_roots = roots.clone();
    let token = control.start(&scan_id)?;
    let worker_id = scan_id.clone();
    let worker_app = app.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        let mut directories = Vec::new();
        let mut warnings = Vec::new();
        let mut visited = HashSet::new();
        let mut scanned = 0usize;
        let mut progress = |path: &Path| {
            scanned += 1;
            if scanned == 1 || scanned % 20 == 0 {
                crate::scan::emit_progress(
                    &worker_app,
                    &worker_id,
                    "skills",
                    scanned,
                    path.to_string_lossy(),
                    "scanning",
                );
            }
        };
        for root in &worker_roots {
            if token.load(Ordering::Relaxed) {
                break;
            }
            if !root.is_dir() {
                continue;
            }
            if root.join("SKILL.md").is_file() {
                if warnings.len() < 100 {
                    warnings.push(format!(
                        "Ignored root-level SKILL.md in {}; put the Skill in a subdirectory",
                        root.display()
                    ));
                }
                continue;
            }
            collect_skill_directories(
                root,
                &mut visited,
                &mut directories,
                &mut warnings,
                0,
                &|| token.load(Ordering::Relaxed),
                &mut progress,
            );
        }
        (directories, warnings, token.load(Ordering::Relaxed))
    })
    .await
    .map_err(|error| error.to_string());
    control.finish(&scan_id);
    let (directories, warnings, cancelled) = outcome?;
    if cancelled {
        return Err("Scan cancelled".into());
    }
    build_skill_scan_inventory_from_parts(existing, roots, directories, warnings)
}

#[tauri::command]
pub async fn adopt_scanned_skills(
    state: tauri::State<'_, SqliteDbState>,
    paths: Vec<String>,
    scan_all_projects: bool,
) -> Result<Vec<Skill>, String> {
    let existing = store::load_skill_list(&state)?;
    let roots = skill_scan_roots(&state, scan_all_projects)?;
    let canonical_roots = roots
        .iter()
        .filter_map(|root| std::fs::canonicalize(root).ok())
        .collect::<Vec<_>>();
    let mut seen = HashSet::new();
    let mut directories = Vec::new();
    for path in paths {
        let directory = std::fs::canonicalize(PathBuf::from(&path))
            .map_err(|error| format!("Cannot access scanned Skill {path}: {error}"))?;
        if !directory.is_dir() || !directory.join("SKILL.md").is_file() {
            return Err(format!(
                "Scanned Skill is no longer a valid Skill directory: {}",
                directory.display()
            ));
        }
        if !canonical_roots
            .iter()
            .any(|root| is_strict_descendant(&directory, root))
        {
            return Err(format!(
                "Scanned Skill is outside the selected scan scope: {}",
                directory.display()
            ));
        }
        if seen.insert(path_key(&directory)) {
            directories.push(directory);
        }
    }
    let scan = build_skill_scan_inventory_from_parts(existing, roots, directories, Vec::new())?;
    let payloads = scan
        .candidates
        .into_iter()
        .filter_map(|candidate| {
            if candidate.status != "new" {
                return None;
            }
            Some(CreateSkillPayload {
                name: candidate.name,
                description: candidate.description,
                source_type: Some("central".into()),
                source_url: None,
                source_branch: None,
                central_path: Some(candidate.absolute_path.clone()),
                target_path: Some(candidate.absolute_path),
                tags: Some(candidate.tags),
                notes: None,
                source_root: Some(candidate.source_root),
                source_relative_path: Some(candidate.source_relative_path),
                source_health: Some("ok".into()),
                last_scanned_at: Some(chrono::Utc::now().to_rfc3339()),
            })
        })
        .collect();
    import_skill_payloads_transactional(&state, payloads)
}

#[cfg(test)]
mod tests {
    use super::{
        collect_skill_directories, collect_skill_package_entries,
        import_skill_payloads_transactional, inspect_skill_path_inner, is_editable_text_file,
        is_strict_descendant, package_file_path, path_key, replace_managed_directory,
        should_skip_skill_scan_directory, skill_scan_roots, validate_git_source,
        validate_skill_name, MANAGED_TARGET_MARKER,
    };
    use crate::db::SqliteDbState;
    use crate::skills::{store, types::CreateSkillPayload};
    use std::collections::HashSet;
    use std::path::Path;

    #[test]
    fn skill_names_cannot_escape_the_central_directory() {
        assert!(validate_skill_name("safe-skill").is_ok());
        assert!(validate_skill_name("../outside").is_err());
        assert!(validate_skill_name("C:\\outside").is_err());
        assert!(validate_skill_name("CON").is_err());
    }

    #[test]
    fn git_sources_reject_local_paths_and_option_like_branches() {
        assert!(validate_git_source("https://github.com/example/skill.git", "main").is_ok());
        assert!(validate_git_source("C:\\local\\skill", "main").is_err());
        assert!(
            validate_git_source("https://github.com/example/skill.git", "--upload-pack=evil")
                .is_err()
        );
    }

    #[test]
    fn path_boundary_requires_a_strict_descendant() {
        let root = std::env::temp_dir().join("agent-toolbox-skill-root");
        assert!(is_strict_descendant(&root.join("example"), &root));
        assert!(!is_strict_descendant(&root, &root));
        assert!(!is_strict_descendant(&root.with_extension("other"), &root));
    }

    #[test]
    fn synchronization_refuses_to_replace_unmanaged_directories() {
        let root =
            std::env::temp_dir().join(format!("agent-toolbox-skill-sync-{}", uuid::Uuid::new_v4()));
        let source = root.join("source");
        let target = root.join("target");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(source.join("SKILL.md"), "new").unwrap();
        std::fs::write(target.join("keep.txt"), "keep").unwrap();

        assert!(replace_managed_directory(&source, &target, false).is_err());
        assert!(target.join("keep.txt").is_file());

        replace_managed_directory(&source, &target, true).unwrap();
        assert!(target.join("SKILL.md").is_file());
        assert!(target.join(MANAGED_TARGET_MARKER).is_file());
        assert!(!target.join("keep.txt").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn batch_skill_import_rolls_back_every_item_on_write_failure() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-import-{}",
            uuid::Uuid::new_v4()
        ));
        let state = SqliteDbState::new(&root).unwrap();
        {
            let conn = state.conn.lock().unwrap();
            conn.execute_batch("CREATE TRIGGER fail_skill_import BEFORE INSERT ON skill WHEN json_extract(NEW.data, '$.name') = 'Fail' BEGIN SELECT RAISE(ABORT, 'forced failure'); END;").unwrap();
        }
        let payloads = vec![
            CreateSkillPayload {
                name: "First".into(),
                ..Default::default()
            },
            CreateSkillPayload {
                name: "Fail".into(),
                ..Default::default()
            },
        ];
        assert!(import_skill_payloads_transactional(&state, payloads).is_err());
        assert!(store::load_skill_list(&state).unwrap().is_empty());
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn skill_path_inspection_reads_frontmatter_from_directory_or_skill_file() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-inspection-{}",
            uuid::Uuid::new_v4()
        ));
        let skill = root.join("review-pack");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: review-pack\ndescription: Review pull requests\ntags: [review, quality]\n---\n",
        )
        .unwrap();

        let from_directory = inspect_skill_path_inner(&skill).unwrap();
        let from_file = inspect_skill_path_inner(&skill.join("SKILL.md")).unwrap();

        assert_eq!(from_directory.name, "review-pack");
        assert_eq!(
            from_directory.description.as_deref(),
            Some("Review pull requests")
        );
        assert_eq!(from_directory.tags, vec!["review", "quality"]);
        assert_eq!(from_directory.central_path, from_file.central_path);
        assert_eq!(from_directory.source_relative_path, "review-pack");
        assert!(inspect_skill_path_inner(&root).is_err());

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn skill_package_files_stay_within_the_skill_directory() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-package-files-{}",
            uuid::Uuid::new_v4()
        ));
        let package = root.join("skill");
        std::fs::create_dir_all(package.join("scripts")).unwrap();
        std::fs::write(package.join("SKILL.md"), "initial").unwrap();
        std::fs::write(
            package.join("scripts").join("helper.ts"),
            "export const value = 1;",
        )
        .unwrap();
        std::fs::write(package.join("logo.png"), [0_u8, 1, 2]).unwrap();

        let package = std::fs::canonicalize(&package).unwrap();
        let mut entries = Vec::new();
        collect_skill_package_entries(&package, &package, &mut entries, 0).unwrap();
        assert!(entries
            .iter()
            .any(|entry| entry.path == "SKILL.md" && entry.editable));
        assert!(entries
            .iter()
            .any(|entry| entry.path == "scripts" && entry.is_dir));
        assert!(entries
            .iter()
            .any(|entry| entry.path == "scripts/helper.ts" && entry.editable));
        assert!(entries
            .iter()
            .any(|entry| entry.path == "logo.png" && !entry.editable));
        assert!(is_editable_text_file(&package.join("SKILL.md")));
        assert!(!is_editable_text_file(&package.join("logo.png")));
        assert!(package_file_path(&package, "scripts/helper.ts").is_ok());
        assert!(package_file_path(&package, "../outside.md").is_err());
        assert!(package_file_path(&package, "logo.png").is_ok());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn project_scan_discovers_skills_in_supported_hidden_directories() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-project-skill-scan-{}",
            uuid::Uuid::new_v4()
        ));
        let project_skill = root.join(".agents").join("skills").join("project-review");
        let ignored_git_skill = root.join(".git").join("skills").join("ignored");
        let ignored_installer_skill = root
            .join("HashiCorp")
            .join("embedded")
            .join("bin")
            .join("ignored");
        std::fs::create_dir_all(&project_skill).unwrap();
        std::fs::create_dir_all(&ignored_git_skill).unwrap();
        std::fs::create_dir_all(&ignored_installer_skill).unwrap();
        std::fs::write(
            project_skill.join("SKILL.md"),
            "---\nname: project-review\n---",
        )
        .unwrap();
        std::fs::write(
            ignored_git_skill.join("SKILL.md"),
            "---\nname: ignored\n---",
        )
        .unwrap();
        std::fs::write(
            ignored_installer_skill.join("SKILL.md"),
            "---\nname: ignored-installer\n---",
        )
        .unwrap();

        let mut visited = HashSet::new();
        let mut directories = Vec::new();
        let mut warnings = Vec::new();
        collect_skill_directories(
            &root,
            &mut visited,
            &mut directories,
            &mut warnings,
            0,
            &|| false,
            &mut |_| {},
        );

        assert!(directories.contains(&project_skill));
        assert!(!directories.contains(&ignored_git_skill));
        assert!(!directories.contains(&ignored_installer_skill));
        assert!(warnings.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn project_scan_skips_installer_and_package_cache_directories() {
        for directory in [
            "HashiCorp",
            "Program Files",
            "Program Files (x86)",
            "ProgramData",
            "AppData",
            ".next",
            ".terraform",
            ".venv",
            "venv",
        ] {
            assert!(should_skip_skill_scan_directory(directory), "{directory}");
        }
        assert!(!should_skip_skill_scan_directory("workspace"));
        assert!(!should_skip_skill_scan_directory(".agents"));
    }

    #[test]
    fn all_project_scan_adds_every_local_fixed_drive() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-all-project-roots-{}",
            uuid::Uuid::new_v4()
        ));
        let state = SqliteDbState::new(&root).unwrap();

        let scoped = skill_scan_roots(&state, false).unwrap();
        let all_projects = skill_scan_roots(&state, true).unwrap();
        assert!(all_projects.len() >= scoped.len());
        for drive in crate::scan::local_fixed_drive_roots() {
            assert!(all_projects
                .iter()
                .any(|root| path_key(root) == path_key(&drive)));
        }

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn project_scan_honors_cancellation_before_traversal() {
        let mut visited = HashSet::new();
        let mut directories = Vec::new();
        let mut warnings = Vec::new();
        collect_skill_directories(
            Path::new("unused"),
            &mut visited,
            &mut directories,
            &mut warnings,
            0,
            &|| true,
            &mut |_| panic!("cancelled scans must not report progress"),
        );

        assert!(visited.is_empty());
        assert!(directories.is_empty());
        assert!(warnings.is_empty());
    }
}
