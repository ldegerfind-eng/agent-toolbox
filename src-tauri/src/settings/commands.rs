use serde::{Deserialize, Serialize};

use crate::db::helpers;
use crate::db::schema::DbTable;
use crate::db::SqliteDbState;

#[derive(Debug, Serialize, Deserialize)]
pub struct AppSettings {
    pub language: Option<String>,
    pub theme: Option<String>,
}

fn default_settings() -> AppSettings {
    AppSettings {
        language: Some("zh-CN".into()),
        theme: Some("system".into()),
    }
}

fn load_settings(state: &SqliteDbState) -> Result<AppSettings, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let row = helpers::db_get(&conn, DbTable::Settings, "app")?;
    match row {
        Some(v) => Ok(serde_json::from_value(v).unwrap_or_else(|_| default_settings())),
        None => Ok(default_settings()),
    }
}

fn save_settings_inner(state: &SqliteDbState, settings: &AppSettings) -> Result<(), String> {
    let current = load_settings(state)?;
    let merged = AppSettings {
        language: settings.language.clone().or(current.language),
        theme: settings.theme.clone().or(current.theme),
    };
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    let value = serde_json::to_value(merged).map_err(|e| e.to_string())?;
    helpers::db_put(&conn, DbTable::Settings, "app", &value)
}

#[tauri::command]
pub async fn get_settings(state: tauri::State<'_, SqliteDbState>) -> Result<AppSettings, String> {
    load_settings(&state)
}

#[tauri::command]
pub async fn save_settings(
    state: tauri::State<'_, SqliteDbState>,
    settings: AppSettings,
) -> Result<(), String> {
    save_settings_inner(&state, &settings)
}
