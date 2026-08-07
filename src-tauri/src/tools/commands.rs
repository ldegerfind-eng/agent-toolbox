use super::installer::{self, DiscoveredTool};
use super::store;
use crate::db::{helpers, schema::DbTable, SqliteDbState};
use crate::imports::{selected_indexes, ImportPreviewItem, ImportPreviewResult};
use crate::tools::types::{
    AdoptDiscoveredToolPayload, CreateToolGroupPayload, CreateToolPayload, Tool, ToolGroup,
    ToolPreferences, UpdateToolPayload,
};
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use tauri::Emitter;

#[tauri::command]
pub async fn get_tool_list(state: tauri::State<'_, SqliteDbState>) -> Result<Vec<Tool>, String> {
    store::load_tool_list(&state)
}

#[tauri::command]
pub async fn get_tool_detail(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
) -> Result<Tool, String> {
    store::load_tool(&state, &id)?.ok_or_else(|| "Tool not found".to_string())
}

#[tauri::command]
pub async fn add_custom_tool(
    state: tauri::State<'_, SqliteDbState>,
    payload: CreateToolPayload,
) -> Result<Tool, String> {
    store::create_tool(&state, payload)
}

#[tauri::command]
pub async fn update_tool(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
    payload: UpdateToolPayload,
) -> Result<Tool, String> {
    store::update_tool(&state, &id, payload)
}

#[tauri::command]
pub async fn delete_tool(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
) -> Result<bool, String> {
    store::delete_tool(&state, &id)
}

#[tauri::command]
pub async fn get_tool_groups(
    state: tauri::State<'_, SqliteDbState>,
) -> Result<Vec<ToolGroup>, String> {
    store::load_tool_groups(&state)
}

#[tauri::command]
pub async fn add_tool_group(
    state: tauri::State<'_, SqliteDbState>,
    payload: CreateToolGroupPayload,
) -> Result<ToolGroup, String> {
    store::create_tool_group(&state, payload)
}

#[tauri::command]
pub async fn delete_tool_group(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
) -> Result<bool, String> {
    store::delete_tool_group(&state, &id)
}

#[tauri::command]
pub async fn get_tool_preferences(
    state: tauri::State<'_, SqliteDbState>,
) -> Result<ToolPreferences, String> {
    store::load_tool_preferences(&state)
}

#[tauri::command]
pub async fn save_tool_preferences(
    state: tauri::State<'_, SqliteDbState>,
    preferences: ToolPreferences,
) -> Result<ToolPreferences, String> {
    store::save_tool_preferences(&state, preferences)
}

#[tauri::command]
pub async fn install_tool(
    state: tauri::State<'_, SqliteDbState>,
    app: tauri::AppHandle,
    id: String,
    method_id: Option<String>,
) -> Result<String, String> {
    let tool = store::load_tool(&state, &id)?.ok_or_else(|| "Tool not found".to_string())?;
    let method = if let Some(mid) = method_id {
        tool.install_methods
            .iter()
            .find(|m| m.id == mid)
            .ok_or_else(|| "Install method not found".to_string())?
            .clone()
    } else {
        let platform = current_platform();
        tool.install_methods
            .iter()
            .find(|method| method.platform == "any" || method.platform == platform)
            .ok_or_else(|| "No install methods defined".to_string())?
            .clone()
    };

    emit_install_progress(&app, &id, 10, "Preparing installation", None);

    if method.method_type == "manual" {
        if let Some(found_path) = installer::detect_tool_installed(&tool) {
            store::update_tool(
                &state,
                &id,
                UpdateToolPayload {
                    status: Some("installed".into()),
                    install_path: Some(found_path),
                    install_method_used: Some(method.id.clone()),
                    ..Default::default()
                },
            )?;
            emit_install_progress(&app, &id, 100, "Manual installation detected", None);
            return Ok(id);
        }

        emit_install_progress(
            &app,
            &id,
            100,
            "Manual installation was not detected",
            Some("Add a valid detection path or mark the tool as installed manually"),
        );
        return Err("Manual installation was not detected. Add a valid detection path or mark the tool as installed manually.".into());
    }

    let updated = UpdateToolPayload {
        status: Some("installing".into()),
        install_method_used: Some(method.id.clone()),
        ..Default::default()
    };
    store::update_tool(&state, &id, updated)?;

    emit_install_progress(&app, &id, 40, "Running installer", None);
    if let Err(error) = installer::install_with_method(&app, &tool, &method).await {
        let _ = store::update_tool(
            &state,
            &id,
            UpdateToolPayload {
                status: Some("error".into()),
                ..Default::default()
            },
        );
        emit_install_progress(&app, &id, 100, "Installation failed", Some(&error));
        return Err(error);
    }

    emit_install_progress(&app, &id, 80, "Checking installation", None);
    if let Some(found_path) = installer::detect_tool_installed(&tool) {
        let installed = UpdateToolPayload {
            status: Some("installed".into()),
            install_path: Some(found_path),
            ..Default::default()
        };
        store::update_tool(&state, &id, installed)?;
        emit_install_progress(&app, &id, 100, "Installation complete", None);
    } else {
        store::update_tool(
            &state,
            &id,
            UpdateToolPayload {
                status: Some("not_installed".into()),
                ..Default::default()
            },
        )?;
        emit_install_progress(
            &app,
            &id,
            100,
            "Installer finished, but the tool was not detected",
            None,
        );
    }

    Ok(id)
}

