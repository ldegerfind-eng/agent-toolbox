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
use std::time::Duration;

const MANAGED_TARGET_MARKER: &str = ".agent-toolbox-managed";
const MAX_SKILL_SCAN_DIRECTORIES: usize = 100_000;
const MAX_SKILL_SCAN_CANDIDATES: usize = 5_000;
const MAX_SKILL_FILE_SIZE: u64 = 1_048_576;
const MAX_SKILL_ADOPTION_PATHS: usize = 5_000;
const GIT_LOCAL_TIMEOUT: Duration = Duration::from_secs(15);
const GIT_NETWORK_TIMEOUT: Duration = Duration::from_secs(120);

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
enum SkillScanRootKind {
    ProjectCollection,
    DirectSkillCollection,
}

#[derive(Debug, Clone)]
struct SkillScanRoot {
    path: PathBuf,
    kind: SkillScanRootKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SkillTraversalStop {
    Complete,
    Cancelled,
    CandidateLimit,
    DirectoryLimit,
}

fn run_git(args: &[&str], current_dir: Option<&Path>) -> Result<String, String> {
    let timeout = if args
        .first()
        .is_some_and(|command| matches!(*command, "clone" | "fetch" | "pull" | "ls-remote"))
    {
        GIT_NETWORK_TIMEOUT
    } else {
        GIT_LOCAL_TIMEOUT
    };
    run_git_with_timeout(args, current_dir, timeout)
}

fn run_git_with_timeout(
    args: &[&str],
    current_dir: Option<&Path>,
    timeout: Duration,
) -> Result<String, String> {
    use std::io::Read;
    use std::process::Stdio;
    use std::time::Instant;

    let mut command = std::process::Command::new("git");
    #[cfg(windows)]
    command.args(["-c", "core.longpaths=true"]);
    command.args(args);
    if let Some(dir) = current_dir {
        command.current_dir(dir);
    }
    let mut child = command
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to run git: {e}"))?;

    let stdout = child.stdout.take().expect("Git stdout is piped");
    let stderr = child.stderr.take().expect("Git stderr is piped");
    let stdout_reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = std::io::BufReader::new(stdout).read_to_end(&mut bytes);
        bytes
    });
    let stderr_reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = std::io::BufReader::new(stderr).read_to_end(&mut bytes);
        bytes
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_reader.join();
            let _ = stderr_reader.join();
            return Err(format!(
                "Git {} timed out after {} seconds",
                args.first().copied().unwrap_or("command"),
                timeout.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let stdout = stdout_reader
        .join()
        .map_err(|_| "Failed to collect Git stdout".to_string())?;
    let stderr = stderr_reader
        .join()
        .map_err(|_| "Failed to collect Git stderr".to_string())?;
    if status.success() {
        Ok(String::from_utf8_lossy(&stdout).trim().to_string())
    } else {
        let message = String::from_utf8_lossy(&stderr).trim().to_string();
        Err(if message.is_empty() {
            format!(
                "Git {} failed with status {status}",
                args.first().copied().unwrap_or("command")
            )
        } else {
            message
        })
    }
}

fn check_git_remote_branch(current_dir: &Path, branch: &str) -> Result<String, String> {
    let reference = format!("refs/heads/{branch}");
    let output = run_git_with_timeout(
        &["ls-remote", "--exit-code", "origin", &reference],
        Some(current_dir),
        Duration::from_secs(10),
    )
    .map_err(|error| {
        if error.contains("timed out") {
            "Git remote check timed out after 10 seconds".to_string()
        } else {
            format!("Git remote branch {branch} is unavailable or was deleted: {error}")
        }
    })?;
    output
        .split_whitespace()
        .next()
        .filter(|revision| !revision.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("Git remote branch {branch} returned no revision"))
}

fn copy_directory_contents(source: &Path, target: &Path) -> Result<(), String> {
    std::fs::create_dir_all(target).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(source).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let destination = target.join(entry.file_name());
        let file_type = entry.file_type().map_err(|error| error.to_string())?;
        if is_file_link(&path, file_type.is_symlink()) {
            return Err(format!(
                "Refusing to copy linked or reparse-point entry: {}",
                path.display()
            ));
        }
        if path.file_name().is_some_and(|name| name == ".git") {
            continue;
        }
        if file_type.is_dir() {
            copy_directory_contents(&path, &destination)?;
        } else if file_type.is_file() {
            std::fs::copy(&path, &destination).map_err(|e| e.to_string())?;
        } else {
            return Err(format!(
                "Refusing to copy non-file entry: {}",
                path.display()
            ));
        }
    }
    Ok(())
}

#[cfg(windows)]
fn is_file_link(path: &Path, is_symlink: bool) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    is_symlink
        || std::fs::symlink_metadata(path)
            .map(|metadata| metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
            .unwrap_or(true)
}

#[cfg(not(windows))]
fn is_file_link(_path: &Path, is_symlink: bool) -> bool {
    is_symlink
}

fn validate_skill_display_name(name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Skill name is required".into());
    }
    if trimmed.chars().any(char::is_control) {
        return Err("Skill name cannot contain control characters".into());
    }
    Ok(())
}

fn git_central_path(central_root: &Path, skill_id: &str) -> Result<PathBuf, String> {
    let skill_id =
        uuid::Uuid::parse_str(skill_id).map_err(|_| "Skill ID is invalid".to_string())?;
    Ok(central_root.join(format!("git-{skill_id}")))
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

fn normalize_git_remote_url(value: &str) -> Result<String, String> {
    let value = value.trim();
    let value = if let Some((authority, path)) = value.split_once(':') {
        if authority.contains('@') && !authority.contains('/') {
            format!("ssh://{authority}/{path}")
        } else {
            value.to_string()
        }
    } else {
        value.to_string()
    };
    let mut url = url::Url::parse(&value).map_err(|_| "Git remote URL is invalid".to_string())?;
    url.set_query(None);
    url.set_fragment(None);
    if matches!(
        (url.scheme(), url.port()),
        ("https", Some(443)) | ("ssh", Some(22))
    ) {
        let _ = url.set_port(None);
    }
    let normalized_path = url
        .path()
        .trim_end_matches('/')
        .strip_suffix(".git")
        .unwrap_or_else(|| url.path().trim_end_matches('/'))
        .to_string();
    url.set_path(&normalized_path);
    Ok(url.to_string().trim_end_matches('/').to_string())
}

fn validate_checkout_remote(current_dir: &Path, source_url: &str) -> Result<(), String> {
    let recorded = normalize_git_remote_url(source_url)?;
    let actual = run_git(&["config", "--get", "remote.origin.url"], Some(current_dir))?;
    if normalize_git_remote_url(&actual)? != recorded {
        return Err("Git checkout remote.origin.url does not match the recorded source URL".into());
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
    let path = path_key(path).replace('\\', "/");
    let root = path_key(root).replace('\\', "/");
    path.starts_with(&format!("{root}/"))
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
    validate_skill_display_name(&payload.name)?;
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
    let central_path = central_root.join("git-pending-validation");
    validate_sync_target(state, Path::new(&shellexpand(target_path)), &central_path)?;
    Ok(())
}

fn validate_existing_git_checkout_update(
    existing: &Skill,
    payload: &CreateSkillPayload,
) -> Result<(), String> {
    if payload.source_type.as_deref() != Some("git") {
        return Ok(());
    }
    let checkout = PathBuf::from(shellexpand(
        payload.central_path.as_deref().unwrap_or_default(),
    ));
    if !checkout.join(".git").is_dir() {
        return Ok(());
    }
    let source_url = payload
        .source_url
        .as_deref()
        .ok_or("Git source URL is required")?;
    if existing.source_url.as_deref() == Some(source_url) {
        return validate_checkout_remote(&checkout, source_url);
    }
    validate_checkout_remote(&checkout, source_url).map_err(|error| {
        format!(
            "Cannot change Git source URL for an existing checkout unless its origin already matches the new URL: {error}"
        )
    })
}

struct ManagedDirectoryActivation {
    target: PathBuf,
    backup: Option<PathBuf>,
}

impl ManagedDirectoryActivation {
    fn commit(self) -> Result<(), String> {
        if let Some(backup) = self.backup {
            std::fs::remove_dir_all(&backup)
                .map_err(|error| format!("Failed to remove synchronization backup: {error}"))?;
        }
        Ok(())
    }

    fn rollback(self) -> Result<(), String> {
        if self.target.exists() {
            std::fs::remove_dir_all(&self.target)
                .map_err(|error| format!("Failed to remove activated Skill during rollback: {error}"))?;
        }
        if let Some(backup) = self.backup {
            std::fs::rename(&backup, &self.target)
                .map_err(|error| format!("Failed to restore synchronization backup: {error}"))?;
        }
        Ok(())
    }
}

fn activate_managed_directory(
    source: &Path,
    target: &Path,
    allow_unmanaged: bool,
) -> Result<ManagedDirectoryActivation, String> {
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

    if let Err(error) = copy_directory_contents(source, &staging) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(error);
    }
    if let Err(error) = std::fs::write(
        staging.join(MANAGED_TARGET_MARKER),
        b"managed by Agent Toolbox\n",
    ) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(error.to_string());
    }

    let backup = if target.exists() {
        std::fs::rename(target, &backup)
            .map_err(|error| format!("Failed to back up target: {error}"))?;
        Some(backup)
    } else {
        None
    };
    if let Err(error) = std::fs::rename(&staging, target) {
        if let Some(backup) = &backup {
            let _ = std::fs::rename(backup, target);
        }
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("Failed to activate synchronized Skill: {error}"));
    }
    Ok(ManagedDirectoryActivation {
        target: target.to_path_buf(),
        backup,
    })
}

#[cfg(test)]
fn replace_managed_directory(
    source: &Path,
    target: &Path,
    allow_unmanaged: bool,
) -> Result<(), String> {
    activate_managed_directory(source, target, allow_unmanaged)?.commit()
}

fn read_safe_skill_file(file: &Path) -> Result<String, String> {
    let metadata = std::fs::symlink_metadata(&file)
        .map_err(|error| format!("Cannot access SKILL.md: {error}"))?;
    if !metadata.is_file() || is_file_link(&file, metadata.file_type().is_symlink()) {
        return Err("SKILL.md must be a regular file, not a link or reparse point".into());
    }
    if metadata.len() > MAX_SKILL_FILE_SIZE {
        return Err("SKILL.md exceeds 1 MiB".into());
    }
    std::fs::read_to_string(&file).map_err(|error| format!("SKILL.md must be valid UTF-8: {error}"))
}

fn validate_safe_skill_file(root: &Path) -> Result<(), String> {
    read_safe_skill_file(&root.join("SKILL.md")).map(|_| ())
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
    read_skill_package_file_inner(&state, &id, "SKILL.md")
}

