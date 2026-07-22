use rusqlite::Connection;
use serde_json::Value;

use crate::db::helpers;
use crate::db::schema::DbTable;
use crate::db::SqliteDbState;

use super::adapter;
use super::types::{
    CreateToolGroupPayload, CreateToolPayload, Tool, ToolGroup, ToolPreferences, UpdateToolPayload,
};

pub fn load_tool_list(state: &SqliteDbState) -> Result<Vec<Tool>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let rows = helpers::db_list(
        &conn,
        DbTable::Tool,
        Some("json_extract(data, '$.sort_index') ASC, updated_at DESC"),
    )?;
    Ok(rows
        .into_iter()
        .map(adapter::from_db_value)
        .filter(|tool| !is_internal_scan_artifact(tool))
        .collect())
}

pub fn load_tool(state: &SqliteDbState, id: &str) -> Result<Option<Tool>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let row = helpers::db_get(&conn, DbTable::Tool, id)?;
    Ok(row.map(adapter::from_db_value))
}

pub fn create_tool(state: &SqliteDbState, payload: CreateToolPayload) -> Result<Tool, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    create_tool_with_conn(&conn, payload)
}

pub fn create_tool_with_conn(
    conn: &Connection,
    payload: CreateToolPayload,
) -> Result<Tool, String> {
    let now = chrono::Utc::now().to_rfc3339();

    let install_methods: Vec<Value> = payload
        .install_methods
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(i, mut m)| {
            if let Some(obj) = m.as_object_mut() {
                if !obj.contains_key("id") {
                    obj.insert("id".into(), Value::String(format!("m{}", i + 1)));
                }
            }
            m
        })
        .collect();

    let tool = Tool {
        name: payload.name.trim().to_string(),
        description: blank_to_none(payload.description),
        category: blank_to_none(payload.category).unwrap_or_else(|| "other".into()),
        icon_type: blank_to_none(payload.icon_type),
        icon_value: blank_to_none(payload.icon_value),
        homepage: blank_to_none(payload.homepage),
        install_methods: install_methods
            .iter()
            .filter_map(|m| serde_json::from_value(m.clone()).ok())
            .collect(),
        detect_paths: clean_string_vec(payload.detect_paths.unwrap_or_default()),
        executable: blank_to_none(payload.executable),
        executable_path: blank_to_none(payload.executable_path),
        launch_args: payload.launch_args.map(clean_string_vec),
        working_dir: blank_to_none(payload.working_dir),
        tags: clean_string_vec(payload.tags.unwrap_or_default()),
        notes: blank_to_none(payload.notes),
        group_id: payload.group_id.filter(|group_id| !group_id.is_empty()),
        is_custom: true,
        is_preset: false,
        sort_index: 0,
        ..Default::default()
    };

    let db_value = adapter::to_db_value(&tool);
    let id = helpers::db_create(conn, DbTable::Tool, &db_value)?;

    let mut t = tool;
    t.id = id;
    t.created_at = now.clone();
    t.updated_at = now;

    // Auto-mark as installed if any detect_path exists on the filesystem
    if let Some(found) = t
        .detect_paths
        .iter()
        .find(|p| std::path::Path::new(p).exists())
    {
        t.status = "installed".into();
        let detected_path = std::path::Path::new(found);
        t.install_path = Some(if detected_path.is_file() {
            detected_path
                .parent()
                .unwrap_or(detected_path)
                .to_string_lossy()
                .to_string()
        } else {
            found.clone()
        });
    }

    helpers::db_put(conn, DbTable::Tool, &t.id, &adapter::to_db_value(&t))?;
    Ok(t)
}

pub fn load_tool_groups(state: &SqliteDbState) -> Result<Vec<ToolGroup>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let rows = helpers::db_list(
        &conn,
        DbTable::ToolGroup,
        Some("json_extract(data, '$.name') COLLATE NOCASE ASC"),
    )?;
    rows.into_iter()
        .map(|value| serde_json::from_value(value).map_err(|e| e.to_string()))
        .collect()
}

pub fn create_tool_group(
    state: &SqliteDbState,
    payload: CreateToolGroupPayload,
) -> Result<ToolGroup, String> {
    let name = payload.name.trim();
    if name.is_empty() {
        return Err("Group name is required".into());
    }
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let now = chrono::Utc::now().to_rfc3339();
    let id = helpers::db_create(
        &conn,
        DbTable::ToolGroup,
        &serde_json::json!({ "name": name }),
    )?;
    let group = ToolGroup {
        id,
        name: name.into(),
        created_at: now.clone(),
        updated_at: now,
    };
    helpers::db_put(
        &conn,
        DbTable::ToolGroup,
        &group.id,
        &serde_json::to_value(&group).map_err(|e| e.to_string())?,
    )?;
    Ok(group)
}

