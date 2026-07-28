import { beforeEach, describe, expect, it, vi } from 'vitest'

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }))

vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }))

import {
  adoptArtifactCandidates,
  getArtifacts,
  refreshArtifactHealth,
  saveArtifactPreferences,
  scanArtifacts,
} from './artifactsApi'
import type { ArtifactCandidate, ArtifactListQuery, ArtifactScanRootInput } from '../types'

describe('artifact service contract', () => {
  beforeEach(() => invokeMock.mockReset())

  it('passes saved root ids rather than arbitrary root paths to scans', async () => {
    invokeMock.mockResolvedValue({ candidates: [] })
    await scanArtifacts('scan-1', ['root-1'])
    expect(invokeMock).toHaveBeenCalledWith('scan_artifacts', {
      request: { scanId: 'scan-1', rootIds: ['root-1'] },
    })
  })

  it('sends root inputs and list queries with camel-case contract fields', async () => {
    invokeMock.mockResolvedValue({ roots: [] })
    const roots: ArtifactScanRootInput[] = [{
      path: 'D:\\artifacts',
      source: 'Codex',
      enabled: true,
      categories: ['image'],
    }]
    await saveArtifactPreferences(roots)
    expect(invokeMock).toHaveBeenCalledWith('save_artifact_preferences', { roots })

    const query: ArtifactListQuery = {
      page: 1,
      pageSize: 50,
      categories: [],
      sources: [],
      statuses: [],
      sortBy: 'created_at',
      sortDirection: 'desc',
    }
    await getArtifacts(query)
    expect(invokeMock).toHaveBeenCalledWith('get_artifacts', { query })
  })

  it('keeps candidate preview and user selection in one adoption request', async () => {
    invokeMock.mockResolvedValue([])
    const candidate = {
      scanRootId: 'root-1',
      name: 'result.md',
      path: 'D:\\artifacts\\result.md',
      extension: '.md',
      category: 'document',
      source: 'Codex',
      sizeBytes: 10,
      modifiedAt: '2026-01-01T00:00:00Z',
      alreadyExists: false,
      duplicate: false,
      adoptable: true,
    } satisfies ArtifactCandidate
    await adoptArtifactCandidates([candidate], [0])
    expect(invokeMock).toHaveBeenCalledWith('adopt_artifact_candidates', {
      request: { candidates: [candidate], selectedIndices: [0] },
    })

    await refreshArtifactHealth(['artifact-1'])
    expect(invokeMock).toHaveBeenCalledWith('refresh_artifact_health', {
      request: { ids: ['artifact-1'] },
    })
  })
})
