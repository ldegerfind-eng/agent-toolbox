use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServer {
    pub id: String,
    pub name: String,
    pub server_type: String,
    pub server_config: Value,
    pub description: Option<String>,
    #[serde(default)]
    pub timeout: Option<i64>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub sort_index: i32,
    pub notes: Option<String>,
    #[serde(default)]
    pub trusted: bool,
    pub created_at: String,
    pub updated_at: String,
}

impl Default for McpServer {
    fn default() -> Self {
        let now = chrono::Utc::now().to_rfc3339();
        Self {
            id: String::new(),
            name: String::new(),
            server_type: "stdio".into(),
            server_config: serde_json::json!({"command": "", "args": []}),
            description: None,
            timeout: None,
            tags: vec![],
            sort_index: 0,
            notes: None,
            trusted: false,
            created_at: now.clone(),
            updated_at: now,
        }
    }
}

pub fn validate_mcp(
    server_type: &str,
    server_config: &Value,
    timeout: Option<i64>,
) -> Result<(), String> {
    if !matches!(server_type, "stdio" | "http" | "sse") {
        return Err("Server type must be stdio, http, or sse".into());
    }
    if let Some(timeout) = timeout {
        if !(100..=300_000).contains(&timeout) {
            return Err("Timeout must be between 100 and 300000 milliseconds".into());
        }
    }
    if !server_config.is_object() {
        return Err("Server configuration must be an object".into());
    }
    if server_type == "stdio" {
        let command_missing = match server_config.get("command").and_then(Value::as_str) {
            Some(command) => command.is_empty(),
            None => true,
        };
        if command_missing {
            return Err("Stdio servers require a command".into());
        }
        if let Some(args) = server_config.get("args") {
            if !args.is_array()
                || !args
                    .as_array()
                    .is_some_and(|values| values.iter().all(Value::is_string))
            {
                return Err("Stdio arguments must be an array of strings".into());
            }
        }
        validate_string_map(server_config.get("env"), "Stdio environment")?;
    } else {
        let url = server_config
            .get("url")
            .and_then(Value::as_str)
            .ok_or("HTTP and SSE servers require a URL")?;
        let parsed = url::Url::parse(url).map_err(|_| "Server URL is invalid")?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err("Server URL must use HTTP or HTTPS".into());
        }
        validate_string_map(server_config.get("headers"), "HTTP headers")?;
    }
    Ok(())
}

fn validate_string_map(value: Option<&Value>, field: &str) -> Result<(), String> {
    if let Some(value) = value {
        let object = value
            .as_object()
            .ok_or_else(|| format!("{field} must be an object"))?;
        if !object.values().all(Value::is_string) {
            return Err(format!("{field} values must be strings"));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CreateMcpPayload {
    pub name: String,
    pub server_type: Option<String>,
    pub server_config: Option<Value>,
    pub description: Option<String>,
    pub timeout: Option<i64>,
    pub tags: Option<Vec<String>>,
    pub notes: Option<String>,
    pub trusted: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateMcpPayload {
    pub name: Option<String>,
    pub server_type: Option<String>,
    pub server_config: Option<Value>,
    pub description: Option<String>,
    pub timeout: Option<i64>,
    pub tags: Option<Vec<String>>,
    pub notes: Option<String>,
    pub trusted: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpScanCandidate {
    pub key: String,
    pub name: String,
    pub server_type: String,
    pub source_path: String,
    pub preview: String,
    pub status: String,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct McpScanResult {
    pub candidates: Vec<McpScanCandidate>,
    pub warnings: Vec<String>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::validate_mcp;

    #[test]
    fn validates_mcp_connection_shapes() {
        assert!(validate_mcp(
            "stdio",
            &json!({ "command": "npx", "args": ["-y"] }),
            Some(30_000)
        )
        .is_ok());
        assert!(validate_mcp("http", &json!({ "url": "http://localhost:3000/mcp" }), None).is_ok());
        assert!(validate_mcp("stdio", &json!({ "args": [] }), None).is_err());
        assert!(validate_mcp(
            "stdio",
            &json!({ "command": "node", "env": { "PORT": 3000 } }),
            None
        )
        .is_err());
        assert!(validate_mcp(
            "http",
            &json!({ "url": "http://localhost", "headers": { "Authorization": "Bearer token" } }),
            None
        )
        .is_ok());
        assert!(validate_mcp("sse", &json!({ "url": "file:///tmp/server" }), None).is_err());
    }
}
