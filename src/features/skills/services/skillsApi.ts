import { invoke } from '@tauri-apps/api/core'
import type { Skill, CreateSkillPayload, UpdateSkillPayload, SkillPackageEntry, SkillPathInspection, SkillScanResult, SkillScanScope, SkillHealthCheckResult } from '../types'
import type { JsonImportPreviewResult } from '@/features/discovery/types'

export async function getSkillList(): Promise<Skill[]> {
  return invoke<Skill[]>('get_skill_list')
}

export async function getSkillDetail(id: string): Promise<Skill> {
  return invoke<Skill>('get_skill_detail', { id })
}

export async function readSkillFile(id: string): Promise<string> {
  return invoke<string>('read_skill_file', { id })
}

export async function writeSkillFile(id: string, content: string): Promise<Skill> {
  return invoke<Skill>('write_skill_file', { id, content })
}

export async function addSkill(payload: CreateSkillPayload): Promise<Skill> {
  return invoke<Skill>('add_skill', { payload })
}

export async function updateSkill(id: string, payload: UpdateSkillPayload): Promise<Skill> {
  return invoke<Skill>('update_skill', { id, payload })
}

export async function deleteSkill(id: string): Promise<boolean> {
  return invoke<boolean>('delete_skill', { id })
}

export async function deleteSkills(ids: string[]): Promise<string[]> {
  return invoke<string[]>('delete_skills', { ids })
}

export async function syncSkill(id: string, allowUnmanagedTarget = false): Promise<Skill> {
  return invoke<Skill>('sync_skill', { id, allowUnmanagedTarget })
}

export async function previewSkillImport(json: string): Promise<JsonImportPreviewResult> {
  return invoke<JsonImportPreviewResult>('preview_skill_import', { json })
}

export async function importSkills(json: string, selectedIndices?: number[]): Promise<Skill[]> {
  return invoke<Skill[]>('import_skills', { json, selectedIndices })
}

export async function exportSkills(ids: string[]): Promise<string> {
  return invoke<string>('export_skills', { ids })
}

export async function listSkillPackageFiles(id: string): Promise<SkillPackageEntry[]> {
  return invoke<SkillPackageEntry[]>('list_skill_package_files', { id })
}

export async function readSkillPackageFile(id: string, path: string): Promise<string> {
  return invoke<string>('read_skill_package_file', { id, path })
}

export async function writeSkillPackageFile(id: string, path: string, content: string): Promise<Skill> {
  return invoke<Skill>('write_skill_package_file', { id, path, content })
}

export async function inspectSkillPath(path: string): Promise<SkillPathInspection> {
  return invoke<SkillPathInspection>('inspect_skill_path', { path })
}

export async function openScannedSkillLocation(path: string, reveal = false): Promise<void> {
  return invoke('open_scanned_skill_location', { path, reveal })
}

export async function scanSkillInventory(scanId: string, scope: SkillScanScope): Promise<SkillScanResult> {
  return invoke<SkillScanResult>('scan_skill_inventory', { scanId, scope })
}

export async function adoptScannedSkills(paths: string[], scope: SkillScanScope, independentPaths: string[] = []): Promise<Skill[]> {
  return invoke<Skill[]>('adopt_scanned_skills', { paths, scope, independentPaths })
}

export async function getSkillScanRoots(): Promise<string[]> {
  return invoke<string[]>('get_skill_scan_roots')
}

export async function saveSkillScanRoots(roots: string[]): Promise<string[]> {
  return invoke<string[]>('save_skill_scan_roots', { roots })
}

export async function getSkillTargetRoots(): Promise<string[]> {
  return invoke<string[]>('get_skill_target_roots')
}

export async function checkSkillHealth(ids: string[] = []): Promise<SkillHealthCheckResult> {
  return invoke<SkillHealthCheckResult>('check_skill_health', { ids })
}
