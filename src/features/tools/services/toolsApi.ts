import { invoke } from '@tauri-apps/api/core'
import type { Tool, ToolGroup, CreateToolPayload, UpdateToolPayload } from '../types'
import type { JsonImportPreviewResult } from '@/features/discovery/types'

export async function getToolList(): Promise<Tool[]> {
  return invoke<Tool[]>('get_tool_list')
}

export async function getToolDetail(id: string): Promise<Tool> {
  return invoke<Tool>('get_tool_detail', { id })
}

export async function addCustomTool(payload: CreateToolPayload): Promise<Tool> {
  return invoke<Tool>('add_custom_tool', { payload })
}

export async function updateTool(id: string, payload: UpdateToolPayload): Promise<Tool> {
  return invoke<Tool>('update_tool', { id, payload })
}

export async function deleteTool(id: string): Promise<boolean> {
  return invoke<boolean>('delete_tool', { id })
}

export async function getToolGroups(): Promise<ToolGroup[]> {
  return invoke<ToolGroup[]>('get_tool_groups')
}

export interface DiscoveredTool {
  name: string
  install_path: string
  executable: string
  exe_path: string
}

export async function scanAgents(scanId: string): Promise<DiscoveredTool[]> {
  return invoke<DiscoveredTool[]>('scan_agents', { scanId })
}

export async function scanAgentPresets(names: string[], scanId: string): Promise<DiscoveredTool[]> {
  return invoke<DiscoveredTool[]>('scan_agent_presets', { names, scanId })
}

export async function addToolGroup(name: string): Promise<ToolGroup> {
  return invoke<ToolGroup>('add_tool_group', { payload: { name } })
}

export async function deleteToolGroup(id: string): Promise<boolean> {
  return invoke<boolean>('delete_tool_group', { id })
}

export interface ToolPreferences {
  auto_detect: boolean
  check_updates: boolean
}

export async function getToolPreferences(): Promise<ToolPreferences> {
  return invoke<ToolPreferences>('get_tool_preferences')
}

export async function saveToolPreferences(preferences: ToolPreferences): Promise<ToolPreferences> {
  return invoke<ToolPreferences>('save_tool_preferences', { preferences })
}

export async function installTool(id: string, methodId?: string): Promise<string> {
  return invoke<string>('install_tool', { id, methodId })
}

export async function uninstallTool(id: string): Promise<void> {
  return invoke<void>('uninstall_tool', { id })
}

export async function launchTool(id: string): Promise<void> {
  return invoke<void>('launch_tool', { id })
}

export async function detectTools(): Promise<Tool[]> {
  return invoke<Tool[]>('detect_tools')
}

export async function markAsInstalled(
  id: string,
  installPath?: string,
  version?: string,
): Promise<Tool> {
  return invoke<Tool>('mark_as_installed', { id, installPath, version })
}

export async function previewToolImport(json: string): Promise<JsonImportPreviewResult> {
  return invoke<JsonImportPreviewResult>('preview_tool_import', { json })
}

export async function importToolPreset(json: string, selectedIndices?: number[]): Promise<Tool[]> {
  return invoke<Tool[]>('import_tool_preset', { json, selectedIndices })
}

export interface AdoptDiscoveredToolPayload {
  existing_id?: string
  payload: CreateToolPayload
  install_path: string
}

export async function adoptDiscoveredTools(candidates: AdoptDiscoveredToolPayload[]): Promise<Tool[]> {
  return invoke<Tool[]>('adopt_discovered_tools', { candidates })
}

export async function getPresetTools(): Promise<Tool[]> {
  return invoke<Tool[]>('get_preset_tools')
}

export async function exportToolPreset(ids: string[]): Promise<string> {
  return invoke<string>('export_tool_preset', { ids })
}

export async function listExecutables(dir: string): Promise<string[]> {
  return invoke<string[]>('list_executables', { dir })
}

export async function checkPathExists(path: string): Promise<boolean> {
  return invoke<boolean>('check_path_exists', { path })
}

export async function findIconsInDir(dir: string): Promise<string[]> {
  return invoke<string[]>('find_icons_in_dir', { dir })
}

export async function readFileAsDataUrl(path: string): Promise<string> {
  return invoke<string>('read_file_as_data_url', { path })
}

export async function extractExeIconAsDataUrl(path: string): Promise<string> {
  return invoke<string>('extract_exe_icon_as_data_url', { path })
}

export async function deleteAllTools(): Promise<void> {
  return invoke<void>('delete_all_tools')
}
