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
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const MCP_PROTOCOL_VERSION: &str = "2025-11-25";
const SUPPORTED_MCP_PROTOCOL_VERSIONS: &[&str] =
    &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const MAX_MCP_MESSAGE_BYTES: usize = 1_048_576;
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

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpTestResult {
    pub ok: bool,
    pub message: String,
    pub transport: String,
    pub protocol_version: Option<String>,
    pub server_name: Option<String>,
    pub server_version: Option<String>,
    pub capabilities: Vec<String>,
    pub latency_ms: u64,
}

fn ensure_mcp_trusted(mcp: &McpServer) -> Result<(), String> {
    if mcp.trusted {
        Ok(())
    } else {
        Err("This MCP server is not trusted. Review its command, arguments, environment variables, URL, and headers before testing or deploying it.".into())
    }
}

#[derive(Debug)]
struct McpHandshakeDetails {
    protocol_version: String,
    server_name: String,
    server_version: String,
    capabilities: Vec<String>,
    transport: String,
}

#[derive(Debug)]
struct SseEvent {
    event: Option<String>,
    data: String,
}

struct SseReader {
    response: reqwest::Response,
    buffer: Vec<u8>,
}

impl SseReader {
    fn new(response: reqwest::Response) -> Self {
        Self {
            response,
            buffer: Vec::new(),
        }
    }

    async fn next_event(&mut self, deadline: Instant) -> Result<Option<SseEvent>, String> {
        loop {
            if let Some((index, delimiter_len)) = find_sse_boundary(&self.buffer) {
                let mut bytes = self
                    .buffer
                    .drain(..index + delimiter_len)
                    .collect::<Vec<_>>();
                bytes.truncate(index);
                let text = String::from_utf8(bytes)
                    .map_err(|_| "MCP SSE stream returned non-UTF-8 data".to_string())?;
                if let Some(event) = parse_sse_event(&text) {
                    return Ok(Some(event));
                }
                continue;
            }
            if self.buffer.len() > MAX_MCP_MESSAGE_BYTES {
                return Err("MCP SSE event exceeded the 1 MiB safety limit".into());
            }
            let chunk = tokio::time::timeout(remaining(deadline)?, self.response.chunk())
                .await
                .map_err(|_| "MCP initialize request timed out".to_string())?
                .map_err(|error| format!("Failed to read MCP SSE stream: {error}"))?;
            match chunk {
                Some(chunk) => self.buffer.extend_from_slice(&chunk),
                None if self.buffer.is_empty() => return Ok(None),
                None => {
                    self.buffer.extend_from_slice(b"\n\n");
                }
            }
        }
    }
}

fn initialize_request() -> Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": MCP_PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": { "name": "agent-toolbox", "version": env!("CARGO_PKG_VERSION") }
        }
    })
}

fn initialized_notification() -> Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    })
}

fn remaining(deadline: Instant) -> Result<Duration, String> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|duration| !duration.is_zero())
        .ok_or_else(|| "MCP initialize request timed out".to_string())
}

fn find_sse_boundary(bytes: &[u8]) -> Option<(usize, usize)> {
    bytes
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|index| (index, 4))
        .or_else(|| {
            bytes
                .windows(2)
                .position(|window| window == b"\n\n")
                .map(|index| (index, 2))
        })
}

fn parse_sse_event(text: &str) -> Option<SseEvent> {
    let mut event = None;
    let mut data = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        if line.starts_with(':') {
            continue;
        }
        let (field, value) = line
            .split_once(':')
            .map(|(field, value)| (field, value.strip_prefix(' ').unwrap_or(value)))
            .unwrap_or((line, ""));
        match field {
            "event" => event = Some(value.to_string()),
            "data" => data.push(value),
            _ => {}
        }
    }
    (!data.is_empty() || event.is_some()).then(|| SseEvent {
        event,
        data: data.join("\n"),
    })
}