pub fn delete_tool_group(state: &SqliteDbState, id: &str) -> Result<bool, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let tools = helpers::db_list(&conn, DbTable::Tool, None)?;
    for value in tools {
        let mut tool = adapter::from_db_value(value);
        if tool.group_id.as_deref() == Some(id) {
            tool.group_id = None;
            tool.updated_at = chrono::Utc::now().to_rfc3339();
            helpers::db_put(&conn, DbTable::Tool, &tool.id, &adapter::to_db_value(&tool))?;
        }
    }
    helpers::db_delete(&conn, DbTable::ToolGroup, id)
}

pub fn load_tool_preferences(state: &SqliteDbState) -> Result<ToolPreferences, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let value = helpers::db_get(&conn, DbTable::ToolPreferences, "default")?;
    Ok(value
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default())
}

pub fn save_tool_preferences(
    state: &SqliteDbState,
    preferences: ToolPreferences,
) -> Result<ToolPreferences, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let value = serde_json::to_value(&preferences).map_err(|e| e.to_string())?;
    helpers::db_put(&conn, DbTable::ToolPreferences, "default", &value)?;
    Ok(preferences)
}

pub fn update_tool(
    state: &SqliteDbState,
    id: &str,
    payload: UpdateToolPayload,
) -> Result<Tool, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;

    let existing =
        helpers::db_get(&conn, DbTable::Tool, id)?.ok_or("Tool not found".to_string())?;
    let mut tool = adapter::from_db_value(existing);

    if let Some(v) = payload.name {
        tool.name = v.trim().to_string();
    }
    if let Some(v) = payload.description {
        tool.description = blank_to_none(Some(v));
    }
    if let Some(v) = payload.category {
        tool.category = blank_to_none(Some(v)).unwrap_or_else(|| "other".into());
    }
    if let Some(v) = payload.icon_type {
        tool.icon_type = blank_to_none(Some(v));
    }
    if let Some(v) = payload.icon_value {
        tool.icon_value = blank_to_none(Some(v));
    }
    if let Some(v) = payload.homepage {
        tool.homepage = blank_to_none(Some(v));
    }
    if let Some(v) = payload.detect_paths {
        tool.detect_paths = clean_string_vec(v);
    }
    if let Some(v) = payload.executable {
        tool.executable = blank_to_none(Some(v));
    }
    if let Some(v) = payload.executable_path {
        tool.executable_path = blank_to_none(Some(v));
    }
    if let Some(v) = payload.launch_args {
        let args = clean_string_vec(v);
        tool.launch_args = (!args.is_empty()).then_some(args);
    }
    if let Some(v) = payload.working_dir {
        tool.working_dir = blank_to_none(Some(v));
    }
    if let Some(v) = payload.tags {
        tool.tags = clean_string_vec(v);
    }
    if let Some(v) = payload.notes {
        tool.notes = blank_to_none(Some(v));
    }
    if let Some(v) = payload.status {
        tool.status = v;
    }
    if let Some(v) = payload.installed_version {
        tool.installed_version = (!v.is_empty()).then_some(v);
    }
    if let Some(v) = payload.install_path {
        tool.install_path = (!v.is_empty()).then_some(v);
    }
    if let Some(v) = payload.install_method_used {
        tool.install_method_used = (!v.is_empty()).then_some(v);
    }
    if let Some(v) = payload.sort_index {
        tool.sort_index = v;
    }
    if let Some(v) = payload.group_id {
        tool.group_id = (!v.is_empty()).then_some(v);
    }
    if let Some(v) = payload.install_methods {
        tool.install_methods = v
            .iter()
            .filter_map(|m| serde_json::from_value(m.clone()).ok())
            .collect();
    }

    tool.updated_at = chrono::Utc::now().to_rfc3339();
    let db_value = adapter::to_db_value(&tool);
    helpers::db_put(&conn, DbTable::Tool, id, &db_value)?;

    Ok(tool)
}

