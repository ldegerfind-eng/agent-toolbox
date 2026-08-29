import { invoke } from '@tauri-apps/api/core'
import type {
  AiToolAdapter,
  ProjectSkill,
  SkillWorkspacePreferences,
  SkillWorkspaceSnapshot,
  SkillWorkspaceUiState,
  WorkspaceSkillPackageListing,
  WorkspaceSource,
} from '../types/workspace'

export function getSkillWorkspacePreferences(): Promise<SkillWorkspacePreferences> {
  return invoke('get_skill_workspace_preferences')
}

export function saveSkillWorkspaceSources(sources: WorkspaceSource[]): Promise<SkillWorkspacePreferences> {
  return invoke('save_skill_workspace_sources', { sources })
}

export function saveSkillWorkspaceAdapters(adapters: AiToolAdapter[]): Promise<SkillWorkspacePreferences> {
  return invoke('save_skill_workspace_adapters', { adapters })
}

export function saveSkillWorkspaceConfiguration(sources: WorkspaceSource[], adapters: AiToolAdapter[]): Promise<SkillWorkspacePreferences> {
  return invoke('save_skill_workspace_configuration', { sources, adapters })
}

export function saveSkillWorkspaceUiState(uiState: SkillWorkspaceUiState): Promise<SkillWorkspacePreferences> {
  return invoke('save_skill_workspace_ui_state', { uiState })
}

export function scanSkillWorkspaces(scanId: string): Promise<SkillWorkspaceSnapshot> {
  return invoke('scan_skill_workspaces', { scanId })
}

export function readScannedSkillContent(snapshotId: string, skillId: string): Promise<string> {
  return invoke('read_scanned_skill_content', { snapshotId, skillId })
}

export function listScannedSkillPackageFiles(snapshotId: string, skillId: string): Promise<WorkspaceSkillPackageListing> {
  return invoke('list_scanned_skill_package_files', { snapshotId, skillId })
}

export function readScannedSkillPackageFile(snapshotId: string, skillId: string, path: string): Promise<string> {
  return invoke('read_scanned_skill_package_file', { snapshotId, skillId, path })
}

export function revealScannedSkill(snapshotId: string, skillId: string): Promise<void> {
  return invoke('reveal_scanned_skill', { snapshotId, skillId })
}

export function openScannedSkillFile(snapshotId: string, skillId: string): Promise<void> {
  return invoke('open_scanned_skill_file', { snapshotId, skillId })
}

export function openScannedWorkspaceDirectory(snapshotId: string, projectId: string): Promise<void> {
  return invoke('open_scanned_workspace_directory', { snapshotId, projectId })
}

export function openScannedToolRoot(snapshotId: string, rootId: string): Promise<void> {
  return invoke('open_scanned_tool_root', { snapshotId, rootId })
}

export function collectWorkspaceSkills(snapshot: SkillWorkspaceSnapshot): ProjectSkill[] {
  return [
    ...snapshot.projects.flatMap((project) => project.toolGroups.flatMap((group) => group.skills)),
    ...snapshot.globalSkills.toolGroups.flatMap((group) => group.skills),
  ]
}