fn parse_initialize_response(
    response: &Value,
    transport: &str,
) -> Result<McpHandshakeDetails, String> {
    if response.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
        || response.get("id") != Some(&Value::from(1))
    {
        return Err("Server did not return the matching JSON-RPC initialize response".into());
    }
    if let Some(error) = response.get("error") {
        let code = error.get("code").and_then(Value::as_i64);
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("Unknown MCP initialization error");
        return Err(match code {
            Some(code) => format!("MCP initialize failed ({code}): {message}"),
            None => format!("MCP initialize failed: {message}"),
        });
    }
    let result = response
        .get("result")
        .and_then(Value::as_object)
        .ok_or("Server did not return an MCP initialize result")?;
    let protocol_version = result
        .get("protocolVersion")
        .and_then(Value::as_str)
        .ok_or("Initialize result is missing protocolVersion")?;
    if !SUPPORTED_MCP_PROTOCOL_VERSIONS.contains(&protocol_version) {
        return Err(format!(
            "Server selected unsupported MCP protocol version {protocol_version}"
        ));
    }
    let server_info = result
        .get("serverInfo")
        .and_then(Value::as_object)
        .ok_or("Initialize result is missing serverInfo")?;
    let server_name = server_info
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.trim().is_empty())
        .ok_or("Initialize result is missing serverInfo.name")?;
    let server_version = server_info
        .get("version")
        .and_then(Value::as_str)
        .filter(|version| !version.trim().is_empty())
        .ok_or("Initialize result is missing serverInfo.version")?;
    let mut capabilities = result
        .get("capabilities")
        .and_then(Value::as_object)
        .ok_or("Initialize result is missing capabilities")?
        .keys()
        .cloned()
        .collect::<Vec<_>>();
    capabilities.sort();
    Ok(McpHandshakeDetails {
        protocol_version: protocol_version.into(),
        server_name: server_name.into(),
        server_version: server_version.into(),
        capabilities,
        transport: transport.into(),
    })
}

fn configured_headers(
    config: &Value,
) -> Result<Vec<(reqwest::header::HeaderName, reqwest::header::HeaderValue)>, String> {
    let mut headers = Vec::new();
    if let Some(values) = config.get("headers").and_then(Value::as_object) {
        for (name, value) in values {
            let normalized = name.to_ascii_lowercase();
            if matches!(
                normalized.as_str(),
                "accept" | "content-type" | "mcp-protocol-version" | "mcp-session-id"
            ) {
                return Err(format!(
                    "Header {name} is managed by Agent Toolbox and cannot be overridden"
                ));
            }
            let name = reqwest::header::HeaderName::from_bytes(name.as_bytes())
                .map_err(|error| format!("Invalid HTTP header name {name}: {error}"))?;
            let value = value
                .as_str()
                .ok_or_else(|| format!("HTTP header {name} must be a string"))?;
            let value = reqwest::header::HeaderValue::from_str(value)
                .map_err(|error| format!("Invalid HTTP header value for {name}: {error}"))?;
            headers.push((name, value));
        }
    }
    Ok(headers)
}

fn apply_configured_headers(
    mut request: reqwest::RequestBuilder,
    headers: &[(reqwest::header::HeaderName, reqwest::header::HeaderValue)],
) -> reqwest::RequestBuilder {
    for (name, value) in headers {
        request = request.header(name, value);
    }
    request
}

