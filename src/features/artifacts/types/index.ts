export type ArtifactCategory = 'image' | 'document' | 'code' | 'data' | 'archive'
export type ArtifactStatus = 'healthy' | 'missing' | 'inaccessible' | 'type_changed'
export type ArtifactSortBy = 'name' | 'modified_at' | 'size_bytes' | 'created_at'
export type SortDirection = 'asc' | 'desc'

export interface Artifact {
  id: string
  name: string
  path: string
  extension: string
  category: ArtifactCategory
  source: string
  sourceRootId: string
  sizeBytes: number
  modifiedAt: string
  status: ArtifactStatus
  createdAt: string
  updatedAt: string
}

export interface ArtifactScanRoot {
  id: string
  path: string
  source: string
  enabled: boolean
  categories: ArtifactCategory[]
  createdAt: string
  updatedAt: string
}

export interface ArtifactScanRootInput {
  id?: string
  path: string
  source: string
  enabled: boolean
  categories: ArtifactCategory[]
}

export interface ArtifactPreferences {
  roots: ArtifactScanRoot[]
}

export interface ArtifactCandidate {
  scanRootId: string
  name: string
  path: string
  extension: string
  category: ArtifactCategory
  source: string
  sizeBytes: number
  modifiedAt: string
  alreadyExists: boolean
  duplicate: boolean
  adoptable: boolean
  warning?: string
}

export interface ArtifactScanWarning {
  rootId?: string
  code: string
  message: string
}

export interface ArtifactScanResult {
  scanId: string
  scannedRootIds: string[]
  checkedEntries: number
  candidates: ArtifactCandidate[]
  complete: boolean
  cancelled: boolean
  warnings: ArtifactScanWarning[]
}

export interface ArtifactListQuery {
  page: number
  pageSize: number
  search?: string
  categories: ArtifactCategory[]
  sources: string[]
  statuses: ArtifactStatus[]
  sortBy: ArtifactSortBy
  sortDirection: SortDirection
}

export interface ArtifactListResult {
  items: Artifact[]
  total: number
  page: number
  pageSize: number
  sources: string[]
}
