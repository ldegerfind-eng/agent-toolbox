use super::types::McpServer;
use serde_json::Value;

pub fn from_db_value(v: Value) -> McpServer {
    McpServer {
        id: v["id"].as_str().unwrap_or("").to_string(),
        name: v["name"].as_str().unwrap_or("").to_string(),
        server_type: v["server_type"].as_str().unwrap_or("stdio").to_string(),
        server_config: v
            .get("server_config")
            .cloned()
            .unwrap_or(serde_json::json!({"command": "", "args": []})),
        description: v["description"].as_str().map(String::from),
        timeout: v["timeout"].as_i64(),
        tags: v["tags"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|t| t.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        sort_index: v["sort_index"].as_i64().unwrap_or(0) as i32,
        notes: v["notes"].as_str().map(String::from),
        trusted: v["trusted"].as_bool().unwrap_or(false),
        created_at: v["created_at"].as_str().unwrap_or("").to_string(),
        updated_at: v["updated_at"].as_str().unwrap_or("").to_string(),
    }
}

pub fn to_db_value(mcp: &McpServer) -> Value {
    serde_json::to_value(mcp).unwrap_or(serde_json::json!({}))
}