#[tauri::command]
pub async fn write_skill_file(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
    content: String,
) -> Result<Skill, String> {
    write_skill_package_file_inner(&state, &id, "SKILL.md", content)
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
    let recorded_root = PathBuf::from(shellexpand(&skill.central_path));
    let recorded_metadata = std::fs::symlink_metadata(&recorded_root)
        .map_err(|error| format!("Cannot access Skill directory: {error}"))?;
    if !recorded_metadata.is_dir()
        || is_file_link(&recorded_root, recorded_metadata.file_type().is_symlink())
    {
        return Err("Skill path is not a regular directory".into());
    }
    let root = std::fs::canonicalize(&recorded_root)
        .map_err(|error| format!("Cannot access Skill directory: {error}"))?;
    if skill.source_type == "git" {
        let central_root = resolve_existing_ancestors(&state.app_dir.join("skills"))?;
        let expected = resolve_existing_ancestors(&git_central_path(&central_root, &skill.id)?)?;
        if path_key(&root) != path_key(&expected) {
            return Err("Git Skill path does not match its managed checkout".into());
        }
    } else if path_key(&root) != path_key(&local_skill_package_root(&skill)?) {
        return Err("Skill package path no longer matches its recorded source".into());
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
    let metadata = std::fs::symlink_metadata(&path)
        .map_err(|error| format!("Cannot access Skill package file: {error}"))?;
    if !metadata.is_file() || is_file_link(&path, metadata.file_type().is_symlink()) {
        return Err("Skill package file is not a regular file".into());
    }
    Ok(path)
}

fn read_skill_package_file_inner(
    state: &SqliteDbState,
    id: &str,
    relative_path: &str,
) -> Result<String, String> {
    let root = skill_package_root(state, id)?;
    let path = package_file_path(&root, relative_path)?;
    if !is_editable_text_file(&path) {
        return Err("Skill package file is not an editable text file".into());
    }
    let metadata = std::fs::symlink_metadata(&path).map_err(|error| error.to_string())?;
    if metadata.len() > MAX_SKILL_FILE_SIZE {
        return Err("Skill package file is too large to edit".into());
    }
    std::fs::read_to_string(&path)
        .map_err(|error| format!("Failed to read {}: {error}", path.display()))
}

fn write_skill_package_file_inner(
    state: &SqliteDbState,
    id: &str,
    relative_path: &str,
    content: String,
) -> Result<Skill, String> {
    if content.len() as u64 > MAX_SKILL_FILE_SIZE {
        return Err("Skill package file is too large to write".into());
    }
    let root = skill_package_root(state, id)?;
    let path = package_file_path(&root, relative_path)?;
    if !is_editable_text_file(&path) {
        return Err("Skill package file is not an editable text file".into());
    }
    std::fs::write(&path, content)
        .map_err(|error| format!("Failed to write {}: {error}", path.display()))?;
    let skill = store::load_skill(state, id)?.ok_or_else(|| "Skill not found".to_string())?;
    store::save_synced_skill(state, &skill)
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
    read_skill_package_file_inner(&state, &id, &path)
}

#[tauri::command]
pub async fn write_skill_package_file(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
    path: String,
    content: String,
) -> Result<Skill, String> {
    write_skill_package_file_inner(&state, &id, &path, content)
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
        name: payload
            .name
            .clone()
            .unwrap_or_else(|| existing.name.clone()),
        description: None,
        source_type: Some(
            payload
                .source_type
                .clone()
                .unwrap_or_else(|| existing.source_type.clone()),
        ),
        source_url: payload.source_url.clone().or(existing.source_url.clone()),
        source_branch: payload
            .source_branch
            .clone()
            .or(existing.source_branch.clone()),
        central_path: payload
            .central_path
            .clone()
            .or(Some(existing.central_path.clone())),
        target_path: payload
            .target_path
            .clone()
            .or(Some(existing.target_path.clone())),
        tags: None,
        notes: None,
        source_root: None,
        source_relative_path: None,
        source_health: None,
        last_scanned_at: None,
        independent_copy: payload.independent_copy.or(Some(existing.independent_copy)),
    };
    validate_skill_payload(&state, &validation_payload)?;
    validate_existing_git_checkout_update(&existing, &validation_payload)?;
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
pub async fn delete_skills(
    state: tauri::State<'_, SqliteDbState>,
    ids: Vec<String>,
) -> Result<Vec<String>, String> {
    store::delete_skills(&state, &ids)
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

    validate_skill_display_name(&skill.name)?;
    let source_url = skill
        .source_url
        .as_deref()
        .ok_or("Git source URL is required")?;
    let branch = skill.source_branch.as_deref().unwrap_or("main");
    validate_git_source(source_url, branch)?;
    let central_root = resolve_existing_ancestors(&state.app_dir.join("skills"))?;
    let central_candidate = if skill.central_path.trim().is_empty() {
        git_central_path(&central_root, &skill.id)?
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
        validate_checkout_remote(&central_path, source_url)?;
        let dirty = run_git(&["status", "--porcelain"], Some(&central_path))?;
        if !dirty.is_empty() {
            return Err(
                "Git Skill checkout has local changes; commit or discard them before synchronizing"
                    .into(),
            );
        }
        let remote_reference = format!("+refs/heads/{branch}:refs/remotes/origin/{branch}");
        run_git(
            &["fetch", "origin", remote_reference.as_str()],
            Some(&central_path),
        )?;
        let remote_branch = format!("origin/{branch}");
        run_git(
            &["checkout", "-B", branch, remote_branch.as_str()],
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

    validate_safe_skill_file(&central_path)?;
    if skill.target_path.trim().is_empty() {
        return Err("Target path is required".into());
    }
    let target_path = validate_sync_target(
        state,
        &PathBuf::from(shellexpand(&skill.target_path)),
        &central_path,
    )?;
    skill.central_path = central_path.to_string_lossy().to_string();
    skill.content_hash = Some(run_git(&["rev-parse", "HEAD"], Some(&central_path))?);
    skill.status = "ok".into();
    let activation = activate_managed_directory(
        &central_path,
        &target_path,
        allow_unmanaged_target,
    )?;
    match store::save_synced_skill(state, &skill) {
        Ok(saved) => {
            activation.commit()?;
            Ok(saved)
        }
        Err(error) => match activation.rollback() {
            Ok(()) => Err(error),
            Err(rollback_error) => Err(format!(
                "{error}; additionally failed to restore the previous synchronized target: {rollback_error}"
            )),
        },
    }
}

fn evaluate_skill_health(skill: &Skill) -> (String, Option<String>) {
    let central_path = PathBuf::from(&skill.central_path);
    if !central_path.is_dir() {
        return ("missing".into(), Some("Skill directory is missing".into()));
    }
    if let Err(error) = validate_safe_skill_file(&central_path) {
        if !central_path.join("SKILL.md").exists() {
            return ("missing".into(), Some("SKILL.md is missing".into()));
        }
        return ("error".into(), Some(error));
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
    let source_url = match skill.source_url.as_deref() {
        Some(source_url) => source_url,
        None => return ("error".into(), Some("Git source URL is missing".into())),
    };
    if let Err(error) = validate_checkout_remote(&central_path, source_url) {
        return ("error".into(), Some(error));
    }
    let current_revision = match run_git(&["rev-parse", "HEAD"], Some(&central_path)) {
        Ok(revision) => revision,
        Err(error) => return ("error".into(), Some(error)),
    };
    match run_git(&["status", "--porcelain"], Some(&central_path)) {
        Ok(status) if !status.is_empty() => {
            return (
                "stale".into(),
                Some("Git working tree has local changes and needs synchronization".into()),
            )
        }
        Ok(_) => {}
        Err(error) => return ("error".into(), Some(error)),
    }
    if skill.content_hash.as_deref() != Some(current_revision.as_str()) {
        return (
            "stale".into(),
            Some("Git revision differs from the last synchronized revision".into()),
        );
    }
    let branch = skill.source_branch.as_deref().unwrap_or("main");
    let remote_revision = match check_git_remote_branch(&central_path, branch) {
        Ok(revision) => revision,
        Err(error) => return ("error".into(), Some(error)),
    };
    if remote_revision != current_revision {
        return (
            "stale".into(),
            Some(format!(
                "Git remote branch {branch} has advanced or diverged from the local checkout"
            )),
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

fn local_skill_package_root(skill: &Skill) -> Result<PathBuf, String> {
    let central_path = skill.central_path.trim();
    if central_path.is_empty() {
        return Err("Skill package path is missing".into());
    }
    let source_root = skill
        .source_root
        .as_deref()
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .ok_or("Skill source root is missing")?;
    let source_relative_path = skill
        .source_relative_path
        .as_deref()
        .map(str::trim)
        .ok_or("Skill source relative path is missing")?;
    let relative_path = Path::new(source_relative_path);
    if relative_path.as_os_str().is_empty()
        || relative_path.is_absolute()
        || relative_path
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err("Skill source relative path is invalid".into());
    }

    let central_path = resolve_existing_ancestors(&PathBuf::from(shellexpand(central_path)))?;
    let source_root = resolve_existing_ancestors(&PathBuf::from(shellexpand(source_root)))?;
    let package_root = resolve_existing_ancestors(&source_root.join(relative_path))?;
    if !is_strict_descendant(&package_root, &source_root) {
        return Err("Skill package path must stay within its recorded source root".into());
    }
    if path_key(&central_path) != path_key(&package_root) {
        return Err("Skill package path no longer matches its recorded source".into());
    }
    Ok(package_root)
}

fn missing_local_skill_can_remove_index(skill: &Skill) -> Result<bool, String> {
    let package_root = local_skill_package_root(skill)?;
    match std::fs::symlink_metadata(&package_root) {
        Ok(metadata) if metadata.is_dir() => Ok(false),
        Ok(_) => Err("Skill package path is not a directory".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(format!("Cannot verify Skill package path: {error}")),
    }
}

#[derive(Debug, Clone)]
struct SkillHealthUpdate {
    skill: Skill,
    remove_index: bool,
}

fn normalize_existing_skill_directory(path: &str) -> Option<PathBuf> {
    let path = PathBuf::from(shellexpand(path));
    path.is_dir()
        .then(|| resolve_existing_ancestors(&path).ok())
        .flatten()
}

fn evaluate_skill_health_update(mut skill: Skill) -> SkillHealthUpdate {
    if let Some(central_path) = normalize_existing_skill_directory(&skill.central_path) {
        skill.central_path = central_path.to_string_lossy().to_string();
    }

    let (mut health, mut message) = evaluate_skill_health(&skill);
    let source_identity = if matches!(skill.source_type.as_str(), "local" | "central") {
        local_skill_package_root(&skill)
    } else {
        Ok(PathBuf::new())
    };
    if health != "ok" {
        if let Err(error) = &source_identity {
            health = "error".into();
            message = Some(error.clone());
        }
    }
    skill.source_health = health;
    skill.health_message = message;

    let remove_index = if matches!(skill.source_type.as_str(), "local" | "central")
        && source_identity.is_ok()
        && !Path::new(&skill.central_path).is_dir()
    {
        match missing_local_skill_can_remove_index(&skill) {
            Ok(remove_index) => remove_index,
            Err(message) => {
                skill.source_health = "error".into();
                skill.health_message = Some(message);
                false
            }
        }
    } else {
        false
    };
    skill.last_checked_at = Some(chrono::Utc::now().to_rfc3339());
    SkillHealthUpdate {
        skill,
        remove_index,
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillHealthCheckResult {
    pub checked: Vec<Skill>,
    pub removed_ids: Vec<String>,
}

#[tauri::command]
pub async fn check_skill_health(
    state: tauri::State<'_, SqliteDbState>,
    ids: Vec<String>,
) -> Result<SkillHealthCheckResult, String> {
    let skills = if ids.is_empty() {
        store::load_skill_list(&state)?
    } else {
        ids.into_iter()
            .map(|id| {
                store::load_skill(&state, &id)?.ok_or_else(|| format!("Skill {id} not found"))
            })
            .collect::<Result<Vec<_>, _>>()?
    };
    let updates = tokio::task::spawn_blocking(move || {
        skills
            .into_iter()
            .map(evaluate_skill_health_update)
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|error| error.to_string())?;
    let removed_ids = updates
        .iter()
        .filter(|update| update.remove_index)
        .map(|update| update.skill.id.clone())
        .collect::<Vec<_>>();
    let checked = updates
        .into_iter()
        .filter(|update| !update.remove_index)
        .map(|update| update.skill)
        .collect::<Vec<_>>();
    let checked = store::save_skill_health_sync(&state, checked, &removed_ids)?;

    Ok(SkillHealthCheckResult {
        checked,
        removed_ids,
    })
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
        roots: clean_string_vec(preferences.roots)
            .into_iter()
            .map(|root| {
                normalize_skill_scan_root(&PathBuf::from(shellexpand(&root)))
                    .map(|path| path.to_string_lossy().to_string())
            })
            .collect::<Result<Vec<_>, _>>()?,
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

fn normalize_skill_scan_root(path: &Path) -> Result<PathBuf, String> {
    let path = normalize_absolute_path(path)?;
    match std::fs::canonicalize(&path) {
        Ok(path) => normalize_absolute_path(&strip_windows_verbatim_prefix(&path)),
        Err(_) => Ok(path),
    }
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

fn parse_skill_md(path: &Path) -> Result<SkillFileMetadata, String> {
    let text = read_safe_skill_file(path)?;
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return Ok(SkillFileMetadata::default());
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
    Ok(metadata)
}

fn project_root_for_scanned_skill(scan_root: &Path, directory: &Path) -> Result<PathBuf, String> {
    let scan_root = resolve_existing_ancestors(scan_root)?;
    let directory = resolve_existing_ancestors(directory)?;
    let relative_path = directory.strip_prefix(&scan_root).map_err(|_| {
        format!(
            "Skill is outside its scan root: {} (scan root: {})",
            directory.display(),
            scan_root.display()
        )
    })?;
    let project_name = relative_path.components().next().ok_or_else(|| {
        format!(
            "Cannot determine a first-level project directory for Skill: {}",
            directory.display()
        )
    })?;
    if !matches!(project_name, std::path::Component::Normal(_)) {
        return Err(format!(
            "Cannot determine a first-level project directory for Skill: {}",
            directory.display()
        ));
    }

    Ok(scan_root.join(project_name.as_os_str()))
}

fn should_skip_skill_scan_directory(name: &str) -> bool {
    let normalized = name.to_ascii_lowercase();
    if matches!(
        normalized.as_str(),
        "$recycle.bin"
            | "system volume information"
            | "config.msi"
            | "perflogs"
            | "inteloptanedata"
            | "codexsandboxoffline"
            | "windows"
            | "recovery"
            | "node_modules"
            | "target"
            | "dist"
            | "build"
            | "out"
            | "coverage"
            | ".cache"
            | "tmp"
            | "temp"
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
            let skill_file = path.join("SKILL.md");
            match std::fs::symlink_metadata(&skill_file) {
                Ok(_) => match read_safe_skill_file(&skill_file) {
                    Ok(_) => directories.push(path),
                    Err(error) => {
                        if warnings.len() < 100 {
                            warnings.push(format!(
                                "Ignored unsafe Skill at {}: {error}",
                                path.display()
                            ));
                        }
                    }
                },
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => pending.push(path),
                Err(error) => {
                    if warnings.len() < 100 {
                        warnings.push(format!(
                            "Cannot inspect Skill file in {}: {error}",
                            path.display()
                        ));
                    }
                }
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

fn append_scanned_skill_directories(
    directories: &mut Vec<PathBuf>,
    warnings: &mut Vec<String>,
    discovered: Vec<PathBuf>,
) -> bool {
    let remaining = MAX_SKILL_SCAN_CANDIDATES.saturating_sub(directories.len());
    let reached_limit = discovered.len() > remaining;
    directories.extend(discovered.into_iter().take(remaining));
    if reached_limit && warnings.len() < 100 {
        warnings.push(format!(
            "Stopped after finding {MAX_SKILL_SCAN_CANDIDATES} Skills; narrow the scan scope to search additional projects"
        ));
    }
    reached_limit
}

fn is_user_level_skill_collection_root(root: &Path) -> bool {
    let parts = root
        .components()
        .filter_map(|component| match component {
            std::path::Component::Normal(value) => value.to_str().map(str::to_ascii_lowercase),
            _ => None,
        })
        .collect::<Vec<_>>();
    let Some(home_index) = parts
        .iter()
        .rposition(|part| matches!(part.as_str(), "users" | "home"))
    else {
        return false;
    };
    if home_index != 0 {
        return false;
    }
    let Some((_, tail)) = parts[home_index + 1..].split_first() else {
        return false;
    };
    if tail.len() < 2 {
        return false;
    }
    let skills = &tail[tail.len() - 1];
    let client = &tail[tail.len() - 2];
    if skills != "skills"
        || !matches!(
            client.as_str(),
            ".agents"
                | ".claude"
                | ".codex"
                | ".cursor"
                | ".wanlaicode"
                | "wanlaicode"
                | "opencode"
        )
    {
        return false;
    }

    match &tail[..tail.len() - 2] {
        [] => true,
        [container] => matches!(container.as_str(), ".config" | "appdata" | "roaming"),
        [first, second] => first == "appdata" && second == "roaming",
        _ => false,
    }
}

fn is_project_skill_collection_root(root: &Path) -> bool {
    if !root
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("skills"))
    {
        return false;
    }

    let Some(client_directory) = root.parent() else {
        return false;
    };
    let Some(client_name) = client_directory.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if matches!(
        client_name.to_ascii_lowercase().as_str(),
        ".agents" | ".claude" | ".codex" | ".cursor" | ".wanlaicode" | ".opencode" | "wanlaicode"
    ) {
        return true;
    }

    client_name.eq_ignore_ascii_case("opencode")
        && client_directory
            .parent()
            .and_then(|directory| directory.file_name())
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case(".config"))
}

fn project_root_for_direct_skill_collection(root: &Path) -> PathBuf {
    if is_project_skill_collection_root(root) {
        let client_directory = root
            .parent()
            .expect("known Skill collection has a client directory");
        if client_directory
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("opencode"))
        {
            return client_directory
                .parent()
                .and_then(|directory| directory.parent())
                .unwrap_or(root)
                .to_path_buf();
        }
        return client_directory.parent().unwrap_or(root).to_path_buf();
    }

    // A direct root named `skills` is a container, not a project name. This
    // also gives application and user-level collections a stable real parent.
    if root
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("skills"))
    {
        return root.parent().unwrap_or(root).to_path_buf();
    }

    root.to_path_buf()
}

fn skill_scan_root_kind(state: &SqliteDbState, root: &Path) -> SkillScanRootKind {
    let is_default_root = default_skill_roots(state).iter().any(|default_root| {
        normalize_skill_scan_root(default_root)
            .is_ok_and(|default_root| path_key(&default_root) == path_key(root))
    });
    if is_default_root
        || is_project_skill_collection_root(root)
        || is_user_level_skill_collection_root(root)
    {
        SkillScanRootKind::DirectSkillCollection
    } else {
        SkillScanRootKind::ProjectCollection
    }
}

fn should_skip_scan_root_project_directory(name: &str) -> bool {
    name.starts_with('.') || should_skip_skill_scan_directory(name)
}

fn collect_project_directories_with_limit(
    scan_root: &Path,
    limit: usize,
) -> Result<(Vec<PathBuf>, usize, bool), String> {
    let mut projects = Vec::new();
    let mut inspected = 0usize;
    for entry in std::fs::read_dir(scan_root).map_err(|error| error.to_string())? {
        if inspected >= limit {
            return Ok((projects, inspected, true));
        }
        inspected += 1;
        let Ok(entry) = entry else {
            continue;
        };
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().to_string();
        if !file_type.is_dir()
            || should_skip_scan_root_project_directory(&name)
            || is_directory_link(&entry.path(), file_type.is_symlink())
        {
            continue;
        }
        projects.push(entry.path());
    }
    Ok((projects, inspected, false))
}

fn collect_scanned_skill_directories(
    scan_root: &Path,
    kind: SkillScanRootKind,
    visited: &mut HashSet<PathBuf>,
    directories: &mut Vec<PathBuf>,
    warnings: &mut Vec<String>,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(&Path),
) -> SkillTraversalStop {
    if kind == SkillScanRootKind::DirectSkillCollection {
        let mut discovered = Vec::new();
        let stop = collect_skill_directories(
            scan_root,
            visited,
            &mut discovered,
            warnings,
            0,
            cancelled,
            progress,
        );
        if append_scanned_skill_directories(directories, warnings, discovered) {
            return SkillTraversalStop::CandidateLimit;
        }
        return stop;
    }

    let remaining = MAX_SKILL_SCAN_DIRECTORIES.saturating_sub(visited.len());
    let (projects, _, reached_project_limit) =
        match collect_project_directories_with_limit(scan_root, remaining) {
            Ok(projects) => projects,
            Err(error) => {
                if warnings.len() < 100 {
                    warnings.push(format!(
                        "Cannot read scan root {}: {error}",
                        scan_root.display()
                    ));
                }
                return SkillTraversalStop::Complete;
            }
        };
    if reached_project_limit {
        if warnings.len() < 100 {
            warnings.push(format!(
                "Stopped after enumerating {MAX_SKILL_SCAN_DIRECTORIES} first-level projects; narrow the scan roots"
            ));
        }
        return SkillTraversalStop::DirectoryLimit;
    }
    for project_root in projects {
        if cancelled() {
            return SkillTraversalStop::Cancelled;
        }
        if std::fs::symlink_metadata(project_root.join("SKILL.md")).is_ok() && warnings.len() < 100
        {
            warnings.push(format!(
                "Ignored root-level SKILL.md in project {}; package directories must be below the project root",
                project_root.display()
            ));
        }
        let mut discovered = Vec::new();
        let stop = collect_skill_directories(
            &project_root,
            visited,
            &mut discovered,
            warnings,
            0,
            cancelled,
            progress,
        );
        if append_scanned_skill_directories(directories, warnings, discovered) {
            return SkillTraversalStop::CandidateLimit;
        }
        if stop != SkillTraversalStop::Complete {
            return stop;
        }
    }
    SkillTraversalStop::Complete
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedSkill {
    pub skill_id: String,
    pub project_id: String,
    pub project_name: String,
    pub project_path: String,
    pub skill_name: String,
    pub skill_path: String,
    pub skill_file_path: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillScanProject {
    pub project_id: String,
    pub project_name: String,
    pub project_path: String,
    pub skills: Vec<ScannedSkill>,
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
    pub projects: Vec<SkillScanProject>,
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
    if path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("SKILL.md"))
    {
        read_safe_skill_file(path)?;
    }
    let path = resolve_existing_ancestors(path)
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
    let metadata = parse_skill_md(&skill_file)?;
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
    let roots = if configured_roots.is_empty() {
        default_skill_roots(state)
    } else {
        configured_roots
            .into_iter()
            .map(|root| PathBuf::from(shellexpand(&root)))
            .collect()
    };
    roots
        .into_iter()
        .map(|root| normalize_skill_scan_root(&root))
        .collect()
}

fn skill_scan_roots(state: &SqliteDbState, scope: &SkillScanScope) -> Result<Vec<PathBuf>, String> {
    match scope.mode.as_str() {
        "configured" => configured_skill_roots(state),
        "allProjects" => Ok(local_fixed_drive_roots()),
        "selectedRoots" => {
            if scope.roots.is_empty() {
                return Err("Select at least one scan directory".into());
            }
            scope
                .roots
                .iter()
                .map(|root| {
                    let path = PathBuf::from(shellexpand(root));
                    let path = normalize_skill_scan_root(&path)?;
                    if !path.is_dir() {
                        return Err(format!("Cannot access scan directory {}", path.display()));
                    }
                    Ok(path)
                })
                .collect()
        }
        _ => Err("Invalid Skill scan scope".into()),
    }
}

fn scan_root_for_scanned_skill(
    roots: &[SkillScanRoot],
    directory: &Path,
) -> Result<SkillScanRoot, String> {
    roots
        .iter()
        .filter(|root| is_strict_descendant(directory, &root.path))
        .max_by_key(|root| root.path.components().count())
        .cloned()
        .ok_or_else(|| {
            format!(
                "Scanned Skill is outside the selected scan scope: {}",
                directory.display()
            )
        })
}

fn skill_matches_scanned_path(
    skill: &Skill,
    directory: &Path,
    source_root: &str,
    source_relative_path: &str,
) -> bool {
    path_key(Path::new(&skill.central_path)) == path_key(directory)
        || (skill
            .source_root
            .as_ref()
            .is_some_and(|root| path_key(Path::new(root)) == path_key(Path::new(source_root)))
            && skill.source_relative_path.as_deref() == Some(source_relative_path))
}

fn source_root_for_scanned_skill(
    scan_root: &SkillScanRoot,
    directory: &Path,
) -> Result<PathBuf, String> {
    match scan_root.kind {
        SkillScanRootKind::DirectSkillCollection => {
            let root = resolve_existing_ancestors(&scan_root.path)?;
            resolve_existing_ancestors(&project_root_for_direct_skill_collection(&root))
        }
        SkillScanRootKind::ProjectCollection => {
            project_root_for_scanned_skill(&scan_root.path, directory)
        }
    }
}

fn skill_scan_roots_with_kind(state: &SqliteDbState, roots: Vec<PathBuf>) -> Vec<SkillScanRoot> {
    roots
        .into_iter()
        .map(|path| SkillScanRoot {
            kind: skill_scan_root_kind(state, &path),
            path,
        })
        .collect()
}

fn build_skill_scan_inventory_from_roots(
    existing: Vec<Skill>,
    roots: Vec<SkillScanRoot>,
    directories: Vec<PathBuf>,
    mut warnings: Vec<String>,
    scanned_directories: usize,
    complete: bool,
) -> Result<SkillScanResult, String> {
    let mut candidates = Vec::new();
    let mut seen_paths = HashSet::new();
    for directory in directories {
        let dir = resolve_existing_ancestors(&directory)?;
        if !seen_paths.insert(path_key(&dir)) {
            continue;
        }
        let metadata = match parse_skill_md(&dir.join("SKILL.md")) {
            Ok(metadata) => metadata,
            Err(error) => {
                if warnings.len() < 100 {
                    warnings.push(format!(
                        "Ignored unsafe Skill at {}: {error}",
                        dir.display()
                    ));
                }
                continue;
            }
        };
        let skill_name = dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_string();
        if skill_name.is_empty() {
            if warnings.len() < 100 {
                warnings.push(format!(
                    "Ignored unnamed Skill directory at {}",
                    dir.display()
                ));
            }
            continue;
        }
        let scan_root = scan_root_for_scanned_skill(&roots, &dir)?;
        let source_root = source_root_for_scanned_skill(&scan_root, &dir)?;
        let source_relative_path = dir
            .strip_prefix(&source_root)
            .map(|path| path.to_string_lossy().replace('\\', "/"))
            .map_err(|_| format!("Skill is outside its project root: {}", dir.display()))?;
        let source_root = source_root.to_string_lossy().to_string();
        let existing_at_path = existing.iter().find(|skill| {
            skill_matches_scanned_path(skill, &dir, &source_root, &source_relative_path)
        });
        let status = if existing_at_path.is_some() {
            "managed"
        } else {
            "new"
        };
        candidates.push(SkillScanCandidate {
            name: skill_name,
            description: metadata.description,
            tags: metadata.tags,
            absolute_path: dir.to_string_lossy().to_string(),
            source_root,
            source_relative_path,
            status: status.into(),
            message: (status == "managed").then(|| "Already managed".into()),
        });
    }

    let mut candidates_by_name = HashMap::<String, Vec<usize>>::new();
    for (index, candidate) in candidates.iter().enumerate() {
        candidates_by_name
            .entry(candidate.name.trim().to_lowercase())
            .or_default()
            .push(index);
    }
    for indexes in candidates_by_name.values() {
        let managed = indexes
            .iter()
            .copied()
            .find(|index| candidates[*index].status == "managed");
        let existing_same_name = existing.iter().find(|skill| {
            skill
                .name
                .trim()
                .eq_ignore_ascii_case(candidates[indexes[0]].name.trim())
        });
        let conflict_path = managed
            .map(|index| candidates[index].absolute_path.clone())
            .or_else(|| existing_same_name.map(|skill| skill.central_path.clone()))
            .or_else(|| (indexes.len() > 1).then(|| candidates[indexes[0]].absolute_path.clone()));
        let Some(conflict_path) = conflict_path else {
            continue;
        };
        for index in indexes {
            if Some(*index) == managed {
                continue;
            }
            let candidate = &mut candidates[*index];
            candidate.status = "name_conflict".into();
            candidate.message = Some(format!(
                "A different Skill with the same name is managed or selected at {conflict_path}; adopt this path as an independent copy"
            ));
        }
    }

    candidates.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.absolute_path.cmp(&right.absolute_path))
    });
    let projects = group_scanned_skills_by_project(&roots, &candidates);
    Ok(SkillScanResult {
        projects,
        candidates,
        warnings,
        roots: roots
            .into_iter()
            .map(|root| root.path.to_string_lossy().to_string())
            .collect(),
        scanned_directories,
        complete,
    })
}

fn group_scanned_skills_by_project(
    roots: &[SkillScanRoot],
    candidates: &[SkillScanCandidate],
) -> Vec<SkillScanProject> {
    let mut projects = HashMap::<String, SkillScanProject>::new();
    let mut remaining_project_entries = MAX_SKILL_SCAN_DIRECTORIES;

    for root in roots {
        let project_paths = match root.kind {
            SkillScanRootKind::DirectSkillCollection => {
                match resolve_existing_ancestors(&project_root_for_direct_skill_collection(
                    &root.path,
                )) {
                    Ok(project_path) => vec![project_path],
                    Err(_) => Vec::new(),
                }
            }
            SkillScanRootKind::ProjectCollection => {
                collect_project_directories_with_limit(&root.path, remaining_project_entries)
                    .map(|(paths, inspected, reached_limit)| {
                        remaining_project_entries =
                            remaining_project_entries.saturating_sub(inspected);
                        if reached_limit {
                            remaining_project_entries = 0;
                        }
                        paths
                            .into_iter()
                            .filter_map(|path| resolve_existing_ancestors(&path).ok())
                            .collect()
                    })
                    .unwrap_or_default()
            }
        };

        for project_path in project_paths {
            let project_id = path_key(&project_path);
            let project_name = project_path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| project_path.to_string_lossy().to_string());
            projects
                .entry(project_id.clone())
                .or_insert(SkillScanProject {
                    project_id,
                    project_name,
                    project_path: project_path.to_string_lossy().to_string(),
                    skills: Vec::new(),
                });
        }
    }

    for candidate in candidates {
        let project_path = candidate.source_root.clone();
        let project_id = path_key(Path::new(&project_path));
        let project_name = Path::new(&project_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(&project_path)
            .to_string();
        let skill_path = candidate.absolute_path.clone();
        let skill_name = Path::new(&skill_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(&candidate.name)
            .to_string();
        let project = projects
            .entry(project_id.clone())
            .or_insert_with(|| SkillScanProject {
                project_id: project_id.clone(),
                project_name,
                project_path: project_path.clone(),
                skills: Vec::new(),
            });
        let skill_id = path_key(Path::new(&skill_path));
        if project
            .skills
            .iter()
            .all(|existing| path_key(Path::new(&existing.skill_path)) != skill_id)
        {
            project.skills.push(ScannedSkill {
                skill_id,
                project_id,
                project_name: project.project_name.clone(),
                project_path,
                skill_name,
                skill_file_path: Path::new(&skill_path)
                    .join("SKILL.md")
                    .to_string_lossy()
                    .to_string(),
                skill_path,
            });
        }
    }

    let mut projects = projects.into_values().collect::<Vec<_>>();
    for project in &mut projects {
        project.skills.sort_by(|left, right| {
            left.skill_name
                .to_lowercase()
                .cmp(&right.skill_name.to_lowercase())
                .then_with(|| left.skill_path.cmp(&right.skill_path))
        });
    }
    projects.sort_by(|left, right| {
        left.project_name
            .to_lowercase()
            .cmp(&right.project_name.to_lowercase())
            .then_with(|| left.project_id.cmp(&right.project_id))
    });
    projects
}

#[cfg(test)]
fn build_skill_scan_inventory_from_parts(
    existing: Vec<Skill>,
    roots: Vec<PathBuf>,
    directories: Vec<PathBuf>,
    warnings: Vec<String>,
    scanned_directories: usize,
    complete: bool,
) -> Result<SkillScanResult, String> {
    build_skill_scan_inventory_from_roots(
        existing,
        roots
            .into_iter()
            .map(|path| SkillScanRoot {
                path,
                kind: SkillScanRootKind::ProjectCollection,
            })
            .collect(),
        directories,
        warnings,
        scanned_directories,
        complete,
    )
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

fn open_scanned_skill_directory(path: &Path, reveal: bool) -> Result<(), String> {
    let path = std::fs::canonicalize(path)
        .map_err(|error| format!("Cannot access directory {}: {error}", path.display()))?;
    if !path.is_dir() {
        return Err(format!("Path is not a directory: {}", path.display()));
    }
    log::debug!("正在打开 Skill 目录 {}", path.display());

    #[cfg(windows)]
    {
        let mut command = std::process::Command::new("explorer.exe");
        if reveal {
            command.arg(format!("/select,{}", path.to_string_lossy()));
        } else {
            command.arg(&path);
        }
        command
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Unable to open directory: {}", error.kind()))
    }

    #[cfg(target_os = "macos")]
    {
        let mut command = std::process::Command::new("open");
        if reveal {
            command.arg("-R");
        }
        return command
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Unable to open directory: {}", error.kind()));
    }

    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let target = if reveal {
            path.parent().unwrap_or(&path)
        } else {
            &path
        };
        std::process::Command::new("xdg-open")
            .arg(target)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Unable to open directory: {}", error.kind()))
    }
}

#[tauri::command]
pub async fn open_scanned_skill_location(path: String, reveal: bool) -> Result<(), String> {
    if path.trim().is_empty() {
        return Err("Skill directory path is required".into());
    }
    let path = Path::new(&path);
    if !path.is_absolute() {
        return Err(format!(
            "Skill directory path must be absolute: {}",
            path.display()
        ));
    }
    open_scanned_skill_directory(path, reveal)
}

#[tauri::command]
pub async fn preview_skill_import(
    state: tauri::State<'_, SqliteDbState>,
    json: String,
) -> Result<ImportPreviewResult, String> {
    let payloads: Vec<CreateSkillPayload> =
        serde_json::from_str(&json).map_err(|error| error.to_string())?;
    let existing_skills = store::load_skill_list(&state)?;
    let existing_paths: HashSet<String> = existing_skills
        .iter()
        .filter_map(|skill| normalized_skill_path(Some(&skill.central_path)))
        .collect();
    let mut seen_paths = HashSet::new();
    let items = payloads
        .iter()
        .enumerate()
        .map(|(index, payload)| {
            let name = payload.name.trim();
            let source_type = payload.source_type.as_deref().unwrap_or("local");
            let path = normalized_skill_path(payload.central_path.as_deref());
            let (status, message) = if name.is_empty() {
                ("invalid", Some("Skill name is required".into()))
            } else if !matches!(source_type, "local" | "git" | "central") {
                (
                    "invalid",
                    Some("Skill source type must be local, git, or central".into()),
                )
            } else if path
                .as_ref()
                .is_some_and(|path| existing_paths.contains(path))
            {
                (
                    "duplicate",
                    Some("A managed Skill already uses this directory".into()),
                )
            } else if path
                .as_ref()
                .is_some_and(|path| !seen_paths.insert(path.clone()))
            {
                (
                    "duplicate",
                    Some("Another item in this file uses this directory".into()),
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

fn validate_skill_import_payloads(
    state: &SqliteDbState,
    payloads: &[CreateSkillPayload],
) -> Result<(), String> {
    let mut paths: HashSet<String> = store::load_skill_list(state)?
        .into_iter()
        .filter_map(|skill| normalized_skill_path(Some(&skill.central_path)))
        .collect();
    for payload in payloads {
        validate_skill_payload(state, payload)?;
        if let Some(path) = normalized_skill_path(payload.central_path.as_deref()) {
            if !paths.insert(path) {
                return Err(format!(
                    "Skill path already exists: {}",
                    payload.central_path.as_deref().unwrap_or_default()
                ));
            }
        }
    }
    Ok(())
}

fn import_skill_payloads_transactional(
    state: &SqliteDbState,
    payloads: Vec<CreateSkillPayload>,
) -> Result<Vec<Skill>, String> {
    validate_skill_import_payloads(state, &payloads)?;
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
    let scan_roots = skill_scan_roots_with_kind(&state, roots);
    let worker_roots = scan_roots.clone();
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
            if scanned == 1 || scanned.is_multiple_of(20) {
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
            if !root.path.is_dir() {
                if warnings.len() < 100 {
                    warnings.push(format!("Cannot access scan root {}", root.path.display()));
                }
                continue;
            }
            if root.path.join("SKILL.md").is_file() {
                if warnings.len() < 100 {
                    warnings.push(format!(
                        "Ignored root-level SKILL.md in {}; put the Skill in a subdirectory",
                        root.path.display()
                    ));
                }
                continue;
            }
            stop = collect_scanned_skill_directories(
                &root.path,
                root.kind,
                &mut visited,
                &mut directories,
                &mut warnings,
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
    build_skill_scan_inventory_from_roots(
        existing,
        scan_roots,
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
    if paths.len() > MAX_SKILL_ADOPTION_PATHS {
        return Err(format!(
            "Cannot adopt more than {MAX_SKILL_ADOPTION_PATHS} Skill paths at once"
        ));
    }
    if independent_paths.len() > MAX_SKILL_ADOPTION_PATHS {
        return Err(format!(
            "Cannot mark more than {MAX_SKILL_ADOPTION_PATHS} independent Skill paths at once"
        ));
    }
    let existing = store::load_skill_list(state)?;
    let scan_roots = skill_scan_roots_with_kind(state, skill_scan_roots(state, &scope)?)
        .into_iter()
        .filter_map(|root| {
            std::fs::canonicalize(&root.path)
                .ok()
                .map(|path| SkillScanRoot { path, ..root })
        })
        .collect::<Vec<_>>();
    let mut seen = HashSet::new();
    let mut directories = Vec::new();
    let mut selected_paths = HashSet::new();
    for path in paths {
        let directory = std::fs::canonicalize(PathBuf::from(&path))
            .map_err(|error| format!("Cannot access scanned Skill {path}: {error}"))?;
        if !directory.is_dir() || validate_safe_skill_file(&directory).is_err() {
            return Err(format!(
                "Scanned Skill is no longer a safe Skill directory: {}",
                directory.display(),
            ));
        }
        let _scan_root = scan_root_for_scanned_skill(&scan_roots, &directory)?;
        let key = path_key(&directory);
        selected_paths.insert(key.clone());
        if seen.insert(key) {
            directories.push(directory);
        }
    }
    let independent_paths = independent_paths
        .into_iter()
        .map(|path| {
            let directory = std::fs::canonicalize(&path)
                .map_err(|error| format!("Cannot access independent Skill {path}: {error}"))?;
            validate_safe_skill_file(&directory).map_err(|error| {
                format!(
                    "Independent Skill is not a safe Skill directory {}: {error}",
                    directory.display()
                )
            })?;
            let key = path_key(&directory);
            if !selected_paths.contains(&key) {
                return Err(format!(
                    "Independent Skill was not selected for adoption: {}",
                    directory.display()
                ));
            }
            Ok(key)
        })
        .collect::<Result<HashSet<_>, String>>()?;
    let scan = build_skill_scan_inventory_from_roots(
        existing.clone(),
        scan_roots,
        directories,
        Vec::new(),
        0,
        true,
    )?;
    let mut managed_updates = Vec::new();
    let mut payloads = Vec::new();
    for candidate in scan.candidates {
        if candidate.status == "managed" {
            let existing_skill = existing
                .iter()
                .find(|skill| {
                    skill_matches_scanned_path(
                        skill,
                        Path::new(&candidate.absolute_path),
                        &candidate.source_root,
                        &candidate.source_relative_path,
                    )
                })
                .ok_or_else(|| {
                    format!(
                        "Managed Skill disappeared before its project metadata could be updated: {}",
                        candidate.absolute_path
                    )
                })?;
            managed_updates.push((
                existing_skill.clone(),
                candidate.source_root,
                candidate.source_relative_path,
            ));
            continue;
        }

        let independent_copy =
            independent_paths.contains(&path_key(Path::new(&candidate.absolute_path)));
        if candidate.status == "name_conflict" && !independent_copy {
            return Err(candidate.message.unwrap_or_else(|| {
                format!(
                    "Skill {} conflicts by name and must be adopted as an independent copy",
                    candidate.name
                )
            }));
        }
        if candidate.status != "new" && candidate.status != "name_conflict" {
            continue;
        }
        payloads.push(CreateSkillPayload {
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
        });
    }

    validate_skill_import_payloads(state, &payloads)?;
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    let tx = conn
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    let mut adopted = Vec::new();
    for (skill, source_root, source_relative_path) in managed_updates {
        adopted.push(store::update_scanned_skill_source_with_conn(
            &tx,
            &skill,
            source_root,
            source_relative_path,
        )?);
    }
    for payload in payloads {
        adopted.push(store::create_skill_with_conn(&tx, payload)?);
    }
    tx.commit().map_err(|error| error.to_string())?;
    Ok(adopted)
}

#[cfg(test)]
mod tests {
    use super::{
        adopt_scanned_skills_inner, build_skill_scan_inventory_from_parts,
        build_skill_scan_inventory_from_roots, collect_project_directories_with_limit,
        collect_scanned_skill_directories, collect_skill_directories,
        collect_skill_package_entries, evaluate_skill_health, evaluate_skill_health_update,
        git_central_path, import_skill_payloads_transactional, inspect_skill_path_inner,
        is_editable_text_file, is_strict_descendant, package_file_path, parse_skill_md, path_key,
        read_skill_package_file_inner, replace_managed_directory, run_git,
        should_skip_skill_scan_directory, skill_scan_roots, strip_windows_verbatim_prefix,
        sync_skill_inner, validate_existing_git_checkout_update, validate_git_source,
        validate_skill_display_name, validate_skill_payload, validate_sync_target,
        write_skill_package_file_inner, Skill, SkillScanRoot, SkillScanRootKind, SkillScanScope,
        MANAGED_TARGET_MARKER, MAX_SKILL_ADOPTION_PATHS, MAX_SKILL_FILE_SIZE,
        MAX_SKILL_SCAN_CANDIDATES,
    };
    use crate::db::SqliteDbState;
    use crate::scan::local_fixed_drive_roots;
    use crate::skills::{store, types::CreateSkillPayload};
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};

    #[test]
    fn skill_display_names_allow_text_but_reject_empty_or_control_characters() {
        assert!(validate_skill_display_name("Code Review / API: Security").is_ok());
        assert!(validate_skill_display_name("  localized Skill 名称  ").is_ok());
        assert!(validate_skill_display_name(" ").is_err());
        assert!(validate_skill_display_name("invalid\u{0000}name").is_err());
    }

    #[test]
    fn git_payloads_allow_display_names_with_directory_characters() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-display-name-{}",
            uuid::Uuid::new_v4()
        ));
        let app_dir = root.join("app");
        let target_root = root.join("workspace").join(".agents").join("skills");
        std::fs::create_dir_all(&target_root).unwrap();
        let state = SqliteDbState::new(&app_dir).unwrap();
        super::save_skill_scan_preferences_inner(
            &state,
            super::SkillScanPreferences {
                roots: vec![target_root.to_string_lossy().to_string()],
            },
        )
        .unwrap();

        assert!(validate_skill_payload(
            &state,
            &CreateSkillPayload {
                name: "Code Review / API: Security".into(),
                source_type: Some("git".into()),
                source_url: Some("https://github.com/example/code-review.git".into()),
                source_branch: Some("main".into()),
                target_path: Some(
                    target_root
                        .join("code-review")
                        .to_string_lossy()
                        .to_string()
                ),
                ..Default::default()
            },
        )
        .is_ok());

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn git_central_directories_use_the_skill_id() {
        let central_root = Path::new("C:\\agent-toolbox\\skills");
        let skill_id = "9387f77e-f05f-49fd-8742-4f167e7a20e7";

        assert_eq!(
            git_central_path(central_root, skill_id).unwrap(),
            central_root.join(format!("git-{skill_id}"))
        );
        assert!(git_central_path(central_root, "not-a-skill-id").is_err());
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
    fn git_remote_urls_normalize_transport_spelling_and_suffixes() {
        assert_eq!(
            super::normalize_git_remote_url("git@github.com:Example/skill.git").unwrap(),
            super::normalize_git_remote_url("ssh://git@github.com/Example/skill/").unwrap()
        );
        assert_eq!(
            super::normalize_git_remote_url("https://github.com/Example/skill.git/").unwrap(),
            super::normalize_git_remote_url("https://github.com:443/Example/skill").unwrap()
        );
        assert_ne!(
            super::normalize_git_remote_url("https://github.com/Example/skill").unwrap(),
            super::normalize_git_remote_url("https://github.com/Other/skill").unwrap()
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

    #[cfg(unix)]
    #[test]
    fn synchronization_refuses_to_copy_symbolic_links() {
        use std::os::unix::fs::symlink;

        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-copy-link-{}",
            uuid::Uuid::new_v4()
        ));
        let source = root.join("source");
        let target = root.join("target");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("SKILL.md"), "safe").unwrap();
        symlink(source.join("SKILL.md"), source.join("linked.md")).unwrap();

        assert!(replace_managed_directory(&source, &target, true)
            .unwrap_err()
            .contains("linked or reparse-point"));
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
    fn scanned_same_named_skills_at_distinct_paths_remain_adoptable() {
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

        assert_eq!(result.candidates[0].status, "new");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn selected_project_scan_adopts_explicit_independent_same_named_skill() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-selected-project-adopt-{}",
            uuid::Uuid::new_v4()
        ));
        let app_dir = root.join("app");
        let collection_root = root.join("collection");
        let project_root = collection_root.join("project");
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
            roots: vec![collection_root.to_string_lossy().to_string()],
        };
        let selected_path = scanned_path.to_string_lossy().to_string();

        assert!(adopt_scanned_skills_inner(
            &state,
            vec![selected_path.clone()],
            scope.clone(),
            Vec::new()
        )
        .is_err());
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
        assert_eq!(
            path_key(Path::new(adopted[0].source_root.as_deref().unwrap())),
            path_key(&project_root)
        );
        assert_eq!(
            adopted[0].source_relative_path.as_deref(),
            Some(".agents/skills/project-review")
        );
        assert_eq!(evaluate_skill_health(&adopted[0]), ("ok".into(), None));
        assert_eq!(store::load_skill_list(&state).unwrap().len(), 2);

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn selected_project_scan_updates_managed_skill_project_metadata_without_copying() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-managed-project-adopt-{}",
            uuid::Uuid::new_v4()
        ));
        let app_dir = root.join("app");
        let collection_root = root.join("collection");
        let project_root = collection_root.join("project");
        let scanned_path = project_root.join(".cursor").join("skills").join("review");
        std::fs::create_dir_all(&scanned_path).unwrap();
        std::fs::write(scanned_path.join("SKILL.md"), "---\nname: review\n---").unwrap();

        let state = SqliteDbState::new(&app_dir).unwrap();
        let managed = store::create_skill(
            &state,
            CreateSkillPayload {
                name: "review".into(),
                source_type: Some("central".into()),
                central_path: Some(scanned_path.to_string_lossy().to_string()),
                target_path: Some(scanned_path.to_string_lossy().to_string()),
                source_root: Some(root.to_string_lossy().to_string()),
                source_relative_path: Some("legacy/review".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let scope = SkillScanScope {
            mode: "selectedRoots".into(),
            roots: vec![collection_root.to_string_lossy().to_string()],
        };

        let adopted = adopt_scanned_skills_inner(
            &state,
            vec![scanned_path.to_string_lossy().to_string()],
            scope,
            Vec::new(),
        )
        .unwrap();
        let project_root = std::fs::canonicalize(project_root)
            .unwrap()
            .to_string_lossy()
            .to_string();

        assert_eq!(adopted.len(), 1);
        assert_eq!(adopted[0].id, managed.id);
        assert_eq!(adopted[0].central_path, managed.central_path);
        assert_eq!(adopted[0].target_path, managed.target_path);
        assert_eq!(
            adopted[0]
                .source_root
                .as_deref()
                .map(|path| path_key(Path::new(path))),
            Some(path_key(Path::new(&project_root)))
        );
        assert_eq!(
            adopted[0].source_relative_path.as_deref(),
            Some(".cursor/skills/review")
        );
        assert!(scanned_path.join("SKILL.md").is_file());
        assert_eq!(store::load_skill_list(&state).unwrap().len(), 1);

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(windows)]
    #[test]
    fn health_check_normalizes_a_verbatim_skill_directory_path() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-health-verbatim-{}",
            uuid::Uuid::new_v4()
        ));
        let skill_path = root.join("healthy");
        std::fs::create_dir_all(&skill_path).unwrap();
        std::fs::write(skill_path.join("SKILL.md"), "---\nname: healthy\n---").unwrap();
        let verbatim_path = format!(r"\\?\{}", skill_path.display());
        let skill = Skill {
            source_type: "central".into(),
            central_path: verbatim_path,
            ..Default::default()
        };

        let update = evaluate_skill_health_update(skill);
        assert_eq!(update.skill.source_health, "ok");
        assert_eq!(
            path_key(Path::new(&update.skill.central_path)),
            path_key(&skill_path)
        );
        assert!(!update.skill.central_path.starts_with(r"\\?\"));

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
    fn complete_local_skill_stays_healthy_when_legacy_source_identity_is_invalid() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-health-complete-{}",
            uuid::Uuid::new_v4()
        ));
        let skill_path = root.join("healthy");
        std::fs::create_dir_all(&skill_path).unwrap();
        std::fs::write(skill_path.join("SKILL.md"), "---\nname: healthy\n---").unwrap();
        let skill = Skill {
            source_type: "central".into(),
            central_path: skill_path.to_string_lossy().to_string(),
            source_root: Some(root.join("wrong-root").to_string_lossy().to_string()),
            source_relative_path: Some("wrong-path".into()),
            ..Default::default()
        };

        let update = evaluate_skill_health_update(skill);
        assert_eq!(update.skill.source_health, "ok");
        assert!(update.skill.health_message.is_none());
        assert!(!update.remove_index);

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn health_sync_removes_only_confirmed_missing_local_skill_indexes() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-health-sync-{}",
            uuid::Uuid::new_v4()
        ));
        let app_dir = root.join("app");
        let source_root = root.join("source");
        let deleted_path = source_root.join("deleted");
        let central_deleted_path = source_root.join("central-deleted");
        let missing_file_path = source_root.join("missing-file");
        let mismatched_path = source_root.join("mismatched");
        let git_path = root.join("git-checkout");
        std::fs::create_dir_all(&source_root).unwrap();
        std::fs::create_dir_all(&missing_file_path).unwrap();
        std::fs::create_dir_all(&mismatched_path).unwrap();
        std::fs::create_dir_all(&git_path).unwrap();

        let state = SqliteDbState::new(&app_dir).unwrap();
        let deleted = store::create_skill(
            &state,
            CreateSkillPayload {
                name: "Deleted".into(),
                source_type: Some("local".into()),
                central_path: Some(deleted_path.to_string_lossy().to_string()),
                source_root: Some(source_root.to_string_lossy().to_string()),
                source_relative_path: Some("deleted".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let central_deleted = store::create_skill(
            &state,
            CreateSkillPayload {
                name: "Central deleted".into(),
                source_type: Some("central".into()),
                central_path: Some(central_deleted_path.to_string_lossy().to_string()),
                source_root: Some(source_root.to_string_lossy().to_string()),
                source_relative_path: Some("central-deleted".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let missing_file = store::create_skill(
            &state,
            CreateSkillPayload {
                name: "Missing file".into(),
                source_type: Some("central".into()),
                central_path: Some(missing_file_path.to_string_lossy().to_string()),
                source_root: Some(source_root.to_string_lossy().to_string()),
                source_relative_path: Some("missing-file".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let mismatched = store::create_skill(
            &state,
            CreateSkillPayload {
                name: "Mismatched".into(),
                source_type: Some("local".into()),
                central_path: Some(mismatched_path.to_string_lossy().to_string()),
                source_root: Some(source_root.to_string_lossy().to_string()),
                source_relative_path: Some("other".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let git = store::create_skill(
            &state,
            CreateSkillPayload {
                name: "Git".into(),
                source_type: Some("git".into()),
                central_path: Some(git_path.to_string_lossy().to_string()),
                target_path: Some(root.join("missing-target").to_string_lossy().to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        std::fs::remove_dir_all(&git_path).unwrap();

        let updates = store::load_skill_list(&state)
            .unwrap()
            .into_iter()
            .map(evaluate_skill_health_update)
            .collect::<Vec<_>>();
        let removed_ids = updates
            .iter()
            .filter(|update| update.remove_index)
            .map(|update| update.skill.id.clone())
            .collect::<Vec<_>>();
        let checked = updates
            .into_iter()
            .filter(|update| !update.remove_index)
            .map(|update| update.skill)
            .collect::<Vec<_>>();
        let checked = store::save_skill_health_sync(&state, checked, &removed_ids).unwrap();

        assert_eq!(removed_ids.len(), 2);
        assert!(removed_ids.contains(&deleted.id));
        assert!(removed_ids.contains(&central_deleted.id));
        assert!(store::load_skill(&state, &deleted.id).unwrap().is_none());
        assert!(store::load_skill(&state, &central_deleted.id)
            .unwrap()
            .is_none());
        assert!(store::load_skill(&state, &missing_file.id)
            .unwrap()
            .is_some());
        assert!(store::load_skill(&state, &mismatched.id).unwrap().is_some());
        assert!(store::load_skill(&state, &git.id).unwrap().is_some());
        assert!(checked
            .iter()
            .any(|skill| { skill.id == missing_file.id && skill.source_health == "missing" }));
        assert!(checked
            .iter()
            .any(|skill| { skill.id == mismatched.id && skill.source_health == "error" }));
        assert!(checked
            .iter()
            .any(|skill| { skill.id == git.id && skill.source_health == "missing" }));

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn health_sync_requires_matching_source_identity_before_removal() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-health-identity-{}",
            uuid::Uuid::new_v4()
        ));
        let app_dir = root.join("app");
        let source_root = root.join("source");
        let path = source_root.join("missing");
        std::fs::create_dir_all(&source_root).unwrap();
        let state = SqliteDbState::new(&app_dir).unwrap();
        let skill = store::create_skill(
            &state,
            CreateSkillPayload {
                name: "Unverified".into(),
                source_type: Some("local".into()),
                central_path: Some(path.to_string_lossy().to_string()),
                source_root: Some(source_root.to_string_lossy().to_string()),
                source_relative_path: Some("../missing".into()),
                ..Default::default()
            },
        )
        .unwrap();

        let update = evaluate_skill_health_update(skill);
        assert!(!update.remove_index);
        assert_eq!(update.skill.source_health, "error");
        assert!(update
            .skill
            .health_message
            .as_deref()
            .is_some_and(|message| message.contains("relative path is invalid")));

        drop(state);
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
    fn legacy_skill_file_api_uses_package_identity_utf8_and_size_limits() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-file-api-{}",
            uuid::Uuid::new_v4()
        ));
        let app_dir = root.join("app");
        let source_root = root.join("source");
        let package = source_root.join("review");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(
            package.join("SKILL.md"),
            vec![b'a'; MAX_SKILL_FILE_SIZE as usize],
        )
        .unwrap();
        let state = SqliteDbState::new(&app_dir).unwrap();
        let skill = store::create_skill(
            &state,
            CreateSkillPayload {
                name: "review".into(),
                source_type: Some("central".into()),
                central_path: Some(package.to_string_lossy().to_string()),
                source_root: Some(source_root.to_string_lossy().to_string()),
                source_relative_path: Some("review".into()),
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(
            read_skill_package_file_inner(&state, &skill.id, "SKILL.md")
                .unwrap()
                .len(),
            MAX_SKILL_FILE_SIZE as usize
        );
        assert!(write_skill_package_file_inner(
            &state,
            &skill.id,
            "SKILL.md",
            "x".repeat(MAX_SKILL_FILE_SIZE as usize + 1)
        )
        .is_err());
        std::fs::write(package.join("SKILL.md"), [0xff, 0xfe]).unwrap();
        assert!(read_skill_package_file_inner(&state, &skill.id, "SKILL.md").is_err());

        let arbitrary = root.join("arbitrary");
        std::fs::create_dir_all(&arbitrary).unwrap();
        std::fs::write(arbitrary.join("SKILL.md"), "outside").unwrap();
        {
            let conn = state.conn.lock().unwrap();
            let mut changed = skill.clone();
            changed.central_path = arbitrary.to_string_lossy().to_string();
            crate::db::helpers::db_put(
                &conn,
                crate::db::schema::DbTable::Skill,
                &changed.id,
                &crate::skills::adapter::to_db_value(&changed),
            )
            .unwrap();
        }
        assert!(read_skill_package_file_inner(&state, &skill.id, "SKILL.md").is_err());

        drop(state);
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
        let ignored_system_skill = root.join("Config.Msi").join("ignored");
        std::fs::create_dir_all(&project_skill).unwrap();
        std::fs::create_dir_all(&ignored_git_skill).unwrap();
        std::fs::create_dir_all(&ignored_installer_skill).unwrap();
        std::fs::create_dir_all(&ignored_system_skill).unwrap();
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
        std::fs::write(
            ignored_system_skill.join("SKILL.md"),
            "---\nname: ignored-system\n---",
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
        assert!(!directories.contains(&ignored_system_skill));
        assert!(warnings.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn scan_root_traversal_assigns_every_nested_skill_to_its_first_level_project() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-scan-root-projects-{}",
            uuid::Uuid::new_v4()
        ));
        let scan_root = root.join("workspaces");
        let project_a_skill = scan_root
            .join("project-a")
            .join("tools")
            .join(".agents")
            .join("skills")
            .join("tool-review");
        let project_b_skill = scan_root
            .join("project-b")
            .join("packages")
            .join("web")
            .join(".cursor")
            .join("skills")
            .join("web-review");
        let ignored_root_skill = scan_root
            .join(".agents")
            .join("skills")
            .join("not-a-project");
        for directory in [&project_a_skill, &project_b_skill, &ignored_root_skill] {
            std::fs::create_dir_all(directory).unwrap();
            std::fs::write(directory.join("SKILL.md"), "---\n---").unwrap();
        }

        let mut visited = HashSet::new();
        let mut directories = Vec::new();
        let mut warnings = Vec::new();
        let stop = collect_scanned_skill_directories(
            &scan_root,
            super::SkillScanRootKind::ProjectCollection,
            &mut visited,
            &mut directories,
            &mut warnings,
            &|| false,
            &mut |_| {},
        );
        let scan = build_skill_scan_inventory_from_parts(
            Vec::new(),
            vec![scan_root.clone()],
            directories,
            warnings,
            visited.len(),
            stop == super::SkillTraversalStop::Complete,
        )
        .unwrap();

        assert_eq!(stop, super::SkillTraversalStop::Complete);
        assert_eq!(scan.candidates.len(), 2);
        assert!(scan.candidates.iter().all(|candidate| {
            let root = Path::new(&candidate.source_root);
            root == scan_root.join("project-a") || root == scan_root.join("project-b")
        }));
        assert!(scan.candidates.iter().any(|candidate| {
            candidate.name == "tool-review"
                && candidate.source_relative_path == "tools/.agents/skills/tool-review"
        }));
        assert!(scan.candidates.iter().any(|candidate| {
            candidate.name == "web-review"
                && candidate.source_relative_path == "packages/web/.cursor/skills/web-review"
        }));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn project_scan_uses_scan_root_first_level_directories() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-project-skill-roots-{}",
            uuid::Uuid::new_v4()
        ));
        let collection = root.join("workspaces");
        let project_a = collection.join("项目A");
        let project_b = collection.join("项目B");
        let empty_project = collection.join("空项目");
        let global_project = root.join("Home").join("asus");
        let global_skills = global_project.join(".cursor").join("skills");
        let writing = project_a
            .join("superpower-tools")
            .join(".agents")
            .join("skills")
            .join("写作助手");
        let images = project_a
            .join("tools")
            .join(".cursor")
            .join("skills")
            .join("图片生成");
        let search = project_b
            .join("packages")
            .join("web")
            .join(".agents")
            .join("skills")
            .join("网页搜索");
        let global = global_skills.join("global-review");

        std::fs::create_dir_all(&empty_project).unwrap();
        for directory in [&writing, &images, &search, &global] {
            std::fs::create_dir_all(directory).unwrap();
            std::fs::write(directory.join("SKILL.md"), "---\n---").unwrap();
        }
        std::fs::write(writing.join("SKILL.md"), "---\nname: 不应作为目录名称\n---").unwrap();

        let scan = super::build_skill_scan_inventory_from_roots(
            Vec::new(),
            vec![
                super::SkillScanRoot {
                    path: collection.clone(),
                    kind: super::SkillScanRootKind::ProjectCollection,
                },
                super::SkillScanRoot {
                    path: global_skills.clone(),
                    kind: super::SkillScanRootKind::DirectSkillCollection,
                },
            ],
            vec![
                writing.clone(),
                images.clone(),
                search.clone(),
                global.clone(),
            ],
            Vec::new(),
            4,
            true,
        )
        .unwrap();
        let project_a = std::fs::canonicalize(project_a)
            .unwrap()
            .to_string_lossy()
            .to_string();
        let project_b = std::fs::canonicalize(project_b)
            .unwrap()
            .to_string_lossy()
            .to_string();
        let empty_project = std::fs::canonicalize(empty_project)
            .unwrap()
            .to_string_lossy()
            .to_string();
        let global_project = std::fs::canonicalize(global_project)
            .unwrap()
            .to_string_lossy()
            .to_string();
        let by_name = |name: &str| {
            scan.candidates
                .iter()
                .find(|candidate| candidate.name == name)
                .unwrap()
        };

        assert_eq!(
            path_key(Path::new(&by_name("写作助手").source_root)),
            path_key(Path::new(&project_a))
        );
        assert_eq!(
            path_key(Path::new(&by_name("图片生成").source_root)),
            path_key(Path::new(&project_a))
        );
        assert_eq!(
            by_name("写作助手").source_relative_path,
            "superpower-tools/.agents/skills/写作助手"
        );
        assert_eq!(
            by_name("图片生成").source_relative_path,
            "tools/.cursor/skills/图片生成"
        );
        assert_eq!(
            path_key(Path::new(&by_name("网页搜索").source_root)),
            path_key(Path::new(&project_b))
        );
        assert_eq!(
            by_name("网页搜索").source_relative_path,
            "packages/web/.agents/skills/网页搜索"
        );
        assert_eq!(
            path_key(Path::new(&by_name("global-review").source_root)),
            path_key(Path::new(&global_project))
        );
        assert_eq!(
            by_name("global-review").source_relative_path,
            ".cursor/skills/global-review"
        );

        let project_a_tree = scan
            .projects
            .iter()
            .find(|project| project.project_name == "项目A")
            .unwrap();
        let project_b_tree = scan
            .projects
            .iter()
            .find(|project| project.project_name == "项目B")
            .unwrap();
        let empty_project_tree = scan
            .projects
            .iter()
            .find(|project| project.project_name == "空项目")
            .unwrap();
        assert_eq!(
            path_key(Path::new(&project_a_tree.project_path)),
            path_key(Path::new(&project_a))
        );
        assert_eq!(
            path_key(Path::new(&project_b_tree.project_path)),
            path_key(Path::new(&project_b))
        );
        assert_eq!(
            path_key(Path::new(&empty_project_tree.project_path)),
            path_key(Path::new(&empty_project))
        );
        assert_eq!(project_a_tree.skills.len(), 2);
        assert_eq!(project_b_tree.skills.len(), 1);
        assert!(empty_project_tree.skills.is_empty());
        assert_eq!(
            project_a_tree
                .skills
                .iter()
                .map(|skill| skill.skill_name.as_str())
                .collect::<Vec<_>>(),
            vec!["写作助手", "图片生成"]
        );
        assert_eq!(
            project_b_tree
                .skills
                .iter()
                .map(|skill| skill.skill_name.as_str())
                .collect::<Vec<_>>(),
            vec!["网页搜索"]
        );
        assert!(project_a_tree.skills.iter().all(
            |skill| path_key(Path::new(&skill.project_path)) == path_key(Path::new(&project_a))
        ));
        assert!(project_b_tree.skills.iter().all(
            |skill| path_key(Path::new(&skill.project_path)) == path_key(Path::new(&project_b))
        ));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn project_scan_keeps_same_named_projects_in_distinct_scan_roots() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-multiple-project-scan-roots-{}",
            uuid::Uuid::new_v4()
        ));
        let first_collection = root.join("D").join("workspaces");
        let second_collection = root.join("E").join("projects");
        let first = first_collection
            .join("my-project")
            .join("tools")
            .join(".agents")
            .join("skills")
            .join("review");
        let second = second_collection
            .join("my-project")
            .join("packages")
            .join("web")
            .join(".cursor")
            .join("skills")
            .join("review");
        for directory in [&first, &second] {
            std::fs::create_dir_all(directory).unwrap();
            std::fs::write(directory.join("SKILL.md"), "---\nname: review\n---").unwrap();
        }

        let scan = build_skill_scan_inventory_from_parts(
            Vec::new(),
            vec![first_collection.clone(), second_collection.clone()],
            vec![first, second],
            Vec::new(),
            2,
            true,
        )
        .unwrap();

        assert_eq!(scan.candidates.len(), 2);
        assert!(scan.candidates.iter().all(|candidate| {
            candidate.status == "name_conflict"
                && candidate
                    .message
                    .as_deref()
                    .is_some_and(|message| message.contains("independent copy"))
        }));
        assert!(scan.candidates.iter().any(|candidate| {
            path_key(Path::new(&candidate.source_root))
                == path_key(&first_collection.join("my-project"))
        }));
        assert!(scan.candidates.iter().any(|candidate| {
            path_key(Path::new(&candidate.source_root))
                == path_key(&second_collection.join("my-project"))
        }));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn project_scan_prefers_the_most_specific_overlapping_collection_root() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-overlapping-project-scan-roots-{}",
            uuid::Uuid::new_v4()
        ));
        let outer_root = root.join("workspaces");
        let inner_root = outer_root.join("department");
        let skill = inner_root
            .join("project-a")
            .join("tools")
            .join(".agents")
            .join("skills")
            .join("review");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(skill.join("SKILL.md"), "---\n---").unwrap();

        let scan = build_skill_scan_inventory_from_parts(
            Vec::new(),
            vec![outer_root, inner_root.clone()],
            vec![skill],
            Vec::new(),
            1,
            true,
        )
        .unwrap();

        assert_eq!(scan.candidates.len(), 1);
        assert_eq!(
            path_key(Path::new(&scan.candidates[0].source_root)),
            path_key(&inner_root.join("project-a"))
        );

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn scan_root_kind_only_uses_known_direct_skill_collections() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-scan-root-kind-{}",
            uuid::Uuid::new_v4()
        ));
        let state = SqliteDbState::new(&root).unwrap();
        let collection_named_skills = root.join("workspace").join("skills");
        let project_skill_collection = root
            .join("workspace")
            .join("my-project")
            .join(".agents")
            .join("skills");
        let default_collection = state.app_dir.join("skills");
        assert_eq!(
            super::skill_scan_root_kind(&state, &collection_named_skills),
            super::SkillScanRootKind::ProjectCollection
        );
        assert_eq!(
            super::skill_scan_root_kind(&state, &project_skill_collection),
            super::SkillScanRootKind::DirectSkillCollection
        );
        assert_eq!(
            super::skill_scan_root_kind(&state, &default_collection),
            super::SkillScanRootKind::DirectSkillCollection
        );
        if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
            let user_collection = PathBuf::from(home).join(".cursor").join("skills");
            assert_eq!(
                super::skill_scan_root_kind(&state, &user_collection),
                super::SkillScanRootKind::DirectSkillCollection
            );
        }

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn direct_project_skill_roots_use_the_parent_project_not_the_skills_container() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-direct-project-skill-roots-{}",
            uuid::Uuid::new_v4()
        ));
        let first_project = root.join("my-project");
        let second_project = root.join("other-project");
        let first_skills_root = first_project.join(".agents").join("skills");
        let second_skills_root = second_project.join(".cursor").join("skills");
        let brandkit = first_skills_root.join("brandkit");
        let review_pr = second_skills_root.join("review-pr");
        for directory in [&brandkit, &review_pr] {
            std::fs::create_dir_all(directory).unwrap();
            std::fs::write(
                directory.join("SKILL.md"),
                "---\nname: ignored-metadata\n---",
            )
            .unwrap();
        }

        let scan = build_skill_scan_inventory_from_roots(
            Vec::new(),
            vec![
                SkillScanRoot {
                    path: first_skills_root,
                    kind: SkillScanRootKind::DirectSkillCollection,
                },
                SkillScanRoot {
                    path: second_skills_root,
                    kind: SkillScanRootKind::DirectSkillCollection,
                },
            ],
            vec![brandkit.clone(), review_pr.clone()],
            Vec::new(),
            2,
            true,
        )
        .unwrap();
        let first_project = std::fs::canonicalize(first_project)
            .unwrap()
            .to_string_lossy()
            .to_string();
        let second_project = std::fs::canonicalize(second_project)
            .unwrap()
            .to_string_lossy()
            .to_string();
        let first_skill = std::fs::canonicalize(brandkit)
            .unwrap()
            .to_string_lossy()
            .to_string();
        let second_skill = std::fs::canonicalize(review_pr)
            .unwrap()
            .to_string_lossy()
            .to_string();

        assert_eq!(scan.projects.len(), 2);
        assert!(scan
            .projects
            .iter()
            .all(|project| project.project_name != "skills"));
        let first = scan
            .projects
            .iter()
            .find(|project| project.project_name == "my-project")
            .unwrap();
        let second = scan
            .projects
            .iter()
            .find(|project| project.project_name == "other-project")
            .unwrap();
        assert_eq!(
            path_key(Path::new(&first.project_path)),
            path_key(Path::new(&first_project))
        );
        assert_eq!(
            path_key(Path::new(&second.project_path)),
            path_key(Path::new(&second_project))
        );
        assert_eq!(first.skills.len(), 1);
        assert_eq!(second.skills.len(), 1);
        assert_eq!(first.skills[0].skill_name, "brandkit");
        assert_eq!(second.skills[0].skill_name, "review-pr");
        assert_eq!(
            path_key(Path::new(&first.skills[0].skill_path)),
            path_key(Path::new(&first_skill))
        );
        assert_eq!(
            path_key(Path::new(&second.skills[0].skill_path)),
            path_key(Path::new(&second_skill))
        );
        assert_eq!(
            path_key(Path::new(&first.skills[0].project_path)),
            path_key(Path::new(&first_project))
        );
        assert_eq!(
            path_key(Path::new(&second.skills[0].project_path)),
            path_key(Path::new(&second_project))
        );

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn scan_root_preferences_require_absolute_paths() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-scan-root-paths-{}",
            uuid::Uuid::new_v4()
        ));
        let state = SqliteDbState::new(&root).unwrap();

        assert!(super::save_skill_scan_preferences_inner(
            &state,
            super::SkillScanPreferences {
                roots: vec!["relative/workspaces".into()],
            },
        )
        .is_err());

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn project_scan_skips_scan_root_and_project_root_skill_files() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-scan-root-level-{}",
            uuid::Uuid::new_v4()
        ));
        let scan_root = root.join("workspaces");
        let root_skill = scan_root.join("SKILL.md");
        let project_skill = scan_root.join("project-a").join("SKILL.md");
        std::fs::create_dir_all(project_skill.parent().unwrap()).unwrap();
        std::fs::write(&root_skill, "---\nname: root\n---").unwrap();
        std::fs::write(&project_skill, "---\nname: project\n---").unwrap();

        let mut visited = HashSet::new();
        let mut directories = Vec::new();
        let mut warnings = Vec::new();
        let stop = collect_scanned_skill_directories(
            &scan_root,
            super::SkillScanRootKind::ProjectCollection,
            &mut visited,
            &mut directories,
            &mut warnings,
            &|| false,
            &mut |_| {},
        );

        assert_eq!(stop, super::SkillTraversalStop::Complete);
        assert!(directories.is_empty());
        assert!(warnings.iter().any(|warning| warning.contains("project-a")));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn project_scan_keeps_suffix_style_project_directories_as_first_level_roots() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-suffix-project-scan-{}",
            uuid::Uuid::new_v4()
        ));
        let scan_root = root.join("workspaces");
        let project_root = scan_root.join("demo.agents");
        let skill = project_root
            .join("nested")
            .join(".cursor")
            .join("skills")
            .join("review");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(skill.join("SKILL.md"), "---\nname: review\n---").unwrap();

        let scan = build_skill_scan_inventory_from_parts(
            Vec::new(),
            vec![scan_root],
            vec![skill],
            Vec::new(),
            1,
            true,
        )
        .unwrap();

        assert_eq!(scan.candidates.len(), 1);
        assert_eq!(
            path_key(Path::new(&scan.candidates[0].source_root)),
            path_key(&project_root)
        );
        assert_eq!(
            scan.candidates[0].source_relative_path,
            "nested/.cursor/skills/review"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn project_scan_skips_system_installer_and_package_cache_directories() {
        for directory in [
            "HashiCorp",
            "Program Files",
            "Program Files (x86)",
            "ProgramData",
            "AppData",
            "Config.Msi",
            "PerfLogs",
            "IntelOptaneData",
            "CodexSandboxOffline",
            ".next",
            ".cache",
            "tmp",
            "temp",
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
    fn all_project_scan_uses_fixed_drive_roots() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-all-project-roots-{}",
            uuid::Uuid::new_v4()
        ));
        let state = SqliteDbState::new(&root).unwrap();

        let all_projects = skill_scan_roots(
            &state,
            &SkillScanScope {
                mode: "allProjects".into(),
                roots: Vec::new(),
            },
        )
        .unwrap();
        assert_eq!(
            all_projects
                .iter()
                .map(|path| path_key(path))
                .collect::<Vec<_>>(),
            local_fixed_drive_roots()
                .iter()
                .map(|path| path_key(path))
                .collect::<Vec<_>>(),
        );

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

    #[test]
    fn safe_skill_files_reject_oversized_and_non_utf8_content() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-safe-skill-file-{}",
            uuid::Uuid::new_v4()
        ));
        let skill = root.join("review");
        std::fs::create_dir_all(&skill).unwrap();
        let skill_file = skill.join("SKILL.md");

        std::fs::write(&skill_file, [0xff, 0xfe]).unwrap();
        assert!(parse_skill_md(&skill_file)
            .unwrap_err()
            .contains("valid UTF-8"));
        assert!(inspect_skill_path_inner(&skill).is_err());

        std::fs::write(&skill_file, vec![b'a'; MAX_SKILL_FILE_SIZE as usize + 1]).unwrap();
        assert!(parse_skill_md(&skill_file)
            .unwrap_err()
            .contains("exceeds 1 MiB"));
        let health = evaluate_skill_health(&Skill {
            central_path: skill.to_string_lossy().to_string(),
            ..Default::default()
        });
        assert_eq!(health.0, "error");

        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn scan_inspection_adoption_and_health_reject_linked_skill_files() {
        use std::os::unix::fs::symlink;

        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-linked-skill-file-{}",
            uuid::Uuid::new_v4()
        ));
        let collection = root.join("collection");
        let project = collection.join("project");
        let skill = project.join(".agents").join("skills").join("review");
        let source = root.join("source.md");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(&source, "---\nname: review\n---").unwrap();
        symlink(&source, skill.join("SKILL.md")).unwrap();

        let mut visited = HashSet::new();
        let mut directories = Vec::new();
        let mut warnings = Vec::new();
        collect_scanned_skill_directories(
            &collection,
            SkillScanRootKind::ProjectCollection,
            &mut visited,
            &mut directories,
            &mut warnings,
            &|| false,
            &mut |_| {},
        );
        assert!(directories.is_empty());
        assert!(warnings.iter().any(|warning| warning.contains("link")));
        assert!(inspect_skill_path_inner(&skill).is_err());
        assert_eq!(
            evaluate_skill_health(&Skill {
                central_path: skill.to_string_lossy().to_string(),
                ..Default::default()
            })
            .0,
            "error"
        );

        let state = SqliteDbState::new(&root.join("app")).unwrap();
        assert!(adopt_scanned_skills_inner(
            &state,
            vec![skill.to_string_lossy().to_string()],
            SkillScanScope {
                mode: "selectedRoots".into(),
                roots: vec![collection.to_string_lossy().to_string()],
            },
            Vec::new(),
        )
        .is_err());

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn real_scan_preview_then_adoption_uses_the_same_safe_inventory_path() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-real-scan-adopt-{}",
            uuid::Uuid::new_v4()
        ));
        let collection = root.join("collection");
        let skill = collection
            .join("project")
            .join(".agents")
            .join("skills")
            .join("review");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(
            skill.join("SKILL.md"),
            "---\ndescription: Review changes\ntags: [review]\n---",
        )
        .unwrap();
        let state = SqliteDbState::new(&root.join("app")).unwrap();
        let scope = SkillScanScope {
            mode: "selectedRoots".into(),
            roots: vec![collection.to_string_lossy().to_string()],
        };
        let scan_roots =
            super::skill_scan_roots_with_kind(&state, skill_scan_roots(&state, &scope).unwrap());
        let mut visited = HashSet::new();
        let mut directories = Vec::new();
        let mut warnings = Vec::new();
        let stop = collect_scanned_skill_directories(
            &scan_roots[0].path,
            scan_roots[0].kind,
            &mut visited,
            &mut directories,
            &mut warnings,
            &|| false,
            &mut |_| {},
        );
        let preview = build_skill_scan_inventory_from_roots(
            Vec::new(),
            scan_roots,
            directories,
            warnings,
            visited.len(),
            stop == super::SkillTraversalStop::Complete,
        )
        .unwrap();
        assert_eq!(preview.candidates.len(), 1);
        assert_eq!(preview.candidates[0].status, "new");

        let adopted = adopt_scanned_skills_inner(
            &state,
            vec![preview.candidates[0].absolute_path.clone()],
            scope,
            Vec::new(),
        )
        .unwrap();
        assert_eq!(adopted.len(), 1);
        assert_eq!(adopted[0].name, "review");
        assert_eq!(adopted[0].description.as_deref(), Some("Review changes"));

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn adoption_and_first_level_project_enumeration_apply_hard_limits() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-project-enumeration-limit-{}",
            uuid::Uuid::new_v4()
        ));
        for name in ["one", "two", "three"] {
            std::fs::create_dir_all(root.join(name)).unwrap();
        }
        let (projects, inspected, reached_limit) =
            collect_project_directories_with_limit(&root, 2).unwrap();
        assert_eq!(projects.len(), 2);
        assert_eq!(inspected, 2);
        assert!(reached_limit);

        let state = SqliteDbState::new(&root.join("app")).unwrap();
        let too_many = vec![String::new(); MAX_SKILL_ADOPTION_PATHS + 1];
        assert!(adopt_scanned_skills_inner(
            &state,
            too_many.clone(),
            SkillScanScope::default(),
            Vec::new(),
        )
        .unwrap_err()
        .contains("more than 5000"));
        assert!(adopt_scanned_skills_inner(
            &state,
            Vec::new(),
            SkillScanScope::default(),
            too_many,
        )
        .unwrap_err()
        .contains("more than 5000"));

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn git_health_marks_dirty_worktrees_stale_and_source_updates_require_matching_origin() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-git-health-dirty-{}",
            uuid::Uuid::new_v4()
        ));
        let checkout = root.join("checkout");
        std::fs::create_dir_all(&checkout).unwrap();
        std::fs::write(checkout.join("SKILL.md"), "---\nname: review\n---").unwrap();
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
        run_git(
            &["remote", "add", "origin", "https://example.com/old.git"],
            Some(&checkout),
        )
        .unwrap();
        run_git(&["add", "SKILL.md"], Some(&checkout)).unwrap();
        run_git(&["commit", "-m", "fixture"], Some(&checkout)).unwrap();
        let revision = run_git(&["rev-parse", "HEAD"], Some(&checkout)).unwrap();
        std::fs::write(checkout.join("SKILL.md"), "dirty").unwrap();

        let skill = Skill {
            source_type: "git".into(),
            source_url: Some("https://example.com/old.git".into()),
            central_path: checkout.to_string_lossy().to_string(),
            content_hash: Some(revision),
            ..Default::default()
        };
        let health = evaluate_skill_health(&skill);
        assert_eq!(health.0, "stale");
        assert!(health
            .1
            .as_deref()
            .is_some_and(|message| message.contains("local changes")));

        let update = CreateSkillPayload {
            name: "review".into(),
            source_type: Some("git".into()),
            source_url: Some("https://example.com/new.git".into()),
            central_path: Some(checkout.to_string_lossy().to_string()),
            ..Default::default()
        };
        assert!(validate_existing_git_checkout_update(&skill, &update)
            .unwrap_err()
            .contains("Cannot change Git source URL"));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn git_remote_branch_check_detects_advancement_and_missing_branches() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-git-remote-branch-{}",
            uuid::Uuid::new_v4()
        ));
        let remote = root.join("remote.git");
        let seed = root.join("seed");
        let checkout = root.join("checkout");
        std::fs::create_dir_all(&root).unwrap();
        run_git(&["init", "--bare", remote.to_string_lossy().as_ref()], None).unwrap();
        std::fs::create_dir_all(&seed).unwrap();
        run_git(&["init"], Some(&seed)).unwrap();
        run_git(&["config", "user.name", "Agent Toolbox Test"], Some(&seed)).unwrap();
        run_git(
            &["config", "user.email", "agent-toolbox@example.invalid"],
            Some(&seed),
        )
        .unwrap();
        std::fs::write(seed.join("SKILL.md"), "first").unwrap();
        run_git(&["add", "SKILL.md"], Some(&seed)).unwrap();
        run_git(&["commit", "-m", "first"], Some(&seed)).unwrap();
        run_git(&["branch", "-M", "main"], Some(&seed)).unwrap();
        run_git(
            &["remote", "add", "origin", remote.to_string_lossy().as_ref()],
            Some(&seed),
        )
        .unwrap();
        run_git(&["push", "-u", "origin", "main"], Some(&seed)).unwrap();
        run_git(
            &[
                "clone",
                "--branch",
                "main",
                remote.to_string_lossy().as_ref(),
                checkout.to_string_lossy().as_ref(),
            ],
            None,
        )
        .unwrap();

        let local_revision = run_git(&["rev-parse", "HEAD"], Some(&checkout)).unwrap();
        assert_eq!(
            super::check_git_remote_branch(&checkout, "main").unwrap(),
            local_revision
        );

        std::fs::write(seed.join("SKILL.md"), "second").unwrap();
        run_git(&["add", "SKILL.md"], Some(&seed)).unwrap();
        run_git(&["commit", "-m", "second"], Some(&seed)).unwrap();
        run_git(&["push", "origin", "main"], Some(&seed)).unwrap();
        assert_ne!(
            super::check_git_remote_branch(&checkout, "main").unwrap(),
            local_revision
        );
        assert!(super::check_git_remote_branch(&checkout, "deleted")
            .unwrap_err()
            .contains("unavailable or was deleted"));

        let _ = std::fs::remove_dir_all(root);
    }
}