pub fn mark_uninstalled(state: &SqliteDbState, id: &str) -> Result<Tool, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let existing =
        helpers::db_get(&conn, DbTable::Tool, id)?.ok_or("Tool not found".to_string())?;
    let mut tool = adapter::from_db_value(existing);
    tool.status = "not_installed".into();
    tool.installed_version = None;
    tool.install_path = None;
    tool.install_method_used = None;
    tool.updated_at = chrono::Utc::now().to_rfc3339();
    helpers::db_put(&conn, DbTable::Tool, id, &adapter::to_db_value(&tool))?;
    Ok(tool)
}

pub fn delete_tool(state: &SqliteDbState, id: &str) -> Result<bool, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    helpers::db_delete(&conn, DbTable::Tool, id)
}

pub fn delete_all_tools(state: &SqliteDbState) -> Result<(), String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM tool", [])
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn is_internal_scan_artifact(tool: &Tool) -> bool {
    let name = tool.name.trim().to_ascii_lowercase();
    let executable = tool
        .executable
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let install_path = tool
        .install_path
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase();
    name.starts_with(".plugin")
        || name.starts_with(".sandbox")
        || looks_like_guid_name(&name)
        || executable == "appserver.exe"
        || install_path.contains("\\.plugin")
        || install_path.contains("/.plugin")
        || install_path.contains("\\.sandbox")
        || install_path.contains("/.sandbox")
}

fn blank_to_none(value: Option<String>) -> Option<String> {
    value.and_then(|value| {
        let trimmed = value.trim().to_string();
        (!trimmed.is_empty()).then_some(trimmed)
    })
}

fn clean_string_vec(values: Vec<String>) -> Vec<String> {
    values
        .into_iter()
        .filter_map(|value| blank_to_none(Some(value)))
        .collect()
}

