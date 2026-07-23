use super::store;
use crate::db::{helpers, schema::DbTable, SqliteDbState};
use crate::imports::{selected_indexes, ImportPreviewItem, ImportPreviewResult};
use crate::mcp::types::{
    validate_mcp, CreateMcpPayload, McpScanCandidate, McpScanResult, McpServer, UpdateMcpPayload,
};
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::Ordering;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const MCP_PROTOCOL_VERSION: &str = "2025-11-25";
const MCP_SCAN_DEFAULTS_VERSION: u32 = 1;

#[tauri::command]
pub async fn get_mcp_list(
    state: tauri::State<'_, SqliteDbState>,
) -> Result<Vec<McpServer>, String> {
    store::load_mcp_list(&state)
}

#[tauri::command]
pub async fn get_mcp_detail(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
) -> Result<McpServer, String> {
    store::load_mcp(&state, &id)?.ok_or_else(|| "MCP server not found".to_string())
}

#[tauri::command]
pub async fn add_mcp(
    state: tauri::State<'_, SqliteDbState>,
    payload: CreateMcpPayload,
) -> Result<McpServer, String> {
    store::create_mcp(&state, payload)
}

#[tauri::command]
pub async fn update_mcp(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
    payload: UpdateMcpPayload,
) -> Result<McpServer, String> {
    store::update_mcp(&state, &id, payload)
}

#[tauri::command]
pub async fn delete_mcp(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
) -> Result<bool, String> {
    store::delete_mcp(&state, &id)
}

#[derive(serde::Serialize)]
pub struct McpTestResult {
    pub ok: bool,
    pub message: String,
}

fn ensure_mcp_trusted(mcp: &McpServer) -> Result<(), String> {
    if mcp.trusted {
        Ok(())
    } else {
        Err("This MCP server is not trusted. Review its command, arguments, environment variables, URL, and headers before enabling connection tests.".into())
    }
}

#[tauri::command]
pub async fn test_mcp_connection(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
) -> Result<McpTestResult, String> {
    let mcp = store::load_mcp(&state, &id)?.ok_or_else(|| "MCP server not found".to_string())?;
    validate_mcp(&mcp.server_type, &mcp.server_config, mcp.timeout)?;
    ensure_mcp_trusted(&mcp)?;
    let timeout = std::time::Duration::from_millis(mcp.timeout.unwrap_or(30_000) as u64);

    match mcp.server_type.as_str() {
        "stdio" => {
            let command = mcp.server_config["command"]
                .as_str()
                .ok_or("Missing command in server config")?;
            let args = mcp.server_config["args"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let mut process = tokio::process::Command::new(command);
            process.args(args.iter().filter_map(serde_json::Value::as_str));
            process
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .kill_on_drop(true);
            if let Some(env) = mcp.server_config["env"].as_object() {
                process.envs(
                    env.iter()
                        .filter_map(|(key, value)| value.as_str().map(|value| (key, value))),
                );
            }
            let mut child = process
                .spawn()
                .map_err(|error| format!("Failed to start {command}: {error}"))?;
            let mut stdin = child
                .stdin
                .take()
                .ok_or("Failed to open MCP standard input")?;
            let stdout = child
                .stdout
                .take()
                .ok_or("Failed to open MCP standard output")?;
            let request = serde_json::json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": MCP_PROTOCOL_VERSION,
                    "capabilities": {},
                    "clientInfo": { "name": "agent-toolbox", "version": env!("CARGO_PKG_VERSION") }
                }
            });
            stdin
                .write_all(format!("{request}\n").as_bytes())
                .await
                .map_err(|error| format!("Failed to send MCP initialize request: {error}"))?;
            stdin.flush().await.map_err(|error| error.to_string())?;
            let mut lines = BufReader::new(stdout).lines();
            let response_line = tokio::time::timeout(timeout, lines.next_line())
                .await
                .map_err(|_| "MCP initialize request timed out".to_string())?
                .map_err(|error| format!("Failed to read MCP response: {error}"))?
                .ok_or("MCP server exited before responding to initialize")?;
            let response: Value = serde_json::from_str(&response_line)
                .map_err(|error| format!("MCP server returned invalid JSON: {error}"))?;
            if response.get("id") != Some(&Value::from(1)) || response.get("result").is_none() {
                return Ok(McpTestResult {
                    ok: false,
                    message: "Server did not return a valid MCP initialize result".into(),
                });
            }
            stdin
                .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
                .await
                .map_err(|error| format!("Failed to finish MCP initialization: {error}"))?;
            stdin.flush().await.map_err(|error| error.to_string())?;
            let _ = child.kill().await;
            Ok(McpTestResult {
                ok: true,
                message: "MCP initialize handshake succeeded".into(),
            })
        }
        "http" => {
            let url = mcp.server_config["url"]
                .as_str()
                .ok_or("Missing URL in server config")?;
            let client = reqwest::Client::builder()
                .timeout(timeout)
                .build()
                .map_err(|e| e.to_string())?;
            let mut request = client
                .post(url)
                .header("Accept", "application/json, text/event-stream")
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "initialize",
                    "params": {
                        "protocolVersion": MCP_PROTOCOL_VERSION,
                        "capabilities": {},
                        "clientInfo": { "name": "agent-toolbox", "version": env!("CARGO_PKG_VERSION") }
                    }
                }).to_string());
            if let Some(headers) = mcp.server_config["headers"].as_object() {
                for (name, value) in headers {
                    request = request.header(name, value.as_str().unwrap_or_default());
                }
            }
            let response = request
                .send()
                .await
                .map_err(|error| format!("Connection failed: {error}"))?;
            let status = response.status();
            let content_type = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let transport_ok = content_type.contains("application/json")
                || content_type.contains("text/event-stream");
            Ok(McpTestResult {
                ok: status.is_success() && transport_ok,
                message: if status.is_success() && transport_ok {
                    format!("MCP initialize endpoint responded with HTTP {status}")
                } else {
                    format!("Unexpected MCP response: HTTP {status}, content type {content_type}")
                },
            })
        }
        "sse" => {
            let url = mcp.server_config["url"]
                .as_str()
                .ok_or("Missing URL in server config")?;
            let client = reqwest::Client::builder()
                .timeout(timeout)
                .build()
                .map_err(|error| error.to_string())?;
            let mut request = client.get(url).header("Accept", "text/event-stream");
            if let Some(headers) = mcp.server_config["headers"].as_object() {
                for (name, value) in headers {
                    request = request.header(name, value.as_str().unwrap_or_default());
                }
            }
            let response = request
                .send()
                .await
                .map_err(|error| format!("Connection failed: {error}"))?;
            let status = response.status();
            let content_type = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let ok = status.is_success() && content_type.contains("text/event-stream");
            Ok(McpTestResult {
                ok,
                message: if ok {
                    "SSE transport is available".into()
                } else {
                    format!("Unexpected SSE response: HTTP {status}, content type {content_type}")
                },
            })
        }
        _ => unreachable!(),
    }
}