#[derive(Clone, serde::Serialize)]
struct InstallProgress<'a> {
    tool_id: &'a str,
    percent: u8,
    message: &'a str,
    error: Option<&'a str>,
}

fn emit_install_progress(
    app: &tauri::AppHandle,
    tool_id: &str,
    percent: u8,
    message: &str,
    error: Option<&str>,
) {
    let _ = app.emit(
        "tool-install-progress",
        InstallProgress {
            tool_id,
            percent,
            message,
            error,
        },
    );
}

fn current_platform() -> &'static str {
    if cfg!(target_os = "windows") {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    }
}

#[tauri::command]
pub async fn launch_tool(state: tauri::State<'_, SqliteDbState>, id: String) -> Result<(), String> {
    let tool = store::load_tool(&state, &id)?.ok_or_else(|| "Tool not found".to_string())?;
    installer::launch_tool(&tool)
}

#[tauri::command]
pub async fn uninstall_tool(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
) -> Result<(), String> {
    let tool = store::load_tool(&state, &id)?.ok_or_else(|| "Tool not found".to_string())?;
    installer::uninstall_tool(&tool)?;
    store::mark_uninstalled(&state, &id)?;
    Ok(())
}

#[tauri::command]
pub async fn detect_tools(state: tauri::State<'_, SqliteDbState>) -> Result<Vec<Tool>, String> {
    let tools = store::load_tool_list(&state)?;
    for tool in &tools {
        let found = installer::detect_tool_installed(tool);
        let new_status = if found.is_some() {
            "installed"
        } else {
            "not_installed"
        };
        if tool.status != new_status || tool.install_path != found {
            let updated = UpdateToolPayload {
                status: Some(new_status.into()),
                install_path: found,
                ..Default::default()
            };
            let _ = store::update_tool(&state, &tool.id, updated);
        }
    }
    store::load_tool_list(&state)
}

#[tauri::command]
pub async fn mark_as_installed(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
    install_path: Option<String>,
    version: Option<String>,
) -> Result<Tool, String> {
    let tool = store::load_tool(&state, &id)?.ok_or_else(|| "Tool not found".to_string())?;
    let updated = UpdateToolPayload {
        status: Some("installed".into()),
        install_path: install_path.or_else(|| installer::detect_tool_installed(&tool)),
        installed_version: version,
        ..Default::default()
    };
    store::update_tool(&state, &id, updated)
}

