use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct Tool {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub category: String,
    pub icon_type: Option<String>,
    pub icon_value: Option<String>,
    pub homepage: Option<String>,

    pub install_methods: Vec<InstallMethod>,
    pub detect_paths: Vec<String>,

    pub executable: Option<String>,
    pub executable_path: Option<String>,
    pub launch_args: Option<Vec<String>>,
    pub working_dir: Option<String>,

    pub status: String,
    pub installed_version: Option<String>,
    pub install_path: Option<String>,
    pub install_method_used: Option<String>,

    #[serde(default)]
    pub is_preset: bool,
    #[serde(default)]
    pub is_custom: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    pub group_id: Option<String>,
    #[serde(default)]
    pub sort_index: i32,
    pub notes: Option<String>,

    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct InstallMethod {
    #[serde(default)]
    pub id: String,
    pub platform: String,
    #[serde(rename = "type")]
    pub method_type: String,
    pub config: Value,
}

impl Default for Tool {
    fn default() -> Self {
        let now = chrono::Utc::now().to_rfc3339();
        Self {
            id: String::new(),
            name: String::new(),
            description: None,
            category: "other".into(),
            icon_type: None,
            icon_value: None,
            homepage: None,
            install_methods: vec![],
            detect_paths: vec![],
            executable: None,
            executable_path: None,
            launch_args: None,
            working_dir: None,
            status: "not_installed".into(),
            installed_version: None,
            install_path: None,
            install_method_used: None,
            is_preset: false,
            is_custom: true,
            tags: vec![],
            group_id: None,
            sort_index: 0,
            notes: None,
            created_at: now.clone(),
            updated_at: now,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateToolPayload {
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub icon_type: Option<String>,
    pub icon_value: Option<String>,
    pub homepage: Option<String>,
    pub install_methods: Option<Vec<Value>>,
    pub detect_paths: Option<Vec<String>>,
    pub executable: Option<String>,
    pub executable_path: Option<String>,
    pub launch_args: Option<Vec<String>>,
    pub working_dir: Option<String>,
    pub tags: Option<Vec<String>>,
    pub notes: Option<String>,
    pub group_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateToolPayload {
    pub name: Option<String>,
    pub description: Option<String>,
    pub category: Option<String>,
    pub icon_type: Option<String>,
    pub icon_value: Option<String>,
    pub homepage: Option<String>,
    pub install_methods: Option<Vec<Value>>,
    pub detect_paths: Option<Vec<String>>,
    pub executable: Option<String>,
    pub executable_path: Option<String>,
    pub launch_args: Option<Vec<String>>,
    pub working_dir: Option<String>,
    pub tags: Option<Vec<String>>,
    pub notes: Option<String>,
    pub status: Option<String>,
    pub installed_version: Option<String>,
    pub install_path: Option<String>,
    pub install_method_used: Option<String>,
    pub sort_index: Option<i32>,
    pub group_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolPreferences {
    pub auto_detect: bool,
    pub check_updates: bool,
}

impl Default for ToolPreferences {
    fn default() -> Self {
        Self {
            auto_detect: true,
            check_updates: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolGroup {
    pub id: String,
    pub name: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateToolGroupPayload {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdoptDiscoveredToolPayload {
    pub existing_id: Option<String>,
    pub payload: CreateToolPayload,
    pub install_path: String,
}