#[tauri::command]
pub async fn preview_mcp_import(
    state: tauri::State<'_, SqliteDbState>,
    json: String,
) -> Result<ImportPreviewResult, String> {
    let payloads: Vec<CreateMcpPayload> = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    let existing: HashSet<String> = store::load_mcp_list(&state)?
        .into_iter()
        .map(|mcp| mcp.name.trim().to_ascii_lowercase())
        .collect();
    let mut seen = HashSet::new();
    let items = payloads
        .iter()
        .enumerate()
        .map(|(index, payload)| {
            let name = payload.name.trim();
            let normalized = name.to_ascii_lowercase();
            let server_type = payload.server_type.as_deref().unwrap_or("stdio");
            let config = payload
                .server_config
                .clone()
                .unwrap_or_else(|| serde_json::json!({"command": "", "args": []}));
            let validation = validate_mcp(server_type, &config, payload.timeout);
            let (status, message) = if name.is_empty() {
                ("invalid", Some("MCP server name is required".into()))
            } else if let Err(error) = validation {
                ("invalid", Some(error))
            } else if existing.contains(&normalized) {
                (
                    "duplicate",
                    Some("A managed MCP server already uses this name".into()),
                )
            } else if !seen.insert(normalized) {
                (
                    "duplicate",
                    Some("Another item in this file uses this name".into()),
                )
            } else {
                (
                    "new",
                    Some("Imported MCP servers are disabled until explicitly trusted".into()),
                )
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
                preview: config
                    .get("command")
                    .or_else(|| config.get("url"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
                status: status.into(),
                message,
                tags: vec![server_type.into()],
            }
        })
        .collect();
    Ok(ImportPreviewResult { items, warnings: vec!["Secrets are never shown in the preview. Imported MCP servers remain untrusted until reviewed.".into()] })
}

fn import_mcp_payloads_transactional(
    state: &SqliteDbState,
    mut payloads: Vec<CreateMcpPayload>,
) -> Result<Vec<McpServer>, String> {
    let mut names: HashSet<String> = store::load_mcp_list(state)?
        .into_iter()
        .map(|mcp| mcp.name.trim().to_ascii_lowercase())
        .collect();
    for payload in &mut payloads {
        let name = payload.name.trim();
        if name.is_empty() {
            return Err("MCP server name is required".into());
        }
        let server_type = payload.server_type.as_deref().unwrap_or("stdio");
        let config = payload
            .server_config
            .clone()
            .unwrap_or_else(|| serde_json::json!({"command": "", "args": []}));
        validate_mcp(server_type, &config, payload.timeout)?;
        if !names.insert(name.to_ascii_lowercase()) {
            return Err(format!("MCP server name already exists: {name}"));
        }
        payload.trusted = Some(false);
    }
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    let tx = conn
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    let mut imported = Vec::new();
    for payload in payloads {
        imported.push(store::create_mcp_with_conn(&tx, payload)?);
    }
    tx.commit().map_err(|error| error.to_string())?;
    Ok(imported)
}

#[tauri::command]
pub async fn import_mcps(
    state: tauri::State<'_, SqliteDbState>,
    json: String,
    selected_indices: Option<Vec<usize>>,
) -> Result<Vec<McpServer>, String> {
    let payloads: Vec<CreateMcpPayload> = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    let indexes = selected_indexes(payloads.len(), selected_indices)?;
    import_mcp_payloads_transactional(
        &state,
        indexes
            .into_iter()
            .map(|index| payloads[index].clone())
            .collect(),
    )
}

#[tauri::command]
pub async fn export_mcps(
    state: tauri::State<'_, SqliteDbState>,
    ids: Vec<String>,
    include_secrets: bool,
) -> Result<String, String> {
    let mut mcps = Vec::new();
    for id in ids {
        let mut mcp =
            store::load_mcp(&state, &id)?.ok_or_else(|| format!("MCP {} not found", id))?;
        if !include_secrets {
            redact_server_secrets(&mut mcp);
        }
        mcps.push(mcp);
    }
    serde_json::to_string_pretty(&mcps).map_err(|e| e.to_string())
}

fn redact_server_secrets(mcp: &mut McpServer) {
    for field in ["env", "headers"] {
        if let Some(values) = mcp
            .server_config
            .get_mut(field)
            .and_then(Value::as_object_mut)
        {
            for value in values.values_mut() {
                *value = Value::String("__REDACTED__".into());
            }
        }
    }
}

#[derive(Debug, Clone)]
struct DetectedMcp {
    key: String,
    source_path: String,
    preview: String,
    payload: CreateMcpPayload,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
pub struct McpScanPreferences {
    #[serde(default)]
    pub roots: Vec<String>,
    #[serde(default)]
    pub defaults_version: u32,
}

fn clean_string_vec(values: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    values
        .into_iter()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .filter(|value| seen.insert(value.to_ascii_lowercase()))
        .collect()
}

fn expand_home(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
            return Path::new(&home).join(rest).to_string_lossy().to_string();
        }
    }
    path.to_string()
}

fn load_mcp_scan_preferences(state: &SqliteDbState) -> Result<McpScanPreferences, String> {
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    let row = helpers::db_get(&conn, DbTable::Settings, "mcp_scan_preferences")?;
    let preferences: McpScanPreferences = row
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default();
    drop(conn);
    if preferences.defaults_version < MCP_SCAN_DEFAULTS_VERSION {
        save_mcp_scan_preferences_inner(
            state,
            migrate_mcp_scan_preferences(preferences, codex_mcp_config_path()),
        )
    } else {
        Ok(preferences)
    }
}

fn save_mcp_scan_preferences_inner(
    state: &SqliteDbState,
    preferences: McpScanPreferences,
) -> Result<McpScanPreferences, String> {
    let preferences = McpScanPreferences {
        roots: clean_string_vec(preferences.roots),
        defaults_version: preferences.defaults_version.max(MCP_SCAN_DEFAULTS_VERSION),
    };
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    let value = serde_json::to_value(&preferences).map_err(|error| error.to_string())?;
    helpers::db_put(&conn, DbTable::Settings, "mcp_scan_preferences", &value)?;
    Ok(preferences)
}

fn codex_mcp_config_path() -> Option<PathBuf> {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok()
        .map(|home| PathBuf::from(home).join(".codex").join("config.toml"))
}

fn migrate_mcp_scan_preferences(
    mut preferences: McpScanPreferences,
    codex_config: Option<PathBuf>,
) -> McpScanPreferences {
    if preferences.defaults_version >= MCP_SCAN_DEFAULTS_VERSION {
        return preferences;
    }
    if !preferences.roots.is_empty() {
        if let Some(codex_config) = codex_config {
            let codex_config = codex_config.to_string_lossy().to_string();
            if !preferences
                .roots
                .iter()
                .any(|root| root.eq_ignore_ascii_case(&codex_config))
            {
                preferences.roots.push(codex_config);
            }
        }
    }
    preferences.defaults_version = MCP_SCAN_DEFAULTS_VERSION;
    preferences
}

fn default_mcp_roots(state: &SqliteDbState) -> Vec<PathBuf> {
    let mut roots = vec![state.app_dir.join("mcp")];
    if let Ok(appdata) = std::env::var("APPDATA") {
        let appdata = PathBuf::from(appdata);
        roots.push(appdata.join("Claude"));
        roots.push(
            appdata
                .join("Code")
                .join("User")
                .join("globalStorage")
                .join("rooveterinaryinc.roo-cline")
                .join("settings"),
        );
    }
    if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        let home = PathBuf::from(home);
        roots.push(home.join(".cursor"));
        roots.push(home.join(".codeium").join("windsurf"));
        roots.push(home.join(".cline"));
        roots.push(home.join(".codex").join("config.toml"));
    }
    roots
}

