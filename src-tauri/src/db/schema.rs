#[allow(dead_code)]
pub enum DbTable {
    Tool,
    ToolGroup,
    ToolPreferences,
    Skill,
    McpServer,
    Artifact,
    Settings,
}

impl DbTable {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Tool => "tool",
            Self::ToolGroup => "tool_group",
            Self::ToolPreferences => "tool_preferences",
            Self::Skill => "skill",
            Self::McpServer => "mcp_server",
            Self::Artifact => "artifact",
            Self::Settings => "settings",
        }
    }
}
