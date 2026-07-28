use super::types::McpServer;
use serde::Serialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use toml_edit::{Array, DocumentMut, Item, Table};
use uuid::Uuid;

const MAX_CLIENT_CONFIG_BYTES: u64 = 1_048_576;
const REDACTED_VALUE: &str = "__REDACTED__";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum McpClientTarget {
    Codex,
    ClaudeDesktop,
}

impl McpClientTarget {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "codex" => Ok(Self::Codex),
            "claudeDesktop" => Ok(Self::ClaudeDesktop),
            _ => Err("Client must be codex or claudeDesktop".into()),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::ClaudeDesktop => "claudeDesktop",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::ClaudeDesktop => "Claude Desktop",
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpClientDeploymentPreview {
    pub client: String,
    pub path: String,
    pub server_name: String,
    pub exists: bool,
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<Value>,
    pub after: Value,
    pub state_hash: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpClientDeploymentResult {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup_path: Option<String>,
    pub changed: bool,
    pub message: String,
}

fn default_config_path(target: McpClientTarget) -> Result<PathBuf, String> {
    match target {
        McpClientTarget::Codex => user_home()
            .map(|home| home.join(".codex").join("config.toml"))
            .ok_or_else(|| "Could not determine the user home directory".into()),
        McpClientTarget::ClaudeDesktop => {
            #[cfg(target_os = "windows")]
            {
                std::env::var("APPDATA")
                    .map(PathBuf::from)
                    .map(|path| path.join("Claude").join("claude_desktop_config.json"))
                    .map_err(|_| "Could not determine the Windows AppData directory".into())
            }
            #[cfg(target_os = "macos")]
            {
                user_home()
                    .map(|home| {
                        home.join("Library")
                            .join("Application Support")
                            .join("Claude")
                            .join("claude_desktop_config.json")
                    })
                    .ok_or_else(|| "Could not determine the user home directory".into())
            }
            #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
            {
                user_home()
                    .map(|home| {
                        home.join(".config")
                            .join("Claude")
                            .join("claude_desktop_config.json")
                    })
                    .ok_or_else(|| "Could not determine the user home directory".into())
            }
        }
    }
}

fn user_home() -> Option<PathBuf> {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok()
        .map(PathBuf::from)
}

fn validate_server_name(name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("MCP server name cannot be empty".into());
    }
    if name.len() > 128 || name.chars().any(char::is_control) {
        return Err(
            "MCP server name must be at most 128 characters without control characters".into(),
        );
    }
    Ok(())
}

fn ensure_supported(target: McpClientTarget, mcp: &McpServer) -> Result<(), String> {
    match (target, mcp.server_type.as_str()) {
        (McpClientTarget::Codex, "stdio" | "http") => Ok(()),
        (McpClientTarget::Codex, "sse") => {
            Err("Codex deployment does not support legacy SSE servers".into())
        }
        (McpClientTarget::ClaudeDesktop, "stdio") => Ok(()),
        (McpClientTarget::ClaudeDesktop, "http" | "sse") => Err(
            "Claude Desktop local configuration supports stdio servers only; add remote connectors from Claude instead"
                .into(),
        ),
        _ => Err("Unsupported MCP server type".into()),
    }
}

fn read_config(path: &Path) -> Result<Option<String>, String> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(format!(
                "Could not inspect client configuration {}: {error}",
                path.display()
            ))
        }
    };
    if metadata.file_type().is_symlink() {
        return Err(format!(
            "Refusing to modify symbolic-link configuration {}",
            path.display()
        ));
    }
    if !metadata.is_file() {
        return Err(format!(
            "Client configuration path is not a file: {}",
            path.display()
        ));
    }
    if metadata.len() > MAX_CLIENT_CONFIG_BYTES {
        return Err(format!(
            "Client configuration exceeds the 1 MiB safety limit: {}",
            path.display()
        ));
    }
    fs::read_to_string(path).map(Some).map_err(|error| {
        format!(
            "Could not read client configuration {}: {error}",
            path.display()
        )
    })
}

fn state_hash(content: Option<&str>) -> String {
    let mut hash = Sha256::new();
    match content {
        Some(content) => {
            hash.update(b"present\0");
            hash.update(content.as_bytes());
        }
        None => hash.update(b"missing\0"),
    }
    format!("{:x}", hash.finalize())
}

fn string_map(value: Option<&Value>) -> Result<Map<String, Value>, String> {
    let Some(value) = value else {
        return Ok(Map::new());
    };
    value
        .as_object()
        .cloned()
        .ok_or_else(|| "Expected a string map".into())
}

