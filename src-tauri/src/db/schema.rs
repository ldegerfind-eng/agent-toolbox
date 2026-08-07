#[allow(dead_code)]
pub enum DbTable {
    Tool,
    ToolGroup,
    ToolPreferences,
    Skill,
    SkillWorkspace,
    McpServer,
    Artifact,
    ArtifactProject,
    Settings,
}

impl DbTable {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Tool => "tool",
            Self::ToolGroup => "tool_group",
            Self::ToolPreferences => "tool_preferences",
            Self::Skill => "skill",
            Self::SkillWorkspace => "skill_workspace",
            Self::McpServer => "mcp_server",
            Self::Artifact => "artifact",
            Self::ArtifactProject => "artifact_project",
            Self::Settings => "settings",
        }
    }
}
