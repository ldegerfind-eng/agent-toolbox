use serde_json::Value;

use super::types::Tool;

pub fn from_db_value(v: Value) -> Tool {
    Tool {
        id: v["id"].as_str().unwrap_or("").to_string(),
        name: v["name"].as_str().unwrap_or("").to_string(),
        description: v["description"].as_str().map(String::from),
        category: v["category"].as_str().unwrap_or("other").to_string(),
        icon_type: v["icon_type"].as_str().map(String::from),
        icon_value: v["icon_value"].as_str().map(String::from),
        homepage: v["homepage"].as_str().map(String::from),
        install_methods: v["install_methods"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|m| serde_json::from_value(m.clone()).ok())
                    .collect()
            })
            .unwrap_or_default(),
        detect_paths: v["detect_paths"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|p| p.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        executable: v["executable"].as_str().map(String::from),
        executable_path: v["executable_path"].as_str().map(String::from),
        launch_args: v["launch_args"].as_array().map(|arr| {
            arr.iter()
                .filter_map(|a| a.as_str().map(String::from))
                .collect()
        }),
        working_dir: v["working_dir"].as_str().map(String::from),
        status: v["status"].as_str().unwrap_or("not_installed").to_string(),
        installed_version: v["installed_version"].as_str().map(String::from),
        install_path: v["install_path"].as_str().map(String::from),
        install_method_used: v["install_method_used"].as_str().map(String::from),
        is_preset: v["is_preset"].as_bool().unwrap_or(false),
        is_custom: v["is_custom"].as_bool().unwrap_or(true),
        tags: v["tags"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|t| t.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        group_id: v["group_id"].as_str().map(String::from),
        sort_index: v["sort_index"].as_i64().unwrap_or(0) as i32,
        notes: v["notes"].as_str().map(String::from),
        created_at: v["created_at"].as_str().unwrap_or("").to_string(),
        updated_at: v["updated_at"].as_str().unwrap_or("").to_string(),
    }
}

pub fn to_db_value(tool: &Tool) -> Value {
    serde_json::to_value(tool).unwrap_or(serde_json::json!({}))
}