fn configured_mcp_roots(state: &SqliteDbState) -> Result<Vec<PathBuf>, String> {
    let configured_roots = load_mcp_scan_preferences(state)?.roots;
    Ok(if configured_roots.is_empty() {
        default_mcp_roots(state)
    } else {
        configured_roots
            .into_iter()
            .map(|root| PathBuf::from(expand_home(&root)))
            .collect()
    })
}

fn is_mcp_config_json(path: &Path) -> bool {
    let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let file_name = file_name.to_ascii_lowercase();
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
        && (file_name.contains("mcp") || file_name == "claude_desktop_config.json")
}

fn is_mcp_config_toml(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("config.toml"))
}

fn is_mcp_config_file(path: &Path) -> bool {
    is_mcp_config_json(path) || is_mcp_config_toml(path)
}

fn should_skip_scan_directory(name: &str) -> bool {
    if name.starts_with('.') {
        return true;
    }
    matches!(
        name.to_ascii_lowercase().as_str(),
        "node_modules" | "target" | ".git" | "code_tracker" | "cache" | "cacheddata" | "logs"
    )
}

fn collect_mcp_config_files(
    root: &Path,
    visited: &mut HashSet<PathBuf>,
    files: &mut Vec<PathBuf>,
    warnings: &mut Vec<String>,
    depth: usize,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(&Path),
) {
    if cancelled() || files.len() >= 5_000 {
        return;
    }
    progress(root);
    if depth > 16 {
        if warnings.len() < 100 {
            warnings.push(format!(
                "Skipped deeply nested directory {}",
                root.display()
            ));
        }
        return;
    }
    if root.is_file() {
        if is_mcp_config_file(root) {
            files.push(root.to_path_buf());
        }
        return;
    }

    let canonical_root = match std::fs::canonicalize(root) {
        Ok(path) => path,
        Err(error) => {
            warnings.push(format!("Cannot access {}: {error}", root.display()));
            return;
        }
    };
    if !visited.insert(canonical_root) {
        return;
    }

    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) => {
            warnings.push(format!("Cannot read {}: {error}", root.display()));
            return;
        }
    };
    for entry in entries.flatten() {
        if cancelled() || files.len() >= 5_000 {
            break;
        }
        let path = entry.path();
        if path.is_dir() {
            let file_name = entry.file_name().to_string_lossy().to_string();
            if should_skip_scan_directory(&file_name) {
                continue;
            }
            if entry
                .file_type()
                .map(|kind| kind.is_symlink())
                .unwrap_or(false)
            {
                continue;
            }
            collect_mcp_config_files(
                &path,
                visited,
                files,
                warnings,
                depth + 1,
                cancelled,
                progress,
            );
        } else if is_mcp_config_file(&path) {
            files.push(path);
        }
    }
}