#[tauri::command]
pub async fn preview_tool_import(
    state: tauri::State<'_, SqliteDbState>,
    json: String,
) -> Result<ImportPreviewResult, String> {
    let presets: Vec<CreateToolPayload> = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    let existing: HashSet<String> = store::load_tool_list(&state)?
        .into_iter()
        .map(|tool| tool.name.trim().to_ascii_lowercase())
        .collect();
    let mut seen = HashSet::new();
    let items = presets
        .iter()
        .enumerate()
        .map(|(index, preset)| {
            let name = preset.name.trim();
            let normalized = name.to_ascii_lowercase();
            let (status, message) = if name.is_empty() {
                ("invalid", Some("Tool name is required".into()))
            } else if existing.contains(&normalized) {
                (
                    "duplicate",
                    Some("A managed tool already uses this name".into()),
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
                description: preset.description.clone(),
                source: format!("JSON item {}", index + 1),
                preview: preset
                    .executable_path
                    .clone()
                    .or_else(|| preset.executable.clone())
                    .or_else(|| preset.homepage.clone()),
                status: status.into(),
                message,
                tags: preset.tags.clone().unwrap_or_default(),
            }
        })
        .collect();
    Ok(ImportPreviewResult {
        items,
        warnings: Vec::new(),
    })
}

#[tauri::command]
pub async fn import_tool_preset(
    state: tauri::State<'_, SqliteDbState>,
    json: String,
    selected_indices: Option<Vec<usize>>,
) -> Result<Vec<Tool>, String> {
    let presets: Vec<CreateToolPayload> = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    let indexes = selected_indexes(presets.len(), selected_indices)?;
    import_tool_payloads_transactional(
        &state,
        indexes
            .into_iter()
            .map(|index| presets[index].clone())
            .collect(),
    )
}

fn import_tool_payloads_transactional(
    state: &SqliteDbState,
    presets: Vec<CreateToolPayload>,
) -> Result<Vec<Tool>, String> {
    let mut names: HashSet<String> = store::load_tool_list(state)?
        .into_iter()
        .map(|tool| tool.name.trim().to_ascii_lowercase())
        .collect();
    for (index, preset) in presets.iter().enumerate() {
        let name = preset.name.trim();
        if name.is_empty() {
            return Err(format!("Tool at item {} has no name", index + 1));
        }
        if !names.insert(name.to_ascii_lowercase()) {
            return Err(format!("Tool name already exists: {name}"));
        }
    }

    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let mut imported = Vec::new();
    for preset in presets {
        imported.push(store::create_tool_with_conn(&tx, preset)?);
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(imported)
}

#[tauri::command]
pub async fn adopt_discovered_tools(
    state: tauri::State<'_, SqliteDbState>,
    candidates: Vec<AdoptDiscoveredToolPayload>,
) -> Result<Vec<Tool>, String> {
    let mut new_names: HashSet<String> = store::load_tool_list(&state)?
        .into_iter()
        .map(|tool| tool.name.trim().to_ascii_lowercase())
        .collect();
    for candidate in &candidates {
        let executable = candidate
            .payload
            .executable_path
            .as_deref()
            .or_else(|| {
                candidate
                    .payload
                    .detect_paths
                    .as_ref()
                    .and_then(|paths| paths.first())
                    .map(String::as_str)
            })
            .ok_or_else(|| format!("Missing executable path for {}", candidate.payload.name))?;
        let executable_path = std::path::Path::new(executable);
        if !executable_path.is_file()
            || !executable_path
                .extension()
                .and_then(|value| value.to_str())
                .is_some_and(|value| value.eq_ignore_ascii_case("exe"))
        {
            return Err(format!("Executable is no longer available: {executable}"));
        }
        if candidate.existing_id.is_none() {
            let name = candidate.payload.name.trim();
            if name.is_empty() || !new_names.insert(name.to_ascii_lowercase()) {
                return Err(format!("Tool name is empty or already exists: {name}"));
            }
        }
    }

    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    let tx = conn
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    let mut adopted = Vec::new();
    for candidate in candidates {
        let mut tool = if let Some(id) = candidate.existing_id {
            let value = helpers::db_get(&tx, DbTable::Tool, &id)?
                .ok_or_else(|| format!("Tool no longer exists: {id}"))?;
            super::adapter::from_db_value(value)
        } else {
            store::create_tool_with_conn(&tx, candidate.payload)?
        };
        tool.status = "installed".into();
        tool.install_path = Some(candidate.install_path);
        tool.updated_at = chrono::Utc::now().to_rfc3339();
        helpers::db_put(
            &tx,
            DbTable::Tool,
            &tool.id,
            &super::adapter::to_db_value(&tool),
        )?;
        adopted.push(tool);
    }
    tx.commit().map_err(|error| error.to_string())?;
    Ok(adopted)
}

#[tauri::command]
pub async fn export_tool_preset(
    state: tauri::State<'_, SqliteDbState>,
    ids: Vec<String>,
) -> Result<String, String> {
    let mut tools = Vec::new();
    for id in ids {
        let tool =
            store::load_tool(&state, &id)?.ok_or_else(|| format!("Tool {} not found", id))?;
        tools.push(tool);
    }
    serde_json::to_string_pretty(&tools).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_preset_tools() -> Result<Vec<Tool>, String> {
    let json = include_str!("../../resources/preset_tools.json");
    let presets: Vec<CreateToolPayload> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    Ok(presets
        .into_iter()
        .map(|preset| {
            let install_methods = preset
                .install_methods
                .unwrap_or_default()
                .into_iter()
                .filter_map(|method| serde_json::from_value(method).ok())
                .collect();
            Tool {
                id: format!("preset:{}", preset.name),
                name: preset.name,
                description: preset.description,
                category: preset.category.unwrap_or_else(|| "other".into()),
                icon_type: preset.icon_type,
                icon_value: preset.icon_value,
                homepage: preset.homepage,
                install_methods,
                detect_paths: preset.detect_paths.unwrap_or_default(),
                executable: preset.executable,
                executable_path: preset.executable_path,
                launch_args: preset.launch_args,
                working_dir: preset.working_dir,
                tags: preset.tags.unwrap_or_default(),
                notes: preset.notes,
                is_preset: true,
                is_custom: false,
                ..Default::default()
            }
        })
        .collect())
}

#[tauri::command]
pub async fn scan_agents(
    control: tauri::State<'_, crate::scan::ScanControl>,
    app: tauri::AppHandle,
    scan_id: String,
) -> Result<Vec<DiscoveredTool>, String> {
    let token = control.start(&scan_id)?;
    let worker_id = scan_id.clone();
    let worker_app = app.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        let mut progress = |path: &std::path::Path, scanned: usize| {
            if scanned == 1 || scanned.is_multiple_of(25) {
                crate::scan::emit_progress(
                    &worker_app,
                    &worker_id,
                    "tools",
                    scanned,
                    path.to_string_lossy(),
                    "scanning",
                );
            }
        };
        installer::scan_for_agent_tools_controlled(&|| token.load(Ordering::Relaxed), &mut progress)
    })
    .await
    .map_err(|e| e.to_string());
    control.finish(&scan_id);
    let (tools, cancelled) = outcome?;
    if cancelled {
        Err("Scan cancelled".into())
    } else {
        Ok(tools)
    }
}

#[tauri::command]
pub async fn scan_agent_presets(
    control: tauri::State<'_, crate::scan::ScanControl>,
    app: tauri::AppHandle,
    names: Vec<String>,
    scan_id: String,
) -> Result<Vec<DiscoveredTool>, String> {
    let token = control.start(&scan_id)?;
    let worker_id = scan_id.clone();
    let worker_app = app.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        let mut progress = |path: &std::path::Path, scanned: usize| {
            if scanned == 1 || scanned.is_multiple_of(25) {
                crate::scan::emit_progress(
                    &worker_app,
                    &worker_id,
                    "tools",
                    scanned,
                    path.to_string_lossy(),
                    "scanning",
                );
            }
        };
        installer::scan_for_named_agent_tools_controlled(
            &names,
            &|| token.load(Ordering::Relaxed),
            &mut progress,
        )
    })
    .await
    .map_err(|e| e.to_string());
    control.finish(&scan_id);
    let (tools, cancelled) = outcome?;
    if cancelled {
        Err("Scan cancelled".into())
    } else {
        Ok(tools)
    }
}

