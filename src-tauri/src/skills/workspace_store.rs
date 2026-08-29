use crate::db::{helpers, schema::DbTable, SqliteDbState};
use rusqlite::Connection;

use super::path_service::{
    expand_home, normalize_display_path, normalize_path_key, path_segments,
    resolve_existing_ancestors,
};
use super::workspace_types::{
    built_in_adapters, current_workspace_config_version, AiToolAdapter, SkillWorkspacePreferences,
    SkillWorkspaceUiState, WorkspaceSource, WorkspaceSourceType,
};

const WORKSPACE_PREFERENCES_ID: &str = "skill_workspace_preferences";
const LEGACY_SCAN_PREFERENCES_ID: &str = "skill_scan_preferences";

#[derive(serde::Deserialize)]
struct LegacySkillScanPreferences {
    #[serde(default)]
    roots: Vec<String>,
}

pub fn load_preferences(state: &SqliteDbState) -> Result<SkillWorkspacePreferences, String> {
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    let (preferences, needs_save) = load_preferences_from_conn(&conn)?;
    if needs_save {
        put_preferences(&conn, &preferences)?;
    }
    Ok(preferences)
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn save_preferences(
    state: &SqliteDbState,
    preferences: SkillWorkspacePreferences,
) -> Result<SkillWorkspacePreferences, String> {
    let preferences = normalize_preferences(preferences, true)?;
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    put_preferences(&conn, &preferences)?;
    Ok(preferences)
}

pub fn update_sources(
    state: &SqliteDbState,
    sources: Vec<WorkspaceSource>,
) -> Result<SkillWorkspacePreferences, String> {
    update_preferences(state, |preferences| preferences.sources = sources)
}

pub fn update_adapters(
    state: &SqliteDbState,
    adapters: Vec<AiToolAdapter>,
) -> Result<SkillWorkspacePreferences, String> {
    update_preferences(state, |preferences| preferences.adapters = adapters)
}

pub fn update_configuration(
    state: &SqliteDbState,
    sources: Vec<WorkspaceSource>,
    adapters: Vec<AiToolAdapter>,
) -> Result<SkillWorkspacePreferences, String> {
    update_preferences(state, |preferences| {
        preferences.sources = sources;
        preferences.adapters = adapters;
    })
}

pub fn update_ui_state(
    state: &SqliteDbState,
    ui_state: SkillWorkspaceUiState,
) -> Result<SkillWorkspacePreferences, String> {
    update_preferences(state, |preferences| preferences.ui_state = ui_state)
}

fn update_preferences(
    state: &SqliteDbState,
    update: impl FnOnce(&mut SkillWorkspacePreferences),
) -> Result<SkillWorkspacePreferences, String> {
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    let (mut preferences, _) = load_preferences_from_conn(&conn)?;
    update(&mut preferences);
    let preferences = normalize_preferences(preferences, true)?;
    put_preferences(&conn, &preferences)?;
    Ok(preferences)
}

fn load_preferences_from_conn(
    conn: &Connection,
) -> Result<(SkillWorkspacePreferences, bool), String> {
    if let Some(value) = helpers::db_get(conn, DbTable::SkillWorkspace, WORKSPACE_PREFERENCES_ID)? {
        let preferences = serde_json::from_value::<SkillWorkspacePreferences>(value)
            .map_err(|error| format!("Skill workspace preferences are invalid: {error}"))?;
        return normalize_preferences(preferences, false).map(|preferences| (preferences, false));
    }
    let legacy = helpers::db_get(conn, DbTable::Settings, LEGACY_SCAN_PREFERENCES_ID)?
        .and_then(|value| serde_json::from_value::<LegacySkillScanPreferences>(value).ok())
        .unwrap_or(LegacySkillScanPreferences { roots: Vec::new() });
    let preferences = SkillWorkspacePreferences {
        version: current_workspace_config_version(),
        sources: legacy
            .roots
            .into_iter()
            .enumerate()
            .filter_map(|(index, path)| {
                normalized_source(path, WorkspaceSourceType::ScanRoot, index).ok()
            })
            .collect(),
        adapters: built_in_adapters(),
        ui_state: Default::default(),
    };
    normalize_preferences(preferences, false).map(|preferences| (preferences, true))
}

fn put_preferences(
    conn: &Connection,
    preferences: &SkillWorkspacePreferences,
) -> Result<(), String> {
    helpers::db_put(
        conn,
        DbTable::SkillWorkspace,
        WORKSPACE_PREFERENCES_ID,
        &serde_json::to_value(preferences).map_err(|error| error.to_string())?,
    )
}

fn normalized_source(
    path: String,
    source_type: WorkspaceSourceType,
    _index: usize,
) -> Result<WorkspaceSource, String> {
    let source_path = expand_home(&path)?;
    let normalized_path = resolve_existing_ancestors(&source_path)?;
    Ok(WorkspaceSource {
        id: format!(
            "{}:{}",
            source_kind_id(&source_type),
            normalize_path_key(&normalized_path)
        ),
        path: normalize_display_path(&normalized_path),
        source_type,
        enabled: true,
    })
}

fn normalize_preferences(
    mut preferences: SkillWorkspacePreferences,
    strict: bool,
) -> Result<SkillWorkspacePreferences, String> {
    let stored_version = preferences.version;
    let mut sources = Vec::new();
    for (index, source) in preferences.sources.into_iter().enumerate() {
        let enabled = source.enabled;
        let id = source.id;
        let normalized =
            normalized_source(source.path, source.source_type, index).map(|mut item| {
                item.enabled = enabled;
                if !id.trim().is_empty() {
                    item.id = id;
                }
                item
            });
        let normalized = match normalized {
            Ok(source) => source,
            Err(_error) if !strict => continue,
            Err(error) => return Err(format!("Invalid workspace source {}: {error}", index + 1)),
        };
        let duplicate = sources.iter().any(|existing: &WorkspaceSource| {
            existing.source_type == normalized.source_type
                && normalize_path_key(std::path::Path::new(&existing.path))
                    == normalize_path_key(std::path::Path::new(&normalized.path))
        });
        if duplicate {
            if strict {
                return Err(format!(
                    "Workspace source {} duplicates an existing source",
                    index + 1
                ));
            }
        } else {
            sources.push(normalized);
        }
    }
    preferences.sources = sources;
    migrate_adapter_defaults(&mut preferences, stored_version);
    validate_adapters(&mut preferences.adapters, strict)?;
    preferences.version = current_workspace_config_version();
    preferences.adapters.sort_by(|left, right| {
        left.order
            .cmp(&right.order)
            .then_with(|| {
                left.display_name
                    .to_lowercase()
                    .cmp(&right.display_name.to_lowercase())
            })
            .then_with(|| left.key.cmp(&right.key))
    });
    Ok(preferences)
}

fn validate_adapters(adapters: &mut Vec<AiToolAdapter>, strict: bool) -> Result<(), String> {
    let mut keys = std::collections::HashSet::new();
    let mut valid = Vec::with_capacity(adapters.len());
    for (index, mut adapter) in adapters.drain(..).enumerate() {
        adapter.key = adapter.key.trim().to_ascii_lowercase();
        adapter.display_name = adapter.display_name.trim().to_string();
        let validation = (|| {
            if adapter.key.is_empty() {
                return Err("key must not be empty".to_string());
            }
            if !keys.insert(adapter.key.clone()) {
                return Err(format!("key '{}' is duplicated", adapter.key));
            }
            if adapter.display_name.is_empty() {
                return Err("display name must not be empty".to_string());
            }
            for pattern in &adapter.project_skill_patterns {
                path_segments(pattern)?;
            }
            for path in &adapter.global_skill_paths {
                expand_home(path)?;
            }
            Ok(())
        })();
        match validation {
            Ok(()) => valid.push(adapter),
            Err(_error) if !strict => {}
            Err(error) => return Err(format!("Invalid AI tool adapter {}: {error}", index + 1)),
        }
    }
    *adapters = valid;
    Ok(())
}

fn migrate_adapter_defaults(preferences: &mut SkillWorkspacePreferences, stored_version: u32) {
    let defaults = built_in_adapters();
    if preferences.adapters.is_empty() {
        preferences.adapters = defaults;
        return;
    }
    for adapter in defaults {
        if let Some(existing) = preferences
            .adapters
            .iter_mut()
            .find(|existing| existing.key == adapter.key)
        {
            if stored_version < 4 && !existing.custom {
                append_missing(
                    &mut existing.project_skill_patterns,
                    &adapter.project_skill_patterns,
                );
                append_missing(
                    &mut existing.global_skill_paths,
                    &adapter.global_skill_paths,
                );
            }
        } else {
            preferences.adapters.push(adapter);
        }
    }
}

fn append_missing(target: &mut Vec<String>, defaults: &[String]) {
    for value in defaults {
        if !target
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(value))
        {
            target.push(value.clone());
        }
    }
}

