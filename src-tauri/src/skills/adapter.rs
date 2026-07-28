use super::types::Skill;
use serde_json::Value;

pub fn from_db_value(v: Value) -> Skill {
    Skill {
        id: v["id"].as_str().unwrap_or("").to_string(),
        name: v["name"].as_str().unwrap_or("").to_string(),
        description: v["description"].as_str().map(String::from),
        source_type: v["source_type"].as_str().unwrap_or("local").to_string(),
        source_url: v["source_url"].as_str().map(String::from),
        source_branch: v["source_branch"].as_str().map(String::from),
        central_path: v["central_path"].as_str().unwrap_or("").to_string(),
        source_root: v["source_root"].as_str().map(String::from),
        source_relative_path: v["source_relative_path"].as_str().map(String::from),
        source_health: v["source_health"].as_str().unwrap_or("unknown").to_string(),
        health_message: v["health_message"].as_str().map(String::from),
        last_scanned_at: v["last_scanned_at"].as_str().map(String::from),
        last_checked_at: v["last_checked_at"].as_str().map(String::from),
        content_hash: v["content_hash"].as_str().map(String::from),
        status: v["status"].as_str().unwrap_or("ok").to_string(),
        target_path: v["target_path"].as_str().unwrap_or("").to_string(),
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
        independent_copy: v["independent_copy"].as_bool().unwrap_or(false),
        notes: v["notes"].as_str().map(String::from),
        created_at: v["created_at"].as_str().unwrap_or("").to_string(),
        updated_at: v["updated_at"].as_str().unwrap_or("").to_string(),
    }
}

pub fn to_db_value(skill: &Skill) -> Value {
    serde_json::to_value(skill).unwrap_or(serde_json::json!({}))
}
