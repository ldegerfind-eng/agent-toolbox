export type ArtifactCategory = 'image' | 'document' | 'code' | 'data' | 'archive'
export type ArtifactStatus = 'healthy' | 'missing' | 'inaccessible' | 'type_changed'
export type ArtifactSortBy = 'name' | 'modified_at' | 'size_bytes' | 'created_at'
export type SortDirection = 'asc' | 'desc'
export type ArtifactView = 'all' | 'recent_added' | 'recent_modified' | 'invalid'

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
  projectId?: string
  tags?: string[]
  note?: string
  isFavorite?: boolean
  lastSeenAt?: string
  previewStatus?: string
  createdAt: string
  updatedAt: string
}

export interface ArtifactScanRoot {
  id: string
  path: string
  source: string
  enabled: boolean
  categories: ArtifactCategory[]
  projectId?: string
  createdAt: string
  updatedAt: string
}

export interface ArtifactScanRootInput {
  id?: string
  path: string
  source: string
  enabled: boolean
  categories: ArtifactCategory[]
  projectId?: string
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
  projectId?: string
  unclassifiedOnly?: boolean
  tags?: string[]
  favoriteOnly?: boolean
  view?: ArtifactView
  sortBy: ArtifactSortBy
  sortDirection: SortDirection
}

export interface ArtifactProject {
  id: string
  name: string
  description: string
  color: string
  rootCount: number
  artifactCount: number
  createdAt: string
  updatedAt: string
}

export interface ArtifactProjectInput {
  name: string
  description: string
  color?: string
}

export interface ArtifactProjectListResult {
  items: ArtifactProject[]
  total: number
  page: number
  pageSize: number
}

export type ArtifactChangeKind = 'added' | 'changed' | 'existing'

export interface ArtifactChangeCandidate {
  kind: ArtifactChangeKind
  artifactId?: string
  candidate: ArtifactCandidate
  previousSizeBytes?: number
  previousModifiedAt?: string
  previousExtension?: string
}

export interface ArtifactIncrementalScanResult {
  scanId: string
  scannedRootIds: string[]
  checkedEntries: number
  candidates: ArtifactChangeCandidate[]
  missingIds: string[]
  complete: boolean
  cancelled: boolean
  warnings: ArtifactScanWarning[]
}

export type ArtifactPreviewUnavailableReason =
  | 'missing'
  | 'inaccessible'
  | 'type_changed'
  | 'not_image'
  | 'unsupported_format'
  | 'content_mismatch'
  | 'too_large'
  | 'read_failed'

export type ArtifactPreview =
  | {
    kind: 'ready'
    artifactId: string
    mimeType: string
    dataUrl: string
  }
  | {
    kind: 'unavailable'
    artifactId: string
    reason: ArtifactPreviewUnavailableReason
  }

export interface ArtifactListResult {
  items: Artifact[]
  total: number
  page: number
  pageSize: number
  sources: string[]
}