fn detect_mcps_from_roots(roots: Vec<PathBuf>) -> (Vec<DetectedMcp>, Vec<String>) {
    let (detected, warnings, _) = detect_mcps_from_roots_controlled(roots, &|| false, &mut |_| {});
    (detected, warnings)
}

fn detect_mcps_from_roots_controlled(
    roots: Vec<PathBuf>,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(&Path),
) -> (Vec<DetectedMcp>, Vec<String>, bool) {
    let mut files = Vec::new();
    let mut warnings = Vec::new();
    let mut visited = HashSet::new();
    for root in roots.into_iter().filter(|root| root.exists()) {
        collect_mcp_config_files(
            &root,
            &mut visited,
            &mut files,
            &mut warnings,
            0,
            cancelled,
            progress,
        );
        if cancelled() {
            break;
        }
    }
    files.sort();
    files.dedup();
    let (detected, parse_warnings) = detect_mcps_from_paths(files);
    warnings.extend(parse_warnings);
    (detected, warnings, cancelled())
}

#[tauri::command]
pub async fn scan_mcp_inventory(
    state: tauri::State<'_, SqliteDbState>,
    control: tauri::State<'_, crate::scan::ScanControl>,
    app: tauri::AppHandle,
    scan_id: String,
) -> Result<McpScanResult, String> {
    let roots = configured_mcp_roots(&state)?;
    let existing_names: HashSet<String> = store::load_mcp_list(&state)?
        .into_iter()
        .map(|mcp| mcp.name.to_ascii_lowercase())
        .collect();
    let token = control.start(&scan_id)?;
    let worker_id = scan_id.clone();
    let worker_app = app.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        let mut scanned = 0usize;
        let mut progress = |path: &Path| {
            scanned += 1;
            if scanned == 1 || scanned % 20 == 0 {
                crate::scan::emit_progress(
                    &worker_app,
                    &worker_id,
                    "mcp",
                    scanned,
                    path.to_string_lossy(),
                    "scanning",
                );
            }
        };
        detect_mcps_from_roots_controlled(roots, &|| token.load(Ordering::Relaxed), &mut progress)
    })
    .await
    .map_err(|error| error.to_string());
    control.finish(&scan_id);
    let (detected, warnings, cancelled) = outcome?;
    if cancelled {
        return Err("Scan cancelled".into());
    }
    build_mcp_scan_inventory_from_detected(existing_names, detected, warnings)
}