fn stdio_json_config(mcp: &McpServer) -> Result<Value, String> {
    let command = mcp
        .server_config
        .get("command")
        .and_then(Value::as_str)
        .ok_or_else(|| "Stdio server command is missing".to_string())?;
    let args = mcp
        .server_config
        .get("args")
        .cloned()
        .unwrap_or_else(|| Value::Array(Vec::new()));
    let env = string_map(mcp.server_config.get("env"))?;
    let mut config = Map::new();
    config.insert("command".into(), Value::String(command.into()));
    config.insert("args".into(), args);
    if !env.is_empty() {
        config.insert("env".into(), Value::Object(env));
    }
    Ok(Value::Object(config))
}

fn codex_json_config(mcp: &McpServer) -> Result<Value, String> {
    if mcp.server_type == "stdio" {
        let mut config = stdio_json_config(mcp)?;
        config
            .as_object_mut()
            .expect("stdio configuration is an object")
            .insert("enabled".into(), Value::Bool(true));
        return Ok(config);
    }
    let url = mcp
        .server_config
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| "HTTP server URL is missing".to_string())?;
    let headers = string_map(mcp.server_config.get("headers"))?;
    let mut config = Map::new();
    config.insert("enabled".into(), Value::Bool(true));
    config.insert("url".into(), Value::String(url.into()));
    if !headers.is_empty() {
        config.insert("http_headers".into(), Value::Object(headers));
    }
    Ok(Value::Object(config))
}

fn parse_json_document(content: Option<&str>) -> Result<Value, String> {
    match content.map(str::trim) {
        None | Some("") => Ok(Value::Object(Map::new())),
        Some(content) => {
            let value: Value = serde_json::from_str(content)
                .map_err(|error| format!("Invalid Claude Desktop JSON configuration: {error}"))?;
            if !value.is_object() {
                return Err("Claude Desktop configuration root must be a JSON object".into());
            }
            Ok(value)
        }
    }
}

fn render_claude(
    content: Option<&str>,
    mcp: &McpServer,
) -> Result<(String, Option<Value>, Value), String> {
    let mut document = parse_json_document(content)?;
    let root = document
        .as_object_mut()
        .expect("validated Claude Desktop configuration object");
    let servers = root
        .entry("mcpServers")
        .or_insert_with(|| Value::Object(Map::new()));
    let servers = servers
        .as_object_mut()
        .ok_or_else(|| "Claude Desktop mcpServers must be a JSON object".to_string())?;
    let before = servers.get(&mcp.name).cloned();
    let after = stdio_json_config(mcp)?;
    servers.insert(mcp.name.clone(), after.clone());
    let rendered = serde_json::to_string_pretty(&document)
        .map_err(|error| format!("Could not render Claude Desktop configuration: {error}"))?
        + "\n";
    Ok((rendered, before, after))
}

fn parse_codex_document(content: Option<&str>) -> Result<DocumentMut, String> {
    match content.map(str::trim) {
        None | Some("") => Ok(DocumentMut::new()),
        Some(_) => content
            .expect("non-empty content")
            .parse::<DocumentMut>()
            .map_err(|error| format!("Invalid Codex TOML configuration: {error}")),
    }
}

fn value_to_toml_table(value: &Value) -> Result<Table, String> {
    let object = value
        .as_object()
        .ok_or_else(|| "Codex server configuration must be an object".to_string())?;
    let mut table = Table::new();
    for (key, value) in object {
        let item = match value {
            Value::Bool(value) => toml_edit::value(*value),
            Value::String(value) => toml_edit::value(value.clone()),
            Value::Array(values) => {
                let mut array = Array::new();
                for value in values {
                    array.push(
                        value
                            .as_str()
                            .ok_or_else(|| format!("Codex {key} values must be strings"))?,
                    );
                }
                toml_edit::value(array)
            }
            Value::Object(values) => {
                let mut child = Table::new();
                for (child_key, child_value) in values {
                    child.insert(
                        child_key,
                        toml_edit::value(
                            child_value
                                .as_str()
                                .ok_or_else(|| format!("Codex {key} values must be strings"))?,
                        ),
                    );
                }
                Item::Table(child)
            }
            _ => return Err(format!("Unsupported Codex configuration field: {key}")),
        };
        table.insert(key, item);
    }
    Ok(table)
}

