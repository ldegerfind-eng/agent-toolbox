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
const MAX_SKILL_SCAN_CANDIDATES: usize = 5_000;

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillScanScope {
    #[serde(default = "default_skill_scan_scope_mode")]
    pub mode: String,
    #[serde(default)]
    pub roots: Vec<String>,
}

impl Default for SkillScanScope {
    fn default() -> Self {
        Self {
            mode: default_skill_scan_scope_mode(),
            roots: Vec::new(),
        }
    }
}

fn default_skill_scan_scope_mode() -> String {
    "configured".into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SkillTraversalStop {
    Complete,
    Cancelled,
    CandidateLimit,
    DirectoryLimit,
}

fn run_git(args: &[&str], current_dir: Option<&Path>) -> Result<String, String> {
    let mut command = std::process::Command::new("git");
    #[cfg(windows)]
    command.args(["-c", "core.longpaths=true"]);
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

fn check_git_remote(current_dir: &Path) -> Result<(), String> {
    use std::io::Read;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let mut command = std::process::Command::new("git");
    #[cfg(windows)]
    command.args(["-c", "core.longpaths=true"]);
    let mut child = command
        .args(["ls-remote", "--exit-code", "origin", "HEAD"])
        .current_dir(current_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Failed to check Git remote: {error}"))?;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            if status.success() {
                return Ok(());
            }
            let mut stderr = String::new();
            if let Some(mut output) = child.stderr.take() {
                let _ = output.read_to_string(&mut stderr);
            }
            return Err(if stderr.trim().is_empty() {
                "Git remote is not reachable".into()
            } else {
                stderr.trim().to_string()
            });
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Git remote check timed out after 10 seconds".into());
        }
        std::thread::sleep(Duration::from_millis(50));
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

#[cfg(windows)]
fn strip_windows_verbatim_prefix(path: &Path) -> PathBuf {
    let value = path.to_string_lossy();
    if let Some(rest) = value.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = value.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

#[cfg(not(windows))]
fn strip_windows_verbatim_prefix(path: &Path) -> PathBuf {
    path.to_path_buf()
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
    normalize_absolute_path(&strip_windows_verbatim_prefix(&resolved))
}

fn path_key(path: &Path) -> String {
    let normalized = strip_windows_verbatim_prefix(path);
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
    let allowed = configured_skill_roots(state)?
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

fn validate_skill_payload(
    state: &SqliteDbState,
    payload: &CreateSkillPayload,
) -> Result<(), String> {
    let name = validate_skill_name(&payload.name)?;
    let source_type = payload.source_type.as_deref().unwrap_or("local");
    if !matches!(source_type, "local" | "git" | "central") {
        return Err("Skill source type must be local, git, or central".into());
    }
    if source_type != "git" {
        return Ok(());
    }

    let source_url = payload
        .source_url
        .as_deref()
        .ok_or("Git source URL is required")?;
    let branch = payload.source_branch.as_deref().unwrap_or("main");
    validate_git_source(source_url, branch)?;
    let target_path = payload
        .target_path
        .as_deref()
        .filter(|path| !path.trim().is_empty())
        .ok_or("Target path is required for Git Skills")?;
    let central_root = resolve_existing_ancestors(&state.app_dir.join("skills"))?;
    let central_path = central_root.join(name);
    validate_sync_target(state, Path::new(&shellexpand(target_path)), &central_path)?;
    Ok(())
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
    validate_skill_payload(&state, &payload)?;
    store::create_skill(&state, payload)
}

#[tauri::command]
pub async fn update_skill(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
    payload: UpdateSkillPayload,
) -> Result<Skill, String> {
    let existing = store::load_skill(&state, &id)?.ok_or_else(|| "Skill not found".to_string())?;
    let validation_payload = CreateSkillPayload {
        name: payload.name.clone().unwrap_or(existing.name),
        description: None,
        source_type: Some(payload.source_type.clone().unwrap_or(existing.source_type)),
        source_url: payload.source_url.clone().or(existing.source_url),
        source_branch: payload.source_branch.clone().or(existing.source_branch),
        central_path: payload.central_path.clone().or(Some(existing.central_path)),
        target_path: payload.target_path.clone().or(Some(existing.target_path)),
        tags: None,
        notes: None,
        source_root: None,
        source_relative_path: None,
        source_health: None,
        last_scanned_at: None,
        independent_copy: payload.independent_copy.or(Some(existing.independent_copy)),
    };
    validate_skill_payload(&state, &validation_payload)?;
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
    sync_skill_inner(&state, &id, allow_unmanaged_target)
}

fn sync_skill_inner(
    state: &SqliteDbState,
    id: &str,
    allow_unmanaged_target: bool,
) -> Result<Skill, String> {
    let mut skill = store::load_skill(state, id)?.ok_or_else(|| "Skill not found".to_string())?;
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
    let central_candidate = if skill.central_path.trim().is_empty() {
        if skill.independent_copy {
            let suffix = skill.id.chars().take(8).collect::<String>();
            central_root.join(format!("{skill_name}-{suffix}"))
        } else {
            central_root.join(skill_name)
        }
    } else {
        PathBuf::from(&skill.central_path)
    };
    let central_path = resolve_existing_ancestors(&central_candidate)?;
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
        state,
        &PathBuf::from(shellexpand(&skill.target_path)),
        &central_path,
    )?;
    replace_managed_directory(&central_path, &target_path, allow_unmanaged_target)?;
    skill.central_path = central_path.to_string_lossy().to_string();
    skill.content_hash = Some(run_git(&["rev-parse", "HEAD"], Some(&central_path))?);
    skill.status = "ok".into();
    store::save_synced_skill(state, &skill)
}

fn evaluate_skill_health(skill: &Skill) -> (String, Option<String>) {
    let central_path = PathBuf::from(&skill.central_path);
    if !central_path.is_dir() {
        return ("missing".into(), Some("Skill directory is missing".into()));
    }
    if !central_path.join("SKILL.md").is_file() {
        return ("missing".into(), Some("SKILL.md is missing".into()));
    }
    if skill.source_type != "git" {
        return ("ok".into(), None);
    }
    if !central_path.join(".git").is_dir() {
        return (
            "error".into(),
            Some("Git Skill directory is not a Git checkout".into()),
        );
    }
    let current_revision = match run_git(&["rev-parse", "HEAD"], Some(&central_path)) {
        Ok(revision) => revision,
        Err(error) => return ("error".into(), Some(error)),
    };
    if let Err(error) = check_git_remote(&central_path) {
        return (
            "error".into(),
            Some(format!("Git remote check failed: {error}")),
        );
    }
    if skill.content_hash.as_deref() != Some(current_revision.as_str()) {
        return (
            "stale".into(),
            Some("Git revision differs from the last synchronized revision".into()),
        );
    }
    let target_path = PathBuf::from(shellexpand(&skill.target_path));
    if !target_path.is_dir() {
        return (
            "missing".into(),
            Some("Synchronized target directory is missing".into()),
        );
    }
    if !target_path.join(MANAGED_TARGET_MARKER).is_file() {
        return (
            "stale".into(),
            Some("Target directory is no longer managed by Agent Toolbox".into()),
        );
    }
    ("ok".into(), None)
}

#[tauri::command]
pub async fn check_skill_health(
    state: tauri::State<'_, SqliteDbState>,
    ids: Vec<String>,
) -> Result<Vec<Skill>, String> {
    let skills = if ids.is_empty() {
        store::load_skill_list(&state)?
    } else {
        ids.into_iter()
            .map(|id| {
                store::load_skill(&state, &id)?.ok_or_else(|| format!("Skill {id} not found"))
            })
            .collect::<Result<Vec<_>, _>>()?
    };
    let checked = tokio::task::spawn_blocking(move || {
        skills
            .into_iter()
            .map(|mut skill| {
                let (health, message) = evaluate_skill_health(&skill);
                skill.source_health = health;
                skill.health_message = message;
                skill.last_checked_at = Some(chrono::Utc::now().to_rfc3339());
                skill
            })
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|error| error.to_string())?;
    checked
        .into_iter()
        .map(|skill| store::save_synced_skill(&state, &skill))
        .collect()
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

fn normalized_skill_path(path: Option<&str>) -> Option<String> {
    let path = path?.trim();
    if path.is_empty() {
        return None;
    }
    Some(path_key(
        &std::fs::canonicalize(path).unwrap_or_else(|_| PathBuf::from(path)),
    ))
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
) -> SkillTraversalStop {
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        if cancelled() {
            return SkillTraversalStop::Cancelled;
        }
        if directories.len() >= MAX_SKILL_SCAN_CANDIDATES {
            if warnings.len() < 100 {
                warnings.push(format!(
                    "Stopped after finding {MAX_SKILL_SCAN_CANDIDATES} Skills; narrow the scan scope to search additional projects"
                ));
            }
            return SkillTraversalStop::CandidateLimit;
        }
        if visited.len() >= MAX_SKILL_SCAN_DIRECTORIES {
            if warnings.len() < 100 {
                warnings.push(format!(
                    "Stopped after checking {MAX_SKILL_SCAN_DIRECTORIES} directories; narrow the scan roots to search additional projects"
                ));
            }
            return SkillTraversalStop::DirectoryLimit;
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
            if cancelled() {
                return SkillTraversalStop::Cancelled;
            }
            if directories.len() >= MAX_SKILL_SCAN_CANDIDATES {
                if warnings.len() < 100 {
                    warnings.push(format!(
                        "Stopped after finding {MAX_SKILL_SCAN_CANDIDATES} Skills; narrow the scan scope to search additional projects"
                    ));
                }
                return SkillTraversalStop::CandidateLimit;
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
    if directories.len() >= MAX_SKILL_SCAN_CANDIDATES {
        if warnings.len() < 100 {
            warnings.push(format!(
                "Stopped after finding {MAX_SKILL_SCAN_CANDIDATES} Skills; narrow the scan scope to search additional projects"
            ));
        }
        return SkillTraversalStop::CandidateLimit;
    }
    if visited.len() >= MAX_SKILL_SCAN_DIRECTORIES {
        if warnings.len() < 100 {
            warnings.push(format!(
                "Stopped after checking {MAX_SKILL_SCAN_DIRECTORIES} directories; narrow the scan roots to search additional projects"
            ));
        }
        return SkillTraversalStop::DirectoryLimit;
    }
    SkillTraversalStop::Complete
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
    pub roots: Vec<String>,
    pub scanned_directories: usize,
    pub complete: bool,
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

fn skill_scan_roots(state: &SqliteDbState, scope: &SkillScanScope) -> Result<Vec<PathBuf>, String> {
    let mut roots = match scope.mode.as_str() {
        "configured" => configured_skill_roots(state)?,
        "selectedRoots" => {
            if scope.roots.is_empty() {
                return Err("Select at least one scan directory".into());
            }
            scope
                .roots
                .iter()
                .map(|root| {
                    let path = PathBuf::from(shellexpand(root));
                    if !path.is_absolute() {
                        return Err(format!(
                            "Scan directory must be absolute: {}",
                            path.display()
                        ));
                    }
                    std::fs::canonicalize(&path).map_err(|error| {
                        format!("Cannot access scan directory {}: {error}", path.display())
                    })
                })
                .collect::<Result<Vec<_>, _>>()?
        }
        "allProjects" => configured_skill_roots(state)?,
        _ => return Err("Invalid Skill scan scope".into()),
    };
    if scope.mode == "allProjects" {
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
    scanned_directories: usize,
    complete: bool,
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
        roots: roots
            .into_iter()
            .map(|root| root.to_string_lossy().to_string())
            .collect(),
        scanned_directories,
        complete,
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
pub async fn get_skill_target_roots(
    state: tauri::State<'_, SqliteDbState>,
) -> Result<Vec<String>, String> {
    let internal_root = resolve_existing_ancestors(&state.app_dir.join("skills"))?;
    Ok(configured_skill_roots(&state)?
        .into_iter()
        .filter_map(|root| resolve_existing_ancestors(&root).ok())
        .filter(|root| path_key(root) != path_key(&internal_root))
        .map(|root| root.to_string_lossy().to_string())
        .collect())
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
    let existing_skills = store::load_skill_list(&state)?;
    let existing: HashSet<String> = existing_skills
        .iter()
        .map(|skill| skill.name.trim().to_ascii_lowercase())
        .collect();
    let existing_paths: HashSet<String> = existing_skills
        .iter()
        .filter_map(|skill| normalized_skill_path(Some(&skill.central_path)))
        .collect();
    let mut seen = HashSet::new();
    let mut seen_paths = HashSet::new();
    let items = payloads
        .iter()
        .enumerate()
        .map(|(index, payload)| {
            let name = payload.name.trim();
            let normalized = name.to_ascii_lowercase();
            let source_type = payload.source_type.as_deref().unwrap_or("local");
            let path = normalized_skill_path(payload.central_path.as_deref());
            let (status, message) = if name.is_empty() {
                ("invalid", Some("Skill name is required".into()))
            } else if !matches!(source_type, "local" | "git" | "central") {
                (
                    "invalid",
                    Some("Skill source type must be local, git, or central".into()),
                )
            } else if path.as_ref().is_some_and(|path| existing_paths.contains(path)) {
                (
                    "duplicate",
                    Some("A managed Skill already uses this directory".into()),
                )
            } else if path.as_ref().is_some_and(|path| !seen_paths.insert(path.clone())) {
                (
                    "duplicate",
                    Some("Another item in this file uses this directory".into()),
                )
            } else if existing.contains(&normalized) && !payload.independent_copy.unwrap_or(false) {
                (
                    "duplicate",
                    Some("A managed Skill already uses this name; mark it as an independent copy to import both".into()),
                )
            } else if !seen.insert(normalized.clone()) && !payload.independent_copy.unwrap_or(false) {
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
    let mut paths: HashSet<String> = store::load_skill_list(state)?
        .into_iter()
        .filter_map(|skill| normalized_skill_path(Some(&skill.central_path)))
        .collect();
    for payload in &payloads {
        let name = payload.name.trim();
        validate_skill_payload(state, payload)?;
        if let Some(path) = normalized_skill_path(payload.central_path.as_deref()) {
            if !paths.insert(path) {
                return Err(format!(
                    "Skill path already exists: {}",
                    payload.central_path.as_deref().unwrap_or_default()
                ));
            }
        }
        let duplicate_name = !names.insert(name.to_ascii_lowercase());
        if duplicate_name && !payload.independent_copy.unwrap_or(false) {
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
    scope: SkillScanScope,
) -> Result<SkillScanResult, String> {
    let existing = store::load_skill_list(&state)?;
    let roots = skill_scan_roots(&state, &scope)?;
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
        let mut stop = SkillTraversalStop::Complete;
        for root in &worker_roots {
            if token.load(Ordering::Relaxed) {
                stop = SkillTraversalStop::Cancelled;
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
            stop = collect_skill_directories(
                root,
                &mut visited,
                &mut directories,
                &mut warnings,
                0,
                &|| token.load(Ordering::Relaxed),
                &mut progress,
            );
            if stop != SkillTraversalStop::Complete {
                break;
            }
        }
        (directories, warnings, visited.len(), stop)
    })
    .await
    .map_err(|error| error.to_string());
    control.finish(&scan_id);
    let (directories, warnings, scanned_directories, stop) = outcome?;
    if stop == SkillTraversalStop::Cancelled {
        return Err("Scan cancelled".into());
    }
    build_skill_scan_inventory_from_parts(
        existing,
        roots,
        directories,
        warnings,
        scanned_directories,
        stop == SkillTraversalStop::Complete,
    )
}

#[tauri::command]
pub async fn adopt_scanned_skills(
    state: tauri::State<'_, SqliteDbState>,
    paths: Vec<String>,
    scope: SkillScanScope,
    independent_paths: Vec<String>,
) -> Result<Vec<Skill>, String> {
    adopt_scanned_skills_inner(&state, paths, scope, independent_paths)
}

fn adopt_scanned_skills_inner(
    state: &SqliteDbState,
    paths: Vec<String>,
    scope: SkillScanScope,
    independent_paths: Vec<String>,
) -> Result<Vec<Skill>, String> {
    let existing = store::load_skill_list(state)?;
    let roots = skill_scan_roots(state, &scope)?;
    let canonical_roots = roots
        .iter()
        .filter_map(|root| std::fs::canonicalize(root).ok())
        .collect::<Vec<_>>();
    let independent_path_keys = independent_paths
        .into_iter()
        .filter_map(|path| std::fs::canonicalize(path).ok())
        .map(|path| path_key(&path))
        .collect::<HashSet<_>>();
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
    let scan =
        build_skill_scan_inventory_from_parts(existing, roots, directories, Vec::new(), 0, true)?;
    let payloads = scan
        .candidates
        .into_iter()
        .filter_map(|candidate| {
            let independent_copy = candidate.status == "name_conflict"
                && independent_path_keys.contains(&path_key(Path::new(&candidate.absolute_path)));
            if candidate.status != "new" && !independent_copy {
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
                independent_copy: Some(independent_copy),
            })
        })
        .collect();
    import_skill_payloads_transactional(state, payloads)
}

#[cfg(test)]
mod tests {
    use super::{
        adopt_scanned_skills_inner, build_skill_scan_inventory_from_parts,
        collect_skill_directories, collect_skill_package_entries, evaluate_skill_health,
        import_skill_payloads_transactional, inspect_skill_path_inner, is_editable_text_file,
        is_strict_descendant, package_file_path, path_key, replace_managed_directory, run_git,
        should_skip_skill_scan_directory, skill_scan_roots, strip_windows_verbatim_prefix,
        sync_skill_inner, validate_git_source, validate_skill_name, validate_sync_target, Skill,
        SkillScanScope, MANAGED_TARGET_MARKER, MAX_SKILL_SCAN_CANDIDATES,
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

    #[cfg(windows)]
    #[test]
    fn external_command_paths_drop_windows_verbatim_prefixes() {
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\C:\workspace\skills")),
            Path::new(r"C:\workspace\skills")
        );
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\UNC\server\share\skills")),
            Path::new(r"\\server\share\skills")
        );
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
    fn git_targets_must_be_descendants_of_configured_skill_roots() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-target-{}",
            uuid::Uuid::new_v4()
        ));
        let app_dir = root.join("app");
        let target_root = root.join("workspace").join(".agents").join("skills");
        let central = app_dir.join("skills").join("repo-review");
        std::fs::create_dir_all(&target_root).unwrap();
        std::fs::create_dir_all(central.parent().unwrap()).unwrap();
        let state = SqliteDbState::new(&app_dir).unwrap();
        super::save_skill_scan_preferences_inner(
            &state,
            super::SkillScanPreferences {
                roots: vec![target_root.to_string_lossy().to_string()],
            },
        )
        .unwrap();

        assert!(validate_sync_target(&state, &target_root.join("repo-review"), &central).is_ok());
        assert!(validate_sync_target(&state, &root.join("outside"), &central).is_err());

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    #[ignore = "requires access to a public GitHub repository"]
    fn live_git_sync_clones_updates_and_separates_independent_copies() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-live-git-sync-{}",
            uuid::Uuid::new_v4()
        ));
        let app_dir = root.join("app");
        let target_root = root.join("targets");
        std::fs::create_dir_all(&target_root).unwrap();
        let state = SqliteDbState::new(&app_dir).unwrap();
        super::save_skill_scan_preferences_inner(
            &state,
            super::SkillScanPreferences {
                roots: vec![target_root.to_string_lossy().to_string()],
            },
        )
        .unwrap();
        let source_url = "https://github.com/3rdIteration/btcrecover.git";
        let first = store::create_skill(
            &state,
            CreateSkillPayload {
                name: "btcrecover-triage".into(),
                source_type: Some("git".into()),
                source_url: Some(source_url.into()),
                source_branch: Some("master".into()),
                target_path: Some(
                    target_root
                        .join("btcrecover-triage")
                        .to_string_lossy()
                        .to_string(),
                ),
                ..Default::default()
            },
        )
        .unwrap();

        let first_sync = sync_skill_inner(&state, &first.id, false).unwrap();
        assert!(Path::new(&first_sync.central_path).join(".git").is_dir());
        assert!(Path::new(&first_sync.central_path)
            .join("SKILL.md")
            .is_file());
        assert!(Path::new(&first_sync.target_path)
            .join("SKILL.md")
            .is_file());
        assert!(Path::new(&first_sync.target_path)
            .join(MANAGED_TARGET_MARKER)
            .is_file());
        assert!(first_sync.content_hash.is_some());
        assert_eq!(evaluate_skill_health(&first_sync), ("ok".into(), None));

        let updated = sync_skill_inner(&state, &first.id, false).unwrap();
        assert_eq!(updated.central_path, first_sync.central_path);
        assert_eq!(updated.content_hash, first_sync.content_hash);

        let independent = store::create_skill(
            &state,
            CreateSkillPayload {
                name: "btcrecover-triage".into(),
                source_type: Some("git".into()),
                source_url: Some(source_url.into()),
                source_branch: Some("master".into()),
                target_path: Some(
                    target_root
                        .join("btcrecover-triage-copy")
                        .to_string_lossy()
                        .to_string(),
                ),
                independent_copy: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        let independent_sync = sync_skill_inner(&state, &independent.id, false).unwrap();
        assert_ne!(independent_sync.central_path, first_sync.central_path);
        assert_ne!(independent_sync.target_path, first_sync.target_path);
        assert!(Path::new(&independent_sync.target_path)
            .join(MANAGED_TARGET_MARKER)
            .is_file());
        assert_eq!(
            evaluate_skill_health(&independent_sync),
            ("ok".into(), None)
        );

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn scan_candidate_limit_returns_a_warning_and_partial_status() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-candidate-limit-{}",
            uuid::Uuid::new_v4()
        ));
        for index in 0..=MAX_SKILL_SCAN_CANDIDATES {
            let skill = root.join(format!("skill-{index}"));
            std::fs::create_dir_all(&skill).unwrap();
            std::fs::write(skill.join("SKILL.md"), "---\nname: limited\n---").unwrap();
        }
        let mut visited = HashSet::new();
        let mut directories = Vec::new();
        let mut warnings = Vec::new();
        let stop = collect_skill_directories(
            &root,
            &mut visited,
            &mut directories,
            &mut warnings,
            0,
            &|| false,
            &mut |_| {},
        );

        assert_eq!(directories.len(), MAX_SKILL_SCAN_CANDIDATES);
        assert_eq!(stop, super::SkillTraversalStop::CandidateLimit);
        assert!(warnings
            .iter()
            .any(|warning| warning.contains("Stopped after finding")));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn scanned_name_conflicts_can_be_adopted_only_as_independent_copies() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-name-conflict-{}",
            uuid::Uuid::new_v4()
        ));
        let existing_path = root.join("existing");
        let scanned_path = root.join("scanned");
        std::fs::create_dir_all(&existing_path).unwrap();
        std::fs::create_dir_all(&scanned_path).unwrap();
        std::fs::write(scanned_path.join("SKILL.md"), "---\nname: review\n---").unwrap();
        let existing = Skill {
            name: "review".into(),
            central_path: existing_path.to_string_lossy().to_string(),
            ..Default::default()
        };

        let result = build_skill_scan_inventory_from_parts(
            vec![existing],
            vec![root.clone()],
            vec![scanned_path],
            Vec::new(),
            2,
            true,
        )
        .unwrap();

        assert_eq!(result.candidates[0].status, "name_conflict");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn selected_project_scan_adopts_same_name_as_an_independent_copy() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-selected-project-adopt-{}",
            uuid::Uuid::new_v4()
        ));
        let app_dir = root.join("app");
        let project_root = root.join("project");
        let existing_path = root.join("already-managed");
        let scanned_path = project_root
            .join(".agents")
            .join("skills")
            .join("project-review");
        std::fs::create_dir_all(&existing_path).unwrap();
        std::fs::create_dir_all(&scanned_path).unwrap();
        std::fs::write(
            scanned_path.join("SKILL.md"),
            "---\nname: project-review\ndescription: project copy\n---",
        )
        .unwrap();
        let state = SqliteDbState::new(&app_dir).unwrap();
        store::create_skill(
            &state,
            CreateSkillPayload {
                name: "project-review".into(),
                central_path: Some(existing_path.to_string_lossy().to_string()),
                target_path: Some(existing_path.to_string_lossy().to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        let scope = SkillScanScope {
            mode: "selectedRoots".into(),
            roots: vec![project_root.to_string_lossy().to_string()],
        };
        let selected_path = scanned_path.to_string_lossy().to_string();

        let skipped = adopt_scanned_skills_inner(
            &state,
            vec![selected_path.clone()],
            scope.clone(),
            Vec::new(),
        )
        .unwrap();
        assert!(skipped.is_empty());

        let adopted = adopt_scanned_skills_inner(
            &state,
            vec![selected_path.clone()],
            scope,
            vec![selected_path],
        )
        .unwrap();
        assert_eq!(adopted.len(), 1);
        assert!(adopted[0].independent_copy);
        assert_eq!(
            path_key(Path::new(&adopted[0].central_path)),
            path_key(&scanned_path)
        );
        assert_eq!(store::load_skill_list(&state).unwrap().len(), 2);

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn health_check_reports_missing_skill_file() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-health-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let skill = Skill {
            central_path: root.to_string_lossy().to_string(),
            ..Default::default()
        };

        let (health, message) = evaluate_skill_health(&skill);
        assert_eq!(health, "missing");
        assert_eq!(message.as_deref(), Some("SKILL.md is missing"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    #[ignore = "takes about 10 seconds to exercise the Git remote timeout"]
    fn live_health_check_times_out_without_blocking_later_checks() {
        use std::net::TcpListener;
        use std::thread;
        use std::time::{Duration, Instant};

        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-health-timeout-{}",
            uuid::Uuid::new_v4()
        ));
        let checkout = root.join("checkout");
        let target = root.join("target");
        std::fs::create_dir_all(&checkout).unwrap();
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(checkout.join("SKILL.md"), "---\nname: timeout-check\n---").unwrap();
        std::fs::write(target.join(MANAGED_TARGET_MARKER), "managed").unwrap();
        run_git(&["init"], Some(&checkout)).unwrap();
        run_git(
            &["config", "user.name", "Agent Toolbox Test"],
            Some(&checkout),
        )
        .unwrap();
        run_git(
            &["config", "user.email", "agent-toolbox@example.invalid"],
            Some(&checkout),
        )
        .unwrap();
        run_git(&["add", "SKILL.md"], Some(&checkout)).unwrap();
        run_git(&["commit", "-m", "test fixture"], Some(&checkout)).unwrap();
        let revision = run_git(&["rev-parse", "HEAD"], Some(&checkout)).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        thread::spawn(move || {
            if let Ok((_stream, _peer)) = listener.accept() {
                thread::sleep(Duration::from_secs(30));
            }
        });
        run_git(
            &[
                "remote",
                "add",
                "origin",
                &format!("http://{address}/never-responds.git"),
            ],
            Some(&checkout),
        )
        .unwrap();

        let git_skill = Skill {
            name: "timeout-check".into(),
            source_type: "git".into(),
            central_path: checkout.to_string_lossy().to_string(),
            target_path: target.to_string_lossy().to_string(),
            content_hash: Some(revision),
            ..Default::default()
        };
        let started = Instant::now();
        let (health, message) = evaluate_skill_health(&git_skill);
        let elapsed = started.elapsed();
        assert_eq!(health, "error");
        assert!(
            message
                .as_deref()
                .is_some_and(|message| message.contains("timed out after 10 seconds")),
            "unexpected health message after {elapsed:?}: {message:?}"
        );
        assert!(elapsed >= Duration::from_secs(9));
        assert!(elapsed < Duration::from_secs(15));

        let local_skill = Skill {
            name: "local-check".into(),
            central_path: checkout.to_string_lossy().to_string(),
            ..Default::default()
        };
        assert_eq!(evaluate_skill_health(&local_skill), ("ok".into(), None));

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

        let scoped = skill_scan_roots(&state, &SkillScanScope::default()).unwrap();
        let all_projects = skill_scan_roots(
            &state,
            &SkillScanScope {
                mode: "allProjects".into(),
                roots: Vec::new(),
            },
        )
        .unwrap();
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
