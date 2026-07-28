import { invoke } from '@tauri-apps/api/core'
import type {
  Artifact,
  ArtifactCandidate,
  ArtifactListQuery,
  ArtifactListResult,
  ArtifactPreferences,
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
