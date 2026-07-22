use crate::tools::types::{InstallMethod, Tool};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const MAX_DOWNLOAD_BYTES: u64 = 512 * 1024 * 1024;

pub async fn install_with_method(
    _app: &tauri::AppHandle,
    _tool: &Tool,
    method: &InstallMethod,
) -> Result<String, String> {
    match method.method_type.as_str() {
        "winget" => install_winget(method),
        "brew" => install_brew(method),
        "manual" => Ok("manual".into()),
        "download" => install_download(method).await,
        "extract" => install_extract(method).await,
        _ => Err(format!(
            "Unsupported install method: {}",
            method.method_type
        )),
    }?;
    Ok(method.id.clone())
}

fn install_brew(method: &InstallMethod) -> Result<String, String> {
    let package = method
        .config
        .get("package")
        .and_then(|v| v.as_str())
        .ok_or("Missing package name")?;
    let is_cask = method
        .config
        .get("cask")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let mut command = std::process::Command::new("brew");
    command.arg("install");
    if is_cask {
        command.arg("--cask");
    }
    let output = command
        .arg(package)
        .output()
        .map_err(|e| format!("Failed to run brew: {e}"))?;
    if output.status.success() {
        Ok("brew".into())
    } else {
        Err(format!(
            "brew install failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

fn install_winget(method: &InstallMethod) -> Result<String, String> {
    let package = method
        .config
        .get("package")
        .and_then(|v| v.as_str())
        .ok_or("Missing package name")?;
    let output = std::process::Command::new("winget")
        .args([
            "install",
            "-e",
            "--id",
            package,
            "--accept-source-agreements",
            "--accept-package-agreements",
        ])
        .output()
        .map_err(|e| format!("Failed to run winget: {}", e))?;
    if output.status.success() {
        Ok("winget".into())
    } else {
        Err(format!(
            "winget install failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

async fn install_download(method: &InstallMethod) -> Result<String, String> {
    let args: Vec<String> = method
        .config
        .get("install_args")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let (temporary_dir, dest) = download_verified(method, "installer").await?;
    let mut cmd = tokio::process::Command::new(&dest);
    for arg in &args {
        cmd.arg(arg);
    }
    let output = cmd
        .output()
        .await
        .map_err(|e| format!("Failed to launch installer: {}", e));
    let _ = std::fs::remove_dir_all(&temporary_dir);
    let output = output?;
    if !output.status.success() {
        return Err(format!(
            "Installer failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok("download".into())
}

async fn install_extract(method: &InstallMethod) -> Result<String, String> {
    let dest_dir = method
        .config
        .get("dest")
        .and_then(|v| v.as_str())
        .filter(|path| !path.trim().is_empty())
        .ok_or("Extract installs require a destination directory")?;
    let target = std::path::PathBuf::from(dest_dir);
    if !target.is_absolute()
        || target.parent().is_none()
        || target
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err("Extract destination must be an absolute non-root directory".into());
    }
    std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    let (temporary_dir, dest) = download_verified(method, "archive.zip").await?;
    let filename = dest
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let extract_result = if filename.ends_with(".tar.gz") || filename.ends_with(".tgz") {
        (|| {
            let file = std::fs::File::open(&dest).map_err(|e| e.to_string())?;
            let decoder = flate2::read::GzDecoder::new(file);
            let mut archive = tar::Archive::new(decoder);
            archive
                .unpack(&target)
                .map_err(|e| format!("Extract failed: {e}"))
        })()
    } else if filename.ends_with(".zip") {
        (|| {
            let file = std::fs::File::open(&dest).map_err(|e| e.to_string())?;
            let mut archive =
                zip::ZipArchive::new(file).map_err(|e| format!("Invalid zip: {e}"))?;
            archive
                .extract(&target)
                .map_err(|e| format!("Extract failed: {e}"))
        })()
    } else {
        Err("Extract installs support .zip, .tar.gz, and .tgz archives".into())
    };
    let _ = std::fs::remove_dir_all(&temporary_dir);
    extract_result?;
    Ok("extract".into())
}

async fn download_verified(
    method: &InstallMethod,
    fallback_name: &str,
) -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    let (url, expected_hash) = validate_download_request(method)?;
    let filename = url
        .path_segments()
        .and_then(|mut segments| segments.rfind(|segment| !segment.is_empty()))
        .filter(|name| !name.contains(['/', '\\']))
        .unwrap_or(fallback_name)
        .to_string();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(300))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                attempt.error("too many download redirects")
            } else if attempt.url().scheme() != "https" {
                attempt.error("download redirected to a non-HTTPS URL")
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("Download failed: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Download failed: {error}"))?;
    if response
        .content_length()
        .is_some_and(|length| length > MAX_DOWNLOAD_BYTES)
    {
        return Err("Download exceeds the 512 MiB safety limit".into());
    }
    let bytes = response.bytes().await.map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_DOWNLOAD_BYTES {
        return Err("Download exceeds the 512 MiB safety limit".into());
    }
    let actual_hash = format!("{:x}", Sha256::digest(&bytes));
    if actual_hash != expected_hash {
        return Err(format!(
            "SHA-256 mismatch: expected {expected_hash}, received {actual_hash}"
        ));
    }
    let temporary_dir =
        std::env::temp_dir().join(format!("agent-toolbox-download-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&temporary_dir)
        .map_err(|error| format!("Failed to create temporary directory: {error}"))?;
    let destination = temporary_dir.join(filename);
    if let Err(error) = std::fs::write(&destination, &bytes) {
        let _ = std::fs::remove_dir_all(&temporary_dir);
        return Err(format!("Failed to save download: {error}"));
    }
    Ok((temporary_dir, destination))
}

fn validate_download_request(method: &InstallMethod) -> Result<(url::Url, String), String> {
    let raw_url = method
        .config
        .get("url")
        .and_then(|value| value.as_str())
        .ok_or("Missing download URL")?;
    let url = url::Url::parse(raw_url).map_err(|error| format!("Invalid download URL: {error}"))?;
    if url.scheme() != "https" {
        return Err("Downloads must use HTTPS".into());
    }
    let expected_hash = method
        .config
        .get("sha256")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if expected_hash.len() != 64
        || !expected_hash
            .chars()
            .all(|character| character.is_ascii_hexdigit())
    {
        return Err("A valid 64-character SHA-256 checksum is required".into());
    }
    Ok((url, expected_hash))
}

pub fn launch_tool(tool: &Tool) -> Result<(), String> {
    let name_lower = tool.name.to_ascii_lowercase();
    if matches!(
        name_lower.as_str(),
        "claude cli" | "codex cli" | "grok cli" | "gemini cli" | "qwen code"
    ) {
        return launch_cli_tool(&name_lower);
    }
    let exe = tool
        .executable_path
        .as_ref()
        .or(tool.executable.as_ref())
        .ok_or("No executable specified")?;
    let exe = expand_env_vars(exe);
    let exe_path = if Path::new(&exe).is_absolute() {
        std::path::PathBuf::from(&exe)
    } else if let Some(install_path) = &tool.install_path {
        Path::new(&expand_env_vars(install_path)).join(&exe)
    } else if let Some(detected) = detect_tool_installed(tool) {
        Path::new(&detected).join(&exe)
    } else {
        return Err("Cannot resolve executable path".into());
    };

    if !exe_path.exists() {
        if let Some(found) = find_exe_by_tool_name(&tool.name) {
            let mut cmd = std::process::Command::new(&found);
            if let Some(args) = &tool.launch_args {
                for arg in args {
                    cmd.arg(arg);
                }
            }
            if let Some(dir) = found.parent() {
                cmd.current_dir(dir);
            }
            cmd.spawn()
                .map_err(|e| format!("Failed to launch: {}", e))?;
            return Ok(());
        }
        return Err(format!("Executable not found: {}", exe_path.display()));
    }
    let mut cmd = std::process::Command::new(&exe_path);
    if let Some(args) = &tool.launch_args {
        for arg in args {
            cmd.arg(arg);
        }
    }
    if let Some(dir) = &tool.working_dir {
        cmd.current_dir(expand_env_vars(dir));
    } else if let Some(dir) = exe_path.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to launch: {}", e))?;
    Ok(())
}

fn launch_cli_tool(name_lower: &str) -> Result<(), String> {
    let command = match name_lower {
        "claude cli" => "claude",
        "codex cli" => "codex",
        "grok cli" => "grok",
        "gemini cli" => "gemini",
        "qwen code" => "qwen",
        _ => return Err("Unknown CLI tool".into()),
    };
    std::process::Command::new("cmd")
        .args(["/C", "start", "cmd", "/K", command])
        .spawn()
        .map_err(|e| format!("Failed to launch CLI tool {}: {}", command, e))?;
    Ok(())
}

fn find_exe_by_tool_name(tool_name: &str) -> Option<std::path::PathBuf> {
    let exe_name = format!("{}.exe", tool_name);
    let lookup_command = if cfg!(windows) { "where" } else { "which" };
    if let Ok(output) = std::process::Command::new(lookup_command)
        .arg(&exe_name)
        .output()
    {
        if output.status.success() {
            if let Some(path) = String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::trim)
                .find(|path| !path.is_empty())
            {
                let path = std::path::PathBuf::from(path);
                if path.is_file() {
                    return Some(path);
                }
            }
        }
    }
    let mut roots = Vec::new();
    for variable in ["LOCALAPPDATA", "PROGRAMFILES", "ProgramFiles(x86)", "HOME"] {
        if let Ok(root) = std::env::var(variable) {
            roots.push(std::path::PathBuf::from(root));
        }
    }
    roots.extend([
        std::path::PathBuf::from("/usr/local/bin"),
        std::path::PathBuf::from("/opt/homebrew/bin"),
    ]);
    for root in roots {
        if let Some(found) = search_exe_recursive(&root, &exe_name, 0, 3) {
            return Some(found);
        }
    }
    None
}

fn search_exe_recursive(
    dir: &Path,
    exe_name: &str,
    depth: usize,
    max: usize,
) -> Option<std::path::PathBuf> {
    if depth > max || !dir.is_dir() {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for e in entries.flatten() {
        let p = e.path();
        let Some(n) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if p.is_dir() && depth < max {
            let lower = n.to_lowercase();
            if lower == "windows"
                || lower == "node_modules"
                || lower == "$recycle.bin"
                || lower.starts_with('.')
            {
                continue;
            }
            if let Some(found) = search_exe_recursive(&p, exe_name, depth + 1, max) {
                return Some(found);
            }
        } else if p.is_file() && n.to_lowercase() == exe_name.to_lowercase() {
            return Some(p);
        }
    }
    None
}

pub fn uninstall_tool(tool: &Tool) -> Result<(), String> {
    let method = tool.install_method_used.as_deref();
    let install_method = tool
        .install_methods
        .iter()
        .find(|m| Some(m.id.as_str()) == method)
        .or_else(|| tool.install_methods.first());
    match install_method.map(|m| m.method_type.as_str()) {
        Some("winget") => {
            let package = install_method
                .and_then(|m| m.config.get("package"))
                .and_then(|v| v.as_str())
                .or(tool.install_path.as_deref())
                .ok_or("No package info for uninstall")?;
            let output = std::process::Command::new("winget")
                .args([
                    "uninstall",
                    "-e",
                    "--id",
                    package,
                    "--accept-source-agreements",
                ])
                .output()
                .map_err(|e| format!("winget uninstall failed: {}", e))?;
            if !output.status.success() {
                return Err(format!(
                    "Uninstall failed: {}",
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
        }
        Some("brew") => {
            let package = install_method
                .and_then(|m| m.config.get("package"))
                .and_then(|v| v.as_str())
                .ok_or("No package info for uninstall")?;
            let output = std::process::Command::new("brew")
                .args(["uninstall", package])
                .output()
                .map_err(|e| format!("brew uninstall failed: {e}"))?;
            if !output.status.success() {
                return Err(format!(
                    "Uninstall failed: {}",
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
        }
        _ => {
            return Err(
                "This installation method does not provide a safe unattended uninstall.".into(),
            )
        }
    }
    Ok(())
}

pub fn detect_tool_installed(tool: &Tool) -> Option<String> {
    for pattern in &tool.detect_paths {
        let expanded = expand_env_vars(pattern);
        let path = Path::new(&expanded);
        if !expanded.is_empty() && path.exists() {
            return Some(if path.is_dir() {
                normalize_path_string(path)
            } else {
                path.parent()
                    .map(normalize_path_string)
                    .unwrap_or_else(|| expanded.to_string())
            });
        }
    }
    if let Some(install_path) = &tool.install_path {
        let expanded = expand_env_vars(install_path);
        let path = Path::new(&expanded);
        if !expanded.is_empty() && path.exists() {
            return Some(normalize_path_string(path));
        }
    }
    None
}

fn normalize_path_string(path: &Path) -> String {
    path.components()
        .collect::<std::path::PathBuf>()
        .to_string_lossy()
        .to_string()
}

fn expand_env_vars(path: &str) -> String {
    let mut result = path.to_string();
    for var in &[
        "APPDATA",
        "LOCALAPPDATA",
        "PROGRAMFILES",
        "USERPROFILE",
        "HOME",
        "ProgramFiles(x86)",
        "ProgramW6432",
    ] {
        if let Ok(val) = std::env::var(var) {
            result = result.replace(&format!("%{}%", var), &val);
        }
    }
    result
}

pub fn scan_for_agent_tools_controlled(
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(&Path, usize),
) -> (Vec<DiscoveredTool>, bool) {
    scan_for_agent_tools_matching(None, cancelled, progress)
}

pub fn scan_for_named_agent_tools_controlled(
    names: &[String],
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(&Path, usize),
) -> (Vec<DiscoveredTool>, bool) {
    let selected_names = names
        .iter()
        .map(|name| name.trim().to_ascii_lowercase())
        .filter(|name| !name.is_empty())
        .collect::<HashSet<_>>();
    if selected_names.is_empty() {
        return (Vec::new(), false);
    }
    scan_for_agent_tools_matching(Some(&selected_names), cancelled, progress)
}

fn scan_for_agent_tools_matching(
    selected_names: Option<&HashSet<String>>,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(&Path, usize),
) -> (Vec<DiscoveredTool>, bool) {
    let mut results = Vec::new();
    let home = home_dir();
    let mut unresolved_desktop_tools = Vec::new();
    for entry in KNOWN_TOOL_DEFINITIONS {
        if cancelled() {
            return (results, true);
        }
        if selected_names
            .is_some_and(|names| !names.contains(&entry.display_name.to_ascii_lowercase()))
        {
            continue;
        }
        // 1. 查已知 exe 路径
        if let Some(exe_path) = check_known_paths(entry.known_exe_paths) {
            let parent = Path::new(&exe_path)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            let exe_name = Path::new(&exe_path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            results.push(DiscoveredTool {
                name: entry.display_name.into(),
                install_path: parent,
                executable: exe_name,
                exe_path,
            });
            continue;
        }
        // 2. CLI 工具查配置目录
        if entry.cli_command.is_some() {
            let has_config = entry
                .detect_dirs
                .iter()
                .any(|dir| resolve_detect_dir(dir, home.as_deref()).exists());
            if has_config {
                if let Some(config_dir) = entry.detect_dirs.iter().find_map(|dir| {
                    let p = resolve_detect_dir(dir, home.as_deref());
                    p.exists().then_some(p)
                }) {
                    results.push(DiscoveredTool {
                        name: entry.display_name.into(),
                        install_path: config_dir.to_string_lossy().to_string(),
                        executable: entry.cli_command.unwrap_or("").into(),
                        exe_path: String::new(),
                    });
                }
            }
            continue;
        }
        // 3. 非 CLI 工具 → 全盘搜 {display_name}.exe
        unresolved_desktop_tools.push(entry);
    }

    let wanted_executables = unresolved_desktop_tools
        .iter()
        .flat_map(|entry| executable_names(entry))
        .collect::<HashSet<_>>();
    let (full_disk_matches, was_cancelled) =
        find_executables_on_local_drives(&wanted_executables, cancelled, progress);
    if was_cancelled {
        return (results, true);
    }
    for entry in unresolved_desktop_tools {
        if let Some(found) = executable_names(entry)
            .iter()
            .filter_map(|name| full_disk_matches.get(name))
            .max_by_key(|path| executable_candidate_score(path))
        {
            let parent = found
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            let exe_name = found
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            results.push(DiscoveredTool {
                name: entry.display_name.into(),
                install_path: parent,
                executable: exe_name,
                exe_path: found.to_string_lossy().to_string(),
            });
        }
    }
    results.sort_by(|a, b| a.name.cmp(&b.name));
    results.dedup_by(|a, b| a.name == b.name);
    (results, false)
}

fn executable_names(entry: &ToolDefinition) -> Vec<String> {
    let mut names = vec![format!("{}.exe", entry.display_name).to_ascii_lowercase()];
    names.extend(entry.known_exe_paths.iter().filter_map(|path| {
        Path::new(path)
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_ascii_lowercase)
    }));
    names.sort();
    names.dedup();
    names
}

fn find_executables_on_local_drives(
    wanted: &HashSet<String>,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(&Path, usize),
) -> (HashMap<String, PathBuf>, bool) {
    if wanted.is_empty() {
        return (HashMap::new(), false);
    }

    let mut found = HashMap::new();
    let mut scanned = 0usize;
    for root in local_fixed_drive_roots() {
        let (complete, was_cancelled) = scan_executables_in_root_controlled(
            &root,
            wanted,
            &mut found,
            cancelled,
            progress,
            &mut scanned,
        );
        if was_cancelled {
            return (found, true);
        }
        if complete {
            break;
        }
    }
    (found, false)
}

#[cfg(test)]
fn scan_executables_in_root(
    root: &Path,
    wanted: &HashSet<String>,
    found: &mut HashMap<String, PathBuf>,
) -> bool {
    let mut scanned = 0;
    scan_executables_in_root_controlled(
        root,
        wanted,
        found,
        &|| false,
        &mut |_, _| {},
        &mut scanned,
    )
    .0
}

fn scan_executables_in_root_controlled(
    root: &Path,
    wanted: &HashSet<String>,
    found: &mut HashMap<String, PathBuf>,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(&Path, usize),
    scanned: &mut usize,
) -> (bool, bool) {
    let mut pending_directories = vec![root.to_path_buf()];
    while let Some(directory) = pending_directories.pop() {
        if cancelled() {
            return (false, true);
        }
        *scanned += 1;
        progress(&directory, *scanned);
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            if cancelled() {
                return (false, true);
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if file_type.is_dir() {
                if !is_directory_link(&path, file_type.is_symlink())
                    && !should_skip_full_disk_directory(&path)
                {
                    pending_directories.push(path);
                }
                continue;
            }
            if !file_type.is_file() {
                continue;
            }
            let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let normalized_name = file_name.to_ascii_lowercase();
            if !wanted.contains(&normalized_name) {
                continue;
            }
            let should_replace = found
                .get(&normalized_name)
                .map(|current| {
                    executable_candidate_score(&path) > executable_candidate_score(current)
                })
                .unwrap_or(true);
            if should_replace {
                found.insert(normalized_name, path);
                if wanted.iter().all(|name| {
                    found
                        .get(name)
                        .is_some_and(|candidate| is_primary_executable_candidate(candidate))
                }) {
                    return (true, false);
                }
            }
        }
    }
    (false, false)
}

#[cfg(windows)]
fn is_directory_link(path: &Path, is_symlink: bool) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    is_symlink
        || std::fs::symlink_metadata(path)
            .map(|metadata| metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
            .unwrap_or(true)
}

#[cfg(not(windows))]
fn is_directory_link(_path: &Path, is_symlink: bool) -> bool {
    is_symlink
}

fn should_skip_full_disk_directory(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(
        name.as_str(),
        "$recycle.bin"
            | "system volume information"
            | "windows"
            | "recovery"
            | "node_modules"
            | ".git"
            | "target"
    )
}

fn executable_candidate_score(path: &Path) -> i32 {
    let stem = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let parent_matches = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case(&stem));
    let nested_component_penalty = path
        .components()
        .filter(|component| {
            let value = component.as_os_str().to_string_lossy();
            matches!(
                value.to_ascii_lowercase().as_str(),
                "resources" | "extensions" | "plugins"
            )
        })
        .count() as i32;

    i32::from(parent_matches) * 1_000
        - nested_component_penalty * 200
        - path.components().count() as i32
}

fn is_primary_executable_candidate(path: &Path) -> bool {
    let stem = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let parent_matches = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case(stem));
    let is_nested_component = path.components().any(|component| {
        let value = component.as_os_str().to_string_lossy();
        matches!(
            value.to_ascii_lowercase().as_str(),
            "resources" | "extensions" | "plugins"
        )
    });
    parent_matches && !is_nested_component
}

#[cfg(windows)]
fn local_fixed_drive_roots() -> Vec<PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};

    const DRIVE_FIXED: u32 = 3;
    let drive_mask = unsafe { GetLogicalDrives() };
    let mut roots = (0..26)
        .filter(|index| drive_mask & (1 << index) != 0)
        .filter_map(|index| {
            let letter = (b'A' + index as u8) as char;
            let root = format!("{letter}:\\");
            let mut wide_root = root.encode_utf16().collect::<Vec<_>>();
            wide_root.push(0);
            (unsafe { GetDriveTypeW(wide_root.as_ptr()) } == DRIVE_FIXED)
                .then(|| PathBuf::from(root))
        })
        .collect::<Vec<_>>();
    let system_root = std::env::var("SystemDrive")
        .ok()
        .map(|drive| format!("{}\\", drive.trim_end_matches(['\\', '/'])));
    if let Some(system_root) = system_root {
        roots.sort_by_key(|root| root.to_string_lossy().eq_ignore_ascii_case(&system_root));
    }
    roots
}

#[cfg(not(windows))]
fn local_fixed_drive_roots() -> Vec<PathBuf> {
    vec![PathBuf::from("/")]
}

struct ToolDefinition {
    display_name: &'static str,
    detect_dirs: &'static [&'static str],
    known_exe_paths: &'static [&'static str],
    cli_command: Option<&'static str>,
}

static KNOWN_TOOL_DEFINITIONS: &[ToolDefinition] = &[
    ToolDefinition {
        display_name: "Claude CLI",
        detect_dirs: &["~/.claude"],
        known_exe_paths: &[],
        cli_command: Some("claude"),
    },
    ToolDefinition {
        display_name: "Codex CLI",
        detect_dirs: &["~/.codex"],
        known_exe_paths: &[],
        cli_command: Some("codex"),
    },
    ToolDefinition {
        display_name: "Grok CLI",
        detect_dirs: &["~/.grok"],
        known_exe_paths: &[],
        cli_command: Some("grok"),
    },
    ToolDefinition {
        display_name: "Gemini CLI",
        detect_dirs: &["~/.gemini"],
        known_exe_paths: &[],
        cli_command: Some("gemini"),
    },
    ToolDefinition {
        display_name: "Qwen Code",
        detect_dirs: &["~/.qwen"],
        known_exe_paths: &[],
        cli_command: Some("qwen"),
    },
    ToolDefinition {
        display_name: "Cursor",
        detect_dirs: &["~/.cursor"],
        known_exe_paths: &[
            "%LOCALAPPDATA%/Programs/Cursor/Cursor.exe",
            "C:/Program Files/Cursor/Cursor.exe",
            "%USERPROFILE%/AppData/Local/Programs/Cursor/Cursor.exe",
        ],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "VS Code",
        detect_dirs: &["%APPDATA%/Code"],
        known_exe_paths: &[
            "%LOCALAPPDATA%/Programs/Microsoft VS Code/Code.exe",
            "C:/Program Files/Microsoft VS Code/Code.exe",
            "%USERPROFILE%/AppData/Local/Programs/Microsoft VS Code/Code.exe",
        ],
        cli_command: Some("code"),
    },
    ToolDefinition {
        display_name: "Zed",
        detect_dirs: &["%APPDATA%/Zed"],
        known_exe_paths: &[
            "%LOCALAPPDATA%/Programs/Zed/Zed.exe",
            "C:/Program Files/Zed/Zed.exe",
        ],
        cli_command: Some("zed"),
    },
    ToolDefinition {
        display_name: "Trae",
        detect_dirs: &["%APPDATA%/Trae"],
        known_exe_paths: &["%LOCALAPPDATA%/Programs/Trae/Trae.exe"],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "Trae CN",
        detect_dirs: &["%APPDATA%/Trae CN"],
        known_exe_paths: &["%LOCALAPPDATA%/Programs/Trae CN/Trae CN.exe"],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "Devin",
        detect_dirs: &["%APPDATA%/Devin", "~/.devin", "~/.factory"],
        known_exe_paths: &[],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "ChatGPT Desktop",
        detect_dirs: &["%APPDATA%/ChatGPT"],
        known_exe_paths: &["%LOCALAPPDATA%/Programs/ChatGPT/ChatGPT.exe"],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "Claude Desktop",
        detect_dirs: &[],
        known_exe_paths: &[
            "%LOCALAPPDATA%/Programs/AnthropicClaude/Claude.exe",
            "%LOCALAPPDATA%/Programs/Claude/Claude.exe",
            "C:/Program Files/Claude/Claude.exe",
            "%USERPROFILE%/AppData/Local/Programs/AnthropicClaude/Claude.exe",
        ],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "Ollama",
        detect_dirs: &["~/.ollama"],
        known_exe_paths: &[
            "%LOCALAPPDATA%/Programs/Ollama/ollama.exe",
            "%USERPROFILE%/AppData/Local/Programs/Ollama/ollama.exe",
        ],
        cli_command: Some("ollama"),
    },
    ToolDefinition {
        display_name: "LM Studio",
        detect_dirs: &["~/.cache/lm-studio"],
        known_exe_paths: &["%LOCALAPPDATA%/Programs/LM Studio/LM Studio.exe"],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "Warp",
        detect_dirs: &["~/.warp"],
        known_exe_paths: &["%LOCALAPPDATA%/Programs/Warp/Warp.exe"],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "Tabby",
        detect_dirs: &["%APPDATA%/tabby"],
        known_exe_paths: &["%LOCALAPPDATA%/Programs/Tabby/Tabby.exe"],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "Obsidian",
        detect_dirs: &["%APPDATA%/obsidian"],
        known_exe_paths: &[
            "%LOCALAPPDATA%/Programs/Obsidian/Obsidian.exe",
            "%USERPROFILE%/AppData/Local/Programs/Obsidian/Obsidian.exe",
        ],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "Postman",
        detect_dirs: &["%APPDATA%/Postman"],
        known_exe_paths: &[
            "%LOCALAPPDATA%/Programs/Postman/Postman.exe",
            "%USERPROFILE%/AppData/Local/Programs/Postman/Postman.exe",
        ],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "Docker Desktop",
        detect_dirs: &["~/.docker"],
        known_exe_paths: &[
            "C:/Program Files/Docker/Docker/Docker Desktop.exe",
            "%USERPROFILE%/AppData/Local/Programs/Docker Desktop/Docker Desktop.exe",
        ],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "GitHub Desktop",
        detect_dirs: &["%APPDATA%/GitHub Desktop"],
        known_exe_paths: &["%LOCALAPPDATA%/GitHubDesktop/GitHubDesktop.exe"],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "Figma",
        detect_dirs: &["%APPDATA%/Figma"],
        known_exe_paths: &["%LOCALAPPDATA%/Programs/Figma/Figma.exe"],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "Notion",
        detect_dirs: &["%APPDATA%/Notion"],
        known_exe_paths: &["%LOCALAPPDATA%/Programs/Notion/Notion.exe"],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "Discord",
        detect_dirs: &["%APPDATA%/discord"],
        known_exe_paths: &["%LOCALAPPDATA%/Discord/Discord.exe"],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "Slack",
        detect_dirs: &["%APPDATA%/Slack"],
        known_exe_paths: &["%LOCALAPPDATA%/slack/slack.exe"],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "Insomnia",
        detect_dirs: &["%APPDATA%/Insomnia"],
        known_exe_paths: &["%LOCALAPPDATA%/Programs/Insomnia/Insomnia.exe"],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "Bolt",
        detect_dirs: &["%APPDATA%/bolt"],
        known_exe_paths: &[],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "Kiro",
        detect_dirs: &["%APPDATA%/Kiro"],
        known_exe_paths: &[
            "%LOCALAPPDATA%/Programs/Kiro/Kiro.exe",
            "%USERPROFILE%/AppData/Local/Programs/Kiro/Kiro.exe",
        ],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "PearAI",
        detect_dirs: &["~/.pearai"],
        known_exe_paths: &[
            "%LOCALAPPDATA%/Programs/PearAI/PearAI.exe",
            "%USERPROFILE%/AppData/Local/Programs/PearAI/PearAI.exe",
        ],
        cli_command: None,
    },
    ToolDefinition {
        display_name: "Void",
        detect_dirs: &["~/.void"],
        known_exe_paths: &[
            "%LOCALAPPDATA%/Programs/Void/Void.exe",
            "%USERPROFILE%/AppData/Local/Programs/Void/Void.exe",
        ],
        cli_command: None,
    },
];

fn resolve_detect_dir(pattern: &str, home: Option<&std::path::Path>) -> std::path::PathBuf {
    let resolved = match pattern.strip_prefix("~/") {
        Some(rest) => home
            .map(|h| h.join(rest))
            .unwrap_or_else(|| std::path::PathBuf::from(pattern))
            .to_string_lossy()
            .to_string(),
        None => pattern.to_string(),
    };
    let resolved = replace_env(&resolved, "APPDATA");
    let resolved = replace_env(&resolved, "LOCALAPPDATA");
    let resolved = replace_env(&resolved, "USERPROFILE");
    let resolved = replace_env(&resolved, "PROGRAMFILES");
    std::path::PathBuf::from(resolved)
}

fn replace_env(path: &str, var: &str) -> String {
    std::env::var(var)
        .map(|v| path.replace(&format!("%{}%", var), &v))
        .unwrap_or_else(|_| path.to_string())
}

fn check_known_paths(paths: &[&str]) -> Option<String> {
    let home = home_dir();
    for path in paths {
        let resolved = resolve_detect_dir(path, home.as_deref());
        if resolved.exists() && resolved.is_file() {
            return Some(resolved.to_string_lossy().to_string());
        }
    }
    None
}

fn home_dir() -> Option<std::path::PathBuf> {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok()
        .map(std::path::PathBuf::from)
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DiscoveredTool {
    pub name: String,
    pub install_path: String,
    pub executable: String,
    pub exe_path: String,
}

#[cfg(test)]
mod tests {
    use super::{
        detect_tool_installed, scan_executables_in_root, scan_for_agent_tools_controlled,
        validate_download_request,
    };
    use crate::tools::types::{InstallMethod, Tool};
    use std::collections::{HashMap, HashSet};

    #[test]
    fn detection_returns_parent_directory_for_file_paths() {
        let dir =
            std::env::temp_dir().join(format!("agent-toolbox-detect-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("example.exe");
        std::fs::write(&exe, []).unwrap();
        let tool = Tool {
            detect_paths: vec![exe.to_string_lossy().to_string()],
            ..Default::default()
        };
        assert_eq!(
            detect_tool_installed(&tool),
            Some(dir.to_string_lossy().to_string())
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn full_disk_scan_finds_custom_install_and_prefers_main_executable() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-full-disk-scan-{}",
            uuid::Uuid::new_v4()
        ));
        let install_dir = root.join("soft").join("Devin");
        let main_executable = install_dir.join("Devin.exe");
        let nested_executable = install_dir
            .join("resources")
            .join("app")
            .join("extensions")
            .join("devin")
            .join("bin")
            .join("devin.exe");
        std::fs::create_dir_all(nested_executable.parent().unwrap()).unwrap();
        std::fs::write(&main_executable, []).unwrap();
        std::fs::write(&nested_executable, []).unwrap();

        let wanted = HashSet::from(["devin.exe".to_string()]);
        let mut found = HashMap::new();
        let scan_completed = scan_executables_in_root(&root, &wanted, &mut found);

        assert_eq!(found.get("devin.exe"), Some(&main_executable));
        assert!(scan_completed);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn downloads_require_https_and_a_sha256_checksum() {
        let method = |url: &str, sha256: &str| InstallMethod {
            id: "download".into(),
            platform: "any".into(),
            method_type: "download".into(),
            config: serde_json::json!({ "url": url, "sha256": sha256 }),
        };
        let hash = "a".repeat(64);
        assert!(validate_download_request(&method("http://example.com/tool.exe", &hash)).is_err());
        assert!(validate_download_request(&method("https://example.com/tool.exe", "")).is_err());
        assert!(validate_download_request(&method("https://example.com/tool.exe", &hash)).is_ok());
    }

    #[test]
    fn full_disk_scan_honors_cancellation_before_traversal() {
        let (found, cancelled) =
            scan_for_agent_tools_controlled(&|| true, &mut |_, _| panic!("must not scan"));
        assert!(cancelled);
        assert!(found.is_empty());
    }
}
