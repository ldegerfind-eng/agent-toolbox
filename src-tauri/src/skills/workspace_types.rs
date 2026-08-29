use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum WorkspaceSourceType {
    ScanRoot,
    ManualProject,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSource {
    pub id: String,
    pub path: String,
    pub source_type: WorkspaceSourceType,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiToolAdapter {
    pub key: String,
    pub display_name: String,
    #[serde(default)]
    pub project_skill_patterns: Vec<String>,
    #[serde(default)]
    pub global_skill_paths: Vec<String>,
    #[serde(default)]
    pub shared_directory: bool,
    #[serde(default)]
    pub compatible_tool_keys: Vec<String>,
    #[serde(default = "default_recursive_skills")]
    pub recursive_skills: bool,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub custom: bool,
    #[serde(default = "default_order")]
    pub order: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillWorkspacePreferences {
    #[serde(default = "current_workspace_config_version")]
    pub version: u32,
    #[serde(default)]
    pub sources: Vec<WorkspaceSource>,
    #[serde(default)]
    pub adapters: Vec<AiToolAdapter>,
    #[serde(default)]
    pub ui_state: SkillWorkspaceUiState,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillWorkspaceUiState {
    #[serde(default)]
    pub project_order: Vec<String>,
    #[serde(default)]
    pub expanded_project_ids: Vec<String>,
    #[serde(default)]
    pub expanded_tool_group_ids: Vec<String>,
    #[serde(default)]
    pub expanded_root_ids: Vec<String>,
    #[serde(default)]
    pub selected_skill_id: Option<String>,
    #[serde(default)]
    pub group_skills_by_root: bool,
}

impl Default for SkillWorkspacePreferences {
    fn default() -> Self {
        Self {
            version: current_workspace_config_version(),
            sources: Vec::new(),
            adapters: built_in_adapters(),
            ui_state: SkillWorkspaceUiState::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScanErrorStage {
    ToolRoot,
    Skill,
    SkillFile,
    Frontmatter,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanError {
    pub path: String,
    pub stage: ScanErrorStage,
    pub code: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolSkillRoot {
    pub root_id: String,
    pub project_id: String,
    pub tool_key: String,
    pub tool_name: String,
    pub skills_root: String,
    pub real_skills_root: String,
    pub relative_skills_root: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSkill {
    pub skill_id: String,
    pub workspace_type: String,
    pub project_id: String,
    pub project_name: String,
    pub project_root: String,
    pub tool_key: String,
    pub tool_name: String,
    pub compatible_tool_keys: Vec<String>,
    pub root_id: String,
    pub skills_root: String,
    pub skill_folder_name: String,
    pub skill_display_name: String,
    pub skill_path: String,
    pub real_skill_path: String,
    pub skill_file_path: String,
    pub relative_to_project: String,
    pub relative_to_skills_root: String,
    pub description: Option<String>,
    pub frontmatter: serde_json::Value,
    pub valid: bool,
    pub parse_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSkillPackageEntry {
    pub path: String,
    pub is_dir: bool,
    pub previewable: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSkillPackageListing {
    pub entries: Vec<WorkspaceSkillPackageEntry>,
    pub complete: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectToolGroup {
    pub group_id: String,
    pub project_id: String,
    pub tool_key: String,
    pub tool_name: String,
    pub tool_order: i32,
    pub shared_directory: bool,
    pub compatible_tool_keys: Vec<String>,
    pub roots: Vec<ToolSkillRoot>,
    pub skills: Vec<ProjectSkill>,
    pub skill_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectWorkspace {
    pub project_id: String,
    pub project_name: String,
    pub project_root: String,
    pub source_type: WorkspaceSourceType,
    pub scan_root: Option<String>,
    pub tool_groups: Vec<ProjectToolGroup>,
    pub skill_count: usize,
    pub scan_errors: Vec<ScanError>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalSkillWorkspace {
    pub workspace_type: &'static str,
    pub tool_groups: Vec<ProjectToolGroup>,
    pub skill_count: usize,
    pub scan_errors: Vec<ScanError>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillWorkspaceSnapshot {
    pub snapshot_id: String,
    pub scanned_at: String,
    pub projects: Vec<ProjectWorkspace>,
    pub global_skills: GlobalSkillWorkspace,
    pub warnings: Vec<String>,
    pub complete: bool,
    pub scanned_directories: usize,
}

fn default_enabled() -> bool {
    true
}

fn default_recursive_skills() -> bool {
    true
}

fn default_order() -> i32 {
    1000
}

pub fn current_workspace_config_version() -> u32 {
    4
}

pub fn built_in_adapters() -> Vec<AiToolAdapter> {
    vec![
        adapter(
            "claude-code",
            "Claude Code",
            &[".claude/skills"],
            &["~/.claude/skills"],
            false,
            &[],
            10,
        ),
        adapter(
            "agent-skills",
            "Agent Skills / Codex",
            &[".agents/skills", ".codex/skills"],
            &["~/.agents/skills", "~/.codex/skills"],
            true,
            &["codex", "gemini-cli", "trae", "github-copilot", "windsurf"],
            20,
        ),
        adapter(
            "cursor",
            "Cursor",
            &[".cursor/skills"],
            &["~/.cursor/skills"],
            false,
            &[],
            30,
        ),
        adapter(
            "github-copilot",
            "GitHub Copilot",
            &[".github/skills"],
            &[],
            false,
            &[],
            40,
        ),
        adapter(
            "windsurf",
            "Windsurf",
            &[".windsurf/skills"],
            &[],
            false,
            &[],
            50,
        ),
        adapter("qoder", "Qoder", &[".qoder/skills"], &[], false, &[], 60),
        adapter(
            "codebuddy",
            "CodeBuddy / WorkBuddy",
            &[".codebuddy/skills"],
            &[],
            false,
            &[],
            70,
        ),
        adapter(
            "wanlaicode",
            "通义灵码 / Lingma",
            &[".wanlaicode/skills"],
            &["~/.wanlaicode/skills"],
            false,
            &[],
            80,
        ),
        adapter(
            "opencode",
            "OpenCode",
            &[".opencode/skills"],
            &["~/.config/opencode/skills"],
            false,
            &[],
            90,
        ),
        disabled_template("gemini-cli", "Gemini CLI", 100),
        disabled_template("trae", "TRAE", 110),
        disabled_template("custom-ai-tool", "自定义 AI 工具", 1000),
    ]
}

fn adapter(
    key: &str,
    display_name: &str,
    patterns: &[&str],
    global_paths: &[&str],
    shared_directory: bool,
    compatible_tool_keys: &[&str],
    order: i32,
) -> AiToolAdapter {
    AiToolAdapter {
        key: key.into(),
        display_name: display_name.into(),
        project_skill_patterns: patterns.iter().map(|value| (*value).into()).collect(),
        global_skill_paths: global_paths.iter().map(|value| (*value).into()).collect(),
        shared_directory,
        compatible_tool_keys: compatible_tool_keys
            .iter()
            .map(|value| (*value).into())
            .collect(),
        recursive_skills: true,
        enabled: true,
        custom: false,
        order,
    }
}

fn disabled_template(key: &str, display_name: &str, order: i32) -> AiToolAdapter {
    AiToolAdapter {
        key: key.into(),
        display_name: display_name.into(),
        project_skill_patterns: Vec::new(),
        global_skill_paths: Vec::new(),
        shared_directory: false,
        compatible_tool_keys: Vec::new(),
        recursive_skills: true,
        enabled: false,
        custom: false,
        order,
    }
}
