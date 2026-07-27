export interface Skill {
  id: string
  name: string
  description?: string
  source_type: 'git' | 'local' | 'central'
  source_url?: string
  source_branch?: string
  central_path: string
  source_root?: string
  source_relative_path?: string
  source_health: string
  last_scanned_at?: string
  content_hash?: string
  status: string
  target_path: string
  tags: string[]
  group_id?: string
  sort_index: number
  notes?: string
  created_at: string
  updated_at: string
}

export interface SkillScanCandidate {
  name: string
  description?: string
  tags: string[]
  absolute_path: string
  source_root: string
  source_relative_path: string
  status: 'new' | 'managed' | 'name_conflict' | 'duplicate'
  message?: string
}

export interface SkillScanResult {
  candidates: SkillScanCandidate[]
  warnings: string[]
}

export interface SkillPathInspection {
  name: string
  description?: string
  tags: string[]
  central_path: string
  target_path: string
  source_root: string
  source_relative_path: string
  source_health: string
  last_scanned_at: string
}

export interface SkillPackageEntry {
  path: string
  is_dir: boolean
  editable: boolean
}

export interface CreateSkillPayload {
  name: string
  description?: string
  source_type?: string
  source_url?: string
  source_branch?: string
  central_path?: string
  target_path?: string
  tags?: string[]
  notes?: string
  source_root?: string
  source_relative_path?: string
  source_health?: string
  last_scanned_at?: string
}

export interface UpdateSkillPayload {
  name?: string
  description?: string
  source_type?: string
  source_url?: string
  source_branch?: string
  central_path?: string
  target_path?: string
  tags?: string[]
  notes?: string
  status?: string
  source_root?: string
  source_relative_path?: string
  source_health?: string
  last_scanned_at?: string
}