#[tauri::command]
pub async fn get_mcp_scan_roots(
    state: tauri::State<'_, SqliteDbState>,
) -> Result<Vec<String>, String> {
    let preferences = load_mcp_scan_preferences(&state)?;
    if preferences.roots.is_empty() {
        Ok(default_mcp_roots(&state)
            .into_iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect())
    } else {
        Ok(preferences.roots)
    }
}

#[tauri::command]
pub async fn save_mcp_scan_roots(
    state: tauri::State<'_, SqliteDbState>,
    roots: Vec<String>,
) -> Result<Vec<String>, String> {
    Ok(save_mcp_scan_preferences_inner(
        &state,
        McpScanPreferences {
            roots,
            defaults_version: MCP_SCAN_DEFAULTS_VERSION,
        },
    )?
    .roots)
}

#[tauri::command]
pub async fn adopt_scanned_mcps(
    state: tauri::State<'_, SqliteDbState>,
    keys: Vec<String>,
) -> Result<Vec<McpServer>, String> {
    let selected: HashSet<String> = keys.into_iter().collect();
    let existing = store::load_mcp_list(&state)?;
    let mut existing_names: HashSet<String> = existing
        .iter()
        .map(|m| m.name.to_ascii_lowercase())
        .collect();
    let (detected, _) = detect_mcps_from_roots(configured_mcp_roots(&state)?);
    let mut payloads = Vec::new();
    for candidate in detected {
        let normalized_name = candidate.payload.name.to_ascii_lowercase();
        if !selected.contains(&candidate.key) || existing_names.contains(&normalized_name) {
            continue;
        }
        let server_type = candidate.payload.server_type.as_deref().unwrap_or("stdio");
        let server_config = candidate
            .payload
            .server_config
            .as_ref()
            .ok_or_else(|| format!("Missing configuration for {}", candidate.payload.name))?;
        if validate_mcp(server_type, server_config, candidate.payload.timeout).is_err() {
            continue;
        }
        payloads.push(candidate.payload);
        existing_names.insert(normalized_name);
    }
    import_mcp_payloads_transactional(&state, payloads)
}

fn build_mcp_scan_inventory_from_detected(
    existing_names: HashSet<String>,
    detected: Vec<DetectedMcp>,
    warnings: Vec<String>,
) -> Result<McpScanResult, String> {
    let mut seen_names = HashSet::new();
    let mut candidates: Vec<McpScanCandidate> = detected
        .into_iter()
        .map(|detected| {
            let normalized_name = detected.payload.name.to_ascii_lowercase();
            let server_type = detected.payload.server_type.as_deref().unwrap_or("stdio");
            let validation_error = detected
                .payload
                .server_config
                .as_ref()
                .ok_or_else(|| "Missing server configuration".to_string())
                .and_then(|config| validate_mcp(server_type, config, detected.payload.timeout));
            let (status, message) = if let Err(error) = validation_error {
                ("invalid", Some(error))
            } else if existing_names.contains(&normalized_name) {
                (
                    "managed",
                    Some("A server with this name is already managed".into()),
                )
            } else if !seen_names.insert(normalized_name) {
                (
                    "duplicate",
                    Some("The same server name was found in another configuration".into()),
                )
            } else {
                ("new", None)
            };
            McpScanCandidate {
                key: detected.key,
                name: detected.payload.name,
                server_type: detected
                    .payload
                    .server_type
                    .unwrap_or_else(|| "stdio".into()),
                source_path: detected.source_path,
                preview: detected.preview,
                status: status.into(),
                message,
            }
        })
        .collect();
    candidates.sort_by(|left, right| {
        left.name
            .to_ascii_lowercase()
            .cmp(&right.name.to_ascii_lowercase())
            .then_with(|| left.source_path.cmp(&right.source_path))
    });
    Ok(McpScanResult {
        candidates,
        warnings,
    })
}

