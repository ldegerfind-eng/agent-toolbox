export type WorkspaceSourceType = 'scan-root' | 'manual-project'

export interface WorkspaceSource {
  id: string
  path: string
  sourceType: WorkspaceSourceType
  enabled: boolean
}

export interface AiToolAdapter {
  key: string
  displayName: string
  projectSkillPatterns: string[]
  globalSkillPaths: string[]
  sharedDirectory: boolean
  compatibleToolKeys: string[]
  recursiveSkills: boolean
  enabled: boolean
  custom: boolean
  order: number
}

export interface SkillWorkspaceUiState {
  projectOrder: string[]
  expandedProjectIds: string[]
  expandedToolGroupIds: string[]
  expandedRootIds: string[]
  selectedSkillId?: string
  groupSkillsByRoot: boolean
}

export interface SkillWorkspacePreferences {
  version: number
  sources: WorkspaceSource[]
  adapters: AiToolAdapter[]
  uiState: SkillWorkspaceUiState
}

export interface ScanError {
  path: string
  stage: 'project' | 'tool-root' | 'skill' | 'skill-file' | 'frontmatter'
  code?: string
  message: string
}

export interface ToolSkillRoot {
  rootId: string
  projectId: string
  toolKey: string
  toolName: string
  skillsRoot: string
  realSkillsRoot: string
  relativeSkillsRoot: string
}

export interface ProjectSkill {
  skillId: string
  workspaceType: 'project' | 'global'
  projectId: string
  projectName: string
  projectRoot: string
  toolKey: string
  toolName: string
  compatibleToolKeys: string[]
  rootId: string
  skillsRoot: string
  skillFolderName: string
  skillDisplayName: string
  skillPath: string
  realSkillPath: string
  skillFilePath: string
  relativeToProject: string
  relativeToSkillsRoot: string
  description?: string
  frontmatter: Record<string, unknown>
  valid: boolean
  parseError?: string
}

export interface WorkspaceSkillPackageEntry {
  path: string
  isDir: boolean
  previewable: boolean
}

export interface WorkspaceSkillPackageListing {
  entries: WorkspaceSkillPackageEntry[]
  complete: boolean
}

export interface ProjectToolGroup {
  groupId: string
  projectId: string
  toolKey: string
  toolName: string
  toolOrder: number
  sharedDirectory: boolean
  compatibleToolKeys: string[]
  roots: ToolSkillRoot[]
  skills: ProjectSkill[]
  skillCount: number
}

export interface ProjectWorkspace {
  projectId: string
  projectName: string
  projectRoot: string
  sourceType: WorkspaceSourceType
  scanRoot?: string
  toolGroups: ProjectToolGroup[]
  skillCount: number
  scanErrors: ScanError[]
}

export interface GlobalSkillWorkspace {
  workspaceType: 'global'
  toolGroups: ProjectToolGroup[]
  skillCount: number
  scanErrors: ScanError[]
}

export interface SkillWorkspaceSnapshot {
  snapshotId: string
  scannedAt: string
  projects: ProjectWorkspace[]
  globalSkills: GlobalSkillWorkspace
  warnings: string[]
  complete: boolean
  scannedDirectories: number
}