fn extract_codex_server(content: Option<&str>, name: &str) -> Result<Option<Value>, String> {
    let Some(content) = content.filter(|content| !content.trim().is_empty()) else {
        return Ok(None);
    };
    let value = toml::from_str::<toml::Value>(content)
        .map_err(|error| format!("Invalid Codex TOML configuration: {error}"))?;
    value
        .get("mcp_servers")
        .and_then(toml::Value::as_table)
        .and_then(|servers| servers.get(name))
        .map(|value| serde_json::to_value(value).map_err(|error| error.to_string()))
        .transpose()
}

fn render_codex(
    content: Option<&str>,
    mcp: &McpServer,
) -> Result<(String, Option<Value>, Value), String> {
    let before = extract_codex_server(content, &mcp.name)?;
    let after = codex_json_config(mcp)?;
    let mut document = parse_codex_document(content)?;
    if !document.as_table().contains_key("mcp_servers") {
        let mut servers = Table::new();
        servers.set_implicit(true);
        document
            .as_table_mut()
            .insert("mcp_servers", Item::Table(servers));
    }
    let servers = document
        .get_mut("mcp_servers")
        .and_then(Item::as_table_mut)
        .ok_or_else(|| "Codex mcp_servers must be a TOML table".to_string())?;
    servers.insert(&mcp.name, Item::Table(value_to_toml_table(&after)?));
    let rendered = document.to_string();
    toml::from_str::<toml::Value>(&rendered)
        .map_err(|error| format!("Rendered Codex configuration is invalid: {error}"))?;
    Ok((rendered, before, after))
}

fn render_config(
    target: McpClientTarget,
    content: Option<&str>,
    mcp: &McpServer,
) -> Result<(String, Option<Value>, Value), String> {
    match target {
        McpClientTarget::Codex => render_codex(content, mcp),
        McpClientTarget::ClaudeDesktop => render_claude(content, mcp),
    }
}

fn is_sensitive_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    ["password", "secret", "token", "authorization", "cookie"]
        .iter()
        .any(|needle| key.contains(needle))
}

fn redact_value(value: &mut Value, parent_key: Option<&str>) {
    if parent_key.is_some_and(|key| matches!(key, "env" | "headers" | "http_headers")) {
        if let Some(values) = value.as_object_mut() {
            for value in values.values_mut() {
                *value = Value::String(REDACTED_VALUE.into());
            }
        }
        return;
    }
    match value {
        Value::Object(values) => {
            for (key, value) in values {
                if is_sensitive_key(key) {
                    *value = Value::String(REDACTED_VALUE.into());
                } else {
                    redact_value(value, Some(key));
                }
            }
        }
        Value::Array(values) => {
            for value in values {
                redact_value(value, parent_key);
            }
        }
        _ => {}
    }
}

fn deployment_warnings(target: McpClientTarget, mcp: &McpServer) -> Vec<String> {
    let mut warnings = Vec::new();
    let has_env = mcp
        .server_config
        .get("env")
        .and_then(Value::as_object)
        .is_some_and(|values| !values.is_empty());
    let has_headers = mcp
        .server_config
        .get("headers")
        .and_then(Value::as_object)
        .is_some_and(|values| !values.is_empty());
    if has_env || has_headers {
        warnings.push(format!(
            "{} stores this server's configured secrets in its local plaintext configuration; preview values are redacted",
            target.label()
        ));
    }
    warnings.push(format!(
        "Restart {} after deployment if it does not reload configuration automatically",
        target.label()
    ));
    warnings
}

pub fn preview_at_path(
    mcp: &McpServer,
    client: &str,
    path: &Path,
) -> Result<McpClientDeploymentPreview, String> {
    validate_server_name(&mcp.name)?;
    let target = McpClientTarget::parse(client)?;
    ensure_supported(target, mcp)?;
    let content = read_config(path)?;
    let (_rendered, mut before, mut after) = render_config(target, content.as_deref(), mcp)?;
    let action = match before.as_ref() {
        None => "add",
        Some(value) if value == &after => "unchanged",
        Some(_) => "replace",
    };
    if let Some(before) = before.as_mut() {
        redact_value(before, None);
    }
    redact_value(&mut after, None);
    Ok(McpClientDeploymentPreview {
        client: target.as_str().into(),
        path: path.to_string_lossy().into_owned(),
        server_name: mcp.name.clone(),
        exists: content.is_some(),
        action: action.into(),
        before,
        after,
        state_hash: state_hash(content.as_deref()),
        warnings: deployment_warnings(target, mcp),
    })
}

