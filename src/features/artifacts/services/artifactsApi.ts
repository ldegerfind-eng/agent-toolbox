import { invoke } from '@tauri-apps/api/core'
import type {
  Artifact,
  ArtifactCandidate,
  ArtifactListQuery,
  ArtifactListResult,
  ArtifactPreferences,
  ArtifactProject,
  ArtifactProjectInput,
  ArtifactProjectListResult,
  ArtifactIncrementalScanResult,
  ArtifactChangeCandidate,
  ArtifactPreview,
  ArtifactScanResult,
  ArtifactScanRootInput,
} from '../types'

export async function getArtifactPreferences(): Promise<ArtifactPreferences> {
  return invoke<ArtifactPreferences>('get_artifact_preferences')
}

export async function saveArtifactPreferences(roots: ArtifactScanRootInput[]): Promise<ArtifactPreferences> {
  return invoke<ArtifactPreferences>('save_artifact_preferences', { roots })
}

export async function getArtifacts(query: ArtifactListQuery): Promise<ArtifactListResult> {
  return invoke<ArtifactListResult>('get_artifacts', { query })
}

export async function scanArtifacts(scanId: string, rootIds: string[]): Promise<ArtifactScanResult> {
  return invoke<ArtifactScanResult>('scan_artifacts', {
    request: { scanId, rootIds },
  })
}

export async function adoptArtifactCandidates(
  candidates: ArtifactCandidate[],
  selectedIndices: number[],
): Promise<Artifact[]> {
  return invoke<Artifact[]>('adopt_artifact_candidates', {
    request: { candidates, selectedIndices },
  })
}

export async function removeArtifact(id: string): Promise<boolean> {
  return invoke<boolean>('remove_artifact', { id })
}

export async function refreshArtifactHealth(ids: string[] = []): Promise<Artifact[]> {
  return invoke<Artifact[]>('refresh_artifact_health', {
    request: { ids },
  })
}

export async function revealArtifact(id: string): Promise<void> {
  return invoke('reveal_artifact', { id })
}

export async function openArtifact(id: string): Promise<void> {
  return invoke('open_artifact', { id })
}

export async function listArtifactProjects(search?: string): Promise<ArtifactProjectListResult> {
  return invoke<ArtifactProjectListResult>('list_artifact_projects', {
    query: { page: 1, pageSize: 200, search },
  })
}

export async function createArtifactProject(input: ArtifactProjectInput): Promise<ArtifactProject> {
  return invoke<ArtifactProject>('create_artifact_project', { input })
}

export async function updateArtifactProject(id: string, input: ArtifactProjectInput): Promise<ArtifactProject> {
  return invoke<ArtifactProject>('update_artifact_project', { request: { id, input } })
}

export async function deleteArtifactProject(id: string): Promise<boolean> {
  return invoke<boolean>('delete_artifact_project', { id })
}

export async function assignArtifactRootProject(rootId: string, projectId?: string): Promise<ArtifactPreferences> {
  return invoke<ArtifactPreferences>('assign_artifact_root_project', {
    request: { rootId, projectId: projectId ?? null },
  })
}

export async function updateArtifactMetadata(
  id: string,
  metadata: { projectId?: string; tags: string[]; note: string; isFavorite: boolean },
): Promise<Artifact> {
  return invoke<Artifact>('update_artifact_metadata', {
    request: { id, ...metadata, projectId: metadata.projectId ?? null },
  })
}

export async function scanArtifactsIncremental(
  scanId: string,
  rootIds: string[],
): Promise<ArtifactIncrementalScanResult> {
  return invoke<ArtifactIncrementalScanResult>('scan_artifacts_incremental', {
    request: { scanId, rootIds },
  })
}

export async function adoptArtifactChanges(
  candidates: ArtifactChangeCandidate[],
  selectedIndices: number[],
): Promise<Artifact[]> {
  return invoke<Artifact[]>('adopt_artifact_changes', {
    request: { candidates, selectedIndices },
  })
}

export async function getArtifactPreview(id: string): Promise<ArtifactPreview> {
  return invoke<ArtifactPreview>('get_artifact_preview', { id })
}