fn looks_like_guid_name(name: &str) -> bool {
    let trimmed = name.trim_matches(|c| c == '{' || c == '}');
    trimmed.len() >= 8 && trimmed.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{
        create_tool, create_tool_group, delete_tool_group, load_tool_list, load_tool_preferences,
        save_tool_preferences, update_tool,
    };
    use crate::db::SqliteDbState;
    use crate::tools::types::{
        CreateToolGroupPayload, CreateToolPayload, ToolPreferences, UpdateToolPayload,
    };

    #[test]
    fn created_tools_keep_identity_and_timestamps() {
        let path = unique_test_path("tool-store");
        let state = SqliteDbState::new(&path).unwrap();
        let tool = create_tool(
            &state,
            CreateToolPayload {
                name: "Test Tool".into(),
                description: None,
                category: None,
                icon_type: None,
                icon_value: None,
                homepage: None,
                install_methods: None,
                detect_paths: None,
                executable: None,
                executable_path: None,
                launch_args: None,
                working_dir: None,
                tags: None,
                notes: None,
                group_id: None,
            },
        )
        .unwrap();
        let stored = load_tool_list(&state).unwrap();

        assert!(!tool.id.is_empty());
        assert!(!tool.created_at.is_empty());
        assert_eq!(stored[0].id, tool.id);
        assert_eq!(stored[0].name, "Test Tool");
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn created_tools_normalize_blank_optional_fields() {
        let path = unique_test_path("tool-normalize");
        let state = SqliteDbState::new(&path).unwrap();
        let tool = create_tool(
            &state,
            CreateToolPayload {
                name: " Messy Tool ".into(),
                description: Some("  ".into()),
                category: None,
                icon_type: Some(" ".into()),
                icon_value: Some(" https://example.com/icon.png ".into()),
                homepage: Some(" ".into()),
                install_methods: None,
                detect_paths: Some(vec![" ".into(), " C:/Tools/Messy/Messy.exe ".into()]),
                executable: Some(" Messy.exe ".into()),
                executable_path: Some(" ".into()),
                launch_args: Some(vec![" ".into(), " --verbose ".into()]),
                working_dir: Some(" ".into()),
                tags: Some(vec![" ".into(), " AI ".into()]),
                notes: Some(" ".into()),
                group_id: None,
            },
        )
        .unwrap();

        assert_eq!(tool.name, "Messy Tool");
        assert_eq!(tool.category, "other");
        assert_eq!(tool.description, None);
        assert_eq!(tool.icon_type, None);
        assert_eq!(
            tool.icon_value.as_deref(),
            Some("https://example.com/icon.png")
        );
        assert_eq!(tool.homepage, None);
        assert_eq!(tool.detect_paths, vec!["C:/Tools/Messy/Messy.exe"]);
        assert_eq!(tool.executable.as_deref(), Some("Messy.exe"));
        assert_eq!(tool.executable_path, None);
        assert_eq!(tool.launch_args, Some(vec!["--verbose".into()]));
        assert_eq!(tool.working_dir, None);
        assert_eq!(tool.tags, vec!["AI"]);
        assert_eq!(tool.notes, None);
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn detected_executable_records_its_parent_as_install_directory() {
        let path = unique_test_path("tool-detected-executable");
        let executable = path.join("Devin").join("Devin.exe");
        std::fs::create_dir_all(executable.parent().unwrap()).unwrap();
        std::fs::write(&executable, b"test").unwrap();
        let state = SqliteDbState::new(&path).unwrap();
        let tool = create_tool(
            &state,
            CreateToolPayload {
                name: "Devin".into(),
                description: None,
                category: None,
                icon_type: None,
                icon_value: None,
                homepage: None,
                install_methods: None,
                detect_paths: Some(vec![executable.to_string_lossy().to_string()]),
                executable: Some("Devin.exe".into()),
                executable_path: Some(executable.to_string_lossy().to_string()),
                launch_args: None,
                working_dir: None,
                tags: None,
                notes: None,
                group_id: None,
            },
        )
        .unwrap();

        assert_eq!(tool.status, "installed");
        assert_eq!(
            tool.install_path.as_deref(),
            executable
                .parent()
                .map(|parent| parent.to_string_lossy())
                .as_deref()
        );
        drop(state);
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn deleting_a_group_unassigns_its_tools() {
        let path = unique_test_path("tool-group");
        let state = SqliteDbState::new(&path).unwrap();
        let group = create_tool_group(
            &state,
            CreateToolGroupPayload {
                name: "Editors".into(),
            },
        )
        .unwrap();
        let tool = create_tool(
            &state,
            CreateToolPayload {
                name: "Grouped Tool".into(),
                description: None,
                category: None,
                icon_type: None,
                icon_value: None,
                homepage: None,
                install_methods: None,
                detect_paths: None,
                executable: None,
                executable_path: None,
                launch_args: None,
                working_dir: None,
                tags: None,
                notes: None,
                group_id: Some(group.id.clone()),
            },
        )
        .unwrap();

        assert!(delete_tool_group(&state, &group.id).unwrap());
        let stored = load_tool_list(&state).unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].id, tool.id);
        assert_eq!(stored[0].group_id, None);
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn tool_preferences_are_persisted() {
        let path = unique_test_path("tool-preferences");
        let state = SqliteDbState::new(&path).unwrap();
        let expected = ToolPreferences {
            auto_detect: false,
            check_updates: true,
        };

        assert!(
            !save_tool_preferences(&state, expected.clone())
                .unwrap()
                .auto_detect
        );
        let stored = load_tool_preferences(&state).unwrap();
        assert!(!stored.auto_detect);
        assert!(stored.check_updates);
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn update_tool_can_clear_install_fields() {
        let path = unique_test_path("tool-clear-install");
        let state = SqliteDbState::new(&path).unwrap();
        let tool = create_tool(
            &state,
            CreateToolPayload {
                name: "Installed Tool".into(),
                description: None,
                category: None,
                icon_type: None,
                icon_value: None,
                homepage: None,
                install_methods: None,
                detect_paths: None,
                executable: None,
                executable_path: None,
                launch_args: None,
                working_dir: None,
                tags: None,
                notes: None,
                group_id: None,
            },
        )
        .unwrap();

        let installed = update_tool(
            &state,
            &tool.id,
            UpdateToolPayload {
                status: Some("installed".into()),
                install_path: Some("C:/Tools/Example".into()),
                installed_version: Some("1.0.0".into()),
                install_method_used: Some("m1".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(installed.install_path.as_deref(), Some("C:/Tools/Example"));

        let cleared = update_tool(
            &state,
            &tool.id,
            UpdateToolPayload {
                status: Some("not_installed".into()),
                install_path: Some(String::new()),
                installed_version: Some(String::new()),
                install_method_used: Some(String::new()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(cleared.status, "not_installed");
        assert_eq!(cleared.install_path, None);
        assert_eq!(cleared.installed_version, None);
        assert_eq!(cleared.install_method_used, None);
        let _ = std::fs::remove_dir_all(path);
    }

    fn unique_test_path(prefix: &str) -> PathBuf {
        std::env::temp_dir().join(format!("agent-toolbox-{prefix}-{}", uuid::Uuid::new_v4()))
    }
}