pub fn preview(mcp: &McpServer, client: &str) -> Result<McpClientDeploymentPreview, String> {
    let target = McpClientTarget::parse(client)?;
    preview_at_path(mcp, client, &default_config_path(target)?)
}

fn backup_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("config");
    let timestamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ");
    path.with_file_name(format!(
        "{name}.agent-toolbox-backup-{timestamp}-{}",
        Uuid::new_v4()
    ))
}

fn temp_path(path: &Path) -> PathBuf {
    path.with_file_name(format!(".agent-toolbox-{}.tmp", Uuid::new_v4()))
}

fn write_config_atomically(
    path: &Path,
    content: &str,
    existed: bool,
) -> Result<Option<PathBuf>, String> {
    let parent = path
        .parent()
        .ok_or_else(|| "Client configuration path has no parent directory".to_string())?;
    fs::create_dir_all(parent).map_err(|error| {
        format!(
            "Could not create client configuration directory {}: {error}",
            parent.display()
        )
    })?;
    let temp = temp_path(path);
    let write_result = (|| -> Result<(), String> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|error| format!("Could not create temporary configuration: {error}"))?;
        file.write_all(content.as_bytes())
            .map_err(|error| format!("Could not write temporary configuration: {error}"))?;
        file.sync_all()
            .map_err(|error| format!("Could not flush temporary configuration: {error}"))?;
        if existed {
            let permissions = fs::metadata(path)
                .map_err(|error| format!("Could not inspect configuration permissions: {error}"))?
                .permissions();
            fs::set_permissions(&temp, permissions).map_err(|error| {
                format!("Could not preserve configuration permissions: {error}")
            })?;
        }
        Ok(())
    })();
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }

    if !existed {
        if let Err(error) = fs::rename(&temp, path) {
            let _ = fs::remove_file(&temp);
            return Err(format!("Could not install client configuration: {error}"));
        }
        return Ok(None);
    }

    let backup = backup_path(path);
    fs::rename(path, &backup)
        .map_err(|error| format!("Could not create configuration backup: {error}"))?;
    if let Err(error) = fs::rename(&temp, path) {
        let restore = fs::rename(&backup, path);
        let _ = fs::remove_file(&temp);
        return match restore {
            Ok(()) => Err(format!(
                "Could not install client configuration; the original was restored: {error}"
            )),
            Err(restore_error) => Err(format!(
                "Could not install client configuration ({error}) or restore backup {} ({restore_error})",
                backup.display()
            )),
        };
    }
    Ok(Some(backup))
}

pub fn deploy_at_path(
    mcp: &McpServer,
    client: &str,
    expected_state_hash: &str,
    path: &Path,
) -> Result<McpClientDeploymentResult, String> {
    validate_server_name(&mcp.name)?;
    let target = McpClientTarget::parse(client)?;
    ensure_supported(target, mcp)?;
    let content = read_config(path)?;
    if state_hash(content.as_deref()) != expected_state_hash {
        return Err(
            "Client configuration changed after preview. Review a fresh preview before deploying."
                .into(),
        );
    }
    let (rendered, before, after) = render_config(target, content.as_deref(), mcp)?;
    if before.as_ref() == Some(&after) {
        return Ok(McpClientDeploymentResult {
            path: path.to_string_lossy().into_owned(),
            backup_path: None,
            changed: false,
            message: format!("{} already contains this MCP configuration", target.label()),
        });
    }
    let backup = write_config_atomically(path, &rendered, content.is_some())?;
    Ok(McpClientDeploymentResult {
        path: path.to_string_lossy().into_owned(),
        backup_path: backup.map(|path| path.to_string_lossy().into_owned()),
        changed: true,
        message: format!("Deployed {} to {}", mcp.name, target.label()),
    })
}

pub fn deploy(
    mcp: &McpServer,
    client: &str,
    expected_state_hash: &str,
) -> Result<McpClientDeploymentResult, String> {
    let target = McpClientTarget::parse(client)?;
    deploy_at_path(
        mcp,
        client,
        expected_state_hash,
        &default_config_path(target)?,
    )
}

#[cfg(test)]
mod tests {
    use super::{deploy_at_path, preview_at_path, REDACTED_VALUE};
    use crate::mcp::types::McpServer;
    use serde_json::{json, Value};
    use std::fs;
    use std::path::PathBuf;
    use uuid::Uuid;

