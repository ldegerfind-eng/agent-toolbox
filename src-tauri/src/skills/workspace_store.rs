use crate::db::{helpers, schema::DbTable, SqliteDbState};

use super::path_service::{
    expand_home, normalize_display_path, normalize_path_key, resolve_existing_ancestors,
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
    if let Some(value) = helpers::db_get(&conn, DbTable::SkillWorkspace, WORKSPACE_PREFERENCES_ID)?
    {
        let preferences = serde_json::from_value::<SkillWorkspacePreferences>(value)
            .map_err(|error| format!("Skill workspace preferences are invalid: {error}"))?;
        return Ok(normalize_preferences(preferences));
    }

    let legacy = helpers::db_get(&conn, DbTable::Settings, LEGACY_SCAN_PREFERENCES_ID)?
        .and_then(|value| serde_json::from_value::<LegacySkillScanPreferences>(value).ok())
        .unwrap_or(LegacySkillScanPreferences { roots: Vec::new() });
    drop(conn);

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
    save_preferences(state, preferences)
}

pub fn save_preferences(
    state: &SqliteDbState,
    preferences: SkillWorkspacePreferences,
) -> Result<SkillWorkspacePreferences, String> {
    let preferences = normalize_preferences(preferences);
    let conn = state.conn.lock().map_err(|error| error.to_string())?;
    helpers::db_put(
        &conn,
        DbTable::SkillWorkspace,
        WORKSPACE_PREFERENCES_ID,
        &serde_json::to_value(&preferences).map_err(|error| error.to_string())?,
    )?;
    Ok(preferences)
}

pub fn update_sources(
    state: &SqliteDbState,
    sources: Vec<WorkspaceSource>,
) -> Result<SkillWorkspacePreferences, String> {
    let mut preferences = load_preferences(state)?;
    preferences.sources = sources;
    save_preferences(state, preferences)
}

pub fn update_adapters(
    state: &SqliteDbState,
    adapters: Vec<AiToolAdapter>,
) -> Result<SkillWorkspacePreferences, String> {
    let mut preferences = load_preferences(state)?;
    preferences.adapters = adapters;
    save_preferences(state, preferences)
}

pub fn update_ui_state(
    state: &SqliteDbState,
    ui_state: SkillWorkspaceUiState,
) -> Result<SkillWorkspacePreferences, String> {
    let mut preferences = load_preferences(state)?;
    preferences.ui_state = ui_state;
    save_preferences(state, preferences)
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

fn normalize_preferences(mut preferences: SkillWorkspacePreferences) -> SkillWorkspacePreferences {
    let stored_version = preferences.version;
    preferences.sources = preferences
        .sources
        .into_iter()
        .enumerate()
        .filter_map(|(index, source)| {
            let source_type = source.source_type;
            normalized_source(source.path, source_type, index)
                .ok()
                .map(|mut normalized| {
                    normalized.enabled = source.enabled;
                    normalized.id = if source.id.trim().is_empty() {
                        normalized.id
                    } else {
                        source.id
                    };
                    normalized
                })
        })
        .fold(Vec::<WorkspaceSource>::new(), |mut sources, source| {
            let duplicate = sources.iter().any(|existing| {
                existing.source_type == source.source_type
                    && normalize_path_key(std::path::Path::new(&existing.path))
                        == normalize_path_key(std::path::Path::new(&source.path))
            });
            if !duplicate {
                sources.push(source);
            }
            sources
        });
    migrate_adapter_defaults(&mut preferences, stored_version);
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
    preferences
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
    use super::{load_preferences, save_preferences};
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
}