async fn read_limited_json_response(
    mut response: reqwest::Response,
    deadline: Instant,
) -> Result<Value, String> {
    let mut body = Vec::new();
    loop {
        let chunk = tokio::time::timeout(remaining(deadline)?, response.chunk())
            .await
            .map_err(|_| "MCP initialize request timed out".to_string())?
            .map_err(|error| format!("Failed to read MCP response: {error}"))?;
        let Some(chunk) = chunk else {
            break;
        };
        if body.len() + chunk.len() > MAX_MCP_MESSAGE_BYTES {
            return Err("MCP response exceeded the 1 MiB safety limit".into());
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body)
        .map_err(|error| format!("MCP server returned invalid JSON: {error}"))
}

async fn read_sse_json_response(
    reader: &mut SseReader,
    deadline: Instant,
) -> Result<Value, String> {
    while let Some(event) = reader.next_event(deadline).await? {
        if event.data.trim().is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(&event.data)
            .map_err(|error| format!("MCP SSE event returned invalid JSON: {error}"))?;
        if value.get("id") == Some(&Value::from(1)) {
            return Ok(value);
        }
    }
    Err("MCP SSE stream ended before returning the initialize response".into())
}

async fn finish_http_initialization(
    client: &reqwest::Client,
    url: &str,
    headers: &[(reqwest::header::HeaderName, reqwest::header::HeaderValue)],
    details: &McpHandshakeDetails,
    session_id: Option<&str>,
    streamable: bool,
) -> Result<(), String> {
    let mut request = client
        .post(url)
        .header("Accept", "application/json, text/event-stream")
        .header(reqwest::header::CONTENT_TYPE, "application/json");
    if streamable {
        request = request.header("MCP-Protocol-Version", &details.protocol_version);
    }
    if let Some(session_id) = session_id {
        request = request.header("MCP-Session-Id", session_id);
    }
    let response = apply_configured_headers(request, headers)
        .body(initialized_notification().to_string())
        .send()
        .await
        .map_err(|error| format!("Failed to send initialized notification: {error}"))?;
    if response.status() != reqwest::StatusCode::ACCEPTED {
        return Err(format!(
            "Server rejected initialized notification with HTTP {}",
            response.status()
        ));
    }
    Ok(())
}

async fn test_stdio_connection(
    mcp: &McpServer,
    timeout: Duration,
) -> Result<McpHandshakeDetails, String> {
    let command = mcp.server_config["command"]
        .as_str()
        .ok_or("Missing command in server config")?;
    let args = mcp.server_config["args"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut process = tokio::process::Command::new(command);
    process.args(args.iter().filter_map(Value::as_str));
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
    let deadline = Instant::now() + timeout;
    let attempt = async {
        stdin
            .write_all(format!("{}\n", initialize_request()).as_bytes())
            .await
            .map_err(|error| format!("Failed to send MCP initialize request: {error}"))?;
        stdin.flush().await.map_err(|error| error.to_string())?;
        let mut lines = BufReader::new(stdout).lines();
        for _ in 0..64 {
            let response_line = tokio::time::timeout(remaining(deadline)?, lines.next_line())
                .await
                .map_err(|_| "MCP initialize request timed out".to_string())?
                .map_err(|error| format!("Failed to read MCP response: {error}"))?
                .ok_or("MCP server exited before responding to initialize")?;
            if response_line.len() > MAX_MCP_MESSAGE_BYTES {
                return Err("MCP response exceeded the 1 MiB safety limit".into());
            }
            let response: Value = serde_json::from_str(&response_line)
                .map_err(|error| format!("MCP server returned invalid JSON: {error}"))?;
            if response.get("id") == Some(&Value::from(1)) {
                let details = parse_initialize_response(&response, "stdio")?;
                stdin
                    .write_all(format!("{}\n", initialized_notification()).as_bytes())
                    .await
                    .map_err(|error| format!("Failed to finish MCP initialization: {error}"))?;
                stdin.flush().await.map_err(|error| error.to_string())?;
                return Ok(details);
            }
        }
        Err("MCP server sent too many messages before the initialize response".into())
    }
    .await;
    drop(stdin);
    if tokio::time::timeout(Duration::from_millis(500), child.wait())
        .await
        .is_err()
    {
        let _ = child.kill().await;
        let _ = child.wait().await;
    }
    attempt
}

async fn test_streamable_http_connection(
    mcp: &McpServer,
    timeout: Duration,
) -> Result<McpHandshakeDetails, String> {
    let url = mcp.server_config["url"]
        .as_str()
        .ok_or("Missing URL in server config")?;
    let headers = configured_headers(&mcp.server_config)?;
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|error| error.to_string())?;
    let deadline = Instant::now() + timeout;
    let response = apply_configured_headers(
        client
            .post(url)
            .header("Accept", "application/json, text/event-stream")
            .header(reqwest::header::CONTENT_TYPE, "application/json"),
        &headers,
    )
    .body(initialize_request().to_string())
    .send()
    .await
    .map_err(|error| format!("Connection failed: {error}"))?;
    let status = response.status();
    if matches!(
        status,
        reqwest::StatusCode::BAD_REQUEST
            | reqwest::StatusCode::NOT_FOUND
            | reqwest::StatusCode::METHOD_NOT_ALLOWED
    ) {
        return test_legacy_sse_connection(mcp, timeout).await;
    }
    if !status.is_success() {
        return Err(format!("MCP initialize endpoint returned HTTP {status}"));
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let session_id = response
        .headers()
        .get("MCP-Session-Id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let message = if content_type.contains("application/json") {
        read_limited_json_response(response, deadline).await?
    } else if content_type.contains("text/event-stream") {
        read_sse_json_response(&mut SseReader::new(response), deadline).await?
    } else {
        return Err(format!(
            "Unexpected MCP initialize content type {content_type}"
        ));
    };
    let details = parse_initialize_response(&message, "streamable-http")?;
    finish_http_initialization(
        &client,
        url,
        &headers,
        &details,
        session_id.as_deref(),
        true,
    )
    .await?;
    if let Some(session_id) = session_id {
        let request = client
            .delete(url)
            .header("MCP-Protocol-Version", &details.protocol_version)
            .header("MCP-Session-Id", session_id);
        let _ = apply_configured_headers(request, &headers).send().await;
    }
    Ok(details)
}

fn resolve_legacy_sse_endpoint(base_url: &str, endpoint: &str) -> Result<String, String> {
    let base = url::Url::parse(base_url).map_err(|error| error.to_string())?;
    let resolved = base
        .join(endpoint.trim())
        .map_err(|error| format!("Invalid legacy SSE message endpoint: {error}"))?;
    if resolved.scheme() != base.scheme()
        || resolved.host_str() != base.host_str()
        || resolved.port_or_known_default() != base.port_or_known_default()
    {
        return Err(
            "Legacy SSE message endpoint must use the same origin as the configured URL".into(),
        );
    }
    Ok(resolved.to_string())
}

async fn test_legacy_sse_connection(
    mcp: &McpServer,
    timeout: Duration,
) -> Result<McpHandshakeDetails, String> {
    let url = mcp.server_config["url"]
        .as_str()
        .ok_or("Missing URL in server config")?;
    let headers = configured_headers(&mcp.server_config)?;
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|error| error.to_string())?;
    let deadline = Instant::now() + timeout;
    let response = apply_configured_headers(
        client.get(url).header("Accept", "text/event-stream"),
        &headers,
    )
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
    if !status.is_success() || !content_type.contains("text/event-stream") {
        return Err(format!(
            "Legacy SSE endpoint returned HTTP {status} with content type {content_type}"
        ));
    }
    let mut reader = SseReader::new(response);
    let endpoint = loop {
        let event = reader
            .next_event(deadline)
            .await?
            .ok_or("Legacy SSE stream ended before providing a message endpoint")?;
        if event.event.as_deref() == Some("endpoint") {
            break resolve_legacy_sse_endpoint(url, &event.data)?;
        }
    };
    let response = apply_configured_headers(
        client
            .post(&endpoint)
            .header("Accept", "application/json, text/event-stream")
            .header(reqwest::header::CONTENT_TYPE, "application/json"),
        &headers,
    )
    .body(initialize_request().to_string())
    .send()
    .await
    .map_err(|error| format!("Failed to send legacy SSE initialize request: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "Legacy SSE message endpoint rejected initialize with HTTP {}",
            response.status()
        ));
    }
    let message = read_sse_json_response(&mut reader, deadline).await?;
    let details = parse_initialize_response(&message, "legacy-sse")?;
    finish_http_initialization(&client, &endpoint, &headers, &details, None, false).await?;
    Ok(details)
}