    fn temp_dir() -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("agent-toolbox-mcp-deploy-{}", Uuid::new_v4()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn trusted_stdio() -> McpServer {
        McpServer {
            name: "filesystem".into(),
            trusted: true,
            server_config: json!({
                "command": "node",
                "args": ["server.js"],
                "env": { "API_TOKEN": "secret" }
            }),
            ..Default::default()
        }
    }

    #[test]
    fn codex_preview_redacts_and_deployment_preserves_existing_toml() {
        let dir = temp_dir();
        let path = dir.join("config.toml");
        fs::write(
            &path,
            "# keep this comment\nmodel = \"gpt-test\"\n\n[mcp_servers.other]\ncommand = \"other\"\n",
        )
        .unwrap();
        let mcp = trusted_stdio();

        let preview = preview_at_path(&mcp, "codex", &path).unwrap();
        assert_eq!(preview.action, "add");
        assert_eq!(
            preview.after["env"]["API_TOKEN"],
            Value::String(REDACTED_VALUE.into())
        );

        let result = deploy_at_path(&mcp, "codex", &preview.state_hash, &path).unwrap();
        assert!(result.changed);
        assert!(result
            .backup_path
            .as_ref()
            .is_some_and(|path| PathBuf::from(path).exists()));
        let backup = fs::read_to_string(result.backup_path.unwrap()).unwrap();
        assert!(backup.contains("# keep this comment"));
        assert!(!backup.contains("filesystem"));
        let rendered = fs::read_to_string(&path).unwrap();
        assert!(rendered.contains("# keep this comment"));
        let value: toml::Value = toml::from_str(&rendered).unwrap();
        assert_eq!(value["model"].as_str(), Some("gpt-test"));
        assert_eq!(
            value["mcp_servers"]["other"]["command"].as_str(),
            Some("other")
        );
        assert_eq!(
            value["mcp_servers"]["filesystem"]["env"]["API_TOKEN"].as_str(),
            Some("secret")
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn codex_http_uses_url_and_http_headers_while_claude_rejects_it() {
        let dir = temp_dir();
        let codex_path = dir.join("config.toml");
        let mcp = McpServer {
            name: "remote".into(),
            server_type: "http".into(),
            server_config: json!({
                "url": "https://example.com/mcp",
                "headers": { "Authorization": "Bearer secret" }
            }),
            trusted: true,
            ..Default::default()
        };

        let preview = preview_at_path(&mcp, "codex", &codex_path).unwrap();
        assert_eq!(preview.after["url"], "https://example.com/mcp");
        assert_eq!(
            preview.after["http_headers"]["Authorization"],
            REDACTED_VALUE
        );
        deploy_at_path(&mcp, "codex", &preview.state_hash, &codex_path).unwrap();
        let value: toml::Value = toml::from_str(&fs::read_to_string(&codex_path).unwrap()).unwrap();
        assert_eq!(
            value["mcp_servers"]["remote"]["http_headers"]["Authorization"].as_str(),
            Some("Bearer secret")
        );

        let claude_error =
            preview_at_path(&mcp, "claudeDesktop", &dir.join("claude.json")).unwrap_err();
        assert!(claude_error.contains("stdio servers only"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn deployment_rejects_stale_preview_without_overwriting() {
        let dir = temp_dir();
        let path = dir.join("config.toml");
        fs::write(&path, "model = \"before\"\n").unwrap();
        let mcp = trusted_stdio();
        let preview = preview_at_path(&mcp, "codex", &path).unwrap();
        fs::write(&path, "model = \"changed\"\n").unwrap();

        let error = deploy_at_path(&mcp, "codex", &preview.state_hash, &path).unwrap_err();
        assert!(error.contains("changed after preview"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "model = \"changed\"\n");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn claude_deployment_preserves_other_json_fields_and_servers() {
        let dir = temp_dir();
        let path = dir.join("claude_desktop_config.json");
        fs::write(
            &path,
            serde_json::to_string_pretty(&json!({
                "preferences": { "theme": "dark" },
                "mcpServers": { "other": { "command": "other" } }
            }))
            .unwrap(),
        )
        .unwrap();
        let mcp = trusted_stdio();
        let preview = preview_at_path(&mcp, "claudeDesktop", &path).unwrap();
        assert_eq!(
            preview.after["env"]["API_TOKEN"],
            Value::String(REDACTED_VALUE.into())
        );

        let result = deploy_at_path(&mcp, "claudeDesktop", &preview.state_hash, &path).unwrap();
        assert!(result.backup_path.is_some());
        let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(value["preferences"]["theme"], "dark");
        assert_eq!(value["mcpServers"]["other"]["command"], "other");
        assert_eq!(
            value["mcpServers"]["filesystem"]["env"]["API_TOKEN"],
            "secret"
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