fn source_kind_id(source_type: &WorkspaceSourceType) -> &'static str {
    match source_type {
        WorkspaceSourceType::ScanRoot => "scan-root",
        WorkspaceSourceType::ManualProject => "manual-project",
    }
}

#[cfg(test)]
mod tests {
    use super::{load_preferences, save_preferences, update_adapters, update_sources};
    use crate::db::{helpers, schema::DbTable, SqliteDbState};
    use crate::skills::workspace_types::SkillWorkspacePreferences;
    use serde_json::json;

    #[test]
    fn version_three_preferences_gain_global_tool_roots_once() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-workspace-v3-adapters-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let state = SqliteDbState::new(&root).unwrap();
        let conn = state.conn.lock().unwrap();
        helpers::db_put(
            &conn,
            DbTable::SkillWorkspace,
            "skill_workspace_preferences",
            &json!({
                "version": 3,
                "sources": [],
                "adapters": [{
                    "key": "agent-skills",
                    "displayName": "Agent Skills / Codex",
                    "projectSkillPatterns": [".agents/skills"],
                    "globalSkillPaths": ["~/.agents/skills"],
                    "enabled": true
                }],
                "uiState": {}
            }),
        )
        .unwrap();
        drop(conn);

        let preferences = load_preferences(&state).unwrap();
        let agent_skills = preferences
            .adapters
            .iter()
            .find(|adapter| adapter.key == "agent-skills")
            .unwrap();
        assert_eq!(preferences.version, 4);
        assert!(agent_skills
            .global_skill_paths
            .iter()
            .any(|path| path == "~/.codex/skills"));
        assert!(agent_skills
            .project_skill_patterns
            .iter()
            .any(|path| path == ".codex/skills"));
        assert!(preferences
            .adapters
            .iter()
            .any(|adapter| adapter.key == "cursor"
                && adapter.global_skill_paths == ["~/.cursor/skills"]));

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn legacy_scan_roots_migrate_without_restoring_a_scan_cache() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-workspace-migration-{}",
            uuid::Uuid::new_v4()
        ));
        let scan_root = root.join("scan-root");
        std::fs::create_dir_all(&scan_root).unwrap();
        let state = SqliteDbState::new(&root).unwrap();
        let conn = state.conn.lock().unwrap();
        helpers::db_put(
            &conn,
            DbTable::Settings,
            "skill_scan_preferences",
            &json!({
                "roots": [scan_root.to_string_lossy().to_string()]
            }),
        )
        .unwrap();
        drop(conn);

        let preferences = load_preferences(&state).unwrap();
        assert_eq!(preferences.sources.len(), 1);
        assert!(preferences
            .adapters
            .iter()
            .any(|adapter| adapter.key == "agent-skills"));
        let conn = state.conn.lock().unwrap();
        assert!(helpers::db_get(
            &conn,
            DbTable::SkillWorkspace,
            "skill_workspace_preferences"
        )
        .unwrap()
        .is_some());
        drop(conn);
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn saving_preferences_keeps_custom_adapters() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-workspace-custom-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let state = SqliteDbState::new(&root).unwrap();
        let mut preferences = SkillWorkspacePreferences::default();
        preferences
            .adapters
            .push(crate::skills::workspace_types::AiToolAdapter {
                key: "custom".into(),
                display_name: "Custom".into(),
                project_skill_patterns: vec![".custom/skills".into()],
                global_skill_paths: vec![],
                shared_directory: false,
                compatible_tool_keys: vec![],
                recursive_skills: true,
                enabled: true,
                custom: true,
                order: 999,
            });
        let saved = save_preferences(&state, preferences).unwrap();
        assert!(saved.adapters.iter().any(|adapter| adapter.key == "custom"));
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn saving_sources_rejects_relative_paths_instead_of_dropping_them() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-workspace-invalid-source-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let state = SqliteDbState::new(&root).unwrap();
        let error = update_sources(
            &state,
            vec![crate::skills::workspace_types::WorkspaceSource {
                id: "relative".into(),
                path: "relative/project".into(),
                source_type: crate::skills::workspace_types::WorkspaceSourceType::ManualProject,
                enabled: true,
            }],
        )
        .unwrap_err();
        assert!(error.contains("Path must be absolute"));
        assert!(load_preferences(&state).unwrap().sources.is_empty());
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn saving_adapters_rejects_empty_duplicate_keys_and_invalid_patterns() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-workspace-invalid-adapter-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let state = SqliteDbState::new(&root).unwrap();
        let adapter = |key: &str, pattern: &str| crate::skills::workspace_types::AiToolAdapter {
            key: key.into(),
            display_name: "Custom".into(),
            project_skill_patterns: vec![pattern.into()],
            global_skill_paths: Vec::new(),
            shared_directory: false,
            compatible_tool_keys: Vec::new(),
            recursive_skills: true,
            enabled: true,
            custom: true,
            order: 1000,
        };

        assert!(update_adapters(&state, vec![adapter("", ".custom/skills")])
            .unwrap_err()
            .contains("key must not be empty"));
        assert!(update_adapters(
            &state,
            vec![adapter("same", ".a/skills"), adapter("SAME", ".b/skills")],
        )
        .unwrap_err()
        .contains("duplicated"));
        assert!(
            update_adapters(&state, vec![adapter("custom", "../skills")])
                .unwrap_err()
                .contains("pattern is invalid")
        );

        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }
}
