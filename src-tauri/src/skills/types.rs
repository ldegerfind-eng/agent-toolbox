use serde::{Deserialize, Serialize};

fn default_source_health() -> String {
    "unknown".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub source_type: String,
    pub source_url: Option<String>,
    pub source_branch: Option<String>,
    pub central_path: String,
    #[serde(default)]
    pub source_root: Option<String>,
    #[serde(default)]
    pub source_relative_path: Option<String>,
    #[serde(default = "default_source_health")]
    pub source_health: String,
    #[serde(default)]
    pub health_message: Option<String>,
    #[serde(default)]
    pub last_scanned_at: Option<String>,
    #[serde(default)]
    pub last_checked_at: Option<String>,
    pub content_hash: Option<String>,
    pub status: String,
    pub target_path: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub group_id: Option<String>,
    #[serde(default)]
    pub sort_index: i32,
    #[serde(default)]
    pub independent_copy: bool,
    pub notes: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl Default for Skill {
    fn default() -> Self {
        let now = chrono::Utc::now().to_rfc3339();
        Self {
            id: String::new(),
            name: String::new(),
            description: None,
            source_type: "local".into(),
            source_url: None,
            source_branch: Some("main".into()),
            central_path: String::new(),
            source_root: None,
            source_relative_path: None,
            source_health: default_source_health(),
            health_message: None,
            last_scanned_at: None,
            last_checked_at: None,
            content_hash: None,
            status: "ok".into(),
            target_path: String::new(),
            tags: vec![],
            group_id: None,
            sort_index: 0,
            independent_copy: false,
            notes: None,
            created_at: now.clone(),
            updated_at: now,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CreateSkillPayload {
    pub name: String,
    pub description: Option<String>,
    pub source_type: Option<String>,
    pub source_url: Option<String>,
    pub source_branch: Option<String>,
    pub central_path: Option<String>,
    pub target_path: Option<String>,
    pub tags: Option<Vec<String>>,
    pub notes: Option<String>,
    pub source_root: Option<String>,
    pub source_relative_path: Option<String>,
    pub source_health: Option<String>,
    pub last_scanned_at: Option<String>,
    pub independent_copy: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateSkillPayload {
    pub name: Option<String>,
    pub description: Option<String>,
    pub source_type: Option<String>,
    pub source_url: Option<String>,
    pub source_branch: Option<String>,
    pub central_path: Option<String>,
    pub target_path: Option<String>,
    pub tags: Option<Vec<String>>,
    pub notes: Option<String>,
    pub status: Option<String>,
    pub source_root: Option<String>,
    pub source_relative_path: Option<String>,
    pub source_health: Option<String>,
    pub last_scanned_at: Option<String>,
    pub independent_copy: Option<bool>,
}