async fn test_mcp_connection_inner(mcp: &McpServer) -> McpTestResult {
    let started = Instant::now();
    let timeout = Duration::from_millis(mcp.timeout.unwrap_or(30_000) as u64);
    let attempt = match mcp.server_type.as_str() {
        "stdio" => test_stdio_connection(mcp, timeout).await,
        "http" => test_streamable_http_connection(mcp, timeout).await,
        "sse" => test_legacy_sse_connection(mcp, timeout).await,
        _ => Err("Unsupported MCP transport".into()),
    };
    let latency_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
    match attempt {
        Ok(details) => McpTestResult {
            ok: true,
            message: format!(
                "Connected to {} {} using MCP {}",
                details.server_name, details.server_version, details.protocol_version
            ),
            transport: details.transport,
            protocol_version: Some(details.protocol_version),
            server_name: Some(details.server_name),
            server_version: Some(details.server_version),
            capabilities: details.capabilities,
            latency_ms,
        },
        Err(message) => McpTestResult {
            ok: false,
            message,
            transport: mcp.server_type.clone(),
            protocol_version: None,
            server_name: None,
            server_version: None,
            capabilities: Vec::new(),
            latency_ms,
        },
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
    Ok(test_mcp_connection_inner(&mcp).await)
}

#[tauri::command]
pub async fn preview_mcp_client_deployment(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
    client: String,
) -> Result<super::deployment::McpClientDeploymentPreview, String> {
    let mcp = store::load_mcp(&state, &id)?.ok_or_else(|| "MCP server not found".to_string())?;
    validate_mcp(&mcp.server_type, &mcp.server_config, mcp.timeout)?;
    ensure_mcp_trusted(&mcp)?;
    super::deployment::preview(&mcp, &client)
}

#[tauri::command]
pub async fn deploy_mcp_to_client(
    state: tauri::State<'_, SqliteDbState>,
    id: String,
    client: String,
    expected_state_hash: String,
) -> Result<super::deployment::McpClientDeploymentResult, String> {
    let mcp = store::load_mcp(&state, &id)?.ok_or_else(|| "MCP server not found".to_string())?;
    validate_mcp(&mcp.server_type, &mcp.server_config, mcp.timeout)?;
    ensure_mcp_trusted(&mcp)?;
    super::deployment::deploy(&mcp, &client, &expected_state_hash)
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
            if scanned == 1 || scanned.is_multiple_of(20) {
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
        migrate_mcp_scan_preferences, parse_initialize_response, redact_server_secrets,
        save_mcp_scan_preferences_inner, test_mcp_connection_inner, McpScanPreferences,
        MCP_SCAN_DEFAULTS_VERSION,
    };
    use crate::db::SqliteDbState;
    use crate::mcp::{
        store,
        types::{CreateMcpPayload, McpServer},
    };
    use std::future::Future;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    fn run_async<T>(future: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(future)
    }

    fn read_http_request(stream: &mut TcpStream) -> String {
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let mut bytes = Vec::new();
        let mut chunk = [0_u8; 4096];
        let header_end = loop {
            let read = stream.read(&mut chunk).unwrap();
            assert!(read > 0, "HTTP client closed before sending headers");
            bytes.extend_from_slice(&chunk[..read]);
            if let Some(index) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
                break index + 4;
            }
        };
        let headers = String::from_utf8(bytes[..header_end].to_vec()).unwrap();
        let content_length = headers
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().unwrap())
            })
            .unwrap_or(0);
        while bytes.len() < header_end + content_length {
            let read = stream.read(&mut chunk).unwrap();
            assert!(read > 0, "HTTP client closed before sending its body");
            bytes.extend_from_slice(&chunk[..read]);
        }
        String::from_utf8(bytes).unwrap()
    }

    fn write_http_response(
        stream: &mut TcpStream,
        status: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) {
        let mut response = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n",
            body.len()
        );
        for (name, value) in headers {
            response.push_str(&format!("{name}: {value}\r\n"));
        }
        response.push_str("\r\n");
        response.push_str(body);
        stream.write_all(response.as_bytes()).unwrap();
        stream.flush().unwrap();
    }

    fn initialize_result_with_protocol(server_name: &str, protocol_version: &str) -> String {
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": {
                "protocolVersion": protocol_version,
                "capabilities": {
                    "resources": { "subscribe": true },
                    "tools": { "listChanged": true }
                },
                "serverInfo": {
                    "name": server_name,
                    "version": "1.2.3"
                }
            }
        })
        .to_string()
    }

    fn initialize_result(server_name: &str) -> String {
        initialize_result_with_protocol(server_name, "2025-11-25")
    }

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
    fn initialize_results_require_supported_versions_and_server_identity() {
        let valid = serde_json::from_str(&initialize_result("local-test")).unwrap();
        let details = parse_initialize_response(&valid, "stdio").unwrap();
        assert_eq!(details.protocol_version, "2025-11-25");
        assert_eq!(details.server_name, "local-test");
        assert_eq!(details.capabilities, vec!["resources", "tools"]);

        let unsupported = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": {
                "protocolVersion": "2099-01-01",
                "capabilities": {},
                "serverInfo": { "name": "future", "version": "1" }
            }
        });
        assert!(parse_initialize_response(&unsupported, "http")
            .unwrap_err()
            .contains("unsupported MCP protocol version"));

        let error = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "error": { "code": -32602, "message": "Unsupported protocol version" }
        });
        assert!(parse_initialize_response(&error, "http")
            .unwrap_err()
            .contains("-32602"));
    }

    #[test]
    fn streamable_http_performs_initialize_notification_and_session_cleanup() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut initialize, _) = listener.accept().unwrap();
            let request = read_http_request(&mut initialize);
            assert!(request.starts_with("POST /mcp HTTP/1.1"));
            assert!(request.contains("\"method\":\"initialize\""));
            write_http_response(
                &mut initialize,
                "200 OK",
                &[
                    ("Content-Type", "application/json"),
                    ("MCP-Session-Id", "test-session"),
                ],
                &initialize_result("streamable-test"),
            );

            let (mut initialized, _) = listener.accept().unwrap();
            let request = read_http_request(&mut initialized);
            assert!(request.starts_with("POST /mcp HTTP/1.1"));
            assert!(request
                .to_ascii_lowercase()
                .contains("mcp-session-id: test-session"));
            assert!(request
                .to_ascii_lowercase()
                .contains("mcp-protocol-version: 2025-11-25"));
            assert!(request.contains("\"method\":\"notifications/initialized\""));
            write_http_response(&mut initialized, "202 Accepted", &[], "");

            let (mut cleanup, _) = listener.accept().unwrap();
            let request = read_http_request(&mut cleanup);
            assert!(request.starts_with("DELETE /mcp HTTP/1.1"));
            assert!(request
                .to_ascii_lowercase()
                .contains("mcp-session-id: test-session"));
            write_http_response(&mut cleanup, "200 OK", &[], "");
        });
        let mcp = McpServer {
            server_type: "http".into(),
            server_config: serde_json::json!({
                "url": format!("http://{address}/mcp"),
                "headers": { "Authorization": "Bearer test" }
            }),
            timeout: Some(5_000),
            trusted: true,
            ..Default::default()
        };

        let result = run_async(test_mcp_connection_inner(&mcp));
        assert!(result.ok, "{}", result.message);
        assert_eq!(result.transport, "streamable-http");
        assert_eq!(result.protocol_version.as_deref(), Some("2025-11-25"));
        assert_eq!(result.server_name.as_deref(), Some("streamable-test"));
        assert_eq!(result.capabilities, vec!["resources", "tools"]);
        server.join().unwrap();
    }

    #[test]
    fn legacy_sse_uses_the_advertised_same_origin_message_endpoint() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut events, _) = listener.accept().unwrap();
            let request = read_http_request(&mut events);
            assert!(request.starts_with("GET /sse HTTP/1.1"));
            events
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\nevent: endpoint\ndata: /messages\r\n\r\n",
                )
                .unwrap();
            events.flush().unwrap();

            let (mut initialize, _) = listener.accept().unwrap();
            let request = read_http_request(&mut initialize);
            assert!(request.starts_with("POST /messages HTTP/1.1"));
            assert!(request.contains("\"method\":\"initialize\""));
            write_http_response(&mut initialize, "202 Accepted", &[], "");
            events
                .write_all(
                    format!(
                        "event: message\r\ndata: {}\r\n\r\n",
                        initialize_result_with_protocol("legacy-test", "2024-11-05")
                    )
                    .as_bytes(),
                )
                .unwrap();
            events.flush().unwrap();

            let (mut initialized, _) = listener.accept().unwrap();
            let request = read_http_request(&mut initialized);
            assert!(request.starts_with("POST /messages HTTP/1.1"));
            assert!(request.contains("\"method\":\"notifications/initialized\""));
            write_http_response(&mut initialized, "202 Accepted", &[], "");
        });
        let mcp = McpServer {
            server_type: "sse".into(),
            server_config: serde_json::json!({
                "url": format!("http://{address}/sse"),
                "headers": {}
            }),
            timeout: Some(5_000),
            trusted: true,
            ..Default::default()
        };

        let result = run_async(test_mcp_connection_inner(&mcp));
        assert!(result.ok, "{}", result.message);
        assert_eq!(result.transport, "legacy-sse");
        assert_eq!(result.protocol_version.as_deref(), Some("2024-11-05"));
        assert_eq!(result.server_name.as_deref(), Some("legacy-test"));
        server.join().unwrap();
    }

    #[test]
    #[ignore = "requires Node.js to run a controlled stdio MCP process"]
    fn live_stdio_mcp_process_completes_initialize_and_shuts_down() {
        let script = r#"const rl=require('readline').createInterface({input:process.stdin});rl.on('line',(line)=>{const message=JSON.parse(line);if(message.method==='initialize'){console.log(JSON.stringify({jsonrpc:'2.0',id:1,result:{protocolVersion:'2025-11-25',capabilities:{tools:{}},serverInfo:{name:'stdio-test',version:'1.0.0'}}}));}else if(message.method==='notifications/initialized'){process.exit(0);}});"#;
        let mcp = McpServer {
            server_type: "stdio".into(),
            server_config: serde_json::json!({
                "command": "node",
                "args": ["-e", script],
                "env": {}
            }),
            timeout: Some(5_000),
            trusted: true,
            ..Default::default()
        };

        let result = run_async(test_mcp_connection_inner(&mcp));
        assert!(result.ok, "{}", result.message);
        assert_eq!(result.transport, "stdio");
        assert_eq!(result.server_name.as_deref(), Some("stdio-test"));
        assert!(result.capabilities.contains(&"tools".into()));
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
    fn scanning_codex_toml_discovers_enabled_stdio_and_http_servers() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-codex-mcp-scan-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let config = root.join("config.toml");
        std::fs::write(
            &config,
            r#"
[mcp_servers.filesystem]
command = "node"
args = ["server.js"]
env = { API_TOKEN = "secret" }

[mcp_servers.remote]
url = "https://example.com/mcp"
http_headers = { Authorization = "Bearer secret" }

[mcp_servers.disabled]
command = "disabled"
enabled = false
"#,
        )
        .unwrap();

        let (detected, warnings) = detect_mcps_from_paths(vec![config]);
        assert!(warnings.is_empty());
        assert_eq!(detected.len(), 2);
        let stdio = detected
            .iter()
            .find(|candidate| candidate.payload.name == "filesystem")
            .unwrap();
        assert_eq!(stdio.payload.server_type.as_deref(), Some("stdio"));
        assert_eq!(
            stdio.payload.server_config.as_ref().unwrap()["env"]["API_TOKEN"],
            "secret"
        );
        let http = detected
            .iter()
            .find(|candidate| candidate.payload.name == "remote")
            .unwrap();
        assert_eq!(http.payload.server_type.as_deref(), Some("http"));
        assert_eq!(
            http.payload.server_config.as_ref().unwrap()["headers"]["Authorization"],
            "Bearer secret"
        );
        assert!(detected
            .iter()
            .all(|candidate| candidate.payload.name != "disabled"));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn invalid_codex_toml_is_reported_as_toml() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-invalid-codex-mcp-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let config = root.join("config.toml");
        std::fs::write(&config, "[mcp_servers.invalid\n").unwrap();

        let (detected, warnings) = detect_mcps_from_paths(vec![config.clone()]);
        assert!(detected.is_empty());
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("Invalid TOML"));
        assert!(warnings[0].contains(&config.to_string_lossy().to_string()));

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
                defaults_version: MCP_SCAN_DEFAULTS_VERSION,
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
        let codex = std::env::temp_dir()
            .join("codex-home")
            .join(".codex")
            .join("config.toml");
        let migrated = migrate_mcp_scan_preferences(
            McpScanPreferences {
                roots: vec!["C:\\custom".into()],
                defaults_version: 0,
            },
            Some(codex.clone()),
        );
        assert_eq!(migrated.defaults_version, MCP_SCAN_DEFAULTS_VERSION);
        assert_eq!(
            migrated
                .roots
                .iter()
                .filter(|root| *root == &codex.to_string_lossy())
                .count(),
            1
        );
        let migrated_again = migrate_mcp_scan_preferences(migrated, Some(codex));
        assert_eq!(migrated_again.roots.len(), 2);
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