#[tauri::command]
pub async fn list_executables(dir: String) -> Result<Vec<String>, String> {
    tokio::task::spawn_blocking(move || {
        let mut exes = Vec::new();
        let path = std::path::Path::new(&dir);
        if !path.is_dir() {
            return Ok(exes);
        }
        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name.to_ascii_lowercase().ends_with(".exe") {
                    exes.push(name.to_string());
                }
            }
        }
        Ok(exes)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn check_path_exists(path: String) -> Result<bool, String> {
    Ok(std::path::Path::new(&path).exists())
}

#[tauri::command]
pub async fn find_icons_in_dir(dir: String) -> Result<Vec<String>, String> {
    tokio::task::spawn_blocking(move || {
        let mut icons = Vec::new();
        let path = std::path::Path::new(&dir);
        if !path.is_dir() {
            return Ok(icons);
        }

        fn collect_icons(dir: &std::path::Path, depth: usize, icons: &mut Vec<String>) {
            if depth > 4 || icons.len() >= 100 {
                return;
            }
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if p.is_dir() {
                    if !matches!(name.as_str(), "node_modules" | "target" | ".git" | "cache") {
                        collect_icons(&p, depth + 1, icons);
                    }
                    continue;
                }
                if !p.is_file() {
                    continue;
                }
                let is_icon = ["ico", "png", "svg", "jpg", "jpeg", "webp"]
                    .iter()
                    .any(|ext| name.ends_with(&format!(".{}", ext)));
                if is_icon {
                    icons.push(p.to_string_lossy().to_string());
                }
            }
        }

        collect_icons(path, 0, &mut icons);
        icons.sort_by(|a, b| {
            let score = |s: &str| -> i32 {
                let lower = s.to_lowercase();
                let mut score = 0;
                if lower.ends_with(".ico") {
                    score += 100;
                } else if lower.ends_with(".png") {
                    score += 80;
                } else if lower.ends_with(".svg") {
                    score += 60;
                } else {
                    score += 40;
                }
                let stem = std::path::Path::new(s)
                    .file_stem()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if stem == "icon" || stem == "favicon" {
                    score += 80;
                } else if stem == "logo" {
                    score += 70;
                } else if stem.contains("icon") || stem.contains("logo") {
                    score += 40;
                }
                if lower.contains("resources") || lower.contains("assets") {
                    score += 10;
                }
                score
            };
            score(b).cmp(&score(a))
        });
        Ok(icons)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn extract_exe_icon_as_data_url(path: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let exe_path = std::path::Path::new(&path);
        if !exe_path.is_file() {
            return Err("Executable file does not exist".to_string());
        }
        if exe_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| !e.eq_ignore_ascii_case("exe"))
            .unwrap_or(true)
        {
            return Err("Only .exe files are supported".to_string());
        }

        #[cfg(not(target_os = "windows"))]
        {
            Err("Executable icon extraction is only supported on Windows".to_string())
        }

        #[cfg(target_os = "windows")]
        {
            let script = r#"
Add-Type -AssemblyName System.Drawing
$path = $env:AGENT_TOOLBOX_EXE_ICON_PATH
$icon = [System.Drawing.Icon]::ExtractAssociatedIcon($path)
if ($null -eq $icon) { throw 'No icon found' }
$bitmap = $icon.ToBitmap()
$stream = New-Object System.IO.MemoryStream
$bitmap.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
[Convert]::ToBase64String($stream.ToArray())
$stream.Dispose()
$bitmap.Dispose()
$icon.Dispose()
"#;
            let mut encoded_script_bytes = Vec::new();
            for unit in script.encode_utf16() {
                encoded_script_bytes.extend_from_slice(&unit.to_le_bytes());
            }
            let encoded_script = base64::Engine::encode(
                &base64::engine::general_purpose::STANDARD,
                &encoded_script_bytes,
            );
            let output = std::process::Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-EncodedCommand",
                    &encoded_script,
                ])
                .env("AGENT_TOOLBOX_EXE_ICON_PATH", &path)
                .output()
                .map_err(|e| format!("Failed to run PowerShell: {}", e))?;
            if !output.status.success() {
                return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
            }
            let encoded = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if encoded.is_empty() {
                return Err("No icon data returned".to_string());
            }
            Ok(format!("data:image/png;base64,{}", encoded))
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn read_file_as_data_url(path: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let bytes = std::fs::read(&path).map_err(|e| format!("Failed to read file: {}", e))?;
        let mime = match std::path::Path::new(&path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase()
            .as_str()
        {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "svg" => "image/svg+xml",
            "ico" => "image/x-icon",
            "gif" => "image/gif",
            "webp" => "image/webp",
            "bmp" => "image/bmp",
            _ => "application/octet-stream",
        };
        let encoded = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &bytes);
        Ok(format!("data:{};base64,{}", mime, encoded))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn delete_all_tools(state: tauri::State<'_, SqliteDbState>) -> Result<(), String> {
    store::delete_all_tools(&state)
}

#[cfg(test)]
mod tests {
    use super::{get_preset_tools, import_tool_payloads_transactional};
    use crate::db::SqliteDbState;
    use crate::tools::{store, types::CreateToolPayload};

    #[test]
    fn preset_library_uses_shareable_payloads() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let presets = runtime.block_on(get_preset_tools()).unwrap();

        assert!(presets.len() >= 10);
        assert!(presets.iter().all(|preset| preset.is_preset));
        assert!(presets
            .iter()
            .all(|preset| preset.id.starts_with("preset:")));

        let devin = presets
            .iter()
            .find(|preset| preset.name == "Devin")
            .expect("Devin should be included in the preset library");
        assert_eq!(devin.homepage.as_deref(), Some("https://app.devin.ai"));
        assert!(devin.detect_paths.is_empty());
        assert_eq!(devin.install_methods.len(), 1);
        assert_eq!(devin.install_methods[0].method_type, "manual");
    }

    #[test]
    fn batch_tool_import_rolls_back_every_item_on_write_failure() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-tool-import-{}",
            uuid::Uuid::new_v4()
        ));
        let state = SqliteDbState::new(&root).unwrap();
        {
            let conn = state.conn.lock().unwrap();
            conn.execute_batch("CREATE TRIGGER fail_tool_import BEFORE INSERT ON tool WHEN json_extract(NEW.data, '$.name') = 'Fail' BEGIN SELECT RAISE(ABORT, 'forced failure'); END;").unwrap();
        }
        let payloads: Vec<CreateToolPayload> =
            serde_json::from_str(r#"[{"name":"First"},{"name":"Fail"}]"#).unwrap();
        assert!(import_tool_payloads_transactional(&state, payloads).is_err());
        assert!(store::load_tool_list(&state).unwrap().is_empty());
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }
}