fn detect_mcps_from_paths(paths: Vec<PathBuf>) -> (Vec<DetectedMcp>, Vec<String>) {
    let mut detected = Vec::new();
    let mut warnings = Vec::new();
    for path in paths.into_iter().filter(|path| path.exists()) {
        if std::fs::metadata(&path)
            .map(|metadata| metadata.len() > 1_048_576)
            .unwrap_or(false)
        {
            warnings.push(format!(
                "Skipped oversized MCP configuration {}",
                path.display()
            ));
            continue;
        }
        let content = match std::fs::read_to_string(&path) {
            Ok(content) => content,
            Err(error) => {
                warnings.push(format!("Cannot read {}: {error}", path.display()));
                continue;
            }
        };
        if content.trim().is_empty() {
            continue;
        }
        let servers = match parse_mcp_servers(&path, &content) {
            Ok(servers) => servers,
            Err(error) => {
                warnings.push(error);
                continue;
            }
        };
        for (name, config) in servers {
            if config.get("enabled").and_then(Value::as_bool) == Some(false) {
                continue;
            }
            if let Some(payload) = payload_from_mcp_config(&name, &config, &path) {
                let server_type = payload.server_type.as_deref().unwrap_or("stdio");
                let preview = if server_type == "stdio" {
                    config
                        .get("command")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string()
                } else {
                    config
                        .get("url")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string()
                };
                detected.push(DetectedMcp {
                    key: format!("{}::{name}", path.to_string_lossy()),
                    source_path: path.to_string_lossy().to_string(),
                    preview,
                    payload,
                });
            } else {
                warnings.push(format!(
                    "Ignored invalid MCP server {name} in {}",
                    path.display()
                ));
            }
        }
    }
    (detected, warnings)
}

fn parse_mcp_servers(path: &Path, content: &str) -> Result<Vec<(String, Value)>, String> {
    if is_mcp_config_toml(path) {
        let value = toml::from_str::<toml::Value>(content)
            .map_err(|error| format!("Invalid TOML in {}: {error}", path.display()))?;
        let Some(servers) = value.get("mcp_servers").and_then(toml::Value::as_table) else {
            return Ok(Vec::new());
        };
        return servers
            .iter()
            .map(|(name, config)| {
                let mut config = serde_json::to_value(config).map_err(|error| error.to_string())?;
                if let Some(object) = config.as_object_mut() {
                    if !object.contains_key("headers") {
                        if let Some(headers) = object.get("http_headers").cloned() {
                            object.insert("headers".into(), headers);
                        }
                    }
                }
                Ok((name.clone(), config))
            })
            .collect();
    }

    let value = serde_json::from_str::<Value>(content)
        .map_err(|error| format!("Invalid JSON in {}: {error}", path.display()))?;
    Ok(value
        .get("mcpServers")
        .and_then(Value::as_object)
        .map(|servers| {
            servers
                .iter()
                .map(|(name, config)| (name.clone(), config.clone()))
                .collect()
        })
        .unwrap_or_default())
}

fn payload_from_mcp_config(
    name: &str,
    config: &Value,
    path: &std::path::Path,
) -> Option<CreateMcpPayload> {
    let server_type = if config.get("url").and_then(Value::as_str).is_some() {
        if config.get("type").and_then(Value::as_str) == Some("sse") {
            "sse"
        } else {
            "http"
        }
    } else {
        "stdio"
    };
    let server_config = if server_type == "stdio" {
        let command = config.get("command")?.as_str()?;
        let args = config
            .get("args")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let env = config
            .get("env")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));
        serde_json::json!({ "command": command, "args": args, "env": env })
    } else {
        let url = config.get("url")?.as_str()?;
        let headers = config
            .get("headers")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));
        serde_json::json!({ "url": url, "headers": headers })
    };
    Some(CreateMcpPayload {
        name: name.to_string(),
        server_type: Some(server_type.into()),
        server_config: Some(server_config),
        description: Some(format!("Discovered in {}", path.display())),
        timeout: None,
        tags: Some(vec!["discovered".into()]),
        notes: None,
        trusted: Some(false),
    })
}

#[cfg(test)]
mod tests {
    use super::{
        detect_mcps_from_paths, detect_mcps_from_roots, detect_mcps_from_roots_controlled,
        ensure_mcp_trusted, import_mcp_payloads_transactional, load_mcp_scan_preferences,
        migrate_mcp_scan_preferences, redact_server_secrets, save_mcp_scan_preferences_inner,
        McpScanPreferences, MCP_SCAN_DEFAULTS_VERSION,
    };
    use crate::db::SqliteDbState;
    use crate::mcp::{
        store,
        types::{CreateMcpPayload, McpServer},
    };

    #[test]
    fn export_redacts_environment_and_headers() {
        let mut stdio = McpServer {
            server_config: serde_json::json!({
                "command": "server",
                "env": { "API_TOKEN": "secret", "MODE": "production" }
            }),
            ..Default::default()
        };
        redact_server_secrets(&mut stdio);
        assert_eq!(stdio.server_config["env"]["API_TOKEN"], "__REDACTED__");
        assert_eq!(stdio.server_config["env"]["MODE"], "__REDACTED__");

        let mut http = McpServer {
            server_type: "http".into(),
            server_config: serde_json::json!({
                "url": "https://example.com/mcp",
                "headers": { "Authorization": "Bearer secret" }
            }),
            ..Default::default()
        };
        redact_server_secrets(&mut http);
        assert_eq!(
            http.server_config["headers"]["Authorization"],
            "__REDACTED__"
        );
    }

    #[test]
    fn connection_tests_require_explicit_trust() {
        let mut mcp = McpServer::default();
        assert!(ensure_mcp_trusted(&mcp).is_err());
        mcp.trusted = true;
        assert!(ensure_mcp_trusted(&mcp).is_ok());
    }

    #[test]
    fn scanning_configuration_files_does_not_require_database_writes() {
        let root =
            std::env::temp_dir().join(format!("agent-toolbox-mcp-scan-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let valid = root.join("mcp.json");
        let invalid = root.join("invalid.json");
        std::fs::write(
            &valid,
            r#"{"mcpServers":{"filesystem":{"command":"node","args":["server.js"]}}}"#,
        )
        .unwrap();
        std::fs::write(&invalid, "{not-json").unwrap();

        let (detected, warnings) = detect_mcps_from_paths(vec![valid.clone(), invalid]);
        assert_eq!(detected.len(), 1);
        assert_eq!(detected[0].payload.name, "filesystem");
        assert_eq!(detected[0].preview, "node");
        assert_eq!(detected[0].source_path, valid.to_string_lossy());
        assert_eq!(warnings.len(), 1);

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn scanning_codex_toml_discovers_enabled_stdio_and_http_servers() {
        let root =
            std::env::temp_dir().join(format!("agent-toolbox-codex-scan-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let config_path = root.join("config.toml");
        std::fs::write(
            &config_path,
            r#"
[mcp_servers.shadcn]
command = "npx"
args = ["-y", "shadcn@latest", "mcp"]

[mcp_servers.shadcn.env]
API_TOKEN = "secret"

[mcp_servers.supabase]
url = "https://example.com/mcp"

[mcp_servers.supabase.http_headers]
Authorization = "Bearer secret"

[mcp_servers.disabled]
enabled = false
command = "disabled"
"#,
        )
        .unwrap();

        let (detected, warnings) = detect_mcps_from_paths(vec![config_path]);
        assert!(warnings.is_empty());
        assert_eq!(detected.len(), 2);

        let shadcn = detected
            .iter()
            .find(|server| server.payload.name == "shadcn")
            .unwrap();
        assert_eq!(shadcn.preview, "npx");
        assert_eq!(shadcn.payload.trusted, Some(false));
        assert_eq!(
            shadcn.payload.server_config.as_ref().unwrap()["env"]["API_TOKEN"],
            "secret"
        );

        let supabase = detected
            .iter()
            .find(|server| server.payload.name == "supabase")
            .unwrap();
        assert_eq!(supabase.preview, "https://example.com/mcp");
        assert_eq!(
            supabase.payload.server_config.as_ref().unwrap()["headers"]["Authorization"],
            "Bearer secret"
        );

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn invalid_codex_toml_is_reported_as_toml() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-invalid-codex-scan-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let config_path = root.join("config.toml");
        std::fs::write(&config_path, "[mcp_servers.broken").unwrap();

        let (detected, warnings) = detect_mcps_from_paths(vec![config_path]);
        assert!(detected.is_empty());
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].starts_with("Invalid TOML in "));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn scanning_roots_discovers_nested_mcp_configuration_files() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-mcp-root-scan-{}",
            uuid::Uuid::new_v4()
        ));
        let nested = root.join("client").join("settings");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(
            nested.join("custom-mcp.json"),
            r#"{"mcpServers":{"nested":{"url":"https://example.com/mcp"}}}"#,
        )
        .unwrap();
        std::fs::write(root.join("unrelated.json"), r#"{"theme":"dark"}"#).unwrap();
        std::fs::write(root.join("invalid-settings.json"), [0xff, 0xfe, 0xfd]).unwrap();
        std::fs::write(root.join("empty_mcp_config.json"), "").unwrap();
        let tracker = root.join("code_tracker").join("active");
        std::fs::create_dir_all(&tracker).unwrap();
        std::fs::write(
            tracker.join("ignored_mcp_config.json"),
            r#"{"mcpServers":{"ignored":{"command":"ignored"}}}"#,
        )
        .unwrap();

        let (detected, warnings) = detect_mcps_from_roots(vec![root.clone()]);
        assert_eq!(detected.len(), 1);
        assert_eq!(detected[0].payload.name, "nested");
        assert_eq!(detected[0].preview, "https://example.com/mcp");
        assert!(warnings.is_empty());

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn mcp_scan_honors_cancellation_before_traversal() {
        let root = std::env::temp_dir();
        let (detected, _, cancelled) =
            detect_mcps_from_roots_controlled(vec![root], &|| true, &mut |_| {
                panic!("must not scan")
            });
        assert!(cancelled);
        assert!(detected.is_empty());
    }

    #[test]
    fn scan_root_preferences_are_cleaned_and_persisted() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-mcp-preferences-{}",
            uuid::Uuid::new_v4()
        ));
        let state = SqliteDbState::new(&root).unwrap();
        let saved = save_mcp_scan_preferences_inner(
            &state,
            McpScanPreferences {
                roots: vec![
                    "  C:\\MCP  ".into(),
                    "".into(),
                    "c:\\mcp".into(),
                    "~/custom-mcp".into(),
                ],
                defaults_version: 0,
            },
        )
        .unwrap();
        assert_eq!(saved.roots, vec!["C:\\MCP", "~/custom-mcp"]);
        assert_eq!(saved.defaults_version, MCP_SCAN_DEFAULTS_VERSION);
        assert_eq!(
            load_mcp_scan_preferences(&state).unwrap().roots,
            saved.roots
        );

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn old_scan_preferences_add_codex_config_once() {
        let codex_config = std::path::PathBuf::from(r"C:\Users\test\.codex\config.toml");
        let migrated = migrate_mcp_scan_preferences(
            McpScanPreferences {
                roots: vec![r"C:\MCP".into()],
                defaults_version: 0,
            },
            Some(codex_config.clone()),
        );
        assert_eq!(migrated.defaults_version, MCP_SCAN_DEFAULTS_VERSION);
        assert_eq!(
            migrated
                .roots
                .iter()
                .filter(|root| root.eq_ignore_ascii_case(&codex_config.to_string_lossy()))
                .count(),
            1
        );

        let migrated_again =
            migrate_mcp_scan_preferences(migrated.clone(), Some(codex_config.clone()));
        assert_eq!(migrated_again.roots, migrated.roots);

        let current_preferences = McpScanPreferences {
            roots: vec![r"C:\MCP".into()],
            defaults_version: MCP_SCAN_DEFAULTS_VERSION,
        };
        assert_eq!(
            migrate_mcp_scan_preferences(current_preferences.clone(), Some(codex_config)).roots,
            current_preferences.roots
        );
    }

    #[test]
    fn batch_mcp_import_rolls_back_every_item_on_write_failure() {
        let root =
            std::env::temp_dir().join(format!("agent-toolbox-mcp-import-{}", uuid::Uuid::new_v4()));
        let state = SqliteDbState::new(&root).unwrap();
        {
            let conn = state.conn.lock().unwrap();
            conn.execute_batch("CREATE TRIGGER fail_mcp_import BEFORE INSERT ON mcp_server WHEN json_extract(NEW.data, '$.name') = 'Fail' BEGIN SELECT RAISE(ABORT, 'forced failure'); END;").unwrap();
        }
        let valid = |name: &str| CreateMcpPayload {
            name: name.into(),
            server_type: Some("stdio".into()),
            server_config: Some(serde_json::json!({"command": "node", "args": []})),
            ..Default::default()
        };
        assert!(
            import_mcp_payloads_transactional(&state, vec![valid("First"), valid("Fail")]).is_err()
        );
        assert!(store::load_mcp_list(&state).unwrap().is_empty());
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn imported_mcp_servers_are_forced_to_untrusted() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-mcp-untrusted-import-{}",
            uuid::Uuid::new_v4()
        ));
        let state = SqliteDbState::new(&root).unwrap();
        let imported = import_mcp_payloads_transactional(
            &state,
            vec![CreateMcpPayload {
                name: "filesystem".into(),
                server_type: Some("stdio".into()),
                server_config: Some(serde_json::json!({"command": "node", "args": []})),
                trusted: Some(true),
                ..Default::default()
            }],
        )
        .unwrap();
        assert!(!imported[0].trusted);
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }
}
